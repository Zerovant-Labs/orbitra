use super::router_with_backend;
use crate::auth::{sign_local_challenge, AuthState, CSRF_HEADER, SESSION_COOKIE_NAME};
use crate::health::{
    evaluate_ready, render_metrics, resume_checkpoint, CheckpointResumeInput, ReadinessInput,
};
use crate::reports::{
    format_csv_export, format_jsonl_export, redact_sensitive, sanitize_report_error,
};
use crate::treasury::{
    AppState, AuditRow, BackendState, LedgerRow, TreasuryRow, STELLAR_USDC_ASSET_ID,
};
use axum::body::to_bytes;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Json, Router};
use orbitra_rail_common::{
    AuditEvent, Bucket, Challenge, ChallengeRequest, Health, Identity, LedgerEntry, ProofKind,
    Report, Role, Treasury, User, Verify,
};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ORG_A: &str = "00000000-0000-4000-8000-0000000000a1";
const ORG_B: &str = "00000000-0000-4000-8000-0000000000b1";
const TREASURY_A: &str = "00000000-0000-4000-8000-0000000000c1";
const CONTRACT_A: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM";

const USER_AUDITOR_A: &str = "00000000-0000-4000-8000-000000000104";
const USER_AGENT_A: &str = "00000000-0000-4000-8000-000000000103";
const USER_ADMIN_B: &str = "00000000-0000-4000-8000-000000000201";

const WALLET_AUDITOR_A: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAIAQDN56";
const WALLET_AGENT_A: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAPAQB4UP";
const WALLET_ADMIN_B: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAUAQCJZ3";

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
}

struct ClientSession {
    cookie: String,
    csrf: String,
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
    let ch = Json::<Challenge>::from_bytes(&ch_resp.body)
        .expect("decode challenge")
        .0;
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
        .expect("set-cookie")
        .split(';')
        .next()
        .expect("cookie kv")
        .to_owned();
    let csrf = v_resp.header(CSRF_HEADER).expect("csrf header").to_owned();
    let _identity = Json::<Identity>::from_bytes(&v_resp.body).expect("identity json");
    assert!(cookie.contains(SESSION_COOKIE_NAME));
    ClientSession { cookie, csrf }
}

fn push_ledger_and_audit(backend: &BackendState, idx: usize, actor: &str) {
    let mut store = backend.store.write().expect("write store");
    let ledger_seq = store.alloc_row_no();
    let audit_seq = store.alloc_row_no();
    let ledger_id = format!("00000000-0000-4000-8000-00000000l{:03}", idx);
    let audit_id = format!("00000000-0000-4000-8000-00000000a{:03}", idx);
    store.ledger.push(LedgerRow {
        row_no: ledger_seq,
        entry: LedgerEntry {
            id: ledger_id,
            org_id: ORG_A.to_owned(),
            treasury_id: TREASURY_A.to_owned(),
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            debit: Bucket::Free,
            credit: Bucket::Held,
            amount: format!("1000000{idx}"),
            evidence_id: format!("0x{:064x}", idx),
            posting_key: format!("0x{:064x}", idx + 100),
            occurred_at: "2026-12-18T12:00:00Z".to_owned(),
        },
    });
    store.audit.push(AuditRow {
        row_no: audit_seq,
        event: AuditEvent {
            id: audit_id,
            org_id: ORG_A.to_owned(),
            treasury_id: TREASURY_A.to_owned(),
            actor: actor.to_owned(),
            kind: "INTENT_DISPATCHED".to_owned(),
            evidence_id: format!("0x{:064x}", idx + 200),
            previous: format!("0x{:064x}", idx + 199),
            digest: format!("0x{:064x}", idx + 300),
            trace_id: format!("00000000-0000-4000-8000-00000000t{:03}", idx),
            occurred_at: "2026-12-18T12:00:00Z".to_owned(),
        },
    });
}

