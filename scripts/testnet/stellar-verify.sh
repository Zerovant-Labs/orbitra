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

[[ -f "$WASM_PATH" ]] || {
  echo "FAIL: compile release wasm32v1-none contracts first" >&2
  exit 1
}

# The raw build exceeds the network's 131072 byte contract limit.
stellar contract optimize --wasm "$WASM_PATH" --wasm-out "${WASM_PATH%.wasm}.optimized.wasm"
WASM_PATH="${WASM_PATH%.wasm}.optimized.wasm"
(( $(wc -c < "$WASM_PATH") <= 131072 )) || { echo "FAIL: $WASM_PATH exceeds 131072 bytes" >&2; exit 1; }

ADMIN_ADDR="$(stellar keys address "$STELLAR_ADMIN_IDENTITY" | tr -d '\r')"
OP_ADDR="$(stellar keys address "$STELLAR_OPERATOR_IDENTITY" | tr -d '\r')"
OUTSIDER_ADDR="$(stellar keys address "$STELLAR_OUTSIDER_IDENTITY" | tr -d '\r')"
EPOCH_HEX="${ORBITRA_EPOCH_HEX:-1111111111111111111111111111111111111111111111111111111111111111}"

echo "== 1. Upload WASM and deploy TreasuryPolicy on Stellar Testnet =="
POLICY_WASM_HASH="$(stellar contract upload --wasm "$WASM_PATH" --source "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" | tail -n 1 | tr -d '\r')"
echo "Uploaded treasury-policy WASM: $POLICY_WASM_HASH"

# The constructor needs one rail, and a rail binds to an existing treasury. Without a configured
# rail, the CCTP slot gets a reserved contract address with nothing deployed, so no dispatch can run.
CCTP_SLOT="${ORBITRA_STELLAR_CCTP_CONTRACT:-}"
if [[ -z "$CCTP_SLOT" ]]; then
  CCTP_SLOT="$(stellar contract id wasm --salt "$(openssl rand -hex 32)" --source-account "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" | tr -d '\r')"
  echo "CCTP slot reserved, not deployed: $CCTP_SLOT"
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
  --rails "{\"cctp\":\"$CCTP_SLOT\",\"oft\":null,\"its\":null}" | tail -n 1 | tr -d '\r')"
echo "Deployed TreasuryPolicy contract: $CONTRACT_ID"

echo "== 2. Pin active WASM, upgrade to second hash, and rollback on L1 =="
stellar contract invoke --id "$CONTRACT_ID" --source "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" --send=yes -- \
  pin_wasm --admin "$ADMIN_ADDR" --current_wasm_hash "$POLICY_WASM_HASH"

# Only a distinct, storage-compatible TreasuryPolicy build proves an upgrade.
V2_WASM_HASH="${ORBITRA_V2_WASM_HASH:-}"
if [[ -n "$V2_WASM_HASH" && "$V2_WASM_HASH" != "$POLICY_WASM_HASH" ]]; then
  invoke() {
    stellar contract invoke --id "$CONTRACT_ID" --source "$STELLAR_ADMIN_IDENTITY" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" "$@"
  }
  snapshot() {
    for view in state_commitment admins_version rails route_pause_mask active_wasm; do
      echo "$view=$(invoke -- "$view")"
    done
    echo "code_sha256=$(stellar contract fetch --id "$CONTRACT_ID" --rpc-url "$RPC_URL" --network-passphrase "$PASSPHRASE" | shasum -a 256 | cut -d' ' -f1)"
  }
  echo "-- before upgrade"; snapshot
  invoke --send=yes -- upgrade --admin "$ADMIN_ADDR" --new_wasm_hash "$V2_WASM_HASH"
  echo "-- after upgrade"; snapshot
  invoke --send=yes -- rollback --admin "$ADMIN_ADDR"
  echo "-- after rollback"; snapshot
else
  echo "BLOCKED: upgrade/rollback needs ORBITRA_V2_WASM_HASH, a second compatible TreasuryPolicy build"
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
echo "PASS: unauthorized set_pause rejected at simulation, no L1 transaction (rc=$FAIL_RC)"

echo "Record emitted L1 transaction hashes in ORBITRA testnet evidence before unblocking G2-G4."
