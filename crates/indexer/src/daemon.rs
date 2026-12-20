use orbitra_rail_axelar::command::parse_hex32 as axelar_parse_hex32;
use orbitra_rail_axelar::rpc::{AxelarRpcConfig, LiveItsRail, DEFAULT_AXELARSCAN_TESTNET_URL};
use orbitra_rail_cctp::message::{
    parse_evm_address_hex, SEPOLIA_NATIVE_ASSET_ID, STELLAR_NATIVE_ASSET_ID,
};
use orbitra_rail_cctp::rpc::{
    CctpRpcConfig, LiveCircleRail, DEFAULT_IRIS_SANDBOX_URL, DEFAULT_SOROBAN_TESTNET_RPC,
};
use orbitra_rail_common::{ChainTransaction, NetworkId, Outcome, RailFact, RouteId};
use orbitra_rail_layerzero::packet::SEPOLIA_EID;
use orbitra_rail_layerzero::rpc::{LayerZeroRpcConfig, LiveOftRail, DEFAULT_LZ_SCAN_SANDBOX_URL};
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_POLL_SECS: u64 = 5;
const DEFAULT_WORKER_ID: &str = "orbitra-indexer-daemon";
const DAEMON_MAX_ATTEMPTS: i32 = 8;
const CONSECUTIVE_FAILURE_GAP_THRESHOLD: i32 = 3;
const MAX_SEPOLIA_REORG_SLACK: i64 = 5;
const ZERO_HASH64: &str = "0x0000000000000000000000000000000000000000000000000000000000000000";
const BOOTSTRAP_SENTINEL_ORG_ID: &str = "00000000-0000-4000-8000-000000000000";
const MAX_DISCOVERED_ORGS: i64 = 256;
const DEFAULT_LOCAL_VAULT_EVM: [u8; 20] = [0x22; 20];
const DEFAULT_REFERENCE_DEPOSIT_EVM: [u8; 20] = [0x34; 20];
const DEFAULT_LZ_ENDPOINT_STELLAR: &str =
    "CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV";
const DEFAULT_AXELAR_ITS_STELLAR: &str = "CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaemonConfig {
    pub database_url: String,
    pub discovery_database_url: Option<String>,
    pub org_ids: Vec<String>,
    pub worker_id: String,
    pub poll_secs: u64,
    pub once: bool,
    pub soroban_rpc_url: String,
    pub sepolia_rpc_url: String,
    pub iris_base_url: String,
    pub lz_scan_base_url: String,
    pub axelarscan_base_url: String,
    pub vault_evm: [u8; 20],
    pub reference_deposit_evm: [u8; 20],
    pub lz_oft_contract: String,
    pub lz_stellar_endpoint: String,
    pub axelar_its_gateway: String,
    pub axelar_token_id: [u8; 32],
    pub request_timeout: Duration,
}

impl DaemonConfig {
    pub fn from_env_and_args(args: &[String]) -> Result<Self, String> {
        let database_url = env_non_empty("ORBITRA_DATABASE_URL")
            .or_else(|| env_non_empty("ORBITRA_TEST_DATABASE_URL"))
            .ok_or_else(|| {
                "ORBITRA_DATABASE_URL is required for orbitra-indexer daemon".to_owned()
            })?;
        let discovery_database_url = env_non_empty("ORBITRA_DATABASE_ADMIN_URL")
            .or_else(|| env_non_empty("DATABASE_ADMIN_URL"));

        let mut org_ids: Vec<String> = std::env::var("ORBITRA_ORG_ID")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let mut worker_id = env_non_empty("ORBITRA_INDEXER_WORKER_ID")
            .unwrap_or_else(|| DEFAULT_WORKER_ID.to_owned());
        let mut poll_secs = env_non_empty("ORBITRA_POLL_SECS")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(DEFAULT_POLL_SECS)
            .max(1);
        let mut once = false;

        let mut idx = 0usize;
        while idx < args.len() {
            match args[idx].as_str() {
                "--once" => {
                    once = true;
                    idx += 1;
                }
                "--org" => {
                    let val = args
                        .get(idx + 1)
                        .ok_or_else(|| "--org requires a tenant UUID".to_owned())?;
                    let trimmed = val.trim();
                    if !trimmed.is_empty() && !org_ids.iter().any(|existing| existing == trimmed) {
                        org_ids.push(trimmed.to_owned());
                    }
                    idx += 2;
                }
                "--poll-secs" => {
                    let val = args
                        .get(idx + 1)
                        .ok_or_else(|| "--poll-secs requires a positive integer".to_owned())?;
                    poll_secs = val
                        .trim()
                        .parse::<u64>()
                        .map_err(|_| format!("invalid --poll-secs value: {val}"))?
                        .max(1);
                    idx += 2;
                }
                "--worker-id" => {
                    let val = args
                        .get(idx + 1)
                        .ok_or_else(|| "--worker-id requires a non-empty string".to_owned())?;
                    if val.trim().is_empty() {
                        return Err("--worker-id cannot be empty".to_owned());
                    }
                    worker_id = val.trim().to_owned();
                    idx += 2;
                }
                other => {
                    return Err(format!("unknown daemon flag: {other}"));
                }
            }
        }

        if org_ids.is_empty() {
            return Err("at least one --org <uuid> or ORBITRA_ORG_ID is required".to_owned());
        }

        let vault_evm = env_non_empty("ORBITRA_VAULT_EVM")
            .and_then(|v| parse_evm_address_hex(&v).ok())
            .filter(|v| *v != [0u8; 20])
            .unwrap_or(DEFAULT_LOCAL_VAULT_EVM);
        let reference_deposit_evm = env_non_empty("ORBITRA_REFERENCE_DEPOSIT_EVM")
            .and_then(|v| parse_evm_address_hex(&v).ok())
            .filter(|v| *v != [0u8; 20])
            .unwrap_or(DEFAULT_REFERENCE_DEPOSIT_EVM);
        let lz_oft_contract = env_non_empty("ORBITRA_LZ_OFT_CONTRACT").unwrap_or_default();
        let lz_stellar_endpoint = env_non_empty("ORBITRA_LZ_ENDPOINT")
            .unwrap_or_else(|| DEFAULT_LZ_ENDPOINT_STELLAR.to_owned());
        let axelar_its_gateway = env_non_empty("ORBITRA_AXELAR_ITS_CONTRACT")
            .unwrap_or_else(|| DEFAULT_AXELAR_ITS_STELLAR.to_owned());
        let axelar_token_id = env_non_empty("ORBITRA_AXELAR_TOKEN_ID")
            .and_then(|v| axelar_parse_hex32(&v).ok())
            .unwrap_or([0u8; 32]);

        Ok(Self {
            database_url,
            discovery_database_url,
            org_ids,
            worker_id,
            poll_secs,
            once,
            soroban_rpc_url: env_non_empty("ORBITRA_SOROBAN_RPC_URL")
                .unwrap_or_else(|| DEFAULT_SOROBAN_TESTNET_RPC.to_owned()),
            sepolia_rpc_url: env_non_empty("ORBITRA_SEPOLIA_RPC_URL").unwrap_or_default(),
            iris_base_url: env_non_empty("ORBITRA_IRIS_URL")
                .unwrap_or_else(|| DEFAULT_IRIS_SANDBOX_URL.to_owned()),
            lz_scan_base_url: env_non_empty("ORBITRA_LZ_SCAN_URL")
                .unwrap_or_else(|| DEFAULT_LZ_SCAN_SANDBOX_URL.to_owned()),
            axelarscan_base_url: env_non_empty("ORBITRA_AXELARSCAN_URL")
                .unwrap_or_else(|| DEFAULT_AXELARSCAN_TESTNET_URL.to_owned()),
            vault_evm,
            reference_deposit_evm,
            lz_oft_contract,
            lz_stellar_endpoint,
            axelar_its_gateway,
            axelar_token_id,
            request_timeout: Duration::from_secs(5),
        })
    }

    pub async fn observe_transaction(
        &self,
        route: &RouteId,
        tx: &ChainTransaction,
    ) -> Result<Vec<RailFact>, String> {
        match route {
            RouteId::CctpStellarSepoliaUsdcV1 | RouteId::CctpSepoliaStellarUsdcV1 => {
                let rail = LiveCircleRail::new(CctpRpcConfig {
                    iris_base_url: self.iris_base_url.clone(),
                    soroban_rpc_url: self.soroban_rpc_url.clone(),
                    sepolia_rpc_url: self.sepolia_rpc_url.clone(),
                    timeout: self.request_timeout,
                    retry_delays: vec![Duration::from_millis(150)],
                    vault_address: self.vault_evm,
                    reference_deposit_address: self.reference_deposit_evm,
                    message_transmitter_address: [0u8; 20],
                    relayer_address: [0u8; 20],
                    treasury_b32: [0u8; 32],
                    epoch: [0u8; 32],
                    org_id: tx.org_id.clone(),
                })?;
                rail.observe_live(tx).await
            }
            RouteId::OftStellarSepoliaOrblzV1 => {
                let rail = LiveOftRail::new(LayerZeroRpcConfig {
                    lz_scan_base_url: self.lz_scan_base_url.clone(),
                    soroban_rpc_url: self.soroban_rpc_url.clone(),
                    sepolia_rpc_url: self.sepolia_rpc_url.clone(),
                    timeout: self.request_timeout,
                    retry_delays: vec![Duration::from_millis(150)],
                    oft_contract: self.lz_oft_contract.clone(),
                    stellar_endpoint: self.lz_stellar_endpoint.clone(),
                    dst_eid: SEPOLIA_EID,
                    org_id: tx.org_id.clone(),
                    policy_native_cap: 5_000_000,
                })?;
                rail.observe_live(tx).await
            }
            RouteId::ItsStellarSepoliaOrbaxV1 => {
                let rail = LiveItsRail::new(AxelarRpcConfig {
                    axelarscan_base_url: self.axelarscan_base_url.clone(),
                    soroban_rpc_url: self.soroban_rpc_url.clone(),
                    sepolia_rpc_url: self.sepolia_rpc_url.clone(),
                    timeout: self.request_timeout,
                    retry_delays: vec![Duration::from_millis(150)],
                    its_gateway: self.axelar_its_gateway.clone(),
                    token_id: self.axelar_token_id,
                    org_id: tx.org_id.clone(),
                    policy_native_cap: 5_000_000,
                })?;
                rail.observe_live(tx).await
            }
        }
    }

