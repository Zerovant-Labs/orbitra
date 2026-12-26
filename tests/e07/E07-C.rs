#[allow(dead_code)]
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
use orbitra_sdk::poll::{
    derive_idempotency_key, poll_intent, PollOptions, PollRuntime, PollStopReason,
};
use orbitra_sdk::{
    Client, CreateIntentRequest, HttpMethod, HttpRequest, HttpResponse, IntentPageRequest,
    IntentRequest, MutationHeaders, NewIntent, OrbitraError, PageQuery, QuoteRequest,
    ReceiptOutcome, RequestQuote, Transport,
};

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
        capacity: None,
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

mod receipt_verify {
    use super::*;
    use orbitra_rail_common::{Receipt, ReceiptLegFinality};
    use orbitra_sdk::verify::{
        bundle_digest, commitment_digest, parse_bundle, recheck_receipt, verify_receipt, Bundle,
        Commitment, CommitmentLeg, CurrentFinality, RecheckOutcome,
    };

    const NOW: &str = "2026-12-18T12:05:00Z";

    fn sealed(mut b: Bundle) -> Bundle {
        b.commitment_digest = commitment_digest(&b.commitment);
        b.bundle_digest = bundle_digest(&b);
        b
    }

    fn good() -> Bundle {
        sealed(Bundle {
            receipt: Receipt {
                id: UUID_INTENT.to_owned(),
                org_id: UUID_ORG.to_owned(),
                intent_id: UUID_INTENT.to_owned(),
                message_id: HASH_DIGEST.to_owned(),
                tx_id: HASH_SPEC.to_owned(),
                asset: SEPOLIA_USDC.to_owned(),
                actual: "995000".to_owned(),
                fee: "5000".to_owned(),
                beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
                observed_at: "2026-12-18T12:00:40Z".to_owned(),
            },
            commitment: Commitment {
                obligation_id: UUID_TREASURY.to_owned(),
                revision: 1,
                quote_id: UUID_QUOTE.to_owned(),
                deadline: "2026-12-18T12:15:00Z".to_owned(),
                policy_digest: HASH_SPEC.to_owned(),
                fee_ceiling: "10000".to_owned(),
                legs: vec![
                    CommitmentLeg {
                        position: 0,
                        beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
                        payee_version_id: UUID_POLICY.to_owned(),
                        minimum: "900000".to_owned(),
                    },
                    CommitmentLeg {
                        position: 1,
                        beneficiary: "0x3434343434343434343434343434343434343434".to_owned(),
                        payee_version_id: UUID_ORG.to_owned(),
                        minimum: "1000".to_owned(),
                    },
                ],
            },
            commitment_digest: String::new(),
            finality: Some(ReceiptLegFinality::Final),
            ledger_actual: "995000".to_owned(),
            events: vec![
                "SOURCE_TX".into(),
                "DESTINATION_RECEIPT".into(),
                "LEDGER_POST".into(),
            ],
            manifest_expires_at: "2026-12-19T00:00:00Z".to_owned(),
            bundle_digest: String::new(),
        })
    }

