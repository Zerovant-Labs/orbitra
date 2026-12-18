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
        body_text.contains("Orbitra Demo Treasury"),
        "expected seeded demo treasury in /api/v1/treasuries response, got: {body_text}"
    );
}
