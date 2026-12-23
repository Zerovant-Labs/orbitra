#!/usr/bin/env bash
# Usage: sepolia-verify.sh prepare|broadcast|readback
# prepare and readback are read-only. broadcast signs with a Foundry keystore, never a key argument.
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
cd "$SCRIPT_DIR/../.."

die() { echo "FAIL: $*" >&2; exit 1; }

MODE="${1:-}"
case "$MODE" in
  prepare | broadcast | readback) ;;
  *) echo "usage: $0 prepare|broadcast|readback" >&2; exit 2 ;;
esac
if [[ "$MODE" == broadcast && "${CONFIRM_LIVE_TESTNET:-0}" != "1" ]]; then
  echo "Refusing to broadcast Ethereum Sepolia transactions without CONFIRM_LIVE_TESTNET=1." >&2
  exit 2
fi

command -v forge >/dev/null 2>&1 && command -v cast >/dev/null 2>&1 ||
  die "forge and cast required on PATH (scripts/install-contract-tools.sh)"
: "${ORBITRA_SEPOLIA_RPC_URL:?set ORBITRA_SEPOLIA_RPC_URL}"
export ETH_RPC_URL="$ORBITRA_SEPOLIA_RPC_URL"

CHAIN_ID="$(cast chain-id)"
[[ "$CHAIN_ID" == "11155111" ]] || die "expected Sepolia chain id 11155111, got $CHAIN_ID"

lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }
# expect ADDRESS 'getter()(type)' VALUE: on-chain binding must equal the operator value.
expect() {
  local got
  got="$(cast call "$1" "$2" | awk '{print $1}')"
  [[ "$(lower "$got")" == "$(lower "$3")" ]] || die "$1 $2 is $got, expected $3"
  echo "OK $2 = $got"
}

: "${SEPOLIA_USDC_TOKEN:?set SEPOLIA_USDC_TOKEN}"
: "${SEPOLIA_TRANSMITTER:?set SEPOLIA_TRANSMITTER}"
: "${SOURCE_MESSENGER_B32:?set SOURCE_MESSENGER_B32}"
: "${SOURCE_TREASURY_B32:?set SOURCE_TREASURY_B32}"
: "${SOURCE_TOKEN_B32:?set SOURCE_TOKEN_B32}"
CAPACITY="${ORBITRA_REFERENCE_CAPACITY:-1000000}" # 1.000000 USDC, so a 2 USDC deposit hits ERR_CAPACITY

readback() { # vault deposit
  local address
  for address in "$1" "$2"; do
    [[ "$(cast code "$address")" != "0x" ]] || die "no code at $address"
  done
  expect "$1" 'transmitter()(address)' "$SEPOLIA_TRANSMITTER"
  expect "$1" 'token()(address)' "$SEPOLIA_USDC_TOKEN"
  expect "$1" 'sourceMessenger()(bytes32)' "$SOURCE_MESSENGER_B32"
  expect "$1" 'sourceTreasury()(bytes32)' "$SOURCE_TREASURY_B32"
  expect "$1" 'sourceToken()(bytes32)' "$SOURCE_TOKEN_B32"
  expect "$1" 'referenceDeposit()(address)' "$2"
  expect "$2" 'token()(address)' "$SEPOLIA_USDC_TOKEN"
  expect "$2" 'vault()(address)' "$1"
  expect "$2" 'capacity()(uint256)' "$CAPACITY"
}

if [[ "$MODE" == readback ]]; then
  : "${ORBITRA_VAULT_EVM:?set ORBITRA_VAULT_EVM}"
  : "${ORBITRA_REFERENCE_DEPOSIT_EVM:?set ORBITRA_REFERENCE_DEPOSIT_EVM}"
  readback "$ORBITRA_VAULT_EVM" "$ORBITRA_REFERENCE_DEPOSIT_EVM"
  echo "READ BACK: both contracts and their mutual binding match"
  exit 0
fi

: "${SEPOLIA_DEPLOYER_ADDRESS:?set SEPOLIA_DEPLOYER_ADDRESS}"
# The vault constructor reverts on these, after ReferenceDeposit has already spent gas.
for address in "$SEPOLIA_USDC_TOKEN" "$SEPOLIA_TRANSMITTER"; do
  code="$(cast code "$address")"
  [[ "$code" != "0x" ]] || die "no code at $address"
done
for b32 in "$SOURCE_MESSENGER_B32" "$SOURCE_TREASURY_B32" "$SOURCE_TOKEN_B32"; do
  [[ "$b32" =~ ^0x[0-9a-fA-F]{64}$ && ! "$b32" =~ ^0x0{64}$ ]] || die "not a nonzero bytes32: $b32"
done
forge test --offline --match-path "tests/e02/*.t.sol"

NONCE="$(cast nonce "$SEPOLIA_DEPLOYER_ADDRESS")"
at_nonce() { cast compute-address "$SEPOLIA_DEPLOYER_ADDRESS" --nonce "$1" | awk '{print $NF}'; }
DEPOSIT="$(at_nonce "$NONCE")"
VAULT="$(at_nonce $((NONCE + 1)))"
BALANCE="$(cast balance "$SEPOLIA_DEPLOYER_ADDRESS")"
echo "PREPARED (nothing submitted): deployer=$SEPOLIA_DEPLOYER_ADDRESS nonce=$NONCE balance_wei=$BALANCE"
echo "PREPARED: ReferenceDeposit=$DEPOSIT OrbitraVault=$VAULT capacity=$CAPACITY"
[[ "$MODE" == broadcast ]] || exit 0

: "${ETH_KEYSTORE_ACCOUNT:?set ETH_KEYSTORE_ACCOUNT (create with: cast wallet import NAME --interactive)}"
: "${ETH_PASSWORD:?set ETH_PASSWORD to the keystore password file}"
[[ "$(lower "$(cast wallet address)")" == "$(lower "$SEPOLIA_DEPLOYER_ADDRESS")" ]] ||
  die "keystore address differs from SEPOLIA_DEPLOYER_ADDRESS"
[[ "$BALANCE" != "0" ]] || die "deployer has no gas"

JOURNAL="${ORBITRA_SEPOLIA_JOURNAL:-evidence/e01/testnet/sepolia-journal.jsonl}"
[[ ! -e "$JOURNAL" ]] || die "$JOURNAL exists: reconcile the earlier attempt before any retry"
mkdir -p "$(dirname "$JOURNAL")"

deploy() { # contract expected-address constructor-args...
  local name="$1" expected="$2" out
  shift 2
  printf '{"contract":"%s","state":"submitting","expected":"%s"}\n' "$name" "$expected" >>"$JOURNAL"
  out="$(forge create "contracts/external/settlement/$name.sol:$name" --broadcast --json --constructor-args "$@")"
  printf '%s\n' "$out" | jq -c --arg c "$name" '{contract: $c, state: "submitted"} + .' >>"$JOURNAL"
  [[ "$(lower "$(printf '%s' "$out" | jq -r .deployedTo)")" == "$(lower "$expected")" ]] ||
    die "$name address drifted from $expected, stop"
}

deploy ReferenceDeposit "$DEPOSIT" "$SEPOLIA_USDC_TOKEN" "$VAULT" "$CAPACITY"
deploy OrbitraVault "$VAULT" "$SEPOLIA_TRANSMITTER" "$SEPOLIA_USDC_TOKEN" \
  "$SOURCE_MESSENGER_B32" "$SOURCE_TREASURY_B32" "$SOURCE_TOKEN_B32" "$DEPOSIT"
readback "$VAULT" "$DEPOSIT"
echo "DEPLOYED and read back. Journal: $JOURNAL"
