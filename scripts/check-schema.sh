#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
scratch=$(mktemp -d)
trap 'rm -f "$scratch/wire.rs" "$scratch/index.ts"; rmdir "$scratch"' EXIT
bash scripts/python.sh planning/validate.py
for file in openapi.yaml domain-types.yaml contract-events.yaml errors.yaml compatibility.md; do
  cmp "spec/$file" "planning/interfaces/$file"
done
diff -r spec/fixtures planning/interfaces/fixtures
diff -r spec/event-schemas planning/interfaces/event-schemas
cmp spec/route-matrix.yaml planning/integrations/route-matrix.yaml
cmp spec/transitions.yaml planning/financial/transitions.yaml
pnpm exec openapi-typescript spec/openapi.yaml -o "$scratch/index.ts"
bash scripts/python.sh scripts/generate-wire.py "$scratch/wire.rs"
cmp packages/generated-types/src/index.ts "$scratch/index.ts"
cmp crates/rail-common/src/wire.rs "$scratch/wire.rs"