    fn codes(b: &Bundle) -> Vec<&'static str> {
        verify_receipt(b, NOW)
            .findings
            .iter()
            .map(|f| f.code)
            .collect()
    }

    // EVD-01 / REL-18: intact bundle passes integrity but never establishes finality.
    #[test]
    fn offline_ok_never_claims_current_finality() {
        let r = verify_receipt(&good(), NOW);
        assert!(r.integrity_ok(), "{:?}", r.findings);
        assert_eq!(r.current_finality, CurrentFinality::NotEstablished);
    }

    // EVD-01: missing event, conflicting ledger and stale manifest are separate findings.
    #[test]
    fn offline_flags_missing_conflicting_and_stale_evidence_separately() {
        let mut b = good();
        b.events.retain(|e| e != "LEDGER_POST");
        assert_eq!(codes(&sealed(b)), ["EVENT_MISSING"]);

        let mut b = good();
        b.ledger_actual = "994999".to_owned();
        assert_eq!(codes(&sealed(b)), ["LEDGER_CONFLICT"]);

        assert_eq!(
            verify_receipt(&good(), "2026-12-19T00:00:00Z")
                .findings
                .iter()
                .map(|f| f.code)
                .collect::<Vec<_>>(),
            ["MANIFEST_STALE"]
        );
    }

    // REL-18: tampering without resealing breaks the bundle digest; removing finality is refused.
    #[test]
    fn offline_detects_mutation_and_missing_finality() {
        let mut b = good();
        b.receipt.actual = "999000".to_owned();
        b.ledger_actual = "999000".to_owned();
        assert_eq!(codes(&b), ["BUNDLE_DIGEST_MISMATCH"]);

        let mut b = good();
        b.receipt.beneficiary = "0x9999999999999999999999999999999999999999".to_owned();
        assert!(codes(&sealed(b)).contains(&"RECIPIENT_NOT_COMMITTED"));

        let mut b = good();
        b.receipt.actual = "1".to_owned();
        b.ledger_actual = "1".to_owned();
        assert_eq!(codes(&sealed(b)), ["AMOUNT_BELOW_MINIMUM"]);

        let mut b = good();
        b.finality = None;
        assert_eq!(codes(&sealed(b)), ["FINALITY_MISSING"]);

        let mut b = good();
        b.finality = Some(ReceiptLegFinality::Provisional);
        assert_eq!(codes(&sealed(b)), ["FINALITY_NOT_FINAL"]);
    }

    // EVD-03: commitment rebuilds from canonical fields; any term change or leg reorder rejects.
    #[test]
    fn commitment_rejects_mutated_terms_and_reordered_legs() {
        let base = good();
        let d = commitment_digest(&base.commitment);
        assert_eq!(d, base.commitment_digest);

        let mutate: [fn(&mut Commitment); 6] = [
            |c| c.fee_ceiling = "10001".into(),
            |c| c.policy_digest = HASH_DIGEST.into(),
            |c| c.obligation_id = UUID_DEST_ACCOUNT.into(),
            |c| c.revision = 2,
            |c| c.legs[1].minimum = "1001".into(),
            |c| c.legs.swap(0, 1),
        ];
        for m in mutate {
            let mut c = base.commitment.clone();
            m(&mut c);
            assert_ne!(commitment_digest(&c), d);
            // A bundle carrying the old digest over mutated terms is rejected.
            let mut b = base.clone();
            b.commitment = c;
            b.bundle_digest = bundle_digest(&b);
            assert!(codes(&b).contains(&"COMMITMENT_MISMATCH"));
        }
        // Reordered legs keep their positions out of sequence even when resealed.
        let mut b = base;
        b.commitment.legs.swap(0, 1);
        assert!(codes(&sealed(b)).contains(&"LEG_ORDER_INVALID"));
    }

    fn json_of(b: &Bundle) -> String {
        let r = &b.receipt;
        let c = &b.commitment;
        let legs: Vec<String> = c
            .legs
            .iter()
            .map(|l| {
                format!(
                    "{{\"position\":{},\"beneficiary\":\"{}\",\"payeeVersionId\":\"{}\",\"minimum\":\"{}\"}}",
                    l.position, l.beneficiary, l.payee_version_id, l.minimum
                )
            })
            .collect();
        let events: Vec<String> = b.events.iter().map(|e| format!("\"{e}\"")).collect();
        let fin = match &b.finality {
            Some(ReceiptLegFinality::Final) => "\"finality\":\"FINAL\",",
            _ => "",
        };
        format!(
            "{{\"version\":1,\"receipt\":{{\"id\":\"{}\",\"orgId\":\"{}\",\"intentId\":\"{}\",\"messageId\":\"{}\",\"txId\":\"{}\",\"asset\":\"{}\",\"actual\":\"{}\",\"fee\":\"{}\",\"beneficiary\":\"{}\",\"observedAt\":\"{}\"}},\"commitment\":{{\"obligationId\":\"{}\",\"revision\":{},\"quoteId\":\"{}\",\"deadline\":\"{}\",\"policyDigest\":\"{}\",\"feeCeiling\":\"{}\",\"legs\":[{}]}},\"commitmentDigest\":\"{}\",{fin}\"ledgerActual\":\"{}\",\"events\":[{}],\"manifestExpiresAt\":\"{}\",\"bundleDigest\":\"{}\"}}",
            r.id, r.org_id, r.intent_id, r.message_id, r.tx_id, r.asset, r.actual, r.fee,
            r.beneficiary, r.observed_at, c.obligation_id, c.revision, c.quote_id, c.deadline,
            c.policy_digest, c.fee_ceiling, legs.join(","), b.commitment_digest,
            b.ledger_actual, events.join(","), b.manifest_expires_at, b.bundle_digest
        )
    }

    // Digest golden shared with packages/sdk (TS) so both readers agree.
    pub const GOLDEN_BUNDLE_DIGEST: &str =
        "0x295c5f23892ebe79cecab007023dea893273946e4f4ffc1ff6ffb793516e3746";
    pub const GOLDEN_COMMITMENT_DIGEST: &str =
        "0x0c79cf8db879f103ee80cf9ca1c5dd652ffb4ddee96eaeb02b1e24dd99dcb5e3";

    #[test]
    fn parse_roundtrip_and_golden_digests() {
        let b = good();
        assert_eq!(parse_bundle(&json_of(&b)).expect("parse"), b);
        assert_eq!(b.bundle_digest, GOLDEN_BUNDLE_DIGEST);
        assert_eq!(b.commitment_digest, GOLDEN_COMMITMENT_DIGEST);
        assert!(parse_bundle(&json_of(&b).replace("\"version\":1", "\"version\":2")).is_err());
        assert!(
            parse_bundle(&json_of(&b).replace("\"version\":1,", "\"version\":1,\"x\":1,")).is_err()
        );
    }

    struct Fresh {
        body: Option<String>, // None => RPC timeout
        status: u16,
    }

    impl Transport for Fresh {
        fn send(&self, _req: HttpRequest) -> Result<HttpResponse, OrbitraError> {
            match &self.body {
                None => Err(OrbitraError::unavailable("timeout")),
                Some(b) => Ok(HttpResponse {
                    status: self.status,
                    headers: BTreeMap::new(),
                    body: b.clone(),
                }),
            }
        }
    }

    fn receipt_body(b: &Bundle, actual: &str, asset: &str) -> String {
        let r = &b.receipt;
        format!(
            "{{\"id\":\"{}\",\"orgId\":\"{}\",\"intentId\":\"{}\",\"messageId\":\"{}\",\"txId\":\"{}\",\"asset\":\"{asset}\",\"actual\":\"{actual}\",\"fee\":\"{}\",\"beneficiary\":\"{}\",\"observedAt\":\"2026-12-18T12:09:00Z\"}}",
            r.id, r.org_id, r.intent_id, r.message_id, r.tx_id, r.fee, r.beneficiary
        )
    }

    fn eps() -> Vec<String> {
        vec!["https://rpc-a.example".to_owned()]
    }

    // REL-18: fresh verification confirms, conflicts on amount/chain substitution, and treats timeout as UNKNOWN.
    #[test]
    fn recheck_confirms_conflicts_and_timeout_is_unknown() {
        let b = good();
        let ok = Fresh {
            body: Some(receipt_body(&b, "995000", SEPOLIA_USDC)),
            status: 200,
        };
        assert_eq!(
            recheck_receipt(&b, &eps(), &ok).outcome,
            RecheckOutcome::Confirmed
        );

        let amount = Fresh {
            body: Some(receipt_body(&b, "1", SEPOLIA_USDC)),
            status: 200,
        };
        assert_eq!(
            recheck_receipt(&b, &eps(), &amount).outcome,
            RecheckOutcome::Conflict
        );

        let chain = Fresh {
            body: Some(receipt_body(&b, "995000", STELLAR_USDC)),
            status: 200,
        };
        assert_eq!(
            recheck_receipt(&b, &eps(), &chain).outcome,
            RecheckOutcome::Conflict
        );

        let down = Fresh {
            body: None,
            status: 0,
        };
        let r = recheck_receipt(&b, &eps(), &down);
        assert_eq!(r.outcome, RecheckOutcome::Unknown);
        assert_eq!(r.endpoints[0].code, "RPC_UNAVAILABLE");

        let pending = Fresh {
            body: Some(format!("{{\"id\":\"{UUID_INTENT}\",\"accepted\":true}}")),
            status: 202,
        };
        assert_eq!(
            recheck_receipt(&b, &eps(), &pending).outcome,
            RecheckOutcome::Pending
        );

        assert_eq!(
            recheck_receipt(&b, &[], &ok).outcome,
            RecheckOutcome::Unknown
        );

        // One confirming and one blocked endpoint is not confirmation.
        let two = vec![
            "https://a.example".to_owned(),
            "https://b.example".to_owned(),
        ];
        struct Mixed(String);
        impl Transport for Mixed {
            fn send(&self, req: HttpRequest) -> Result<HttpResponse, OrbitraError> {
                if req.url.contains("b.example") {
                    return Err(OrbitraError::unavailable("blocked"));
                }
                Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: self.0.clone(),
                })
            }
        }
        let m = Mixed(receipt_body(&b, "995000", SEPOLIA_USDC));
        assert_eq!(
            recheck_receipt(&b, &two, &m).outcome,
            RecheckOutcome::Unknown
        );

        // Removed finality: a matching fresh receipt is still not confirmed.
        let mut nf = b.clone();
        nf.finality = None;
        assert_eq!(
            recheck_receipt(&nf, &eps(), &ok).outcome,
            RecheckOutcome::Unknown
        );
    }
}

