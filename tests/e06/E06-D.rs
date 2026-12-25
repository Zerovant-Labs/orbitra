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
    // The auth limiter is process-global; without its own key every test shares one 60s budget.
    static LOGINS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let client = format!(
        "e06-d-{}",
        LOGINS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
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
            ("x-real-ip", &client),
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
            ("x-real-ip", &client),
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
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
        observed_at: crate::auth::format_utc_rfc3339(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        ),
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
                minimum: "900000".to_owned(),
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

    // AUD-32: an unreadable bound term refuses the intent instead of binding zero.
    let set_quote_hash = |hash: String| {
        let mut s = backend.store.write().unwrap();
        std::mem::replace(&mut s.quotes.get_mut(&q_out.id).unwrap().quote_hash, hash)
    };
    let good_hash = set_quote_hash("unreadable".to_owned());
    let bad_r = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/treasuries/{treasury_id}/intents"),
        "00000000-0000-4000-8000-400000000070",
        NewIntent {
            quote_id: q_out.id.clone(),
            policy_id: policy.id.clone(),
            nonce: NONCE_OUTBOUND.to_owned(),
        }
    );
    assert_eq!(bad_r.status, StatusCode::SERVICE_UNAVAILABLE);
    set_quote_hash(good_hash);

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
    // AUD-03: a refused ledger posting quarantines the preparation and reserves nothing.
    {
        let (ev_id, leg) = {
            let s = backend.store.read().unwrap();
            (
                s.preparations[&res_prep.id].tx_hash.clone().unwrap(),
                format!("reserve_hold:{}", intent.id),
            )
        };
        let mut other = backend.clone();
        other.store = std::sync::Arc::new(std::sync::RwLock::new(
            backend.store.read().unwrap().clone(),
        ));
        crate::treasury::post_ledger(
            &mut other.store.write().unwrap(),
            ORG_A,
            &treasury_id,
            STELLAR_USDC_ASSET_ID,
            orbitra_rail_common::Bucket::Held,
            orbitra_rail_common::Bucket::Free,
            1,
            &ev_id,
            &leg,
            "2026-01-01T00:00:00Z",
        )
        .unwrap();
        other
            .observe_preparation_finalized(&auth, &res_prep.id, auth.now_secs())
            .expect_err("conflicting posting must refuse the projection");
        let s = other.store.read().unwrap();
        assert_eq!(s.preparations[&res_prep.id].projection_state, "QUARANTINED");
        assert!(s.intents[&intent.id].reservation.is_none());
    }
    backend
        .observe_preparation_finalized(&auth, &res_prep.id, auth.now_secs())
        .expect("finalize reserve");

    // I01 supplier re-check: an allocation bound to this intent (leg id = digest) whose hold is gone
    // blocks dispatch with STATE_CONFLICT before any payload exists; no allocation = no check.
    {
        use crate::suppliers::{supplier_store, AllocRec, AllocState};
        let store = supplier_store(&backend);
        let mut st = store.lock().await;
        st.allocations.insert(
            "i01-released".to_owned(),
            AllocRec {
                id: "i01-released".to_owned(),
                org_id: ORG_A.to_owned(),
                treasury_id: treasury_id.clone(),
                invoice_id: "i01-invoice".to_owned(),
                payee_id: "i01-payee".to_owned(),
                fact_id: TX_D6.to_owned(),
                leg_id: intent.digest.clone(),
                amount: 1,
                accepted: None,
                state: AllocState::Released,
                created_by: USER_ADMIN_A.to_owned(),
            },
        );
    }
    let blocked = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", intent.id),
        "00000000-0000-4000-8000-400000000091",
        Prepare {
            phase: Phase::Dispatch,
            digest: intent.digest.clone(),
        }
    );
    assert_eq!(blocked.status, StatusCode::CONFLICT);
    assert!(backend.store.read().unwrap().intents[&intent.id]
        .attempts
        .iter()
        .all(|a| a.phase != Phase::Dispatch));
    crate::suppliers::supplier_store(&backend)
        .lock()
        .await
        .allocations
        .clear();

    // I01 burn-once: two concurrent dispatch prepares with distinct idempotency keys. Exactly one wins and
    // exactly one Dispatch attempt is persisted; the loser is a conflict, never a second burn payload.
    let dispatch_body = Prepare {
        phase: Phase::Dispatch,
        digest: intent.digest.clone(),
    };
    let dpath = format!("/api/v1/intents/{}/prepare", intent.id);
    let (r1, r2) = tokio::join!(
        async {
            authed_post_d!(
                addr,
                &op_a,
                &dpath,
                "00000000-0000-4000-8000-400000000012",
                dispatch_body.clone()
            )
        },
        async {
            authed_post_d!(
                addr,
                &op_a,
                &dpath,
                "00000000-0000-4000-8000-400000000092",
                dispatch_body.clone()
            )
        }
    );
    let mut results = vec![r1, r2];
    results.sort_by_key(|r| r.status.as_u16());
    assert_eq!(results[0].status, StatusCode::OK);
    assert_eq!(results[1].status, StatusCode::CONFLICT);
    assert_eq!(
        backend.store.read().unwrap().intents[&intent.id]
            .attempts
            .iter()
            .filter(|a| a.phase == Phase::Dispatch)
            .count(),
        1
    );
    let disp_r = results.remove(0);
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
    assert!(rec_view.may_reclaim);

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
                beneficiaries: vec![
                    "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_owned()
                ],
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
            beneficiary: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_owned(),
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
    // The wallet may have broadcast while `/submit` was lost: no second burn payload without a hash.
    let blind = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", in_intent.id),
        "00000000-0000-4000-8000-4000000000a0",
        Prepare {
            phase: Phase::Dispatch,
            digest: in_intent.digest.clone(),
        }
    );
    assert_eq!(blind.status, StatusCode::CONFLICT, "blind second burn");
    let blind = String::from_utf8_lossy(&blind.body).into_owned();
    assert!(blind.contains("SUBMISSION_UNKNOWN"), "{blind}");
    assert!(blind.contains("void this intent"), "{blind}");
    // T08/T10: once the inbound burn is submitted no second burn is offered, and a plain transfer
    // never gains a retry or reclaim.
    let sent = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/submit", in_intent.id),
        "00000000-0000-4000-8000-4000000000a1",
        Submit {
            preparation_id: in_disp.id.clone(),
            network: NetworkId::Eip15511155111,
            tx_hash: format!("0x{}", "ab".repeat(32)),
        }
    );
    assert_eq!(sent.status, StatusCode::ACCEPTED);
    let again = authed_post_d!(
        addr,
        &op_a,
        &format!("/api/v1/intents/{}/prepare", in_intent.id),
        "00000000-0000-4000-8000-4000000000a2",
        Prepare {
            phase: Phase::Dispatch,
            digest: in_intent.digest.clone(),
        }
    );
    assert_eq!(again.status, StatusCode::CONFLICT, "second inbound burn");

    // An intent left behind by a rejected wallet prompt is still voidable and frees its hold.
    let q_v = parse_json_d!(
        authed_post_d!(
            addr,
            &op_a,
            "/api/v1/quotes",
            "00000000-0000-4000-8000-4000000000b0",
            QuoteRequest {
                treasury_id: treasury_id.clone(),
                account_id: evm_account.id.clone(),
                route: RouteId::CctpSepoliaStellarUsdcV1,
                asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                gross: "1000000".to_owned(),
                beneficiary: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_owned(),
                action: Action::Transfer,
            }
        ),
        Quote
    );
    let v_intent = parse_json_d!(
        authed_post_d!(
            addr,
            &op_a,
            &format!("/api/v1/treasuries/{treasury_id}/intents"),
            "00000000-0000-4000-8000-4000000000b1",
            NewIntent {
                quote_id: q_v.id.clone(),
                policy_id: pol_in.id.clone(),
                nonce: format!("0x{}", "5e".repeat(32)),
            }
        ),
        Intent
    );
    let v_app = parse_json_d!(
        authed_post_d!(
            addr,
            &admin_a,
            &format!("/api/v1/intents/{}/approvals", v_intent.id),
            "00000000-0000-4000-8000-4000000000b2",
            ApprovalRequest {
                digest: v_intent.digest.clone(),
                approve: true,
            }
        ),
        Prepared
    );
    backend
        .observe_preparation_finalized(&auth, &v_app.id, auth.now_secs())
        .expect("approve second inbound");
    let v_path = format!("/api/v1/intents/{}/prepare", v_intent.id);
    let mut void_prep = None;
    for (phase, key, want) in [
        (Phase::Reserve, "00000000-0000-4000-8000-4000000000b3", 200),
        (Phase::Dispatch, "00000000-0000-4000-8000-4000000000b4", 200),
        (Phase::Dispatch, "00000000-0000-4000-8000-4000000000b5", 409),
        (Phase::Void, "00000000-0000-4000-8000-4000000000b6", 200),
    ] {
        let r = authed_post_d!(
            addr,
            &op_a,
            &v_path,
            key,
            Prepare {
                phase: phase.clone(),
                digest: v_intent.digest.clone(),
            }
        );
        assert_eq!(r.status.as_u16(), want, "{phase:?}");
        if phase == Phase::Reserve {
            let p = parse_json_d!(r, Prepared);
            backend
                .observe_preparation_finalized(&auth, &p.id, auth.now_secs())
                .expect("reserve second inbound");
        } else if phase == Phase::Void {
            void_prep = Some(parse_json_d!(r, Prepared));
        }
    }
    backend
        .observe_preparation_finalized(&auth, &void_prep.expect("void").id, auth.now_secs())
        .expect("finalize void");
    assert_eq!(
        backend.store.read().unwrap().intents[&v_intent.id]
            .reservation
            .as_ref()
            .map(|r| r.state.clone()),
        Some(orbitra_rail_common::ReservationState::Released)
    );
    let recovery = send_http_d(
        addr,
        "GET",
        &format!("/api/v1/intents/{}/recovery", in_intent.id),
        &[("Cookie", &op_a.cookie)],
        None,
    )
    .await;
    assert_eq!(recovery.status, StatusCode::OK);
    let recovery = String::from_utf8_lossy(&recovery.body).into_owned();
    assert!(
        recovery.contains("\"mayRetry\":false") && recovery.contains("\"mayReclaim\":false"),
        "{recovery}"
    );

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
    let confirm = |action: &str| format!("/api/v1/intents/{}/{action}", intent.id);
    for (n, action, body) in [
        (1, "evaluate", serde_json::json!({"digest": intent.digest})),
        (
            2,
            "approvals",
            serde_json::json!({"digest": intent.digest, "approve": true}),
        ),
        (
            3,
            "prepare",
            serde_json::json!({"phase": "DISPATCH", "digest": intent.digest}),
        ),
        (
            4,
            "submit",
            serde_json::json!({"preparationId": in_disp.id, "network": "eip155:11155111", "txHash": format!("0x{}", "cd".repeat(32))}),
        ),
        (5, "cancel", serde_json::json!({"reason": "not mine"})),
        (6, "retry", serde_json::json!({"digest": intent.digest})),
        (7, "reclaim", serde_json::json!({"digest": intent.digest})),
    ] {
        let r = authed_post_d!(
            addr,
            &admin_b,
            &confirm(action),
            &format!("00000000-0000-4000-8000-4000000000b{n}"),
            body.clone()
        );
        assert_eq!(
            r.status,
            StatusCode::NOT_FOUND,
            "cross-organization {action}"
        );
    }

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
                    minimum: "900000".to_owned(),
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

    // Another instance posted the same key under its own random id: a no-op, not a failed write.
    crate::treasury::post_ledger(
        &mut backend.store.write().expect("write"),
        ORG_A,
        &treasury_id,
        STELLAR_USDC_ASSET_ID,
        orbitra_rail_common::Bucket::Free,
        orbitra_rail_common::Bucket::Held,
        1,
        &crate::treasury::derive_scoped_hash(b"TEST", &["aud07"]),
        "aud07",
        "2026-12-18T12:00:00Z",
    )
    .expect("post");
    pg.sync_from_backend(&backend).await.expect("first writer");
    backend
        .store
        .write()
        .expect("write")
        .ledger
        .last_mut()
        .expect("row")
        .entry
        .id = "00000000-0000-4000-8000-a00000000007".to_owned();
    pg.sync_from_backend(&backend)
        .await
        .expect("second writer of one posting key");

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
    // T08: a submitted burn is never offered again, by a second live instance or after a restart.
    let instance = |db_url: String| async move {
        let (auth, mut b) = seed_auth_and_backend();
        b.connect_pg(&db_url).await.expect("instance");
        let addr = spawn_server_d(router_with_backend(auth.clone(), Some(b.clone()))).await;
        (auth, b, addr)
    };
    let (auth_a, a, addr_a) = instance(db_url.clone()).await;
    let (_, _b, addr_b) = instance(db_url.clone()).await;
    let admin = login_d(addr_a, ORG_A, WALLET_ADMIN_A, ProofKind::Sep10).await;
    let op = login_d(addr_a, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;
    let op_on_b = login_d(addr_b, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;
    let step = |path: &str| format!("/api/v1/intents/{}/{path}", intent.id);
    let approve = parse_json_d!(
        authed_post_d!(
            addr_a,
            &admin,
            &step("approvals"),
            "00000000-0000-4000-8000-500000000101",
            ApprovalRequest {
                digest: intent.digest.clone(),
                approve: true,
            }
        ),
        Prepared
    );
    a.observe_preparation_finalized(&auth_a, &approve.id, auth_a.now_secs())
        .expect("approve");
    let prepare = |phase| Prepare {
        phase,
        digest: intent.digest.clone(),
    };
    let reserve = parse_json_d!(
        authed_post_d!(
            addr_a,
            &op,
            &step("prepare"),
            "00000000-0000-4000-8000-500000000102",
            prepare(Phase::Reserve)
        ),
        Prepared
    );
    a.observe_preparation_finalized(&auth_a, &reserve.id, auth_a.now_secs())
        .expect("reserve");
    let dispatch = parse_json_d!(
        authed_post_d!(
            addr_a,
            &op,
            &step("prepare"),
            "00000000-0000-4000-8000-500000000103",
            prepare(Phase::Dispatch)
        ),
        Prepared
    );
    let burn = Submit {
        preparation_id: dispatch.id.clone(),
        network: NetworkId::StellarTestnet,
        tx_hash: TX_D6.to_owned(),
    };
    let sent = authed_post_d!(
        addr_a,
        &op,
        &step("submit"),
        "00000000-0000-4000-8000-500000000104",
        burn.clone()
    );
    assert_eq!(sent.status, StatusCode::ACCEPTED);
    // Instances re-read an organization at most every 2 s.
    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
    let other = authed_post_d!(
        addr_b,
        &op_on_b,
        &step("prepare"),
        "00000000-0000-4000-8000-500000000105",
        prepare(Phase::Dispatch)
    );
    assert_eq!(other.status, StatusCode::CONFLICT, "second instance burn");

    let (_, _c, addr_c) = instance(db_url.clone()).await;
    let op_c = login_d(addr_c, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;
    let again = authed_post_d!(
        addr_c,
        &op_c,
        &step("prepare"),
        "00000000-0000-4000-8000-500000000106",
        prepare(Phase::Dispatch)
    );
    assert_eq!(again.status, StatusCode::CONFLICT, "burn after restart");
    let replayed = authed_post_d!(
        addr_c,
        &op_c,
        &step("submit"),
        "00000000-0000-4000-8000-500000000104",
        burn
    );
    // The key is claimed in the database but its body is not stored: a restart refuses the replay.
    let replay_body = String::from_utf8_lossy(&replayed.body).into_owned();
    assert_eq!(replayed.status, StatusCode::CONFLICT, "{replay_body}");
    assert!(replay_body.contains("already applied"), "{replay_body}");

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

/// A66: balanced settlement journals, finance decisions, complete snapshot exports, isolated liabilities.
mod a66 {
    use crate::{
        auth::{handle_challenge, handle_verify, sign_local_challenge, AuthState, CSRF_HEADER},
        router_with_backend,
        suppliers::reserve_allocation,
        treasury::{
            derive_scoped_hash, post_ledger, settlement_fact_id, AccountRow, BackendState,
            IntentAggregate, QuoteRow, LEDGER_IDEMPOTENCY_CONFLICT,
        },
    };
    use axum::http::header;
    use ed25519_dalek::{Signer, SigningKey};
    use orbitra_rail_common::{
        AccountBinding, Action, BalanceObservation, BoundIntent, Bucket, ChainTransaction,
        ClaimState, Intent, NetworkId, Outcome, Quote, Reservation, ReservationState, Role,
        RouteId, Status, Treasury, User,
    };
    use serde_json::{json, Value};
    use std::collections::BTreeMap;

    const ORG: &str = "bbbbbbbb-bbbb-4bbb-8bbb-aaaaaaaaaaa1";
    const ORG_X: &str = "bbbbbbbb-bbbb-4bbb-8bbb-aaaaaaaaaaa2";
    const TRE: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbb1";
    const U_ADMIN: &str = "bbbbbbbb-bbbb-4bbb-8bbb-cccccccccc01";
    const U_OP: &str = "bbbbbbbb-bbbb-4bbb-8bbb-cccccccccc02";
    const U_AUD: &str = "bbbbbbbb-bbbb-4bbb-8bbb-cccccccccc03";
    const U_X: &str = "bbbbbbbb-bbbb-4bbb-8bbb-cccccccccc04";
    const ACCT: &str = "bbbbbbbb-bbbb-4bbb-8bbb-dddddddddd01";
    const ACCT2: &str = "bbbbbbbb-bbbb-4bbb-8bbb-dddddddddd02";
    const STELLAR: &str = crate::treasury::STELLAR_USDC_ASSET_ID;
    const SEPOLIA: &str = crate::treasury::SEPOLIA_USDC_ASSET_ID;
    const NOW: u64 = 1_797_595_200;
    const ORIGIN: &str = "http://localhost:3000";
    const DUE: &str = "2027-01-15T00:00:00Z";

    fn h(n: u8) -> String {
        format!("0x{}", format!("{n:02x}").repeat(32))
    }
    /// Destination the settled legs pay: the address `supplier_and_payee` verifies.
    fn benef() -> String {
        g_addr(31).1
    }
    /// Digest of the intent `put_intent(_, k, ..)` inserts, i.e. its leg id.
    fn leg_of(k: u8) -> String {
        h(0x60 + k)
    }
    fn iso(secs: u64) -> String {
        crate::auth::format_utc_rfc3339(secs)
    }
    fn g_addr(seed: u8) -> (SigningKey, String) {
        let sk = SigningKey::from_bytes(&[seed; 32]);
        let a = stellar_strkey::ed25519::PublicKey(sk.verifying_key().to_bytes()).to_string();
        (sk, a)
    }

    struct Sess {
        cookie: String,
        csrf: String,
    }

    async fn login(auth: &AuthState, org: &str, wallet: &str) -> Sess {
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
                    format!("77777777-7777-4777-8777-{k:012}"),
                )
                .header("Content-Type", "application/json")
                .body(body.to_string())
                .send()
                .await
                .unwrap();
            (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
        }
        async fn get(&self, s: &Sess, path: &str) -> (u16, Value) {
            let r = self
                .c
                .get(format!("{}{path}", self.base))
                .header("Cookie", &s.cookie)
                .send()
                .await
                .unwrap();
            (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
        }
        async fn upload(&self) -> Value {
            let k = self.n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            let r = self
                .c
                .post(format!("{}/api/v1/treasuries/{TRE}/attachments", self.base))
                .header("Origin", ORIGIN)
                .header("Cookie", &self.admin.cookie)
                .header(CSRF_HEADER, &self.admin.csrf)
                .header(
                    "idempotency-key",
                    format!("88888888-8888-4888-8888-{k:012}"),
                )
                .header("Content-Type", "application/pdf")
                .body(b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n".to_vec())
                .send()
                .await
                .unwrap();
            assert!(r.status().is_success());
            r.json().await.unwrap()
        }
    }

    async fn env() -> Env {
        env_on(None).await
    }

    async fn env_on(pg: Option<crate::pg::PgStore>) -> Env {
        let (_, w_admin) = g_addr(21);
        let (_, w_op) = g_addr(22);
        let (_, w_aud) = g_addr(23);
        let (_, w_x) = g_addr(24);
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
        let mut backend = BackendState::empty();
        if let Some(pg) = &pg {
            for (id, name) in [(ORG, "Org A"), (ORG_X, "Org X")] {
                pg.bootstrap_org(&orbitra_rail_common::Organization {
                    id: id.into(),
                    name: name.into(),
                    created_at: "2026-12-18T12:00:00Z".into(),
                })
                .await
                .expect("org");
            }
            // As in production, a user with a session already has a row.
            for user in [ORG, ORG_X].iter().flat_map(|o| auth.list_org_users(o)) {
                pg.bootstrap_user(&user).await.expect("user");
            }
        }
        backend.pg = pg;
        backend.seed_org(ORG, "Org A", "2026-12-18T12:00:00Z");
        backend.seed_org(ORG_X, "Org X", "2026-12-18T12:00:00Z");
        backend.seed_treasury(
            Treasury {
                id: TRE.into(),
                org_id: ORG.into(),
                name: "T".into(),
                contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".into(),
                epoch: h(0x11),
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

    fn quote(id: &str, account: &str) -> Quote {
        Quote {
            capacity: None,
            id: id.to_owned(),
            org_id: ORG.to_owned(),
            treasury_id: TRE.to_owned(),
            account_id: account.to_owned(),
            route: RouteId::CctpSepoliaStellarUsdcV1,
            asset: SEPOLIA.to_owned(),
            gross: "1000000".to_owned(),
            beneficiary: benef(),
            action: Action::Transfer,
            destination_asset: STELLAR.to_owned(),
            fee: "10000".to_owned(),
            fee_cap: "10000".to_owned(),
            native_asset: "eip155:11155111/native/ETH".to_owned(),
            native_cap: "100000".to_owned(),
            minimum: "990000".to_owned(),
            expires_at: iso(NOW + 60),
            snapshot: "0xaa".to_owned(),
        }
    }

    /// Insert one intent for the account and, when `obs` is set, observe its destination receipt.
    fn put_intent(
        b: &BackendState,
        k: u8,
        account: &str,
        status: Status,
        gross: i128,
        hold: Option<u128>,
    ) -> String {
        let id = format!("bbbbbbbb-bbbb-4bbb-8bbb-eeeeeeeeee{k:02}");
        let qid = format!("bbbbbbbb-bbbb-4bbb-8bbb-ffffffffff{k:02}");
        let mut s = b.store.write().unwrap();
        let qrow = s.alloc_row_no();
        s.quotes.insert(
            qid.clone(),
            QuoteRow {
                row_no: qrow,
                quote: quote(&qid, account),
                quote_hash: h(0x77),
                account_network: NetworkId::Eip15511155111,
            },
        );
        let bound = BoundIntent {
            epoch: [0x11; 32],
            org: [0x22; 16],
            treasury: stellar_strkey::Contract([9u8; 32]).to_string(),
            network_hash: [0x33; 32],
            version: 1,
            policy_hash: [0x44; 32],
            proposer: g_addr(1).1,
            grant_id: [0x55; 32],
            route: 2,
            chain_id: 11_155_111,
            source_asset: SEPOLIA.to_owned(),
            destination_asset: STELLAR.to_owned(),
            gross,
            beneficiary: crate::intents::bound_beneficiary(&benef()),
            action: 0,
            handler: [0; 20],
            minimum: 990_000,
            fee_cap: 10_000,
            native_cap: 100_000,
            quote_hash: [0x77; 32],
            nonce: [0x88; 32],
            deadline: NOW + 3600,
        };
        let row_no = s.alloc_row_no();
        s.intents.insert(
            id.clone(),
            IntentAggregate {
                row_no,
                intent: Intent {
                    id: id.clone(),
                    org_id: ORG.to_owned(),
                    treasury_id: TRE.to_owned(),
                    quote_id: qid,
                    policy_id: h(0x01),
                    proposer_id: U_ADMIN.to_owned(),
                    nonce: h(0x88),
                    digest: leg_of(k),
                    deadline: iso(NOW + 3600),
                    status,
                    revision: 1,
                },
                bound,
                assisted_funding: false,
                transitions: Vec::new(),
                approvals: BTreeMap::new(),
                reservation: hold.map(|g| Reservation {
                    id: format!("bbbbbbbb-bbbb-4bbb-8bbb-9999999999{k:02}"),
                    org_id: ORG.to_owned(),
                    intent_id: id.clone(),
                    gross: g.to_string(),
                    asset: SEPOLIA.to_owned(),
                    expires_at: iso(NOW + 600),
                    state: ReservationState::Held,
                }),
                attempts: Vec::new(),
                chain_txs: vec![ChainTransaction {
                    id: format!("bbbbbbbb-bbbb-4bbb-8bbb-8888888888{k:02}"),
                    org_id: ORG.to_owned(),
                    network: NetworkId::Eip15511155111,
                    tx_hash: h(0xa0 + k),
                    height: "1".to_owned(),
                    block_hash: h(0xa0 + k),
                    result: Outcome::Confirmed,
                    fee_asset: SEPOLIA.to_owned(),
                    fee: "0".to_owned(),
                    observed_at: iso(NOW),
                }],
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

    /// One settled leg: gross 1_000_000 (6 dp), source fee 10_000, 9_900_000 received (7 dp).
    fn settled_leg(b: &BackendState, k: u8, ok: bool) -> (String, String, String, String) {
        let id = put_intent(b, k, ACCT, Status::Pending, 1_000_000, None);
        let (dst, msg) = (h(0xc0 + k), h(0xd0 + k));
        b.observe_destination_outcome(ORG, &id, &dst, &msg, 9_900_000, 10_000, ok, NOW)
            .unwrap();
        (
            id.clone(),
            settlement_fact_id(ORG, &id, &msg),
            h(0xa0 + k),
            dst,
        )
    }

    async fn supplier_and_payee(e: &Env) -> (String, String) {
        let (st, v) = e
            .post(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/suppliers"),
                json!({"name": "Acme Ltd", "ownerId": U_ADMIN}),
            )
            .await;
        assert_eq!(st, 201, "{v}");
        let sid = v["id"].as_str().unwrap().to_owned();
        let (sk, addr) = g_addr(31);
        let (st, p) = e
            .post(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/suppliers/{sid}/payees"),
                json!({"revision": 1, "network": "stellar:testnet", "asset": STELLAR, "address": addr}),
            )
            .await;
        assert_eq!(st, 201, "{p}");
        let pid = p["id"].as_str().unwrap().to_owned();
        let (st, c) = e
            .post(
                &e.op,
                &format!("/api/v1/treasuries/{TRE}/payees/{pid}/challenge"),
                json!({"revision": 2}),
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
                json!({"revision": 2, "nonce": nonce, "signature": sig}),
            )
            .await;
        assert_eq!(st, 200, "{v}");
        (sid, pid)
    }

    async fn invoice(e: &Env, sid: &str, number: &str, amount: &str) -> String {
        let att = e.upload().await;
        let (st, v) = e
            .post(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/invoices"),
                json!({"supplierId": sid, "invoiceNumber": number, "asset": STELLAR, "scale": 7,
                       "amount": amount, "dueAt": DUE, "attachmentId": att["id"], "attachmentDigest": att["digest"]}),
            )
            .await;
        assert_eq!(st, 201, "{v}");
        v["id"].as_str().unwrap().to_owned()
    }

    async fn revision(e: &Env, id: &str) -> u64 {
        let (_, l) = e
            .get(&e.admin, &format!("/api/v1/treasuries/{TRE}/invoices"))
            .await;
        l["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()["revision"]
            .as_u64()
            .unwrap()
    }

    async fn decide(
        e: &Env,
        s: &Sess,
        inv: &str,
        decision: &str,
        fact: &str,
        leg: &str,
        amount: &str,
    ) -> (u16, Value) {
        let rev = revision(e, inv).await;
        e.post(
            s,
            &format!("/api/v1/treasuries/{TRE}/invoices/{inv}/decisions"),
            json!({"revision": rev, "decision": decision, "factId": fact, "legId": leg,
                   "amount": amount, "reason": "per receipt"}),
        )
        .await
    }

    /// A new verified payee version for the supplier (revision = the supplier revision it supersedes).
    async fn verified_payee(e: &Env, sid: &str, seed: u8, revision: u32) -> String {
        let (sk, addr) = g_addr(seed);
        let (st, p) = e
            .post(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/suppliers/{sid}/payees"),
                json!({"revision": revision, "network": "stellar:testnet", "asset": STELLAR, "address": addr}),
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

    #[tokio::test]
    async fn i01_allocation_routes_hold_a_payment_and_recheck_payee_and_hold_at_dispatch() {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-1042", "100").await;
        let (leg, fact) = (h(1), h(2));
        let reserve = format!("/api/v1/treasuries/{TRE}/invoices/{inv}/allocations");
        let body = json!({"payeeId": pid, "legId": leg, "factId": fact, "amount": "60"});

        // raising a payment needs a maker; auditors and other tenants cannot
        assert_eq!(e.post(&e.aud, &reserve, body.clone()).await.0, 403);
        assert_ne!(e.post(&e.other, &reserve, body.clone()).await.0, 201);
        let over = json!({"payeeId": pid, "legId": leg, "factId": fact, "amount": "101"});
        assert_eq!(e.post(&e.admin, &reserve, over).await.0, 422);

        let (st, a) = e.post(&e.admin, &reserve, body.clone()).await;
        assert_eq!(
            (st, a["state"].as_str(), a["amount"].as_str()),
            (201, Some("HELD"), Some("60")),
            "{a}"
        );
        let (st, again) = e.post(&e.admin, &reserve, body).await;
        assert_eq!(
            (st, &again["id"]),
            (201, &a["id"]),
            "replay is the same hold"
        );
        let aid = a["id"].as_str().unwrap();

        // dispatch re-check over HTTP: dispatchable while the payee is the verified one
        let check = format!("/api/v1/treasuries/{TRE}/allocations/{aid}/dispatch-check");
        assert_eq!(e.post(&e.aud, &check, json!({})).await.0, 403);
        assert_eq!(e.post(&e.op, &check, json!({})).await.0, 200);
        let missing = format!(
            "/api/v1/treasuries/{TRE}/allocations/bbbbbbbb-bbbb-4bbb-8bbb-000000000000/dispatch-check"
        );
        assert_eq!(e.post(&e.op, &missing, json!({})).await.0, 404);
        crate::suppliers::check_dispatch_for_leg(&e.backend, ORG, &leg, "t")
            .await
            .expect("held and verified");
        crate::suppliers::check_dispatch_for_leg(&e.backend, ORG, &h(9), "t")
            .await
            .expect("an unbound leg is not a supplier payment");

        // destination changed after approval: PAYEE_STALE over HTTP and at intent dispatch
        verified_payee(&e, &sid, 32, 2).await;
        let (st, v) = e.post(&e.op, &check, json!({})).await;
        assert_eq!((st, v["code"].as_str()), (409, Some("PAYEE_STALE")), "{v}");
        let err = crate::suppliers::check_dispatch_for_leg(&e.backend, ORG, &leg, "t")
            .await
            .map(drop)
            .unwrap_err();
        assert_eq!(err.body.code, orbitra_rail_common::ErrorCode::PayeeStale);
    }

    #[tokio::test]
    async fn b2b_15_balanced_journals_export_all_pages_under_concurrent_writes() {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-1042", "40000000").await;
        let (i1, f1, s1, d1) = settled_leg(&e.backend, 1, true);
        let (_, f2, s2, d2) = settled_leg(&e.backend, 2, false);
        let (_, f3, s3, d3) = settled_leg(&e.backend, 3, true);
        let leg = |n: u8| h(0x60 + n);
        // leg 1 accepted in full; the reserving actor is the admin, the operator decides.
        reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv,
            &pid,
            &leg(1),
            &f1,
            9_900_000,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap();
        let (st, v) = decide(&e, &e.op, &inv, "ACCEPT", &f1, &leg(1), "9900000").await;
        assert_eq!((st, v["state"].as_str()), (200, Some("PARTIAL")), "{v}");
        // leg 2 failed at the destination: funds sit in the claim, finance disputes and later resolves
        reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv,
            &pid,
            &leg(2),
            &f2,
            9_900_000,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap();
        assert_eq!(
            decide(&e, &e.op, &inv, "DISPUTE", &f2, &leg(2), "0")
                .await
                .0,
            409,
            "the supplier can still reclaim the claim, so its hold stays"
        );
        // a hold released under the earlier rule must still export
        for a in held_legs(&e, &inv) {
            let st = crate::suppliers::supplier_store(&e.backend);
            st.lock().await.allocations.get_mut(&a.id).unwrap().state =
                crate::suppliers::AllocState::Released;
        }
        assert_eq!(
            decide(&e, &e.op, &inv, "DISPUTE", &f2, &leg(2), "0")
                .await
                .0,
            200
        );
        assert_eq!(
            decide(&e, &e.op, &inv, "RESOLVE", &f2, &leg(2), "0")
                .await
                .0,
            200
        );
        // leg 3 partial net: 6_000_000 of the 9_900_000 received, accepted once
        reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv,
            &pid,
            &leg(3),
            &f3,
            9_900_000,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap();
        let (st, v) = decide(&e, &e.op, &inv, "ACCEPT", &f3, &leg(3), "6000000").await;
        assert_eq!(
            (st, v["state"].as_str(), v["outstanding"].as_str()),
            (200, Some("PARTIAL"), Some("24100000")),
            "{v}"
        );
        assert_eq!(
            decide(&e, &e.op, &inv, "CLOSE", &f3, &leg(3), "0").await.0,
            200
        );

        // three pages of two, with writes landing between the pages
        let base =
            format!("/api/v1/treasuries/{TRE}/reports?format=journal&invoiceId={inv}&limit=2");
        let (st, p1) = e.get(&e.admin, &base).await;
        assert_eq!(st, 200, "{p1}");
        assert_eq!(p1["items"].as_array().unwrap().len(), 2);
        let (_, f4, _, _) = settled_leg(&e.backend, 4, true);
        let inv2 = invoice(&e, &sid, "INV-2000", "9900000").await;
        reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv2,
            &pid,
            &leg(4),
            &f4,
            9_900_000,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap();
        assert_eq!(
            decide(&e, &e.op, &inv2, "ACCEPT", &f4, &leg(4), "9900000")
                .await
                .0,
            200
        );
        let c1 = p1["next"].as_str().unwrap();
        let (_, p2) = e.get(&e.admin, &format!("{base}&cursor={c1}")).await;
        let c2 = p2["next"].as_str().unwrap();
        assert_ne!(c2, "END");
        let (_, p3) = e.get(&e.admin, &format!("{base}&cursor={c2}")).await;
        assert_eq!(p3["next"], "END");
        let all: Vec<&Value> = [&p1, &p2, &p3]
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap().iter())
            .collect();
        assert_eq!(
            all.len(),
            5,
            "exactly the five INV-1042 decisions, none duplicated or lost"
        );
        let ids: std::collections::BTreeSet<_> = all
            .iter()
            .map(|i| i["decisionId"].as_str().unwrap())
            .collect();
        assert_eq!(ids.len(), 5);
        assert!(all.iter().all(|i| i["invoiceNumber"] == "INV-1042"));
        let kinds: Vec<_> = all
            .iter()
            .map(|i| i["decision"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["ACCEPT", "DISPUTE", "RESOLVE", "ACCEPT", "CLOSE"]);

        // gross, fees, net, received, liability, disposition and both transaction references per leg
        let (a1, d, a3) = (all[0], all[1], all[3]);
        for (leg_item, src, dst, disp, liab) in [
            (a1, &s1, &d1, "COMPLETED", "0"),
            (d, &s2, &d2, "CLAIM_FUNDED", "9900000"),
            (a3, &s3, &d3, "COMPLETED", "0"),
        ] {
            assert_eq!(leg_item["settled"], true);
            assert_eq!(leg_item["balanced"], true, "{leg_item}");
            assert_eq!(
                [
                    &leg_item["gross"],
                    &leg_item["fee"],
                    &leg_item["net"],
                    &leg_item["received"],
                    &leg_item["liability"]
                ]
                .map(|v| v.as_str().unwrap()),
                ["1000000", "10000", "990000", "9900000", liab]
            );
            assert_eq!(leg_item["disposition"], disp);
            assert_eq!(leg_item["sourceTx"], src.as_str());
            assert_eq!(leg_item["destinationTx"], dst.as_str());
            // debits balance credits per asset for the leg
            for t in leg_item["totals"].as_array().unwrap() {
                assert_eq!(t["debit"], t["credit"]);
            }
            let by_asset = |asset: &str| -> u128 {
                leg_item["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|x| x["asset"] == asset)
                    .map(|x| x["amount"].as_str().unwrap().parse::<u128>().unwrap())
                    .sum()
            };
            assert_eq!(
                by_asset(SEPOLIA),
                1_000_000,
                "fee + settled = gross on the source asset"
            );
            assert_eq!(by_asset(STELLAR), 9_900_000);
        }
        assert_eq!(
            (a3["amount"].as_str(), a3["actorId"].as_str()),
            (Some("6000000"), Some(U_OP))
        );
        // a fresh export sees the later decision on the other obligation, the pinned one did not
        let (_, fresh) = e
            .get(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/reports?format=journal&limit=50"),
            )
            .await;
        assert_eq!(fresh["items"].as_array().unwrap().len(), 6);

        // cursor bound to actor and treasury filter; another tenant cannot load the export by id
        assert_eq!(e.get(&e.op, &format!("{base}&cursor={c1}")).await.0, 400);
        assert_eq!(e.get(&e.other, &base).await.0, 404);
        assert_eq!(e.get(&e.aud, &base).await.0, 200);
        assert_eq!(
            e.get(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/reports?invoiceId={inv}")
            )
            .await
            .0,
            400
        );

        // changed posting: same key, different body is a conflict and leaves the ledger and receipt alone
        let before = e.backend.store.read().unwrap().ledger.len();
        let err = e
            .backend
            .observe_destination_outcome(ORG, &i1, &d1, &h(0xd1), 9_900_001, 10_000, true, NOW)
            .unwrap_err();
        assert_eq!(err, LEDGER_IDEMPOTENCY_CONFLICT);
        assert_eq!(e.backend.store.read().unwrap().ledger.len(), before);
        let mut s = e.backend.store.write().unwrap();
        assert_eq!(
            post_ledger(
                &mut s,
                ORG,
                TRE,
                SEPOLIA,
                Bucket::Fees,
                Bucket::Transit,
                10_001,
                &d1,
                &format!("source_fee:{i1}"),
                &iso(NOW)
            )
            .unwrap_err(),
            LEDGER_IDEMPOTENCY_CONFLICT
        );
        assert!(post_ledger(
            &mut s,
            ORG,
            TRE,
            SEPOLIA,
            Bucket::Fees,
            Bucket::Transit,
            10_000,
            &d1,
            &format!("source_fee:{i1}"),
            &iso(NOW)
        )
        .is_ok());
        drop(s);
        // fee above gross cannot form a balanced journal
        let bad = put_intent(&e.backend, 9, ACCT, Status::Pending, 1_000, None);
        assert!(e
            .backend
            .observe_destination_outcome(ORG, &bad, &h(0xc9), &h(0xd9), 1, 2_000, true, NOW)
            .is_err());
        assert!(e.backend.store.read().unwrap().intents[&bad]
            .receipt
            .is_none());
        let _ = derive_scoped_hash(b"x", &[]);
    }

    #[tokio::test]
    async fn b2b_05_finance_decisions_reject_own_acceptance_over_receipt_and_double_use_of_a_fact()
    {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-1042", "100").await;
        let (_, f1, _, _) = settled_leg(&e.backend, 1, true);
        let leg = h(0x61);
        // own acceptance: the operator raised the payment, so the same operator cannot accept it
        reserve_allocation(
            &e.auth, &e.backend, ORG, &inv, &pid, &leg, &f1, 100, U_OP, None, "t",
        )
        .await
        .unwrap();
        let (st, v) = decide(&e, &e.op, &inv, "ACCEPT", &f1, &leg, "60").await;
        assert_eq!(
            (st, v["code"].as_str()),
            (403, Some("DUTY_CONFLICT")),
            "{v}"
        );
        assert_eq!(
            decide(&e, &e.admin, &inv, "ACCEPT", &f1, &leg, "60")
                .await
                .0,
            403
        );
        // a fact that names a receipt bounds the accepted amount to what arrived
        let inv_big = invoice(&e, &sid, "INV-77", "99999999999").await;
        let (_, f2, _, _) = settled_leg(&e.backend, 2, true);
        reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv_big,
            &pid,
            &h(0x62),
            &f2,
            99_999_999_999,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap();
        let (st, v) = decide(&e, &e.op, &inv_big, "ACCEPT", &f2, &h(0x62), "9900001").await;
        assert_eq!(
            (st, v["code"].as_str()),
            (422, Some("INVALID_AMOUNT")),
            "{v}"
        );
        assert_eq!(
            decide(&e, &e.op, &inv_big, "ACCEPT", &f2, &h(0x62), "9900000")
                .await
                .0,
            200
        );
        // T08: the same acceptance sent twice at once, then again, reduces the invoice once
        let inv_once = invoice(&e, &sid, "INV-1T", "5000000").await;
        let (_, f3, _, _) = settled_leg(&e.backend, 3, true);
        reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv_once,
            &pid,
            &leg_of(3),
            &f3,
            100,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap();
        let leg3 = leg_of(3);
        let (first, second) = tokio::join!(
            decide(&e, &e.op, &inv_once, "ACCEPT", &f3, &leg3, "60"),
            decide(&e, &e.op, &inv_once, "ACCEPT", &f3, &leg3, "60")
        );
        let mut codes = [first.0, second.0];
        codes.sort_unstable();
        assert_eq!(codes, [200, 409], "{} {}", first.1, second.1);
        let (st, v) = decide(&e, &e.op, &inv_once, "ACCEPT", &f3, &leg3, "60").await;
        assert_eq!(
            (st, v["code"].as_str()),
            (409, Some("STATE_CONFLICT")),
            "{v}"
        );
        assert_eq!(
            crate::suppliers::lock_state(&e.backend, ORG, "t")
                .await
                .unwrap()
                .invoices[&inv_once]
                .invoice
                .outstanding,
            "4999940"
        );
        // the same receipt cannot fund a second obligation
        let inv_c = invoice(&e, &sid, "INV-78", "5000000").await;
        reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv_c,
            &pid,
            &leg_of(2),
            &f2,
            1,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap();
        let (st, v) = decide(&e, &e.op, &inv_c, "ACCEPT", &f2, &leg_of(2), "1").await;
        assert_eq!(
            (st, v["code"].as_str()),
            (422, Some("INVALID_AMOUNT")),
            "{v}"
        );
    }

    #[tokio::test]
    async fn review_dispute_and_close_never_release_a_dispatched_delivered_leg() {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-REL", "9900000").await;
        // delivered in full (action ok, no claim liability): releasing would allow a second payment
        let (_, f1, _, _) = settled_leg(&e.backend, 1, true);
        reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv,
            &pid,
            &leg_of(1),
            &f1,
            9_900_000,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap();
        for d in ["DISPUTE", "CLOSE"] {
            let (st, v) = decide(&e, &e.op, &inv, d, &f1, &leg_of(1), "0").await;
            assert_eq!(
                (st, v["code"].as_str()),
                (409, Some("STATE_CONFLICT")),
                "{d} {v}"
            );
        }
        let held = |e: &Env| {
            let st = crate::suppliers::supplier_store(&e.backend);
            let st = st.try_lock().unwrap();
            st.allocations
                .values()
                .filter(|a| a.invoice_id == inv && a.state == crate::suppliers::AllocState::Held)
                .count()
        };
        assert_eq!(held(&e), 1, "hold survives the refused release");
        // accept settles it instead
        assert_eq!(
            decide(&e, &e.op, &inv, "ACCEPT", &f1, &leg_of(1), "9900000")
                .await
                .0,
            200
        );
    }

    #[tokio::test]
    async fn review_accept_without_a_resolvable_receipt_conflicts_instead_of_trusting_the_allocation(
    ) {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-NOFACT", "100").await;
        reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv,
            &pid,
            &h(0x72),
            &h(0x73),
            100,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap();
        let (st, v) = decide(&e, &e.op, &inv, "ACCEPT", &h(0x73), &h(0x72), "100").await;
        assert_eq!(
            (st, v["code"].as_str()),
            (409, Some("STATE_CONFLICT")),
            "{v}"
        );
    }

    #[tokio::test]
    async fn review_reserve_requires_payee_asset_to_match_the_invoice() {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-ASSET", "100").await;
        {
            let st = crate::suppliers::supplier_store(&e.backend);
            let mut st = st.lock().await;
            st.payees.get_mut(&pid).unwrap().payee.asset = SEPOLIA.to_owned();
        }
        let err = reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv,
            &pid,
            &h(0x74),
            &h(0x75),
            10,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap_err();
        assert_eq!(err.status.as_u16(), 409);
    }

    /// GOV-10: narrowing follows the object's treasury, not the URL shape (APIfix2 finding 1).
    #[tokio::test]
    async fn gov_10_narrowed_member_cannot_change_treasury_objects_by_object_id() {
        use crate::treasury::{GovernanceAction, PreparationRecord};
        use orbitra_rail_common::Phase;
        // own treasury id: the grant cache is process-global and other tests share TRE
        const T2: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbb2";
        const PREP: &str = "bbbbbbbb-bbbb-4bbb-8bbb-777777777701";
        let e = env().await;
        e.auth.seed_treasury(ORG, T2);
        e.backend.seed_treasury(
            Treasury {
                id: T2.into(),
                org_id: ORG.into(),
                name: "T2".into(),
                contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".into(),
                epoch: h(0x11),
                paused: false,
                created_at: "2026-12-18T12:00:00Z".into(),
            },
            vec![],
            vec![],
        );
        let id = put_intent(&e.backend, 1, ACCT, Status::Authorized, 1_000_000, None);
        {
            let mut s = e.backend.store.write().unwrap();
            let agg = s.intents.get_mut(&id).unwrap();
            agg.intent.treasury_id = T2.to_owned();
            agg.chain_txs.clear();
            let digest = agg.intent.digest.clone();
            s.preparations.insert(
                PREP.into(),
                PreparationRecord {
                    id: PREP.into(),
                    org_id: ORG.into(),
                    subject_id: id.clone(),
                    treasury_id: T2.into(),
                    phase: Phase::Dispatch,
                    signer: g_addr(22).1,
                    network: NetworkId::StellarTestnet,
                    nonce: h(1),
                    digest: digest.clone(),
                    unsigned_b64: "x".into(),
                    expires_at: iso(NOW + 60),
                    expires_at_secs: NOW + 60,
                    tx_hash: None,
                    closed: false,
                    projection_state: "UNAPPLIED".into(),
                    verified_observation_id: None,
                    quarantine_reason: None,
                    reserved_subject_id: None,
                    action: GovernanceAction::IntentPhase {
                        intent_id: id.clone(),
                        phase: Phase::Dispatch,
                        digest,
                    },
                },
            );
        }
        let d = leg_of(1);
        let i = |p: &str| format!("/api/v1/intents/{id}/{p}");
        let encoded = format!("/api/v1/treasuries/%62{}/pause", &T2[1..]);
        // cancel last: it is the one call that succeeds without the grant
        let calls: Vec<(&Sess, String, Value)> = vec![
            (&e.admin, encoded, json!({"digest": d})),
            (
                &e.admin,
                i("approvals"),
                json!({"digest": d, "approve": true}),
            ),
            (&e.op, i("evaluate"), json!({"digest": d})),
            (
                &e.op,
                i("prepare"),
                json!({"phase": "RESERVE", "digest": d}),
            ),
            (
                &e.op,
                i("submit"),
                json!({"preparationId": id, "network": "stellar:testnet", "txHash": d}),
            ),
            (
                &e.op,
                "/api/v1/quotes".into(),
                json!({"treasuryId": T2, "accountId": ACCT, "route": "cctp-sepolia-stellar-usdc-v1",
                       "asset": SEPOLIA, "gross": "1000000", "beneficiary": benef(), "action": "TRANSFER"}),
            ),
            (
                &e.op,
                format!("/api/v1/preparations/{PREP}/broadcast"),
                json!({"signedTxXdr": "x", "network": "stellar:testnet"}),
            ),
            (
                &e.op,
                format!("/api/v1/preparations/{PREP}/transactions"),
                json!({"preparationId": PREP, "network": "eip155:11155111", "txHash": d}),
            ),
            (&e.op, i("retry"), json!({"digest": d})),
            (&e.op, i("reclaim"), json!({"digest": d})),
            (&e.op, i("cancel"), json!({"reason": "narrowed"})),
        ];
        let narrow = |on| {
            crate::b02::set_grant(ORG, T2, U_OP, on);
            crate::b02::set_grant(ORG, T2, U_ADMIN, on);
        };
        narrow(true);
        let mut allowed = Vec::new();
        for (s, path, body) in &calls {
            let (st, v) = e.post(s, path, body.clone()).await;
            if (st, v["code"].as_str()) != (403, Some("FORBIDDEN")) {
                allowed.push(format!("{path} {st} {}", v["code"]));
            }
        }
        assert!(allowed.is_empty(), "narrowed member got past: {allowed:#?}");
        for s in [&e.op, &e.admin] {
            assert_eq!(
                e.get(s, &format!("/api/v1/intents/{id}")).await.0,
                200,
                "a narrowed member keeps reads"
            );
        }
        assert_eq!(
            e.backend.store.read().unwrap().intents[&id].intent.status,
            Status::Authorized
        );
        // control: the same calls without the grant are never refused by role
        narrow(false);
        for (s, path, body) in &calls {
            let (st, v) = e.post(s, path, body.clone()).await;
            assert_ne!(st, 403, "{path} {v}");
        }
        // The seeded dispatch preparation blocks cancel for everyone; without it cancel succeeds.
        e.backend.store.write().unwrap().preparations.clear();
        let (st, v) = e
            .post(&e.op, &i("cancel"), json!({"reason": "narrowed"}))
            .await;
        assert_eq!(st, 202, "{v}");
        assert_eq!(
            e.backend.store.read().unwrap().intents[&id].intent.status,
            Status::Cancelled
        );
    }

    /// Funds parked in a destination claim are owed to the supplier, not paid (APIfix2 finding 2).
    #[tokio::test]
    async fn b2b_05_accept_refuses_an_outstanding_claim_until_it_is_paid_out() {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-CLAIM", "9900000").await;
        let (iid, fact, _, _) = settled_leg(&e.backend, 1, false);
        let leg = h(0x61);
        reserve_allocation(
            &e.auth, &e.backend, ORG, &inv, &pid, &leg, &fact, 9_900_000, U_ADMIN, None, "t",
        )
        .await
        .unwrap();
        let (st, v) = decide(&e, &e.op, &inv, "ACCEPT", &fact, &leg, "9900000").await;
        assert_eq!(
            (st, v["code"].as_str()),
            (409, Some("STATE_CONFLICT")),
            "{v}"
        );
        // the beneficiary reclaims: the claim is paid out, nothing is outstanding, finance may accept
        let reclaim = |amount: u128, ev: String| {
            let mut s = e.backend.store.write().unwrap();
            post_ledger(
                &mut s,
                ORG,
                TRE,
                STELLAR,
                Bucket::Beneficiary,
                Bucket::Claim,
                amount,
                &ev,
                &format!("claim_reclaim:{iid}"),
                &iso(NOW),
            )
            .unwrap();
        };
        reclaim(9_899_999, h(0xe1));
        assert_eq!(
            decide(&e, &e.op, &inv, "ACCEPT", &fact, &leg, "9900000")
                .await
                .0,
            409,
            "a partly paid claim is still outstanding"
        );
        reclaim(1, h(0xe2));
        let (st, v) = decide(&e, &e.op, &inv, "ACCEPT", &fact, &leg, "9900000").await;
        assert_eq!((st, v["state"].as_str()), (200, Some("PAID")), "{v}");
        let f =
            crate::treasury::settlement_facts(&e.backend.store.read().unwrap(), ORG, TRE, &fact)
                .unwrap();
        assert_eq!((f.disposition, f.liability), ("RECLAIMED", 0));
    }

    /// The indexer opens a claim with no action row: the leg is not COMPLETED until the claim is spent.
    #[tokio::test]
    async fn claim_funded_leg_without_an_action_row_is_not_completed() {
        let e = env().await;
        let (iid, fact, _, _) = settled_leg(&e.backend, 1, false);
        let store = &e.backend.store;
        store
            .write()
            .unwrap()
            .intents
            .get_mut(&iid)
            .unwrap()
            .dest_actions
            .clear();
        let facts = || {
            let s = store.read().unwrap();
            let f = crate::treasury::settlement_facts(&s, ORG, TRE, &fact).unwrap();
            (f.disposition, f.liability)
        };
        assert_eq!(facts(), ("CLAIM_FUNDED", 9_900_000));
        post_ledger(
            &mut store.write().unwrap(),
            ORG,
            TRE,
            STELLAR,
            Bucket::Beneficiary,
            Bucket::Claim,
            9_900_000,
            &h(0xe3),
            &format!("claim_applied:{iid}"),
            &iso(NOW),
        )
        .unwrap();
        assert_eq!(facts(), ("COMPLETED", 0));
    }

    /// ACCEPT binds the receipt to the obligation: leg, payee, asset and exact units (APIfix2 finding 3).
    #[tokio::test]
    async fn b2b_05_accept_requires_the_receipt_to_match_leg_payee_asset_and_units() {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let hold = async |number: &str, payee: &str, leg: &str, fact: &str| {
            let inv = invoice(&e, &sid, number, "9900000").await;
            reserve_allocation(
                &e.auth, &e.backend, ORG, &inv, payee, leg, fact, 9_900_000, U_ADMIN, None, "t",
            )
            .await
            .unwrap();
            inv
        };
        let conflict = (409, Some("STATE_CONFLICT".to_owned()));
        let accept = async |inv: &str, leg: &str, fact: &str, amount: &str| {
            let (st, v) = decide(&e, &e.op, inv, "ACCEPT", fact, leg, amount).await;
            (st, v["code"].as_str().map(str::to_owned))
        };

        // the client names a leg that is not the intent the receipt belongs to
        let (_, f1, _, _) = settled_leg(&e.backend, 1, true);
        let inv = hold("INV-LEG", &pid, &h(0x99), &f1).await;
        assert_eq!(accept(&inv, &h(0x99), &f1, "1").await, conflict, "leg");

        // the leg delivered another asset than the invoice is owed in
        let i2 = put_intent(&e.backend, 2, ACCT, Status::Pending, 1_000_000, None);
        e.backend
            .store
            .write()
            .unwrap()
            .intents
            .get_mut(&i2)
            .unwrap()
            .bound
            .destination_asset = SEPOLIA.to_owned();
        e.backend
            .observe_destination_outcome(ORG, &i2, &h(0xc2), &h(0xd2), 9_900_000, 10_000, true, NOW)
            .unwrap();
        let f2 = settlement_fact_id(ORG, &i2, &h(0xd2));
        let inv = hold("INV-ASSET2", &pid, &h(0x62), &f2).await;
        assert_eq!(accept(&inv, &h(0x62), &f2, "1").await, conflict, "asset");

        // units: a 7-decimal receipt against a 6-decimal obligation is converted exactly
        let rescale = |inv: &str| {
            let st = crate::suppliers::supplier_store(&e.backend);
            let mut st = st.try_lock().unwrap();
            st.invoices.get_mut(inv).unwrap().invoice.scale = 6;
        };
        let invalid = (422, Some("INVALID_AMOUNT".to_owned()));
        let (_, f3, _, _) = settled_leg(&e.backend, 3, true);
        let inv = hold("INV-UNITS", &pid, &h(0x63), &f3).await;
        rescale(&inv);
        assert_eq!(accept(&inv, &h(0x63), &f3, "990001").await, invalid);
        assert_eq!(accept(&inv, &h(0x63), &f3, "990000").await, (200, None));
        // dust that the obligation's unit cannot express is refused, never rounded
        let i4 = put_intent(&e.backend, 4, ACCT, Status::Pending, 1_000_000, None);
        e.backend
            .observe_destination_outcome(ORG, &i4, &h(0xc4), &h(0xd4), 9_900_005, 10_000, true, NOW)
            .unwrap();
        let f4 = settlement_fact_id(ORG, &i4, &h(0xd4));
        let inv = hold("INV-DUST", &pid, &h(0x64), &f4).await;
        rescale(&inv);
        assert_eq!(accept(&inv, &h(0x64), &f4, "990000").await, invalid, "dust");

        // the receipt paid the old address; the obligation names the new verified payee version
        let pid2 = verified_payee(&e, &sid, 32, 2).await;
        let (_, f5, _, _) = settled_leg(&e.backend, 5, true);
        let inv = hold("INV-PAYEE", &pid2, &h(0x65), &f5).await;
        assert_eq!(accept(&inv, &h(0x65), &f5, "1").await, conflict, "payee");
    }

    fn held_legs(e: &Env, inv: &str) -> Vec<crate::suppliers::AllocRec> {
        let st = crate::suppliers::supplier_store(&e.backend);
        let st = st.try_lock().unwrap();
        let mut held: Vec<_> = st
            .allocations
            .values()
            .filter(|a| a.invoice_id == inv && a.state == crate::suppliers::AllocState::Held)
            .cloned()
            .collect();
        held.sort_by_key(|a| std::cmp::Reverse(a.amount));
        held
    }

    async fn invoice_row(e: &Env, id: &str) -> Value {
        let (_, l) = e
            .get(&e.admin, &format!("/api/v1/treasuries/{TRE}/invoices"))
            .await;
        let items = l["items"].as_array().unwrap();
        items.iter().find(|i| i["id"] == id).unwrap().clone()
    }

    /// Bind a 60/40 plan. Runs unchanged on both stores (APIfix2 finding 4).
    async fn two_leg_plan(e: &Env, pid: &str, inv: &str) {
        let leg = |p: u32, bps: u32| {
            json!({"position": p, "beneficiary": benef(), "payeeVersionId": pid,
                   "minimum": "1", "bps": bps})
        };
        let rev = revision(e, inv).await;
        let (st, plan) = e
            .post(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/invoices/{inv}/plans"),
                json!({"revision": rev, "quoteId": ACCT, "policyId": ACCT2,
                       "legs": [leg(0, 6000), leg(1, 4000)], "deadline": "2099-01-01T00:00:00Z"}),
            )
            .await;
        assert_eq!(st, 201, "{plan}");
        let (st, v) = e
            .post(
                &e.admin,
                &format!(
                    "/api/v1/treasuries/{TRE}/plans/{}/intents",
                    plan["id"].as_str().unwrap()
                ),
                json!({"revision": rev, "digest": plan["digest"], "nonce": h(0x22)}),
            )
            .await;
        assert_eq!(st, 201, "both legs bind: {v}");
        assert_eq!(
            held_legs(e, inv)
                .iter()
                .map(|a| a.amount)
                .collect::<Vec<_>>(),
            [5_940_000, 3_960_000]
        );
        assert_eq!(invoice_row(e, inv).await["state"], "RESERVED");
        // no third payment while the plan holds the invoice
        let (st, v) = e
            .post(
                &e.admin,
                &format!("/api/v1/treasuries/{TRE}/invoices/{inv}/allocations"),
                json!({"payeeId": pid, "legId": h(0x31), "factId": h(0x32), "amount": "1"}),
            )
            .await;
        assert_eq!(
            (st, v["code"].as_str()),
            (409, Some("ACCEPTANCE_PENDING")),
            "{v}"
        );
    }

    async fn plan_binds_and_releases_every_leg(e: Env) {
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-LEGS", "9900000").await;
        two_leg_plan(&e, &pid, &inv).await;
        let (st, v) = decide(&e, &e.op, &inv, "DISPUTE", &h(0), &h(0), "0").await;
        assert_eq!((st, v["state"].as_str()), (200, Some("DISPUTED")), "{v}");
        assert!(held_legs(&e, &inv).is_empty());
    }

    #[tokio::test]
    async fn b2b_05_plan_binds_and_releases_every_leg() {
        plan_binds_and_releases_every_leg(env().await).await;
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_b2b_05_plan_binds_and_releases_every_leg() {
        let url = std::env::var("ORBITRA_TEST_DATABASE_URL").expect("url");
        let pg = crate::pg::PgStore::connect(&url).await.expect("connect");
        pg.ensure_schema().await.expect("schema");
        plan_binds_and_releases_every_leg(env_on(Some(pg)).await).await;
    }

    /// Accepting one leg leaves the invoice reserved for the others, so nothing can be paid twice.
    #[tokio::test]
    async fn b2b_05_accepting_one_leg_keeps_the_invoice_reserved_while_another_is_held() {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-LEGS", "9900000").await;
        two_leg_plan(&e, &pid, &inv).await;
        // stand in for the per-leg intents, which no route creates yet: point each hold at a settled intent
        let (_, f1, _, _) = settled_leg(&e.backend, 1, true);
        let (_, f2, _, _) = settled_leg(&e.backend, 2, true);
        let ids: Vec<_> = held_legs(&e, &inv).into_iter().map(|a| a.id).collect();
        {
            let st = crate::suppliers::supplier_store(&e.backend);
            let mut st = st.lock().await;
            for (id, k, fact) in [(&ids[0], 1, &f1), (&ids[1], 2, &f2)] {
                let a = st.allocations.get_mut(id).unwrap();
                a.leg_id = leg_of(k);
                a.fact_id = fact.clone();
            }
        }
        let (st, v) = decide(&e, &e.op, &inv, "ACCEPT", &f1, &leg_of(1), "5940000").await;
        assert_eq!(
            (st, v["state"].as_str(), v["outstanding"].as_str()),
            (200, Some("RESERVED"), Some("3960000")),
            "{v}"
        );
        let err = reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv,
            &pid,
            &h(0x31),
            &h(0x32),
            3_960_000,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap_err();
        assert_eq!(
            err.body.code,
            orbitra_rail_common::ErrorCode::AcceptancePending
        );
        let (st, v) = decide(&e, &e.op, &inv, "ACCEPT", &f2, &leg_of(2), "3960000").await;
        assert_eq!((st, v["state"].as_str()), (200, Some("PAID")), "{v}");
    }

    /// Whatever state an invoice row claims, held amounts are not available to a new payment.
    #[tokio::test]
    async fn b2b_05_a_new_allocation_never_reuses_a_held_amount() {
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let inv = invoice(&e, &sid, "INV-HELD", "100").await;
        let reserve = async |leg: u8, amount: u128| {
            reserve_allocation(
                &e.auth,
                &e.backend,
                ORG,
                &inv,
                &pid,
                &h(leg),
                &h(leg + 1),
                amount,
                U_ADMIN,
                None,
                "t",
            )
            .await
        };
        reserve(0x31, 60).await.unwrap();
        {
            // a row the earlier code left PARTIAL while a leg was still held
            let st = crate::suppliers::supplier_store(&e.backend);
            let mut st = st.lock().await;
            st.invoices.get_mut(&inv).unwrap().invoice.state =
                orbitra_rail_common::InvoiceState::Partial;
        }
        let err = reserve_allocation(
            &e.auth,
            &e.backend,
            ORG,
            &inv,
            &pid,
            &h(0x31),
            &h(0x33),
            1,
            U_ADMIN,
            None,
            "t",
        )
        .await
        .unwrap_err();
        assert_eq!(
            err.body.code,
            orbitra_rail_common::ErrorCode::StateConflict,
            "one hold per leg"
        );
        let err = reserve(0x41, 41).await.unwrap_err();
        assert_eq!(err.body.code, orbitra_rail_common::ErrorCode::InvalidAmount);
        reserve(0x51, 40).await.expect("the unheld remainder");
    }

    /// A hold stays while its leg may have been sent, before any provider message exists (APIfix2 finding 5).
    #[tokio::test]
    async fn b2b_05_a_hold_is_not_released_once_its_leg_may_have_been_sent() {
        use orbitra_rail_common::{AttemptState, ExecutionAttempt, Phase};
        let e = env().await;
        let (sid, pid) = supplier_and_payee(&e).await;
        let attempt = |state| ExecutionAttempt {
            id: ACCT.into(),
            org_id: ORG.into(),
            intent_id: ACCT.into(),
            phase: Phase::Dispatch,
            sequence: 1,
            signer: benef(),
            network: NetworkId::StellarTestnet,
            unsigned_hash: h(1),
            expires_at: iso(NOW + 60),
            state,
        };
        // (intent status, chain transaction, dispatch attempt, may the hold be released)
        let cases = [
            (Status::Pending, true, None, false),
            (Status::Reserved, false, Some(AttemptState::Prepared), false),
            (
                Status::Reserved,
                false,
                Some(AttemptState::SubmissionUnknown),
                false,
            ),
            (Status::SubmissionUnknown, false, None, false),
            (
                Status::FailedSource,
                false,
                Some(AttemptState::FailedSource),
                true,
            ),
            (Status::Authorized, false, None, true),
        ];
        for (n, (status, tx, att, releasable)) in cases.into_iter().enumerate() {
            let k = n as u8 + 1;
            let label = format!("{status:?} tx={tx} attempt={att:?}");
            let id = put_intent(&e.backend, k, ACCT, status, 1_000_000, None);
            {
                let mut s = e.backend.store.write().unwrap();
                let agg = s.intents.get_mut(&id).unwrap();
                if !tx {
                    agg.chain_txs.clear();
                }
                agg.attempts = att.into_iter().map(attempt).collect();
            }
            for d in ["DISPUTE", "CLOSE"] {
                let inv = invoice(&e, &sid, &format!("INV-{k}-{d}"), "100").await;
                reserve_allocation(
                    &e.auth,
                    &e.backend,
                    ORG,
                    &inv,
                    &pid,
                    &leg_of(k),
                    &h(0x90 + k),
                    100,
                    U_ADMIN,
                    None,
                    "t",
                )
                .await
                .unwrap();
                let (st, v) = decide(&e, &e.op, &inv, d, &h(0), &h(0), "0").await;
                assert_eq!(st == 200, releasable, "{d} {label}: {v}");
                assert_eq!(held_legs(&e, &inv).is_empty(), releasable, "{d} {label}");
            }
        }
    }

    #[test]
    fn review_local_proof_requires_local_mode_on_a_loopback_origin() {
        use crate::suppliers::local_proof_allowed;
        let mut a = AuthState::empty("http://localhost:3000");
        assert!(local_proof_allowed(&a));
        a.mode = orbitra_rail_common::Mode::Testnet;
        assert!(!local_proof_allowed(&a));
        let a = AuthState::empty("https://app.example.com");
        assert_eq!(a.mode, orbitra_rail_common::Mode::Local);
        assert!(!local_proof_allowed(&a), "public origin fails closed");
    }

    #[tokio::test]
    async fn risk_01_each_exposure_counts_once_per_account() {
        let e = env().await;
        for (acct, n) in [(ACCT, 1u8), (ACCT2, 2)] {
            e.backend.seed_account(AccountBinding {
                id: acct.to_owned(),
                org_id: ORG.to_owned(),
                treasury_id: TRE.to_owned(),
                network: NetworkId::Eip15511155111,
                address: format!("0x{}", format!("{n:02x}").repeat(20)),
                verified_at: iso(NOW),
                enabled: true,
            });
            e.backend.seed_balance_observation(BalanceObservation {
                id: format!("bbbbbbbb-bbbb-4bbb-8bbb-1111111111{n:02}"),
                org_id: ORG.to_owned(),
                treasury_id: TRE.to_owned(),
                account_id: acct.to_owned(),
                asset: SEPOLIA.to_owned(),
                height: "10".to_owned(),
                block_hash: h(0x20 + n),
                observed: "100".to_owned(),
                observed_at: iso(NOW),
            });
        }
        // 100 observed on account 1; 20 held; 10 already debited and in flight (observed already net of it)
        put_intent(&e.backend, 1, ACCT, Status::Reserved, 20, Some(20));
        put_intent(&e.backend, 2, ACCT, Status::Pending, 10, None);
        let (st, v) = e
            .get(&e.admin, &format!("/api/v1/treasuries/{TRE}/balances"))
            .await;
        assert_eq!(st, 200, "{v}");
        let row = |acct: &str| -> Value {
            v["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|b| b["observation"]["accountId"] == acct)
                .unwrap()
                .clone()
        };
        let a = row(ACCT);
        assert_eq!(
            [&a["available"], &a["held"], &a["inFlight"]].map(|x| x.as_str().unwrap()),
            ["80", "20", "10"]
        );
        // the second account is untouched: nothing is duplicated across accounts
        let b = row(ACCT2);
        assert_eq!(
            [&b["available"], &b["held"], &b["inFlight"], &b["received"]]
                .map(|x| x.as_str().unwrap()),
            ["100", "0", "0", "0"]
        );
    }

    #[tokio::test]
    async fn set_07_each_leg_claim_is_isolated_and_other_tenants_cannot_load_it() {
        use crate::treasury::{GovernanceAction, PreparationRecord};
        use orbitra_rail_common::Phase;
        let e = env().await;
        let (ia, _, _, da) = settled_leg(&e.backend, 1, false);
        let (_ib, _, _, _) = settled_leg(&e.backend, 2, false);
        {
            // another tenant's claim on the same asset does not fund this one
            let mut s = e.backend.store.write().unwrap();
            post_ledger(
                &mut s,
                ORG_X,
                TRE,
                STELLAR,
                Bucket::Claim,
                Bucket::Opening,
                50_000_000,
                &h(0xee),
                "dest_claim_funded:x",
                &iso(NOW),
            )
            .unwrap();
            // leg A claims more than leg A funded; leg B's funds would cover it in an aggregate bucket
            s.intents.get_mut(&ia).unwrap().recovery_claims[0].remaining = "19800000".to_owned();
            s.preparations.insert(
                "p1".to_owned(),
                PreparationRecord {
                    id: "p1".to_owned(),
                    org_id: ORG.to_owned(),
                    subject_id: ia.clone(),
                    treasury_id: TRE.to_owned(),
                    phase: Phase::Reclaim,
                    signer: benef(),
                    network: NetworkId::Eip15511155111,
                    nonce: "n".to_owned(),
                    digest: leg_of(1),
                    unsigned_b64: String::new(),
                    expires_at: iso(NOW + 60),
                    expires_at_secs: NOW + 60,
                    tx_hash: Some(h(0xf1)),
                    closed: false,
                    projection_state: "UNAPPLIED".to_owned(),
                    verified_observation_id: None,
                    quarantine_reason: None,
                    reserved_subject_id: None,
                    action: GovernanceAction::IntentReclaim {
                        intent_id: ia.clone(),
                        digest: leg_of(1),
                    },
                },
            );
        }
        let _ = (&da, ClaimState::Recoverable);
        assert!(e
            .backend
            .observe_preparation_finalized(&e.auth, "p1", NOW)
            .is_err());
        let s = e.backend.store.read().unwrap();
        assert_eq!(
            s.preparations["p1"].quarantine_reason.as_deref(),
            Some("RECLAIM_EXCEEDS_ISOLATED_CLAIM")
        );
        assert_eq!(
            s.intents[&ia].recovery_claims[0].state,
            ClaimState::Recoverable
        );
        assert_eq!(
            crate::treasury::intent_claim_funded(&s, ORG, TRE, &ia, STELLAR),
            9_900_000
        );
        assert_eq!(
            crate::treasury::intent_claim_funded(&s, ORG_X, TRE, &ia, STELLAR),
            0,
            "another org loads nothing"
        );
        let _ = AccountRow::clone;
    }
    // ---- A68 / EVD-13: recipient-scoped share tokens strip private evidence ----

    async fn share_req(
        e: &Env,
        method: reqwest::Method,
        s: Option<&Sess>,
        path: &str,
        idem: &str,
        body: Option<Value>,
    ) -> (u16, Vec<(String, String)>, String) {
        let mut r = e.c.request(method, format!("{}{path}", e.base));
        if let Some(s) = s {
            r = r
                .header("Origin", ORIGIN)
                .header("Cookie", &s.cookie)
                .header(CSRF_HEADER, &s.csrf)
                .header("idempotency-key", idem);
        }
        if let Some(b) = body {
            r = r
                .header("Content-Type", "application/json")
                .body(b.to_string());
        }
        let resp = r.send().await.unwrap();
        let st = resp.status().as_u16();
        let hs = resp
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_owned()))
            .collect();
        (st, hs, resp.text().await.unwrap())
    }

    fn receipt_digest_of(b: &BackendState, id: &str) -> String {
        let s = b.store.read().unwrap();
        crate::reports::receipt_digest(s.intents[id].receipt.as_ref().expect("receipt"))
    }

    #[tokio::test]
    async fn evd_13_share_strips_private_evidence_and_denies_expired_revoked_and_guessed() {
        let e = env().await;
        let (sid, _pid) = supplier_and_payee(&e).await;
        let inv_no = "INV-SECRET-9931";
        let inv = invoice(&e, &sid, inv_no, "9900000").await;
        let att = e.upload().await;
        let (id, _fact, src_tx, dst_tx) = settled_leg(&e.backend, 7, true);
        let digest = receipt_digest_of(&e.backend, &id);
        let create = format!("/api/v1/treasuries/{TRE}/intents/{id}/shares");
        let consent = "cccccccc-cccc-4ccc-8ccc-000000000001";
        let body = |digest: &str, exp: u64, amount: bool| json!({"digest": digest, "expiresAt": iso(exp), "showAmount": amount, "consentId": consent});
        let idem = "99999999-9999-4999-8999-000000000001";

        // The documented digest is sha256 of the exact GET receipt body.
        let (st, _, raw) = share_req(
            &e,
            reqwest::Method::GET,
            Some(&e.op),
            &format!("/api/v1/intents/{id}/receipt"),
            idem,
            None,
        )
        .await;
        assert_eq!(st, 200);
        assert_eq!(
            format!(
                "0x{}",
                crate::auth::hex_lower(&crate::auth::sha256(raw.as_bytes()))
            ),
            digest
        );

        // authority: anonymous 401, auditor and admin 403 (operator only), unknown intent 404
        let (st, _, _) = share_req(
            &e,
            reqwest::Method::POST,
            None,
            &create,
            idem,
            Some(body(&digest, NOW + 3600, true)),
        )
        .await;
        assert_eq!(st, 401);
        for s in [&e.aud, &e.admin] {
            let (st, _, _) = share_req(
                &e,
                reqwest::Method::POST,
                Some(s),
                &create,
                idem,
                Some(body(&digest, NOW + 3600, true)),
            )
            .await;
            assert_eq!(st, 403);
        }
        let ghost =
            format!("/api/v1/treasuries/{TRE}/intents/bbbbbbbb-bbbb-4bbb-8bbb-000000000000/shares");
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::POST,
                Some(&e.op),
                &ghost,
                idem,
                Some(body(&digest, NOW + 3600, true))
            )
            .await
            .0,
            404
        );
        // consent must bind the current receipt, and the lifetime must be future and bounded
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::POST,
                Some(&e.op),
                &create,
                idem,
                Some(body(&h(0x01), NOW + 3600, true))
            )
            .await
            .0,
            409
        );
        for bad in [NOW - 1, NOW + 31 * 86_400] {
            assert_eq!(
                share_req(
                    &e,
                    reqwest::Method::POST,
                    Some(&e.op),
                    &create,
                    idem,
                    Some(body(&digest, bad, true))
                )
                .await
                .0,
                400
            );
        }

        // create; replay with the same key returns the same token, a new key mints a different one
        let (st, _, text) = share_req(
            &e,
            reqwest::Method::POST,
            Some(&e.op),
            &create,
            idem,
            Some(body(&digest, NOW + 3600, true)),
        )
        .await;
        assert_eq!(st, 201, "{text}");
        let made: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(made.as_object().unwrap().len(), 3);
        let (rid, token) = (
            made["receiptId"].as_str().unwrap().to_owned(),
            made["token"].as_str().unwrap().to_owned(),
        );
        let (_, _, again) = share_req(
            &e,
            reqwest::Method::POST,
            Some(&e.op),
            &create,
            idem,
            Some(body(&digest, NOW + 3600, true)),
        )
        .await;
        assert_eq!(again, text);
        let (_, _, text_b) = share_req(
            &e,
            reqwest::Method::POST,
            Some(&e.op),
            &create,
            "99999999-9999-4999-8999-000000000002",
            Some(body(&digest, NOW + 3600, false)),
        )
        .await;
        let made_b: Value = serde_json::from_str(&text_b).unwrap();
        assert_ne!(made_b["token"], made["token"]);
        assert_ne!(made_b["receiptId"], made["receiptId"]);

        // public read: no cookie, no CSRF; only the approved projection, nothing from the payer's books
        let verify = format!("/api/v1/public/receipts/{rid}/verify");
        let (st, hs, shared) = share_req(
            &e,
            reqwest::Method::POST,
            None,
            &verify,
            idem,
            Some(json!({"token": token})),
        )
        .await;
        assert_eq!(st, 200, "{shared}");
        let p: Value = serde_json::from_str(&shared).unwrap();
        assert_eq!(p["scope"], "RECEIPT_STATUS_AMOUNT");
        assert_eq!(p["amount"], "9900000");
        assert_eq!(p["scale"], 7);
        assert!(hs
            .iter()
            .any(|(k, v)| k == "x-orbitra-disclosure" && v.contains("public chain")));
        let meta = hs
            .iter()
            .map(|(k, v)| format!("{k}:{v}"))
            .collect::<Vec<_>>()
            .join("\n");
        let forbidden = [
            inv_no,
            att["digest"].as_str().unwrap(),
            &inv,
            &sid,
            &id,
            TRE,
            ORG,
            &src_tx,
            &dst_tx,
            &h(0xd7),
            &benef(),
            "explorer",
            "etherscan",
            "stellar.expert",
            "https://",
            "http://",
            U_OP,
            U_ADMIN,
            consent,
        ];
        for f in forbidden {
            assert!(!shared.contains(f), "shared bytes leak {f}");
            assert!(!meta.contains(f), "shared metadata leaks {f}");
        }
        // the amount-free share omits asset, amount and scale
        let (st, _, hidden) = share_req(
            &e,
            reqwest::Method::POST,
            None,
            &format!(
                "/api/v1/public/receipts/{}/verify",
                made_b["receiptId"].as_str().unwrap()
            ),
            idem,
            Some(json!({"token": made_b["token"]})),
        )
        .await;
        assert_eq!(st, 200);
        let hv: Value = serde_json::from_str(&hidden).unwrap();
        assert!(
            hv.get("amount").is_none()
                && hv.get("asset").is_none()
                && hv["scope"] == "RECEIPT_STATUS"
        );

        // identifier guessing, wrong token, token of another share, malformed input: one indistinguishable 404
        let codes = |t: &str| serde_json::from_str::<Value>(t).unwrap()["code"].clone();
        let other_rid = made_b["receiptId"].as_str().unwrap();
        let mut seen = Vec::new();
        for (path, tok) in [
            (
                "/api/v1/public/receipts/bbbbbbbb-bbbb-4bbb-8bbb-123456789012/verify".to_owned(),
                token.clone(),
            ),
            (verify.clone(), "0".repeat(64)),
            (verify.clone(), made_b["token"].as_str().unwrap().to_owned()),
            (
                format!("/api/v1/public/receipts/{other_rid}/verify"),
                token.clone(),
            ),
            (verify.clone(), "short".to_owned()),
            (
                "/api/v1/public/receipts/not-a-uuid/verify".to_owned(),
                token.clone(),
            ),
        ] {
            let (st, _, t) = share_req(
                &e,
                reqwest::Method::POST,
                None,
                &path,
                idem,
                Some(json!({"token": tok})),
            )
            .await;
            assert_eq!(st, 404, "{path}");
            seen.push(codes(&t));
        }
        assert!(seen.windows(2).all(|w| w[0] == w[1]));
        // no body / extra field is rejected without leaking anything
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::POST,
                None,
                &verify,
                idem,
                Some(json!({"token": token, "x": 1}))
            )
            .await
            .0,
            400
        );

        // revocation: authority, then every later read fails; repeat is harmless; unknown receipt 404
        let del = format!("/api/v1/treasuries/{TRE}/shares/{rid}");
        assert_eq!(
            share_req(&e, reqwest::Method::DELETE, None, &del, idem, None)
                .await
                .0,
            401
        );
        assert_eq!(
            share_req(&e, reqwest::Method::DELETE, Some(&e.aud), &del, idem, None)
                .await
                .0,
            403
        );
        let unknown =
            format!("/api/v1/treasuries/{TRE}/shares/bbbbbbbb-bbbb-4bbb-8bbb-123456789012");
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::DELETE,
                Some(&e.op),
                &unknown,
                idem,
                None
            )
            .await
            .0,
            404
        );
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::DELETE,
                Some(&e.op),
                &del,
                "99999999-9999-4999-8999-000000000003",
                None
            )
            .await
            .0,
            200
        );
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::DELETE,
                Some(&e.op),
                &del,
                "99999999-9999-4999-8999-000000000004",
                None
            )
            .await
            .0,
            200
        );
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::POST,
                None,
                &verify,
                idem,
                Some(json!({"token": token}))
            )
            .await
            .0,
            404
        );
        // the other share is untouched
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::POST,
                None,
                &format!("/api/v1/public/receipts/{other_rid}/verify"),
                idem,
                Some(json!({"token": made_b["token"]}))
            )
            .await
            .0,
            200
        );

        // expiry: one second after expiresAt the read is denied
        let (_, _, text_c) = share_req(
            &e,
            reqwest::Method::POST,
            Some(&e.op),
            &create,
            "99999999-9999-4999-8999-000000000005",
            Some(body(&digest, NOW + 600, true)),
        )
        .await;
        let c: Value = serde_json::from_str(&text_c).unwrap();
        let cpath = format!(
            "/api/v1/public/receipts/{}/verify",
            c["receiptId"].as_str().unwrap()
        );
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::POST,
                None,
                &cpath,
                idem,
                Some(json!({"token": c["token"]}))
            )
            .await
            .0,
            200
        );
        e.auth.advance_time_secs(601);
        assert_eq!(
            share_req(
                &e,
                reqwest::Method::POST,
                None,
                &cpath,
                idem,
                Some(json!({"token": c["token"]}))
            )
            .await
            .0,
            404
        );
    }
}

