#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
destination="$PWD/.orbitra/toolchain/foundry"
mkdir -p "$destination"
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    platform=linux_amd64
    foundry_sha=73640b01bd9ed29fdb4965085099371f8cf0dbbec3e2086cf54564efc4dcfe88
    solc_url='https://binaries.soliditylang.org/linux-amd64/solc-linux-amd64-v0.8.30+commit.73712a01'
    solc_sha=f3e987dc6ecebd4bd350c48edcbc320b46cf9e3109bd3fc3d88f1acaf4c428f7 ;;
  Darwin-arm64)
    platform=darwin_arm64
    foundry_sha=b3bf1752be066e0877911721e0624058171c88fc5616e228937fe4620b41c40d
    solc_url=https://github.com/ethereum/solidity/releases/download/v0.8.30/solc-macos
    solc_sha=738dcdc6afddeb505ee4e4ef24f1c1fdba2b8c924e614cbbf5801a5b062dd683 ;;
  *)
    echo "Use the approved Linux amd64 worker environment or the pinned tools for your platform." >&2
    exit 2 ;;
esac
scratch=$(mktemp -d)
trap 'rm -f "$scratch/archive.tar.gz" "$scratch/solc"; rmdir "$scratch"' EXIT
if [[ ! -x "$destination/forge" ]]; then
  curl -fLsS --retry 2 "https://github.com/foundry-rs/foundry/releases/download/v1.5.1/foundry_v1.5.1_${platform}.tar.gz" -o "$scratch/archive.tar.gz"
  printf '%s  %s\n' "$foundry_sha" "$scratch/archive.tar.gz" | shasum -a 256 -c
  tar -xzf "$scratch/archive.tar.gz" -C "$destination" forge
fi
if [[ ! -x "$destination/solc" ]]; then
  curl -fLsS --retry 2 "$solc_url" -o "$scratch/solc"
  printf '%s  %s\n' "$solc_sha" "$scratch/solc" | shasum -a 256 -c
  install -m 0755 "$scratch/solc" "$destination/solc"
fi
"$destination/forge" --version | grep '1.5.1'
"$destination/solc" --version | grep '0.8.30'
