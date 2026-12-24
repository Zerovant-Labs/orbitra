use super::*;
use crate::auth::{sign_local_challenge, CSRF_HEADER, SESSION_COOKIE_NAME};
use crate::treasury::{parse_canonical_amount, SEPOLIA_USDC_ASSET_ID, STELLAR_USDC_ASSET_ID};
use axum::body::to_bytes;
use axum::response::IntoResponse;
use axum::{Json, Router};
use orbitra_rail_common::{
    AccountBinding, Ack, Action, AgentProposal, ApprovalRequest, AuditEvent, Balance,
    BalanceObservation, Bind, Challenge, ChallengeRequest, ClaimState, Confirm, CreateTreasury,
    Decision, Delegation, Error, ErrorCode, Identity, Intent, LedgerEntry, NetworkId,
    NewDelegation, NewIntent, NewPolicy, Phase, PlanRequest, PolicyState, PolicyVersion, Prepare,
    Prepared, ProofKind, Quote, QuoteRequest, Reason, Receipt, Recovery, Report, Role, RouteId,
    Rules, Status, Submit, Transition, Treasury, User, Verify,
};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const ORG_A: &str = "00000000-0000-4000-8000-0000000000a1";
const ORG_B: &str = "00000000-0000-4000-8000-0000000000b1";

const USER_ADMIN_A: &str = "00000000-0000-4000-8000-000000000101";
const USER_OP_A: &str = "00000000-0000-4000-8000-000000000102";
const USER_AGENT_A: &str = "00000000-0000-4000-8000-000000000103";
const USER_AUDITOR_A: &str = "00000000-0000-4000-8000-000000000104";
const USER_ADMIN_B: &str = "00000000-0000-4000-8000-000000000201";

const WALLET_ADMIN_A: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const WALLET_OP_A: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";
const WALLET_AGENT_A: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAPAQB4UP";
const WALLET_AUDITOR_A: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAIAQDN56";
const WALLET_ADMIN_B: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAUAQCJZ3";
const EVM_BENEFICIARY: &str = "0x1212121212121212121212121212121212121212";
const EVM_SOURCE: &str = "0x3434343434343434343434343434343434343434";

const NONCE_1: &str = "0x0000000000000000000000000000000000000000000000000000000000000011";
const NONCE_2: &str = "0x0000000000000000000000000000000000000000000000000000000000000022";
const NONCE_3: &str = "0x0000000000000000000000000000000000000000000000000000000000000033";
const TX_H1: &str = "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TX_H2: &str = "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const TX_H3: &str = "0xcccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const TX_H4: &str = "0xdddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const TX_H5: &str = "0xeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const MSG_KEY_1: &str = "0x9999999999999999999999999999999999999999999999999999999999999991";

struct HttpResp {
    status: StatusCode,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn error(&self) -> Error {
        Json::<Error>::from_bytes(&self.body)
            .unwrap_or_else(|e| {
                panic!(
                    "expected Error JSON (status={}): {:?} ({e})",
                    self.status,
                    String::from_utf8_lossy(&self.body)
                )
            })
            .0
    }
}

macro_rules! parse_json {
    ($resp:expr, $ty:ty) => {
        Json::<$ty>::from_bytes(&$resp.body)
            .unwrap_or_else(|e| {
                panic!(
                    "failed to decode {} JSON (status={}): {e} -> {:?}",
                    stringify!($ty),
                    $resp.status,
                    String::from_utf8_lossy(&$resp.body)
                )
            })
            .0
    };
}

macro_rules! parse_page {
    ($resp:expr, $ty:ty) => {{
        let text = std::str::from_utf8(&$resp.body).expect("utf8 page");
        let items_start = text.find("\"items\":").expect("items key") + "\"items\":".len();
        let next_key = text.rfind(",\"next\":").expect("next key");
        let items_slice = &text.as_bytes()[items_start..next_key];
        let next_slice = &text.as_bytes()[next_key + ",\"next\":".len()..text.len() - 1];
        let items = Json::<Vec<$ty>>::from_bytes(items_slice)
            .expect("decode page items")
            .0;
        let next = Json::<String>::from_bytes(next_slice)
            .expect("decode page next")
            .0;
        (items, next)
    }};
}

async fn spawn_server(app: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

async fn to_json_bytes<T: IntoResponse>(val: T) -> Vec<u8> {
    to_bytes(val.into_response().into_body(), 1_048_576)
        .await
        .expect("serialize")
        .to_vec()
}

async fn send_http(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> HttpResp {
    let method = method.to_owned();
    let path = path.to_owned();
    let owned_headers: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    let owned_body = body.map(|b| b.to_vec());

    tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect(addr).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        let mut head =
            format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
        for (k, v) in &owned_headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        if let Some(ref b) = owned_body {
            head.push_str(&format!("Content-Length: {}\r\n", b.len()));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).expect("write head");
        if let Some(ref b) = owned_body {
            stream.write_all(b).expect("write body");
        }
        stream.flush().expect("flush");
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).expect("read");
        parse_http_response(&raw)
    })
    .await
    .expect("http task")
}

fn parse_http_response(raw: &[u8]) -> HttpResp {
    let idx = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("header split");
    let head = std::str::from_utf8(&raw[..idx]).expect("utf8 head");
    let raw_body = &raw[idx + 4..];
    let mut lines = head.split("\r\n");
    let status_line = lines.next().expect("status line");
    let code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .expect("status code")
        .parse()
        .expect("u16");
    let mut headers = Vec::new();
    let mut chunked = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let name = k.trim().to_owned();
            let val = v.trim().to_owned();
            if name.eq_ignore_ascii_case("transfer-encoding")
                && val.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
            headers.push((name, val));
        }
    }
    let body = if chunked {
        let mut out = Vec::new();
        let mut data = raw_body;
        while let Some(pos) = data.windows(2).position(|w| w == b"\r\n") {
            let s = std::str::from_utf8(&data[..pos]).unwrap().trim();
            let sz = usize::from_str_radix(s.split(';').next().unwrap(), 16).unwrap();
            data = &data[pos + 2..];
            if sz == 0 {
                break;
            }
            out.extend_from_slice(&data[..sz]);
            data = &data[sz + 2..];
        }
        out
    } else {
        raw_body.to_vec()
    };
    HttpResp {
        status: StatusCode::from_u16(code).unwrap(),
        headers,
        body,
    }
}

struct ClientSession {
    cookie: String,
    csrf: String,
    identity: Identity,
}

async fn login(addr: SocketAddr, org_id: &str, wallet: &str, kind: ProofKind) -> ClientSession {
    let req = to_json_bytes(Json(ChallengeRequest {
        org_id: org_id.to_owned(),
        wallet: wallet.to_owned(),
        kind,
    }))
    .await;
    let ch_resp = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://localhost:3000"),
        ],
        Some(&req),
    )
    .await;
    assert_eq!(ch_resp.status, StatusCode::OK);
    let ch = parse_json!(ch_resp, Challenge);
    let verify_req = to_json_bytes(Json(Verify {
        challenge_id: ch.id,
        signature: sign_local_challenge(wallet, &ch.payload),
    }))
    .await;
    let v_resp = send_http(
        addr,
        "POST",
        "/api/v1/auth/verify",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://localhost:3000"),
        ],
        Some(&verify_req),
    )
    .await;
    assert_eq!(v_resp.status, StatusCode::OK);
    let cookie = v_resp
        .header("set-cookie")
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let csrf = v_resp.header(CSRF_HEADER).unwrap().to_owned();
    let identity = parse_json!(v_resp, Identity);
    assert!(!cookie.is_empty() && cookie.contains(SESSION_COOKIE_NAME));
    ClientSession {
        cookie,
        csrf,
        identity,
    }
}

async fn authed_post_bytes(
    addr: SocketAddr,
    sess: &ClientSession,
    path: &str,
    idem: &str,
    bytes: &[u8],
) -> HttpResp {
    send_http(
        addr,
        "POST",
        path,
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://localhost:3000"),
            ("Cookie", &sess.cookie),
            (CSRF_HEADER, &sess.csrf),
            ("Idempotency-Key", idem),
        ],
        Some(bytes),
    )
    .await
}

macro_rules! authed_post {
    ($addr:expr, $sess:expr, $path:expr, $idem:expr, $body:expr) => {{
        let bytes = to_json_bytes(Json($body)).await;
        authed_post_bytes($addr, $sess, $path, $idem, &bytes).await
    }};
}

