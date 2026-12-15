#!/usr/bin/env bash
set -euo pipefail
echo "Product release is unavailable while the integration and live verification gates remain open." >&2
exit 1
