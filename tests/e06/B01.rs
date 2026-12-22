//! B01 governance service: GOV-01/02/03/06/07/08/20 at the service layer. The contract enforces each
//! rule; these tests prove what the service refuses, records and reports.
//! The HTTP and PostgreSQL harness is shared with `B02.rs`.

use super::*;
use crate::auth::{sign_local_challenge, CSRF_HEADER};
use crate::router_with_backend;
use orbitra_rail_common::{Role, User};
use sqlx::PgPool;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub const NOW: u64 = 1_797_595_200; // 2026-12-18T12:00:00Z, a Friday
pub const ORG_A: &str = "00000000-0000-4000-8000-00000000000a";
pub const ORG_B: &str = "00000000-0000-4000-8000-00000000000b";
pub const ADMIN_A: &str = "00000000-0000-4000-8000-000000000101";
pub const ADMIN_A2: &str = "00000000-0000-4000-8000-000000000102";
pub const OPERATOR_A: &str = "00000000-0000-4000-8000-000000000103";
pub const AUDITOR_A: &str = "00000000-0000-4000-8000-000000000104";
pub const ADMIN_B: &str = "00000000-0000-4000-8000-000000000201";
pub const ASSET: &str =
    "stellar:testnet/asset:USDC-GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN";
pub const EVM: &str = "0x1111111111111111111111111111111111111111";

pub fn wallet(n: u8) -> String {
    stellar_strkey::ed25519::PublicKey([n; 32])
        .to_string()
        .to_string()
}

pub struct Res {
    pub status: u16,
    pub body: Value,
}

pub struct Session {
    addr: SocketAddr,
    cookie: String,
    csrf: String,
}

async fn raw(addr: SocketAddr, request: String) -> (u16, String, Value) {
    tokio::task::spawn_blocking(move || {
        let mut s = TcpStream::connect(addr).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(20)))
            .expect("timeout");
        s.write_all(request.as_bytes()).expect("write");
        let mut out = Vec::new();
        s.read_to_end(&mut out).expect("read");
        let text = String::from_utf8(out).expect("utf8");
        let (head, body) = text.split_once("\r\n\r\n").expect("split");
        let status = head
            .split_whitespace()
            .nth(1)
            .expect("status")
            .parse()
            .expect("u16");
        let start = body.find('{').unwrap_or(0);
        let end = body.rfind('}').map_or(0, |i| i + 1);
        let json = serde_json::from_str(&body[start..end.max(start)]).unwrap_or(Value::Null);
        (status, head.to_owned(), json)
    })
    .await
    .expect("http")
}

fn request(method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> String {
    let mut r = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    for (k, v) in headers {
        r.push_str(&format!("{k}: {v}\r\n"));
    }
    r.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    r
}

const ORIGIN: (&str, &str) = ("Origin", "http://localhost:3000");
const JSON: (&str, &str) = ("Content-Type", "application/json");

impl Session {
    pub async fn login(addr: SocketAddr, org: &str, wallet: &str) -> Session {
        let body = json!({"orgId": org, "wallet": wallet, "kind": "SEP10"}).to_string();
        let (status, _, ch) = raw(
            addr,
            request("POST", "/api/v1/auth/challenge", &[JSON, ORIGIN], &body),
        )
        .await;
        assert_eq!(status, 200, "{ch}");
        let sig = sign_local_challenge(wallet, ch["payload"].as_str().expect("payload"));
        let body = json!({"challengeId": ch["id"], "signature": sig}).to_string();
        let (status, head, out) = raw(
            addr,
            request("POST", "/api/v1/auth/verify", &[JSON, ORIGIN], &body),
        )
        .await;
        assert_eq!(status, 200, "{out}");
        let header = |name: &str| {
            head.lines()
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.trim().to_owned())
                .expect("header")
        };
        Session {
            addr,
            cookie: header("set-cookie")
                .split(';')
                .next()
                .expect("cookie")
                .to_owned(),
            csrf: header(CSRF_HEADER),
        }
    }

    pub async fn get(&self, path: &str) -> Res {
        let (status, _, body) = raw(
            self.addr,
            request("GET", path, &[("Cookie", &self.cookie)], ""),
        )
        .await;
        Res { status, body }
    }

    pub async fn send(&self, method: &str, path: &str, key: u32, body: Value) -> Res {
        let key = format!("00000000-0000-4000-8000-{key:012}");
        let headers = [
            JSON,
            ORIGIN,
            ("Cookie", self.cookie.as_str()),
            (CSRF_HEADER, self.csrf.as_str()),
            ("Idempotency-Key", key.as_str()),
        ];
        let (status, _, body) = raw(
            self.addr,
            request(method, path, &headers, &body.to_string()),
        )
        .await;
        Res { status, body }
    }

    pub async fn post(&self, path: &str, key: u32, body: Value) -> Res {
        self.send("POST", path, key, body).await
    }
}

