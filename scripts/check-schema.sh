#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd -P)"
cd "$ROOT_DIR"

scratch=$(mktemp -d ".tmp-check-schema.XXXXXX")
cleanup() {
  rm -rf "$ROOT_DIR/$scratch"
}
trap cleanup EXIT INT TERM

bash scripts/python.sh scripts/validate-spec.py
pnpm exec openapi-typescript spec/openapi.yaml -o "$scratch/index.ts"
bash scripts/python.sh scripts/generate-wire.py "$scratch/wire.rs"

cmp packages/generated-types/src/index.ts "$scratch/index.ts"
cmp crates/rail-common/src/wire.rs "$scratch/wire.rs"
echo "Schema check passed: spec validated, OpenAPI TS + Rust wire DTOs match 1:1"
