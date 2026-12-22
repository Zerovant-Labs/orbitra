//! Regressions from the static review, through the router against PostgreSQL 17. `env(k)` called
//! twice gives two API instances sharing one database.
use super::e06_b08_tests::{env, Env, Sess, NOW, ORIGIN};
use super::e06_c02_tests::{account, asset, observe};
use crate::auth::CSRF_HEADER;
use serde_json::{json, Value};

async fn mandate(e: &Env, account: &str, asset: &str, cap: &str, allowance: &str) -> String {
    let body = json!({"accountId": account, "asset": asset, "weight": 1, "cap": cap,
        "allowance": allowance, "redistributeConsent": true});
    e.ok(&e.admin, "/funding-mandates", body).await["id"]
        .as_str()
        .expect("id")
        .to_owned()
}

fn pool(asset: &str, mandate: &str) -> Value {
    json!({"asset": asset, "amount": "10", "deadline": NOW + 100, "mandates": [mandate]})
}

/// A funded mandate that covers exactly one pool of 10.
async fn one_pool_mandate(e: &Env, seed: u8, cap: &str, allowance: &str) -> (String, String) {
    let acct = account(e, seed).await;
    let usdc = asset(e);
    observe(e, &acct, &usdc, 1000, NOW).await;
    let m = mandate(e, &acct, &usdc, cap, allowance).await;
    (usdc, m)
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_revfix_narrowed_member_cannot_write_even_from_another_instance() {
    let e = env(0xe1).await;
    let (usdc, m) = one_pool_mandate(&e, 0xe1, "1000", "1000").await;
    // This instance has already looked the org's grants up once.
    let (st, v) = e.post(&e.staff, "/funding-pools", pool(&usdc, &m)).await;
    assert_eq!(st, 201, "{v}");
    // Another instance narrows the member: only the database knows.
    e.backend
        .pg
        .as_ref()
        .unwrap()
        .upsert_treasury_member(&e.org, &e.tre, &e.staff.id, &e.admin.id)
        .await
        .expect("grant");
    let (st, v) = e.post(&e.staff, "/funding-pools", pool(&usdc, &m)).await;
    assert_eq!(st, 403, "{v}");
    let (st, v) = e.post(&e.staff, "/forecasts", json!({})).await;
    assert_eq!(st, 403, "{v}");
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_revfix_allowance_and_cap_are_consumed_by_commitments() {
    let e = env(0xe2).await;
    for (seed, cap, allowance) in [(0xe2, "1000", "10"), (0xe3, "10", "1000")] {
        let (usdc, m) = one_pool_mandate(&e, seed, cap, allowance).await;
        let (st, v) = e.post(&e.op, "/funding-pools", pool(&usdc, &m)).await;
        assert_eq!(st, 201, "{v}");
        let (st, v) = e.post(&e.op, "/funding-pools", pool(&usdc, &m)).await;
        assert_eq!(st, 409, "cap {cap} allowance {allowance}: {v}");
    }
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_revfix_idempotency_key_survives_the_process() {
    let a = env(0xe4).await;
    let (usdc, m) = one_pool_mandate(&a, 0xe4, "1000", "1000").await;
    let key = a.auth.new_uuid();
    let send = |e: &Env, s: &Sess, body: Value| {
        e.http
            .post(format!("{}/funding-pools", e.base))
            .header("Origin", ORIGIN)
            .header("Cookie", &s.cookie)
            .header(CSRF_HEADER, &s.csrf)
            .header("idempotency-key", &key)
            .header("Content-Type", "application/json")
            .body(body.to_string())
            .send()
    };
    let first = send(&a, &a.op, pool(&usdc, &m)).await.unwrap();
    assert_eq!(first.status(), 201);
    // A process that never saw the reply, as after a crash between commit and response.
    let b = env(0xe4).await;
    let retry = send(&b, &b.op, pool(&usdc, &m)).await.unwrap();
    assert_eq!(retry.status(), 409);
    let mut other = pool(&usdc, &m);
    other["amount"] = json!("9");
    assert_eq!(send(&b, &b.op, other).await.unwrap().status(), 409);
    let mut tx = crate::b08::tx(&a.backend, &a.org, "t").await.expect("tx");
    let pools: i64 =
        sqlx::query_scalar("SELECT count(*) FROM orb_funding_pool WHERE treasury_id = $1::uuid")
            .bind(&a.tre)
            .fetch_one(&mut *tx)
            .await
            .expect("count");
    assert_eq!(pools, 1);
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_revfix_supplier_holds_are_shared_between_instances() {
    let a = env(0xe5).await;
    let (sid, pid) = a.supplier().await;
    let inv = a.invoice(&sid, "RF-1", "100").await;
    assert_eq!(a.invoice_count().await, 1); // loaded here
    let b = env(0xe5).await;
    let hold = |n: &str| {
        json!({"payeeId": pid, "legId": format!("0x{}", n.repeat(32)),
               "factId": format!("0x{}", n.repeat(32)), "amount": "100"})
    };
    let path = format!("/invoices/{inv}/allocations");
    let v = b.ok(&b.admin, &path, hold("01")).await;
    let (st, _) = a.post(&a.admin, &path, hold("02")).await;
    assert_eq!(st, 409, "the other instance's hold must count");

    // A release on the other instance frees it here.
    let release = format!("/allocations/{}/cancel", v["id"].as_str().unwrap());
    b.ok(&b.admin, &release, json!({})).await;
    // Read through the lock, not a write: two writing instances still collide on the audit chain.
    let id = v["id"].as_str().unwrap();
    let seen = crate::suppliers::lock_state(&a.backend, &a.org, "t")
        .await
        .expect("lock");
    assert_eq!(
        seen.allocations[id].state,
        crate::suppliers::AllocState::Released
    );
    drop(seen);

    // The check-and-write lock is held across instances.
    let held = crate::suppliers::lock_state(&a.backend, &a.org, "t")
        .await
        .expect("lock");
    let waiting = crate::suppliers::lock_state(&b.backend, &b.org, "t");
    tokio::pin!(waiting);
    let early = tokio::time::timeout(std::time::Duration::from_millis(500), &mut waiting).await;
    assert!(early.is_err(), "a second instance took the lock");
    drop(held);
    waiting.await.expect("lock after release");
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_revfix_milestone_evidence_cannot_be_weakened() {
    let e = env(0xe6).await;
    let (sid, _) = e.supplier().await;
    let inv = e.invoice(&sid, "RF-MS", "100").await;
    let path = format!("/invoices/{inv}/milestones");
    let m = |amount: &str, threshold: Option<u8>| json!({"id": "m1", "amount": amount, "threshold": threshold});
    let put = |revision: u32, items: Value| json!({"expectedRevision": revision, "items": items});
    e.ok(&e.op, &path, put(0, json!([m("40", Some(3))]))).await;
    let split = json!([m("1", Some(3)), {"id": "m2", "amount": "39"}]);
    for weaker in [
        json!([m("40", None)]),
        json!([m("40", Some(2))]),
        json!([{"id": "m2", "amount": "40"}]),
        split,
    ] {
        let (st, v) = e.post(&e.op, &path, put(1, weaker.clone())).await;
        assert_eq!(st, 409, "{weaker}: {v}");
    }
    e.ok(&e.op, &path, put(1, json!([m("40", Some(4))]))).await;
}
