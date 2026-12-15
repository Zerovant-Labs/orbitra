#!/usr/bin/env bash
# Source to apply the worker's local resource allocation to the current shell.
orbitra_worker_env() {
  case "$1" in
    L0) ORBITRA_SLOT=0 ;;
    E0[1-8]) ORBITRA_SLOT=${1:2:1} ;;
    *) echo "Worker must be L0 or E01 through E08" >&2; return 2 ;;
  esac
  if [[ ${ORBITRA_MODE:-LOCAL} != LOCAL ]]; then
    echo "Foundation requires LOCAL mode" >&2
    return 2
  fi
  export ORBITRA_SLOT ORBITRA_MODE=LOCAL
  export COMPOSE_PROJECT_NAME="orbitra${ORBITRA_SLOT}"
  export ORBITRA_DB_PORT=$((5432 + ORBITRA_SLOT))
  export ORBITRA_WEB_PORT=$((3000 + ORBITRA_SLOT))
  export ORBITRA_API_PORT=$((8080 + ORBITRA_SLOT))
  export CARGO_TARGET_DIR="$PWD/.orbitra/target-$ORBITRA_SLOT"
  export FOUNDRY_OUT="$PWD/.orbitra/forge-$ORBITRA_SLOT"
  export FOUNDRY_CACHE_PATH="$PWD/.orbitra/forge-cache-$ORBITRA_SLOT"
}
orbitra_worker_env "${1:-L0}"
unset -f orbitra_worker_env
