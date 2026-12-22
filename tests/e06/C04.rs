//! C04-service: recurring, payroll, ERP and webhooks through the router against PostgreSQL 17
//! (B2B-11, 12, 16, REL-14).
use super::e06_b08_tests::{assert_unavailable, env, key, sign, Env, DUE, NOW};
use crate::auth::{format_utc_rfc3339, hex_lower};
use crate::b08::unhex;
use crate::c04::{
    event_message, import_message, ownership_answer, probe, send_due, Endpoint, ErpStatus, Net,
    ReplayGuard,
};
use crate::treasury::STELLAR_USDC_ASSET_ID;
use orbitra_rail_common::{
    AccountBinding, Action, BalanceObservation, NetworkId, PolicyState, PolicyVersion, RouteId,
    Rules,
};
use serde_json::{json, Value};
use sqlx::Row;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;

/// A fresh balance and an active two-person policy whose approvers exclude nobody but the maker.
fn fund(e: &Env) {
    let account = e.auth.new_uuid();
    e.backend.seed_account(AccountBinding {
        id: account.clone(),
        org_id: e.org.clone(),
        treasury_id: e.tre.clone(),
        network: NetworkId::StellarTestnet,
        address: key(e.k, 50).1,
        verified_at: format_utc_rfc3339(NOW),
        enabled: true,
    });
    e.backend.seed_balance_observation(BalanceObservation {
        id: e.auth.new_uuid(),
        org_id: e.org.clone(),
        treasury_id: e.tre.clone(),
        account_id: account,
        asset: STELLAR_USDC_ASSET_ID.to_owned(),
        height: "1".into(),
        block_hash: format!("0x{}", "ab".repeat(32)),
        observed: "1000".into(),
        observed_at: format_utc_rfc3339(NOW),
    });
    e.backend.seed_policy(PolicyVersion {
        id: e.auth.new_uuid(),
        org_id: e.org.clone(),
        treasury_id: e.tre.clone(),
        version: 1,
        rules: Rules {
            start: format_utc_rfc3339(NOW - 60),
            end: format_utc_rfc3339(NOW + 7200),
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            routes: vec![RouteId::CctpSepoliaStellarUsdcV1],
            beneficiaries: vec![key(e.k, 31).1],
            actions: vec![Action::Transfer],
            per_intent: "1000".into(),
            daily: "1000".into(),
            exposure: "1000".into(),
            fee_cap: "1".into(),
            native_cap: "1".into(),
            minimum: "1".into(),
            threshold: 2,
            approvers: vec![key(e.k, 11).1, key(e.k, 12).1, key(e.k, 14).1],
        },
        digest: format!("0x{}", "cd".repeat(32)),
        state: PolicyState::Active,
    });
}

