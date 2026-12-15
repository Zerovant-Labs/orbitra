#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -n ${ORBITRA_PYTHON:-} ]]; then
  exec "$ORBITRA_PYTHON" "$@"
fi
exec .orbitra/python/bin/python "$@"