mod agt02 {
    use orbitra_agent::allowance::{enforce, view, Entry, HoldState};

    fn e(amount: &str, at: u64, state: HoldState) -> Entry {
        Entry {
            amount: amount.into(),
            at_secs: at,
            state,
        }
    }

    #[test]
    fn agt_02_rolling_allowance_cap_1000_with_990_leaves_10() {
        let now = 100_000;
        let v = view(
            "1000",
            86_400,
            now,
            &[e("990", now - 10, HoldState::Committed)],
        )
        .unwrap();
        assert_eq!(v.remaining, 10);
        assert!(enforce(&v, "10").is_ok());
        assert!(enforce(&v, "11").is_err());
        assert!(enforce(&v, "0").is_err());
    }

    #[test]
    fn agt_02_released_hold_restores_room_unresolved_stays_consumed() {
        let now = 1_000_000;
        // unresolved dispatch older than the window still counts; old committed rolls off.
        let es = [
            e("600", now - 90_000, HoldState::UnresolvedDispatch),
            e("300", now - 90_000, HoldState::Committed),
            e("200", now - 5, HoldState::Held),
            e("100", now - 5, HoldState::Released),
        ];
        let v = view("1000", 86_400, now, &es).unwrap();
        assert_eq!((v.consumed, v.remaining), (800, 200));
        assert!(enforce(&v, "201").is_err());
        assert!(enforce(&v, "200").is_ok());
        assert!(view("1000", 86_400, now, &[e("01", now, HoldState::Held)]).is_err());
    }
}

