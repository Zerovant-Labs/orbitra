#!/usr/bin/env bash
# Load the pinned Node runtime for the Linux hosted runner.
set -euo pipefail
orbitra_node="$PWD/.orbitra/toolchain/node"
mkdir -p "$orbitra_node"
if [[ ! -x "$orbitra_node/node-v22.22.0-linux-x64/bin/node" ]]; then
  curl --fail --silent --show-error --location --retry 2 \
    https://nodejs.org/dist/v22.22.0/node-v22.22.0-linux-x64.tar.xz -o "$orbitra_node/archive.tar.xz"
  printf '9aa8e9d2298ab68c600bd6fb86a6c13bce11a4eca1ba9b39d79fa021755d7c37  %s\n' "$orbitra_node/archive.tar.xz" | sha256sum -c
  tar -xJf "$orbitra_node/archive.tar.xz" -C "$orbitra_node"
fi
export PATH="$orbitra_node/node-v22.22.0-linux-x64/bin:$PATH"
corepack enable
test "$(pnpm --version)" = 10.32.1
pnpm install --frozen-lockfile
