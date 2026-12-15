#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/worker-env.sh "${1:-L0}"
test "$(node --version)" = v22.22.0
test "$(pnpm --version)" = 10.32.1
test "$(rustc --version | awk '{print $2}')" = 1.100.1
rustup target list --installed | grep -qx wasm32v1-none
bash scripts/python.sh planning/validate.py
cargo metadata --offline --locked --no-deps --format-version 1 | jq -e '.workspace_members | length == 15' >/dev/null
test -f packages/generated-types/src/index.ts
test -f crates/rail-common/src/wire.rs
printf 'Doctor passed for %s slot %s, DB port %s and API port %s\n' "${1:-L0}" "$ORBITRA_SLOT" "$ORBITRA_DB_PORT" "$ORBITRA_API_PORT"