pub fn seeded() -> (AuthState, BackendState) {
    let auth = AuthState::empty("http://localhost:3000");
    auth.set_fixed_now_secs(NOW);
    let backend = BackendState::local_default();
    for org in [ORG_A, ORG_B] {
        auth.seed_org(org, "Org");
        backend.seed_org(org, "Org", "2026-12-18T12:00:00Z");
    }
    for (id, org, n, role) in [
        (ADMIN_A, ORG_A, 1, Role::Admin),
        (ADMIN_A2, ORG_A, 2, Role::Admin),
        (OPERATOR_A, ORG_A, 3, Role::Operator),
        (AUDITOR_A, ORG_A, 4, Role::Auditor),
        (ADMIN_B, ORG_B, 5, Role::Admin),
    ] {
        let user = User {
            id: id.to_owned(),
            org_id: org.to_owned(),
            wallet: wallet(n),
            role,
            enabled: true,
        };
        auth.seed_user(user.clone());
        backend.seed_user(user);
    }
    (auth, backend)
}

pub async fn serve(auth: AuthState, backend: Option<BackendState>) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let app = router_with_backend(auth, backend);
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

/// A fresh database, one treasury of org A created through the API, and a healthy indexer.
pub struct Live {
    pub addr: SocketAddr,
    pub url: String,
    pub db: PgPool,
    pub treasury: String,
    pub admin: Session,
}

impl Live {
    pub async fn start(name: &str) -> Live {
        let base = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG17 test");
        let slash = base.rfind('/').expect("postgres dsn path");
        let maintenance = PgPool::connect(&format!("{}/postgres", &base[..slash]))
            .await
            .expect("maintenance db");
        for sql in [
            format!("DROP DATABASE IF EXISTS {name}"),
            format!("CREATE DATABASE {name}"),
        ] {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(&maintenance)
                .await
                .expect("database");
        }
        maintenance.close().await;
        let url = format!("{}/{name}", &base[..slash]);
        let (auth, mut backend) = seeded();
        let pg = crate::pg::PgStore::connect(&url).await.expect("pg");
        pg.ensure_schema().await.expect("schema");
        backend.connect_pg(&url).await.expect("attach pg");
        // connect_pg hydrates from the empty database, so seed again.
        let (_, seed) = seeded();
        {
            let users = seed.store.read().expect("lock").users.clone();
            for org in [ORG_A, ORG_B] {
                backend.seed_org(org, "Org", "2026-12-18T12:00:00Z");
            }
            for user in users.values() {
                backend.seed_user(user.clone());
            }
        }
        pg.sync_from_backend(&backend).await.expect("sync");
        let addr = serve(auth.clone(), Some(backend.clone())).await;
        let admin = Session::login(addr, ORG_A, &wallet(1)).await;
        let created = admin
            .post(
                "/api/v1/treasuries",
                1,
                json!({"name": "Ops", "admins": [wallet(1), wallet(2)], "operators": [wallet(3)]}),
            )
            .await;
        assert!(created.status < 300, "{}", created.body);
        backend
            .observe_preparation_finalized(&auth, created.body["id"].as_str().expect("id"), NOW)
            .expect("finalize treasury");
        pg.sync_from_backend(&backend).await.expect("sync treasury");
        let listed = admin.get("/api/v1/treasuries").await;
        let treasury = listed.body["items"][0]["id"]
            .as_str()
            .expect("treasury")
            .to_owned();
        let db = PgPool::connect(&url).await.expect("direct");
        let live = Live {
            addr,
            url,
            db,
            treasury,
            admin,
        };
        live.sql(&format!(
            "INSERT INTO orb_indexer_checkpoint (id, org_id, network, stream, height, block_hash, cursor, updated_at) \
             VALUES (gen_random_uuid(), '{ORG_A}', 'stellar:testnet', 'policy', 900, '0x{}', 'c', to_timestamp({NOW}))",
            "1".repeat(64)
        ))
        .await;
        live
    }