#[tokio::test]
async fn c04_routes_fail_closed_without_a_database() {
    assert_unavailable(&["recurring", "payroll-runs", "webhook-endpoints"]).await;
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c04_recurring_proposes_once_per_period_and_never_pays() {
    let e = env(5).await;
    let (sid, _) = e.supplier().await;
    let body = |version: u32| {
        json!({"supplierId": sid, "payeeVersion": version, "asset": STELLAR_USDC_ASSET_ID,
               "amount": "400", "due": [NOW - 10, NOW + 100, NOW + 200]})
    };
    let v = e.ok(&e.admin, "/recurring", body(1)).await;
    let path = format!("/recurring/{}", v["id"].as_str().unwrap());
    let run = format!("{path}/run");
    let (st, v) = e.post(&e.admin, &run, json!({})).await;
    assert_eq!(st, 409, "no balance and no policy: {v}");
    fund(&e);
    let stale = e.ok(&e.admin, "/recurring", body(9)).await;
    let stale = format!("/recurring/{}/run", stale["id"].as_str().unwrap());
    let (st, v) = e.post(&e.admin, &stale, json!({})).await;
    assert_eq!(st, 409, "payee changed: {v}");

    let (one, two) = tokio::join!(
        e.post(&e.admin, &run, json!({})),
        e.post(&e.op, &run, json!({}))
    );
    assert_eq!((one.0, two.0), (200, 200), "{one:?} {two:?}");
    let mut results = [one.1["result"].clone(), two.1["result"].clone()];
    results.sort_by_key(Value::to_string);
    assert_eq!(results, [json!("NOTHING_DUE"), json!("PROPOSED")]);
    assert!(
        e.backend.store.read().unwrap().intents.is_empty(),
        "a proposal is never a payment"
    );
    assert_eq!(e.invoice_count().await, 0);

    e.auth.set_fixed_now_secs(NOW + 100);
    let skipped = e.ok(&e.admin, &format!("{path}/skip"), json!({})).await;
    assert_eq!(skipped["skippedDue"], json!(NOW + 100));
    assert_eq!(
        e.post(&e.admin, &format!("{path}/skip"), json!({})).await.0,
        409
    );
    assert_eq!(
        e.ok(&e.admin, &run, json!({})).await["result"],
        json!("SKIPPED")
    );
    e.ok(&e.admin, &format!("{path}/stop"), json!({})).await;
    e.auth.set_fixed_now_secs(NOW + 200);
    assert_eq!(
        e.ok(&e.admin, &run, json!({})).await["result"],
        json!("STOPPED")
    );

    assert_eq!(e.get(&e.other, &path).await.0, 404);
    assert_eq!(e.post(&e.aud, &run, json!({})).await.0, 403);
    let again = env(5).await;
    let (st, v) = again.get(&again.admin, &path).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["proposals"].as_array().unwrap().len(), 1);
    assert_eq!(v["stopped"], json!(true));
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c04_payroll_isolates_rows_and_reconciles() {
    let e = env(6).await;
    let row = |id: &str, gross: u32, cut: u32| {
        json!({"employeeId": id, "gross": gross.to_string(), "deductions": cut.to_string(),
               "net": (gross - cut).to_string()})
    };
    let body = json!({"period": "2026-12", "asset": STELLAR_USDC_ASSET_ID,
        "rows": [row(&e.staff.id, 500, 100), row(&e.op.id, 300, 0)]});
    assert_eq!(e.post(&e.op, "/payroll-runs", body.clone()).await.0, 403);
    let v = e.ok(&e.admin, "/payroll-runs", body.clone()).await;
    assert_eq!(
        v["summary"],
        json!({"employees": 2, "gross": "800", "deductions": "100", "net": "700"})
    );
    let id = v["id"].as_str().unwrap().to_owned();
    let replay = e.ok(&e.admin, "/payroll-runs", body.clone()).await;
    assert_eq!(replay["id"], v["id"]);
    let mut changed = body.clone();
    changed["rows"] = json!([row(&e.staff.id, 501, 100)]);
    assert_eq!(e.post(&e.admin, "/payroll-runs", changed).await.0, 409);
    let mut foreign = body.clone();
    foreign["period"] = json!("2027-01");
    foreign["rows"] = json!([row(&e.other.id, 10, 0)]);
    assert_eq!(e.post(&e.admin, "/payroll-runs", foreign).await.0, 404);

    let run = format!("/payroll-runs/{id}");
    let slip = |who: &str| format!("{run}/payslips/{who}");
    let (st, own) = e.get(&e.staff, &slip(&e.staff.id)).await;
    assert_eq!((st, own["net"].as_str()), (200, Some("400")), "{own}");
    assert_eq!(e.get(&e.staff, &slip(&e.op.id)).await.0, 404);
    assert_eq!(
        e.get(&e.admin, &slip(&e.staff.id)).await.0,
        404,
        "admins get totals only"
    );
    assert_eq!(e.get(&e.other, &slip(&e.staff.id)).await.0, 404);
    assert_eq!(e.get(&e.staff, &format!("{run}/summary")).await.0, 403);
    assert_eq!(
        e.get(&e.admin, &format!("{run}/summary")).await.1["net"],
        json!("700")
    );

    let export = format!("{run}/export");
    assert_eq!(e.get(&e.admin, &export).await.0, 403, "no export right yet");
    let mine = format!("/payroll-rights/{}", e.admin.id);
    let (st, v) = e.send(reqwest::Method::PUT, &e.admin, &mine, None).await;
    assert_eq!(
        (st, v["code"].as_str()),
        (403, Some("DUTY_CONFLICT")),
        "{v}"
    );
    // Another administrator grants it; here the row is written as they would.
    {
        let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.unwrap();
        sqlx::query(
            "INSERT INTO orb_payroll_right (org_id, treasury_id, user_id, granted_by, created_at) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, 1)",
        )
        .bind(&e.org)
        .bind(&e.tre)
        .bind(&e.admin.id)
        .bind(&e.op.id)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }
    let (st, v) = e.get(&e.admin, &export).await;
    assert_eq!(
        (st, v["rows"].as_array().map(Vec::len)),
        (200, Some(2)),
        "{v}"
    );
    let (st, v) = e.send(reqwest::Method::DELETE, &e.admin, &mine, None).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(e.get(&e.admin, &export).await.0, 403);
    let again = env(6).await;
    assert_eq!(
        again.get(&again.staff, &slip(&again.staff.id)).await.1["net"],
        json!("400")
    );
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c04_erp_import_is_durable_idempotent_and_can_only_hold() {
    let e = env(7).await;
    let (sid, pid) = e.supplier().await;
    let att = e.upload().await;
    let (erp, _) = key(e.k, 60);
    let public = hex_lower(&erp.verifying_key().to_bytes());
    assert_eq!(
        e.post(&e.op, "/erp-connections", json!({"publicKey": public}))
            .await
            .0,
        403
    );
    let v = e
        .ok(&e.admin, "/erp-connections", json!({"publicKey": public}))
        .await;
    let conn = v["id"].as_str().unwrap().to_owned();
    let body = |amount: &str| {
        json!({"supplierId": sid, "invoiceNumber": "ERP-1", "asset": STELLAR_USDC_ASSET_ID,
               "scale": 7, "amount": amount, "dueAt": DUE, "attachmentId": att["id"],
               "attachmentDigest": att["digest"]})
        .to_string()
    };
    let import = |amount: &str| {
        let b = body(amount);
        let msg = import_message(&e.org, &conn, "X-1", b.as_bytes());
        json!({"externalId": "X-1", "body": b, "signature": sign(&erp, &msg)})
    };
    let imports = format!("/erp-connections/{conn}/imports");
    let mut forged = import("100");
    forged["body"] = json!(body("999"));
    assert_eq!(e.post(&e.admin, &imports, forged).await.0, 422);
    let (one, two) = tokio::join!(
        e.post(&e.admin, &imports, import("100")),
        e.post(&e.op, &imports, import("100"))
    );
    let mut codes = [one.0, two.0];
    codes.sort_unstable();
    assert_eq!(codes, [200, 201], "{one:?} {two:?}");
    assert_eq!(one.1["obligationId"], two.1["obligationId"]);
    let inv = one.1["obligationId"].as_str().unwrap().to_owned();
    assert_eq!(e.invoice_count().await, 1);

    let events = format!("/erp-connections/{conn}/events");
    let event = |seq: u64, name: &str, status: ErpStatus| {
        let msg = event_message(&e.org, &conn, "X-1", seq, status);
        json!({"externalId": "X-1", "seq": seq, "status": name, "signature": sign(&erp, &msg)})
    };
    // Out of order: a gap holds until the missing event arrives.
    let v = e
        .ok(&e.admin, &events, event(2, "POSTED", ErpStatus::Posted))
        .await;
    assert_eq!(
        (v["gap"].as_bool(), v["holdsPayment"].as_bool()),
        (Some(true), Some(true))
    );
    let reserve = json!({"payeeId": pid, "legId": format!("0x{}", "01".repeat(32)),
                         "factId": format!("0x{}", "02".repeat(32)), "amount": "100"});
    let alloc_path = format!("/invoices/{inv}/allocations");
    assert_eq!(e.post(&e.admin, &alloc_path, reserve.clone()).await.0, 409);
    let v = e
        .ok(&e.admin, &events, event(1, "ON_HOLD", ErpStatus::OnHold))
        .await;
    assert_eq!(
        (v["status"].as_str(), v["holdsPayment"].as_bool()),
        (Some("POSTED"), Some(false))
    );
    let a = e.ok(&e.admin, &alloc_path, reserve).await;
    let check = format!("/allocations/{}/dispatch-check", a["id"].as_str().unwrap());
    e.ok(&e.op, &check, json!({})).await;

    // A second authentic body or status for the same identity conflicts and holds.
    assert_eq!(e.post(&e.admin, &imports, import("200")).await.0, 409);
    assert_eq!(e.post(&e.op, &check, json!({})).await.0, 409);
    let other = event(1, "CANCELLED", ErpStatus::Cancelled);
    assert_eq!(e.post(&e.admin, &events, other).await.0, 409);

    let object = format!("/erp-connections/{conn}/objects/X-1");
    assert_eq!(e.get(&e.other, &object).await.0, 404);
    let again = env(7).await;
    let (st, v) = again.get(&again.aud, &object).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(
        (v["obligationId"].as_str(), v["holdsPayment"].as_bool()),
        (Some(&*inv), Some(true))
    );
    let replay = again.ok(&again.admin, &imports, import("100")).await;
    assert_eq!(replay["result"], json!("EXISTING"));
    assert_eq!(again.invoice_count().await, 1);
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c04_webhooks_need_ownership_and_stop_after_thirty_days() {
    let e = env(8).await;
    e.auth.set_webhook_key_for_test(Some([7; 32]));
    for url in [
        "http://hooks.example.com/x",
        "https://127.0.0.1/x",
        "https://localhost/x",
        "https://printer.local/x",
        "https://user@hooks.example.com/x",
        "https://hooks.example.com:8443/x",
    ] {
        assert_eq!(
            e.post(&e.admin, "/webhook-endpoints", json!({"url": url}))
                .await
                .0,
            400,
            "{url}"
        );
    }
    let url = json!({"url": "https://hooks.example.com/x"});
    assert_eq!(
        e.post(&e.op, "/webhook-endpoints", url.clone()).await.0,
        403
    );
    // No key: nothing is registered.
    e.auth.set_webhook_key_for_test(None);
    assert_eq!(
        e.post(&e.admin, "/webhook-endpoints", url.clone()).await.0,
        503
    );
    e.auth.set_webhook_key_for_test(Some([7; 32]));
    let v = e.ok(&e.admin, "/webhook-endpoints", url).await;
    let hook = format!("/webhook-endpoints/{}", v["id"].as_str().unwrap());
    let secret: [u8; 32] = unhex(v["secret"].as_str().unwrap()).unwrap();
    let challenge: [u8; 32] = unhex(v["challenge"].as_str().unwrap()).unwrap();
    let verify = format!("{hook}/verify");
    let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.unwrap();
    let rows: Vec<String> = sqlx::query_scalar("SELECT secret FROM orb_webhook_endpoint")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    drop(tx);
    let plain = v["secret"].as_str().unwrap();
    assert!(
        rows.iter()
            .all(|s| s.starts_with("v1:") && !s.contains(plain)),
        "secret is sealed at rest"
    );
    assert_eq!(rows.len(), 1);
    let wrong = json!({"status": 200, "answer": "echo"});
    assert_eq!(e.post(&e.admin, &verify, wrong).await.0, 422);
    e.ok(
        &e.admin,
        &verify,
        json!({"status": 200, "answer": ownership_answer(&secret, &challenge)}),
    )
    .await;

    // An ERP event enqueues one signed delivery; no sender runs here.
    let (erp, _) = key(e.k, 60);
    let public = hex_lower(&erp.verifying_key().to_bytes());
    let v = e
        .ok(&e.admin, "/erp-connections", json!({"publicKey": public}))
        .await;
    let conn = v["id"].as_str().unwrap();
    let msg = event_message(&e.org, conn, "W-1", 1, ErpStatus::Posted);
    let event =
        json!({"externalId": "W-1", "seq": 1, "status": "POSTED", "signature": sign(&erp, &msg)});
    let events = format!("/erp-connections/{conn}/events");
    e.ok(&e.admin, &events, event.clone()).await;
    e.ok(&e.admin, &events, event).await;
    let list = format!("{hook}/deliveries");
    let (st, v) = e.get(&e.admin, &list).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(
        (v["items"].as_array().map(Vec::len), v["sending"].as_str()),
        (Some(1), Some("ENABLED"))
    );
    let id = v["items"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(e.get(&e.other, &list).await.0, 404);

    // Accelerated clock: retries stop inside the 30-day window and dead-letter.
    let (mut now, mut attempts) = (NOW, 0);
    loop {
        let due = crate::c04::record_attempt(&e.backend, &e.org, &id, Some(500), now, "t")
            .await
            .unwrap();
        if !due {
            break;
        }
        attempts += 1;
        let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.unwrap();
        let r = sqlx::query("SELECT state, next_at FROM orb_webhook_delivery WHERE id = $1::uuid")
            .bind(&id)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        match r.get::<Option<i64>, _>("next_at") {
            Some(at) => {
                assert!((at as u64) < NOW + crate::c04::RETRY_WINDOW_SECS);
                now = at as u64;
            }
            None => assert_eq!(r.get::<String, _>("state"), "DEAD_LETTER"),
        }
        assert!(attempts < 100, "bounded");
    }
    assert!(attempts > 30, "{attempts}");
    let (_, v) = e.get(&e.admin, &list).await;
    assert_eq!(v["items"][0]["state"], json!("DEAD_LETTER"), "{v}");
    let (st, v) = e.send(reqwest::Method::DELETE, &e.admin, &hook, None).await;
    assert_eq!(st, 200, "{v}");
}

type Sent = (SocketAddr, String, [(&'static str, String); 4], String);

/// Stands in for DNS and the receiver. Nothing leaves the process.
#[derive(Default)]
struct Double {
    ips: Mutex<Vec<IpAddr>>,
    replies: Mutex<Vec<(u16, String)>>,
    sent: Mutex<Vec<Sent>>,
}

impl Net for Double {
    async fn resolve(&self, _: &str) -> Vec<IpAddr> {
        self.ips.lock().unwrap().clone()
    }

    async fn post(
        &self,
        _: &str,
        addr: SocketAddr,
        url: &str,
        headers: [(&'static str, String); 4],
        body: String,
    ) -> Option<(u16, String)> {
        self.sent
            .lock()
            .unwrap()
            .push((addr, url.to_owned(), headers, body));
        tokio::task::yield_now().await;
        self.replies.lock().unwrap().pop()
    }
}

#[tokio::test]
async fn c04_webhook_probe_needs_the_answer_from_a_public_address() {
    let (secret, challenge) = ([3; 32], [4; 32]);
    let endpoint =
        || Endpoint::register("https://hooks.example.com/x", secret, challenge, NOW).unwrap();
    let net = Double::default();
    for ips in [
        vec![],
        vec!["127.0.0.1"],
        vec!["169.254.169.254"],
        vec!["93.184.216.34", "10.0.0.1"],
        vec!["::1"],
    ] {
        *net.ips.lock().unwrap() = ips.iter().map(|i| i.parse().unwrap()).collect();
        assert!(!probe(&net, &mut endpoint(), "id", NOW).await, "{ips:?}");
    }
    assert!(net.sent.lock().unwrap().is_empty(), "nothing was sent");

    *net.ips.lock().unwrap() = vec!["93.184.216.34".parse().unwrap()];
    for reply in [(302, String::new()), (200, "echo".into())] {
        net.replies.lock().unwrap().push(reply);
        assert!(!probe(&net, &mut endpoint(), "id", NOW).await);
    }
    net.replies
        .lock()
        .unwrap()
        .push((200, ownership_answer(&secret, &challenge)));
    assert!(probe(&net, &mut endpoint(), "id", NOW).await);
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c04_webhook_sender_signs_retries_and_sends_once() {
    let e = env(14).await;
    e.auth.set_webhook_key_for_test(Some([7; 32]));
    let url = json!({"url": "https://hooks.example.com/x"});
    let v = e.ok(&e.admin, "/webhook-endpoints", url).await;
    let hook = format!("/webhook-endpoints/{}", v["id"].as_str().unwrap());
    let secret: [u8; 32] = unhex(v["secret"].as_str().unwrap()).unwrap();
    let challenge: [u8; 32] = unhex(v["challenge"].as_str().unwrap()).unwrap();
    let answer = json!({"status": 200, "answer": ownership_answer(&secret, &challenge)});
    e.ok(&e.admin, &format!("{hook}/verify"), answer).await;
    let (erp, _) = key(e.k, 60);
    let public = hex_lower(&erp.verifying_key().to_bytes());
    let v = e
        .ok(&e.admin, "/erp-connections", json!({"publicKey": public}))
        .await;
    let conn = v["id"].as_str().unwrap();
    let msg = event_message(&e.org, conn, "W-1", 1, ErpStatus::Posted);
    let event =
        json!({"externalId": "W-1", "seq": 1, "status": "POSTED", "signature": sign(&erp, &msg)});
    e.ok(&e.admin, &format!("/erp-connections/{conn}/events"), event)
        .await;
    let list = format!("{hook}/deliveries");

    // The name now resolves inside the network: no request, one recorded failed attempt.
    let net = Double::default();
    *net.ips.lock().unwrap() = vec!["10.0.0.1".parse().unwrap()];
    assert_eq!(send_due(&net, &e.auth, &e.backend).await, 1);
    assert!(net.sent.lock().unwrap().is_empty());
    let (_, v) = e.get(&e.admin, &list).await;
    assert_eq!(v["items"][0]["attempts"], json!(1), "{v}");
    assert_eq!(v["items"][0]["state"], json!("PENDING"));
    assert_eq!(send_due(&net, &e.auth, &e.backend).await, 0, "backoff");

    // Two senders at once: the lease lets one of them send.
    e.auth.advance_time_secs(60);
    *net.ips.lock().unwrap() = vec!["93.184.216.34".parse().unwrap()];
    net.replies.lock().unwrap().push((204, String::new()));
    let (a, b) = tokio::join!(
        send_due(&net, &e.auth, &e.backend),
        send_due(&net, &e.auth, &e.backend)
    );
    assert_eq!(a + b, 1);
    let (addr, to, headers, body) = net.sent.lock().unwrap().pop().unwrap();
    assert_eq!(addr, "93.184.216.34:443".parse().unwrap());
    assert_eq!(to, "https://hooks.example.com/x");
    let [_, (_, id), (_, stamp), (_, sig)] = headers;
    let now = e.auth.now_secs();
    assert_eq!(stamp, now.to_string(), "signed at send time");
    ReplayGuard::default()
        .check(
            &secret,
            &id,
            stamp.parse().unwrap(),
            body.as_bytes(),
            &sig,
            now,
        )
        .expect("receiver accepts");
    let (_, v) = e.get(&e.admin, &list).await;
    assert_eq!(v["items"][0]["state"], json!("DELIVERED"), "{v}");
    assert_eq!(v["items"][0]["lastStatus"], json!(204));
    assert_eq!(v["items"][0]["signature"], json!(sig));
}

/// Registers and verifies one endpoint, then raises one ERP event for it.
async fn webhook_with_one_event(e: &Env) {
    e.auth.set_webhook_key_for_test(Some([7; 32]));
    let url = json!({"url": "https://hooks.example.com/x"});
    let v = e.ok(&e.admin, "/webhook-endpoints", url).await;
    let hook = format!("/webhook-endpoints/{}", v["id"].as_str().unwrap());
    let secret: [u8; 32] = unhex(v["secret"].as_str().unwrap()).unwrap();
    let challenge: [u8; 32] = unhex(v["challenge"].as_str().unwrap()).unwrap();
    let answer = json!({"status": 200, "answer": ownership_answer(&secret, &challenge)});
    e.ok(&e.admin, &format!("{hook}/verify"), answer).await;
    let (erp, _) = key(e.k, 60);
    let public = hex_lower(&erp.verifying_key().to_bytes());
    let v = e
        .ok(&e.admin, "/erp-connections", json!({"publicKey": public}))
        .await;
    let conn = v["id"].as_str().unwrap();
    let msg = event_message(&e.org, conn, "W-1", 1, ErpStatus::Posted);
    let event =
        json!({"externalId": "W-1", "seq": 1, "status": "POSTED", "signature": sign(&erp, &msg)});
    e.ok(&e.admin, &format!("/erp-connections/{conn}/events"), event)
        .await;
}

/// Answers only once two requests are in flight together.
struct Together(tokio::sync::Barrier);

impl Net for Together {
    async fn resolve(&self, _: &str) -> Vec<IpAddr> {
        vec!["93.184.216.34".parse().unwrap()]
    }

    async fn post(
        &self,
        _: &str,
        _: SocketAddr,
        _: &str,
        _: [(&'static str, String); 4],
        _: String,
    ) -> Option<(u16, String)> {
        self.0.wait().await;
        Some((204, String::new()))
    }
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c04_one_slow_tenant_does_not_hold_up_another() {
    let (a, b) = (env(15).await, env(16).await);
    webhook_with_one_event(&a).await;
    webhook_with_one_event(&b).await;
    a.auth.seed_org(&b.org, "second tenant");
    let net = Together(tokio::sync::Barrier::new(2));
    let pass = send_due(&net, &a.auth, &a.backend);
    let sent = tokio::time::timeout(std::time::Duration::from_secs(10), pass).await;
    assert_eq!(sent.expect("sent one at a time"), 2);
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_c04_webhook_endpoints_are_capped_per_organization() {
    let e = env(17).await;
    e.auth.set_webhook_key_for_test(Some([7; 32]));
    let url = json!({"url": "https://hooks.example.com/x"});
    let mut first = None;
    for _ in 0..crate::c04::MAX_ENDPOINTS_PER_ORG {
        let v = e.ok(&e.admin, "/webhook-endpoints", url.clone()).await;
        first.get_or_insert(v["id"].as_str().unwrap().to_owned());
    }
    let (st, v) = e.post(&e.admin, "/webhook-endpoints", url.clone()).await;
    assert_eq!(st, 409, "{v}");
    // Disabling one frees its place.
    let hook = format!("/webhook-endpoints/{}", first.unwrap());
    let (st, v) = e.send(reqwest::Method::DELETE, &e.admin, &hook, None).await;
    assert_eq!(st, 200, "{v}");
    e.ok(&e.admin, "/webhook-endpoints", url).await;
}
