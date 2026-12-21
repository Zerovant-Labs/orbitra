use super::{
    auth::{
        request_fingerprint, sign_local_challenge, AuthState, IdempotencyRecord, CSRF_HEADER,
        IDEMPOTENCY_HEADER, IDEMPOTENCY_TTL_SECS, MAX_BODY_BYTES, SESSION_COOKIE_NAME,
    },
    router, router_with_state, verify_session,
};
use axum::{
    body::to_bytes,
    http::{HeaderMap, HeaderValue, Method, StatusCode},
    response::IntoResponse,
    Json, Router,
};
use orbitra_rail_common::{
    Ack, Action, ApprovalRequest, Bind, Capabilities, Challenge, ChallengeRequest, Confirm,
    CreateTreasury, Error, ErrorCode, Health, HealthResponse, Identity, Mode, NetworkId,
    NewDelegation, NewIntent, NewPolicy, Phase, PlanRequest, Prepare, ProofKind, QuoteRequest,
    Reason, Role, RouteId, Rules, Submit, User, Verify,
};
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

const PG_IMAGE: &str =
    "docker.io/library/postgres:17.12-bookworm@sha256:1eff563f6c868b9b433566e9f3cf6e5c79fbd3b95bf70ec7277d376cdbfc50d7";

const ORG_A: &str = "11111111-1111-4111-8111-111111111111";
const ORG_B: &str = "22222222-2222-4222-8222-222222222222";
const ORG_MISSING: &str = "99999999-9999-4999-8999-999999999999";

const WALLET_A_ADMIN: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const WALLET_A_OP: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";
const WALLET_A_AUDITOR: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAIAQDN56";
const WALLET_A_DEV: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAMAQDB4J";
const WALLET_A_AGENT: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAPAQB4UP";
const WALLET_A_PUBLIC: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBASAQDDYX";

const WALLET_B_ADMIN: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAUAQCJZ3";

const EVM_BENEFICIARY: &str = "0x1212121212121212121212121212121212121212";
const HASH_1: &str = "0x0000000000000000000000000000000000000000000000000000000000000001";
const HASH_2: &str = "0x0000000000000000000000000000000000000000000000000000000000000002";

const ID_A_USER_ADMIN: &str = "11111111-1111-4111-8111-000000000001";
const ID_A_USER_OP: &str = "11111111-1111-4111-8111-000000000002";
const ID_A_USER_AUD: &str = "11111111-1111-4111-8111-000000000003";
const ID_A_USER_DEV: &str = "11111111-1111-4111-8111-000000000004";
const ID_A_USER_AGENT: &str = "11111111-1111-4111-8111-000000000005";
const ID_A_USER_PUBLIC: &str = "11111111-1111-4111-8111-000000000006";

const ID_A_TREASURY: &str = "11111111-1111-4111-8111-100000000001";
const ID_A_TREASURY_2: &str = "11111111-1111-4111-8111-100000000002";
const ID_A_ACCOUNT: &str = "11111111-1111-4111-8111-200000000001";
const ID_A_POLICY: &str = "11111111-1111-4111-8111-300000000001";
const ID_A_POLICY_T2: &str = "11111111-1111-4111-8111-300000000002";
const ID_A_DELEGATION: &str = "11111111-1111-4111-8111-400000000001";
const ID_A_INTENT: &str = "11111111-1111-4111-8111-500000000001";
const ID_A_PREP: &str = "11111111-1111-4111-8111-600000000001";

const ID_B_USER_ADMIN: &str = "22222222-2222-4222-8222-000000000001";
const ID_B_TREASURY: &str = "22222222-2222-4222-8222-100000000001";
const ID_B_ACCOUNT: &str = "22222222-2222-4222-8222-200000000001";
const ID_B_POLICY: &str = "22222222-2222-4222-8222-300000000001";
const ID_B_DELEGATION: &str = "22222222-2222-4222-8222-400000000001";
const ID_B_INTENT: &str = "22222222-2222-4222-8222-500000000001";
const ID_B_PREP: &str = "22222222-2222-4222-8222-600000000001";

const IDEM_1: &str = "33333333-3333-4333-8333-000000000001";
const IDEM_2: &str = "33333333-3333-4333-8333-000000000002";

enum PgBackend {
    Docker {
        container_id: String,
    },
    Host {
        bin_dir: PathBuf,
        root_dir: PathBuf,
        data_dir: PathBuf,
        port: u16,
    },
}

enum CleanupTarget {
    Docker(String),
    Host { root_dir: PathBuf, port: u16 },
}

impl PgBackend {
    fn clone_info(&self) -> CleanupTarget {
        match self {
            PgBackend::Docker { container_id } => CleanupTarget::Docker(container_id.clone()),
            PgBackend::Host { root_dir, port, .. } => CleanupTarget::Host {
                root_dir: root_dir.clone(),
                port: *port,
            },
        }
    }
}

struct TestPgDb {
    backend: PgBackend,
}

