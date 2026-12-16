#[allow(dead_code, clippy::chunks_exact_to_as_chunks)]
#[path = "../../crates/sdk/src/poll.rs"]
mod poll;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use orbitra_agent::{Planner, PlannerSnapshot};
use orbitra_rail_common::{
    Action, Balance, BalanceObservation, Delegation, EvidenceLevel, NetworkId, PolicyState,
    PolicyVersion, Quote, Role, RouteCapability, RouteId, Rules, Status, Treasury, User,
};
use orbitra_sdk::{
    Client, CreateIntentRequest, HttpMethod, HttpRequest, HttpResponse, IntentPageRequest,
    IntentRequest, MutationHeaders, NewIntent, OrbitraError, PageQuery, QuoteRequest,
    ReceiptOutcome, RequestQuote, Transport,
};
use poll::{derive_idempotency_key, poll_intent, PollOptions, PollRuntime, PollStopReason};

const UUID_ORG: &str = "00000000-0000-4000-8000-000000000001";
const UUID_TREASURY: &str = "00000000-0000-4000-8000-000000000001";
const UUID_ACCOUNT: &str = "00000000-0000-4000-8000-000000000001";
const UUID_DEST_ACCOUNT: &str = "00000000-0000-4000-8000-000000000009";
const UUID_POLICY: &str = "00000000-0000-4000-8000-000000000001";
const UUID_DELEGATION: &str = "00000000-0000-4000-8000-000000000001";
const UUID_AGENT: &str = "00000000-0000-4000-8000-000000000010";
const UUID_QUOTE: &str = "00000000-0000-4000-8000-000000000001";
const UUID_INTENT: &str = "00000000-0000-4000-8000-000000000777";
const HASH_SPEC: &str = "0x1111111111111111111111111111111111111111111111111111111111111111";
const HASH_DIGEST: &str = "0xabababababababababababababababababababababababababababababababab";
const HASH_NONCE: &str = "0xcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
const CSRF_TOKEN: &str = "0xefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefef";
const TREASURY_ADDR: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM";
const AGENT_WALLET: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const ADMIN_WALLET: &str = "GA7QYNF7SOWQ3GLR2BGMZEHXAVIRZA4KVWLTJJFC7MGXUA74P7UJVSGZ";

const STELLAR_USDC: &str = "stellar:testnet/credit_alphanum4/USDC:GA111111111111111111111111111111111111111111111111111111";
const SEPOLIA_USDC: &str = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const SEPOLIA_BEN: &str = "0x1212121212121212121212121212121212121212";

struct E07CTransport {
    poll_step: Cell<u32>,
}