    pub fn path(&self, tail: &str) -> String {
        format!("/api/v1/treasuries/{}/{tail}", self.treasury)
    }

    pub async fn sql(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&self.db)
            .await
            .unwrap_or_else(|e| panic!("{e}: {sql}"));
    }

    pub async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
            .fetch_one(&self.db)
            .await
            .expect("count")
    }

    /// What the indexer writes: a confirmed transaction and the applied preparation it finalized.
    pub async fn applied(&self, kind: &str, payload: Value, n: u32, at: u64) {
        let hash = format!("0x{n:064x}");
        self.sql(&format!(
            "INSERT INTO orb_chain_transaction (id, org_id, network, tx_hash, height, block_hash, result, fee_asset, fee, observed_at) \
             VALUES (gen_random_uuid(), '{ORG_A}', 'stellar:testnet', '{hash}', {n}, '{hash}', 'CONFIRMED', 'XLM', 0, to_timestamp({at})); \
             INSERT INTO orb_preparation (id, org_id, subject_id, phase, signer, network, nonce, digest, unsigned_bytes, \
               expires_at, tx_hash, closed, treasury_id, action_kind, action_payload, projection_state) \
             VALUES (gen_random_uuid(), '{ORG_A}', '{t}', 'ACTIVATE', '{w}', 'stellar:testnet', 'n{n}', '\\x00', '\\x00', \
               to_timestamp({at}), '{hash}', true, '{t}', '{kind}', '{payload}', 'APPLIED')",
            t = self.treasury,
            w = wallet(1),
        ))
        .await;
    }
}

fn rules(per_intent: &str, daily: &str) -> Rules {
    serde_json::from_value(
        json!({"start": "2026-01-01T00:00:00Z", "end": "2027-01-01T00:00:00Z",
        "asset": ASSET, "routes": ["cctp-stellar-sepolia-usdc-v1"], "beneficiaries": [EVM],
        "actions": ["TRANSFER"], "perIntent": per_intent, "daily": daily, "exposure": "10000",
        "feeCap": "1", "nativeCap": "1", "minimum": "1", "threshold": 1, "approvers": [wallet(1)]}),
    )
    .expect("rules")
}

#[test]
fn gov_02_any_wider_axis_is_loosening() {
    let old = rules("100", "200");
    assert!(!loosens(&old, &rules("100", "200")));
    assert!(!loosens(&old, &rules("50", "200")));
    assert!(loosens(&old, &rules("101", "200")));
    // mixed: one limit tighter, one looser
    assert!(loosens(&old, &rules("50", "201")));
    let mut wider = rules("100", "200");
    wider.approvers.push(wallet(2));
    assert!(loosens(&old, &wider));
    let mut two = rules("100", "200");
    two.threshold = 2;
    assert!(loosens(&two, &old));
    assert!(!loosens(&old, &two));
}

#[test]
fn a_fact_is_current_only_with_ledger_freshness_and_healthy_indexer() {
    let seen = Seen::observed(json!(false), "7".to_owned(), NOW);
    assert_eq!(fact(Some(&seen), None, NOW)["status"], "OBSERVED");
    for (out, reason) in [
        (
            fact(Some(&seen), None, NOW + STALE_BALANCE_SECS + 1),
            "STALE",
        ),
        (fact(Some(&seen), Some("INDEXER_GAP"), NOW), "INDEXER_GAP"),
        (fact(None, None, NOW), "NO_OBSERVATION"),
        (unobserved(), "NO_OBSERVER"),
    ] {
        assert_eq!(out["status"], "UNKNOWN");
        assert_eq!(out["value"], Value::Null, "{reason}");
        assert_eq!(out["reason"], reason);
    }
}