    pub async fn poll_chain_tips_with_status(
        &self,
        http: &reqwest::Client,
    ) -> (Vec<ChainTip>, Vec<TipFailure>) {
        let mut tips = Vec::new();
        let mut failures = Vec::new();
        if !self.soroban_rpc_url.trim().is_empty() {
            match http
                .post(self.soroban_rpc_url.trim())
                .timeout(self.request_timeout)
                .json(&json!({"jsonrpc":"2.0","id":1,"method":"getLatestLedger"}))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
                    Ok(val) => match val.pointer("/result/sequence").and_then(Value::as_u64) {
                        Some(seq) => {
                            let raw_hash = val
                                .pointer("/result/id")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            tips.push(ChainTip {
                                network: NetworkId::StellarTestnet,
                                stream: "soroban-ledger".to_owned(),
                                height: seq,
                                finalized_height: Some(seq),
                                block_hash: normalize_hash64(
                                    raw_hash,
                                    &format!("soroban-ledger:{seq}"),
                                ),
                                cursor: format!("ledger:{seq}"),
                            });
                        }
                        None => failures.push(TipFailure {
                            network: NetworkId::StellarTestnet,
                            stream: "soroban-ledger".to_owned(),
                            error_code: "RPC_MISSING_HEIGHT".to_owned(),
                        }),
                    },
                    Err(_) => failures.push(TipFailure {
                        network: NetworkId::StellarTestnet,
                        stream: "soroban-ledger".to_owned(),
                        error_code: "RPC_PARSE_ERROR".to_owned(),
                    }),
                },
                Ok(resp) => failures.push(TipFailure {
                    network: NetworkId::StellarTestnet,
                    stream: "soroban-ledger".to_owned(),
                    error_code: format!("RPC_HTTP_{}", resp.status().as_u16()),
                }),
                Err(err) => failures.push(TipFailure {
                    network: NetworkId::StellarTestnet,
                    stream: "soroban-ledger".to_owned(),
                    error_code: if err.is_timeout() {
                        "RPC_TIMEOUT".to_owned()
                    } else {
                        "RPC_TRANSPORT_ERROR".to_owned()
                    },
                }),
            }
        }
        if !self.sepolia_rpc_url.trim().is_empty() {
            match http
                .post(self.sepolia_rpc_url.trim())
                .timeout(self.request_timeout)
                .json(&json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "eth_getBlockByNumber",
                    "params": ["latest", false]
                }))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
                    Ok(val) => {
                        match val
                            .pointer("/result/number")
                            .and_then(Value::as_str)
                            .and_then(|num_hex| {
                                u64::from_str_radix(num_hex.trim_start_matches("0x"), 16).ok()
                            }) {
                            Some(height) => {
                                let raw_hash = val
                                    .pointer("/result/hash")
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                let finalized_height = fetch_sepolia_finalized_height(
                                    http,
                                    self.sepolia_rpc_url.trim(),
                                    self.request_timeout,
                                )
                                .await
                                .map(|f| f.min(height));
                                tips.push(ChainTip {
                                    network: NetworkId::Eip15511155111,
                                    stream: "sepolia-head".to_owned(),
                                    height,
                                    finalized_height,
                                    block_hash: normalize_hash64(
                                        raw_hash,
                                        &format!("sepolia-head:{height}"),
                                    ),
                                    cursor: format!("block:{height}"),
                                });
                            }
                            None => failures.push(TipFailure {
                                network: NetworkId::Eip15511155111,
                                stream: "sepolia-head".to_owned(),
                                error_code: "RPC_MISSING_HEIGHT".to_owned(),
                            }),
                        }
                    }
                    Err(_) => failures.push(TipFailure {
                        network: NetworkId::Eip15511155111,
                        stream: "sepolia-head".to_owned(),
                        error_code: "RPC_PARSE_ERROR".to_owned(),
                    }),
                },
                Ok(resp) => failures.push(TipFailure {
                    network: NetworkId::Eip15511155111,
                    stream: "sepolia-head".to_owned(),
                    error_code: format!("RPC_HTTP_{}", resp.status().as_u16()),
                }),
                Err(err) => failures.push(TipFailure {
                    network: NetworkId::Eip15511155111,
                    stream: "sepolia-head".to_owned(),
                    error_code: if err.is_timeout() {
                        "RPC_TIMEOUT".to_owned()
                    } else {
                        "RPC_TRANSPORT_ERROR".to_owned()
                    },
                }),
            }
        }
        (tips, failures)
    }
}