#[cfg(test)]
mod a67_incident_tests {
    use crate::health::{
        route_health, should_escalate, ProbeObs, ProbeOutcome, ESCALATION_MIN_INTERVAL_SECS,
    };
    use orbitra_rail_common::Health;

    fn probe(at: u64, outcome: ProbeOutcome, lag: u64) -> ProbeObs {
        ProbeObs {
            route_id: "cctp-stellar-sepolia-usdc-v1".to_owned(),
            observed_at_secs: at,
            outcome,
            finality_lag_secs: lag,
        }
    }

    // RISK-14: stale means unknown; 90s is still fresh, 91s is unknown.
    #[test]
    fn risk_14_stale_probe_is_unknown_and_resume_shows_lag_and_overlay() {
        let p = probe(1_000, ProbeOutcome::Ok, 5);
        assert_eq!(route_health(Some(&p), 0, 1_090).status, Health::Ok);
        let stale = route_health(Some(&p), 0, 1_091);
        assert_eq!(stale.status, Health::Unknown);
        assert!(!stale.dispatch_open && stale.recovery_visible);
        assert_eq!(route_health(None, 0, 1_091).status, Health::Unknown);
        // resumed probe with lag and an open incident: degraded, both visible, dispatch closed
        let resumed = probe(1_200, ProbeOutcome::Ok, 300);
        let h = route_health(Some(&resumed), 1, 1_201);
        assert_eq!(h.status, Health::Degraded);
        assert_eq!(h.finality_lag_secs, Some(300));
        assert!(h.incident_overlay && !h.dispatch_open && h.recovery_visible);
        // incident alone degrades an otherwise healthy probe
        assert_eq!(
            route_health(Some(&probe(1_200, ProbeOutcome::Ok, 1)), 1, 1_201).status,
            Health::Degraded
        );
    }