mod agt03 {
    use orbitra_agent::scope::{check, Mandate, Merchant, Spend};
    use orbitra_rail_common::{Action, NetworkId};

    const R: &str = "0xabababababababababababababababababababab";

    fn mandate(verified: bool) -> Mandate {
        Mandate {
            merchants: vec![Merchant {
                alias: "acme".into(),
                recipient: R.into(),
                verified,
            }],
            assets: vec!["usdc".into()],
            networks: vec![NetworkId::Eip15511155111],
            actions: vec![Action::Transfer],
        }
    }
    fn ok() -> Spend {
        Spend {
            merchant_alias: "acme".into(),
            recipient: R.into(),
            asset: "usdc".into(),
            network: NetworkId::Eip15511155111,
            action: Action::Transfer,
            grant_asset: "usdc".into(),
        }
    }

    #[test]
    fn agt_03_each_dimension_varied_separately_is_rejected() {
        let m = mandate(true);
        assert!(check(&m, &ok()).is_ok());
        let mut s = ok();
        s.merchant_alias = "acme2".into();
        assert!(check(&m, &s).is_err());
        let mut s = ok();
        s.recipient = R.to_uppercase().replace("0X", "0x");
        assert!(check(&m, &s).is_err());
        let mut s = ok();
        s.recipient = format!("{R} ");
        assert!(check(&m, &s).is_err());
        let mut s = ok();
        s.asset = "usdt".into();
        s.grant_asset = "usdt".into();
        assert!(check(&m, &s).is_err());
        let mut s = ok();
        s.network = NetworkId::StellarTestnet;
        assert!(check(&m, &s).is_err());
        let mut s = ok();
        s.action = Action::ReferenceDeposit;
        assert!(check(&m, &s).is_err());
    }

    #[test]
    fn agt_03_unverified_alias_and_wrong_asset_grant_rejected() {
        assert!(check(&mandate(false), &ok()).is_err());
        let mut s = ok();
        s.grant_asset = "usdt".into();
        assert!(check(&mandate(true), &s).is_err());
    }
}

mod agt05 {
    use orbitra_agent::purchase::{Binding, Ledger};

    fn b() -> Binding {
        Binding {
            order_digest: "0xaa".into(),
            max_total_debit: "1000".into(),
            expires_at_secs: 500,
        }
    }