impl Drop for TestPgDb {
    fn drop(&mut self) {
        match &self.backend {
            PgBackend::Docker { container_id } => {
                if !container_id.is_empty() {
                    let _ = Command::new("docker")
                        .args(["rm", "--force", container_id])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            }
            PgBackend::Host {
                bin_dir,
                root_dir,
                data_dir,
                ..
            } => {
                if data_dir.join("postmaster.pid").exists() {
                    let pg_ctl = host_pg_exe(bin_dir, "pg_ctl");
                    let _ = Command::new(pg_ctl)
                        .args([
                            "-D",
                            &data_dir.to_string_lossy(),
                            "-m",
                            "fast",
                            "-w",
                            "stop",
                        ])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                let _ = fs::remove_dir_all(root_dir);
            }
        }
    }
}

fn host_pg_exe(bin_dir: &Path, tool: &str) -> PathBuf {
    let exe_name = if cfg!(windows) {
        format!("{tool}.exe")
    } else {
        tool.to_owned()
    };
    bin_dir.join(exe_name)
}

fn find_host_pg17_bin() -> Option<PathBuf> {
    if std::env::var("ORBITRA_PG_DOCKER").as_deref() == Ok("1") {
        return None;
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(env_bin) = std::env::var("ORBITRA_PG_BIN") {
        if !env_bin.trim().is_empty() {
            candidates.push(PathBuf::from(env_bin.trim()));
        }
    }
    for fixed in [
        "/usr/lib/postgresql/17/bin",
        "/opt/homebrew/opt/postgresql@17/bin",
        "/usr/local/opt/postgresql@17/bin",
        r"E:\Program Files\PostgreSQL\17\bin",
        r"D:\Program Files\PostgreSQL\17\bin",
        r"C:\Program Files\PostgreSQL\17\bin",
    ] {
        candidates.push(PathBuf::from(fixed));
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            candidates.push(dir);
        }
    }
    for dir in candidates {
        let initdb = host_pg_exe(&dir, "initdb");
        let pg_ctl = host_pg_exe(&dir, "pg_ctl");
        let postgres = host_pg_exe(&dir, "postgres");
        let psql = host_pg_exe(&dir, "psql");
        if initdb.is_file() && pg_ctl.is_file() && postgres.is_file() && psql.is_file() {
            if let Ok(out) = Command::new(&postgres).arg("--version").output() {
                if out.status.success() && String::from_utf8_lossy(&out.stdout).contains(" 17.") {
                    return Some(dir);
                }
            }
        }
    }
    None
}

impl TestPgDb {
    fn start() -> Self {
        if let Some(bin_dir) = find_host_pg17_bin() {
            return Self::start_host(bin_dir);
        }
        Self::start_docker()
    }

    fn start_host(bin_dir: PathBuf) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port for host PG17");
        let port = listener.local_addr().expect("ephemeral local_addr").port();
        drop(listener);

        let root_dir =
            std::env::temp_dir().join(format!("orbitra-e06a-pg17-{}-{}", std::process::id(), port));
        let _ = fs::remove_dir_all(&root_dir);
        fs::create_dir_all(&root_dir).expect("create temp dir for host PG17");
        let data_dir = root_dir.join("data");
        let log_file = root_dir.join("server.log");

        let initdb_out = Command::new(host_pg_exe(&bin_dir, "initdb"))
            .args([
                "-U",
                "postgres",
                "-A",
                "trust",
                "--encoding=UTF8",
                "--locale=C",
                "-D",
                &data_dir.to_string_lossy(),
            ])
            .stdin(Stdio::null())
            .output()
            .expect("spawn host PG17 initdb");
        assert!(
            initdb_out.status.success(),
            "host PG17 initdb failed: stdout={} stderr={}",
            String::from_utf8_lossy(&initdb_out.stdout),
            String::from_utf8_lossy(&initdb_out.stderr)
        );

        {
            let conf_path = data_dir.join("postgresql.conf");
            let mut conf = fs::OpenOptions::new()
                .append(true)
                .open(&conf_path)
                .expect("open postgresql.conf");
            writeln!(
                conf,
                "\nlisten_addresses = '127.0.0.1'\nunix_socket_directories = ''\nport = {port}"
            )
            .expect("append host PG17 config");
            conf.sync_all().expect("flush postgresql.conf");
        }

        let guard = Self {
            backend: PgBackend::Host {
                bin_dir: bin_dir.clone(),
                root_dir: root_dir.clone(),
                data_dir: data_dir.clone(),
                port,
            },
        };

        let pg_ctl_log_path = root_dir.join("pg_ctl.log");
        let pg_ctl_out_file = fs::File::create(&pg_ctl_log_path).expect("create pg_ctl log file");
        let pg_ctl_err_file = pg_ctl_out_file
            .try_clone()
            .expect("clone pg_ctl log file handle");

        let start_status = Command::new(host_pg_exe(&bin_dir, "pg_ctl"))
            .args([
                "-D",
                &data_dir.to_string_lossy(),
                "-l",
                &log_file.to_string_lossy(),
                "-w",
                "start",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::from(pg_ctl_out_file))
            .stderr(Stdio::from(pg_ctl_err_file))
            .status()
            .expect("spawn host PG17 pg_ctl start");
        if !start_status.success() {
            let log_body = fs::read_to_string(&log_file).unwrap_or_default();
            let ctl_body = fs::read_to_string(&pg_ctl_log_path).unwrap_or_default();
            panic!(
                "host PG17 pg_ctl start failed (status={start_status}): ctl={ctl_body} log={log_body}"
            );
        }

        let probe = guard.exec_psql("SELECT 1;");
        if probe.as_deref() != Ok("1") {
            let log_body = fs::read_to_string(&log_file).unwrap_or_default();
            let ctl_body = fs::read_to_string(&pg_ctl_log_path).unwrap_or_default();
            panic!(
                "host PG17 readiness probe failed: probe={probe:?} ctl={ctl_body} log={log_body}"
            );
        }
        guard
    }

    fn start_docker() -> Self {
        let run_out = Command::new("docker")
            .args([
                "run",
                "--rm",
                "-d",
                "--network",
                "none",
                "-e",
                "POSTGRES_HOST_AUTH_METHOD=trust",
                PG_IMAGE,
            ])
            .output()
            .expect("start postgres 17 container");
        assert!(
            run_out.status.success(),
            "docker run failed: {}",
            String::from_utf8_lossy(&run_out.stderr)
        );
        let container_id = String::from_utf8_lossy(&run_out.stdout).trim().to_owned();
        assert!(!container_id.is_empty(), "container id must be non-empty");
        let guard = Self {
            backend: PgBackend::Docker {
                container_id: container_id.clone(),
            },
        };

        let mut ready = false;
        for _ in 0..60 {
            let status = Command::new("docker")
                .args([
                    "exec",
                    &container_id,
                    "pg_isready",
                    "-U",
                    "postgres",
                    "-d",
                    "postgres",
                    "-h",
                    "127.0.0.1",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .expect("run pg_isready");
            if status.success() {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(ready, "postgres 17 container did not become ready in time");
        guard
    }

    fn exec_psql(&self, sql: &str) -> Result<String, String> {
        let mut child = match &self.backend {
            PgBackend::Docker { container_id } => Command::new("docker")
                .args([
                    "exec",
                    "-i",
                    container_id,
                    "psql",
                    "-XAtq",
                    "-U",
                    "postgres",
                    "-d",
                    "postgres",
                    "-v",
                    "ON_ERROR_STOP=1",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("failed to spawn docker exec psql: {e}"))?,
            PgBackend::Host { bin_dir, port, .. } => Command::new(host_pg_exe(bin_dir, "psql"))
                .args([
                    "-XAtq",
                    "-h",
                    "127.0.0.1",
                    "-p",
                    &port.to_string(),
                    "-U",
                    "postgres",
                    "-d",
                    "postgres",
                    "-v",
                    "ON_ERROR_STOP=1",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("failed to spawn host psql: {e}"))?,
        };

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(sql.as_bytes())
                .map_err(|e| format!("failed to write SQL to psql stdin: {e}"))?;
        }

        let output = child
            .wait_with_output()
            .map_err(|e| format!("failed to wait on psql: {e}"))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout)
                .replace("\r\n", "\n")
                .trim()
                .to_owned())
        } else {
            Err(format!(
                "psql failed (status={}): stdout={} stderr={}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ))
        }
    }

    fn verify_cleaned_up(self) {
        match self.backend.clone_info() {
            CleanupTarget::Docker(removed_id) => {
                drop(self);
                let inspect_after = Command::new("docker")
                    .args(["inspect", &removed_id])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .expect("docker inspect after cleanup");
                assert!(
                    !inspect_after.success(),
                    "disposable postgres container must be removed after test"
                );
            }
            CleanupTarget::Host { root_dir, port } => {
                drop(self);
                assert!(
                    TcpStream::connect_timeout(
                        &SocketAddr::from(([127, 0, 0, 1], port)),
                        Duration::from_millis(200),
                    )
                    .is_err(),
                    "disposable host postgres server must stop listening on port {port}"
                );
                assert!(
                    !root_dir.exists(),
                    "disposable host postgres directory {} must be removed",
                    root_dir.display()
                );
            }
        }
    }
}

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn t_021_fresh_db_rls_views_and_composite_fk_isolation() {
    let root = repo_root();
    let sql_0001 = std::fs::read_to_string(root.join("migrations/0001_foundation.sql"))
        .expect("read 0001_foundation.sql");
    let sql_0002 = std::fs::read_to_string(root.join("migrations/0002_projection.sql"))
        .expect("read 0002_projection.sql");

    let guard = TestPgDb::start();

    guard
        .exec_psql(&sql_0001)
        .expect("apply 0001_foundation.sql");
    guard
        .exec_psql(&sql_0002)
        .expect("apply 0002_projection.sql");

    // 1. Verify all 34 tables have forced RLS enabled.
    let rls_count = guard.exec_psql(
        "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'public' AND c.relkind = 'r' AND c.relrowsecurity AND c.relforcerowsecurity;",
    )
    .expect("count RLS tables");
    assert_eq!(rls_count, "34", "expected 34 forced-RLS tables");

    // 2. Verify partial indexes orb_active, orb_head, orb_nonce, orb_ready exist.
    let idx_names = guard
        .exec_psql(
            "SELECT indexname FROM pg_indexes WHERE schemaname = 'public' \
         AND indexname IN ('orb_active', 'orb_head', 'orb_nonce', 'orb_ready') ORDER BY indexname;",
        )
        .expect("check partial indexes");
    assert_eq!(idx_names, "orb_active\norb_head\norb_nonce\norb_ready");

    // 3. Verify all 3 projection views have security_invoker=true.
    let view_opts = guard
        .exec_psql(
            "SELECT c.relname || ':' || COALESCE(array_to_string(c.reloptions, ','), '') \
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'public' AND c.relkind = 'v' ORDER BY c.relname;",
        )
        .expect("check projection views");
    assert_eq!(
        view_opts,
        "orb_balance_projection:security_invoker=true\n\
         orb_intent_timeline_projection:security_invoker=true\n\
         orb_outbox_queue_projection:security_invoker=true"
    );

    // 4. Seed two independent tenants (org_a and org_b) across core tables & view sources.
    let seed_sql = format!(
        r#"
INSERT INTO orb_organization (id, name, created_at) VALUES
  ('{ORG_A}', 'Tenant Alpha', '2026-12-18T12:00:00Z'),
  ('{ORG_B}', 'Tenant Beta', '2026-12-18T12:00:00Z');

INSERT INTO orb_user (id, org_id, wallet, role, enabled) VALUES
  ('{ID_A_USER_ADMIN}', '{ORG_A}', '{WALLET_A_ADMIN}', 'ADMIN', true),
  ('{ID_B_USER_ADMIN}', '{ORG_B}', '{WALLET_B_ADMIN}', 'ADMIN', true);

INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) VALUES
  ('{ID_A_TREASURY}', '{ORG_A}', 'Alpha Treasury', 'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4', '{HASH_1}', false, '2026-12-18T12:00:00Z'),
  ('{ID_B_TREASURY}', '{ORG_B}', 'Beta Treasury', 'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4', '{HASH_2}', false, '2026-12-18T12:00:00Z');

INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled) VALUES
  ('{ID_A_ACCOUNT}', '{ORG_A}', '{ID_A_TREASURY}', 'stellar:testnet', '{WALLET_A_ADMIN}', '2026-12-18T12:00:00Z', true),
  ('{ID_B_ACCOUNT}', '{ORG_B}', '{ID_B_TREASURY}', 'stellar:testnet', '{WALLET_B_ADMIN}', '2026-12-18T12:00:00Z', true);

INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) VALUES
  ('{ID_A_POLICY}', '{ORG_A}', '{ID_A_TREASURY}', 1, '{{"start":"2026-12-18T12:00:00Z","end":"2026-12-19T12:00:00Z","threshold":1,"asset":"USDC","daily":"100","perIntent":"50","exposure":"200"}}'::jsonb, '{HASH_1}', 'ACTIVE'),
  ('{ID_B_POLICY}', '{ORG_B}', '{ID_B_TREASURY}', 1, '{{"start":"2026-12-18T12:00:00Z","end":"2026-12-19T12:00:00Z","threshold":1,"asset":"USDC","daily":"100","perIntent":"50","exposure":"200"}}'::jsonb, '{HASH_2}', 'ACTIVE');

INSERT INTO orb_quote (id, org_id, treasury_id, account_id, route, asset, gross, beneficiary, action, destination_asset, fee, fee_cap, native_asset, native_cap, minimum, expires_at, snapshot) VALUES
  ('11111111-1111-4111-8111-700000000001', '{ORG_A}', '{ID_A_TREASURY}', '{ID_A_ACCOUNT}', 'cctp-stellar-sepolia-usdc-v1', 'USDC_STELLAR', 10000000, '{EVM_BENEFICIARY}', 'REFERENCE_DEPOSIT', 'USDC_SEPOLIA', 5000, 60000, 'XLM', 5000000, 994000, '2026-12-18T12:02:00Z', '{HASH_1}'),
  ('22222222-2222-4222-8222-700000000001', '{ORG_B}', '{ID_B_TREASURY}', '{ID_B_ACCOUNT}', 'cctp-stellar-sepolia-usdc-v1', 'USDC_STELLAR', 20000000, '{EVM_BENEFICIARY}', 'REFERENCE_DEPOSIT', 'USDC_SEPOLIA', 5000, 60000, 'XLM', 5000000, 1994000, '2026-12-18T12:02:00Z', '{HASH_2}');

INSERT INTO orb_intent (id, org_id, treasury_id, quote_id, policy_id, proposer_id, nonce, digest, deadline, status, revision) VALUES
  ('{ID_A_INTENT}', '{ORG_A}', '{ID_A_TREASURY}', '11111111-1111-4111-8111-700000000001', '{ID_A_POLICY}', '{ID_A_USER_ADMIN}', '{HASH_1}', '{HASH_1}', '2026-12-18T12:02:00Z', 'RESERVED', 1),
  ('{ID_B_INTENT}', '{ORG_B}', '{ID_B_TREASURY}', '22222222-2222-4222-8222-700000000001', '{ID_B_POLICY}', '{ID_B_USER_ADMIN}', '{HASH_2}', '{HASH_2}', '2026-12-18T12:02:00Z', 'RESERVED', 1);

INSERT INTO orb_reservation (id, org_id, intent_id, gross, asset, expires_at, state) VALUES
  ('11111111-1111-4111-8111-800000000001', '{ORG_A}', '{ID_A_INTENT}', 10000000, 'USDC_STELLAR', '2026-12-18T12:02:00Z', 'HELD'),
  ('22222222-2222-4222-8222-800000000001', '{ORG_B}', '{ID_B_INTENT}', 20000000, 'USDC_STELLAR', '2026-12-18T12:02:00Z', 'HELD');

INSERT INTO orb_balance_observation (id, org_id, treasury_id, account_id, asset, height, block_hash, observed, observed_at) VALUES
  ('11111111-1111-4111-8111-900000000001', '{ORG_A}', '{ID_A_TREASURY}', '{ID_A_ACCOUNT}', 'USDC_STELLAR', 100, '{HASH_1}', 50000000, '2026-12-18T12:00:00Z'),
  ('22222222-2222-4222-8222-900000000001', '{ORG_B}', '{ID_B_TREASURY}', '{ID_B_ACCOUNT}', 'USDC_STELLAR', 100, '{HASH_2}', 90000000, '2026-12-18T12:00:00Z');

INSERT INTO orb_transition (id, org_id, subject_id, machine, prior, next, actor, type, revision, evidence_id, attempt, effective_at, observed_at) VALUES
  ('11111111-1111-4111-8111-a00000000001', '{ORG_A}', '{ID_A_INTENT}', 'proposal', 'NONE', 'DRAFT', 'ADMIN', 'orbitra.proposal.draft.v1', 1, '{HASH_1}', 1, '2026-12-18T12:00:00Z', '2026-12-18T12:00:00Z'),
  ('22222222-2222-4222-8222-a00000000001', '{ORG_B}', '{ID_B_INTENT}', 'proposal', 'NONE', 'DRAFT', 'ADMIN', 'orbitra.proposal.draft.v1', 1, '{HASH_2}', 1, '2026-12-18T12:00:00Z', '2026-12-18T12:00:00Z');

INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) VALUES
  ('11111111-1111-4111-8111-b00000000001', '{ORG_A}', 'observe.source', '{HASH_1}', '{ID_A_INTENT}', '2026-12-18T12:00:00Z', '1970-01-01T00:00:00Z', 0, 'PENDING'),
  ('22222222-2222-4222-8222-b00000000001', '{ORG_B}', 'observe.source', '{HASH_2}', '{ID_B_INTENT}', '2026-12-18T12:00:00Z', '1970-01-01T00:00:00Z', 0, 'PENDING');
"#
    );
    guard.exec_psql(&seed_sql).expect("seed two tenants");

    // 5. As orbitra_runtime without orbitra.org set, all tables and views must return 0 rows.
    let unset_counts = guard
        .exec_psql(
            "BEGIN; SET LOCAL ROLE orbitra_runtime; \
         SELECT (SELECT count(*) FROM orb_organization) || ',' || \
                (SELECT count(*) FROM orb_treasury) || ',' || \
                (SELECT count(*) FROM orb_intent) || ',' || \
                (SELECT count(*) FROM orb_balance_projection) || ',' || \
                (SELECT count(*) FROM orb_intent_timeline_projection) || ',' || \
                (SELECT count(*) FROM orb_outbox_queue_projection); \
         COMMIT;",
        )
        .expect("query without orbitra.org");
    assert_eq!(
        unset_counts, "0,0,0,0,0,0",
        "expected empty reads when orbitra.org is unset"
    );

    // 6. As orbitra_runtime with orbitra.org = ORG_A, verify zero ORG_B rows leak across tables and views.
    let org_a_check = guard.exec_psql(
        &format!(
            "BEGIN; SET LOCAL ROLE orbitra_runtime; SELECT set_config('orbitra.org', '{ORG_A}', true); \
             SELECT (SELECT count(*) FROM orb_organization) || ',' || \
                    (SELECT count(*) FROM orb_organization WHERE id <> '{ORG_A}') || ',' || \
                    (SELECT count(*) FROM orb_intent WHERE org_id = '{ORG_A}') || ',' || \
                    (SELECT count(*) FROM orb_intent WHERE org_id = '{ORG_B}') || ',' || \
                    (SELECT count(*) || ':' || COALESCE(MAX(available::text), '') FROM orb_balance_projection WHERE org_id = '{ORG_A}') || ',' || \
                    (SELECT count(*) FROM orb_balance_projection WHERE org_id <> '{ORG_A}') || ',' || \
                    (SELECT count(*) FROM orb_intent_timeline_projection WHERE org_id = '{ORG_A}') || ',' || \
                    (SELECT count(*) FROM orb_intent_timeline_projection WHERE org_id <> '{ORG_A}') || ',' || \
                    (SELECT count(*) FROM orb_outbox_queue_projection WHERE org_id = '{ORG_A}') || ',' || \
                    (SELECT count(*) FROM orb_outbox_queue_projection WHERE org_id <> '{ORG_A}'); \
             COMMIT;"
        ),
    )
    .expect("query as org_a");
    assert_eq!(
        org_a_check,
        format!("{ORG_A}\n1,0,1,0,1:40000000,0,1,0,1,0")
    );

    // 7. As orbitra_runtime with orbitra.org = ORG_B, verify zero ORG_A rows leak.
    let org_b_check = guard.exec_psql(
        &format!(
            "BEGIN; SET LOCAL ROLE orbitra_runtime; SELECT set_config('orbitra.org', '{ORG_B}', true); \
             SELECT (SELECT count(*) FROM orb_organization WHERE id = '{ORG_B}') || ',' || \
                    (SELECT count(*) FROM orb_organization WHERE id = '{ORG_A}') || ',' || \
                    (SELECT available::text FROM orb_balance_projection) || ',' || \
                    (SELECT intent_id::text FROM orb_intent_timeline_projection) || ',' || \
                    (SELECT subject_id::text FROM orb_outbox_queue_projection); \
             COMMIT;"
        ),
    )
    .expect("query as org_b");
    assert_eq!(
        org_b_check,
        format!("{ORG_B}\n1,0,70000000,{ID_B_INTENT},{ID_B_INTENT}")
    );

    // 8. Composite FK must reject cross-tenant insert even under superuser (RLS bypassed).
    let cross_fk_err = guard.exec_psql(
        &format!(
            "INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) VALUES \
             ('11111111-1111-4111-8111-c00000000001', '{ORG_A}', '{ID_B_TREASURY}', 99, \
              '{{\"start\":\"2026-12-18T12:00:00Z\",\"end\":\"2026-12-19T12:00:00Z\",\"threshold\":1,\"asset\":\"USDC\",\"daily\":\"100\",\"perIntent\":\"50\",\"exposure\":\"200\"}}'::jsonb, \
              '{HASH_1}', 'DRAFT');"
        ),
    )
    .expect_err("composite FK must reject foreign treasury under org_a");
    assert!(
        cross_fk_err.contains("foreign key constraint"),
        "expected FK violation, got: {cross_fk_err}"
    );

    // 9. RLS WITH CHECK must reject inserting foreign org_id under orbitra_runtime.
    let rls_write_err = guard.exec_psql(
        &format!(
            "BEGIN; SET LOCAL ROLE orbitra_runtime; SELECT set_config('orbitra.org', '{ORG_A}', true); \
             INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) VALUES \
             ('22222222-2222-4222-8222-c00000000002', '{ORG_B}', 'Spoof', 'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4', \
              '0x0000000000000000000000000000000000000000000000000000000000000009', false, '2026-12-18T12:00:00Z'); \
             COMMIT;"
        ),
    )
    .expect_err("RLS WITH CHECK must reject cross-tenant insert");
    assert!(
        rls_write_err.contains("row-level security"),
        "expected RLS violation, got: {rls_write_err}"
    );

    // 10. H webhook tables have no grants to orbitra_runtime.
    let webhook_err = guard.exec_psql(
        "BEGIN; SET LOCAL ROLE orbitra_runtime; SELECT count(*) FROM orb_webhook_subscription; COMMIT;",
    )
    .expect_err("webhook table must deny orbitra_runtime");
    assert!(
        webhook_err.contains("permission denied"),
        "expected permission denied on webhook table, got: {webhook_err}"
    );

    // 11. Verify cleanup removes the container or stops the host cluster cleanly.
    guard.verify_cleaned_up();
}

struct HttpResp {
    status: StatusCode,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResp {
    fn header_values(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.header_values(name).into_iter().next()
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn error(&self) -> Error {
        Json::<Error>::from_bytes(&self.body)
            .map(|Json(e)| e)
            .unwrap_or_else(|err| {
                panic!(
                    "expected canonical Error JSON (status={}), got {:?} ({})",
                    self.status,
                    self.text(),
                    err
                )
            })
    }
}

async fn spawn_server(app: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind 127.0.0.1:0");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

async fn send_http(
    addr: SocketAddr,
    method: &str,
    path_and_query: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> HttpResp {
    let method = method.to_owned();
    let path_and_query = path_and_query.to_owned();
    let owned_headers: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    let owned_body = body.map(|b| b.to_vec());

    tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect(addr).expect("connect to test server");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("set read timeout");
        let mut req_buf = format!(
            "{method} {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n"
        );
        let mut has_content_length = false;
        for (k, v) in &owned_headers {
            if k.eq_ignore_ascii_case("content-length") {
                has_content_length = true;
            }
            req_buf.push_str(&format!("{k}: {v}\r\n"));
        }
        if let Some(ref b) = owned_body {
            if !has_content_length {
                req_buf.push_str(&format!("Content-Length: {}\r\n", b.len()));
            }
        }
        req_buf.push_str("\r\n");
        stream
            .write_all(req_buf.as_bytes())
            .expect("write request head");
        if let Some(ref b) = owned_body {
            stream.write_all(b).expect("write request body");
        }
        stream.flush().expect("flush request");

        let mut raw = Vec::new();
        if let Err(e) = stream.read_to_end(&mut raw) {
            // Server may RST after an early reject (413) with unread body; tolerate only once a full response arrived.
            let complete = raw
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .is_some_and(|i| {
                    let head = String::from_utf8_lossy(&raw[..i]).to_ascii_lowercase();
                    head.lines()
                        .find_map(|l| {
                            l.strip_prefix("content-length:")?
                                .trim()
                                .parse::<usize>()
                                .ok()
                        })
                        .is_some_and(|n| raw.len() >= i + 4 + n)
                });
            if !(e.kind() == std::io::ErrorKind::ConnectionReset && complete) {
                panic!("read http response: {e:?}");
            }
        }
        parse_http_response(&raw)
    })
    .await
    .expect("spawn_blocking http")
}

fn parse_http_response(raw: &[u8]) -> HttpResp {
    let split_idx = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP header separator");
    let head = std::str::from_utf8(&raw[..split_idx]).expect("UTF-8 HTTP headers");
    let raw_body = &raw[split_idx + 4..];

    let mut lines = head.split("\r\n");
    let status_line = lines.next().expect("HTTP status line");
    let code_str = status_line
        .split_whitespace()
        .nth(1)
        .expect("HTTP status code");
    let status = StatusCode::from_u16(code_str.parse::<u16>().expect("u16 status")).unwrap();

    let mut headers = Vec::new();
    let mut is_chunked = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let name = k.trim().to_owned();
            let val = v.trim().to_owned();
            if name.eq_ignore_ascii_case("transfer-encoding")
                && val.to_ascii_lowercase().contains("chunked")
            {
                is_chunked = true;
            }
            headers.push((name, val));
        }
    }

    let body = if is_chunked {
        decode_chunked(raw_body)
    } else {
        raw_body.to_vec()
    };

    HttpResp {
        status,
        headers,
        body,
    }
}

fn decode_chunked(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(pos) = data.windows(2).position(|w| w == b"\r\n") {
        let size_str = std::str::from_utf8(&data[..pos]).unwrap().trim();
        let size_hex = size_str.split(';').next().unwrap();
        let size = usize::from_str_radix(size_hex, 16).unwrap();
        data = &data[pos + 2..];
        if size == 0 {
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
    out
}

async fn to_json_bytes<T: IntoResponse>(val: T) -> Vec<u8> {
    to_bytes(val.into_response().into_body(), 1_048_576)
        .await
        .expect("serialize json")
        .to_vec()
}

fn seeded_two_tenant_state() -> AuthState {
    let state = AuthState::empty("http://localhost:3000");
    state.set_fixed_now_secs(1_797_595_200); // 2026-12-18T12:00:00Z

    state.seed_org(ORG_A, "Tenant Alpha");
    state.seed_org(ORG_B, "Tenant Beta");

    for (id, org, wallet, role) in [
        (ID_A_USER_ADMIN, ORG_A, WALLET_A_ADMIN, Role::Admin),
        (ID_A_USER_OP, ORG_A, WALLET_A_OP, Role::Operator),
        (ID_A_USER_AUD, ORG_A, WALLET_A_AUDITOR, Role::Auditor),
        (ID_A_USER_DEV, ORG_A, WALLET_A_DEV, Role::Developer),
        (ID_A_USER_AGENT, ORG_A, WALLET_A_AGENT, Role::Agent),
        (ID_A_USER_PUBLIC, ORG_A, WALLET_A_PUBLIC, Role::Public),
        (ID_B_USER_ADMIN, ORG_B, WALLET_B_ADMIN, Role::Admin),
    ] {
        state.seed_user(User {
            id: id.to_owned(),
            org_id: org.to_owned(),
            wallet: wallet.to_owned(),
            role,
            enabled: true,
        });
    }

    state.seed_treasury(ORG_A, ID_A_TREASURY);
    state.seed_treasury(ORG_A, ID_A_TREASURY_2);
    state.seed_account(ORG_A, ID_A_TREASURY, ID_A_ACCOUNT);
    state.seed_policy(ORG_A, ID_A_TREASURY, ID_A_POLICY);
    state.seed_policy(ORG_A, ID_A_TREASURY_2, ID_A_POLICY_T2);
    state.seed_delegation(ORG_A, ID_A_TREASURY, ID_A_DELEGATION, ID_A_USER_AGENT, true);
    state.seed_intent(ORG_A, ID_A_TREASURY, ID_A_INTENT);
    state.seed_preparation(ORG_A, ID_A_INTENT, ID_A_PREP);

    state.seed_treasury(ORG_B, ID_B_TREASURY);
    state.seed_account(ORG_B, ID_B_TREASURY, ID_B_ACCOUNT);
    state.seed_policy(ORG_B, ID_B_TREASURY, ID_B_POLICY);
    state.seed_delegation(ORG_B, ID_B_TREASURY, ID_B_DELEGATION, ID_B_USER_ADMIN, true);
    state.seed_intent(ORG_B, ID_B_TREASURY, ID_B_INTENT);
    state.seed_preparation(ORG_B, ID_B_INTENT, ID_B_PREP);

    state
}

async fn login(addr: SocketAddr, org_id: &str, wallet: &str) -> (String, String, Identity) {
    let req_body = to_json_bytes(Json(ChallengeRequest {
        org_id: org_id.to_owned(),
        wallet: wallet.to_owned(),
        kind: ProofKind::Sep10,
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
        Some(&req_body),
    )
    .await;
    assert_eq!(ch_resp.status, StatusCode::OK, "challenge status");
    let ch = Json::<Challenge>::from_bytes(&ch_resp.body)
        .expect("challenge json")
        .0;

    let sig = sign_local_challenge(wallet, &ch.payload);
    let verify_body = to_json_bytes(Json(Verify {
        challenge_id: ch.id,
        signature: sig,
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
        Some(&verify_body),
    )
    .await;
    assert_eq!(v_resp.status, StatusCode::OK, "verify status");
    let set_cookie = v_resp
        .header("set-cookie")
        .expect("Set-Cookie header on verify");
    assert!(set_cookie.contains(SESSION_COOKIE_NAME));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Strict"));
    assert!(set_cookie.contains("Secure"));
    assert!(set_cookie.contains("Path=/"));

    let cookie_kv = set_cookie.split(';').next().unwrap().to_owned();
    let csrf = v_resp
        .header(CSRF_HEADER)
        .expect("X-Orbitra-CSRF header on verify")
        .to_owned();
    let identity = Json::<Identity>::from_bytes(&v_resp.body)
        .expect("identity json")
        .0;
    (cookie_kv, csrf, identity)
}

#[tokio::test]
async fn t_020_auth_roles_csrf_org_isolation_and_all_48_h_routes() {
    // 0. Ensure default router() builds cleanly and serves /healthz + /readyz.
    let default_addr = spawn_server(router()).await;
    let h_resp = send_http(default_addr, "GET", "/healthz", &[], None).await;
    assert_eq!(h_resp.status, StatusCode::OK);
    let h = Json::<HealthResponse>::from_bytes(&h_resp.body).unwrap().0;
    assert_eq!(h.status, Health::Ok);

    let r_resp = send_http(default_addr, "GET", "/readyz", &[], None).await;
    assert_eq!(r_resp.status, StatusCode::SERVICE_UNAVAILABLE);
    let r = Json::<HealthResponse>::from_bytes(&r_resp.body).unwrap().0;
    assert_eq!(r.status, Health::Degraded);

    // 1. Spawn two-tenant server for full T-020 verification.
    let state = seeded_two_tenant_state();
    let addr = spawn_server(router_with_state(state.clone())).await;

    // Public endpoints API-03..API-06
    let cap_resp = send_http(addr, "GET", "/api/v1/capabilities", &[], None).await;
    assert_eq!(cap_resp.status, StatusCode::OK);
    let caps = Json::<Capabilities>::from_bytes(&cap_resp.body).unwrap().0;
    assert_eq!(caps.mode, Mode::Local);
    assert!(!caps.webhooks);

    let net_resp = send_http(addr, "GET", "/api/v1/networks?limit=1", &[], None).await;
    assert_eq!(net_resp.status, StatusCode::OK);
    let net_text = net_resp.text();
    assert!(net_text.contains("\"stellar:testnet\"") && net_text.contains("\"next\":"));
    let cursor_marker = net_text
        .split("\"next\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_ne!(cursor_marker, "END");
    let net_page2 = send_http(
        addr,
        "GET",
        &format!("/api/v1/networks?limit=1&cursor={cursor_marker}"),
        &[],
        None,
    )
    .await;
    assert_eq!(net_page2.status, StatusCode::OK);
    assert!(net_page2.text().contains("\"next\":\"END\""));

    let bad_limit = send_http(addr, "GET", "/api/v1/networks?limit=0", &[], None).await;
    assert_eq!(bad_limit.status, StatusCode::BAD_REQUEST);
    assert_eq!(bad_limit.error().code, ErrorCode::InvalidRequest);

    let asset_resp = send_http(addr, "GET", "/api/v1/assets", &[], None).await;
    assert_eq!(asset_resp.status, StatusCode::OK);
    assert!(asset_resp.text().contains("\"USDC\""));

    let route_resp = send_http(addr, "GET", "/api/v1/routes", &[], None).await;
    assert_eq!(route_resp.status, StatusCode::OK);
    assert!(route_resp.text().contains("\"available\":false"));

    // 2. Negative auth & challenge checks (wrong org, PUBLIC role, SIWE primary login, invalid StrKey, replay, expired)
    let sessions_before = state.session_count();
    let challenges_before = state.challenge_count();

    let wrong_org_ch = to_json_bytes(Json(ChallengeRequest {
        org_id: ORG_MISSING.to_owned(),
        wallet: WALLET_A_ADMIN.to_owned(),
        kind: ProofKind::Sep10,
    }))
    .await;
    let resp = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[("Content-Type", "application/json")],
        Some(&wrong_org_ch),
    )
    .await;
    assert_eq!(resp.status, StatusCode::NOT_FOUND);
    assert_eq!(resp.error().code, ErrorCode::NotFound);
    assert_eq!(
        state.challenge_count(),
        challenges_before,
        "zero writes on wrong org"
    );

    // Wrong wallet for org_a (belongs to org_b)
    let foreign_wallet_ch = to_json_bytes(Json(ChallengeRequest {
        org_id: ORG_A.to_owned(),
        wallet: WALLET_B_ADMIN.to_owned(),
        kind: ProofKind::Sep10,
    }))
    .await;
    let resp = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[("Content-Type", "application/json")],
        Some(&foreign_wallet_ch),
    )
    .await;
    assert_eq!(resp.status, StatusCode::NOT_FOUND);
    assert_eq!(state.challenge_count(), challenges_before);

    // PUBLIC user cannot obtain login challenge
    let public_ch = to_json_bytes(Json(ChallengeRequest {
        org_id: ORG_A.to_owned(),
        wallet: WALLET_A_PUBLIC.to_owned(),
        kind: ProofKind::Sep10,
    }))
    .await;
    let resp = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[("Content-Type", "application/json")],
        Some(&public_ch),
    )
    .await;
    assert_eq!(resp.status, StatusCode::FORBIDDEN);
    assert_eq!(resp.error().code, ErrorCode::Forbidden);

    // SIWE rejected as primary login
    let siwe_ch = to_json_bytes(Json(ChallengeRequest {
        org_id: ORG_A.to_owned(),
        wallet: EVM_BENEFICIARY.to_owned(),
        kind: ProofKind::Siwe,
    }))
    .await;
    let resp = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[("Content-Type", "application/json")],
        Some(&siwe_ch),
    )
    .await;
    assert_eq!(resp.status, StatusCode::FORBIDDEN);

    // Invalid Stellar StrKey checksum rejected
    let bad_strkey_ch = to_json_bytes(Json(ChallengeRequest {
        org_id: ORG_A.to_owned(),
        wallet: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHB".to_owned(),
        kind: ProofKind::Sep10,
    }))
    .await;
    let resp = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[("Content-Type", "application/json")],
        Some(&bad_strkey_ch),
    )
    .await;
    assert_eq!(resp.status, StatusCode::BAD_REQUEST);

    // Hostile Origin rejected
    let resp = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "https://evil.example"),
        ],
        Some(&wrong_org_ch),
    )
    .await;
    assert_eq!(resp.status, StatusCode::FORBIDDEN);

    // Single-use challenge consumption & replay rejection
    let good_ch_req = to_json_bytes(Json(ChallengeRequest {
        org_id: ORG_A.to_owned(),
        wallet: WALLET_A_ADMIN.to_owned(),
        kind: ProofKind::Sep10,
    }))
    .await;
    let ch_ok = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[("Content-Type", "application/json")],
        Some(&good_ch_req),
    )
    .await;
    assert_eq!(ch_ok.status, StatusCode::OK);
    let ch_obj = Json::<Challenge>::from_bytes(&ch_ok.body).unwrap().0;

