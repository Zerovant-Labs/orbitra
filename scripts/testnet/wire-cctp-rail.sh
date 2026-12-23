#!/usr/bin/env bash
# Give one testnet treasury its own CCTP rail. A rail is bound to a single treasury when it is
# deployed, so the manifest's default rail refuses every other treasury's dispatch.
# Usage: wire-cctp-rail.sh <TREASURY_C_ADDR> <ADMIN_IDENTITY> <TREASURY_EPOCH_HEX>
# The rail config carries the treasury epoch (the treasury record shows it).
# set_rails replaces all three rail slots: OFT and ITS are cleared.
set -euo pipefail

TREASURY=${1:?usage: wire-cctp-rail.sh <TREASURY_C_ADDR> <ADMIN_IDENTITY> <TREASURY_EPOCH_HEX>}
ADMIN=${2:?usage: wire-cctp-rail.sh <TREASURY_C_ADDR> <ADMIN_IDENTITY> <TREASURY_EPOCH_HEX>}
EPOCH=${3:?usage: wire-cctp-rail.sh <TREASURY_C_ADDR> <ADMIN_IDENTITY> <TREASURY_EPOCH_HEX>}
EPOCH=${EPOCH#0x}
[[ $EPOCH =~ ^[0-9a-f]{64}$ ]] || { echo "not a 32-byte lowercase hex epoch: $EPOCH" >&2; exit 1; }
[[ $TREASURY =~ ^C[A-Z2-7]{55}$ ]] || { echo "not a contract address: $TREASURY" >&2; exit 1; }

# The rail to copy the code and provider settings from.
REF=$(jq -er '.contracts.stellar.railCctp' "$(dirname "$0")/../../config/testnet.manifest.json")
invoke() { stellar contract invoke --id "$1" --source-account "$ADMIN" --network testnet "${@:2}"; }
read_ref() { invoke "$REF" --send=no -- "$1" | tr -d '"'; }

PROVIDER=$(read_ref provider)
TOKEN=$(read_ref token)
CONFIG=$(read_ref config)
# Bytes 68..100 are the epoch.
CONFIG=${CONFIG:0:136}$EPOCH${CONFIG:200}

WASM=$(mktemp)
trap 'rm -f "$WASM"' EXIT
stellar contract fetch --id "$REF" --network testnet --out-file "$WASM"
RAIL=$(stellar contract deploy --wasm "$WASM" --source-account "$ADMIN" --network testnet -- \
  --treasury "$TREASURY" --provider "$PROVIDER" --token "$TOKEN" --config "$CONFIG")
echo "rail: $RAIL"

invoke "$TREASURY" -- set_rails --admin "$ADMIN" --rails "{\"cctp\":\"$RAIL\",\"its\":null,\"oft\":null}"
echo "Fund the treasury contract with testnet USDC before dispatching:"
echo "  stellar contract invoke --id $TOKEN --source-account <HOLDER> --network testnet -- transfer --from <HOLDER> --to $TREASURY --amount <ATOMIC_UNITS>"
