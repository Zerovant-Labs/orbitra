//! B09-service: routing comparison (LIQ-10) and provider counts (LIQ-11) through the router.
use super::e06_b08_tests::{env, Env, NOW};
use crate::auth::format_utc_rfc3339;
use crate::treasury::{IntentAggregate, QuoteRow};
use orbitra_rail_common::{BoundIntent, Intent, Machine, NetworkId, RouteId, Status, Transition};
use serde_json::{json, Value};

fn hx(n: u8) -> String {
    format!("0x{}", format!("{n:02x}").repeat(32))
}

fn quote(e: &Env, route: RouteId, asset: &str, fee: &str, expires: u64) -> String {
    let id = e.auth.new_uuid();
    let quote = serde_json::from_value(json!({
        "id": id, "orgId": e.org, "treasuryId": e.tre, "accountId": e.auth.new_uuid(),
        "route": route, "asset": "asset-in", "gross": "1000", "beneficiary": "b",
        "action": "TRANSFER", "destinationAsset": asset, "fee": fee, "feeCap": fee,
        "nativeAsset": "native", "nativeCap": "5", "minimum": "1",
        "expiresAt": format_utc_rfc3339(expires), "snapshot": hx(1),
    }))
    .expect("quote");
    let mut s = e.backend.store.write().unwrap();
    let row_no = s.alloc_row_no();
    s.quotes.insert(
        id.clone(),
        QuoteRow {
            row_no,
            quote,
            quote_hash: hx(2),
            account_network: NetworkId::StellarTestnet,
        },
    );
    id
}

fn intent(e: &Env, quote_id: &str, status: Status, submitted: Option<u64>) {
    let id = e.auth.new_uuid();
    let zero = [0u8; 32];
    let transitions = submitted
        .map(|at| -> Transition {
            serde_json::from_value(json!({
                "id": e.auth.new_uuid(), "orgId": e.org, "subjectId": id,
                "machine": Machine::Source, "prior": "NONE", "next": "SUBMITTED",
                "actor": "CLIENT", "type": "t", "revision": 1, "evidenceId": hx(3),
                "attempt": 1, "effectiveAt": format_utc_rfc3339(at),
                "observedAt": format_utc_rfc3339(at),
            }))
            .expect("transition")
        })
        .into_iter()
        .collect();
    let mut s = e.backend.store.write().unwrap();
    let row_no = s.alloc_row_no();
    s.intents.insert(
        id.clone(),
        IntentAggregate {
            row_no,
            intent: Intent {
                id: id.clone(),
                org_id: e.org.clone(),
                treasury_id: e.tre.clone(),
                quote_id: quote_id.into(),
                policy_id: hx(1),
                proposer_id: e.admin.id.clone(),
                nonce: hx(2),
                digest: hx(4),
                deadline: format_utc_rfc3339(NOW),
                status,
                revision: 1,
            },
            bound: BoundIntent {
                epoch: zero,
                org: [0; 16],
                treasury: String::new(),
                network_hash: zero,
                version: 1,
                policy_hash: zero,
                proposer: String::new(),
                grant_id: zero,
                route: 2,
                chain_id: 11_155_111,
                source_asset: String::new(),
                destination_asset: String::new(),
                gross: 1,
                beneficiary: [0; 20],
                action: 0,
                handler: [0; 20],
                minimum: 0,
                fee_cap: 0,
                native_cap: 0,
                quote_hash: zero,
                nonce: zero,
                deadline: NOW,
            },
            assisted_funding: false,
            transitions,
            approvals: Default::default(),
            reservation: None,
            attempts: Vec::new(),
            chain_txs: Vec::new(),
            provider_message: None,
            receipt: None,
            dest_actions: Vec::new(),
            recovery_claims: Vec::new(),
            funded_at_secs: None,
            action_failed: false,
            last_action_attempt: 0,
            proposer_auth: None,
        },
    );
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b09_dissimilar_rails_are_not_ranked_and_pending_is_never_success() {
    let e = env(0xb9).await;
    let cctp = quote(
        &e,
        RouteId::CctpStellarSepoliaUsdcV1,
        "usdc",
        "10",
        NOW + 600,
    );
    quote(
        &e,
        RouteId::OftStellarSepoliaOrblzV1,
        "orblz",
        "1",
        NOW + 600,
    );
    quote(
        &e,
        RouteId::ItsStellarSepoliaOrbaxV1,
        "orbax",
        "2",
        NOW + 600,
    );
    quote(&e, RouteId::CctpSepoliaStellarUsdcV1, "usdc", "2", NOW - 1); // expired
    let (st, v) = e.get(&e.admin, "/routing/comparisons").await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v, json!({"optionCount": 3, "groups": []}));
    // Only an identical asset pair, direction, action, finality and recovery class is ranked.
    quote(
        &e,
        RouteId::ItsStellarSepoliaOrbaxV1,
        "orblz",
        "2",
        NOW + 600,
    );
    let (_, v) = e.get(&e.admin, "/routing/comparisons").await;
    assert_eq!(
        v["groups"][0][0]["route"], "oft-stellar-sepolia-orblz-v1",
        "{v}"
    );
    assert_eq!(v["groups"][0][1]["fee"], "2", "{v}");

    intent(&e, &cctp, Status::Completed, Some(NOW - 10));
    intent(&e, &cctp, Status::Pending, Some(NOW - 10));
    intent(&e, &cctp, Status::SubmissionUnknown, Some(NOW - 10));
    intent(&e, &cctp, Status::FailedSource, Some(NOW - 10));
    intent(&e, &cctp, Status::Completed, Some(NOW - 31 * 86_400)); // outside the window
    intent(&e, &cctp, Status::Draft, None); // never submitted
    let (st, v) = e.get(&e.admin, "/routing/provider-stats").await;
    assert_eq!(st, 200, "{v}");
    let p: &Value = &v["providers"][0];
    for (k, n) in [
        ("submitted", 4),
        ("delivered", 0),
        ("actionComplete", 1),
        ("unresolved", 1),
        ("pending", 1),
        ("sourceFailed", 1),
    ] {
        assert_eq!(p[k], n, "{k}: {p}");
    }
    // Another organization sees none of it.
    let (st, _) = e.get(&e.other, "/routing/provider-stats").await;
    assert_ne!(st, 200);
}