    // REL-13: timeouts degrade, escalation is rate limited, healthy observation reopens dispatch.
    #[test]
    fn rel_13_timeout_degrades_escalation_rate_limited_then_healthy() {
        let t = probe(2_000, ProbeOutcome::Timeout, 0);
        assert_eq!(route_health(Some(&t), 0, 2_001).status, Health::Degraded);
        assert!(should_escalate(None, 2_001));
        assert!(!should_escalate(
            Some(2_001),
            2_001 + ESCALATION_MIN_INTERVAL_SECS - 1
        ));
        assert!(should_escalate(
            Some(2_001),
            2_001 + ESCALATION_MIN_INTERVAL_SECS
        ));
        let ok = route_health(Some(&probe(2_500, ProbeOutcome::Ok, 3)), 0, 2_501);
        assert!(ok.status == Health::Ok && ok.dispatch_open);
    }

    // RISK-16 / REL-13 against real PostgreSQL: one case per subject, repeats touch chronology only,
    // audited resolution of case and incident, probe upsert and stale -> unknown.
    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_a67_cases_probes_and_audited_resolution() {
        use sqlx::Row;
        let url = std::env::var("ORBITRA_TEST_DATABASE_URL").expect("ORBITRA_TEST_DATABASE_URL");
        let pg = crate::pg::PgStore::connect(&url).await.expect("connect");
        pg.ensure_schema().await.expect("schema");
        let org = "00000000-0000-4000-8000-0000000a6701";
        let tre = "00000000-0000-4000-8000-0000000a6702";
        let inc = "00000000-0000-4000-8000-0000000a6703";
        let ev = format!("0x{}", "67".repeat(32));
        let mut tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org)
            .execute(&mut *tx)
            .await
            .unwrap();
        // seed as the owner role: runtime has no INSERT on organizations
        sqlx::query("INSERT INTO orb_organization (id,name,created_at) VALUES ($1::uuid,'a67',now()) ON CONFLICT DO NOTHING")
            .bind(org).execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO orb_treasury (id,org_id,name,contract,epoch,paused,created_at) VALUES ($1::uuid,$2::uuid,'t',$3,$4,false,now()) ON CONFLICT DO NOTHING")
            .bind(tre).bind(org).bind(format!("0x{}", "a6".repeat(20))).bind(&ev).execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO orb_incident (id,org_id,treasury_id,code,evidence_id,opened_at,closed) VALUES ($1::uuid,$2::uuid,$3::uuid,'SUBMISSION_UNKNOWN',$4,now(),false) ON CONFLICT DO NOTHING")
            .bind(inc).bind(org).bind(tre).bind(&ev).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();

