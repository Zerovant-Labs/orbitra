//! B08-service: invoice controls through the router against PostgreSQL 17 (B2B-06..10, 13, 14).
use super::*;
use crate::auth::{
    base64_decode, base64_encode, format_utc_rfc3339, handle_challenge, handle_verify, hex_lower,
    sign_local_challenge, AuthState, CSRF_HEADER,
};
use crate::b08::{decision_message, verdict_message, DocKind, Document, Line, Verdict};
use crate::treasury::{BackendState, IntentAggregate, PreparationRecord, STELLAR_USDC_ASSET_ID};
use axum::http::header;
use ed25519_dalek::{Signer, SigningKey};
use orbitra_rail_common::{
    BoundIntent, Intent, NetworkId, Organization, Phase, Reservation, ReservationState, Role,
    Status, Treasury, User,
};
use serde_json::{json, Value};

pub(super) const ORIGIN: &str = "http://localhost:3000";
pub(super) const NOW: u64 = 1_797_897_600;
pub(super) const DUE: &str = "2027-01-15T00:00:00Z";

pub(super) fn key(k: u8, seed: u8) -> (SigningKey, String) {
    let mut bytes = [seed; 32];
    bytes[0] = k;
    let sk = SigningKey::from_bytes(&bytes);
    let a = stellar_strkey::ed25519::PublicKey(sk.verifying_key().to_bytes()).to_string();
    (sk, a)
}

pub(super) fn sign(sk: &SigningKey, msg: &[u8; 32]) -> String {
    hex_lower(&sk.sign(msg).to_bytes())
}

#[derive(Clone)]
pub(super) struct Sess {
    pub cookie: String,
    pub csrf: String,
    pub id: String,
}

pub(super) struct Env {
    pub k: u8,
    pub org: String,
    pub tre: String,
    pub base: String,
    pub auth: AuthState,
    pub backend: BackendState,
    pub http: reqwest::Client,
    pub admin: Sess,
    pub op: Sess,
    pub aud: Sess,
    pub staff: Sess,
    pub other: Sess,
}

pub(super) fn uid(k: u8, n: u8) -> String {
    format!("0b080000-0000-4000-8000-0000{k:02x}0000{n:02x}")
}