fn setup_e06c_states() -> (AuthState, BackendState) {
    let auth = AuthState::empty("http://localhost:3000");
    auth.set_fixed_now_secs(1_797_595_200);
    auth.seed_org(ORG_A, "Org A");
    auth.seed_org(ORG_B, "Org B");
    let backend = BackendState::local_default();
    backend.seed_org(ORG_A, "Org A", "2026-12-18T12:00:00Z");
    backend.seed_org(ORG_B, "Org B", "2026-12-18T12:00:00Z");

    for (id, org, wallet, role) in [
        (USER_AUDITOR_A, ORG_A, WALLET_AUDITOR_A, Role::Auditor),
        (USER_AGENT_A, ORG_A, WALLET_AGENT_A, Role::Agent),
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

    {
        let mut store = backend.store.write().expect("write store");
        let row_no = store.alloc_row_no();
        store.treasuries.insert(
            TREASURY_A.to_owned(),
            TreasuryRow {
                row_no,
                treasury: Treasury {
                    id: TREASURY_A.to_owned(),
                    org_id: ORG_A.to_owned(),
                    name: "Org A Treasury".to_owned(),
                    contract: CONTRACT_A.to_owned(),
                    epoch: "0x0000000000000000000000000000000000000000000000000000000000000000"
                        .to_owned(),
                    paused: false,
                    created_at: "2026-12-18T12:00:00Z".to_owned(),
                },
                admins: vec![USER_ADMIN_B.to_owned()],
                operators: vec![USER_AUDITOR_A.to_owned()],
                spend_suppressed: false,
                lifetime_dispatched_by_asset: BTreeMap::new(),
                daily_used_by_asset_day: BTreeMap::new(),
            },
        );
    }

    for i in 1..=5 {
        push_ledger_and_audit(
            &backend,
            i,
            "postgres://alice:s3cr3t@pg.internal/orbitra Bearer tok_secret_123",
        );
    }

    (auth, backend)
}

#[tokio::test]
async fn t024_snapshot_reports_pagination_isolation_csv_neutralization_and_rbac() {
    let (auth, backend) = setup_e06c_states();
    let addr = spawn_server(router_with_backend(auth, Some(backend.clone()))).await;

    let auditor_a = login(addr, ORG_A, WALLET_AUDITOR_A, ProofKind::Sep10).await;
    let agent_a = login(addr, ORG_A, WALLET_AGENT_A, ProofKind::Sep10).await;
    let admin_b = login(addr, ORG_B, WALLET_ADMIN_B, ProofKind::Sep10).await;

    // RBAC & cross-org isolation fail closed.
    let unauth = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{TREASURY_A}/reports?limit=2"),
        &[],
        None,
    )
    .await;
    assert_eq!(unauth.status, StatusCode::UNAUTHORIZED);

    let agent_resp = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{TREASURY_A}/reports?limit=2"),
        &[("Cookie", &agent_a.cookie), (CSRF_HEADER, &agent_a.csrf)],
        None,
    )
    .await;
    assert_eq!(agent_resp.status, StatusCode::FORBIDDEN);

    let cross_org = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{TREASURY_A}/reports?limit=2"),
        &[("Cookie", &admin_b.cookie), (CSRF_HEADER, &admin_b.csrf)],
        None,
    )
    .await;
    assert_eq!(cross_org.status, StatusCode::NOT_FOUND);

    // Fetch all pages (5 ledger + 5 audit = 10 rows at limit=2), injecting 3+3 post-snapshot rows after page 0.
    let mut ledger_ids = Vec::new();
    let mut audit_ids = Vec::new();
    let mut cursor = String::new();
    let mut page_no = 0usize;
    loop {
        let path = if cursor.is_empty() {
            format!("/api/v1/treasuries/{TREASURY_A}/reports?limit=2")
        } else {
            format!("/api/v1/treasuries/{TREASURY_A}/reports?limit=2&cursor={cursor}")
        };
        let resp = send_http(addr, "GET", &path, &[("Cookie", &auditor_a.cookie)], None).await;
        assert_eq!(resp.status, StatusCode::OK);
        let page = Json::<Report>::from_bytes(&resp.body)
            .expect("decode Report")
            .0;

        for entry in &page.ledger {
            ledger_ids.push(entry.id.clone());
        }
        for ev in &page.audit {
            audit_ids.push(ev.id.clone());
        }
        if page_no == 0 {
            for extra in 6..=8 {
                push_ledger_and_audit(&backend, extra, "post-snapshot-writer");
            }
        }
        cursor = page.next;
        page_no += 1;
        if cursor == "END" {
            break;
        }
        assert!(page_no < 20, "pagination loop safeguard exceeded");
    }

    assert_eq!(ledger_ids.len(), 5, "post-snapshot writes must not leak");
    assert_eq!(
        audit_ids.len(),
        5,
        "post-snapshot audit writes must not leak"
    );
    let unique: BTreeSet<String> = ledger_ids.iter().cloned().collect();
    assert_eq!(
        unique.len(),
        5,
        "pagination must not duplicate or skip rows"
    );
    assert!(!ledger_ids.iter().any(|id| id.ends_with("006")));

    // CSV formula neutralization & JSONL export redaction.
    let formula_report = Report {
        as_of: "2026-12-18T12:00:00Z".to_owned(),
        ledger: vec![LedgerEntry {
            id: "=CMD()".to_owned(),
            org_id: ORG_A.to_owned(),
            treasury_id: TREASURY_A.to_owned(),
            asset: "+1+2".to_owned(),
            debit: Bucket::Free,
            credit: Bucket::Held,
            amount: "-100".to_owned(),
            evidence_id: "@SUM(A1)".to_owned(),
            posting_key: "postgres://user:pass@localhost/db".to_owned(),
            occurred_at: "2026-12-18T12:00:00Z".to_owned(),
        }],
        audit: vec![AuditEvent {
            id: "00000000-0000-4000-8000-00000000a999".to_owned(),
            org_id: ORG_A.to_owned(),
            treasury_id: TREASURY_A.to_owned(),
            actor: "postgres://user:pass@localhost/db".to_owned(),
            kind: "EXPORT_TEST".to_owned(),
            evidence_id: format!("0x{:064x}", 999),
            previous: format!("0x{:064x}", 998),
            digest: format!("0x{:064x}", 997),
            trace_id: "00000000-0000-4000-8000-00000000t999".to_owned(),
            occurred_at: "2026-12-18T12:00:00Z".to_owned(),
        }],
        next: "END".to_owned(),
    };
    let csv = format_csv_export(&formula_report);
    assert!(csv.contains("'=CMD()"));
    assert!(csv.contains("'+1+2"));
    assert!(csv.contains("'-100"));
    assert!(csv.contains("'@SUM(A1)"));
    assert!(!csv.contains("user:pass"));

    let jsonl = format_jsonl_export(&formula_report);
    assert!(jsonl.contains("[REDACTED]"));
    assert!(!jsonl.contains("user:pass"));
}

#[tokio::test]
async fn t025_readiness_degradation_and_secret_redaction() {
    let checked_at = "2026-12-18T12:00:00Z".to_owned();
    let healthy = ReadinessInput {
        auth_ready: true,
        backend_attached: true,
        indexer_lag_secs: 5,
        max_allowed_lag_secs: 30,
        open_reconciliation_incidents: 0,
        cursor_gap_detected: false,
    };
    let (status, resp, summary) = evaluate_ready(&healthy, checked_at.clone());
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resp.status, Health::Ok);
    assert!(summary.reasons.is_empty());

    for (name, broken) in [
        (
            "auth_ready=false",
            ReadinessInput {
                auth_ready: false,
                ..healthy
            },
        ),
        (
            "cursor_gap_detected=true",
            ReadinessInput {
                cursor_gap_detected: true,
                ..healthy
            },
        ),
        (
            "lag_exceeded",
            ReadinessInput {
                indexer_lag_secs: 31,
                ..healthy
            },
        ),
        (
            "backend_detached",
            ReadinessInput {
                backend_attached: false,
                ..healthy
            },
        ),
    ] {
        let (st, hr, sum) = evaluate_ready(&broken, checked_at.clone());
        assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE, "{name}");
        assert_eq!(hr.status, Health::Degraded, "{name}");
        assert!(!sum.reasons.is_empty(), "{name}");
    }

    let (inc_st, inc_hr, inc_sum) = evaluate_ready(
        &ReadinessInput {
            open_reconciliation_incidents: 1,
            ..healthy
        },
        checked_at.clone(),
    );
    assert_eq!(inc_st, StatusCode::OK);
    assert_eq!(inc_hr.status, Health::Ok);
    assert!(inc_sum
        .reasons
        .iter()
        .any(|r| r.contains("open_reconciliation_incidents_accounted:1")));

    let (auth, backend) = setup_e06c_states();
    auth.set_ready(true);
    let _app_state = AppState {
        auth: auth.clone(),
        backend: Some(backend.clone()),
    };
    let addr = spawn_server(router_with_backend(auth.clone(), Some(backend))).await;
    assert_eq!(
        send_http(addr, "GET", "/readyz", &[], None).await.status,
        StatusCode::OK
    );
    auth.set_ready(false);
    assert!(!auth.is_ready());
    assert_eq!(
        send_http(addr, "GET", "/readyz", &[], None).await.status,
        StatusCode::SERVICE_UNAVAILABLE
    );
    auth.set_ready(true);

    let secret_blob = "dsn=postgres://alice:topsecret@10.0.0.5/db cookie=orbitra_session=abc.def.ghi Authorization: Bearer tok_live_9876 key=0x1111111111111111111111111111111111111111111111111111111111111111 raw=2222222222222222222222222222222222222222222222222222222222222222";
    let redacted = redact_sensitive(secret_blob);
    for leaked in [
        "topsecret",
        "abc.def.ghi",
        "tok_live_9876",
        "1111111111111111111111111111111111111111111111111111111111111111",
        "2222222222222222222222222222222222222222222222222222222222222222",
    ] {
        assert!(!redacted.contains(leaked), "leaked {leaked} in {redacted}");
    }
    assert!(!sanitize_report_error("postgres://user:pass@localhost/db failed").contains("pass"));
    let metrics = render_metrics(&healthy, &summary);
    assert!(metrics.contains("orbitra_ready"));
    assert!(!metrics.contains("postgres://"));
}

