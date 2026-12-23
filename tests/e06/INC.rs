//! Incident read route through the router against PostgreSQL 17.
use super::e06_b08_tests::env;
use serde_json::Value;

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_incidents_are_listed_to_their_tenant_only() {
    let e = env(0x1c).await;
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.expect("tx");
    for code in ["INC_ONE", "INC_TWO"] {
        sqlx::query(
            "INSERT INTO orb_incident (id, org_id, treasury_id, code, evidence_id, opened_at, closed) \
             SELECT $1::uuid, $2::uuid, $3::uuid, $4, '0x' || repeat('a', 64), now(), false \
             WHERE NOT EXISTS (SELECT 1 FROM orb_incident WHERE treasury_id = $3::uuid AND code = $4)",
        )
        .bind(e.auth.new_uuid())
        .bind(&e.org)
        .bind(&e.tre)
        .bind(code)
        .execute(&mut *tx)
        .await
        .expect("incident");
    }
    tx.commit().await.expect("commit");

    let (st, v) = e.get(&e.aud, "/incidents?limit=1").await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["items"][0]["code"], "INC_ONE", "{v}");
    let next = v["next"].as_str().expect("next");
    let (st, v) = e
        .get(&e.admin, &format!("/incidents?limit=1&cursor={next}"))
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["items"][0]["code"], "INC_TWO", "{v}");
    assert_eq!(v["next"], "END");

    let (st, v) = e.get(&e.other, "/incidents").await;
    assert_eq!(st, 404, "{v}");
    assert_eq!(v["items"], Value::Null);
}