    // Bad proof fails with 422 INVALID_PROOF and creates zero sessions
    let bad_sig_body = to_json_bytes(Json(Verify {
        challenge_id: ch_obj.id.clone(),
        signature: sign_local_challenge(WALLET_A_OP, &ch_obj.payload),
    }))
    .await;
    let bad_verify = send_http(
        addr,
        "POST",
        "/api/v1/auth/verify",
        &[("Content-Type", "application/json")],
        Some(&bad_sig_body),
    )
    .await;
    assert_eq!(bad_verify.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_verify.error().code, ErrorCode::InvalidProof);
    assert_eq!(state.session_count(), sessions_before);

    // Valid proof creates 1 session
    let good_sig_body = to_json_bytes(Json(Verify {
        challenge_id: ch_obj.id.clone(),
        signature: sign_local_challenge(WALLET_A_ADMIN, &ch_obj.payload),
    }))
    .await;
    let ok_verify = send_http(
        addr,
        "POST",
        "/api/v1/auth/verify",
        &[("Content-Type", "application/json")],
        Some(&good_sig_body),
    )
    .await;
    assert_eq!(ok_verify.status, StatusCode::OK);
    assert_eq!(state.session_count(), sessions_before + 1);

    // Replay of same challengeId fails with 401 SESSION_REQUIRED and creates zero new sessions
    let replay_verify = send_http(
        addr,
        "POST",
        "/api/v1/auth/verify",
        &[("Content-Type", "application/json")],
        Some(&good_sig_body),
    )
    .await;
    assert_eq!(replay_verify.status, StatusCode::UNAUTHORIZED);
    assert_eq!(replay_verify.error().code, ErrorCode::SessionRequired);
    assert_eq!(state.session_count(), sessions_before + 1);