async fn fetch_sepolia_finalized_height(
    http: &reqwest::Client,
    rpc_url: &str,
    timeout: Duration,
) -> Option<u64> {
    let resp = http
        .post(rpc_url)
        .timeout(timeout)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "eth_getBlockByNumber",
            "params": ["finalized", false]
        }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val = resp.json::<Value>().await.ok()?;
    let num_hex = val.pointer("/result/number").and_then(Value::as_str)?;
    u64::from_str_radix(num_hex.trim_start_matches("0x"), 16).ok()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainTip {
    pub network: NetworkId,
    pub stream: String,
    pub height: u64,
    pub finalized_height: Option<u64>,
    pub block_hash: String,
    pub cursor: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TipFailure {
    pub network: NetworkId,
    pub stream: String,
    pub error_code: String,
}

#[derive(Clone, Debug)]
struct LeasedJob {
    job_id: String,
    topic: String,
    intent_id: String,
    treasury_id: String,
    route: RouteId,
    intent_status: String,
    source_tx: ChainTransaction,
    attempts: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DaemonCycleReport {
    pub orgs_polled: usize,
    pub checkpoints_upserted: usize,
    pub checkpoint_failures: usize,
    pub jobs_leased: usize,
    pub facts_persisted: usize,
    pub jobs_settled: usize,
    pub jobs_requeued: usize,
    pub dead_lettered: usize,
}

pub async fn run_daemon(cfg: &DaemonConfig) -> Result<(), String> {
    let stop = Arc::new(AtomicBool::new(false));
    run_daemon_until(cfg, stop).await
}

pub async fn run_daemon_until(cfg: &DaemonConfig, stop: Arc<AtomicBool>) -> Result<(), String> {
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&cfg.database_url)
        .await
        .map_err(|e| format!("failed to connect PostgreSQL for indexer daemon: {e}"))?;
    let discovery_pool = match cfg.discovery_database_url.as_deref() {
        Some(url) => match PgPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(Duration::from_secs(5))
            .connect(url)
            .await
        {
            Ok(p) => Some(p),
            Err(_) => {
                eprintln!(
                    "orbitra-indexer org discovery pool unavailable; using static ORBITRA_ORG_ID"
                );
                None
            }
        },
        None => None,
    };
    let http = reqwest::Client::builder()
        .timeout(cfg.request_timeout)
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    while !stop.load(Ordering::Relaxed) {
        let report =
            run_sync_cycle_with_discovery(&pool, discovery_pool.as_ref(), &http, cfg).await?;
        eprintln!(
            "orbitra-indexer daemon cycle worker={} orgs={} checkpoints={} cp_failures={} leased={} facts={} settled={} requeued={} dead_lettered={}",
            cfg.worker_id,
            report.orgs_polled,
            report.checkpoints_upserted,
            report.checkpoint_failures,
            report.jobs_leased,
            report.facts_persisted,
            report.jobs_settled,
            report.jobs_requeued,
            report.dead_lettered
        );
        if cfg.once {
            break;
        }
        for _ in 0..cfg.poll_secs.max(1) {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    Ok(())
}

fn merge_active_org_ids(fallback: &[String], discovered: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in fallback {
        let id = raw.trim();
        if !id.is_empty() && !out.iter().any(|existing: &String| existing == id) {
            out.push(id.to_owned());
        }
    }
    for raw in discovered {
        let id = raw.trim();
        if !id.is_empty()
            && id != BOOTSTRAP_SENTINEL_ORG_ID
            && !out.iter().any(|existing: &String| existing == id)
        {
            out.push(id.to_owned());
        }
    }
    out
}

async fn discover_active_org_ids(admin_pool: &PgPool, fallback: &[String]) -> Vec<String> {
    match sqlx::query_scalar::<_, String>(
        "SELECT id::text FROM orb_organization \
         WHERE id <> $1::uuid \
         ORDER BY created_at ASC, id ASC \
         LIMIT $2",
    )
    .bind(BOOTSTRAP_SENTINEL_ORG_ID)
    .bind(MAX_DISCOVERED_ORGS)
    .fetch_all(admin_pool)
    .await
    {
        Ok(rows) => merge_active_org_ids(fallback, &rows),
        Err(err) => {
            eprintln!(
                "orbitra-indexer org discovery query failed; using static ORBITRA_ORG_ID err={}",
                redact_error_detail(&err.to_string())
            );
            merge_active_org_ids(fallback, &[])
        }
    }
}

pub async fn run_sync_cycle_with_discovery(
    pool: &PgPool,
    discovery_pool: Option<&PgPool>,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
) -> Result<DaemonCycleReport, String> {
    let mut report = DaemonCycleReport::default();
    let org_ids = match discovery_pool {
        Some(admin_pool) => discover_active_org_ids(admin_pool, &cfg.org_ids).await,
        None => merge_active_org_ids(&cfg.org_ids, &[]),
    };
    report.orgs_polled = org_ids.len();
    let (tips, tip_failures) = cfg.poll_chain_tips_with_status(http).await;

    for org_id in &org_ids {
        upsert_org_checkpoints(pool, org_id, &tips).await?;
        report.checkpoints_upserted += tips.len();
        record_checkpoint_failures(pool, org_id, &tip_failures).await?;
        report.checkpoint_failures += tip_failures.len();

        let (jobs, lease_dlq) = lease_due_jobs(pool, org_id).await?;
        report.jobs_leased += jobs.len();
        report.dead_lettered += lease_dlq;

        for job in jobs {
            let observed = cfg.observe_transaction(&job.route, &job.source_tx).await;
            match observed {
                Ok(facts) => {
                    let (persisted, terminal, dlq) =
                        persist_job_facts(pool, org_id, &job, &facts).await?;
                    report.facts_persisted += persisted;
                    if terminal {
                        report.jobs_settled += 1;
                    } else if dlq {
                        report.dead_lettered += 1;
                    } else {
                        report.jobs_requeued += 1;
                    }
                }
                Err(err) => {
                    eprintln!(
                        "orbitra-indexer observe_transaction deferred org={} intent={} err={}",
                        org_id,
                        job.intent_id,
                        redact_error_detail(&err)
                    );
                    let dlq = requeue_job_with_backoff(
                        pool,
                        org_id,
                        &job.job_id,
                        &job.topic,
                        job.attempts,
                        &err,
                    )
                    .await?;
                    if dlq {
                        report.dead_lettered += 1;
                    } else {
                        report.jobs_requeued += 1;
                    }
                }
            }
        }

        // AUD-004: Independently observe typed non-intent preparations (never gated on prep.closed).
        let prep_jobs = lease_due_preparation_jobs(pool, org_id).await?;
        report.jobs_leased += prep_jobs.len();
        for pjob in prep_jobs {
            match observe_soroban_preparation_tx(http, &cfg.soroban_rpc_url, &pjob.tx_hash).await {
                PrepTxObservation::Success => {
                    let settled = apply_preparation_finality_tx(pool, org_id, &pjob).await?;
                    if settled {
                        report.jobs_settled += 1;
                    }
                }
                PrepTxObservation::FailedOnchain => {
                    mark_preparation_failed_tx(pool, org_id, &pjob, "ONCHAIN_FAILED").await?;
                    report.jobs_settled += 1;
                }
                PrepTxObservation::NotFoundOrUnknown => {
                    // Never release orb_broadcast_lease by timer alone; keep HELD and retry observation.
                    let dlq = requeue_preparation_job_keep_lease(
                        pool,
                        org_id,
                        &pjob.job_id,
                        &pjob.prep_id,
                        pjob.attempts,
                    )
                    .await?;
                    if dlq {
                        report.dead_lettered += 1;
                    } else {
                        report.jobs_requeued += 1;
                    }
                }
            }
        }
    }

    Ok(report)
}

#[derive(Clone, Debug)]
struct LeasedPreparationJob {
    job_id: String,
    prep_id: String,
    tx_hash: String,
    action_kind: String,
    action_payload: Option<serde_json::Value>,
    projection_state: String,
    attempts: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PrepTxObservation {
    Success,
    FailedOnchain,
    NotFoundOrUnknown,
}

async fn lease_due_preparation_jobs(
    pool: &PgPool,
    org_id: &str,
) -> Result<Vec<LeasedPreparationJob>, String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("begin prep lease tx: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("prep lease set_config: {e}"))?;
    let rows = sqlx::query(
        "SELECT j.id::text AS job_id, j.subject_id::text AS prep_id, j.attempts AS attempts, \
                p.tx_hash AS tx_hash, p.action_kind AS action_kind, p.action_payload AS action_payload, \
                p.projection_state AS projection_state \
         FROM orb_outbox_job j \
         JOIN orb_preparation p ON p.org_id = j.org_id AND p.id = j.subject_id \
         WHERE j.org_id = $1::uuid \
           AND j.topic = 'orbitra.preparation.observe.v1' \
           AND j.outcome = 'PENDING' \
           AND j.due_at <= now() \
           AND j.lease_until <= now() \
           AND p.tx_hash IS NOT NULL \
         ORDER BY j.due_at ASC, j.row_no ASC \
         LIMIT 16 \
         FOR UPDATE OF j SKIP LOCKED",
    )
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| format!("prep lease query: {e}"))?;

    let mut out = Vec::new();
    for r in rows {
        let job_id: String = r.get("job_id");
        let prep_id: String = r.get("prep_id");
        let tx_hash: String = r.get("tx_hash");
        let action_kind: String = r.get("action_kind");
        let action_payload: Option<serde_json::Value> = r.get("action_payload");
        let projection_state: String = r.get("projection_state");
        let attempts: i32 = r.get("attempts");
        sqlx::query(
            "UPDATE orb_outbox_job \
             SET lease_until = now() + interval '30 seconds', attempts = attempts + 1 \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("bump prep job lease: {e}"))?;
        out.push(LeasedPreparationJob {
            job_id,
            prep_id,
            tx_hash,
            action_kind,
            action_payload,
            projection_state,
            attempts: attempts + 1,
        });
    }
    tx.commit()
        .await
        .map_err(|e| format!("commit prep lease tx: {e}"))?;
    Ok(out)
}

async fn observe_soroban_preparation_tx(
    http: &reqwest::Client,
    rpc_url: &str,
    tx_hash_hex: &str,
) -> PrepTxObservation {
    let url = rpc_url.trim();
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") {
        return PrepTxObservation::NotFoundOrUnknown;
    }
    let clean_hash = tx_hash_hex.trim_start_matches("0x");
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getTransaction",
        "params": { "hash": clean_hash }
    });
    let Ok(resp) = http.post(url).json(&body).send().await else {
        return PrepTxObservation::NotFoundOrUnknown;
    };
    if !resp.status().is_success() {
        return PrepTxObservation::NotFoundOrUnknown;
    }
    let Ok(val) = resp.json::<serde_json::Value>().await else {
        return PrepTxObservation::NotFoundOrUnknown;
    };
    match val
        .get("result")
        .and_then(|r| r.get("status"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_ascii_uppercase())
        .as_deref()
    {
        Some("SUCCESS") => PrepTxObservation::Success,
        Some("FAILED") => PrepTxObservation::FailedOnchain,
        _ => PrepTxObservation::NotFoundOrUnknown,
    }
}

async fn apply_preparation_finality_tx(
    pool: &PgPool,
    org_id: &str,
    job: &LeasedPreparationJob,
) -> Result<bool, String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("begin prep finality tx: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("prep finality set_config: {e}"))?;

    if job.action_kind == "LEGACY_QUARANTINED" || job.projection_state == "QUARANTINED" {
        sqlx::query(
            "UPDATE orb_outbox_job SET outcome = 'FAILED', lease_until = now() \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job.job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("quarantine prep job: {e}"))?;
        tx.commit().await.map_err(|e| format!("commit quarantine: {e}"))?;
        return Ok(false);
    }

    if job.projection_state != "APPLIED" {
        let obs_id = derive_obs_uuid(&job.prep_id, &job.tx_hash);
        let mut attached_treasury: Option<String> = None;
        if let Some(payload) = &job.action_payload {
            match job.action_kind.as_str() {
                "CREATE_TREASURY" => {
                    if let (Some(tid), Some(name), Some(contract), Some(epoch)) = (
                        payload.get("treasury_id").and_then(|v| v.as_str()),
                        payload.get("name").and_then(|v| v.as_str()),
                        payload.get("contract").and_then(|v| v.as_str()),
                        payload
                            .get("epoch")
                            .and_then(|v| v.as_str())
                            .filter(|s| s.len() == 66 && s.starts_with("0x")),
                    ) {
                        sqlx::query(
                            "INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) \
                             VALUES ($1::uuid, $2::uuid, $3, $4, $5, false, now()) \
                             ON CONFLICT (id) DO NOTHING",
                        )
                        .bind(tid)
                        .bind(org_id)
                        .bind(name)
                        .bind(contract)
                        .bind(epoch)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| format!("register finalized treasury: {e}"))?;
                        attached_treasury = Some(tid.to_owned());
                    } else {
                        return Err("CREATE_TREASURY payload missing treasury_id, name, contract, or epoch".to_owned());
                    }
                }
                "PAUSE_TREASURY" => {
                    if let Some(tid) = payload.get("treasury_id").and_then(|v| v.as_str()) {
                        sqlx::query(
                            "UPDATE orb_treasury SET paused = true WHERE org_id = $1::uuid AND id = $2::uuid",
                        )
                        .bind(org_id)
                        .bind(tid)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| format!("pause treasury: {e}"))?;
                    }
                }
                "RESUME_TREASURY" => {
                    if let Some(tid) = payload.get("treasury_id").and_then(|v| v.as_str()) {
                        sqlx::query(
                            "UPDATE orb_treasury SET paused = false WHERE org_id = $1::uuid AND id = $2::uuid",
                        )
                        .bind(org_id)
                        .bind(tid)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| format!("resume treasury: {e}"))?;
                    }
                }
                // APPROVE_FUNDING strictly records approval only: NEVER pauses treasury or credits balance (AUD-003).
                "APPROVE_FUNDING" => {}
                _ => {}
            }
        }
        sqlx::query(
            "UPDATE orb_preparation \
             SET status = 'FINALIZED', closed = true, projection_state = 'APPLIED', \
                 verified_observation_id = $3::uuid, treasury_id = COALESCE($4::uuid, treasury_id), updated_at = now() \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job.prep_id)
        .bind(&obs_id)
        .bind(attached_treasury.as_deref())
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("finalize orb_preparation: {e}"))?;
    }

    sqlx::query(
        "UPDATE orb_broadcast_lease \
         SET state = 'FINALIZED', rpc_status = 'SUCCESS', updated_at = now() \
         WHERE org_id = $1::uuid AND preparation_id = $2::uuid",
    )
    .bind(org_id)
    .bind(&job.prep_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("finalize orb_broadcast_lease: {e}"))?;

    sqlx::query(
        "UPDATE orb_outbox_job SET outcome = 'CONFIRMED', lease_until = now() \
         WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(org_id)
    .bind(&job.job_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("complete prep job: {e}"))?;

    tx.commit()
        .await
        .map_err(|e| format!("commit prep finality tx: {e}"))?;
    Ok(true)
}

async fn mark_preparation_failed_tx(
    pool: &PgPool,
    org_id: &str,
    job: &LeasedPreparationJob,
    err_code: &str,
) -> Result<(), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("begin prep fail tx: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("prep fail set_config: {e}"))?;
    sqlx::query(
        "UPDATE orb_preparation \
         SET status = 'FAILED_SOURCE', closed = true, projection_state = 'FAILED', last_error_code = $3, updated_at = now() \
         WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(org_id)
    .bind(&job.prep_id)
    .bind(err_code)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("fail orb_preparation: {e}"))?;
    sqlx::query(
        "UPDATE orb_broadcast_lease \
         SET state = 'FAILED_SOURCE', rpc_status = 'FAILED', rpc_error_code = $3, updated_at = now() \
         WHERE org_id = $1::uuid AND preparation_id = $2::uuid",
    )
    .bind(org_id)
    .bind(&job.prep_id)
    .bind(err_code)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("fail orb_broadcast_lease: {e}"))?;
    sqlx::query(
        "UPDATE orb_outbox_job SET outcome = 'FAILED', lease_until = now() \
         WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(org_id)
    .bind(&job.job_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("fail prep outbox job: {e}"))?;
    tx.commit()
        .await
        .map_err(|e| format!("commit prep fail tx: {e}"))?;
    Ok(())
}

async fn requeue_preparation_job_keep_lease(
    pool: &PgPool,
    org_id: &str,
    job_id: &str,
    prep_id: &str,
    attempts: i32,
) -> Result<bool, String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("begin prep requeue tx: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("prep requeue set_config: {e}"))?;
    // Transition LEASED -> SUBMISSION_UNKNOWN; NEVER delete or release the send lease (AUD-002).
    sqlx::query(
        "UPDATE orb_broadcast_lease \
         SET state = CASE WHEN state = 'LEASED' THEN 'SUBMISSION_UNKNOWN' ELSE state END, updated_at = now() \
         WHERE org_id = $1::uuid AND preparation_id = $2::uuid",
    )
    .bind(org_id)
    .bind(prep_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("hold prep lease unknown: {e}"))?;
    let dead_letter = attempts >= 8;
    if dead_letter {
        sqlx::query(
            "UPDATE orb_outbox_job SET outcome = 'UNKNOWN', lease_until = now() \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("mark prep job unknown: {e}"))?;
        let _ = insert_dead_letter(
            &mut tx,
            org_id,
            job_id,
            "orbitra.preparation.observe.v1",
            attempts,
            "PREP_OBSERVE_EXHAUSTED",
            "Preparation observation unresolved after max attempts; lease remains held",
        )
        .await;
    } else {
        let backoff_secs = (15i64 * (1i64 << attempts.min(5))).min(300) as f64;
        sqlx::query(
            "UPDATE orb_outbox_job \
             SET due_at = now() + make_interval(secs => $3), lease_until = now() \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(job_id)
        .bind(backoff_secs)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("requeue prep job: {e}"))?;
    }
    tx.commit()
        .await
        .map_err(|e| format!("commit prep requeue tx: {e}"))?;
    Ok(dead_letter)
}

fn derive_obs_uuid(prep_id: &str, tx_hash: &str) -> String {
    let mut b = [0u8; 16];
    let p_bytes = prep_id.as_bytes();
    let t_bytes = tx_hash.as_bytes();
    for (i, slot) in b.iter_mut().enumerate() {
        *slot = p_bytes.get(i).copied().unwrap_or(0)
            ^ t_bytes.get(i * 2).copied().unwrap_or(0)
            ^ (i as u8).wrapping_mul(37);
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

fn redact_error_detail(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(1024));
    let mut redact_next = false;
    for token in raw.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        let redacted = if redact_next {
            redact_next = false;
            "[REDACTED]"
        } else if lower == "bearer" || lower == "basic" {
            redact_next = true;
            token
        } else if lower.contains("postgres://")
            || lower.contains("postgresql://")
            || lower.contains("token=")
            || lower.contains("secret=")
            || lower.contains("password=")
            || lower.contains("apikey=")
            || lower.contains("api_key=")
        {
            "[REDACTED]"
        } else {
            token
        };
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(redacted);
        if out.len() >= 1024 {
            out.truncate(1024);
            break;
        }
    }
    if out.is_empty() {
        "error".to_owned()
    } else {
        out
    }
}

async fn insert_dead_letter(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    org_id: &str,
    job_id: &str,
    topic: &str,
    attempts: i32,
    error_code: &str,
    raw_detail: &str,
) -> Result<(), String> {
    let dlq_id = deterministic_uuid("orb_dead_letter", &format!("{org_id}:OUTBOX:{job_id}"));
    let safe_topic: String = if topic.trim().is_empty() {
        "outbox".to_owned()
    } else {
        topic.trim().chars().take(256).collect()
    };
    let safe_code: String = error_code.trim().chars().take(128).collect();
    let safe_detail = redact_error_detail(raw_detail);
    sqlx::query(
        "INSERT INTO orb_dead_letter \
           (id, org_id, source_queue, job_id, topic, attempts, error_code, redacted_detail, occurred_at) \
         VALUES ($1::uuid, $2::uuid, 'OUTBOX', $3::uuid, $4, $5, $6, $7, now()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&dlq_id)
    .bind(org_id)
    .bind(job_id)
    .bind(&safe_topic)
    .bind(attempts.max(0))
    .bind(&safe_code)
    .bind(&safe_detail)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("insert orb_dead_letter failed: {e}"))?;
    Ok(())
}

async fn upsert_org_checkpoints(
    pool: &PgPool,
    org_id: &str,
    tips: &[ChainTip],
) -> Result<(), String> {
    if tips.is_empty() {
        return Ok(());
    }
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("checkpoint tx begin failed: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("checkpoint set_config failed: {e}"))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("checkpoint role failed: {e}"))?;

    for tip in tips {
        let net = network_str(&tip.network);
        let ck_id = deterministic_uuid(
            "orb_indexer_checkpoint",
            &format!("{org_id}:{net}:{}", tip.stream),
        );
        let height_i64 = i64::try_from(tip.height).unwrap_or(i64::MAX);
        let finalized_i64 = tip
            .finalized_height
            .map(|h| i64::try_from(h).unwrap_or(i64::MAX));
        let reorg_slack = match tip.network {
            NetworkId::StellarTestnet => 0i64,
            NetworkId::Eip15511155111 => MAX_SEPOLIA_REORG_SLACK,
        };
        sqlx::query(
            "INSERT INTO orb_indexer_checkpoint \
               (id, org_id, network, stream, height, block_hash, cursor, updated_at, finalized_height, cursor_gap_detected, consecutive_failures, last_error_code) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5::bigint::numeric(38,0), $6, $7, now(), $8::bigint::numeric(38,0), false, 0, NULL) \
             ON CONFLICT (org_id, network, stream) DO UPDATE \
             SET height = GREATEST(orb_indexer_checkpoint.height, EXCLUDED.height), \
                 block_hash = CASE \
                   WHEN EXCLUDED.height >= orb_indexer_checkpoint.height THEN EXCLUDED.block_hash \
                   ELSE orb_indexer_checkpoint.block_hash \
                 END, \
                 cursor = CASE \
                   WHEN EXCLUDED.height >= orb_indexer_checkpoint.height THEN EXCLUDED.cursor \
                   ELSE orb_indexer_checkpoint.cursor \
                 END, \
                 finalized_height = CASE \
                   WHEN EXCLUDED.finalized_height IS NULL THEN orb_indexer_checkpoint.finalized_height \
                   WHEN orb_indexer_checkpoint.finalized_height IS NULL THEN EXCLUDED.finalized_height \
                   ELSE GREATEST(orb_indexer_checkpoint.finalized_height, EXCLUDED.finalized_height) \
                 END, \
                 cursor_gap_detected = CASE \
                   WHEN (EXCLUDED.height + $9::bigint) < orb_indexer_checkpoint.height THEN true \
                   ELSE false \
                 END, \
                 consecutive_failures = CASE \
                   WHEN (EXCLUDED.height + $9::bigint) < orb_indexer_checkpoint.height THEN orb_indexer_checkpoint.consecutive_failures + 1 \
                   ELSE 0 \
                 END, \
                 last_error_code = CASE \
                   WHEN (EXCLUDED.height + $9::bigint) < orb_indexer_checkpoint.height THEN 'CURSOR_REGRESSION' \
                   ELSE NULL \
                 END, \
                 updated_at = now()",
        )
        .bind(&ck_id)
        .bind(org_id)
        .bind(net)
        .bind(&tip.stream)
        .bind(height_i64)
        .bind(&tip.block_hash)
        .bind(&tip.cursor)
        .bind(finalized_i64)
        .bind(reorg_slack)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("upsert orb_indexer_checkpoint failed: {e}"))?;
    }

    tx.commit()
        .await
        .map_err(|e| format!("checkpoint commit failed: {e}"))?;
    Ok(())
}

async fn record_checkpoint_failures(
    pool: &PgPool,
    org_id: &str,
    failures: &[TipFailure],
) -> Result<(), String> {
    if failures.is_empty() {
        return Ok(());
    }
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("checkpoint failure tx begin failed: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("checkpoint failure set_config failed: {e}"))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("checkpoint failure role failed: {e}"))?;

    for f in failures {
        let net = network_str(&f.network);
        let ck_id = deterministic_uuid(
            "orb_indexer_checkpoint",
            &format!("{org_id}:{net}:{}", f.stream),
        );
        let safe_code: String = f.error_code.trim().chars().take(128).collect();
        sqlx::query(
            "INSERT INTO orb_indexer_checkpoint \
               (id, org_id, network, stream, height, block_hash, cursor, updated_at, finalized_height, cursor_gap_detected, consecutive_failures, last_error_code) \
             VALUES ($1::uuid, $2::uuid, $3, $4, 0, $5, 'uninitialized', now(), NULL, false, 1, $6) \
             ON CONFLICT (org_id, network, stream) DO UPDATE \
             SET consecutive_failures = orb_indexer_checkpoint.consecutive_failures + 1, \
                 cursor_gap_detected = orb_indexer_checkpoint.cursor_gap_detected OR (orb_indexer_checkpoint.consecutive_failures + 1 >= $7), \
                 last_error_code = EXCLUDED.last_error_code",
        )
        .bind(&ck_id)
        .bind(org_id)
        .bind(net)
        .bind(&f.stream)
        .bind(ZERO_HASH64)
        .bind(&safe_code)
        .bind(CONSECUTIVE_FAILURE_GAP_THRESHOLD)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("record checkpoint failure failed: {e}"))?;
    }

    tx.commit()
        .await
        .map_err(|e| format!("checkpoint failure commit failed: {e}"))?;
    Ok(())
}

async fn lease_due_jobs(pool: &PgPool, org_id: &str) -> Result<(Vec<LeasedJob>, usize), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("lease tx begin failed: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("lease set_config failed: {e}"))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("lease role failed: {e}"))?;

    let rows = sqlx::query(
        "SELECT j.id::text AS job_id,
                j.topic AS topic,
                j.subject_id::text AS intent_id,
                j.attempts AS attempts,
                i.treasury_id::text AS treasury_id,
                i.status AS intent_status,
                q.route AS route,
                p.tx_hash AS prep_tx_hash,
                p.network AS prep_network,
                ct.id::text AS ct_id,
                ct.tx_hash AS ct_tx_hash,
                ct.network AS ct_network,
                ct.height::text AS ct_height,
                ct.block_hash AS ct_block_hash,
                ct.fee_asset AS ct_fee_asset,
                ct.fee::text AS ct_fee,
                to_char(ct.observed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS ct_observed_at
         FROM orb_outbox_job j
         JOIN orb_intent i ON i.org_id = j.org_id AND i.id = j.subject_id
         JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id
         LEFT JOIN LATERAL (
             SELECT tx_hash, network
             FROM orb_preparation
             WHERE org_id = i.org_id AND subject_id = i.id AND tx_hash IS NOT NULL
             ORDER BY expires_at DESC
             LIMIT 1
         ) p ON true
         LEFT JOIN LATERAL (
             SELECT pm.source_tx_id, ct2.id, ct2.tx_hash, ct2.network, ct2.height, ct2.block_hash, ct2.fee_asset, ct2.fee, ct2.observed_at
             FROM orb_provider_message pm
             JOIN orb_chain_transaction ct2 ON ct2.org_id = pm.org_id AND ct2.id = pm.source_tx_id
             WHERE pm.org_id = i.org_id AND pm.intent_id = i.id
             LIMIT 1
         ) ct ON true
         WHERE j.org_id = $1::uuid
           AND j.topic <> 'orbitra.preparation.observe.v1'
           AND j.outcome = 'PENDING'
           AND j.due_at <= now()
           AND j.lease_until <= now()
         ORDER BY j.due_at ASC, j.row_no ASC
         LIMIT 32
         FOR UPDATE OF j SKIP LOCKED",
    )
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| format!("lease query failed: {e}"))?;

    let mut leased = Vec::new();
    let mut dead_lettered = 0usize;
    for row in rows {
        let job_id: String = row.get("job_id");
        let topic: String = row.get("topic");
        let intent_id: String = row.get("intent_id");
        let treasury_id: String = row.get("treasury_id");
        let intent_status: String = row.get("intent_status");
        let route_raw: String = row.get("route");
        let attempts: i32 = row.get("attempts");

        sqlx::query(
            "UPDATE orb_outbox_job
             SET lease_until = now() + interval '30 seconds',
                 attempts = attempts + 1
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("lease update failed: {e}"))?;

        let route = parse_route_str(&route_raw)
            .ok_or_else(|| format!("unsupported route in orb_quote: {route_raw}"))?;
        let ct_tx_hash: Option<String> = row.get("ct_tx_hash");
        let prep_tx_hash: Option<String> = row.get("prep_tx_hash");
        let Some(raw_tx_hash) = ct_tx_hash.or(prep_tx_hash) else {
            let next_attempts = attempts.saturating_add(1);
            if next_attempts >= DAEMON_MAX_ATTEMPTS {
                sqlx::query(
                    "UPDATE orb_outbox_job SET outcome = 'FAILED', lease_until = now() \
                     WHERE org_id = $1::uuid AND id = $2::uuid",
                )
                .bind(org_id)
                .bind(&job_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("dead-letter missing-tx job failed: {e}"))?;
                insert_dead_letter(
                    &mut tx,
                    org_id,
                    &job_id,
                    &topic,
                    next_attempts,
                    "OUTBOX_MISSING_SOURCE_TX",
                    "no source tx_hash found for outbox job after max attempts",
                )
                .await?;
                dead_lettered += 1;
            }
            continue;
        };

        let network_raw: Option<String> = row
            .get::<Option<String>, _>("ct_network")
            .or_else(|| row.get("prep_network"));
        let network = parse_network_str(network_raw.as_deref().unwrap_or("stellar:testnet"));
        let fee_asset = row
            .get::<Option<String>, _>("ct_fee_asset")
            .unwrap_or_else(|| default_fee_asset(&network).to_owned());
        let source_tx = ChainTransaction {
            id: row.get::<Option<String>, _>("ct_id").unwrap_or_else(|| {
                deterministic_uuid("orb_chain_transaction", &format!("{org_id}:{raw_tx_hash}"))
            }),
            org_id: org_id.to_owned(),
            network,
            tx_hash: normalize_hash64(&raw_tx_hash, &intent_id),
            height: row
                .get::<Option<String>, _>("ct_height")
                .unwrap_or_else(|| "1".to_owned()),
            block_hash: row
                .get::<Option<String>, _>("ct_block_hash")
                .unwrap_or_else(|| normalize_hash64("", &format!("blk:{intent_id}"))),
            result: Outcome::Confirmed,
            fee_asset,
            fee: row
                .get::<Option<String>, _>("ct_fee")
                .unwrap_or_else(|| "0".to_owned()),
            observed_at: row
                .get::<Option<String>, _>("ct_observed_at")
                .unwrap_or_else(now_utc_rfc3339),
        };

        leased.push(LeasedJob {
            job_id,
            topic,
            intent_id,
            treasury_id,
            route,
            intent_status,
            source_tx,
            attempts: attempts.saturating_add(1),
        });
    }

    tx.commit()
        .await
        .map_err(|e| format!("lease commit failed: {e}"))?;
    Ok((leased, dead_lettered))
}

async fn persist_job_facts(
    pool: &PgPool,
    org_id: &str,
    job: &LeasedJob,
    facts: &[RailFact],
) -> Result<(usize, bool, bool), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("persist tx begin failed: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("persist set_config failed: {e}"))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("persist role failed: {e}"))?;

    let mut persisted = 0usize;
    let source_tx_uuid = ensure_uuid("orb_chain_transaction", org_id, &job.source_tx.id);
    let mut last_message_uuid: Option<String> = None;
    let mut settled = false;
    let mut recoverable = false;
    let mut delivered_pending = false;

    for (pos, fact) in facts.iter().enumerate() {
        let pos_i32 = i32::try_from(pos).unwrap_or(0);
        match fact {
            RailFact::Source(chain_tx) => {
                let tx_uuid = ensure_uuid("orb_chain_transaction", org_id, &chain_tx.id);
                let tx_hash = normalize_hash64(&chain_tx.tx_hash, &tx_uuid);
                let blk_hash = normalize_hash64(&chain_tx.block_hash, &tx_hash);
                let height_i64 = chain_tx.height.parse::<i64>().unwrap_or(1).max(0);
                let fee_i64 = chain_tx.fee.parse::<i64>().unwrap_or(0).max(0);
                sqlx::query(
                    "INSERT INTO orb_chain_transaction (id, org_id, network, tx_hash, height, block_hash, result, fee_asset, fee, observed_at)
                     VALUES ($1::uuid, $2::uuid, $3, $4, $5::bigint::numeric(38,0), $6, $7, $8, $9::bigint::numeric(38,0), now())
                     ON CONFLICT (network, tx_hash) DO NOTHING",
                )
                .bind(&tx_uuid)
                .bind(org_id)
                .bind(network_str(&chain_tx.network))
                .bind(&tx_hash)
                .bind(height_i64)
                .bind(&blk_hash)
                .bind(outcome_str(&chain_tx.result))
                .bind(&chain_tx.fee_asset)
                .bind(fee_i64)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("insert orb_chain_transaction failed: {e}"))?;

                insert_inbox_event(
                    &mut tx,
                    org_id,
                    &chain_tx.network,
                    &format!("src:{}:{}", network_str(&chain_tx.network), tx_hash),
                    &blk_hash,
                    height_i64,
                    pos_i32,
                )
                .await?;
                persisted += 1;
            }
            RailFact::Message(msg, _meta) => {
                let msg_uuid = ensure_uuid("orb_provider_message", org_id, &msg.id);
                let message_key = normalize_hash64(&msg.message_key, &msg_uuid);
                let payload_hash = normalize_hash64(&msg.payload_hash, &message_key);
                sqlx::query(
                    "INSERT INTO orb_provider_message (id, org_id, intent_id, route, source_tx_id, message_key, payload_hash, outcome)
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::uuid, $6, $7, $8)
                     ON CONFLICT (route, message_key) DO UPDATE
                     SET outcome = EXCLUDED.outcome",
                )
                .bind(&msg_uuid)
                .bind(org_id)
                .bind(&job.intent_id)
                .bind(route_str(&msg.route))
                .bind(&source_tx_uuid)
                .bind(&message_key)
                .bind(&payload_hash)
                .bind(outcome_str(&msg.outcome))
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("upsert orb_provider_message failed: {e}"))?;
                if msg.outcome == Outcome::Confirmed {
                    delivered_pending = true;
                }
                last_message_uuid = Some(msg_uuid);
                persisted += 1;
            }
            RailFact::Credit(receipt) => {
                let msg_uuid = last_message_uuid.clone().unwrap_or_else(|| {
                    ensure_uuid("orb_provider_message", org_id, &receipt.message_id)
                });
                let dst_tx_uuid = ensure_uuid("orb_chain_transaction", org_id, &receipt.tx_id);
                let dst_hash = normalize_hash64(&receipt.tx_id, &dst_tx_uuid);
                let dst_blk = normalize_hash64("", &format!("dst-blk:{dst_hash}"));
                let dst_net = destination_network(&job.route);
                sqlx::query(
                    "INSERT INTO orb_chain_transaction (id, org_id, network, tx_hash, height, block_hash, result, fee_asset, fee, observed_at)
                     VALUES ($1::uuid, $2::uuid, $3, $4, 1::numeric(38,0), $5, 'CONFIRMED', $6, 0::numeric(38,0), now())
                     ON CONFLICT (network, tx_hash) DO NOTHING",
                )
                .bind(&dst_tx_uuid)
                .bind(org_id)
                .bind(network_str(&dst_net))
                .bind(&dst_hash)
                .bind(&dst_blk)
                .bind(default_fee_asset(&dst_net))
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("insert dst orb_chain_transaction failed: {e}"))?;

                let rcpt_uuid = ensure_uuid("orb_receipt", org_id, &receipt.id);
                let actual_str = receipt.actual.trim();
                let fee_str = receipt.fee.trim();
                if actual_str != "0" && !actual_str.is_empty() {
                    sqlx::query(
                        "INSERT INTO orb_receipt (id, org_id, intent_id, message_id, tx_id, asset, actual, fee, beneficiary, observed_at)
                         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid, $6, $7::numeric(38,0), $8::numeric(38,0), $9, now())
                         ON CONFLICT (intent_id) DO NOTHING",
                    )
                    .bind(&rcpt_uuid)
                    .bind(org_id)
                    .bind(&job.intent_id)
                    .bind(&msg_uuid)
                    .bind(&dst_tx_uuid)
                    .bind(&receipt.asset)
                    .bind(actual_str)
                    .bind(if fee_str.is_empty() { "0" } else { fee_str })
                    .bind(&receipt.beneficiary)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("insert orb_receipt failed: {e}"))?;
                }

                settled = true;
                persisted += 1;
            }
            RailFact::Dispute(inc) => {
                let inc_uuid = ensure_uuid("orb_incident", org_id, &inc.id);
                let ev_id = normalize_hash64(&inc.evidence_id, &inc_uuid);
                sqlx::query(
                    "INSERT INTO orb_incident (id, org_id, treasury_id, code, evidence_id, opened_at, closed)
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, now(), $6)
                     ON CONFLICT (id) DO NOTHING",
                )
                .bind(&inc_uuid)
                .bind(org_id)
                .bind(&job.treasury_id)
                .bind(&inc.code)
                .bind(&ev_id)
                .bind(inc.closed)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("insert orb_incident failed: {e}"))?;

                recoverable = true;
                settled = true;
                persisted += 1;
            }
        }
    }

    let next_status = if recoverable {
        Some("RECOVERABLE")
    } else if settled {
        Some("COMPLETED")
    } else if delivered_pending && matches!(job.intent_status.as_str(), "SUBMITTED" | "FINALIZED") {
        Some("PENDING")
    } else {
        None
    };

    if let Some(status) = next_status {
        if status != job.intent_status {
            sqlx::query(
                "UPDATE orb_intent
                 SET status = $3, revision = revision + 1
                 WHERE org_id = $1::uuid AND id = $2::uuid",
            )
            .bind(org_id)
            .bind(&job.intent_id)
            .bind(status)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("update orb_intent status failed: {e}"))?;
        }
    }

    let mut dead_lettered = false;
    if settled {
        sqlx::query(
            "UPDATE orb_outbox_job
             SET outcome = 'CONFIRMED', lease_until = now()
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job.job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("settle orb_outbox_job failed: {e}"))?;
    } else if job.attempts >= DAEMON_MAX_ATTEMPTS {
        sqlx::query(
            "UPDATE orb_outbox_job
             SET outcome = 'FAILED', lease_until = now()
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job.job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("dead-letter orb_outbox_job failed: {e}"))?;
        insert_dead_letter(
            &mut tx,
            org_id,
            &job.job_id,
            &job.topic,
            job.attempts,
            "OUTBOX_MAX_ATTEMPTS_UNSETTLED",
            "outbox job exhausted max attempts without terminal settlement fact",
        )
        .await?;
        dead_lettered = true;
    } else {
        let backoff_secs =
            i32::from(2i16.saturating_pow(u32::try_from(job.attempts.min(5)).unwrap_or(1))).min(60);
        sqlx::query(
            "UPDATE orb_outbox_job
             SET due_at = now() + ($3 * interval '1 second'),
                 lease_until = now()
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job.job_id)
        .bind(backoff_secs)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("requeue orb_outbox_job failed: {e}"))?;
    }

    tx.commit()
        .await
        .map_err(|e| format!("persist commit failed: {e}"))?;
    Ok((persisted, settled, dead_lettered))
}

