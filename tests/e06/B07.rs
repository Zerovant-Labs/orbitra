//! B07-service: real HTTP through the router over Postgres. Two router instances share one database
//! and one session store, each with its own in-memory projection.
use crate::auth::{handle_challenge, handle_verify, sign_local_challenge, AuthState, CSRF_HEADER};
use crate::b07::{attestation_message, check_credit, SignedEvidence};
use crate::pg::PgStore;
use crate::router_with_backend;
use crate::treasury::BackendState;
use axum::http::header;
use ed25519_dalek::{Signer, SigningKey};
use orbitra_rail_common::{Organization, Role, Treasury, User};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, Ordering};

pub(super) const NOW: u64 = 1_797_595_200;
pub(super) const ORIGIN: &str = "http://localhost:3000";

pub(super) fn iso(secs: u64) -> String {
    crate::auth::format_utc_rfc3339(secs)
}

/// Ids unique per process and test, so reruns on one database do not collide.
pub(super) fn uid(tag: u32, n: u32) -> String {
    format!("{:08x}-{tag:04x}-4000-8000-{n:012x}", std::process::id())
}

pub(super) struct Sess {
    cookie: String,
    csrf: String,
}

pub(super) async fn login(auth: &AuthState, org: &str, wallet: &str) -> Sess {
    let mut hd = axum::http::HeaderMap::new();
    hd.insert(header::ORIGIN, ORIGIN.parse().unwrap());
    hd.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    let body = format!(r#"{{"orgId":"{org}","wallet":"{wallet}","kind":"SEP10"}}"#);
    let r = handle_challenge(auth, &hd, body.as_bytes(), "t")
        .await
        .unwrap();
    let b = axum::body::to_bytes(r.into_body(), 16_384).await.unwrap();
    let ch: orbitra_rail_common::Challenge = serde_json::from_slice(&b).unwrap();
    let sig = sign_local_challenge(wallet, &ch.payload);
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
    }
}

pub(super) struct Env {
    /// Two API instances over the same database.
    pub a: String,
    pub b: String,
    pub auth: AuthState,
    pub backends: [BackendState; 2],
    pub pg: PgStore,
    c: reqwest::Client,
    pub org: String,
    pub tre: String,
    pub admin_id: String,
    pub aud_id: String,
    pub op2_id: String,
    pub admin: Sess,
    pub op: Sess,
    pub op2: Sess,
    pub aud: Sess,
    /// Admin of another organization.
    pub other: Sess,
    n: AtomicU32,
}

impl Env {
    pub fn t(&self, suffix: &str) -> String {
        format!("/api/v1/treasuries/{}{suffix}", self.tre)
    }