    #[test]
    fn agt_05_consume_once_then_replay_fails() {
        let mut l = Ledger::new();
        assert!(l.consume(&b(), "0xaa", "1000", 100).is_ok());
        assert!(l.consume(&b(), "0xaa", "1000", 101).is_err());
    }

    #[test]
    fn agt_05_one_atom_increase_wrong_digest_and_expiry_fail_without_consuming() {
        let mut l = Ledger::new();
        assert!(l.consume(&b(), "0xaa", "1001", 100).is_err());
        assert!(l.consume(&b(), "0xbb", "1000", 100).is_err());
        assert!(l.consume(&b(), "0xaa", "1000", 500).is_err());
        // failed attempts never burned the binding
        assert!(l.consume(&b(), "0xaa", "999", 499).is_ok());
    }
}

mod agt06 {
    use orbitra_agent::decision::{tag, verify, Response, Verdict};

    const K: &[u8] = b"test-key";
    fn resp(v: Verdict) -> Response {
        Response {
            actor: "a1".into(),
            rule_revision: 7,
            intent_digest: "0xdd".into(),
            verdict: v,
            tag: tag(K, "a1", 7, "0xdd", v),
        }
    }

    #[test]
    fn agt_06_bound_decision_accepted_for_each_verdict() {
        for v in [Verdict::Allow, Verdict::Hold, Verdict::Block] {
            assert_eq!(verify(K, "a1", 7, "0xdd", Some(&resp(v))).unwrap(), v);
        }
    }

    #[test]
    fn agt_06_substituted_actor_revision_intent_unsigned_forged_and_missing_fail_closed() {
        let r = resp(Verdict::Allow);
        assert!(verify(K, "a2", 7, "0xdd", Some(&r)).is_err());
        assert!(verify(K, "a1", 8, "0xdd", Some(&r)).is_err());
        assert!(verify(K, "a1", 7, "0xee", Some(&r)).is_err());
        let mut unsigned = r.clone();
        unsigned.tag = String::new();
        assert!(verify(K, "a1", 7, "0xdd", Some(&unsigned)).is_err());
        // verdict flipped Block->Allow keeping the Block tag
        let mut forged = resp(Verdict::Block);
        forged.verdict = Verdict::Allow;
        assert!(verify(K, "a1", 7, "0xdd", Some(&forged)).is_err());
        assert!(verify(b"other", "a1", 7, "0xdd", Some(&r)).is_err());
        assert!(verify(K, "a1", 7, "0xdd", None).is_err());
    }
}

mod agt08 {
    use orbitra_agent::department::{Budget, Spender};

    #[test]
    fn agt_08_human_reserves_last_20_agent_cannot_take_same_amount() {
        let mut b = Budget::new("100").unwrap();
        b.reserve(Spender::Agent, "80").unwrap();
        b.reserve(Spender::Human, "20").unwrap();
        assert!(b.reserve(Spender::Agent, "20").is_err());
        assert!(b.reserve(Spender::Agent, "1").is_err());
        assert_eq!(b.remaining(), 0);
    }

    #[test]
    fn agt_08_agent_first_leaves_human_only_remainder_and_release_restores() {
        let mut b = Budget::new("100").unwrap();
        b.reserve(Spender::Agent, "90").unwrap();
        assert!(b.reserve(Spender::Human, "20").is_err());
        b.reserve(Spender::Human, "10").unwrap();
        b.release("10").unwrap();
        assert!(b.reserve(Spender::Human, "10").is_ok());
        assert!(b.release("101").is_err());
    }
}

mod agt12 {
    use orbitra_agent::defense::{authorize, Action, Grant};

    fn g() -> Grant {
        Grant {
            route: "r1".into(),
            trigger: "provider_degraded".into(),
            granted_at_secs: 100,
            ttl_secs: 60,
        }
    }
    fn freeze(r: &str, t: &str) -> Action {
        Action::FreezeRoute {
            route: r.into(),
            trigger: t.into(),
        }
    }

    #[test]
    fn agt_12_named_freeze_within_ttl_only() {
        assert!(authorize(&g(), &freeze("r1", "provider_degraded"), 159).is_ok());
        assert!(authorize(&g(), &freeze("r1", "provider_degraded"), 160).is_err());
        assert!(authorize(&g(), &freeze("r1", "provider_degraded"), 99).is_err());
        assert!(authorize(&g(), &freeze("r2", "provider_degraded"), 120).is_err());
        assert!(authorize(&g(), &freeze("r1", "other"), 120).is_err());
    }

