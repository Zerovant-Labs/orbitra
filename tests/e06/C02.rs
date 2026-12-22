//! C02-service: GOV-19, RISK-06 and RISK-17 against PostgreSQL 17.
use super::e06_b08_tests::{env, Env, NOW};
use serde_json::{json, Value};
use sqlx::Row;

/// A new asset per run: two calls give two issuers of the same ticker.
pub(super) fn asset(e: &Env) -> String {
    format!("stellar:testnet/credit/USDC:{}", e.auth.new_uuid())
}

pub(super) async fn account(e: &Env, seed: u8) -> String {
    let address = stellar_strkey::Contract([seed; 32]).to_string().to_string();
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

pub(super) async fn observe(e: &Env, account: &str, asset: &str, amount: i64, at: u64) {
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.expect("tx");
    sqlx::query(
        "INSERT INTO orb_balance_observation (id, org_id, treasury_id, account_id, asset, height, block_hash, observed, observed_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, '0x' || repeat('0', 64), $7, to_timestamp($6))",
    )
    .bind(e.auth.new_uuid())
    .bind(&e.org)
    .bind(&e.tre)
    .bind(account)
    .bind(asset)
    .bind(at as i64)
    .bind(amount)
    .execute(&mut *tx)
    .await
    .expect("observation");
    tx.commit().await.expect("commit");
}

async fn price(e: &Env, asset: &str, num: &str, observed_at: u64) {
    let body = json!({"asset": asset, "num": num, "den": "3", "observedAt": observed_at});
    e.ok(&e.admin, "/valuations", body).await;
}

fn row<'a>(list: &'a Value, asset: &str) -> &'a Value {
    list.as_array()
        .expect("list")
        .iter()
        .find(|r| r["asset"] == asset)
        .expect("asset row")
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c02_stale_or_mixed_values_stay_unknown_and_stress_never_nets() {
    let e = env(0xc2).await;
    let account = account(&e, 0xc2).await;
    let (a, b) = (asset(&e), asset(&e));
    observe(&e, &account, &a, 100, NOW).await;
    observe(&e, &account, &b, 300, NOW).await;

    let denied = json!({"asset": a, "num": "1", "den": "1", "observedAt": NOW});
    assert_eq!(e.post(&e.op, "/valuations", denied).await.0, 403);

    // RISK-06: one unpriced asset makes every share unknown.
    price(&e, &a, "3", NOW).await;
    let v = e.get(&e.aud, "/exposure").await.1;
    assert_eq!(v["concentrationBps"][&a], Value::Null, "{v}");
    // A stale price is no price.
    price(&e, &b, "3", NOW - 3_601).await;
    let v = e.get(&e.aud, "/exposure").await.1;
    assert_eq!(v["concentrationBps"][&b], Value::Null, "{v}");
    price(&e, &b, "3", NOW).await;
    let v = e.get(&e.aud, "/exposure").await.1;
    assert_eq!(v["concentrationBps"][&a], 2_500, "{v}");
    assert_eq!(v["concentrationBps"][&b], 7_500);

    // GOV-19: a liability converts upward, and only with a price of that exact issuer.
    let (supplier, _) = e.supplier().await;
    e.invoice(&supplier, &e.auth.new_uuid(), "10").await;
    let usdc = crate::treasury::STELLAR_USDC_ASSET_ID;
    price(&e, usdc, "1", NOW).await;
    let v = e.get(&e.aud, "/exposure").await.1;
    let owed: u64 = row(&v["liabilities"], usdc)["amount"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        row(&v["liabilities"], usdc)["value"],
        owed.div_ceil(3).to_string(),
        "{v}"
    );

    // RISK-17: open claims plus doubled gas, asset by asset.
    let v = e
        .get(&e.aud, &format!("/stress?gasAsset={a}&gasDue=80"))
        .await
        .1;
    assert_eq!(row(&v["shortfalls"], &a)["shortfall"], "60", "{v}");
    assert_eq!(row(&v["shortfalls"], &b)["shortfall"], "0");
    assert_eq!(row(&v["shortfalls"], usdc)["shortfall"], owed.to_string());

    // Observations from different times are not one snapshot.
    observe(&e, &account, &a, 100, NOW - 1).await;
    let c = asset(&e);
    observe(&e, &account, &c, 1, NOW - 1).await;
    price(&e, &c, "3", NOW).await;
    let v = e.get(&e.aud, "/exposure").await.1;
    assert_eq!(v["concentrationBps"][&a], Value::Null, "{v}");
}
