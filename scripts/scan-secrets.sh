#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd -P)"
cd "$ROOT_DIR"

append_path_if_dir() {
  local dir="${1:-}"
  [[ -n "$dir" && -d "$dir" ]] || return 0
  case ":$PATH:" in
    *":$dir:"*) ;;
    *) PATH="$PATH:$dir" ;;
  esac
}

append_path_if_dir "${CARGO_HOME:-$HOME/.cargo}/bin"
append_path_if_dir "$HOME/.local/bin"

if [[ -n "${USERPROFILE:-}" ]]; then
  if command -v cygpath >/dev/null 2>&1; then
    append_path_if_dir "$(cygpath -u "$USERPROFILE" | tr -d '\r')/.cargo/bin"
  else
    append_path_if_dir "$USERPROFILE/.cargo/bin"
  fi
fi

if grep -qiE '(microsoft|wsl)' /proc/version 2>/dev/null || [[ -n "${WSL_DISTRO_NAME:-}" ]]; then
  if command -v cmd.exe >/dev/null 2>&1 && command -v wslpath >/dev/null 2>&1; then
    win_profile="$(cmd.exe /c "echo %USERPROFILE%" 2>/dev/null | tr -d '\r\n' || true)"
    if [[ -n "$win_profile" && "$win_profile" != "%USERPROFILE%" ]]; then
      wsl_profile="$(wslpath -u "$win_profile" 2>/dev/null || true)"
      append_path_if_dir "$wsl_profile/.cargo/bin"
    fi
  fi
  append_path_if_dir "/mnt/c/Users/${USER:-}/.cargo/bin"
  for win_cargo_bin in /mnt/c/Users/*/.cargo/bin; do
    [[ -d "$win_cargo_bin" ]] || continue
    append_path_if_dir "$win_cargo_bin"
  done
fi

export PATH

resolve_bin() {
  local name="$1"
  if command -v "$name" >/dev/null 2>&1; then
    command -v "$name"
    return 0
  fi
  if command -v "${name}.exe" >/dev/null 2>&1; then
    command -v "${name}.exe"
    return 0
  fi
  return 1
}

GITLEAKS_BIN="$(resolve_bin gitleaks || true)"
if [[ -z "$GITLEAKS_BIN" ]]; then
  echo "ERROR: gitleaks binary not found in PATH or Windows .cargo/bin fallback directories." >&2
  exit 1
fi

is_windows_bin=0
case "$GITLEAKS_BIN" in
  *.exe|*.EXE|/mnt/[a-zA-Z]/*|/[a-zA-Z]/*)
    is_windows_bin=1
    ;;
esac

to_tool_path() {
  local p="$1"
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -m "$p" | tr -d '\r'
  elif [[ "$is_windows_bin" -eq 1 ]] && command -v wslpath >/dev/null 2>&1; then
    wslpath -m "$p" | tr -d '\r'
  else
    printf '%s\n' "$p"
  fi
}

"$GITLEAKS_BIN" git --redact=100 --no-banner --log-opts=--all .

TMP_TREE="$(mktemp -d ".tmp-gitleaks.XXXXXX")"
cleanup() {
  rm -rf "$ROOT_DIR/$TMP_TREE"
}
trap cleanup EXIT INT TERM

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
' "$TMP_TREE"

ignore_args=()
if [[ -f .gitleaksignore ]]; then
  ignore_args+=(--gitleaks-ignore-path "$(to_tool_path "$ROOT_DIR/.gitleaksignore")")
fi
if [[ -f .gitleaks.toml ]]; then
  ignore_args+=(--config "$(to_tool_path "$ROOT_DIR/.gitleaks.toml")")
fi

(
  cd "$TMP_TREE"
  "$GITLEAKS_BIN" dir --redact=100 --no-banner ${ignore_args[@]+"${ignore_args[@]}"} .
)

if [[ -d planning ]]; then
  "$GITLEAKS_BIN" dir --redact=100 --no-banner planning
fi