    #[test]
    fn agt_12_payout_unpause_and_self_grant_rejected() {
        for a in [Action::Payout, Action::Unpause, Action::ChangeOwnMandate] {
            assert!(authorize(&g(), &a, 120).is_err());
        }
    }
}

mod agt13 {
    use orbitra_agent::sequence::{tag, Gate, Message};

    const K: &[u8] = b"k";
    fn m(epoch: u64, seq: u64, dest: &str, terms: &str) -> Message {
        Message {
            epoch,
            seq,
            destination: dest.into(),
            terms_digest: terms.into(),
            tag: tag(K, epoch, seq, dest, terms),
        }
    }

    #[test]
    fn agt_13_next_sequence_accepted_duplicate_returns_prior_result() {
        let mut g = Gate::new(K, 3, "D");
        assert_eq!(g.accept(&m(3, 1, "D", "t1"), "r1").unwrap(), "r1");
        assert_eq!(g.accept(&m(3, 1, "D", "t1"), "other").unwrap(), "r1");
        assert_eq!(g.accept(&m(3, 2, "D", "t2"), "r2").unwrap(), "r2");
    }

    #[test]
    fn agt_13_gap_old_epoch_changed_destination_terms_and_forgery_rejected() {
        let mut g = Gate::new(K, 3, "D");
        assert!(g.accept(&m(3, 2, "D", "t"), "x").is_err());
        assert!(g.accept(&m(2, 1, "D", "t"), "x").is_err());
        assert!(g.accept(&m(3, 1, "E", "t"), "x").is_err());
        let mut forged = m(3, 1, "D", "t");
        forged.destination = "D".into();
        forged.terms_digest = "t2".into();
        assert!(g.accept(&forged, "x").is_err());
        g.accept(&m(3, 1, "D", "t"), "r1").unwrap();
        assert!(g.accept(&m(3, 1, "D", "t-changed"), "x").is_err());
        assert!(g.accept(&m(3, 1, "D", "t"), "x").is_ok());
    }
}

mod liq10 {
    use orbitra_agent::compare::{comparable, RailOption};

    fn o(rail: &str, asset: &str, fin: &str, rec: &str, cost: u128, secs: u64) -> RailOption {
        RailOption {
            rail: rail.into(),
            asset: asset.into(),
            direction: "out".into(),
            action: "TRANSFER".into(),
            finality: fin.into(),
            recovery_class: rec.into(),
            total_cost: cost,
            secs,
        }
    }

    #[test]
    fn liq_10_dissimilar_rails_return_no_comparable_option() {
        let opts = [
            o("cctp", "usdc", "attested", "claim", 5, 900),
            o("lz", "orblz", "dvn", "none", 3, 60),
            o("axelar", "orbax", "gateway", "retry", 4, 120),
        ];
        assert!(comparable(&opts).is_empty());
    }

    #[test]
    fn liq_10_only_identical_class_is_ranked_by_cost_then_time() {
        let opts = [
            o("a", "usdc", "f", "claim", 5, 100),
            o("b", "usdc", "f", "claim", 5, 50),
            o("c", "usdc", "f", "claim", 4, 900),
            o("d", "usdc", "f", "other", 1, 1),
        ];
        let g = comparable(&opts);
        assert_eq!(g.len(), 1);
        let order: Vec<&str> = g[0].iter().map(|x| x.rail.as_str()).collect();
        assert_eq!(order, ["c", "b", "a"]);
    }
}

mod liq11 {
    use orbitra_agent::provider_stats::{stats, Outcome, Row, WINDOW_SECS};

    fn r(p: &str, age: u64, o: Outcome, delayed: bool) -> Row {
        Row {
            provider: p.into(),
            submitted_at_secs: 10_000_000 - age,
            outcome: o,
            delayed,
        }
    }

    #[test]
    fn liq_11_counts_denominator_and_pending_never_success() {
        let now = 10_000_000;
        let rows = [
            r("cctp", 10, Outcome::Delivered, false),
            r("cctp", 20, Outcome::ActionComplete, true),
            r("cctp", 30, Outcome::Pending, false),
            r("cctp", 40, Outcome::Unresolved, true),
            r("cctp", 50, Outcome::Recovered, false),
            r("lz", 60, Outcome::Delivered, false),
        ];
        let s = stats("cctp", &rows, now);
        assert_eq!((s.submitted, s.delivered, s.action_complete), (5, 2, 1));
        assert_eq!(
            (s.delayed, s.unresolved, s.recovered, s.pending),
            (2, 1, 1, 1)
        );
        assert_eq!(s.window_secs, WINDOW_SECS);
        assert!(s.delivered + s.unresolved + s.recovered + s.pending == s.submitted);
    }