        let route = "cctp-stellar-sepolia-usdc-v1";
        let p = ProbeObs {
            route_id: route.to_owned(),
            observed_at_secs: 5_000,
            outcome: ProbeOutcome::Ok,
            finality_lag_secs: 4,
        };
        pg.record_route_probe(org, &p).await.unwrap();
        // incident is open: overlay degrades
        let h = pg.route_health(org, route, 5_010).await.unwrap();
        assert!(h.status == Health::Degraded && h.incident_overlay);
        assert_eq!(
            pg.route_health(org, route, 5_091).await.unwrap().status,
            Health::Unknown
        );

        // one case per subject; repeat notification only bumps chronology, escalates once per interval
        let n1 = pg
            .notify_operator_case(
                org,
                tre,
                "unknown-submission:abc",
                "unknown submission",
                "operator",
                6_000,
            )
            .await
            .unwrap();
        assert!(n1.created && n1.escalate && n1.notify_count == 1);
        let n2 = pg
            .notify_operator_case(
                org,
                tre,
                "unknown-submission:abc",
                "unknown submission",
                "operator",
                6_060,
            )
            .await
            .unwrap();
        assert!(!n2.created && !n2.escalate && n2.notify_count == 2 && n2.case_id == n1.case_id);
        let n3 = pg
            .notify_operator_case(
                org,
                tre,
                "unknown-submission:abc",
                "unknown submission",
                "operator",
                6_000 + ESCALATION_MIN_INTERVAL_SECS,
            )
            .await
            .unwrap();
        assert!(n3.escalate);
        let cnt: i64 = sqlx::query_scalar("SELECT count(*) FROM orb_operator_case WHERE subject_key='unknown-submission:abc' AND org_id=$1::uuid")
            .bind(org).fetch_one(pg.pool()).await.unwrap_or(1);
        assert_eq!(cnt, 1);

