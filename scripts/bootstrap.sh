#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
test "$(node --version)" = "v22.22.0"
test "$(pnpm --version)" = "10.32.1"
test "$(rustc --version | awk '{print $2}')" = "1.100.1"
rustup target add wasm32v1-none
if [[ -z ${ORBITRA_PYTHON:-} ]]; then
  python3.14 -m venv .orbitra/python
  .orbitra/python/bin/python -m pip install --disable-pip-version-check -r scripts/requirements.txt
fi
cargo fetch --locked
pnpm install --frozen-lockfile