fn setup_states() -> (AuthState, BackendState) {
    let auth = AuthState::empty("http://localhost:3000");
    auth.set_fixed_now_secs(1_797_595_200); // 2026-12-18T12:00:00Z
    auth.seed_org(ORG_A, "Org A");
    auth.seed_org(ORG_B, "Org B");
    let backend = BackendState::local_default();
    backend.seed_org(ORG_A, "Org A", "2026-12-18T12:00:00Z");
    backend.seed_org(ORG_B, "Org B", "2026-12-18T12:00:00Z");
    for (id, org, wallet, role) in [
        (USER_ADMIN_A, ORG_A, WALLET_ADMIN_A, Role::Admin),
        (USER_OP_A, ORG_A, WALLET_OP_A, Role::Operator),
        (USER_AGENT_A, ORG_A, WALLET_AGENT_A, Role::Agent),
        (USER_AUDITOR_A, ORG_A, WALLET_AUDITOR_A, Role::Auditor),
        (USER_ADMIN_B, ORG_B, WALLET_ADMIN_B, Role::Admin),
    ] {
        let user = User {
            id: id.to_owned(),
            org_id: org.to_owned(),
            wallet: wallet.to_owned(),
            role,
            enabled: true,
        };
        auth.seed_user(user.clone());
        backend.seed_user(user);
    }
    (auth, backend)
}