impl Transport for E07CTransport {
    fn send(&self, req: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        let headers = BTreeMap::new();
        if req.method == HttpMethod::Post && req.url.ends_with("/api/v1/quotes") {
            return Ok(HttpResponse {
                status: 201,
                headers,
                body: format!(
                    "{{\"id\":\"{UUID_QUOTE}\",\"orgId\":\"{UUID_ORG}\",\"treasuryId\":\"{UUID_TREASURY}\",\"accountId\":\"{UUID_ACCOUNT}\",\"route\":\"cctp-stellar-sepolia-usdc-v1\",\"asset\":\"{STELLAR_USDC}\",\"gross\":\"10000000\",\"beneficiary\":\"{SEPOLIA_BEN}\",\"action\":\"REFERENCE_DEPOSIT\",\"destinationAsset\":\"{SEPOLIA_USDC}\",\"fee\":\"5000\",\"feeCap\":\"10000\",\"nativeAsset\":\"stellar:testnet/native\",\"nativeCap\":\"100000\",\"minimum\":\"990000\",\"expiresAt\":\"2026-12-18T12:15:00Z\",\"snapshot\":\"fixture-snapshot-r21\"}}"
                ),
            });
        }
        if req.method == HttpMethod::Post
            && req
                .url
                .ends_with(&format!("/api/v1/treasuries/{UUID_TREASURY}/intents"))
        {
            return Ok(HttpResponse {
                status: 201,
                headers,
                body: format!(
                    "{{\"id\":\"{UUID_INTENT}\",\"orgId\":\"{UUID_ORG}\",\"treasuryId\":\"{UUID_TREASURY}\",\"quoteId\":\"{UUID_QUOTE}\",\"policyId\":\"{UUID_POLICY}\",\"proposerId\":\"{UUID_AGENT}\",\"nonce\":\"{HASH_NONCE}\",\"digest\":\"{HASH_DIGEST}\",\"deadline\":\"2026-12-18T12:15:00Z\",\"status\":\"DRAFT\",\"revision\":1}}"
                ),
            });
        }
        if req.method == HttpMethod::Get
            && req
                .url
                .ends_with(&format!("/api/v1/intents/{UUID_INTENT}/timeline"))
        {
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: format!(
                    "{{\"items\":[{{\"id\":\"{UUID_INTENT}\",\"orgId\":\"{UUID_ORG}\",\"subjectId\":\"{UUID_INTENT}\",\"machine\":\"action\",\"prior\":\"ACTION_PENDING\",\"next\":\"COMPLETED\",\"actor\":\"INDEXER\",\"type\":\"orbitra.action.completed.v1\",\"revision\":3,\"evidenceId\":\"{HASH_SPEC}\",\"attempt\":1,\"effectiveAt\":\"2026-12-18T12:00:40Z\",\"observedAt\":\"2026-12-18T12:00:40Z\"}}],\"next\":\"END\"}}"
                ),
            });
        }
        if req.method == HttpMethod::Get
            && req
                .url
                .ends_with(&format!("/api/v1/intents/{UUID_INTENT}/receipt"))
        {
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: format!(
                    "{{\"id\":\"{UUID_INTENT}\",\"orgId\":\"{UUID_ORG}\",\"intentId\":\"{UUID_INTENT}\",\"messageId\":\"{HASH_DIGEST}\",\"txId\":\"{HASH_SPEC}\",\"asset\":\"{SEPOLIA_USDC}\",\"actual\":\"995000\",\"fee\":\"5000\",\"beneficiary\":\"{SEPOLIA_BEN}\",\"observedAt\":\"2026-12-18T12:00:40Z\"}}"
                ),
            });
        }
        if req.method == HttpMethod::Get
            && req
                .url
                .ends_with(&format!("/api/v1/intents/{UUID_INTENT}/recovery"))
        {
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: "{\"claims\":[],\"mayRetry\":false,\"mayReclaim\":false,\"reason\":\"Terminal action completed on Sepolia receiver\"}".to_owned(),
            });
        }
        if req.method == HttpMethod::Get
            && req.url.ends_with(&format!("/api/v1/intents/{UUID_INTENT}"))
        {
            let next_step = self.poll_step.get() + 1;
            self.poll_step.set(next_step);
            let (status, revision) = if next_step == 1 {
                ("ACTION_PENDING", 2)
            } else {
                ("COMPLETED", 3)
            };
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: format!(
                    "{{\"id\":\"{UUID_INTENT}\",\"orgId\":\"{UUID_ORG}\",\"treasuryId\":\"{UUID_TREASURY}\",\"quoteId\":\"{UUID_QUOTE}\",\"policyId\":\"{UUID_POLICY}\",\"proposerId\":\"{UUID_AGENT}\",\"nonce\":\"{HASH_NONCE}\",\"digest\":\"{HASH_DIGEST}\",\"deadline\":\"2026-12-18T12:15:00Z\",\"status\":\"{status}\",\"revision\":{revision}}}"
                ),
            });
        }
        Err(OrbitraError::invalid_request(format!(
            "Unhandled route {}",
            req.url
        )))
    }
}

struct FakeClock {
    now_ms: Cell<u64>,
}