    async fn send(
        &self,
        base: &str,
        method: reqwest::Method,
        s: &Sess,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        self.refresh();
        let mut r = self
            .c
            .request(method, format!("{base}{path}"))
            .header("Cookie", &s.cookie);
        if let Some(body) = body {
            let k = self.n.fetch_add(1, Ordering::SeqCst);
            r = r
                .header("Origin", ORIGIN)
                .header(CSRF_HEADER, &s.csrf)
                .header("idempotency-key", uid(0xffff, k))
                .header("Content-Type", "application/json")
                .body(body.to_string());
        }
        let r = r.send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    /// POST to instance A without forcing its projection to reload first.
    pub async fn post_as_is(&self, s: &Sess, path: &str, body: Value) -> (u16, Value) {
        let k = self.n.fetch_add(1, Ordering::SeqCst);
        let r = self
            .c
            .post(format!("{}{path}", self.a))
            .header("Cookie", &s.cookie)
            .header("Origin", ORIGIN)
            .header(CSRF_HEADER, &s.csrf)
            .header("idempotency-key", uid(0xfffe, k))
            .header("Content-Type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    /// Each instance refreshes its projection at most every 2 s; a test must not wait for that.
    fn refresh(&self) {
        crate::treasury::invalidate_org_refresh_cache(&self.org);
    }

    pub async fn post(&self, s: &Sess, path: &str, body: Value) -> (u16, Value) {
        self.send(&self.a, reqwest::Method::POST, s, path, Some(body))
            .await
    }

    pub async fn post_b(&self, s: &Sess, path: &str, body: Value) -> (u16, Value) {
        self.send(&self.b, reqwest::Method::POST, s, path, Some(body))
            .await
    }

    pub async fn put(&self, s: &Sess, path: &str, body: Value) -> (u16, Value) {
        self.send(&self.a, reqwest::Method::PUT, s, path, Some(body))
            .await
    }

    pub async fn get(&self, s: &Sess, path: &str) -> (u16, Value) {
        self.send(&self.a, reqwest::Method::GET, s, path, None)
            .await
    }

    pub async fn get_b(&self, s: &Sess, path: &str) -> (u16, Value) {
        self.send(&self.b, reqwest::Method::GET, s, path, None)
            .await
    }

    /// Raw SQL as the database owner, for rows another module's handlers would normally write.
    pub async fn sql(&self, sql: String) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(self.pg.pool())
            .await
            .expect("test sql");
    }

    pub async fn count(&self, sql: String) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(self.pg.pool())
            .await
            .expect("test count")
    }

    /// Register a source with one key; returns (source id, signing key).
    pub async fn source(
        &self,
        name: &str,
        group: &str,
        seed: u8,
        fields: Value,
    ) -> (String, SigningKey) {
        let (st, v) = self
            .post(
                &self.admin,
                &self.t("/evidence/sources"),
                json!({"name": name, "operator": name, "correlationGroup": group, "fieldMap": fields}),
            )
            .await;
        assert_eq!(st, 201, "source: {v}");
        let id = v["id"].as_str().unwrap().to_owned();
        let sk = SigningKey::from_bytes(&[seed; 32]);
        let (st, v) = self
            .post(
                &self.admin,
                &self.t(&format!("/evidence/sources/{id}/keys")),
                json!({"keyId": "k1", "publicKey": hex32(sk.verifying_key().as_bytes()), "validFrom": iso(NOW - 3600)}),
            )
            .await;
        assert_eq!(st, 201, "key: {v}");
        (id, sk)
    }
}

pub(super) fn hex32(b: &[u8]) -> String {
    format!("0x{}", crate::auth::hex_lower(b))
}

pub(super) async fn env(tag: u32) -> Env {
    let url = std::env::var("ORBITRA_TEST_DATABASE_URL").expect("ORBITRA_TEST_DATABASE_URL");
    let pg = PgStore::connect(&url).await.expect("connect");
    pg.ensure_schema().await.expect("schema");
    let auth = AuthState::empty(ORIGIN);
    auth.set_fixed_now_secs(NOW);
    let (org, other_org, tre) = (uid(tag, 1), uid(tag, 2), uid(tag, 3));
    let users: Vec<(String, &String, String, Role)> = [
        (10, &org, Role::Admin),
        (11, &org, Role::Operator),
        (12, &org, Role::Operator),
        (13, &org, Role::Auditor),
        (14, &other_org, Role::Admin),
    ]
    .into_iter()
    .map(|(n, o, role)| {
        let seed = crate::auth::sha256(uid(tag, n).as_bytes());
        let key = SigningKey::from_bytes(&seed);
        let wallet = stellar_strkey::ed25519::PublicKey(key.verifying_key().to_bytes()).to_string();
        (uid(tag, n), o, wallet, role)
    })
    .collect();
    let mut backends = [BackendState::empty(), BackendState::empty()];
    for (i, o) in [&org, &other_org].into_iter().enumerate() {
        auth.seed_org(o, "B0x");
        pg.bootstrap_org(&Organization {
            id: o.clone(),
            name: format!("B0x {i}"),
            created_at: iso(NOW),
        })
        .await
        .expect("org");
        for b in &backends {
            b.seed_org(o, "B0x", &iso(NOW));
        }
    }
    for (id, o, wallet, role) in &users {
        let user = User {
            id: id.clone(),
            org_id: (*o).clone(),
            wallet: wallet.clone(),
            role: role.clone(),
            enabled: true,
        };
        auth.seed_user(user.clone());
        for b in &backends {
            b.seed_user(user.clone());
        }
    }
    let contract = stellar_strkey::Contract(crate::auth::sha256(tre.as_bytes())).to_string();
    for b in &mut backends {
        b.pg = Some(pg.clone());
        b.seed_treasury(
            Treasury {
                id: tre.clone(),
                org_id: org.clone(),
                name: "T".into(),
                contract: contract.clone(),
                epoch: hex32(&[0x11; 32]),
                paused: false,
                created_at: iso(NOW),
            },
            vec![],
            vec![],
        );
    }
    auth.seed_treasury(&org, &tre);
    pg.sync_from_backend(&backends[0]).await.expect("seed sync");
    let mut bases = Vec::new();
    for b in &backends {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        bases.push(format!("http://{}", listener.local_addr().unwrap()));
        let app = router_with_backend(auth.clone(), Some(b.clone()));
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
    }
    let mut s = Vec::new();
    for (_, o, wallet, _) in &users {
        s.push(login(&auth, o, wallet).await);
    }
    let mut s = s.into_iter();
    Env {
        a: bases[0].clone(),
        b: bases[1].clone(),
        admin_id: users[0].0.clone(),
        op2_id: users[2].0.clone(),
        aud_id: users[3].0.clone(),
        admin: s.next().unwrap(),
        op: s.next().unwrap(),
        op2: s.next().unwrap(),
        aud: s.next().unwrap(),
        other: s.next().unwrap(),
        auth,
        backends,
        pg,
        c: reqwest::Client::new(),
        org,
        tre,
        n: AtomicU32::new(1),
    }
}

/// A supplier with one open invoice; returns (supplier id, invoice id).
pub(super) async fn invoice(
    e: &Env,
    tag: u32,
    n: u32,
    name: &str,
    asset: &str,
    outstanding: u128,
) -> (String, String) {
    let (org, tre, owner) = (&e.org, &e.tre, &e.admin_id);
    let (supplier, inv, file) = (uid(tag, 100 + n), uid(tag, 200 + n), uid(tag, 300 + n));
    let digest = hex32(&crate::auth::sha256(file.as_bytes()));
    e.sql(format!(
        "SELECT set_config('orbitra.org', '{org}', false);
         INSERT INTO orb_file (id, org_id, treasury_id, storage_key, digest, owner_id, bytes, scan_state, content, created_at)
           VALUES ('{file}', '{org}', '{tre}', '{}', '{digest}', '{owner}', 1, 'STATIC_CHECKED', '\\x00', now());
         INSERT INTO orb_supplier (id, org_id, treasury_id, name, owner_id, created_by, status, revision)
           VALUES ('{supplier}', '{org}', '{tre}', '{name}', '{owner}', '{owner}', 'VERIFIED', 1);
         INSERT INTO orb_invoice (id, org_id, treasury_id, supplier_id, invoice_number, dedupe_key, asset, scale, amount, outstanding, due_at, attachment_id, attachment_digest, state, revision, created_by)
           VALUES ('{inv}', '{org}', '{tre}', '{supplier}', 'INV-{n}', 'inv{n}', '{asset}', 6, {outstanding}, {outstanding}, now(), '{file}', '{digest}', 'OPEN', 1, '{owner}');",
        &digest[2..],
    ))
    .await;
    (supplier, inv)
}

fn signed(e: &Env, source: &str, sk: &SigningKey, external: &str, extra: &[(&str, &str)]) -> Value {
    let at = iso(NOW - 10);
    let mut fields = vec![
        ("evidenceId", external),
        ("treasuryId", e.tre.as_str()),
        ("signedAt", at.as_str()),
    ];
    fields.extend_from_slice(extra);
    let fields: Vec<(String, String, [u8; 16])> = fields
        .into_iter()
        .enumerate()
        .map(|(i, (n, v))| (n.into(), v.into(), [i as u8 + 1; 16]))
        .collect();
    let ev = SignedEvidence::issue(fields, |root| sk.sign(root).to_bytes());
    json!({
        "sourceId": source,
        "keyId": "k1",
        "fields": ev.fields.iter().map(|(n, v, s)| json!({"name": n, "value": v, "salt": crate::auth::hex_lower(s)})).collect::<Vec<_>>(),
        "signature": format!("0x{}", crate::auth::hex_lower(&ev.signature)),
    })
}

fn attestation(e: &Env, source: &str, sk: &SigningKey, digest: &str) -> Value {
    let sig = sk.sign(&attestation_message(&e.tre, digest, NOW - 5));
    json!({"sourceId": source, "keyId": "k1", "signedAt": iso(NOW - 5),
        "signature": format!("0x{}", crate::auth::hex_lower(&sig.to_bytes()))})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b07_evidence_votes_rules_revocation_and_payment() {
    const TAG: u32 = 0x70;
    let e = env(TAG).await;
    let map = json!({"status": "status", "paymentId": "paymentId", "asset": "asset",
        "amount": "amount", "providerVersion": "providerVersion"});
    let (s1, k1) = e.source("bank", "g1", 1, map.clone()).await;
    let (s2, k2) = e.source("bank-mirror", "g1", 2, map.clone()).await;
    let (s3, k3) = e.source("auditor-co", "g3", 3, map.clone()).await;
    let (st, v) = e
        .post(
            &e.admin,
            &e.t("/evidence/rules"),
            json!({"revision": 0, "threshold": 2}),
        )
        .await;
    assert_eq!(st, 201, "rule: {v}");
    // Created after the rule, so the trigger pins revision 1.
    let (_, inv) = invoice(&e, TAG, 1, "Acme", "USDC", 100).await;

    let body = signed(
        &e,
        &s1,
        &k1,
        "ext-1",
        &[("invoiceId", &inv), ("status", "delivered")],
    );
    let path = e.t("/evidence");
    assert_eq!(
        e.post(&e.other, &path, body.clone()).await.0,
        404,
        "foreign org"
    );
    assert_eq!(
        e.post(&e.aud, &path, body.clone()).await.0,
        403,
        "auditor cannot write"
    );
    let mut tampered = body.clone();
    tampered["fields"][4]["value"] = json!("lost");
    assert_eq!(e.post(&e.op, &path, tampered).await.0, 422, "bad signature");
    let (st, v) = e.post(&e.op, &path, body.clone()).await;
    assert_eq!(st, 201, "submit: {v}");
    let (evidence, digest) = (
        v["id"].as_str().unwrap().to_owned(),
        v["digest"].as_str().unwrap().to_owned(),
    );
    assert_eq!(
        e.post_b(&e.op, &path, body).await.0,
        409,
        "duplicate on instance B"
    );

    let accept = e.t(&format!("/invoices/{inv}/evidence-acceptance"));
    let confirm = json!({"evidenceId": evidence});
    assert!(
        check_credit(&e.backends[0], &e.org, &e.tre, &inv, "t")
            .await
            .is_err(),
        "a pinned rule with no accepted evidence blocks credit"
    );
    let attest = e.t(&format!("/evidence/{evidence}/attestations"));
    for (s, k, votes) in [(&s1, &k1, 1), (&s2, &k2, 1)] {
        let (st, v) = e.post(&e.op, &attest, attestation(&e, s, k, &digest)).await;
        assert_eq!((st, &v["independentVotes"]), (201, &json!(votes)), "{v}");
    }
    let (st, v) = e.post(&e.op2, &accept, confirm.clone()).await;
    assert_eq!(st, 409, "correlated operators are one vote: {v}");
    let (st, v) = e
        .post(&e.op, &attest, attestation(&e, &s3, &k3, &digest))
        .await;
    assert_eq!((st, &v["independentVotes"]), (201, &json!(2)), "{v}");
    assert_eq!(
        e.post(&e.op, &accept, confirm.clone()).await.0,
        403,
        "submitter cannot accept"
    );
    let (st, v) = e.post(&e.op2, &accept, confirm.clone()).await;
    assert_eq!(st, 200, "accept: {v}");
    assert!(check_credit(&e.backends[1], &e.org, &e.tre, &inv, "t")
        .await
        .is_ok());
    // A newer rule does not rewrite the acceptance.
    let (st, _) = e
        .post(
            &e.admin,
            &e.t("/evidence/rules"),
            json!({"revision": 1, "threshold": 5}),
        )
        .await;
    assert_eq!(st, 201);
    assert!(check_credit(&e.backends[0], &e.org, &e.tre, &inv, "t")
        .await
        .is_ok());

    // Revoke on instance A; instance B refuses the very next use and credit is blocked.
    let (st, v) = e
        .post(
            &e.admin,
            &e.t(&format!("/evidence/sources/{s1}/keys/k1/revoke")),
            json!({"effectiveAt": iso(NOW - 60), "reason": "compromised"}),
        )
        .await;
    assert_eq!(st, 200, "revoke: {v}");
    assert_eq!(v["flaggedForReview"], json!([evidence]));
    assert!(check_credit(&e.backends[1], &e.org, &e.tre, &inv, "t")
        .await
        .is_err());
    let late = signed(&e, &s1, &k1, "ext-2", &[("status", "x")]);
    assert_eq!(e.post_b(&e.op, &path, late).await.0, 422, "revoked key");
    let (_, list) = e.get_b(&e.admin, &path).await;
    assert_eq!(
        list["items"].as_array().unwrap().len(),
        1,
        "evidence is kept: {list}"
    );
    assert!(
        !list.to_string().contains("delivered"),
        "list has no field values"
    );

    // The same stable payment from two provider versions is consumed once. One instance: concurrent
    // writes on two instances fork the shared audit chain (existing limit of every mutation).
    let pay = |ext: &str, amount: &str, version: &str| {
        signed(
            &e,
            &s3,
            &k3,
            ext,
            &[
                ("paymentId", &format!("pay-{}", e.org)),
                ("asset", "USDC"),
                ("amount", amount),
                ("providerVersion", version),
            ],
        )
    };
    let mut ids = Vec::new();
    for body in [
        pay("p1", "500", "v1"),
        pay("p2", "500", "v2"),
        pay("p3", "501", "v2"),
    ] {
        let (st, v) = e.post(&e.op, &path, body).await;
        assert_eq!(st, 201, "{v}");
        ids.push((
            v["id"].as_str().unwrap().to_owned(),
            v["digest"].as_str().unwrap().to_owned(),
        ));
    }
    let consume = |i: usize| {
        (
            e.t(&format!("/evidence/{}/payment", ids[i].0)),
            json!({"digest": ids[i].1}),
        )
    };
    let ((p0, b0), (p1, b1)) = (consume(0), consume(1));
    let (x, y) = tokio::join!(e.post(&e.op, &p0, b0), e.post(&e.op2, &p1, b1));
    let mut outcomes = [x.1["outcome"].to_string(), y.1["outcome"].to_string()];
    outcomes.sort();
    assert_eq!(outcomes, ["\"CONSUMED\"", "\"DUPLICATE\""], "{x:?} {y:?}");
    let (p2, b2) = consume(2);
    assert_eq!(e.post(&e.op, &p2, b2).await.1["outcome"], json!("DISPUTED"));
    // A narrowed member reads but never writes.
    let (st, v) = e
        .put(
            &e.admin,
            &e.t(&format!("/members/{}", e.op2_id)),
            json!({"role": "AUDITOR"}),
        )
        .await;
    assert!(st < 300, "narrow: {v}");
    assert_eq!(e.post(&e.op2, &path, pay("p4", "1", "v1")).await.0, 403);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b07_grants_are_scoped_expiring_revocable_and_logged() {
    let e = env(0x71).await;
    let (s1, k1) = e
        .source(
            "bank",
            "g1",
            4,
            json!({"status": "status", "secret": "secret"}),
        )
        .await;
    let mut ids = Vec::new();
    for ext in ["a", "b"] {
        let body = signed(
            &e,
            &s1,
            &k1,
            ext,
            &[("status", "delivered"), ("secret", "iban-XYZ")],
        );
        let (st, v) = e.post(&e.op, &e.t("/evidence"), body).await;
        assert_eq!(st, 201, "{v}");
        ids.push(v["id"].as_str().unwrap().to_owned());
    }
    let read = |i: usize, f: &str| e.t(&format!("/evidence/{}/disclosure?fields={f}", ids[i]));
    assert_eq!(e.get(&e.aud, &read(0, "status")).await.0, 403, "no grant");
    let grants = e.t("/evidence/grants");
    let grant = json!({"userId": e.aud_id, "evidenceIds": [ids[0]], "fields": ["status"], "expiresAt": iso(NOW + 120)});
    assert_eq!(
        e.post(&e.op, &grants, grant.clone()).await.0,
        403,
        "only an admin grants"
    );
    let (st, g) = e.post(&e.admin, &grants, grant.clone()).await;
    assert_eq!(st, 201, "{g}");
    let (st, v) = e.get_b(&e.aud, &read(0, "status")).await;
    assert_eq!(st, 200, "{v}");
    assert!(v.to_string().contains("delivered") && !v.to_string().contains("iban-XYZ"));
    assert_eq!(
        e.get(&e.aud, &read(0, "secret")).await.0,
        403,
        "field not granted"
    );
    assert_eq!(
        e.get(&e.aud, &read(1, "status")).await.0,
        403,
        "object not granted"
    );
    assert_eq!(
        e.get(&e.other, &read(0, "status")).await.0,
        404,
        "foreign org"
    );
    let revoke = e.t(&format!(
        "/evidence/grants/{}/revoke",
        g["id"].as_str().unwrap()
    ));
    let (st, v) = e
        .post(&e.admin, &revoke, json!({"reason": "engagement ended"}))
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(
        e.get_b(&e.aud, &read(0, "status")).await.0,
        403,
        "revoked, other instance"
    );

    let (st, _) = e.post(&e.admin, &grants, grant).await;
    assert_eq!(st, 201);
    assert_eq!(e.get_b(&e.aud, &read(0, "status")).await.0, 200);
    e.auth.set_fixed_now_secs(NOW + 121);
    assert_eq!(e.get_b(&e.aud, &read(0, "status")).await.0, 403, "expired");

    // The attached file is a private read too: its own grant name, the exact signed bytes.
    let (org, tre, owner, file) = (&e.org, &e.tre, &e.admin_id, uid(0x71, 900));
    let digest = hex32(&crate::auth::sha256(b"%PDF-private"));
    e.sql(format!(
        "SELECT set_config('orbitra.org', '{org}', false);
         INSERT INTO orb_file (id, org_id, treasury_id, storage_key, digest, owner_id, bytes, scan_state, content, created_at)
           VALUES ('{file}', '{org}', '{tre}', '{}', '{digest}', '{owner}', 12, 'STATIC_CHECKED', convert_to('%PDF-private', 'UTF8'), now());",
        crate::auth::hex_lower(&crate::auth::sha256(file.as_bytes())),
    ))
    .await;
    let mut body = signed(&e, &s1, &k1, "doc", &[("documentDigest", &digest)]);
    body["documentId"] = json!(file);
    let (st, v) = e.post(&e.op, &e.t("/evidence"), body).await;
    assert_eq!(st, 201, "{v}");
    let doc = v["id"].as_str().unwrap().to_owned();
    let download = e.t(&format!("/evidence/{doc}/document"));
    assert_eq!(e.get(&e.aud, &download).await.0, 403, "not in the grant");
    let grant = json!({"userId": e.aud_id, "evidenceIds": [doc], "fields": ["document"], "expiresAt": iso(NOW + 600)});
    assert_eq!(e.post(&e.admin, &grants, grant).await.0, 201);
    assert_eq!(e.get(&e.aud, &download).await.0, 200);

    let (st, log) = e.get(&e.admin, &e.t("/evidence/access-log")).await;
    assert_eq!(st, 200, "{log}");
    let seen: std::collections::BTreeSet<&str> = log["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["outcome"].as_str().unwrap())
        .collect();
    for want in ["ALLOWED", "NO_GRANT", "OUT_OF_SCOPE", "REVOKED", "EXPIRED"] {
        assert!(seen.contains(want), "missing {want}: {log}");
    }
    assert_eq!(e.get(&e.aud, &e.t("/evidence/access-log")).await.0, 403);
}
