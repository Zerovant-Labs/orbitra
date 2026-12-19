#!/usr/bin/env bash
set -euo pipefail

# Per-treasury R3 TreasuryPolicy deployment checklist/driver.
# Dry-run by default. Pass --execute only with operator-verified WASM hash,
# Stellar CLI identity alias, and explicit approval to spend testnet XLM.
# Never modifies historical evidence/lead/ artifacts.

EXECUTE=0
if [[ "${1:-}" == "--execute" ]]; then
  EXECUTE=1
fi

WASM_PATH="${ORBITRA_R3_POLICY_WASM:-target/wasm32v1-none/release/treasury_policy.wasm}"
SOURCE_ALIAS="${ORBITRA_STELLAR_SOURCE_ALIAS:-}"
ADMIN_G="${ORBITRA_R3_ADMIN_G:-}"
OPERATOR_G="${ORBITRA_R3_OPERATOR_G:-}"
EPOCH_HEX="${ORBITRA_R3_EPOCH_HEX:-}"
RAILS_JSON="${ORBITRA_R3_RAILS_JSON:-}"
RPC_URL="${ORBITRA_SOROBAN_RPC_URL:-https://soroban-testnet.stellar.org}"
NET_PASSPHRASE="Test SDF Network ; September 2015"

echo "Orbitra R3 per-treasury deployment helper (dry_run=$((1 - EXECUTE)))"
echo "  wasm:     $WASM_PATH"
echo "  rpc_url:  $RPC_URL"
echo "  note:     Preserves historical evidence/lead/ untouched; record new contract ID in evidence/r3/."

if [[ "$EXECUTE" -eq 0 ]]; then
  echo "DRY RUN ONLY. Required env vars for --execute:"
  echo "  ORBITRA_STELLAR_SOURCE_ALIAS, ORBITRA_R3_ADMIN_G, ORBITRA_R3_OPERATOR_G, ORBITRA_R3_EPOCH_HEX, ORBITRA_R3_RAILS_JSON"
  echo "Planned Stellar CLI sequence:"
  echo "  1. stellar contract upload --wasm \"$WASM_PATH\" --source-account <ALIAS> --rpc-url \"$RPC_URL\" --network-passphrase \"$NET_PASSPHRASE\""
  echo "  2. stellar contract deploy --wasm-hash <HASH> --source-account <ALIAS> --rpc-url \"$RPC_URL\" --network-passphrase \"$NET_PASSPHRASE\" -- --admins '[\"<ADMIN_G>\"]' --operators '[\"<OPERATOR_G>\"]' --epoch <EPOCH_HEX> --rails '<RAILS_JSON>'"
  echo "  3. Record deployed C... contract ID and tx hashes in an isolated R3 manifest entry (never overwrite evidence/lead/)."
  exit 0
fi

for var in SOURCE_ALIAS ADMIN_G OPERATOR_G EPOCH_HEX RAILS_JSON; do
  if [[ -z "${!var}" ]]; then
    echo "ERROR: missing required env var for $var" >&2
    exit 1
  fi
done

if [[ ! -f "$WASM_PATH" ]]; then
  echo "ERROR: WASM file not found: $WASM_PATH" >&2
  exit 1
fi

WASM_HASH=$(stellar contract upload \
  --wasm "$WASM_PATH" \
  --source-account "$SOURCE_ALIAS" \
  --rpc-url "$RPC_URL" \
  --network-passphrase "$NET_PASSPHRASE")
echo "UPLOADED_WASM_HASH=$WASM_HASH"

CONTRACT_ID=$(stellar contract deploy \
  --wasm-hash "$WASM_HASH" \
  --source-account "$SOURCE_ALIAS" \
  --rpc-url "$RPC_URL" \
  --network-passphrase "$NET_PASSPHRASE" \
  -- \
  --admins "[\"$ADMIN_G\"]" \
  --operators "[\"$OPERATOR_G\"]" \
  --epoch "$EPOCH_HEX" \
  --rails "$RAILS_JSON")
echo "DEPLOYED_R3_TREASURY_CONTRACT=$CONTRACT_ID"
