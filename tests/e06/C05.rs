//! C05-service: LIQ-01..06 against PostgreSQL 17.
use super::e06_b08_tests::{env, Env, NOW};
use super::e06_c02_tests::{account, asset, observe};
use orbitra_rail_common::{Action, RouteId, Rules};
use serde_json::{json, Value};
use sqlx::Row;

async fn mandate(
    e: &Env,
    account: &str,
    asset: &str,
    weight: u32,
    cap: &str,
    consent: bool,
) -> String {
    let body = json!({"accountId": account, "asset": asset, "weight": weight, "cap": cap,
        "allowance": "1000", "redistributeConsent": consent});
    e.ok(&e.admin, "/funding-mandates", body).await["id"]
        .as_str()
        .expect("id")
        .to_owned()
}

async fn pool(e: &Env, asset: &str, deadline: u64, mandates: &[&str]) -> (u16, Value) {
    let body = json!({"asset": asset, "amount": "10", "deadline": deadline, "mandates": mandates});
    e.post(&e.op, "/funding-pools", body).await
}

/// What only a finalized observation may record.
async fn observed_state(e: &Env, pool: &str, mandate: &str, state: &str) {
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.expect("tx");
    sqlx::query("UPDATE orb_pool_commitment SET state = $3 WHERE pool_id = $1::uuid AND mandate_id = $2::uuid")
        .bind(pool)
        .bind(mandate)
        .bind(state)
        .execute(&mut *tx)
        .await
        .expect("state");
    tx.commit().await.expect("commit");
}

async fn evaluate(e: &Env, pool: &str) -> Value {
    e.ok(
        &e.op,
        &format!("/funding-pools/{pool}/evaluate"),
        Value::Null,
    )
    .await
}

fn rules() -> Rules {
    Rules {
        start: "2026-12-18T12:00:00Z".to_owned(),
        end: "2026-12-19T12:00:00Z".to_owned(),
        asset:
            "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5"
                .to_owned(),
        routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
        beneficiaries: vec!["0x1111111111111111111111111111111111111111".to_owned()],
        actions: vec![Action::ReferenceDeposit],
        per_intent: "30000000".to_owned(),
        daily: "40000000".to_owned(),
        exposure: "60000000".to_owned(),
        fee_cap: "100000".to_owned(),
        native_cap: "5000000".to_owned(),
        minimum: "990000".to_owned(),
        threshold: 1,
        approvers: vec!["GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_owned()],
    }
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c05_pools_hold_unwind_once_and_replenishment_is_deduplicated() {
    let e = env(0xc5).await;
    let (one, two) = (account(&e, 0xc4).await, account(&e, 0xc5).await);
    let usdc = asset(&e);
    observe(&e, &one, &usdc, 1000, NOW).await;
    observe(&e, &two, &usdc, 1000, NOW).await;

    // LIQ-02 and LIQ-03: a capped share is held without consent and redistributed with it.
    let strict = mandate(&e, &one, &usdc, 1, "1000", false).await;
    let capped = mandate(&e, &two, &usdc, 2, "6", false).await;
    let (st, v) = pool(&e, &usdc, NOW + 100, &[&strict, &capped]).await;
    assert_eq!(st, 409, "{v}");
    // LIQ-01: a mandate binds its asset.
    let (st, _) = pool(&e, &asset(&e), NOW + 100, &[&strict]).await;
    assert_eq!(st, 409);
    let a = mandate(&e, &one, &usdc, 1, "1000", true).await;
    let (st, v) = pool(&e, &usdc, NOW + 100, &[&a, &capped]).await;
    assert_eq!(st, 201, "{v}");
    let share = |m: &str| {
        v["allocations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["mandateId"] == m)
            .unwrap()["amount"]
            .clone()
    };
    assert_eq!((share(&a), share(&capped)), (json!("4"), json!("6")));
    let id = v["id"].as_str().unwrap().to_owned();

    // LIQ-05: an unknown submission stays held past the deadline; the rest unwinds once.
    observed_state(&e, &id, &a, "COMMITTED").await;
    observed_state(&e, &id, &capped, "SUBMISSION_UNKNOWN").await;
    assert_eq!(evaluate(&e, &id).await["decision"], "PENDING");
    // A revoked contributor cannot complete the pool.
    e.ok(
        &e.admin,
        &format!("/funding-mandates/{capped}/revoke"),
        Value::Null,
    )
    .await;
    assert_eq!(evaluate(&e, &id).await["decision"], "REVOKED_HELD");
    let (st, _) = pool(&e, &usdc, NOW + 100, &[&capped]).await;
    assert_eq!(st, 409);
    e.auth.set_fixed_now_secs(NOW + 101);
    let v = evaluate(&e, &id).await;
    assert_eq!(v["decision"], "BLOCKED", "{v}");
    // LIQ-04: one refund in the original asset, to the contributor who committed.
    assert_eq!(
        v["refunds"],
        json!([{"mandateId": a, "asset": usdc, "amount": "4"}])
    );
    assert_eq!(v["authorizesSpend"], false);
    assert_eq!(evaluate(&e, &id).await["refunds"], json!([]));
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.expect("tx");
    let held: String = sqlx::query(
        "SELECT state FROM orb_pool_commitment WHERE pool_id = $1::uuid AND mandate_id = $2::uuid",
    )
    .bind(&id)
    .bind(&capped)
    .fetch_one(&mut *tx)
    .await
    .expect("row")
    .get("state");
    assert_eq!(held, "SUBMISSION_UNKNOWN");
    drop(tx);

    // LIQ-06: no proposal without an active policy, then one per cooldown.
    let body = json!({"asset": usdc, "floor": "2500"});
    let v = e.post(&e.op, "/replenishments", body.clone()).await;
    assert_eq!((v.0, &v.1["proposal"]), (200, &Value::Null), "{v:?}");
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.expect("tx");
    sqlx::query(
        "INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, 1, $4::jsonb, '0x' || repeat('0', 64), 'ACTIVE') ON CONFLICT DO NOTHING",
    )
    .bind(e.auth.new_uuid())
    .bind(&e.org)
    .bind(&e.tre)
    .bind(serde_json::to_string(&rules()).expect("rules"))
    .execute(&mut *tx)
    .await
    .expect("policy");
    tx.commit().await.expect("commit");
    let v = e.ok(&e.op, "/replenishments", body.clone()).await;
    assert_eq!(v["proposal"]["shortfall"], "500", "{v}");
    let again = e.post(&e.op, "/replenishments", body).await;
    assert_eq!((again.0, &again.1["proposal"]), (200, &Value::Null));
}
