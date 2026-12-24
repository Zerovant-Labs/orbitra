#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
cd "$SCRIPT_DIR/.."

bash scripts/provenance.sh
bash scripts/check-schema.sh
bash scripts/test-classifier.sh
bash scripts/scan-secrets.sh
bash scripts/audit-coverage.sh
node scripts/proof-matrix.mjs verify
node --test tests/lead/provenance.mjs

if [[ "${ORBITRA_MODE:-LOCAL}" != "TESTNET" ]]; then
  echo "Release promotion blocked: set ORBITRA_MODE=TESTNET with a verified testnet manifest and live L01-L08 evidence." >&2
  exit 1
fi

manifest_path="${ORBITRA_TESTNET_MANIFEST:-${ORBITRA_MANIFEST:-config/testnet.r2.1.manifest.json}}"
if [[ -z "$manifest_path" || ! -f "$manifest_path" ]]; then
  echo "Release promotion blocked: ORBITRA_TESTNET_MANIFEST must point to a valid TESTNET JSON manifest." >&2
  exit 1
fi

bash scripts/python.sh - "$manifest_path" <<'PY'
import json
from pathlib import Path
import sys
from jsonschema import Draft202012Validator

schema = json.loads(Path("config/testnet.schema.json").read_text(encoding="utf-8"))
manifest = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
Draft202012Validator(schema).validate(manifest)
print(f"Release manifest verified: mode={manifest['mode']} revision={manifest['revision']}")
PY

node scripts/verify-evidence.mjs --manifest "$manifest_path"
node --test tests/e08/verify-evidence.test.mjs
