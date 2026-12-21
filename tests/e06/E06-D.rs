use super::*;
use crate::auth::{
    base64_decode, hex_lower, sign_local_challenge, CSRF_HEADER, SESSION_COOKIE_NAME,
};
use crate::treasury::{parse_canonical_amount, SEPOLIA_USDC_ASSET_ID, STELLAR_USDC_ASSET_ID};
use axum::body::to_bytes;
use axum::response::IntoResponse;
use axum::{Json, Router};
use orbitra_rail_cctp::message::{SEPOLIA_MESSENGER, STELLAR_FORWARDER};
use orbitra_rail_cctp::prepare::keccak256;
use orbitra_rail_common::{
    AccountBinding, Action, ApprovalRequest, AuditEvent, Balance, BalanceObservation, Bind,
    Challenge, ChallengeRequest, Confirm, CreateTreasury, Decision, Delegation, Error, ErrorCode,
    Identity, Intent, LedgerEntry, NetworkId, NewIntent, NewPolicy, Phase, PolicyVersion, Prepared,
    ProofKind, Quote, QuoteRequest, Recovery, Role, RouteId, Rules, Status, Submit, Treasury, User,
    Verify,
};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const ORG_A: &str = "00000000-0000-4000-8000-000000000d01";
const ORG_B: &str = "00000000-0000-4000-8000-000000000d02";

const USER_ADMIN_A: &str = "00000000-0000-4000-8000-00000000d101";
const USER_OP_A: &str = "00000000-0000-4000-8000-00000000d102";
const USER_AUDITOR_A: &str = "00000000-0000-4000-8000-00000000d104";
const USER_ADMIN_B: &str = "00000000-0000-4000-8000-00000000d201";

const WALLET_ADMIN_A: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const WALLET_OP_A: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";
const WALLET_AUDITOR_A: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAIAQDN56";
const WALLET_ADMIN_B: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAUAQCJZ3";
const EVM_BENEFICIARY: &str = "0x1212121212121212121212121212121212121212";
const EVM_SOURCE: &str = "0x3434343434343434343434343434343434343434";

const NONCE_OUTBOUND: &str = "0x000000000000000000000000000000000000000000000000000000000000d011";
const NONCE_INBOUND: &str = "0x000000000000000000000000000000000000000000000000000000000000d022";
const TX_D1: &str = "0x111111111111111111111111111111111111111111111111111111111111d001";
const TX_D2: &str = "0x222222222222222222222222222222222222222222222222222222222222d002";
const TX_D3: &str = "0x333333333333333333333333333333333333333333333333333333333333d003";
const TX_D4: &str = "0x444444444444444444444444444444444444444444444444444444444444d004";
const TX_D5: &str = "0x555555555555555555555555555555555555555555555555555555555555d005";
const TX_D6: &str = "0x666666666666666666666666666666666666666666666666666666666666d006";
const MSG_D1: &str = "0x777777777777777777777777777777777777777777777777777777777777d001";