    // Expired challenge (>120s) fails with 401 SESSION_REQUIRED
    let ch_exp = send_http(
        addr,
        "POST",
        "/api/v1/auth/challenge",
        &[("Content-Type", "application/json")],
        Some(&good_ch_req),
    )
    .await;
    let ch_exp_obj = Json::<Challenge>::from_bytes(&ch_exp.body).unwrap().0;
    let exp_sig_body = to_json_bytes(Json(Verify {
        challenge_id: ch_exp_obj.id,
        signature: sign_local_challenge(WALLET_A_ADMIN, &ch_exp_obj.payload),
    }))
    .await;
    state.advance_time_secs(121);
    let exp_verify = send_http(
        addr,
        "POST",
        "/api/v1/auth/verify",
        &[("Content-Type", "application/json")],
        Some(&exp_sig_body),
    )
    .await;
    assert_eq!(exp_verify.status, StatusCode::UNAUTHORIZED);
    assert_eq!(state.session_count(), sessions_before + 1);

    // 3. Verify login session, direct verify_session check, session expiry & logout
    let (cookie_admin_initial, _, id_admin_a) = login(addr, ORG_A, WALLET_A_ADMIN).await;
    assert_eq!(id_admin_a.user.role, Role::Admin);

    // Direct verify_session test
    let mut hdrs = HeaderMap::new();
    hdrs.insert(
        "cookie",
        HeaderValue::from_str(&cookie_admin_initial).unwrap(),
    );
    let verified = verify_session(&state, &hdrs, "trace-1").expect("direct verify_session");
    assert_eq!(verified.user.org_id, ORG_A);
    assert_eq!(verified.user.role, Role::Admin);

