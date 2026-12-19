#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

cd "$(dirname "$0")/.."

sha256_hash() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$@"
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$@"
  else
    echo "error: neither sha256sum nor shasum is installed" >&2
    return 1
  fi
}

for required in Cargo.toml Cargo.lock pnpm-lock.yaml; do
  if [[ ! -f "$required" ]]; then
    echo "error: missing required file: $required" >&2
    exit 1
  fi
done

if [[ ! -d spec ]]; then
  echo "error: missing required directory: spec" >&2
  exit 1
fi

spec_files=()
while IFS= read -r file; do
  spec_files+=("$file")
done < <(find spec -type f | LC_ALL=C sort)

if [[ ${#spec_files[@]} -eq 0 ]]; then
  echo "error: spec/ contains no files" >&2
  exit 1
fi

if [[ ! -f spec/SHA256SUMS ]]; then
  echo "error: missing required file: spec/SHA256SUMS" >&2
  exit 1
fi
sha256_hash -c spec/SHA256SUMS >/dev/null
sha256_hash spec/SHA256SUMS Cargo.lock pnpm-lock.yaml "${spec_files[@]}"

git rev-parse HEAD