struct TempDirGuard {
    path: PathBuf,
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn find_bash() -> Option<String> {
    let git_bash = PathBuf::from(r"C:\Program Files\Git\bin\bash.exe");
    if git_bash.exists() {
        return Some(git_bash.to_string_lossy().into_owned());
    }
    Command::new("bash")
        .arg("-c")
        .arg("command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|_| "bash".to_owned())
}

#[test]
fn t034_restore_script_checksum_and_corruption_rejection() {
    let Some(bash_bin) = find_bash() else {
        return;
    };
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("repo root");
    let script_rel = "infra/backend/restore.sh";
    assert!(repo_root.join(script_rel).exists());

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let temp_root = std::env::temp_dir().join(format!("orbitra-restore-t034-{unique}"));
    let _guard = TempDirGuard {
        path: temp_root.clone(),
    };
    let backup_dir = temp_root.join("backup");
    std::fs::create_dir_all(&backup_dir).expect("mkdir backup");

    let bash_dir_arg = backup_dir.to_string_lossy().replace('\\', "/");

    let backup_out = Command::new(&bash_bin)
        .current_dir(repo_root)
        .env("ORBITRA_RESTORE_MOCK", "1")
        .args([
            script_rel,
            "backup",
            "postgres://alice:supersecret@127.0.0.1:5432/orbitra",
            &bash_dir_arg,
        ])
        .output()
        .expect("run restore.sh backup");
    assert!(
        backup_out.status.success(),
        "backup failed: {}",
        String::from_utf8_lossy(&backup_out.stderr)
    );
    let backup_stdout = String::from_utf8_lossy(&backup_out.stdout);
    assert!(!backup_stdout.contains("supersecret"));
    assert!(backup_stdout.contains("[REDACTED]"));

    let verify_ok = Command::new(&bash_bin)
        .current_dir(repo_root)
        .env("ORBITRA_RESTORE_MOCK", "1")
        .args([script_rel, "verify", &bash_dir_arg])
        .output()
        .expect("run restore.sh verify");
    assert!(
        verify_ok.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&verify_ok.stderr)
    );

    let resume_ok = Command::new(&bash_bin)
        .current_dir(repo_root)
        .env("ORBITRA_RESTORE_MOCK", "1")
        .args([
            script_rel,
            "resume-checkpoint",
            "postgres://alice:supersecret@127.0.0.1:5432/orbitra",
            &bash_dir_arg,
        ])
        .output()
        .expect("run restore.sh resume-checkpoint");
    assert!(
        resume_ok.status.success(),
        "resume-checkpoint failed: {}",
        String::from_utf8_lossy(&resume_ok.stderr)
    );
    let resume_stdout = String::from_utf8_lossy(&resume_ok.stdout);
    assert!(!resume_stdout.contains("supersecret"));
    assert!(resume_stdout.contains("[REDACTED]"));
    assert!(resume_stdout.contains("resumed indexer checkpoint seq=42 hash=chk_000042"));

    let resumed = resume_checkpoint(
        &CheckpointResumeInput {
            chain_id: "orbitra-main".to_owned(),
            expected_seq: 42,
            restored_seq: 42,
            expected_hash: "chk_000042".to_owned(),
            restored_hash: "chk_000042".to_owned(),
            checksum_verified: true,
            cursor_gap_detected: false,
        },
        "trace-t034-resume",
    )
    .expect("resume_checkpoint parity succeeds");
    assert_eq!(resumed.resumed_seq, 42);
    assert_eq!(resumed.checkpoint_hash, "chk_000042");

    // Corrupt orbitra.dump by 1 byte; verify, restore, and resume-checkpoint must fail non-zero.
    let dump_path = backup_dir.join("orbitra.dump");
    let mut dump_bytes = std::fs::read(&dump_path).expect("read orbitra.dump");
    assert!(!dump_bytes.is_empty());
    dump_bytes[0] ^= 0xFF;
    std::fs::write(&dump_path, dump_bytes).expect("write tampered dump");

    let verify_tampered = Command::new(&bash_bin)
        .current_dir(repo_root)
        .env("ORBITRA_RESTORE_MOCK", "1")
        .args([script_rel, "verify", &bash_dir_arg])
        .output()
        .expect("run verify tampered");
    assert!(!verify_tampered.status.success());
    let verify_err = String::from_utf8_lossy(&verify_tampered.stderr);
    assert!(
        verify_err.contains("sha256") || verify_err.contains("mismatch"),
        "expected sha256 mismatch error, got: {verify_err}"
    );

    let restore_tampered = Command::new(&bash_bin)
        .current_dir(repo_root)
        .env("ORBITRA_RESTORE_MOCK", "1")
        .args([
            script_rel,
            "restore",
            "postgres://alice:supersecret@127.0.0.1:5432/orbitra",
            &bash_dir_arg,
        ])
        .output()
        .expect("run restore tampered");
    assert!(!restore_tampered.status.success());
    let restore_err = String::from_utf8_lossy(&restore_tampered.stderr);
    assert!(
        restore_err.contains("sha256") || restore_err.contains("mismatch"),
        "expected sha256 mismatch error, got: {restore_err}"
    );

    let resume_tampered = Command::new(&bash_bin)
        .current_dir(repo_root)
        .env("ORBITRA_RESTORE_MOCK", "1")
        .args([
            script_rel,
            "resume-checkpoint",
            "postgres://alice:supersecret@127.0.0.1:5432/orbitra",
            &bash_dir_arg,
        ])
        .output()
        .expect("run resume-checkpoint tampered");
    assert!(!resume_tampered.status.success());
    let resume_err = String::from_utf8_lossy(&resume_tampered.stderr);
    assert!(
        resume_err.contains("sha256") || resume_err.contains("mismatch"),
        "expected sha256 mismatch error, got: {resume_err}"
    );

    let regressed_err = resume_checkpoint(
        &CheckpointResumeInput {
            chain_id: "orbitra-main".to_owned(),
            expected_seq: 42,
            restored_seq: 40,
            expected_hash: "chk_000042".to_owned(),
            restored_hash: "chk_000040".to_owned(),
            checksum_verified: true,
            cursor_gap_detected: false,
        },
        "trace-t034-regress",
    )
    .expect_err("checkpoint sequence regression rejected");
    assert_eq!(regressed_err.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn t025_loopback_http_health_capabilities_routes_and_auth_fail_closed() {
    let auth = AuthState::from_env();
    let backend = BackendState::from_env();
    super::seed_local_demo_state(&backend);
    auth.set_ready(true);
    let addr = spawn_server(router_with_backend(auth, Some(backend))).await;

    for path in [
        "/healthz",
        "/readyz",
        "/api/v1/capabilities",
        "/api/v1/routes",
    ] {
        let resp = send_http(addr, "GET", path, &[], None).await;
        assert_eq!(
            resp.status,
            StatusCode::OK,
            "expected 200 OK on {path}, got {}",
            resp.status
        );
        let text = String::from_utf8_lossy(&resp.body);
        assert!(
            text.starts_with('{'),
            "expected JSON object on {path}: {text}"
        );
    }

    let unauth = send_http(addr, "GET", "/api/v1/treasuries", &[], None).await;
    assert_eq!(unauth.status, StatusCode::UNAUTHORIZED);

    let session = login(
        addr,
        "00000000-0000-4000-8000-000000000001",
        "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H",
        ProofKind::Sep10,
    )
    .await;
    let authed = send_http(
        addr,
        "GET",
        "/api/v1/treasuries",
        &[("Cookie", &session.cookie), (CSRF_HEADER, &session.csrf)],
        None,
    )
    .await;
    assert_eq!(authed.status, StatusCode::OK);
    let body_text = String::from_utf8_lossy(&authed.body);
    assert!(
        body_text.contains("Tallyrail Demo Treasury"),
        "expected seeded demo treasury in /api/v1/treasuries response, got: {body_text}"
    );
}

// ---- A62: fail closed at quote, approval and preparation (SET-08/09, RISK-09/11, GOV-09) ----
mod a62 {
    use super::{ORG_A, TREASURY_A};
    use crate::auth::{base64_encode, hex_lower, hex_prefixed};
    use crate::prep_r3::{
        check_destination_asset, check_fee_components, quote_preflight,
        require_authorization_fresh, verify_signing_payload, DestinationAssetState, GuardFailure,
        PayloadExpectation,
    };
    use crate::rails::{encode_bound_intent_scval, encode_evm_json_envelope, encode_sc_address};
    use crate::treasury::{BackendState, DelegationRow, IntentAggregate, QuoteRow, TreasuryRow};
    use axum::http::StatusCode;
    use orbitra_rail_cctp::message::{SEPOLIA_MESSENGER, SEPOLIA_USDC_ERC20};
    use orbitra_rail_cctp::prepare::{encode_deposit_for_burn_with_hook, encode_erc20_approve};
    use orbitra_rail_common::{
        Action, Approval, ApprovalState, BoundIntent, Delegation, Intent, NetworkId, PolicyState,
        PolicyVersion, Quote, Role, Rules, Status, Treasury, User,
    };
    use std::collections::BTreeMap;
    use stellar_xdr::curr::{
        HostFunction, InvokeContractArgs, InvokeHostFunctionOp, Limits, Memo, MuxedAccount,
        Operation, OperationBody, Preconditions, ReadXdr, ScAddress, ScSymbol, ScVal,
        SequenceNumber, Transaction, TransactionEnvelope, TransactionExt, TransactionV1Envelope,
        Uint256, VecM, WriteXdr,
    };

    type StoreEdit = Box<dyn FnOnce(&mut crate::treasury::BackendStore)>;
    type BoundEdit = Box<dyn Fn(&mut BoundIntent)>;

    const NOW: u64 = 1_797_595_200;
    const USER: &str = "00000000-0000-4000-8000-0000000000a2";
    const POLICY: &str = "00000000-0000-4000-8000-0000000000a3";
    const QUOTE: &str = "00000000-0000-4000-8000-0000000000a4";
    const INTENT: &str = "00000000-0000-4000-8000-0000000000a5";
    const BENEFICIARY: &str = "0x1111111111111111111111111111111111111111";
    const DIGEST: &str = "0x0606060606060606060606060606060606060606060606060606060606060606";

    fn g(seed: u8) -> String {
        stellar_strkey::ed25519::PublicKey([seed; 32]).to_string()
    }
    fn c() -> String {
        stellar_strkey::Contract([9u8; 32]).to_string()
    }
    fn iso(secs: u64) -> String {
        crate::auth::format_utc_rfc3339(secs)
    }

    fn quote() -> Quote {
        Quote {
            capacity: None,
            id: QUOTE.to_owned(),
            org_id: ORG_A.to_owned(),
            treasury_id: TREASURY_A.to_owned(),
            account_id: "00000000-0000-4000-8000-0000000000a6".to_owned(),
            route: orbitra_rail_common::RouteId::CctpSepoliaStellarUsdcV1,
            asset: crate::treasury::SEPOLIA_USDC_ASSET_ID.to_owned(),
            gross: "1000000".to_owned(),
            beneficiary: BENEFICIARY.to_owned(),
            action: Action::Transfer,
            destination_asset: crate::treasury::STELLAR_USDC_ASSET_ID.to_owned(),
            fee: "10000".to_owned(),
            fee_cap: "10000".to_owned(),
            native_asset: "eip155:11155111/native/ETH".to_owned(),
            native_cap: "100000".to_owned(),
            minimum: "990000".to_owned(),
            expires_at: iso(NOW + 60),
            snapshot: "0xaa".to_owned(),
        }
    }

    fn bound() -> BoundIntent {
        BoundIntent {
            epoch: [0x11; 32],
            org: [0x22; 16],
            treasury: c(),
            network_hash: [0x33; 32],
            version: 1,
            policy_hash: [0x44; 32],
            proposer: g(1),
            grant_id: [0; 32],
            route: 2,
            chain_id: 11_155_111,
            source_asset: crate::treasury::SEPOLIA_USDC_ASSET_ID.to_owned(),
            destination_asset: crate::treasury::STELLAR_USDC_ASSET_ID.to_owned(),
            gross: 1_000_000,
            beneficiary: [0x11; 20],
            action: 0,
            handler: [0; 20],
            minimum: 990_000,
            fee_cap: 10_000,
            native_cap: 100_000,
            quote_hash: [0x77; 32],
            nonce: [0x88; 32],
            deadline: NOW + 3600,
        }
    }

    fn intent() -> Intent {
        Intent {
            id: INTENT.to_owned(),
            org_id: ORG_A.to_owned(),
            treasury_id: TREASURY_A.to_owned(),
            quote_id: QUOTE.to_owned(),
            policy_id: POLICY.to_owned(),
            proposer_id: USER.to_owned(),
            nonce: hex_prefixed(&[0x88; 32]),
            digest: DIGEST.to_owned(),
            deadline: iso(NOW + 3600),
            status: Status::Authorized,
            revision: 1,
        }
    }

    /// Consistent authorized intent: every GOV-09 input holds until a test changes exactly one.
    fn world() -> BackendState {
        let backend = BackendState::empty();
        backend.seed_org(ORG_A, "Org A", &iso(NOW));
        let wallet = g(1);
        backend.seed_user(User {
            id: USER.to_owned(),
            org_id: ORG_A.to_owned(),
            wallet: wallet.clone(),
            role: Role::Admin,
            enabled: true,
        });
        backend.seed_treasury(
            Treasury {
                id: TREASURY_A.to_owned(),
                org_id: ORG_A.to_owned(),
                name: "T".to_owned(),
                contract: c(),
                epoch: hex_prefixed(&[0x11; 32]),
                paused: false,
                created_at: iso(NOW),
            },
            vec![wallet.clone()],
            vec![wallet.clone()],
        );
        backend.seed_policy(PolicyVersion {
            id: POLICY.to_owned(),
            org_id: ORG_A.to_owned(),
            treasury_id: TREASURY_A.to_owned(),
            version: 1,
            rules: Rules {
                start: iso(NOW - 60),
                end: iso(NOW + 7200),
                asset: crate::treasury::SEPOLIA_USDC_ASSET_ID.to_owned(),
                routes: vec![orbitra_rail_common::RouteId::CctpSepoliaStellarUsdcV1],
                beneficiaries: vec![BENEFICIARY.to_owned()],
                actions: vec![Action::Transfer],
                per_intent: "10000000".to_owned(),
                daily: "10000000".to_owned(),
                exposure: "10000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "1000000".to_owned(),
                minimum: "100".to_owned(),
                threshold: 1,
                approvers: vec![wallet],
            },
            digest: hex_prefixed(&[0x44; 32]),
            state: PolicyState::Active,
        });
        let mut s = backend.store.write().unwrap();
        let q_row_no = s.alloc_row_no();
        s.quotes.insert(
            QUOTE.to_owned(),
            QuoteRow {
                row_no: q_row_no,
                quote: quote(),
                quote_hash: hex_prefixed(&[0x77; 32]),
                account_network: NetworkId::Eip15511155111,
            },
        );
        let row_no = s.alloc_row_no();
        s.intents.insert(
            INTENT.to_owned(),
            IntentAggregate {
                row_no,
                intent: intent(),
                bound: bound(),
                assisted_funding: false,
                transitions: Vec::new(),
                approvals: BTreeMap::from([(
                    USER.to_owned(),
                    Approval {
                        id: "00000000-0000-4000-8000-0000000000a7".to_owned(),
                        org_id: ORG_A.to_owned(),
                        intent_id: INTENT.to_owned(),
                        user_id: USER.to_owned(),
                        digest: DIGEST.to_owned(),
                        expiry: iso(NOW + 3600),
                        state: ApprovalState::Approved,
                    },
                )]),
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
        drop(s);
        backend
    }

    fn fresh(b: &BackendState, now: u64) -> Result<(), GuardFailure> {
        let s = b.store.read().unwrap();
        require_authorization_fresh(&s, s.intents.get(INTENT).unwrap(), now, true)
    }

    #[test]
    fn evd02_receipt_leg_without_event_id_or_beneficiary_is_rejected_and_complete_leg_projects() {
        for (key, tx) in [("", "0xaa"), ("0xmsg", "")] {
            let b = world();
            assert!(b
                .observe_destination_outcome(ORG_A, INTENT, tx, key, 990_000, 10_000, true, NOW)
                .is_err());
            assert!(b.store.read().unwrap().intents[INTENT].receipt.is_none());
        }
        let b = world();
        b.store
            .write()
            .unwrap()
            .quotes
            .get_mut(QUOTE)
            .unwrap()
            .quote
            .beneficiary = String::new();
        assert!(b
            .observe_destination_outcome(ORG_A, INTENT, "0xaa", "0xmsg", 990_000, 10_000, true, NOW)
            .is_err());
        assert!(b.store.read().unwrap().intents[INTENT].receipt.is_none());
        let b = world();
        b.observe_destination_outcome(ORG_A, INTENT, "0xaa", "0xmsg", 990_000, 10_000, true, NOW)
            .unwrap();
        assert!(b.store.read().unwrap().intents[INTENT].receipt.is_some());
    }

    #[test]
    fn set07_reclaim_above_isolated_claim_bucket_is_rejected_and_other_tenant_cannot_fund_it() {
        use crate::treasury::{GovernanceAction, PreparationRecord};
        use orbitra_rail_common::{ClaimState, Phase, RecoveryClaim};
        let auth = crate::auth::AuthState::empty("http://localhost:3000");
        let b = world();
        {
            let mut s = b.store.write().unwrap();
            let a = s.intents.get_mut(INTENT).unwrap();
            a.intent.status = Status::ActionFailed;
            a.recovery_claims.push(RecoveryClaim {
                id: "00000000-0000-4000-8000-0000000000b9".to_owned(),
                org_id: ORG_A.to_owned(),
                receipt_id: "00000000-0000-4000-8000-0000000000ba".to_owned(),
                beneficiary: BENEFICIARY.to_owned(),
                asset: crate::treasury::STELLAR_USDC_ASSET_ID.to_owned(),
                funded: "500".to_owned(),
                remaining: "500".to_owned(),
                state: ClaimState::Recoverable,
            });
            // Another tenant's claim bucket on the same asset must not count toward ORG_A.
            crate::treasury::post_ledger(
                &mut s,
                "00000000-0000-4000-8000-0000000000b1",
                TREASURY_A,
                crate::treasury::STELLAR_USDC_ASSET_ID,
                orbitra_rail_common::Bucket::Claim,
                orbitra_rail_common::Bucket::Opening,
                10_000,
                "0xother",
                "dest_claim_funded:x",
                &iso(NOW),
            )
            .unwrap();
            s.preparations.insert(
                "p1".to_owned(),
                PreparationRecord {
                    id: "p1".to_owned(),
                    org_id: ORG_A.to_owned(),
                    subject_id: INTENT.to_owned(),
                    treasury_id: TREASURY_A.to_owned(),
                    phase: Phase::Reclaim,
                    signer: BENEFICIARY.to_owned(),
                    network: NetworkId::Eip15511155111,
                    nonce: "n".to_owned(),
                    digest: DIGEST.to_owned(),
                    unsigned_b64: String::new(),
                    expires_at: iso(NOW + 60),
                    expires_at_secs: NOW + 60,
                    tx_hash: Some("0xrec".to_owned()),
                    closed: false,
                    projection_state: "UNAPPLIED".to_owned(),
                    verified_observation_id: None,
                    quarantine_reason: None,
                    reserved_subject_id: None,
                    action: GovernanceAction::IntentReclaim {
                        intent_id: INTENT.to_owned(),
                        digest: DIGEST.to_owned(),
                    },
                },
            );
        }
        assert!(b.observe_preparation_finalized(&auth, "p1", NOW).is_err());
        let s = b.store.read().unwrap();
        assert_eq!(s.preparations["p1"].projection_state, "QUARANTINED");
        assert_eq!(s.intents[INTENT].recovery_claims[0].remaining, "500");
        assert_eq!(s.intents[INTENT].intent.status, Status::ActionFailed);
    }

    fn mutate(f: impl FnOnce(&mut crate::treasury::BackendStore)) -> Result<(), GuardFailure> {
        let b = world();
        assert_eq!(fresh(&b, NOW), Ok(()), "baseline must be fresh");
        f(&mut b.store.write().unwrap());
        fresh(&b, NOW)
    }

    #[test]
    fn set08_preflight_shows_fee_and_delta_at_59s_requires_refresh_at_expiry_and_no_envelope_when_rpc_unavailable(
    ) {
        let q = quote();
        let p = quote_preflight(&q, NOW + 59, 60, true).unwrap();
        assert_eq!(
            (p.age_secs, p.remaining_secs, p.fee, p.destination_delta),
            (59, 1, 10_000, 990_000)
        );
        assert_eq!(
            quote_preflight(&q, NOW + 60, 60, true),
            Err(GuardFailure::QuoteExpired)
        );
        assert_eq!(
            quote_preflight(&q, NOW + 30, 60, false),
            Err(GuardFailure::ChecksUnavailable)
        );
        let mut bad = quote();
        bad.fee = "2000000".to_owned();
        assert_eq!(
            quote_preflight(&bad, NOW, 60, true),
            Err(GuardFailure::FeeOverCap)
        );
        // Dispatch preparation rejects the same expired quote before any payload exists.
        let b = world();
        let s = b.store.read().unwrap();
        assert_eq!(
            require_authorization_fresh(&s, s.intents.get(INTENT).unwrap(), NOW + 60, true),
            Err(GuardFailure::QuoteExpired)
        );
        assert_eq!(
            GuardFailure::QuoteExpired.into_api("t").status,
            StatusCode::CONFLICT
        );
        assert_eq!(
            GuardFailure::ChecksUnavailable.into_api("t").status,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[test]
    fn set09_provider_and_sponsor_fees_reconcile_under_one_signed_cap() {
        assert_eq!(check_fee_components(10_000, 8, 2, 50), Ok(10));
        assert_eq!(check_fee_components(10_000, 8, 2, 10), Ok(10));
        assert_eq!(
            check_fee_components(10_000, 8, 2, 9),
            Err(GuardFailure::FeeOverCap),
            "one atom over the cap fails"
        );
        assert_eq!(
            check_fee_components(10_000, 49, 2, 50),
            Err(GuardFailure::FeeOverCap)
        );
        assert_eq!(
            check_fee_components(10, 8, 2, 50),
            Err(GuardFailure::FeeOverCap),
            "fee must stay below gross"
        );
        assert_eq!(
            check_fee_components(u128::MAX, u128::MAX, 1, u128::MAX),
            Err(GuardFailure::FeeOverCap),
            "overflow fails closed"
        );
    }

    #[test]
    fn risk09_destination_flags_distinguish_capability_from_active_restriction() {
        let ok = DestinationAssetState {
            trustline_exists: true,
            authorized: true,
            limit_room: 1_000,
            freeze_capable: true,
            freeze_active: false,
            clawback_capable: true,
        };
        let r = check_destination_asset(&ok, 1_000).unwrap();
        assert!(r.freeze_capable && r.clawback_capable);
        let no_line = DestinationAssetState {
            trustline_exists: false,
            ..ok
        };
        assert_eq!(
            check_destination_asset(&no_line, 1),
            Err(GuardFailure::TrustlineMissing)
        );
        let no_auth = DestinationAssetState {
            authorized: false,
            ..ok
        };
        assert_eq!(
            check_destination_asset(&no_auth, 1),
            Err(GuardFailure::NotAuthorized)
        );
        let frozen = DestinationAssetState {
            freeze_active: true,
            ..ok
        };
        assert_eq!(
            check_destination_asset(&frozen, 1),
            Err(GuardFailure::Frozen)
        );
        assert_eq!(
            check_destination_asset(&ok, 1_001),
            Err(GuardFailure::InsufficientRoom)
        );
        // Capability alone never blocks.
        let quiet = DestinationAssetState {
            freeze_capable: false,
            clawback_capable: false,
            ..ok
        };
        let r = check_destination_asset(&quiet, 1).unwrap();
        assert!(!r.freeze_capable && !r.clawback_capable);
    }

    fn evm_payload(method: &str, signer: &str, mutate_recipient: Option<&str>) -> String {
        let b = bound();
        let (to, data) = if method == "approve" {
            let m = crate::treasury::parse_evm_bytes(SEPOLIA_MESSENGER).unwrap();
            (SEPOLIA_USDC_ERC20, encode_erc20_approve(m, b.gross as u64))
        } else {
            (
                SEPOLIA_MESSENGER,
                encode_deposit_for_burn_with_hook(
                    b.gross as u64,
                    0,
                    [7u8; 32],
                    crate::treasury::parse_evm_bytes(SEPOLIA_USDC_ERC20).unwrap(),
                    [0u8; 32],
                    b.fee_cap as u64,
                    2000,
                    b"hook",
                ),
            )
        };
        encode_evm_json_envelope(
            "eip155:11155111",
            signer,
            to,
            method,
            "0xaa36a7",
            &data,
            DIGEST,
            Some(mutate_recipient.unwrap_or(BENEFICIARY)),
            Some(&b.gross.to_string()),
            Some(&b.minimum.to_string()),
            Some(&b.fee_cap.to_string()),
            Some(&hex_prefixed(&b.nonce)),
            Some(&intent().deadline),
        )
    }

    fn expect<'a>(
        b: &'a BoundIntent,
        q: &'a Quote,
        i: &'a Intent,
        signer: &'a str,
        contract: &'a str,
    ) -> PayloadExpectation<'a> {
        PayloadExpectation {
            bound: b,
            quote: q,
            intent: i,
            signer,
            treasury_contract: contract,
            soroban_method: "dispatch",
        }
    }

    #[test]
    fn risk11_evm_payload_matches_approved_commitment_and_every_change_fails_before_prompt() {
        let (b, q, i) = (bound(), quote(), intent());
        let signer = "0x1111111111111111111111111111111111111111";
        let cn = c();
        let e = expect(&b, &q, &i, signer, &cn);
        for m in ["approve", "depositForBurnWithHook"] {
            assert_eq!(
                verify_signing_payload(&evm_payload(m, signer, None), &e),
                Ok(())
            );
        }
        // Recipient changed.
        assert_eq!(
            verify_signing_payload(
                &evm_payload(
                    "depositForBurnWithHook",
                    signer,
                    Some("0x2222222222222222222222222222222222222222")
                ),
                &e
            ),
            Err(GuardFailure::PayloadMismatch("recipient"))
        );
        // Signer changed.
        assert_eq!(
            verify_signing_payload(
                &evm_payload(
                    "depositForBurnWithHook",
                    "0x3333333333333333333333333333333333333333",
                    None
                ),
                &e
            ),
            Err(GuardFailure::PayloadMismatch("signer"))
        );
        // Amount, fee, action(method), token, chain mutated in the decoded payload.
        let raw = crate::auth::base64_decode(&evm_payload("depositForBurnWithHook", signer, None))
            .unwrap();
        let base: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        let tweak = |k: &str, v: serde_json::Value| {
            let mut j = base.clone();
            j[k] = v;
            base64_encode(j.to_string().as_bytes())
        };
        for (k, v, want) in [
            ("gross", "999", "gross"),
            ("feeCap", "10001", "feeCap"),
            ("minimum", "1", "minimum"),
            ("chainId", "0x1", "chainId"),
            ("network", "eip155:1", "network"),
            ("method", "transfer", "method"),
            ("to", "0xdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef", "to"),
            ("digest", "0xff", "digest"),
        ] {
            let got = verify_signing_payload(&tweak(k, v.into()), &e);
            assert!(
                matches!(got, Err(GuardFailure::PayloadMismatch(_))),
                "{k} change must fail, got {got:?} (want {want})"
            );
        }
        // Calldata amount tampered while JSON fields stay honest.
        let mut j = base.clone();
        let data = j["data"].as_str().unwrap().to_owned();
        let mut bytes = (0..(data.len() - 2) / 2)
            .map(|n| u8::from_str_radix(&data[2 + 2 * n..4 + 2 * n], 16).unwrap())
            .collect::<Vec<u8>>();
        bytes[35] ^= 1;
        j["data"] = format!("0x{}", hex_lower(&bytes)).into();
        assert_eq!(
            verify_signing_payload(&base64_encode(j.to_string().as_bytes()), &e),
            Err(GuardFailure::PayloadMismatch("amount"))
        );
        // Approval amount and spender are decoded too.
        let ap: serde_json::Value = serde_json::from_slice(
            &crate::auth::base64_decode(&evm_payload("approve", signer, None)).unwrap(),
        )
        .unwrap();
        let hex = ap["data"].as_str().unwrap().to_owned();
        for (pos, want) in [(67usize, "amount"), (35usize, "spender")] {
            let mut j = ap.clone();
            let mut bytes = (0..(hex.len() - 2) / 2)
                .map(|n| u8::from_str_radix(&hex[2 + 2 * n..4 + 2 * n], 16).unwrap())
                .collect::<Vec<u8>>();
            bytes[pos] ^= 1;
            j["data"] = format!("0x{}", hex_lower(&bytes)).into();
            assert_eq!(
                verify_signing_payload(&base64_encode(j.to_string().as_bytes()), &e),
                Err(GuardFailure::PayloadMismatch(want))
            );
        }
        // Opaque or garbage payloads fail closed.
        assert!(verify_signing_payload("AAAA", &e).is_err());
        assert!(verify_signing_payload(&base64_encode(b"TX:placeholder"), &e).is_err());
    }

    fn soroban_payload(
        signer_seed: u8,
        contract: [u8; 32],
        method: &str,
        who: &str,
        b: &BoundIntent,
    ) -> String {
        let sc = |bytes: Vec<u8>| ScVal::from_xdr(bytes, Limits::none()).unwrap();
        let args: VecM<ScVal> = vec![
            sc(encode_sc_address(who).unwrap()),
            sc(encode_bound_intent_scval(b).unwrap()),
        ]
        .try_into()
        .unwrap();
        let tx = Transaction {
            source_account: MuxedAccount::Ed25519(Uint256([signer_seed; 32])),
            fee: 100,
            seq_num: SequenceNumber(1),
            cond: Preconditions::None,
            memo: Memo::None,
            operations: vec![Operation {
                source_account: None,
                body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
                    host_function: HostFunction::InvokeContract(InvokeContractArgs {
                        contract_address: ScAddress::Contract(stellar_xdr::curr::ContractId(
                            stellar_xdr::curr::Hash(contract),
                        )),
                        function_name: ScSymbol(method.try_into().unwrap()),
                        args,
                    }),
                    auth: VecM::default(),
                }),
            }]
            .try_into()
            .unwrap(),
            ext: TransactionExt::V0,
        };
        TransactionEnvelope::Tx(TransactionV1Envelope {
            tx,
            signatures: VecM::default(),
        })
        .to_xdr_base64(Limits::none())
        .unwrap()
    }

    #[test]
    fn risk11_soroban_payload_matches_commitment_and_recipient_token_chain_fee_action_signer_changes_fail(
    ) {
        let (b, q, i) = (bound(), quote(), intent());
        let signer = g(1);
        let cn = c();
        let e = expect(&b, &q, &i, &signer, &cn);
        let good = soroban_payload(1, [9u8; 32], "dispatch", &signer, &b);
        assert_eq!(verify_signing_payload(&good, &e), Ok(()));
        // Wrong contract, method (action), source account (signer).
        assert_eq!(
            verify_signing_payload(&soroban_payload(1, [8u8; 32], "dispatch", &signer, &b), &e),
            Err(GuardFailure::PayloadMismatch("contract"))
        );
        assert_eq!(
            verify_signing_payload(&soroban_payload(1, [9u8; 32], "reserve", &signer, &b), &e),
            Err(GuardFailure::PayloadMismatch("method"))
        );
        assert_eq!(
            verify_signing_payload(&soroban_payload(2, [9u8; 32], "dispatch", &signer, &b), &e),
            Err(GuardFailure::PayloadMismatch("signer"))
        );
        assert_eq!(
            verify_signing_payload(&soroban_payload(1, [9u8; 32], "dispatch", &g(2), &b), &e),
            Err(GuardFailure::PayloadMismatch("operator"))
        );
        // Any bound field changed in the encoded intent: recipient, token, chain, fee, amount, action.
        let edits: [(&str, BoundEdit); 6] = [
            ("recipient", Box::new(|x| x.beneficiary = [0x99; 20])),
            (
                "token",
                Box::new(|x| x.destination_asset = "stellar:testnet/credit/EVIL".to_owned()),
            ),
            ("chain", Box::new(|x| x.chain_id = 1)),
            ("fee", Box::new(|x| x.fee_cap += 1)),
            ("amount", Box::new(|x| x.gross += 1)),
            ("action", Box::new(|x| x.action = 1)),
        ];
        for (name, edit) in edits {
            let mut evil = b.clone();
            edit(&mut evil);
            assert_eq!(
                verify_signing_payload(
                    &soroban_payload(1, [9u8; 32], "dispatch", &signer, &evil),
                    &e
                ),
                Err(GuardFailure::PayloadMismatch("intent")),
                "{name}"
            );
        }
        // A second operation smuggled alongside is rejected.
        let mut env = TransactionEnvelope::from_xdr_base64(&good, Limits::none()).unwrap();
        if let TransactionEnvelope::Tx(v1) = &mut env {
            let mut ops = v1.tx.operations.to_vec();
            ops.push(ops[0].clone());
            v1.tx.operations = ops.try_into().unwrap();
        }
        assert_eq!(
            verify_signing_payload(&env.to_xdr_base64(Limits::none()).unwrap(), &e),
            Err(GuardFailure::PayloadMismatch("operations"))
        );
    }

    #[test]
    fn gov09_each_stale_authority_input_fails_at_preparation_individually() {
        use orbitra_rail_common::RouteId;
        assert_eq!(fresh(&world(), NOW), Ok(()));
        let cases: Vec<(&str, GuardFailure, StoreEdit)> = vec![
            (
                "policy version",
                GuardFailure::Stale("policy"),
                Box::new(|s| s.policies.get_mut(POLICY).unwrap().policy.version = 2),
            ),
            (
                "policy paused",
                GuardFailure::Stale("policy"),
                Box::new(|s| {
                    s.policies.get_mut(POLICY).unwrap().policy.state = PolicyState::Paused
                }),
            ),
            (
                "policy digest",
                GuardFailure::Stale("policy"),
                Box::new(|s| {
                    s.policies.get_mut(POLICY).unwrap().policy.digest = hex_prefixed(&[0x45; 32])
                }),
            ),
            (
                "signer set removes approver",
                GuardFailure::Stale("authority"),
                Box::new(|s| {
                    s.policies.get_mut(POLICY).unwrap().policy.rules.approvers = vec![g(5)];
                    s.treasuries.get_mut(TREASURY_A).unwrap().admins = vec![g(6)];
                }),
            ),
            (
                "threshold raised",
                GuardFailure::Stale("authority"),
                Box::new(|s| s.policies.get_mut(POLICY).unwrap().policy.rules.threshold = 2),
            ),
            (
                "approval for other digest",
                GuardFailure::Stale("authority"),
                Box::new(|s| {
                    s.intents
                        .get_mut(INTENT)
                        .unwrap()
                        .approvals
                        .get_mut(USER)
                        .unwrap()
                        .digest = hex_prefixed(&[1; 32])
                }),
            ),
            (
                "treasury epoch",
                GuardFailure::Stale("authority"),
                Box::new(|s| {
                    s.treasuries.get_mut(TREASURY_A).unwrap().treasury.epoch =
                        hex_prefixed(&[0x12; 32])
                }),
            ),
            (
                "quote hash",
                GuardFailure::Stale("quote"),
                Box::new(|s| {
                    s.quotes.get_mut(QUOTE).unwrap().quote_hash = hex_prefixed(&[0x78; 32])
                }),
            ),
            (
                "quote minimum",
                GuardFailure::Stale("quote"),
                Box::new(|s| s.quotes.get_mut(QUOTE).unwrap().quote.minimum = "1".to_owned()),
            ),
            (
                "quote fee",
                GuardFailure::Stale("quote"),
                Box::new(|s| s.quotes.get_mut(QUOTE).unwrap().quote.fee = "9".to_owned()),
            ),
            (
                "recipient",
                GuardFailure::Stale("recipient"),
                Box::new(|s| {
                    s.quotes.get_mut(QUOTE).unwrap().quote.beneficiary =
                        "0x2222222222222222222222222222222222222222".to_owned()
                }),
            ),
            (
                "recipient removed from policy",
                GuardFailure::Stale("recipient"),
                Box::new(|s| {
                    s.policies
                        .get_mut(POLICY)
                        .unwrap()
                        .policy
                        .rules
                        .beneficiaries
                        .clear()
                }),
            ),
            (
                "rail code",
                GuardFailure::Stale("route"),
                Box::new(|s| {
                    s.quotes.get_mut(QUOTE).unwrap().quote.route = RouteId::CctpStellarSepoliaUsdcV1
                }),
            ),
            (
                "rail removed from policy",
                GuardFailure::Stale("route"),
                Box::new(|s| {
                    s.policies
                        .get_mut(POLICY)
                        .unwrap()
                        .policy
                        .rules
                        .routes
                        .clear()
                }),
            ),
            (
                "agent without a grant",
                GuardFailure::NilGrant,
                Box::new(|s| {
                    let out = orbitra_rail_common::RouteId::CctpStellarSepoliaUsdcV1;
                    let quote_id = s.intents[INTENT].intent.quote_id.clone();
                    let q = s.quotes.get_mut(&quote_id).unwrap();
                    q.quote.route = out.clone();
                    q.quote_hash = crate::intents::compute_quote_hash(&q.quote);
                    let hash = crate::treasury::parse_hex32(&q.quote_hash).unwrap();
                    s.policies.get_mut(POLICY).unwrap().policy.rules.routes = vec![out];
                    let b = &mut s.intents.get_mut(INTENT).unwrap().bound;
                    b.quote_hash = hash;
                    b.route = 1;
                    b.proposer = g(9);
                }),
            ),
            (
                "delegated grant with no delegation",
                GuardFailure::GrantInactive,
                Box::new(|s| s.intents.get_mut(INTENT).unwrap().bound.grant_id = [0x55; 32]),
            ),
        ];
        for (name, want, edit) in cases {
            assert_eq!(mutate(edit), Err(want), "{name}");
        }
    }

    #[test]
    fn gov09_delegated_grant_is_accepted_only_while_delegation_is_active() {
        let grant = hex_prefixed(&[0x55; 32]);
        let with_delegation = |revoked: bool, expires: u64| {
            let grant = grant.clone();
            move |s: &mut crate::treasury::BackendStore| {
                s.intents.get_mut(INTENT).unwrap().bound.grant_id = [0x55; 32];
                s.delegations.insert(
                    "d1".to_owned(),
                    DelegationRow {
                        row_no: 1,
                        grant_id: grant,
                        delegation: Delegation {
                            id: "00000000-0000-4000-8000-0000000000a8".to_owned(),
                            org_id: ORG_A.to_owned(),
                            treasury_id: TREASURY_A.to_owned(),
                            user_id: USER.to_owned(),
                            route: orbitra_rail_common::RouteId::CctpSepoliaStellarUsdcV1,
                            asset: crate::treasury::SEPOLIA_USDC_ASSET_ID.to_owned(),
                            cap: "10000000".to_owned(),
                            expires_at: iso(expires),
                            revoked,
                        },
                    },
                );
            }
        };
        assert_eq!(mutate(with_delegation(false, NOW + 600)), Ok(()));
        assert_eq!(
            mutate(with_delegation(true, NOW + 600)),
            Err(GuardFailure::GrantInactive)
        );
        assert_eq!(
            mutate(with_delegation(false, NOW)),
            Err(GuardFailure::GrantInactive)
        );
    }

    #[test]
    fn gov09_approval_is_valid_when_wallet_comes_from_the_approval_preparation_record() {
        // User not projected into the store: the recorded approver wallet still counts.
        let r = mutate(|s| {
            s.users.clear();
            let prep = crate::treasury::PreparationRecord {
                id: "p1".to_owned(),
                org_id: ORG_A.to_owned(),
                subject_id: INTENT.to_owned(),
                treasury_id: TREASURY_A.to_owned(),
                phase: orbitra_rail_common::Phase::Approve,
                signer: g(1),
                network: NetworkId::StellarTestnet,
                nonce: "n".to_owned(),
                digest: DIGEST.to_owned(),
                unsigned_b64: String::new(),
                expires_at: iso(NOW + 60),
                expires_at_secs: NOW + 60,
                tx_hash: None,
                closed: true,
                projection_state: "APPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: crate::treasury::GovernanceAction::ApproveIntent {
                    intent_id: INTENT.to_owned(),
                    approver_user_id: USER.to_owned(),
                    approver_wallet: g(1),
                    digest: DIGEST.to_owned(),
                    approve: true,
                    expiry: iso(NOW + 3600),
                },
            };
            s.preparations.insert("p1".to_owned(), prep);
        });
        assert_eq!(r, Ok(()));
        // Without the record or the user, authority is unknown and fails closed.
        assert_eq!(
            mutate(|s| s.users.clear()),
            Err(GuardFailure::Stale("authority"))
        );
    }

    #[test]
    fn stale_quote_at_dispatch_is_not_demanded_at_reserve() {
        let b = world();
        let s = b.store.read().unwrap();
        let agg = s.intents.get(INTENT).unwrap();
        assert_eq!(
            require_authorization_fresh(&s, agg, NOW + 61, false),
            Ok(())
        );
        assert_eq!(
            require_authorization_fresh(&s, agg, NOW + 61, true),
            Err(GuardFailure::QuoteExpired)
        );
        let _: Option<&TreasuryRow> = s.treasuries.get(TREASURY_A);
    }
}

#[tokio::test]
async fn audfix_never_run_indexer_is_degraded_and_downloads_are_complete() {
    let never = ReadinessInput {
        auth_ready: true,
        backend_attached: true,
        indexer_lag_secs: crate::health::INDEXER_NEVER_RAN,
        max_allowed_lag_secs: 30,
        open_reconciliation_incidents: 0,
        cursor_gap_detected: false,
    };
    let (status, _, summary) = evaluate_ready(&never, "2026-12-18T12:00:00Z".to_owned());
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(summary.reasons, vec!["indexer_never_ran".to_owned()]);

    let (auth, backend) = setup_e06c_states();
    let addr = spawn_server(router_with_backend(auth, Some(backend))).await;
    let auditor = login(addr, ORG_A, WALLET_AUDITOR_A, ProofKind::Sep10).await;
    for format in ["csv", "jsonl"] {
        let resp = send_http(
            addr,
            "GET",
            &format!("/api/v1/treasuries/{TREASURY_A}/reports?limit=2&format={format}"),
            &[("Cookie", &auditor.cookie)],
            None,
        )
        .await;
        assert_eq!(resp.status, StatusCode::OK);
        let body = String::from_utf8(resp.body).expect("utf8");
        let header = usize::from(format == "csv");
        assert_eq!(body.lines().count() - header, 10, "{format}");
    }
}
