pub mod ingest;
pub mod outbox;
pub mod pg;
pub mod rpc;

pub use ingest::{
    clear_wal, derive_scoped_hash, format_utc_rfc3339, ingest, ingest_pg, load_wal_records,
    provider_message_key, stage_wal_records, IndexerError, IndexerStore, IntentSpec, ObserveEvent,
    ObserveFact, PgExec,
};
pub use outbox::{
    apply, apply_pg, lease, lease_pg, OutboxEffect, OutboxError, BACKOFF_SECONDS,
    LEASE_DURATION_SECS, MAX_ATTEMPTS,
};

use orbitra_rail_common::{Action, DomainError, NetworkId, RouteId};
use std::{path::PathBuf, process::ExitCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OrbitraMode {
    Local,
    Testnet,
}

impl OrbitraMode {
    fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "LOCAL" => Ok(Self::Local),
            "TESTNET" => Ok(Self::Testnet),
            _ => Err(DomainError::Unavailable),
        }
    }
}

fn validate_cli_mode(mode_raw: &str, seed_demo: Option<&str>) -> Result<OrbitraMode, String> {
    let mode = OrbitraMode::parse(mode_raw).map_err(|err| err.to_string())?;
    let demo_enabled =
        seed_demo.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true"));
    match mode {
        OrbitraMode::Local => Ok(mode),
        OrbitraMode::Testnet if demo_enabled => Err(DomainError::Unavailable.to_string()),
        OrbitraMode::Testnet => Ok(mode),
    }
}

mod daemon;