    // /api/v1/me without cookie -> 401
    let unauth_me = send_http(addr, "GET", "/api/v1/me", &[], None).await;
    assert_eq!(unauth_me.status, StatusCode::UNAUTHORIZED);
    assert_eq!(unauth_me.error().code, ErrorCode::SessionRequired);

    // /api/v1/me with cookie -> 200
    let ok_me = send_http(
        addr,
        "GET",
        "/api/v1/me",
        &[("Cookie", &cookie_admin_initial)],
        None,
    )
    .await;
    assert_eq!(ok_me.status, StatusCode::OK);
    assert_eq!(ok_me.header("cache-control"), Some("no-store"));

    // Session idle expiration test (>900s) using a throwaway session
    let (cookie_exp, csrf_exp, _) = login(addr, ORG_A, WALLET_A_OP).await;
    state.advance_time_secs(901);
    let expired_me = send_http(addr, "GET", "/api/v1/me", &[("Cookie", &cookie_exp)], None).await;
    assert_eq!(expired_me.status, StatusCode::UNAUTHORIZED);
    // Log in fresh sessions for all roles after clock advance
    let (cookie_admin_a, csrf_admin_a, _) = login(addr, ORG_A, WALLET_A_ADMIN).await;
    let (cookie_op_a, csrf_op_a, _) = login(addr, ORG_A, WALLET_A_OP).await;
    let (cookie_aud_a, csrf_aud_a, _) = login(addr, ORG_A, WALLET_A_AUDITOR).await;
    let (cookie_dev_a, csrf_dev_a, _) = login(addr, ORG_A, WALLET_A_DEV).await;
    let (cookie_agent_a, csrf_agent_a, _) = login(addr, ORG_A, WALLET_A_AGENT).await;

