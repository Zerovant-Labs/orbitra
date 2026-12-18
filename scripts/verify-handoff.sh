#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
worker=${1:?pass E01 through E08}
control=${2:?pass the published signed control commit SHA}
fingerprint=${3:?pass the published Host A signing fingerprint}
[[ "$worker" =~ ^E0[1-8]$ && "$control" =~ ^[0-9a-f]{40}$ ]]
git fetch --no-tags origin control/handoff
git merge-base --is-ancestor "$control" origin/control/handoff
git -c gpg.ssh.allowedSignersFile="$PWD/evidence/lead/allowed-signers" verify-commit "$control"
test "$(git -c gpg.ssh.allowedSignersFile="$PWD/evidence/lead/allowed-signers" show -s --format=%GF "$control")" = "$fingerprint"
packet=$(git show "$control:evidence/lead/handoff.json")
base=$(jq -er .baselineSha <<< "$packet")
branch=$(jq -er --arg worker "$worker" '.branches[$worker]' <<< "$packet")
test "$(git branch --show-current)" = "$branch"
git merge-base --is-ancestor "$base" HEAD
sha256_sum() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

sums_file="spec/SHA256SUMS"
test -f "$sums_file"
test "$(sha256_sum "$sums_file")" = "$(jq -er .specDigest <<< "$packet")"
jq -e --arg worker "$worker" '.releasedWorkers | index($worker) != null' <<< "$packet" >/dev/null
git show "$control:evidence/lead/G1.json" | jq -e --arg sha "$base" '.sha == $sha and (.result == "LOCAL_FIXTURE_RELEASE" or .result == "PASSED")' >/dev/null
printf '%s verified local foundation %s\n' "$worker" "$base"
