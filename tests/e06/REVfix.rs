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
