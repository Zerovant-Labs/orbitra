#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

cd "$(dirname "$0")/.."
[[ ${ORBITRA_MODE:-LOCAL} == LOCAL ]] || exit 2

shopt -s nullglob
migration_files=(migrations/*.sql)
shopt -u nullglob
if [[ ${#migration_files[@]} -eq 0 ]]; then
  echo "ERROR: no migration files found under migrations/*.sql" >&2
  exit 1
fi
for migration in "${migration_files[@]}"; do
  if [[ ! -f "$migration" ]]; then
    echo "ERROR: required migration file missing: $migration" >&2
    exit 1
  fi
done

run_live_mode="${ORBITRA_RUN_LIVE_PG_TESTS:-auto}"
case "$run_live_mode" in
  auto|0|1) ;;
  *)
    echo "ERROR: ORBITRA_RUN_LIVE_PG_TESTS must be auto, 0, or 1 (got: $run_live_mode)" >&2
    exit 2
    ;;
esac

tmp_root="${TMPDIR:-/tmp}"
tmp_root="${tmp_root%/}"
workspace=$(mktemp -d "${tmp_root}/orbitra-test-db.XXXXXX")
workspace=$(cd "$workspace" && pwd -P)

port="${ORBITRA_PG_PORT:-$((15432 + ${ORBITRA_SLOT:-0}))}"
image="${ORBITRA_PG_IMAGE:-docker.io/library/postgres:17.12-bookworm@sha256:1eff563f6c868b9b433566e9f3cf6e5c79fbd3b95bf70ec7277d376cdbfc50d7}"
container=""
pg_bin=""
pg_mode=""
pg_data_dir=""
pg_log_file=""
live_tests_total=0
live_tests_status="skipped"

is_windows_shell() {
  case "$(uname -s 2>/dev/null || echo unknown)" in
    MINGW*|MSYS*|CYGWIN*) return 0 ;;
    *) return 1 ;;
  esac
}

to_native_path() {
  local p="$1"
  if is_windows_shell && command -v cygpath >/dev/null 2>&1; then
    cygpath -w "$p" | tr -d '\r'
  else
    printf '%s' "$p"
  fi
}

find_host_pg17_bin() {
  local candidate=""
  local ver=""
  if [[ "${ORBITRA_PG_DOCKER:-0}" == "1" ]]; then
    return 1
  fi
  if ! is_windows_shell && [[ "$(id -u)" == "0" ]]; then
    return 1
  fi
  for candidate in \
    "${ORBITRA_PG_BIN:-}" \
    "$(pg_config --bindir 2>/dev/null | tr -d '\r' || true)" \
    "/usr/lib/postgresql/17/bin" \
    "/opt/homebrew/opt/postgresql@17/bin" \
    "/usr/local/opt/postgresql@17/bin" \
    "/e/Program Files/PostgreSQL/17/bin" \
    "/d/Program Files/PostgreSQL/17/bin" \
    "/c/Program Files/PostgreSQL/17/bin"
  do
    if [[ -n "$candidate" && -x "$candidate/initdb" && -x "$candidate/pg_ctl" && -x "$candidate/postgres" && -x "$candidate/psql" ]]; then
      ver=$("$candidate/postgres" --version 2>/dev/null | tr -d '\r' || true)
      if [[ "$ver" == *" 17."* ]]; then
        printf '%s' "$candidate"
        return 0
      fi
    fi
  done
  return 1
}

cleanup() {
  if [[ -n "$container" ]]; then
    MSYS_NO_PATHCONV=1 docker rm --force "$container" >/dev/null 2>&1 || true
  elif [[ "$pg_mode" == "host" && -f "$workspace/data/postmaster.pid" ]]; then
    "$pg_bin/pg_ctl" -D "$pg_data_dir" -m fast -w stop >/dev/null 2>&1 || true
  fi
  rm -rf "$workspace" >/dev/null 2>&1 || true
}
trap cleanup EXIT

if pg_bin=$(find_host_pg17_bin); then
  pg_mode="host"
  pg_data_dir=$(to_native_path "$workspace/data")
  pg_log_file=$(to_native_path "$workspace/server.log")
  "$pg_bin/initdb" -U postgres -A trust --encoding=UTF8 --locale=C -D "$pg_data_dir" >/dev/null
  printf "\nlisten_addresses = '127.0.0.1'\nunix_socket_directories = ''\nport = %s\n" "$port" >> "$workspace/data/postgresql.conf"
  "$pg_bin/pg_ctl" -D "$pg_data_dir" -l "$pg_log_file" -w start >/dev/null
  if ! "$pg_bin/psql" -XAtq -h 127.0.0.1 -p "$port" -U postgres -d postgres -v ON_ERROR_STOP=1 -c 'SELECT 1' </dev/null | tr -d '\r' | grep -qx '1'; then
    echo "ERROR: host PostgreSQL 17 failed readiness probe on 127.0.0.1:${port}" >&2
    cat "$workspace/server.log" >&2 || true
    exit 1
  fi
else
  if ! command -v docker >/dev/null 2>&1; then
    echo "ERROR: neither host PostgreSQL 17 nor docker is available" >&2
    exit 1
  fi
  pg_mode="docker"
  container=$(MSYS_NO_PATHCONV=1 docker run --rm -d \
    -p "127.0.0.1:${port}:5432" \
    -e POSTGRES_USER=postgres \
    -e POSTGRES_DB=postgres \
    -e POSTGRES_HOST_AUTH_METHOD=trust \
    "$image" | tr -d '\r')
  ready=0
  for ((attempt = 0; attempt < 60; attempt++)); do
    if [[ $(MSYS_NO_PATHCONV=1 docker inspect -f '{{.State.Running}}' "$container" 2>/dev/null | tr -d '\r' || echo false) != "true" ]]; then
      echo "ERROR: PostgreSQL 17 Docker container exited unexpectedly" >&2
      docker logs "$container" >&2 || true
      exit 1
    fi
    if MSYS_NO_PATHCONV=1 docker exec "$container" \
      psql -XAtq -h 127.0.0.1 -p 5432 -U postgres -d postgres -v ON_ERROR_STOP=1 -c 'SELECT 1' </dev/null 2>/dev/null | tr -d '\r' | grep -qx '1'; then
      ready=1
      break
    fi
    sleep 1
  done
  if [[ "$ready" -ne 1 ]]; then
    echo "ERROR: timed out waiting for PostgreSQL 17 container on 127.0.0.1:${port}" >&2
    docker logs "$container" >&2 || true
    exit 1
  fi
fi

sql_exec() {
  local db_name="$1"
  local query="$2"
  if [[ "$pg_mode" == "host" ]]; then
    "$pg_bin/psql" -XAtq -h 127.0.0.1 -p "$port" -U postgres -d "$db_name" -v ON_ERROR_STOP=1 -c "$query" </dev/null | tr -d '\r'
  else
    MSYS_NO_PATHCONV=1 docker exec "$container" \
      psql -XAtq -h 127.0.0.1 -p 5432 -U postgres -d "$db_name" -v ON_ERROR_STOP=1 -c "$query" </dev/null | tr -d '\r'
  fi
}

sql_stdin() {
  local db_name="$1"
  if [[ "$pg_mode" == "host" ]]; then
    "$pg_bin/psql" -XAtq -h 127.0.0.1 -p "$port" -U postgres -d "$db_name" -v ON_ERROR_STOP=1 | tr -d '\r'
  else
    MSYS_NO_PATHCONV=1 docker exec -i "$container" \
      psql -XAtq -h 127.0.0.1 -p 5432 -U postgres -d "$db_name" -v ON_ERROR_STOP=1 | tr -d '\r'
  fi
}

pg_version=$(sql_exec postgres "SHOW server_version;")
pg_version_num=$(sql_exec postgres "SHOW server_version_num;")
if [[ "$pg_version_num" -lt 170000 || "$pg_version_num" -ge 180000 ]]; then
  echo "ERROR: expected PostgreSQL 17, got ${pg_version} (${pg_version_num})" >&2
  exit 1
fi

sql_exec postgres "CREATE DATABASE orbitra_verify;"
for migration in "${migration_files[@]}"; do
  sql_stdin orbitra_verify < "$migration" >/dev/null
done

total_tables=$(sql_exec orbitra_verify "
  SELECT count(*)
  FROM pg_class AS c
  JOIN pg_namespace AS n ON n.oid = c.relnamespace
  WHERE n.nspname = 'public'
    AND c.relkind = 'r';
")
rls_enabled_tables=$(sql_exec orbitra_verify "
  SELECT count(*)
  FROM pg_class AS c
  JOIN pg_namespace AS n ON n.oid = c.relnamespace
  WHERE n.nspname = 'public'
    AND c.relkind = 'r'
    AND c.relrowsecurity;
")
rls_forced_tables=$(sql_exec orbitra_verify "
  SELECT count(*)
  FROM pg_class AS c
  JOIN pg_namespace AS n ON n.oid = c.relnamespace
  WHERE n.nspname = 'public'
    AND c.relkind = 'r'
    AND c.relrowsecurity
    AND c.relforcerowsecurity;
")
policy_tables=$(sql_exec orbitra_verify "
  SELECT count(DISTINCT tablename)
  FROM pg_policies
  WHERE schemaname = 'public';
")
projection_view_ok=$(sql_exec orbitra_verify "
  SELECT count(*)
  FROM pg_class AS c
  JOIN pg_namespace AS n ON n.oid = c.relnamespace
  WHERE n.nspname = 'public'
    AND c.relname = 'orb_balance_projection'
    AND c.relkind = 'v'
    AND 'security_invoker=true' = ANY(COALESCE(c.reloptions, ARRAY[]::text[]));
")
runtime_role_ok=$(sql_exec orbitra_verify "
  SELECT count(*)
  FROM pg_roles
  WHERE rolname = 'orbitra_runtime'
    AND NOT rolsuper
    AND NOT rolbypassrls
    AND NOT rolcanlogin
    AND NOT rolcreaterole
    AND NOT rolcreatedb;
")

if [[ "$total_tables" != "107" ]]; then
  echo "ERROR: expected 107 public tables, found ${total_tables}" >&2
  exit 1
fi
if [[ "$rls_enabled_tables" != "107" || "$rls_forced_tables" != "107" ]]; then
  echo "ERROR: expected 107/107 forced RLS tables, found enabled=${rls_enabled_tables} forced=${rls_forced_tables}" >&2
  exit 1
fi
if [[ "$policy_tables" != "107" ]]; then
  echo "ERROR: expected 107/107 tables with tenant RLS policies, found ${policy_tables}" >&2
  exit 1
fi
policy_with_check=$(sql_exec orbitra_verify "
  SELECT count(DISTINCT tablename)
  FROM pg_policies
  WHERE schemaname = 'public'
    AND with_check IS NOT NULL;
")
if [[ "$policy_with_check" != "107" ]]; then
  echo "ERROR: expected 107/107 tables with explicit WITH CHECK RLS policies, found ${policy_with_check}" >&2
  exit 1
fi
if [[ "$projection_view_ok" != "1" ]]; then
  echo "ERROR: orb_balance_projection view missing or lacks security_invoker=true" >&2
  exit 1
fi
if [[ "$runtime_role_ok" != "1" ]]; then
  echo "ERROR: orbitra_runtime role missing or over-privileged" >&2
  exit 1
fi

sql_stdin orbitra_verify <<'SQL' >/dev/null
INSERT INTO orb_organization (id, name, created_at) VALUES
  ('11111111-1111-4111-8111-111111111111', 'Tallyrail RLS Tenant A', '2026-01-01T00:00:00Z'),
  ('22222222-2222-4222-8222-222222222222', 'Tallyrail RLS Tenant B', '2026-01-01T00:01:00Z');

BEGIN;
SET LOCAL ROLE orbitra_runtime;

DO $$
DECLARE
  org_a CONSTANT uuid := '11111111-1111-4111-8111-111111111111';
  org_b CONSTANT uuid := '22222222-2222-4222-8222-222222222222';
  tr_a  CONSTANT uuid := '11111111-1111-4111-8111-aaaaaaaaaaaa';
  tr_b  CONSTANT uuid := '22222222-2222-4222-8222-bbbbbbbbbbbb';
  tr_x  CONSTANT uuid := '22222222-2222-4222-8222-cccccccccccc';
  cnt integer;
  affected integer;
  seen_id uuid;
  seen_paused boolean;
  blocked boolean;
BEGIN
  PERFORM set_config('orbitra.org', '', true);
  SELECT count(*) INTO cnt FROM orb_organization;
  IF cnt <> 0 THEN
    RAISE EXCEPTION 'RLS leak: unset orbitra.org saw % rows in orb_organization', cnt;
  END IF;
  SELECT count(*) INTO cnt FROM orb_treasury;
  IF cnt <> 0 THEN
    RAISE EXCEPTION 'RLS leak: unset orbitra.org saw % rows in orb_treasury', cnt;
  END IF;
  SELECT count(*) INTO cnt FROM orb_balance_projection;
  IF cnt <> 0 THEN
    RAISE EXCEPTION 'RLS leak: unset orbitra.org saw % rows in orb_balance_projection', cnt;
  END IF;

  PERFORM set_config('orbitra.org', org_a::text, true);
  SELECT count(*) INTO cnt FROM orb_organization;
  IF cnt <> 1 THEN
    RAISE EXCEPTION 'Tenant A expected 1 organization row, got %', cnt;
  END IF;

  INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at)
  VALUES (
    tr_a, org_a, 'Tenant A Treasury',
    'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM',
    '0x' || lpad('ea01', 64, '0'),
    false, '2026-01-01T00:05:00Z'
  );

  blocked := false;
  BEGIN
    INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at)
    VALUES (
      tr_x, org_b, 'Cross-Tenant Blocked Write',
      'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4',
      '0x' || lpad('eb99', 64, '0'),
      false, '2026-01-01T00:06:00Z'
    );
  EXCEPTION WHEN insufficient_privilege THEN
    blocked := true;
  END;
  IF NOT blocked THEN
    RAISE EXCEPTION 'RLS failure: Tenant A was allowed to INSERT into Tenant B orb_treasury';
  END IF;

  PERFORM set_config('orbitra.org', org_b::text, true);
  SELECT count(*) INTO cnt FROM orb_treasury;
  IF cnt <> 0 THEN
    RAISE EXCEPTION 'RLS leak: Tenant B saw % rows belonging to Tenant A', cnt;
  END IF;

  INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at)
  VALUES (
    tr_b, org_b, 'Tenant B Treasury',
    'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4',
    '0x' || lpad('eb01', 64, '0'),
    false, '2026-01-01T00:07:00Z'
  );

  SELECT count(*), min(id::text)::uuid INTO cnt, seen_id FROM orb_treasury;
  IF cnt <> 1 OR seen_id <> tr_b THEN
    RAISE EXCEPTION 'Tenant B scoped SELECT failed: count=% id=%', cnt, seen_id;
  END IF;

  UPDATE orb_treasury SET paused = true WHERE id = tr_a;
  GET DIAGNOSTICS affected = ROW_COUNT;
  IF affected <> 0 THEN
    RAISE EXCEPTION 'RLS leak: Tenant B updated % rows of Tenant A', affected;
  END IF;

  blocked := false;
  BEGIN
    DELETE FROM orb_treasury WHERE id = tr_b;
  EXCEPTION WHEN insufficient_privilege THEN
    blocked := true;
  END;
  IF NOT blocked THEN
    RAISE EXCEPTION 'Privilege failure: orbitra_runtime was permitted to DELETE from orb_treasury';
  END IF;

  PERFORM set_config('orbitra.org', org_a::text, true);
  SELECT count(*), min(id::text)::uuid, bool_or(paused) INTO cnt, seen_id, seen_paused FROM orb_treasury;
  IF cnt <> 1 OR seen_id <> tr_a OR seen_paused THEN
    RAISE EXCEPTION 'Tenant A isolation check failed: count=% id=% paused=%', cnt, seen_id, seen_paused;
  END IF;

  UPDATE orb_treasury SET paused = true WHERE id = tr_a;
  GET DIAGNOSTICS affected = ROW_COUNT;
  IF affected <> 1 THEN
    RAISE EXCEPTION 'Tenant A same-tenant UPDATE(paused) affected % rows (expected 1)', affected;
  END IF;
END
$$;

COMMIT;
SQL

run_live_pg_crate() {
  local pkg="$1"
  local live_db="$2"
  local log_file="$workspace/cargo-${pkg}.log"
  local rc=0
  local passed=0

  sql_exec postgres "CREATE DATABASE ${live_db};"
  local live_dsn="postgres://postgres@127.0.0.1:${port}/${live_db}"

  echo "Running live PostgreSQL 17 SQLx tests for ${pkg}..."
  set +e
  ORBITRA_TEST_DATABASE_URL="$live_dsn" \
    cargo test --locked -p "$pkg" live_pg -- --ignored >"$log_file" 2>&1
  rc=$?
  set -e

  cat "$log_file"
  if [[ "$rc" -ne 0 ]]; then
    echo "ERROR: live PostgreSQL 17 tests failed for ${pkg} (exit ${rc})" >&2
    exit "$rc"
  fi

  passed=$(tr -d '\r' < "$log_file" | awk '
    /^test result:/ {
      for (i = 1; i <= NF; i++) {
        if ($i == "passed;" && i > 1) {
          sum += $(i - 1) + 0
        }
      }
    }
    END { print sum + 0 }
  ')
  if [[ "$passed" -lt 1 ]]; then
    echo "ERROR: 0 live_pg tests executed for ${pkg}; refusing vacuous pass" >&2
    exit 1
  fi

  live_tests_total=$((live_tests_total + passed))
  echo "Verified ${pkg}: ${passed} live_pg test(s) executed and passed"
}

should_run_live=0
if [[ "$run_live_mode" == "1" ]]; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "ERROR: ORBITRA_RUN_LIVE_PG_TESTS=1 requires cargo on PATH" >&2
    exit 1
  fi
  should_run_live=1
elif [[ "$run_live_mode" == "auto" ]]; then
  if command -v cargo >/dev/null 2>&1; then
    should_run_live=1
  else
    live_tests_status="skipped (cargo not on PATH in auto mode)"
  fi
else
  live_tests_status="skipped (ORBITRA_RUN_LIVE_PG_TESTS=0)"
fi

if [[ "$should_run_live" -eq 1 ]]; then
  run_live_pg_crate "orbitra-api" "orbitra_live_api"
  run_live_pg_crate "orbitra-indexer" "orbitra_live_indexer"
  live_tests_status="${live_tests_total} passed (orbitra-api + orbitra-indexer)"
fi

echo "DB verification summary: ${total_tables}/107 tables, ${rls_forced_tables}/107 forced RLS, ${policy_tables}/107 tenant policies (${policy_with_check}/107 with explicit WITH CHECK), migrations 0001..0029 and 0032 applied, orb_balance_projection security_invoker=true, cross-tenant RLS probe passed (orbitra_runtime), live_pg_tests=${live_tests_status}, postgres=${pg_version} (${pg_mode})"