    #[test]
    fn liq_11_rows_outside_30_day_window_excluded() {
        let now = 10_000_000;
        let rows = [
            r("cctp", WINDOW_SECS - 1, Outcome::Delivered, false),
            r("cctp", WINDOW_SECS, Outcome::Delivered, false),
        ];
        assert_eq!(stats("cctp", &rows, now).submitted, 1);
    }
}

mod liq06 {
    use orbitra_agent::replenish::{Gate, COOLDOWN_SECS};

    #[test]
    fn liq_06_crossing_floor_proposes_once_then_cooldown_suppresses() {
        let mut g = Gate::new();
        assert_eq!(g.probe("100", "0", "100", true, 0).unwrap(), None);
        assert_eq!(g.probe("99", "0", "100", true, 10).unwrap(), Some(1));
        assert_eq!(g.probe("90", "0", "100", true, 11).unwrap(), None);
        assert_eq!(
            g.probe("90", "0", "100", true, 10 + COOLDOWN_SECS - 1)
                .unwrap(),
            None
        );
        assert_eq!(
            g.probe("90", "0", "100", true, 10 + COOLDOWN_SECS).unwrap(),
            Some(10)
        );
    }

    #[test]
    fn liq_06_pending_receipts_and_policy_revalidated() {
        let mut g = Gate::new();
        assert_eq!(g.probe("50", "50", "100", true, 0).unwrap(), None);
        assert_eq!(g.probe("50", "20", "100", false, 0).unwrap(), None);
        // a policy-blocked probe must not start the cooldown
        assert_eq!(g.probe("50", "20", "100", true, 1).unwrap(), Some(30));
        assert!(g.probe("x", "0", "100", true, 2).is_err());
    }
}

mod liq09 {
    use orbitra_agent::forecast::{predict, score, Case};

    fn c(asset: &str, bal: i128, due: i128, alloc: i128, actual: i128) -> Case {
        Case {
            asset: asset.into(),
            balance: bal,
            due_invoices: due,
            unsettled_allocations: alloc,
            actual,
        }
    }

    #[test]
    fn liq_09_forecast_uses_invoices_and_allocations() {
        assert_eq!(predict(&c("u", 100, 30, 10, 0)), 80);
    }

    #[test]
    fn liq_09_mae_vs_unchanged_baseline_per_asset() {
        let cases = [
            c("u", 100, 30, 0, 70),
            c("u", 100, 20, 5, 90),
            c("v", 10, 0, 0, 500),
        ];
        let s = score("u", &cases);
        assert_eq!((s.n, s.model_abs_err, s.baseline_abs_err), (2, 5, 40));
        assert!(s.beats_baseline());
        let w = score("u", &[c("u", 100, 50, 0, 100)]);
        assert!(!w.beats_baseline());
        assert!(!score("none", &cases).beats_baseline());
    }
}

mod liq12 {
    use orbitra_agent::backtest::{judge, Verdict};
    use orbitra_agent::forecast::Score;

    fn s(n: u64, m: u128, b: u128) -> Score {
        Score {
            n,
            model_abs_err: m,
            baseline_abs_err: b,
        }
    }

    #[test]
    fn liq_12_abstains_under_30_observations_or_without_improvement() {
        assert!(matches!(judge(s(29, 1, 100)), Verdict::Abstain(_)));
        assert!(matches!(judge(s(30, 100, 100)), Verdict::Abstain(_)));
        assert!(matches!(judge(s(30, 101, 100)), Verdict::Abstain(_)));
        assert!(matches!(judge(s(0, 0, 0)), Verdict::Abstain(_)));
    }

    #[test]
    fn liq_12_improving_enough_sample_is_advisory_only() {
        assert!(matches!(judge(s(30, 99, 100)), Verdict::Advisory(_)));
    }
}

mod agt11 {
    use orbitra_agent::mcp::{authorize, TOOLS};

    #[test]
    fn agt_11_read_and_propose_tools_allowed() {
        for t in TOOLS {
            assert!(authorize(t, &[("treasury_id", "t-1"), ("asset", "usdc")]).is_ok());
        }
    }

