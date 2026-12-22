//! C06-service: stored forecasts (LIQ-09) and abstention (LIQ-12) against PostgreSQL 17.
use super::e06_b08_tests::{env, Env, NOW};
use crate::treasury::STELLAR_USDC_ASSET_ID as ASSET;
use serde_json::json;
use sqlx::Row;

const DAY: i64 = 86_400;

/// The database outlives a run, so the account is reused when the address already exists.
async fn account(e: &Env) -> String {
    let address = stellar_strkey::Contract([0xc6; 32]).to_string().to_string();
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.expect("tx");
    sqlx::query(
        "INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, 'stellar:testnet', $4, now(), true) ON CONFLICT DO NOTHING",
    )
    .bind(e.auth.new_uuid())
    .bind(&e.org)
    .bind(&e.tre)
    .bind(&address)
    .execute(&mut *tx)
    .await
    .expect("account");
    let id = sqlx::query("SELECT id::text AS id FROM orb_account_binding WHERE address = $1")
        .bind(&address)
        .fetch_one(&mut *tx)
        .await
        .expect("account id")
        .get("id");
    tx.commit().await.expect("commit");
    id
}

async fn disabled_account(e: &Env) -> String {
    let address = stellar_strkey::Contract([0xc7; 32]).to_string().to_string();
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.expect("tx");
    sqlx::query(
        "INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, 'stellar:testnet', $4, now(), false) ON CONFLICT DO NOTHING",
    )
    .bind(e.auth.new_uuid())
    .bind(&e.org)
    .bind(&e.tre)
    .bind(&address)
    .execute(&mut *tx)
    .await
    .expect("account");
    let id = sqlx::query("SELECT id::text AS id FROM orb_account_binding WHERE address = $1")
        .bind(&address)
        .fetch_one(&mut *tx)
        .await
        .expect("account id")
        .get("id");
    tx.commit().await.expect("commit");
    id
}

async fn observe(e: &Env, account: &str, amount: i64, at: i64) {
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.expect("tx");
    sqlx::query(
        "INSERT INTO orb_balance_observation (id, org_id, treasury_id, account_id, asset, height, block_hash, observed, observed_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, '0x' || repeat('0', 64), $7, to_timestamp($6)) \
         ON CONFLICT DO NOTHING",
    )
    .bind(e.auth.new_uuid())
    .bind(&e.org)
    .bind(&e.tre)
    .bind(account)
    .bind(ASSET)
    .bind(at)
    .bind(amount)
    .execute(&mut *tx)
    .await
    .expect("observation");
    tx.commit().await.expect("commit");
}

/// A forecast made `days_ago` days ago with a one-day horizon.
async fn past_forecast(e: &Env, account: &str, days_ago: i64, balance: i64, outflows: i64) {
    let made = NOW as i64 - days_ago * DAY;
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.expect("tx");
    sqlx::query(
        "INSERT INTO orb_forecast (id, org_id, treasury_id, asset, horizon_days, made_day, made_at, horizon_at, accounts, balance, outflows) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, 1, $5, $6, $7, ARRAY[$8::uuid], $9, $10) ON CONFLICT DO NOTHING",
    )
    .bind(e.auth.new_uuid())
    .bind(&e.org)
    .bind(&e.tre)
    .bind(ASSET)
    .bind(made / DAY)
    .bind(made)
    .bind(made + DAY)
    .bind(account)
    .bind(balance)
    .bind(outflows)
    .execute(&mut *tx)
    .await
    .expect("forecast");
    tx.commit().await.expect("commit");
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c06_forecasts_from_server_facts_and_abstains_on_weak_evidence() {
    let e = env(0xc6).await;
    let acct = account(&e).await;
    let body = json!({"asset": ASSET, "horizonDays": 30});
    let query = format!(
        "/forecasts?asset={}&horizonDays=1",
        ASSET.replace(':', "%3A").replace('/', "%2F")
    );

    // No observation: nothing to forecast from.
    let (st, v) = e.post(&e.admin, "/forecasts", body.clone()).await;
    assert_eq!(st, 409, "{v}");

    observe(&e, &acct, 1000, NOW as i64 - 60).await;
    // A disabled account does not count towards the balance.
    let off = disabled_account(&e).await;
    observe(&e, &off, 5000, NOW as i64 - 60).await;
    let (sid, _) = e.supplier().await;
    e.invoice(&sid, "C06-1", "300").await;
    let made = e.ok(&e.admin, "/forecasts", body.clone()).await;
    assert_eq!(made["balance"], "1000");
    assert_eq!(made["outflows"], "300");
    // One per day.
    let (st, v) = e.post(&e.admin, "/forecasts", body).await;
    assert_eq!(st, 409, "{v}");

    // 29 finalized outcomes: below the threshold, so no number.
    for d in 2..=30 {
        past_forecast(&e, &acct, d, 1000, 100).await;
        observe(&e, &acct, 900, NOW as i64 - d * DAY + DAY).await;
    }
    let (st, v) = e.get(&e.admin, &query).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["observations"], 29);
    assert_eq!(v["verdict"], "ABSTAIN");
    assert!(v["forecasts"][0]["predicted"].is_null(), "{v}");

    past_forecast(&e, &acct, 31, 1000, 100).await;
    observe(&e, &acct, 900, NOW as i64 - 30 * DAY).await;
    let (_, v) = e.get(&e.admin, &query).await;
    assert_eq!(v["observations"], 30, "{v}");
    assert_eq!(v["verdict"], "ADVISORY");
    assert_eq!(v["modelAbsError"], "0");
    assert_eq!(v["baselineAbsError"], "3000");
    assert_eq!(v["forecasts"][0]["predicted"], "900");
}