fn run_cli(args: &[String]) -> Result<(), String> {
    let mode_raw = std::env::var("ORBITRA_MODE").unwrap_or_else(|_| "LOCAL".to_owned());
    let seed_demo = std::env::var("ORBITRA_SEED_DEMO").ok();
    let _mode = validate_cli_mode(&mode_raw, seed_demo.as_deref())?;
    if args.is_empty() {
        return Err(DomainError::Unavailable.to_string());
    }
    match args[0].as_str() {
        "lease-pg" => {
            let cid = arg_val(args, "--pg-container")?;
            let db = arg_val(args, "--pg-db")?;
            let org_id = arg_val(args, "--org")?;
            let consumer = arg_val(args, "--consumer")?;
            let now_secs: u64 = arg_val(args, "--now")?
                .parse()
                .map_err(|_| "invalid --now".to_owned())?;
            let pg = PgExec::new(cid, db);
            match lease_pg(&pg, &org_id, &consumer, now_secs).map_err(|e| e.to_string())? {
                Some(leased) => {
                    println!(
                        "LEASED:{}:{}:{}",
                        leased.job.id, leased.job.topic, leased.leased_until
                    );
                }
                None => println!("EMPTY"),
            }
            Ok(())
        }
        "recover-wal" => {
            let wal_path = PathBuf::from(arg_val(args, "--wal")?);
            let lines = load_wal_records(&wal_path).map_err(|e| e.to_string())?;
            if let Some(cid) = opt_arg_val(args, "--pg-container") {
                let db = arg_val(args, "--pg-db")?;
                let pg = PgExec::new(cid, db);
                let now_str = format_utc_rfc3339(1_797_595_200);
                let mut store = IndexerStore::default();
                let mut events = Vec::new();
                for line in &lines {
                    let parts: Vec<&str> = line.split('|').collect();
                    if parts.len() == 6 {
                        let org = parts[0].to_owned();
                        let treasury = parts[1].to_owned();
                        let subject = parts[2].to_owned();
                        let ev_key = parts[3].to_owned();
                        let ev_id = parts[4].to_owned();
                        let amount: u128 = parts[5].parse().unwrap_or(1_000_000);
                        store
                            .register_intent(IntentSpec {
                                org_id: org.clone(),
                                treasury_id: treasury.clone(),
                                intent_id: subject.clone(),
                                route: RouteId::CctpStellarSepoliaUsdcV1,
                                action_kind: Action::ReferenceDeposit,
                                source_asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                                destination_asset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238".to_owned(),
                                source_decimals: 7,
                                destination_decimals: 6,
                                gross: amount,
                                minimum: 99_000,
                                fee_cap: 100_000,
                                beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
                                assisted_funding: false,
                            })
                            .map_err(|e| e.to_string())?;
                        events.push(ObserveEvent {
                            org_id: org,
                            treasury_id: treasury,
                            subject_id: subject,
                            network: NetworkId::StellarTestnet,
                            stream: "wal.events".to_owned(),
                            event_key: ev_key,
                            payload_hash: ev_id.clone(),
                            evidence_id: ev_id,
                            evidence_location: "wal://local".to_owned(),
                            height: 100,
                            block_hash: derive_scoped_hash(b"WAL_BLK", &["100"]),
                            position: 0,
                            cursor: "cursor:100".to_owned(),
                            attempt: 1,
                            effective_at: now_str.clone(),
                            observed_at: now_str.clone(),
                            outbox_topic: Some("observe.source".to_owned()),
                            fact: ObserveFact::OpeningBalance { amount },
                        });
                    }
                }
                if args.iter().any(|a| a == "--crash-after-observe") {
                    stage_wal_records(&wal_path, &lines).map_err(|e| e.to_string())?;
                    return Err("simulated crash between observation and apply".to_owned());
                }
                if !events.is_empty() {
                    let res =
                        ingest_pg(&pg, &mut store, &events, &now_str).map_err(|e| e.to_string())?;
                    if let Some(leased) =
                        lease_pg(&pg, &events[0].org_id, "wal-worker", 1_797_595_200)
                            .map_err(|e| e.to_string())?
                    {
                        let _ = apply_pg(
                            &pg,
                            &mut store,
                            &leased,
                            OutboxEffect::Export {
                                treasury_id: events[0].treasury_id.clone(),
                                evidence_id: events[0].evidence_id.clone(),
                            },
                            1_797_595_201,
                        )
                        .map_err(|e| e.to_string())?;
                    }
                    let msg_k = provider_message_key(b"wal-replay");
                    println!("RECOVERED:{}:{}", res.applied_events, msg_k);
                }
                clear_wal(&wal_path).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "probe-rpc" => {
            let rt = tokio::runtime::Runtime::new().map_err(|e| format!("tokio runtime: {e}"))?;
            let poller = rpc::RpcPoller::new(rpc::RpcPollerConfig::default())?;
            let results = rt.block_on(poller.probe_public_testnets());
            let json_out =
                serde_json::to_string_pretty(&results).map_err(|e| format!("json encode: {e}"))?;
            println!("{json_out}");
            Ok(())
        }
        "lease-sqlx" => {
            let db_url = std::env::var("DATABASE_URL")
                .map_err(|_| "DATABASE_URL is required for lease-sqlx".to_owned())?;
            let trimmed = db_url.trim();
            if trimmed.is_empty() {
                return Err("DATABASE_URL must not be empty".to_owned());
            }
            let org_id = arg_val(args, "--org")?;
            let consumer = arg_val(args, "--consumer")?;
            let now_secs: u64 = match opt_arg_val(args, "--now") {
                Some(v) => v.parse().map_err(|_| "invalid --now".to_owned())?,
                None => std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            };
            let rt = tokio::runtime::Runtime::new().map_err(|e| format!("tokio runtime: {e}"))?;
            rt.block_on(async {
                let pg = pg::PgIndexerStore::connect(trimmed).await?;
                pg.ensure_schema().await?;
                match pg.lease_outbox_sqlx(&org_id, &consumer, now_secs).await? {
                    Some(leased) => {
                        println!(
                            "LEASED:{}:{}:{}",
                            leased.job.id, leased.job.topic, leased.leased_until
                        );
                    }
                    None => println!("EMPTY"),
                }
                Ok::<(), String>(())
            })
        }
        "daemon" => {
            let cfg = daemon::DaemonConfig::from_env_and_args(&args[1..])?;
            let rt = tokio::runtime::Runtime::new()
                .map_err(|e| format!("failed to build tokio runtime: {e}"))?;
            rt.block_on(daemon::run_daemon(&cfg))
        }
        "resolve" => {
            let org_id = arg_val(args, "--org")?;
            let intent_id = arg_val(args, "--intent")?;
            let actor = arg_val(args, "--actor")?;
            let cfg =
                daemon::DaemonConfig::from_env_and_args(&["--org".to_owned(), org_id.clone()])?;
            let rt = tokio::runtime::Runtime::new().map_err(|e| format!("tokio runtime: {e}"))?;
            rt.block_on(async {
                let pg = pg::PgIndexerStore::connect(&cfg.database_url).await?;
                match daemon::resolve::resolve_intent(pg.pool(), &cfg, &org_id, &intent_id, &actor)
                    .await
                    .map_err(|e| format!("{intent_id} left unresolved: {e}"))?
                {
                    daemon::resolve::Resolution::Resolved(status) => {
                        println!("{intent_id} resolved: {status}")
                    }
                    daemon::resolve::Resolution::AlreadyResolved => {
                        println!("{intent_id} was already resolved; nothing written")
                    }
                }
                Ok(())
            })
        }
        "poll-once" => {
            let db_url = std::env::var("DATABASE_URL")
                .map_err(|_| "DATABASE_URL is required for poll-once".to_owned())?;
            let trimmed = db_url.trim();
            if trimmed.is_empty() {
                return Err("DATABASE_URL must not be empty".to_owned());
            }
            let org_id = arg_val(args, "--org")?;
            let rt = tokio::runtime::Runtime::new().map_err(|e| format!("tokio runtime: {e}"))?;
            rt.block_on(async {
                let pg = pg::PgIndexerStore::connect(trimmed).await?;
                pg.ensure_schema().await?;
                let poller = rpc::RpcPoller::new(rpc::RpcPollerConfig::default())?;
                let probes = poller.probe_public_testnets().await;
                let now_secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let updated_at = format_utc_rfc3339(now_secs);
                let mut persisted_height: Option<String> = None;
                let mut checkpoint_hash: Option<String> = None;
                if let Some(soroban) = probes
                    .iter()
                    .find(|p| p.name == "soroban-testnet" && p.reachable)
                {
                    if let Some(seq_str) = soroban
                        .detail
                        .split_whitespace()
                        .find_map(|tok| tok.strip_prefix("ledger="))
                        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                    {
                        let blk_hash = derive_scoped_hash(b"SOROBAN_LEDGER", &[seq_str]);
                        let cp = orbitra_rail_common::IndexerCheckpoint {
                            id: "00000000-0000-4000-8000-000000000901".to_owned(),
                            org_id: org_id.clone(),
                            network: NetworkId::StellarTestnet,
                            stream: "soroban:events".to_owned(),
                            height: seq_str.to_owned(),
                            block_hash: blk_hash.clone(),
                            cursor: format!("{seq_str}-0"),
                            updated_at: updated_at.clone(),
                        };
                        pg.upsert_checkpoint_sqlx(&cp).await?;
                        persisted_height = Some(seq_str.to_owned());
                        checkpoint_hash = Some(blk_hash);
                    }
                }
                let out = serde_json::json!({
                    "orgId": org_id,
                    "updatedAt": updated_at,
                    "persistedHeight": persisted_height,
                    "checkpointHash": checkpoint_hash,
                    "probes": probes,
                });
                let json_out =
                    serde_json::to_string_pretty(&out).map_err(|e| format!("json encode: {e}"))?;
                println!("{json_out}");
                Ok::<(), String>(())
            })
        }
        _ => Err(DomainError::Unavailable.to_string()),
    }
}

fn opt_arg_val(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn arg_val(args: &[String], flag: &str) -> Result<String, String> {
    opt_arg_val(args, flag).ok_or_else(|| format!("missing flag {flag}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run_cli(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbitra_rail_common::Outcome;

    const ORG: &str = "11111111-1111-4111-8111-111111111111";
    const TREASURY: &str = "11111111-1111-4111-8111-100000000001";
    const INTENT: &str = "11111111-1111-4111-8111-500000000001";

    fn sample_spec() -> IntentSpec {
        IntentSpec {
            org_id: ORG.to_owned(),
            treasury_id: TREASURY.to_owned(),
            intent_id: INTENT.to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            action_kind: Action::ReferenceDeposit,
            source_asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            destination_asset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238".to_owned(),
            source_decimals: 7,
            destination_decimals: 6,
            gross: 10_000_000,
            minimum: 990_000,
            fee_cap: 100_000,
            beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
            assisted_funding: false,
        }
    }

    #[test]
    fn outbox_backoff_dead_letter_and_broadcast_rejection() {
        let mut store = IndexerStore::default();
        store.register_intent(sample_spec()).unwrap();
        let ev_id = derive_scoped_hash(b"EV", &["1"]);
        let ev_key = provider_message_key(b"msg-1");
        let blk = derive_scoped_hash(b"BLK", &["1"]);
        let event = ObserveEvent {
            org_id: ORG.to_owned(),
            treasury_id: TREASURY.to_owned(),
            subject_id: INTENT.to_owned(),
            network: NetworkId::StellarTestnet,
            stream: "soroban.events".to_owned(),
            event_key: ev_key,
            payload_hash: ev_id.clone(),
            evidence_id: ev_id.clone(),
            evidence_location: "ev://1".to_owned(),
            height: 10,
            block_hash: blk,
            position: 0,
            cursor: "cur:10".to_owned(),
            attempt: 0,
            effective_at: "2026-12-18T12:00:00Z".to_owned(),
            observed_at: "2026-12-18T12:00:00Z".to_owned(),
            outbox_topic: Some("observe.source".to_owned()),
            fact: ObserveFact::ProposalDraft,
        };
        let res = ingest(&mut store, &[event], "2026-12-18T12:00:00Z").unwrap();
        assert_eq!(res.outbox_jobs_enqueued, 1);

        // Broadcast topic is rejected cleanly
        let mut bad = store.clone();
        bad.outbox_jobs[0].topic = "broadcast.tx".to_owned();
        assert!(matches!(
            lease(&mut bad, ORG, "c1", 1_797_595_200),
            Err(OutboxError::BroadcastForbidden(_))
        ));

        // Verify backoff delays 2, 4, 8, 16, 30, 60, 120s and attempt 8 -> FAILED
        let mut t = 1_797_595_200u64;
        for (idx, expected_delay) in BACKOFF_SECONDS.iter().enumerate() {
            let leased = lease(&mut store, ORG, "c1", t)
                .unwrap()
                .expect("job must be leased");
            assert_eq!(leased.leased_until, t + LEASE_DURATION_SECS);

            // Second consumer cannot lease same active job
            assert!(lease(&mut store, ORG, "c2", t + 5).unwrap().is_none());

            // Stale lease cannot complete/fail if lease changed
            let mut wrong_lease = leased.clone();
            wrong_lease.leased_until += 1;
            assert_eq!(
                apply(
                    &mut store,
                    &wrong_lease,
                    OutboxEffect::Export {
                        treasury_id: TREASURY.to_owned(),
                        evidence_id: ev_id.clone(),
                    },
                    t + 1,
                ),
                Err(OutboxError::LeaseMismatch)
            );

            let fail_res = apply(
                &mut store,
                &leased,
                OutboxEffect::Fail {
                    treasury_id: TREASURY.to_owned(),
                    evidence_id: ev_id.clone(),
                    reason: format!("transient-{idx}"),
                },
                t,
            )
            .unwrap();
            assert_eq!(fail_res.outcome, Outcome::Pending);
            assert_eq!(fail_res.attempts, (idx + 1) as u32);
            assert!(!fail_res.dead_lettered);
            assert_eq!(fail_res.due_at, format_utc_rfc3339(t + expected_delay));
            assert!(lease(&mut store, ORG, "c1", t + expected_delay - 1)
                .unwrap()
                .is_none());
            t += expected_delay;
        }

        let leased8 = lease(&mut store, ORG, "c2", t).unwrap().unwrap();
        let dead = apply(
            &mut store,
            &leased8,
            OutboxEffect::Fail {
                treasury_id: TREASURY.to_owned(),
                evidence_id: ev_id,
                reason: "permanent".to_owned(),
            },
            t,
        )
        .unwrap();
        assert_eq!(dead.outcome, Outcome::Failed);
        assert_eq!(dead.attempts, MAX_ATTEMPTS);
        assert!(dead.dead_lettered);
        assert_eq!(store.alerts.len(), 1);
    }

    #[test]
    fn bare_cli_fails_closed() {
        assert!(run_cli(&[]).is_err());
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;

    #[test]
    fn indexer_mode_allows_local_and_testnet_and_fails_closed_otherwise() {
        assert_eq!(validate_cli_mode("LOCAL", None), Ok(OrbitraMode::Local));
        assert_eq!(
            validate_cli_mode("LOCAL", Some("1")),
            Ok(OrbitraMode::Local)
        );
        assert_eq!(validate_cli_mode("TESTNET", None), Ok(OrbitraMode::Testnet));
        assert_eq!(
            validate_cli_mode("TESTNET", Some("0")),
            Ok(OrbitraMode::Testnet)
        );
        assert_eq!(
            validate_cli_mode("TESTNET", Some("1")),
            Err(DomainError::Unavailable.to_string())
        );
        assert_eq!(
            validate_cli_mode("MAINNET", None),
            Err(DomainError::Unavailable.to_string())
        );
        assert_eq!(
            validate_cli_mode("", None),
            Err(DomainError::Unavailable.to_string())
        );
    }
}