        // resolution is audited, requires actor+note, and happens once
        assert!(pg
            .resolve_operator_case(org, &n1.case_id, "", "x", 7_000)
            .await
            .is_err());
        assert!(pg
            .resolve_operator_case(org, &n1.case_id, "admin", "confirmed not submitted", 7_000)
            .await
            .unwrap());
        assert!(!pg
            .resolve_operator_case(org, &n1.case_id, "admin", "again", 7_001)
            .await
            .unwrap());
        assert!(pg
            .resolve_incident(org, inc, "admin", "provider recovered", 7_000)
            .await
            .unwrap());
        assert!(!pg
            .resolve_incident(org, inc, "admin", "again", 7_001)
            .await
            .unwrap());
        let mut tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx)
            .await
            .unwrap();
        let r = sqlx::query(
            "SELECT closed, resolved_by, resolution FROM orb_incident WHERE id=$1::uuid",
        )
        .bind(inc)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert!(r.get::<bool, _>("closed"));
        assert_eq!(r.get::<String, _>("resolved_by"), "admin");
        tx.commit().await.unwrap();
        // next healthy observation after resolution
        let p2 = ProbeObs {
            observed_at_secs: 7_100,
            ..p
        };
        pg.record_route_probe(org, &p2).await.unwrap();
        let h = pg.route_health(org, route, 7_101).await.unwrap();
        assert!(h.status == Health::Ok && h.dispatch_open);
    }
}

#[cfg(test)]
mod a68_share_pg_tests {
    use crate::reports::ShareRec;

    // EVD-13 against real PostgreSQL: the lookup matches the exact receipt id and token digest, hides
    // expired and revoked rows, and the runtime role cannot read shares without the lookup.
    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_a68_share_lookup_exact_digest_expiry_revoke() {
        let url = std::env::var("ORBITRA_TEST_DATABASE_URL").expect("ORBITRA_TEST_DATABASE_URL");
        let pg = crate::pg::PgStore::connect(&url).await.expect("connect");
        pg.ensure_schema().await.expect("schema");
        pg.ensure_schema().await.expect("0013 is idempotent");
        let org = "00000000-0000-4000-8000-0000000a6801";
        let tre = "00000000-0000-4000-8000-0000000a6802";
        let (rid, other) = (
            "00000000-0000-4000-8000-0000000a6803",
            "00000000-0000-4000-8000-0000000a6804",
        );
        let dig = format!("0x{}", "68".repeat(32));
        sqlx::query("INSERT INTO orb_organization (id,name,created_at) VALUES ($1::uuid,'a68',now()) ON CONFLICT DO NOTHING")
            .bind(org).execute(pg.pool()).await.unwrap();
        let rec = ShareRec {
            receipt_id: rid.to_owned(),
            org_id: org.to_owned(),
            treasury_id: tre.to_owned(),
            intent_id: "00000000-0000-4000-8000-0000000a6805".to_owned(),
            token_digest: dig.clone(),
            actor_id: "00000000-0000-4000-8000-0000000a6806".to_owned(),
            consent_id: "00000000-0000-4000-8000-0000000a6807".to_owned(),
            projection: serde_json::json!({"status": "COMPLETED", "scope": "RECEIPT_STATUS"}),
            created_at_secs: 1_000,
            expires_at_secs: 2_000,
            revoked: false,
        };
        pg.insert_share(&rec, None).await.unwrap();
        let hit = pg
            .lookup_share(rid, &dig, 1_500)
            .await
            .unwrap()
            .expect("exact match");
        assert!(hit.contains("RECEIPT_STATUS") && !hit.contains(tre));
        assert!(pg
            .lookup_share(rid, &format!("0x{}", "69".repeat(32)), 1_500)
            .await
            .unwrap()
            .is_none());
        assert!(pg.lookup_share(other, &dig, 1_500).await.unwrap().is_none());
        assert!(
            pg.lookup_share(rid, &dig, 2_000).await.unwrap().is_none(),
            "expiry is exclusive"
        );
        // the runtime role sees nothing without the lookup, even inside the tenant
        let mut tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx)
            .await
            .unwrap();
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM orb_share")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 1, "tenant read stays scoped to its org");
        sqlx::query("SELECT set_config('orbitra.org', '', true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM orb_share")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 0, "no tenant-wide public read");
        tx.commit().await.unwrap();
        // revocation is scoped to its treasury and sticks
        assert!(!pg
            .revoke_share(
                org,
                "00000000-0000-4000-8000-0000000a68ff",
                rid,
                rec.actor_id.as_str(),
                1_600,
                None
            )
            .await
            .unwrap());
        assert!(pg.lookup_share(rid, &dig, 1_601).await.unwrap().is_some());
        assert!(pg
            .revoke_share(org, tre, rid, rec.actor_id.as_str(), 1_602, None)
            .await
            .unwrap());
        assert!(pg
            .revoke_share(org, tre, rid, rec.actor_id.as_str(), 1_700, None)
            .await
            .unwrap());
        assert!(pg.lookup_share(rid, &dig, 1_603).await.unwrap().is_none());
    }
}

