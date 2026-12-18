#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

cd "$(dirname "$0")/.."

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

tool_scratch="$scratch"
if command -v cygpath >/dev/null 2>&1; then
  tool_scratch=$(cygpath -m "$scratch" | tr -d '\r')
fi

bash scripts/python.sh scripts/validate-spec.py
pnpm exec openapi-typescript spec/openapi.yaml -o "$tool_scratch/index.ts"
bash scripts/python.sh scripts/generate-wire.py "$tool_scratch/wire.rs"

cmp packages/generated-types/src/index.ts "$scratch/index.ts"
cmp crates/rail-common/src/wire.rs "$scratch/wire.rs"
echo "Schema check passed: spec validated, OpenAPI TS + Rust wire DTOs match 1:1"
