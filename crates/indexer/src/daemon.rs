use orbitra_rail_axelar::command::{hex_encode_prefixed, parse_hex32 as axelar_parse_hex32};
use orbitra_rail_axelar::registration::ManagerVerificationReport;
use orbitra_rail_axelar::rpc::{AxelarRpcConfig, LiveItsRail, DEFAULT_AXELARSCAN_TESTNET_URL};
use orbitra_rail_cctp::message::{
    decode_stellar_strkey, parse_evm_address_hex, StellarAddressKind, SEPOLIA_NATIVE_ASSET_ID,
    STELLAR_NATIVE_ASSET_ID,
};
use orbitra_rail_cctp::message::{
    decode_v2, hex_decode_prefixed, stellar_forwarder_b32, C1InboundHook, SEPOLIA_TRANSMITTER,
    SEPOLIA_USDC_ASSET_ID, SEPOLIA_USDC_ERC20, STELLAR_FORWARDER, STELLAR_TESTNET_DOMAIN,
    STELLAR_USDC_ASSET_ID, STELLAR_USDC_SAC,
};
use orbitra_rail_cctp::rpc::{
    CctpRpcConfig, ExpectedBurn, LiveCircleRail, PreBurn, DEFAULT_IRIS_SANDBOX_URL,
    DEFAULT_SOROBAN_TESTNET_RPC,
};
use orbitra_rail_common::{
    ChainTransaction, Incident, NetworkId, Outcome, ProviderMessage, RailFact, Receipt, RouteId,
};
use orbitra_rail_layerzero::packet::SEPOLIA_EID;
use orbitra_rail_layerzero::rpc::{LayerZeroRpcConfig, LiveOftRail, DEFAULT_LZ_SCAN_SANDBOX_URL};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Postgres, Row, Transaction};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use stellar_xdr::curr::{
    FeeBumpTransactionInnerTx, HostFunction, LedgerEntryData, Limits, MuxedAccount, Operation,
    OperationBody, Preconditions, ReadXdr, ScAddress, SorobanAuthorizedFunction,
    SorobanAuthorizedInvocation, Transaction as XdrTransaction, TransactionEnvelope,
    TransactionExt, TransactionMeta, TransactionResult, TransactionResultResult,
    TransactionSignaturePayload, TransactionSignaturePayloadTaggedTransaction, WriteXdr,
};

const DEFAULT_POLL_SECS: u64 = 5;
const DEFAULT_WORKER_ID: &str = "orbitra-indexer-daemon";
/// Cadence for a job whose delivery deadline passed without a verdict.
const UNRESOLVED_RETRY_SECS: i32 = 60;
/// Intent states in which a dispatched transfer still waits for its receipt.
const LIVE_INTENT_STATUSES: &[&str] = &["FINALIZED", "PENDING", "DELAYED", "DELIVERED"];
const CONSECUTIVE_FAILURE_GAP_THRESHOLD: i32 = 3;
const MAX_SEPOLIA_REORG_SLACK: i64 = 5;
/// Ledgers close every ~5s, so consecutive tip polls always skip a few. Only a stall (~10 min) is a gap.
const STELLAR_TIP_GAP_LEDGERS: u64 = 120;
/// OrbitraVault `Rejected`, `Applied` and `Reclaimed` event topics.
const VAULT_REJECTED_TOPIC: &str =
    "0xbcdd031beb4d8df3ac31d5205baae4e1228d63c44ddbb23c33f4f1fdb861df65";
const VAULT_APPLIED_TOPIC: &str =
    "0xe27804ca91b5da587e9bc7657e253f6f6ead8a7a91d49ee97a4984bbbfdf2625";
const VAULT_RECLAIMED_TOPIC: &str =
    "0x15d3ff426f736ded7ea73283575f6dc42d6d4247faaa84108c3526511ddebbb7";
/// Widest block range per `eth_getLogs`; public Sepolia providers refuse wider ones.
const LOG_PAGE_BLOCKS: u64 = 10_000;
/// Re-read a balance after this long: readers refuse one older than 60s.
const BALANCE_REFRESH_SECS: i32 = 30;
const ZERO_HASH64: &str = "0x0000000000000000000000000000000000000000000000000000000000000000";
const BOOTSTRAP_SENTINEL_ORG_ID: &str = "00000000-0000-4000-8000-000000000000";
const MAX_DISCOVERED_ORGS: i64 = 4096;
const DISCOVERY_PAGE_SIZE: i64 = 256;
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
    /// Zero = unset: a CCTP mint is never credited. Same for `reference_deposit_evm`.
    pub vault_evm: [u8; 20],
    pub reference_deposit_evm: [u8; 20],
    pub lz_oft_contract: String,
    pub lz_stellar_endpoint: String,
    pub axelar_its_gateway: String,
    pub axelar_token_id: [u8; 32],
    /// Empty = unset: strict LayerZero observe stays UNKNOWN.
    pub lz_sepolia_oft: String,
    pub axelar_epoch: [u8; 32],
    /// None = unset: strict Axelar observe stays UNKNOWN.
    pub axelar_registration: Option<ManagerVerificationReport>,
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

        let lz_oft_contract = env_non_empty("ORBITRA_LZ_OFT_CONTRACT").unwrap_or_default();
        let lz_stellar_endpoint = env_non_empty("ORBITRA_LZ_ENDPOINT")
            .unwrap_or_else(|| DEFAULT_LZ_ENDPOINT_STELLAR.to_owned());
        let axelar_its_gateway = env_non_empty("ORBITRA_AXELAR_ITS_CONTRACT")
            .unwrap_or_else(|| DEFAULT_AXELAR_ITS_STELLAR.to_owned());
        let axelar_token_id = env_non_empty("ORBITRA_AXELAR_TOKEN_ID")
            .and_then(|v| axelar_parse_hex32(&v).ok())
            .unwrap_or([0u8; 32]);
        let strict = parse_strict_rail_env(&env_non_empty, axelar_token_id)?;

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
            vault_evm: strict.vault_evm,
            reference_deposit_evm: strict.reference_deposit_evm,
            lz_oft_contract,
            lz_stellar_endpoint,
            axelar_its_gateway,
            axelar_token_id,
            lz_sepolia_oft: strict.lz_sepolia_oft,
            axelar_epoch: strict.axelar_epoch,
            axelar_registration: strict.axelar_registration,
            request_timeout: Duration::from_secs(5),
        })
    }

    fn lz_rpc_config(&self, org_id: &str) -> LayerZeroRpcConfig {
        LayerZeroRpcConfig {
            lz_scan_base_url: self.lz_scan_base_url.clone(),
            soroban_rpc_url: self.soroban_rpc_url.clone(),
            sepolia_rpc_url: self.sepolia_rpc_url.clone(),
            timeout: self.request_timeout,
            retry_delays: vec![Duration::from_millis(150)],
            oft_contract: self.lz_oft_contract.clone(),
            sepolia_oft: self.lz_sepolia_oft.clone(),
            stellar_endpoint: self.lz_stellar_endpoint.clone(),
            dst_eid: SEPOLIA_EID,
            org_id: org_id.to_owned(),
            policy_native_cap: 5_000_000,
        }
    }

    fn axelar_rpc_config(&self, org_id: &str) -> AxelarRpcConfig {
        AxelarRpcConfig {
            axelarscan_base_url: self.axelarscan_base_url.clone(),
            soroban_rpc_url: self.soroban_rpc_url.clone(),
            sepolia_rpc_url: self.sepolia_rpc_url.clone(),
            timeout: self.request_timeout,
            retry_delays: vec![Duration::from_millis(150)],
            its_gateway: self.axelar_its_gateway.clone(),
            registration: self.axelar_registration.clone(),
            epoch: self.axelar_epoch,
            token_id: self.axelar_token_id,
            org_id: org_id.to_owned(),
            policy_native_cap: 5_000_000,
        }
    }

    /// This config with the vault and reference deposit of the treasury's own CCTP rail; the
    /// configured pair stays only where the chain names none. `Err` = chain unreadable, so wait.
    async fn for_treasury(&self, contract: &str) -> Result<DaemonConfig, String> {
        let mut cfg = self.clone();
        let found = orbitra_rail_cctp::rpc::treasury_vault(
            &cfg.soroban_rpc_url,
            contract,
            cfg.request_timeout,
        )
        .await?;
        if let Some((vault, deposit)) = found {
            cfg.vault_evm = vault;
            cfg.reference_deposit_evm = deposit;
        }
        Ok(cfg)
    }

    /// With a pool, a CCTP burn observation loads its durable pre-burn evidence first; without one
    /// (or with no row) the rail has no evidence and stays Pending. `burn` is what the stored intent
    /// dispatched; without it an outbound CCTP mint also stays Pending.
    pub async fn observe_transaction(
        &self,
        pool: Option<&PgPool>,
        route: &RouteId,
        tx: &ChainTransaction,
        burn: Option<ExpectedBurn>,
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
                if let (Some(pool), RouteId::CctpStellarSepoliaUsdcV1) = (pool, route) {
                    if let Some(ev) = load_pre_burn_evidence(pool, tx).await? {
                        rail.load_pre_burn(&tx.id, ev);
                    }
                }
                if let Some(burn) = burn {
                    rail.expect_burn(&tx.id, burn);
                }
                rail.observe_live(tx).await
            }
            RouteId::OftStellarSepoliaOrblzV1 => {
                let rail = LiveOftRail::new(self.lz_rpc_config(&tx.org_id))?;
                let facts = rail.observe_live(tx).await?;
                self.check_dispatched_guid(tx, &facts).await?;
                Ok(facts)
            }
            RouteId::ItsStellarSepoliaOrbaxV1 => {
                let rail = LiveItsRail::new(self.axelar_rpc_config(&tx.org_id))?;
                rail.observe_live(tx).await
            }
        }
    }

    /// A LayerZero message must carry the GUID the rail emitted in the source transaction: Scan's
    /// word for which message a transaction sent is not enough.
    /// shortcut: past the RPC's retention (about 7 days) the event is gone and Scan's link is
    /// accepted; store the GUID with the source proof if a first observation can be that late.
    async fn check_dispatched_guid(
        &self,
        tx: &ChainTransaction,
        facts: &[RailFact],
    ) -> Result<(), String> {
        let Some(claimed) = facts.iter().find_map(|f| match f {
            RailFact::Message(m, _) => Some(m.message_key.as_str()),
            _ => None,
        }) else {
            return Ok(());
        };
        let res = soroban_result(
            &reqwest::Client::new(),
            self,
            "getTransaction",
            json!({"hash": tx.tx_hash.trim_start_matches("0x")}),
        )
        .await?;
        match res.get("status").and_then(Value::as_str) {
            Some("NOT_FOUND") => return Ok(()),
            Some("SUCCESS") => {}
            other => return Err(format!("source transaction status {other:?}")),
        }
        use stellar_xdr::curr::ScVal;
        let meta = result_meta(&res)?;
        let rail = decode_stellar_contract_id(&self.lz_oft_contract)
            .ok_or("LayerZero rail contract is not an address")?;
        let guid = match orb1_events(&meta, &rail, "OftDispatched")?.as_slice() {
            [ScVal::Map(Some(map))] => map.iter().find_map(|e| match (&e.key, &e.val) {
                (ScVal::Symbol(k), ScVal::Bytes(b)) if k.0.as_slice() == b"guid" => {
                    <[u8; 32]>::try_from(b.as_slice()).ok()
                }
                _ => None,
            }),
            _ => None,
        }
        .ok_or("source transaction has no single OftDispatched from the LayerZero rail")?;
        if !claimed.eq_ignore_ascii_case(&hex_encode_prefixed(&guid)) {
            return Err("LayerZero message is not the one this transaction dispatched".to_owned());
        }
        Ok(())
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
struct JobLease {
    org_id: String,
    job_id: String,
    topic: String,
    /// Value written by this lease; a later lease writes a higher one.
    attempts: i32,
    /// The delivery deadline has passed.
    overdue: bool,
}

/// A leased job with what the stored intent says must have been sent and received.
#[derive(Clone, Debug)]
struct LeasedJob {
    lease: JobLease,
    intent_id: String,
    treasury_id: String,
    intent_status: String,
    digest: String,
    /// Treasury contract address.
    contract: String,
    /// 7-decimal Stellar units.
    gross: i128,
    beneficiary: String,
    action: String,
    destination_asset: String,
    route: RouteId,
    source_tx: ChainTransaction,
}

impl LeasedJob {
    fn delivery_state(&self) -> &'static str {
        if self.intent_status == "DELAYED" {
            "DELAYED"
        } else {
            "PENDING"
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrgDiscoveryStatus {
    pub ok: bool,
    pub discovered_count: usize,
    pub truncated: bool,
    pub error: Option<String>,
}

impl Default for OrgDiscoveryStatus {
    fn default() -> Self {
        Self {
            ok: true,
            discovered_count: 0,
            truncated: false,
            error: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DaemonCycleReport {
    pub orgs_polled: usize,
    pub orgs_failed: usize,
    pub checkpoints_upserted: usize,
    pub checkpoint_failures: usize,
    pub jobs_leased: usize,
    pub facts_persisted: usize,
    pub jobs_settled: usize,
    pub jobs_requeued: usize,
    pub dead_lettered: usize,
    pub rewinds: usize,
    /// Inclusive Stellar ledger ranges (stream, from, to) that need a rescan after a cursor gap.
    pub rescan_ranges: Vec<(String, u64, u64)>,
    pub discovery_status: OrgDiscoveryStatus,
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
            if report.orgs_failed > 0 {
                return Err(format!(
                    "{} organization cycle(s) failed",
                    report.orgs_failed
                ));
            }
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

#[cfg(test)]
async fn discover_active_org_ids(admin_pool: &PgPool, fallback: &[String]) -> Vec<String> {
    let (ids, _) = discover_active_org_ids_paged(
        admin_pool,
        fallback,
        DISCOVERY_PAGE_SIZE,
        MAX_DISCOVERED_ORGS,
    )
    .await;
    ids
}

async fn discover_active_org_ids_paged(
    admin_pool: &PgPool,
    fallback: &[String],
    page_size: i64,
    max_orgs: i64,
) -> (Vec<String>, OrgDiscoveryStatus) {
    let page_limit = page_size.clamp(1, 1024);
    let total_cap = max_orgs.max(1) as usize;
    let mut discovered: Vec<String> = Vec::new();
    let mut cursor_created_at: Option<String> = None;
    let mut cursor_id: Option<String> = None;
    let mut truncated = false;

    loop {
        if discovered.len() >= total_cap {
            // Check whether one more row exists beyond total_cap.
            let probe = sqlx::query_scalar::<_, String>(
                "SELECT id::text FROM orb_organization \
                 WHERE id <> $1::uuid \
                   AND ($2::text IS NULL OR created_at > $2::timestamptz OR (created_at = $2::timestamptz AND id > $3::uuid)) \
                 ORDER BY created_at ASC, id ASC \
                 LIMIT 1",
            )
            .bind(BOOTSTRAP_SENTINEL_ORG_ID)
            .bind(cursor_created_at.as_deref())
            .bind(cursor_id.as_deref())
            .fetch_optional(admin_pool)
            .await;
            match probe {
                Ok(Some(_)) => truncated = true,
                Ok(None) => {}
                Err(err) => {
                    let msg = redact_error_detail(&err.to_string());
                    eprintln!("orbitra-indexer org discovery probe failed err={msg}");
                    return (
                        merge_active_org_ids(fallback, &discovered),
                        OrgDiscoveryStatus {
                            ok: false,
                            discovered_count: discovered.len(),
                            truncated: false,
                            error: Some(msg),
                        },
                    );
                }
            }
            break;
        }

        let remaining = (total_cap - discovered.len()) as i64;
        let fetch_limit = page_limit.min(remaining);
        let res = sqlx::query(
            "SELECT id::text AS id, \
                    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS cursor_ts \
             FROM orb_organization \
             WHERE id <> $1::uuid \
               AND ($2::text IS NULL OR created_at > $2::timestamptz OR (created_at = $2::timestamptz AND id > $3::uuid)) \
             ORDER BY created_at ASC, id ASC \
             LIMIT $4",
        )
        .bind(BOOTSTRAP_SENTINEL_ORG_ID)
        .bind(cursor_created_at.as_deref())
        .bind(cursor_id.as_deref())
        .bind(fetch_limit)
        .fetch_all(admin_pool)
        .await;

        match res {
            Ok(rows) => {
                if rows.is_empty() {
                    break;
                }
                let batch_len = rows.len() as i64;
                for row in rows {
                    let id: String = row.get("id");
                    let cursor_ts: String = row.get("cursor_ts");
                    cursor_id = Some(id.clone());
                    cursor_created_at = Some(cursor_ts);
                    discovered.push(id);
                }
                if batch_len < fetch_limit {
                    break;
                }
            }
            Err(err) => {
                let msg = redact_error_detail(&err.to_string());
                eprintln!(
                    "orbitra-indexer org discovery query failed; using static ORBITRA_ORG_ID err={msg}"
                );
                return (
                    merge_active_org_ids(fallback, &discovered),
                    OrgDiscoveryStatus {
                        ok: false,
                        discovered_count: discovered.len(),
                        truncated: false,
                        error: Some(msg),
                    },
                );
            }
        }
    }

    if truncated {
        eprintln!(
            "orbitra-indexer DEGRADED: org discovery truncated at cap={total_cap}; additional organizations wait for explicit ORBITRA_ORG_ID"
        );
    }

    let status = OrgDiscoveryStatus {
        ok: true,
        discovered_count: discovered.len(),
        truncated,
        error: None,
    };
    (merge_active_org_ids(fallback, &discovered), status)
}

pub async fn run_sync_cycle_with_discovery(
    pool: &PgPool,
    discovery_pool: Option<&PgPool>,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
) -> Result<DaemonCycleReport, String> {
    let mut report = DaemonCycleReport::default();
    let (org_ids, discovery_status) = match discovery_pool {
        Some(admin_pool) => {
            discover_active_org_ids_paged(
                admin_pool,
                &cfg.org_ids,
                DISCOVERY_PAGE_SIZE,
                MAX_DISCOVERED_ORGS,
            )
            .await
        }
        None => (
            merge_active_org_ids(&cfg.org_ids, &[]),
            OrgDiscoveryStatus::default(),
        ),
    };
    report.orgs_polled = org_ids.len();
    report.discovery_status = discovery_status;
    let (tips, tip_failures) = cfg.poll_chain_tips_with_status(http).await;

    for org_id in &org_ids {
        // One organization's failure must not stop the others.
        if let Err(e) = sync_org(pool, http, cfg, org_id, &tips, &tip_failures, &mut report).await {
            report.orgs_failed += 1;
            eprintln!(
                "orbitra-indexer org cycle failed org={org_id} err={}",
                redact_error_detail(&e)
            );
        }
    }

    Ok(report)
}

async fn sync_org(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
    tips: &[ChainTip],
    tip_failures: &[TipFailure],
    report: &mut DaemonCycleReport,
) -> Result<(), String> {
    let (rewinds, gaps) = reconcile_org_checkpoints(pool, cfg, org_id, tips).await?;
    report.rewinds += rewinds;
    upsert_org_checkpoints(pool, org_id, tips).await?;
    mark_cursor_gaps(pool, org_id, &gaps).await?;
    report
        .rescan_ranges
        .extend(gaps.iter().map(|g| (g.stream.clone(), g.from, g.to)));
    report.checkpoints_upserted += tips.len();
    record_checkpoint_failures(pool, org_id, tip_failures).await?;
    report.checkpoint_failures += tip_failures.len();

    let (jobs, unresolved) = lease_due_jobs(pool, org_id).await?;
    report.jobs_leased += jobs.len();
    report.dead_lettered += unresolved;

    for mut job in jobs {
        let result = run_observe_job(pool, http, cfg, &mut job).await;
        if let Ok((persisted, settled)) = result {
            report.facts_persisted += persisted;
            if settled {
                report.jobs_settled += 1;
                continue;
            }
        } else if let Err(err) = result {
            log_job_error(&job, &err);
            // Also fails when the lease moved to another worker; that worker owns the job now.
            if let Err(e) = requeue_job(pool, &job.lease, &err).await {
                log_job_error(&job, &e);
            }
        }
        if job.lease.overdue {
            report.dead_lettered += 1;
        } else {
            report.jobs_requeued += 1;
        }
    }

    record_preparation_txs(pool, http, cfg, org_id, report).await?;
    observe_governance_proposals(pool, http, cfg, org_id, report).await?;

    // F2 / AUD-004: Independently observe typed preparations (never gated on prep.closed).
    let prep_jobs = lease_due_preparation_jobs(pool, org_id).await?;
    report.jobs_leased += prep_jobs.len();
    for pjob in prep_jobs {
        if let Err(e) = run_preparation_job(pool, http, cfg, org_id, &pjob, report).await {
            // The job stays PENDING and is due again when its lease expires.
            report.jobs_requeued += 1;
            eprintln!(
                "orbitra-indexer preparation job deferred org={org_id} prep={} err={}",
                pjob.prep_id,
                redact_error_detail(&e)
            );
        }
    }
    if let Err(e) = observe_vault_deposits(pool, http, cfg, org_id).await {
        eprintln!(
            "orbitra-indexer vault observation deferred org={org_id} err={}",
            redact_error_detail(&e)
        );
    }
    if let Err(e) = settle_vault_actions(pool, http, cfg, org_id).await {
        eprintln!(
            "orbitra-indexer vault action settlement deferred org={org_id} err={}",
            redact_error_detail(&e)
        );
    }
    if let Err(e) = observe_inbound(pool, http, cfg, org_id).await {
        eprintln!(
            "orbitra-indexer inbound observation deferred org={org_id} err={}",
            redact_error_detail(&e)
        );
    }
    if let Err(e) = observe_balances(pool, http, cfg, org_id).await {
        eprintln!(
            "orbitra-indexer balance observation deferred org={org_id} err={}",
            redact_error_detail(&e)
        );
    }
    check_ledger(pool, org_id).await?;
    Ok(())
}

/// reqwest prints only "error sending request"; the cause says why.
fn error_chain(e: reqwest::Error) -> String {
    let e = e.without_url();
    let mut text = e.to_string();
    let mut source = std::error::Error::source(&e);
    while let Some(cause) = source {
        text.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    text
}

async fn sepolia_call(
    http: &reqwest::Client,
    url: &str,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let body: Value = http
        .post(url)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("{method}: {}", error_chain(e)))?
        .json()
        .await
        .map_err(|e| format!("{method}: {}", e.without_url()))?;
    match body.get("result") {
        Some(v) if !v.is_null() => Ok(v.clone()),
        _ => Err(format!("{method}: no result")),
    }
}

fn hex_quantity(v: &Value) -> Option<u64> {
    u64::from_str_radix(v.as_str()?.strip_prefix("0x")?, 16).ok()
}

/// Closes a submitted Sepolia retry or reclaim once its receipt is finalized, so a reverted or
/// rejected attempt does not leave the claim at SUBMISSION_UNKNOWN. The claim itself moves only on
/// vault events.
// shortcut: a dropped or replaced transaction never gets a receipt and stays unknown.
async fn settle_vault_actions(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
) -> Result<(), String> {
    let url = cfg.sepolia_rpc_url.trim();
    if url.is_empty() {
        return Ok(());
    }
    let db = |e: sqlx::Error| format!("settle vault action failed: {e}");
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT id::text, tx_hash FROM orb_preparation \
         WHERE org_id = $1::uuid AND network = 'eip155:11155111' AND phase IN ('RETRY', 'RECLAIM') \
           AND projection_state = 'UNAPPLIED' AND tx_hash IS NOT NULL \
         ORDER BY random() LIMIT 16",
    )
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    if rows.is_empty() {
        return Ok(());
    }

    let head = sepolia_call(
        http,
        url,
        "eth_getBlockByNumber",
        json!(["finalized", false]),
    )
    .await?;
    let finalized = hex_quantity(&head["number"]).ok_or("finalized block number missing")?;
    for (id, hash) in rows {
        // Unmined or unreadable stays unknown.
        let Ok(receipt) = sepolia_call(http, url, "eth_getTransactionReceipt", json!([hash])).await
        else {
            continue;
        };
        if !hex_quantity(&receipt["blockNumber"]).is_some_and(|n| n <= finalized) {
            continue;
        }
        let (status, projection) = match hex_quantity(&receipt["status"]) {
            Some(1) => ("FINALIZED", "APPLIED"),
            Some(0) => ("FAILED_SOURCE", "FAILED"),
            _ => continue,
        };
        let mut tx = begin_runtime_tx(pool, org_id).await?;
        sqlx::query(
            "UPDATE orb_preparation SET status = $3, projection_state = $4, closed = true, \
             updated_at = now() \
             WHERE org_id = $1::uuid AND id = $2::uuid AND projection_state = 'UNAPPLIED'",
        )
        .bind(org_id)
        .bind(&id)
        .bind(status)
        .bind(projection)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
    }
    Ok(())
}

/// Settles a received reference deposit from finalized vault evidence: `Applied` completes it,
/// `Rejected` or the elapsed recovery delay opens its recovery claim.
// shortcut: rescans from the receipt block every cycle; keep a per-intent cursor if that gets slow.
// shortcut: a reclaim sent outside the app leaves the intent RECEIVED.
async fn observe_vault_deposits(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
) -> Result<(), String> {
    let url = cfg.sepolia_rpc_url.trim();
    if url.is_empty() {
        return Ok(());
    }
    let db = |e: sqlx::Error| format!("vault observation failed: {e}");
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    // Random order so deposits nobody executed cannot starve the rest.
    let rows = sqlx::query(
        "SELECT i.id::text AS intent_id, i.treasury_id::text AS treasury_id, i.digest AS digest,
                q.beneficiary AS beneficiary, r.id::text AS receipt_id, r.asset AS asset,
                r.actual::text AS actual, t.height::text AS height, t.tx_hash AS dst_tx,
                i.status AS status, tr.contract AS contract
         FROM orb_intent i
         JOIN orb_treasury tr ON tr.org_id = i.org_id AND tr.id = i.treasury_id
         JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id
         JOIN orb_receipt r ON r.org_id = i.org_id AND r.intent_id = i.id
         JOIN orb_chain_transaction t ON t.org_id = r.org_id AND t.id = r.tx_id
         WHERE i.org_id = $1::uuid AND i.status IN ('RECEIVED', 'ACTION_FAILED', 'RETRY_PENDING')
           AND q.action = 'REFERENCE_DEPOSIT' AND q.route = 'cctp-stellar-sepolia-usdc-v1'
         ORDER BY random() LIMIT 32",
    )
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    if rows.is_empty() {
        return Ok(());
    }

    let head = sepolia_call(
        http,
        url,
        "eth_getBlockByNumber",
        json!(["finalized", false]),
    )
    .await?;
    let finalized = hex_quantity(&head["number"]).ok_or("finalized block number missing")?;
    for row in rows {
        // shortcut: two Soroban reads per open deposit; cache per treasury if rows pile up.
        let Ok(cfg) = cfg.for_treasury(&row.get::<String, _>("contract")).await else {
            continue;
        };
        if cfg.vault_evm == [0; 20] {
            continue;
        }
        let cfg = &cfg;
        let vault = hex_encode_prefixed(&cfg.vault_evm);
        let intent_id: String = row.get("intent_id");
        let digest: String = row.get("digest");
        let actual: u128 = row
            .get::<String, _>("actual")
            .parse()
            .map_err(|_| "receipt amount is not a number".to_owned())?;
        let mut from: u64 = row
            .get::<String, _>("height")
            .parse()
            .map_err(|_| "receipt height is not a block number".to_owned())?;
        // The submit path records the mint before it is mined (height 0): never scan from genesis.
        if from == 0 {
            let dst: String = row.get("dst_tx");
            let receipt =
                sepolia_call(http, url, "eth_getTransactionReceipt", json!([dst])).await?;
            from = hex_quantity(&receipt["blockNumber"]).ok_or("mint receipt has no block")?;
        }
        if from > finalized {
            continue;
        }
        let mut logs: Vec<Value> = Vec::new();
        while from <= finalized {
            let to = finalized.min(from.saturating_add(LOG_PAGE_BLOCKS - 1));
            let page = sepolia_call(
                http,
                url,
                "eth_getLogs",
                json!([{
                    "address": vault,
                    "fromBlock": format!("0x{from:x}"),
                    "toBlock": format!("0x{to:x}"),
                    "topics": [[VAULT_REJECTED_TOPIC, VAULT_APPLIED_TOPIC, VAULT_RECLAIMED_TOPIC], digest],
                }]),
            )
            .await?;
            logs.extend(
                page.as_array()
                    .ok_or("eth_getLogs: not a list")?
                    .iter()
                    .cloned(),
            );
            from = to + 1;
        }
        // Trust the filter for nothing: emitter, digest, finality and block are checked again.
        let ours = |l: &&Value| {
            l["address"]
                .as_str()
                .is_some_and(|a| a.eq_ignore_ascii_case(&vault))
                && l["topics"][1]
                    .as_str()
                    .is_some_and(|d| d.eq_ignore_ascii_case(&digest))
                && l["removed"].as_bool() != Some(true)
                && hex_quantity(&l["blockNumber"]).is_some_and(|n| n <= finalized)
        };
        let events: Vec<&Value> = logs.iter().filter(ours).collect();
        let has = |topic: &str| {
            events.iter().find(|l| {
                l["topics"][0]
                    .as_str()
                    .is_some_and(|t| t.eq_ignore_ascii_case(topic))
            })
        };
        let reclaimed = has(VAULT_RECLAIMED_TOPIC);
        let applied = has(VAULT_APPLIED_TOPIC);
        let received = row.get::<String, _>("status") == "RECEIVED";
        // With a claim already open only a later `Applied` or `Reclaimed` changes anything.
        if reclaimed.is_none() && applied.is_none() && !received {
            continue;
        }
        let Some(log) = reclaimed.or(applied).or_else(|| has(VAULT_REJECTED_TOPIC)) else {
            // The 24h timeout emits nothing: ask the vault for the claim's state at the finalized block.
            if let Some(evidence) = timed_out_claim(http, url, cfg, &row, actual, finalized).await?
            {
                open_recovery_claim(pool, org_id, &intent_id, &row, &evidence).await?;
            }
            continue;
        };
        let (Some(tx_hash), Some(block_hash)) = (
            log["transactionHash"]
                .as_str()
                .and_then(normalize_hex32_strict),
            log["blockHash"].as_str(),
        ) else {
            continue;
        };
        let canonical = sepolia_call(
            http,
            url,
            "eth_getBlockByNumber",
            json!([log["blockNumber"], false]),
        )
        .await?;
        if !canonical["hash"]
            .as_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(block_hash))
        {
            continue;
        }
        if reclaimed.is_some() {
            // Released before any pass saw the claim (indexer down): open it, then close it.
            if received {
                open_recovery_claim(pool, org_id, &intent_id, &row, &tx_hash).await?;
            }
            reclaim_deposit(pool, org_id, &intent_id, &row, &tx_hash).await?;
            continue;
        }
        if applied.is_none() {
            open_recovery_claim(pool, org_id, &intent_id, &row, &tx_hash).await?;
            continue;
        }
        // Exact credit: `Applied(digest, attempt, net)` must carry the received amount.
        let net = log["data"]
            .as_str()
            .and_then(|d| d.get(66..130))
            .and_then(abi_u128);
        if net == Some(actual) {
            complete_deposit(pool, org_id, &intent_id, &row, &tx_hash).await?;
        }
    }
    Ok(())
}

/// RECLAIMED on the vault's finalized `Reclaimed` event; the beneficiary signs on Sepolia, so
/// no preparation job reports it.
async fn reclaim_deposit(
    pool: &PgPool,
    org_id: &str,
    intent_id: &str,
    row: &sqlx::postgres::PgRow,
    tx_hash: &str,
) -> Result<(), String> {
    let db = |e: sqlx::Error| format!("record reclaim failed: {e}");
    let digest: String = row.get("digest");
    let prep = LockedPreparation {
        id: intent_id.to_owned(),
        org_id: org_id.to_owned(),
        subject_id: intent_id.to_owned(),
        treasury_id: row.get("treasury_id"),
        signer: row.get("beneficiary"),
        tx_hash: tx_hash.to_owned(),
        action_kind: "INTENT_RECLAIM".to_owned(),
        projection_state: "UNAPPLIED".to_owned(),
        action_payload: Some(
            json!({"kind": "INTENT_RECLAIM", "intent_id": intent_id, "digest": digest}),
        ),
    };
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    match project_intent_reclaim(&mut tx, &prep, tx_hash).await {
        Ok(()) => {}
        Err(ProjectionError::Quarantine { reason }) => {
            return Err(format!("record reclaim refused: {reason}"))
        }
        Err(ProjectionError::Database(e)) => return Err(format!("record reclaim failed: {e}")),
    }
    sqlx::query(
        "UPDATE orb_preparation SET projection_state = 'APPLIED', status = 'FINALIZED', \
         closed = true, updated_at = now() \
         WHERE org_id = $1::uuid AND subject_id = $2::uuid AND phase = 'RECLAIM' AND tx_hash = $3",
    )
    .bind(org_id)
    .bind(intent_id)
    .bind(tx_hash)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)
}

/// A 32-byte ABI word that fits in `u128`.
fn abi_u128(word: &str) -> Option<u128> {
    let (high, low) = word.split_at_checked(32)?;
    if low.len() != 32 || high.bytes().any(|b| b != b'0') {
        return None;
    }
    u128::from_str_radix(low, 16).ok()
}

/// Evidence id of a claim the vault reports RECOVERABLE at the finalized block, if it is this one.
async fn timed_out_claim(
    http: &reqwest::Client,
    url: &str,
    cfg: &DaemonConfig,
    row: &sqlx::postgres::PgRow,
    actual: u128,
    finalized: u64,
) -> Result<Option<String>, String> {
    let digest: String = row.get("digest");
    // claims(bytes32)
    let data = format!("0xeff0f592{}", digest.trim_start_matches("0x"));
    let result = sepolia_call(
        http,
        url,
        "eth_call",
        json!([{"to": hex_encode_prefixed(&cfg.vault_evm), "data": data}, format!("0x{finalized:x}")]),
    )
    .await?;
    // (beneficiary, token, net, fundedAt, lastAttempt, state)
    let Some(words) = result
        .as_str()
        .and_then(|r| r.strip_prefix("0x"))
        .filter(|r| r.len() == 6 * 64 && r.is_ascii())
    else {
        return Err("claims: malformed result".to_owned());
    };
    let word = |i: usize| &words[i * 64..(i + 1) * 64];
    let beneficiary: String = row.get("beneficiary");
    let recoverable = abi_u128(word(5)) == Some(2)
        && abi_u128(word(2)) == Some(actual)
        && word(0)[24..].eq_ignore_ascii_case(beneficiary.trim_start_matches("0x"));
    Ok(recoverable.then(|| {
        sha256_hex32(&[
            b"orbitra:vault-timeout:v1",
            &cfg.vault_evm,
            digest.as_bytes(),
            word(3).as_bytes(),
        ])
    }))
}

/// The ledger key the API derives for the same leg (`orbitra_api::treasury::derive_scoped_hash`),
/// which finds a claim's funding by it.
fn api_posting_key(org_id: &str, treasury_id: &str, leg: &str, tx_hash: &str) -> String {
    let mut pre = b"ORBITRA/POST/1\0".to_vec();
    for part in [org_id, treasury_id, leg, tx_hash] {
        pre.extend_from_slice(&(part.len() as u32).to_be_bytes());
        pre.extend_from_slice(part.as_bytes());
    }
    format!("0x{}", hex_encode_lower(&sha256_bytes(&pre)))
}

/// COMPLETED on the vault's `Applied` event, with the beneficiary credit; spends an open claim.
async fn complete_deposit(
    pool: &PgPool,
    org_id: &str,
    intent_id: &str,
    row: &sqlx::postgres::PgRow,
    evidence: &str,
) -> Result<(), String> {
    let db = |e: sqlx::Error| format!("complete deposit failed: {e}");
    let projected = |e: ProjectionError| match e {
        ProjectionError::Quarantine { reason } => reason,
        ProjectionError::Database(e) => e,
    };
    let treasury_id: String = row.get("treasury_id");
    let dst_tx: String = row.get("dst_tx");
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    // The row lock and status filter make a concurrent or repeated observation a no-op.
    let prior: Option<String> = sqlx::query_scalar(
        "SELECT status FROM orb_intent WHERE org_id = $1::uuid AND id = $2::uuid \
         AND status IN ('RECEIVED', 'ACTION_FAILED', 'RETRY_PENDING') FOR UPDATE",
    )
    .bind(org_id)
    .bind(intent_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let Some(prior) = prior else {
        return Ok(());
    };
    sqlx::query(
        "UPDATE orb_intent SET status = 'COMPLETED', revision = revision + 1 \
         WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(org_id)
    .bind(intent_id)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    // The vault paid out of an open claim: close it, and credit from `claim`, not `opening`.
    let spent = sqlx::query(
        "UPDATE orb_recovery_claim SET state = 'SPENT', remaining = 0 \
         WHERE org_id = $1::uuid AND receipt_id = $2::uuid AND state IN ('FUNDED', 'RECOVERABLE')",
    )
    .bind(org_id)
    .bind(row.get::<String, _>("receipt_id"))
    .execute(&mut *tx)
    .await
    .map_err(db)?
    .rows_affected()
        == 1;
    let (source, leg, key_tx) = if spent {
        ("claim", "claim_applied", evidence)
    } else {
        ("opening", "dest_credit_complete", dst_tx.as_str())
    };
    insert_ledger_entry_tx(
        &mut tx,
        org_id,
        &treasury_id,
        &row.get::<String, _>("asset"),
        "beneficiary",
        source,
        &row.get::<String, _>("actual"),
        key_tx,
        &api_posting_key(org_id, &treasury_id, &format!("{leg}:{intent_id}"), key_tx),
    )
    .await
    .map_err(projected)?;
    let from = if prior == "RECEIVED" {
        "NONE"
    } else {
        prior.as_str()
    };
    let recovery = spent.then_some((
        "recovery",
        "RECOVERABLE",
        "SPENT",
        "orbitra.recovery.spent.v1",
    ));
    for (machine, prior, next, kind) in [
        (
            "action",
            from,
            "ACTION_PENDING",
            "orbitra.action.action_pending.v1",
        ),
        (
            "action",
            "ACTION_PENDING",
            "COMPLETED",
            "orbitra.action.completed.v1",
        ),
    ]
    .into_iter()
    .chain(recovery)
    {
        let rev = next_transition_revision_tx(&mut tx, org_id, intent_id)
            .await
            .map_err(projected)?;
        insert_transition_tx(
            &mut tx, org_id, intent_id, machine, prior, next, "INDEXER", kind, rev, evidence, 0,
        )
        .await
        .map_err(projected)?;
    }
    tx.commit().await.map_err(db)
}

/// `MessageSent(bytes)`, emitted by the CCTP V2 MessageTransmitter.
const MESSAGE_SENT_TOPIC: &str =
    "0x8c5261668696ce22758910d05bab8f186d6eb247ceac2af2e82c7dc17669b036";

/// The attested-to-be message of a successful, finalized Sepolia burn, if it funds this intent:
/// Stellar domain, Circle forwarder, exact gross and a hook naming this treasury.
fn inbound_burn_message(
    receipt: &Value,
    finalized: u64,
    gross: u128,
    treasury: &str,
) -> Result<Option<Vec<u8>>, String> {
    if receipt["status"].as_str() != Some("0x1")
        || hex_quantity(&receipt["blockNumber"]).is_none_or(|n| n > finalized)
    {
        return Ok(None);
    }
    let data = receipt["logs"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|l| {
            l["address"]
                .as_str()
                .is_some_and(|a| a.eq_ignore_ascii_case(SEPOLIA_TRANSMITTER))
                && l["topics"][0]
                    .as_str()
                    .is_some_and(|t| t.eq_ignore_ascii_case(MESSAGE_SENT_TOPIC))
        })
        .and_then(|l| l["data"].as_str())
        .ok_or("burn receipt has no MessageSent log")?;
    // ABI `bytes`: offset word, length word, payload.
    let raw = hex_decode_prefixed(data).map_err(|e| format!("MessageSent data: {e}"))?;
    let message = raw
        .get(32..64)
        .and_then(|w| u64::from_str_radix(&hex_encode_lower(w), 16).ok())
        .and_then(|n| raw.get(64..64 + usize::try_from(n).ok()?))
        .ok_or("MessageSent data is not ABI bytes")?;
    let msg = decode_v2(message).map_err(|e| format!("burn message: {e}"))?;
    let forwarder = stellar_forwarder_b32().map_err(|e| format!("forwarder: {e}"))?;
    let hook = C1InboundHook::decode(&msg.body.hook_data).map_err(|e| format!("hook: {e}"))?;
    let ours = msg.destination_domain == STELLAR_TESTNET_DOMAIN
        && msg.body.mint_recipient == forwarder
        && u128::from(msg.body.amount) == gross
        && hook.treasury == treasury;
    if !ours {
        return Err("burn message does not match the intent".to_owned());
    }
    Ok(Some(message.to_vec()))
}

/// USDC the treasury contract received in this transaction (7 decimals).
fn usdc_received(meta: &TransactionMeta, treasury: &[u8; 32]) -> Result<u128, String> {
    use stellar_xdr::curr::{ContractEvent, ContractEventBody, ScAddress, ScVal};
    let events: Vec<&ContractEvent> = match meta {
        TransactionMeta::V3(v3) => v3
            .soroban_meta
            .iter()
            .flat_map(|m| m.events.iter())
            .collect(),
        TransactionMeta::V4(v4) => v4.operations.iter().flat_map(|o| o.events.iter()).collect(),
        _ => return Err("unsupported transaction meta version".to_owned()),
    };
    let sac = decode_stellar_contract_id(STELLAR_USDC_SAC).ok_or("USDC contract")?;
    let is_symbol = |v: Option<&ScVal>, want: &str| matches!(v, Some(ScVal::Symbol(s)) if s.0.as_slice() == want.as_bytes());
    let mut total = 0u128;
    for ev in events {
        let ContractEventBody::V0(body) = &ev.body;
        let to_treasury = matches!(
            body.topics.get(2),
            Some(ScVal::Address(ScAddress::Contract(c))) if xdr_fixed_32_bytes(c) == Some(*treasury)
        );
        if ev.contract_id.as_ref().and_then(xdr_fixed_32_bytes) != Some(sac)
            || !is_symbol(body.topics.first(), "transfer")
            || !to_treasury
        {
            continue;
        }
        let ScVal::I128(v) = &body.data else {
            return Err("transfer amount is not i128".to_owned());
        };
        total = total.saturating_add(((v.hi as u128) << 64) | u128::from(v.lo));
    }
    Ok(total)
}

/// Sepolia → Stellar: a finalized burn moves the intent to PENDING; the relayed
/// `mint_and_forward` into the treasury contract completes it.
// shortcut: a mint relayed outside the app is not seen and leaves the intent PENDING.
async fn observe_inbound(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
) -> Result<(), String> {
    let url = cfg.sepolia_rpc_url.trim();
    if url.is_empty() {
        return Ok(());
    }
    let db = |e: sqlx::Error| format!("inbound observation failed: {e}");
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    // One burn funds one intent: a hash another intent already advanced on is skipped. The mint
    // counts only when relayed, which proves the signed envelope is the one the API prepared.
    let rows = sqlx::query(
        "SELECT i.id::text AS intent_id, i.status AS status, t.contract AS contract,
                q.gross::text AS gross, q.destination_asset AS asset, b.tx_hash AS burn_tx,
                (SELECT m.tx_hash FROM orb_preparation m
                   JOIN orb_broadcast_lease l ON l.org_id = m.org_id AND l.preparation_id = m.id
                        AND l.tx_hash = m.tx_hash
                  WHERE m.org_id = i.org_id AND m.subject_id = i.id AND m.phase = 'MINT'
                  ORDER BY m.updated_at DESC LIMIT 1) AS mint_tx
         FROM orb_intent i
         JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id
         JOIN orb_treasury t ON t.org_id = i.org_id AND t.id = i.treasury_id
         JOIN LATERAL (
             SELECT tx_hash FROM orb_preparation
             WHERE org_id = i.org_id AND subject_id = i.id AND phase = 'DISPATCH'
               AND tx_hash IS NOT NULL
             ORDER BY updated_at DESC LIMIT 1
         ) b ON true
         WHERE i.org_id = $1::uuid AND q.route = 'cctp-sepolia-stellar-usdc-v1'
           AND i.status IN ('AUTHORIZED', 'PENDING')
           AND NOT EXISTS (SELECT 1 FROM orb_preparation o
                 JOIN orb_intent x ON x.org_id = o.org_id AND x.id = o.subject_id
                WHERE o.org_id = i.org_id AND o.subject_id <> i.id AND o.phase = 'DISPATCH'
                  AND lower(o.tx_hash) = lower(b.tx_hash) AND x.status IN ('PENDING', 'COMPLETED'))
         ORDER BY random() LIMIT 32",
    )
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;

    for row in rows {
        let intent_id: String = row.get("intent_id");
        let advanced = advance_inbound(pool, http, cfg, org_id, &row).await;
        // One unreadable transfer must not hide the others.
        if let Err(e) = advanced {
            eprintln!(
                "orbitra-indexer inbound deferred org={org_id} intent={intent_id} err={}",
                redact_error_detail(&e)
            );
        }
    }
    Ok(())
}

async fn advance_inbound(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
    row: &sqlx::postgres::PgRow,
) -> Result<(), String> {
    let db = |e: sqlx::Error| format!("inbound observation failed: {e}");
    let projected = |e: ProjectionError| match e {
        ProjectionError::Quarantine { reason } => reason,
        ProjectionError::Database(e) => e,
    };
    let url = cfg.sepolia_rpc_url.trim();
    let intent_id: String = row.get("intent_id");
    let status: String = row.get("status");
    let contract: String = row.get("contract");
    let gross = row
        .get::<String, _>("gross")
        .parse::<u128>()
        .map_err(|_| "quote gross is not a number".to_owned())?;
    let burn_tx: String = row.get("burn_tx");
    let mint_tx: Option<String> = row.get("mint_tx");
    if status == "PENDING" && mint_tx.is_none() {
        return Ok(());
    }
    let head = sepolia_call(
        http,
        url,
        "eth_getBlockByNumber",
        json!(["finalized", false]),
    )
    .await?;
    let finalized = hex_quantity(&head["number"]).ok_or("finalized block number missing")?;
    let receipt = sepolia_call(http, url, "eth_getTransactionReceipt", json!([burn_tx])).await?;
    let Some(message) = inbound_burn_message(&receipt, finalized, gross, &contract)? else {
        return Ok(());
    };
    let burn_block = hex_quantity(&receipt["blockNumber"]).ok_or("burn block missing")?;
    let burn_block_hash = receipt["blockHash"]
        .as_str()
        .and_then(normalize_hex32_strict)
        .ok_or("burn block hash missing")?;
    let chain_tx = |network: NetworkId, hash: &str, height: u64, block: &str| ChainTransaction {
        id: deterministic_uuid("orb_chain_transaction", &format!("{org_id}:{hash}")),
        org_id: org_id.to_owned(),
        fee_asset: default_fee_asset(&network).to_owned(),
        network,
        tx_hash: hash.to_owned(),
        height: height.to_string(),
        block_hash: block.to_owned(),
        result: Outcome::Confirmed,
        fee: "0".to_owned(),
        observed_at: now_utc_rfc3339(),
    };

    // (ledger, ledger hash, mint hash, credited) once the relayed mint succeeded.
    let minted = match mint_tx.filter(|_| status == "PENDING") {
        None => None,
        Some(hash) => {
            let hash = hash.trim_start_matches("0x").to_owned();
            let res = soroban_result(http, cfg, "getTransaction", json!({"hash": hash})).await?;
            if res["status"].as_str() != Some("SUCCESS") {
                return Ok(());
            }
            let ledger = res["ledger"].as_u64().ok_or("mint ledger missing")?;
            let meta = b64_decode(res["resultMetaXdr"].as_str().unwrap_or(""))
                .ok()
                .and_then(|raw| TransactionMeta::from_xdr(&raw, Limits::none()).ok())
                .ok_or("mint transaction meta missing or invalid")?;
            let treasury = decode_stellar_contract_id(&contract)
                .ok_or("treasury contract is not an address")?;
            let credited = usdc_received(&meta, &treasury)?;
            // 6-decimal burn, 7-decimal credit; standard transfers pay no token fee.
            if credited == 0 || Some(credited) > gross.checked_mul(10) {
                return Err("mint did not credit the treasury with the burned amount".to_owned());
            }
            let ledgers = soroban_result(
                http,
                cfg,
                "getLedgers",
                json!({"startLedger": ledger, "pagination": {"limit": 1}}),
            )
            .await?;
            let block = ledgers
                .pointer("/ledgers/0/hash")
                .and_then(Value::as_str)
                .and_then(normalize_hex32_strict)
                .ok_or("mint ledger hash missing")?;
            Some((ledger, block, format!("0x{hash}"), credited))
        }
    };
    let next = if minted.is_some() {
        "COMPLETED"
    } else {
        "PENDING"
    };
    if next == status {
        return Ok(());
    }

    let mut tx = begin_runtime_tx(pool, org_id).await?;
    // The status guard makes a concurrent or repeated observation a no-op.
    let moved = sqlx::query(
        "UPDATE orb_intent SET status = $3, revision = revision + 1 \
         WHERE org_id = $1::uuid AND id = $2::uuid AND status = $4",
    )
    .bind(org_id)
    .bind(&intent_id)
    .bind(next)
    .bind(&status)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    if moved.rows_affected() != 1 {
        return Ok(());
    }
    let burn = chain_tx(
        NetworkId::Eip15511155111,
        &burn_tx,
        burn_block,
        &burn_block_hash,
    );
    let burn_id = store_chain_tx(&mut tx, &burn).await?;
    // The message row is what ties the burn to the intent when the API reloads it.
    let message_hash = hex_encode_prefixed(&sha256_bytes(&message));
    let message_id: String = sqlx::query_scalar(
        "INSERT INTO orb_provider_message (id, org_id, intent_id, route, source_tx_id, message_key, payload_hash, outcome) \
         VALUES (gen_random_uuid(), $1::uuid, $2::uuid, 'cctp-sepolia-stellar-usdc-v1', $3::uuid, $4, $4, $5) \
         ON CONFLICT (intent_id) DO UPDATE SET outcome = EXCLUDED.outcome \
         RETURNING id::text",
    )
    .bind(org_id)
    .bind(&intent_id)
    .bind(&burn_id)
    .bind(&message_hash)
    .bind(if minted.is_some() { "CONFIRMED" } else { "PENDING" })
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    let (evidence, transitions) = match minted {
        None => (
            burn_tx.clone(),
            vec![("delivery", "NONE", "PENDING", "orbitra.delivery.pending.v1")],
        ),
        Some((ledger, block, hash, credited)) => {
            let mint = chain_tx(NetworkId::StellarTestnet, &hash, ledger, &block);
            let mint_id = store_chain_tx(&mut tx, &mint).await?;
            sqlx::query(
                "INSERT INTO orb_receipt (id, org_id, intent_id, message_id, tx_id, asset, actual, fee, beneficiary, observed_at) \
                 VALUES (gen_random_uuid(), $1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6::numeric(38,0), 0, $7, now()) \
                 ON CONFLICT (intent_id) DO NOTHING",
            )
            .bind(org_id)
            .bind(&intent_id)
            .bind(&message_id)
            .bind(&mint_id)
            .bind(row.get::<String, _>("asset"))
            .bind(credited.to_string())
            .bind(&contract)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE orb_outbox_job SET outcome = 'CONFIRMED' \
                 WHERE org_id = $1::uuid AND subject_id = $2::uuid AND topic = 'observe.source'",
            )
            .bind(org_id)
            .bind(&intent_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            (
                hash,
                vec![
                    (
                        "delivery",
                        "PENDING",
                        "DELIVERED",
                        "orbitra.delivery.delivered.v1",
                    ),
                    ("receipt", "NONE", "RECEIVED", "orbitra.receipt.received.v1"),
                ],
            )
        }
    };
    for (machine, prior, next, kind) in transitions {
        let rev = next_transition_revision_tx(&mut tx, org_id, &intent_id)
            .await
            .map_err(projected)?;
        insert_transition_tx(
            &mut tx, org_id, &intent_id, machine, prior, next, "INDEXER", kind, rev, &evidence, 0,
        )
        .await
        .map_err(projected)?;
    }
    tx.commit().await.map_err(db)
}

/// Writes the finalized USDC balance of every enabled account binding that has no recent one.
// shortcut: one row per account every 30s, never pruned; add retention before the table hurts.
// shortcut: one RPC per chain and registered USDC only.
async fn observe_balances(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
) -> Result<(), String> {
    let db = |e: sqlx::Error| format!("balance observation failed: {e}");
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    let accounts: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT a.id::text, a.treasury_id::text, a.network, a.address FROM orb_account_binding a \
         WHERE a.org_id = $1::uuid AND a.enabled AND NOT EXISTS (SELECT 1 FROM orb_balance_observation o \
           WHERE o.org_id = a.org_id AND o.account_id = a.id \
             AND o.observed_at > now() - make_interval(secs => $2)) \
         ORDER BY random() LIMIT 32",
    )
    .bind(org_id)
    .bind(f64::from(BALANCE_REFRESH_SECS))
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;

    for (account_id, treasury_id, network, address) in accounts {
        let read = if network == "stellar:testnet" {
            stellar_usdc_balance(http, cfg, &address)
                .await
                .map(|v| (STELLAR_USDC_ASSET_ID, v))
        } else {
            sepolia_usdc_balance(http, cfg, &address)
                .await
                .map(|v| (SEPOLIA_USDC_ASSET_ID, v))
        };
        let (asset, (observed, height, block_hash)) = match read {
            Ok(v) => v,
            // One unreadable account must not hide the others.
            Err(e) => {
                eprintln!(
                    "orbitra-indexer balance unread org={org_id} account={account_id} err={}",
                    redact_error_detail(&e)
                );
                continue;
            }
        };
        let mut tx = begin_runtime_tx(pool, org_id).await?;
        sqlx::query(
            "INSERT INTO orb_balance_observation (id, org_id, treasury_id, account_id, asset, height, block_hash, observed, observed_at) \
             VALUES (gen_random_uuid(), $1::uuid, $2::uuid, $3::uuid, $4, ($5::text)::numeric(38,0), $6, ($7::text)::numeric(38,0), now()) \
             ON CONFLICT (org_id, account_id, asset, height, block_hash) DO UPDATE SET observed_at = excluded.observed_at",
        )
        .bind(org_id)
        .bind(&treasury_id)
        .bind(&account_id)
        .bind(asset)
        .bind(height.to_string())
        .bind(&block_hash)
        .bind(observed.to_string())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
    }
    Ok(())
}

/// (balance, ledger, ledger hash) from the registered USDC contract.
async fn stellar_usdc_balance(
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    address: &str,
) -> Result<(u128, u64, String), String> {
    let rail = LiveCircleRail::new(CctpRpcConfig {
        iris_base_url: cfg.iris_base_url.clone(),
        soroban_rpc_url: cfg.soroban_rpc_url.clone(),
        sepolia_rpc_url: cfg.sepolia_rpc_url.clone(),
        timeout: cfg.request_timeout,
        retry_delays: vec![Duration::from_millis(150)],
        vault_address: cfg.vault_evm,
        reference_deposit_address: cfg.reference_deposit_evm,
        message_transmitter_address: [0u8; 20],
        relayer_address: [0u8; 20],
        treasury_b32: [0u8; 32],
        epoch: [0u8; 32],
        org_id: String::new(),
    })
    .map_err(|e| format!("cctp rail: {e}"))?;
    let (balance, ledger) = rail.read_pre_burn(address).await?;
    let ledgers = soroban_result(
        http,
        cfg,
        "getLedgers",
        json!({"startLedger": ledger, "pagination": {"limit": 1}}),
    )
    .await?;
    let head = ledgers.pointer("/ledgers/0").unwrap_or(&Value::Null);
    let hash = head["hash"]
        .as_str()
        .filter(|_| head["sequence"].as_u64() == Some(ledger))
        .and_then(normalize_hex32_strict)
        .ok_or("balance ledger not returned")?;
    Ok((u128::from(balance), ledger, hash))
}

/// (balance, block, block hash) at the finalized Sepolia block.
async fn sepolia_usdc_balance(
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    address: &str,
) -> Result<(u128, u64, String), String> {
    let url = cfg.sepolia_rpc_url.trim();
    let head = sepolia_call(
        http,
        url,
        "eth_getBlockByNumber",
        json!(["finalized", false]),
    )
    .await?;
    let height = hex_quantity(&head["number"]).ok_or("finalized block number missing")?;
    let hash = head["hash"]
        .as_str()
        .and_then(normalize_hex32_strict)
        .ok_or("finalized block hash missing")?;
    // balanceOf(address)
    let data = format!("0x70a08231{:0>64}", address.trim_start_matches("0x"));
    let result = sepolia_call(
        http,
        url,
        "eth_call",
        json!([{"to": SEPOLIA_USDC_ERC20, "data": data}, format!("0x{height:x}")]),
    )
    .await?;
    let balance = result
        .as_str()
        .and_then(|r| r.strip_prefix("0x"))
        .and_then(abi_u128)
        .ok_or("balanceOf: malformed result")?;
    Ok((balance, height, hash))
}

async fn open_recovery_claim(
    pool: &PgPool,
    org_id: &str,
    intent_id: &str,
    row: &sqlx::postgres::PgRow,
    evidence: &str,
) -> Result<(), String> {
    let db = |e: sqlx::Error| format!("open recovery claim failed: {e}");
    let projected = |e: ProjectionError| match e {
        ProjectionError::Quarantine { reason } => reason,
        ProjectionError::Database(e) => e,
    };
    let treasury_id: String = row.get("treasury_id");
    let receipt_id: String = row.get("receipt_id");
    let asset: String = row.get("asset");
    let amount: String = row.get("actual");
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    // The status guard makes a concurrent or repeated observation a no-op.
    let moved = sqlx::query(
        "UPDATE orb_intent SET status = 'ACTION_FAILED', revision = revision + 1 \
         WHERE org_id = $1::uuid AND id = $2::uuid AND status = 'RECEIVED'",
    )
    .bind(org_id)
    .bind(intent_id)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    if moved.rows_affected() != 1 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO orb_recovery_claim (id, org_id, receipt_id, beneficiary, asset, funded, remaining, state) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, ($6::text)::numeric(38,0), ($6::text)::numeric(38,0), 'RECOVERABLE')",
    )
    .bind(deterministic_uuid("orb_recovery_claim", &format!("{org_id}:{receipt_id}")))
    .bind(org_id)
    .bind(&receipt_id)
    .bind(row.get::<String, _>("beneficiary").to_ascii_lowercase())
    .bind(&asset)
    .bind(&amount)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    // The funding debit that the reclaim posting later nets to zero.
    let dst_tx: String = row.get("dst_tx");
    insert_ledger_entry_tx(
        &mut tx,
        org_id,
        &treasury_id,
        &asset,
        "claim",
        "opening",
        &amount,
        &dst_tx,
        &api_posting_key(
            org_id,
            &treasury_id,
            &format!("dest_claim_funded:{intent_id}"),
            &dst_tx,
        ),
    )
    .await
    .map_err(projected)?;
    for (machine, next, kind) in [
        ("action", "ACTION_FAILED", "orbitra.action.failed.v1"),
        ("recovery", "RECOVERABLE", "orbitra.recovery.recoverable.v1"),
    ] {
        let rev = next_transition_revision_tx(&mut tx, org_id, intent_id)
            .await
            .map_err(projected)?;
        insert_transition_tx(
            &mut tx, org_id, intent_id, machine, "NONE", next, "INDEXER", kind, rev, evidence, 0,
        )
        .await
        .map_err(projected)?;
    }
    tx.commit().await.map_err(db)
}

/// AUD-01: opens a LEDGER_UNBALANCED incident for each bucket the served ledger has overdrawn.
// `claim` is funded (`claim` debit, `opening` credit) by whoever creates the claim: API or daemon.
// shortcut: `free` is skipped: no production path posts openings or deposits into it, so it runs
// negative on a healthy treasury. Add it once that debit side is projected.
// `evidence_id` names the latest draining entry, so a closed incident reopens only on a newer drain.
async fn check_ledger(pool: &PgPool, org_id: &str) -> Result<(), String> {
    let db = |e: sqlx::Error| format!("ledger check failed: {e}");
    let mut tx = pool.begin().await.map_err(db)?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let overdrawn: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT treasury_id::text, asset, bucket, max(row_no) FILTER (WHERE amount < 0) FROM ( \
           SELECT treasury_id, asset, debit AS bucket, amount, row_no FROM orb_ledger_entry WHERE org_id = $1::uuid \
           UNION ALL \
           SELECT treasury_id, asset, credit, -amount, row_no FROM orb_ledger_entry WHERE org_id = $1::uuid) legs \
         WHERE bucket IN ('held', 'transit', 'fees', 'deposit', 'beneficiary', 'claim', 'discrepancy') \
         GROUP BY treasury_id, asset, bucket HAVING sum(amount) < 0",
    )
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    for (treasury_id, asset, bucket, drain) in overdrawn {
        let seed = format!("{org_id}:{treasury_id}:{asset}:{bucket}");
        sqlx::query(
            "INSERT INTO orb_incident (id, org_id, treasury_id, code, evidence_id, opened_at, closed) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, 'LEDGER_UNBALANCED', $4, now(), false) \
             ON CONFLICT (id) DO UPDATE SET evidence_id = EXCLUDED.evidence_id, closed = false, \
             opened_at = CASE WHEN orb_incident.closed THEN now() ELSE orb_incident.opened_at END \
             WHERE orb_incident.evidence_id <> EXCLUDED.evidence_id",
        )
        .bind(deterministic_uuid("orb_incident", &seed))
        .bind(org_id)
        .bind(&treasury_id)
        .bind(sha256_hex32(&[
            b"ledger_unbalanced",
            seed.as_bytes(),
            &drain.to_be_bytes(),
        ]))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    }
    tx.commit().await.map_err(db)
}

const GOVERNANCE_TOPIC: &str = "orbitra.governance.observe.v1";

/// B01: record the finalized result of each governance proposal's transaction. The stored hash is of
/// the exact unsigned body the service built, so no contract event is needed. The row is a fact for
/// the proposal view; it changes no policy, intent or balance.
async fn observe_governance_proposals(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
    report: &mut DaemonCycleReport,
) -> Result<(), String> {
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    // shortcut: a proposal signed more than 7 days after creation (past RPC history) stays UNKNOWN.
    sqlx::query(
        "INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) \
         SELECT gen_random_uuid(), g.org_id, $2, \
                '0x' || encode(sha256(convert_to('outbox:' || g.org_id || ':' || $2 || ':' || g.id, 'UTF8')), 'hex'), \
                g.id, now(), now(), 0, 'PENDING' \
         FROM orb_governance_proposal g \
         WHERE g.org_id = $1::uuid AND g.tx_hash IS NOT NULL AND g.created_at > now() - interval '7 days' \
         ON CONFLICT (org_id, dedup) DO NOTHING",
    )
    .bind(org_id)
    .bind(GOVERNANCE_TOPIC)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("ensure governance jobs failed: {e}"))?;
    let jobs: Vec<(String, i32, String, bool)> = sqlx::query_as(
        "UPDATE orb_outbox_job j SET lease_until = now() + interval '30 seconds', attempts = j.attempts + 1 \
         FROM orb_governance_proposal g \
         WHERE g.org_id = j.org_id AND g.id = j.subject_id AND j.id IN ( \
             SELECT id FROM orb_outbox_job WHERE org_id = $1::uuid AND topic = $2 AND outcome = 'PENDING' \
               AND due_at <= now() AND lease_until <= now() \
             ORDER BY due_at, row_no LIMIT 16 FOR UPDATE SKIP LOCKED) \
         RETURNING j.id::text, j.attempts, g.tx_hash, g.created_at <= now() - interval '7 days'",
    )
    .bind(org_id)
    .bind(GOVERNANCE_TOPIC)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| format!("lease governance jobs failed: {e}"))?;
    tx.commit()
        .await
        .map_err(|e| format!("commit governance lease: {e}"))?;
    report.jobs_leased += jobs.len();

    for (job_id, attempts, tx_hash, expired) in jobs {
        let lease = JobLease {
            org_id: org_id.to_owned(),
            job_id,
            topic: GOVERNANCE_TOPIC.to_owned(),
            attempts,
            overdue: expired,
        };
        let seen = finalized_stellar_tx(http, cfg, org_id, &tx_hash).await;
        let mut tx = begin_runtime_tx(pool, org_id).await?;
        let stored = match &seen {
            Ok(t) => {
                store_chain_tx(&mut tx, t).await?;
                finish_job_tx(&mut tx, &lease, outcome_str(&t.result), 0).await?;
                true
            }
            Err(err) => {
                if !expired {
                    let backoff = (1i32 << attempts.clamp(0, 9)).min(300);
                    finish_job_tx(&mut tx, &lease, "PENDING", backoff).await?;
                } else {
                    eprintln!(
                        "orbitra-indexer governance result unresolved org={org_id} err={}",
                        redact_error_detail(err)
                    );
                    finish_job_tx(&mut tx, &lease, "UNKNOWN", 0).await?;
                }
                false
            }
        };
        tx.commit()
            .await
            .map_err(|e| format!("commit governance result: {e}"))?;
        if stored {
            report.facts_persisted += 1;
            report.jobs_settled += 1;
        } else {
            report.jobs_requeued += 1;
        }
    }
    Ok(())
}

/// Records the closed ledger of each applied Stellar preparation. Without that row the governance and
/// limits views cannot say at which ledger a fact was true.
// shortcut: 16 per cycle and only the last 7 days (RPC history); older ones stay LEDGER_NOT_RECORDED.
async fn record_preparation_txs(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
    report: &mut DaemonCycleReport,
) -> Result<(), String> {
    let db = |e: sqlx::Error| format!("record preparation transactions failed: {e}");
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    let hashes: Vec<String> = sqlx::query_scalar(
        "SELECT p.tx_hash FROM orb_preparation p \
         WHERE p.org_id = $1::uuid AND p.network = 'stellar:testnet' AND p.projection_state = 'APPLIED' \
           AND p.tx_hash IS NOT NULL AND p.updated_at > now() - interval '7 days' \
           AND NOT EXISTS (SELECT 1 FROM orb_chain_transaction t \
             WHERE t.org_id = p.org_id AND t.network = p.network AND t.tx_hash = p.tx_hash) \
         ORDER BY random() LIMIT 16",
    )
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;

    for hash in hashes {
        match finalized_stellar_tx(http, cfg, org_id, &hash).await {
            Ok(t) => {
                let mut tx = begin_runtime_tx(pool, org_id).await?;
                store_chain_tx(&mut tx, &t).await?;
                tx.commit().await.map_err(db)?;
                report.facts_persisted += 1;
            }
            Err(err) => eprintln!(
                "orbitra-indexer preparation ledger unread org={org_id} err={}",
                redact_error_detail(&err)
            ),
        }
    }
    Ok(())
}

/// The closed-ledger result of `tx_hash`. Anything missing or inconsistent is an error, never a result.
async fn finalized_stellar_tx(
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
    tx_hash: &str,
) -> Result<ChainTransaction, String> {
    let hash = strip_hex32_raw(tx_hash).ok_or("invalid transaction hash")?;
    let res = soroban_result(http, cfg, "getTransaction", json!({"hash": hash})).await?;
    let text = |k: &str| res.get(k).and_then(Value::as_str).unwrap_or("");
    let result = match text("status") {
        "SUCCESS" => Outcome::Confirmed,
        "FAILED" => Outcome::Failed,
        other => return Err(format!("transaction status {other:?}")),
    };
    let envelope = b64_decode(text("envelopeXdr"))
        .ok()
        .and_then(|raw| TransactionEnvelope::from_xdr(&raw, Limits::none()).ok())
        .ok_or("transaction envelope missing or invalid")?;
    let passphrase = stellar_network_passphrase("stellar:testnet").ok_or("unknown network")?;
    if strip_hex32_raw(&compute_stellar_tx_hash(&envelope, passphrase)?) != Some(hash.clone()) {
        return Err("transaction envelope does not match the hash".to_owned());
    }
    let receipt = b64_decode(text("resultXdr"))
        .ok()
        .and_then(|raw| TransactionResult::from_xdr(&raw, Limits::none()).ok())
        .ok_or("transaction result missing or invalid")?;
    if matches!(receipt.result, TransactionResultResult::TxSuccess(_))
        != (result == Outcome::Confirmed)
    {
        return Err("transaction status and result disagree".to_owned());
    }
    let ledger = res
        .get("ledger")
        .and_then(Value::as_u64)
        .filter(|l| *l > 0)
        .ok_or("ledger missing")?;
    let ledgers = soroban_result(
        http,
        cfg,
        "getLedgers",
        json!({"startLedger": ledger, "pagination": {"limit": 1}}),
    )
    .await?;
    let head = ledgers.pointer("/ledgers/0").unwrap_or(&Value::Null);
    if head.get("sequence").and_then(Value::as_u64) != Some(ledger) {
        return Err("ledger not returned".to_owned());
    }
    let block_hash = head
        .get("hash")
        .and_then(Value::as_str)
        .and_then(normalize_hex32_strict)
        .ok_or("ledger hash missing")?;
    let network = NetworkId::StellarTestnet;
    Ok(ChainTransaction {
        id: deterministic_uuid("orb_chain_transaction", &format!("{org_id}:0x{hash}")),
        org_id: org_id.to_owned(),
        fee_asset: default_fee_asset(&network).to_owned(),
        network,
        tx_hash: format!("0x{hash}"),
        height: ledger.to_string(),
        block_hash,
        result,
        fee: receipt.fee_charged.max(0).to_string(),
        observed_at: now_utc_rfc3339(),
    })
}

async fn run_preparation_job(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    org_id: &str,
    pjob: &LeasedPreparationJob,
    report: &mut DaemonCycleReport,
) -> Result<(), String> {
    if pjob.projection_state == "APPLIED" {
        complete_prep_outbox_only(pool, org_id, &pjob.job_id, "CONFIRMED").await?;
        report.jobs_settled += 1;
        return Ok(());
    }
    if pjob.projection_state == "QUARANTINED" {
        complete_prep_outbox_only(pool, org_id, &pjob.job_id, "FAILED").await?;
        report.dead_lettered += 1;
        return Ok(());
    }
    match observe_soroban_preparation_tx(
        http,
        &cfg.soroban_rpc_url,
        pjob,
        SorobanVerifyPolicy::StrictXdr,
    )
    .await
    {
        SorobanTxObservation::VerifiedSuccess(obs) => {
            let settled = apply_preparation_finality_tx(pool, org_id, pjob, &obs).await?;
            if settled {
                report.jobs_settled += 1;
            } else {
                report.dead_lettered += 1;
            }
        }
        SorobanTxObservation::Mismatch { reason } => {
            eprintln!(
                "orbitra-indexer quarantining mismatch org={} prep={} subject={} treasury={} phase={} reason={}",
                org_id, pjob.prep_id, pjob.subject_id, pjob.treasury_id, pjob.phase, reason
            );
            quarantine_preparation_tx(
                pool,
                org_id,
                &pjob.prep_id,
                &pjob.job_id,
                &format!("soroban_observation_mismatch:{reason}"),
            )
            .await?;
            report.dead_lettered += 1;
        }
        SorobanTxObservation::FailedOnchain { .. } => {
            mark_preparation_failed_tx(pool, org_id, pjob, "ONCHAIN_FAILED").await?;
            report.jobs_settled += 1;
        }
        SorobanTxObservation::NotFoundOrUnknown => {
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
    Ok(())
}

const QUARANTINE_UNSUPPORTED_OR_MALFORMED: &str = "unsupported_or_malformed_action";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SorobanVerifyPolicy {
    StrictXdr,
    #[allow(dead_code)]
    AllowMockJsonFallback,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct VerifiedSorobanObservation {
    observation_uuid: String,
    ledger: Option<u64>,
    envelope_sha256: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum SorobanTxObservation {
    VerifiedSuccess(VerifiedSorobanObservation),
    FailedOnchain { reason: String },
    Mismatch { reason: String },
    NotFoundOrUnknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PrepActionKind {
    CreateTreasury,
    ActivatePolicy,
    RevokePolicy,
    CreateDelegation,
    RevokeDelegation,
    PauseTreasury,
    ResumeTreasury,
    ApproveFunding,
    ApproveIntent,
    IntentPhase,
    IntentRetry,
    IntentReclaim,
    LegacyQuarantined,
}

impl PrepActionKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::CreateTreasury => "CREATE_TREASURY",
            Self::ActivatePolicy => "ACTIVATE_POLICY",
            Self::RevokePolicy => "REVOKE_POLICY",
            Self::CreateDelegation => "CREATE_DELEGATION",
            Self::RevokeDelegation => "REVOKE_DELEGATION",
            Self::PauseTreasury => "PAUSE_TREASURY",
            Self::ResumeTreasury => "RESUME_TREASURY",
            Self::ApproveFunding => "APPROVE_FUNDING",
            Self::ApproveIntent => "APPROVE_INTENT",
            Self::IntentPhase => "INTENT_PHASE",
            Self::IntentRetry => "INTENT_RETRY",
            Self::IntentReclaim => "INTENT_RECLAIM",
            Self::LegacyQuarantined => "LEGACY_QUARANTINED",
        }
    }

    fn variant_name(self) -> &'static str {
        match self {
            Self::CreateTreasury => "CreateTreasury",
            Self::ActivatePolicy => "ActivatePolicy",
            Self::RevokePolicy => "RevokePolicy",
            Self::CreateDelegation => "CreateDelegation",
            Self::RevokeDelegation => "RevokeDelegation",
            Self::PauseTreasury => "PauseTreasury",
            Self::ResumeTreasury => "ResumeTreasury",
            Self::ApproveFunding => "ApproveFunding",
            Self::ApproveIntent => "ApproveIntent",
            Self::IntentPhase => "IntentPhase",
            Self::IntentRetry => "IntentRetry",
            Self::IntentReclaim => "IntentReclaim",
            Self::LegacyQuarantined => "LegacyQuarantined",
        }
    }
}

impl TryFrom<&str> for PrepActionKind {
    type Error = &'static str;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "CREATE_TREASURY" => Ok(Self::CreateTreasury),
            "ACTIVATE_POLICY" => Ok(Self::ActivatePolicy),
            "REVOKE_POLICY" => Ok(Self::RevokePolicy),
            "CREATE_DELEGATION" => Ok(Self::CreateDelegation),
            "REVOKE_DELEGATION" => Ok(Self::RevokeDelegation),
            "PAUSE_TREASURY" => Ok(Self::PauseTreasury),
            "RESUME_TREASURY" => Ok(Self::ResumeTreasury),
            "APPROVE_FUNDING" => Ok(Self::ApproveFunding),
            "APPROVE_INTENT" => Ok(Self::ApproveIntent),
            "INTENT_PHASE" => Ok(Self::IntentPhase),
            "INTENT_RETRY" => Ok(Self::IntentRetry),
            "INTENT_RECLAIM" => Ok(Self::IntentReclaim),
            "LEGACY_QUARANTINED" => Ok(Self::LegacyQuarantined),
            _ => Err(QUARANTINE_UNSUPPORTED_OR_MALFORMED),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IntentPhaseKind {
    Approve,
    Reserve,
    Dispatch,
    Void,
    /// Inbound `mint_and_forward`; `observe_inbound` credits it from the chain.
    Mint,
}

impl TryFrom<&str> for IntentPhaseKind {
    type Error = &'static str;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "APPROVE" => Ok(Self::Approve),
            "RESERVE" => Ok(Self::Reserve),
            "DISPATCH" => Ok(Self::Dispatch),
            "VOID" => Ok(Self::Void),
            "MINT" => Ok(Self::Mint),
            _ => Err("unsupported_intent_phase"),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct CreateTreasuryPayload {
    treasury_id: String,
    name: String,
    contract: String,
    #[serde(default)]
    epoch: String,
    #[serde(default)]
    admins: Vec<String>,
    #[serde(default)]
    operators: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct ActivatePolicyPayload {
    treasury_id: String,
    policy_id: String,
    digest: String,
}

#[derive(Clone, Debug, Deserialize)]
struct RevokePolicyPayload {
    treasury_id: String,
    policy_id: String,
    digest: String,
}

#[derive(Clone, Debug, Deserialize)]
struct DelegationPayload {
    // The API stores its wire `Delegation`, which is camelCase.
    id: String,
    #[serde(alias = "orgId")]
    org_id: String,
    #[serde(alias = "treasuryId")]
    treasury_id: String,
    #[serde(alias = "userId")]
    user_id: String,
    route: String,
    asset: String,
    cap: String,
    #[serde(alias = "expiresAt")]
    expires_at: String,
    #[serde(default)]
    revoked: bool,
}

#[derive(Clone, Debug, Deserialize)]
struct CreateDelegationPayload {
    treasury_id: String,
    delegation: DelegationPayload,
    grant_id: String,
}

#[derive(Clone, Debug, Deserialize)]
struct RevokeDelegationPayload {
    treasury_id: String,
    delegation_id: String,
}

#[derive(Clone, Debug, Deserialize)]
struct TreasuryTogglePayload {
    treasury_id: String,
}

#[derive(Clone, Debug, Deserialize)]
struct ApproveFundingPayload {
    treasury_id: String,
    contract: String,
    asset: String,
    amount: String,
    network: String,
    funding_digest: String,
    signer: String,
    until: u64,
}

#[derive(Clone, Debug, Deserialize)]
struct ApproveIntentPayload {
    intent_id: String,
    approver_user_id: String,
    approver_wallet: String,
    digest: String,
    approve: bool,
    expiry: String,
}

#[derive(Clone, Debug, Deserialize)]
struct IntentPhasePayload {
    intent_id: String,
    phase: String,
    digest: String,
}

#[derive(Clone, Debug, Deserialize)]
struct IntentRetryPayload {
    intent_id: String,
    attempt: u32,
    digest: String,
}

#[derive(Clone, Debug, Deserialize)]
struct IntentReclaimPayload {
    intent_id: String,
    digest: String,
}

#[derive(Clone, Debug, Deserialize)]
struct LegacyQuarantinedPayload {
    #[serde(default)]
    reason: String,
}

pub(crate) enum ProjectionError {
    Quarantine { reason: String },
    Database(String),
}

impl ProjectionError {
    fn malformed(detail: impl Into<String>) -> Self {
        let _ = detail.into();
        Self::Quarantine {
            reason: QUARANTINE_UNSUPPORTED_OR_MALFORMED.to_owned(),
        }
    }

    fn quarantine(reason: impl Into<String>) -> Self {
        Self::Quarantine {
            reason: truncate_quarantine_reason(&reason.into()),
        }
    }

    fn db(context: &str, err: sqlx::Error) -> Self {
        Self::Database(format!("{context}: {err}"))
    }
}

fn is_known_variant_key(key: &str) -> bool {
    PrepActionKind::try_from(key).is_ok()
        || matches!(
            key,
            "CreateTreasury"
                | "ActivatePolicy"
                | "RevokePolicy"
                | "CreateDelegation"
                | "RevokeDelegation"
                | "PauseTreasury"
                | "ResumeTreasury"
                | "ApproveFunding"
                | "ApproveIntent"
                | "IntentPhase"
                | "IntentRetry"
                | "IntentReclaim"
                | "LegacyQuarantined"
        )
}

fn parse_action_payload<T: DeserializeOwned>(
    raw: Option<&Value>,
    expected_kind: PrepActionKind,
) -> Result<T, ProjectionError> {
    let val = raw.ok_or_else(|| ProjectionError::malformed("missing_action_payload"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| ProjectionError::malformed("action_payload_not_object"))?;
    let candidate = if obj.len() == 1 {
        let (only_key, inner) = obj.iter().next().expect("len == 1");
        if only_key == expected_kind.variant_name() || only_key == expected_kind.as_str() {
            inner
        } else if is_known_variant_key(only_key) {
            return Err(ProjectionError::malformed(format!(
                "action_payload_variant_mismatch:{only_key}"
            )));
        } else {
            val
        }
    } else {
        val
    };
    if let Some(inner_obj) = candidate.as_object() {
        for tag_field in ["kind", "type", "action_kind"] {
            if let Some(tag_val) = inner_obj.get(tag_field).and_then(Value::as_str) {
                if tag_val != expected_kind.as_str() && tag_val != expected_kind.variant_name() {
                    return Err(ProjectionError::malformed(format!(
                        "action_payload_tag_mismatch:{tag_val}"
                    )));
                }
            }
        }
    }
    serde_json::from_value::<T>(candidate.clone())
        .map_err(|e| ProjectionError::malformed(format!("invalid_action_payload:{e}")))
}

#[derive(Clone, Debug)]
struct LeasedPreparationJob {
    job_id: String,
    prep_id: String,
    subject_id: String,
    treasury_id: String,
    phase: String,
    signer: String,
    network: String,
    tx_hash: String,
    action_kind: String,
    action_payload: Option<Value>,
    projection_state: String,
    expected_contract: Option<String>,
    expected_signed_xdr_sha256: Option<String>,
    attempts: i32,
}

/// Durable pre-burn evidence for the preparation whose tx hash is `tx`. None = no snapshot (Pending).
/// Contested = another outflow from the same burner may fall between snapshot and burn. Only
/// Tallyrail preparations are visible here; outflows by other signers of the burner are not.
async fn load_pre_burn_evidence(
    pool: &PgPool,
    tx: &ChainTransaction,
) -> Result<Option<PreBurn>, String> {
    let mut db = pool
        .begin()
        .await
        .map_err(|e| format!("begin pre-burn tx: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(&tx.org_id)
        .execute(&mut *db)
        .await
        .map_err(|e| format!("pre-burn set_config: {e}"))?;
    let bare = tx.tx_hash.trim_start_matches("0x").to_ascii_lowercase();
    let row = sqlx::query(
        "SELECT s.burner AS burner, s.balance::text AS balance, \
                EXISTS (SELECT 1 FROM orb_burn_snapshot o \
                          JOIN orb_preparation op ON op.id = o.preparation_id AND op.org_id = o.org_id \
                         WHERE o.org_id = s.org_id AND o.burner = s.burner \
                           AND o.preparation_id <> s.preparation_id \
                           AND NOT (o.taken_at < s.taken_at AND op.projection_state IN ('APPLIED','QUARANTINED')) \
                           AND NOT (op.closed AND op.tx_hash IS NULL) \
                           AND op.projection_state <> 'FAILED') AS contested \
           FROM orb_burn_snapshot s JOIN orb_preparation p ON p.id = s.preparation_id AND p.org_id = s.org_id \
          WHERE s.org_id = $1::uuid AND lower(replace(p.tx_hash, '0x', '')) = $2",
    )
    .bind(&tx.org_id)
    .bind(&bare)
    .fetch_optional(&mut *db)
    .await
    .map_err(|e| format!("load pre-burn snapshot: {e}"))?;
    db.commit()
        .await
        .map_err(|e| format!("commit pre-burn: {e}"))?;
    let Some(row) = row else { return Ok(None) };
    if row.get::<bool, _>("contested") {
        return Ok(Some(PreBurn::Contested));
    }
    let balance = row
        .get::<String, _>("balance")
        .parse::<u64>()
        .map_err(|_| "pre-burn balance out of range".to_owned())?;
    Ok(Some(PreBurn::Snapshot {
        burner: row.get("burner"),
        balance,
    }))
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
                COALESCE(p.subject_id::text, j.subject_id::text) AS subject_id, \
                COALESCE(p.treasury_id::text, i.treasury_id::text, '') AS treasury_id, \
                COALESCE(p.phase, '') AS phase, \
                COALESCE(p.signer, '') AS signer, \
                COALESCE(p.network, '') AS network, \
                p.tx_hash AS tx_hash, p.action_kind AS action_kind, p.action_payload AS action_payload, \
                p.projection_state AS projection_state, \
                t.contract AS expected_contract, \
                (SELECT bl.signed_xdr_sha256 \
                 FROM orb_broadcast_lease bl \
                 WHERE bl.org_id = p.org_id AND bl.preparation_id = p.id AND bl.tx_hash = p.tx_hash \
                 ORDER BY bl.row_no DESC LIMIT 1) AS expected_signed_xdr_sha256 \
         FROM orb_outbox_job j \
         JOIN orb_preparation p ON p.org_id = j.org_id AND p.id = j.subject_id \
         LEFT JOIN orb_intent i ON i.org_id = p.org_id AND i.id = p.subject_id \
         LEFT JOIN orb_treasury t ON t.org_id = p.org_id AND t.id = COALESCE(p.treasury_id, i.treasury_id) \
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
        let subject_id: String = r.get("subject_id");
        let treasury_id: String = r.get("treasury_id");
        let phase: String = r.get("phase");
        let signer: String = r.get("signer");
        let network: String = r.get("network");
        let tx_hash: String = r.get("tx_hash");
        let action_kind: String = r.get("action_kind");
        let action_payload: Option<Value> = r.get("action_payload");
        let projection_state: String = r.get("projection_state");
        let expected_contract: Option<String> = r.get("expected_contract");
        let expected_signed_xdr_sha256: Option<String> = r.get("expected_signed_xdr_sha256");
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
            subject_id,
            treasury_id,
            phase,
            signer,
            network,
            tx_hash,
            action_kind,
            action_payload,
            projection_state,
            expected_contract,
            expected_signed_xdr_sha256,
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
    job: &LeasedPreparationJob,
    policy: SorobanVerifyPolicy,
) -> SorobanTxObservation {
    let url = rpc_url.trim();
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") {
        return SorobanTxObservation::NotFoundOrUnknown;
    }
    let Some(clean_hash) = strip_hex32_raw(&job.tx_hash) else {
        return SorobanTxObservation::Mismatch {
            reason: "invalid_tx_hash".to_owned(),
        };
    };
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getTransaction",
        "params": { "hash": clean_hash }
    });
    let Ok(resp) = http.post(url).json(&body).send().await else {
        return SorobanTxObservation::NotFoundOrUnknown;
    };
    if !resp.status().is_success() {
        return SorobanTxObservation::NotFoundOrUnknown;
    }
    let Ok(val) = resp.json::<Value>().await else {
        return SorobanTxObservation::NotFoundOrUnknown;
    };
    let Some(result) = val.get("result").filter(|v| v.is_object()) else {
        return SorobanTxObservation::NotFoundOrUnknown;
    };
    verify_soroban_get_transaction_result(result, job, policy)
}

fn verify_soroban_get_transaction_result(
    result: &Value,
    job: &LeasedPreparationJob,
    policy: SorobanVerifyPolicy,
) -> SorobanTxObservation {
    let status = result
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_uppercase();
    match status.as_str() {
        "FAILED" => {
            return SorobanTxObservation::FailedOnchain {
                reason: "rpc_status_failed".to_owned(),
            };
        }
        "SUCCESS" => {}
        _ => return SorobanTxObservation::NotFoundOrUnknown,
    }

    let Some(expected_tx_hash) = strip_hex32_raw(&job.tx_hash) else {
        return SorobanTxObservation::Mismatch {
            reason: "invalid_expected_tx_hash".to_owned(),
        };
    };
    if let Some(rpc_hash) = result.get("txHash").and_then(Value::as_str) {
        if strip_hex32_raw(rpc_hash).as_deref() != Some(expected_tx_hash.as_str()) {
            return SorobanTxObservation::Mismatch {
                reason: "rpc_tx_hash_mismatch".to_owned(),
            };
        }
    }

    let ledger = result.get("ledger").and_then(Value::as_u64);
    let expected_contract = match resolve_expected_contract(job) {
        Ok(c) => c,
        Err(reason) => return SorobanTxObservation::Mismatch { reason },
    };

    if let Some(res_xdr_b64) = result
        .get("resultXdr")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let Ok(raw) = b64_decode(res_xdr_b64) else {
            return SorobanTxObservation::Mismatch {
                reason: "invalid_result_xdr_base64".to_owned(),
            };
        };
        let Ok(tx_res) = TransactionResult::from_xdr(&raw, Limits::none()) else {
            return SorobanTxObservation::Mismatch {
                reason: "invalid_result_xdr".to_owned(),
            };
        };
        if !matches!(
            tx_res.result,
            TransactionResultResult::TxSuccess(_)
                | TransactionResultResult::TxFeeBumpInnerSuccess(_)
        ) {
            return SorobanTxObservation::FailedOnchain {
                reason: "result_xdr_not_success".to_owned(),
            };
        }
    }

    let envelope_b64 = result
        .get("envelopeXdr")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let meta_b64 = result
        .get("resultMetaXdr")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(env_b64) = envelope_b64 {
        let Ok(env_bytes) = b64_decode(env_b64) else {
            return SorobanTxObservation::Mismatch {
                reason: "invalid_envelope_xdr_base64".to_owned(),
            };
        };
        let env_sha256_raw_hex = hex_encode_lower(&sha256_bytes(&env_bytes));
        let env_sha256_b64_hex = hex_encode_lower(&sha256_bytes(env_b64.as_bytes()));
        if let Some(expected_lease_sha) = job
            .expected_signed_xdr_sha256
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let Some(expected_norm) = strip_hex32_raw(expected_lease_sha) else {
                return SorobanTxObservation::Mismatch {
                    reason: "invalid_expected_signed_xdr_sha256".to_owned(),
                };
            };
            if env_sha256_raw_hex != expected_norm && env_sha256_b64_hex != expected_norm {
                return SorobanTxObservation::Mismatch {
                    reason: "signed_xdr_sha256_mismatch".to_owned(),
                };
            }
        }
        let Ok(envelope) = TransactionEnvelope::from_xdr(&env_bytes, Limits::none()) else {
            return SorobanTxObservation::Mismatch {
                reason: "invalid_envelope_xdr".to_owned(),
            };
        };
        if let Some(passphrase) = stellar_network_passphrase(&job.network) {
            match compute_stellar_tx_hash(&envelope, passphrase) {
                Ok(computed) if computed == expected_tx_hash => {}
                Ok(_) => {
                    return SorobanTxObservation::Mismatch {
                        reason: "envelope_tx_hash_mismatch".to_owned(),
                    };
                }
                Err(_) => {
                    return SorobanTxObservation::Mismatch {
                        reason: "envelope_tx_hash_compute_failed".to_owned(),
                    };
                }
            }
        }
        let Some(expected_signer_key) = decode_stellar_account_key(&job.signer) else {
            return SorobanTxObservation::Mismatch {
                reason: "invalid_preparation_signer".to_owned(),
            };
        };
        if extract_envelope_signer_key(&envelope) != expected_signer_key {
            return SorobanTxObservation::Mismatch {
                reason: "envelope_source_account_mismatch".to_owned(),
            };
        }

        let mut observed_contracts = extract_envelope_contract_ids(&envelope);
        if let Some(m_b64) = meta_b64 {
            let Ok(meta_bytes) = b64_decode(m_b64) else {
                return SorobanTxObservation::Mismatch {
                    reason: "invalid_result_meta_xdr_base64".to_owned(),
                };
            };
            let Ok(meta) = TransactionMeta::from_xdr(&meta_bytes, Limits::none()) else {
                return SorobanTxObservation::Mismatch {
                    reason: "invalid_result_meta_xdr".to_owned(),
                };
            };
            extract_meta_contract_ids(&meta, &mut observed_contracts);
        }

        if let Some(contract_str) = expected_contract {
            let Some(expected_cid) = decode_stellar_contract_id(&contract_str) else {
                return SorobanTxObservation::Mismatch {
                    reason: "invalid_expected_contract_id".to_owned(),
                };
            };
            if !observed_contracts.contains(&expected_cid) {
                return SorobanTxObservation::Mismatch {
                    reason: "expected_contract_not_invoked_or_emitted".to_owned(),
                };
            }
        }
        let ledger_s = ledger.map(|l| l.to_string()).unwrap_or_default();
        let obs_uuid = deterministic_uuid(
            "orb_soroban_observation",
            &format!(
                "{}:{}:{ledger_s}:{env_sha256_raw_hex}",
                job.prep_id, expected_tx_hash
            ),
        );
        return SorobanTxObservation::VerifiedSuccess(VerifiedSorobanObservation {
            observation_uuid: obs_uuid,
            ledger,
            envelope_sha256: Some(format!("0x{env_sha256_raw_hex}")),
        });
    }

    if policy == SorobanVerifyPolicy::StrictXdr {
        return SorobanTxObservation::Mismatch {
            reason: "missing_envelope_xdr".to_owned(),
        };
    }

    let rpc_source = result
        .get("sourceAccount")
        .or_else(|| result.get("source_account"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(rpc_source) = rpc_source else {
        return SorobanTxObservation::Mismatch {
            reason: "missing_mock_source_account".to_owned(),
        };
    };
    let signer_matches = match (
        decode_stellar_account_key(&job.signer),
        decode_stellar_account_key(rpc_source),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => job.signer.trim() == rpc_source,
    };
    if !signer_matches {
        return SorobanTxObservation::Mismatch {
            reason: "mock_source_account_mismatch".to_owned(),
        };
    }
    if let Some(contract_str) = expected_contract {
        let mut mock_contracts = Vec::new();
        if let Some(c) = result
            .get("contractId")
            .or_else(|| result.get("contract_id"))
            .and_then(Value::as_str)
        {
            mock_contracts.push(c.trim());
        }
        if let Some(arr) = result.get("contracts").and_then(Value::as_array) {
            for item in arr {
                if let Some(c) = item.as_str() {
                    mock_contracts.push(c.trim());
                }
            }
        }
        let expected_cid = decode_stellar_contract_id(&contract_str);
        let ok_contract = mock_contracts.iter().any(|c| match expected_cid {
            Some(exp) => decode_stellar_contract_id(c) == Some(exp),
            None => *c == contract_str.trim(),
        });
        if !ok_contract {
            return SorobanTxObservation::Mismatch {
                reason: "mock_contract_mismatch".to_owned(),
            };
        }
    }
    let ledger_s = ledger.map(|l| l.to_string()).unwrap_or_default();
    let obs_uuid = deterministic_uuid(
        "orb_soroban_observation_mock",
        &format!(
            "{}:{}:{ledger_s}:{rpc_source}",
            job.prep_id, expected_tx_hash
        ),
    );
    SorobanTxObservation::VerifiedSuccess(VerifiedSorobanObservation {
        observation_uuid: obs_uuid,
        ledger,
        envelope_sha256: None,
    })
}

fn resolve_expected_contract(job: &LeasedPreparationJob) -> Result<Option<String>, String> {
    // The inbound mint calls Circle's forwarder, not the treasury.
    if job.phase == "MINT" {
        return Ok(Some(STELLAR_FORWARDER.to_owned()));
    }
    let from_db = job
        .expected_contract
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let from_payload = match PrepActionKind::try_from(job.action_kind.as_str()) {
        Ok(PrepActionKind::CreateTreasury) => parse_action_payload::<CreateTreasuryPayload>(
            job.action_payload.as_ref(),
            PrepActionKind::CreateTreasury,
        )
        .ok()
        .map(|p| p.contract.trim().to_owned())
        .filter(|s| !s.is_empty()),
        Ok(PrepActionKind::ApproveFunding) => parse_action_payload::<ApproveFundingPayload>(
            job.action_payload.as_ref(),
            PrepActionKind::ApproveFunding,
        )
        .ok()
        .map(|p| p.contract.trim().to_owned())
        .filter(|s| !s.is_empty()),
        _ => None,
    };
    match (from_db, from_payload) {
        (Some(db_c), Some(pay_c)) => {
            let same = match (
                decode_stellar_contract_id(&db_c),
                decode_stellar_contract_id(&pay_c),
            ) {
                (Some(a), Some(b)) => a == b,
                _ => db_c == pay_c,
            };
            if !same {
                return Err("treasury_and_payload_contract_mismatch".to_owned());
            }
            Ok(Some(db_c))
        }
        (Some(db_c), None) => Ok(Some(db_c)),
        (None, Some(pay_c)) => Ok(Some(pay_c)),
        (None, None) => Ok(None),
    }
}

fn muxed_account_ed25519(acc: &MuxedAccount) -> [u8; 32] {
    match acc {
        MuxedAccount::Ed25519(k) => k.0,
        MuxedAccount::MuxedEd25519(m) => m.ed25519.0,
    }
}

fn extract_envelope_signer_key(envelope: &TransactionEnvelope) -> [u8; 32] {
    match envelope {
        TransactionEnvelope::TxV0(e) => e.tx.source_account_ed25519.0,
        TransactionEnvelope::Tx(e) => muxed_account_ed25519(&e.tx.source_account),
        TransactionEnvelope::TxFeeBump(e) => match &e.tx.inner_tx {
            FeeBumpTransactionInnerTx::Tx(inner) => muxed_account_ed25519(&inner.tx.source_account),
        },
    }
}

fn extract_envelope_operations(envelope: &TransactionEnvelope) -> &[Operation] {
    match envelope {
        TransactionEnvelope::TxV0(e) => e.tx.operations.as_slice(),
        TransactionEnvelope::Tx(e) => e.tx.operations.as_slice(),
        TransactionEnvelope::TxFeeBump(e) => match &e.tx.inner_tx {
            FeeBumpTransactionInnerTx::Tx(inner) => inner.tx.operations.as_slice(),
        },
    }
}

fn xdr_fixed_32_bytes<T: WriteXdr>(val: &T) -> Option<[u8; 32]> {
    val.to_xdr(Limits::none()).ok()?.try_into().ok()
}

fn sc_address_contract_bytes(addr: &ScAddress) -> Option<[u8; 32]> {
    match addr {
        ScAddress::Contract(c) => xdr_fixed_32_bytes(c),
        _ => None,
    }
}

fn collect_auth_invocation_contracts(
    inv: &SorobanAuthorizedInvocation,
    out: &mut HashSet<[u8; 32]>,
) {
    if let SorobanAuthorizedFunction::ContractFn(args) = &inv.function {
        if let Some(cid) = sc_address_contract_bytes(&args.contract_address) {
            out.insert(cid);
        }
    }
    for sub in inv.sub_invocations.iter() {
        collect_auth_invocation_contracts(sub, out);
    }
}

fn extract_envelope_contract_ids(envelope: &TransactionEnvelope) -> HashSet<[u8; 32]> {
    let mut contracts = HashSet::new();
    for op in extract_envelope_operations(envelope) {
        if let OperationBody::InvokeHostFunction(invoke_op) = &op.body {
            if let HostFunction::InvokeContract(args) = &invoke_op.host_function {
                if let Some(cid) = sc_address_contract_bytes(&args.contract_address) {
                    contracts.insert(cid);
                }
            }
            for auth_entry in invoke_op.auth.iter() {
                collect_auth_invocation_contracts(&auth_entry.root_invocation, &mut contracts);
            }
        }
    }
    contracts
}

fn collect_ledger_changes_contracts(
    changes: &[stellar_xdr::curr::LedgerEntryChange],
    out: &mut HashSet<[u8; 32]>,
) {
    for ch in changes {
        let entry_opt = match ch {
            stellar_xdr::curr::LedgerEntryChange::Created(e)
            | stellar_xdr::curr::LedgerEntryChange::Updated(e)
            | stellar_xdr::curr::LedgerEntryChange::State(e)
            | stellar_xdr::curr::LedgerEntryChange::Restored(e) => Some(&e.data),
            stellar_xdr::curr::LedgerEntryChange::Removed(_) => None,
        };
        if let Some(LedgerEntryData::ContractData(cd)) = entry_opt {
            if let Some(cid) = sc_address_contract_bytes(&cd.contract) {
                out.insert(cid);
            }
        }
    }
}

fn extract_meta_contract_ids(meta: &TransactionMeta, out: &mut HashSet<[u8; 32]>) {
    match meta {
        TransactionMeta::V3(v3) => {
            collect_ledger_changes_contracts(v3.tx_changes_after.as_slice(), out);
            for op_meta in v3.operations.iter() {
                collect_ledger_changes_contracts(op_meta.changes.as_slice(), out);
            }
            if let Some(soroban) = &v3.soroban_meta {
                for ev in soroban.events.iter() {
                    if let Some(cid) = ev.contract_id.as_ref().and_then(xdr_fixed_32_bytes) {
                        out.insert(cid);
                    }
                }
                for diag in soroban.diagnostic_events.iter() {
                    if diag.in_successful_contract_call {
                        if let Some(cid) =
                            diag.event.contract_id.as_ref().and_then(xdr_fixed_32_bytes)
                        {
                            out.insert(cid);
                        }
                    }
                }
            }
        }
        TransactionMeta::V4(v4) => {
            collect_ledger_changes_contracts(v4.tx_changes_after.as_slice(), out);
            for op_meta in v4.operations.iter() {
                collect_ledger_changes_contracts(op_meta.changes.as_slice(), out);
                for ev in op_meta.events.iter() {
                    if let Some(cid) = ev.contract_id.as_ref().and_then(xdr_fixed_32_bytes) {
                        out.insert(cid);
                    }
                }
            }
            for diag in v4.diagnostic_events.iter() {
                if diag.in_successful_contract_call {
                    if let Some(cid) = diag.event.contract_id.as_ref().and_then(xdr_fixed_32_bytes)
                    {
                        out.insert(cid);
                    }
                }
            }
        }
        _ => {}
    }
}

fn stellar_network_passphrase(network: &str) -> Option<&'static str> {
    match network.trim().to_ascii_uppercase().as_str() {
        "STELLAR:TESTNET" | "STELLAR_TESTNET" | "TESTNET" | "TEST SDF NETWORK ; SEPTEMBER 2015" => {
            Some("Test SDF Network ; September 2015")
        }
        "STELLAR:PUBLIC"
        | "STELLAR:MAINNET"
        | "STELLAR_MAINNET"
        | "STELLAR_PUBLIC"
        | "MAINNET"
        | "PUBLIC"
        | "PUBLIC GLOBAL STELLAR NETWORK ; SEPTEMBER 2015" => {
            Some("Public Global Stellar Network ; September 2015")
        }
        "STELLAR:FUTURENET" | "STELLAR_FUTURENET" | "FUTURENET" => {
            Some("Test SDF Future Network ; October 2022")
        }
        "STELLAR:LOCAL" | "STELLAR_LOCAL" | "LOCAL" | "STANDALONE" => {
            Some("Standalone Network ; February 2017")
        }
        _ => None,
    }
}

fn compute_stellar_tx_hash(
    envelope: &TransactionEnvelope,
    passphrase: &str,
) -> Result<String, &'static str> {
    let network_id = stellar_xdr::curr::Hash(sha256_bytes(passphrase.as_bytes()));
    let tagged_transaction = match envelope {
        TransactionEnvelope::TxV0(e) => {
            let upgraded = XdrTransaction {
                source_account: MuxedAccount::Ed25519(e.tx.source_account_ed25519.clone()),
                fee: e.tx.fee,
                seq_num: e.tx.seq_num.clone(),
                cond: match e.tx.time_bounds.clone() {
                    Some(tb) => Preconditions::Time(tb),
                    None => Preconditions::None,
                },
                memo: e.tx.memo.clone(),
                operations: e.tx.operations.clone(),
                ext: TransactionExt::V0,
            };
            TransactionSignaturePayloadTaggedTransaction::Tx(upgraded)
        }
        TransactionEnvelope::Tx(e) => {
            TransactionSignaturePayloadTaggedTransaction::Tx(e.tx.clone())
        }
        TransactionEnvelope::TxFeeBump(e) => {
            TransactionSignaturePayloadTaggedTransaction::TxFeeBump(e.tx.clone())
        }
    };
    let payload = TransactionSignaturePayload {
        network_id,
        tagged_transaction,
    };
    let raw = payload
        .to_xdr(Limits::none())
        .map_err(|_| "tx_payload_xdr_failed")?;
    Ok(hex_encode_lower(&sha256_bytes(&raw)))
}

struct LockedPreparation {
    id: String,
    org_id: String,
    subject_id: String,
    treasury_id: String,
    signer: String,
    tx_hash: String,
    action_kind: String,
    action_payload: Option<Value>,
    projection_state: String,
}

async fn apply_preparation_finality_tx(
    pool: &PgPool,
    org_id: &str,
    job: &LeasedPreparationJob,
    obs: &VerifiedSorobanObservation,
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

    let prep_row = sqlx::query(
        "SELECT id::text AS id, org_id::text AS org_id, COALESCE(subject_id::text, '') AS subject_id, \
                COALESCE(treasury_id::text, '') AS treasury_id, COALESCE(signer, '') AS signer, \
                COALESCE(tx_hash, '') AS tx_hash, COALESCE(action_kind, '') AS action_kind, \
                action_payload, COALESCE(projection_state, 'UNAPPLIED') AS projection_state \
         FROM orb_preparation WHERE id = $1::uuid AND org_id = $2::uuid FOR UPDATE",
    )
    .bind(&job.prep_id)
    .bind(org_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| format!("lock orb_preparation: {e}"))?;

    let Some(row) = prep_row else {
        sqlx::query(
            "UPDATE orb_outbox_job SET outcome = 'FAILED', lease_until = now() \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job.job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("fail missing prep outbox job: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit missing prep: {e}"))?;
        return Ok(false);
    };

    let prep = LockedPreparation {
        id: row.get("id"),
        org_id: row.get("org_id"),
        subject_id: row.get("subject_id"),
        treasury_id: row.get("treasury_id"),
        signer: row.get("signer"),
        tx_hash: row.get("tx_hash"),
        action_kind: row.get("action_kind"),
        action_payload: row.get("action_payload"),
        projection_state: row.get("projection_state"),
    };
    let _ = &prep.subject_id;

    if prep.projection_state == "APPLIED" {
        sqlx::query(
            "UPDATE orb_outbox_job SET outcome = 'CONFIRMED', lease_until = now() \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job.job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("complete applied outbox job: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit applied job: {e}"))?;
        return Ok(true);
    }

    if prep.projection_state == "QUARANTINED" {
        sqlx::query(
            "UPDATE orb_outbox_job SET outcome = 'FAILED', lease_until = now() \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&job.job_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("quarantine prep job: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit quarantine: {e}"))?;
        return Ok(false);
    }

    let raw_hash = if prep.tx_hash.is_empty() {
        &job.tx_hash
    } else {
        &prep.tx_hash
    };
    let Some(evidence_id) = normalize_hex32_strict(raw_hash) else {
        quarantine_in_tx(
            &mut tx,
            &prep.org_id,
            &prep.id,
            &job.job_id,
            QUARANTINE_UNSUPPORTED_OR_MALFORMED,
        )
        .await?;
        tx.commit()
            .await
            .map_err(|e| format!("commit hash quarantine: {e}"))?;
        return Ok(false);
    };

    let Ok(kind) = PrepActionKind::try_from(prep.action_kind.as_str()) else {
        quarantine_in_tx(
            &mut tx,
            &prep.org_id,
            &prep.id,
            &job.job_id,
            QUARANTINE_UNSUPPORTED_OR_MALFORMED,
        )
        .await?;
        tx.commit()
            .await
            .map_err(|e| format!("commit kind quarantine: {e}"))?;
        return Ok(false);
    };

    sqlx::query("SAVEPOINT sp_prep_projection")
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("savepoint prep projection: {e}"))?;

    match project_action_in_tx(&mut tx, &prep, kind, &evidence_id).await {
        Ok(attached_treasury) => {
            sqlx::query("RELEASE SAVEPOINT sp_prep_projection")
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("release prep projection savepoint: {e}"))?;
            sqlx::query(
                "UPDATE orb_preparation \
                 SET status = 'FINALIZED', closed = true, projection_state = 'APPLIED', \
                     verified_observation_id = $3::uuid, treasury_id = COALESCE($4::uuid, treasury_id), \
                     quarantine_reason = NULL, updated_at = now() \
                 WHERE org_id = $1::uuid AND id = $2::uuid",
            )
            .bind(&prep.org_id)
            .bind(&prep.id)
            .bind(&obs.observation_uuid)
            .bind(attached_treasury.as_deref())
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("finalize orb_preparation: {e}"))?;

            sqlx::query(
                "UPDATE orb_broadcast_lease \
                 SET state = 'FINALIZED', rpc_status = 'SUCCESS', updated_at = now() \
                 WHERE org_id = $1::uuid AND preparation_id = $2::uuid",
            )
            .bind(&prep.org_id)
            .bind(&prep.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("finalize orb_broadcast_lease: {e}"))?;

            sqlx::query(
                "UPDATE orb_outbox_job SET outcome = 'CONFIRMED', lease_until = now() \
                 WHERE org_id = $1::uuid AND id = $2::uuid",
            )
            .bind(&prep.org_id)
            .bind(&job.job_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("complete prep job: {e}"))?;

            tx.commit()
                .await
                .map_err(|e| format!("commit prep finality tx: {e}"))?;
            Ok(true)
        }
        Err(ProjectionError::Quarantine { reason }) => {
            sqlx::query("ROLLBACK TO SAVEPOINT sp_prep_projection")
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("rollback savepoint: {e}"))?;
            sqlx::query("RELEASE SAVEPOINT sp_prep_projection")
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("release savepoint after rollback: {e}"))?;
            quarantine_in_tx(&mut tx, &prep.org_id, &prep.id, &job.job_id, &reason).await?;
            tx.commit()
                .await
                .map_err(|e| format!("commit quarantine after rollback: {e}"))?;
            Ok(false)
        }
        Err(ProjectionError::Database(err_msg)) => {
            let _ = tx.rollback().await;
            Err(err_msg)
        }
    }
}

async fn project_action_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    kind: PrepActionKind,
    evidence_id: &str,
) -> Result<Option<String>, ProjectionError> {
    match kind {
        PrepActionKind::CreateTreasury => project_create_treasury(tx, prep, evidence_id).await,
        PrepActionKind::ActivatePolicy => {
            project_activate_policy(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::RevokePolicy => {
            project_revoke_policy(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::CreateDelegation => {
            project_create_delegation(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::RevokeDelegation => {
            project_revoke_delegation(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::PauseTreasury => {
            project_pause_treasury(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::ResumeTreasury => {
            project_resume_treasury(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::ApproveFunding => {
            project_approve_funding(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::ApproveIntent => {
            project_approve_intent(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::IntentPhase => {
            project_intent_phase(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::IntentRetry => {
            project_intent_retry(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::IntentReclaim => {
            project_intent_reclaim(tx, prep, evidence_id).await?;
            Ok(None)
        }
        PrepActionKind::LegacyQuarantined => {
            let payload = parse_action_payload::<LegacyQuarantinedPayload>(
                prep.action_payload.as_ref(),
                PrepActionKind::LegacyQuarantined,
            )
            .unwrap_or(LegacyQuarantinedPayload {
                reason: String::new(),
            });
            let reason = if payload.reason.trim().is_empty() {
                "legacy_quarantined".to_owned()
            } else {
                format!("legacy_quarantined:{}", payload.reason.trim())
            };
            Err(ProjectionError::quarantine(reason))
        }
    }
}

async fn project_create_treasury(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<Option<String>, ProjectionError> {
    let payload: CreateTreasuryPayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::CreateTreasury)?;
    require_non_empty(&payload.treasury_id, "treasury_id")?;
    require_non_empty(&payload.name, "name")?;
    require_non_empty(&payload.contract, "contract")?;
    let resolved_epoch = normalize_hex32_strict(&payload.epoch)
        .ok_or_else(|| ProjectionError::malformed("invalid_treasury_epoch"))?;
    require_matching_prep_treasury(prep, &payload.treasury_id)?;

    sqlx::query(
        "INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) \
         VALUES ($1::uuid, $2::uuid, $3, $4, $5, false, now()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&payload.treasury_id)
    .bind(&prep.org_id)
    .bind(&payload.name)
    .bind(&payload.contract)
    .bind(&resolved_epoch)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("insert orb_treasury", e))?;

    let exists: Option<String> = sqlx::query_scalar(
        "SELECT id::text FROM orb_treasury WHERE id = $1::uuid AND org_id = $2::uuid",
    )
    .bind(&payload.treasury_id)
    .bind(&prep.org_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("verify orb_treasury ownership", e))?;
    if exists.is_none() {
        return Err(ProjectionError::malformed("treasury_org_collision"));
    }

    let commitment = sha256_hex32(&[
        b"create_treasury",
        payload.treasury_id.as_bytes(),
        payload.name.as_bytes(),
        payload.contract.as_bytes(),
        resolved_epoch.as_bytes(),
        payload.admins.join(",").as_bytes(),
        payload.operators.join(",").as_bytes(),
    ]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &payload.treasury_id,
        &prep.id,
        actor_or_system(&prep.signer),
        "treasury.created",
        evidence_id,
        &commitment,
    )
    .await?;
    Ok(Some(payload.treasury_id))
}

async fn project_activate_policy(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: ActivatePolicyPayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::ActivatePolicy)?;
    require_non_empty(&payload.treasury_id, "treasury_id")?;
    require_non_empty(&payload.policy_id, "policy_id")?;
    require_non_empty(&payload.digest, "digest")?;
    require_matching_prep_treasury(prep, &payload.treasury_id)?;

    let row = sqlx::query(
        "SELECT state, digest FROM orb_policy_version \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid FOR UPDATE",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .bind(&payload.policy_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("lock policy for activation", e))?;
    let Some(row) = row else {
        return Err(ProjectionError::malformed("policy_not_found"));
    };
    let current_state: String = row.get("state");
    let stored_digest: String = row.get("digest");
    if !stored_digest.is_empty() && stored_digest != payload.digest {
        return Err(ProjectionError::malformed("policy_digest_mismatch"));
    }
    if current_state != "DRAFT" {
        return Err(ProjectionError::malformed("policy_not_in_draft_state"));
    }

    sqlx::query(
        "UPDATE orb_policy_version SET state = 'REVOKED' \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id <> $3::uuid AND state IN ('ACTIVE', 'PAUSED')",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .bind(&payload.policy_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("revoke prior active policy", e))?;

    let updated = sqlx::query(
        "UPDATE orb_policy_version SET state = 'ACTIVE' \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid AND state = 'DRAFT'",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .bind(&payload.policy_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("activate target policy", e))?;
    if updated.rows_affected() != 1 {
        return Err(ProjectionError::malformed("policy_activation_conflict"));
    }

    sqlx::query(
        "UPDATE orb_approval a SET state = 'VOID' \
         FROM orb_intent i \
         WHERE a.org_id = $1::uuid AND i.org_id = $1::uuid \
           AND a.intent_id = i.id AND i.treasury_id = $2::uuid \
           AND a.state IN ('REQUESTED', 'APPROVED') \
           AND i.status IN ('DRAFT', 'AWAITING_APPROVAL', 'AUTHORIZED', 'RESERVED')",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("void stale approvals on policy activate", e))?;

    let commitment = sha256_hex32(&[
        b"activate_policy",
        payload.treasury_id.as_bytes(),
        payload.policy_id.as_bytes(),
        payload.digest.as_bytes(),
    ]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &payload.treasury_id,
        &prep.id,
        actor_or_system(&prep.signer),
        "policy.activated",
        evidence_id,
        &commitment,
    )
    .await
}

async fn project_revoke_policy(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: RevokePolicyPayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::RevokePolicy)?;
    require_non_empty(&payload.treasury_id, "treasury_id")?;
    require_non_empty(&payload.policy_id, "policy_id")?;
    require_non_empty(&payload.digest, "digest")?;
    require_matching_prep_treasury(prep, &payload.treasury_id)?;

    let updated = sqlx::query(
        "UPDATE orb_policy_version SET state = 'REVOKED' \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .bind(&payload.policy_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("revoke policy", e))?;
    if updated.rows_affected() != 1 {
        return Err(ProjectionError::malformed("policy_not_found"));
    }

    sqlx::query(
        "UPDATE orb_approval a SET state = 'VOID' \
         FROM orb_intent i \
         WHERE a.org_id = $1::uuid AND i.org_id = $1::uuid \
           AND a.intent_id = i.id AND i.treasury_id = $2::uuid AND i.policy_id = $3::uuid \
           AND a.state IN ('REQUESTED', 'APPROVED') \
           AND i.status IN ('DRAFT', 'AWAITING_APPROVAL', 'AUTHORIZED', 'RESERVED')",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .bind(&payload.policy_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("void stale approvals on policy revoke", e))?;

    let commitment = sha256_hex32(&[
        b"revoke_policy",
        payload.treasury_id.as_bytes(),
        payload.policy_id.as_bytes(),
        payload.digest.as_bytes(),
    ]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &payload.treasury_id,
        &prep.id,
        actor_or_system(&prep.signer),
        "policy.revoked",
        evidence_id,
        &commitment,
    )
    .await
}

async fn project_create_delegation(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: CreateDelegationPayload = parse_action_payload(
        prep.action_payload.as_ref(),
        PrepActionKind::CreateDelegation,
    )?;
    let d = &payload.delegation;
    require_non_empty(&payload.treasury_id, "treasury_id")?;
    require_non_empty(&payload.grant_id, "grant_id")?;
    require_non_empty(&d.id, "delegation.id")?;
    require_non_empty(&d.user_id, "delegation.user_id")?;
    require_non_empty(&d.route, "delegation.route")?;
    require_non_empty(&d.asset, "delegation.asset")?;
    require_non_empty(&d.expires_at, "delegation.expires_at")?;
    require_unsigned_numeric(&d.cap, "delegation.cap")?;
    if d.treasury_id != payload.treasury_id {
        return Err(ProjectionError::malformed("delegation_treasury_mismatch"));
    }
    if !d.org_id.is_empty() && d.org_id != prep.org_id {
        return Err(ProjectionError::malformed("delegation_org_mismatch"));
    }
    require_matching_prep_treasury(prep, &payload.treasury_id)?;

    sqlx::query(
        "INSERT INTO orb_delegation (id, org_id, treasury_id, user_id, route, asset, cap, expires_at, revoked, grant_id) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, ($7::text)::numeric(38,0), ($8::text)::timestamptz, $9, $10) \
         ON CONFLICT (id) DO UPDATE SET grant_id = COALESCE(orb_delegation.grant_id, EXCLUDED.grant_id)",
    )
    .bind(&d.id)
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .bind(&d.user_id)
    .bind(&d.route)
    .bind(&d.asset)
    .bind(&d.cap)
    .bind(&d.expires_at)
    .bind(d.revoked)
    .bind(&payload.grant_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("insert orb_delegation", e))?;

    let exists: Option<String> = sqlx::query_scalar(
        "SELECT id::text FROM orb_delegation WHERE id = $1::uuid AND org_id = $2::uuid AND treasury_id = $3::uuid",
    )
    .bind(&d.id)
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("verify orb_delegation ownership", e))?;
    if exists.is_none() {
        return Err(ProjectionError::malformed("delegation_org_collision"));
    }

    let commitment = sha256_hex32(&[
        b"create_delegation",
        payload.treasury_id.as_bytes(),
        payload.grant_id.as_bytes(),
        d.id.as_bytes(),
        d.user_id.as_bytes(),
        d.route.as_bytes(),
        d.asset.as_bytes(),
        d.cap.as_bytes(),
    ]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &payload.treasury_id,
        &prep.id,
        actor_or_system(&prep.signer),
        "delegation.created",
        evidence_id,
        &commitment,
    )
    .await
}

async fn project_revoke_delegation(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: RevokeDelegationPayload = parse_action_payload(
        prep.action_payload.as_ref(),
        PrepActionKind::RevokeDelegation,
    )?;
    require_non_empty(&payload.treasury_id, "treasury_id")?;
    require_non_empty(&payload.delegation_id, "delegation_id")?;
    require_matching_prep_treasury(prep, &payload.treasury_id)?;

    let updated = sqlx::query(
        "UPDATE orb_delegation SET revoked = true \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .bind(&payload.delegation_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("revoke orb_delegation", e))?;
    if updated.rows_affected() != 1 {
        return Err(ProjectionError::malformed("delegation_not_found"));
    }

    let commitment = sha256_hex32(&[
        b"revoke_delegation",
        payload.treasury_id.as_bytes(),
        payload.delegation_id.as_bytes(),
    ]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &payload.treasury_id,
        &prep.id,
        actor_or_system(&prep.signer),
        "delegation.revoked",
        evidence_id,
        &commitment,
    )
    .await
}

async fn project_pause_treasury(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: TreasuryTogglePayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::PauseTreasury)?;
    require_non_empty(&payload.treasury_id, "treasury_id")?;
    require_matching_prep_treasury(prep, &payload.treasury_id)?;

    let updated = sqlx::query(
        "UPDATE orb_treasury SET paused = true WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("pause orb_treasury", e))?;
    if updated.rows_affected() != 1 {
        return Err(ProjectionError::malformed("treasury_not_found"));
    }

    sqlx::query(
        "UPDATE orb_policy_version SET state = 'PAUSED' \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND state = 'ACTIVE'",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("pause active policies", e))?;

    let commitment = sha256_hex32(&[b"pause_treasury", payload.treasury_id.as_bytes()]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &payload.treasury_id,
        &prep.id,
        actor_or_system(&prep.signer),
        "treasury.paused",
        evidence_id,
        &commitment,
    )
    .await
}

async fn project_resume_treasury(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: TreasuryTogglePayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::ResumeTreasury)?;
    require_non_empty(&payload.treasury_id, "treasury_id")?;
    require_matching_prep_treasury(prep, &payload.treasury_id)?;

    let updated = sqlx::query(
        "UPDATE orb_treasury SET paused = false WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("resume orb_treasury", e))?;
    if updated.rows_affected() != 1 {
        return Err(ProjectionError::malformed("treasury_not_found"));
    }

    sqlx::query(
        "UPDATE orb_policy_version SET state = 'ACTIVE' \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND state = 'PAUSED'",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("resume paused policies", e))?;

    let commitment = sha256_hex32(&[b"resume_treasury", payload.treasury_id.as_bytes()]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &payload.treasury_id,
        &prep.id,
        actor_or_system(&prep.signer),
        "treasury.resumed",
        evidence_id,
        &commitment,
    )
    .await
}

// APPROVE_FUNDING strictly records approval only: NEVER pauses treasury or credits balance (AUD-003).
async fn project_approve_funding(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: ApproveFundingPayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::ApproveFunding)?;
    require_non_empty(&payload.treasury_id, "treasury_id")?;
    require_non_empty(&payload.contract, "contract")?;
    require_non_empty(&payload.asset, "asset")?;
    require_non_empty(&payload.network, "network")?;
    require_non_empty(&payload.funding_digest, "funding_digest")?;
    require_non_empty(&payload.signer, "signer")?;
    require_positive_numeric(&payload.amount, "amount")?;
    require_matching_prep_treasury(prep, &payload.treasury_id)?;

    let exists: Option<String> = sqlx::query_scalar(
        "SELECT id::text FROM orb_treasury WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(&prep.org_id)
    .bind(&payload.treasury_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("verify orb_treasury on approve funding", e))?;
    if exists.is_none() {
        return Err(ProjectionError::malformed("treasury_not_found"));
    }

    let until_s = payload.until.to_string();
    let commitment = sha256_hex32(&[
        b"approve_funding",
        payload.treasury_id.as_bytes(),
        payload.contract.as_bytes(),
        payload.asset.as_bytes(),
        payload.amount.as_bytes(),
        payload.network.as_bytes(),
        payload.funding_digest.as_bytes(),
        payload.signer.as_bytes(),
        until_s.as_bytes(),
    ]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &payload.treasury_id,
        &prep.id,
        actor_or_system(&payload.signer),
        "funding.approved",
        evidence_id,
        &commitment,
    )
    .await
}

async fn project_approve_intent(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: ApproveIntentPayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::ApproveIntent)?;
    require_non_empty(&payload.intent_id, "intent_id")?;
    require_non_empty(&payload.approver_user_id, "approver_user_id")?;
    require_non_empty(&payload.approver_wallet, "approver_wallet")?;
    require_non_empty(&payload.digest, "digest")?;
    require_non_empty(&payload.expiry, "expiry")?;

    let row = sqlx::query(
        "SELECT treasury_id::text AS treasury_id, policy_id::text AS policy_id, digest, status, revision \
         FROM orb_intent WHERE org_id = $1::uuid AND id = $2::uuid FOR UPDATE",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("lock orb_intent for approval", e))?;
    let Some(row) = row else {
        return Err(ProjectionError::malformed("intent_not_found"));
    };
    let treasury_id: String = row.get("treasury_id");
    let policy_id: String = row.get("policy_id");
    let intent_digest: String = row.get("digest");
    let prior_status: String = row.get("status");
    let prior_revision: i32 = row.get("revision");
    require_matching_prep_treasury(prep, &treasury_id)?;
    if !intent_digest.is_empty() && intent_digest != payload.digest {
        return Err(ProjectionError::malformed("intent_digest_mismatch"));
    }

    if !payload.approve {
        if !matches!(
            prior_status.as_str(),
            "DRAFT" | "AWAITING_APPROVAL" | "AUTHORIZED"
        ) {
            return Err(ProjectionError::malformed("intent_not_voidable"));
        }
    } else if !matches!(prior_status.as_str(), "AWAITING_APPROVAL" | "AUTHORIZED") {
        return Err(ProjectionError::malformed("intent_not_accepting_approvals"));
    }

    let approval_state = if payload.approve { "APPROVED" } else { "VOID" };
    let existing_id: Option<String> = sqlx::query_scalar(
        "SELECT id::text FROM orb_approval \
         WHERE org_id = $1::uuid AND intent_id = $2::uuid AND user_id = $3::uuid \
         ORDER BY row_no ASC LIMIT 1 FOR UPDATE",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .bind(&payload.approver_user_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("lookup existing orb_approval", e))?;

    if let Some(eid) = existing_id {
        // orbitra_runtime only holds UPDATE(state) grant on orb_approval.
        sqlx::query("UPDATE orb_approval SET state = $3 WHERE org_id = $1::uuid AND id = $2::uuid")
            .bind(&prep.org_id)
            .bind(&eid)
            .bind(approval_state)
            .execute(&mut **tx)
            .await
            .map_err(|e| ProjectionError::db("update orb_approval state", e))?;
    } else {
        let apr_id = deterministic_uuid(
            "orb_approval",
            &format!(
                "{}:{}:{}",
                prep.org_id, payload.intent_id, payload.approver_user_id
            ),
        );
        sqlx::query(
            "INSERT INTO orb_approval (id, org_id, intent_id, user_id, digest, expiry, state) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, ($6::text)::timestamptz, $7) \
             ON CONFLICT (org_id, intent_id, user_id) DO UPDATE SET state = EXCLUDED.state",
        )
        .bind(&apr_id)
        .bind(&prep.org_id)
        .bind(&payload.intent_id)
        .bind(&payload.approver_user_id)
        .bind(&payload.digest)
        .bind(&payload.expiry)
        .bind(approval_state)
        .execute(&mut **tx)
        .await
        .map_err(|e| ProjectionError::db("insert orb_approval", e))?;
    }

    let actor = actor_or_system(&payload.approver_wallet);
    let mut trn_rev = next_transition_revision_tx(tx, &prep.org_id, &payload.intent_id).await?;
    if !payload.approve {
        let next_rev = prior_revision.saturating_add(1);
        sqlx::query(
            "UPDATE orb_intent SET status = 'CANCELLED', revision = $3 \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(&prep.org_id)
        .bind(&payload.intent_id)
        .bind(next_rev)
        .execute(&mut **tx)
        .await
        .map_err(|e| ProjectionError::db("cancel voided intent", e))?;

        insert_transition_tx(
            tx,
            &prep.org_id,
            &payload.intent_id,
            "proposal",
            &prior_status,
            "CANCELLED",
            actor,
            "orbitra.proposal.cancelled.v1",
            trn_rev,
            evidence_id,
            0,
        )
        .await?;
        let commitment = sha256_hex32(&[
            b"intent_voided",
            payload.intent_id.as_bytes(),
            payload.approver_user_id.as_bytes(),
            payload.digest.as_bytes(),
        ]);
        return append_audit_event_tx(
            tx,
            &prep.org_id,
            &treasury_id,
            &prep.id,
            actor,
            "intent.voided",
            evidence_id,
            &commitment,
        )
        .await;
    }

    let threshold_raw: Option<String> = sqlx::query_scalar(
        "SELECT rules->>'threshold' FROM orb_policy_version WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(&prep.org_id)
    .bind(&policy_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("read policy threshold", e))?
    .flatten();
    let threshold = threshold_raw
        .as_deref()
        .map(str::trim)
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|&n| n >= 1)
        .ok_or_else(|| ProjectionError::malformed("invalid_policy_threshold"))?;

    let approved_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orb_approval WHERE org_id = $1::uuid AND intent_id = $2::uuid AND state = 'APPROVED'",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("count approved approvals", e))?;

    let audit_kind = if prior_status == "AWAITING_APPROVAL" && approved_count >= threshold {
        let next_rev = prior_revision.saturating_add(1);
        sqlx::query(
            "UPDATE orb_intent SET status = 'AUTHORIZED', revision = $3 \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(&prep.org_id)
        .bind(&payload.intent_id)
        .bind(next_rev)
        .execute(&mut **tx)
        .await
        .map_err(|e| ProjectionError::db("authorize intent on threshold", e))?;
        insert_transition_tx(
            tx,
            &prep.org_id,
            &payload.intent_id,
            "proposal",
            &prior_status,
            "AUTHORIZED",
            actor,
            "orbitra.proposal.authorized.v1",
            trn_rev,
            evidence_id,
            0,
        )
        .await?;
        trn_rev += 1;
        "intent.authorized"
    } else {
        "intent.approved"
    };
    let _ = trn_rev;

    let cnt_s = approved_count.to_string();
    let thr_s = threshold.to_string();
    let commitment = sha256_hex32(&[
        b"approve_intent",
        payload.intent_id.as_bytes(),
        payload.approver_user_id.as_bytes(),
        payload.digest.as_bytes(),
        cnt_s.as_bytes(),
        thr_s.as_bytes(),
    ]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &treasury_id,
        &prep.id,
        actor,
        audit_kind,
        evidence_id,
        &commitment,
    )
    .await
}

async fn project_intent_phase(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: IntentPhasePayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::IntentPhase)?;
    require_non_empty(&payload.intent_id, "intent_id")?;
    require_non_empty(&payload.digest, "digest")?;
    let phase = IntentPhaseKind::try_from(payload.phase.as_str())
        .map_err(|_| ProjectionError::malformed("unknown_intent_phase"))?;

    let row = sqlx::query(
        "SELECT i.treasury_id::text AS treasury_id, i.digest, i.status, i.revision, \
                to_char(i.deadline AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS deadline, \
                q.gross::text AS quote_gross, q.asset AS quote_asset \
         FROM orb_intent i \
         JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id \
         WHERE i.org_id = $1::uuid AND i.id = $2::uuid FOR UPDATE OF i",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("lock orb_intent for phase", e))?;
    let Some(row) = row else {
        return Err(ProjectionError::malformed("intent_not_found"));
    };
    let treasury_id: String = row.get("treasury_id");
    let intent_digest: String = row.get("digest");
    let prior_status: String = row.get("status");
    let prior_revision: i32 = row.get("revision");
    let deadline: String = row.get("deadline");
    let quote_gross: String = row.get("quote_gross");
    let quote_asset: String = row.get("quote_asset");
    require_matching_prep_treasury(prep, &treasury_id)?;
    if !intent_digest.is_empty() && intent_digest != payload.digest {
        return Err(ProjectionError::malformed("intent_digest_mismatch"));
    }

    let res_row = sqlx::query(
        "SELECT id::text AS id, gross::text AS gross, asset, state \
         FROM orb_reservation WHERE org_id = $1::uuid AND intent_id = $2::uuid \
         ORDER BY row_no ASC LIMIT 1 FOR UPDATE",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("lock orb_reservation for phase", e))?;

    let actor = actor_or_system(&prep.signer);
    let mut trn_rev = next_transition_revision_tx(tx, &prep.org_id, &payload.intent_id).await?;
    let next_rev = prior_revision.saturating_add(1);

    match phase {
        IntentPhaseKind::Mint => {
            let commitment = sha256_hex32(&[
                b"intent_phase_mint",
                payload.intent_id.as_bytes(),
                payload.digest.as_bytes(),
            ]);
            append_audit_event_tx(
                tx,
                &prep.org_id,
                &treasury_id,
                &prep.id,
                actor,
                "intent.mint.confirmed",
                evidence_id,
                &commitment,
            )
            .await
        }
        IntentPhaseKind::Approve => {
            let commitment = sha256_hex32(&[
                b"intent_phase_approve",
                payload.intent_id.as_bytes(),
                payload.digest.as_bytes(),
            ]);
            append_audit_event_tx(
                tx,
                &prep.org_id,
                &treasury_id,
                &prep.id,
                actor,
                "intent.approve.confirmed",
                evidence_id,
                &commitment,
            )
            .await
        }
        IntentPhaseKind::Reserve => {
            if prior_status != "AUTHORIZED" {
                return Err(ProjectionError::malformed(
                    "invalid_prior_status_for_reserve",
                ));
            }
            let (gross, asset) = if let Some(rr) = res_row {
                let res_id: String = rr.get("id");
                let g: String = rr.get("gross");
                let a: String = rr.get("asset");
                require_positive_numeric(&g, "reservation.gross")?;
                sqlx::query("UPDATE orb_reservation SET state = 'HELD' WHERE org_id = $1::uuid AND id = $2::uuid")
                    .bind(&prep.org_id)
                    .bind(&res_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(|e| ProjectionError::db("set reservation held", e))?;
                (g, a)
            } else {
                require_positive_numeric(&quote_gross, "quote.gross")?;
                let res_id = deterministic_uuid(
                    "orb_reservation",
                    &format!("{}:{}", prep.org_id, payload.intent_id),
                );
                sqlx::query(
                    "INSERT INTO orb_reservation (id, org_id, intent_id, gross, asset, expires_at, state) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, ($4::text)::numeric(38,0), $5, ($6::text)::timestamptz, 'HELD') \
                     ON CONFLICT (org_id, intent_id) DO UPDATE SET state = 'HELD'",
                )
                .bind(&res_id)
                .bind(&prep.org_id)
                .bind(&payload.intent_id)
                .bind(&quote_gross)
                .bind(&quote_asset)
                .bind(&deadline)
                .execute(&mut **tx)
                .await
                .map_err(|e| ProjectionError::db("insert held reservation", e))?;
                (quote_gross, quote_asset)
            };

            sqlx::query(
                "UPDATE orb_intent SET status = 'RESERVED', revision = $3 \
                 WHERE org_id = $1::uuid AND id = $2::uuid",
            )
            .bind(&prep.org_id)
            .bind(&payload.intent_id)
            .bind(next_rev)
            .execute(&mut **tx)
            .await
            .map_err(|e| ProjectionError::db("set intent reserved", e))?;

            insert_transition_tx(
                tx,
                &prep.org_id,
                &payload.intent_id,
                "reservation",
                "NONE",
                "HELD",
                "CONTRACT",
                "orbitra.reservation.held.v1",
                trn_rev,
                evidence_id,
                0,
            )
            .await?;

            let posting_key = sha256_hex32(&[
                b"orbitra:posting:v1",
                prep.org_id.as_bytes(),
                treasury_id.as_bytes(),
                payload.intent_id.as_bytes(),
                b"RESERVE",
                evidence_id.as_bytes(),
            ]);
            insert_ledger_entry_tx(
                tx,
                &prep.org_id,
                &treasury_id,
                &asset,
                "held",
                "free",
                &gross,
                evidence_id,
                &posting_key,
            )
            .await?;

            let commitment = sha256_hex32(&[
                b"intent_phase_reserve",
                payload.intent_id.as_bytes(),
                payload.digest.as_bytes(),
                gross.as_bytes(),
                asset.as_bytes(),
            ]);
            append_audit_event_tx(
                tx,
                &prep.org_id,
                &treasury_id,
                &prep.id,
                actor,
                "intent.phase.finalized",
                evidence_id,
                &commitment,
            )
            .await
        }
        IntentPhaseKind::Dispatch => {
            if !matches!(
                prior_status.as_str(),
                "AUTHORIZED" | "RESERVED" | "PREPARED" | "SUBMISSION_UNKNOWN" | "SUBMITTED"
            ) {
                return Err(ProjectionError::malformed(
                    "invalid_prior_status_for_dispatch",
                ));
            }
            let (gross, asset, had_hold) = if let Some(rr) = res_row {
                let res_id: String = rr.get("id");
                let g: String = rr.get("gross");
                let a: String = rr.get("asset");
                let rs: String = rr.get("state");
                require_positive_numeric(&g, "reservation.gross")?;
                let was_held = rs == "HELD";
                if was_held {
                    sqlx::query("UPDATE orb_reservation SET state = 'USED' WHERE org_id = $1::uuid AND id = $2::uuid")
                        .bind(&prep.org_id)
                        .bind(&res_id)
                        .execute(&mut **tx)
                        .await
                        .map_err(|e| ProjectionError::db("set reservation used", e))?;
                }
                (g, a, was_held)
            } else {
                require_positive_numeric(&quote_gross, "quote.gross")?;
                (quote_gross, quote_asset, false)
            };

            sqlx::query(
                "UPDATE orb_approval SET state = 'CONSUMED' \
                 WHERE org_id = $1::uuid AND intent_id = $2::uuid AND state = 'APPROVED'",
            )
            .bind(&prep.org_id)
            .bind(&payload.intent_id)
            .execute(&mut **tx)
            .await
            .map_err(|e| ProjectionError::db("consume approvals on dispatch", e))?;

            sqlx::query(
                "UPDATE orb_intent SET status = 'PENDING', revision = $3 \
                 WHERE org_id = $1::uuid AND id = $2::uuid",
            )
            .bind(&prep.org_id)
            .bind(&payload.intent_id)
            .bind(next_rev)
            .execute(&mut **tx)
            .await
            .map_err(|e| ProjectionError::db("set intent pending on dispatch", e))?;

            insert_transition_tx(
                tx,
                &prep.org_id,
                &payload.intent_id,
                "proposal",
                &prior_status,
                "DISPATCHED",
                "CHAIN",
                "orbitra.proposal.dispatched.v1",
                trn_rev,
                evidence_id,
                0,
            )
            .await?;
            trn_rev += 1;

            if had_hold {
                insert_transition_tx(
                    tx,
                    &prep.org_id,
                    &payload.intent_id,
                    "reservation",
                    "HELD",
                    "USED",
                    "CONTRACT",
                    "orbitra.reservation.used.v1",
                    trn_rev,
                    evidence_id,
                    0,
                )
                .await?;
                trn_rev += 1;
            }
            insert_transition_tx(
                tx,
                &prep.org_id,
                &payload.intent_id,
                "source",
                "SUBMITTED",
                "FINALIZED",
                "INDEXER",
                "orbitra.source.finalized.v1",
                trn_rev,
                evidence_id,
                0,
            )
            .await?;
            trn_rev += 1;
            insert_transition_tx(
                tx,
                &prep.org_id,
                &payload.intent_id,
                "delivery",
                "NONE",
                "PENDING",
                "INDEXER",
                "orbitra.delivery.pending.v1",
                trn_rev,
                evidence_id,
                0,
            )
            .await?;

            let posting_key = sha256_hex32(&[
                b"orbitra:posting:v1",
                prep.org_id.as_bytes(),
                treasury_id.as_bytes(),
                payload.intent_id.as_bytes(),
                b"DISPATCH",
                evidence_id.as_bytes(),
            ]);
            insert_ledger_entry_tx(
                tx,
                &prep.org_id,
                &treasury_id,
                &asset,
                "transit",
                if had_hold { "held" } else { "free" },
                &gross,
                evidence_id,
                &posting_key,
            )
            .await?;

            let commitment = sha256_hex32(&[
                b"intent_phase_dispatch",
                payload.intent_id.as_bytes(),
                payload.digest.as_bytes(),
                gross.as_bytes(),
                asset.as_bytes(),
            ]);
            append_audit_event_tx(
                tx,
                &prep.org_id,
                &treasury_id,
                &prep.id,
                actor,
                "intent.phase.finalized",
                evidence_id,
                &commitment,
            )
            .await
        }
        IntentPhaseKind::Void => {
            if !matches!(
                prior_status.as_str(),
                "DRAFT"
                    | "AWAITING_APPROVAL"
                    | "AUTHORIZED"
                    | "RESERVED"
                    | "PREPARED"
                    | "CANCELLED"
            ) {
                return Err(ProjectionError::malformed("invalid_prior_status_for_void"));
            }
            if let Some(rr) = res_row {
                let res_id: String = rr.get("id");
                let gross: String = rr.get("gross");
                let asset: String = rr.get("asset");
                let rs: String = rr.get("state");
                if rs == "HELD" {
                    require_positive_numeric(&gross, "reservation.gross")?;
                    sqlx::query("UPDATE orb_reservation SET state = 'RELEASED' WHERE org_id = $1::uuid AND id = $2::uuid")
                        .bind(&prep.org_id)
                        .bind(&res_id)
                        .execute(&mut **tx)
                        .await
                        .map_err(|e| ProjectionError::db("release reservation on void", e))?;
                    insert_transition_tx(
                        tx,
                        &prep.org_id,
                        &payload.intent_id,
                        "reservation",
                        "HELD",
                        "RELEASED",
                        "CONTRACT",
                        "orbitra.reservation.released.v1",
                        trn_rev,
                        evidence_id,
                        0,
                    )
                    .await?;
                    trn_rev += 1;
                    let posting_key = sha256_hex32(&[
                        b"orbitra:posting:v1",
                        prep.org_id.as_bytes(),
                        treasury_id.as_bytes(),
                        payload.intent_id.as_bytes(),
                        b"VOID_RELEASE",
                        evidence_id.as_bytes(),
                    ]);
                    insert_ledger_entry_tx(
                        tx,
                        &prep.org_id,
                        &treasury_id,
                        &asset,
                        "free",
                        "held",
                        &gross,
                        evidence_id,
                        &posting_key,
                    )
                    .await?;
                }
            }
            sqlx::query(
                "UPDATE orb_approval SET state = 'VOID' \
                 WHERE org_id = $1::uuid AND intent_id = $2::uuid AND state IN ('REQUESTED', 'APPROVED')",
            )
            .bind(&prep.org_id)
            .bind(&payload.intent_id)
            .execute(&mut **tx)
            .await
            .map_err(|e| ProjectionError::db("void approvals on intent void", e))?;

            sqlx::query(
                "UPDATE orb_intent SET status = 'CANCELLED', revision = $3 \
                 WHERE org_id = $1::uuid AND id = $2::uuid",
            )
            .bind(&prep.org_id)
            .bind(&payload.intent_id)
            .bind(next_rev)
            .execute(&mut **tx)
            .await
            .map_err(|e| ProjectionError::db("cancel intent on void", e))?;

            insert_transition_tx(
                tx,
                &prep.org_id,
                &payload.intent_id,
                "proposal",
                &prior_status,
                "CANCELLED",
                "HUMAN",
                "orbitra.proposal.cancelled.v1",
                trn_rev,
                evidence_id,
                0,
            )
            .await?;

            let commitment = sha256_hex32(&[
                b"intent_phase_void",
                payload.intent_id.as_bytes(),
                payload.digest.as_bytes(),
            ]);
            append_audit_event_tx(
                tx,
                &prep.org_id,
                &treasury_id,
                &prep.id,
                actor,
                "intent.phase.finalized",
                evidence_id,
                &commitment,
            )
            .await
        }
    }
}

async fn project_intent_retry(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: IntentRetryPayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::IntentRetry)?;
    require_non_empty(&payload.intent_id, "intent_id")?;
    require_non_empty(&payload.digest, "digest")?;
    if payload.attempt == 0 {
        return Err(ProjectionError::malformed("retry_attempt_must_be_positive"));
    }
    let attempt_i32 = i32::try_from(payload.attempt)
        .map_err(|_| ProjectionError::malformed("retry_attempt_overflow"))?;

    let row = sqlx::query(
        "SELECT treasury_id::text AS treasury_id, digest, status, revision \
         FROM orb_intent WHERE org_id = $1::uuid AND id = $2::uuid FOR UPDATE",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("lock orb_intent for retry", e))?;
    let Some(row) = row else {
        return Err(ProjectionError::malformed("intent_not_found"));
    };
    let treasury_id: String = row.get("treasury_id");
    let intent_digest: String = row.get("digest");
    let prior_status: String = row.get("status");
    let prior_revision: i32 = row.get("revision");
    require_matching_prep_treasury(prep, &treasury_id)?;
    if !intent_digest.is_empty() && intent_digest != payload.digest {
        return Err(ProjectionError::malformed("intent_digest_mismatch"));
    }
    if !matches!(
        prior_status.as_str(),
        "ACTION_FAILED" | "RECOVERABLE" | "RETRY_PENDING"
    ) {
        return Err(ProjectionError::malformed("invalid_prior_status_for_retry"));
    }

    let next_rev = prior_revision.saturating_add(1);
    let trn_rev = next_transition_revision_tx(tx, &prep.org_id, &payload.intent_id).await?;
    let actor = actor_or_system(&prep.signer);
    sqlx::query(
        "UPDATE orb_intent SET status = 'RETRY_PENDING', revision = $3 \
         WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .bind(next_rev)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("set intent retry pending", e))?;

    insert_transition_tx(
        tx,
        &prep.org_id,
        &payload.intent_id,
        "action",
        &prior_status,
        "RETRY_PENDING",
        "BENEFICIARY",
        "orbitra.action.retry_pending.v1",
        trn_rev,
        evidence_id,
        attempt_i32,
    )
    .await?;

    let attempt_s = attempt_i32.to_string();
    let commitment = sha256_hex32(&[
        b"intent_retry",
        payload.intent_id.as_bytes(),
        attempt_s.as_bytes(),
        payload.digest.as_bytes(),
    ]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &treasury_id,
        &prep.id,
        actor,
        "intent.retry.submitted",
        evidence_id,
        &commitment,
    )
    .await
}

async fn project_intent_reclaim(
    tx: &mut Transaction<'_, Postgres>,
    prep: &LockedPreparation,
    evidence_id: &str,
) -> Result<(), ProjectionError> {
    let payload: IntentReclaimPayload =
        parse_action_payload(prep.action_payload.as_ref(), PrepActionKind::IntentReclaim)?;
    require_non_empty(&payload.intent_id, "intent_id")?;
    require_non_empty(&payload.digest, "digest")?;

    let row = sqlx::query(
        "SELECT treasury_id::text AS treasury_id, digest, status, revision \
         FROM orb_intent WHERE org_id = $1::uuid AND id = $2::uuid FOR UPDATE",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("lock orb_intent for reclaim", e))?;
    let Some(row) = row else {
        return Err(ProjectionError::malformed("intent_not_found"));
    };
    let treasury_id: String = row.get("treasury_id");
    let intent_digest: String = row.get("digest");
    let prior_status: String = row.get("status");
    let prior_revision: i32 = row.get("revision");
    require_matching_prep_treasury(prep, &treasury_id)?;
    if !intent_digest.is_empty() && intent_digest != payload.digest {
        return Err(ProjectionError::malformed("intent_digest_mismatch"));
    }
    if !matches!(
        prior_status.as_str(),
        "ACTION_FAILED" | "RECOVERABLE" | "RETRY_PENDING"
    ) {
        return Err(ProjectionError::malformed(
            "invalid_prior_status_for_reclaim",
        ));
    }

    let claim_row = sqlx::query(
        "SELECT c.id::text AS id, c.asset AS asset, c.remaining::text AS remaining \
         FROM orb_recovery_claim c \
         JOIN orb_receipt r ON r.org_id = c.org_id AND r.id = c.receipt_id \
         WHERE c.org_id = $1::uuid AND r.intent_id = $2::uuid AND c.state IN ('FUNDED', 'RECOVERABLE') \
         FOR UPDATE OF c",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("lock orb_recovery_claim", e))?;

    let (claim_asset, claim_amt) = if let Some(cr) = claim_row {
        let claim_id: String = cr.get("id");
        let asset: String = cr.get("asset");
        let rem: String = cr.get("remaining");
        sqlx::query(
            "UPDATE orb_recovery_claim SET state = 'RECLAIMED', remaining = 0 \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(&prep.org_id)
        .bind(&claim_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| ProjectionError::db("mark claim reclaimed", e))?;
        (asset, rem)
    } else {
        return Err(ProjectionError::malformed("missing_recoverable_claim"));
    };

    let next_rev = prior_revision.saturating_add(1);
    let trn_rev = next_transition_revision_tx(tx, &prep.org_id, &payload.intent_id).await?;
    let actor = actor_or_system(&prep.signer);
    sqlx::query(
        "UPDATE orb_intent SET status = 'RECLAIMED', revision = $3 \
         WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(&prep.org_id)
    .bind(&payload.intent_id)
    .bind(next_rev)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("set intent reclaimed", e))?;

    insert_transition_tx(
        tx,
        &prep.org_id,
        &payload.intent_id,
        "recovery",
        "RECOVERABLE",
        "RECLAIMED",
        "BENEFICIARY",
        "orbitra.recovery.reclaimed.v1",
        trn_rev,
        evidence_id,
        0,
    )
    .await?;

    if require_positive_numeric(&claim_amt, "claim.remaining").is_ok() {
        let posting_key = api_posting_key(
            &prep.org_id,
            &treasury_id,
            &format!("claim_reclaim:{}", payload.intent_id),
            evidence_id,
        );
        insert_ledger_entry_tx(
            tx,
            &prep.org_id,
            &treasury_id,
            &claim_asset,
            "beneficiary",
            "claim",
            &claim_amt,
            evidence_id,
            &posting_key,
        )
        .await?;
    }

    let commitment = sha256_hex32(&[
        b"intent_reclaim",
        payload.intent_id.as_bytes(),
        payload.digest.as_bytes(),
        claim_amt.as_bytes(),
        claim_asset.as_bytes(),
    ]);
    append_audit_event_tx(
        tx,
        &prep.org_id,
        &treasury_id,
        &prep.id,
        actor,
        "intent.reclaimed",
        evidence_id,
        &commitment,
    )
    .await
}

async fn next_transition_revision_tx(
    tx: &mut Transaction<'_, Postgres>,
    org_id: &str,
    subject_id: &str,
) -> Result<i32, ProjectionError> {
    let next: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(revision), -1) + 1 FROM orb_transition \
         WHERE org_id = $1::uuid AND subject_id = $2::uuid",
    )
    .bind(org_id)
    .bind(subject_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("query transition revision", e))?;
    Ok(next.max(0))
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn append_audit_event_tx(
    tx: &mut Transaction<'_, Postgres>,
    org_id: &str,
    treasury_id: &str,
    trace_uuid: &str,
    actor: &str,
    kind: &str,
    evidence_id: &str,
    payload_commitment: &str,
) -> Result<(), ProjectionError> {
    if !is_valid_hex32(evidence_id) {
        return Err(ProjectionError::malformed("invalid_audit_evidence_id"));
    }
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1), hashtext($2))")
        .bind(org_id)
        .bind(treasury_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| ProjectionError::db("advisory lock audit tip", e))?;

    let prev_raw: String = sqlx::query_scalar(
        "SELECT COALESCE( \
           (SELECT a.digest FROM orb_audit_event a \
            WHERE a.org_id = $1::uuid AND a.treasury_id = $2::uuid \
            AND NOT EXISTS (SELECT 1 FROM orb_audit_event b WHERE b.org_id = a.org_id \
              AND b.treasury_id = a.treasury_id AND b.previous = a.digest)), \
           $3 \
         )",
    )
    .bind(org_id)
    .bind(treasury_id)
    .bind(ZERO_HASH64)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("read audit tip", e))?;

    let previous = normalize_hex32_strict(&prev_raw)
        .ok_or_else(|| ProjectionError::malformed("corrupt_audit_previous_digest"))?;
    let digest = sha256_hex32(&[
        b"orbitra:audit:v1",
        org_id.as_bytes(),
        treasury_id.as_bytes(),
        actor.as_bytes(),
        kind.as_bytes(),
        evidence_id.as_bytes(),
        previous.as_bytes(),
        trace_uuid.as_bytes(),
        payload_commitment.as_bytes(),
    ]);
    let audit_uuid = deterministic_uuid(
        "orb_audit_event",
        &format!("{org_id}:{treasury_id}:{trace_uuid}:{kind}:{evidence_id}"),
    );

    sqlx::query(
        "INSERT INTO orb_audit_event \
           (id, org_id, treasury_id, actor, kind, evidence_id, previous, digest, trace_id, occurred_at) \
         VALUES ( \
           $1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9::uuid, \
           GREATEST(clock_timestamp(), COALESCE((SELECT MAX(occurred_at) + interval '1 microsecond' FROM orb_audit_event WHERE org_id = $2::uuid AND treasury_id = $3::uuid), clock_timestamp())) \
         ) ON CONFLICT (id) DO NOTHING",
    )
    .bind(&audit_uuid)
    .bind(org_id)
    .bind(treasury_id)
    .bind(actor)
    .bind(kind)
    .bind(evidence_id)
    .bind(&previous)
    .bind(&digest)
    .bind(trace_uuid)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("insert orb_audit_event", e))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert_transition_tx(
    tx: &mut Transaction<'_, Postgres>,
    org_id: &str,
    subject_id: &str,
    machine: &str,
    prior: &str,
    next: &str,
    actor: &str,
    transition_type: &str,
    revision: i32,
    evidence_id: &str,
    attempt: i32,
) -> Result<(), ProjectionError> {
    if !is_valid_hex32(evidence_id) {
        return Err(ProjectionError::malformed("invalid_transition_evidence_id"));
    }
    let trn_id = deterministic_uuid(
        "orb_transition",
        &format!("{org_id}:{subject_id}:{machine}:{next}:{revision}:{attempt}:{evidence_id}"),
    );
    sqlx::query(
        "INSERT INTO orb_transition \
           (id, org_id, subject_id, machine, prior, next, actor, type, revision, evidence_id, attempt, effective_at, observed_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9, $10, $11, now(), now()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&trn_id)
    .bind(org_id)
    .bind(subject_id)
    .bind(machine)
    .bind(prior)
    .bind(next)
    .bind(actor)
    .bind(transition_type)
    .bind(revision)
    .bind(evidence_id)
    .bind(attempt)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("insert orb_transition", e))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert_ledger_entry_tx(
    tx: &mut Transaction<'_, Postgres>,
    org_id: &str,
    treasury_id: &str,
    asset: &str,
    debit: &str,
    credit: &str,
    amount: &str,
    evidence_id: &str,
    posting_key: &str,
) -> Result<(), ProjectionError> {
    if debit.is_empty() || credit.is_empty() || debit == credit {
        return Err(ProjectionError::malformed("unbalanced_ledger_accounts"));
    }
    require_positive_numeric(amount, "ledger.amount")?;
    if !is_valid_hex32(evidence_id) || !is_valid_hex32(posting_key) {
        return Err(ProjectionError::malformed("invalid_ledger_hash"));
    }
    let ldg_id = crate::ingest::random_entry_id();
    sqlx::query(
        "INSERT INTO orb_ledger_entry \
           (id, org_id, treasury_id, asset, debit, credit, amount, evidence_id, posting_key, occurred_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, ($7::text)::numeric(38,0), $8, $9, now()) \
         ON CONFLICT (org_id, posting_key) DO NOTHING",
    )
    .bind(&ldg_id)
    .bind(org_id)
    .bind(treasury_id)
    .bind(asset)
    .bind(debit)
    .bind(credit)
    .bind(amount)
    .bind(evidence_id)
    .bind(posting_key)
    .execute(&mut **tx)
    .await
    .map_err(|e| ProjectionError::db("insert orb_ledger_entry", e))?;
    Ok(())
}

async fn quarantine_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    org_id: &str,
    prep_id: &str,
    job_id: &str,
    reason: &str,
) -> Result<(), String> {
    let reason_clean = truncate_quarantine_reason(reason);
    sqlx::query(
        "UPDATE orb_preparation \
         SET projection_state = 'QUARANTINED', quarantine_reason = $3, updated_at = now() \
         WHERE org_id = $1::uuid AND id = $2::uuid AND projection_state <> 'APPLIED'",
    )
    .bind(org_id)
    .bind(prep_id)
    .bind(&reason_clean)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("quarantine orb_preparation: {e}"))?;
    sqlx::query(
        "UPDATE orb_outbox_job SET outcome = 'FAILED', lease_until = now() \
         WHERE org_id = $1::uuid AND id = $2::uuid AND outcome = 'PENDING'",
    )
    .bind(org_id)
    .bind(job_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("fail quarantined outbox job: {e}"))?;
    Ok(())
}

async fn quarantine_preparation_tx(
    pool: &PgPool,
    org_id: &str,
    prep_id: &str,
    job_id: &str,
    reason: &str,
) -> Result<(), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("begin quarantine tx: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("quarantine set_config: {e}"))?;
    quarantine_in_tx(&mut tx, org_id, prep_id, job_id, reason).await?;
    tx.commit()
        .await
        .map_err(|e| format!("commit quarantine tx: {e}"))?;
    Ok(())
}

async fn complete_prep_outbox_only(
    pool: &PgPool,
    org_id: &str,
    job_id: &str,
    outcome: &str,
) -> Result<(), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("begin complete prep job tx: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("complete prep job set_config: {e}"))?;
    sqlx::query(
        "UPDATE orb_outbox_job SET outcome = $3, lease_until = now() \
         WHERE org_id = $1::uuid AND id = $2::uuid AND outcome = 'PENDING'",
    )
    .bind(org_id)
    .bind(job_id)
    .bind(outcome)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("update prep outbox job outcome: {e}"))?;
    tx.commit()
        .await
        .map_err(|e| format!("commit prep outbox job: {e}"))?;
    Ok(())
}

fn require_non_empty(val: &str, field: &str) -> Result<(), ProjectionError> {
    if val.trim().is_empty() {
        return Err(ProjectionError::malformed(format!("empty_{field}")));
    }
    Ok(())
}

fn require_matching_prep_treasury(
    prep: &LockedPreparation,
    treasury_id: &str,
) -> Result<(), ProjectionError> {
    if !prep.treasury_id.is_empty() && prep.treasury_id != treasury_id {
        return Err(ProjectionError::malformed("prep_treasury_id_mismatch"));
    }
    Ok(())
}

fn require_unsigned_numeric(val: &str, field: &str) -> Result<(), ProjectionError> {
    let s = val.trim();
    if s.is_empty() || s.len() > 38 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ProjectionError::malformed(format!(
            "invalid_numeric_{field}"
        )));
    }
    Ok(())
}

fn require_positive_numeric(val: &str, field: &str) -> Result<(), ProjectionError> {
    require_unsigned_numeric(val, field)?;
    if val.trim().bytes().all(|b| b == b'0') {
        return Err(ProjectionError::malformed(format!("zero_numeric_{field}")));
    }
    Ok(())
}

fn actor_or_system(signer: &str) -> &str {
    let t = signer.trim();
    if t.is_empty() {
        "system"
    } else {
        t
    }
}

fn truncate_quarantine_reason(reason: &str) -> String {
    let t = reason.trim();
    if t.is_empty() {
        QUARANTINE_UNSUPPORTED_OR_MALFORMED.to_owned()
    } else {
        t.chars().take(240).collect()
    }
}

fn sha256_hex32(parts: &[&[u8]]) -> String {
    let mut combined = Vec::new();
    for part in parts {
        combined.extend_from_slice(&(part.len() as u64).to_be_bytes());
        combined.extend_from_slice(part);
    }
    format!("0x{}", hex_encode_lower(&sha256_bytes(&combined)))
}

fn is_valid_hex32(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("0x") else {
        return false;
    };
    rest.len() == 64 && rest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn normalize_hex32_strict(input: &str) -> Option<String> {
    strip_hex32_raw(input).map(|raw| format!("0x{raw}"))
}

fn strip_hex32_raw(input: &str) -> Option<String> {
    let t = input.trim();
    let hex_part = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    if hex_part.len() != 64 || !hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex_part.to_ascii_lowercase())
}

fn hex_encode_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn decode_stellar_account_key(input: &str) -> Option<[u8; 32]> {
    let s = input.trim();
    if s.starts_with('G') {
        decode_stellar_strkey(s, Some(StellarAddressKind::Account)).ok()
    } else if s.starts_with('M') {
        stellar_strkey::ed25519::MuxedAccount::from_string(s)
            .ok()
            .map(|m| m.ed25519)
    } else {
        None
    }
}

fn decode_stellar_contract_id(input: &str) -> Option<[u8; 32]> {
    decode_stellar_strkey(input.trim(), Some(StellarAddressKind::Contract)).ok()
}

fn b64_decode(input: &str) -> Result<Vec<u8>, &'static str> {
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() || !clean.len().is_multiple_of(4) {
        return Err("invalid_b64_len");
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for (idx, chunk) in clean.as_chunks::<4>().0.iter().enumerate() {
        let is_last = (idx + 1) * 4 == clean.len();
        let a = val(chunk[0]).ok_or("invalid_b64")?;
        let b = val(chunk[1]).ok_or("invalid_b64")?;
        if chunk[2] == b'=' {
            if !is_last || chunk[3] != b'=' {
                return Err("invalid_b64_pad");
            }
            out.push((a << 2) | (b >> 4));
        } else if chunk[3] == b'=' {
            if !is_last {
                return Err("invalid_b64_pad");
            }
            let c = val(chunk[2]).ok_or("invalid_b64")?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        } else {
            let c = val(chunk[2]).ok_or("invalid_b64")?;
            let d = val(chunk[3]).ok_or("invalid_b64")?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
            out.push((c << 6) | d);
        }
    }
    Ok(out)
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
         WHERE org_id = $1::uuid AND id = $2::uuid AND projection_state <> 'APPLIED'",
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
         WHERE org_id = $1::uuid AND id = $2::uuid AND outcome = 'PENDING'",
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
             WHERE org_id = $1::uuid AND id = $2::uuid AND outcome = 'PENDING'",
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

#[cfg(test)]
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

/// Regressed tips seen once, awaiting a second identical poll before a rewind is allowed: one stale
/// or lagging RPC response must not reverse valid postings.
fn pending_rewinds() -> &'static std::sync::Mutex<std::collections::HashMap<String, (u64, String)>>
{
    static P: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, (u64, String)>>,
    > = std::sync::OnceLock::new();
    P.get_or_init(Default::default)
}

/// True only when the same regressed (height, hash) tip was already seen on a previous poll.
fn confirm_rewind(org_id: &str, tip: &ChainTip) -> bool {
    let key = format!("{org_id}|{}|{}", network_str(&tip.network), tip.stream);
    let seen = (tip.height, tip.block_hash.clone());
    let mut m = pending_rewinds().lock().unwrap_or_else(|e| e.into_inner());
    if m.get(&key) == Some(&seen) {
        m.remove(&key);
        return true;
    }
    m.insert(key, seen);
    false
}

#[derive(Debug, PartialEq, Eq)]
enum TipAction {
    Advance,
    /// Tip is behind the stored checkpoint beyond the network's reorg slack: rewind to the tip.
    Rewind,
    /// Stellar ledger range `from..=to` was skipped: flagged for rescan (no scanner consumes it yet).
    Gap(u64, u64),
}

struct CursorGap {
    stream: String,
    from: u64,
    to: u64,
}

fn classify_tip(org_id: &str, tip: &ChainTip, prior: Option<(u64, String)>) -> TipAction {
    let Some((have, hash)) = prior else {
        return TipAction::Advance;
    };
    let slack = match tip.network {
        NetworkId::StellarTestnet => 0,
        NetworkId::Eip15511155111 => MAX_SEPOLIA_REORG_SLACK as u64,
    };
    if tip.height.saturating_add(slack) < have {
        return TipAction::Rewind;
    }
    if tip.network == NetworkId::StellarTestnet {
        let mut store = crate::ingest::IndexerStore::default();
        let key = (
            org_id.to_owned(),
            network_str(&tip.network).to_owned(),
            tip.stream.clone(),
        );
        store.checkpoints.insert(
            key,
            orbitra_rail_common::IndexerCheckpoint {
                id: String::new(),
                org_id: org_id.to_owned(),
                network: tip.network.clone(),
                stream: tip.stream.clone(),
                height: have.to_string(),
                block_hash: hash,
                cursor: String::new(),
                updated_at: String::new(),
            },
        );
        if let Some((from, to)) =
            crate::ingest::detect_cursor_gap(&store, org_id, &tip.network, &tip.stream, tip.height)
                .filter(|(from, to)| to - from >= STELLAR_TIP_GAP_LEDGERS)
        {
            return TipAction::Gap(from, to);
        }
    }
    TipAction::Advance
}

/// Compare polled tips with stored checkpoints: rewind regressions (durable, via `rewind_sqlx`) and
/// collect Stellar gap ranges. Must run before `upsert_org_checkpoints`, which would mask both.
async fn reconcile_org_checkpoints(
    pool: &PgPool,
    cfg: &DaemonConfig,
    org_id: &str,
    tips: &[ChainTip],
) -> Result<(usize, Vec<CursorGap>), String> {
    let mut rewinds = 0;
    let mut gaps = Vec::new();
    for tip in tips {
        let net = network_str(&tip.network);
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("reconcile tx begin failed: {e}"))?;
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("reconcile set_config failed: {e}"))?;
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("reconcile role failed: {e}"))?;
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT height::text, block_hash FROM orb_indexer_checkpoint \
             WHERE org_id = $1::uuid AND network = $2 AND stream = $3",
        )
        .bind(org_id)
        .bind(net)
        .bind(&tip.stream)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("reconcile checkpoint read failed: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("reconcile commit failed: {e}"))?;
        let prior = row.and_then(|(h, b)| Some((h.parse().ok()?, b)));
        let action = classify_tip(org_id, tip, prior);
        if action != TipAction::Rewind {
            // Any non-regressed poll cancels a pending rewind candidate.
            let key = format!("{org_id}|{}|{}", network_str(&tip.network), tip.stream);
            pending_rewinds()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&key);
        }
        match action {
            TipAction::Advance => {}
            TipAction::Gap(from, to) => gaps.push(CursorGap {
                stream: tip.stream.clone(),
                from,
                to,
            }),
            TipAction::Rewind if !confirm_rewind(org_id, tip) => {}
            TipAction::Rewind => {
                let evidence_id = sha256_hex32(&[
                    b"ORBITRA/TIP-REWIND/1",
                    org_id.as_bytes(),
                    net.as_bytes(),
                    tip.stream.as_bytes(),
                    tip.height.to_string().as_bytes(),
                    tip.block_hash.as_bytes(),
                ]);
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let req = crate::ingest::RewindRequest {
                    org_id: org_id.to_owned(),
                    network: tip.network.clone(),
                    stream: tip.stream.clone(),
                    ancestor_height: tip.height,
                    ancestor_hash: tip.block_hash.clone(),
                    cursor: tip.cursor.clone(),
                    evidence_id,
                    evidence_location: format!("tip-poller:{}", tip.stream),
                    observed_at: crate::ingest::format_utc_rfc3339(now),
                };
                crate::pg::PgIndexerStore::connect(&cfg.database_url)
                    .await?
                    .rewind_sqlx(&req)
                    .await?;
                rewinds += 1;
            }
        }
    }
    Ok((rewinds, gaps))
}

async fn mark_cursor_gaps(pool: &PgPool, org_id: &str, gaps: &[CursorGap]) -> Result<(), String> {
    if gaps.is_empty() {
        return Ok(());
    }
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("gap tx begin failed: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("gap set_config failed: {e}"))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("gap role failed: {e}"))?;
    for g in gaps {
        sqlx::query(
            "UPDATE orb_indexer_checkpoint SET cursor_gap_detected = true, last_error_code = $4 \
             WHERE org_id = $1::uuid AND network = $2 AND stream = $3",
        )
        .bind(org_id)
        .bind(network_str(&NetworkId::StellarTestnet))
        .bind(&g.stream)
        .bind(format!("CURSOR_GAP:{}-{}", g.from, g.to))
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("mark cursor gap failed: {e}"))?;
    }
    tx.commit()
        .await
        .map_err(|e| format!("gap commit failed: {e}"))?;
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

/// Give every dispatched, undelivered intent a live job keyed by its transaction. The API's job is
/// keyed by intent, so a job that ended before the dispatch would otherwise block observation.
async fn ensure_dispatch_jobs(
    tx: &mut Transaction<'_, Postgres>,
    org_id: &str,
) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) \
         SELECT gen_random_uuid(), i.org_id, 'observe.source', \
                '0x' || encode(sha256(convert_to('outbox:' || i.org_id || ':observe.source:' || i.id || ':' || lower(replace(p.tx_hash, '0x', '')), 'UTF8')), 'hex'), \
                i.id, now(), now(), 0, 'PENDING' \
         FROM orb_intent i \
         JOIN orb_preparation p ON p.org_id = i.org_id AND p.subject_id = i.id \
              AND p.phase = 'DISPATCH' AND p.projection_state = 'APPLIED' AND p.tx_hash IS NOT NULL \
         WHERE i.org_id = $1::uuid AND i.status = ANY($2) \
           AND NOT EXISTS (SELECT 1 FROM orb_outbox_job o \
                           WHERE o.org_id = i.org_id AND o.subject_id = i.id \
                             AND o.topic = 'observe.source' AND o.outcome IN ('PENDING','UNKNOWN')) \
         ON CONFLICT (org_id, dedup) DO NOTHING",
    )
    .bind(org_id)
    .bind(LIVE_INTENT_STATUSES)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("ensure dispatch jobs failed: {e}"))?;
    // A mint or deposit submitted since the last look is checked now, not after the backoff.
    // (finish_job_tx sets lease_until to the time of that last look.)
    sqlx::query(
        "UPDATE orb_outbox_job o SET due_at = now() \
         WHERE o.org_id = $1::uuid AND o.topic = 'observe.source' AND o.outcome IN ('PENDING','UNKNOWN') \
           AND o.due_at > now() AND o.lease_until <= now() \
           AND EXISTS (SELECT 1 FROM orb_preparation p WHERE p.org_id = o.org_id AND p.subject_id = o.subject_id \
                       AND p.phase IN ('MINT','DEPOSIT') AND p.submitted_at > o.lease_until)",
    )
    .bind(org_id)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("wake submitted jobs failed: {e}"))?;
    Ok(())
}

/// Lease due jobs. Jobs that cannot be observed yet (no applied dispatch, unknown route) are deferred
/// here; the second value counts those past their deadline.
async fn lease_due_jobs(pool: &PgPool, org_id: &str) -> Result<(Vec<LeasedJob>, usize), String> {
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    ensure_dispatch_jobs(&mut tx, org_id).await?;

    // Only an applied DISPATCH preparation names the source transaction: its signed envelope was
    // verified on chain, unlike the hash a client submitted. An unresolved job is leased again only
    // while its intent still waits for delivery.
    let rows = sqlx::query(
        "SELECT j.id::text AS job_id,
                j.topic AS topic,
                j.subject_id::text AS intent_id,
                j.attempts AS attempts,
                i.treasury_id::text AS treasury_id,
                i.status AS intent_status,
                i.digest AS digest,
                t.contract AS contract,
                q.route AS route,
                q.gross::text AS gross,
                q.beneficiary AS beneficiary,
                q.action AS action,
                q.destination_asset AS destination_asset,
                p.tx_hash AS tx_hash,
                p.network AS network,
                now() > COALESCE(p.submitted_at, p.updated_at, i.deadline) + interval '30 minutes' AS overdue
         FROM orb_outbox_job j
         JOIN orb_intent i ON i.org_id = j.org_id AND i.id = j.subject_id
         JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id
         JOIN orb_treasury t ON t.org_id = i.org_id AND t.id = i.treasury_id
         LEFT JOIN LATERAL (
             SELECT tx_hash, network, submitted_at, updated_at
             FROM orb_preparation
             WHERE org_id = i.org_id AND subject_id = i.id AND phase = 'DISPATCH'
               AND projection_state = 'APPLIED' AND tx_hash IS NOT NULL
             ORDER BY updated_at DESC
             LIMIT 1
         ) p ON true
         WHERE j.org_id = $1::uuid
           AND j.topic <> 'orbitra.preparation.observe.v1'
           AND (j.outcome = 'PENDING'
                OR (j.outcome = 'UNKNOWN' AND p.tx_hash IS NOT NULL AND i.status = ANY($2)))
           AND j.due_at <= now()
           AND j.lease_until <= now()
         ORDER BY j.due_at ASC, j.row_no ASC
         LIMIT 32
         FOR UPDATE OF j SKIP LOCKED",
    )
    .bind(org_id)
    .bind(LIVE_INTENT_STATUSES)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| format!("lease query failed: {e}"))?;

    let mut leased = Vec::new();
    let mut unresolved = 0usize;
    for row in rows {
        let lease = JobLease {
            org_id: org_id.to_owned(),
            job_id: row.get("job_id"),
            topic: row.get("topic"),
            attempts: row.get::<i32, _>("attempts").saturating_add(1),
            overdue: row.get("overdue"),
        };
        sqlx::query(
            "UPDATE orb_outbox_job
             SET lease_until = now() + interval '30 seconds', attempts = $3
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(&lease.job_id)
        .bind(lease.attempts)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("lease update failed: {e}"))?;

        let Some(job) = job_from_row(&row, org_id, lease.clone()) else {
            unresolved += usize::from(lease.overdue);
            defer_job_tx(
                &mut tx,
                &lease,
                "OUTBOX_MISSING_SOURCE_TX",
                "no applied dispatch transaction on a supported route",
            )
            .await?;
            continue;
        };
        leased.push(job);
    }

    tx.commit()
        .await
        .map_err(|e| format!("lease commit failed: {e}"))?;
    Ok((leased, unresolved))
}

/// The stored intent and its applied dispatch; `None` = no such dispatch on a supported route.
fn job_from_row(row: &sqlx::postgres::PgRow, org_id: &str, lease: JobLease) -> Option<LeasedJob> {
    let route = parse_route_str(&row.get::<String, _>("route"))?;
    let tx_hash = row
        .get::<Option<String>, _>("tx_hash")
        .and_then(|h| normalize_hex32_strict(&h))?;
    let gross = row.get::<String, _>("gross").parse::<i128>().ok()?;
    let network = parse_network_str(row.get::<&str, _>("network"));
    Some(LeasedJob {
        intent_id: row.get("intent_id"),
        treasury_id: row.get("treasury_id"),
        intent_status: row.get("intent_status"),
        digest: row.get("digest"),
        contract: row.get("contract"),
        gross,
        beneficiary: row.get("beneficiary"),
        action: row.get("action"),
        destination_asset: row.get("destination_asset"),
        route,
        source_tx: ChainTransaction {
            id: deterministic_uuid("orb_chain_transaction", &format!("{org_id}:{tx_hash}")),
            org_id: org_id.to_owned(),
            fee_asset: default_fee_asset(&network).to_owned(),
            network,
            tx_hash,
            // Filled from the source proof before anything is stored.
            height: "0".to_owned(),
            block_hash: ZERO_HASH64.to_owned(),
            result: Outcome::Confirmed,
            fee: "0".to_owned(),
            observed_at: now_utc_rfc3339(),
        },
        lease,
    })
}

/// Put a job back without a verdict. Before the delivery deadline it retries with bounded backoff;
/// after it the job is UNKNOWN (never FAILED) and is observed again at a slow cadence.
async fn defer_job_tx(
    tx: &mut Transaction<'_, Postgres>,
    lease: &JobLease,
    error_code: &str,
    detail: &str,
) -> Result<(), String> {
    if lease.overdue {
        finish_job_tx(tx, lease, "UNKNOWN", UNRESOLVED_RETRY_SECS).await?;
        insert_dead_letter(
            tx,
            &lease.org_id,
            &lease.job_id,
            &lease.topic,
            lease.attempts,
            error_code,
            detail,
        )
        .await
    } else {
        let backoff = 1i32 << lease.attempts.clamp(0, 5);
        finish_job_tx(tx, lease, "PENDING", backoff).await
    }
}

/// Release the lease with `outcome`. Every lease increments `attempts`, so a worker whose lease was
/// taken over matches no row and its whole transaction is rolled back.
async fn finish_job_tx(
    tx: &mut Transaction<'_, Postgres>,
    lease: &JobLease,
    outcome: &str,
    due_in_secs: i32,
) -> Result<(), String> {
    let done = sqlx::query(
        "UPDATE orb_outbox_job \
         SET outcome = $4, due_at = now() + ($5 * interval '1 second'), lease_until = now() \
         WHERE org_id = $1::uuid AND id = $2::uuid AND attempts = $3 \
           AND outcome IN ('PENDING','UNKNOWN')",
    )
    .bind(&lease.org_id)
    .bind(&lease.job_id)
    .bind(lease.attempts)
    .bind(outcome)
    .bind(due_in_secs)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("finish outbox job failed: {e}"))?;
    if done.rows_affected() != 1 {
        return Err("outbox job lease lost".to_owned());
    }
    Ok(())
}

async fn begin_runtime_tx(
    pool: &PgPool,
    org_id: &str,
) -> Result<Transaction<'static, Postgres>, String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("tx begin failed: {e}"))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("set_config failed: {e}"))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("role failed: {e}"))?;
    Ok(tx)
}

async fn requeue_job(pool: &PgPool, lease: &JobLease, detail: &str) -> Result<(), String> {
    let mut tx = begin_runtime_tx(pool, &lease.org_id).await?;
    defer_job_tx(&mut tx, lease, "OUTBOX_OBSERVE_FAILED", detail).await?;
    tx.commit()
        .await
        .map_err(|e| format!("requeue commit failed: {e}"))
}

/// Extend the lease right before the job runs (32 jobs share one leasing step) and return the source
/// block recorded by an earlier proof, so observation outlives the RPC retention window.
async fn renew_job_lease(pool: &PgPool, job: &LeasedJob) -> Result<Option<(u64, String)>, String> {
    let mut tx = begin_runtime_tx(pool, &job.lease.org_id).await?;
    let renewed = sqlx::query(
        "UPDATE orb_outbox_job SET lease_until = now() + interval '30 seconds' \
         WHERE org_id = $1::uuid AND id = $2::uuid AND attempts = $3 \
           AND outcome IN ('PENDING','UNKNOWN')",
    )
    .bind(&job.lease.org_id)
    .bind(&job.lease.job_id)
    .bind(job.lease.attempts)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("renew lease failed: {e}"))?;
    if renewed.rows_affected() != 1 {
        return Err("outbox job lease lost".to_owned());
    }
    let known: Option<(String, String)> = sqlx::query_as(
        "SELECT height::text, block_hash FROM orb_inbox \
         WHERE org_id = $1::uuid AND network = $2 AND event_key = $3 AND rewound_by IS NULL",
    )
    .bind(&job.lease.org_id)
    .bind(network_str(&job.source_tx.network))
    .bind(source_event_key(job))
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| format!("read source proof failed: {e}"))?;
    tx.commit()
        .await
        .map_err(|e| format!("renew commit failed: {e}"))?;
    Ok(known.and_then(|(h, b)| Some((h.parse().ok()?, b))))
}

fn source_event_key(job: &LeasedJob) -> String {
    sha256_hex32(&[
        b"ORBITRA/OBSERVED-DISPATCH/1",
        job.intent_id.as_bytes(),
        job.source_tx.tx_hash.as_bytes(),
    ])
}

async fn soroban_result(
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let url = cfg.soroban_rpc_url.trim();
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") {
        return Err("soroban RPC not configured".to_owned());
    }
    let resp = http
        .post(url)
        .timeout(cfg.request_timeout)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
        .send()
        .await
        .map_err(|e| format!("{method}: {e}"))?;
    let mut body: Value = resp.json().await.map_err(|e| format!("{method}: {e}"))?;
    match body.get_mut("result").map(Value::take) {
        Some(r) if r.is_object() => Ok(r),
        _ => Err(format!("{method}: no result")),
    }
}

/// Ledger and ledger hash of the transaction in which the job's treasury dispatched this intent.
/// `None` = the transaction succeeded but is not that dispatch. Anything unclear is an error.
async fn prove_dispatch(
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    job: &LeasedJob,
) -> Result<Option<(u64, String)>, String> {
    if job.source_tx.network != NetworkId::StellarTestnet {
        return Err("source proof supports Stellar dispatches only".to_owned());
    }
    let hash = job.source_tx.tx_hash.trim_start_matches("0x");
    let res = soroban_result(http, cfg, "getTransaction", json!({"hash": hash})).await?;
    let text = |k: &str| res.get(k).and_then(Value::as_str).unwrap_or("");
    if text("status") != "SUCCESS" {
        return Err(format!("source transaction status {:?}", text("status")));
    }
    if strip_hex32_raw(text("txHash")).is_some_and(|h| h != hash) {
        return Err("source transaction hash mismatch".to_owned());
    }
    let ledger = res
        .get("ledger")
        .and_then(Value::as_u64)
        .filter(|l| *l > 0)
        .ok_or("source ledger missing")?;
    let meta = result_meta(&res)?;
    let contract =
        decode_stellar_contract_id(&job.contract).ok_or("treasury contract is not an address")?;
    let digest = axelar_parse_hex32(&job.digest).map_err(|e| format!("intent digest: {e}"))?;
    match dispatched_events(&meta, &contract)?.as_slice() {
        [one] if *one == (digest, job.gross) => {}
        _ => return Ok(None),
    }
    let ledgers = soroban_result(
        http,
        cfg,
        "getLedgers",
        json!({"startLedger": ledger, "pagination": {"limit": 1}}),
    )
    .await?;
    let head = ledgers.pointer("/ledgers/0").unwrap_or(&Value::Null);
    if head.get("sequence").and_then(Value::as_u64) != Some(ledger) {
        return Err("source ledger not returned".to_owned());
    }
    let block = head
        .get("hash")
        .and_then(Value::as_str)
        .and_then(normalize_hex32_strict)
        .ok_or("source ledger hash missing")?;
    Ok(Some((ledger, block)))
}

fn result_meta(res: &Value) -> Result<TransactionMeta, String> {
    res.get("resultMetaXdr")
        .and_then(Value::as_str)
        .and_then(|x| b64_decode(x).ok())
        .and_then(|raw| TransactionMeta::from_xdr(&raw, Limits::none()).ok())
        .ok_or_else(|| "source transaction meta missing or invalid".to_owned())
}

/// Data of every `orb1/<name>` event emitted by `contract`.
fn orb1_events<'a>(
    meta: &'a TransactionMeta,
    contract: &[u8; 32],
    name: &str,
) -> Result<Vec<&'a stellar_xdr::curr::ScVal>, String> {
    use stellar_xdr::curr::{ContractEvent, ContractEventBody, ScVal};
    let events: Vec<&ContractEvent> = match meta {
        TransactionMeta::V3(v3) => v3
            .soroban_meta
            .iter()
            .flat_map(|m| m.events.iter())
            .collect(),
        TransactionMeta::V4(v4) => v4.operations.iter().flat_map(|o| o.events.iter()).collect(),
        _ => return Err("unsupported transaction meta version".to_owned()),
    };
    let is_symbol = |v: Option<&ScVal>, want: &str| matches!(v, Some(ScVal::Symbol(s)) if s.0.as_slice() == want.as_bytes());
    Ok(events
        .into_iter()
        .filter_map(|ev| {
            let ContractEventBody::V0(body) = &ev.body;
            (ev.contract_id.as_ref().and_then(xdr_fixed_32_bytes) == Some(*contract)
                && is_symbol(body.topics.first(), "orb1")
                && is_symbol(body.topics.get(1), name))
            .then_some(&body.data)
        })
        .collect())
}

/// `(digest, gross)` of every `orb1/Dispatched` event emitted by `contract`.
fn dispatched_events(
    meta: &TransactionMeta,
    contract: &[u8; 32],
) -> Result<Vec<([u8; 32], i128)>, String> {
    use stellar_xdr::curr::ScVal;
    let is_symbol = |v: Option<&ScVal>, want: &str| matches!(v, Some(ScVal::Symbol(s)) if s.0.as_slice() == want.as_bytes());
    let mut out = Vec::new();
    for data in orb1_events(meta, contract, "Dispatched")? {
        let ScVal::Map(Some(map)) = data else {
            return Err("Dispatched event data is not a map".to_owned());
        };
        let field = |k: &str| {
            map.iter()
                .find(|e| is_symbol(Some(&e.key), k))
                .map(|e| &e.val)
        };
        match (field("digest"), field("gross")) {
            (Some(ScVal::Bytes(d)), Some(ScVal::I128(g))) => out.push((
                d.as_slice()
                    .try_into()
                    .map_err(|_| "Dispatched digest is not 32 bytes".to_owned())?,
                (i128::from(g.hi) << 64) | i128::from(g.lo),
            )),
            _ => return Err("Dispatched event fields missing".to_owned()),
        }
    }
    Ok(out)
}

/// Does the credited amount, asset and recipient equal what the stored intent dispatched?
fn credit_matches_intent(job: &LeasedJob, vault: &[u8; 20], r: &Receipt) -> bool {
    let (Ok(actual), Ok(fee)) = (r.actual.parse::<i128>(), r.fee.parse::<i128>()) else {
        return false;
    };
    // Stellar source amounts have 7 decimals; CCTP and OFT deliver 6, ITS keeps the source units.
    let sent = match job.route {
        RouteId::ItsStellarSepoliaOrbaxV1 => Some(job.gross),
        _ => (job.gross % 10 == 0).then_some(job.gross / 10),
    };
    let is_cctp = job.route == RouteId::CctpStellarSepoliaUsdcV1;
    // Only CCTP takes its fee from the transferred token, and it mints to the vault.
    let (received, recipient) = if is_cctp {
        (actual.checked_add(fee), hex_encode_prefixed(vault))
    } else {
        (Some(actual), job.beneficiary.clone())
    };
    actual > 0
        && fee >= 0
        && sent.is_some()
        && received == sent
        && r.asset.eq_ignore_ascii_case(&job.destination_asset)
        && r.beneficiary.eq_ignore_ascii_case(&recipient)
}

/// Run one leased job: prove the source, observe the rail, store the result.
/// Returns (facts stored, settled).
async fn run_observe_job(
    pool: &PgPool,
    http: &reqwest::Client,
    cfg: &DaemonConfig,
    job: &mut LeasedJob,
) -> Result<(usize, bool), String> {
    let own;
    let cfg = if matches!(
        job.route,
        RouteId::CctpStellarSepoliaUsdcV1 | RouteId::CctpSepoliaStellarUsdcV1
    ) {
        own = cfg.for_treasury(&job.contract).await?;
        &own
    } else {
        cfg
    };
    let proof = match renew_job_lease(pool, job).await? {
        Some(known) => known,
        None => match prove_dispatch(http, cfg, job).await? {
            Some(proof) => proof,
            None => {
                let facts = [RailFact::Dispute(intent_incident(
                    job,
                    "SOURCE_INTENT_MISMATCH",
                ))];
                return persist_job_facts(pool, &cfg.vault_evm, job, None, &facts, "").await;
            }
        },
    };
    job.source_tx.height = proof.0.to_string();
    job.source_tx.block_hash.clone_from(&proof.1);
    let burn = expected_burn(job)?;
    let (facts, detail) = match cfg
        .observe_transaction(Some(pool), &job.route, &job.source_tx, burn)
        .await
    {
        Ok(facts) => (facts, "no final delivery evidence yet".to_owned()),
        // The source proof is still worth storing; the job itself stays open.
        Err(e) => {
            log_job_error(job, &e);
            (Vec::new(), e)
        }
    };
    persist_job_facts(pool, &cfg.vault_evm, job, Some(&proof), &facts, &detail).await
}

fn log_job_error(job: &LeasedJob, err: &str) {
    eprintln!(
        "orbitra-indexer observe job deferred org={} intent={} err={}",
        job.lease.org_id,
        job.intent_id,
        redact_error_detail(err)
    );
}

fn expected_burn(job: &LeasedJob) -> Result<Option<ExpectedBurn>, String> {
    if job.route != RouteId::CctpStellarSepoliaUsdcV1 {
        return Ok(None);
    }
    Ok(Some(ExpectedBurn {
        treasury: decode_stellar_contract_id(&job.contract)
            .ok_or("treasury contract is not an address")?,
        digest: axelar_parse_hex32(&job.digest).map_err(|e| format!("intent digest: {e}"))?,
        beneficiary: parse_evm_address_hex(&job.beneficiary)
            .map_err(|e| format!("intent beneficiary: {e}"))?,
        gross: job.gross,
    }))
}

/// Incident about this intent's own source transaction.
fn intent_incident(job: &LeasedJob, code: &str) -> Incident {
    Incident {
        id: deterministic_uuid(
            "orb_incident",
            &format!("{}:{}:{code}", job.intent_id, job.source_tx.tx_hash),
        ),
        org_id: job.lease.org_id.clone(),
        treasury_id: job.treasury_id.clone(),
        code: code.to_owned(),
        evidence_id: job.source_tx.tx_hash.clone(),
        opened_at: now_utc_rfc3339(),
        closed: false,
    }
}

/// Store what was observed and move the intent. `proof` is the proven source ledger; without it only
/// an incident can be stored. Returns (facts stored, settled).
async fn persist_job_facts(
    pool: &PgPool,
    vault: &[u8; 20],
    job: &LeasedJob,
    proof: Option<&(u64, String)>,
    facts: &[RailFact],
    detail: &str,
) -> Result<(usize, bool), String> {
    let org_id = job.lease.org_id.as_str();
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    let mut persisted = 0usize;
    let mut source_tx_id = None;
    if let Some((ledger, block)) = proof {
        source_tx_id = Some(store_chain_tx(&mut tx, &job.source_tx).await?);
        insert_inbox_event(
            &mut tx,
            job,
            &NetworkId::StellarTestnet,
            "soroban-ledger",
            &source_event_key(job),
            &job.source_tx.tx_hash,
            &ledger.to_string(),
            block,
        )
        .await?;
        persisted += 1;
    }

    let destination = destination_tx(&job.route, facts);
    let mut message_id = None;
    let mut credit = None;
    let mut dispute: Option<Incident> = None;
    for fact in facts {
        match fact {
            RailFact::Source(_) => {}
            RailFact::Message(msg, _meta) => {
                let source = source_tx_id
                    .as_deref()
                    .ok_or("provider message without a proven source")?;
                message_id = store_message(&mut tx, job, source, msg).await?;
                if message_id.is_none() {
                    dispute.get_or_insert_with(|| intent_incident(job, "MESSAGE_INTENT_MISMATCH"));
                }
                persisted += 1;
            }
            RailFact::Credit(r) if credit_matches_intent(job, vault, r) => credit = Some(r),
            RailFact::Credit(_) => {
                dispute.get_or_insert_with(|| intent_incident(job, "CREDIT_INTENT_MISMATCH"));
            }
            RailFact::Dispute(inc) => {
                dispute.get_or_insert_with(|| inc.clone());
            }
        }
    }

    // (evidence, delivered, receipt state, transition type, intent status)
    let verdict = if let Some(inc) = &dispute {
        let evidence = normalize_hex32_strict(&inc.evidence_id)
            .unwrap_or_else(|| job.source_tx.tx_hash.clone());
        sqlx::query(
            "INSERT INTO orb_incident (id, org_id, treasury_id, code, evidence_id, opened_at, closed)
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, now(), $6)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(ensure_uuid("orb_incident", org_id, &inc.id))
        .bind(org_id)
        .bind(&job.treasury_id)
        .bind(&inc.code)
        .bind(&evidence)
        .bind(inc.closed)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("insert orb_incident failed: {e}"))?;
        persisted += 1;
        Some((
            evidence,
            false,
            "DISPUTED",
            "orbitra.receipt.disputed.v1",
            "RECONCILIATION_REQUIRED",
        ))
    } else if let (Some(r), Some(dst), Some(msg_id)) = (credit, destination, &message_id) {
        let status = store_credit_tx(&mut tx, job, r, dst, msg_id).await?;
        persisted += 1;
        Some((
            dst.tx_hash.clone(),
            true,
            "RECEIVED",
            "orbitra.receipt.received.v1",
            status,
        ))
    } else {
        None
    };

    let settled = verdict.is_some();
    if let Some((evidence, delivered, receipt, receipt_type, status)) = verdict {
        move_intent_tx(&mut tx, job, status, LIVE_INTENT_STATUSES).await?;
        if delivered {
            insert_job_transition(
                &mut tx,
                job,
                ("delivery", job.delivery_state(), "DELIVERED"),
                "INDEXER",
                "orbitra.delivery.delivered.v1",
                &evidence,
            )
            .await?;
        }
        insert_job_transition(
            &mut tx,
            job,
            ("receipt", "NONE", receipt),
            "INDEXER",
            receipt_type,
            &evidence,
        )
        .await?;
        finish_job_tx(&mut tx, &job.lease, "CONFIRMED", 0).await?;
    } else {
        if job.lease.overdue && job.intent_status == "PENDING" {
            move_intent_tx(&mut tx, job, "DELAYED", &["PENDING"]).await?;
            insert_job_transition(
                &mut tx,
                job,
                ("delivery", "PENDING", "DELAYED"),
                "CLOCK",
                "orbitra.delivery.delayed.v1",
                &job.source_tx.tx_hash,
            )
            .await?;
        }
        defer_job_tx(&mut tx, &job.lease, "OUTBOX_DELIVERY_UNRESOLVED", detail).await?;
    }
    tx.commit()
        .await
        .map_err(|e| format!("persist commit failed: {e}"))?;
    Ok((persisted, settled))
}

/// The destination transaction the rail proved, if any.
fn destination_tx<'a>(route: &RouteId, facts: &'a [RailFact]) -> Option<&'a ChainTransaction> {
    facts.iter().find_map(|f| match f {
        RailFact::Source(t)
            if t.network == destination_network(route)
                && is_valid_hex32(&t.tx_hash)
                && is_valid_hex32(&t.block_hash) =>
        {
            Some(t)
        }
        _ => None,
    })
}

/// Store a proven destination credit (one receipt per intent); returns the intent's next status.
async fn store_credit_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &LeasedJob,
    r: &Receipt,
    dst: &ChainTransaction,
    message_id: &str,
) -> Result<&'static str, String> {
    let org_id = job.lease.org_id.as_str();
    let dst_id = store_chain_tx(tx, dst).await?;
    sqlx::query(
        "INSERT INTO orb_receipt (id, org_id, intent_id, message_id, tx_id, asset, actual, fee, beneficiary, observed_at)
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid, $6, $7::numeric(38,0), $8::numeric(38,0), $9, now())
         ON CONFLICT (intent_id) DO NOTHING",
    )
    .bind(ensure_uuid("orb_receipt", org_id, &r.id))
    .bind(org_id)
    .bind(&job.intent_id)
    .bind(message_id)
    .bind(&dst_id)
    .bind(&r.asset)
    .bind(&r.actual)
    .bind(&r.fee)
    .bind(&r.beneficiary)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("insert orb_receipt failed: {e}"))?;
    insert_inbox_event(
        tx,
        job,
        &dst.network,
        "sepolia-head",
        &sha256_hex32(&[
            b"ORBITRA/OBSERVED-CREDIT/1",
            job.intent_id.as_bytes(),
            dst.tx_hash.as_bytes(),
        ]),
        &dst.tx_hash,
        &dst.height,
        &dst.block_hash,
    )
    .await?;
    // A deposit completes only on its own deposit event, which this daemon does not observe.
    Ok(if job.action == "TRANSFER" {
        "COMPLETED"
    } else {
        "RECEIVED"
    })
}

async fn move_intent_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &LeasedJob,
    status: &str,
    from: &[&str],
) -> Result<(), String> {
    let moved = sqlx::query(
        "UPDATE orb_intent SET status = $3, revision = revision + 1 \
         WHERE org_id = $1::uuid AND id = $2::uuid AND status = ANY($4)",
    )
    .bind(&job.lease.org_id)
    .bind(&job.intent_id)
    .bind(status)
    .bind(from)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("update orb_intent status failed: {e}"))?;
    if moved.rows_affected() != 1 {
        return Err("intent is no longer awaiting delivery".to_owned());
    }
    Ok(())
}

async fn insert_job_transition(
    tx: &mut Transaction<'_, Postgres>,
    job: &LeasedJob,
    (machine, prior, next): (&str, &str, &str),
    actor: &str,
    kind: &str,
    evidence: &str,
) -> Result<(), String> {
    let org_id = job.lease.org_id.as_str();
    let res = async {
        let rev = next_transition_revision_tx(tx, org_id, &job.intent_id).await?;
        insert_transition_tx(
            tx,
            org_id,
            &job.intent_id,
            machine,
            prior,
            next,
            actor,
            kind,
            rev,
            evidence,
            0,
        )
        .await
    }
    .await;
    res.map_err(|e| match e {
        ProjectionError::Quarantine { reason } => reason,
        ProjectionError::Database(e) => e,
    })
}

/// Store the transaction if it is new and return the id of the row that holds it: the API may have
/// stored the same hash under its own id.
async fn store_chain_tx(
    tx: &mut Transaction<'_, Postgres>,
    t: &ChainTransaction,
) -> Result<String, String> {
    sqlx::query(
        "INSERT INTO orb_chain_transaction (id, org_id, network, tx_hash, height, block_hash, result, fee_asset, fee, observed_at)
         VALUES ($1::uuid, $2::uuid, $3, $4, $5::numeric(38,0), $6, $7, $8, $9::numeric(38,0), now())
         ON CONFLICT (network, tx_hash) DO NOTHING",
    )
    .bind(ensure_uuid("orb_chain_transaction", &t.org_id, &t.id))
    .bind(&t.org_id)
    .bind(network_str(&t.network))
    .bind(&t.tx_hash)
    .bind(&t.height)
    .bind(&t.block_hash)
    .bind(outcome_str(&t.result))
    .bind(&t.fee_asset)
    .bind(&t.fee)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("insert orb_chain_transaction failed: {e}"))?;
    sqlx::query_scalar(
        "SELECT id::text FROM orb_chain_transaction \
         WHERE org_id = $1::uuid AND network = $2 AND tx_hash = $3",
    )
    .bind(&t.org_id)
    .bind(network_str(&t.network))
    .bind(&t.tx_hash)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| format!("read orb_chain_transaction failed: {e}"))?
    .ok_or_else(|| "transaction hash is recorded for another organization".to_owned())
}

/// Upsert the provider message. `None` = the message or its source transaction already belongs to
/// another intent.
async fn store_message(
    tx: &mut Transaction<'_, Postgres>,
    job: &LeasedJob,
    source_tx_id: &str,
    msg: &ProviderMessage,
) -> Result<Option<String>, String> {
    let org_id = job.lease.org_id.as_str();
    let msg_uuid = ensure_uuid("orb_provider_message", org_id, &msg.id);
    let message_key = normalize_hash64(&msg.message_key, &msg_uuid);
    // One source transaction is one external payment, whatever the route (AUD-12). The lock stops
    // two writers from both passing the NOT EXISTS below.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('orb_source_tx'), hashtext($1))")
        .bind(source_tx_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| format!("lock source transaction failed: {e}"))?;
    sqlx::query_scalar(
        "INSERT INTO orb_provider_message (id, org_id, intent_id, route, source_tx_id, message_key, payload_hash, outcome)
         SELECT $1::uuid, $2::uuid, $3::uuid, $4, $5::uuid, $6, $7, $8
         WHERE NOT EXISTS (SELECT 1 FROM orb_provider_message
             WHERE org_id = $2::uuid AND source_tx_id = $5::uuid AND intent_id <> $3::uuid)
         ON CONFLICT (route, message_key) DO UPDATE
         SET outcome = EXCLUDED.outcome
         WHERE orb_provider_message.intent_id = EXCLUDED.intent_id
         RETURNING id::text",
    )
    .bind(&msg_uuid)
    .bind(org_id)
    .bind(&job.intent_id)
    .bind(route_str(&msg.route))
    .bind(source_tx_id)
    .bind(&message_key)
    .bind(normalize_hash64(&msg.payload_hash, &message_key))
    .bind(outcome_str(&msg.outcome))
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| format!("upsert orb_provider_message failed: {e}"))
}

/// Record an observation with everything `rewind_sqlx` needs to find and reverse its effects.
/// `evidence` is the transaction hash, the same id the ledger postings carry.
#[allow(clippy::too_many_arguments)]
async fn insert_inbox_event(
    tx: &mut Transaction<'_, Postgres>,
    job: &LeasedJob,
    network: &NetworkId,
    stream: &str,
    event_key: &str,
    evidence: &str,
    height: &str,
    block_hash: &str,
) -> Result<(), String> {
    let org_id = job.lease.org_id.as_str();
    sqlx::query(
        "INSERT INTO orb_inbox (id, org_id, network, event_key, payload_hash, height, position, observed_at, evidence_digest, block_hash, subject_id, treasury_id, stream)
         VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::numeric(38,0), 0, now(), $5, $7, $8::uuid, $9::uuid, $10)
         ON CONFLICT (org_id, network, event_key) DO UPDATE
         SET rewound_by = NULL, generation = orb_inbox.generation + 1, height = EXCLUDED.height,
             block_hash = EXCLUDED.block_hash, observed_at = EXCLUDED.observed_at
         WHERE orb_inbox.rewound_by IS NOT NULL AND orb_inbox.payload_hash = EXCLUDED.payload_hash",
    )
    .bind(deterministic_uuid("orb_inbox", &format!("{org_id}:{event_key}")))
    .bind(org_id)
    .bind(network_str(network))
    .bind(event_key)
    .bind(evidence)
    .bind(height)
    .bind(block_hash)
    .bind(&job.intent_id)
    .bind(&job.treasury_id)
    .bind(stream)
    .execute(&mut **tx)
    .await
    .map_err(|e| format!("insert orb_inbox failed: {e}"))?;
    Ok(())
}

struct StrictRailEnv {
    vault_evm: [u8; 20],
    reference_deposit_evm: [u8; 20],
    lz_sepolia_oft: String,
    axelar_epoch: [u8; 32],
    axelar_registration: Option<ManagerVerificationReport>,
}

/// Same env names as crates/api/src/rails.rs, but a set-and-malformed value is a startup
/// error and a partial Axelar registration set is rejected; unset yields fail-closed values.
fn parse_strict_rail_env(
    get: &dyn Fn(&str) -> Option<String>,
    token_id: [u8; 32],
) -> Result<StrictRailEnv, String> {
    let hex32 = |k: &str| -> Result<Option<[u8; 32]>, String> {
        get(k)
            .map(|v| axelar_parse_hex32(&v).map_err(|e| format!("{k} malformed: {e}")))
            .transpose()
    };
    let evm20 = |k: &str| -> Result<Option<[u8; 20]>, String> {
        get(k)
            .map(|v| parse_evm_address_hex(&v).map_err(|e| format!("{k} malformed: {e}")))
            .transpose()
    };
    let lz_sepolia_oft = match evm20("ORBITRA_LZ_SEPOLIA_OFT")? {
        Some(a) if a != [0u8; 20] => hex_encode_prefixed(&a),
        Some(_) => return Err("ORBITRA_LZ_SEPOLIA_OFT must not be the zero address".to_owned()),
        None => String::new(),
    };
    if get("ORBITRA_AXELAR_TOKEN_ID").is_some() && token_id == [0u8; 32] {
        return Err("ORBITRA_AXELAR_TOKEN_ID malformed or zero".to_owned());
    }
    let axelar_epoch = hex32("ORBITRA_AXELAR_EPOCH")?.unwrap_or([0u8; 32]);
    let parts = (
        hex32("ORBITRA_AXELAR_SALT")?,
        hex32("ORBITRA_AXELAR_STELLAR_TOKEN")?,
        hex32("ORBITRA_AXELAR_STELLAR_MANAGER")?,
        evm20("ORBITRA_AXELAR_SEPOLIA_TOKEN")?,
        evm20("ORBITRA_AXELAR_SEPOLIA_MANAGER")?,
    );
    let axelar_registration = match parts {
        (None, None, None, None, None) => None,
        (Some(salt), Some(stellar_token), Some(stellar_manager), Some(st), Some(sm)) => {
            if token_id == [0u8; 32] {
                return Err("Axelar registration set but ORBITRA_AXELAR_TOKEN_ID unset".to_owned());
            }
            Some(ManagerVerificationReport {
                token_id,
                salt,
                stellar_token,
                stellar_manager,
                sepolia_token: st,
                sepolia_manager: sm,
            })
        }
        _ => return Err("Axelar registration env set must be complete (SALT, STELLAR_TOKEN, STELLAR_MANAGER, SEPOLIA_TOKEN, SEPOLIA_MANAGER)".to_owned()),
    };
    let nonzero20 = |k: &str| match evm20(k)? {
        Some(a) if a == [0u8; 20] => Err(format!("{k} must not be the zero address")),
        a => Ok(a.unwrap_or_default()),
    };
    Ok(StrictRailEnv {
        vault_evm: nonzero20("ORBITRA_VAULT_EVM")?,
        reference_deposit_evm: nonzero20("ORBITRA_REFERENCE_DEPOSIT_EVM")?,
        lz_sepolia_oft,
        axelar_epoch,
        axelar_registration,
    })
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

pub mod resolve;

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn hex_lower(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// Real CCTP V2 burn message (Stellar 27 -> Sepolia 0), encoded by the strict rail codec.
    fn valid_cctp_v2_message() -> Vec<u8> {
        use orbitra_rail_cctp::message::{encode_v2, BurnBody, CctpV2Message};
        encode_v2(&CctpV2Message {
            version: 1,
            source_domain: 27,
            destination_domain: 0,
            nonce: [0x11; 32],
            sender: [0x22; 32],
            recipient: [0x33; 32],
            destination_caller: [0u8; 32],
            min_finality_threshold: 2000,
            finality_threshold_executed: 2000,
            message_body: Vec::new(),
            body: BurnBody {
                version: 1,
                burn_token: [0x44; 32],
                mint_recipient: [0x33; 32],
                amount: 1_000_000,
                message_sender: [0x22; 32],
                max_fee: 5_000,
                fee_executed: 0,
                expiration_block: 0,
                hook_data: Vec::new(),
            },
        })
        .expect("valid fixture")
    }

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
                                "message": format!("0x{}", hex_lower(&valid_cctp_v2_message())),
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
                            "messageId": format!("0x{}-6", "aa".repeat(32)),
                            "status": "source_gateway_called",
                            "payloadHash": format!("0x{}", "aa".repeat(32)),
                            "tokenId": format!("0x{}", "11".repeat(32)),
                            "recipient": "0x3333333333333333333333333333333333333333",
                            "amount": "1000000"
                        })
                    } else if req.contains("\"getTransaction\"") {
                        json!({"jsonrpc": "2.0", "id": 1, "result": {"status": "NOT_FOUND"}})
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

    fn env_of(pairs: &[(&str, String)]) -> impl Fn(&str) -> Option<String> {
        let m: std::collections::HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn strict_env_unset_is_fail_closed() {
        let r = parse_strict_rail_env(&env_of(&[]), [0u8; 32]).unwrap();
        assert!(r.lz_sepolia_oft.is_empty());
        assert_eq!(r.axelar_epoch, [0u8; 32]);
        assert!(r.axelar_registration.is_none());
    }

    #[test]
    fn strict_env_set_populates_config() {
        let h = |c: &str| format!("0x{}", c.repeat(64));
        let a = |c: &str| format!("0x{}", c.repeat(40));
        let env = env_of(&[
            ("ORBITRA_LZ_SEPOLIA_OFT", a("a")),
            ("ORBITRA_AXELAR_EPOCH", h("e")),
            ("ORBITRA_AXELAR_SALT", h("1")),
            ("ORBITRA_AXELAR_STELLAR_TOKEN", h("2")),
            ("ORBITRA_AXELAR_STELLAR_MANAGER", h("3")),
            ("ORBITRA_AXELAR_SEPOLIA_TOKEN", a("4")),
            ("ORBITRA_AXELAR_SEPOLIA_MANAGER", a("5")),
        ]);
        let r = parse_strict_rail_env(&env, [0x11; 32]).unwrap();
        assert_eq!(r.lz_sepolia_oft, a("a"));
        assert_eq!(r.axelar_epoch, [0xee; 32]);
        let reg = r.axelar_registration.unwrap();
        assert_eq!(reg.token_id, [0x11; 32]);
        assert_eq!(reg.sepolia_manager, [0x55; 20]);
    }

    #[test]
    fn strict_env_malformed_or_partial_errors() {
        let bad = |k: &'static str, v: &str| {
            parse_strict_rail_env(&env_of(&[(k, v.to_owned())]), [0x11; 32]).is_err()
        };
        assert!(bad("ORBITRA_LZ_SEPOLIA_OFT", "0x12"));
        assert!(bad(
            "ORBITRA_LZ_SEPOLIA_OFT",
            &format!("0x{}", "0".repeat(40))
        ));
        assert!(bad("ORBITRA_AXELAR_EPOCH", "nothex"));
        assert!(bad("ORBITRA_AXELAR_SALT", &format!("0x{}", "1".repeat(64)))); // partial set
        assert!(parse_strict_rail_env(
            &env_of(&[("ORBITRA_AXELAR_TOKEN_ID", "zz".to_owned())]),
            [0u8; 32]
        )
        .is_err());
    }

    #[test]
    fn daemon_rail_configs_carry_strict_inputs() {
        let mut cfg = DaemonConfig {
            database_url: String::new(),
            discovery_database_url: None,
            org_ids: vec![],
            worker_id: "t".to_owned(),
            poll_secs: 1,
            once: true,
            soroban_rpc_url: String::new(),
            sepolia_rpc_url: String::new(),
            iris_base_url: String::new(),
            lz_scan_base_url: String::new(),
            axelarscan_base_url: String::new(),
            vault_evm: [0x22; 20],
            reference_deposit_evm: [0x34; 20],
            lz_oft_contract: String::new(),
            lz_stellar_endpoint: DEFAULT_LZ_ENDPOINT_STELLAR.to_owned(),
            axelar_its_gateway: DEFAULT_AXELAR_ITS_STELLAR.to_owned(),
            axelar_token_id: [0x11; 32],
            lz_sepolia_oft: String::new(),
            axelar_epoch: [0u8; 32],
            axelar_registration: None,
            request_timeout: Duration::from_secs(3),
        };
        assert!(cfg.lz_rpc_config("o").sepolia_oft.is_empty());
        assert!(cfg.axelar_rpc_config("o").registration.is_none());
        let h = |c: &str| format!("0x{}", c.repeat(64));
        let a = |c: &str| format!("0x{}", c.repeat(40));
        let env = env_of(&[
            ("ORBITRA_LZ_SEPOLIA_OFT", a("a")),
            ("ORBITRA_AXELAR_EPOCH", h("e")),
            ("ORBITRA_AXELAR_SALT", h("1")),
            ("ORBITRA_AXELAR_STELLAR_TOKEN", h("2")),
            ("ORBITRA_AXELAR_STELLAR_MANAGER", h("3")),
            ("ORBITRA_AXELAR_SEPOLIA_TOKEN", a("4")),
            ("ORBITRA_AXELAR_SEPOLIA_MANAGER", a("5")),
        ]);
        let r = parse_strict_rail_env(&env, [0x11; 32]).unwrap();
        cfg.lz_sepolia_oft = r.lz_sepolia_oft;
        cfg.axelar_epoch = r.axelar_epoch;
        cfg.axelar_registration = r.axelar_registration;
        assert_eq!(cfg.lz_rpc_config("o").sepolia_oft, a("a"));
        let ax = cfg.axelar_rpc_config("o");
        assert_eq!(ax.epoch, [0xee; 32]);
        assert!(ax.registration.is_some());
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
            vault_evm: [0x22; 20],
            reference_deposit_evm: [0x34; 20],
            lz_oft_contract: "CDAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAF7D".to_owned(),
            lz_stellar_endpoint: DEFAULT_LZ_ENDPOINT_STELLAR.to_owned(),
            axelar_its_gateway: DEFAULT_AXELAR_ITS_STELLAR.to_owned(),
            axelar_token_id: [0x11; 32],
            lz_sepolia_oft: String::new(),
            axelar_epoch: [0u8; 32],
            axelar_registration: None,
            request_timeout: Duration::from_secs(3),
        };
        let http = reqwest::Client::new();
        let (tips, tip_failures) = cfg.poll_chain_tips_with_status(&http).await;
        assert!(
            tip_failures.is_empty(),
            "unexpected tip failures: {tip_failures:?}"
        );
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
            .observe_transaction(None, &RouteId::CctpStellarSepoliaUsdcV1, &src_tx, None)
            .await
            .expect("cctp observe");
        assert!(cctp_facts
            .iter()
            .any(|f| matches!(f, RailFact::Message(_, _))));

        let oft_facts = cfg
            .observe_transaction(None, &RouteId::OftStellarSepoliaOrblzV1, &src_tx, None)
            .await
            .expect("oft observe");
        assert!(oft_facts
            .iter()
            .any(|f| matches!(f, RailFact::Message(_, _))));

        let its_facts = cfg
            .observe_transaction(None, &RouteId::ItsStellarSepoliaOrbaxV1, &src_tx, None)
            .await
            .expect("its observe");
        assert!(its_facts
            .iter()
            .any(|f| matches!(f, RailFact::Message(_, _))));

        handle.abort();
    }

    fn stellar_tip(h: u64) -> ChainTip {
        ChainTip {
            network: NetworkId::StellarTestnet,
            stream: "soroban-ledger".to_owned(),
            height: h,
            finalized_height: Some(h),
            block_hash: format!("0x{}", "11".repeat(32)),
            cursor: format!("ledger:{h}"),
        }
    }

    #[test]
    fn classify_tip_rewinds_regression_and_flags_stellar_gap() {
        let org = "00000000-0000-4000-8000-000000000001";
        let prior = |h| Some((h, format!("0x{}", "22".repeat(32))));
        assert_eq!(
            classify_tip(org, &stellar_tip(100), None),
            TipAction::Advance
        );
        assert_eq!(
            classify_tip(org, &stellar_tip(150), prior(100)),
            TipAction::Advance
        );
        assert_eq!(
            classify_tip(org, &stellar_tip(99), prior(100)),
            TipAction::Rewind
        );
        assert_eq!(
            classify_tip(org, &stellar_tip(222), prior(100)),
            TipAction::Gap(101, 221)
        );
        assert_eq!(
            classify_tip(org, &stellar_tip(102), prior(100)),
            TipAction::Advance
        );
        assert_eq!(
            classify_tip(org, &stellar_tip(101), prior(100)),
            TipAction::Advance
        );
        let mut sep = stellar_tip(98);
        sep.network = NetworkId::Eip15511155111;
        assert_eq!(classify_tip(org, &sep, prior(100)), TipAction::Advance);
        sep.height = 90;
        assert_eq!(classify_tip(org, &sep, prior(100)), TipAction::Rewind);
    }

    #[test]
    fn rewind_needs_second_identical_poll() {
        let org = "00000000-0000-4000-8000-0000000000f1";
        let t = stellar_tip(50);
        assert!(!confirm_rewind(org, &t));
        assert!(confirm_rewind(org, &t));
        // a different regressed tip restarts confirmation
        assert!(!confirm_rewind(org, &t));
        assert!(!confirm_rewind(org, &stellar_tip(49)));
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_overdrawn_ledger_bucket_opens_one_incident() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgIndexerStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("apply migrations");
        let org = "00000000-0000-4000-8000-0000000000f1";
        let treasury = "00000000-0000-4000-8000-0000000000f2";
        let h = |c: &str| format!("0x{}", c.repeat(64));
        for q in [
            format!("INSERT INTO orb_organization (id, name, created_at) VALUES ('{org}', 'AUD01', now()) ON CONFLICT DO NOTHING"),
            format!("INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) VALUES ('{treasury}', '{org}', 'T', 'C{}', '{}', false, now()) ON CONFLICT DO NOTHING", "A".repeat(55), h("1")),
        ] {
            sqlx::query(sqlx::AssertSqlSafe(q)).execute(pg.pool()).await.unwrap();
        }
        let post = |debit: &'static str, credit: &'static str, key: String| {
            let pool = pg.pool().clone();
            let evidence = h("2");
            async move {
                let mut tx = pool.begin().await.unwrap();
                sqlx::query("SELECT set_config('orbitra.org', $1, true)")
                    .bind(org)
                    .execute(&mut *tx)
                    .await
                    .unwrap();
                assert!(insert_ledger_entry_tx(
                    &mut tx, org, treasury, "USDC", debit, credit, "10", &evidence, &key
                )
                .await
                .is_ok());
                tx.commit().await.unwrap();
            }
        };
        let incidents = || async {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM orb_incident WHERE org_id = $1::uuid AND code = 'LEDGER_UNBALANCED'",
            )
            .bind(org)
            .fetch_one(pg.pool())
            .await
            .unwrap()
        };
        // hold then release nets to zero; `free` running negative is normal here
        post("held", "free", h("3")).await;
        post("free", "held", h("4")).await;
        check_ledger(pg.pool(), org).await.unwrap();
        assert_eq!(incidents().await, 0);
        // a second release with no hold behind it
        post("free", "held", h("5")).await;
        check_ledger(pg.pool(), org).await.unwrap();
        check_ledger(pg.pool(), org).await.unwrap();
        assert_eq!(incidents().await, 1);
        // the API funds a claim, the daemon's reclaim drains it: nets to zero
        post("claim", "opening", h("6")).await;
        post("beneficiary", "claim", h("7")).await;
        check_ledger(pg.pool(), org).await.unwrap();
        assert_eq!(incidents().await, 1);
        // a reclaim with no funding behind it
        post("beneficiary", "claim", h("8")).await;
        check_ledger(pg.pool(), org).await.unwrap();
        assert_eq!(incidents().await, 2);
        // resolved stays resolved until a newer drain, which reopens the same row
        let open = || async {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM orb_incident WHERE org_id = $1::uuid AND NOT closed",
            )
            .bind(org)
            .fetch_one(pg.pool())
            .await
            .unwrap()
        };
        sqlx::query("UPDATE orb_incident SET closed = true WHERE org_id = $1::uuid")
            .bind(org)
            .execute(pg.pool())
            .await
            .unwrap();
        check_ledger(pg.pool(), org).await.unwrap();
        assert_eq!(open().await, 0);
        post("beneficiary", "claim", h("9")).await;
        check_ledger(pg.pool(), org).await.unwrap();
        assert_eq!((open().await, incidents().await), (1, 2));
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_daemon_rewinds_regression_and_flags_gap() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgIndexerStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("apply migrations");
        let org_id = "00000000-0000-4000-8000-0000000000e1";
        sqlx::query(
            "INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, 'A61fix Org', '2026-12-22T00:00:00Z') ON CONFLICT (id) DO NOTHING",
        )
        .bind(org_id)
        .execute(pg.pool())
        .await
        .expect("insert org");
        let cfg = DaemonConfig {
            database_url: db_url.clone(),
            discovery_database_url: None,
            org_ids: vec![org_id.to_owned()],
            worker_id: "t".to_owned(),
            poll_secs: 1,
            once: true,
            soroban_rpc_url: String::new(),
            sepolia_rpc_url: String::new(),
            iris_base_url: String::new(),
            lz_scan_base_url: String::new(),
            axelarscan_base_url: String::new(),
            vault_evm: [0x22; 20],
            reference_deposit_evm: [0x34; 20],
            lz_oft_contract: String::new(),
            lz_stellar_endpoint: DEFAULT_LZ_ENDPOINT_STELLAR.to_owned(),
            axelar_its_gateway: DEFAULT_AXELAR_ITS_STELLAR.to_owned(),
            axelar_token_id: [0x11; 32],
            lz_sepolia_oft: String::new(),
            axelar_epoch: [0u8; 32],
            axelar_registration: None,
            request_timeout: Duration::from_secs(3),
        };
        let read = |q: &'static str| {
            let pool = pg.pool().clone();
            async move {
                let mut tx = pool.begin().await.unwrap();
                sqlx::query("SELECT set_config('orbitra.org', $1, true)")
                    .bind(org_id)
                    .execute(&mut *tx)
                    .await
                    .unwrap();
                sqlx::query("SET LOCAL ROLE orbitra_runtime")
                    .execute(&mut *tx)
                    .await
                    .unwrap();
                let r: (String, bool) = sqlx::query_as(q).fetch_one(&mut *tx).await.unwrap();
                tx.commit().await.unwrap();
                r
            }
        };
        const Q: &str = "SELECT height::text, cursor_gap_detected FROM orb_indexer_checkpoint WHERE stream = 'soroban-ledger'";
        upsert_org_checkpoints(pg.pool(), org_id, &[stellar_tip(5000)])
            .await
            .unwrap();
        // regression: rewound to 4990, checkpoint moves back
        // first sighting is unconfirmed (stale-RPC guard): nothing rewound
        let (rw, _) = reconcile_org_checkpoints(pg.pool(), &cfg, org_id, &[stellar_tip(4990)])
            .await
            .unwrap();
        assert_eq!(rw, 0);
        assert_eq!(read(Q).await.0, "5000");
        let (rw, gaps) = reconcile_org_checkpoints(pg.pool(), &cfg, org_id, &[stellar_tip(4990)])
            .await
            .unwrap();
        assert_eq!((rw, gaps.len()), (1, 0));
        assert_eq!(read(Q).await.0, "4990");
        // gap: jump far ahead, range reported and flag persisted after upsert
        let tip = stellar_tip(4990 + 200);
        let (rw, gaps) =
            reconcile_org_checkpoints(pg.pool(), &cfg, org_id, std::slice::from_ref(&tip))
                .await
                .unwrap();
        assert_eq!(rw, 0);
        assert_eq!(gaps.len(), 1);
        upsert_org_checkpoints(pg.pool(), org_id, &[tip])
            .await
            .unwrap();
        mark_cursor_gaps(pg.pool(), org_id, &gaps).await.unwrap();
        assert!(read(Q).await.1);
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
        assert_eq!(
            row.get::<Option<String>, _>(3).as_deref(),
            Some("RPC_TIMEOUT")
        );
        tx.commit().await.unwrap();

        let mut tx1 = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx1)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) \
             VALUES ($1::uuid, $2::uuid, 'observe', $3, $1::uuid, now(), now(), 8, 'PENDING') ON CONFLICT DO NOTHING",
        )
        .bind(job_id)
        .bind(org_id)
        .bind(format!("0x{}", "d2".repeat(32)))
        .execute(&mut *tx1)
        .await
        .unwrap();
        tx1.commit().await.unwrap();
        let lease = JobLease {
            org_id: org_id.to_owned(),
            job_id: job_id.to_owned(),
            topic: "observe".to_owned(),
            attempts: 8,
            overdue: true,
        };
        requeue_job(pg.pool(), &lease, "upstream postgres://secret@host failed")
            .await
            .expect("dead letter");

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
        .bind(serde_json::json!({
            "kind": "APPROVE_FUNDING",
            "treasury_id": tr_id,
            "contract": "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ",
            "asset": "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5",
            "amount": "1000000",
            "network": "stellar:testnet",
            "funding_digest": format!("0x{}", "71".repeat(32)),
            "signer": "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5",
            "until": 1900000000u64
        }).to_string())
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

        let fund_obs = VerifiedSorobanObservation {
            observation_uuid: derive_obs_uuid(prep_fund_id, &format!("0x{}", "71".repeat(32))),
            ledger: Some(101),
            envelope_sha256: None,
        };
        let fund_job = LeasedPreparationJob {
            job_id: job_fund_id.to_owned(),
            prep_id: prep_fund_id.to_owned(),
            subject_id: tr_id.to_owned(),
            treasury_id: tr_id.to_owned(),
            phase: "APPROVE".to_owned(),
            signer: "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            network: "stellar:testnet".to_owned(),
            tx_hash: format!("0x{}", "71".repeat(32)),
            action_kind: "APPROVE_FUNDING".to_owned(),
            action_payload: Some(serde_json::json!({
                "kind": "APPROVE_FUNDING",
                "treasury_id": tr_id,
                "contract": "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ",
                "asset": "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5",
                "amount": "1000000",
                "network": "stellar:testnet",
                "funding_digest": format!("0x{}", "71".repeat(32)),
                "signer": "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5",
                "until": 1900000000u64
            })),
            projection_state: "UNAPPLIED".to_owned(),
            expected_contract: None,
            expected_signed_xdr_sha256: None,
            attempts: 1,
        };
        assert!(
            apply_preparation_finality_tx(pg.pool(), org_id, &fund_job, &fund_obs)
                .await
                .expect("apply approve funding")
        );

        let quar_obs = VerifiedSorobanObservation {
            observation_uuid: derive_obs_uuid(prep_quar_id, &format!("0x{}", "72".repeat(32))),
            ledger: Some(102),
            envelope_sha256: None,
        };
        let quar_job = LeasedPreparationJob {
            job_id: job_quar_id.to_owned(),
            prep_id: prep_quar_id.to_owned(),
            subject_id: tr_id.to_owned(),
            treasury_id: tr_id.to_owned(),
            phase: "APPROVE".to_owned(),
            signer: "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            network: "stellar:testnet".to_owned(),
            tx_hash: format!("0x{}", "72".repeat(32)),
            action_kind: "LEGACY_QUARANTINED".to_owned(),
            action_payload: None,
            projection_state: "QUARANTINED".to_owned(),
            expected_contract: None,
            expected_signed_xdr_sha256: None,
            attempts: 1,
        };
        assert!(
            !apply_preparation_finality_tx(pg.pool(), org_id, &quar_job, &quar_obs)
                .await
                .expect("skip quarantined")
        );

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

    fn base64_encode_test(data: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
        for chunk in data.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[((triple >> 6) & 0x3f) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(triple & 0x3f) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    fn encode_contract_test(id: [u8; 32]) -> String {
        orbitra_rail_cctp::message::encode_stellar_strkey(StellarAddressKind::Contract, &id)
    }

    fn encode_account_test(id: [u8; 32]) -> String {
        orbitra_rail_cctp::message::encode_stellar_strkey(StellarAddressKind::Account, &id)
    }

    fn build_test_invoke_envelope(
        signer_key: [u8; 32],
        contract_bytes: [u8; 32],
    ) -> TransactionEnvelope {
        use stellar_xdr::curr::{
            InvokeContractArgs, InvokeHostFunctionOp, Memo, ScSymbol, SequenceNumber,
            TransactionV1Envelope, Uint256, VecM,
        };
        let mut addr_raw = Vec::with_capacity(36);
        addr_raw.extend_from_slice(&1u32.to_be_bytes());
        addr_raw.extend_from_slice(&contract_bytes);
        let contract_address = ScAddress::from_xdr(&addr_raw, Limits::none()).unwrap();
        let invoke_op = InvokeHostFunctionOp {
            host_function: HostFunction::InvokeContract(InvokeContractArgs {
                contract_address,
                function_name: ScSymbol("dispatch".try_into().unwrap()),
                args: VecM::default(),
            }),
            auth: VecM::default(),
        };
        let op = Operation {
            source_account: None,
            body: OperationBody::InvokeHostFunction(invoke_op),
        };
        let tx = XdrTransaction {
            source_account: MuxedAccount::Ed25519(Uint256(signer_key)),
            fee: 1000,
            seq_num: SequenceNumber(42),
            cond: Preconditions::None,
            memo: Memo::None,
            operations: vec![op].try_into().unwrap(),
            ext: TransactionExt::V0,
        };
        TransactionEnvelope::Tx(TransactionV1Envelope {
            tx,
            signatures: VecM::default(),
        })
    }

    fn build_test_meta_with_event(contract_bytes: [u8; 32]) -> TransactionMeta {
        use stellar_xdr::curr::{
            ContractEvent, ContractEventBody, ContractEventType, ContractEventV0, ExtensionPoint,
            ScVal, SorobanTransactionMeta, SorobanTransactionMetaExt, TransactionMetaV3, VecM,
        };
        let mut cid_raw = Vec::with_capacity(36);
        cid_raw.extend_from_slice(&1u32.to_be_bytes());
        cid_raw.extend_from_slice(&contract_bytes);
        let contract_id = Option::from_xdr(&cid_raw, Limits::none()).unwrap();
        let ev = ContractEvent {
            ext: ExtensionPoint::V0,
            contract_id,
            type_: ContractEventType::Contract,
            body: ContractEventBody::V0(ContractEventV0 {
                topics: VecM::default(),
                data: ScVal::Void,
            }),
        };
        TransactionMeta::V3(TransactionMetaV3 {
            ext: ExtensionPoint::V0,
            tx_changes_before: VecM::default().into(),
            operations: VecM::default(),
            tx_changes_after: VecM::default().into(),
            soroban_meta: Some(SorobanTransactionMeta {
                ext: SorobanTransactionMetaExt::V0,
                events: vec![ev].try_into().unwrap(),
                return_value: ScVal::Void,
                diagnostic_events: VecM::default(),
            }),
        })
    }

    fn sample_f2_job(
        signer: String,
        contract: Option<String>,
        tx_hash: String,
    ) -> LeasedPreparationJob {
        LeasedPreparationJob {
            job_id: "00000000-0000-4000-8000-000000000f01".to_owned(),
            prep_id: "00000000-0000-4000-8000-000000000f02".to_owned(),
            subject_id: "00000000-0000-4000-8000-000000000f03".to_owned(),
            treasury_id: "00000000-0000-4000-8000-000000000f04".to_owned(),
            phase: "DISPATCH".to_owned(),
            signer,
            network: "stellar:testnet".to_owned(),
            tx_hash,
            action_kind: "INTENT_PHASE".to_owned(),
            action_payload: Some(
                json!({ "kind": "INTENT_PHASE", "intent_id": "00000000-0000-4000-8000-000000000f03", "phase": "DISPATCH", "digest": ZERO_HASH64 }),
            ),
            projection_state: "UNAPPLIED".to_owned(),
            expected_contract: contract,
            expected_signed_xdr_sha256: None,
            attempts: 1,
        }
    }

    #[test]
    fn f2_prep_action_kind_exhaustive_and_quarantines_unknown() {
        let all = [
            "CREATE_TREASURY",
            "ACTIVATE_POLICY",
            "REVOKE_POLICY",
            "CREATE_DELEGATION",
            "REVOKE_DELEGATION",
            "PAUSE_TREASURY",
            "RESUME_TREASURY",
            "APPROVE_FUNDING",
            "APPROVE_INTENT",
            "INTENT_PHASE",
            "INTENT_RETRY",
            "INTENT_RECLAIM",
            "LEGACY_QUARANTINED",
        ];
        for k in all {
            let parsed = PrepActionKind::try_from(k).expect("known kind");
            assert_eq!(parsed.as_str(), k);
        }
        assert!(PrepActionKind::try_from("UNKNOWN_KIND").is_err());
        assert!(parse_action_payload::<ActivatePolicyPayload>(
            None,
            PrepActionKind::ActivatePolicy
        )
        .is_err());
        assert!(parse_action_payload::<ActivatePolicyPayload>(
            Some(&json!({"kind": "PAUSE_TREASURY", "treasury_id": "x"})),
            PrepActionKind::ActivatePolicy
        )
        .is_err());
        assert!(IntentPhaseKind::try_from("TELEPORT").is_err());
    }

    #[test]
    fn f2_soroban_xdr_verification_enforces_hash_signer_contract_and_sha256() {
        use stellar_xdr::curr::{TransactionResultExt, VecM};
        let signer_key = [0x33u8; 32];
        let attacker_key = [0x66u8; 32];
        let contract_key = [0x44u8; 32];
        let wrong_contract = [0xAAu8; 32];

        let env = build_test_invoke_envelope(signer_key, contract_key);
        let env_xdr = env.to_xdr(Limits::none()).unwrap();
        let meta_xdr = build_test_meta_with_event(contract_key)
            .to_xdr(Limits::none())
            .unwrap();
        let res_xdr = TransactionResult {
            fee_charged: 1000,
            result: TransactionResultResult::TxSuccess(VecM::default()),
            ext: TransactionResultExt::V0,
        }
        .to_xdr(Limits::none())
        .unwrap();
        let tx_hash = compute_stellar_tx_hash(&env, "Test SDF Network ; September 2015").unwrap();

        let mut job = sample_f2_job(
            encode_account_test(signer_key),
            Some(encode_contract_test(contract_key)),
            format!("0x{tx_hash}"),
        );
        let env_b64 = base64_encode_test(&env_xdr);
        job.expected_signed_xdr_sha256 = Some(format!(
            "0x{}",
            hex_encode_lower(&sha256_bytes(env_b64.as_bytes()))
        ));

        let ok_res = json!({
            "status": "SUCCESS",
            "txHash": tx_hash,
            "ledger": 123456,
            "envelopeXdr": env_b64,
            "resultXdr": base64_encode_test(&res_xdr),
            "resultMetaXdr": base64_encode_test(&meta_xdr)
        });
        assert!(matches!(
            verify_soroban_get_transaction_result(&ok_res, &job, SorobanVerifyPolicy::StrictXdr),
            SorobanTxObservation::VerifiedSuccess(_)
        ));

        // Bare status=SUCCESS without envelopeXdr rejected under StrictXdr
        assert_eq!(
            verify_soroban_get_transaction_result(
                &json!({"status": "SUCCESS", "ledger": 55}),
                &job,
                SorobanVerifyPolicy::StrictXdr
            ),
            SorobanTxObservation::Mismatch {
                reason: "missing_envelope_xdr".to_owned()
            }
        );

        // Forged sourceAccount rejected
        let forged_env = build_test_invoke_envelope(attacker_key, contract_key)
            .to_xdr(Limits::none())
            .unwrap();
        let forged_hash = compute_stellar_tx_hash(
            &build_test_invoke_envelope(attacker_key, contract_key),
            "Test SDF Network ; September 2015",
        )
        .unwrap();
        let mut forged_job = sample_f2_job(
            encode_account_test(signer_key),
            Some(encode_contract_test(contract_key)),
            format!("0x{forged_hash}"),
        );
        forged_job.expected_signed_xdr_sha256 = None;
        assert_eq!(
            verify_soroban_get_transaction_result(
                &json!({"status": "SUCCESS", "envelopeXdr": base64_encode_test(&forged_env)}),
                &forged_job,
                SorobanVerifyPolicy::StrictXdr
            ),
            SorobanTxObservation::Mismatch {
                reason: "envelope_source_account_mismatch".to_owned()
            }
        );

        // Unrelated contract rejected
        let bad_c_env = build_test_invoke_envelope(signer_key, wrong_contract);
        let bad_c_xdr = bad_c_env.to_xdr(Limits::none()).unwrap();
        let bad_c_hash =
            compute_stellar_tx_hash(&bad_c_env, "Test SDF Network ; September 2015").unwrap();
        let bad_c_job = sample_f2_job(
            encode_account_test(signer_key),
            Some(encode_contract_test(contract_key)),
            format!("0x{bad_c_hash}"),
        );
        assert_eq!(
            verify_soroban_get_transaction_result(
                &json!({"status": "SUCCESS", "envelopeXdr": base64_encode_test(&bad_c_xdr)}),
                &bad_c_job,
                SorobanVerifyPolicy::StrictXdr
            ),
            SorobanTxObservation::Mismatch {
                reason: "expected_contract_not_invoked_or_emitted".to_owned()
            }
        );

        // Wrong lease sha256 rejected
        let mut bad_sha_job = job.clone();
        bad_sha_job.expected_signed_xdr_sha256 = Some(format!("0x{}", "cc".repeat(32)));
        assert_eq!(
            verify_soroban_get_transaction_result(
                &ok_res,
                &bad_sha_job,
                SorobanVerifyPolicy::StrictXdr
            ),
            SorobanTxObservation::Mismatch {
                reason: "signed_xdr_sha256_mismatch".to_owned()
            }
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_f2_exhaustive_projection_and_quarantine() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgIndexerStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("apply migrations");

        let org_id = "00000000-0000-4000-8000-00000000f201";
        let tr_id = "00000000-0000-4000-8000-00000000f202";
        let user_id = "00000000-0000-4000-8000-00000000f203";
        let acc_id = "00000000-0000-4000-8000-00000000f204";
        let pol_id = "00000000-0000-4000-8000-00000000f205";
        let q_id = "00000000-0000-4000-8000-00000000f206";
        let int_id = "00000000-0000-4000-8000-00000000f208";
        let signer_g = encode_account_test([0x51u8; 32]);
        let contract_c = encode_contract_test([0x52u8; 32]);
        let epoch_hex = format!("0x{}", "53".repeat(32));
        let digest_hex = format!("0x{}", "54".repeat(32));

        let mut seed_tx = pg.pool().begin().await.unwrap();
        sqlx::query("INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, 'F2 Org', '2026-12-20T00:00:00Z') ON CONFLICT (id) DO NOTHING")
            .bind(org_id).execute(&mut *seed_tx).await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *seed_tx)
            .await
            .unwrap();
        sqlx::query("INSERT INTO orb_user (id, org_id, wallet, role, enabled) VALUES ($1::uuid, $2::uuid, $3, 'ADMIN', true) ON CONFLICT (id) DO NOTHING")
            .bind(user_id).bind(org_id).bind(&signer_g).execute(&mut *seed_tx).await.unwrap();
        sqlx::query("INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) VALUES ($1::uuid, $2::uuid, 'F2 Tr', $3, $4, false, now()) ON CONFLICT (id) DO NOTHING")
            .bind(tr_id).bind(org_id).bind(&contract_c).bind(&epoch_hex).execute(&mut *seed_tx).await.unwrap();
        sqlx::query("INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled) VALUES ($1::uuid, $2::uuid, $3::uuid, 'stellar:testnet', $4, now(), true) ON CONFLICT (id) DO NOTHING")
            .bind(acc_id).bind(org_id).bind(tr_id).bind(&signer_g).execute(&mut *seed_tx).await.unwrap();
        sqlx::query("INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) VALUES ($1::uuid, $2::uuid, $3::uuid, 1, $4::jsonb, $5, 'DRAFT') ON CONFLICT (id) DO NOTHING")
            .bind(pol_id).bind(org_id).bind(tr_id)
            .bind(json!({"start":"2026-01-01T00:00:00Z","end":"2030-01-01T00:00:00Z","threshold":1,"asset":"stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5","daily":"100000000","perIntent":"100000000","exposure":"100000000","routes":[],"beneficiaries":[],"actions":[],"feeCap":"0","nativeCap":"0","minimum":"0","approvers":[]}))
            .bind(&digest_hex).execute(&mut *seed_tx).await.unwrap();
        sqlx::query("INSERT INTO orb_quote (id, org_id, treasury_id, account_id, route, asset, gross, beneficiary, action, destination_asset, fee, fee_cap, native_asset, native_cap, minimum, expires_at, snapshot) VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, 'cctp-stellar-sepolia-usdc-v1', 'stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5', 1000000, '0x1111111111111111111111111111111111111111', 'TRANSFER', 'eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238', 1000, 10000, 'stellar:testnet/native/XLM', 100000, 99000, now() + interval '1 day', $5) ON CONFLICT (id) DO NOTHING")
            .bind(q_id).bind(org_id).bind(tr_id).bind(acc_id).bind(&epoch_hex).execute(&mut *seed_tx).await.unwrap();
        sqlx::query("INSERT INTO orb_intent (id, org_id, treasury_id, quote_id, policy_id, proposer_id, nonce, digest, deadline, status, revision) VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid, $6::uuid, $7, $8, now() + interval '1 day', 'AWAITING_APPROVAL', 0) ON CONFLICT (id) DO NOTHING")
            .bind(int_id).bind(org_id).bind(tr_id).bind(q_id).bind(pol_id).bind(user_id).bind(&epoch_hex).bind(&digest_hex).execute(&mut *seed_tx).await.unwrap();

        let p_act = "00000000-0000-4000-8000-00000000f211";
        let j_act = "00000000-0000-4000-8000-00000000f212";
        let tx_act = format!("0x{}", "a1".repeat(32));
        sqlx::query("INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, action_payload, projection_state) VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, 'ACTIVATE', $5, 'stellar:testnet', $6, $7, 'XDR'::bytea, now() + interval '1 hour', $8, true, 'SUBMITTED', 'ACTIVATE_POLICY', $9::jsonb, 'UNAPPLIED') ON CONFLICT (id) DO NOTHING")
            .bind(p_act).bind(org_id).bind(pol_id).bind(tr_id).bind(&signer_g).bind(&tx_act).bind(&[0xa1u8; 32][..]).bind(&tx_act)
            .bind(json!({"kind":"ACTIVATE_POLICY","treasury_id":tr_id,"policy_id":pol_id,"digest":digest_hex})).execute(&mut *seed_tx).await.unwrap();
        sqlx::query("INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) VALUES ($1::uuid, $2::uuid, 'orbitra.preparation.observe.v1', $3, $4::uuid, now(), now(), 0, 'PENDING') ON CONFLICT (org_id, dedup) DO NOTHING")
            .bind(j_act).bind(org_id).bind(&tx_act).bind(p_act).execute(&mut *seed_tx).await.unwrap();

        let p_ap = "00000000-0000-4000-8000-00000000f213";
        let j_ap = "00000000-0000-4000-8000-00000000f214";
        let tx_ap = format!("0x{}", "a2".repeat(32));
        sqlx::query("INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, action_payload, projection_state) VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, 'APPROVE', $5, 'stellar:testnet', $6, $7, 'XDR'::bytea, now() + interval '1 hour', $8, true, 'SUBMITTED', 'APPROVE_INTENT', $9::jsonb, 'UNAPPLIED') ON CONFLICT (id) DO NOTHING")
            .bind(p_ap).bind(org_id).bind(int_id).bind(tr_id).bind(&signer_g).bind(&tx_ap).bind(&[0xa2u8; 32][..]).bind(&tx_ap)
            .bind(json!({"kind":"APPROVE_INTENT","intent_id":int_id,"approver_user_id":user_id,"approver_wallet":signer_g,"digest":digest_hex,"approve":true,"expiry":"2030-01-01T00:00:00Z"})).execute(&mut *seed_tx).await.unwrap();
        sqlx::query("INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) VALUES ($1::uuid, $2::uuid, 'orbitra.preparation.observe.v1', $3, $4::uuid, now(), now(), 0, 'PENDING') ON CONFLICT (org_id, dedup) DO NOTHING")
            .bind(j_ap).bind(org_id).bind(&tx_ap).bind(p_ap).execute(&mut *seed_tx).await.unwrap();

        let p_disp = "00000000-0000-4000-8000-00000000f215";
        let j_disp = "00000000-0000-4000-8000-00000000f216";
        let tx_disp = format!("0x{}", "a3".repeat(32));
        sqlx::query("INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, action_payload, projection_state) VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, 'DISPATCH', $5, 'stellar:testnet', $6, $7, 'XDR'::bytea, now() + interval '1 hour', $8, true, 'SUBMITTED', 'INTENT_PHASE', $9::jsonb, 'UNAPPLIED') ON CONFLICT (id) DO NOTHING")
            .bind(p_disp).bind(org_id).bind(int_id).bind(tr_id).bind(&signer_g).bind(&tx_disp).bind(&[0xa3u8; 32][..]).bind(&tx_disp)
            .bind(json!({"kind":"INTENT_PHASE","intent_id":int_id,"phase":"DISPATCH","digest":digest_hex})).execute(&mut *seed_tx).await.unwrap();
        sqlx::query("INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) VALUES ($1::uuid, $2::uuid, 'orbitra.preparation.observe.v1', $3, $4::uuid, now(), now(), 0, 'PENDING') ON CONFLICT (org_id, dedup) DO NOTHING")
            .bind(j_disp).bind(org_id).bind(&tx_disp).bind(p_disp).execute(&mut *seed_tx).await.unwrap();

        let p_bad = "00000000-0000-4000-8000-00000000f217";
        let j_bad = "00000000-0000-4000-8000-00000000f218";
        let tx_bad = format!("0x{}", "a4".repeat(32));
        sqlx::query("INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, action_payload, projection_state) VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, 'DISPATCH', $5, 'stellar:testnet', $6, $7, 'XDR'::bytea, now() + interval '1 hour', $8, false, 'SUBMITTED', 'ACTIVATE_POLICY', '{\"kind\":\"MALFORMED\"}'::jsonb, 'UNAPPLIED') ON CONFLICT (id) DO NOTHING")
            .bind(p_bad).bind(org_id).bind(pol_id).bind(tr_id).bind(&signer_g).bind(&tx_bad).bind(&[0xa4u8; 32][..]).bind(&tx_bad)
            .execute(&mut *seed_tx).await.unwrap();
        sqlx::query("INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) VALUES ($1::uuid, $2::uuid, 'orbitra.preparation.observe.v1', $3, $4::uuid, now(), now(), 0, 'PENDING') ON CONFLICT (org_id, dedup) DO NOTHING")
            .bind(j_bad).bind(org_id).bind(&tx_bad).bind(p_bad).execute(&mut *seed_tx).await.unwrap();
        seed_tx.commit().await.unwrap();

        for (jid, pid, txh, kind, pay, expect_ok) in [
            (
                j_act,
                p_act,
                &tx_act,
                "ACTIVATE_POLICY",
                Some(
                    json!({"kind":"ACTIVATE_POLICY","treasury_id":tr_id,"policy_id":pol_id,"digest":digest_hex}),
                ),
                true,
            ),
            (
                j_ap,
                p_ap,
                &tx_ap,
                "APPROVE_INTENT",
                Some(
                    json!({"kind":"APPROVE_INTENT","intent_id":int_id,"approver_user_id":user_id,"approver_wallet":signer_g,"digest":digest_hex,"approve":true,"expiry":"2030-01-01T00:00:00Z"}),
                ),
                true,
            ),
            (
                j_disp,
                p_disp,
                &tx_disp,
                "INTENT_PHASE",
                Some(
                    json!({"kind":"INTENT_PHASE","intent_id":int_id,"phase":"DISPATCH","digest":digest_hex}),
                ),
                true,
            ),
            (
                j_bad,
                p_bad,
                &tx_bad,
                "ACTIVATE_POLICY",
                Some(json!({"kind":"MALFORMED"})),
                false,
            ),
        ] {
            let job = LeasedPreparationJob {
                job_id: jid.to_owned(),
                prep_id: pid.to_owned(),
                subject_id: int_id.to_owned(),
                treasury_id: tr_id.to_owned(),
                phase: "DISPATCH".to_owned(),
                signer: signer_g.clone(),
                network: "stellar:testnet".to_owned(),
                tx_hash: txh.clone(),
                action_kind: kind.to_owned(),
                action_payload: pay,
                projection_state: "UNAPPLIED".to_owned(),
                expected_contract: Some(contract_c.clone()),
                expected_signed_xdr_sha256: None,
                attempts: 1,
            };
            let obs = VerifiedSorobanObservation {
                observation_uuid: derive_obs_uuid(pid, txh),
                ledger: Some(500),
                envelope_sha256: None,
            };
            let got = apply_preparation_finality_tx(pg.pool(), org_id, &job, &obs)
                .await
                .unwrap();
            assert_eq!(got, expect_ok, "kind={kind} pid={pid}");
        }

        let mut verify_tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *verify_tx)
            .await
            .unwrap();
        let pol_st: String = sqlx::query_scalar(
            "SELECT state FROM orb_policy_version WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(pol_id)
        .fetch_one(&mut *verify_tx)
        .await
        .unwrap();
        let int_st: String = sqlx::query_scalar(
            "SELECT status FROM orb_intent WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(int_id)
        .fetch_one(&mut *verify_tx)
        .await
        .unwrap();
        let bad_proj: String = sqlx::query_scalar("SELECT projection_state FROM orb_preparation WHERE org_id = $1::uuid AND id = $2::uuid").bind(org_id).bind(p_bad).fetch_one(&mut *verify_tx).await.unwrap();
        assert_eq!(pol_st, "ACTIVE");
        assert_eq!(int_st, "PENDING");
        assert_eq!(bad_proj, "QUARANTINED");
        verify_tx.commit().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_f3_keyset_org_discovery_paginates_past_page_boundary_and_reports_truncation() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgIndexerStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("apply migrations");

        // Seed 5 orgs with colliding identical timestamps + differing timestamps across page boundaries.
        let org_ids_seeded = [
            "00000000-0000-4000-8000-00000000f301",
            "00000000-0000-4000-8000-00000000f302",
            "00000000-0000-4000-8000-00000000f303",
            "00000000-0000-4000-8000-00000000f304",
            "00000000-0000-4000-8000-00000000f305",
        ];
        for (idx, oid) in org_ids_seeded.iter().enumerate() {
            let ts = if idx < 3 {
                "2099-01-01T00:00:00Z"
            } else {
                "2099-01-02T00:00:00Z"
            };
            sqlx::query(
                "INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, $2, $3::timestamptz) ON CONFLICT (id) DO NOTHING",
            )
            .bind(oid)
            .bind(format!("F3 Keyset Org {idx}"))
            .bind(ts)
            .execute(pg.pool())
            .await
            .unwrap();
        }

        // Paginate with page_size=2 across all orgs -> finds all 5 even with identical timestamps.
        let (all_ids, ok_status) = discover_active_org_ids_paged(pg.pool(), &[], 2, 1024).await;
        assert!(ok_status.ok);
        assert!(!ok_status.truncated);
        for oid in org_ids_seeded {
            assert!(all_ids.iter().any(|x| x == oid), "missing org {oid}");
        }

        // Enforce cap=3 -> sets truncated=true when >= 4 orgs exist.
        let (capped_ids, cap_status) = discover_active_org_ids_paged(pg.pool(), &[], 2, 3).await;
        assert!(cap_status.ok);
        assert!(cap_status.truncated);
        assert_eq!(cap_status.discovered_count, 3);
        assert_eq!(capped_ids.len(), 3);
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_cctpsnap_pre_burn_evidence_missing_matching_contested() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgIndexerStore::connect(&db_url).await.unwrap();
        pg.ensure_schema().await.unwrap();
        let org = "00000000-0000-4000-8000-00000000c501";
        let tr = "00000000-0000-4000-8000-00000000c502";
        let burner = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        sqlx::query("INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, 'Snap Org', now()) ON CONFLICT (id) DO NOTHING")
            .bind(org).execute(pg.pool()).await.unwrap();
        let mut db = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org)
            .execute(&mut *db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) VALUES ($1::uuid, $2::uuid, 'SnapT', $3, $4, false, now()) ON CONFLICT (id) DO NOTHING")
            .bind(tr).bind(org).bind(burner).bind(format!("0x{}", "c5".repeat(32))).execute(&mut *db).await.unwrap();
        // p1 submitted (tx_hash set), p2 open and unsubmitted, p3 abandoned.
        for (id, hash, closed) in [
            (
                "00000000-0000-4000-8000-00000000c511",
                Some(format!("0x{}", "c1".repeat(32))),
                true,
            ),
            ("00000000-0000-4000-8000-00000000c512", None, false),
            ("00000000-0000-4000-8000-00000000c513", None, true),
        ] {
            sqlx::query("INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, projection_state) VALUES ($1::uuid, $2::uuid, $3::uuid, $3::uuid, 'APPROVE', 'GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5', 'stellar:testnet', $4, $5, 'XDR'::bytea, now() + interval '1 hour', $6, $7, 'SUBMITTED', 'LEGACY_QUARANTINED', 'UNAPPLIED') ON CONFLICT (id) DO NOTHING")
                .bind(id).bind(org).bind(tr).bind(format!("n-{id}")).bind(&[0xc5u8; 32][..]).bind(hash).bind(closed)
                .execute(&mut *db).await.unwrap();
        }
        db.commit().await.unwrap();
        let tx = |hash: String| ChainTransaction {
            id: "00000000-0000-4000-8000-00000000c5ff".to_owned(),
            org_id: org.to_owned(),
            network: NetworkId::StellarTestnet,
            tx_hash: hash,
            height: "1".to_owned(),
            block_hash: format!("0x{}", "11".repeat(32)),
            result: Outcome::Confirmed,
            fee_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
            fee: "1".to_owned(),
            observed_at: "2026-12-18T00:00:00Z".to_owned(),
        };
        let src = tx(format!("0x{}", "c1".repeat(32)));
        // missing snapshot => None (rail stays Pending)
        assert_eq!(load_pre_burn_evidence(pg.pool(), &src).await.unwrap(), None);
        let snap = |prep: &str, bal: &str| {
            let (pool, org, burner, prep, bal) = (
                pg.pool().clone(),
                org.to_owned(),
                burner.to_owned(),
                prep.to_owned(),
                bal.to_owned(),
            );
            async move {
                let mut db = pool.begin().await.unwrap();
                sqlx::query("SELECT set_config('orbitra.org', $1, true)")
                    .bind(&org)
                    .execute(&mut *db)
                    .await
                    .unwrap();
                sqlx::query("INSERT INTO orb_burn_snapshot (preparation_id, org_id, burner, asset, balance, ledger_seq) VALUES ($1::uuid, $2::uuid, $3, 'a', $4::numeric, 7) ON CONFLICT DO NOTHING")
                    .bind(prep).bind(&org).bind(burner).bind(bal).execute(&mut *db).await.unwrap();
                db.commit().await.unwrap();
            }
        };
        // matching: only an abandoned prep exists besides ours
        snap("00000000-0000-4000-8000-00000000c511", "5000000").await;
        snap("00000000-0000-4000-8000-00000000c513", "5000000").await;
        // hash without 0x prefix also matches
        assert_eq!(
            load_pre_burn_evidence(pg.pool(), &tx("c1".repeat(32)))
                .await
                .unwrap(),
            Some(PreBurn::Snapshot {
                burner: burner.to_owned(),
                balance: 5_000_000
            })
        );
        // intervening open preparation on the same burner => Contested
        snap("00000000-0000-4000-8000-00000000c512", "5000000").await;
        assert_eq!(
            load_pre_burn_evidence(pg.pool(), &src).await.unwrap(),
            Some(PreBurn::Contested)
        );
        // it was submitted but failed on chain: nothing left the treasury
        let mut db = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org)
            .execute(&mut *db)
            .await
            .unwrap();
        sqlx::query("UPDATE orb_preparation SET closed = true, tx_hash = $1, projection_state = 'FAILED' WHERE id = '00000000-0000-4000-8000-00000000c512'")
            .bind(format!("0x{}", "c2".repeat(32)))
            .execute(&mut *db)
            .await
            .unwrap();
        db.commit().await.unwrap();
        assert!(matches!(
            load_pre_burn_evidence(pg.pool(), &src).await.unwrap(),
            Some(PreBurn::Snapshot { .. })
        ));
    }

    // ---- OBSfix: one dispatched intent observed end to end through the daemon cycle ----

    const OBS_GROSS: i128 = 25_000_000; // 2.5 USDC in 7-decimal Stellar units
    const OBS_VAULT: [u8; 20] = [0xcd; 20];
    const OBS_REFERENCE: [u8; 20] = [0xab; 20];
    const OBS_BENEFICIARY: [u8; 20] = [0x66; 20];
    const OBS_LEDGER: u64 = 1_234_567;
    const OBS_USDC: &str =
        "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
    const OBS_SEPOLIA_USDC: &str =
        "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";

    /// Rows of one organization, all ids derived from `tag` so tests can share a database.
    struct ObsCase {
        tag: u8,
        org: String,
        contract: [u8; 32],
        digest: String,
        tx_hash: String,
        dst_hash: String,
    }

    impl ObsCase {
        fn new(tag: u8) -> Self {
            Self {
                tag,
                org: format!("00000000-0000-4000-8000-0000000b{tag:02x}00"),
                contract: [tag; 32],
                digest: format!("0x{:02x}{}", tag, "d1".repeat(31)),
                tx_hash: format!("0x{:02x}{}", tag, "5a".repeat(31)),
                dst_hash: format!("0x{:02x}{}", tag, "9b".repeat(31)),
            }
        }

        fn id(&self, n: u8) -> String {
            format!("00000000-0000-4000-8000-0000000b{:02x}{n:02x}", self.tag)
        }

        fn treasury(&self) -> String {
            self.id(1)
        }

        fn intent(&self) -> String {
            self.id(6)
        }

        fn job(&self) -> String {
            self.id(8)
        }

        fn cfg(&self, base: &str) -> DaemonConfig {
            DaemonConfig {
                database_url: String::new(),
                discovery_database_url: None,
                org_ids: vec![self.org.clone()],
                worker_id: "obs".to_owned(),
                poll_secs: 1,
                once: true,
                soroban_rpc_url: base.to_owned(),
                sepolia_rpc_url: base.to_owned(),
                iris_base_url: base.to_owned(),
                lz_scan_base_url: base.to_owned(),
                axelarscan_base_url: base.to_owned(),
                vault_evm: OBS_VAULT,
                reference_deposit_evm: OBS_REFERENCE,
                lz_oft_contract: String::new(),
                lz_stellar_endpoint: DEFAULT_LZ_ENDPOINT_STELLAR.to_owned(),
                axelar_its_gateway: DEFAULT_AXELAR_ITS_STELLAR.to_owned(),
                axelar_token_id: [0x11; 32],
                lz_sepolia_oft: String::new(),
                axelar_epoch: [0u8; 32],
                axelar_registration: None,
                request_timeout: Duration::from_secs(3),
            }
        }
    }

    async fn obs_pool() -> PgPool {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgIndexerStore::connect(&db_url).await.unwrap();
        pg.ensure_schema().await.unwrap();
        pg.pool().clone()
    }

    async fn obs_tx<'a>(pool: &PgPool, c: &ObsCase) -> Transaction<'a, Postgres> {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(&c.org)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx
    }

    /// Run one statement as the tenant; `$1` is the organization.
    async fn obs_exec(pool: &PgPool, c: &ObsCase, sql: &'static str) {
        let mut tx = obs_tx(pool, c).await;
        sqlx::query(sql)
            .bind(&c.org)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    /// One text value read as the tenant; `$1` is the organization. NULL or no row is "".
    async fn obs_text(pool: &PgPool, c: &ObsCase, sql: &'static str) -> String {
        let mut tx = obs_tx(pool, c).await;
        let v: Option<Option<String>> = sqlx::query_scalar(sql)
            .bind(&c.org)
            .fetch_optional(&mut *tx)
            .await
            .unwrap();
        v.flatten().unwrap_or_default()
    }

    const OBS_STATUS: &str = "SELECT status FROM orb_intent WHERE org_id = $1::uuid";
    const OBS_JOB: &str = "SELECT outcome FROM orb_outbox_job WHERE org_id = $1::uuid";

    /// State the API leaves after submit plus the applied DISPATCH preparation: chain row under the
    /// API's own id with height 0, one intent-keyed job, a 7-decimal pre-burn snapshot of 5 USDC.
    async fn obs_seed(pool: &PgPool, c: &ObsCase, route: &str, action: &str, dest_asset: &str) {
        sqlx::query(
            "INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, 'Obs', now())",
        )
        .bind(&c.org)
        .execute(pool)
        .await
        .unwrap();
        let mut tx = obs_tx(pool, c).await;
        let mut signer = [0x51; 32];
        signer[0] = c.tag;
        let signer = encode_account_test(signer);
        let contract = encode_contract_test(c.contract);
        let h = |b: u8| format!("0x{:02x}{}", c.tag, format!("{b:02x}").repeat(31));
        let beneficiary = hex_encode_prefixed(&OBS_BENEFICIARY);
        for sql in [
            format!("INSERT INTO orb_user (id, org_id, wallet, role, enabled) VALUES ('{}', '{}', '{signer}', 'ADMIN', true)", c.id(2), c.org),
            format!("INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) VALUES ('{}', '{}', 'T', '{contract}', '{}', false, now())", c.treasury(), c.org, h(1)),
            format!("INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled) VALUES ('{}', '{}', '{}', 'stellar:testnet', '{signer}', now(), true)", c.id(3), c.org, c.treasury()),
            format!("INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) VALUES ('{}', '{}', '{}', 1, '{{\"start\":\"2026-01-01T00:00:00Z\",\"end\":\"2030-01-01T00:00:00Z\",\"threshold\":1,\"asset\":\"x\",\"daily\":\"1\",\"perIntent\":\"1\",\"exposure\":\"1\",\"routes\":[],\"beneficiaries\":[],\"actions\":[],\"feeCap\":\"0\",\"nativeCap\":\"0\",\"minimum\":\"0\",\"approvers\":[]}}'::jsonb, '{}', 'DRAFT')", c.id(4), c.org, c.treasury(), h(2)),
            format!("INSERT INTO orb_quote (id, org_id, treasury_id, account_id, route, asset, gross, beneficiary, action, destination_asset, fee, fee_cap, native_asset, native_cap, minimum, expires_at, snapshot) VALUES ('{}', '{}', '{}', '{}', '{route}', '{OBS_USDC}', {OBS_GROSS}, '{beneficiary}', '{action}', '{dest_asset}', 25000, 50000, 'stellar:testnet/native/XLM', 100000, 2490000, now() + interval '1 day', '{}')", c.id(5), c.org, c.treasury(), c.id(3), h(3)),
            format!("INSERT INTO orb_intent (id, org_id, treasury_id, quote_id, policy_id, proposer_id, nonce, digest, deadline, status, revision) VALUES ('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', now() + interval '1 day', 'PENDING', 0)", c.intent(), c.org, c.treasury(), c.id(5), c.id(4), c.id(2), h(4), c.digest),
            format!("INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, action_payload, projection_state) VALUES ('{}', '{}', '{}', '{}', 'DISPATCH', '{signer}', 'stellar:testnet', '{}', decode(substr('{}', 3), 'hex'), 'XDR'::bytea, now() + interval '1 hour', '{}', true, 'SUBMITTED', 'INTENT_PHASE', '{{}}'::jsonb, 'APPLIED')", c.id(7), c.org, c.intent(), c.treasury(), h(5), c.digest, c.tx_hash),
            format!("INSERT INTO orb_burn_snapshot (preparation_id, org_id, burner, asset, balance, ledger_seq) VALUES ('{}', '{}', '{contract}', '{OBS_USDC}', 50000000, 7)", c.id(7), c.org),
            format!("INSERT INTO orb_chain_transaction (id, org_id, network, tx_hash, height, block_hash, result, fee_asset, fee, observed_at) VALUES ('{}', '{}', 'stellar:testnet', '{}', 0, '{ZERO_HASH64}', 'PENDING', 'stellar:testnet/native/XLM', 0, now())", c.id(9), c.org, c.tx_hash),
            format!("INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) VALUES ('{}', '{}', 'observe.source', '{}', '{}', now(), now(), 0, 'PENDING')", c.job(), c.org, h(6), c.intent()),
        ] {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
                .execute(&mut *tx)
                .await
                .unwrap_or_else(|e| panic!("{sql}: {e}"));
        }
        tx.commit().await.unwrap();
    }

    /// Loopback server answering each request by its content.
    async fn obs_serve(h: impl Fn(&str) -> Value + Send + 'static) -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    let n = s.read(&mut chunk).await.unwrap_or(0);
                    buf.extend_from_slice(&chunk[..n]);
                    let txt = String::from_utf8_lossy(&buf).to_ascii_lowercase();
                    let done = txt.find("\r\n\r\n").is_some_and(|i| {
                        let len = txt[..i]
                            .split("content-length:")
                            .nth(1)
                            .and_then(|r| r.lines().next()?.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        buf.len() >= i + 4 + len
                    });
                    if done || n == 0 {
                        break;
                    }
                }
                let body = h(&String::from_utf8_lossy(&buf)).to_string();
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(reply.as_bytes()).await;
                let _ = s.shutdown().await;
            }
        });
        format!("http://{addr}")
    }

    /// Meta of a transaction whose treasury emitted `Dispatched { digest, gross, route }`.
    fn dispatched_meta(contract: [u8; 32], digest: &str, gross: i128) -> TransactionMeta {
        use stellar_xdr::curr::{
            ContractEventBody, Int128Parts, ScMap, ScMapEntry, ScSymbol, ScVal,
        };
        let sym = |s: &str| ScVal::Symbol(ScSymbol(s.try_into().unwrap()));
        let entry = |k: &str, val: ScVal| ScMapEntry { key: sym(k), val };
        let mut meta = build_test_meta_with_event(contract);
        let TransactionMeta::V3(v3) = &mut meta else {
            unreachable!()
        };
        let soroban = v3.soroban_meta.as_mut().unwrap();
        let mut ev = soroban.events[0].clone();
        let ContractEventBody::V0(body) = &mut ev.body;
        body.topics = vec![sym("orb1"), sym("Dispatched")].try_into().unwrap();
        let digest = axelar_parse_hex32(digest).unwrap().to_vec();
        body.data = ScVal::Map(Some(ScMap(
            vec![
                entry("digest", ScVal::Bytes(digest.try_into().unwrap())),
                entry(
                    "gross",
                    ScVal::I128(Int128Parts {
                        hi: (gross >> 64) as i64,
                        lo: gross as u64,
                    }),
                ),
                entry("route", ScVal::U32(1)),
            ]
            .try_into()
            .unwrap(),
        )));
        soroban.events = vec![ev].try_into().unwrap();
        meta
    }

    #[tokio::test]
    async fn layerzero_message_must_carry_the_guid_the_rail_dispatched() {
        use stellar_xdr::curr::{ContractEventBody, ScMap, ScMapEntry, ScSymbol, ScVal};
        let rail = [0x55u8; 32];
        let guid = [0x22u8; 32];
        let sym = |s: &str| ScVal::Symbol(ScSymbol(s.try_into().unwrap()));
        let mut meta = build_test_meta_with_event(rail);
        let TransactionMeta::V3(v3) = &mut meta else {
            unreachable!()
        };
        let soroban = v3.soroban_meta.as_mut().unwrap();
        let mut ev = soroban.events[0].clone();
        let ContractEventBody::V0(body) = &mut ev.body;
        body.topics = vec![sym("orb1"), sym("OftDispatched")].try_into().unwrap();
        body.data = ScVal::Map(Some(ScMap(
            vec![ScMapEntry {
                key: sym("guid"),
                val: ScVal::Bytes(guid.to_vec().try_into().unwrap()),
            }]
            .try_into()
            .unwrap(),
        )));
        soroban.events = vec![ev].try_into().unwrap();
        let xdr = meta.to_xdr_base64(Limits::none()).unwrap();
        let url = obs_serve(move |_| {
            json!({"jsonrpc": "2.0", "id": 1, "result": {"status": "SUCCESS", "resultMetaXdr": xdr}})
        })
        .await;
        let mut cfg = DaemonConfig::from_env_and_args(&[
            "--org".to_owned(),
            "00000000-0000-4000-8000-000000000001".to_owned(),
        ])
        .or_else(|_| {
            std::env::set_var("ORBITRA_DATABASE_URL", "postgres://unused");
            DaemonConfig::from_env_and_args(&[
                "--org".to_owned(),
                "00000000-0000-4000-8000-000000000001".to_owned(),
            ])
        })
        .unwrap();
        cfg.soroban_rpc_url = url;
        cfg.lz_oft_contract =
            orbitra_rail_cctp::message::encode_stellar_strkey(StellarAddressKind::Contract, &rail);
        let tx = ChainTransaction {
            id: "00000000-0000-4000-8000-000000000021".to_owned(),
            org_id: cfg.org_ids[0].clone(),
            network: NetworkId::StellarTestnet,
            tx_hash: format!("0x{}", "aa".repeat(32)),
            height: "1".to_owned(),
            block_hash: ZERO_HASH64.to_owned(),
            result: Outcome::Confirmed,
            fee_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
            fee: "1".to_owned(),
            observed_at: "2026-12-18T00:00:00Z".to_owned(),
        };
        let claim = |key: [u8; 32]| {
            [RailFact::Message(
                ProviderMessage {
                    id: "lz-msg".to_owned(),
                    org_id: tx.org_id.clone(),
                    intent_id: tx.id.clone(),
                    route: RouteId::OftStellarSepoliaOrblzV1,
                    source_tx_id: "lz-src".to_owned(),
                    message_key: hex_encode_prefixed(&key),
                    payload_hash: ZERO_HASH64.to_owned(),
                    outcome: Outcome::Pending,
                },
                orbitra_rail_common::Metadata::OftV2 {
                    guid: key,
                    src_eid: 40600,
                    dst_eid: SEPOLIA_EID,
                },
            )]
        };
        cfg.check_dispatched_guid(&tx, &claim(guid))
            .await
            .expect("own message");
        let err = cfg
            .check_dispatched_guid(&tx, &claim([0x23; 32]))
            .await
            .unwrap_err();
        assert!(
            err.contains("not the one this transaction dispatched"),
            "{err}"
        );
    }

    /// Chain and provider state for a genuine CCTP dispatch of `c`, minted by an unknown relayer.
    #[derive(Clone)]
    struct ObsWorld {
        /// Digest in the source transaction's `Dispatched` event.
        dispatched: String,
        /// Gross in that event.
        gross: i128,
        contract: [u8; 32],
        digest: String,
        tx_hash: String,
        dst_hash: String,
        /// getTransaction status of the source transaction.
        source_status: &'static str,
        minted: bool,
        /// Topic of the vault event after the mint, if any.
        vault_event: Option<&'static str>,
        /// Block of that event.
        event_block: u64,
        /// State word `claims(bytes32)` returns.
        claim_state: u8,
    }

    impl ObsWorld {
        fn of(c: &ObsCase) -> Self {
            Self {
                dispatched: c.digest.clone(),
                gross: OBS_GROSS,
                contract: c.contract,
                digest: c.digest.clone(),
                tx_hash: c.tx_hash.clone(),
                dst_hash: c.dst_hash.clone(),
                source_status: "SUCCESS",
                minted: true,
                vault_event: None,
                event_block: 0x7270e0,
                claim_state: 1,
            }
        }

        fn burn_message(&self) -> Vec<u8> {
            use orbitra_rail_cctp::message as m;
            let hook = m::Orb1Hook {
                digest: axelar_parse_hex32(&self.digest).unwrap(),
                beneficiary: OBS_BENEFICIARY,
                reference_deposit: OBS_REFERENCE,
                minimum: 2_490_000,
            };
            let body = m::BurnBody {
                version: 1,
                burn_token: m::stellar_usdc_sac_b32().unwrap(),
                mint_recipient: m::evm_to_bytes32(OBS_VAULT),
                amount: 2_500_000,
                message_sender: self.contract,
                max_fee: 5_000,
                fee_executed: 2_500,
                expiration_block: 0,
                hook_data: hook.encode().unwrap().to_vec(),
            };
            m::encode_v2(&m::CctpV2Message {
                version: 1,
                source_domain: 27,
                destination_domain: 0,
                nonce: [self.contract[0]; 32],
                sender: m::stellar_messenger_b32().unwrap(),
                recipient: m::sepolia_messenger_b32().unwrap(),
                destination_caller: m::evm_to_bytes32(OBS_VAULT),
                min_finality_threshold: 2000,
                finality_threshold_executed: 2000,
                message_body: body.encode().unwrap(),
                body,
            })
            .unwrap()
        }

        async fn serve(self) -> String {
            use orbitra_rail_cctp::message as m;
            use stellar_xdr::curr::{Int128Parts, ScVal};
            let nonce = format!("0x{}", hex_lower(&[self.contract[0]; 32]));
            let topic = |a: &str| format!("0x{}{}", "00".repeat(12), a.trim_start_matches("0x"));
            let vault = topic(&hex_encode_prefixed(&OBS_VAULT));
            let received = json!({
                "address": m::SEPOLIA_TRANSMITTER, "transactionHash": self.dst_hash, "data": "0x",
                "topics": ["0xff48c13eda96b1cceacc6b9edeedc9e9db9d6226afbc30146b720c19d3addb1c", vault, nonce, format!("0x{:064x}", 2000)]
            });
            let mint = json!({
                "address": m::SEPOLIA_MESSENGER,
                "topics": ["0x50c55e915134d457debfa58eb6f4342956f8b0616d51a89a3659360178e1ab63", vault, topic(m::SEPOLIA_USDC_ERC20)],
                "data": format!("0x{:064x}{:064x}", 2_497_500u128, 2_500u128)
            });
            let message = format!("0x{}", hex_lower(&self.burn_message()));
            let meta = base64_encode_test(
                &dispatched_meta(self.contract, &self.dispatched, self.gross)
                    .to_xdr(Limits::none())
                    .unwrap(),
            );
            let ok = |r: Value| json!({"jsonrpc": "2.0", "id": 1, "result": r});
            let word = |v: u128| format!("{v:064x}");
            let claims = format!(
                "0x{}{}{}{}{}{}",
                &topic(&hex_encode_prefixed(&OBS_BENEFICIARY))[2..],
                word(0),
                word(2_497_500),
                word(1),
                word(0),
                word(u128::from(self.claim_state)),
            );
            obs_serve(move |req| {
                if req.contains("/v2/messages/27") {
                    json!({"messages": [{
                        "status": "complete", "attestation": format!("0x{}", "ab".repeat(65)),
                        "message": message, "eventNonce": nonce,
                        "decodedMessage": {"decodedMessageBody": {"amount": "2500000", "maxFee": "5000", "mintRecipient": vault}}
                    }]})
                } else if req.contains("getTransaction\"") {
                    ok(json!({
                        "status": self.source_status, "txHash": self.tx_hash.trim_start_matches("0x"),
                        "ledger": OBS_LEDGER, "resultMetaXdr": meta
                    }))
                } else if req.contains("getLedgers") {
                    let body: Value =
                        serde_json::from_str(&req[req.find('{').unwrap()..]).unwrap();
                    let sequence = body["params"]["startLedger"].clone();
                    ok(json!({"ledgers": [{"sequence": sequence, "hash": "7e".repeat(32)}]}))
                } else if req.contains("getLatestLedger") {
                    ok(json!({"sequence": OBS_LEDGER + 10, "id": "55".repeat(32)}))
                } else if req.contains("simulateTransaction") {
                    let body: Value =
                        serde_json::from_str(&req[req.find('{').unwrap()..]).unwrap();
                    let envelope = stellar_xdr::curr::TransactionEnvelope::from_xdr_base64(
                        body["params"]["transaction"].as_str().unwrap(),
                        Limits::none(),
                    )
                    .unwrap();
                    // The allowance left to the messenger is spent; every balance read holds funds.
                    let allowance = format!("{envelope:?}").contains("allowance");
                    let v = ScVal::I128(Int128Parts {
                        hi: 0,
                        lo: if allowance { 0 } else { 25_000_000 },
                    });
                    let xdr = base64_encode_test(&v.to_xdr(Limits::none()).unwrap());
                    ok(json!({"results": [{"xdr": xdr}]}))
                } else if req.contains("eth_getLogs") && req.contains(VAULT_REJECTED_TOPIC) {
                    // Only the page that holds the event returns it.
                    let body: Value =
                        serde_json::from_str(&req[req.find('{').unwrap()..]).unwrap();
                    let at = |k: &str| hex_quantity(&body["params"][0][k]).unwrap();
                    let (from, to) = (at("fromBlock"), at("toBlock"));
                    assert!(to - from < LOG_PAGE_BLOCKS, "page too wide");
                    let hit = (from..=to).contains(&self.event_block);
                    ok(json!(self.vault_event.filter(|_| hit).map(|topic0| json!({
                        "address": hex_encode_prefixed(&OBS_VAULT), "topics": [topic0, self.digest],
                        "data": format!("0x{}{}", word(1), word(2_497_500)),
                        "blockNumber": format!("0x{:x}", self.event_block), "blockHash": format!("0x{}", "66".repeat(32)),
                        "transactionHash": format!("0x{}", "c7".repeat(32)),
                    })).into_iter().collect::<Vec<_>>()))
                } else if req.contains("eth_call") {
                    ok(json!(if req.contains("0x70a08231") { format!("0x{}", word(7_000_000)) } else { claims.clone() }))
                } else if req.contains("eth_getLogs") {
                    ok(if self.minted { json!([received]) } else { json!([]) })
                } else if req.contains("eth_getTransactionReceipt") {
                    ok(json!({
                        "status": if req.contains(&"ab".repeat(32)) { "0x0" } else { "0x1" }, "blockNumber": "0x7270e0",
                        "blockHash": format!("0x{}", "66".repeat(32)), "logs": [received, mint]
                    }))
                } else if req.contains("eth_getBlockByNumber") {
                    // The finalized head is far enough past the receipt to need several log pages.
                    let number = if req.contains("finalized") { "0x730000" } else { "0x7270e0" };
                    ok(json!({"number": number, "hash": format!("0x{}", "66".repeat(32))}))
                } else {
                    json!({"jsonrpc": "2.0", "id": 1, "result": null})
                }
            })
            .await
        }
    }

    async fn obs_cycle(pool: &PgPool, c: &ObsCase, world: ObsWorld) -> DaemonCycleReport {
        let cfg = c.cfg(&world.serve().await);
        run_sync_cycle_with_discovery(pool, None, &reqwest::Client::new(), &cfg)
            .await
            .unwrap_or_else(|e| panic!("daemon cycle ended: {e}"))
    }

    const CCTP_OUT: &str = "cctp-stellar-sepolia-usdc-v1";

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_genuine_cctp_mint_is_received_with_real_evidence() {
        let pool = obs_pool().await;
        let c = ObsCase::new(0x11);
        obs_seed(&pool, &c, CCTP_OUT, "REFERENCE_DEPOSIT", OBS_SEPOLIA_USDC).await;
        let r = obs_cycle(&pool, &c, ObsWorld::of(&c)).await;
        assert_eq!(r.jobs_settled, 1, "{r:?}");
        // Received, not completed: the deposit itself has not been observed.
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "RECEIVED");
        assert_eq!(obs_text(&pool, &c, OBS_JOB).await, "CONFIRMED");
        // The message points at the row the API stored, whatever id it has.
        assert_eq!(
            obs_text(
                &pool,
                &c,
                "SELECT source_tx_id::text FROM orb_provider_message WHERE org_id = $1::uuid"
            )
            .await,
            c.id(9)
        );
        // The receipt points at the real destination transaction and block.
        assert_eq!(
            obs_text(&pool, &c, "SELECT t.tx_hash || ' ' || t.height || ' ' || t.block_hash || ' ' || r.actual || ' ' || r.fee FROM orb_receipt r JOIN orb_chain_transaction t ON t.id = r.tx_id WHERE r.org_id = $1::uuid").await,
            format!("{} 7500000 0x{} 2497500 2500", c.dst_hash, "66".repeat(32))
        );
        // Both observations carry what a rewind needs.
        assert_eq!(
            obs_text(&pool, &c, "SELECT string_agg(concat_ws(' ', stream, height, evidence_digest, block_hash, subject_id, treasury_id), '|' ORDER BY stream DESC) FROM orb_inbox WHERE org_id = $1::uuid").await,
            format!(
                "soroban-ledger {OBS_LEDGER} {} 0x{} {i} {t}|sepolia-head 7500000 {} 0x{} {i} {t}",
                c.tx_hash, "7e".repeat(32), c.dst_hash, "66".repeat(32),
                i = c.intent(), t = c.treasury()
            )
        );
        assert_eq!(
            obs_text(&pool, &c, "SELECT string_agg(machine || ':' || prior || '>' || next, ' ' ORDER BY revision) FROM orb_transition WHERE org_id = $1::uuid").await,
            "delivery:PENDING>DELIVERED receipt:NONE>RECEIVED"
        );
    }

    const OBS_CLAIMS: &str = "SELECT coalesce(string_agg(concat_ws(' ', state, funded, remaining), '|'), '') FROM orb_recovery_claim WHERE org_id = $1::uuid";
    const OBS_LEDGER_ROWS: &str = "SELECT coalesce(string_agg(concat_ws(' ', debit, credit, amount), '|' ORDER BY debit, credit), '') FROM orb_ledger_entry WHERE org_id = $1::uuid";

    /// Two cycles against a world shaped by `edit`; returns (case, intent status).
    async fn obs_deposit(tag: u8, edit: impl Fn(&mut ObsWorld)) -> (PgPool, ObsCase, String) {
        let pool = obs_pool().await;
        let c = ObsCase::new(tag);
        obs_seed(&pool, &c, CCTP_OUT, "REFERENCE_DEPOSIT", OBS_SEPOLIA_USDC).await;
        let mut world = ObsWorld::of(&c);
        edit(&mut world);
        obs_cycle(&pool, &c, world.clone()).await;
        obs_cycle(&pool, &c, world).await;
        let status = obs_text(&pool, &c, OBS_STATUS).await;
        (pool, c, status)
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_applied_deposit_completes_from_a_later_log_page() {
        let (pool, c, status) = obs_deposit(0x71, |w| {
            w.vault_event = Some(VAULT_APPLIED_TOPIC);
            w.event_block = 0x72f000;
        })
        .await;
        assert_eq!(status, "COMPLETED");
        assert_eq!(obs_text(&pool, &c, OBS_CLAIMS).await, "");
        assert_eq!(
            obs_text(&pool, &c, OBS_LEDGER_ROWS).await,
            "beneficiary opening 2497500"
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_reclaimed_event_closes_the_open_claim() {
        let (pool, c, status) =
            obs_deposit(0xe7, |w| w.vault_event = Some(VAULT_REJECTED_TOPIC)).await;
        assert_eq!(status, "ACTION_FAILED");
        let mut world = ObsWorld::of(&c);
        world.vault_event = Some(VAULT_RECLAIMED_TOPIC);
        obs_cycle(&pool, &c, world.clone()).await;
        obs_cycle(&pool, &c, world).await;
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "RECLAIMED");
        assert_eq!(obs_text(&pool, &c, OBS_CLAIMS).await, "RECLAIMED 2497500 0");
        assert_eq!(
            obs_text(&pool, &c, OBS_LEDGER_ROWS).await,
            "beneficiary claim 2497500|claim opening 2497500"
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_reclaim_before_any_claim_closes_the_intent_once() {
        // The indexer was down across the rejection (or the timeout) and the reclaim.
        let (pool, c, status) =
            obs_deposit(0x7d, |w| w.vault_event = Some(VAULT_RECLAIMED_TOPIC)).await;
        assert_eq!(status, "RECLAIMED");
        assert_eq!(obs_text(&pool, &c, OBS_CLAIMS).await, "RECLAIMED 2497500 0");
        assert_eq!(
            obs_text(&pool, &c, OBS_LEDGER_ROWS).await,
            "beneficiary claim 2497500|claim opening 2497500"
        );
        // Two executors see it at once: one claim, one payout row.
        let (pool, c, status) = obs_deposit(0x78, |_| {}).await;
        assert_eq!(status, "RECEIVED");
        let mut world = ObsWorld::of(&c);
        world.vault_event = Some(VAULT_RECLAIMED_TOPIC);
        tokio::join!(
            obs_cycle(&pool, &c, world.clone()),
            obs_cycle(&pool, &c, world.clone())
        );
        obs_cycle(&pool, &c, world).await;
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "RECLAIMED");
        assert_eq!(obs_text(&pool, &c, OBS_CLAIMS).await, "RECLAIMED 2497500 0");
        assert_eq!(
            obs_text(&pool, &c, OBS_LEDGER_ROWS).await,
            "beneficiary claim 2497500|claim opening 2497500"
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_timed_out_deposit_opens_a_claim_from_the_vault_state() {
        let (pool, c, status) = obs_deposit(0x73, |w| w.claim_state = 2).await;
        assert_eq!(status, "ACTION_FAILED");
        assert_eq!(
            obs_text(&pool, &c, OBS_CLAIMS).await,
            "RECOVERABLE 2497500 2497500"
        );
        let (pool, c, status) = obs_deposit(0x74, |_| {}).await;
        assert_eq!(status, "RECEIVED", "a FUNDED claim is not recoverable yet");
        assert_eq!(obs_text(&pool, &c, OBS_CLAIMS).await, "");
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_applied_after_a_claim_spends_it_and_completes() {
        let (pool, c, status) = obs_deposit(0x76, |w| w.claim_state = 2).await;
        assert_eq!(status, "ACTION_FAILED");
        let mut world = ObsWorld::of(&c);
        world.vault_event = Some(VAULT_APPLIED_TOPIC);
        obs_cycle(&pool, &c, world.clone()).await;
        obs_cycle(&pool, &c, world).await;
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "COMPLETED");
        assert_eq!(obs_text(&pool, &c, OBS_CLAIMS).await, "SPENT 2497500 0");
        assert_eq!(
            obs_text(&pool, &c, OBS_LEDGER_ROWS).await,
            "beneficiary claim 2497500|claim opening 2497500"
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_balances_are_written_for_bound_accounts() {
        let (pool, c, _) = obs_deposit(0x75, |_| {}).await;
        // Two cycles, one row: a fresh observation is not read again.
        assert_eq!(
            obs_text(&pool, &c, "SELECT count(*)::text FROM orb_balance_observation WHERE org_id = $1::uuid AND asset LIKE 'stellar:%' AND observed = 25000000").await,
            "1"
        );
        // Past the refresh interval, the same finalized block renews the row instead of colliding.
        const AGE: &str = "SELECT string_agg(concat_ws(' ', id, observed_at > now() - interval '1 minute'), ',' ORDER BY row_no) FROM orb_balance_observation WHERE org_id = $1::uuid AND asset LIKE 'stellar:%' AND observed = 25000000";
        sqlx::raw_sql("UPDATE orb_balance_observation SET observed_at = now() - interval '1 hour'")
            .execute(&pool)
            .await
            .unwrap();
        let old = obs_text(&pool, &c, AGE).await;
        assert!(old.ends_with(" f"), "{old}");
        obs_cycle(&pool, &c, ObsWorld::of(&c)).await;
        assert_eq!(
            obs_text(&pool, &c, AGE).await,
            format!("{}t", old.trim_end_matches('f'))
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_rejected_deposit_claim_is_funded_as_the_api_reads_it_then_reclaimed() {
        let (pool, c, status) =
            obs_deposit(0x72, |w| w.vault_event = Some(VAULT_REJECTED_TOPIC)).await;
        assert_eq!(status, "ACTION_FAILED");
        assert_eq!(
            obs_text(&pool, &c, OBS_CLAIMS).await,
            "RECOVERABLE 2497500 2497500"
        );
        assert_eq!(
            obs_text(&pool, &c, OBS_LEDGER_ROWS).await,
            "claim opening 2497500"
        );

        // `intent_claim_funded` in the API: derive_scoped_hash over the destination transaction.
        let mut pre = b"ORBITRA/POST/1\0".to_vec();
        for part in [
            c.org.clone(),
            c.treasury(),
            format!("dest_claim_funded:{}", c.intent()),
            c.dst_hash.clone(),
        ] {
            pre.extend_from_slice(&(part.len() as u32).to_be_bytes());
            pre.extend_from_slice(part.as_bytes());
        }
        assert_eq!(
            obs_text(
                &pool,
                &c,
                "SELECT posting_key FROM orb_ledger_entry WHERE org_id = $1::uuid"
            )
            .await,
            format!("0x{}", hex_encode_lower(&sha256_bytes(&pre)))
        );

        let evidence = format!("0x{}", "d4".repeat(32));
        let mut tx = obs_tx(&pool, &c).await;
        let prep = LockedPreparation {
            id: c.id(7),
            org_id: c.org.clone(),
            subject_id: c.intent(),
            treasury_id: c.treasury(),
            signer: "beneficiary".to_owned(),
            tx_hash: evidence.clone(),
            action_kind: "INTENT_RECLAIM".to_owned(),
            projection_state: "UNAPPLIED".to_owned(),
            action_payload: Some(
                json!({"kind": "INTENT_RECLAIM", "intent_id": c.intent(), "digest": c.digest}),
            ),
        };
        project_intent_reclaim(&mut tx, &prep, &evidence)
            .await
            .unwrap_or_else(|e| match e {
                ProjectionError::Quarantine { reason } => panic!("{reason}"),
                ProjectionError::Database(e) => panic!("{e}"),
            });
        tx.commit().await.unwrap();
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "RECLAIMED");
        assert_eq!(obs_text(&pool, &c, OBS_CLAIMS).await, "RECLAIMED 2497500 0");
        assert_eq!(
            obs_text(&pool, &c, OBS_LEDGER_ROWS).await,
            "beneficiary claim 2497500|claim opening 2497500"
        );
    }

    /// A reverted or rejected retry emits nothing that closes it: its receipt must.
    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_submitted_retry_is_settled_by_its_finalized_receipt() {
        let (pool, c, _) = obs_deposit(0x7a, |w| w.vault_event = Some(VAULT_REJECTED_TOPIC)).await;
        let reverted = format!("0x{}", "ab".repeat(32));
        let mined = format!("0x{}", "cd".repeat(32));
        let mut tx = obs_tx(&pool, &c).await;
        for (n, hash) in [(0x91, &reverted), (0x92, &mined)] {
            sqlx::query(
                "INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, action_payload, projection_state)
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, 'RETRY', 's', 'eip155:11155111', $5, decode(repeat('00', 32), 'hex'), '\\x00', now() + interval '5 minutes', $5, false, 'PREPARED', 'INTENT_RETRY', '{}', 'UNAPPLIED')",
            )
            .bind(c.id(n))
            .bind(&c.org)
            .bind(c.intent())
            .bind(c.treasury())
            .bind(hash)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();
        obs_cycle(&pool, &c, ObsWorld::of(&c)).await;
        assert_eq!(
            obs_text(
                &pool,
                &c,
                "SELECT string_agg(status || ' ' || projection_state, ',' ORDER BY status) FROM orb_preparation WHERE org_id = $1::uuid AND phase = 'RETRY'"
            )
            .await,
            "FAILED_SOURCE FAILED,FINALIZED APPLIED"
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_aud12_one_source_transaction_backs_one_intent_across_routes() {
        let pool = obs_pool().await;
        let c = ObsCase::new(0xa1);
        obs_seed(&pool, &c, CCTP_OUT, "REFERENCE_DEPOSIT", OBS_SEPOLIA_USDC).await;
        let r = obs_cycle(&pool, &c, ObsWorld::of(&c)).await;
        assert_eq!(r.jobs_settled, 1, "{r:?}");

        let other = c.id(0xa2);
        let hash = format!("0x{}", "a2".repeat(32));
        let mut tx = obs_tx(&pool, &c).await;
        sqlx::query(
            "INSERT INTO orb_quote (id, org_id, treasury_id, account_id, route, asset, gross, beneficiary, action, destination_asset, fee, fee_cap, native_asset, native_cap, minimum, expires_at, snapshot)
             SELECT $1::uuid, org_id, treasury_id, account_id, route, asset, gross, beneficiary, action, destination_asset, fee, fee_cap, native_asset, native_cap, minimum, expires_at, snapshot
             FROM orb_quote WHERE id = $2::uuid",
        )
        .bind(c.id(0xa3))
        .bind(c.id(5))
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO orb_intent (id, org_id, treasury_id, quote_id, policy_id, proposer_id, nonce, digest, deadline, status, revision)
             SELECT $1::uuid, org_id, treasury_id, $4::uuid, policy_id, proposer_id, $2, $2, deadline, 'PENDING', 0
             FROM orb_intent WHERE id = $3::uuid",
        )
        .bind(&other)
        .bind(&hash)
        .bind(c.intent())
        .bind(c.id(0xa3))
        .execute(&mut *tx)
        .await
        .unwrap();
        let job = LeasedJob {
            lease: JobLease {
                org_id: c.org.clone(),
                job_id: c.job(),
                topic: "observe.source".into(),
                attempts: 1,
                overdue: false,
            },
            intent_id: other.clone(),
            treasury_id: c.treasury(),
            intent_status: "PENDING".into(),
            digest: hash.clone(),
            contract: String::new(),
            gross: 0,
            beneficiary: String::new(),
            action: String::new(),
            destination_asset: String::new(),
            route: RouteId::OftStellarSepoliaOrblzV1,
            source_tx: ChainTransaction {
                id: c.id(9),
                org_id: c.org.clone(),
                network: NetworkId::StellarTestnet,
                tx_hash: c.tx_hash.clone(),
                height: "0".into(),
                block_hash: hash.clone(),
                result: Outcome::Confirmed,
                fee_asset: String::new(),
                fee: "0".into(),
                observed_at: String::new(),
            },
        };
        let msg = ProviderMessage {
            id: "other-route".into(),
            org_id: c.org.clone(),
            intent_id: other,
            route: job.route.clone(),
            source_tx_id: c.id(9),
            message_key: hash.clone(),
            payload_hash: hash,
            outcome: Outcome::Pending,
        };
        assert_eq!(
            store_message(&mut tx, &job, &c.id(9), &msg).await.unwrap(),
            None,
            "a second intent claimed the same source transaction through another route"
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_one_failing_job_does_not_stop_the_others() {
        let pool = obs_pool().await;
        let (broken, good) = (ObsCase::new(0x12), ObsCase::new(0x13));
        obs_seed(
            &pool,
            &broken,
            CCTP_OUT,
            "REFERENCE_DEPOSIT",
            OBS_SEPOLIA_USDC,
        )
        .await;
        obs_seed(
            &pool,
            &good,
            CCTP_OUT,
            "REFERENCE_DEPOSIT",
            OBS_SEPOLIA_USDC,
        )
        .await;
        // The broken intent's hash is recorded by the good organization: it cannot be stored twice.
        obs_exec(
            &pool,
            &broken,
            "DELETE FROM orb_chain_transaction WHERE org_id = $1::uuid",
        )
        .await;
        let mut tx = obs_tx(&pool, &good).await;
        sqlx::query("INSERT INTO orb_chain_transaction (id, org_id, network, tx_hash, height, block_hash, result, fee_asset, fee, observed_at) VALUES (gen_random_uuid(), $1::uuid, 'stellar:testnet', $2, 0, $3, 'PENDING', 'stellar:testnet/native/XLM', 0, now())")
            .bind(&good.org).bind(&broken.tx_hash).bind(ZERO_HASH64).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
        let mut cfg = good.cfg(&ObsWorld::of(&good).serve().await);
        cfg.org_ids = vec![broken.org.clone(), good.org.clone()];
        // Both sources are already proven, so the broken job fails while storing its result.
        for c in [&broken, &good] {
            let (jobs, _) = lease_due_jobs(&pool, &c.org).await.unwrap();
            let job = &jobs[0];
            let mut tx = begin_runtime_tx(&pool, &c.org).await.unwrap();
            insert_inbox_event(
                &mut tx,
                job,
                &NetworkId::StellarTestnet,
                "soroban-ledger",
                &source_event_key(job),
                &c.tx_hash,
                &OBS_LEDGER.to_string(),
                &format!("0x{}", "7e".repeat(32)),
            )
            .await
            .unwrap();
            tx.commit().await.unwrap();
            obs_exec(&pool, c, OBS_MAKE_DUE).await;
        }
        let r = run_sync_cycle_with_discovery(&pool, None, &reqwest::Client::new(), &cfg)
            .await
            .unwrap();
        assert_eq!((r.orgs_failed, r.jobs_requeued, r.jobs_settled), (0, 1, 1));
        assert_eq!(obs_text(&pool, &broken, OBS_JOB).await, "PENDING");
        assert_eq!(obs_text(&pool, &broken, OBS_STATUS).await, "PENDING");
        assert_eq!(obs_text(&pool, &good, OBS_STATUS).await, "RECEIVED");
    }

    const OBS_MAKE_DUE: &str =
        "UPDATE orb_outbox_job SET due_at = now(), lease_until = now() WHERE org_id = $1::uuid";

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_foreign_source_transaction_goes_to_reconciliation() {
        let pool = obs_pool().await;
        for (tag, digest, gross) in [(0x14, Some("ee"), OBS_GROSS), (0x1c, None, OBS_GROSS - 10)] {
            let c = ObsCase::new(tag);
            obs_seed(&pool, &c, CCTP_OUT, "REFERENCE_DEPOSIT", OBS_SEPOLIA_USDC).await;
            // A real, successful dispatch with a genuine mint, but of another intent or amount.
            let mut world = ObsWorld::of(&c);
            if let Some(b) = digest {
                world.dispatched = format!("0x{}", b.repeat(32));
            }
            world.gross = gross;
            let r = obs_cycle(&pool, &c, world).await;
            assert_eq!(r.jobs_settled, 1);
            assert_eq!(
                obs_text(&pool, &c, OBS_STATUS).await,
                "RECONCILIATION_REQUIRED"
            );
            assert_eq!(
                obs_text(
                    &pool,
                    &c,
                    "SELECT code || ' ' || evidence_id FROM orb_incident WHERE org_id = $1::uuid"
                )
                .await,
                format!("SOURCE_INTENT_MISMATCH {}", c.tx_hash)
            );
            assert_eq!(
                obs_text(
                    &pool,
                    &c,
                    "SELECT count(*)::text FROM orb_receipt WHERE org_id = $1::uuid"
                )
                .await,
                "0"
            );
            assert_eq!(
                obs_text(
                    &pool,
                    &c,
                    "SELECT count(*)::text FROM orb_inbox WHERE org_id = $1::uuid"
                )
                .await,
                "0"
            );
        }
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_late_delivery_is_unresolved_then_observed_again() {
        let pool = obs_pool().await;
        let c = ObsCase::new(0x15);
        obs_seed(&pool, &c, CCTP_OUT, "REFERENCE_DEPOSIT", OBS_SEPOLIA_USDC).await;
        let mut waiting = ObsWorld::of(&c);
        waiting.minted = false;
        // Many attempts are not a deadline.
        obs_exec(
            &pool,
            &c,
            "UPDATE orb_outbox_job SET attempts = 40 WHERE org_id = $1::uuid",
        )
        .await;
        obs_cycle(&pool, &c, waiting.clone()).await;
        assert_eq!(obs_text(&pool, &c, OBS_JOB).await, "PENDING");
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "PENDING");
        // Past the deadline: unresolved and delayed, never failed.
        obs_exec(&pool, &c, "UPDATE orb_preparation SET submitted_at = now() - interval '31 minutes' WHERE org_id = $1::uuid").await;
        obs_exec(&pool, &c, OBS_MAKE_DUE).await;
        let r = obs_cycle(&pool, &c, waiting).await;
        assert_eq!(r.dead_lettered, 1);
        assert_eq!(obs_text(&pool, &c, OBS_JOB).await, "UNKNOWN");
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "DELAYED");
        obs_exec(
            &pool,
            &c,
            "UPDATE orb_outbox_job SET due_at = now() + interval '1 hour' WHERE org_id = $1::uuid",
        )
        .await;
        obs_exec(&pool, &c, "UPDATE orb_preparation SET phase = 'MINT', submitted_at = now() + interval '1 second' WHERE org_id = $1::uuid").await;
        let mut tx = begin_runtime_tx(&pool, &c.org).await.unwrap();
        ensure_dispatch_jobs(&mut tx, &c.org).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(obs_text(&pool, &c, "SELECT (due_at <= now())::text FROM orb_outbox_job WHERE org_id = $1::uuid LIMIT 1").await, "true");
        obs_exec(&pool, &c, "UPDATE orb_preparation SET phase = 'DISPATCH', submitted_at = now() - interval '31 minutes' WHERE org_id = $1::uuid").await;
        assert_eq!(
            obs_text(
                &pool,
                &c,
                "SELECT error_code FROM orb_dead_letter WHERE org_id = $1::uuid"
            )
            .await,
            "OUTBOX_DELIVERY_UNRESOLVED"
        );
        // The mint arrives after the RPC dropped the source transaction: the stored proof is enough.
        obs_exec(&pool, &c, OBS_MAKE_DUE).await;
        let mut late = ObsWorld::of(&c);
        late.source_status = "NOT_FOUND";
        obs_cycle(&pool, &c, late).await;
        assert_eq!(obs_text(&pool, &c, OBS_JOB).await, "CONFIRMED");
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "RECEIVED");
        assert_eq!(
            obs_text(&pool, &c, "SELECT string_agg(machine || ':' || prior || '>' || next, ' ' ORDER BY revision) FROM orb_transition WHERE org_id = $1::uuid").await,
            "delivery:PENDING>DELAYED delivery:DELAYED>DELIVERED receipt:NONE>RECEIVED"
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_dispatch_gets_a_job_when_the_intent_job_already_ended() {
        let pool = obs_pool().await;
        let c = ObsCase::new(0x16);
        obs_seed(&pool, &c, CCTP_OUT, "REFERENCE_DEPOSIT", OBS_SEPOLIA_USDC).await;
        obs_exec(
            &pool,
            &c,
            "UPDATE orb_outbox_job SET outcome = 'FAILED' WHERE org_id = $1::uuid",
        )
        .await;
        obs_cycle(&pool, &c, ObsWorld::of(&c)).await;
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "RECEIVED");
        assert_eq!(
            obs_text(&pool, &c, "SELECT string_agg(outcome, ' ' ORDER BY row_no) FROM orb_outbox_job WHERE org_id = $1::uuid").await,
            "FAILED CONFIRMED"
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_unapplied_or_unfinal_source_is_never_credited() {
        let pool = obs_pool().await;
        let c = ObsCase::new(0x17);
        obs_seed(&pool, &c, CCTP_OUT, "REFERENCE_DEPOSIT", OBS_SEPOLIA_USDC).await;
        // Submitted by a client, not yet verified by the preparation observer.
        obs_exec(
            &pool,
            &c,
            "UPDATE orb_preparation SET projection_state = 'UNAPPLIED' WHERE org_id = $1::uuid",
        )
        .await;
        obs_cycle(&pool, &c, ObsWorld::of(&c)).await;
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "PENDING");
        obs_exec(
            &pool,
            &c,
            "UPDATE orb_preparation SET projection_state = 'APPLIED' WHERE org_id = $1::uuid",
        )
        .await;
        for status in ["NOT_FOUND", "FAILED"] {
            obs_exec(&pool, &c, OBS_MAKE_DUE).await;
            let mut world = ObsWorld::of(&c);
            world.source_status = status;
            obs_cycle(&pool, &c, world).await;
            assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "PENDING", "{status}");
            assert_eq!(obs_text(&pool, &c, OBS_JOB).await, "PENDING", "{status}");
        }
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_rewind_reverses_what_the_daemon_observed() {
        let pool = obs_pool().await;
        let c = ObsCase::new(0x18);
        obs_seed(&pool, &c, CCTP_OUT, "REFERENCE_DEPOSIT", OBS_SEPOLIA_USDC).await;
        // The transit posting the dispatch projection writes, keyed by the transaction hash.
        let mut tx = obs_tx(&pool, &c).await;
        insert_ledger_entry_tx(
            &mut tx,
            &c.org,
            &c.treasury(),
            OBS_USDC,
            "transit",
            "held",
            &OBS_GROSS.to_string(),
            &c.tx_hash,
            &c.digest,
        )
        .await
        .unwrap_or_else(|_| panic!("posting"));
        tx.commit().await.unwrap();
        obs_cycle(&pool, &c, ObsWorld::of(&c)).await;
        let req = crate::ingest::RewindRequest {
            org_id: c.org.clone(),
            network: NetworkId::StellarTestnet,
            stream: "soroban-ledger".to_owned(),
            ancestor_height: OBS_LEDGER - 1,
            ancestor_hash: format!("0x{}", "7d".repeat(32)),
            cursor: format!("ledger:{}", OBS_LEDGER - 1),
            evidence_id: format!("0x{}", "18".repeat(32)),
            evidence_location: "test".to_owned(),
            observed_at: "2026-12-22T00:00:00Z".to_owned(),
        };
        crate::pg::PgIndexerStore::connect(&std::env::var("ORBITRA_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap()
            .rewind_sqlx(&req)
            .await
            .unwrap();
        // Only the source observation is above the ancestor on its stream.
        assert_eq!(
            obs_text(&pool, &c, "SELECT string_agg(stream, ' ') FROM orb_inbox WHERE org_id = $1::uuid AND rewound_by IS NOT NULL").await,
            "soroban-ledger"
        );
        assert_eq!(
            obs_text(&pool, &c, "SELECT string_agg(debit || '/' || credit || ' ' || amount, '|' ORDER BY row_no) FROM orb_ledger_entry WHERE org_id = $1::uuid").await,
            format!("transit/held {OBS_GROSS}|held/transit {OBS_GROSS}")
        );
    }

    /// Facts of the finalized mint a leased ITS transfer job waits for (the daemon ignores metadata).
    fn its_facts(job: &LeasedJob, dst_hash: &str) -> Vec<RailFact> {
        let org_id = job.lease.org_id.clone();
        vec![
            RailFact::Message(
                ProviderMessage {
                    id: "axl-msg-obs".to_owned(),
                    org_id: org_id.clone(),
                    intent_id: job.intent_id.clone(),
                    route: job.route.clone(),
                    source_tx_id: job.source_tx.id.clone(),
                    message_key: job.digest.clone(),
                    payload_hash: job.digest.clone(),
                    outcome: Outcome::Confirmed,
                },
                orbitra_rail_common::Metadata::CircleV2 {
                    nonce: [0; 32],
                    attestation_hash: [0; 32],
                },
            ),
            RailFact::Source(ChainTransaction {
                id: dst_hash.to_owned(),
                org_id: org_id.clone(),
                network: NetworkId::Eip15511155111,
                tx_hash: dst_hash.to_owned(),
                height: "7500000".to_owned(),
                block_hash: format!("0x{}", "66".repeat(32)),
                result: Outcome::Confirmed,
                fee_asset: SEPOLIA_NATIVE_ASSET_ID.to_owned(),
                fee: "0".to_owned(),
                observed_at: "2026-12-22T00:00:00Z".to_owned(),
            }),
            RailFact::Credit(Receipt {
                id: "axl-rcpt-obs".to_owned(),
                org_id,
                intent_id: job.intent_id.clone(),
                message_id: "axl-msg-obs".to_owned(),
                tx_id: dst_hash.to_owned(),
                asset: job.destination_asset.clone(),
                actual: job.gross.to_string(),
                fee: "0".to_owned(),
                beneficiary: job.beneficiary.clone(),
                observed_at: "2026-12-22T00:00:00Z".to_owned(),
            }),
        ]
    }

    const ITS_OUT: &str = "its-stellar-sepolia-orbax-v1";

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_transfer_completes_only_with_a_real_destination_transaction() {
        let pool = obs_pool().await;
        let c = ObsCase::new(0x19);
        obs_seed(&pool, &c, ITS_OUT, "TRANSFER", "runtime:ORBAX:ITS").await;
        let proof = (OBS_LEDGER, format!("0x{}", "7e".repeat(32)));
        let (jobs, _) = lease_due_jobs(&pool, &c.org).await.unwrap();
        let mut facts = its_facts(&jobs[0], &c.dst_hash);
        let dst = facts.remove(1);
        // A credit without its transaction is not a receipt.
        let r = persist_job_facts(&pool, &OBS_VAULT, &jobs[0], Some(&proof), &facts, "")
            .await
            .unwrap();
        assert!(!r.1);
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "PENDING");
        obs_exec(&pool, &c, OBS_MAKE_DUE).await;
        let (jobs, _) = lease_due_jobs(&pool, &c.org).await.unwrap();
        facts.insert(1, dst);
        let r = persist_job_facts(&pool, &OBS_VAULT, &jobs[0], Some(&proof), &facts, "")
            .await
            .unwrap();
        assert!(r.1);
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "COMPLETED");
        assert_eq!(
            obs_text(&pool, &c, "SELECT tx_hash FROM orb_chain_transaction WHERE org_id = $1::uuid AND network = 'eip155:11155111'").await,
            c.dst_hash
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_credit_that_differs_from_the_intent_is_disputed() {
        let pool = obs_pool().await;
        let c = ObsCase::new(0x1a);
        obs_seed(&pool, &c, ITS_OUT, "TRANSFER", "runtime:ORBAX:ITS").await;
        let (jobs, _) = lease_due_jobs(&pool, &c.org).await.unwrap();
        let mut facts = its_facts(&jobs[0], &c.dst_hash);
        if let RailFact::Credit(r) = &mut facts[2] {
            r.actual = "1".to_owned();
        }
        let proof = (OBS_LEDGER, format!("0x{}", "7e".repeat(32)));
        persist_job_facts(&pool, &OBS_VAULT, &jobs[0], Some(&proof), &facts, "")
            .await
            .unwrap();
        assert_eq!(
            obs_text(&pool, &c, OBS_STATUS).await,
            "RECONCILIATION_REQUIRED"
        );
        assert_eq!(
            obs_text(
                &pool,
                &c,
                "SELECT code FROM orb_incident WHERE org_id = $1::uuid"
            )
            .await,
            "CREDIT_INTENT_MISMATCH"
        );
        assert_eq!(
            obs_text(&pool, &c, "SELECT machine || ':' || prior || '>' || next FROM orb_transition WHERE org_id = $1::uuid").await,
            "receipt:NONE>DISPUTED"
        );
        assert_eq!(
            obs_text(
                &pool,
                &c,
                "SELECT count(*)::text FROM orb_receipt WHERE org_id = $1::uuid"
            )
            .await,
            "0"
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_disputed_delivery_resolves_only_on_proof_and_only_once() {
        use resolve::{apply_resolution, resolve_intent, Resolution};
        const RECORDS: &str = "SELECT concat_ws(' ', \
            (SELECT count(*) FROM orb_receipt WHERE org_id = $1::uuid), \
            (SELECT count(*) FROM orb_transition WHERE org_id = $1::uuid), \
            (SELECT count(*) FROM orb_audit_event WHERE org_id = $1::uuid AND kind = 'intent.reconcile.resolved'), \
            (SELECT count(*) FROM orb_incident WHERE org_id = $1::uuid AND closed))";
        const DISPATCHES: &str =
            "SELECT count(*)::text FROM orb_preparation WHERE org_id = $1::uuid";

        let pool = obs_pool().await;
        // The API applies 0012 (incident resolution columns); the indexer's own setup does not.
        sqlx::raw_sql(include_str!("../../../migrations/0012_r4_incidents.sql"))
            .execute(&pool)
            .await
            .unwrap();
        let c = ObsCase::new(0x2c);
        obs_seed(&pool, &c, ITS_OUT, "TRANSFER", "runtime:ORBAX:ITS").await;
        let (jobs, _) = lease_due_jobs(&pool, &c.org).await.unwrap();
        let job = jobs[0].clone();
        let proof = (OBS_LEDGER, format!("0x{}", "7e".repeat(32)));
        let mut wrong = its_facts(&job, &c.dst_hash);
        if let RailFact::Credit(r) = &mut wrong[2] {
            r.actual = "1".to_owned();
        }
        persist_job_facts(&pool, &OBS_VAULT, &job, Some(&proof), &wrong, "")
            .await
            .unwrap();
        assert_eq!(
            obs_text(&pool, &c, OBS_STATUS).await,
            "RECONCILIATION_REQUIRED"
        );
        let before = obs_text(&pool, &c, RECORDS).await;
        let admin = obs_text(
            &pool,
            &c,
            "SELECT wallet FROM orb_user WHERE org_id = $1::uuid",
        )
        .await;
        let cfg = c.cfg(&ObsWorld::of(&c).serve().await);
        let (org, intent) = (c.org.as_str(), c.intent());

        // The chain proves the dispatch but the rail answers with no delivery: unresolved.
        let err = resolve_intent(&pool, &cfg, org, &intent, &admin)
            .await
            .unwrap_err();
        assert_eq!(err, "missing fixture field: sourceChain");
        // A message without a credit is not proof.
        let err = apply_resolution(&pool, &OBS_VAULT, &job, &proof, &wrong[..2], &admin)
            .await
            .unwrap_err();
        assert_eq!(err, "no proof of delivery yet");
        // A rail that still disputes it: unresolved.
        let err = apply_resolution(&pool, &OBS_VAULT, &job, &proof, &wrong, &admin)
            .await
            .unwrap_err();
        assert_eq!(err, "CREDIT_INTENT_MISMATCH");
        // Unknown wallet, or the right wallet in another tenant.
        let good = its_facts(&job, &c.dst_hash);
        let err = apply_resolution(&pool, &OBS_VAULT, &job, &proof, &good, "GNOBODY")
            .await
            .unwrap_err();
        assert!(err.starts_with("actor is not"), "{err}");
        let other = ObsCase::new(0x2d);
        obs_seed(&pool, &other, ITS_OUT, "TRANSFER", "runtime:ORBAX:ITS").await;
        let other_admin = obs_text(
            &pool,
            &other,
            "SELECT wallet FROM orb_user WHERE org_id = $1::uuid",
        )
        .await;
        let err = resolve_intent(&pool, &cfg, &other.org, &intent, &other_admin)
            .await
            .unwrap_err();
        assert_eq!(err, "no such intent in this organization");
        obs_exec(
            &pool,
            &c,
            "UPDATE orb_user SET role = 'AUDITOR' WHERE org_id = $1::uuid",
        )
        .await;
        let err = resolve_intent(&pool, &cfg, org, &intent, &admin)
            .await
            .unwrap_err();
        assert!(err.starts_with("actor is not"), "{err}");
        obs_exec(
            &pool,
            &c,
            "UPDATE orb_user SET role = 'OPERATOR' WHERE org_id = $1::uuid",
        )
        .await;
        assert_eq!(obs_text(&pool, &c, RECORDS).await, before);
        assert_eq!(
            obs_text(&pool, &c, OBS_STATUS).await,
            "RECONCILIATION_REQUIRED"
        );

        let dispatches = obs_text(&pool, &c, DISPATCHES).await;
        let status = apply_resolution(&pool, &OBS_VAULT, &job, &proof, &good, &admin)
            .await
            .unwrap();
        assert_eq!(status, "COMPLETED");
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "COMPLETED");
        // one receipt, DISPUTED + delivered + received, one audit record, the incident closed
        let after = obs_text(&pool, &c, RECORDS).await;
        assert_eq!(after, "1 3 1 1");
        assert_eq!(obs_text(&pool, &c, DISPATCHES).await, dispatches);

        // Again: nothing more is written, whether it starts before or after the first commit.
        assert_eq!(
            resolve_intent(&pool, &cfg, org, &intent, &admin)
                .await
                .unwrap(),
            Resolution::AlreadyResolved
        );
        assert!(
            apply_resolution(&pool, &OBS_VAULT, &job, &proof, &good, &admin)
                .await
                .is_err()
        );
        assert_eq!(obs_text(&pool, &c, RECORDS).await, after);
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs_lost_lease_cannot_overwrite_the_new_owner() {
        let pool = obs_pool().await;
        let c = ObsCase::new(0x1b);
        obs_seed(&pool, &c, ITS_OUT, "TRANSFER", "runtime:ORBAX:ITS").await;
        let (slow, _) = lease_due_jobs(&pool, &c.org).await.unwrap();
        // The slow worker's lease expires and a second worker takes the job.
        obs_exec(&pool, &c, OBS_MAKE_DUE).await;
        let (fast, _) = lease_due_jobs(&pool, &c.org).await.unwrap();
        let mut stale = slow[0].lease.clone();
        stale.overdue = true;
        assert!(requeue_job(&pool, &stale, "timeout").await.is_err());
        assert!(renew_job_lease(&pool, &slow[0]).await.is_err());
        let proof = (OBS_LEDGER, format!("0x{}", "7e".repeat(32)));
        let facts = its_facts(&fast[0], &c.dst_hash);
        persist_job_facts(&pool, &OBS_VAULT, &fast[0], Some(&proof), &facts, "")
            .await
            .unwrap();
        // After the verdict neither the stale nor the finished lease can change it.
        assert!(requeue_job(&pool, &stale, "timeout").await.is_err());
        assert!(requeue_job(&pool, &fast[0].lease, "late").await.is_err());
        assert_eq!(obs_text(&pool, &c, OBS_JOB).await, "CONFIRMED");
        assert_eq!(obs_text(&pool, &c, OBS_STATUS).await, "COMPLETED");
        assert_eq!(
            obs_text(
                &pool,
                &c,
                "SELECT count(*)::text FROM orb_dead_letter WHERE org_id = $1::uuid"
            )
            .await,
            "0"
        );
        // Preparation jobs share the table: a late writer cannot reopen or fail a settled one.
        let id = fast[0].lease.job_id.as_str();
        complete_prep_outbox_only(&pool, &c.org, id, "FAILED")
            .await
            .unwrap();
        requeue_preparation_job_keep_lease(&pool, &c.org, id, &c.id(7), 8)
            .await
            .unwrap();
        assert_eq!(obs_text(&pool, &c, OBS_JOB).await, "CONFIRMED");
    }

    #[test]
    fn credit_is_compared_in_destination_units() {
        let job = |route: RouteId| LeasedJob {
            lease: JobLease {
                org_id: "o".to_owned(),
                job_id: "j".to_owned(),
                topic: "observe.source".to_owned(),
                attempts: 1,
                overdue: false,
            },
            intent_id: "i".to_owned(),
            treasury_id: "t".to_owned(),
            intent_status: "PENDING".to_owned(),
            digest: String::new(),
            contract: String::new(),
            gross: OBS_GROSS,
            beneficiary: hex_encode_prefixed(&OBS_BENEFICIARY),
            action: "TRANSFER".to_owned(),
            destination_asset: "asset".to_owned(),
            route,
            source_tx: ChainTransaction {
                id: String::new(),
                org_id: "o".to_owned(),
                network: NetworkId::StellarTestnet,
                tx_hash: String::new(),
                height: String::new(),
                block_hash: String::new(),
                result: Outcome::Confirmed,
                fee_asset: String::new(),
                fee: String::new(),
                observed_at: String::new(),
            },
        };
        let check = |j: &LeasedJob, actual: &str, fee: &str, asset: &str, to: [u8; 20]| {
            let r = Receipt {
                id: String::new(),
                org_id: String::new(),
                intent_id: String::new(),
                message_id: String::new(),
                tx_id: String::new(),
                asset: asset.to_owned(),
                actual: actual.to_owned(),
                fee: fee.to_owned(),
                beneficiary: hex_encode_prefixed(&to),
                observed_at: String::new(),
            };
            credit_matches_intent(j, &OBS_VAULT, &r)
        };
        let cctp = job(RouteId::CctpStellarSepoliaUsdcV1);
        assert!(check(&cctp, "2497500", "2500", "asset", OBS_VAULT));
        assert!(!check(&cctp, "2497500", "0", "asset", OBS_VAULT));
        assert!(!check(&cctp, "24997500", "2500", "asset", OBS_VAULT));
        assert!(!check(&cctp, "2497500", "2500", "asset", OBS_BENEFICIARY));
        assert!(!check(&cctp, "2497500", "2500", "other", OBS_VAULT));
        let oft = job(RouteId::OftStellarSepoliaOrblzV1);
        assert!(check(&oft, "2500000", "0", "asset", OBS_BENEFICIARY));
        assert!(!check(&oft, "2500000", "0", "asset", OBS_VAULT));
        let its = job(RouteId::ItsStellarSepoliaOrbaxV1);
        assert!(check(&its, "25000000", "0", "asset", OBS_BENEFICIARY));
        assert!(!check(&its, "2500000", "0", "asset", OBS_BENEFICIARY));
        let mut dust = job(RouteId::OftStellarSepoliaOrblzV1);
        dust.gross += 1;
        assert!(!check(&dust, "2500000", "0", "asset", OBS_BENEFICIARY));
    }

    #[test]
    fn unset_vault_is_zero_and_malformed_vault_is_an_error() {
        let r = parse_strict_rail_env(&env_of(&[]), [0u8; 32]).unwrap();
        assert_eq!((r.vault_evm, r.reference_deposit_evm), ([0; 20], [0; 20]));
        for k in ["ORBITRA_VAULT_EVM", "ORBITRA_REFERENCE_DEPOSIT_EVM"] {
            for v in ["0x12".to_owned(), format!("0x{}", "0".repeat(40))] {
                assert!(parse_strict_rail_env(&env_of(&[(k, v)]), [0u8; 32]).is_err());
            }
        }
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_obs2_governance_result_needs_the_exact_finalized_transaction() {
        use stellar_xdr::curr::{TransactionExt, TransactionResultExt, TransactionV1Envelope};
        let pool = obs_pool().await;
        let org = "00000000-0000-4000-8000-0000000b0501";
        let treasury = "00000000-0000-4000-8000-0000000b0502";
        let user = "00000000-0000-4000-8000-0000000b0503";

        let envelope = |seq: i64| {
            TransactionEnvelope::Tx(TransactionV1Envelope {
                tx: XdrTransaction {
                    source_account: MuxedAccount::Ed25519(stellar_xdr::curr::Uint256([7; 32])),
                    fee: 100,
                    seq_num: stellar_xdr::curr::SequenceNumber(seq),
                    cond: stellar_xdr::curr::Preconditions::None,
                    memo: stellar_xdr::curr::Memo::None,
                    operations: Vec::<Operation>::new().try_into().unwrap(),
                    ext: TransactionExt::V0,
                },
                signatures: Vec::new().try_into().unwrap(),
            })
        };
        let passphrase = stellar_network_passphrase("stellar:testnet").unwrap();
        let hash = |seq| compute_stellar_tx_hash(&envelope(seq), passphrase).unwrap();
        let bare = |seq| strip_hex32_raw(&hash(seq)).unwrap();
        let xdr = |v: Vec<u8>| base64_encode_test(&v);
        let env_xdr = |seq| xdr(envelope(seq).to_xdr(Limits::none()).unwrap());
        let failed = xdr(TransactionResult {
            fee_charged: 77,
            result: TransactionResultResult::TxFailed(Vec::new().try_into().unwrap()),
            ext: TransactionResultExt::V0,
        }
        .to_xdr(Limits::none())
        .unwrap());
        let ok = xdr(TransactionResult {
            fee_charged: 88,
            result: TransactionResultResult::TxSuccess(Vec::new().try_into().unwrap()),
            ext: TransactionResultExt::V0,
        }
        .to_xdr(Limits::none())
        .unwrap());

        // 1 succeeds, 2 fails, 3 is not found, 4 answers with another transaction's envelope.
        let replies = [
            (
                bare(1),
                json!({"status": "SUCCESS", "ledger": 900, "envelopeXdr": env_xdr(1), "resultXdr": ok.clone()}),
            ),
            (
                bare(2),
                json!({"status": "FAILED", "ledger": 900, "envelopeXdr": env_xdr(2), "resultXdr": failed}),
            ),
            (bare(3), json!({"status": "NOT_FOUND"})),
            (
                bare(4),
                json!({"status": "SUCCESS", "ledger": 900, "envelopeXdr": env_xdr(1), "resultXdr": ok}),
            ),
        ];
        let url = obs_serve(move |req| {
            if req.contains("getLedgers") {
                return json!({"result": {"ledgers": [{"sequence": 900, "hash": "ab".repeat(32)}]}});
            }
            let found = replies.iter().find(|(h, _)| req.contains(h.as_str()));
            json!({"result": found.map(|f| f.1.clone())})
        })
        .await;

        sqlx::query("INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, 'Gov', now()) ON CONFLICT (id) DO NOTHING")
            .bind(org)
            .execute(&pool)
            .await
            .unwrap();
        let mut c = ObsCase::new(0xb0);
        c.org = org.to_owned();
        let mut tx = obs_tx(&pool, &c).await;
        let signer = encode_account_test([0x52; 32]);
        let contract = encode_contract_test([0x53; 32]);
        for sql in [
            format!("INSERT INTO orb_user (id, org_id, wallet, role, enabled) VALUES ('{user}', '{org}', '{signer}', 'ADMIN', true) ON CONFLICT DO NOTHING"),
            format!("INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) VALUES ('{treasury}', '{org}', 'T', '{contract}', '0x{}', false, now()) ON CONFLICT DO NOTHING", "01".repeat(32)),
        ] {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&mut *tx).await.unwrap();
        }
        for seq in 1..=4i64 {
            sqlx::query(
                "INSERT INTO orb_governance_proposal (id, org_id, treasury_id, action, params, effect, contract, \
                   function, signer, unsigned, digest, tx_hash, created_by, idem_key, body_hash, created_at, expires_at) \
                 VALUES (gen_random_uuid(), $1::uuid, $2::uuid, 'VETO_PENDING', '{}', '{}', $3, 'veto_pending', $4, \
                   'x', $5, $5, $6::uuid, $5, $5, now(), now() + interval '1 hour') ON CONFLICT DO NOTHING",
            )
            .bind(org)
            .bind(treasury)
            .bind(&contract)
            .bind(&signer)
            .bind(format!("0x{}", bare(seq)))
            .bind(user)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();

        let cfg = c.cfg(&url);
        let http = reqwest::Client::new();
        let mut report = DaemonCycleReport::default();
        let mut tx = obs_tx(&pool, &c).await;
        sqlx::query(
            "INSERT INTO orb_preparation (id, org_id, subject_id, phase, signer, network, nonce, digest, \
               unsigned_bytes, expires_at, tx_hash, closed, projection_state) \
             VALUES (gen_random_uuid(), $1::uuid, $2::uuid, 'ACTIVATE', $3, 'stellar:testnet', $4, \
               '\\x00', '\\x00', now(), $4, true, 'APPLIED')",
        )
        .bind(org)
        .bind(treasury)
        .bind(&signer)
        .bind(format!("0x{}", bare(1)))
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        record_preparation_txs(&pool, &http, &cfg, org, &mut report)
            .await
            .unwrap();
        assert_eq!(
            obs_text(&pool, &c, "SELECT string_agg(result || ':' || height, ',') FROM orb_chain_transaction WHERE org_id = $1::uuid").await,
            "CONFIRMED:900"
        );
        observe_governance_proposals(&pool, &http, &cfg, org, &mut report)
            .await
            .unwrap();
        assert_eq!(
            obs_text(&pool, &c, "SELECT string_agg(result || ':' || height || ':' || fee, ',' ORDER BY result) FROM orb_chain_transaction WHERE org_id = $1::uuid").await,
            "CONFIRMED:900:88,FAILED:900:77"
        );
        assert_eq!(
            obs_text(&pool, &c, "SELECT string_agg(outcome, ',' ORDER BY outcome) FROM orb_outbox_job WHERE org_id = $1::uuid").await,
            "CONFIRMED,FAILED,PENDING,PENDING"
        );
    }

    #[test]
    fn create_delegation_payload_from_the_api_parses() {
        let raw = serde_json::json!({"kind": "CREATE_DELEGATION", "treasury_id": "t", "grant_id": "g",
            "delegation": {"id": "d", "orgId": "o", "treasuryId": "t", "userId": "u", "route": "r",
                "asset": "a", "cap": "1", "expiresAt": "2026-12-30T00:00:00Z", "revoked": false}});
        let parsed: Result<CreateDelegationPayload, _> =
            parse_action_payload(Some(&raw), PrepActionKind::CreateDelegation);
        assert!(parsed.is_ok_and(|p| p.delegation.user_id == "u"));
    }

    #[test]
    fn inbound_burn_binds_amount_treasury_finality_and_emitter() {
        let treasury = orbitra_rail_cctp::message::encode_stellar_strkey(
            StellarAddressKind::Contract,
            &[7; 32],
        );
        let body = orbitra_rail_cctp::message::BurnBody {
            version: 1,
            burn_token: [1; 32],
            mint_recipient: stellar_forwarder_b32().unwrap(),
            amount: 1_000_000,
            message_sender: [2; 32],
            max_fee: 0,
            fee_executed: 0,
            expiration_block: 0,
            hook_data: C1InboundHook::new(&treasury)
                .unwrap()
                .encode()
                .unwrap()
                .to_vec(),
        };
        let message =
            orbitra_rail_cctp::message::encode_v2(&orbitra_rail_cctp::message::CctpV2Message {
                version: 1,
                source_domain: 0,
                destination_domain: STELLAR_TESTNET_DOMAIN,
                nonce: [3; 32],
                sender: [4; 32],
                recipient: [5; 32],
                destination_caller: stellar_forwarder_b32().unwrap(),
                min_finality_threshold: 2000,
                finality_threshold_executed: 2000,
                message_body: body.encode().unwrap(),
                body,
            })
            .unwrap();
        let word = |n: usize| format!("{n:064x}");
        let data = format!(
            "0x{}{}{}",
            word(32),
            word(message.len()),
            hex_encode_lower(&message)
        );
        let receipt = |status: &str, address: &str| {
            json!({"status": status, "blockNumber": "0x10", "logs": [
                {"address": address, "topics": [MESSAGE_SENT_TOPIC], "data": data}]})
        };
        let ok = receipt("0x1", SEPOLIA_TRANSMITTER);
        let check = |r: &Value, fin, gross, t: &str| inbound_burn_message(r, fin, gross, t);
        assert_eq!(
            check(&ok, 16, 1_000_000, &treasury),
            Ok(Some(message.clone()))
        );
        assert_eq!(check(&ok, 15, 1_000_000, &treasury), Ok(None));
        assert_eq!(
            check(
                &receipt("0x0", SEPOLIA_TRANSMITTER),
                16,
                1_000_000,
                &treasury
            ),
            Ok(None)
        );
        assert!(check(&ok, 16, 999_999, &treasury).is_err());
        let other = orbitra_rail_cctp::message::encode_stellar_strkey(
            StellarAddressKind::Contract,
            &[8; 32],
        );
        assert!(check(&ok, 16, 1_000_000, &other).is_err());
        assert!(check(
            &receipt("0x1", SEPOLIA_USDC_ERC20),
            16,
            1_000_000,
            &treasury
        )
        .is_err());
    }
}
