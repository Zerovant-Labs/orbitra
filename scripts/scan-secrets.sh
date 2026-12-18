#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd -P)"
cd "$ROOT_DIR"

to_tool_path() {
  local p="$1"
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -m "$p" | tr -d '\r'
  else
    printf '%s\n' "$p"
  fi
}

gitleaks git --redact=100 --no-banner --log-opts=--all .

TMP_TREE="$(mktemp -d "${TMPDIR:-/tmp}/orbitra-gitleaks.XXXXXX")"
cleanup() {
  rm -rf "$TMP_TREE"
}
trap cleanup EXIT

git ls-files -z --cached --others --exclude-standard | bash scripts/python.sh -c '
import os, shutil, sys

dst_root = sys.argv[1]
raw = sys.stdin.buffer.read()
for entry in raw.split(b"\x00"):
    if not entry:
        continue
    rel = entry.decode("utf-8", errors="surrogateescape")
    if not os.path.isfile(rel) or os.path.islink(rel):
        continue
    dst = os.path.join(dst_root, rel)
    parent = os.path.dirname(dst)
    if parent:
        os.makedirs(parent, exist_ok=True)
    shutil.copy2(rel, dst)
' "$(to_tool_path "$TMP_TREE")"

ignore_args=()
if [[ -f .gitleaksignore ]]; then
  ignore_args+=(--gitleaks-ignore-path "$(to_tool_path "$ROOT_DIR/.gitleaksignore")")
fi
if [[ -f .gitleaks.toml ]]; then
  ignore_args+=(--config "$(to_tool_path "$ROOT_DIR/.gitleaks.toml")")
fi

(
  cd "$TMP_TREE"
  gitleaks dir --redact=100 --no-banner ${ignore_args[@]+"${ignore_args[@]}"} .
)

if [[ -d planning ]]; then
  gitleaks dir --redact=100 --no-banner planning
fi
