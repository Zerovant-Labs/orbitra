#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ ${ORBITRA_MODE:-LOCAL} == LOCAL ]] || exit 2
workspace=$(mktemp -d)
port=$((15432 + ${ORBITRA_SLOT:-0}))
pg_bin=${ORBITRA_PG_BIN:-$(pg_config --bindir 2>/dev/null || true)}
socket="$workspace"
container=""
cleanup() {
  if [[ -n $container ]]; then
    docker rm --force "$container" >/dev/null 2>&1 || true
  elif [[ -f "$workspace/data/postmaster.pid" ]]; then
    "$pg_bin/pg_ctl" -D "$workspace/data" -m fast -w stop >/dev/null
  fi
  rm -rf "$workspace"
}
trap cleanup EXIT
if [[ -x "$pg_bin/initdb" && $("$pg_bin/postgres" --version) == *" 17."* && $(id -u) != 0 ]]; then
  "$pg_bin/initdb" -A trust -D "$workspace/data" >/dev/null
  "$pg_bin/pg_ctl" -D "$workspace/data" -l "$workspace/server.log" -o "-c listen_addresses='' -k $socket -p $port" -w start >/dev/null
  sql() { "$pg_bin/psql" -XAtq -h "$socket" -p "$port" -d postgres -v ON_ERROR_STOP=1 "$@"; }
else
  image=docker.io/library/postgres:17.12-bookworm@sha256:1eff563f6c868b9b433566e9f3cf6e5c79fbd3b95bf70ec7277d376cdbfc50d7
  container=$(docker run --rm -d --network none -e POSTGRES_HOST_AUTH_METHOD=trust "$image")
  for ((attempt=0; attempt<30; attempt++)); do
    docker exec "$container" pg_isready -U postgres -d postgres -h 127.0.0.1 > /dev/null 2>&1 && break
    sleep 1
  done
  sql() { docker exec -i "$container" psql -XAtq -U postgres -d postgres -v ON_ERROR_STOP=1 "$@"; }
fi
awk '/^```sql$/{block=1; next} /^```$/{block=0} block' planning/interfaces/database-schema.md | sql
sql -c 'SELECT count(*) FROM pg_class AS c JOIN pg_namespace AS n ON n.oid = c.relnamespace WHERE n.nspname = '\''public'\'' AND c.relkind = '\''r'\'' AND c.relrowsecurity AND c.relforcerowsecurity' | grep -qx 34
echo 'Verified 34 PostgreSQL tables with forced tenant row security'
