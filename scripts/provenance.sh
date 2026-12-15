#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
shasum -a 256 -c planning/SHA256SUMS >/dev/null
shasum -a 256 planning/SHA256SUMS Cargo.lock pnpm-lock.yaml
git rev-parse HEAD