#[tokio::test]
async fn t_023_full_api_lifecycle_recovery_timelock_idempotency_and_cursor_snapshots() {
    let (auth, backend) = setup_states();
    let addr = spawn_server(router_with_backend(auth.clone(), Some(backend.clone()))).await;

    let admin_a = login(addr, ORG_A, WALLET_ADMIN_A, ProofKind::Sep10).await;
    let op_a = login(addr, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;
    assert_eq!(admin_a.identity.user.org_id, ORG_A);

    // 1. Create Treasury + Idempotency replay & 409 mismatch (T-023)
    let create_req = CreateTreasury {
        name: "Alpha Ops Treasury".to_owned(),
        admins: vec![WALLET_ADMIN_A.to_owned()],
        operators: vec![WALLET_OP_A.to_owned()],
    };
    let idk_tr = "00000000-0000-4000-8000-100000000001";
    let tr_prep_r = authed_post!(addr, &admin_a, "/api/v1/treasuries", idk_tr, &create_req);
    assert_eq!(tr_prep_r.status, StatusCode::OK);
    let tr_prep = parse_json!(tr_prep_r, Prepared);

    let tr_replay = authed_post!(addr, &admin_a, "/api/v1/treasuries", idk_tr, &create_req);
    assert_eq!(tr_replay.status, StatusCode::OK);
    assert_eq!(parse_json!(tr_replay, Prepared).id, tr_prep.id);

    let tr_mismatch = authed_post!(
        addr,
        &admin_a,
        "/api/v1/treasuries",
        idk_tr,
        CreateTreasury {
            name: "Different Name".to_owned(),
            admins: vec![WALLET_ADMIN_A.to_owned()],
            operators: vec![WALLET_OP_A.to_owned()],
        }
    );
    assert_eq!(tr_mismatch.status, StatusCode::CONFLICT);
    assert_eq!(tr_mismatch.error().code, ErrorCode::IdempotencyMismatch);

    let rec_tr = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/preparations/{}/transactions", tr_prep.id),
        "00000000-0000-4000-8000-100000000002",
        Submit {
            preparation_id: tr_prep.id.clone(),
            network: NetworkId::StellarTestnet,
            tx_hash: TX_H1.to_owned(),
        }
    );
    assert_eq!(rec_tr.status, StatusCode::ACCEPTED);
    backend
        .observe_preparation_finalized(&auth, &tr_prep.id, auth.now_secs())
        .expect("finalize create treasury");

    let tr_resp = send_http(
        addr,
        "GET",
        "/api/v1/treasuries",
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let (tr_items, _) = parse_page!(tr_resp, Treasury);
    assert_eq!(tr_items.len(), 1);
    let treasury_id = tr_items[0].id.clone();

    // Seed opening double-entry balance (100.0000000 USDC = 1_000_000_000)
    backend
        .seed_opening_balance(
            ORG_A,
            &treasury_id,
            STELLAR_USDC_ASSET_ID,
            1_000_000_000,
            TX_H1,
            "2026-12-18T12:00:00Z",
        )
        .expect("opening balance");

    // 2. Link Stellar account + challenge proof
    let ch_bytes = to_json_bytes(Json(ChallengeRequest {
        org_id: ORG_A.to_owned(),
        wallet: WALLET_ADMIN_A.to_owned(),
        kind: ProofKind::Sep10,
    }))
    .await;
    let ch_r = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://localhost:3000"),
            ("Cookie", &admin_a.cookie),
        ],
        Some(&ch_bytes),
    )
    .await;
    let ch_acc = parse_json!(ch_r, Challenge);
    let acc_resp = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{treasury_id}/accounts"),
        "00000000-0000-4000-8000-100000000003",
        Bind {
            address: WALLET_ADMIN_A.to_owned(),
            network: NetworkId::StellarTestnet,
            proof: Verify {
                challenge_id: ch_acc.id,
                signature: sign_local_challenge(WALLET_ADMIN_A, &ch_acc.payload),
            },
        }
    );
    assert_eq!(acc_resp.status, StatusCode::CREATED);
    let account = parse_json!(acc_resp, AccountBinding);

    // Seed fresh source balance observation
    backend.seed_balance_observation(BalanceObservation {
        id: auth.new_uuid(),
        org_id: ORG_A.to_owned(),
        treasury_id: treasury_id.clone(),
        account_id: account.id.clone(),
        asset: STELLAR_USDC_ASSET_ID.to_owned(),
        height: "100".to_owned(),
        block_hash: TX_H1.to_owned(),
        observed: "500000000".to_owned(),
        observed_at: crate::auth::format_utc_rfc3339(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        ),
    });

    // AUD-13: the deficit comes from the beneficiary's balance (50 of a 60 USDC target).
    let destination_id = auth.new_uuid();
    backend.store.write().unwrap().accounts.insert(
        destination_id.clone(),
        crate::treasury::AccountRow {
            row_no: 1_000,
            linked_by: None,
            binding: AccountBinding {
                id: destination_id.clone(),
                org_id: ORG_A.to_owned(),
                treasury_id: treasury_id.clone(),
                network: NetworkId::Eip15511155111,
                address: EVM_BENEFICIARY.to_owned(),
                verified_at: "2026-12-18T12:00:00Z".to_owned(),
                enabled: true,
            },
        },
    );
    backend.seed_balance_observation(BalanceObservation {
        id: auth.new_uuid(),
        org_id: ORG_A.to_owned(),
        treasury_id: treasury_id.clone(),
        account_id: destination_id,
        asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
        height: "100".to_owned(),
        block_hash: TX_H1.to_owned(),
        observed: "50000000".to_owned(),
        observed_at: crate::auth::format_utc_rfc3339(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        ),
    });

    // 3. Create + Activate Policy
    let pol_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{treasury_id}/policies"),
        "00000000-0000-4000-8000-100000000004",
        NewPolicy {
            rules: Rules {
                start: "2026-12-18T11:00:00Z".to_owned(),
                end: "2026-12-25T12:00:00Z".to_owned(),
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
                beneficiaries: vec![EVM_BENEFICIARY.to_owned()],
                actions: vec![Action::Transfer, Action::ReferenceDeposit],
                per_intent: "200000000".to_owned(),
                daily: "500000000".to_owned(),
                exposure: "1000000000".to_owned(),
                fee_cap: "1000000".to_owned(),
                native_cap: "500000".to_owned(),
                minimum: "9000000".to_owned(),
                threshold: 1,
                approvers: vec![WALLET_ADMIN_A.to_owned()],
            },
        }
    );
    assert_eq!(pol_r.status, StatusCode::CREATED);
    let policy = parse_json!(pol_r, PolicyVersion);
    assert_eq!(policy.state, PolicyState::Draft);

    let act_pol_r = authed_post!(
        addr,
        &admin_a,
        &format!(
            "/api/v1/treasuries/{treasury_id}/policies/{}/activate",
            policy.id
        ),
        "00000000-0000-4000-8000-100000000005",
        Confirm {
            digest: policy.digest.clone(),
        }
    );
    assert_eq!(act_pol_r.status, StatusCode::OK);
    let act_prep = parse_json!(act_pol_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &act_prep.id, auth.now_secs())
        .expect("activate policy");

    // 4. Delegation + Agent deficit proposal
    let del_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{treasury_id}/delegations"),
        "00000000-0000-4000-8000-100000000006",
        NewDelegation {
            user_id: USER_AGENT_A.to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            cap: "200000000".to_owned(),
            expires_at: "2026-12-20T12:00:00Z".to_owned(),
        }
    );
    assert_eq!(del_r.status, StatusCode::OK);
    let del_prep = parse_json!(del_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &del_prep.id, auth.now_secs())
        .expect("create delegation");
    let del_list_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{treasury_id}/delegations"),
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let (dels, _) = parse_page!(del_list_r, Delegation);
    let del_id = dels[0].id.clone();

    let agent_a = login(addr, ORG_A, WALLET_AGENT_A, ProofKind::Sep10).await;
    let prop_r = authed_post!(
        addr,
        &agent_a,
        &format!("/api/v1/treasuries/{treasury_id}/agent-proposals"),
        "00000000-0000-4000-8000-100000000007",
        PlanRequest {
            delegation_id: del_id.clone(),
            account_id: account.id.clone(),
            beneficiary: EVM_BENEFICIARY.to_owned(),
            target: "60000000".to_owned(),
        }
    );
    assert_eq!(prop_r.status, StatusCode::CREATED);
    let proposal = parse_json!(prop_r, AgentProposal);
    assert_eq!(proposal.target, "60000000");
    // 10 USDC short at the destination is 100_000_000 source units, not target minus source.
    assert_eq!(
        backend.store.read().unwrap().quotes[&proposal.quote_id]
            .quote
            .gross,
        "100000000"
    );

    // AUD-24: the stored proposal is the lease; a repeat returns it, another one is blocked.
    let lease = |target: &str| PlanRequest {
        delegation_id: del_id.clone(),
        account_id: account.id.clone(),
        beneficiary: EVM_BENEFICIARY.to_owned(),
        target: target.to_owned(),
    };
    let proposals_path = format!("/api/v1/treasuries/{treasury_id}/agent-proposals");
    let again_r = authed_post!(
        addr,
        &agent_a,
        &proposals_path,
        "00000000-0000-4000-8000-1000000000b0",
        lease("60000000")
    );
    assert_eq!(parse_json!(again_r, AgentProposal).id, proposal.id);
    let other_r = authed_post!(
        addr,
        &agent_a,
        &proposals_path,
        "00000000-0000-4000-8000-1000000000b1",
        lease("65000000")
    );
    assert_eq!(other_r.error().code, ErrorCode::PolicyDenied);
    for p in backend.store.write().unwrap().proposals.iter_mut() {
        p.proposal.created_at = "2026-01-01T00:00:00Z".to_owned();
    }

    // AUD-13: a deficit above the limits and the balance is bounded, not denied.
    let mut low = backend.store.read().unwrap().balances[&(
        ORG_A.to_owned(),
        account.id.clone(),
        STELLAR_USDC_ASSET_ID.to_owned(),
    )]
        .obs
        .clone();
    low.observed = "150000005".to_owned();
    backend.seed_balance_observation(low);
    let big_r = authed_post!(
        addr,
        &agent_a,
        &format!("/api/v1/treasuries/{treasury_id}/agent-proposals"),
        "00000000-0000-4000-8000-1000000000a0",
        PlanRequest {
            delegation_id: del_id.clone(),
            account_id: account.id.clone(),
            beneficiary: EVM_BENEFICIARY.to_owned(),
            target: "300000000".to_owned(),
        }
    );
    assert_eq!(big_r.status, StatusCode::CREATED);
    let big = parse_json!(big_r, AgentProposal);
    assert_eq!(
        backend.store.read().unwrap().quotes[&big.quote_id]
            .quote
            .gross,
        "150000000"
    );

    // AUD-13: a paused treasury gets no agent proposal.
    let paused = |on: bool| {
        let mut s = backend.store.write().unwrap();
        s.treasuries.get_mut(&treasury_id).unwrap().treasury.paused = on;
    };
    paused(true);
    let paused_r = authed_post!(
        addr,
        &agent_a,
        &format!("/api/v1/treasuries/{treasury_id}/agent-proposals"),
        "00000000-0000-4000-8000-1000000000a1",
        PlanRequest {
            delegation_id: del_id.clone(),
            account_id: account.id.clone(),
            beneficiary: EVM_BENEFICIARY.to_owned(),
            target: "60000000".to_owned(),
        }
    );
    paused(false);
    assert_eq!(paused_r.error().code, ErrorCode::PolicyDenied);

    // A source account outside this treasury is not found; a disabled one conflicts.
    macro_rules! propose {
        ($target:expr, $key:expr) => {
            authed_post!(
                addr,
                &agent_a,
                &format!("/api/v1/treasuries/{treasury_id}/agent-proposals"),
                $key,
                PlanRequest {
                    delegation_id: del_id.clone(),
                    account_id: account.id.clone(),
                    beneficiary: EVM_BENEFICIARY.to_owned(),
                    target: $target.to_owned(),
                }
            )
        };
    }
    let rebind = |owner: &str, enabled: bool| {
        let mut s = backend.store.write().unwrap();
        let binding = &mut s.accounts.get_mut(&account.id).unwrap().binding;
        binding.treasury_id = owner.to_owned();
        binding.enabled = enabled;
    };
    rebind("00000000-0000-4000-8000-0000000000ff", true);
    let foreign_r = propose!("60000000", "00000000-0000-4000-8000-1000000000a2");
    rebind(&treasury_id, false);
    let disabled_r = propose!("60000000", "00000000-0000-4000-8000-1000000000a3");
    rebind(&treasury_id, true);
    assert_eq!(foreign_r.error().code, ErrorCode::NotFound);
    assert_eq!(disabled_r.error().code, ErrorCode::StateConflict);

    // A deficit whose quote falls below the policy minimum could never become an intent.
    let dust_r = propose!("55000000", "00000000-0000-4000-8000-1000000000a4");
    assert_eq!(dust_r.error().code, ErrorCode::PolicyDenied);

    // AUD-27: the decision snapshot binds the action and the actor.
    macro_rules! simulate {
        ($sess:expr, $action:expr, $key:expr) => {{
            let r = authed_post!(
                addr,
                $sess,
                &format!(
                    "/api/v1/treasuries/{treasury_id}/policies/{}/simulate",
                    policy.id
                ),
                $key,
                QuoteRequest {
                    treasury_id: treasury_id.clone(),
                    account_id: account.id.clone(),
                    route: RouteId::CctpStellarSepoliaUsdcV1,
                    asset: STELLAR_USDC_ASSET_ID.to_owned(),
                    gross: "100000000".to_owned(),
                    beneficiary: EVM_BENEFICIARY.to_owned(),
                    action: $action,
                }
            );
            parse_json!(r, Decision).snapshot
        }};
    }
    let base = simulate!(
        &admin_a,
        Action::Transfer,
        "00000000-0000-4000-8000-1000000000a2"
    );
    assert_ne!(
        base,
        simulate!(
            &admin_a,
            Action::ReferenceDeposit,
            "00000000-0000-4000-8000-1000000000a3"
        )
    );
    assert_ne!(
        base,
        simulate!(
            &op_a,
            Action::Transfer,
            "00000000-0000-4000-8000-1000000000a4"
        )
    );

    // 5. Quote validations: dust rejection & unsupported route/action
    let dust_q = authed_post!(
        addr,
        &op_a,
        "/api/v1/quotes",
        "00000000-0000-4000-8000-100000000008",
        QuoteRequest {
            treasury_id: treasury_id.clone(),
            account_id: account.id.clone(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            gross: "100000001".to_owned(),
            beneficiary: EVM_BENEFICIARY.to_owned(),
            action: Action::ReferenceDeposit,
        }
    );
    assert_eq!(dust_q.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(dust_q.error().code, ErrorCode::InvalidAmount);

    let bad_route_q = authed_post!(
        addr,
        &op_a,
        "/api/v1/quotes",
        "00000000-0000-4000-8000-100000000009",
        QuoteRequest {
            treasury_id: treasury_id.clone(),
            account_id: account.id.clone(),
            route: RouteId::ItsStellarSepoliaOrbaxV1,
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            gross: "100000000".to_owned(),
            beneficiary: EVM_BENEFICIARY.to_owned(),
            action: Action::ReferenceDeposit,
        }
    );
    assert_eq!(bad_route_q.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_route_q.error().code, ErrorCode::UnsupportedRoute);

    // Valid CCTP quote
    let q_r = authed_post!(
        addr,
        &op_a,
        "/api/v1/quotes",
        "00000000-0000-4000-8000-100000000010",
        QuoteRequest {
            treasury_id: treasury_id.clone(),
            account_id: account.id.clone(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            gross: "100000000".to_owned(),
            beneficiary: EVM_BENEFICIARY.to_owned(),
            action: Action::ReferenceDeposit,
        }
    );
    assert_eq!(q_r.status, StatusCode::OK);
    let quote = parse_json!(q_r, Quote);
    assert_eq!(quote.destination_asset, SEPOLIA_USDC_ASSET_ID);
    // AUD-29: minimum is in 6-decimal message units, (100_000_000 - 100_000 fee) / 10.
    assert_eq!(quote.minimum, "9990000");

    // 6. Create Intent + evaluate -> approve -> reserve -> dispatch -> destination failure -> reclaim
    let i_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/treasuries/{treasury_id}/intents"),
        "00000000-0000-4000-8000-100000000011",
        NewIntent {
            quote_id: quote.id.clone(),
            policy_id: policy.id.clone(),
            nonce: NONCE_1.to_owned(),
        }
    );
    assert_eq!(i_r.status, StatusCode::CREATED);
    let intent = parse_json!(i_r, Intent);
    assert_eq!(intent.status, Status::AwaitingApproval);

    let eval_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/evaluate", intent.id),
        "00000000-0000-4000-8000-100000000012",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(eval_r.status, StatusCode::OK);
    assert!(parse_json!(eval_r, Decision).allowed);

    // AUD-18: a stale balance observation does not authorize.
    let observe = |observed_at: u64| {
        backend.seed_balance_observation(BalanceObservation {
            id: auth.new_uuid(),
            org_id: ORG_A.to_owned(),
            treasury_id: treasury_id.clone(),
            account_id: account.id.clone(),
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            height: "101".to_owned(),
            block_hash: TX_H1.to_owned(),
            observed: "500000000".to_owned(),
            observed_at: crate::auth::format_utc_rfc3339(observed_at),
        })
    };
    // AUD-18: where the indexer observes USDC, no observation does not authorize either.
    {
        let mut s = backend.store.write().unwrap();
        s.require_usdc_observation = true;
        s.balances.remove(&(
            ORG_A.to_owned(),
            account.id.clone(),
            STELLAR_USDC_ASSET_ID.to_owned(),
        ));
    }
    let missing_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/evaluate", intent.id),
        "00000000-0000-4000-8000-100000000098",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    let missing = parse_json!(missing_r, Decision);
    assert!(missing.reasons.contains(&"BALANCE_STALE".to_owned()));

    observe(auth.now_secs() - crate::treasury::STALE_BALANCE_SECS - 1);
    let stale_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/evaluate", intent.id),
        "00000000-0000-4000-8000-100000000099",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    let stale = parse_json!(stale_r, Decision);
    assert!(!stale.allowed);
    assert!(stale.reasons.contains(&"BALANCE_STALE".to_owned()));
    observe(auth.now_secs());

    let app_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/approvals", intent.id),
        "00000000-0000-4000-8000-100000000013",
        ApprovalRequest {
            digest: intent.digest.clone(),
            approve: true,
        }
    );
    let app_prep = parse_json!(app_r, Prepared);
    assert_eq!(app_prep.phase, Phase::Approve);
    backend
        .observe_preparation_finalized(&auth, &app_prep.id, auth.now_secs())
        .expect("finalize approval");

    let res_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", intent.id),
        "00000000-0000-4000-8000-100000000014",
        Prepare {
            phase: Phase::Reserve,
            digest: intent.digest.clone(),
        }
    );
    let res_prep = parse_json!(res_r, Prepared);
    let res_sub = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/submit", intent.id),
        "00000000-0000-4000-8000-100000000015",
        Submit {
            preparation_id: res_prep.id.clone(),
            network: NetworkId::StellarTestnet,
            tx_hash: TX_H2.to_owned(),
        }
    );
    assert_eq!(res_sub.status, StatusCode::ACCEPTED);

    // Different txHash on same preparation -> 409 SUBMISSION_UNKNOWN
    let dup_sub = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/submit", intent.id),
        "00000000-0000-4000-8000-100000000016",
        Submit {
            preparation_id: res_prep.id.clone(),
            network: NetworkId::StellarTestnet,
            tx_hash: TX_H3.to_owned(),
        }
    );
    assert_eq!(dup_sub.status, StatusCode::CONFLICT);
    assert_eq!(dup_sub.error().code, ErrorCode::SubmissionUnknown);

    backend
        .observe_preparation_finalized(&auth, &res_prep.id, auth.now_secs())
        .expect("finalize reserve");

    // Balance reflects held funds
    let bals_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{treasury_id}/balances"),
        &[("Cookie", &op_a.cookie)],
        None,
    )
    .await;
    let (bals, _) = parse_page!(bals_r, Balance);
    let src = bals
        .iter()
        .find(|b| b.observation.asset == STELLAR_USDC_ASSET_ID)
        .unwrap();
    assert_eq!(src.held, "100000000");
    assert_eq!(src.available, "400000000");

    // Dispatch -> Submit -> Finalize (`PENDING`)
    let disp_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", intent.id),
        "00000000-0000-4000-8000-100000000017",
        Prepare {
            phase: Phase::Dispatch,
            digest: intent.digest.clone(),
        }
    );
    let disp_prep = parse_json!(disp_r, Prepared);
    let disp_sub = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/submit", intent.id),
        "00000000-0000-4000-8000-100000000018",
        Submit {
            preparation_id: disp_prep.id.clone(),
            network: NetworkId::StellarTestnet,
            tx_hash: TX_H4.to_owned(),
        }
    );
    assert_eq!(disp_sub.status, StatusCode::ACCEPTED);
    // Sent but not yet observed: a second dispatch payload would be a second transfer.
    let again = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", intent.id),
        "00000000-0000-4000-8000-100000000099",
        Prepare {
            phase: Phase::Dispatch,
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(again.status, StatusCode::CONFLICT);
    backend
        .observe_preparation_finalized(&auth, &disp_prep.id, auth.now_secs())
        .expect("finalize dispatch");

    // Receipt before credit -> 202
    let rcpt_pending = send_http(
        addr,
        "GET",
        &format!("/api/v1/intents/{}/receipt", intent.id),
        &[("Cookie", &op_a.cookie)],
        None,
    )
    .await;
    assert_eq!(rcpt_pending.status, StatusCode::ACCEPTED);

    // Destination action failure -> ActionFailed + Recoverable claim
    backend
        .observe_destination_outcome(
            ORG_A,
            &intent.id,
            TX_H5,
            MSG_KEY_1,
            9_990_000,
            100_000,
            false,
            auth.now_secs(),
        )
        .expect("dest action failed");

    let rcpt_done = send_http(
        addr,
        "GET",
        &format!("/api/v1/intents/{}/receipt", intent.id),
        &[("Cookie", &op_a.cookie)],
        None,
    )
    .await;
    assert_eq!(rcpt_done.status, StatusCode::OK);
    assert_eq!(parse_json!(rcpt_done, Receipt).actual, "9990000");

    // Unauthorized non-admin, non-beneficiary operator cannot prepare reclaim -> 403 FORBIDDEN
    let op_reclaim = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/reclaim", intent.id),
        "00000000-0000-4000-8000-100000000099",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(op_reclaim.status, StatusCode::FORBIDDEN);

    // Whoever proved control of the beneficiary address may act; nobody else may.
    let set_linker = |user: Option<&str>| {
        for a in backend.store.write().unwrap().accounts.values_mut() {
            if a.binding.address == EVM_BENEFICIARY {
                a.linked_by = user.map(str::to_owned);
            }
        }
    };
    set_linker(Some(USER_ADMIN_A));
    let linked_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/intents/{}/recovery", intent.id),
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let linked = parse_json!(linked_r, Recovery);
    assert!(linked.may_retry && linked.may_reclaim);
    let not_linker = send_http(
        addr,
        "GET",
        &format!("/api/v1/intents/{}/recovery", intent.id),
        &[("Cookie", &op_a.cookie)],
        None,
    )
    .await;
    let not_linker = parse_json!(not_linker, Recovery);
    assert!(!not_linker.may_reclaim && not_linker.reason == "NOT_CLAIM_BENEFICIARY");
    set_linker(None);

    // R4: admin is not the claim beneficiary -> 403; then bind the claim to the admin wallet.
    let admin_not_ben = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/reclaim", intent.id),
        "00000000-0000-4000-8000-100000000098",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(admin_not_ben.status, StatusCode::FORBIDDEN);
    backend
        .store
        .write()
        .unwrap()
        .intents
        .get_mut(&intent.id)
        .unwrap()
        .recovery_claims[0]
        .beneficiary = WALLET_ADMIN_A.to_owned();

    // OrbitraVault lets the beneficiary reclaim a RECOVERABLE claim at once, with no 24h wait.
    let early_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/intents/{}/recovery", intent.id),
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let early = parse_json!(early_r, Recovery);
    assert!(early.may_retry && early.may_reclaim);
    assert_eq!(early.reason, "CLAIM_RECOVERABLE");

    // Pause treasury -> retry blocked, reclaim after +24h STILL allowed
    let pause_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{treasury_id}/pause"),
        "00000000-0000-4000-8000-100000000020",
        Confirm {
            digest: policy.digest.clone(),
        }
    );
    let pause_prep = parse_json!(pause_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &pause_prep.id, auth.now_secs())
        .expect("pause treasury");

    auth.advance_time_secs(86_400);
    // Sessions expire after 24h; re-authenticate after timelock elapsed.
    let admin_a = login(addr, ORG_A, WALLET_ADMIN_A, ProofKind::Sep10).await;
    let op_a = login(addr, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;
    let auditor_a = login(addr, ORG_A, WALLET_AUDITOR_A, ProofKind::Sep10).await;
    let admin_b = login(addr, ORG_B, WALLET_ADMIN_B, ProofKind::Sep10).await;
    let rec_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/intents/{}/recovery", intent.id),
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let rec_view = parse_json!(rec_r, Recovery);
    assert!(!rec_view.may_retry);
    assert!(rec_view.may_reclaim);

    // Read-only auditor cannot prepare reclaim -> 403 FORBIDDEN
    let auditor_reclaim = authed_post!(
        addr,
        &auditor_a,
        &format!("/api/v1/intents/{}/reclaim", intent.id),
        "00000000-0000-4000-8000-100000000021",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(auditor_reclaim.status, StatusCode::FORBIDDEN);

    let reclaim_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/reclaim", intent.id),
        "00000000-0000-4000-8000-100000000022",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    let reclaim_prep = parse_json!(reclaim_r, Prepared);
    assert_eq!(reclaim_prep.phase, Phase::Reclaim);
    assert_eq!(reclaim_prep.signer, WALLET_ADMIN_A);
    backend
        .observe_preparation_finalized(&auth, &reclaim_prep.id, auth.now_secs())
        .expect("finalize reclaim");
    let final_intent_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/intents/{}", intent.id),
        &[("Cookie", &op_a.cookie)],
        None,
    )
    .await;
    assert_eq!(
        parse_json!(final_intent_r, Intent).status,
        Status::Reclaimed
    );

    // 7. Snapshot pagination stability (T-023) & cross-org isolation
    let page1_resp = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{treasury_id}/audit-events?limit=2"),
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    assert_eq!(page1_resp.status, StatusCode::OK);
    let (p1_items, p1_next) = parse_page!(page1_resp, AuditEvent);
    assert_eq!(p1_items.len(), 2);
    assert_ne!(p1_next, "END");

    // Mutate after page 1 (resume treasury) before fetching page 2
    let resume_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{treasury_id}/resume"),
        "00000000-0000-4000-8000-100000000023",
        Confirm {
            digest: policy.digest.clone(),
        }
    );
    let resume_prep = parse_json!(resume_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &resume_prep.id, auth.now_secs())
        .expect("resume treasury");

    // Cross-org access to Org A cursor or treasury returns 404
    let cross_cursor = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{treasury_id}/audit-events?cursor={p1_next}"),
        &[("Cookie", &admin_b.cookie)],
        None,
    )
    .await;
    assert_eq!(cross_cursor.status, StatusCode::NOT_FOUND);

    // Walk remaining pages with frozen snapshot cursor - zero duplicates, new event excluded
    let mut all_audit_ids: Vec<String> = p1_items.iter().map(|e| e.id.clone()).collect();
    let mut cur = p1_next;
    while cur != "END" {
        let next_r = send_http(
            addr,
            "GET",
            &format!("/api/v1/treasuries/{treasury_id}/audit-events?limit=2&cursor={cur}"),
            &[("Cookie", &admin_a.cookie)],
            None,
        )
        .await;
        let (np_items, np_next) = parse_page!(next_r, AuditEvent);
        for ev in &np_items {
            assert!(!all_audit_ids.contains(&ev.id), "duplicate cursor item");
            assert_ne!(ev.kind, "treasury.resumed", "snapshot must remain frozen");
            all_audit_ids.push(ev.id.clone());
        }
        cur = np_next;
    }

    // Dual-stream Report export
    let rep_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{treasury_id}/reports?limit=50"),
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let report = parse_json!(rep_r, Report);
    assert!(!report.ledger.is_empty());
    assert!(!report.audit.is_empty());

    // Strict double-entry ledger conservation per asset
    let ledger_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{treasury_id}/ledger?limit=100"),
        &[("Cookie", &op_a.cookie)],
        None,
    )
    .await;
    let (ledger_items, _) = parse_page!(ledger_r, LedgerEntry);
    let mut buckets: BTreeMap<(String, String), i128> = BTreeMap::new();
    for entry in &ledger_items {
        let amt = parse_canonical_amount(&entry.amount).unwrap() as i128;
        assert!(amt > 0);
        assert_ne!(entry.debit, entry.credit);
        *buckets
            .entry((entry.asset.clone(), format!("{:?}", entry.debit)))
            .or_default() += amt;
        *buckets
            .entry((entry.asset.clone(), format!("{:?}", entry.credit)))
            .or_default() -= amt;
    }
    for asset in [STELLAR_USDC_ASSET_ID, SEPOLIA_USDC_ASSET_ID] {
        let sum: i128 = buckets
            .iter()
            .filter(|((a, _), _)| a == asset)
            .map(|(_, v)| *v)
            .sum();
        assert_eq!(sum, 0, "bucket conservation violated for {asset}");
    }
    let _ = ClaimState::Recoverable;
}