async fn requeue_job_with_backoff(
    pool: &PgPool,
    org_id: &str,
    job_id: &str,
    topic: &str,
    attempts: i32,
    err_detail: &str,
) -> Result<bool, String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("requeue tx begin failed: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("requeue set_config failed: {e}"))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("requeue role failed: {e}"))?;
    let dead_lettered = if attempts >= DAEMON_MAX_ATTEMPTS {
        sqlx::query(
            "UPDATE orb_outbox_job
             SET outcome = 'FAILED',
                 lease_until = now()
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("dead-letter update failed: {e}"))?;
        insert_dead_letter(
            &mut tx,
            org_id,
            job_id,
            topic,
            attempts,
            "OUTBOX_OBSERVE_FAILED",
            err_detail,
        )
        .await?;
        true
    } else {
        let backoff_secs =
            i32::from(2i16.saturating_pow(u32::try_from(attempts.min(5)).unwrap_or(1))).min(60);
        sqlx::query(
            "UPDATE orb_outbox_job
             SET due_at = now() + ($3 * interval '1 second'),
                 lease_until = now()
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(job_id)
        .bind(backoff_secs)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("requeue update failed: {e}"))?;
        false
    };
    tx.commit()
        .await
        .map_err(|e| format!("requeue commit failed: {e}"))?;
    Ok(dead_lettered)
}

