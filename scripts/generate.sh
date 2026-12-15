#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
pnpm exec openapi-typescript spec/openapi.yaml -o packages/generated-types/src/index.ts
bash scripts/python.sh scripts/generate-wire.py crates/rail-common/src/wire.rs
