//! Regressions from the static review, through the router against PostgreSQL 17. `env(k)` called
//! twice gives two API instances sharing one database.
use super::e06_b08_tests::{env, key, sign, Env, Sess, DUE, NOW, ORIGIN};
use super::e06_c02_tests::{account, asset, observe};
use crate::auth::{hex_lower, CSRF_HEADER};
use crate::b08::unhex;
use crate::c04::{event_message, import_message, ownership_answer, ErpStatus};
use crate::treasury::STELLAR_USDC_ASSET_ID;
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

// ---- HAfix: two API instances -------------------------------------------------------------------

async fn keyed(e: &Env, s: &Sess, path: &str, key: &str, body: &Value) -> (u16, Value) {
    let r = e
        .http
        .post(format!("{}{path}", e.base))
        .header("Origin", ORIGIN)
        .header("Cookie", &s.cookie)
        .header(CSRF_HEADER, &s.csrf)
        .header("idempotency-key", key)
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// Holds back every write to `table` (reads pass) until the returned transaction ends, so two
/// requests are both past their checks before either one writes.
async fn hold_writes(e: &Env, table: &str) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut tx = e.backend.pg.as_ref().unwrap().pool().begin().await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "LOCK TABLE {table} IN EXCLUSIVE MODE"
    )))
    .execute(&mut *tx)
    .await
    .expect("lock");
    tx
}

async fn release_later(tx: sqlx::Transaction<'static, sqlx::Postgres>) {
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    tx.commit().await.expect("release");
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_hafix_concurrent_instances_do_not_fork_the_audit_chain() {
    let a = env(0xe7).await;
    let body = |n: &str| json!({"name": n, "ownerId": a.admin.id});
    a.ok(&a.admin, "/suppliers", body("Audit A")).await;
    // A second process appends under the audit lock. Two `env`s cannot stand in for it: they
    // share the in-process sync gates, which serialize them before the database is reached.
    let mut other = crate::b08::tx(&a.backend, &a.org, "t").await.expect("tx");
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1), hashtext($2))")
        .bind(&a.org)
        .bind(&a.tre)
        .execute(&mut *other)
        .await
        .expect("lock");
    sqlx::query(
        "INSERT INTO orb_audit_event (id, org_id, treasury_id, actor, kind, evidence_id, previous, digest, trace_id, occurred_at) \
         SELECT gen_random_uuid(), org_id, treasury_id, actor, kind, evidence_id, digest, $2, trace_id, occurred_at \
         FROM orb_audit_event WHERE treasury_id = $1::uuid ORDER BY row_no DESC LIMIT 1",
    )
    .bind(&a.tre)
    .bind(format!("0x{}", "5a".repeat(32)))
    .execute(&mut *other)
    .await
    .expect("append");
    let (posted, ()) = tokio::join!(a.post(&a.admin, "/suppliers", body("Audit B")), async {
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        other.commit().await.expect("commit");
    });
    assert_eq!(posted.0, 201, "{}", posted.1);
    // Memory must hold the re-chained event, so the next write still persists.
    a.ok(&a.admin, "/suppliers", body("Audit C")).await;
    let mut tx = crate::b08::tx(&a.backend, &a.org, "t").await.expect("tx");
    let (events, heads): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE NOT EXISTS (SELECT 1 FROM orb_audit_event n \
         WHERE n.treasury_id = e.treasury_id AND n.previous = e.digest)) \
         FROM orb_audit_event e WHERE treasury_id = $1::uuid",
    )
    .bind(&a.tre)
    .fetch_one(&mut *tx)
    .await
    .expect("count");
    assert_eq!((events, heads), (4, 1));
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_hafix_supplier_and_treasury_keys_survive_the_process() {
    let a = env(0xe8).await;
    let v = a
        .ok(
            &a.admin,
            "/suppliers",
            json!({"name": "Keys Ltd", "ownerId": a.admin.id}),
        )
        .await;
    let sid = v["id"].as_str().unwrap();
    let p = a
        .ok(
            &a.admin,
            &format!("/suppliers/{sid}/payees"),
            json!({"revision": 1, "network": "stellar:testnet",
                   "asset": crate::treasury::STELLAR_USDC_ASSET_ID, "address": key(a.k, 31).1}),
        )
        .await;
    // Supplier route (its own transaction) and treasury route (the snapshot transaction).
    let challenge = format!("/payees/{}/challenge", p["id"].as_str().unwrap());
    let policy = json!({"rules": {"start": "2026-01-01T00:00:00Z", "end": "2030-01-01T00:00:00Z",
        "asset": asset(&a), "routes": ["cctp-sepolia-stellar-usdc-v1"], "beneficiaries": [key(a.k, 31).1],
        "actions": ["TRANSFER"], "perIntent": "10", "daily": "10", "exposure": "10",
        "feeCap": "1", "nativeCap": "1", "minimum": "1", "threshold": 1, "approvers": [key(a.k, 31).1]}});
    let calls = [
        ("/policies".to_owned(), policy, false),
        (challenge, json!({"revision": 2}), true),
    ];
    let keys = [a.auth.new_uuid(), a.auth.new_uuid()];
    for ((path, body, by_op), k) in calls.iter().zip(&keys) {
        let s = if *by_op { &a.op } else { &a.admin };
        let (st, v) = keyed(&a, s, path, k, body).await;
        assert!(st < 300, "{path}: {st} {v}");
    }
    // A process that never saw the replies.
    let b = env(0xe8).await;
    for ((path, body, by_op), k) in calls.iter().zip(&keys) {
        let s = if *by_op { &b.op } else { &b.admin };
        let (st, v) = keyed(&b, s, path, k, body).await;
        assert_eq!(st, 409, "{path}: {v}");
    }
}