#[test]
fn expected_hash_is_the_network_signature_payload_hash() {
    use stellar_xdr::curr::*;
    let tx = Transaction {
        source_account: MuxedAccount::Ed25519(Uint256([1; 32])),
        fee: 100,
        seq_num: SequenceNumber(5),
        cond: Preconditions::None,
        memo: Memo::None,
        operations: VecM::default(),
        ext: TransactionExt::V0,
    };
    let envelope = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx: tx.clone(),
        signatures: VecM::default(),
    });
    let payload = TransactionSignaturePayload {
        network_id: Hash(stellar_testnet_passphrase_hash()),
        tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(tx),
    };
    assert_eq!(
        envelope_tx_hash(&envelope.to_xdr_base64(Limits::none()).expect("xdr")),
        Some(hex_prefixed(&sha256(
            &payload.to_xdr(Limits::none()).expect("payload")
        )))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn governance_routes_keep_tenant_and_session_boundaries() {
    let (auth, backend) = seeded();
    let addr = serve(auth, Some(backend)).await;
    let other = Session::login(addr, ORG_B, &wallet(5)).await;
    let path = "/api/v1/treasuries/00000000-0000-4000-8000-0000000000aa/governance";
    let (status, _, _) = raw(addr, request("GET", path, &[], "")).await;
    assert_eq!(status, 401);
    assert_eq!(other.get(path).await.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b01_governance_state_proposals_and_restart() {
    let live = Live::start("orbitra_live_b01").await;
    let (gov, proposals) = (live.path("governance"), live.path("governance/proposals"));
    let admin = &live.admin;

    // Nothing observed yet beyond the indexer checkpoint: every fact is unknown.
    let v = admin.get(&gov).await;
    assert_eq!(v.status, 200, "{}", v.body);
    for key in [
        "admins",
        "adminQuorum",
        "pendingPolicy",
        "assetPauses",
        "activePolicy",
        "treasuryPaused",
    ] {
        assert_eq!(v.body[key]["status"], "UNKNOWN", "{key}");
        assert_eq!(v.body[key]["value"], Value::Null, "{key}");
    }
    live.applied(
        "PAUSE_TREASURY",
        json!({"kind": "PAUSE_TREASURY"}),
        901,
        NOW,
    )
    .await;
    let v = admin.get(&gov).await;
    assert_eq!(v.body["treasuryPaused"]["status"], "OBSERVED", "{}", v.body);
    assert_eq!(v.body["treasuryPaused"]["value"], true);
    assert_eq!(v.body["treasuryPaused"]["ledger"], "901");

    // Foreign org, narrowed roles.
    let other = Session::login(live.addr, ORG_B, &wallet(5)).await;
    let pause = json!({"action": "PAUSE_ASSET", "asset": ASSET});
    assert_eq!(other.get(&gov).await.status, 404);
    assert_eq!(other.get(&proposals).await.status, 404);
    assert_eq!(other.post(&proposals, 10, pause.clone()).await.status, 404);
    for n in [3, 4] {
        let s = Session::login(live.addr, ORG_A, &wallet(n)).await;
        assert_eq!(s.get(&gov).await.status, 200);
        assert_eq!(s.post(&proposals, 11, pause.clone()).await.status, 403);
    }

    // GOV-06 ticker only and GOV-08 one-key set are refused and leave no record.
    for bad in [
        json!({"action": "PAUSE_ASSET", "asset": "USDC"}),
        json!({"action": "ROTATE_ADMINS", "admins": [wallet(1)]}),
        json!({"action": "ROTATE_ADMINS", "admins": [wallet(1), wallet(1)]}),
        json!({"action": "SET_THRESHOLD", "threshold": 0}),
        json!({"action": "UPGRADE_BOUND", "wasmHash": format!("0x{}", "0".repeat(64)), "rehearsedState": format!("0x{}", "1".repeat(64))}),
    ] {
        assert_eq!(
            admin.post(&proposals, 12, bad.clone()).await.status,
            400,
            "{bad}"
        );
    }
    let rows = "SELECT count(*) FROM orb_governance_proposal";
    assert_eq!(live.count(rows).await, 0);

    // Duplicate and concurrent repeats give one record; a changed body conflicts.
    let rotate = json!({"action": "ROTATE_ADMINS", "admins": [wallet(1), wallet(2)]});
    let (a, b) = tokio::join!(
        admin.post(&proposals, 20, rotate.clone()),
        admin.post(&proposals, 20, rotate.clone())
    );
    assert_eq!((a.status, b.status), (201, 201), "{} {}", a.body, b.body);
    assert_eq!(a.body["id"], b.body["id"]);
    assert_eq!(a.body["grantsAuthority"], false);
    assert_eq!(a.body["quorum"]["configAction"], 3);
    assert_eq!(a.body["result"]["status"], "UNKNOWN");
    assert_eq!(admin.post(&proposals, 20, pause.clone()).await.status, 409);
    assert_eq!(live.count(rows).await, 1);

    // GOV-01: the approval digest comes from the recorded proposal.
    let id = a.body["id"].as_str().expect("id").to_owned();
    let approve = json!({"action": "CFG_APPROVE", "proposalId": id, "cfgSeq": 4, "until": "2026-12-19T12:00:00Z"});
    let c = admin.post(&proposals, 21, approve).await;
    assert_eq!(c.status, 201, "{}", c.body);
    assert_eq!(c.body["function"], "cfg_approve");
    assert_eq!(c.body["effect"]["approvesAction"], "ROTATE_ADMINS");
    let late = json!({"action": "CFG_APPROVE", "proposalId": id, "cfgSeq": 4, "until": "2026-12-26T12:00:00Z"});
    assert_eq!(admin.post(&proposals, 22, late).await.status, 400);

    // Only a chain observation sets the result.
    let one = format!("{proposals}/{id}");
    let hash = format!("0x{}", "a".repeat(64));
    live.sql(&format!(
        "UPDATE orb_governance_proposal SET tx_hash = '{hash}' WHERE id = '{id}'"
    ))
    .await;
    assert_eq!(
        admin.get(&one).await.body["result"]["reason"],
        "NO_OBSERVATION"
    );
    live.sql(&format!(
        "INSERT INTO orb_chain_transaction (id, org_id, network, tx_hash, height, block_hash, result, fee_asset, fee, observed_at) \
         VALUES (gen_random_uuid(), '{ORG_A}', 'stellar:testnet', '{hash}', 950, '{hash}', 'CONFIRMED', 'XLM', 0, to_timestamp({NOW}))"
    ))
    .await;
    assert_eq!(admin.get(&one).await.body["result"]["status"], "CONFIRMED");
    assert_eq!(other.get(&one).await.status, 404);

    // Append-only for the service role.
    for sql in [
        "UPDATE orb_governance_proposal SET action = 'X'",
        "DELETE FROM orb_governance_proposal",
    ] {
        let mut tx = live.db.begin().await.expect("tx");
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx)
            .await
            .expect("role");
        let err = sqlx::query(sql)
            .execute(&mut *tx)
            .await
            .expect_err("denied");
        assert!(err.to_string().contains("permission denied"), "{err}");
    }

    // Restart: a new process over the same database still has the record and replays it.
    let (auth, mut backend) = seeded();
    backend.connect_pg(&live.url).await.expect("restart");
    let addr = serve(auth, Some(backend)).await;
    let again = Session::login(addr, ORG_A, &wallet(1)).await;
    let list = again.get(&proposals).await;
    assert_eq!(list.status, 200, "{}", list.body);
    assert_eq!(list.body["items"].as_array().expect("items").len(), 2);
    assert_eq!(
        again.post(&proposals, 20, rotate).await.body["id"],
        a.body["id"]
    );
}

#[test]
fn aud_37_rail_slots_encode_as_the_contract_struct() {
    let rail = stellar_strkey::Contract([9; 32]).to_string();
    let arg = sc_rail_slots(&None, &Some(rail), &None, "t").unwrap();
    // The treasury-policy test pins the same bytes from `RailSlots::to_xdr`.
    let hex: String = arg.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, RAIL_SLOTS_OFT_ONLY);
}
const RAIL_SLOTS_OFT_ONLY: &str = "0000001100000001000000030000000f0000000463637470000000010000000f0000000369747300000000010000000f000000036f66740000000012000000010909090909090909090909090909090909090909090909090909090909090909";