async fn insert_inbox_event(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    org_id: &str,
    network: &NetworkId,
    event_seed: &str,
    payload_seed: &str,
    height: i64,
    position: i32,
) -> Result<(), String> {
    let event_key = normalize_hash64("", event_seed);
    let payload_hash = normalize_hash64(payload_seed, event_seed);
    let inbox_id = deterministic_uuid("orb_inbox", &format!("{org_id}:{}", event_key));
    sqlx::query(
        "INSERT INTO orb_inbox (id, org_id, network, event_key, payload_hash, height, position, observed_at)
         VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::bigint::numeric(38,0), $7, now())
         ON CONFLICT (org_id, network, event_key) DO NOTHING",
    )
    .bind(&inbox_id)
    .bind(org_id)
    .bind(network_str(network))
    .bind(&event_key)
    .bind(&payload_hash)
    .bind(height.max(0))
    .bind(position.max(0))
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("insert orb_inbox failed: {e}"))?;
    Ok(())
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn parse_route_str(raw: &str) -> Option<RouteId> {
    match raw {
        "cctp-stellar-sepolia-usdc-v1" => Some(RouteId::CctpStellarSepoliaUsdcV1),
        "cctp-sepolia-stellar-usdc-v1" => Some(RouteId::CctpSepoliaStellarUsdcV1),
        "oft-stellar-sepolia-orblz-v1" => Some(RouteId::OftStellarSepoliaOrblzV1),
        "its-stellar-sepolia-orbax-v1" => Some(RouteId::ItsStellarSepoliaOrbaxV1),
        _ => None,
    }
}

