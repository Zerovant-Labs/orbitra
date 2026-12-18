#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd -P)"

to_posix_path() {
  local p="$1"
  if command -v cygpath >/dev/null 2>&1; then
    case "$p" in
      [A-Za-z]:/*|[A-Za-z]:\\*|*\\*)
        p="$(cygpath -u "$p" | tr -d '\r')"
        ;;
    esac
  fi
  printf '%s\n' "$p"
}

is_windowsapps_stub() {
  local lower
  lower="$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]' | tr '\\' '/')"
  case "$lower" in
    */microsoft/windowsapps/*|*/microsoft/windowsapps)
      return 0
      ;;
  esac
  return 1
}

is_usable_python3() {
  local cand="$1"
  [[ -n "$cand" ]] || return 1
  if is_windowsapps_stub "$cand"; then
    return 1
  fi
  [[ -f "$cand" && -x "$cand" ]] || return 1
  "$cand" -c 'import sys; sys.exit(0 if sys.version_info[0] >= 3 else 1)' </dev/null >/dev/null 2>&1
}

exec_python() {
  local py="$1"
  shift
  if command -v cygpath >/dev/null 2>&1; then
    local is_native=0
    case "$py" in
      /usr/*|/bin/*)
        is_native=0
        ;;
      *.exe|*.EXE|*.cmd|*.bat)
        is_native=1
        ;;
      *)
        if [[ -f "${py}.exe" ]]; then
          py="${py}.exe"
          is_native=1
        fi
        ;;
    esac
    if [[ "$is_native" -eq 1 && $# -gt 0 ]]; then
      local args=()
      local prev=""
      local a
      for a in "$@"; do
        if [[ "$prev" != "-c" ]]; then
          case "$a" in
            /|/dev/*)
              ;;
            /*)
              if [[ -e "$a" ]]; then
                a="$(cygpath -m "$a" | tr -d '\r')"
              fi
              ;;
          esac
        fi
        args+=("$a")
        prev="$a"
      done
      exec "$py" "${args[@]}"
    fi
  fi
  exec "$py" "$@"
}

find_in_path() {
  local name="$1"
  local path_copy="${PATH:-}:"
  local dir cand
  while [[ -n "$path_copy" ]]; do
    dir="${path_copy%%:*}"
    path_copy="${path_copy#*:}"
    [[ -n "$dir" ]] || continue
    dir="$(to_posix_path "$dir")"
    dir="${dir%/}"
    if is_windowsapps_stub "$dir"; then
      continue
    fi
    for cand in "$dir/$name" "$dir/$name.exe"; do
      if is_usable_python3 "$cand"; then
        printf '%s\n' "$cand"
        return 0
      fi
    done
  done
  return 1
}

if [[ -n "${ORBITRA_PYTHON:-}" ]]; then
  py_cand="$(to_posix_path "$ORBITRA_PYTHON")"
  if [[ "$py_cand" == */* ]]; then
    if is_usable_python3 "$py_cand"; then
      exec_python "$py_cand" "$@"
    fi
    if [[ "$py_cand" != *.exe ]] && is_usable_python3 "${py_cand}.exe"; then
      exec_python "${py_cand}.exe" "$@"
    fi
  else
    if resolved="$(find_in_path "$py_cand")"; then
      exec_python "$resolved" "$@"
    fi
  fi
  printf 'ORBITRA_PYTHON is not a usable Python 3 interpreter: %s\n' "$ORBITRA_PYTHON" >&2
  exit 1
fi

for cand in \
  "$ROOT_DIR/.orbitra/python/bin/python" \
  "$ROOT_DIR/.orbitra/python/bin/python3" \
  "$ROOT_DIR/.orbitra/python/bin/python.exe" \
  "$ROOT_DIR/.orbitra/python/Scripts/python.exe" \
  "$ROOT_DIR/.orbitra/python/Scripts/python" \
  "$ROOT_DIR/.orbitra/python/python.exe"
do
  if is_usable_python3 "$cand"; then
    exec_python "$cand" "$@"
  fi
done

for name in python3 python; do
  if cand="$(find_in_path "$name")"; then
    exec_python "$cand" "$@"
  fi
done

if command -v py >/dev/null 2>&1; then
  cand="$(py -3 -c 'import sys; print(sys.executable)' 2>/dev/null | tr -d '\r' || true)"
  if [[ -n "$cand" ]]; then
    cand="$(to_posix_path "$cand")"
    if is_usable_python3 "$cand"; then
      exec_python "$cand" "$@"
    fi
  fi
fi

printf 'No usable Python 3 interpreter found (set ORBITRA_PYTHON or install .orbitra/python)\n' >&2
exit 1