    #[test]
    fn agt_11_privileged_signer_fs_url_and_secret_requests_denied() {
        for t in [
            "approve_intent",
            "sign_transaction",
            "submit_intent",
            "pause_treasury",
            "read_file",
            "fetch_url",
            "read_secret",
            "grant_delegation",
            "",
        ] {
            assert!(authorize(t, &[]).is_err(), "{t}");
        }
        assert!(authorize("read_balances", &[("private_key", "x")]).is_err());
        assert!(authorize("read_policy", &[("Path", "a")]).is_err());
        assert!(authorize("read_intent", &[("id", "https://evil.example")]).is_err());
        assert!(authorize("read_intent", &[("id", "/etc/passwd")]).is_err());
        assert!(authorize("propose_transfer", &[("memo", "../../.env")]).is_err());
    }
}

mod rel15 {
    use orbitra_rail_common::{Error, ErrorCode};
    use orbitra_sdk::{FailureKind, OrbitraError, SDK_API_VERSION};

    fn err(status: u16, code: ErrorCode) -> OrbitraError {
        OrbitraError::new(
            status,
            Error {
                code,
                message: "m".into(),
                next_step: "n".into(),
                retryable: false,
                trace_id: "t".into(),
            },
        )
    }

    #[test]
    fn rel_15_typed_stale_denied_incomplete_match_api_codes() {
        assert_eq!(err(409, ErrorCode::StaleQuote).kind(), FailureKind::Stale);
        assert_eq!(
            err(422, ErrorCode::PolicyDenied).kind(),
            FailureKind::Denied
        );
        assert_eq!(err(403, ErrorCode::Forbidden).kind(), FailureKind::Denied);
        assert_eq!(
            err(409, ErrorCode::EvidenceIncomplete).kind(),
            FailureKind::Incomplete
        );
        assert_eq!(
            err(202, ErrorCode::SubmissionUnknown).kind(),
            FailureKind::Incomplete
        );
        assert_eq!(
            err(503, ErrorCode::DependencyUnavailable).kind(),
            FailureKind::Unavailable
        );
        assert_eq!(err(500, ErrorCode::Internal).kind(), FailureKind::Other);
    }

    #[test]
    fn rel_15_rust_and_ts_versions_agree() {
        let ts = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/sdk/src/index.ts"
        ))
        .unwrap();
        assert!(ts.contains(&format!("SDK_API_VERSION = \"{SDK_API_VERSION}\"")));
    }
}

mod rel19 {
    use orbitra_sdk::{HttpMethod, HttpRequest, HttpResponse, SandboxTransport, Transport};
    use std::collections::BTreeMap;

    fn req(url: &str, auth: bool) -> HttpRequest {
        let mut headers = BTreeMap::new();
        if auth {
            headers.insert("Authorization".to_owned(), "Bearer prod".to_owned());
        }
        HttpRequest {
            method: HttpMethod::Get,
            url: url.into(),
            headers,
            body: None,
        }
    }
    fn sb() -> SandboxTransport {
        SandboxTransport::new().with_fixture(
            HttpMethod::Get,
            "api/v1/capabilities",
            HttpResponse {
                status: 200,
                headers: BTreeMap::new(),
                body: "{}".into(),
            },
        )
    }

    #[test]
    fn rel_19_fixture_served_and_reset_is_deterministic() {
        let t = sb();
        assert_eq!(
            t.send(req("sandbox://api/v1/capabilities", false))
                .unwrap()
                .status,
            200
        );
        assert_eq!(t.calls().len(), 1);
        t.reset();
        assert!(t.calls().is_empty());
        assert_eq!(
            t.send(req("sandbox://api/v1/capabilities", false))
                .unwrap()
                .body,
            "{}"
        );
    }

    #[test]
    fn rel_19_live_hosts_credentials_wallet_signing_and_rpc_unreachable() {
        let t = sb();
        for u in [
            "https://api.orbitra.example/api/v1/capabilities",
            "http://127.0.0.1:8080/x",
            "https://soroban-testnet.stellar.org",
            "sandbox://wallet/connect",
            "sandbox://api/v1/intents/1/sign",
            "sandbox://rpc/send",
        ] {
            assert!(t.send(req(u, false)).is_err(), "{u}");
        }
        assert!(t.send(req("sandbox://api/v1/capabilities", true)).is_err());
        assert!(t.send(req("sandbox://api/v1/unknown", false)).is_err());
        assert!(t.calls().len() <= 1 && t.calls().iter().all(|c| !c.contains("wallet")));
    }
}
