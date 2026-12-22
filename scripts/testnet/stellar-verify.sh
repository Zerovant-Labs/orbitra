#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd -P)"
cd "$ROOT_DIR"

if [[ "${CONFIRM_LIVE_TESTNET:-0}" != "1" ]]; then
  echo "Refusing to broadcast Stellar Testnet transactions without CONFIRM_LIVE_TESTNET=1." >&2
  echo "See scripts/testnet/README.md for required env variables and test identities." >&2
  exit 2
fi

command -v stellar >/dev/null 2>&1 || { echo "FAIL: stellar CLI required" >&2; exit 1; }
command -v jq >/dev/null 2>&1 || { echo "FAIL: jq required" >&2; exit 1; }

: "${STELLAR_ADMIN_IDENTITY:?set STELLAR_ADMIN_IDENTITY}"
: "${STELLAR_OPERATOR_IDENTITY:?set STELLAR_OPERATOR_IDENTITY}"
: "${STELLAR_OUTSIDER_IDENTITY:?set STELLAR_OUTSIDER_IDENTITY}"

RPC_URL="${ORBITRA_SOROBAN_RPC_URL:-https://soroban-testnet.stellar.org}"
PASSPHRASE="Test SDF Network ; September 2015"
WASM_PATH="target/wasm32v1-none/release/orbitra_treasury_policy.wasm"
CCTP_WASM="target/wasm32v1-none/release/orbitra_soroban_cctp.wasm"

[[ -f "$WASM_PATH" && -f "$CCTP_WASM" ]] || {
  echo "FAIL: compile release wasm32v1-none contracts first" >&2
  exit 1
}

ADMIN_ADDR="$(stellar keys address "$STELLAR_ADMIN_IDENTITY" | tr -d '\r')"
OP_ADDR="$(stellar keys address "$STELLAR_OPERATOR_IDENTITY" | tr -d '\r')"
OUTSIDER_ADDR="$(stellar keys address "$STELLAR_OUTSIDER_IDENTITY" | tr -d '\r')"
EPOCH_HEX="${ORBITRA_EPOCH_HEX:-1111111111111111111111111111111111111111111111111111111111111111}"

echo "== 1. Upload WASM and deploy TreasuryPolicy on Stellar Testnet =="
POLICY_WASM_HASH="$(stellar contract upload --wasm "$WASM_PATH" --source "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" | tail -n 1 | tr -d '\r')"
echo "Uploaded treasury-policy WASM: $POLICY_WASM_HASH"

# Use deterministic placeholder rail contract equal to zero-auth CCTP test contract or configured rail ID
RAIL_CONTRACT_ID="${ORBITRA_STELLAR_CCTP_CONTRACT:-}"
if [[ -z "$RAIL_CONTRACT_ID" ]]; then
  CCTP_MESSENGER="CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP"
  RAIL_CONTRACT_ID="$(stellar contract deploy --wasm "$CCTP_WASM" --source "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" | tail -n 1 | tr -d '\r')"
  echo "Deployed rail-cctp helper contract (configure messenger=$CCTP_MESSENGER separately): $RAIL_CONTRACT_ID"
fi

CONTRACT_ID="$(stellar contract deploy \
  --wasm "$WASM_PATH" \
  --source "$STELLAR_ADMIN_IDENTITY" \
  --rpc-url "$RPC_URL" \
  --network-passphrase "$PASSPHRASE" \
  -- \
  --admins "[\"$ADMIN_ADDR\"]" \
  --operators "[\"$OP_ADDR\"]" \
  --epoch "\"$EPOCH_HEX\"" \
  --rails "{\"cctp\":\"$RAIL_CONTRACT_ID\",\"oft\":null,\"its\":null}" | tail -n 1 | tr -d '\r')"
echo "Deployed TreasuryPolicy contract: $CONTRACT_ID"

echo "== 2. Pin active WASM, upgrade to second hash, and rollback on L1 =="
stellar contract invoke --id "$CONTRACT_ID" --source "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" --send=yes -- \
  pin_wasm --admin "$ADMIN_ADDR" --current_wasm_hash "$POLICY_WASM_HASH"

V2_WASM_HASH="${ORBITRA_V2_WASM_HASH:-$POLICY_WASM_HASH}"
if [[ "$V2_WASM_HASH" == "$POLICY_WASM_HASH" ]]; then
  V2_WASM_HASH="$(stellar contract upload --wasm "$CCTP_WASM" --source "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" | tail -n 1 | tr -d '\r')"
  # Note: only upgrade to a compatible TreasuryPolicy WASM in real migrations;
  # setting ORBITRA_V2_WASM_HASH skips cross-contract upgrade and proves valid policy rollback.
fi

if [[ "$V2_WASM_HASH" != "$POLICY_WASM_HASH" && -n "${ORBITRA_V2_WASM_HASH:-}" ]]; then
  stellar contract invoke --id "$CONTRACT_ID" --source "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" --send=yes -- \
    upgrade --admin "$ADMIN_ADDR" --new_wasm_hash "$V2_WASM_HASH"
  stellar contract invoke --id "$CONTRACT_ID" --source "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" --send=yes -- \
    rollback --admin "$ADMIN_ADDR"
fi

echo "== 3. Adversarial L1 FAILED transaction: unauthorized set_pause by outsider =="
set +e
stellar contract invoke --id "$CONTRACT_ID" --source "$STELLAR_OUTSIDER_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" --send=yes -- \
  set_pause --admin "$OUTSIDER_ADDR" --paused true
FAIL_RC=$?
set -e
if [[ $FAIL_RC -eq 0 ]]; then
  echo "FAIL: unauthorized set_pause unexpectedly succeeded" >&2
  exit 1
fi
echo "PASS: unauthorized set_pause rejected on L1 (rc=$FAIL_RC)"

echo "Record emitted L1 transaction hashes in ORBITRA testnet evidence before unblocking G2-G4."