    // Logout revokes session & clears cookie
    let (cookie_out, csrf_out, _) = login(addr, ORG_A, WALLET_A_DEV).await;
    let logout_resp = send_http(
        addr,
        "POST",
        "/api/v1/auth/logout",
        &[
            ("Cookie", &cookie_out),
            ("X-Orbitra-CSRF", &csrf_out),
            (IDEMPOTENCY_HEADER, IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(b"{}"),
    )
    .await;
    assert_eq!(logout_resp.status, StatusCode::OK);
    let ack = Json::<Ack>::from_bytes(&logout_resp.body).unwrap().0;
    assert!(ack.accepted);
    assert!(logout_resp
        .header("set-cookie")
        .unwrap()
        .contains("Max-Age=0"));
    let after_logout_me =
        send_http(addr, "GET", "/api/v1/me", &[("Cookie", &cookie_out)], None).await;
    assert_eq!(after_logout_me.status, StatusCode::UNAUTHORIZED);
    let _ = csrf_exp;

    // 4. CSRF, Origin, Body Limit (64 KiB -> 413 TOO_LARGE), Idempotency Mismatch (409)
    let create_treasury_body = to_json_bytes(Json(CreateTreasury {
        name: "Alpha Ops".to_owned(),
        admins: vec![WALLET_A_ADMIN.to_owned()],
        operators: vec![WALLET_A_OP.to_owned()],
    }))
    .await;

    // Missing CSRF -> 403
    let no_csrf = send_http(
        addr,
        "POST",
        "/api/v1/treasuries",
        &[
            ("Cookie", &cookie_admin_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&create_treasury_body),
    )
    .await;
    assert_eq!(no_csrf.status, StatusCode::FORBIDDEN);
    assert_eq!(no_csrf.error().code, ErrorCode::Forbidden);

    // Wrong CSRF -> 403
    let bad_csrf = send_http(
        addr,
        "POST",
        "/api/v1/treasuries",
        &[
            ("Cookie", &cookie_admin_a),
            ("X-Orbitra-CSRF", HASH_1),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&create_treasury_body),
    )
    .await;
    assert_eq!(bad_csrf.status, StatusCode::FORBIDDEN);

    // Oversized body (> 64 KiB) -> 413 TOO_LARGE
    let oversized = vec![b'a'; MAX_BODY_BYTES + 1];
    let too_big = send_http(
        addr,
        "POST",
        "/api/v1/treasuries",
        &[
            ("Cookie", &cookie_admin_a),
            ("X-Orbitra-CSRF", &csrf_admin_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&oversized),
    )
    .await;
    assert_eq!(too_big.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(too_big.error().code, ErrorCode::TooLarge);

    // Idempotency body-hash mismatch -> 409 IDEMPOTENCY_MISMATCH
    let fp1 = request_fingerprint(&Method::POST, "/api/v1/treasuries", &create_treasury_body);
    state.seed_idempotency(
        ORG_A,
        ID_A_USER_ADMIN,
        "createTreasury",
        IDEM_2,
        IdempotencyRecord {
            body_hash: fp1,
            status: StatusCode::OK,
            response_json: "{}".to_owned(),
            expires_at: state.now_secs().saturating_add(IDEMPOTENCY_TTL_SECS),
        },
    );
    let diff_body = to_json_bytes(Json(CreateTreasury {
        name: "Alpha Ops Different".to_owned(),
        admins: vec![WALLET_A_ADMIN.to_owned()],
        operators: vec![WALLET_A_OP.to_owned()],
    }))
    .await;
    let mismatch_resp = send_http(
        addr,
        "POST",
        "/api/v1/treasuries",
        &[
            ("Cookie", &cookie_admin_a),
            ("X-Orbitra-CSRF", &csrf_admin_a),
            ("Idempotency-Key", IDEM_2),
            ("Content-Type", "application/json"),
        ],
        Some(&diff_body),
    )
    .await;
    assert_eq!(mismatch_resp.status, StatusCode::CONFLICT);
    assert_eq!(mismatch_resp.error().code, ErrorCode::IdempotencyMismatch);

    // 5. Role enforcement negative tests
    // OPERATOR cannot call ADMIN-only createTreasury
    let op_admin = send_http(
        addr,
        "POST",
        "/api/v1/treasuries",
        &[
            ("Cookie", &cookie_op_a),
            ("X-Orbitra-CSRF", &csrf_op_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&create_treasury_body),
    )
    .await;
    assert_eq!(op_admin.status, StatusCode::FORBIDDEN);

    // AGENT cannot approve, prepare, submit, audit, reports, cancel, simulate
    let approve_body = to_json_bytes(Json(ApprovalRequest {
        digest: HASH_1.to_owned(),
        approve: true,
    }))
    .await;
    let agent_approve = send_http(
        addr,
        "POST",
        &format!("/api/v1/intents/{ID_A_INTENT}/approvals"),
        &[
            ("Cookie", &cookie_agent_a),
            ("X-Orbitra-CSRF", &csrf_agent_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&approve_body),
    )
    .await;
    assert_eq!(agent_approve.status, StatusCode::FORBIDDEN);

    let prepare_body = to_json_bytes(Json(Prepare {
        phase: Phase::Reserve,
        digest: HASH_1.to_owned(),
    }))
    .await;
    let agent_prepare = send_http(
        addr,
        "POST",
        &format!("/api/v1/intents/{ID_A_INTENT}/prepare"),
        &[
            ("Cookie", &cookie_agent_a),
            ("X-Orbitra-CSRF", &csrf_agent_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&prepare_body),
    )
    .await;
    assert_eq!(agent_prepare.status, StatusCode::FORBIDDEN);

    let agent_audit = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{ID_A_TREASURY}/audit-events"),
        &[("Cookie", &cookie_agent_a)],
        None,
    )
    .await;
    assert_eq!(agent_audit.status, StatusCode::FORBIDDEN);

    // DEVELOPER cannot read audit-events or reports or cancel
    let dev_reports = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{ID_A_TREASURY}/reports"),
        &[("Cookie", &cookie_dev_a)],
        None,
    )
    .await;
    assert_eq!(dev_reports.status, StatusCode::FORBIDDEN);
    let _ = csrf_dev_a;

    // AUDITOR can read audit-events (passes auth -> 503), cannot cancel (403)
    let aud_audit = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{ID_A_TREASURY}/audit-events"),
        &[("Cookie", &cookie_aud_a)],
        None,
    )
    .await;
    assert_eq!(aud_audit.status, StatusCode::SERVICE_UNAVAILABLE);
    let cancel_body = to_json_bytes(Json(Reason {
        reason: "Stop".to_owned(),
    }))
    .await;
    let aud_cancel = send_http(
        addr,
        "POST",
        &format!("/api/v1/intents/{ID_A_INTENT}/cancel"),
        &[
            ("Cookie", &cookie_aud_a),
            ("X-Orbitra-CSRF", &csrf_aud_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&cancel_body),
    )
    .await;
    assert_eq!(aud_cancel.status, StatusCode::FORBIDDEN);

    // 6. Cross-tenant opaque 404 NOT_FOUND tests (ORG_A accessing ORG_B resources)
    for cross_get in [
        format!("/api/v1/treasuries/{ID_B_TREASURY}"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/accounts"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/balances"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/policies"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/policies/{ID_B_POLICY}"),
        format!("/api/v1/treasuries/{ID_A_TREASURY}/policies/{ID_A_POLICY_T2}"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/delegations"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/intents"),
        format!("/api/v1/intents/{ID_B_INTENT}"),
        format!("/api/v1/intents/{ID_B_INTENT}/timeline"),
        format!("/api/v1/intents/{ID_B_INTENT}/receipt"),
        format!("/api/v1/intents/{ID_B_INTENT}/recovery"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/ledger"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/audit-events"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/reports"),
        format!("/api/v1/treasuries/{ID_B_TREASURY}/agent-proposals"),
    ] {
        let resp = send_http(
            addr,
            "GET",
            &cross_get,
            &[("Cookie", &cookie_admin_a)],
            None,
        )
        .await;
        assert_eq!(
            resp.status,
            StatusCode::NOT_FOUND,
            "cross-tenant GET {cross_get} must return opaque 404"
        );
        assert_eq!(resp.error().code, ErrorCode::NotFound);
    }

    let confirm_body = to_json_bytes(Json(Confirm {
        digest: HASH_1.to_owned(),
    }))
    .await;
    let cross_post = send_http(
        addr,
        "POST",
        &format!("/api/v1/treasuries/{ID_B_TREASURY}/pause"),
        &[
            ("Cookie", &cookie_admin_a),
            ("X-Orbitra-CSRF", &csrf_admin_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&confirm_body),
    )
    .await;
    assert_eq!(cross_post.status, StatusCode::NOT_FOUND);
    assert_eq!(cross_post.error().code, ErrorCode::NotFound);

    // 7. Verify ALL 3 P-only webhook routes return 404 NOT_FOUND in H
    let hook_get = send_http(
        addr,
        "GET",
        &format!("/api/v1/treasuries/{ID_A_TREASURY}/webhooks"),
        &[("Cookie", &cookie_admin_a)],
        None,
    )
    .await;
    assert_eq!(hook_get.status, StatusCode::NOT_FOUND, "API-45 absent in H");
    let hook_post = send_http(
        addr,
        "POST",
        &format!("/api/v1/treasuries/{ID_A_TREASURY}/webhooks"),
        &[
            ("Cookie", &cookie_admin_a),
            ("X-Orbitra-CSRF", &csrf_admin_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(br#"{"url":"https://example.invalid"}"#),
    )
    .await;
    assert_eq!(
        hook_post.status,
        StatusCode::NOT_FOUND,
        "API-46 absent in H"
    );
    let hook_del = send_http(
        addr,
        "DELETE",
        &format!("/api/v1/treasuries/{ID_A_TREASURY}/webhooks/{ID_A_TREASURY}"),
        &[
            ("Cookie", &cookie_admin_a),
            ("X-Orbitra-CSRF", &csrf_admin_a),
            ("Idempotency-Key", IDEM_1),
        ],
        None,
    )
    .await;
    assert_eq!(hook_del.status, StatusCode::NOT_FOUND, "API-47 absent in H");

    // 8. Verify ALL remaining 38 H endpoints (API-11..API-44, API-48..API-51) resolve (never 404)
    // and fail closed with 503 DEPENDENCY_UNAVAILABLE after passing auth + role + CSRF + validation!
    for (id, path) in [
        ("API-11", "/api/v1/treasuries".to_owned()),
        ("API-13", format!("/api/v1/treasuries/{ID_A_TREASURY}")),
        (
            "API-14",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/accounts"),
        ),
        (
            "API-16",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/balances"),
        ),
        (
            "API-17",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/policies"),
        ),
        (
            "API-19",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/policies/{ID_A_POLICY}"),
        ),
        (
            "API-23",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/delegations"),
        ),
        (
            "API-27",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/intents?status=DRAFT"),
        ),
        ("API-29", format!("/api/v1/intents/{ID_A_INTENT}")),
        ("API-30", format!("/api/v1/intents/{ID_A_INTENT}/timeline")),
        ("API-36", format!("/api/v1/intents/{ID_A_INTENT}/receipt")),
        ("API-37", format!("/api/v1/intents/{ID_A_INTENT}/recovery")),
        (
            "API-40",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/ledger"),
        ),
        (
            "API-41",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/audit-events"),
        ),
        (
            "API-42",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/reports"),
        ),
        (
            "API-43",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/agent-proposals"),
        ),
    ] {
        let resp = send_http(addr, "GET", &path, &[("Cookie", &cookie_admin_a)], None).await;
        assert_eq!(
            resp.status,
            StatusCode::SERVICE_UNAVAILABLE,
            "{id} GET {path} expected 503"
        );
        assert_eq!(resp.error().code, ErrorCode::DependencyUnavailable);
    }

    let quote_body = to_json_bytes(Json(QuoteRequest {
        treasury_id: ID_A_TREASURY.to_owned(),
        account_id: ID_A_ACCOUNT.to_owned(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        asset:
            "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5"
                .to_owned(),
        gross: "10000000".to_owned(),
        beneficiary: EVM_BENEFICIARY.to_owned(),
        action: Action::ReferenceDeposit,
    }))
    .await;

    let bind_body = to_json_bytes(Json(Bind {
        address: WALLET_A_ADMIN.to_owned(),
        network: NetworkId::StellarTestnet,
        proof: Verify {
            challenge_id: ID_A_PREP.to_owned(),
            signature: "Zml4dHVyZQ==".to_owned(),
        },
    }))
    .await;

    let policy_body = to_json_bytes(Json(NewPolicy {
        rules: Rules {
            start: "2026-12-18T12:00:00Z".to_owned(),
            end: "2026-12-19T12:00:00Z".to_owned(),
            asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
            beneficiaries: vec![EVM_BENEFICIARY.to_owned()],
            actions: vec![Action::ReferenceDeposit],
            per_intent: "30000000".to_owned(),
            daily: "40000000".to_owned(),
            exposure: "60000000".to_owned(),
            fee_cap: "100000".to_owned(),
            native_cap: "5000000".to_owned(),
            minimum: "990000".to_owned(),
            threshold: 1,
            approvers: vec![WALLET_A_ADMIN.to_owned()],
        },
    }))
    .await;

    let delegation_body = to_json_bytes(Json(NewDelegation {
        user_id: ID_A_USER_AGENT.to_owned(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        asset:
            "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5"
                .to_owned(),
        cap: "10000000".to_owned(),
        expires_at: "2026-12-18T12:02:00Z".to_owned(),
    }))
    .await;

    let intent_body = to_json_bytes(Json(NewIntent {
        quote_id: ID_A_PREP.to_owned(),
        policy_id: ID_A_POLICY.to_owned(),
        nonce: HASH_1.to_owned(),
    }))
    .await;

    let submit_body = to_json_bytes(Json(Submit {
        preparation_id: ID_A_PREP.to_owned(),
        network: NetworkId::StellarTestnet,
        tx_hash: HASH_1.to_owned(),
    }))
    .await;

    let plan_body = to_json_bytes(Json(PlanRequest {
        delegation_id: ID_A_DELEGATION.to_owned(),
        account_id: ID_A_ACCOUNT.to_owned(),
        beneficiary: EVM_BENEFICIARY.to_owned(),
        target: "10000000".to_owned(),
    }))
    .await;

    // API-20 simulate (no CSRF/Idempotency-Key required)
    let sim_resp = send_http(
        addr,
        "POST",
        &format!("/api/v1/treasuries/{ID_A_TREASURY}/policies/{ID_A_POLICY}/simulate"),
        &[
            ("Cookie", &cookie_admin_a),
            ("Content-Type", "application/json"),
        ],
        Some(&quote_body),
    )
    .await;
    assert_eq!(sim_resp.status, StatusCode::SERVICE_UNAVAILABLE, "API-20");

    // Admin / Signer / Proposer / Beneficiary / Planner mutations
    let admin_mutations: [(&str, &str, String, &[u8]); 19] = [
        (
            "API-12",
            "POST",
            "/api/v1/treasuries".to_owned(),
            &create_treasury_body,
        ),
        (
            "API-15",
            "POST",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/accounts"),
            &bind_body,
        ),
        (
            "API-18",
            "POST",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/policies"),
            &policy_body,
        ),
        (
            "API-21",
            "POST",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/policies/{ID_A_POLICY}/activate"),
            &confirm_body,
        ),
        (
            "API-22",
            "POST",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/policies/{ID_A_POLICY}/revoke"),
            &confirm_body,
        ),
        (
            "API-24",
            "POST",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/delegations"),
            &delegation_body,
        ),
        (
            "API-25",
            "POST",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/delegations/{ID_A_DELEGATION}/revoke"),
            &confirm_body,
        ),
        ("API-26", "POST", "/api/v1/quotes".to_owned(), &quote_body),
        (
            "API-28",
            "POST",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/intents"),
            &intent_body,
        ),
        (
            "API-31",
            "POST",
            format!("/api/v1/intents/{ID_A_INTENT}/evaluate"),
            &confirm_body,
        ),
        (
            "API-32",
            "POST",
            format!("/api/v1/intents/{ID_A_INTENT}/approvals"),
            &approve_body,
        ),
        (
            "API-33",
            "POST",
            format!("/api/v1/intents/{ID_A_INTENT}/prepare"),
            &prepare_body,
        ),
        (
            "API-34",
            "POST",
            format!("/api/v1/intents/{ID_A_INTENT}/submit"),
            &submit_body,
        ),
        (
            "API-35",
            "POST",
            format!("/api/v1/intents/{ID_A_INTENT}/cancel"),
            &cancel_body,
        ),
        (
            "API-38",
            "POST",
            format!("/api/v1/intents/{ID_A_INTENT}/retry"),
            &confirm_body,
        ),
        (
            "API-39",
            "POST",
            format!("/api/v1/intents/{ID_A_INTENT}/reclaim"),
            &confirm_body,
        ),
        (
            "API-48",
            "POST",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/pause"),
            &confirm_body,
        ),
        (
            "API-49",
            "POST",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/resume"),
            &confirm_body,
        ),
        (
            "API-50",
            "DELETE",
            format!("/api/v1/treasuries/{ID_A_TREASURY}/accounts/{ID_A_ACCOUNT}"),
            &cancel_body,
        ),
    ];

    for (id, method, path, body) in admin_mutations {
        let resp = send_http(
            addr,
            method,
            &path,
            &[
                ("Cookie", &cookie_admin_a),
                ("X-Orbitra-CSRF", &csrf_admin_a),
                ("Idempotency-Key", IDEM_1),
                ("Content-Type", "application/json"),
            ],
            Some(body),
        )
        .await;
        assert_eq!(
            resp.status,
            StatusCode::SERVICE_UNAVAILABLE,
            "{id} {method} {path} expected 503"
        );
        assert_eq!(resp.error().code, ErrorCode::DependencyUnavailable);
    }

    // API-44 propose (PLANNER = OPERATOR or scoped AGENT)
    let propose_op = send_http(
        addr,
        "POST",
        &format!("/api/v1/treasuries/{ID_A_TREASURY}/agent-proposals"),
        &[
            ("Cookie", &cookie_op_a),
            ("X-Orbitra-CSRF", &csrf_op_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&plan_body),
    )
    .await;
    assert_eq!(
        propose_op.status,
        StatusCode::SERVICE_UNAVAILABLE,
        "API-44 op"
    );

    let propose_agent = send_http(
        addr,
        "POST",
        &format!("/api/v1/treasuries/{ID_A_TREASURY}/agent-proposals"),
        &[
            ("Cookie", &cookie_agent_a),
            ("X-Orbitra-CSRF", &csrf_agent_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&plan_body),
    )
    .await;
    assert_eq!(
        propose_agent.status,
        StatusCode::SERVICE_UNAVAILABLE,
        "API-44 scoped agent"
    );

    // API-51 recordTransaction
    let rec_tx = send_http(
        addr,
        "POST",
        &format!("/api/v1/preparations/{ID_A_PREP}/transactions"),
        &[
            ("Cookie", &cookie_op_a),
            ("X-Orbitra-CSRF", &csrf_op_a),
            ("Idempotency-Key", IDEM_1),
            ("Content-Type", "application/json"),
        ],
        Some(&submit_body),
    )
    .await;
    assert_eq!(rec_tx.status, StatusCode::SERVICE_UNAVAILABLE, "API-51");
}