fn route_str(route: &RouteId) -> &'static str {
    match route {
        RouteId::CctpStellarSepoliaUsdcV1 => "cctp-stellar-sepolia-usdc-v1",
        RouteId::CctpSepoliaStellarUsdcV1 => "cctp-sepolia-stellar-usdc-v1",
        RouteId::OftStellarSepoliaOrblzV1 => "oft-stellar-sepolia-orblz-v1",
        RouteId::ItsStellarSepoliaOrbaxV1 => "its-stellar-sepolia-orbax-v1",
    }
}

fn parse_network_str(raw: &str) -> NetworkId {
    if raw == "eip155:11155111" {
        NetworkId::Eip15511155111
    } else {
        NetworkId::StellarTestnet
    }
}

fn network_str(net: &NetworkId) -> &'static str {
    match net {
        NetworkId::StellarTestnet => "stellar:testnet",
        NetworkId::Eip15511155111 => "eip155:11155111",
    }
}

fn destination_network(route: &RouteId) -> NetworkId {
    match route {
        RouteId::CctpSepoliaStellarUsdcV1 => NetworkId::StellarTestnet,
        _ => NetworkId::Eip15511155111,
    }
}

fn default_fee_asset(net: &NetworkId) -> &'static str {
    match net {
        NetworkId::StellarTestnet => STELLAR_NATIVE_ASSET_ID,
        NetworkId::Eip15511155111 => SEPOLIA_NATIVE_ASSET_ID,
    }
}

fn outcome_str(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Pending => "PENDING",
        Outcome::Confirmed => "CONFIRMED",
        Outcome::Failed => "FAILED",
        Outcome::Unknown => "UNKNOWN",
    }
}

fn now_utc_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    crate::ingest::format_utc_rfc3339(secs)
}

