#!/usr/bin/env bash
# Give one testnet treasury its own CCTP rail and Sepolia vault. A rail is bound to a single
# treasury when it is deployed, and so is an OrbitraVault (with its ReferenceDeposit): this script
# deploys a new pair on Sepolia, then a rail that names it.
# Usage: CONFIRM_LIVE_TESTNET=1 wire-cctp-rail.sh <TREASURY_C_ADDR> <ADMIN_IDENTITY> <TREASURY_EPOCH_HEX>
# Env for the Sepolia deploy (as for sepolia-verify.sh): ORBITRA_SEPOLIA_RPC_URL,
# SEPOLIA_DEPLOYER_ADDRESS, ETH_KEYSTORE_ACCOUNT, ETH_PASSWORD (password file).
# The rail config carries the treasury epoch (the treasury record shows it).
# set_rails replaces all three rail slots: OFT and ITS are cleared.
set -euo pipefail

TREASURY=${1:?usage: wire-cctp-rail.sh <TREASURY_C_ADDR> <ADMIN_IDENTITY> <TREASURY_EPOCH_HEX>}
ADMIN=${2:?usage: wire-cctp-rail.sh <TREASURY_C_ADDR> <ADMIN_IDENTITY> <TREASURY_EPOCH_HEX>}
EPOCH=${3:?usage: wire-cctp-rail.sh <TREASURY_C_ADDR> <ADMIN_IDENTITY> <TREASURY_EPOCH_HEX>}
EPOCH=${EPOCH#0x}
[[ $EPOCH =~ ^[0-9a-f]{64}$ ]] || { echo "not a 32-byte lowercase hex epoch: $EPOCH" >&2; exit 1; }
[[ $TREASURY =~ ^C[A-Z2-7]{55}$ ]] || { echo "not a contract address: $TREASURY" >&2; exit 1; }
[[ ${CONFIRM_LIVE_TESTNET:-} == 1 ]] || { echo "set CONFIRM_LIVE_TESTNET=1: this deploys on Sepolia and Stellar testnet" >&2; exit 1; }
RPC=${ORBITRA_SEPOLIA_RPC_URL:?set ORBITRA_SEPOLIA_RPC_URL}
DEPLOYER=${SEPOLIA_DEPLOYER_ADDRESS:?set SEPOLIA_DEPLOYER_ADDRESS}
: "${ETH_KEYSTORE_ACCOUNT:?set ETH_KEYSTORE_ACCOUNT}" "${ETH_PASSWORD:?set ETH_PASSWORD}"
ROOT=$(cd "$(dirname "$0")/../.." && pwd)

# The rail to copy the code and provider settings from.
REF=$(jq -er '.contracts.stellar.railCctp' "$ROOT/config/testnet.manifest.json")
# Circle and Stellar source values are copied from the manifest vault.
REF_VAULT=$(jq -er '.contracts.sepolia.orbitraVault' "$ROOT/config/testnet.manifest.json")
REF_DEPOSIT=$(jq -er '.contracts.sepolia.referenceDeposit' "$ROOT/config/testnet.manifest.json")
invoke() { stellar contract invoke --id "$1" --source-account "$ADMIN" --network testnet "${@:2}"; }
read_ref() { invoke "$REF" --send=no -- "$1" | tr -d '"'; }

PROVIDER=$(read_ref provider)
TOKEN=$(read_ref token)
CONFIG=$(read_ref config)
read_evm() { cast call "$1" "$2" --rpc-url "$RPC" | awk '{print $1}'; }
TRANSMITTER=$(read_evm "$REF_VAULT" 'transmitter()(address)')
USDC=$(read_evm "$REF_VAULT" 'token()(address)')
MESSENGER_B32=$(read_evm "$REF_VAULT" 'sourceMessenger()(bytes32)')
SOURCE_TOKEN_B32=$(read_evm "$REF_VAULT" 'sourceToken()(bytes32)')
CAPACITY=$(read_evm "$REF_DEPOSIT" 'capacity()(uint256)')
TREASURY_B32=0x$(stellar strkey decode "$TREASURY" 2>/dev/null | jq -er .contract)

# The two contracts name each other: the deposit takes the vault's address before it exists.
# Send no other transaction from the deployer while this runs.
NONCE=$(cast nonce "$DEPLOYER" --rpc-url "$RPC")
at_nonce() { cast compute-address "$DEPLOYER" --nonce "$1" | awk '{print $NF}'; }
DEPOSIT=$(at_nonce "$NONCE")
VAULT=$(at_nonce $((NONCE + 1)))
create() {
  (cd "$ROOT" && forge create "contracts/external/settlement/$1.sol:$1" --broadcast \
    --rpc-url "$RPC" --account "$ETH_KEYSTORE_ACCOUNT" --password-file "$ETH_PASSWORD" \
    --constructor-args "${@:2}")
}
create ReferenceDeposit "$USDC" "$VAULT" "$CAPACITY"
create OrbitraVault "$TRANSMITTER" "$USDC" "$MESSENGER_B32" "$TREASURY_B32" "$SOURCE_TOKEN_B32" "$DEPOSIT"
[[ $(read_evm "$VAULT" 'sourceTreasury()(bytes32)') == "$TREASURY_B32" ]] ||
  { echo "vault $VAULT does not serve $TREASURY; rail not deployed" >&2; exit 1; }
echo "vault: $VAULT"
echo "reference deposit: $DEPOSIT"

# Config bytes 28..48 are the vault, 48..68 the reference deposit, 68..100 the epoch.
PAIR=$(printf '%s%s' "${VAULT#0x}" "${DEPOSIT#0x}" | tr 'A-F' 'a-f')
CONFIG=${CONFIG:0:56}$PAIR$EPOCH${CONFIG:200}

WASM=$(mktemp)
trap 'rm -f "$WASM"' EXIT
stellar contract fetch --id "$REF" --network testnet --out-file "$WASM"
RAIL=$(stellar contract deploy --wasm "$WASM" --source-account "$ADMIN" --network testnet -- \
  --treasury "$TREASURY" --provider "$PROVIDER" --token "$TOKEN" --config "$CONFIG")
echo "rail: $RAIL"

invoke "$TREASURY" -- set_rails --admin "$ADMIN" --rails "{\"cctp\":\"$RAIL\",\"its\":null,\"oft\":null}"
echo "Fund the treasury contract with testnet USDC before dispatching:"
echo "  stellar contract invoke --id $TOKEN --source-account <HOLDER> --network testnet -- transfer --from <HOLDER> --to $TREASURY --amount <ATOMIC_UNITS>"
