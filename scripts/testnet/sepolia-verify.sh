#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd -P)"
cd "$ROOT_DIR"

if [[ "${CONFIRM_LIVE_TESTNET:-0}" != "1" ]]; then
  echo "Refusing to broadcast Ethereum Sepolia transactions without CONFIRM_LIVE_TESTNET=1." >&2
  echo "See scripts/testnet/README.md for required env variables and RPC settings." >&2
  exit 2
fi

: "${ORBITRA_SEPOLIA_RPC_URL:?set ORBITRA_SEPOLIA_RPC_URL}"
: "${SEPOLIA_DEPLOYER_KEY:?set SEPOLIA_DEPLOYER_KEY}"

run_forge() {
  if command -v forge >/dev/null 2>&1; then
    forge "$@"
  elif command -v wsl >/dev/null 2>&1 && [[ -x .orbitra/toolchain/foundry/forge ]]; then
    local win_root
    win_root="$(pwd -W 2>/dev/null || pwd)"
    MSYS_NO_PATHCONV=1 wsl -d Ubuntu --cd "$win_root" ./.orbitra/toolchain/foundry/forge "$@"
  else
    echo "FAIL: forge CLI not found (install via scripts/install-contract-tools.sh on Linux/macOS)" >&2
    exit 1
  fi
}

echo "== 1. Verify Sepolia chain ID 11155111 =="
CHAIN_HEX="$(curl -fsS -X POST "$ORBITRA_SEPOLIA_RPC_URL" \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]}' | jq -r '.result')"
if [[ "${CHAIN_HEX,,}" != "0xaa36a7" ]]; then
  echo "FAIL: expected Sepolia chainId 0xaa36a7, got $CHAIN_HEX" >&2
  exit 1
fi

echo "== 2. Run local Foundry invariants prior to live deploy =="
run_forge test --offline --match-path "tests/e02/*.t.sol"

echo "== 3. Deploy ReferenceDeposit and OrbitraVault bound to Circle Sepolia Transmitter =="
# Uses pinned Circle CCTP V2 Sepolia MessageTransmitter: 0x8FE6... / 0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275
# ReferenceDeposit & OrbitraVault deployment parameters come from operator env:
: "${SEPOLIA_USDC_TOKEN:?set SEPOLIA_USDC_TOKEN}"
: "${SEPOLIA_TRANSMITTER:?set SEPOLIA_TRANSMITTER}"
: "${SOURCE_MESSENGER_B32:?set SOURCE_MESSENGER_B32}"
: "${SOURCE_TREASURY_B32:?set SOURCE_TREASURY_B32}"
: "${SOURCE_TOKEN_B32:?set SOURCE_TOKEN_B32}"

# Note: Foundry create/script prints deployed addresses and Sepolia tx hashes.
# Use an explicit capacity=1000000 (1.000000 USDC) on ReferenceDeposit so a 2.000000 USDC
# deposit triggers an authentic on-chain ERR_CAPACITY revert followed by beneficiary reclaim.
echo "Ready for live forge create against $ORBITRA_SEPOLIA_RPC_URL with token=$SEPOLIA_USDC_TOKEN"
echo "Example capacity deployment command:"
echo "  forge create contracts/external/settlement/ReferenceDeposit.sol:ReferenceDeposit --rpc-url \$ORBITRA_SEPOLIA_RPC_URL --private-key \$SEPOLIA_DEPLOYER_KEY --broadcast --constructor-args \$SEPOLIA_USDC_TOKEN <PREDICTED_VAULT> 1000000"
echo "  forge create contracts/external/settlement/OrbitraVault.sol:OrbitraVault --rpc-url \$ORBITRA_SEPOLIA_RPC_URL --private-key \$SEPOLIA_DEPLOYER_KEY --broadcast --constructor-args \$SEPOLIA_TRANSMITTER \$SEPOLIA_USDC_TOKEN \$SOURCE_MESSENGER_B32 \$SOURCE_TREASURY_B32 \$SOURCE_TOKEN_B32 <REFERENCE_DEPOSIT>"