fn ensure_uuid(domain: &str, org_id: &str, raw: &str) -> String {
    if is_uuid(raw) {
        raw.to_ascii_lowercase()
    } else {
        deterministic_uuid(domain, &format!("{org_id}:{raw}"))
    }
}

fn is_uuid(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() == 36
        && b[8] == b'-'
        && b[13] == b'-'
        && b[18] == b'-'
        && b[23] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| matches!(i, 8 | 13 | 18 | 23) || c.is_ascii_hexdigit())
}

fn deterministic_uuid(domain: &str, seed: &str) -> String {
    let digest = sha256_bytes(format!("{domain}:{seed}").as_bytes());
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13],
        b[14], b[15]
    )
}

fn normalize_hash64(raw: &str, fallback_seed: &str) -> String {
    let clean = raw.trim().trim_start_matches("0x").to_ascii_lowercase();
    if clean.len() == 64 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return format!("0x{clean}");
    }
    let digest = sha256_bytes(format!("orb:{fallback_seed}:{clean}").as_bytes());
    let mut out = String::with_capacity(66);
    out.push_str("0x");
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    let (chunks, _) = msg.as_chunks::<64>();
    for chunk in chunks {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_rail_server() -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let addr = listener.local_addr().expect("local_addr");
        let base = format!("http://127.0.0.1:{}", addr.port());

        let handle = tokio::spawn(async move {
            for _ in 0..16 {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let body = if first_line.contains("/v2/messages/27") {
                        json!({
                            "messages": [{
                                "status": "complete",
                                "attestation": format!("0x{}", "ab".repeat(65)),
                                "message": format!("0x{}", "01".repeat(64)),
                                "eventNonce": format!("0x{}", "11".repeat(32)),
                                "decodedMessage": {
                                    "mintRecipient": format!("0x{}3333333333333333333333333333333333333333", "00".repeat(12)),
                                    "decodedMessageBody": {
                                        "amount": "1000000",
                                        "maxFee": "5000"
                                    }
                                }
                            }]
                        })
                    } else if first_line.contains("/v1/messages/tx/") {
                        json!({
                            "guid": format!("0x{}", "22".repeat(32)),
                            "srcEid": 40600,
                            "dstEid": 40161,
                            "status": "INFLIGHT",
                            "payloadHash": format!("0x{}", "aa".repeat(32)),
                            "recipient": "0x3333333333333333333333333333333333333333",
                            "amountSd": 1000000u64,
                            "dstTxHash": format!("0x{}", "bb".repeat(32))
                        })
                    } else if first_line.contains("/gmp/searchGMP") {
                        json!({
                            "sourceChain": "stellar-2026-q1-2",
                            "destinationChain": "ethereum-sepolia",
                            "messageId": "msg-axl-1",
                            "status": "source_gateway_called",
                            "payloadHash": format!("0x{}", "aa".repeat(32)),
                            "tokenId": format!("0x{}", "11".repeat(32)),
                            "recipient": "0x3333333333333333333333333333333333333333",
                            "amount": "1000000"
                        })
                    } else if req.contains("getLatestLedger") {
                        json!({
                            "jsonrpc": "2.0",
                            "id": 1,
                            "result": {"sequence": 987654u64, "id": format!("0x{}", "55".repeat(32))}
                        })
                    } else if req.contains("eth_getBlockByNumber") {
                        json!({
                            "jsonrpc": "2.0",
                            "id": 2,
                            "result": {"number": "0x7270e0", "hash": format!("0x{}", "66".repeat(32))}
                        })
                    } else if req.contains("eth_getLogs") {
                        json!({"jsonrpc": "2.0", "id": 1, "result": []})
                    } else {
                        json!({"jsonrpc": "2.0", "id": 1, "result": null})
                    };
                    let body_str = body.to_string();
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body_str.len(),
                        body_str
                    );
                    let _ = stream.write_all(reply.as_bytes()).await;
                });
            }
        });

        (base, handle)
    }

    #[test]
    fn parse_daemon_args_and_hash_helpers_work() {
        std::env::set_var(
            "ORBITRA_DATABASE_URL",
            "postgres://orbitra:orbitra@127.0.0.1:5432/orbitra",
        );
        let args = vec![
            "--org".to_owned(),
            "00000000-0000-4000-8000-000000000001".to_owned(),
            "--poll-secs".to_owned(),
            "2".to_owned(),
            "--worker-id".to_owned(),
            "daemon-test".to_owned(),
            "--once".to_owned(),
        ];
        let cfg = DaemonConfig::from_env_and_args(&args).expect("parse config");
        assert!(cfg.once);
        assert_eq!(cfg.poll_secs, 2);
        assert_eq!(cfg.worker_id, "daemon-test");
        assert_eq!(
            cfg.org_ids,
            vec!["00000000-0000-4000-8000-000000000001".to_owned()]
        );
        let id_a = ensure_uuid("t", &cfg.org_ids[0], "cctp-msg-0x11");
        let id_b = ensure_uuid("t", &cfg.org_ids[0], "cctp-msg-0x11");
        assert_eq!(id_a, id_b);
        assert!(is_uuid(&id_a));
    }

    #[tokio::test]
    async fn daemon_multi_rail_observer_and_tip_poller_dispatches_all_rails() {
        let (base, handle) = spawn_mock_rail_server().await;
        let cfg = DaemonConfig {
            database_url: "postgres://orbitra:orbitra@127.0.0.1:5432/orbitra".to_owned(),
            discovery_database_url: None,
            org_ids: vec!["00000000-0000-4000-8000-000000000001".to_owned()],
            worker_id: "daemon-test".to_owned(),
            poll_secs: 1,
            once: true,
            soroban_rpc_url: base.clone(),
            sepolia_rpc_url: base.clone(),
            iris_base_url: base.clone(),
            lz_scan_base_url: base.clone(),
            axelarscan_base_url: base.clone(),
            vault_evm: DEFAULT_LOCAL_VAULT_EVM,
            reference_deposit_evm: DEFAULT_REFERENCE_DEPOSIT_EVM,
            lz_oft_contract: "CDAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAF7D".to_owned(),
            lz_stellar_endpoint: DEFAULT_LZ_ENDPOINT_STELLAR.to_owned(),
            axelar_its_gateway: DEFAULT_AXELAR_ITS_STELLAR.to_owned(),
            axelar_token_id: [0x11; 32],
            request_timeout: Duration::from_secs(3),
        };
        let http = reqwest::Client::new();
        let (tips, tip_failures) = cfg.poll_chain_tips_with_status(&http).await;
        assert!(tip_failures.is_empty(), "unexpected tip failures: {tip_failures:?}");
        assert_eq!(tips.len(), 2);
        assert_eq!(tips[0].height, 987_654);
        assert_eq!(tips[0].finalized_height, Some(987_654));
        assert_eq!(tips[1].height, 7_500_000);
        assert_eq!(tips[1].finalized_height, Some(7_500_000));

        let src_tx = ChainTransaction {
            id: "00000000-0000-4000-8000-000000000099".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            network: NetworkId::StellarTestnet,
            tx_hash: format!("0x{}", "aa".repeat(32)),
            height: "987654".to_owned(),
            block_hash: format!("0x{}", "55".repeat(32)),
            result: Outcome::Confirmed,
            fee_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
            fee: "100".to_owned(),
            observed_at: "2026-12-18T00:00:00Z".to_owned(),
        };

        let cctp_facts = cfg
            .observe_transaction(&RouteId::CctpStellarSepoliaUsdcV1, &src_tx)
            .await
            .expect("cctp observe");
        assert!(cctp_facts
            .iter()
            .any(|f| matches!(f, RailFact::Message(_, _))));

        let oft_facts = cfg
            .observe_transaction(&RouteId::OftStellarSepoliaOrblzV1, &src_tx)
            .await
            .expect("oft observe");
        assert!(oft_facts
            .iter()
            .any(|f| matches!(f, RailFact::Message(_, _))));

        let its_facts = cfg
            .observe_transaction(&RouteId::ItsStellarSepoliaOrbaxV1, &src_tx)
            .await
            .expect("its observe");
        assert!(its_facts
            .iter()
            .any(|f| matches!(f, RailFact::Message(_, _))));

        handle.abort();
    }

    #[test]
    fn redact_error_detail_strips_secrets_and_caps_length() {
        let raw = "connect postgres://user:pass@127.0.0.1/db Bearer abc.def token=xyz secret=123 password=pw ok";
        let out = redact_error_detail(raw);
        assert!(!out.contains("pass@"));
        assert!(!out.contains("abc.def"));
        assert!(!out.contains("xyz"));
        assert!(!out.contains("pw"));
        assert!(out.contains("[REDACTED]"));
        assert!(out.contains("ok"));

        let long = "x".repeat(2000);
        assert_eq!(redact_error_detail(&long).len(), 1024);
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_w4b_checkpoint_gap_failures_and_dead_letter() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgIndexerStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("apply migrations");

        let org_id = "00000000-0000-4000-8000-0000000000d1";
        let job_id = "00000000-0000-4000-8000-0000000000d2";
        sqlx::query(
            "INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, 'W4B Test Org', '2026-12-19T00:00:00Z') ON CONFLICT (id) DO NOTHING",
        )
        .bind(org_id)
        .execute(pg.pool())
        .await
        .expect("insert org");

        let tip_ok = ChainTip {
            network: NetworkId::StellarTestnet,
            stream: "soroban-ledger".to_owned(),
            height: 100,
            finalized_height: Some(100),
            block_hash: format!("0x{}", "11".repeat(32)),
            cursor: "ledger:100".to_owned(),
        };
        upsert_org_checkpoints(pg.pool(), org_id, &[tip_ok])
            .await
            .expect("upsert tip 100");

        let fail = TipFailure {
            network: NetworkId::StellarTestnet,
            stream: "soroban-ledger".to_owned(),
            error_code: "RPC_TIMEOUT".to_owned(),
        };
        for _ in 0..3 {
            record_checkpoint_failures(pg.pool(), org_id, std::slice::from_ref(&fail))
                .await
                .expect("record failure");
        }

        let mut tx = pg.pool().begin().await.expect("begin read tx");
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx)
            .await
            .unwrap();
        let row = sqlx::query(
            "SELECT finalized_height::text, cursor_gap_detected, consecutive_failures, last_error_code \
             FROM orb_indexer_checkpoint WHERE org_id = $1::uuid AND stream = 'soroban-ledger'",
        )
        .bind(org_id)
        .fetch_one(&mut *tx)
        .await
        .expect("read checkpoint");
        assert_eq!(row.get::<Option<String>, _>(0).as_deref(), Some("100"));
        assert!(row.get::<bool, _>(1));
        assert_eq!(row.get::<i32, _>(2), 3);
        assert_eq!(row.get::<Option<String>, _>(3).as_deref(), Some("RPC_TIMEOUT"));
        tx.commit().await.unwrap();

        let dlq = requeue_job_with_backoff(
            pg.pool(),
            org_id,
            job_id,
            "observe",
            DAEMON_MAX_ATTEMPTS,
            "upstream postgres://secret@host failed",
        )
        .await
        .expect("dead letter");
        assert!(dlq);

        let mut tx2 = pg.pool().begin().await.expect("begin dlq read tx");
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx2)
            .await
            .unwrap();
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx2)
            .await
            .unwrap();
        let detail: String = sqlx::query_scalar(
            "SELECT redacted_detail FROM orb_dead_letter WHERE org_id = $1::uuid AND job_id = $2::uuid",
        )
        .bind(org_id)
        .bind(job_id)
        .fetch_one(&mut *tx2)
        .await
        .expect("read dlq row");
        assert!(!detail.contains("secret"));
        assert!(detail.contains("[REDACTED]"));
        tx2.commit().await.unwrap();

        let tip_recover = ChainTip {
            network: NetworkId::StellarTestnet,
            stream: "soroban-ledger".to_owned(),
            height: 101,
            finalized_height: Some(101),
            block_hash: format!("0x{}", "22".repeat(32)),
            cursor: "ledger:101".to_owned(),
        };
        upsert_org_checkpoints(pg.pool(), org_id, &[tip_recover])
            .await
            .expect("recover tip 101");
        let mut tx3 = pg.pool().begin().await.expect("begin recover read tx");
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx3)
            .await
            .unwrap();
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx3)
            .await
            .unwrap();
        let rec_row = sqlx::query(
            "SELECT cursor_gap_detected, consecutive_failures, last_error_code, finalized_height::text \
             FROM orb_indexer_checkpoint WHERE org_id = $1::uuid AND stream = 'soroban-ledger'",
        )
        .bind(org_id)
        .fetch_one(&mut *tx3)
        .await
        .expect("read recovered checkpoint");
        assert!(!rec_row.get::<bool, _>(0));
        assert_eq!(rec_row.get::<i32, _>(1), 0);
        assert!(rec_row.get::<Option<String>, _>(2).is_none());
        assert_eq!(rec_row.get::<Option<String>, _>(3).as_deref(), Some("101"));
        tx3.commit().await.unwrap();

        // AUD-003/AUD-004: ApproveFunding finality records APPLIED without pausing treasury
        // or crediting balance; LEGACY_QUARANTINED fails closed without mutation.
        let tr_id = "00000000-0000-4000-8000-0000000000a1";
        let prep_fund_id = "00000000-0000-4000-8000-0000000000a2";
        let job_fund_id = "00000000-0000-4000-8000-0000000000a3";
        let prep_quar_id = "00000000-0000-4000-8000-0000000000a4";
        let job_quar_id = "00000000-0000-4000-8000-0000000000a5";
        let mut tx4 = pg.pool().begin().await.expect("begin prep seed tx");
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx4)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) \
             VALUES ($1::uuid, $2::uuid, 'FundT', 'CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ', $3, false, now()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(tr_id)
        .bind(org_id)
        .bind(format!("0x{}", "55".repeat(32)))
        .execute(&mut *tx4)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO orb_preparation \
             (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, action_payload, projection_state) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $3::uuid, 'APPROVE', 'GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5', 'stellar:testnet', $4, $5, $6, now() + interval '1 hour', $7, true, 'SUBMITTED', 'APPROVE_FUNDING', $8::jsonb, 'UNAPPLIED') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(prep_fund_id)
        .bind(org_id)
        .bind(tr_id)
        .bind(format!("0x{}", "61".repeat(32)))
        .bind(&[0x61u8; 32][..])
        .bind(b"XDR".as_slice())
        .bind(format!("0x{}", "71".repeat(32)))
        .bind(serde_json::json!({ "kind": "APPROVE_FUNDING", "treasury_id": tr_id }).to_string())
        .execute(&mut *tx4)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) \
             VALUES ($1::uuid, $2::uuid, 'orbitra.preparation.observe.v1', $3, $4::uuid, now(), now(), 0, 'PENDING') \
             ON CONFLICT (org_id, dedup) DO NOTHING",
        )
        .bind(job_fund_id)
        .bind(org_id)
        .bind(format!("0x{}", "81".repeat(32)))
        .bind(prep_fund_id)
        .execute(&mut *tx4)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO orb_preparation \
             (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, projection_state) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $3::uuid, 'APPROVE', 'GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5', 'stellar:testnet', $4, $5, $6, now() + interval '1 hour', $7, true, 'SUBMITTED', 'LEGACY_QUARANTINED', 'QUARANTINED') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(prep_quar_id)
        .bind(org_id)
        .bind(tr_id)
        .bind(format!("0x{}", "62".repeat(32)))
        .bind(&[0x62u8; 32][..])
        .bind(b"OLD".as_slice())
        .bind(format!("0x{}", "72".repeat(32)))
        .execute(&mut *tx4)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) \
             VALUES ($1::uuid, $2::uuid, 'orbitra.preparation.observe.v1', $3, $4::uuid, now(), now(), 0, 'PENDING') \
             ON CONFLICT (org_id, dedup) DO NOTHING",
        )
        .bind(job_quar_id)
        .bind(org_id)
        .bind(format!("0x{}", "82".repeat(32)))
        .bind(prep_quar_id)
        .execute(&mut *tx4)
        .await
        .unwrap();
        tx4.commit().await.unwrap();

        let fund_job = LeasedPreparationJob {
            job_id: job_fund_id.to_owned(),
            prep_id: prep_fund_id.to_owned(),
            tx_hash: format!("0x{}", "71".repeat(32)),
            action_kind: "APPROVE_FUNDING".to_owned(),
            action_payload: Some(serde_json::json!({ "kind": "APPROVE_FUNDING", "treasury_id": tr_id })),
            projection_state: "UNAPPLIED".to_owned(),
            attempts: 1,
        };
        assert!(apply_preparation_finality_tx(pg.pool(), org_id, &fund_job)
            .await
            .expect("apply approve funding"));

        let quar_job = LeasedPreparationJob {
            job_id: job_quar_id.to_owned(),
            prep_id: prep_quar_id.to_owned(),
            tx_hash: format!("0x{}", "72".repeat(32)),
            action_kind: "LEGACY_QUARANTINED".to_owned(),
            action_payload: None,
            projection_state: "QUARANTINED".to_owned(),
            attempts: 1,
        };
        assert!(!apply_preparation_finality_tx(pg.pool(), org_id, &quar_job)
            .await
            .expect("skip quarantined"));

        let mut tx5 = pg.pool().begin().await.expect("begin assert tx");
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx5)
            .await
            .unwrap();
        let paused: bool = sqlx::query_scalar(
            "SELECT paused FROM orb_treasury WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(tr_id)
        .fetch_one(&mut *tx5)
        .await
        .unwrap();
        let proj: String = sqlx::query_scalar(
            "SELECT projection_state FROM orb_preparation WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(prep_fund_id)
        .fetch_one(&mut *tx5)
        .await
        .unwrap();
        let quar_outcome: String = sqlx::query_scalar(
            "SELECT outcome FROM orb_outbox_job WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(job_quar_id)
        .fetch_one(&mut *tx5)
        .await
        .unwrap();
        let ledger_cnt: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM orb_ledger_entry WHERE org_id = $1::uuid AND treasury_id = $2::uuid",
        )
        .bind(org_id)
        .bind(tr_id)
        .fetch_one(&mut *tx5)
        .await
        .unwrap();
        assert!(!paused);
        assert_eq!(proj, "APPLIED");
        assert_eq!(quar_outcome, "FAILED");
        assert_eq!(ledger_cnt, 0);
        tx5.commit().await.unwrap();

        let discovered = discover_active_org_ids(
            pg.pool(),
            &["11111111-1111-4111-8111-111111111111".to_owned()],
        )
        .await;
        assert!(discovered.iter().any(|id| id == org_id));
        assert!(discovered
            .iter()
            .any(|id| id == "11111111-1111-4111-8111-111111111111"));
        assert!(!discovered.iter().any(|id| id == BOOTSTRAP_SENTINEL_ORG_ID));
    }

    #[test]
    fn merge_active_org_ids_dedups_and_excludes_bootstrap_sentinel() {
        let fallback = vec![
            "11111111-1111-4111-8111-111111111111".to_owned(),
            " ".to_owned(),
        ];
        let discovered = vec![
            BOOTSTRAP_SENTINEL_ORG_ID.to_owned(),
            "11111111-1111-4111-8111-111111111111".to_owned(),
            "b3e2593b-545c-46b5-b208-4b0aacb5fad3".to_owned(),
            "b3e2593b-545c-46b5-b208-4b0aacb5fad3".to_owned(),
        ];
        let merged = merge_active_org_ids(&fallback, &discovered);
        assert_eq!(
            merged,
            vec![
                "11111111-1111-4111-8111-111111111111".to_owned(),
                "b3e2593b-545c-46b5-b208-4b0aacb5fad3".to_owned(),
            ]
        );
    }
}