#[tokio::test]
async fn t_022_cancellation_releases_hold_audit_chain_continuity_and_quote_expiry() {
    let (auth, backend) = setup_states();
    let addr = spawn_server(router_with_backend(auth.clone(), Some(backend.clone()))).await;
    let admin_a = login(addr, ORG_A, WALLET_ADMIN_A, ProofKind::Sep10).await;
    let op_a = login(addr, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;

    let tr_r = authed_post!(
        addr,
        &admin_a,
        "/api/v1/treasuries",
        "00000000-0000-4000-8000-200000000001",
        CreateTreasury {
            name: "Cancel Test".to_owned(),
            admins: vec![WALLET_ADMIN_A.to_owned()],
            operators: vec![WALLET_OP_A.to_owned()],
        }
    );
    let tr_prep = parse_json!(tr_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &tr_prep.id, auth.now_secs())
        .unwrap();
    let tr_list_r = send_http(
        addr,
        "GET",
        "/api/v1/treasuries",
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let (tr_list, _) = parse_page!(tr_list_r, Treasury);
    let tr_id = tr_list[0].id.clone();

    let ch_bytes = to_json_bytes(Json(ChallengeRequest {
        org_id: ORG_A.to_owned(),
        wallet: EVM_SOURCE.to_owned(),
        kind: ProofKind::Siwe,
    }))
    .await;
    let ch_r = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://localhost:3000"),
            ("Cookie", &admin_a.cookie),
        ],
        Some(&ch_bytes),
    )
    .await;
    let ch_acc = parse_json!(ch_r, Challenge);
    let acc_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{tr_id}/accounts"),
        "00000000-0000-4000-8000-200000000002",
        Bind {
            address: EVM_SOURCE.to_owned(),
            network: NetworkId::Eip15511155111,
            proof: Verify {
                challenge_id: ch_acc.id,
                signature: sign_local_challenge(EVM_SOURCE, &ch_acc.payload),
            },
        }
    );
    let acc = parse_json!(acc_r, AccountBinding);

    let pol_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{tr_id}/policies"),
        "00000000-0000-4000-8000-200000000003",
        NewPolicy {
            rules: Rules {
                start: "2026-12-18T11:00:00Z".to_owned(),
                end: "2026-12-25T12:00:00Z".to_owned(),
                asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                routes: vec![RouteId::CctpSepoliaStellarUsdcV1],
                beneficiaries: vec![
                    "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_owned()
                ],
                actions: vec![Action::Transfer],
                per_intent: "50000000".to_owned(),
                daily: "100000000".to_owned(),
                exposure: "200000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "200000000000000".to_owned(),
                minimum: "1000000".to_owned(),
                threshold: 1,
                approvers: vec![WALLET_ADMIN_A.to_owned()],
            },
        }
    );
    let policy = parse_json!(pol_r, PolicyVersion);
    let act_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{tr_id}/policies/{}/activate", policy.id),
        "00000000-0000-4000-8000-200000000004",
        Confirm {
            digest: policy.digest.clone(),
        }
    );
    let act_p = parse_json!(act_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &act_p.id, auth.now_secs())
        .unwrap();

    // Expired quote -> 409 STALE_QUOTE
    let stale_qr = authed_post!(
        addr,
        &op_a,
        "/api/v1/quotes",
        "00000000-0000-4000-8000-200000000005",
        QuoteRequest {
            treasury_id: tr_id.clone(),
            account_id: acc.id.clone(),
            route: RouteId::CctpSepoliaStellarUsdcV1,
            asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
            gross: "10000000".to_owned(),
            beneficiary: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_owned(),
            action: Action::Transfer,
        }
    );
    let stale_q = parse_json!(stale_qr, Quote);
    auth.advance_time_secs(121);
    let stale_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/treasuries/{tr_id}/intents"),
        "00000000-0000-4000-8000-200000000006",
        NewIntent {
            quote_id: stale_q.id,
            policy_id: policy.id.clone(),
            nonce: NONCE_2.to_owned(),
        }
    );
    assert_eq!(stale_r.status, StatusCode::CONFLICT);
    assert_eq!(stale_r.error().code, ErrorCode::StaleQuote);

    // Fresh quote -> create -> approve -> reserve -> cancel releases hold
    let q2_r = authed_post!(
        addr,
        &op_a,
        "/api/v1/quotes",
        "00000000-0000-4000-8000-200000000007",
        QuoteRequest {
            treasury_id: tr_id.clone(),
            account_id: acc.id.clone(),
            route: RouteId::CctpSepoliaStellarUsdcV1,
            asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
            gross: "10000000".to_owned(),
            beneficiary: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_owned(),
            action: Action::Transfer,
        }
    );
    let q2 = parse_json!(q2_r, Quote);
    // Inbound minimum is 7-decimal Stellar units: (10_000_000 - 10_000 fee) * 10.
    assert_eq!(q2.minimum, "99900000");
    let intent_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/treasuries/{tr_id}/intents"),
        "00000000-0000-4000-8000-200000000008",
        NewIntent {
            quote_id: q2.id,
            policy_id: policy.id.clone(),
            nonce: NONCE_3.to_owned(),
        }
    );
    let intent = parse_json!(intent_r, Intent);

    let ap_r = authed_post!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/approvals", intent.id),
        "00000000-0000-4000-8000-200000000009",
        ApprovalRequest {
            digest: intent.digest.clone(),
            approve: true,
        }
    );
    let ap = parse_json!(ap_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &ap.id, auth.now_secs())
        .unwrap();

    let rp_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", intent.id),
        "00000000-0000-4000-8000-200000000010",
        Prepare {
            phase: Phase::Reserve,
            digest: intent.digest.clone(),
        }
    );
    let rp = parse_json!(rp_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &rp.id, auth.now_secs())
        .unwrap();

    let cancel_r = authed_post!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/cancel", intent.id),
        "00000000-0000-4000-8000-200000000011",
        Reason {
            reason: "operator abort before dispatch".to_owned(),
        }
    );
    assert!(parse_json!(cancel_r, Ack).accepted);

    let tl_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/intents/{}/timeline?limit=50", intent.id),
        &[("Cookie", &op_a.cookie)],
        None,
    )
    .await;
    let (tl, _) = parse_page!(tl_r, Transition);
    assert!(tl.iter().any(|t| t.next == "RELEASED"));
    assert_eq!(tl.last().unwrap().next, "CANCELLED");

    // AuditEvent hash-chain continuity
    let audits_r = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{tr_id}/audit-events?limit=100"),
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let (audits, _) = parse_page!(audits_r, AuditEvent);
    let mut prev = crate::treasury::ZERO_HASH.to_owned();
    for ev in &audits {
        assert_eq!(ev.previous, prev, "audit chain broken at {}", ev.kind);
        prev = ev.digest.clone();
    }
}