struct HttpRespD {
    status: StatusCode,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpRespD {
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

macro_rules! parse_json_d {
    ($resp:expr, $ty:ty) => {{
        let r = $resp;
        Json::<$ty>::from_bytes(&r.body)
            .unwrap_or_else(|e| {
                panic!(
                    "failed to decode {} JSON (status={}): {e} -> {:?}",
                    stringify!($ty),
                    r.status,
                    String::from_utf8_lossy(&r.body)
                )
            })
            .0
    }};
}

macro_rules! parse_page_d {
    ($resp:expr, $ty:ty) => {{
        let r = $resp;
        let text = std::str::from_utf8(&r.body).expect("utf8 page");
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

async fn spawn_server_d(app: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

async fn to_json_bytes_d<T: IntoResponse>(val: T) -> Vec<u8> {
    to_bytes(val.into_response().into_body(), 1_048_576)
        .await
        .expect("serialize")
        .to_vec()
}

async fn send_http_d(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> HttpRespD {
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
        parse_http_response_d(&raw)
    })
    .await
    .expect("http task")
}

fn parse_http_response_d(raw: &[u8]) -> HttpRespD {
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
    HttpRespD {
        status: StatusCode::from_u16(code).unwrap(),
        headers,
        body,
    }
}

struct ClientSessionD {
    cookie: String,
    csrf: String,
}

async fn login_d(addr: SocketAddr, org_id: &str, wallet: &str, kind: ProofKind) -> ClientSessionD {
    let req = to_json_bytes_d(Json(ChallengeRequest {
        org_id: org_id.to_owned(),
        wallet: wallet.to_owned(),
        kind,
    }))
    .await;
    let ch_resp = send_http_d(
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
    let ch = parse_json_d!(ch_resp, Challenge);
    let verify_req = to_json_bytes_d(Json(Verify {
        challenge_id: ch.id,
        signature: sign_local_challenge(wallet, &ch.payload),
    }))
    .await;
    let v_resp = send_http_d(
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
    let _id = parse_json_d!(v_resp, Identity);
    assert!(cookie.contains(SESSION_COOKIE_NAME));
    ClientSessionD { cookie, csrf }
}

macro_rules! authed_post_d {
    ($addr:expr, $sess:expr, $path:expr, $idem:expr, $body:expr) => {{
        let bytes = to_json_bytes_d(Json($body)).await;
        send_http_d(
            $addr,
            "POST",
            $path,
            &[
                ("Content-Type", "application/json"),
                ("Origin", "http://localhost:3000"),
                ("Cookie", &$sess.cookie),
                (CSRF_HEADER, &$sess.csrf),
                ("Idempotency-Key", $idem),
            ],
            Some(&bytes),
        )
        .await
    }};
}

fn seed_auth_and_backend() -> (AuthState, BackendState) {
    let auth = AuthState::empty("http://localhost:3000");
    auth.set_fixed_now_secs(1_797_595_200);
    auth.seed_org(ORG_A, "Org D Alpha");
    auth.seed_org(ORG_B, "Org D Beta");
    let mut backend = BackendState::local_default();
    let _ = &mut backend;
    backend.seed_org(ORG_A, "Org D Alpha", "2026-12-18T12:00:00Z");
    backend.seed_org(ORG_B, "Org D Beta", "2026-12-18T12:00:00Z");
    for (id, org, wallet, role) in [
        (USER_ADMIN_A, ORG_A, WALLET_ADMIN_A, Role::Admin),
        (USER_OP_A, ORG_A, WALLET_OP_A, Role::Operator),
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
async fn e06_d_full_rest_lifecycle_simulation_and_eip1193_calldata() {
    let (auth, backend) = seed_auth_and_backend();
    let expected_vault_evm = format!("0x{}", hex_lower(&backend.config.rails.vault_evm));
    let addr = spawn_server_d(router_with_backend(auth.clone(), Some(backend.clone()))).await;

    let admin_a = login_d(addr, ORG_A, WALLET_ADMIN_A, ProofKind::Sep10).await;
    let op_a = login_d(addr, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;
    let _auditor_a = login_d(addr, ORG_A, WALLET_AUDITOR_A, ProofKind::Sep10).await;
    let _initial_admin_b = login_d(addr, ORG_B, WALLET_ADMIN_B, ProofKind::Sep10).await;

    // 1. Create + finalize Treasury
    let tr_prep_r = authed_post_d!(
        addr,
        &admin_a,
        "/api/v1/treasuries",
        "00000000-0000-4000-8000-400000000001",
        CreateTreasury {
            name: "E06-D Settlement Vault".to_owned(),
            admins: vec![WALLET_ADMIN_A.to_owned()],
            operators: vec![WALLET_OP_A.to_owned()],
        }
    );
    assert_eq!(tr_prep_r.status, StatusCode::OK);
    let tr_prep = parse_json_d!(tr_prep_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &tr_prep.id, auth.now_secs())
        .expect("finalize create treasury");

    let tr_list_r = send_http_d(
        addr,
        "GET",
        "/api/v1/treasuries",
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let (trs, _) = parse_page_d!(tr_list_r, Treasury);
    let treasury = trs[0].clone();
    let treasury_id = treasury.id.clone();

    backend
        .seed_opening_balance(
            ORG_A,
            &treasury_id,
            STELLAR_USDC_ASSET_ID,
            200_000_000,
            TX_D1,
            "2026-12-18T12:00:00Z",
        )
        .expect("seed stellar usdc");
    backend
        .seed_opening_balance(
            ORG_A,
            &treasury_id,
            SEPOLIA_USDC_ASSET_ID,
            100_000_000,
            TX_D1,
            "2026-12-18T12:00:00Z",
        )
        .expect("seed sepolia usdc");

    // 2. Link Stellar + EVM accounts
    let ch_s_bytes = to_json_bytes_d(Json(ChallengeRequest {
        org_id: ORG_A.to_owned(),
        wallet: WALLET_ADMIN_A.to_owned(),
        kind: ProofKind::Sep10,
    }))
    .await;
    let ch_s_r = send_http_d(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://localhost:3000"),
            ("Cookie", &admin_a.cookie),
        ],
        Some(&ch_s_bytes),
    )
    .await;
    let ch_s = parse_json_d!(ch_s_r, Challenge);
    let acc_s_r = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{treasury_id}/accounts"),
        "00000000-0000-4000-8000-400000000002",
        Bind {
            address: WALLET_ADMIN_A.to_owned(),
            network: NetworkId::StellarTestnet,
            proof: Verify {
                challenge_id: ch_s.id,
                signature: sign_local_challenge(WALLET_ADMIN_A, &ch_s.payload),
            },
        }
    );
    assert_eq!(acc_s_r.status, StatusCode::CREATED);
    let stellar_account = parse_json_d!(acc_s_r, AccountBinding);

    let ch_e_bytes = to_json_bytes_d(Json(ChallengeRequest {
        org_id: ORG_A.to_owned(),
        wallet: EVM_SOURCE.to_owned(),
        kind: ProofKind::Siwe,
    }))
    .await;
    let ch_e_r = send_http_d(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://localhost:3000"),
            ("Cookie", &admin_a.cookie),
        ],
        Some(&ch_e_bytes),
    )
    .await;
    let ch_e = parse_json_d!(ch_e_r, Challenge);
    let acc_e_r = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{treasury_id}/accounts"),
        "00000000-0000-4000-8000-400000000003",
        Bind {
            address: EVM_SOURCE.to_owned(),
            network: NetworkId::Eip15511155111,
            proof: Verify {
                challenge_id: ch_e.id,
                signature: sign_local_challenge(EVM_SOURCE, &ch_e.payload),
            },
        }
    );
    assert_eq!(acc_e_r.status, StatusCode::CREATED);
    let evm_account = parse_json_d!(acc_e_r, AccountBinding);

    backend.seed_balance_observation(BalanceObservation {
        id: auth.new_uuid(),
        org_id: ORG_A.to_owned(),
        treasury_id: treasury_id.clone(),
        account_id: stellar_account.id.clone(),
        asset: STELLAR_USDC_ASSET_ID.to_owned(),
        height: "100".to_owned(),
        block_hash: TX_D1.to_owned(),
        observed: "200000000".to_owned(),
        observed_at: "2026-12-18T12:00:00Z".to_owned(),
    });

    // 3. Create Policy v1 (perIntent = 2.0000000 USDC = 20_000_000) & run L05 Policy Simulation
    let pol_r = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{treasury_id}/policies"),
        "00000000-0000-4000-8000-400000000004",
        NewPolicy {
            rules: Rules {
                start: "2026-12-18T11:00:00Z".to_owned(),
                end: "2026-12-25T12:00:00Z".to_owned(),
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
                beneficiaries: vec![EVM_BENEFICIARY.to_owned()],
                actions: vec![Action::Transfer, Action::ReferenceDeposit],
                per_intent: "20000000".to_owned(),
                daily: "50000000".to_owned(),
                exposure: "100000000".to_owned(),
                fee_cap: "500000".to_owned(),
                native_cap: "500000".to_owned(),
                minimum: "9000000".to_owned(),
                threshold: 1,
                approvers: vec![WALLET_ADMIN_A.to_owned()],
            },
        }
    );
    assert_eq!(pol_r.status, StatusCode::CREATED);
    let policy = parse_json_d!(pol_r, PolicyVersion);

    let act_r = authed_post_d!(
        addr,
        &admin_a,
        &format!(
            "/api/v1/treasuries/{treasury_id}/policies/{}/activate",
            policy.id
        ),
        "00000000-0000-4000-8000-400000000005",
        Confirm {
            digest: policy.digest.clone(),
        }
    );
    let act_prep = parse_json_d!(act_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &act_prep.id, auth.now_secs())
        .expect("activate policy");

    // L05 over-cap simulation (4.0000000 USDC = 40_000_000 > 20_000_000 cap) MUST be denied
    let sim_over_r = send_http_d(
        addr,
        "POST",
        &format!(
            "/api/v1/treasuries/{treasury_id}/policies/{}/simulate",
            policy.id
        ),
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://localhost:3000"),
            ("Cookie", &op_a.cookie),
            (CSRF_HEADER, &op_a.csrf),
        ],
        Some(
            &to_json_bytes_d(Json(QuoteRequest {
                treasury_id: treasury_id.clone(),
                account_id: stellar_account.id.clone(),
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                gross: "40000000".to_owned(),
                beneficiary: EVM_BENEFICIARY.to_owned(),
                action: Action::ReferenceDeposit,
            }))
            .await,
        ),
    )
    .await;
    assert_eq!(sim_over_r.status, StatusCode::OK);
    let sim_over = parse_json_d!(sim_over_r, Decision);
    assert!(
        !sim_over.allowed,
        "40_000_000 over 20_000_000 cap must fail"
    );
    assert!(sim_over
        .reasons
        .iter()
        .any(|r| r.contains("EXCEEDS_PER_INTENT_LIMIT")));

    // Valid within-cap simulation (10_000_000 <= 20_000_000) MUST succeed
    let sim_ok_r = send_http_d(
        addr,
        "POST",
        &format!(
            "/api/v1/treasuries/{treasury_id}/policies/{}/simulate",
            policy.id
        ),
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://localhost:3000"),
            ("Cookie", &op_a.cookie),
            (CSRF_HEADER, &op_a.csrf),
        ],
        Some(
            &to_json_bytes_d(Json(QuoteRequest {
                treasury_id: treasury_id.clone(),
                account_id: stellar_account.id.clone(),
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                gross: "10000000".to_owned(),
                beneficiary: EVM_BENEFICIARY.to_owned(),
                action: Action::ReferenceDeposit,
            }))
            .await,
        ),
    )
    .await;
    assert_eq!(sim_ok_r.status, StatusCode::OK);
    let sim_ok = parse_json_d!(sim_ok_r, Decision);
    assert!(
        sim_ok.allowed,
        "within-cap simulation failed: {:?}",
        sim_ok.reasons
    );

    // 4. Outbound Intent -> Evaluate -> Approve -> Reserve -> Dispatch -> Destination Fail -> Retry EIP-1193 Calldata -> Reclaim EIP-1193 Calldata
    let q_out_r = authed_post_d!(
        addr,
        &op_a,
        "/api/v1/quotes",
        "00000000-0000-4000-8000-400000000006",
        QuoteRequest {
            treasury_id: treasury_id.clone(),
            account_id: stellar_account.id.clone(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            gross: "10000000".to_owned(),
            beneficiary: EVM_BENEFICIARY.to_owned(),
            action: Action::ReferenceDeposit,
        }
    );
    assert_eq!(q_out_r.status, StatusCode::OK);
    let q_out = parse_json_d!(q_out_r, Quote);

    let intent_r = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/treasuries/{treasury_id}/intents"),
        "00000000-0000-4000-8000-400000000007",
        NewIntent {
            quote_id: q_out.id.clone(),
            policy_id: policy.id.clone(),
            nonce: NONCE_OUTBOUND.to_owned(),
        }
    );
    assert_eq!(intent_r.status, StatusCode::CREATED);
    let intent = parse_json_d!(intent_r, Intent);

    let eval_r = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/evaluate", intent.id),
        "00000000-0000-4000-8000-400000000008",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    assert!(parse_json_d!(eval_r, Decision).allowed);

    let app_r = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/approvals", intent.id),
        "00000000-0000-4000-8000-400000000009",
        ApprovalRequest {
            digest: intent.digest.clone(),
            approve: true,
        }
    );
    let app_prep = parse_json_d!(app_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &app_prep.id, auth.now_secs())
        .expect("approve");

    let res_r = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", intent.id),
        "00000000-0000-4000-8000-400000000010",
        Prepare {
            phase: Phase::Reserve,
            digest: intent.digest.clone(),
        }
    );
    let res_prep = parse_json_d!(res_r, Prepared);
    let res_sub = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/submit", intent.id),
        "00000000-0000-4000-8000-400000000011",
        Submit {
            preparation_id: res_prep.id.clone(),
            network: NetworkId::StellarTestnet,
            tx_hash: TX_D2.to_owned(),
        }
    );
    assert_eq!(res_sub.status, StatusCode::ACCEPTED);
    backend
        .observe_preparation_finalized(&auth, &res_prep.id, auth.now_secs())
        .expect("finalize reserve");

    let disp_r = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", intent.id),
        "00000000-0000-4000-8000-400000000012",
        Prepare {
            phase: Phase::Dispatch,
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(disp_r.status, StatusCode::OK);
    let disp_prep = parse_json_d!(disp_r, Prepared);
    assert!(disp_prep.unsigned.starts_with("U09ST0JBTi9DQ1RQL0JVUk4vMQ"));

    let disp_sub = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/submit", intent.id),
        "00000000-0000-4000-8000-400000000013",
        Submit {
            preparation_id: disp_prep.id.clone(),
            network: NetworkId::StellarTestnet,
            tx_hash: TX_D3.to_owned(),
        }
    );
    assert_eq!(disp_sub.status, StatusCode::ACCEPTED);
    backend
        .observe_preparation_finalized(&auth, &disp_prep.id, auth.now_secs())
        .expect("finalize dispatch");

    // Destination action fails -> ActionFailed -> verify /recovery & Retry EIP-1193 ABI Calldata
    backend
        .observe_destination_outcome(
            ORG_A,
            &intent.id,
            TX_D4,
            MSG_D1,
            990_000,
            10_000,
            false,
            auth.now_secs(),
        )
        .expect("dest action failed");

    // R4: admin cannot substitute for the claim beneficiary.
    let not_ben = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/retry", intent.id),
        "00000000-0000-4000-8000-400000000099",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(not_ben.status, StatusCode::FORBIDDEN);
    backend
        .store
        .write()
        .unwrap()
        .intents
        .get_mut(&intent.id)
        .unwrap()
        .recovery_claims[0]
        .beneficiary = WALLET_ADMIN_A.to_owned();

    let rec_r = send_http_d(
        addr,
        "GET",
        &format!("/api/v1/intents/{}/recovery", intent.id),
        &[("Cookie", &admin_a.cookie)],
        None,
    )
    .await;
    let rec_view = parse_json_d!(rec_r, Recovery);
    assert!(rec_view.may_retry);
    assert!(!rec_view.may_reclaim);

    let retry_r = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/retry", intent.id),
        "00000000-0000-4000-8000-400000000014",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(retry_r.status, StatusCode::OK);
    let retry_prep = parse_json_d!(retry_r, Prepared);
    assert_eq!(retry_prep.phase, Phase::Retry);
    assert_eq!(retry_prep.network, NetworkId::Eip15511155111);
    let retry_json_raw = base64_decode(&retry_prep.unsigned).expect("retry b64");
    let retry_env: serde_json::Value =
        serde_json::from_slice(&retry_json_raw).expect("retry eip1193 json");
    assert_eq!(retry_env["method"], "execute");
    assert_eq!(retry_env["chainId"], "0xaa36a7");
    assert_eq!(retry_env["value"], "0x0");
    assert_eq!(retry_env["to"], expected_vault_evm);
    let expected_exec_sel = format!(
        "0x{}",
        hex_lower(&keccak256(b"execute(bytes32,uint32)")[..4])
    );
    let retry_data = retry_env["data"].as_str().expect("retry data");
    assert!(retry_data.starts_with(&expected_exec_sel));
    assert_eq!(retry_data.len(), 2 + 68 * 2);

    // Advance clock +24h and verify Reclaim EIP-1193 ABI Calldata
    auth.advance_time_secs(86_400);
    let admin_a = login_d(addr, ORG_A, WALLET_ADMIN_A, ProofKind::Sep10).await;
    let op_a = login_d(addr, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;
    let auditor_a = login_d(addr, ORG_A, WALLET_AUDITOR_A, ProofKind::Sep10).await;
    let admin_b = login_d(addr, ORG_B, WALLET_ADMIN_B, ProofKind::Sep10).await;

    let reclaim_r = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/reclaim", intent.id),
        "00000000-0000-4000-8000-400000000015",
        Confirm {
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(reclaim_r.status, StatusCode::OK);
    let reclaim_prep = parse_json_d!(reclaim_r, Prepared);
    assert_eq!(reclaim_prep.phase, Phase::Reclaim);
    let reclaim_json_raw = base64_decode(&reclaim_prep.unsigned).expect("reclaim b64");
    let reclaim_env: serde_json::Value =
        serde_json::from_slice(&reclaim_json_raw).expect("reclaim eip1193 json");
    assert_eq!(reclaim_env["method"], "reclaim");
    assert_eq!(reclaim_env["chainId"], "0xaa36a7");
    assert_eq!(reclaim_env["to"], expected_vault_evm);
    let expected_rec_sel = format!("0x{}", hex_lower(&keccak256(b"reclaim(bytes32)")[..4]));
    let reclaim_data = reclaim_env["data"].as_str().expect("reclaim data");
    assert!(reclaim_data.starts_with(&expected_rec_sel));
    assert_eq!(reclaim_data.len(), 2 + 36 * 2);

    let rec_sub = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/submit", intent.id),
        "00000000-0000-4000-8000-400000000016",
        Submit {
            preparation_id: reclaim_prep.id.clone(),
            network: NetworkId::Eip15511155111,
            tx_hash: TX_D5.to_owned(),
        }
    );
    assert_eq!(rec_sub.status, StatusCode::ACCEPTED);
    backend
        .observe_preparation_finalized(&auth, &reclaim_prep.id, auth.now_secs())
        .expect("finalize reclaim");

    let final_i_r = send_http_d(
        addr,
        "GET",
        &format!("/api/v1/intents/{}", intent.id),
        &[("Cookie", &op_a.cookie)],
        None,
    )
    .await;
    assert_eq!(parse_json_d!(final_i_r, Intent).status, Status::Reclaimed);

    // 5. Inbound Sepolia -> Stellar CCTP Dispatch yields depositForBurnWithHook JSON Envelope
    let pol_in_r = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/treasuries/{treasury_id}/policies"),
        "00000000-0000-4000-8000-400000000017",
        NewPolicy {
            rules: Rules {
                start: "2026-12-18T11:00:00Z".to_owned(),
                end: "2026-12-30T12:00:00Z".to_owned(),
                asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                routes: vec![RouteId::CctpSepoliaStellarUsdcV1],
                beneficiaries: vec![WALLET_ADMIN_A.to_owned()],
                actions: vec![Action::Transfer],
                per_intent: "3000000".to_owned(),
                daily: "10000000".to_owned(),
                exposure: "20000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "100000000000000".to_owned(),
                minimum: "900000".to_owned(),
                threshold: 1,
                approvers: vec![WALLET_ADMIN_A.to_owned()],
            },
        }
    );
    assert_eq!(pol_in_r.status, StatusCode::CREATED);
    let pol_in = parse_json_d!(pol_in_r, PolicyVersion);
    let act_in_r = authed_post_d!(
        addr,
        &admin_a,
        &format!(
            "/api/v1/treasuries/{treasury_id}/policies/{}/activate",
            pol_in.id
        ),
        "00000000-0000-4000-8000-400000000018",
        Confirm {
            digest: pol_in.digest.clone(),
        }
    );
    let act_in_prep = parse_json_d!(act_in_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &act_in_prep.id, auth.now_secs())
        .expect("activate inbound policy");

    let q_in_r = authed_post_d!(
        addr,
        &op_a,
        "/api/v1/quotes",
        "00000000-0000-4000-8000-400000000019",
        QuoteRequest {
            treasury_id: treasury_id.clone(),
            account_id: evm_account.id.clone(),
            route: RouteId::CctpSepoliaStellarUsdcV1,
            asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
            gross: "1000000".to_owned(),
            beneficiary: WALLET_ADMIN_A.to_owned(),
            action: Action::Transfer,
        }
    );
    assert_eq!(q_in_r.status, StatusCode::OK);
    let q_in = parse_json_d!(q_in_r, Quote);

    let in_int_r = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/treasuries/{treasury_id}/intents"),
        "00000000-0000-4000-8000-400000000020",
        NewIntent {
            quote_id: q_in.id.clone(),
            policy_id: pol_in.id.clone(),
            nonce: NONCE_INBOUND.to_owned(),
        }
    );
    let in_intent = parse_json_d!(in_int_r, Intent);
    let in_app_r = authed_post_d!(
        addr,
        &admin_a,
        &format!("/api/v1/intents/{}/approvals", in_intent.id),
        "00000000-0000-4000-8000-400000000021",
        ApprovalRequest {
            digest: in_intent.digest.clone(),
            approve: true,
        }
    );
    let in_app = parse_json_d!(in_app_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &in_app.id, auth.now_secs())
        .expect("approve inbound");

