#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
cd "$SCRIPT_DIR/.."

source scripts/worker-env.sh "${1:-L0}"

node_ver="$(node --version | tr -d '\r')"
test "$node_ver" = v22.22.0

pnpm_ver="$(pnpm --version | tr -d '\r')"
test "$pnpm_ver" = 10.32.1

rustc_ver="$(rustc --version | tr -d '\r' | awk '{print $2}')"
test "$rustc_ver" = 1.100.1

rustup target list --installed | tr -d '\r' | grep -qx wasm32v1-none

bash scripts/python.sh scripts/validate-spec.py

cargo metadata --offline --locked --no-deps --format-version 1 | tr -d '\r' | bash scripts/python.sh -c '
import json, sys
data = json.load(sys.stdin)
members = data.get("workspace_members", [])
assert isinstance(members, list) and len(members) == 15, len(members)
'

test -f packages/generated-types/src/index.ts
test -f crates/rail-common/src/wire.rs

printf 'Doctor passed for %s slot %s, DB port %s and API port %s\n' "${1:-L0}" "$ORBITRA_SLOT" "$ORBITRA_DB_PORT" "$ORBITRA_API_PORT"