pub(super) async fn login(auth: &AuthState, org: &str, k: u8, seed: u8, id: &str) -> Sess {
    let wallet = key(k, seed).1;
    let mut hd = axum::http::HeaderMap::new();
    hd.insert(header::ORIGIN, ORIGIN.parse().unwrap());
    hd.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    let body = format!(r#"{{"orgId":"{org}","wallet":"{wallet}","kind":"SEP10"}}"#);
    let r = handle_challenge(auth, &hd, body.as_bytes(), "t")
        .await
        .unwrap();
    let b = axum::body::to_bytes(r.into_body(), 16_384).await.unwrap();
    let ch: orbitra_rail_common::Challenge = serde_json::from_slice(&b).unwrap();
    let sig = sign_local_challenge(&wallet, &ch.payload);
    let vb = format!(r#"{{"challengeId":"{}","signature":"{sig}"}}"#, ch.id);
    let v = handle_verify(auth, &hd, vb.as_bytes(), "t").await.unwrap();
    Sess {
        cookie: v.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned(),
        csrf: v.headers()[CSRF_HEADER].to_str().unwrap().to_owned(),
        id: id.to_owned(),
    }
}

/// A fresh process over the shared database. Calling it again with the same `k` is a restart.
pub(super) async fn env(k: u8) -> Env {
    let url = std::env::var("ORBITRA_TEST_DATABASE_URL").expect("ORBITRA_TEST_DATABASE_URL");
    let pg = crate::pg::PgStore::connect(&url).await.expect("connect");
    pg.ensure_schema().await.expect("schema");
    let (org, other_org, tre) = (uid(k, 1), uid(k, 2), uid(k, 3));
    let auth = AuthState::empty(ORIGIN);
    auth.set_fixed_now_secs(NOW);
    let mut backend = BackendState::empty();
    let created = "2026-12-18T12:00:00Z";
    for (o, name) in [(&org, "B08 A"), (&other_org, "B08 X")] {
        auth.seed_org(o, name);
        backend.seed_org(o, name, created);
        pg.bootstrap_org(&Organization {
            id: o.clone(),
            name: name.into(),
            created_at: created.into(),
        })
        .await
        .expect("org");
    }
    // admin, two operators (op reviews), auditor, employee, foreign admin
    let people = [
        (11u8, &org, Role::Admin),
        (12, &org, Role::Operator),
        (13, &org, Role::Auditor),
        (14, &org, Role::Operator),
        (15, &other_org, Role::Admin),
    ];
    for (seed, o, role) in people {
        let user = User {
            id: uid(k, seed),
            org_id: o.clone(),
            wallet: key(k, seed).1,
            role,
            enabled: true,
        };
        pg.bootstrap_user(&user).await.expect("user");
        auth.seed_user(user);
    }
    backend.pg = Some(pg);
    backend.seed_treasury(
        Treasury {
            id: tre.clone(),
            org_id: org.clone(),
            name: "T".into(),
            contract: stellar_strkey::Contract([k; 32]).to_string(),
            epoch: format!("0x{}", "11".repeat(32)),
            paused: false,
            created_at: created.into(),
        },
        vec![],
        vec![],
    );
    // The treasury row exists before any request, as it does once a treasury is created.
    let pg = backend.pg.as_ref().unwrap();
    // Hydrate first, as a restarted server does, so the audit chain continues where it stopped.
    pg.refresh_org_projection(&auth, &backend, &org)
        .await
        .expect("hydrate");
    pg.sync_from_backend(&backend).await.expect("sync");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router_with_backend(auth.clone(), Some(backend.clone()));
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Env {
        k,
        base: format!("http://{addr}/api/v1/treasuries/{tre}"),
        admin: login(&auth, &org, k, 11, &uid(k, 11)).await,
        op: login(&auth, &org, k, 12, &uid(k, 12)).await,
        aud: login(&auth, &org, k, 13, &uid(k, 13)).await,
        staff: login(&auth, &org, k, 14, &uid(k, 14)).await,
        other: login(&auth, &other_org, k, 15, &uid(k, 15)).await,
        org,
        tre,
        auth,
        backend,
        http: reqwest::Client::new(),
    }
}

impl Env {
    pub async fn send(
        &self,
        method: reqwest::Method,
        s: &Sess,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        let mut r = self
            .http
            .request(method, format!("{}{path}", self.base))
            .header("Origin", ORIGIN)
            .header("Cookie", &s.cookie)
            .header(CSRF_HEADER, &s.csrf)
            .header("idempotency-key", self.auth.new_uuid());
        if let Some(b) = body {
            r = r
                .header("Content-Type", "application/json")
                .body(b.to_string());
        }
        let r = r.send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    pub async fn post(&self, s: &Sess, path: &str, body: Value) -> (u16, Value) {
        self.send(reqwest::Method::POST, s, path, Some(body)).await
    }
    pub async fn get(&self, s: &Sess, path: &str) -> (u16, Value) {
        self.send(reqwest::Method::GET, s, path, None).await
    }
    /// A request that must succeed.
    pub async fn ok(&self, s: &Sess, path: &str, body: Value) -> Value {
        let (st, v) = self.post(s, path, body).await;
        assert!(st == 200 || st == 201, "{path}: {st} {v}");
        v
    }
    pub async fn upload(&self) -> Value {
        let r = self
            .http
            .post(format!("{}/attachments", self.base))
            .header("Origin", ORIGIN)
            .header("Cookie", &self.admin.cookie)
            .header(CSRF_HEADER, &self.admin.csrf)
            .header("idempotency-key", self.auth.new_uuid())
            .header("Content-Type", "application/pdf")
            .body(b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n".to_vec())
            .send()
            .await
            .unwrap();
        assert!(r.status().is_success());
        r.json().await.unwrap()
    }
    /// A verified supplier whose Stellar payee key is `key(k, 31)`.
    pub async fn supplier(&self) -> (String, String) {
        let v = self
            .ok(
                &self.admin,
                "/suppliers",
                json!({"name": "Acme Ltd", "ownerId": self.admin.id}),
            )
            .await;
        let sid = v["id"].as_str().unwrap().to_owned();
        let (sk, addr) = key(self.k, 31);
        let p = self
            .ok(
                &self.admin,
                &format!("/suppliers/{sid}/payees"),
                json!({"revision": 1, "network": "stellar:testnet",
                       "asset": STELLAR_USDC_ASSET_ID, "address": addr}),
            )
            .await;
        let pid = p["id"].as_str().unwrap().to_owned();
        let c = self
            .ok(
                &self.op,
                &format!("/payees/{pid}/challenge"),
                json!({"revision": 2}),
            )
            .await;
        let payload = base64_decode(c["challenge"].as_str().unwrap()).unwrap();
        let raw = String::from_utf8(payload.clone()).unwrap();
        let nonce = raw.lines().find_map(|l| l.strip_prefix("nonce:")).unwrap();
        self.ok(
            &self.op,
            &format!("/payees/{pid}/verify"),
            json!({"revision": 2, "nonce": format!("0x{nonce}"),
                   "signature": base64_encode(&sk.sign(&payload).to_bytes())}),
        )
        .await;
        (sid, pid)
    }
    pub async fn invoice(&self, supplier: &str, number: &str, amount: &str) -> String {
        let att = self.upload().await;
        let v = self
            .ok(
                &self.admin,
                "/invoices",
                json!({"supplierId": supplier, "invoiceNumber": number,
                       "asset": STELLAR_USDC_ASSET_ID, "scale": 7, "amount": amount, "dueAt": DUE,
                       "attachmentId": att["id"], "attachmentDigest": att["digest"]}),
            )
            .await;
        v["id"].as_str().unwrap().to_owned()
    }
    pub async fn invoice_count(&self) -> usize {
        let (st, v) = self.get(&self.admin, "/invoices?limit=100").await;
        assert_eq!(st, 200, "{v}");
        v["items"].as_array().unwrap().len()
    }
    async fn reserve(
        &self,
        invoice: &str,
        payee: &str,
        n: u8,
        amount: &str,
        milestone: Option<&str>,
    ) -> (u16, Value) {
        let mut body =
            json!({"payeeId": payee, "legId": h(n), "factId": h(n + 100), "amount": amount});
        if let Some(m) = milestone {
            body["milestoneId"] = json!(m);
        }
        self.post(
            &self.admin,
            &format!("/invoices/{invoice}/allocations"),
            body,
        )
        .await
    }
    async fn dispatch_check(&self, allocation: &str) -> u16 {
        self.post(
            &self.op,
            &format!("/allocations/{allocation}/dispatch-check"),
            json!({}),
        )
        .await
        .0
    }
}

fn h(n: u8) -> String {
    format!("0x{}", format!("{n:02x}").repeat(32))
}

fn terms(sid: &str, pid: &str, price: &str) -> Value {
    json!({"supplierId": sid, "payeeId": pid, "currency": STELLAR_USDC_ASSET_ID,
           "lines": [{"sku": "bolt", "quantity": "10", "unitPrice": price}],
           "deliverBy": NOW + 500, "acceptBy": NOW + 100, "evidenceBy": NOW + 200,
           "executeBy": NOW + 300})
}

fn decision(e: &Env, digest: &Value, verdict: Verdict, signer: u8) -> Value {
    let d: [u8; 32] = crate::b08::unhex(digest.as_str().unwrap()).unwrap();
    let msg = decision_message(&d, verdict, NOW);
    let name = if verdict == Verdict::Accept {
        "ACCEPT"
    } else {
        "REJECT"
    };
    json!({"termsDigest": digest, "verdict": name, "signedAt": NOW,
           "signature": sign(&key(e.k, signer).0, &msg)})
}

fn document(e: &Env, order: &str, sid: &str, kind: DocKind, qty: u128, signer: u8) -> Value {
    let doc = Document {
        kind,
        org_id: e.org.clone(),
        order_id: order.to_owned(),
        supplier_id: sid.to_owned(),
        currency: STELLAR_USDC_ASSET_ID.to_owned(),
        lines: vec![Line {
            sku: "bolt".into(),
            quantity: qty,
            unit_price: 100,
        }],
    };
    let name = if kind == DocKind::Invoice {
        "INVOICE"
    } else {
        "DELIVERY"
    };
    json!({"kind": name, "supplierId": sid, "currency": STELLAR_USDC_ASSET_ID,
           "lines": [{"sku": "bolt", "quantity": qty.to_string(), "unitPrice": "100"}],
           "signature": sign(&key(e.k, signer).0, &doc.digest())})
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b08_orders_acceptance_match_and_deadlines_gate_payment() {
    let e = env(1).await;
    let (sid, pid) = e.supplier().await;
    let inv = e.invoice(&sid, "PO-1", "1000").await;

    let o = e.ok(&e.admin, "/orders", terms(&sid, &pid, "90")).await;
    let oid = o["id"].as_str().unwrap().to_owned();
    let order = format!("/orders/{oid}");
    e.ok(
        &e.admin,
        &format!("{order}/invoice"),
        json!({"invoiceId": inv}),
    )
    .await;
    assert_eq!(
        e.reserve(&inv, &pid, 1, "1000", None).await.0,
        409,
        "not yet accepted"
    );

    // Explicit rejection holds, a foreign signature is refused.
    let decide = format!("{order}/decision");
    let bad = decision(&e, &o["termsDigest"], Verdict::Accept, 32);
    assert_eq!(e.post(&e.op, &decide, bad).await.0, 422);
    e.ok(
        &e.op,
        &decide,
        decision(&e, &o["termsDigest"], Verdict::Reject, 31),
    )
    .await;
    let flip = decision(&e, &o["termsDigest"], Verdict::Accept, 31);
    assert_eq!(e.post(&e.op, &decide, flip.clone()).await.0, 409);
    assert_eq!(
        e.reserve(&inv, &pid, 1, "1000", None).await.0,
        409,
        "rejected"
    );

    // A price edit needs a new acceptance; the old signature is stale.
    let mut next = terms(&sid, &pid, "100");
    next["expectedRevision"] = json!(1);
    let o2 = e
        .ok(&e.admin, &format!("{order}/revisions"), next.clone())
        .await;
    assert_eq!(
        e.post(&e.admin, &format!("{order}/revisions"), next)
            .await
            .0,
        409
    );
    assert_eq!(e.post(&e.op, &decide, flip).await.0, 409, "stale terms");
    e.ok(
        &e.op,
        &decide,
        decision(&e, &o2["termsDigest"], Verdict::Accept, 31),
    )
    .await;
    assert_eq!(
        e.reserve(&inv, &pid, 1, "1000", None).await.0,
        409,
        "no documents"
    );

    let docs = format!("{order}/documents");
    let own = document(&e, &oid, &sid, DocKind::Delivery, 10, 11);
    let (st, v) = e.post(&e.admin, &docs, own).await;
    assert_eq!(
        (st, v["code"].as_str()),
        (403, Some("DUTY_CONFLICT")),
        "{v}"
    );
    let unsigned = document(&e, &oid, &sid, DocKind::Invoice, 10, 32);
    assert_eq!(e.post(&e.admin, &docs, unsigned).await.0, 422);
    e.ok(
        &e.admin,
        &docs,
        document(&e, &oid, &sid, DocKind::Invoice, 10, 31),
    )
    .await;
    e.ok(
        &e.op,
        &docs,
        document(&e, &oid, &sid, DocKind::Delivery, 9, 12),
    )
    .await;
    let (st, v) = e.get(&e.aud, &order).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["matched"], json!(false));
    assert_eq!(v["mismatches"][0]["field"], json!("quantity"), "{v}");
    assert_eq!(
        e.reserve(&inv, &pid, 1, "1000", None).await.0,
        409,
        "mismatch"
    );
    e.ok(
        &e.op,
        &docs,
        document(&e, &oid, &sid, DocKind::Delivery, 10, 12),
    )
    .await;
    let (st, a) = e.reserve(&inv, &pid, 1, "1000", None).await;
    assert_eq!(st, 201, "{a}");
    let alloc = a["id"].as_str().unwrap().to_owned();

    // Execution deadline is exclusive.
    e.auth.set_fixed_now_secs(NOW + 299);
    assert_eq!(e.dispatch_check(&alloc).await, 200);
    e.auth.set_fixed_now_secs(NOW + 300);
    assert_eq!(e.dispatch_check(&alloc).await, 409);
    e.auth.set_fixed_now_secs(NOW);

    // Acceptance deadline is exclusive.
    let late = e.ok(&e.admin, "/orders", terms(&sid, &pid, "100")).await;
    let path = format!("/orders/{}/decision", late["id"].as_str().unwrap());
    let sig = decision(&e, &late["termsDigest"], Verdict::Accept, 31);
    e.auth.set_fixed_now_secs(NOW + 100);
    assert_eq!(e.post(&e.op, &path, sig.clone()).await.0, 409);
    e.auth.set_fixed_now_secs(NOW + 99);
    e.ok(&e.op, &path, sig).await;

    // Tenant and role boundaries.
    assert_eq!(e.get(&e.other, &order).await.0, 404);
    assert_eq!(
        e.post(&e.other, "/orders", terms(&sid, &pid, "100"))
            .await
            .0,
        404
    );
    assert_eq!(
        e.post(&e.aud, "/orders", terms(&sid, &pid, "100")).await.0,
        403
    );
    let member = format!("/members/{}", e.op.id);
    let (st, v) = e
        .send(
            reqwest::Method::PUT,
            &e.admin,
            &member,
            Some(json!({"role": "AUDITOR"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(
        e.post(&e.op, "/orders", terms(&sid, &pid, "100")).await.0,
        403,
        "narrowed"
    );
    assert_eq!(e.get(&e.op, &order).await.0, 200);

    // A restart keeps the acceptance, the documents and the hold.
    let again = env(1).await;
    let (st, v) = again.get(&again.admin, &order).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(
        (
            v["revision"].as_u64(),
            v["supplierGate"].as_str(),
            v["matched"].as_bool()
        ),
        (Some(2), Some("ACCEPTED"), Some(true))
    );
    assert_eq!(
        again.dispatch_check(&alloc).await,
        403,
        "the narrowing survives too"
    );
    let ok = format!("/allocations/{alloc}/dispatch-check");
    again.ok(&again.staff, &ok, json!({})).await;
}

fn verdict(e: &Env, invoice: &str, source: u8, pass: bool, revision: u32) -> Value {
    let msg = verdict_message(invoice, "m3", revision, pass);
    json!({"evidenceId": e.auth.new_uuid(), "revision": revision, "source": format!("s{source}"),
           "keyId": "k", "pass": pass, "signedAt": NOW,
           "signature": sign(&key(e.k, 40 + source).0, &msg)})
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b08_milestones_and_evidence_gate_each_installment() {
    let e = env(2).await;
    let (sid, pid) = e.supplier().await;
    let inv = e.invoice(&sid, "MS-1", "100").await;
    let plan = format!("/invoices/{inv}/milestones");
    let items = |last: &str| {
        json!([{"id": "m1", "amount": "30"}, {"id": "m2", "amount": "30"},
               {"id": "m3", "amount": last, "threshold": 2}])
    };
    let over = json!({"expectedRevision": 0, "items": items("41")});
    assert_eq!(e.post(&e.admin, &plan, over).await.0, 422);
    e.ok(
        &e.admin,
        &plan,
        json!({"expectedRevision": 0, "items": items("40")}),
    )
    .await;
    assert_eq!(
        e.reserve(&inv, &pid, 1, "30", None).await.0,
        409,
        "needs a milestone"
    );
    assert_eq!(
        e.reserve(&inv, &pid, 1, "31", Some("m1")).await.0,
        409,
        "over the milestone"
    );
    assert_eq!(
        e.reserve(&inv, &pid, 2, "40", Some("m3")).await.0,
        409,
        "no evidence"
    );

    for n in 1..=3u8 {
        e.ok(
            &e.admin,
            "/milestone-sources",
            json!({"source": format!("s{n}"), "keyId": "k", "operator": format!("op{n}"),
                   "publicKey": hex_lower(&key(e.k, 40 + n).0.verifying_key().to_bytes()),
                   "validFrom": NOW - 10}),
        )
        .await;
    }
    let verdicts = format!("{plan}/m3/verdicts");
    let forged = {
        let mut v = verdict(&e, &inv, 1, true, 1);
        v["pass"] = json!(false);
        v
    };
    assert_eq!(e.post(&e.op, &verdicts, forged).await.0, 422);
    let v = e.ok(&e.op, &verdicts, verdict(&e, &inv, 1, true, 1)).await;
    assert_eq!(v["evidence"], json!("PENDING"));
    assert_eq!(
        e.reserve(&inv, &pid, 2, "40", Some("m3")).await.0,
        409,
        "one source"
    );
    let v = e.ok(&e.op, &verdicts, verdict(&e, &inv, 2, true, 1)).await;
    assert_eq!(v["evidence"], json!("SATISFIED"));
    let (st, a) = e.reserve(&inv, &pid, 2, "40", Some("m3")).await;
    assert_eq!(st, 201, "{a}");
    let alloc = a["id"].as_str().unwrap().to_owned();
    assert_eq!(e.dispatch_check(&alloc).await, 200);

    // A held installment cannot be resized or lose its condition.
    let resized = json!({"expectedRevision": 1, "items": items("39")});
    assert_eq!(e.post(&e.admin, &plan, resized).await.0, 409);
    let unconditional = json!({"expectedRevision": 1, "items":
        [{"id": "m1", "amount": "30"}, {"id": "m2", "amount": "30"}, {"id": "m3", "amount": "40"}]});
    assert_eq!(e.post(&e.admin, &plan, unconditional).await.0, 409);

    // A contradiction is a dispute whatever the count.
    let v = e.ok(&e.op, &verdicts, verdict(&e, &inv, 3, false, 1)).await;
    assert_eq!(v["evidence"], json!("DISPUTE"));
    assert_eq!(e.dispatch_check(&alloc).await, 409);

    // Evidence deadline of a linked order is exclusive, and a revoked key flags its evidence.
    let inv2 = e.invoice(&sid, "MS-2", "1000").await;
    let o = e.ok(&e.admin, "/orders", terms(&sid, &pid, "100")).await;
    e.ok(
        &e.admin,
        &format!("/orders/{}/invoice", o["id"].as_str().unwrap()),
        json!({"invoiceId": inv2}),
    )
    .await;
    let plan2 = format!("/invoices/{inv2}/milestones");
    e.ok(
        &e.admin,
        &plan2,
        json!({"expectedRevision": 0, "items": [{"id": "m3", "amount": "1000", "threshold": 2}]}),
    )
    .await;
    let path = format!("{plan2}/m3/verdicts");
    e.auth.set_fixed_now_secs(NOW + 200);
    assert_eq!(
        e.post(&e.op, &path, verdict(&e, &inv2, 1, true, 1)).await.0,
        409
    );
    e.auth.set_fixed_now_secs(NOW + 199);
    e.ok(&e.op, &path, verdict(&e, &inv2, 1, true, 1)).await;

    let id: String = {
        let mut tx = crate::b08::tx(&e.backend, &e.org, "t").await.unwrap();
        sqlx::query_scalar(
            "SELECT id::text FROM orb_milestone_source WHERE treasury_id = $1::uuid AND source = 's1'",
        )
        .bind(&e.tre)
        .fetch_one(&mut *tx)
        .await
        .unwrap()
    };
    let (st, v) = e
        .post(
            &e.admin,
            &format!("/milestone-sources/{id}/revoke"),
            json!({}),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    // Signed before the revocation instant stays counted; signed at it is refused.
    assert_eq!(
        e.post(&e.op, &path, verdict(&e, &inv2, 1, true, 1)).await.0,
        422
    );
    let (st, v) = e.get(&e.aud, &plan).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["items"][2]["held"], json!("40"));
    assert_eq!(e.get(&e.other, &plan).await.0, 404);
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b08_csv_batch_is_approved_by_digest_and_created_once() {
    let e = env(3).await;
    let (sid, _) = e.supplier().await;
    let att = e.upload().await;
    let (a, d) = (att["id"].as_str().unwrap(), att["digest"].as_str().unwrap());
    let csv = |second: &str| {
        let row = |n: &str, amount: &str| {
            format!("{sid},{n},{STELLAR_USDC_ASSET_ID},7,{amount},{DUE},{a},{d}\n")
        };
        format!(
            "{}\n{}{}{}",
            crate::b08::CSV_HEADER.join(","),
            row("CSV-1", "100"),
            row("CSV-2", second),
            row("csv 1", "100")
        )
    };
    let dry = e
        .ok(
            &e.admin,
            "/invoice-batches/dry-run",
            json!({"csv": csv("abc")}),
        )
        .await;
    assert_eq!(dry["rows"][0]["reason"], json!("WOULD_CREATE"));
    assert_eq!(
        dry["rows"][1],
        json!({"row": 2, "reason": "INVALID_AMOUNT"})
    );
    assert_eq!(dry["rows"][2]["reason"], json!("DUPLICATE"));
    assert_eq!(e.invoice_count().await, 0, "a dry run writes nothing");

    let stale = json!({"csv": csv("250"), "digest": dry["digest"]});
    assert_eq!(e.post(&e.admin, "/invoice-batches", stale).await.0, 409);
    assert_eq!(e.invoice_count().await, 0);

    let dry = e
        .ok(
            &e.admin,
            "/invoice-batches/dry-run",
            json!({"csv": csv("250")}),
        )
        .await;
    let commit = json!({"csv": csv("250"), "digest": dry["digest"]});
    assert_eq!(
        e.post(&e.other, "/invoice-batches", commit.clone()).await.0,
        404
    );
    let (one, two) = tokio::join!(
        e.post(&e.admin, "/invoice-batches", commit.clone()),
        e.post(&e.op, "/invoice-batches", commit.clone())
    );
    let mut codes = [one.0, two.0];
    codes.sort_unstable();
    assert_eq!(codes, [200, 201], "{one:?} {two:?}");
    assert_eq!(one.1["rows"], two.1["rows"]);
    assert_eq!(e.invoice_count().await, 2);

    let again = env(3).await;
    let v = again.ok(&again.admin, "/invoice-batches", commit).await;
    assert_eq!(v["rows"], one.1["rows"]);
    assert_eq!(again.invoice_count().await, 2);
}

/// An in-memory intent whose digest is the allocation's leg, so the signing state is judged.
fn put_intent(e: &Env, leg: u8, status: Status) -> String {
    let id = e.auth.new_uuid();
    let zero = [0u8; 32];
    let bound = BoundIntent {
        epoch: zero,
        org: [0; 16],
        treasury: String::new(),
        network_hash: zero,
        version: 1,
        policy_hash: zero,
        proposer: String::new(),
        grant_id: zero,
        route: 2,
        chain_id: 11_155_111,
        source_asset: String::new(),
        destination_asset: String::new(),
        gross: 1,
        beneficiary: [0; 20],
        action: 0,
        handler: [0; 20],
        minimum: 0,
        fee_cap: 0,
        native_cap: 0,
        quote_hash: zero,
        nonce: zero,
        deadline: NOW,
    };
    let mut s = e.backend.store.write().unwrap();
    let row_no = s.alloc_row_no();
    s.intents.insert(
        id.clone(),
        IntentAggregate {
            row_no,
            intent: Intent {
                id: id.clone(),
                org_id: e.org.clone(),
                treasury_id: e.tre.clone(),
                quote_id: e.auth.new_uuid(),
                policy_id: h(1),
                proposer_id: e.admin.id.clone(),
                nonce: h(2),
                digest: h(leg),
                deadline: format_utc_rfc3339(NOW),
                status,
                revision: 1,
            },
            bound,
            assisted_funding: false,
            transitions: Vec::new(),
            approvals: Default::default(),
            reservation: None,
            attempts: Vec::new(),
            chain_txs: Vec::new(),
            provider_message: None,
            receipt: None,
            dest_actions: Vec::new(),
            recovery_claims: Vec::new(),
            funded_at_secs: None,
            action_failed: false,
            last_action_attempt: 0,
            proposer_auth: None,
        },
    );
    id
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b08_cancel_needs_proof_and_a_dispute_holds() {
    let e = env(4).await;
    let (sid, pid) = e.supplier().await;
    let inv = e.invoice(&sid, "CX-1", "100").await;
    let (st, a) = e.reserve(&inv, &pid, 1, "100", None).await;
    assert_eq!(st, 201, "an invoice without an order pays as before: {a}");
    let alloc = a["id"].as_str().unwrap().to_owned();
    let path = |tail: &str| format!("/allocations/{alloc}/{tail}");

    let d = e
        .ok(
            &e.admin,
            &path("disputes"),
            json!({"reason": "short delivery"}),
        )
        .await;
    let again = json!({"reason": "again"});
    assert_eq!(e.post(&e.op, &path("disputes"), again).await.0, 409);
    assert_eq!(e.dispatch_check(&alloc).await, 409);
    // Finance acceptance consults the same gate.
    {
        let st = crate::suppliers::lock_state(&e.backend, &e.org, "t")
            .await
            .unwrap();
        let rec = st.invoices.get(&inv).unwrap().clone();
        let a = st.allocations.get(&alloc).unwrap().clone();
        let r = crate::b08::gate_accept(&e.backend, &st, &rec, &a, 100, "t").await;
        assert_eq!(r.unwrap_err().status, 409);
    }
    let resolve = format!("/disputes/{}/resolve", d["id"].as_str().unwrap());
    let body = json!({"resolution": "credit note agreed"});
    assert_eq!(
        e.post(&e.admin, &resolve, body.clone()).await.0,
        403,
        "not a reviewer"
    );
    assert_eq!(e.post(&e.other, &resolve, body.clone()).await.0, 403);
    e.ok(&e.op, &resolve, body.clone()).await;
    assert_eq!(e.post(&e.op, &resolve, body.clone()).await.0, 409);
    let d = e
        .ok(&e.op, &path("disputes"), json!({"reason": "my own"}))
        .await;
    let own = format!("/disputes/{}/resolve", d["id"].as_str().unwrap());
    assert_eq!(
        e.post(&e.op, &own, body.clone()).await.1["code"],
        json!("DUTY_CONFLICT")
    );
    e.ok(&e.staff, &own, body).await;
    assert_eq!(e.dispatch_check(&alloc).await, 200);

    // Left open through funding: a dispute never removes a funded right.
    e.ok(
        &e.admin,
        &path("disputes"),
        json!({"reason": "after funding"}),
    )
    .await;

    // Unknown submission and a handed-out preparation are never cancellable.
    let intent = put_intent(&e, 1, Status::SubmissionUnknown);
    let (st, v) = e.post(&e.admin, &path("cancel"), json!({})).await;
    assert_eq!(st, 409, "{v}");
    assert!(
        v["nextStep"]
            .as_str()
            .unwrap()
            .contains("may have been sent"),
        "{v}"
    );
    e.backend
        .store
        .write()
        .unwrap()
        .intents
        .get_mut(&intent)
        .unwrap()
        .intent
        .status = Status::Prepared;
    e.backend.store.write().unwrap().preparations.insert(
        "p".into(),
        PreparationRecord {
            id: "p".into(),
            org_id: e.org.clone(),
            subject_id: intent.clone(),
            treasury_id: e.tre.clone(),
            phase: Phase::Dispatch,
            signer: key(e.k, 12).1,
            network: NetworkId::StellarTestnet,
            nonce: h(3),
            digest: h(1),
            unsigned_b64: String::new(),
            expires_at: format_utc_rfc3339(NOW),
            expires_at_secs: NOW,
            tx_hash: None,
            closed: false,
            projection_state: String::new(),
            verified_observation_id: None,
            quarantine_reason: None,
            reserved_subject_id: None,
            action: crate::treasury::GovernanceAction::RevokePolicy {
                treasury_id: e.tre.clone(),
                policy_id: h(1),
                digest: h(1),
            },
        },
    );
    assert_eq!(e.post(&e.admin, &path("cancel"), json!({})).await.0, 409);
    // Nor may an invoice decision release the hold, nor an intent cancel release its reservation.
    // The only invoice in this organisation.
    let (_, l) = e.get(&e.op, "/invoices").await;
    for decision in ["DISPUTE", "CLOSE"] {
        let body = json!({"revision": l["items"][0]["revision"], "decision": decision, "factId": h(0),
                          "legId": h(0), "amount": "1", "reason": "prepared"});
        let (st, v) = e
            .post(&e.op, &format!("/invoices/{inv}/decisions"), body)
            .await;
        assert_eq!(st, 409, "{decision}: {v}");
    }
    {
        let mut s = e.backend.store.write().unwrap();
        let g = s.intents.get_mut(&intent).unwrap();
        g.intent.status = Status::Reserved;
        g.reservation = Some(Reservation {
            id: e.auth.new_uuid(),
            org_id: e.org.clone(),
            intent_id: intent.clone(),
            gross: "1".into(),
            asset: STELLAR_USDC_ASSET_ID.into(),
            expires_at: format_utc_rfc3339(NOW),
            state: ReservationState::Held,
        });
    }
    let cancel_intent = format!("/../../intents/{intent}/cancel");
    let (st, v) = e
        .post(&e.admin, &cancel_intent, json!({"reason": "stop"}))
        .await;
    assert_eq!(st, 409, "{v}");

    // Recovery opens at fundedAt + 86400, and a dispute does not remove it.
    e.backend
        .store
        .write()
        .unwrap()
        .intents
        .get_mut(&intent)
        .unwrap()
        .funded_at_secs = Some(NOW);
    for (now, right) in [
        (NOW + 86_399, "EXECUTE"),
        (NOW + 86_400, "EXECUTE_OR_RECLAIM"),
    ] {
        e.auth.set_fixed_now_secs(now);
        let fresh = login(&e.auth, &e.org, e.k, 11, &e.admin.id).await;
        let (st, v) = e.get(&fresh, &path("rights")).await;
        assert_eq!(st, 200, "{v}");
        assert_eq!(
            (v["stage"].as_str(), v["beneficiaryRight"].as_str()),
            (Some("FUNDED"), Some(right))
        );
    }
    e.auth.set_fixed_now_secs(NOW);

    // Without any signing state the reservation is released, once.
    {
        let mut s = e.backend.store.write().unwrap();
        s.intents.clear();
        s.preparations.clear();
    }
    assert_eq!(e.get(&e.other, &path("rights")).await.0, 404);
    let cancel = path("cancel");
    let (one, two) = tokio::join!(
        e.post(&e.admin, &cancel, json!({})),
        e.post(&e.op, &cancel, json!({}))
    );
    let mut codes = [one.0, two.0];
    codes.sort_unstable();
    assert_eq!(codes, [200, 409], "{one:?} {two:?}");
    let again = env(4).await;
    let (st, v) = again.get(&again.admin, &path("rights")).await;
    assert_eq!((st, v["state"].as_str()), (200, Some("RELEASED")), "{v}");
}

/// A wallet that rejects (or loses) a prepared dispatch leaves no attempt behind. Only the applied
/// on-chain void of that intent proves the bytes can never execute.
#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b08_an_applied_void_releases_a_rejected_dispatch() {
    let e = env(41).await;
    let (sid, pid) = e.supplier().await;
    let inv = e.invoice(&sid, "VD-1", "100").await;
    let (st, a) = e.reserve(&inv, &pid, 1, "100", None).await;
    assert_eq!(st, 201, "{a}");
    let cancel = format!("/allocations/{}/cancel", a["id"].as_str().unwrap());
    let intent = put_intent(&e, 1, Status::Reserved);
    let (policy, account, quote) = (e.auth.new_uuid(), e.auth.new_uuid(), e.auth.new_uuid());
    let (org, tre, admin, leg) = (&e.org, &e.tre, &e.admin.id, h(1));
    let pool = e.backend.pg.as_ref().unwrap().pool().clone();
    let addr = key(e.k, 12).1;
    let sql = |q: String| {
        let pool = pool.clone();
        async move {
            sqlx::raw_sql(sqlx::AssertSqlSafe(q))
                .execute(&pool)
                .await
                .expect("seed");
        }
    };
    // Real shapes: other tests hydrate the whole database.
    let rules = json!({"start": "2026-01-01T00:00:00Z", "end": "2027-01-01T00:00:00Z",
        "asset": STELLAR_USDC_ASSET_ID, "routes": ["cctp-stellar-sepolia-usdc-v1"],
        "beneficiaries": [], "actions": ["TRANSFER"], "perIntent": "100", "daily": "100",
        "exposure": "100", "feeCap": "1", "nativeCap": "1", "minimum": "1", "threshold": 1,
        "approvers": []});
    sql(format!(
        "INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) \
         VALUES ('{policy}', '{org}', '{tre}', 1, '{rules}', '{leg}', 'ACTIVE'); \
         INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled) \
         VALUES ('{account}', '{org}', '{tre}', 'stellar:testnet', '{addr}', now(), true); \
         INSERT INTO orb_quote (id, org_id, treasury_id, account_id, route, asset, gross, beneficiary, action, \
           destination_asset, fee, fee_cap, native_asset, native_cap, minimum, expires_at, snapshot) \
         VALUES ('{quote}', '{org}', '{tre}', '{account}', 'cctp-stellar-sepolia-usdc-v1', '{STELLAR_USDC_ASSET_ID}', 2, '0x1111111111111111111111111111111111111111', 'TRANSFER', '{STELLAR_USDC_ASSET_ID}', 0, 1, 'XLM', 1, 1, now() + interval '1 hour', '{leg}'); \
         INSERT INTO orb_intent (id, org_id, treasury_id, quote_id, policy_id, proposer_id, nonce, digest, deadline, status, revision) \
         VALUES ('{intent}', '{org}', '{tre}', '{quote}', '{policy}', '{admin}', '{leg}', '{leg}', now(), 'RESERVED', 0)"
    ))
    .await;
    {
        // The release persists the cache, so it must name the seeded rows.
        let mut s = e.backend.store.write().unwrap();
        let g = s.intents.get_mut(&intent).unwrap();
        (g.intent.quote_id, g.intent.policy_id) = (quote.clone(), policy.clone());
    }
    // As both the cache and the store hold a preparation.
    let prep = |phase: Phase, name: &'static str, applied: &'static str| {
        let id = e.auth.new_uuid();
        e.backend.store.write().unwrap().preparations.insert(
            id.clone(),
            PreparationRecord {
                id: id.clone(),
                org_id: org.clone(),
                subject_id: intent.clone(),
                treasury_id: tre.clone(),
                phase,
                signer: key(e.k, 12).1,
                network: NetworkId::StellarTestnet,
                nonce: h(3),
                digest: leg.clone(),
                unsigned_b64: String::new(),
                expires_at: format_utc_rfc3339(NOW),
                expires_at_secs: NOW,
                tx_hash: None,
                closed: false,
                projection_state: applied.into(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: crate::treasury::GovernanceAction::RevokePolicy {
                    treasury_id: tre.clone(),
                    policy_id: h(1),
                    digest: leg.clone(),
                },
            },
        );
        sql(format!(
            "INSERT INTO orb_preparation (id, org_id, subject_id, phase, signer, network, nonce, digest, \
               unsigned_bytes, expires_at, projection_state) \
             VALUES ('{id}', '{org}', '{intent}', '{name}', 's', 'stellar:testnet', '{id}', '\\x00', '\\x00', \
               now(), '{applied}')"
        ))
    };
    prep(Phase::Dispatch, "DISPATCH", "UNAPPLIED").await;
    assert_eq!(e.post(&e.admin, &cancel, json!({})).await.0, 409);
    // A void that is only prepared proves nothing.
    prep(Phase::Void, "VOID", "UNAPPLIED").await;
    assert_eq!(e.post(&e.admin, &cancel, json!({})).await.0, 409);
    // The indexer applies the finalized void.
    prep(Phase::Void, "VOID", "APPLIED").await;
    e.backend
        .store
        .write()
        .unwrap()
        .intents
        .get_mut(&intent)
        .unwrap()
        .intent
        .status = Status::Cancelled;
    let (st, v) = e.post(&e.admin, &cancel, json!({})).await;
    assert_eq!(st, 200, "{v}");
    // The void proves nothing about bytes prepared for another chain.
    prep(Phase::Dispatch, "DISPATCH", "UNAPPLIED").await;
    {
        let mut s = e.backend.store.write().unwrap();
        assert!(crate::b08::voided(&s, &intent));
        s.preparations
            .values_mut()
            .find(|p| p.subject_id == intent && p.phase == Phase::Dispatch)
            .unwrap()
            .network = NetworkId::Eip15511155111;
        assert!(!crate::b08::voided(&s, &intent));
    }
}

#[tokio::test]
async fn b08_routes_fail_closed_without_a_database() {
    assert_unavailable(&["orders", "invoice-batches"]).await;
}

pub(super) async fn assert_unavailable(paths: &[&str]) {
    let e = AuthState::empty(ORIGIN);
    let app = router_with_backend(e, Some(BackendState::empty()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    for path in paths {
        let url = format!("http://{addr}/api/v1/treasuries/{}/{path}", uid(9, 3));
        let r = reqwest::Client::new().post(url).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 503, "{path}");
    }
}