/// Both test instances share this process, so the other process is played by hand: it holds the
/// database lock, narrows the caller, and lets go.
#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_hafix_narrowing_is_serialized_across_processes() {
    let e = env(0xe9).await;
    e.auth.seed_treasury(&e.org, &e.tre);
    let pg = e.backend.pg.as_ref().unwrap();
    let mut other = pg.pool().begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('orbitra.narrowing:' || $1, 0))")
        .bind(&e.org)
        .execute(&mut *other)
        .await
        .expect("lock");
    let path = format!("/members/{}", e.op.id);
    let (got, ()) = tokio::join!(
        e.send(
            reqwest::Method::PUT,
            &e.admin,
            &path,
            Some(json!({"role": "AUDITOR"}))
        ),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
            pg.upsert_treasury_member(&e.org, &e.tre, &e.admin.id, &e.staff.id)
                .await
                .expect("narrow");
            other.commit().await.expect("release");
        },
    );
    assert_eq!(got.0, 403, "{}", got.1);
}

/// Every insert into `table` for this organization fails until the trigger is dropped.
async fn refuse_inserts(e: &Env, table: &str, on: bool) {
    let name = format!("hafix_refuse_{}", e.k);
    let sql = if on {
        format!(
            "CREATE OR REPLACE FUNCTION hafix_refuse() RETURNS trigger LANGUAGE plpgsql \
             AS 'BEGIN RAISE EXCEPTION ''injected''; END'; \
             CREATE TRIGGER {name} BEFORE INSERT ON {table} FOR EACH ROW \
             WHEN (NEW.org_id = '{}') EXECUTE FUNCTION hafix_refuse()",
            e.org
        )
    } else {
        format!("DROP TRIGGER {name} ON {table}")
    };
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(e.backend.pg.as_ref().unwrap().pool())
        .await
        .expect("trigger");
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_hafix_failed_batch_and_import_can_retry_the_same_key() {
    let e = env(0xea).await;
    let (sid, _) = e.supplier().await;
    let att = e.upload().await;
    let (a, d) = (att["id"].as_str().unwrap(), att["digest"].as_str().unwrap());
    let csv = format!(
        "{}\n{sid},HA-1,{STELLAR_USDC_ASSET_ID},7,100,{DUE},{a},{d}\n",
        crate::b08::CSV_HEADER.join(",")
    );
    let dry = e
        .ok(&e.admin, "/invoice-batches/dry-run", json!({"csv": csv}))
        .await;
    let (erp, _) = key(e.k, 60);
    let public = hex_lower(&erp.verifying_key().to_bytes());
    let v = e
        .ok(&e.admin, "/erp-connections", json!({"publicKey": public}))
        .await;
    let conn = v["id"].as_str().unwrap();
    let row = json!({"supplierId": sid, "invoiceNumber": "HA-ERP", "asset": STELLAR_USDC_ASSET_ID,
        "scale": 7, "amount": "100", "dueAt": DUE, "attachmentId": a, "attachmentDigest": d})
    .to_string();
    let msg = import_message(&e.org, conn, "X-1", row.as_bytes());
    let calls = [
        (
            "/invoice-batches".to_owned(),
            json!({"csv": csv, "digest": dry["digest"]}),
        ),
        (
            format!("/erp-connections/{conn}/imports"),
            json!({"externalId": "X-1", "body": row, "signature": sign(&erp, &msg)}),
        ),
    ];
    for (n, (path, body)) in calls.iter().enumerate() {
        let k = e.auth.new_uuid();
        refuse_inserts(&e, "orb_invoice", true).await;
        let (st, v) = keyed(&e, &e.admin, path, &k, body).await;
        refuse_inserts(&e, "orb_invoice", false).await;
        assert_eq!(st, 503, "{path}: {v}");
        let (st, v) = keyed(&e, &e.admin, path, &k, body).await;
        assert!(st == 200 || st == 201, "{path}: {st} {v}");
        assert_eq!(e.invoice_count().await, n + 1, "{path}");
    }
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_hafix_unusable_webhook_key_keeps_the_delivery_pending() {
    let e = env(0xeb).await;
    e.auth.set_webhook_key_for_test(Some([7; 32]));
    let url = json!({"url": "https://hooks.example.com/x"});
    let v = e.ok(&e.admin, "/webhook-endpoints", url).await;
    let hook = format!("/webhook-endpoints/{}", v["id"].as_str().unwrap());
    let secret: [u8; 32] = unhex(v["secret"].as_str().unwrap()).unwrap();
    let challenge: [u8; 32] = unhex(v["challenge"].as_str().unwrap()).unwrap();
    let answer = ownership_answer(&secret, &challenge);
    e.ok(
        &e.admin,
        &format!("{hook}/verify"),
        json!({"status": 200, "answer": answer}),
    )
    .await;
    let (erp, _) = key(e.k, 60);
    let public = hex_lower(&erp.verifying_key().to_bytes());
    let v = e
        .ok(&e.admin, "/erp-connections", json!({"publicKey": public}))
        .await;
    let conn = v["id"].as_str().unwrap();
    // Unset, then rotated.
    for (seq, unusable) in [(1, None), (2, Some([8; 32]))] {
        e.auth.set_webhook_key_for_test(unusable);
        let msg = event_message(&e.org, conn, "W-1", seq, ErpStatus::Posted);
        let event = json!({"externalId": "W-1", "seq": seq, "status": "POSTED",
                           "signature": sign(&erp, &msg)});
        e.ok(&e.admin, &format!("/erp-connections/{conn}/events"), event)
            .await;
    }
    let (st, v) = e.get(&e.admin, &format!("{hook}/deliveries")).await;
    assert_eq!(st, 200, "{v}");
    let states: Vec<_> = v["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|i| i["state"].as_str())
        .collect();
    assert_eq!(states, [Some("PENDING"); 2], "{v}");
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_hafix_supplier_lock_wait_is_bounded() {
    let e = env(0xec).await;
    let mut other = e.backend.pg.as_ref().unwrap().pool().begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('orbitra.supplier:' || $1, 0))")
        .bind(&e.org)
        .execute(&mut *other)
        .await
        .expect("lock");
    let got = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        crate::suppliers::lock_state(&e.backend, &e.org, "t"),
    )
    .await
    .expect("the wait never ended");
    assert!(got.is_err());
}

// ---- IDEMfix: the key commits with the effect ---------------------------------------------------
// Each test fails the step after the effect, as a crash there would, then repeats the request.

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_idemfix_direct_route_key_commits_with_its_row() {
    let a = env(0xed).await;
    let b = env(0xed).await;
    let body = json!({"name": "Ops", "asset": STELLAR_USDC_ASSET_ID, "limit": "100"});
    let k = a.auth.new_uuid();
    // The snapshot sync that used to store the key fails; the route's own transaction does not.
    refuse_inserts(&a, "orb_audit_event", true).await;
    let (st, v) = keyed(&a, &a.admin, "/departments", &k, &body).await;
    refuse_inserts(&a, "orb_audit_event", false).await;
    assert_eq!(st, 503, "{v}");
    let (st, v) = keyed(&b, &b.admin, "/departments", &k, &body).await;
    assert_eq!(st, 409, "{v}");
    let mut tx = crate::b08::tx(&a.backend, &a.org, "t").await.expect("tx");
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM orb_department_budget WHERE treasury_id = $1::uuid",
    )
    .bind(&a.tre)
    .fetch_one(&mut *tx)
    .await
    .expect("count");
    assert_eq!(rows, 1);
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_idemfix_store_method_key_commits_with_its_row() {
    let a = env(0xee).await;
    let b = env(0xee).await;
    let receipt = a.auth.new_uuid();
    a.backend
        .pg
        .as_ref()
        .unwrap()
        .insert_share(
            &crate::reports::ShareRec {
                receipt_id: receipt.clone(),
                org_id: a.org.clone(),
                treasury_id: a.tre.clone(),
                intent_id: a.auth.new_uuid(),
                token_digest: format!("0x{}", "ee".repeat(32)),
                actor_id: a.admin.id.clone(),
                consent_id: a.auth.new_uuid(),
                projection: json!({}),
                created_at_secs: NOW,
                expires_at_secs: NOW + 100,
                revoked: false,
            },
            None,
        )
        .await
        .expect("share");
    let k = a.auth.new_uuid();
    let revoke = |e: &Env| {
        e.http
            .delete(format!("{}/shares/{receipt}", e.base))
            .header("Origin", ORIGIN)
            .header("Cookie", &e.op.cookie)
            .header(CSRF_HEADER, &e.op.csrf)
            .header("idempotency-key", &k)
            .send()
    };
    refuse_inserts(&a, "orb_audit_event", true).await;
    let first = revoke(&a).await.unwrap().status().as_u16();
    refuse_inserts(&a, "orb_audit_event", false).await;
    assert_eq!(first, 503);
    assert_eq!(revoke(&b).await.unwrap().status().as_u16(), 409);
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_idemfix_batch_invoices_commit_with_the_batch_row() {
    let e = env(0xef).await;
    let (sid, _) = e.supplier().await;
    let att = e.upload().await;
    let (a, d) = (att["id"].as_str().unwrap(), att["digest"].as_str().unwrap());
    let csv = format!(
        "{}\n{sid},ID-1,{STELLAR_USDC_ASSET_ID},7,100,{DUE},{a},{d}\n",
        crate::b08::CSV_HEADER.join(",")
    );
    let dry = e
        .ok(&e.admin, "/invoice-batches/dry-run", json!({"csv": csv}))
        .await;
    let body = json!({"csv": csv, "digest": dry["digest"]});
    let k = e.auth.new_uuid();
    refuse_inserts(&e, "orb_invoice_batch", true).await;
    let (st, v) = keyed(&e, &e.admin, "/invoice-batches", &k, &body).await;
    refuse_inserts(&e, "orb_invoice_batch", false).await;
    assert_eq!(st, 503, "{v}");
    assert_eq!(
        e.invoice_count().await,
        0,
        "no invoice without its batch row"
    );
    let (st, v) = keyed(&e, &e.admin, "/invoice-batches", &k, &body).await;
    assert_eq!(st, 201, "{v}");
    assert_eq!(e.invoice_count().await, 1);
}