// ---- A64: payable obligations, cross-channel dedupe, versioned allocations (B2B-04, B2B-05) ----

mod a64 {
    use super::super::{
        auth::{handle_challenge, handle_verify, sign_local_challenge, AuthState, CSRF_HEADER},
        router_with_backend,
        suppliers::{
            check_allocation_dispatchable, mark_finance_pending, reserve_allocation,
            set_supplier_status, supplier_store,
        },
        BackendState,
    };
    use axum::http::header;
    use ed25519_dalek::{Signer, SigningKey};
    use orbitra_rail_common::{Role, SupplierStatus, Treasury, User};
    use serde_json::{json, Value};

    const ORG: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa1";
    const ORG_X: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa2";
    const TRE: &str = "aaaaaaaa-aaaa-4aaa-8aaa-bbbbbbbbbbb1";
    const U_ADMIN: &str = "aaaaaaaa-aaaa-4aaa-8aaa-cccccccccc01";
    const U_OP: &str = "aaaaaaaa-aaaa-4aaa-8aaa-cccccccccc02";
    const U_AUD: &str = "aaaaaaaa-aaaa-4aaa-8aaa-cccccccccc03";
    const U_X: &str = "aaaaaaaa-aaaa-4aaa-8aaa-cccccccccc04";
    const STELLAR_USDC: &str =
        "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
    const NOW: u64 = 1_797_595_200;
    const ORIGIN: &str = "http://localhost:3000";
    const DUE: &str = "2027-01-15T00:00:00Z";
    const LEG: &str = "0x1111111111111111111111111111111111111111111111111111111111111111";
    const F1: &str = "0x2222222222222222222222222222222222222222222222222222222222222222";
    const F2: &str = "0x3333333333333333333333333333333333333333333333333333333333333333";
    const F3: &str = "0x4444444444444444444444444444444444444444444444444444444444444444";