    let in_res_r = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", in_intent.id),
        "00000000-0000-4000-8000-400000000022",
        Prepare {
            phase: Phase::Reserve,
            digest: in_intent.digest.clone(),
        }
    );
    let in_res = parse_json_d!(in_res_r, Prepared);
    backend
        .observe_preparation_finalized(&auth, &in_res.id, auth.now_secs())
        .expect("reserve inbound");

    let in_disp_r = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", in_intent.id),
        "00000000-0000-4000-8000-400000000023",
        Prepare {
            phase: Phase::Dispatch,
            digest: in_intent.digest.clone(),
        }
    );
    assert_eq!(in_disp_r.status, StatusCode::OK);
    let in_disp = parse_json_d!(in_disp_r, Prepared);
    assert_eq!(in_disp.network, NetworkId::Eip15511155111);
    let in_env_raw = base64_decode(&in_disp.unsigned).expect("inbound b64");
    let in_env: serde_json::Value =
        serde_json::from_slice(&in_env_raw).expect("inbound eip1193 json");
    assert_eq!(in_env["method"], "depositForBurnWithHook");
    assert_eq!(in_env["chainId"], "0xaa36a7");
    assert_eq!(in_env["to"], SEPOLIA_MESSENGER);
    assert!(in_env["data"].as_str().is_some_and(|s| s.starts_with("0x")));
    let _ = STELLAR_FORWARDER;

    // 6. Cross-tenant isolation & double-entry ledger balance check
    let cross_r = send_http_d(
        addr,
        "GET",
        &format!("/api/v1/intents/{}", intent.id),
        &[("Cookie", &admin_b.cookie)],
        None,
    )
    .await;
    assert_eq!(cross_r.status, StatusCode::NOT_FOUND);
    assert_eq!(cross_r.error().code, ErrorCode::NotFound);

    let ledger_r = send_http_d(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{treasury_id}/ledger?limit=100"),
        &[("Cookie", &auditor_a.cookie)],
        None,
    )
    .await;
    let (ledger_items, _) = parse_page_d!(ledger_r, LedgerEntry);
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
        let net: i128 = buckets
            .iter()
            .filter(|((a, _), _)| a == asset)
            .map(|(_, v)| *v)
            .sum();
        assert_eq!(net, 0, "bucket conservation violated for {asset}");
    }
    assert!(ledger_items.len() >= 2);
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_e06_d_lifecycle_and_restart_hydration() {
    let base_db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
        .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG17 test");
    let slash = base_db_url.rfind('/').expect("postgres dsn path");
    let admin_url = format!("{}/postgres", &base_db_url[..slash]);
    let isolated_db = "orbitra_live_e06_d";
    let db_url = format!("{}/{}", &base_db_url[..slash], isolated_db);
    let admin_pg = crate::pg::PgStore::connect(&admin_url)
        .await
        .expect("connect maintenance db");
    let _ = sqlx::query("DROP DATABASE IF EXISTS orbitra_live_e06_d")
        .execute(admin_pg.pool())
        .await;
    sqlx::query("CREATE DATABASE orbitra_live_e06_d")
        .execute(admin_pg.pool())
        .await
        .expect("create isolated e06_d test db");
    drop(admin_pg);

    let (auth, mut backend) = seed_auth_and_backend();
    let pg = crate::pg::PgStore::connect(&db_url)
        .await
        .expect("connect pg");
    pg.ensure_schema().await.expect("ensure schema");
    backend.connect_pg(&db_url).await.expect("attach pg");
    backend.seed_org(ORG_A, "Org D Alpha", "2026-12-18T12:00:00Z");
    backend.seed_org(ORG_B, "Org D Beta", "2026-12-18T12:00:00Z");
    for (id, org, wallet, role) in [
        (USER_ADMIN_A, ORG_A, WALLET_ADMIN_A, Role::Admin),
        (USER_OP_A, ORG_A, WALLET_OP_A, Role::Operator),
        (USER_AUDITOR_A, ORG_A, WALLET_AUDITOR_A, Role::Auditor),
        (USER_ADMIN_B, ORG_B, WALLET_ADMIN_B, Role::Admin),
    ] {
        backend.seed_user(User {
            id: id.to_owned(),
            org_id: org.to_owned(),
            wallet: wallet.to_owned(),
            role,
            enabled: true,
        });
    }
    pg.sync_from_backend(&backend)
        .await
        .expect("sync seeded orgs/users to pg");

    let addr = spawn_server_d(router_with_backend(auth.clone(), Some(backend.clone()))).await;
    let admin_a = login_d(addr, ORG_A, WALLET_ADMIN_A, ProofKind::Sep10).await;
    let op_a = login_d(addr, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;

    let tr_prep = parse_json_d!(
        authed_post_d!(
            addr,
            &admin_a,
            "/api/v1/treasuries",
            "00000000-0000-4000-8000-500000000001",
            CreateTreasury {
                name: "PG17 Restart Treasury".to_owned(),
                admins: vec![WALLET_ADMIN_A.to_owned()],
                operators: vec![WALLET_OP_A.to_owned()],
            }
        ),
        Prepared
    );
    backend
        .observe_preparation_finalized(&auth, &tr_prep.id, auth.now_secs())
        .expect("finalize create");

    let (trs, _) = parse_page_d!(
        send_http_d(
            addr,
            "GET",
            "/api/v1/treasuries",
            &[("Cookie", &admin_a.cookie)],
            None
        )
        .await,
        Treasury
    );
    let treasury_id = trs[0].id.clone();

    backend
        .seed_opening_balance(
            ORG_A,
            &treasury_id,
            STELLAR_USDC_ASSET_ID,
            150_000_000,
            TX_D6,
            "2026-12-18T12:00:00Z",
        )
        .expect("opening balance");

    let ch_s = parse_json_d!(
        send_http_d(
            addr,
            "POST",
            "/api/v1/auth/challenge",
            &[
                ("Content-Type", "application/json"),
                ("Origin", "http://localhost:3000"),
                ("Cookie", &admin_a.cookie),
            ],
            Some(
                &to_json_bytes_d(Json(ChallengeRequest {
                    org_id: ORG_A.to_owned(),
                    wallet: WALLET_ADMIN_A.to_owned(),
                    kind: ProofKind::Sep10,
                }))
                .await
            )
        )
        .await,
        Challenge
    );
    let acc = parse_json_d!(
        authed_post_d!(
            addr,
            &admin_a,
            &format!("/api/v1/treasuries/{treasury_id}/accounts"),
            "00000000-0000-4000-8000-500000000002",
            Bind {
                address: WALLET_ADMIN_A.to_owned(),
                network: NetworkId::StellarTestnet,
                proof: Verify {
                    challenge_id: ch_s.id,
                    signature: sign_local_challenge(WALLET_ADMIN_A, &ch_s.payload),
                },
            }
        ),
        AccountBinding
    );
    backend.seed_balance_observation(BalanceObservation {
        id: auth.new_uuid(),
        org_id: ORG_A.to_owned(),
        treasury_id: treasury_id.clone(),
        account_id: acc.id.clone(),
        asset: STELLAR_USDC_ASSET_ID.to_owned(),
        height: "100".to_owned(),
        block_hash: TX_D6.to_owned(),
        observed: "150000000".to_owned(),
        observed_at: "2026-12-18T12:00:00Z".to_owned(),
    });

    let pol = parse_json_d!(
        authed_post_d!(
            addr,
            &admin_a,
            &format!("/api/v1/treasuries/{treasury_id}/policies"),
            "00000000-0000-4000-8000-500000000003",
            NewPolicy {
                rules: Rules {
                    start: "2026-12-18T11:00:00Z".to_owned(),
                    end: "2026-12-25T12:00:00Z".to_owned(),
                    asset: STELLAR_USDC_ASSET_ID.to_owned(),
                    routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
                    beneficiaries: vec![EVM_BENEFICIARY.to_owned()],
                    actions: vec![Action::ReferenceDeposit],
                    per_intent: "20000000".to_owned(),
                    daily: "40000000".to_owned(),
                    exposure: "100000000".to_owned(),
                    fee_cap: "500000".to_owned(),
                    native_cap: "500000".to_owned(),
                    minimum: "9000000".to_owned(),
                    threshold: 1,
                    approvers: vec![WALLET_ADMIN_A.to_owned()],
                },
            }
        ),
        PolicyVersion
    );
    let act_p = parse_json_d!(
        authed_post_d!(
            addr,
            &admin_a,
            &format!(
                "/api/v1/treasuries/{treasury_id}/policies/{}/activate",
                pol.id
            ),
            "00000000-0000-4000-8000-500000000004",
            Confirm {
                digest: pol.digest.clone(),
            }
        ),
        Prepared
    );
    backend
        .observe_preparation_finalized(&auth, &act_p.id, auth.now_secs())
        .expect("activate");

    let q = parse_json_d!(
        authed_post_d!(
            addr,
            &op_a,
            "/api/v1/quotes",
            "00000000-0000-4000-8000-500000000005",
            QuoteRequest {
                treasury_id: treasury_id.clone(),
                account_id: acc.id.clone(),
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                gross: "10000000".to_owned(),
                beneficiary: EVM_BENEFICIARY.to_owned(),
                action: Action::ReferenceDeposit,
            }
        ),
        Quote
    );
    let intent = parse_json_d!(
        authed_post_d!(
            addr,
            &op_a,
            &format!("/api/v1/treasuries/{treasury_id}/intents"),
            "00000000-0000-4000-8000-500000000006",
            NewIntent {
                quote_id: q.id.clone(),
                policy_id: pol.id.clone(),
                nonce: NONCE_OUTBOUND.to_owned(),
            }
        ),
        Intent
    );
    pg.sync_from_backend(&backend)
        .await
        .expect("sync to pg before simulated restart");

    drop(backend);
    let (auth2, mut restarted) = seed_auth_and_backend();
    restarted
        .connect_pg(&db_url)
        .await
        .expect("rehydrate from pg");
    let addr2 = spawn_server_d(router_with_backend(auth2, Some(restarted))).await;
    let op2 = login_d(addr2, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;

    let fetched_i_r = send_http_d(
        addr2,
        "GET",
        &format!("/api/v1/intents/{}", intent.id),
        &[("Cookie", &op2.cookie)],
        None,
    )
    .await;
    assert_eq!(fetched_i_r.status, StatusCode::OK);
    let fetched_i = parse_json_d!(fetched_i_r, Intent);
    assert_eq!(fetched_i.digest, intent.digest);

    let (bals2, _) = parse_page_d!(
        send_http_d(
            addr2,
            "GET",
            &format!("/api/v1/treasuries/{treasury_id}/balances"),
            &[("Cookie", &op2.cookie)],
            None,
        )
        .await,
        Balance
    );
    assert_eq!(bals2[0].available, "150000000");

    let (audits2, _) = parse_page_d!(
        send_http_d(
            addr2,
            "GET",
            &format!("/api/v1/treasuries/{treasury_id}/audit-events?limit=50"),
            &[("Cookie", &op2.cookie)],
            None,
        )
        .await,
        AuditEvent
    );
    assert!(!audits2.is_empty());
    let (ledger2, _) = parse_page_d!(
        send_http_d(
            addr2,
            "GET",
            &format!("/api/v1/treasuries/{treasury_id}/ledger?limit=50"),
            &[("Cookie", &op2.cookie)],
            None,
        )
        .await,
        LedgerEntry
    );
    assert_eq!(ledger2[0].amount, "150000000");
    drop(pg);
    let admin_pg = crate::pg::PgStore::connect(&admin_url)
        .await
        .expect("reconnect maintenance db");
    let _ = sqlx::query("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = 'orbitra_live_e06_d' AND pid <> pg_backend_pid()")
        .execute(admin_pg.pool())
        .await;
    let _ = sqlx::query("DROP DATABASE IF EXISTS orbitra_live_e06_d")
        .execute(admin_pg.pool())
        .await;
    let _ = Delegation::clone;
    let _ = ErrorCode::StateConflict;
}