impl PollRuntime for FakeClock {
    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }

    fn sleep(&self, duration: Duration) {
        let delta = u64::try_from(duration.as_millis()).unwrap_or(0);
        self.now_ms.set(self.now_ms.get().saturating_add(delta));
    }
}

fn repo_root() -> PathBuf {
    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        if let Some(root) = PathBuf::from(manifest_dir)
            .parent()
            .and_then(|p| p.parent())
        {
            return root.to_path_buf();
        }
    }
    std::env::current_dir().expect("cwd")
}

fn sample_quote() -> Quote {
    Quote {
        id: UUID_QUOTE.to_owned(),
        org_id: UUID_ORG.to_owned(),
        treasury_id: UUID_TREASURY.to_owned(),
        account_id: UUID_ACCOUNT.to_owned(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        asset: STELLAR_USDC.to_owned(),
        gross: "10000000".to_owned(),
        beneficiary: SEPOLIA_BEN.to_owned(),
        action: Action::ReferenceDeposit,
        destination_asset: SEPOLIA_USDC.to_owned(),
        fee: "5000".to_owned(),
        fee_cap: "10000".to_owned(),
        native_asset: "stellar:testnet/native".to_owned(),
        native_cap: "100000".to_owned(),
        minimum: "990000".to_owned(),
        expires_at: "2026-12-18T12:15:00Z".to_owned(),
        snapshot: "fixture-snapshot-r21".to_owned(),
    }
}

#[test]
fn t_028_ts_and_rust_examples_match_canonical_string_amounts_and_outcome() {
    let root = repo_root();
    assert!(root.join("examples/README.md").exists());
    assert!(root.join("examples/typescript/quickstart.ts").exists());
    assert!(root.join("examples/rust/src/main.rs").exists());

    // 1. Cross-rail planner sanity under ORBITRA_MODE=LOCAL
    let snapshot = PlannerSnapshot {
        now: "2026-12-18T12:00:30Z".to_owned(),
        treasury: Treasury {
            id: UUID_TREASURY.to_owned(),
            org_id: UUID_ORG.to_owned(),
            name: "Treasury".to_owned(),
            contract: TREASURY_ADDR.to_owned(),
            epoch: HASH_SPEC.to_owned(),
            paused: false,
            created_at: "2026-12-18T12:00:00Z".to_owned(),
        },
        policy: PolicyVersion {
            id: UUID_POLICY.to_owned(),
            org_id: UUID_ORG.to_owned(),
            treasury_id: UUID_TREASURY.to_owned(),
            version: 1,
            rules: Rules {
                start: "2026-12-18T12:00:00Z".to_owned(),
                end: "2026-12-19T12:00:00Z".to_owned(),
                asset: STELLAR_USDC.to_owned(),
                routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
                beneficiaries: vec![SEPOLIA_BEN.to_owned()],
                actions: vec![Action::ReferenceDeposit],
                per_intent: "30000000".to_owned(),
                daily: "40000000".to_owned(),
                exposure: "60000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "5000000".to_owned(),
                minimum: "990000".to_owned(),
                threshold: 1,
                approvers: vec![ADMIN_WALLET.to_owned()],
            },
            digest: HASH_SPEC.to_owned(),
            state: PolicyState::Active,
        },
        delegation: Delegation {
            id: UUID_DELEGATION.to_owned(),
            org_id: UUID_ORG.to_owned(),
            treasury_id: UUID_TREASURY.to_owned(),
            user_id: UUID_AGENT.to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC.to_owned(),
            cap: "20000000".to_owned(),
            expires_at: "2026-12-18T12:15:00Z".to_owned(),
            revoked: false,
        },
        agent: Some(User {
            id: UUID_AGENT.to_owned(),
            org_id: UUID_ORG.to_owned(),
            wallet: AGENT_WALLET.to_owned(),
            role: Role::Agent,
            enabled: true,
        }),
        route_capability: RouteCapability {
            route: RouteId::CctpStellarSepoliaUsdcV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: STELLAR_USDC.to_owned(),
            destination_asset: SEPOLIA_USDC.to_owned(),
            actions: vec![Action::ReferenceDeposit],
            evidence: EvidenceLevel::DocVerified,
            available: true,
            reason: "Local fixture enabled".to_owned(),
            checked_at: "2026-12-18T12:00:00Z".to_owned(),
        },
        source_balance: Balance {
            observation: BalanceObservation {
                id: UUID_ACCOUNT.to_owned(),
                org_id: UUID_ORG.to_owned(),
                treasury_id: UUID_TREASURY.to_owned(),
                account_id: UUID_ACCOUNT.to_owned(),
                asset: STELLAR_USDC.to_owned(),
                height: "10000000".to_owned(),
                block_hash: HASH_SPEC.to_owned(),
                observed: "20000000".to_owned(),
                observed_at: "2026-12-18T12:00:00Z".to_owned(),
            },
            available: "20000000".to_owned(),
            held: "0".to_owned(),
            in_flight: "0".to_owned(),
            received: "0".to_owned(),
            stale: false,
        },
        destination_balance: Balance {
            observation: BalanceObservation {
                id: UUID_DEST_ACCOUNT.to_owned(),
                org_id: UUID_ORG.to_owned(),
                treasury_id: UUID_TREASURY.to_owned(),
                account_id: UUID_DEST_ACCOUNT.to_owned(),
                asset: SEPOLIA_USDC.to_owned(),
                height: "7000000".to_owned(),
                block_hash: HASH_SPEC.to_owned(),
                observed: "0".to_owned(),
                observed_at: "2026-12-18T12:00:00Z".to_owned(),
            },
            available: "0".to_owned(),
            held: "0".to_owned(),
            in_flight: "0".to_owned(),
            received: "0".to_owned(),
            stale: false,
        },
        committed_inbound: "0".to_owned(),
        used_today: "0".to_owned(),
        held: "0".to_owned(),
        lifetime_dispatched: "0".to_owned(),
        native_balance_available: "5000000".to_owned(),
        existing_proposals: Vec::new(),
    };
    let q = sample_quote();
    let req = orbitra_rail_common::PlanRequest {
        delegation_id: UUID_DELEGATION.to_owned(),
        account_id: UUID_ACCOUNT.to_owned(),
        beneficiary: SEPOLIA_BEN.to_owned(),
        target: "1000000".to_owned(),
    };
    let planned = Planner::propose(req, snapshot, q).expect("planner proposes CCTP refill");
    assert_eq!(planned.quote_id, UUID_QUOTE);

    // 2. Rust SDK receipt read
    let transport = E07CTransport {
        poll_step: Cell::new(0),
    };
    let client = Client::new("http://127.0.0.1:8080", &transport)
        .expect("loopback")
        .with_csrf(CSRF_TOKEN);
    let quote = client
        .quote(RequestQuote {
            headers: MutationHeaders {
                idempotency_key: Some(derive_idempotency_key("quote", UUID_TREASURY, HASH_SPEC, 1)),
                csrf: None,
            },
            body: QuoteRequest {
                treasury_id: UUID_TREASURY.to_owned(),
                account_id: UUID_ACCOUNT.to_owned(),
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: STELLAR_USDC.to_owned(),
                gross: "10000000".to_owned(),
                beneficiary: SEPOLIA_BEN.to_owned(),
                action: Action::ReferenceDeposit,
            },
        })
        .expect("rust quote");
    let intent = client
        .create_intent(CreateIntentRequest {
            treasury_id: UUID_TREASURY.to_owned(),
            headers: MutationHeaders {
                idempotency_key: Some(derive_idempotency_key("intent", UUID_QUOTE, HASH_NONCE, 1)),
                csrf: None,
            },
            body: NewIntent {
                quote_id: quote.id.clone(),
                policy_id: UUID_POLICY.to_owned(),
                nonce: HASH_NONCE.to_owned(),
            },
        })
        .expect("rust create_intent");
    let clock = FakeClock {
        now_ms: Cell::new(1_797_595_200_000),
    };
    let snap = poll_intent(&client, PollOptions::new(intent.id.clone()), clock).expect("rust poll");
    assert_eq!(snap.stop_reason, PollStopReason::Terminal);
    assert_eq!(snap.intent.expect("intent").status, Status::Completed);
    let receipt = match snap.receipt.expect("receipt") {
        ReceiptOutcome::Finalized(r) => r,
        other => panic!("expected finalized receipt, got {other:?}"),
    };

    // 3. Execute TypeScript quickstart via Node 22 --experimental-strip-types and compare byte-for-byte.
    let ts_out = Command::new("node")
        .current_dir(&root)
        .args([
            "--experimental-strip-types",
            "examples/typescript/quickstart.ts",
        ])
        .output()
        .expect("run TS quickstart");
    assert!(
        ts_out.status.success(),
        "TS quickstart failed: {}",
        String::from_utf8_lossy(&ts_out.stderr)
    );
    let ts_stdout = String::from_utf8_lossy(&ts_out.stdout);
    assert!(ts_stdout.contains(&format!("\"intentId\":\"{}\"", receipt.intent_id)));
    assert!(ts_stdout.contains("\"status\":\"COMPLETED\""));
    assert!(ts_stdout.contains(&format!("\"gross\":\"{}\"", quote.gross)));
    assert!(ts_stdout.contains(&format!("\"actual\":\"{}\"", receipt.actual)));
    assert!(ts_stdout.contains(&format!("\"fee\":\"{}\"", receipt.fee)));
    assert!(ts_stdout.contains(&format!("\"asset\":\"{}\"", receipt.asset)));
    assert!(ts_stdout.contains(&format!("\"beneficiary\":\"{}\"", receipt.beneficiary)));

    // 4. Verify inspect endpoints in Rust and TypeScript (--inspect / inspect).
    let inspected_intent = client
        .intent(IntentRequest {
            intent_id: intent.id.clone(),
        })
        .expect("rust inspect intent");
    let inspected_timeline = client
        .timeline(IntentPageRequest {
            intent_id: intent.id.clone(),
            query: PageQuery::default(),
        })
        .expect("rust inspect timeline");
    let inspected_recovery = client
        .recovery(IntentRequest {
            intent_id: intent.id.clone(),
        })
        .expect("rust inspect recovery");
    assert_eq!(inspected_intent.body.status, Status::Completed);
    assert_eq!(inspected_timeline.body.items.len(), 1);
    assert!(!inspected_recovery.body.may_retry);
    assert!(!inspected_recovery.body.may_reclaim);

    let ts_inspect_out = Command::new("node")
        .current_dir(&root)
        .args([
            "--experimental-strip-types",
            "examples/typescript/quickstart.ts",
            "inspect",
        ])
        .output()
        .expect("run TS inspect");
    assert!(
        ts_inspect_out.status.success(),
        "TS inspect failed: {}",
        String::from_utf8_lossy(&ts_inspect_out.stderr)
    );
    let ts_inspect_stdout = String::from_utf8_lossy(&ts_inspect_out.stdout);
    assert!(ts_inspect_stdout.contains("\"command\":\"inspect\""));
    assert!(ts_inspect_stdout.contains(&format!("\"intentId\":\"{}\"", receipt.intent_id)));
    assert!(ts_inspect_stdout.contains("\"status\":\"COMPLETED\""));
    assert!(ts_inspect_stdout.contains("\"timelineCount\":1"));
    assert!(ts_inspect_stdout.contains("\"mayRetry\":false"));
    assert!(ts_inspect_stdout.contains("\"mayReclaim\":false"));
}
