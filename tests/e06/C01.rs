//! C01-service: SET-12 and SET-17 stay blocked without their prerequisites.
use super::e06_b08_tests::env;

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c01_unavailable_prerequisites_stay_blocked() {
    let e = env(0xc1).await;
    let (st, v) = e.get(&e.aud, "/qualifications").await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["protocolDeposit"]["qualified"], false);
    assert_eq!(v["protocolDeposit"]["reason"], "PROTOCOL_NOT_APPROVED");
    assert_eq!(v["corridor"]["qualified"], false);
    assert_eq!(v["corridor"]["reason"], "CORRIDOR_OFFICIAL_SUPPORT");
    assert_eq!(e.get(&e.other, "/qualifications").await.0, 404);
}