    struct Sess {
        cookie: String,
        csrf: String,
    }

    fn g_addr(seed: u8) -> (SigningKey, String) {
        let sk = SigningKey::from_bytes(&[seed; 32]);
        let addr = stellar_strkey::ed25519::PublicKey(sk.verifying_key().to_bytes()).to_string();
        (sk, addr)
    }

    async fn login(auth: &AuthState, org: &str, wallet: &str) -> Sess {
        let mut h = axum::http::HeaderMap::new();
        h.insert(header::ORIGIN, ORIGIN.parse().unwrap());
        h.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        let body = format!(r#"{{"orgId":"{org}","wallet":"{wallet}","kind":"SEP10"}}"#);
        let r = handle_challenge(auth, &h, body.as_bytes(), "t")
            .await
            .expect("challenge");
        let b = axum::body::to_bytes(r.into_body(), 16_384).await.unwrap();
        let ch: orbitra_rail_common::Challenge = serde_json::from_slice(&b).unwrap();
        let sig = sign_local_challenge(wallet, &ch.payload);
        let vb = format!(r#"{{"challengeId":"{}","signature":"{sig}"}}"#, ch.id);
        let v = handle_verify(auth, &h, vb.as_bytes(), "t")
            .await
            .expect("verify");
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

    struct Env {
        base: String,
        auth: AuthState,
        c: reqwest::Client,
        backend: BackendState,
        admin: Sess,
        op: Sess,
        aud: Sess,
        other: Sess,
        n: std::sync::atomic::AtomicU32,
    }

    impl Env {
        async fn post(&self, s: &Sess, path: &str, body: Value) -> (u16, Value) {
            let k = self.n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            let r = self
                .c
                .post(format!("{}{path}", self.base))
                .header("Origin", ORIGIN)
                .header("Cookie", &s.cookie)
                .header(CSRF_HEADER, &s.csrf)
                .header(
                    "idempotency-key",
                    format!("55555555-5555-4555-8555-{k:012}"),
                )
                .header("Content-Type", "application/json")
                .body(body.to_string())
                .send()
                .await
                .unwrap();
            let st = r.status().as_u16();
            (st, r.json().await.unwrap_or(Value::Null))
        }
        async fn get(&self, s: &Sess, path: &str) -> (u16, Value) {
            let r = self
                .c
                .get(format!("{}{path}", self.base))
                .header("Cookie", &s.cookie)
                .send()
                .await
                .unwrap();
            let st = r.status().as_u16();
            (st, r.json().await.unwrap_or(Value::Null))
        }
        async fn upload(&self, body: Vec<u8>) -> Value {
            let k = self.n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            let r = self
                .c
                .post(format!("{}/api/v1/treasuries/{TRE}/attachments", self.base))
                .header("Origin", ORIGIN)
                .header("Cookie", &self.admin.cookie)
                .header(CSRF_HEADER, &self.admin.csrf)
                .header(
                    "idempotency-key",
                    format!("66666666-6666-4666-8666-{k:012}"),
                )
                .header("Content-Type", "application/pdf")
                .body(body)
                .send()
                .await
                .unwrap();
            assert!(r.status().is_success());
            r.json().await.unwrap()
        }
    }

    async fn env() -> Env {
        let (_, w_admin) = g_addr(1);
        let (_, w_op) = g_addr(2);
        let (_, w_aud) = g_addr(3);
        let (_, w_x) = g_addr(4);
        let auth = AuthState::empty(ORIGIN);
        auth.set_fixed_now_secs(NOW);
        auth.seed_org(ORG, "Org A");
        auth.seed_org(ORG_X, "Org X");
        for (id, org, w, role) in [
            (U_ADMIN, ORG, &w_admin, Role::Admin),
            (U_OP, ORG, &w_op, Role::Operator),
            (U_AUD, ORG, &w_aud, Role::Auditor),
            (U_X, ORG_X, &w_x, Role::Admin),
        ] {
            auth.seed_user(User {
                id: id.into(),
                org_id: org.into(),
                wallet: w.clone(),
                role,
                enabled: true,
            });
        }
        let backend = BackendState::empty();
        backend.seed_org(ORG, "Org A", "2026-12-18T12:00:00Z");
        backend.seed_org(ORG_X, "Org X", "2026-12-18T12:00:00Z");
        backend.seed_treasury(
            Treasury {
                id: TRE.into(),
                org_id: ORG.into(),
                name: "T".into(),
                contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".into(),
                epoch: LEG.into(),
                paused: false,
                created_at: "2026-12-18T12:00:00Z".into(),
            },
            vec![],
            vec![],
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = router_with_backend(auth.clone(), Some(backend.clone()));
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Env {
            base: format!("http://{addr}"),
            auth: auth.clone(),
            c: reqwest::Client::new(),
            admin: login(&auth, ORG, &w_admin).await,
            op: login(&auth, ORG, &w_op).await,
            aud: login(&auth, ORG, &w_aud).await,
            other: login(&auth, ORG_X, &w_x).await,
            backend,
            n: std::sync::atomic::AtomicU32::new(0),
        }
    }

    fn pdf(tag: u8) -> Vec<u8> {
        format!("%PDF-1.4\n1 0 obj<<>>endobj\n% {tag}\ntrailer<<>>\n%%EOF\n").into_bytes()
    }

    fn inv_path() -> String {
        format!("/api/v1/treasuries/{TRE}/invoices")
    }

    async fn supplier(e: &Env, name: &str) -> String {
        let (st, v) = e
            .post(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/suppliers"),
                json!({"name": name, "ownerId": U_ADMIN}),
            )
            .await;
        assert_eq!(st, 201, "{v}");
        v["id"].as_str().unwrap().to_owned()
    }

    /// Payee proposed, challenged and verified by the independent operator.
    async fn verified_payee(e: &Env, sid: &str, seed: u8, revision: u32) -> String {
        let (sk, addr) = g_addr(seed);
        let (st, p) = e
            .post(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/suppliers/{sid}/payees"),
                json!({"revision": revision, "network": "stellar:testnet", "asset": STELLAR_USDC, "address": addr}),
            )
            .await;
        assert_eq!(st, 201, "{p}");
        let pid = p["id"].as_str().unwrap().to_owned();
        let (st, c) = e
            .post(
                &e.op,
                &format!("/api/v1/treasuries/{TRE}/payees/{pid}/challenge"),
                json!({"revision": revision + 1}),
            )
            .await;
        assert_eq!(st, 200, "{c}");
        let payload = c["challenge"].as_str().unwrap();
        let raw = String::from_utf8(crate::auth::base64_decode(payload).unwrap()).unwrap();
        let nonce = format!(
            "0x{}",
            raw.lines().find_map(|l| l.strip_prefix("nonce:")).unwrap()
        );
        let sig = crate::auth::base64_encode(
            &sk.sign(&crate::auth::base64_decode(payload).unwrap())
                .to_bytes(),
        );
        let (st, v) = e
            .post(
                &e.op,
                &format!("/api/v1/treasuries/{TRE}/payees/{pid}/verify"),
                json!({"revision": revision + 1, "nonce": nonce, "signature": sig}),
            )
            .await;
        assert_eq!(st, 200, "{v}");
        pid
    }

    fn row(sid: &str, number: &str, amount: &str, att: &Value) -> Value {
        json!({
            "supplierId": sid, "invoiceNumber": number, "asset": STELLAR_USDC, "scale": 7,
            "amount": amount, "dueAt": DUE,
            "attachmentId": att["id"], "attachmentDigest": att["digest"],
        })
    }

    #[tokio::test]
    async fn b2b_04_payable_binds_invoice_amount_asset_due_date_and_private_digest() {
        let e = env().await;
        let sid = supplier(&e, "Acme Ltd").await;
        let att = e.upload(pdf(1)).await;
        let (st, v) = e
            .post(
                &e.admin,
                &inv_path(),
                row(&sid, "INV-1042", "1000000000", &att),
            )
            .await;
        assert_eq!(st, 201, "{v}");
        assert_eq!(
            (
                v["state"].as_str(),
                v["outstanding"].as_str(),
                v["scale"].as_u64(),
                v["dueAt"].as_str(),
                v["revision"].as_u64()
            ),
            (
                Some("OPEN"),
                Some("1000000000"),
                Some(7),
                Some(DUE),
                Some(1)
            )
        );
        // unattached file: id that was never uploaded, and an attachment id from another shape
        let mut bad = row(&sid, "INV-1043", "5", &att);
        bad["attachmentId"] = json!("aaaaaaaa-aaaa-4aaa-8aaa-eeeeeeeeeeee");
        assert_eq!(e.post(&e.admin, &inv_path(), bad).await.0, 404);
        let mut bad = row(&sid, "INV-1043", "5", &att);
        bad["attachmentId"] = json!("not-a-uuid");
        assert_eq!(e.post(&e.admin, &inv_path(), bad).await.0, 404);
        // altered digest
        let mut bad = row(&sid, "INV-1043", "5", &att);
        bad["attachmentDigest"] = json!(format!("0x{}", "ab".repeat(32)));
        assert_eq!(e.post(&e.admin, &inv_path(), bad).await.0, 400);
        // asset/scale/amount/date validation
        let mut bad = row(&sid, "INV-1043", "5", &att);
        bad["scale"] = json!(6);
        assert_eq!(e.post(&e.admin, &inv_path(), bad).await.0, 400);
        for amount in ["0", "007", "-1", "1.5", ""] {
            let (st, v) = e
                .post(&e.admin, &inv_path(), row(&sid, "INV-1043", amount, &att))
                .await;
            assert_eq!(
                (st, v["code"].as_str()),
                (422, Some("INVALID_AMOUNT")),
                "{amount}"
            );
        }
        let mut bad = row(&sid, "INV-1043", "5", &att);
        bad["dueAt"] = json!("tomorrow");
        assert_eq!(e.post(&e.admin, &inv_path(), bad).await.0, 400);
        let mut bad = row(&sid, "INV-1043", "5", &att);
        bad["asset"] = json!("eip155:11155111/erc20/0xdeadbeef");
        assert_eq!(e.post(&e.admin, &inv_path(), bad).await.0, 422);
        // roles and tenants
        assert_eq!(
            e.post(&e.aud, &inv_path(), row(&sid, "INV-9", "5", &att))
                .await
                .0,
            403
        );
        assert_eq!(
            e.post(&e.other, &inv_path(), row(&sid, "INV-9", "5", &att))
                .await
                .0,
            404
        );
        assert_eq!(e.get(&e.other, &inv_path()).await.0, 404);
        assert_eq!(
            e.get(&e.aud, &inv_path()).await.1["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // attachment stays private to the organization
        let dl = format!(
            "{}/api/v1/treasuries/{TRE}/attachments/{}",
            e.base,
            att["id"].as_str().unwrap()
        );
        let r =
            e.c.get(&dl)
                .header("Cookie", &e.other.cookie)
                .send()
                .await
                .unwrap();
        assert_eq!(r.status().as_u16(), 404);
        let r =
            e.c.get(&dl)
                .header("Cookie", &e.op.cookie)
                .send()
                .await
                .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        // suspended supplier cannot receive a new payable
        set_supplier_status(&e.backend, ORG, &sid, SupplierStatus::Suspended, "t")
            .await
            .unwrap();
        assert_eq!(
            e.post(&e.admin, &inv_path(), row(&sid, "INV-2000", "5", &att))
                .await
                .0,
            409
        );
    }

    #[tokio::test]
    async fn plan_create_and_bind_hold_one_allocation_per_leg() {
        let e = env().await;
        let sid = supplier(&e, "Acme Ltd").await;
        let att = e.upload(pdf(3)).await;
        let (_, inv) = e
            .post(&e.admin, &inv_path(), row(&sid, "INV-5000", "100", &att))
            .await;
        let (iid, rev) = (
            inv["id"].as_str().unwrap().to_owned(),
            inv["revision"].clone(),
        );
        let pid = verified_payee(&e, &sid, 10, 1).await;
        let addr = g_addr(10).1;
        let plans = format!("/api/v1/treasuries/{TRE}/invoices/{iid}/plans");
        let leg = |p: u32, k: &str, v: Value| json!({"position": p, "beneficiary": addr, "payeeVersionId": pid, "minimum": "1", k: v});
        let body = |legs: Value| {
            json!({"revision": rev, "quoteId": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa9",
                "policyId": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa8", "legs": legs,
                "deadline": "2099-01-01T00:00:00Z"})
        };
        // bps must sum to 10000; fixed cannot exceed the amount owed
        let (st, v) = e
            .post(&e.admin, &plans, body(json!([leg(0, "bps", json!(9999))])))
            .await;
        assert_eq!(
            (st, v["code"].as_str()),
            (422, Some("INVALID_REQUEST")),
            "{v}"
        );
        let (st, _) = e
            .post(
                &e.admin,
                &plans,
                body(json!([leg(0, "fixed", json!("101"))])),
            )
            .await;
        assert_eq!(st, 422);
        let legs = json!([leg(0, "bps", json!(6000)), leg(1, "bps", json!(4000))]);
        let (st, plan) = e.post(&e.admin, &plans, body(legs)).await;
        assert_eq!((st, plan["state"].as_str()), (201, Some("DRAFT")), "{plan}");
        let bind = format!(
            "/api/v1/treasuries/{TRE}/plans/{}/intents",
            plan["id"].as_str().unwrap()
        );
        let h = |d: &str| format!("0x{}", d.repeat(64));
        let (st, _) = e
            .post(
                &e.admin,
                &bind,
                json!({"revision": rev, "digest": h("1"), "nonce": h("2")}),
            )
            .await;
        assert_eq!(st, 409, "digest must match the plan");
        let ok = json!({"revision": rev, "digest": plan["digest"], "nonce": h("2")});
        let (st, v) = e.post(&e.admin, &bind, ok.clone()).await;
        assert_eq!(st, 201, "{v}");
        assert_eq!(
            e.get(&e.admin, &inv_path()).await.1["items"][0]["state"],
            "RESERVED"
        );
        assert_eq!(
            e.post(&e.admin, &bind, ok).await.0,
            409,
            "a locked plan cannot bind twice"
        );
    }

    #[tokio::test]
    async fn b2b_05_one_obligation_across_ui_csv_api_and_partial_allocations() {
        let e = env().await;
        let sid = supplier(&e, "Acme Ltd").await;
        let att = e.upload(pdf(2)).await;
        let imp = format!("{}/import", inv_path());
        // UI, CSV import and API race the same normalized INV-1042
        let ip = inv_path();
        let (a, b, c) = tokio::join!(
            e.post(&e.admin, &ip, row(&sid, "INV-1042", "100", &att)),
            e.post(&e.op, &ip, row(&sid, "inv 1042", "100", &att)),
            e.post(
                &e.admin,
                &imp,
                json!({"dryRun": false, "rows": [row(&sid, "INV1042", "100", &att)]})
            ),
        );
        let (_, l) = e.get(&e.admin, &inv_path()).await;
        assert_eq!(l["items"].as_array().unwrap().len(), 1, "{l}");
        let created = [a.0, b.0].iter().filter(|s| **s == 201).count()
            + (c.1[0]["reason"] == "CREATED") as usize;
        assert_eq!(created, 1, "{a:?} {b:?} {c:?}");
        let id = l["items"][0]["id"].as_str().unwrap().to_owned();
        // same payable with a different amount is a conflict, not a second row
        let (st, v) = e
            .post(&e.admin, &inv_path(), row(&sid, "Inv-1042", "101", &att))
            .await;
        assert_eq!((st, v["code"].as_str()), (409, Some("STATE_CONFLICT")));
        // dry run writes nothing; in-file duplicates collapse
        let (st, r) = e
            .post(
                &e.admin,
                &imp,
                json!({"dryRun": true, "rows": [row(&sid, "INV-7", "9", &att), row(&sid, "inv7", "9", &att), row(&sid, "INV-1042", "100", &att)]}),
            )
            .await;
        assert_eq!(st, 200);
        assert_eq!(
            [
                r[0]["reason"].as_str(),
                r[1]["reason"].as_str(),
                r[2]["reason"].as_str()
            ],
            [Some("WOULD_CREATE"), Some("DUPLICATE"), Some("DUPLICATE")]
        );
        assert_eq!(r[2]["obligationId"], id);
        assert_eq!(
            e.get(&e.admin, &inv_path()).await.1["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            e.post(&e.admin, &imp, json!({"dryRun": false, "rows": []}))
                .await
                .0,
            400
        );

        // allocations: hold, block, accept 60 of 100, allow at most 40
        let pid = verified_payee(&e, &sid, 10, 1).await;
        let a1 = reserve_allocation(
            &e.auth, &e.backend, ORG, &id, &pid, LEG, F1, 60, U_ADMIN, None, "t",
        )
        .await
        .expect("first hold");
        let again = reserve_allocation(
            &e.auth, &e.backend, ORG, &id, &pid, LEG, F1, 60, U_ADMIN, None, "t",
        )
        .await
        .expect("replay is the same allocation");
        assert_eq!(a1.id, again.id);
        let err = reserve_allocation(
            &e.auth, &e.backend, ORG, &id, &pid, LEG, F2, 40, U_ADMIN, None, "t",
        )
        .await
        .unwrap_err();
        assert_eq!(
            err.body.code,
            orbitra_rail_common::ErrorCode::AcceptancePending
        );
        mark_finance_pending(&e.backend, ORG, &id, "t")
            .await
            .unwrap();
        let (_, inv) = e.get(&e.admin, &inv_path()).await;
        assert_eq!(inv["items"][0]["state"], "FINANCE_ACCEPTANCE_PENDING");
        let err = reserve_allocation(
            &e.auth, &e.backend, ORG, &id, &pid, LEG, F2, 40, U_ADMIN, None, "t",
        )
        .await
        .unwrap_err();
        assert_eq!(
            err.body.code,
            orbitra_rail_common::ErrorCode::AcceptancePending
        );
        let dec = format!("{}/{id}/decisions", inv_path());
        let accept = |rev: u32, amount: &str, fact: &str| json!({"revision": rev, "decision": "ACCEPT", "factId": fact, "legId": LEG, "amount": amount, "reason": "received"});
        let rev = inv["items"][0]["revision"].as_u64().unwrap() as u32;
        // only the independent operator decides; stale revision, unknown fact and over-acceptance fail
        assert_eq!(e.post(&e.admin, &dec, accept(rev, "60", F1)).await.0, 403);
        assert_eq!(e.post(&e.op, &dec, accept(rev - 1, "60", F1)).await.0, 409);
        assert_eq!(e.post(&e.op, &dec, accept(rev, "60", F3)).await.0, 409);
        assert_eq!(e.post(&e.op, &dec, accept(rev, "61", F1)).await.0, 422);
        assert_eq!(e.post(&e.op, &dec, accept(rev, "0", F1)).await.0, 422);
        // a fact that resolves to no receipt cannot bound the amount: refused, never capped by the allocation
        assert_eq!(e.post(&e.op, &dec, accept(rev, "60", F1)).await.0, 409);
        // no dispatch exists for the leg, so finance may dispute (releasing the hold) and resolve
        let ctl = |rev: u64, d: &str| json!({"revision": rev, "decision": d, "factId": F1, "legId": LEG, "amount": "0", "reason": "check"});
        let (st, v) = e.post(&e.op, &dec, ctl(rev as u64, "DISPUTE")).await;
        assert_eq!((st, v["state"].as_str()), (200, Some("DISPUTED")), "{v}");
        let (st, v) = e
            .post(&e.op, &dec, ctl(v["revision"].as_u64().unwrap(), "RESOLVE"))
            .await;
        assert_eq!((st, v["state"].as_str()), (200, Some("OPEN")), "{v}");
        let err = reserve_allocation(
            &e.auth, &e.backend, ORG, &id, &pid, LEG, F2, 101, U_ADMIN, None, "t",
        )
        .await
        .unwrap_err();
        assert_eq!(err.body.code, orbitra_rail_common::ErrorCode::InvalidAmount);
        let a2 = reserve_allocation(
            &e.auth, &e.backend, ORG, &id, &pid, LEG, F2, 40, U_ADMIN, None, "t",
        )
        .await
        .expect("at most 40");
        check_allocation_dispatchable(&e.backend, ORG, &a2.id, "t")
            .await
            .expect("fresh payee");
        // destination change after approval: the held allocation is stale at dispatch
        verified_payee(&e, &sid, 11, 2).await;
        let err = check_allocation_dispatchable(&e.backend, ORG, &a2.id, "t")
            .await
            .unwrap_err();
        assert_eq!(err.body.code, orbitra_rail_common::ErrorCode::PayeeStale);
        // a changed destination also blocks new allocations on the old payee version
        let (_, l) = e.get(&e.admin, &inv_path()).await;
        assert_eq!(l["items"][0]["state"], "RESERVED");
        let (st, v) = e
            .post(
                &e.op,
                &dec,
                json!({"revision": l["items"][0]["revision"], "decision": "CLOSE", "factId": F1, "legId": LEG, "amount": "0", "reason": "withdrawn"}),
            )
            .await;
        assert_eq!((st, v["state"].as_str()), (200, Some("CLOSED")));
        assert_eq!(
            check_allocation_dispatchable(&e.backend, ORG, &a2.id, "t")
                .await
                .unwrap_err()
                .status
                .as_u16(),
            409
        );
        let _ = supplier_store(&e.backend);
    }
}
