#!/usr/bin/env bash
# Load the pinned contract tools for the verified job.
set -euo pipefail
bash scripts/install-contract-tools.sh
export PATH="$PWD/.orbitra/toolchain/foundry:$PATH"
export FOUNDRY_SOLC="$PWD/.orbitra/toolchain/foundry/solc"
