#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/worker-env.sh "$1"
if [[ $1 == E02 || $1 == E04 ]]; then
  if [[ -x "$PWD/.orbitra/toolchain/foundry/forge" ]]; then
    export PATH="$PWD/.orbitra/toolchain/foundry:$PATH"
    export FOUNDRY_SOLC="$PWD/.orbitra/toolchain/foundry/solc"
  fi
fi
case "$1" in
  E01) cargo test --locked -p orbitra-domain -p orbitra-treasury-policy ;;
  E02) cargo test --locked -p orbitra-settlement
       forge test --offline --match-path 'tests/e02/*.t.sol' ;;
  E03) cargo test --locked -p orbitra-rail-cctp -p orbitra-soroban-cctp ;;
  E04) cargo test --locked -p orbitra-rail-layerzero -p orbitra-soroban-layerzero
       forge test --offline --match-path 'tests/e04/*.t.sol' ;;
  E05) cargo test --locked -p orbitra-rail-axelar -p orbitra-soroban-axelar ;;
  E06) bash scripts/test-db.sh
       cargo test --locked -p orbitra-api -p orbitra-indexer ;;
  E07) cargo test --locked -p orbitra-agent -p orbitra-sdk
       pnpm --filter @orbitra/sdk test ;;
  E08) pnpm --filter @orbitra/web typecheck
       pnpm --filter @orbitra/web test ;;
  *) exit 2 ;;
esac