// ---- GOV-10 (T-GOV10): org -> treasury role inheritance, HTTP level, auth-only router ----
const GOV10_TREASURY_A: &str = "00000000-0000-4000-8000-00000000d1a1";
const GOV10_TREASURY_B: &str = "00000000-0000-4000-8000-00000000d1b1";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gov_10_member_narrowing_and_object_boundaries() {
    let (auth, _backend) = seed_auth_and_backend();
    auth.seed_treasury(ORG_A, GOV10_TREASURY_A);
    auth.seed_treasury(ORG_B, GOV10_TREASURY_B);
    let addr = spawn_server_d(router_with_backend(auth.clone(), None)).await;
    let admin_a = login_d(addr, ORG_A, WALLET_ADMIN_A, ProofKind::Sep10).await;
    let op_a = login_d(addr, ORG_A, WALLET_OP_A, ProofKind::Sep10).await;
    let admin_b = login_d(addr, ORG_B, WALLET_ADMIN_B, ProofKind::Sep10).await;

    let get = |s: &ClientSessionD, p: String| {
        let c = s.cookie.clone();
        async move { send_http_d(addr, "GET", &p, &[("Cookie", &c)], None).await }
    };
    let put = |s: &ClientSessionD, p: String, body: &'static str, m: &'static str| {
        let (c, t) = (s.cookie.clone(), s.csrf.clone());
        async move {
            send_http_d(
                addr,
                m,
                &p,
                &[
                    ("Content-Type", "application/json"),
                    ("Origin", "http://localhost:3000"),
                    ("Cookie", &c),
                    (CSRF_HEADER, &t),
                    ("Idempotency-Key", "00000000-0000-4000-8000-00000000d1ee"),
                ],
                Some(body.as_bytes()),
            )
            .await
        }
    };
    let member = |t: &str, u: &str| format!("/api/v1/treasuries/{t}/members/{u}");

    // 1. Org A member guessing org B's treasury gets 404, on reads and on member admin.
    for p in [
        format!("/api/v1/treasuries/{GOV10_TREASURY_B}"),
        format!("/api/v1/treasuries/{GOV10_TREASURY_B}/members"),
    ] {
        assert_eq!(get(&admin_a, p).await.status, StatusCode::NOT_FOUND);
    }
    let r = put(
        &admin_a,
        member(GOV10_TREASURY_B, USER_OP_A),
        r#"{"role":"AUDITOR"}"#,
        "PUT",
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // an unknown user id and an org B user id are indistinguishable (404).
    let r = put(
        &admin_a,
        member(GOV10_TREASURY_A, USER_ADMIN_B),
        r#"{"role":"AUDITOR"}"#,
        "PUT",
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // 2. Control: before any grant the operator's mutation reaches the handler (not the gate 403).
    let intents = format!("/api/v1/treasuries/{GOV10_TREASURY_A}/intents");
    let before = put(&op_a, intents.clone(), "{}", "POST").await;
    assert_ne!(
        before.status,
        StatusCode::FORBIDDEN,
        "ungranted operator must pass the gate"
    );

    // 3. Only an org admin may narrow; operator cannot, and the role must be AUDITOR.
    let r = put(
        &op_a,
        member(GOV10_TREASURY_A, USER_OP_A),
        r#"{"role":"AUDITOR"}"#,
        "PUT",
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    for bad in [r#"{"role":"OPERATOR"}"#, r#"{"role":"ADMIN"}"#, r#"{}"#] {
        let r = put(&admin_a, member(GOV10_TREASURY_A, USER_OP_A), bad, "PUT").await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    // a grant on a non-ceiling member (an auditor already is viewer-only; agents/developers excluded) works for auditor.
    let r = put(
        &admin_a,
        member(GOV10_TREASURY_A, USER_OP_A),
        r#"{"role":"AUDITOR"}"#,
        "PUT",
    )
    .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );

    // 4. Narrowed operator keeps reads but every mutation on THIS treasury is now 403.
    let after = put(&op_a, intents, "{}", "POST").await;
    assert_eq!(after.status, StatusCode::FORBIDDEN);
    let pause = put(
        &op_a,
        format!("/api/v1/treasuries/{GOV10_TREASURY_A}/pause"),
        "{}",
        "POST",
    )
    .await;
    assert_eq!(pause.status, StatusCode::FORBIDDEN);
    let read = get(
        &op_a,
        format!("/api/v1/treasuries/{GOV10_TREASURY_A}/members"),
    )
    .await;
    assert_eq!(
        read.status,
        StatusCode::FORBIDDEN,
        "listing members is admin-only, unchanged"
    );
    let read = get(&op_a, format!("/api/v1/treasuries/{GOV10_TREASURY_A}")).await;
    assert_ne!(
        read.status,
        StatusCode::FORBIDDEN,
        "viewer keeps read access"
    );

    // 5. Narrowing is per treasury, per user and per org.
    let other = format!("/api/v1/treasuries/{GOV10_TREASURY_B}/intents");
    let b = put(&admin_b, other, "{}", "POST").await;
    assert_ne!(b.status, StatusCode::FORBIDDEN);
    let list = get(
        &admin_a,
        format!("/api/v1/treasuries/{GOV10_TREASURY_A}/members"),
    )
    .await;
    assert_eq!(list.status, StatusCode::OK);
    assert!(String::from_utf8_lossy(&list.body).contains(USER_OP_A));

    // 6. Revoking restores the org role; a second revoke is idempotent.
    for _ in 0..2 {
        let r = put(&admin_a, member(GOV10_TREASURY_A, USER_OP_A), "", "DELETE").await;
        assert_eq!(r.status, StatusCode::OK);
    }
    let restored = put(
        &op_a,
        format!("/api/v1/treasuries/{GOV10_TREASURY_A}/intents"),
        "{}",
        "POST",
    )
    .await;
    assert_ne!(restored.status, StatusCode::FORBIDDEN);
}

// ---- R4 risk controls (T-RISK02..15) ----
mod risk_b03 {
    use crate::b03::*;

    fn c(id: &str, amount: u128, resolution: Resolution) -> Consumption {
        Consumption {
            intent_id: id.to_owned(),
            amount,
            resolution,
        }
    }

    #[test]
    fn risk_02_outstanding_route_cap_denies_9000_over_22000_of_30000() {
        let items = vec![
            c("a", 12_000, Resolution::Open),
            c("b", 10_000, Resolution::Open),
        ];
        let d = route_cap_check("cctp-stellar-sepolia-usdc-v1", 30_000, &items, 9_000).unwrap_err();
        assert_eq!(
            (d.code, d.used, d.requested, d.limit),
            ("ROUTE_OUTSTANDING_CAP", 22_000, 9_000, 30_000)
        );
        assert_eq!(
            route_cap_check("r", 30_000, &items, 8_000),
            Ok(()),
            "exactly at cap is allowed"
        );
        assert!(
            route_cap_check("r", 30_000, &items, u128::MAX).is_err(),
            "overflow denies"
        );
    }

    #[test]
    fn risk_02_lost_response_retains_usage_until_proven_resolution() {
        let mut items = vec![
            c("a", 12_000, Resolution::Open),
            c("b", 10_000, Resolution::Unresolved),
        ];
        assert!(route_cap_check("r", 30_000, &items, 9_000).is_err());
        // an unresolved (lost response) dispatch is not freed by time or by being unknown
        items[1].resolution = Resolution::Unresolved;
        assert_eq!(outstanding(&items), 22_000);
        items[1].resolution = Resolution::ProvenResolved;
        assert_eq!(outstanding(&items), 12_000);
        assert_eq!(route_cap_check("r", 30_000, &items, 9_000), Ok(()));
    }

    #[test]
    fn risk_03_network_exposure_counts_unique_intents_once_across_providers() {
        let mut b = ExposureBook::default();
        b.record("i1", "circle", "r-cctp", "stellar:testnet", 10_000)
            .unwrap();
        b.record("i2", "layerzero", "r-lz", "stellar:testnet", 5_000)
            .unwrap();
        // the same intent observed again through another path is one exposure
        b.record("i1", "circle", "r-cctp", "stellar:testnet", 10_000)
            .unwrap();
        assert_eq!(b.network_exposure("stellar:testnet"), 15_000);
        assert_eq!(
            b.record("i1", "axelar", "r-ax", "stellar:testnet", 10_000),
            Err(BookError::Conflict)
        );
        assert_eq!(
            network_cap_check(&b, "stellar:testnet", 15_000, 1)
                .unwrap_err()
                .code,
            "NETWORK_EXPOSURE_CAP"
        );
        assert_eq!(
            network_cap_check(&b, "eip155:11155111", 15_000, 15_000),
            Ok(()),
            "other network untouched"
        );
    }

    #[test]
    fn risk_03_duplicate_receipt_does_not_reduce_exposure_twice() {
        let mut b = ExposureBook::default();
        b.record("i1", "circle", "r", "n", 10_000).unwrap();
        b.record("i2", "circle", "r", "n", 4_000).unwrap();
        assert_eq!(b.release("i1", "rcpt-1"), Ok(true));
        assert_eq!(b.release("i1", "rcpt-1"), Ok(false));
        assert_eq!(b.release("i1", "rcpt-2"), Ok(false));
        assert_eq!(
            b.network_exposure("n"),
            4_000,
            "i2 still counted exactly once"
        );
        assert_eq!(b.release("nope", "x"), Err(BookError::UnknownIntent));
    }

    #[test]
    fn risk_04_provider_ceiling_across_routes_denies_2_at_99_of_100() {
        let mut b = ExposureBook::default();
        b.record("i1", "circle", "r-a", "n1", 60).unwrap();
        b.record("i2", "circle", "r-b", "n2", 39).unwrap();
        b.record("i3", "other", "r-c", "n1", 500).unwrap();
        let d = provider_ceiling_check(&b, "circle", 100, 2).unwrap_err();
        assert_eq!(
            (d.code, d.subject.as_str(), d.used, d.requested, d.limit),
            ("PROVIDER_CEILING", "circle", 99, 2, 100)
        );
        assert_eq!(provider_ceiling_check(&b, "circle", 100, 1), Ok(()));
        b.release("i1", "r1").unwrap();
        assert_eq!(
            provider_ceiling_check(&b, "circle", 100, 2),
            Ok(()),
            "released exposure frees room"
        );
    }

    #[test]
    fn risk_05_open_invoices_share_supplier_exposure() {
        let mut b = SupplierBook::default();
        b.put_invoice("inv1", "sup-acme", 6_000, InvoiceExposure::Open);
        b.put_invoice("inv2", "sup-acme", 3_000, InvoiceExposure::Open);
        b.put_invoice("inv3", "sup-other", 9_000, InvoiceExposure::Open);
        assert_eq!(b.exposure("sup-acme"), 9_000);
        let d = supplier_cap_check(&b, "sup-acme", 10_000, 1_500).unwrap_err();
        assert_eq!(
            (d.code, d.used, d.requested, d.limit),
            ("SUPPLIER_EXPOSURE_CAP", 9_000, 1_500, 10_000)
        );
        assert_eq!(supplier_cap_check(&b, "sup-acme", 10_000, 1_000), Ok(()));
        b.put_invoice("inv1", "sup-acme", 6_000, InvoiceExposure::Settled);
        assert_eq!(b.exposure("sup-acme"), 3_000);
    }

    #[test]
    fn risk_05_disputed_allocation_cannot_free_room_for_a_duplicate_alias() {
        let mut b = SupplierBook::default();
        b.bind_alias("sup-acme", "ACME Ltd.").unwrap();
        b.put_invoice("inv1", "sup-acme", 9_000, InvoiceExposure::Disputed);
        // same supplier under a spelling variant is the same counterparty
        assert_eq!(b.resolve("acme  LTD"), "sup-acme");
        assert_eq!(b.exposure("acme ltd"), 9_000, "disputed keeps its exposure");
        assert!(supplier_cap_check(&b, "ACME LTD", 10_000, 2_000).is_err());
        // an alias already owned by another supplier cannot be rebound
        assert_eq!(
            b.bind_alias("sup-evil", "acme ltd"),
            Err(BookError::Conflict)
        );
        assert_eq!(normalize_alias("  A.C.M.E  Ltd "), "acme ltd");
    }

    fn obs(src: &str, up: &str, price: u128, at: u64) -> PriceObs {
        PriceObs {
            source: src.to_owned(),
            upstream: up.to_owned(),
            price,
            observed_at: at,
        }
    }

    #[test]
    fn risk_07_two_independent_fresh_agreeing_sources_decide_at_the_lower_price() {
        let now = 1_000;
        let v = oracle_decide(
            &[
                obs("a", "ua", 1_000_000, 990),
                obs("b", "ub", 1_005_000, 940),
            ],
            now,
        );
        assert_eq!(
            v,
            Ok(1_000_000),
            "age exactly 60s and spread exactly 50 bps pass"
        );
    }

    #[test]
    fn risk_07_stale_correlated_divergent_unknown_and_invalid_all_block() {
        let now = 1_000;
        assert_eq!(oracle_decide(&[], now), Err(OracleBlock::Unknown));
        assert_eq!(
            oracle_decide(
                &[
                    obs("a", "ua", 1_000_000, 900),
                    obs("b", "ub", 1_000_000, 939)
                ],
                now
            ),
            Err(OracleBlock::Stale)
        );
        assert_eq!(
            oracle_decide(
                &[
                    obs("a", "ua", 1_000_000, 990),
                    obs("b", "ub", 1_000_000, 900)
                ],
                now
            ),
            Err(OracleBlock::Stale),
            "one stale source leaves a single fresh source"
        );
        assert_eq!(
            oracle_decide(
                &[
                    obs("a", "same", 1_000_000, 990),
                    obs("b", "same", 1_000_000, 990)
                ],
                now
            ),
            Err(OracleBlock::InsufficientIndependentSources)
        );
        assert_eq!(
            oracle_decide(
                &[
                    obs("a", "ua", 1_000_000, 990),
                    obs("a", "ub", 1_000_000, 990)
                ],
                now
            ),
            Err(OracleBlock::InsufficientIndependentSources)
        );
        assert_eq!(
            oracle_decide(
                &[
                    obs("a", "ua", 1_000_000, 990),
                    obs("b", "ub", 1_005_001, 990)
                ],
                now
            ),
            Err(OracleBlock::Divergent),
            "50.0001 bps"
        );
        assert_eq!(
            oracle_decide(&[obs("a", "ua", 0, 990), obs("b", "ub", 1, 990)], now),
            Err(OracleBlock::InvalidPrice)
        );
        assert_eq!(
            oracle_decide(
                &[obs("a", "ua", u128::MAX, 990), obs("b", "ub", 1, 990)],
                now
            ),
            Err(OracleBlock::Divergent),
            "overflow is divergence"
        );
        assert!(
            oracle_decide(&[obs("a", "ua", 1, 2_000), obs("b", "ub", 1, 2_000)], now).is_err(),
            "future-dated"
        );
    }

    #[test]
    fn risk_08_hold_at_100_bps_and_below_does_not_hold() {
        let mut m = DepegMonitor::default();
        m.sample(0, 99);
        assert!(m.allows_proposals());
        m.sample(30, 100);
        assert!(!m.allows_proposals());
        assert_eq!(
            m.log,
            vec![DepegEvent::Held {
                at: 30,
                deviation_bps: 100
            }]
        );
    }

    #[test]
    fn risk_08_three_clean_30s_samples_plus_ack_allow_reevaluation() {
        let mut m = DepegMonitor::default();
        m.sample(0, 150);
        m.sample(30, 40);
        m.sample(60, 50);
        assert!(!m.allows_proposals(), "two clean samples are not enough");
        m.sample(90, 10);
        assert!(!m.allows_proposals(), "recovered but unacknowledged");
        assert!(!m.acknowledge(91, ""), "anonymous ack refused");
        assert!(m.acknowledge(95, "op-1"));
        assert!(m.allows_proposals());
        assert!(!m.acknowledge(96, "op-1"), "ack only after a recovery");
        assert_eq!(m.log.len(), 3);
    }

    #[test]
    fn risk_08_false_alarm_recovery_resets_on_a_relapse_and_ignores_fast_duplicates() {
        let mut m = DepegMonitor::default();
        m.sample(0, 120);
        m.sample(30, 10);
        m.sample(35, 10); // inside 30s spacing: not a new observation
        m.sample(60, 60); // above 50 bps: streak restarts
        m.sample(90, 10);
        m.sample(120, 10);
        assert!(matches!(m.state, DepegState::Held { good: 2, .. }));
        m.sample(150, 10);
        assert!(matches!(m.state, DepegState::AwaitingAck { .. }));
        m.sample(160, 130); // relapse before ack re-holds
        assert!(matches!(m.state, DepegState::Held { .. }));
        assert!(!m.acknowledge(170, "op-1"));
    }

    use ed25519_dalek::{Signer, SigningKey};

    fn signed(sk: &SigningKey, kind: VerdictKind, nonce: &str, exp: u64) -> Verdict {
        let mut v = Verdict {
            issuer: "screen-1".into(),
            actor: "user-a".into(),
            quote_id: "q-1".into(),
            nonce: nonce.into(),
            expires_at: exp,
            kind,
            signature: [0; 64],
        };
        v.signature = sk.sign(&verdict_message(&v)).to_bytes();
        v
    }

    fn verifier() -> (VerdictVerifier, SigningKey) {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let mut vv = VerdictVerifier::default();
        vv.trust("screen-1", sk.verifying_key());
        (vv, sk)
    }

    #[test]
    fn risk_13_valid_verdict_verifies_once_and_replay_is_rejected() {
        let (mut vv, sk) = verifier();
        let v = signed(&sk, VerdictKind::Allow, "n1", 2_000);
        assert_eq!(
            vv.verify(&v, "user-a", "q-1", 1_000),
            Ok(VerdictKind::Allow)
        );
        assert_eq!(
            vv.verify(&v, "user-a", "q-1", 1_000),
            Err(VerdictError::Replay)
        );
    }

    #[test]
    fn risk_13_signed_allow_replayed_on_another_actor_or_quote_is_rejected_without_burning_it() {
        let (mut vv, sk) = verifier();
        let v = signed(&sk, VerdictKind::Allow, "n2", 2_000);
        assert_eq!(
            vv.verify(&v, "user-b", "q-1", 1_000),
            Err(VerdictError::WrongActor)
        );
        assert_eq!(
            vv.verify(&v, "user-a", "q-2", 1_000),
            Err(VerdictError::WrongQuote)
        );
        assert_eq!(
            vv.verify(&v, "user-a", "q-1", 1_000),
            Ok(VerdictKind::Allow),
            "bad attempts did not consume the nonce"
        );
        // tampering with the signed scope invalidates the signature
        let mut t = signed(&sk, VerdictKind::Deny, "n3", 2_000);
        t.kind = VerdictKind::Allow;
        assert_eq!(
            vv.verify(&t, "user-a", "q-1", 1_000),
            Err(VerdictError::BadSignature)
        );
    }

    #[test]
    fn risk_13_expired_revoked_and_untrusted_issuers_are_rejected() {
        let (mut vv, sk) = verifier();
        let v = signed(&sk, VerdictKind::Allow, "n4", 2_000);
        assert_eq!(
            vv.verify(&v, "user-a", "q-1", 2_000),
            Err(VerdictError::Expired)
        );
        let rogue = SigningKey::from_bytes(&[9u8; 32]);
        let bad = signed(&rogue, VerdictKind::Allow, "n5", 2_000);
        assert_eq!(
            vv.verify(&bad, "user-a", "q-1", 1_000),
            Err(VerdictError::BadSignature)
        );
        let mut other = signed(&rogue, VerdictKind::Allow, "n6", 2_000);
        other.issuer = "unknown".into();
        assert_eq!(
            vv.verify(&other, "user-a", "q-1", 1_000),
            Err(VerdictError::UntrustedIssuer)
        );
        vv.revoke("screen-1");
        let v2 = signed(&sk, VerdictKind::Allow, "n7", 2_000);
        assert_eq!(
            vv.verify(&v2, "user-a", "q-1", 1_000),
            Err(VerdictError::Revoked)
        );
    }

    #[test]
    fn risk_13_valid_verdict_cannot_override_local_denial() {
        assert_eq!(combine(false, Ok(VerdictKind::Allow)), Final::Deny);
        assert_eq!(combine(false, Err(VerdictError::Expired)), Final::Deny);
        assert_eq!(combine(true, Ok(VerdictKind::Deny)), Final::Deny);
        assert_eq!(combine(true, Ok(VerdictKind::Allow)), Final::Allow);
        assert_eq!(
            combine(true, Err(VerdictError::BadSignature)),
            Final::Allow,
            "invalid advice adds nothing"
        );
    }

    #[test]
    fn risk_15_three_consecutive_failed_probes_trip_but_a_success_resets_the_streak() {
        let mut b = Breaker::default();
        b.probe(0, false);
        b.probe(10, false);
        b.probe(20, true);
        b.probe(30, false);
        b.probe(40, false);
        assert!(b.allows_dispatch(), "streak was broken by a good probe");
        b.probe(50, false);
        assert!(!b.allows_dispatch());
        assert_eq!(b.state, BreakerState::Open { tripped_at: 50 });
    }

    #[test]
    fn risk_15_reset_needs_quiet_time_good_probes_and_a_recorded_admin() {
        let mut b = Breaker::default();
        for t in [0, 10, 20] {
            b.probe(t, false);
        }
        for t in [100, 110, 120] {
            b.probe(t, true);
        }
        assert_eq!(
            b.manual_reset(150, "adm", true, "vendor fixed"),
            Err(ResetError::NotQuiet),
            "only 130s since the last failure"
        );
        assert!(!b.allows_dispatch());
        assert_eq!(
            b.manual_reset(400, "adm", false, "x"),
            Err(ResetError::NotAdmin)
        );
        assert_eq!(
            b.manual_reset(400, "adm", true, "  "),
            Err(ResetError::NoReason)
        );
        // a new failure restarts both the quiet clock and the good-probe count
        b.probe(380, false);
        assert_eq!(
            b.manual_reset(400, "adm", true, "r"),
            Err(ResetError::NotQuiet)
        );
        for t in [700, 710] {
            b.probe(t, true);
        }
        assert_eq!(
            b.manual_reset(720, "adm", true, "r"),
            Err(ResetError::NotRecovered)
        );
        b.probe(720, true);
        assert_eq!(b.manual_reset(730, "adm", true, "vendor fixed"), Ok(()));
        assert!(b.allows_dispatch());
        assert!(matches!(b.log.last(), Some(BreakerEvent::Reset { admin, .. }) if admin == "adm"));
    }

    #[test]
    fn risk_15_observation_is_never_suppressed_while_open_and_closed_breaker_cannot_be_reset() {
        let mut b = Breaker::default();
        assert_eq!(
            b.manual_reset(0, "adm", true, "r"),
            Err(ResetError::NotOpen)
        );
        for t in [0, 1, 2] {
            b.probe(t, false);
        }
        for t in 3..=10 {
            b.probe(t, true);
        }
        let probes = b
            .log
            .iter()
            .filter(|e| matches!(e, BreakerEvent::Probe { .. }))
            .count();
        assert_eq!(probes, 11, "every probe recorded in every state");
        assert!(
            !b.allows_dispatch(),
            "good probes alone never close the breaker"
        );
    }
}

// ---- R4 evidence rules (T-EVD04..12) ----
mod evd_b07 {
    use crate::b07::*;
    use ed25519_dalek::{Signer, SigningKey};

    pub fn key(seed: u8) -> SigningKey {
        SigningKey::from_bytes(&[seed; 32])
    }

    fn reg() -> (SourceRegistry, SigningKey) {
        let sk = key(3);
        let mut r = SourceRegistry::default();
        r.register_source("bank-feed", &[("amt", "amount"), ("ref", "payment_id")]);
        r.register_key("bank-feed", "k1", sk.verifying_key(), 100)
            .unwrap();
        (r, sk)
    }

    #[test]
    fn evd_04_registry_maps_fields_and_refuses_unknown_sources_keys_and_bad_signatures() {
        let (mut r, sk) = reg();
        assert_eq!(r.map_field("bank-feed", "amt"), Ok("amount"));
        assert_eq!(
            r.map_field("bank-feed", "secret"),
            Err(RegistryError::UnmappedField)
        );
        assert_eq!(
            r.map_field("nope", "amt"),
            Err(RegistryError::UnknownSource)
        );
        assert_eq!(
            r.register_key("nope", "k", sk.verifying_key(), 0),
            Err(RegistryError::UnknownSource)
        );
        let sig = sk.sign(b"v1").to_bytes();
        assert_eq!(
            r.accept(
                &Claim {
                    evidence_id: "e0",
                    source: "bank-feed",
                    key_id: "k1",
                    msg: b"v1",
                    sig: &sig,
                    signed_at: 50
                },
                60
            ),
            Err(RegistryError::NotYetValid)
        );
        assert_eq!(
            r.accept(
                &Claim {
                    evidence_id: "e1",
                    source: "bank-feed",
                    key_id: "kX",
                    msg: b"v1",
                    sig: &sig,
                    signed_at: 150
                },
                160
            ),
            Err(RegistryError::UnknownKey)
        );
        assert_eq!(
            r.accept(
                &Claim {
                    evidence_id: "e1",
                    source: "bank-feed",
                    key_id: "k1",
                    msg: b"v2",
                    sig: &sig,
                    signed_at: 150
                },
                160
            ),
            Err(RegistryError::BadSignature)
        );
        assert_eq!(
            r.accept(
                &Claim {
                    evidence_id: "e1",
                    source: "bank-feed",
                    key_id: "k1",
                    msg: b"v1",
                    sig: &sig,
                    signed_at: 150
                },
                160
            ),
            Ok(())
        );
        assert_eq!(
            r.accept(
                &Claim {
                    evidence_id: "e1",
                    source: "bank-feed",
                    key_id: "k1",
                    msg: b"v1",
                    sig: &sig,
                    signed_at: 150
                },
                161
            ),
            Err(RegistryError::DuplicateEvidence)
        );
    }

    #[test]
    fn evd_04_revoking_a_key_at_t_rejects_new_verdicts_and_flags_contested_earlier_evidence() {
        let (mut r, sk) = reg();
        let m = |s: &str| (s.as_bytes().to_vec(), sk.sign(s.as_bytes()).to_bytes());
        let (m1, s1) = m("old");
        let (m2, s2) = m("contested");
        r.accept(
            &Claim {
                evidence_id: "e-old",
                source: "bank-feed",
                key_id: "k1",
                msg: &m1,
                sig: &s1,
                signed_at: 150,
            },
            160,
        )
        .unwrap();
        r.accept(
            &Claim {
                evidence_id: "e-late",
                source: "bank-feed",
                key_id: "k1",
                msg: &m2,
                sig: &s2,
                signed_at: 400,
            },
            410,
        )
        .unwrap(); // claims to be signed after T
        let flagged = r.revoke("bank-feed", "k1", 300).unwrap();
        assert_eq!(flagged, vec!["e-late".to_string()]);
        assert!(r.review.contains("e-late") && !r.review.contains("e-old"));
        assert_eq!(r.accepted().len(), 2, "nothing is deleted");
        let (m3, s3) = m("new");
        assert_eq!(
            r.accept(
                &Claim {
                    evidence_id: "e-new",
                    source: "bank-feed",
                    key_id: "k1",
                    msg: &m3,
                    sig: &s3,
                    signed_at: 299
                },
                301
            ),
            Err(RegistryError::RevokedKey),
            "accepted after T"
        );
        assert_eq!(
            r.accept(
                &Claim {
                    evidence_id: "e-new",
                    source: "bank-feed",
                    key_id: "k1",
                    msg: &m3,
                    sig: &s3,
                    signed_at: 300
                },
                299
            ),
            Err(RegistryError::RevokedKey),
            "signed at T"
        );
        // a second revoke cannot move T later and hide the contested evidence
        assert_eq!(
            r.revoke("bank-feed", "k1", 9_999).unwrap(),
            vec!["e-late".to_string()]
        );
    }

    fn att(k: &str, d: u8) -> Attestation {
        Attestation {
            key_id: k.to_owned(),
            evidence_digest: [d; 32],
        }
    }

    #[test]
    fn evd_05_two_keys_of_one_operator_are_one_vote() {
        let mut a = AttestorSet::default();
        a.enroll("k1", "opA");
        a.enroll("k2", "opA");
        a.enroll("k3", "opB");
        let atts = [att("k1", 1), att("k2", 1)];
        assert_eq!(a.independent_votes(&atts, &[1; 32]), 1);
        assert!(!a.meets_threshold(&atts, &[1; 32], 2));
        assert!(a.meets_threshold(&[att("k1", 1), att("k3", 1)], &[1; 32], 2));
    }

    #[test]
    fn evd_05_correlated_operators_digest_mismatch_and_unenrolled_keys_do_not_count() {
        let mut a = AttestorSet::default();
        a.enroll("k1", "opA");
        a.enroll("k3", "opB");
        a.correlate("opA", "holding-1");
        a.correlate("opB", "holding-1");
        assert_eq!(
            a.independent_votes(&[att("k1", 1), att("k3", 1)], &[1; 32]),
            1,
            "same corporate group"
        );
        a.correlate("opB", "holding-2");
        assert_eq!(
            a.independent_votes(&[att("k1", 1), att("k3", 2)], &[1; 32]),
            1,
            "other digest ignored"
        );
        assert_eq!(
            a.independent_votes(&[att("k1", 1), att("ghost", 1)], &[1; 32]),
            1
        );
        assert!(a.meets_threshold(&[att("k1", 1), att("k3", 1)], &[1; 32], 2));
        assert!(
            !a.meets_threshold(&[att("k1", 1)], &[1; 32], 1),
            "threshold below 2 is never accepted"
        );
    }

    #[test]
    fn evd_07_rule_revision_is_pinned_at_creation_and_a_new_rule_does_not_rewrite_acceptance() {
        let mut rules = RuleBook::default();
        assert_eq!(rules.publish("bank-evidence"), 1);
        let mut book = ObligationBook::default();
        assert_eq!(book.create("o1", "bank-evidence", &rules), Ok(1));
        assert_eq!(
            book.create("o1", "bank-evidence", &rules),
            Err(ObligationError::DuplicateObligation)
        );
        assert_eq!(
            book.create("o9", "nope", &rules),
            Err(ObligationError::UnknownRule)
        );
        assert_eq!(rules.publish("bank-evidence"), 2);
        assert_eq!(
            book.accept("o1"),
            Ok(1),
            "accepted under the pinned revision, not the latest"
        );
        assert_eq!(book.get("o1").unwrap().accepted_under, Some(1));
        assert_eq!(
            book.create("o2", "bank-evidence", &rules),
            Ok(2),
            "new obligations pick up the new rule"
        );
        assert_eq!(book.get("o1").unwrap().pinned_revision, 1);
        assert_eq!(book.credit("o2", 5), Err(ObligationError::NotAccepted));
    }

    #[test]
    fn evd_07_later_revocation_opens_review_before_further_credit() {
        let mut rules = RuleBook::default();
        rules.publish("r");
        let mut book = ObligationBook::default();
        book.create("o1", "r", &rules).unwrap();
        book.accept("o1").unwrap();
        book.credit("o1", 400).unwrap();
        book.evidence_revoked("o1", "source key revoked").unwrap();
        assert_eq!(book.credit("o1", 1), Err(ObligationError::ReviewOpen));
        assert_eq!(
            book.get("o1").unwrap().credited,
            400,
            "booked credit is not rewritten"
        );
        assert_eq!(
            book.resolve_review("o1", "op-1", false),
            Err(ObligationError::NotAReviewer)
        );
        assert_eq!(book.resolve_review("o1", "op-1", true), Ok(()));
        assert_eq!(
            book.resolve_review("o1", "op-1", true),
            Err(ObligationError::NoReviewOpen)
        );
        assert_eq!(book.credit("o1", 1), Ok(()));
        assert_eq!(book.audit.len(), 2);
    }

    fn evidence(sk: &SigningKey) -> SignedEvidence {
        let f = |n: &str, v: &str, s: u8| (n.to_owned(), v.to_owned(), [s; 16]);
        SignedEvidence::issue(
            vec![
                f("status", "PAID", 1),
                f("payer_iban", "DE89370400440532013000", 2),
                f("amount", "1250000", 3),
            ],
            |m| sk.sign(m).to_bytes(),
        )
    }

    #[test]
    fn evd_08_status_only_disclosure_verifies_signature_and_leaves_hidden_values_unverified() {
        let sk = key(5);
        let d = evidence(&sk).disclose(&["status"]);
        let v = d.verify(&sk.verifying_key()).unwrap();
        assert_eq!(
            v,
            Verified {
                verified: vec![("status".into(), "PAID".into())],
                hidden_unverified: 2
            }
        );
        // provenance: another issuer key does not verify
        assert_eq!(
            d.verify(&key(6).verifying_key()).unwrap_err(),
            RegistryError::BadSignature
        );
    }

    #[test]
    fn evd_08_tampered_disclosed_value_and_no_private_field_in_payload_or_logs() {
        let sk = key(5);
        let e = evidence(&sk);
        let mut d = e.disclose(&["status"]);
        d.revealed[0].1 = "REFUNDED".into();
        assert_eq!(
            d.verify(&sk.verifying_key()).unwrap_err(),
            RegistryError::BadSignature
        );
        let d = e.disclose(&["status"]);
        let logged = format!("{d:?}");
        assert!(
            logged.contains("status")
                && !logged.contains("PAID")
                && !logged.contains("DE89")
                && !logged.contains("1250000")
        );
        // the wire payload (everything a recipient gets) has no hidden name/value/salt
        let mut payload = Vec::new();
        for (n, v, s) in &d.revealed {
            payload.extend_from_slice(n.as_bytes());
            payload.extend_from_slice(v.as_bytes());
            payload.extend_from_slice(s);
        }
        for h in &d.hidden {
            payload.extend_from_slice(h);
        }
        let text = String::from_utf8_lossy(&payload);
        assert!(
            !text.contains("payer_iban") && !text.contains("DE89") && !text.contains("1250000")
        );
        // the hidden salt of a hidden field is never in the payload either
        assert!(!payload
            .windows(16)
            .any(|w| w == [2u8; 16] || w == [3u8; 16]));
    }

    #[test]
    fn evd_08_revealing_a_hidden_field_with_a_guessed_salt_does_not_verify() {
        let sk = key(5);
        let mut d = evidence(&sk).disclose(&["status"]);
        // an attacker adds a claimed field and drops one hidden commitment to keep the count
        d.revealed
            .push(("amount".into(), "1250000".into(), [9; 16]));
        d.hidden.pop();
        assert!(d.verify(&sk.verifying_key()).is_err());
    }

    #[test]
    fn evd_12_auditor_is_limited_to_named_objects_and_expiry() {
        let mut a = AuditorAccess::default();
        a.grant("aud-1", &["receipt-1", "receipt-2"], 1_000);
        assert_eq!(a.read("aud-1", "receipt-1", 10), Ok(COPY_NOTICE));
        assert_eq!(
            a.read("aud-1", "receipt-9", 10),
            Err(AccessRefusal::OutOfScope)
        );
        assert_eq!(
            a.read("aud-2", "receipt-1", 10),
            Err(AccessRefusal::NoGrant)
        );
        assert_eq!(a.read("aud-1", "receipt-1", 999), Ok(COPY_NOTICE));
        assert_eq!(
            a.read("aud-1", "receipt-1", 1_000),
            Err(AccessRefusal::Expired),
            "expiry instant is exclusive"
        );
    }

    #[test]
    fn evd_12_revoke_before_second_read_refuses_logs_and_discloses_that_copies_remain() {
        let mut a = AuditorAccess::default();
        a.grant("aud-1", &["receipt-1"], 10_000);
        assert!(a.read("aud-1", "receipt-1", 100).is_ok());
        let notice = a.revoke("aud-1", 200);
        assert!(notice.contains("already downloaded") && notice.contains("cannot be recalled"));
        assert_eq!(
            a.read("aud-1", "receipt-1", 201),
            Err(AccessRefusal::Revoked)
        );
        assert_eq!(
            a.log.iter().map(|e| e.outcome.clone()).collect::<Vec<_>>(),
            vec![
                AccessOutcome::Allowed,
                AccessOutcome::Refused(AccessRefusal::Revoked)
            ],
            "refusal is logged"
        );
        // revoking again keeps the first revocation time; the earlier read stays on record
        a.revoke("aud-1", 5_000);
        assert_eq!(
            a.read("aud-1", "receipt-1", 300),
            Err(AccessRefusal::Revoked)
        );
        assert_eq!(a.log.len(), 3);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_evd_06_stable_payment_id_is_consumed_once_across_provider_versions() {
    use crate::pg::PaymentOutcome::*;
    use orbitra_rail_common::Organization;
    let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL").expect("ORBITRA_TEST_DATABASE_URL");
    let pg = crate::pg::PgStore::connect(&db_url).await.expect("connect");
    pg.ensure_schema().await.expect("schema");
    let (org, other) = (
        "00000000-0000-4000-8000-0000000e0601",
        "00000000-0000-4000-8000-0000000e0602",
    );
    for (o, n) in [(org, "EVD06 A"), (other, "EVD06 B")] {
        pg.bootstrap_org(&Organization {
            id: o.into(),
            name: n.into(),
            created_at: "2026-12-18T12:00:00Z".into(),
        })
        .await
        .expect("org");
    }
    let pay = format!("pay-{}", std::process::id());
    let mut tasks = Vec::new();
    for v in 0..8 {
        let (pg, pay) = (pg.clone(), pay.clone());
        tasks.push(tokio::spawn(async move {
            pg.consume_payment(
                org,
                &pay,
                "USDC",
                "1000000",
                &format!("provider-v{}", v % 3),
                None,
            )
            .await
        }));
    }
    let mut out = Vec::new();
    for t in tasks {
        out.push(t.await.expect("join").expect("consume"));
    }
    assert_eq!(
        out.iter().filter(|o| **o == Consumed).count(),
        1,
        "exactly one consumption: {out:?}"
    );
    assert_eq!(out.iter().filter(|o| **o == Duplicate).count(), 7);
    // same id, different org: independent
    assert_eq!(
        pg.consume_payment(other, &pay, "USDC", "1000000", "provider-v0", None)
            .await
            .unwrap(),
        Consumed
    );
    // conflicting amount via another provider version: dispute, first amount kept, nothing new consumed
    assert_eq!(
        pg.consume_payment(org, &pay, "USDC", "1000001", "provider-v9", None)
            .await
            .unwrap(),
        Disputed
    );
    assert_eq!(
        pg.consume_payment(org, &pay, "EURC", "1000000", "provider-v9", None)
            .await
            .unwrap(),
        Disputed,
        "asset mismatch is also a conflict"
    );
    let mut tx = pg.pool().begin().await.unwrap();
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org)
        .execute(&mut *tx)
        .await
        .unwrap();
    let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT state, amount::text, conflicting_amount::text FROM orb_payment_consumption WHERE stable_payment_id = $1 AND org_id = $2::uuid",
    )
    .bind(&pay)
    .bind(org)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![(
            "DISPUTED".to_owned(),
            "1000000".to_owned(),
            Some("1000001".to_owned())
        )]
    );
}

// ---- R4 invoice controls (T-B2B06..14) ----
mod b2b_b08 {
    use crate::b08::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn key(seed: u8) -> SigningKey {
        SigningKey::from_bytes(&[seed; 32])
    }

    fn line(sku: &str, quantity: u128, unit_price: u128) -> Line {
        Line {
            sku: sku.into(),
            quantity,
            unit_price,
        }
    }

    fn terms() -> OrderTerms {
        OrderTerms {
            org_id: "org-1".into(),
            order_id: "PO-7".into(),
            supplier_id: "sup-1".into(),
            revision: 1,
            currency: "USDC".into(),
            lines: vec![line("bolt", 10, 5_000_000), line("nut", 20, 2_500_000)],
            destination: "GDEST".into(),
            deliver_by: 5_000,
        }
    }

    fn decision(t: &OrderTerms, verdict: Verdict, at: u64, k: &SigningKey) -> SupplierDecision {
        let terms_digest = t.digest();
        SupplierDecision {
            terms_digest,
            verdict,
            signed_at: at,
            signature: k
                .sign(&decision_message(&terms_digest, verdict, at))
                .to_bytes(),
        }
    }

    fn accepted_order() -> Order {
        let mut o = Order::new(terms(), key(1).verifying_key());
        o.decide(decision(&terms(), Verdict::Accept, 100, &key(1)), 100)
            .unwrap();
        o
    }

    #[test]
    fn b2b_06_acceptance_is_void_after_price_destination_or_delivery_change() {
        type Edit = fn(&mut OrderTerms);
        let edits: [Edit; 4] = [
            |t| t.lines[0].unit_price += 1,
            |t| t.destination = "GOTHER".into(),
            |t| t.deliver_by += 1,
            |t| t.lines[1].quantity += 1,
        ];
        for edit in edits {
            let mut o = accepted_order();
            assert_eq!(o.gate(), OrderGate::Accepted);
            let mut next = terms();
            next.revision = 2;
            edit(&mut next);
            o.amend(next.clone()).unwrap();
            assert_eq!(o.gate(), OrderGate::AwaitingSupplier);
            assert_eq!(
                o.decide(decision(&terms(), Verdict::Accept, 100, &key(1)), 200),
                Err(OrderError::StaleTerms)
            );
            assert_eq!(o.gate(), OrderGate::AwaitingSupplier);
            assert!(o.history[0].1.is_some(), "old acceptance is retained");
            o.decide(decision(&next, Verdict::Accept, 200, &key(1)), 200)
                .unwrap();
            assert_eq!(o.gate(), OrderGate::Accepted);
        }
    }

    #[test]
    fn b2b_06_rejection_holds_and_only_the_supplier_key_decides() {
        let mut o = Order::new(terms(), key(1).verifying_key());
        assert_eq!(o.gate(), OrderGate::AwaitingSupplier);
        assert_eq!(
            o.decide(decision(&terms(), Verdict::Accept, 100, &key(2)), 100),
            Err(OrderError::BadSignature)
        );
        let mut flipped = decision(&terms(), Verdict::Reject, 100, &key(1));
        flipped.verdict = Verdict::Accept;
        assert_eq!(o.decide(flipped, 100), Err(OrderError::BadSignature));
        assert_eq!(
            o.decide(decision(&terms(), Verdict::Reject, 101, &key(1)), 100),
            Err(OrderError::SignedInFuture)
        );
        let no = decision(&terms(), Verdict::Reject, 100, &key(1));
        o.decide(no.clone(), 100).unwrap();
        o.decide(no, 101).unwrap();
        assert_eq!(o.gate(), OrderGate::RejectedBySupplier);
        assert_eq!(
            o.decide(decision(&terms(), Verdict::Accept, 102, &key(1)), 102),
            Err(OrderError::AlreadyDecided)
        );
        assert_eq!(o.gate(), OrderGate::RejectedBySupplier);
        let mut skip = terms();
        skip.revision = 3;
        assert_eq!(o.amend(skip), Err(OrderError::BadRevision));
        let mut other = terms();
        other.revision = 2;
        other.supplier_id = "sup-2".into();
        assert_eq!(o.amend(other), Err(OrderError::BadRevision));
    }

    fn doc(kind: DocKind) -> Document {
        let t = terms();
        Document {
            kind,
            org_id: t.org_id,
            order_id: t.order_id,
            supplier_id: t.supplier_id,
            currency: t.currency,
            lines: t.lines,
        }
    }

    fn auth_doc(d: Document) -> Authenticated {
        let k = key(1);
        let sig = k.sign(&d.digest()).to_bytes();
        d.authenticate(&k.verifying_key(), &sig).unwrap()
    }

    const PAYABLE: u128 = 100_000_000;

    #[test]
    fn b2b_07_equal_documents_release_and_each_mismatch_blocks_with_values() {
        let o = accepted_order();
        let inv = auth_doc(doc(DocKind::Invoice));
        let del = auth_doc(doc(DocKind::Delivery));
        assert_eq!(three_way_match(&o, &inv, &del, PAYABLE), Ok(PAYABLE));

        type Edit = fn(&mut Document);
        let cases: [(Edit, &str); 6] = [
            (|d| d.supplier_id = "sup-2".into(), "supplier"),
            (|d| d.currency = "EURC".into(), "currency"),
            (|d| d.order_id = "PO-8".into(), "order"),
            (|d| d.org_id = "org-2".into(), "organization"),
            (|d| d.lines[0].quantity = 9, "quantity"),
            (|d| d.lines[1].sku = "washer".into(), "quantity"),
        ];
        for (edit, field) in cases {
            for kind in [DocKind::Invoice, DocKind::Delivery] {
                let mut bad = doc(kind);
                edit(&mut bad);
                let bad = auth_doc(bad);
                let r = match kind {
                    DocKind::Invoice => three_way_match(&o, &bad, &del, PAYABLE),
                    DocKind::Delivery => three_way_match(&o, &inv, &bad, PAYABLE),
                };
                assert!(r.unwrap_err().iter().any(|m| m.field == field), "{field}");
            }
        }
        let mut short = doc(DocKind::Delivery);
        short.lines[0].quantity = 9;
        assert_eq!(
            three_way_match(&o, &inv, &auth_doc(short), PAYABLE).unwrap_err(),
            vec![Mismatch {
                field: "quantity",
                sku: Some("bolt".into()),
                order: "10".into(),
                invoice: "10".into(),
                delivery: "9".into(),
            }]
        );
    }

    #[test]
    fn b2b_07_unauthenticated_swapped_repeated_or_unaccepted_documents_never_release() {
        let o = accepted_order();
        let inv = auth_doc(doc(DocKind::Invoice));
        let del = auth_doc(doc(DocKind::Delivery));
        let sig = key(1).sign(&doc(DocKind::Invoice).digest()).to_bytes();
        assert!(doc(DocKind::Delivery)
            .authenticate(&key(1).verifying_key(), &sig)
            .is_none());
        assert!(doc(DocKind::Invoice)
            .authenticate(&key(2).verifying_key(), &sig)
            .is_none());
        assert!(three_way_match(&o, &del, &inv, PAYABLE).is_err());

        let mut twice = doc(DocKind::Invoice);
        twice.lines.push(line("bolt", 10, 5_000_000));
        assert!(three_way_match(&o, &auth_doc(twice), &del, PAYABLE).is_err());
        let mut price = doc(DocKind::Invoice);
        price.lines[0].unit_price += 1;
        let m = three_way_match(&o, &auth_doc(price), &del, PAYABLE).unwrap_err();
        assert!(m.iter().any(|m| m.field == "unitPrice"));
        assert!(m.iter().any(|m| m.field == "total"));
        let mut huge = doc(DocKind::Invoice);
        huge.lines[0].unit_price = u128::MAX;
        assert!(three_way_match(&o, &auth_doc(huge), &del, PAYABLE).is_err());
        assert_eq!(
            three_way_match(&o, &inv, &del, PAYABLE + 1).unwrap_err()[0].field,
            "total"
        );

        let undecided = Order::new(terms(), key(1).verifying_key());
        assert_eq!(
            three_way_match(&undecided, &inv, &del, PAYABLE).unwrap_err()[0].field,
            "orderAcceptance"
        );
    }

    const U: u128 = 1_000_000;

    #[test]
    fn b2b_08_last_milestone_cannot_grow_past_the_face() {
        let mut p =
            MilestonePlan::new(100 * U, &[("a", 30 * U), ("b", 30 * U), ("c", 40 * U)]).unwrap();
        assert_eq!((p.remainder(), p.due(), p.revision()), (0, 100 * U, 1));
        let before = p.clone();
        for last in [41 * U, 40 * U + 1, u128::MAX] {
            assert_eq!(
                p.amend(1, 100 * U, &[("a", 30 * U), ("b", 30 * U), ("c", last)]),
                Err(MilestoneError::Overpayment)
            );
        }
        assert_eq!(p, before, "a refused amendment changes nothing");
        p.amend(1, 100 * U, &[("a", 30 * U), ("b", 30 * U), ("c", 39 * U)])
            .unwrap();
        assert_eq!(p.remainder(), U);
        assert_eq!(
            p.amend(1, 100 * U, &[("a", 30 * U)]),
            Err(MilestoneError::StaleRevision)
        );
        assert_eq!(
            MilestonePlan::new(100, &[("a", 50), ("a", 50)]),
            Err(MilestoneError::DuplicateMilestone)
        );
        assert_eq!(
            MilestonePlan::new(100, &[("a", 0)]),
            Err(MilestoneError::InvalidAmount)
        );
    }

    #[test]
    fn b2b_08_accepted_installments_survive_amendment_and_never_overpay() {
        let mut p = MilestonePlan::new(100, &[("a", 30), ("b", 30), ("c", 40)]).unwrap();
        p.accept(1, "a", 30).unwrap();
        assert_eq!(p.accept(1, "b", 1), Err(MilestoneError::StaleRevision));
        assert_eq!(p.accept(2, "a", 1), Err(MilestoneError::Overpayment));
        assert_eq!(p.accept(2, "b", 31), Err(MilestoneError::Overpayment));
        assert_eq!(p.accept(2, "z", 1), Err(MilestoneError::UnknownMilestone));
        for items in [&[("a", 29), ("b", 71)][..], &[("b", 60), ("c", 40)]] {
            assert_eq!(
                p.amend(2, 100, items),
                Err(MilestoneError::AcceptedInstallment)
            );
        }
        assert_eq!(
            p.amend(2, 29, &[("a", 30)]),
            Err(MilestoneError::Overpayment)
        );
        p.amend(2, 90, &[("a", 30), ("b", 60)]).unwrap();
        assert_eq!(p.items()[0].accepted, 30);
        assert_eq!(p.due(), 60);
    }

    fn sources() -> (crate::b07::SourceRegistry, crate::b07::AttestorSet) {
        let mut reg = crate::b07::SourceRegistry::default();
        let mut set = crate::b07::AttestorSet::default();
        // lab-c is registered but never enrolled; lab-b2 is a second key of operator B.
        for (n, (src, op)) in [
            ("lab-a", Some("A")),
            ("lab-b", Some("B")),
            ("lab-b2", Some("B")),
            ("lab-d", Some("D")),
            ("lab-c", None),
        ]
        .into_iter()
        .enumerate()
        {
            reg.register_source(src, &[]);
            reg.register_key(src, "k", key(10 + n as u8).verifying_key(), 0)
                .unwrap();
            if let Some(op) = op {
                set.enroll(&attestor_id(src, "k"), op);
            }
        }
        (reg, set)
    }

    fn verdict(id: &str, src: &str, seed: u8, rev: u32, pass: bool) -> SignedVerdict {
        SignedVerdict {
            evidence_id: id.into(),
            source: src.into(),
            key_id: "k".into(),
            pass,
            signed_at: 50,
            signature: key(seed)
                .sign(&verdict_message("ob-1", "m-1", rev, pass))
                .to_bytes(),
        }
    }

    #[test]
    fn b2b_09_two_independent_eligible_sources_are_required() {
        use crate::b07::RegistryError;
        assert!(MilestoneEvidence::new("ob-1", "m-1", 1, 1).is_none());
        let (mut reg, set) = sources();
        let mut m = MilestoneEvidence::new("ob-1", "m-1", 1, 2).unwrap();
        assert_eq!(m.gate(&reg, &set), EvidenceGate::Pending { votes: 0 });
        assert_eq!(
            m.submit(&mut reg, &set, &verdict("e0", "lab-c", 14, 1, true), 60),
            Err(VerdictError::NotEligible)
        );
        assert_eq!(
            m.submit(&mut reg, &set, &verdict("e0", "lab-a", 10, 2, true), 60),
            Err(VerdictError::Registry(RegistryError::BadSignature)),
            "a verdict for another revision does not count"
        );
        m.submit(&mut reg, &set, &verdict("e1", "lab-b", 11, 1, true), 60)
            .unwrap();
        m.submit(&mut reg, &set, &verdict("e2", "lab-b2", 12, 1, true), 60)
            .unwrap();
        assert_eq!(m.gate(&reg, &set), EvidenceGate::Pending { votes: 1 });
        m.submit(&mut reg, &set, &verdict("e3", "lab-a", 10, 1, true), 60)
            .unwrap();
        assert_eq!(m.gate(&reg, &set), EvidenceGate::Satisfied);
        reg.revoke("lab-a", "k", 40).unwrap();
        assert_eq!(m.gate(&reg, &set), EvidenceGate::UnderReview);
    }

    #[test]
    fn b2b_09_contradiction_is_a_dispute_even_above_the_threshold() {
        let (mut reg, set) = sources();
        let mut m = MilestoneEvidence::new("ob-1", "m-1", 1, 2).unwrap();
        m.submit(&mut reg, &set, &verdict("e1", "lab-d", 13, 1, false), 60)
            .unwrap();
        assert_eq!(m.gate(&reg, &set), EvidenceGate::NotMet);
        m.submit(&mut reg, &set, &verdict("e2", "lab-a", 10, 1, true), 60)
            .unwrap();
        m.submit(&mut reg, &set, &verdict("e3", "lab-b", 11, 1, true), 60)
            .unwrap();
        assert_eq!(m.gate(&reg, &set), EvidenceGate::Dispute);
    }

    fn csv(rows: &[(&str, &str)]) -> String {
        let mut s = CSV_HEADER.join(",");
        for (number, amount) in rows {
            s += &format!(
                "\r\nsup-1,{number},USDC,7,{amount},2027-01-31T00:00:00Z,file-1,0x{}",
                "a".repeat(64)
            );
        }
        s
    }

    fn all_new(_: &orbitra_rail_common::CreateInvoiceInput) -> Result<Placement, &'static str> {
        Ok(Placement::New)
    }

    fn reasons(b: &Batch) -> Vec<(usize, &'static str)> {
        b.results.iter().map(|r| (r.row, r.reason)).collect()
    }

    #[test]
    fn b2b_10_dry_run_numbers_each_row_and_a_changed_row_makes_the_approval_stale() {
        let file = csv(&[("INV-1", "100"), ("INV-2", "1.5"), ("\"inv 1\"", "100")]);
        let b = dry_run("org", "t", &file, all_new).unwrap();
        assert_eq!(
            reasons(&b),
            [(1, "WOULD_CREATE"), (2, "INVALID_AMOUNT"), (3, "DUPLICATE")]
        );
        assert_eq!(b.accepted.len(), 1);

        let edited = csv(&[("INV-1", "101"), ("INV-2", "1.5"), ("\"inv 1\"", "101")]);
        assert_eq!(
            confirm("org", "t", &edited, &b.digest, all_new).unwrap_err(),
            BatchError::StaleDigest
        );
        assert_eq!(
            confirm("other-org", "t", &file, &b.digest, all_new).unwrap_err(),
            BatchError::StaleDigest
        );
        // The row was valid at approval but another path stored it before confirmation.
        assert_eq!(
            confirm("org", "t", &file, &b.digest, |_| Ok(Placement::Duplicate)).unwrap_err(),
            BatchError::StaleDigest
        );
        let done = confirm("org", "t", &file, &b.digest, all_new).unwrap();
        assert_eq!(
            reasons(&done),
            [(1, "CREATED"), (2, "INVALID_AMOUNT"), (3, "DUPLICATE")]
        );
        assert_eq!(done.accepted[0].amount, "100");
    }

    #[test]
    fn b2b_10_conflicts_placement_errors_and_malformed_files_are_refused() {
        let b = dry_run(
            "o",
            "t",
            &csv(&[("INV-1", "100"), ("INV1", "101"), ("INV-3", "0")]),
            all_new,
        )
        .unwrap();
        assert_eq!(
            reasons(&b),
            [
                (1, "WOULD_CREATE"),
                (2, "DUPLICATE_CONFLICT"),
                (3, "INVALID_AMOUNT")
            ]
        );
        let b = dry_run("o", "t", &csv(&[("INV-1", "100")]), |_| {
            Err("SUPPLIER_SUSPENDED")
        })
        .unwrap();
        assert_eq!(reasons(&b), [(1, "SUPPLIER_SUSPENDED")]);
        assert!(b.accepted.is_empty());

        let run = |s: &str| dry_run("o", "t", s, all_new).map(|b| b.results[0].reason);
        assert_eq!(run(""), Err(BatchError::WrongHeader));
        assert_eq!(run("a,b\n1,2"), Err(BatchError::WrongHeader));
        assert_eq!(run(&csv(&[])), Err(BatchError::RowCount));
        assert_eq!(
            run(&csv(&[("\"INV-1", "1")])),
            Err(BatchError::MalformedCsv)
        );
        assert_eq!(
            run(&csv(&[("\"INV\"-1", "1")])),
            Err(BatchError::MalformedCsv)
        );
        assert_eq!(
            run(&csv(&[("INV-1", "1,000")])),
            Ok("WRONG_COLUMN_COUNT"),
            "an unquoted thousands separator never shifts cells"
        );
        assert_eq!(
            run(&csv(&vec![("INV-1", "1"); 501])),
            Err(BatchError::RowCount)
        );
    }

    #[test]
    fn b2b_13_cancel_before_handoff_releases_capacity_exactly_once() {
        let mut cap = Capacity {
            available: 10,
            held: 0,
        };
        let mut p = Payment::reserve(&mut cap, 6).unwrap();
        let reserved = Capacity {
            available: 4,
            held: 6,
        };
        assert_eq!(cap, reserved);
        assert_eq!(
            Payment::reserve(&mut cap, 5).unwrap_err(),
            PaymentError::InsufficientCapacity
        );
        assert_eq!(p.cancel(&mut cap, None), Err(PaymentError::NoProof));
        assert_eq!(cap, reserved);
        let proof = Some(UnusedProof::NeverHandedOff);
        p.cancel(&mut cap, proof).unwrap();
        let free = Capacity {
            available: 10,
            held: 0,
        };
        assert_eq!(cap, free);
        assert_eq!(
            p.cancel(&mut cap, proof),
            Err(PaymentError::AlreadyReleased)
        );
        assert_eq!(cap, free);
        assert_eq!(p.hand_off(), Err(PaymentError::WrongStage));
    }

    #[test]
    fn b2b_13_after_handoff_only_a_finalized_failure_releases() {
        let mut cap = Capacity {
            available: 10,
            held: 0,
        };
        let mut p = Payment::reserve(&mut cap, 6).unwrap();
        p.hand_off().unwrap();
        for proof in [None, Some(UnusedProof::NeverHandedOff)] {
            assert_eq!(p.cancel(&mut cap, proof), Err(PaymentError::NoProof));
        }
        assert_eq!(cap.held, 6);
        p.cancel(&mut cap, Some(UnusedProof::FinalizedFailure))
            .unwrap();
        assert_eq!(cap.available, 10);
    }

    #[test]
    fn b2b_13_dispute_after_dispatch_holds_finance_and_keeps_beneficiary_rights() {
        let mut cap = Capacity {
            available: 10,
            held: 0,
        };
        let mut p = Payment::reserve(&mut cap, 6).unwrap();
        p.dispute("maker").unwrap();
        assert_eq!(p.hand_off(), Err(PaymentError::DisputeOpen));
        p.resolve_dispute("investigator").unwrap();
        p.hand_off().unwrap();
        p.debit_finalized(&mut cap).unwrap();
        assert_eq!((cap.available, cap.held), (4, 0));
        p.dispute("finance").unwrap();
        assert_eq!(
            p.cancel(&mut cap, Some(UnusedProof::FinalizedFailure)),
            Err(PaymentError::Irreversible)
        );
        p.funded().unwrap();
        p.beneficiary_settles().unwrap();
        assert_eq!(p.finance_may_accept(), Err(PaymentError::DisputeOpen));
        assert_eq!(
            p.resolve_dispute("finance"),
            Err(PaymentError::DutyConflict)
        );
        p.resolve_dispute("investigator").unwrap();
        assert_eq!(p.finance_may_accept(), Ok(()));
        assert_eq!((cap.available, cap.held), (4, 0));
        assert!(Stage::InFlight.explain().contains("cannot be cancelled"));
        assert!(Stage::Funded.explain().contains("beneficiary"));
    }

    #[test]
    fn b2b_14_each_deadline_is_open_one_second_before_and_closed_exactly_at_it() {
        let d = Deadlines::new(1_000, 2_000, 3_000).unwrap();
        for (step, at) in [
            (Step::Acceptance, 1_000),
            (Step::Evidence, 2_000),
            (Step::Execution, 3_000),
        ] {
            assert!(d.open(step, at - 1), "{step:?} one second before");
            assert!(!d.open(step, at), "{step:?} exactly at");
        }
        assert!(
            d.open(Step::Execution, 2_000),
            "one deadline does not close another"
        );
        assert_eq!(Deadlines::new(1_000, 1_000, 3_000), None);
        assert_eq!(Deadlines::new(1_000, 3_000, 2_000), None);
    }

    #[test]
    fn b2b_14_recovery_opens_at_the_boundary_and_no_deadline_ends_a_funded_right() {
        use BeneficiaryRight as R;
        let funded = 2_999;
        let opens = funded + RECLAIM_DELAY_SECS;
        let at = |now| beneficiary_right(Some(funded), false, false, now);
        assert_eq!(at(opens - 1), R::Execute);
        assert_eq!(at(opens), R::ExecuteOrReclaim);
        let d = Deadlines::new(1_000, 2_000, 3_000).unwrap();
        assert!(!d.open(Step::Execution, 3_000));
        assert_eq!(at(3_000), R::Execute, "the execution deadline passed");
        assert_eq!(at(u64::MAX), R::ExecuteOrReclaim);
        assert_eq!(
            beneficiary_right(Some(funded), false, true, funded),
            R::ExecuteOrReclaim
        );
        assert_eq!(beneficiary_right(Some(funded), true, false, opens), R::None);
        assert_eq!(beneficiary_right(None, false, true, u64::MAX), R::None);
        assert_eq!(
            beneficiary_right(Some(u64::MAX), false, false, u64::MAX),
            R::Execute
        );
    }
}

// ---- R4 enterprise rules (T-B2B11, 12, 16, T-REL14) ----
mod ent_c04 {
    use crate::c04::*;

    fn facts() -> CycleFacts {
        CycleFacts {
            supplier_active: Some(true),
            verified_payee_version: Some(3),
            available: Some(500),
            approval_threshold: Some(2),
            eligible_approvers: ["ann", "bob", "maker"].map(String::from).into(),
        }
    }

    fn schedule() -> Recurring {
        let terms = Template {
            supplier_id: "sup-1".into(),
            payee_version: 3,
            asset: "USDC".into(),
            amount: 500,
            maker: "maker".into(),
        };
        Recurring::new("rec-1", terms, vec![1_000, 2_000, 3_000, 4_000, 5_000]).unwrap()
    }

    fn proposed(c: Cycle) -> Proposal {
        match c {
            Cycle::Proposed(p) => p,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn b2b_11_one_proposal_per_period_then_skip_then_stop() {
        let mut r = schedule();
        assert_eq!(r.tick(999, &facts()), Ok(Cycle::NothingDue));
        let first = proposed(r.tick(1_000, &facts()).unwrap());
        for now in [1_000, 1_001, 1_999] {
            assert_eq!(r.tick(now, &facts()), Ok(Cycle::NothingDue));
        }
        assert_eq!(r.skip_next(1_500), Ok(2_000));
        assert_eq!(r.skip_next(1_500), Err(SkipError::AlreadySkipped));
        assert_eq!(r.tick(2_000, &facts()), Ok(Cycle::Skipped { due: 2_000 }));
        assert_eq!(r.tick(2_500, &facts()), Ok(Cycle::NothingDue));
        let third = proposed(r.tick(3_000, &facts()).unwrap());
        assert_ne!(first.id, third.id);
        assert_eq!((third.due, third.missed_periods), (3_000, 0));
        r.stop();
        assert_eq!(r.tick(4_000, &facts()), Ok(Cycle::Stopped));
        assert_eq!(r.skip_next(4_000), Err(SkipError::Stopped));
    }

    #[test]
    fn b2b_11_supplier_funding_and_quorum_are_read_again_each_period() {
        let mut r = schedule();
        proposed(r.tick(1_000, &facts()).unwrap());
        type Edit = fn(&mut CycleFacts);
        let cases: [(Edit, CycleRefusal); 9] = [
            (
                |f| f.supplier_active = Some(false),
                CycleRefusal::SupplierNotActive,
            ),
            (
                |f| f.supplier_active = None,
                CycleRefusal::SupplierNotActive,
            ),
            (
                |f| f.verified_payee_version = Some(4),
                CycleRefusal::PayeeChanged,
            ),
            (
                |f| f.verified_payee_version = None,
                CycleRefusal::PayeeChanged,
            ),
            (
                |f| f.available = Some(499),
                CycleRefusal::InsufficientFunding,
            ),
            (|f| f.available = None, CycleRefusal::InsufficientFunding),
            (
                |f| f.approval_threshold = Some(3),
                CycleRefusal::QuorumUnreachable,
            ),
            (
                |f| f.approval_threshold = Some(0),
                CycleRefusal::QuorumUnreachable,
            ),
            (
                |f| f.approval_threshold = None,
                CycleRefusal::QuorumUnreachable,
            ),
        ];
        for (edit, want) in cases {
            let mut f = facts();
            edit(&mut f);
            assert_eq!(r.tick(2_000, &f), Err(want));
        }
        let p = proposed(r.tick(2_000, &facts()).unwrap());
        assert_eq!(p.due, 2_000, "a refusal does not use up the period");
    }

    #[test]
    fn b2b_11_missed_periods_are_reported_and_never_proposed_later() {
        let mut r = schedule();
        let p = proposed(r.tick(4_500, &facts()).unwrap());
        assert_eq!((p.due, p.missed_periods), (4_000, 3));
        assert_eq!(r.tick(4_999, &facts()), Ok(Cycle::NothingDue));
        proposed(r.tick(5_000, &facts()).unwrap());
        assert_eq!(r.skip_next(5_000), Err(SkipError::NoPeriodLeft));
        let t = proposed(schedule().tick(1_000, &facts()).unwrap()).terms;
        assert!(Recurring::new("x", t.clone(), vec![2, 2]).is_none());
        assert!(Recurring::new("x", t, vec![]).is_none());
    }

    fn pay(id: &str, gross: u128, deductions: u128) -> PayRow {
        PayRow {
            employee_id: id.into(),
            gross,
            deductions,
            net: gross - deductions,
        }
    }

    fn run() -> PayrollRun {
        PayrollRun::new(vec![
            pay("emp-ann", 7_301, 301),
            pay("emp-bob", 5_102, 102),
            pay("emp-cyd", 9_403, 403),
        ])
        .unwrap()
    }

    #[test]
    fn b2b_12_employee_reads_only_their_own_payslip() {
        let r = run();
        let ann = Viewer::Employee {
            employee_id: "emp-ann",
        };
        assert_eq!(r.payslip(&ann, "emp-ann").unwrap().net, 7_000);
        for other in ["emp-bob", "emp-none", ""] {
            assert_eq!(r.payslip(&ann, other), Err(PayrollRefused));
        }
        assert_eq!(r.summary(&ann), Err(PayrollRefused));
        assert_eq!(r.export(&ann), Err(PayrollRefused));
        let gone = Viewer::Employee {
            employee_id: "emp-none",
        };
        assert_eq!(r.payslip(&gone, "emp-none"), Err(PayrollRefused));
    }

    #[test]
    fn b2b_12_administrator_total_equals_permitted_rows_and_export_needs_its_own_right() {
        let r = run();
        let permitted = ["emp-ann", "emp-cyd"].map(String::from).into();
        let admin = |may_export| Viewer::Administrator {
            permitted: &permitted,
            may_export,
        };
        let s = r.summary(&admin(false)).unwrap();
        assert_eq!(
            (s.employees, s.gross, s.deductions, s.net),
            (2, 16_704, 704, 16_000)
        );
        assert!(s.reconciles(16_000) && !s.reconciles(15_999));
        assert_eq!(r.payslip(&admin(true), "emp-ann"), Err(PayrollRefused));
        assert_eq!(r.export(&admin(false)), Err(PayrollRefused));
        let rows = r.export(&admin(true)).unwrap();
        assert_eq!(rows.iter().map(|r| r.net).sum::<u128>(), s.net);
        assert!(rows.iter().all(|r| r.employee_id != "emp-bob"));
        let none = Default::default();
        let empty = Viewer::Administrator {
            permitted: &none,
            may_export: true,
        };
        assert_eq!(r.summary(&empty), Err(PayrollRefused));
    }

    #[test]
    fn b2b_12_debug_and_errors_carry_no_name_or_amount() {
        let r = run();
        let permitted = ["emp-ann"].map(String::from).into();
        let admin = Viewer::Administrator {
            permitted: &permitted,
            may_export: true,
        };
        let mut bad = pay("emp-dee", 6_004, 4);
        bad.net += 1;
        let twice = PayrollRun::new(vec![pay("emp-dee", 6_004, 4), pay("emp-dee", 6_004, 4)]);
        let huge = PayrollRun::new(vec![pay("a", u128::MAX, 0), pay("b", 1, 0)]);
        assert_eq!(huge.as_ref().unwrap_err(), &PayrollInvalid::TotalOverflow);
        let bad = PayrollRun::new(vec![bad]);
        assert_eq!(bad.as_ref().unwrap_err(), &PayrollInvalid::BadRow(1));
        assert_eq!(
            twice.as_ref().unwrap_err(),
            &PayrollInvalid::DuplicateEmployee(2)
        );
        let out = format!(
            "{r:?}{:?}{:?}{:?}{bad:?}{twice:?}{huge:?}",
            r.summary(&admin),
            r.export(&admin),
            r.payslip(&admin, "emp-bob")
        );
        for secret in ["emp", "7301", "7000", "6004", "6000", "340282"] {
            assert!(!out.contains(secret), "{secret} in {out}");
        }
    }

    fn erp_key(seed: u8) -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[seed; 32])
    }

    fn inbox() -> ErpInbox {
        let mut i = ErpInbox::new("org-1");
        i.connect("sap", erp_key(21).verifying_key());
        i.connect("odoo", erp_key(22).verifying_key());
        i
    }

    fn sign_import(seed: u8, org: &str, conn: &str, ext: &str, body: &[u8]) -> [u8; 64] {
        use ed25519_dalek::Signer;
        erp_key(seed)
            .sign(&import_message(org, conn, ext, body))
            .to_bytes()
    }

    #[test]
    fn b2b_16_identical_replay_returns_the_first_obligation_and_a_changed_body_conflicts() {
        let mut i = inbox();
        let (a, b) = (b"{\"amount\":\"100\"}", b"{\"amount\":\"101\"}");
        let sa = sign_import(21, "org-1", "sap", "E-1", a);
        let first = i.import("sap", "E-1", a, &sa, |_| Ok("ob-1".into()));
        assert_eq!(first, Ok(Imported::Created("ob-1".into())));
        let again = i.import("sap", "E-1", a, &sa, |_| panic!("created twice"));
        assert_eq!(again, Ok(Imported::Existing("ob-1".into())));
        let sb = sign_import(21, "org-1", "sap", "E-1", b);
        let changed = i.import("sap", "E-1", b, &sb, |_| panic!("created twice"));
        assert_eq!(changed, Err(ErpError::Conflict));
        assert_eq!(
            i.view("sap", "E-1").unwrap().obligation_id.as_deref(),
            Some("ob-1")
        );

        let never = |_: &[u8]| -> Result<String, &'static str> { panic!("unauthenticated") };
        for (conn, ext, body, sig) in [
            ("sap", "E-2", &a[..], sa),
            ("sap", "E-1", &b[..], sa),
            ("odoo", "E-1", &a[..], sa),
            (
                "sap",
                "E-1",
                &a[..],
                sign_import(21, "org-2", "sap", "E-1", a),
            ),
            (
                "sap",
                "E-1",
                &a[..],
                sign_import(22, "org-1", "sap", "E-1", a),
            ),
        ] {
            assert_eq!(
                i.import(conn, ext, body, &sig, never),
                Err(ErpError::BadSignature)
            );
        }
        assert_eq!(
            i.import("other", "E-1", a, &sa, never),
            Err(ErpError::UnknownConnection)
        );
        // A refused create stores nothing, so the ERP can send the same ID again.
        let s3 = sign_import(21, "org-1", "sap", "E-3", a);
        assert_eq!(
            i.import("sap", "E-3", a, &s3, |_| Err("SUPPLIER_SUSPENDED")),
            Err(ErpError::Refused("SUPPLIER_SUSPENDED"))
        );
        assert_eq!(
            i.import("sap", "E-3", a, &s3, |_| Ok("ob-3".into())),
            Ok(Imported::Created("ob-3".into()))
        );
    }

    #[test]
    fn b2b_16_events_in_any_order_reach_the_same_view_and_a_gap_holds() {
        use ed25519_dalek::Signer;
        use ErpStatus::{OnHold, Posted};
        let send = |i: &mut ErpInbox, seq, st| {
            let m = event_message("org-1", "sap", "E-1", seq, st);
            i.event("sap", "E-1", seq, st, &erp_key(21).sign(&m).to_bytes())
        };
        let facts = [(1, Posted), (2, OnHold), (3, Posted)];
        let orders = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        for order in orders {
            let mut i = inbox();
            for n in order {
                send(&mut i, facts[n].0, facts[n].1).unwrap();
                send(&mut i, facts[n].0, facts[n].1).unwrap();
            }
            let v = i.view("sap", "E-1").unwrap();
            assert_eq!((v.applied_seq, v.status), (3, Some(Posted)));
            assert!(!v.gap && !v.holds_payment);
        }
        let mut i = inbox();
        assert_eq!(i.view("sap", "E-1"), None);
        send(&mut i, 3, Posted).unwrap();
        let v = i.view("sap", "E-1").unwrap();
        assert_eq!((v.applied_seq, v.status, v.obligation_id), (0, None, None));
        assert!(v.gap && v.holds_payment);
        send(&mut i, 1, Posted).unwrap();
        send(&mut i, 2, OnHold).unwrap();
        assert_eq!(send(&mut i, 2, Posted), Err(ErpError::Conflict));
        let v = i.view("sap", "E-1").unwrap();
        assert!(!v.gap && v.holds_payment, "contradiction holds");
        assert_eq!(send(&mut i, 0, Posted), Err(ErpError::Conflict));
        assert_eq!(
            i.event("sap", "E-1", 4, Posted, &[0; 64]),
            Err(ErpError::BadSignature)
        );
    }

    const SECRET: [u8; 32] = [7; 32];
    const CHALLENGE: [u8; 32] = [9; 32];
    const DELIVERY: &str = "00000000-0000-4000-8000-0000000c0401";

    fn endpoint() -> Endpoint {
        Endpoint::register(
            "https://hooks.example.com/in?t=tok",
            SECRET,
            CHALLENGE,
            1_000,
        )
        .unwrap()
    }

    fn ips(list: &[&str]) -> Vec<std::net::IpAddr> {
        list.iter().map(|s| s.parse().unwrap()).collect()
    }

    #[test]
    fn rel_14_no_target_until_the_endpoint_proves_ownership_before_expiry() {
        let good = ips(&["93.184.215.14"]);
        let answer = ownership_answer(&SECRET, &CHALLENGE);
        let mut e = endpoint();
        assert_eq!(e.target(&good), Err(WebhookError::OwnershipNotProven));
        let echo = crate::auth::hex_lower(&CHALLENGE);
        for (status, body) in [
            (200, echo.as_str()),
            (200, ""),
            (302, &answer),
            (500, &answer),
        ] {
            assert_eq!(
                e.verify_ownership(status, body, 1_001),
                Err(WebhookError::OwnershipNotProven)
            );
        }
        assert_eq!(
            e.verify_ownership(200, &answer, 1_000 + CHALLENGE_TTL_SECS),
            Err(WebhookError::ChallengeExpired)
        );
        assert!(e.target(&good).is_err());
        e.verify_ownership(200, &answer, 999 + CHALLENGE_TTL_SECS)
            .unwrap();
        let (url, host, addr) = e.target(&good).unwrap();
        assert_eq!(url, "https://hooks.example.com/in?t=tok");
        assert_eq!(host, "hooks.example.com");
        assert_eq!(addr.to_string(), "93.184.215.14:443");
        let shown = format!("{e:?}");
        assert!(!shown.contains("tok") && !shown.contains('7'), "{shown}");
    }

    #[test]
    fn rel_14_private_local_metadata_and_mapped_targets_are_refused() {
        for url in [
            "http://hooks.example.com/",
            "https://hooks.example.com:8443/",
            "https://user:pw@hooks.example.com/",
            "https://hooks.example.com/#x",
            "https://127.0.0.1/",
            "https://2130706433/",
            "https://0x7f.1/",
            "https://0177.0.0.1/",
            "https://[::1]/",
            "https://93.184.215.14/",
            "ftp://hooks.example.com/",
            "not a url",
        ] {
            assert_eq!(
                Endpoint::register(url, SECRET, CHALLENGE, 0).unwrap_err(),
                WebhookError::InvalidUrl,
                "{url}"
            );
        }
        for ip in [
            "0.0.0.0",
            "10.0.0.1",
            "100.64.0.1",
            "100.100.100.200",
            "127.0.0.1",
            "127.255.255.254",
            "168.63.129.16",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.192",
            "192.0.2.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
            "::ffff:93.184.215.14",
            "::127.0.0.1",
            "64:ff9b::a9fe:a9fe",
            "fe80::1",
            "fc00::1",
            "fd00:ec2::254",
            "fec0::1",
            "ff02::1",
            "2001::1",
            "2001:db8::1",
            "2002:7f00:1::",
        ] {
            assert_eq!(
                pin(&ips(&[ip])),
                Err(WebhookError::ForbiddenAddress),
                "{ip}"
            );
        }
        for ip in [
            "93.184.215.14",
            "172.32.0.1",
            "100.128.0.1",
            "2606:4700::1111",
        ] {
            assert!(pin(&ips(&[ip])).is_ok(), "{ip}");
        }
        assert_eq!(pin(&[]), Err(WebhookError::ForbiddenAddress));
        assert_eq!(
            pin(&ips(&["93.184.215.14", "10.0.0.1"])),
            Err(WebhookError::ForbiddenAddress),
            "one private answer refuses the whole set"
        );
    }

    /// Loopback only. The name does not exist in DNS, so a hit proves the pinned address was used.
    #[tokio::test]
    async fn rel_14_client_uses_the_pinned_address_and_follows_no_redirect() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = hits.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let _ = s
                    .write_all(b"HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
            }
        });
        let status = pinned_client("hooks.invalid", addr)
            .unwrap()
            .get(format!("http://hooks.invalid:{}/", addr.port()))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16();
        assert_eq!(status, 302);
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        let mut d = Delivery::new(0);
        d.record(0, Some(status));
        assert_eq!(d.state(), DeliveryState::Pending { next_at: 60 });
    }

    #[test]
    fn rel_14_replayed_stale_and_altered_signatures_are_refused() {
        let e = endpoint();
        let t = 10_000;
        let sig = e.sign(DELIVERY, t, b"{}");
        let mut g = ReplayGuard::default();
        let mut check =
            |ts, body: &[u8], sig: &str, now| g.check(&SECRET, DELIVERY, ts, body, sig, now);
        assert_eq!(check(t, b"{ }", &sig, t), Err(WebhookError::BadSignature));
        assert_eq!(
            check(t + 1, b"{}", &sig, t),
            Err(WebhookError::BadSignature)
        );
        for now in [t + SIGNATURE_TOLERANCE_SECS, t - SIGNATURE_TOLERANCE_SECS] {
            assert_eq!(
                check(t, b"{}", &sig, now),
                Err(WebhookError::StaleTimestamp)
            );
        }
        let last = t + SIGNATURE_TOLERANCE_SECS - 1;
        assert_eq!(check(t, b"{}", &sig, last), Ok(Receipt::Fresh));
        assert_eq!(check(t, b"{}", &sig, last), Err(WebhookError::Replayed));
        assert_eq!(
            check(t, b"{}", &sig, last + 1),
            Err(WebhookError::StaleTimestamp)
        );
        let retry = e.sign(DELIVERY, last, b"{}");
        assert_eq!(
            check(last, b"{}", &retry, last),
            Ok(Receipt::AlreadyProcessed)
        );
        assert_eq!(
            g.check(&SECRET, "a.1", t, b"{}", &e.sign("a.1", t, b"{}"), t),
            Err(WebhookError::MalformedId)
        );
        assert_eq!(
            g.check(&[8; 32], DELIVERY, t, b"{}", &sig, t),
            Err(WebhookError::BadSignature)
        );
    }

    #[test]
    fn rel_14_thirty_day_retry_policy_on_a_simulated_clock() {
        let start = 1_000_000;
        let end = start + RETRY_WINDOW_SECS;
        let mut d = Delivery::new(start);
        let mut at = Vec::new();
        // One poll per simulated minute, two days past the window.
        for now in (start..end + 2 * 86_400).step_by(60) {
            if d.due(now) {
                at.push(now - start);
                d.record(now, Some(503));
            }
        }
        assert_eq!(d.state(), DeliveryState::DeadLetter);
        assert_eq!(at[..7], [0, 60, 360, 2_160, 9_360, 30_960, 74_160]);
        assert!(at[6..].windows(2).all(|w| w[1] - w[0] == 86_400));
        assert_eq!(at.len(), 36);
        assert_eq!(d.attempts(), 36);
        let last = at[35];
        assert!(last < RETRY_WINDOW_SECS && last + 86_400 >= RETRY_WINDOW_SECS);

        let mut late = Delivery::new(start);
        late.record(start, None);
        assert!(late.clone().due(end - 1));
        assert!(!late.due(end));
        assert_eq!(late.state(), DeliveryState::DeadLetter);

        let mut ok = Delivery::new(start);
        ok.record(start, None);
        assert!(!ok.due(start + 59) && ok.due(start + 60));
        ok.record(start + 60, Some(204));
        ok.record(start + 61, Some(500));
        assert_eq!(ok.state(), DeliveryState::Delivered);
        assert!(!ok.due(end - 1));
    }
}
