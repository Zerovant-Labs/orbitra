//! B05 service: SET-01 inbound attribution through the service. Harness shared with `B01.rs`.

use super::*;
use crate::b01::tests::{Live, NOW, ORG_A, ORG_B};
use serde_json::json;

fn h(n: u8) -> String {
    hex_prefixed(&[n; 32])
}

fn receiver(n: u8, nonce: u8) -> Value {
    json!({"receiver": h(n), "planDigest": h(n + 100), "forwarder": h(0xf0), "sourceDomain": 0,
        "nonce": h(nonce), "asset": h(0xc0), "minNet": "90", "maxNet": "100"})
}

fn mint(n: u8, nonce: u8) -> Observation {
    Observation {
        finalized: true,
        source_domain: 0,
        nonce: [nonce; 32],
        forwarder: [0xf0; 32],
        hook_receiver: [n; 32],
        hook_plan_digest: [n + 100; 32],
        asset: [0xc0; 32],
        minted: 95,
        receiver_delta: 95,
    }
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b05_set01_one_credit_replay_zero_quarantine_sticky() {
    let live = Live::start("orbitra_b05").await;
    let path = live.path("inbound/receivers");
    let admin = &live.admin;
    let mut backend = crate::treasury::BackendState::local_default();
    backend.connect_pg(&live.url).await.expect("pg");
    let see = |org: &'static str, o: Observation| {
        let backend = backend.clone();
        async move { observe(&backend, org, &o, NOW, "t").await.expect("observe") }
    };

    let first = admin.post(&path, 10, receiver(1, 1)).await;
    assert_eq!(first.status, 201, "{}", first.body);
    assert_eq!(first.body["grantsAuthority"], false);
    let repeat = admin.post(&path, 11, receiver(1, 1)).await;
    assert_eq!(repeat.body["id"], first.body["id"]);
    // One receiver per plan: the same receiver with other terms is refused.
    assert_eq!(admin.post(&path, 12, receiver(1, 2)).await.status, 409);

    let mut early = mint(1, 1);
    early.finalized = false;
    assert_eq!(see(ORG_A, early).await, Verdict::Quarantined("NOT_FINAL"));
    assert_eq!(see(ORG_A, mint(1, 1)).await, Verdict::Credited(95));
    assert_eq!(see(ORG_A, mint(1, 1)).await, Verdict::Replay);
    // Another tenant has no receiver for this burn and can credit nothing.
    assert_eq!(
        see(ORG_B, mint(1, 1)).await,
        Verdict::Quarantined("UNSOLICITED")
    );

    // Unsolicited, then registered late: the quarantine stays.
    assert_eq!(
        see(ORG_A, mint(2, 2)).await,
        Verdict::Quarantined("UNSOLICITED")
    );
    assert_eq!(admin.post(&path, 13, receiver(2, 2)).await.status, 201);
    assert_eq!(see(ORG_A, mint(2, 2)).await, Verdict::Replay);

    // Two matches quarantine; a short receiver delta quarantines.
    assert_eq!(admin.post(&path, 14, receiver(3, 3)).await.status, 201);
    assert_eq!(admin.post(&path, 15, receiver(4, 3)).await.status, 201);
    assert_eq!(
        see(ORG_A, mint(3, 3)).await,
        Verdict::Quarantined("AMBIGUOUS")
    );
    assert_eq!(admin.post(&path, 16, receiver(5, 5)).await.status, 201);
    let mut short = mint(5, 5);
    short.receiver_delta = 94;
    assert_eq!(see(ORG_A, short).await, Verdict::Quarantined("AMOUNT"));

    assert_eq!(
        live.count("SELECT count(*) FROM orb_inbound_observation WHERE status = 'CREDITED'")
            .await,
        1
    );
    let seen = admin.get(&live.path("inbound/observations")).await;
    assert_eq!(seen.status, 200, "{}", seen.body);
    assert_eq!(seen.body["items"].as_array().map(Vec::len), Some(4));
}
