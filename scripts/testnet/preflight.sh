#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd -P)"
cd "$ROOT_DIR"

echo "== Tallyrail Testnet Preflight =="

for wasm in \
  target/wasm32v1-none/release/orbitra_treasury_policy.wasm \
  target/wasm32v1-none/release/orbitra_soroban_cctp.wasm \
  target/wasm32v1-none/release/orbitra_soroban_layerzero.wasm \
  target/wasm32v1-none/release/orbitra_soroban_axelar.wasm
do
  if [[ ! -f "$wasm" ]]; then
    echo "FAIL: missing compiled Soroban WASM binary: $wasm" >&2
    echo "Build with: cargo build --release --target wasm32v1-none --locked --offline -p orbitra-treasury-policy -p orbitra-soroban-cctp -p orbitra-soroban-layerzero -p orbitra-soroban-axelar" >&2
    exit 1
  fi
  echo "OK WASM: $wasm ($(wc -c < "$wasm" | tr -d ' ') bytes)"
done

if command -v stellar >/dev/null 2>&1; then
  echo "OK CLI: $(stellar --version | head -n 1 | tr -d '\r')"
else
  echo "WARN CLI: stellar CLI not found on PATH (required for Soroban testnet deploy/invoke)"
fi

if command -v forge >/dev/null 2>&1; then
  echo "OK CLI: $(forge --version | head -n 1 | tr -d '\r')"
elif [[ -x .orbitra/toolchain/foundry/forge ]]; then
  echo "OK CLI: .orbitra/toolchain/foundry/forge present"
else
  echo "WARN CLI: forge not found on Windows PATH (use WSL Ubuntu .orbitra/toolchain/foundry/forge)"
fi

if [[ "${ORBITRA_MODE:-LOCAL}" != "TESTNET" ]]; then
  echo "INFO: ORBITRA_MODE=${ORBITRA_MODE:-LOCAL}; set ORBITRA_MODE=TESTNET and configure RPC/keys before live execution."
  exit 0
fi

manifest_path="${ORBITRA_TESTNET_MANIFEST:-${ORBITRA_MANIFEST:-config/testnet.manifest.json}}"
if [[ -z "$manifest_path" || ! -f "$manifest_path" ]]; then
  echo "FAIL: ORBITRA_TESTNET_MANIFEST must point to an existing TESTNET JSON manifest when ORBITRA_MODE=TESTNET." >&2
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
print(f"OK manifest: mode={manifest['mode']} epoch={manifest['epoch']} routes={len(manifest['routesEnabled'])}")
PY

if [[ -n "${ORBITRA_SOROBAN_RPC_URL:-}" ]] && command -v curl >/dev/null 2>&1; then
  if curl -fsS -X POST "$ORBITRA_SOROBAN_RPC_URL" -H 'Content-Type: application/json' \
    -d '{"jsonrpc":"2.0","id":1,"method":"getHealth"}' >/dev/null; then
    echo "OK RPC: Soroban RPC reachable ($ORBITRA_SOROBAN_RPC_URL)"
  else
    echo "FAIL: Soroban RPC health probe failed ($ORBITRA_SOROBAN_RPC_URL)" >&2
    exit 1
  fi
fi

if [[ -n "${ORBITRA_SEPOLIA_RPC_URL:-}" ]] && command -v curl >/dev/null 2>&1; then
  if curl -fsS -X POST "$ORBITRA_SEPOLIA_RPC_URL" -H 'Content-Type: application/json' \
    -d '{"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]}' | grep -qi '0xaa36a7'; then
    echo "OK RPC: Sepolia RPC returned chainId 0xaa36a7"
  else
    echo "FAIL: Sepolia RPC did not return chainId 0xaa36a7 ($ORBITRA_SEPOLIA_RPC_URL)" >&2
    exit 1
  fi
fi

echo "PASS: live testnet preflight succeeded"
