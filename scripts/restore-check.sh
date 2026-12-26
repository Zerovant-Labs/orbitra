#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

cd "$(dirname "$0")/.."
[[ ${ORBITRA_MODE:-LOCAL} == LOCAL ]] || exit 2

unset ORBITRA_RESTORE_MOCK

shopt -s nullglob
migration_files=(migrations/*.sql)
shopt -u nullglob
if [[ ${#migration_files[@]} -eq 0 ]]; then
  echo "ERROR: no migration files found under migrations/*.sql" >&2
  exit 1
fi

for required_file in \
  infra/backend/restore.sh \
  "${migration_files[@]}"
do
  if [[ ! -f "$required_file" ]]; then
    echo "ERROR: required file missing: $required_file" >&2
    exit 1
  fi
done

tmp_root="${TMPDIR:-/tmp}"
tmp_root="${tmp_root%/}"
workspace=$(mktemp -d "${tmp_root}/orbitra-restore-check.XXXXXX")
workspace=$(cd "$workspace" && pwd -P)

slot="${ORBITRA_SLOT:-0}"
port_src="${ORBITRA_RESTORE_SRC_PORT:-$((15532 + slot * 2))}"
port_dst="${ORBITRA_RESTORE_DST_PORT:-$((15533 + slot * 2))}"
image="${ORBITRA_PG_IMAGE:-docker.io/library/postgres:17.12-bookworm@sha256:1eff563f6c868b9b433566e9f3cf6e5c79fbd3b95bf70ec7277d376cdbfc50d7}"

container_src=""
container_dst=""
pg_bin=""
pg_mode=""
src_data_dir=""
dst_data_dir=""
src_log_file=""
dst_log_file=""
docker_workspace=""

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
    if [[ -n "$candidate" \
      && -x "$candidate/initdb" \
      && -x "$candidate/pg_ctl" \
      && -x "$candidate/postgres" \
      && -x "$candidate/psql" \
      && -x "$candidate/pg_dump" \
      && -x "$candidate/pg_restore" ]]; then
      ver=$("$candidate/postgres" --version 2>/dev/null | tr -d '\r' || true)
      if [[ "$ver" == *" 17."* ]]; then
        printf '%s' "$candidate"
        return 0
      fi
    fi
  done
  return 1
}

find_host_pg17_clients() {
  local candidate=""
  local ver=""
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
    if [[ -n "$candidate" && -x "$candidate/psql" && -x "$candidate/pg_dump" && -x "$candidate/pg_restore" ]]; then
      ver=$("$candidate/pg_dump" --version 2>/dev/null | tr -d '\r' || true)
      if [[ "$ver" == *" 17."* ]]; then
        printf '%s' "$candidate"
        return 0
      fi
    fi
  done
  return 1
}

cleanup() {
  if [[ "$pg_mode" == "docker" ]]; then
    if [[ -n "$container_src" ]]; then
      MSYS_NO_PATHCONV=1 docker exec "$container_src" sh -c 'rm -rf /orbitra-work/backup /orbitra-work/tamper' >/dev/null 2>&1 || true
      MSYS_NO_PATHCONV=1 docker rm --force "$container_src" >/dev/null 2>&1 || true
    fi
    if [[ -n "$container_dst" ]]; then
      MSYS_NO_PATHCONV=1 docker rm --force "$container_dst" >/dev/null 2>&1 || true
    fi
  elif [[ "$pg_mode" == "host" ]]; then
    if [[ -f "$workspace/data_src/postmaster.pid" ]]; then
      "$pg_bin/pg_ctl" -D "$src_data_dir" -m fast -w stop >/dev/null 2>&1 || true
    fi
    if [[ -f "$workspace/data_dst/postmaster.pid" ]]; then
      "$pg_bin/pg_ctl" -D "$dst_data_dir" -m fast -w stop >/dev/null 2>&1 || true
    fi
  fi
  rm -rf "$workspace" >/dev/null 2>&1 || true
}
trap cleanup EXIT

wait_docker_pg17() {
  local cid="$1"
  local label="$2"
  local attempt=0
  local ready=0
  for ((attempt = 0; attempt < 60; attempt++)); do
    if [[ $(MSYS_NO_PATHCONV=1 docker inspect -f '{{.State.Running}}' "$cid" 2>/dev/null | tr -d '\r' || echo false) != "true" ]]; then
      echo "ERROR: PostgreSQL 17 ${label} container exited unexpectedly" >&2
      docker logs "$cid" >&2 || true
      exit 1
    fi
    if MSYS_NO_PATHCONV=1 docker exec "$cid" \
      psql -XAtq -h 127.0.0.1 -p 5432 -U postgres -d postgres -v ON_ERROR_STOP=1 -c 'SELECT 1' </dev/null 2>/dev/null | tr -d '\r' | grep -qx '1'; then
      ready=1
      break
    fi
    sleep 1
  done
  if [[ "$ready" -ne 1 ]]; then
    echo "ERROR: timed out waiting for PostgreSQL 17 ${label} container" >&2
    docker logs "$cid" >&2 || true
    exit 1
  fi
}

install_docker_pg17_shims() {
  local shim_dir="$workspace/pg17-shims"
  mkdir -p "$shim_dir"
  export ORBITRA_SHIM_CONTAINER_SRC="$container_src"
  export ORBITRA_SHIM_CONTAINER_DST="$container_dst"
  export ORBITRA_SHIM_PORT_SRC="$port_src"
  export ORBITRA_SHIM_PORT_DST="$port_dst"
  export ORBITRA_SHIM_HOST_WS="$workspace"
  export ORBITRA_SHIM_WIN_WS="$docker_workspace"

  local tool=""
  for tool in psql pg_dump pg_restore pg_isready; do
    cat >"$shim_dir/$tool" <<EOF
#!/usr/bin/env bash
set -euo pipefail
tool="$tool"
target_container="\${ORBITRA_SHIM_CONTAINER_SRC}"
port_src="\${ORBITRA_SHIM_PORT_SRC}"
port_dst="\${ORBITRA_SHIM_PORT_DST}"
host_ws="\${ORBITRA_SHIM_HOST_WS}"
win_ws="\${ORBITRA_SHIM_WIN_WS}"

if [[ "\${PGPORT:-}" == "\$port_dst" ]]; then
  target_container="\${ORBITRA_SHIM_CONTAINER_DST}"
fi

mapped=()
next_is_port=0
for arg in "\$@"; do
  if [[ "\$next_is_port" -eq 1 ]]; then
    next_is_port=0
    if [[ "\$arg" == "\$port_dst" ]]; then
      target_container="\${ORBITRA_SHIM_CONTAINER_DST}"
    elif [[ "\$arg" == "\$port_src" ]]; then
      target_container="\${ORBITRA_SHIM_CONTAINER_SRC}"
    fi
    mapped+=("5432")
    continue
  fi
  if [[ "\$arg" == "-p" || "\$arg" == "--port" ]]; then
    next_is_port=1
    mapped+=("\$arg")
    continue
  fi
  if [[ "\$arg" == "-p\${port_dst}" ]]; then
    target_container="\${ORBITRA_SHIM_CONTAINER_DST}"
    mapped+=("-p5432")
    continue
  fi
  if [[ "\$arg" == "-p\${port_src}" ]]; then
    target_container="\${ORBITRA_SHIM_CONTAINER_SRC}"
    mapped+=("-p5432")
    continue
  fi
  if [[ "\$arg" == *":\${port_dst}"* || "\$arg" == "--port=\${port_dst}" ]]; then
    target_container="\${ORBITRA_SHIM_CONTAINER_DST}"
    arg="\${arg//:\${port_dst}/:5432}"
    arg="\${arg//--port=\${port_dst}/--port=5432}"
  elif [[ "\$arg" == *":\${port_src}"* || "\$arg" == "--port=\${port_src}" ]]; then
    target_container="\${ORBITRA_SHIM_CONTAINER_SRC}"
    arg="\${arg//:\${port_src}/:5432}"
    arg="\${arg//--port=\${port_src}/--port=5432}"
  fi
  arg="\${arg//localhost:5432/127.0.0.1:5432}"
  if [[ -n "\$host_ws" && "\$arg" == *"\$host_ws"* ]]; then
    arg="\${arg//\$host_ws/\/orbitra-work}"
  fi
  if [[ -n "\$win_ws" && "\$win_ws" != "\$host_ws" && "\$arg" == *"\$win_ws"* ]]; then
    arg="\${arg//\$win_ws/\/orbitra-work}"
    arg="\${arg//\\\\/\/}"
  fi
  mapped+=("\$arg")
done

if [[ -t 0 ]]; then
  if [[ \${#mapped[@]} -gt 0 ]]; then
    exec env MSYS_NO_PATHCONV=1 docker exec "\$target_container" "\$tool" "\${mapped[@]}"
  else
    exec env MSYS_NO_PATHCONV=1 docker exec "\$target_container" "\$tool"
  fi
else
  if [[ \${#mapped[@]} -gt 0 ]]; then
    exec env MSYS_NO_PATHCONV=1 docker exec -i "\$target_container" "\$tool" "\${mapped[@]}"
  else
    exec env MSYS_NO_PATHCONV=1 docker exec -i "\$target_container" "\$tool"
  fi
fi
EOF
    chmod +x "$shim_dir/$tool"
  done
  export PATH="$shim_dir:$PATH"
}

if pg_bin=$(find_host_pg17_bin); then
  pg_mode="host"
  export PATH="$pg_bin:$PATH"
  src_data_dir=$(to_native_path "$workspace/data_src")
  dst_data_dir=$(to_native_path "$workspace/data_dst")
  src_log_file=$(to_native_path "$workspace/src.log")
  dst_log_file=$(to_native_path "$workspace/dst.log")

  "$pg_bin/initdb" -U postgres -A trust --encoding=UTF8 --locale=C -D "$src_data_dir" >/dev/null
  printf "\nlisten_addresses = '127.0.0.1'\nunix_socket_directories = ''\nport = %s\n" "$port_src" >> "$workspace/data_src/postgresql.conf"
  "$pg_bin/pg_ctl" -D "$src_data_dir" -l "$src_log_file" -w start >/dev/null

  "$pg_bin/initdb" -U postgres -A trust --encoding=UTF8 --locale=C -D "$dst_data_dir" >/dev/null
  printf "\nlisten_addresses = '127.0.0.1'\nunix_socket_directories = ''\nport = %s\n" "$port_dst" >> "$workspace/data_dst/postgresql.conf"
  "$pg_bin/pg_ctl" -D "$dst_data_dir" -l "$dst_log_file" -w start >/dev/null
else
  if ! command -v docker >/dev/null 2>&1; then
    echo "ERROR: neither host PostgreSQL 17 nor docker is available" >&2
    exit 1
  fi
  pg_mode="docker"
  docker_workspace=$(to_native_path "$workspace")

  container_src=$(MSYS_NO_PATHCONV=1 docker run --rm -d \
    -p "127.0.0.1:${port_src}:5432" \
    -v "${docker_workspace}:/orbitra-work" \
    -e POSTGRES_USER=postgres \
    -e POSTGRES_DB=postgres \
    -e POSTGRES_HOST_AUTH_METHOD=trust \
    "$image" | tr -d '\r')
  container_dst=$(MSYS_NO_PATHCONV=1 docker run --rm -d \
    -p "127.0.0.1:${port_dst}:5432" \
    -v "${docker_workspace}:/orbitra-work" \
    -e POSTGRES_USER=postgres \
    -e POSTGRES_DB=postgres \
    -e POSTGRES_HOST_AUTH_METHOD=trust \
    "$image" | tr -d '\r')

  wait_docker_pg17 "$container_src" "source"
  wait_docker_pg17 "$container_dst" "target"

  if host_client_bin=$(find_host_pg17_clients); then
    export PATH="$host_client_bin:$PATH"
  else
    install_docker_pg17_shims
  fi
fi

sql_exec() {
  local target="$1"
  local db_name="$2"
  local query="$3"
  if [[ "$pg_mode" == "host" ]]; then
    local p="$port_src"
    [[ "$target" == "dst" ]] && p="$port_dst"
    "$pg_bin/psql" -XAtq -h 127.0.0.1 -p "$p" -U postgres -d "$db_name" -v ON_ERROR_STOP=1 -c "$query" </dev/null | tr -d '\r'
  else
    local cid="$container_src"
    [[ "$target" == "dst" ]] && cid="$container_dst"
    MSYS_NO_PATHCONV=1 docker exec "$cid" \
      psql -XAtq -h 127.0.0.1 -p 5432 -U postgres -d "$db_name" -v ON_ERROR_STOP=1 -c "$query" </dev/null | tr -d '\r'
  fi
}

sql_stdin() {
  local target="$1"
  local db_name="$2"
  if [[ "$pg_mode" == "host" ]]; then
    local p="$port_src"
    [[ "$target" == "dst" ]] && p="$port_dst"
    "$pg_bin/psql" -XAtq -h 127.0.0.1 -p "$p" -U postgres -d "$db_name" -v ON_ERROR_STOP=1 | tr -d '\r'
  else
    local cid="$container_src"
    [[ "$target" == "dst" ]] && cid="$container_dst"
    MSYS_NO_PATHCONV=1 docker exec -i "$cid" \
      psql -XAtq -h 127.0.0.1 -p 5432 -U postgres -d "$db_name" -v ON_ERROR_STOP=1 | tr -d '\r'
  fi
}

sql_exec src postgres "CREATE DATABASE orbitra;"
sql_exec dst postgres "CREATE DATABASE orbitra;"

SRC_DSN="postgres://postgres@127.0.0.1:${port_src}/orbitra"
DST_DSN="postgres://postgres@127.0.0.1:${port_dst}/orbitra"
TMP_BACKUP="$workspace/backup"
TMP_TAMPER="$workspace/tamper"
mkdir -p "$TMP_BACKUP"

for migration in "${migration_files[@]}"; do
  sql_stdin src orbitra < "$migration" >/dev/null
done

src_forced_rls=$(sql_exec src orbitra "
  SELECT count(*)
  FROM pg_class AS c
  JOIN pg_namespace AS n ON n.oid = c.relnamespace
  WHERE n.nspname = 'public'
    AND c.relkind = 'r'
    AND c.relrowsecurity
    AND c.relforcerowsecurity;
")
if [[ "$src_forced_rls" != "107" ]]; then
  echo "ERROR: source DB expected 107 forced RLS tables, found ${src_forced_rls}" >&2
  exit 1
fi

sql_stdin src orbitra <<'SQL' >/dev/null
BEGIN;

INSERT INTO orb_organization (id, name, created_at) VALUES
  ('11111111-1111-4111-8111-111111111111', 'Tallyrail Restore Org Alpha', '2026-01-01T00:00:00Z'),
  ('22222222-2222-4222-8222-222222222222', 'Tallyrail Restore Org Beta',  '2026-01-01T00:01:00Z');

INSERT INTO orb_user (id, org_id, wallet, role, enabled) VALUES
  ('11111111-1111-4111-8111-000000000001', '11111111-1111-4111-8111-111111111111', 'GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF', 'ADMIN',    true),
  ('11111111-1111-4111-8111-000000000002', '11111111-1111-4111-8111-111111111111', 'GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H', 'OPERATOR', true),
  ('22222222-2222-4222-8222-000000000001', '22222222-2222-4222-8222-222222222222', 'GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAUAQCJZ3', 'ADMIN',    true),
  ('22222222-2222-4222-8222-000000000002', '22222222-2222-4222-8222-222222222222', 'GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAIAQDN56', 'OPERATOR', true);

INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) VALUES
  ('11111111-1111-4111-8111-100000000001', '11111111-1111-4111-8111-111111111111', 'Alpha Primary Treasury', 'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM', '0x' || lpad('ea01', 64, '0'), false, '2026-01-01T00:05:00Z'),
  ('11111111-1111-4111-8111-100000000002', '11111111-1111-4111-8111-111111111111', 'Alpha Reserve Treasury', 'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4', '0x' || lpad('ea02', 64, '0'), false, '2026-01-01T00:06:00Z'),
  ('22222222-2222-4222-8222-100000000001', '22222222-2222-4222-8222-222222222222', 'Beta Primary Treasury',  'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM', '0x' || lpad('eb01', 64, '0'), false, '2026-01-01T00:07:00Z'),
  ('22222222-2222-4222-8222-100000000002', '22222222-2222-4222-8222-222222222222', 'Beta Reserve Treasury',  'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4', '0x' || lpad('eb02', 64, '0'), true,  '2026-01-01T00:08:00Z');

INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled) VALUES
  ('11111111-1111-4111-8111-200000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000001', 'stellar:testnet', 'GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF', '2026-01-01T00:10:00Z', true),
  ('11111111-1111-4111-8111-200000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000002', 'eip155:11155111', '0x' || lpad('ab02', 40, '0'), '2026-01-01T00:11:00Z', true),
  ('22222222-2222-4222-8222-200000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000001', 'stellar:testnet', 'GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAUAQCJZ3', '2026-01-01T00:12:00Z', true),
  ('22222222-2222-4222-8222-200000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000002', 'eip155:11155111', '0x' || lpad('bb12', 40, '0'), '2026-01-01T00:13:00Z', true);

INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) VALUES
  ('11111111-1111-4111-8111-300000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000001', 1, '{"start":"2026-01-01T00:00:00Z","end":"2027-01-01T00:00:00Z","threshold":1,"asset":"USDC","daily":"10000000","perIntent":"5000000","exposure":"25000000"}'::jsonb, '0x' || lpad('fa01', 64, '0'), 'ACTIVE'),
  ('11111111-1111-4111-8111-300000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000002', 1, '{"start":"2026-01-01T00:00:00Z","end":"2027-01-01T00:00:00Z","threshold":1,"asset":"USDC","daily":"10000000","perIntent":"5000000","exposure":"25000000"}'::jsonb, '0x' || lpad('fa02', 64, '0'), 'ACTIVE'),
  ('22222222-2222-4222-8222-300000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000001', 1, '{"start":"2026-01-01T00:00:00Z","end":"2027-01-01T00:00:00Z","threshold":1,"asset":"USDC","daily":"10000000","perIntent":"5000000","exposure":"25000000"}'::jsonb, '0x' || lpad('fb01', 64, '0'), 'ACTIVE'),
  ('22222222-2222-4222-8222-300000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000002', 1, '{"start":"2026-01-01T00:00:00Z","end":"2027-01-01T00:00:00Z","threshold":1,"asset":"USDC","daily":"10000000","perIntent":"5000000","exposure":"25000000"}'::jsonb, '0x' || lpad('fb02', 64, '0'), 'ACTIVE');

INSERT INTO orb_balance_observation (id, org_id, treasury_id, account_id, asset, height, block_hash, observed, observed_at) VALUES
  ('11111111-1111-4111-8111-400000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000001', '11111111-1111-4111-8111-200000000001', 'USDC', 1001, '0x' || lpad('aa11', 64, '0'), 5000000, '2026-01-01T00:20:00Z'),
  ('11111111-1111-4111-8111-400000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000002', '11111111-1111-4111-8111-200000000002', 'USDC', 1002, '0x' || lpad('aa12', 64, '0'), 6000000, '2026-01-01T00:21:00Z'),
  ('22222222-2222-4222-8222-400000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000001', '22222222-2222-4222-8222-200000000001', 'USDC', 1003, '0x' || lpad('bb11', 64, '0'), 7000000, '2026-01-01T00:22:00Z'),
  ('22222222-2222-4222-8222-400000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000002', '22222222-2222-4222-8222-200000000002', 'USDC', 1004, '0x' || lpad('bb12', 64, '0'), 8000000, '2026-01-01T00:23:00Z');

INSERT INTO orb_quote (id, org_id, treasury_id, account_id, route, asset, gross, beneficiary, action, destination_asset, fee, fee_cap, native_asset, native_cap, minimum, expires_at, snapshot) VALUES
  ('11111111-1111-4111-8111-500000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000001', '11111111-1111-4111-8111-200000000001', 'cctp-stellar-sepolia-usdc-v1', 'USDC', 1000000, '0x' || lpad('f001', 40, '0'), 'REFERENCE_DEPOSIT', 'USDC', 1000, 50000, 'XLM', 100000, 900000, '2026-12-31T00:00:00Z', '0x' || lpad('aa21', 64, '0')),
  ('11111111-1111-4111-8111-500000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000002', '11111111-1111-4111-8111-200000000002', 'cctp-sepolia-stellar-usdc-v1', 'USDC', 1100000, 'GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF', 'TRANSFER', 'USDC', 1000, 50000, 'ETH', 100000, 900000, '2026-12-31T00:00:00Z', '0x' || lpad('aa22', 64, '0')),
  ('22222222-2222-4222-8222-500000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000001', '22222222-2222-4222-8222-200000000001', 'cctp-stellar-sepolia-usdc-v1', 'USDC', 1200000, '0x' || lpad('f002', 40, '0'), 'REFERENCE_DEPOSIT', 'USDC', 1000, 50000, 'XLM', 100000, 900000, '2026-12-31T00:00:00Z', '0x' || lpad('bb21', 64, '0')),
  ('22222222-2222-4222-8222-500000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000002', '22222222-2222-4222-8222-200000000002', 'cctp-sepolia-stellar-usdc-v1', 'USDC', 1300000, 'GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H', 'TRANSFER', 'USDC', 1000, 50000, 'ETH', 100000, 900000, '2026-12-31T00:00:00Z', '0x' || lpad('bb22', 64, '0'));

INSERT INTO orb_intent (id, org_id, treasury_id, quote_id, policy_id, proposer_id, nonce, digest, deadline, status, revision) VALUES
  ('11111111-1111-4111-8111-600000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000001', '11111111-1111-4111-8111-500000000001', '11111111-1111-4111-8111-300000000001', '11111111-1111-4111-8111-000000000001', '0x' || lpad('aa31', 64, '0'), '0x' || lpad('aa41', 64, '0'), '2026-12-31T00:00:00Z', 'SUBMITTED', 1),
  ('11111111-1111-4111-8111-600000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000002', '11111111-1111-4111-8111-500000000002', '11111111-1111-4111-8111-300000000002', '11111111-1111-4111-8111-000000000002', '0x' || lpad('aa32', 64, '0'), '0x' || lpad('aa42', 64, '0'), '2026-12-31T00:00:00Z', 'SUBMITTED', 1),
  ('22222222-2222-4222-8222-600000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000001', '22222222-2222-4222-8222-500000000001', '22222222-2222-4222-8222-300000000001', '22222222-2222-4222-8222-000000000001', '0x' || lpad('bb31', 64, '0'), '0x' || lpad('bb41', 64, '0'), '2026-12-31T00:00:00Z', 'SUBMITTED', 1),
  ('22222222-2222-4222-8222-600000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000002', '22222222-2222-4222-8222-500000000002', '22222222-2222-4222-8222-300000000002', '22222222-2222-4222-8222-000000000002', '0x' || lpad('bb32', 64, '0'), '0x' || lpad('bb42', 64, '0'), '2026-12-31T00:00:00Z', 'SUBMITTED', 1);

INSERT INTO orb_reservation (id, org_id, intent_id, gross, asset, expires_at, state) VALUES
  ('11111111-1111-4111-8111-700000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-600000000001', 1000000, 'USDC', '2026-12-31T00:00:00Z', 'HELD'),
  ('11111111-1111-4111-8111-700000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-600000000002', 1100000, 'USDC', '2026-12-31T00:00:00Z', 'HELD'),
  ('22222222-2222-4222-8222-700000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-600000000001', 1200000, 'USDC', '2026-12-31T00:00:00Z', 'HELD'),
  ('22222222-2222-4222-8222-700000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-600000000002', 1300000, 'USDC', '2026-12-31T00:00:00Z', 'HELD');

INSERT INTO orb_chain_transaction (id, org_id, network, tx_hash, height, block_hash, result, fee_asset, fee, observed_at) VALUES
  ('11111111-1111-4111-8111-800000000001', '11111111-1111-4111-8111-111111111111', 'stellar:testnet', '0x' || lpad('aa51', 64, '0'), 1001, '0x' || lpad('aa61', 64, '0'), 'CONFIRMED', 'XLM', 100, '2026-01-01T00:30:00Z'),
  ('11111111-1111-4111-8111-800000000002', '11111111-1111-4111-8111-111111111111', 'eip155:11155111', '0x' || lpad('aa52', 64, '0'), 1002, '0x' || lpad('aa62', 64, '0'), 'CONFIRMED', 'ETH', 200, '2026-01-01T00:31:00Z'),
  ('22222222-2222-4222-8222-800000000001', '22222222-2222-4222-8222-222222222222', 'stellar:testnet', '0x' || lpad('bb51', 64, '0'), 1003, '0x' || lpad('bb61', 64, '0'), 'CONFIRMED', 'XLM', 100, '2026-01-01T00:32:00Z'),
  ('22222222-2222-4222-8222-800000000002', '22222222-2222-4222-8222-222222222222', 'eip155:11155111', '0x' || lpad('bb52', 64, '0'), 1004, '0x' || lpad('bb62', 64, '0'), 'CONFIRMED', 'ETH', 200, '2026-01-01T00:33:00Z');

INSERT INTO orb_provider_message (id, org_id, intent_id, route, source_tx_id, message_key, payload_hash, outcome) VALUES
  ('11111111-1111-4111-8111-900000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-600000000001', 'cctp-stellar-sepolia-usdc-v1', '11111111-1111-4111-8111-800000000001', '0x' || lpad('aa71', 64, '0'), '0x' || lpad('aa81', 64, '0'), 'CONFIRMED'),
  ('11111111-1111-4111-8111-900000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-600000000002', 'cctp-sepolia-stellar-usdc-v1', '11111111-1111-4111-8111-800000000002', '0x' || lpad('aa72', 64, '0'), '0x' || lpad('aa82', 64, '0'), 'CONFIRMED'),
  ('22222222-2222-4222-8222-900000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-600000000001', 'cctp-stellar-sepolia-usdc-v1', '22222222-2222-4222-8222-800000000001', '0x' || lpad('bb71', 64, '0'), '0x' || lpad('bb81', 64, '0'), 'CONFIRMED'),
  ('22222222-2222-4222-8222-900000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-600000000002', 'cctp-sepolia-stellar-usdc-v1', '22222222-2222-4222-8222-800000000002', '0x' || lpad('bb72', 64, '0'), '0x' || lpad('bb82', 64, '0'), 'CONFIRMED');

INSERT INTO orb_receipt (id, org_id, intent_id, message_id, tx_id, asset, actual, fee, beneficiary, observed_at) VALUES
  ('11111111-1111-4111-8111-a00000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-600000000001', '11111111-1111-4111-8111-900000000001', '11111111-1111-4111-8111-800000000001', 'USDC', 999000, 1000, '0x' || lpad('f001', 40, '0'), '2026-01-01T00:35:00Z'),
  ('11111111-1111-4111-8111-a00000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-600000000002', '11111111-1111-4111-8111-900000000002', '11111111-1111-4111-8111-800000000002', 'USDC', 1099000, 1000, 'GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF', '2026-01-01T00:36:00Z'),
  ('22222222-2222-4222-8222-a00000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-600000000001', '22222222-2222-4222-8222-900000000001', '22222222-2222-4222-8222-800000000001', 'USDC', 1199000, 1000, '0x' || lpad('f002', 40, '0'), '2026-01-01T00:37:00Z'),
  ('22222222-2222-4222-8222-a00000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-600000000002', '22222222-2222-4222-8222-900000000002', '22222222-2222-4222-8222-800000000002', 'USDC', 1299000, 1000, 'GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H', '2026-01-01T00:38:00Z');

INSERT INTO orb_ledger_entry (id, org_id, treasury_id, asset, debit, credit, amount, evidence_id, posting_key, occurred_at) VALUES
  ('11111111-1111-4111-8111-b00000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000001', 'USDC', 'free', 'held', 1000000, '0x' || lpad('aa91', 64, '0'), '0x' || lpad('ca01', 64, '0'), '2026-01-01T00:40:00Z'),
  ('11111111-1111-4111-8111-b00000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000002', 'USDC', 'held', 'transit', 1100000, '0x' || lpad('aa92', 64, '0'), '0x' || lpad('ca02', 64, '0'), '2026-01-01T00:41:00Z'),
  ('22222222-2222-4222-8222-b00000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000001', 'USDC', 'free', 'held', 1200000, '0x' || lpad('bb91', 64, '0'), '0x' || lpad('cb01', 64, '0'), '2026-01-01T00:42:00Z'),
  ('22222222-2222-4222-8222-b00000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000002', 'USDC', 'held', 'transit', 1300000, '0x' || lpad('bb92', 64, '0'), '0x' || lpad('cb02', 64, '0'), '2026-01-01T00:43:00Z');

INSERT INTO orb_audit_event (id, org_id, treasury_id, actor, kind, evidence_id, previous, digest, trace_id, occurred_at) VALUES
  ('11111111-1111-4111-8111-c00000000001', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000001', 'ADMIN', 'INTENT_SUBMITTED', '0x' || lpad('da01', 64, '0'), '0x' || repeat('0', 64), '0x' || lpad('ea11', 64, '0'), '11111111-1111-4111-8111-d00000000001', '2026-01-01T00:45:00Z'),
  ('11111111-1111-4111-8111-c00000000002', '11111111-1111-4111-8111-111111111111', '11111111-1111-4111-8111-100000000002', 'ADMIN', 'RECEIPT_OBSERVED', '0x' || lpad('da02', 64, '0'), '0x' || lpad('ea11', 64, '0'), '0x' || lpad('ea12', 64, '0'), '11111111-1111-4111-8111-d00000000002', '2026-01-01T00:46:00Z'),
  ('22222222-2222-4222-8222-c00000000001', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000001', 'ADMIN', 'INTENT_SUBMITTED', '0x' || lpad('db01', 64, '0'), '0x' || repeat('0', 64), '0x' || lpad('eb11', 64, '0'), '22222222-2222-4222-8222-d00000000001', '2026-01-01T00:47:00Z'),
  ('22222222-2222-4222-8222-c00000000002', '22222222-2222-4222-8222-222222222222', '22222222-2222-4222-8222-100000000002', 'ADMIN', 'RECEIPT_OBSERVED', '0x' || lpad('db02', 64, '0'), '0x' || lpad('eb11', 64, '0'), '0x' || lpad('eb12', 64, '0'), '22222222-2222-4222-8222-d00000000002', '2026-01-01T00:48:00Z');

INSERT INTO orb_indexer_checkpoint (id, org_id, network, stream, height, block_hash, cursor, updated_at) VALUES
  ('11111111-1111-4111-8111-e00000000001', '11111111-1111-4111-8111-111111111111', 'stellar:testnet', 'cctp-events', 1001, '0x' || lpad('fa11', 64, '0'), 'cursor-1', '2026-01-01T00:50:00Z'),
  ('11111111-1111-4111-8111-e00000000002', '11111111-1111-4111-8111-111111111111', 'eip155:11155111', 'cctp-events', 1002, '0x' || lpad('fa12', 64, '0'), 'cursor-2', '2026-01-01T00:51:00Z'),
  ('22222222-2222-4222-8222-e00000000001', '22222222-2222-4222-8222-222222222222', 'stellar:testnet', 'cctp-events', 1003, '0x' || lpad('fb11', 64, '0'), 'cursor-3', '2026-01-01T00:52:00Z'),
  ('22222222-2222-4222-8222-e00000000002', '22222222-2222-4222-8222-222222222222', 'eip155:11155111', 'cctp-events', 1004, '0x' || lpad('fb12', 64, '0'), 'cursor-4', '2026-01-01T00:53:00Z');

COMMIT;
SQL

for tbl in \
  orb_organization \
  orb_treasury \
  orb_intent \
  orb_ledger_entry \
  orb_audit_event \
  orb_indexer_checkpoint \
  orb_balance_observation \
  orb_balance_projection
do
  cnt=$(sql_exec src orbitra "SELECT count(*) FROM public.${tbl};")
  if [[ "$cnt" -lt 2 ]]; then
    echo "ERROR: expected >= 2 seeded rows in ${tbl} before backup, found ${cnt}" >&2
    exit 1
  fi
done

capture_table_counts() {
  local target="$1"
  local out_file="$2"
  sql_stdin "$target" orbitra >"$out_file" <<'SQL'
BEGIN;
CREATE TEMP TABLE _orb_counts (tbl text, row_count bigint) ON COMMIT DROP;
DO $$
DECLARE
  r record;
  cnt bigint;
BEGIN
  FOR r IN
    SELECT c.relname AS tbl
    FROM pg_class c
    JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE n.nspname = 'public' AND c.relkind = 'r'
    ORDER BY c.relname
  LOOP
    EXECUTE format('SELECT count(*) FROM public.%I', r.tbl) INTO cnt;
    INSERT INTO _orb_counts VALUES (r.tbl, cnt);
  END LOOP;
END
$$;
SELECT tbl || '|' || row_count FROM _orb_counts ORDER BY tbl;
COMMIT;
SQL
}

capture_table_counts src "$workspace/src_counts.txt"
sql_exec src orbitra "
  SELECT to_jsonb(p)::text
  FROM public.orb_balance_projection AS p
  ORDER BY p.org_id, p.treasury_id, p.account_id, p.asset;
" >"$workspace/src_projection.txt"
sql_exec src orbitra "
  SELECT to_jsonb(c)::text
  FROM public.orb_indexer_checkpoint AS c
  ORDER BY to_jsonb(c)::text;
" >"$workspace/src_checkpoints.txt"

echo "Running real backup via infra/backend/restore.sh..."
bash infra/backend/restore.sh backup "$SRC_DSN" "$TMP_BACKUP"

payload_file="$TMP_BACKUP/orbitra.dump"
if [[ ! -s "$payload_file" ]]; then
  echo "ERROR: real backup did not produce non-empty $payload_file" >&2
  exit 1
fi

echo "Verifying backup integrity via infra/backend/restore.sh..."
bash infra/backend/restore.sh verify "$TMP_BACKUP"

echo "Running negative tamper rejection checks..."
rm -rf "$TMP_TAMPER"
cp -R "$TMP_BACKUP" "$TMP_TAMPER"
tamper_payload="$TMP_TAMPER/orbitra.dump"
printf 'CORRUPT!' | dd of="$tamper_payload" bs=1 count=8 conv=notrunc 2>/dev/null

set +e
bash infra/backend/restore.sh verify "$TMP_TAMPER" >"$workspace/tamper_verify.log" 2>&1
tamper_verify_rc=$?
bash infra/backend/restore.sh restore "$DST_DSN" "$TMP_TAMPER" >"$workspace/tamper_restore.log" 2>&1
tamper_restore_rc=$?
set -e

if [[ "$tamper_verify_rc" -eq 0 ]]; then
  echo "ERROR: infra/backend/restore.sh verify unexpectedly SUCCEEDED on corrupted backup" >&2
  cat "$workspace/tamper_verify.log" >&2 || true
  exit 1
fi
if [[ "$tamper_restore_rc" -eq 0 ]]; then
  echo "ERROR: infra/backend/restore.sh restore unexpectedly SUCCEEDED on corrupted backup" >&2
  cat "$workspace/tamper_restore.log" >&2 || true
  exit 1
fi

dst_tables_after_tamper=$(sql_exec dst orbitra "
  SELECT count(*)
  FROM pg_class AS c
  JOIN pg_namespace AS n ON n.oid = c.relnamespace
  WHERE n.nspname = 'public' AND c.relkind = 'r';
")
if [[ "$dst_tables_after_tamper" != "0" ]]; then
  echo "ERROR: target DB was mutated by rejected tampered restore (found ${dst_tables_after_tamper} tables)" >&2
  exit 1
fi

echo "Restoring verified backup into second clean PostgreSQL 17 instance..."
bash infra/backend/restore.sh restore "$DST_DSN" "$TMP_BACKUP"

echo "Running resume-checkpoint against restored database..."
bash infra/backend/restore.sh resume-checkpoint "$DST_DSN" "$TMP_BACKUP"

dst_total_tables=$(sql_exec dst orbitra "
  SELECT count(*) FROM pg_class AS c JOIN pg_namespace AS n ON n.oid = c.relnamespace
  WHERE n.nspname = 'public' AND c.relkind = 'r';
")
dst_forced_rls=$(sql_exec dst orbitra "
  SELECT count(*) FROM pg_class AS c JOIN pg_namespace AS n ON n.oid = c.relnamespace
  WHERE n.nspname = 'public' AND c.relkind = 'r' AND c.relrowsecurity AND c.relforcerowsecurity;
")
dst_policy_tables=$(sql_exec dst orbitra "
  SELECT count(DISTINCT tablename) FROM pg_policies WHERE schemaname = 'public';
")
dst_view_ok=$(sql_exec dst orbitra "
  SELECT count(*) FROM pg_class AS c JOIN pg_namespace AS n ON n.oid = c.relnamespace
  WHERE n.nspname = 'public' AND c.relname = 'orb_balance_projection' AND c.relkind = 'v'
    AND 'security_invoker=true' = ANY(COALESCE(c.reloptions, ARRAY[]::text[]));
")
dst_role_ok=$(sql_exec dst orbitra "
  SELECT count(*) FROM pg_roles WHERE rolname = 'orbitra_runtime'
    AND NOT rolsuper AND NOT rolbypassrls AND NOT rolcanlogin AND NOT rolcreaterole AND NOT rolcreatedb;
")

if [[ "$dst_total_tables" != "107" || "$dst_forced_rls" != "107" || "$dst_policy_tables" != "107" ]]; then
  echo "ERROR: restored DB schema/RLS mismatch: tables=${dst_total_tables} forced_rls=${dst_forced_rls} policies=${dst_policy_tables}" >&2
  exit 1
fi
if [[ "$dst_view_ok" != "1" ]]; then
  echo "ERROR: restored DB missing orb_balance_projection with security_invoker=true" >&2
  exit 1
fi
if [[ "$dst_role_ok" != "1" ]]; then
  echo "ERROR: restored DB missing restricted orbitra_runtime role" >&2
  exit 1
fi

capture_table_counts dst "$workspace/dst_counts.txt"
if ! diff -u "$workspace/src_counts.txt" "$workspace/dst_counts.txt"; then
  echo "ERROR: restored table row counts differ from source database" >&2
  exit 1
fi

sql_exec dst orbitra "
  SELECT to_jsonb(p)::text
  FROM public.orb_balance_projection AS p
  ORDER BY p.org_id, p.treasury_id, p.account_id, p.asset;
" >"$workspace/dst_projection.txt"
if ! diff -u "$workspace/src_projection.txt" "$workspace/dst_projection.txt"; then
  echo "ERROR: restored orb_balance_projection differs from source database" >&2
  exit 1
fi

sql_exec dst orbitra "
  SELECT to_jsonb(c)::text
  FROM public.orb_indexer_checkpoint AS c
  ORDER BY to_jsonb(c)::text;
" >"$workspace/dst_checkpoints.txt"
if ! diff -u "$workspace/src_checkpoints.txt" "$workspace/dst_checkpoints.txt"; then
  echo "ERROR: restored orb_indexer_checkpoint differs from source database" >&2
  exit 1
fi

sql_stdin dst orbitra <<'SQL' >/dev/null
BEGIN;
SET LOCAL ROLE orbitra_runtime;

DO $$
DECLARE
  org_a CONSTANT uuid := '11111111-1111-4111-8111-111111111111';
  org_b CONSTANT uuid := '22222222-2222-4222-8222-222222222222';
  cnt integer;
  leaked integer;
  blocked boolean;
BEGIN
  PERFORM set_config('orbitra.org', '', true);
  SELECT count(*) INTO cnt FROM orb_treasury;
  IF cnt <> 0 THEN RAISE EXCEPTION 'Restored RLS leak: unset saw % orb_treasury rows', cnt; END IF;
  SELECT count(*) INTO cnt FROM orb_intent;
  IF cnt <> 0 THEN RAISE EXCEPTION 'Restored RLS leak: unset saw % orb_intent rows', cnt; END IF;
  SELECT count(*) INTO cnt FROM orb_ledger_entry;
  IF cnt <> 0 THEN RAISE EXCEPTION 'Restored RLS leak: unset saw % orb_ledger_entry rows', cnt; END IF;
  SELECT count(*) INTO cnt FROM orb_audit_event;
  IF cnt <> 0 THEN RAISE EXCEPTION 'Restored RLS leak: unset saw % orb_audit_event rows', cnt; END IF;
  SELECT count(*) INTO cnt FROM orb_indexer_checkpoint;
  IF cnt <> 0 THEN RAISE EXCEPTION 'Restored RLS leak: unset saw % orb_indexer_checkpoint rows', cnt; END IF;
  SELECT count(*) INTO cnt FROM orb_balance_projection;
  IF cnt <> 0 THEN RAISE EXCEPTION 'Restored RLS leak: unset saw % orb_balance_projection rows', cnt; END IF;

  PERFORM set_config('orbitra.org', org_a::text, true);
  SELECT count(*), count(*) FILTER (WHERE org_id <> org_a) INTO cnt, leaked FROM orb_treasury;
  IF cnt <> 2 OR leaked <> 0 THEN RAISE EXCEPTION 'Restored Tenant A orb_treasury mismatch: cnt=% leaked=%', cnt, leaked; END IF;
  SELECT count(*), count(*) FILTER (WHERE org_id <> org_a) INTO cnt, leaked FROM orb_intent;
  IF cnt <> 2 OR leaked <> 0 THEN RAISE EXCEPTION 'Restored Tenant A orb_intent mismatch: cnt=% leaked=%', cnt, leaked; END IF;
  SELECT count(*), count(*) FILTER (WHERE org_id <> org_a) INTO cnt, leaked FROM orb_ledger_entry;
  IF cnt <> 2 OR leaked <> 0 THEN RAISE EXCEPTION 'Restored Tenant A orb_ledger_entry mismatch: cnt=% leaked=%', cnt, leaked; END IF;
  SELECT count(*), count(*) FILTER (WHERE org_id <> org_a) INTO cnt, leaked FROM orb_audit_event;
  IF cnt <> 2 OR leaked <> 0 THEN RAISE EXCEPTION 'Restored Tenant A orb_audit_event mismatch: cnt=% leaked=%', cnt, leaked; END IF;
  SELECT count(*), count(*) FILTER (WHERE org_id <> org_a) INTO cnt, leaked FROM orb_indexer_checkpoint;
  IF cnt <> 2 OR leaked <> 0 THEN RAISE EXCEPTION 'Restored Tenant A orb_indexer_checkpoint mismatch: cnt=% leaked=%', cnt, leaked; END IF;
  SELECT count(*), count(*) FILTER (WHERE org_id <> org_a) INTO cnt, leaked FROM orb_balance_projection;
  IF cnt <> 2 OR leaked <> 0 THEN RAISE EXCEPTION 'Restored Tenant A orb_balance_projection mismatch: cnt=% leaked=%', cnt, leaked; END IF;

  blocked := false;
  BEGIN
    INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at)
    VALUES (
      '33333333-3333-4333-8333-333333333333', org_b, 'Blocked Post-Restore Cross-Tenant Write',
      'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4', '0x' || lpad('ec99', 64, '0'), false, '2026-01-02T00:00:00Z'
    );
  EXCEPTION WHEN insufficient_privilege THEN
    blocked := true;
  END;
  IF NOT blocked THEN
    RAISE EXCEPTION 'Restored RLS failure: cross-tenant INSERT succeeded';
  END IF;

  PERFORM set_config('orbitra.org', org_b::text, true);
  SELECT count(*), count(*) FILTER (WHERE org_id <> org_b) INTO cnt, leaked FROM orb_treasury;
  IF cnt <> 2 OR leaked <> 0 THEN RAISE EXCEPTION 'Restored Tenant B orb_treasury mismatch: cnt=% leaked=%', cnt, leaked; END IF;
  SELECT count(*), count(*) FILTER (WHERE org_id <> org_b) INTO cnt, leaked FROM orb_balance_projection;
  IF cnt <> 2 OR leaked <> 0 THEN RAISE EXCEPTION 'Restored Tenant B orb_balance_projection mismatch: cnt=% leaked=%', cnt, leaked; END IF;
END
$$;

COMMIT;
SQL

proj_rows=$(wc -l < "$workspace/dst_projection.txt" | tr -d ' \r')
echo "Restore check summary: real non-mock backup/verify/tamper-reject(verify_rc=${tamper_verify_rc},restore_rc=${tamper_restore_rc})/restore/resume-checkpoint passed, 107/107 tables matched, 107/107 forced RLS preserved, orb_balance_projection matched (${proj_rows} rows), payload=$(basename "$payload_file"), mode=${pg_mode}"
