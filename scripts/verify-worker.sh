#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

E01_CRATES=(orbitra-domain orbitra-treasury-policy)
E02_CRATES=(orbitra-settlement)
E03_CRATES=(orbitra-rail-cctp orbitra-soroban-cctp)
E04_CRATES=(orbitra-rail-layerzero orbitra-soroban-layerzero)
E05_CRATES=(orbitra-rail-axelar orbitra-soroban-axelar)
E06_CRATES=(orbitra-rail-common orbitra-api orbitra-indexer)
E07_CRATES=(orbitra-agent orbitra-sdk orbitra)

E03_ROUTES=(cctp-stellar-sepolia-usdc-v1 cctp-sepolia-stellar-usdc-v1)
E04_ROUTES=(oft-stellar-sepolia-orblz-v1)
E05_ROUTES=(its-stellar-sepolia-orbax-v1)

E07_NODE_PACKAGES=(@orbitra/generated-types @orbitra/sdk)
E08_NODE_PACKAGES=(@orbitra/web)

usage() {
  echo "Usage: bash scripts/verify-worker.sh <E01|E02|E03|E04|E05|E06|E07|E08|ALL>" >&2
  exit 2
}

is_windows_bash() {
  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) return 0 ;;
    *) return 1 ;;
  esac
}

is_elf_binary() {
  local rel_bin="$1"
  [ -f "$rel_bin" ] || return 1
  node -e '
    const fs = require("node:fs");
    const fd = fs.openSync(process.argv[1], "r");
    const buf = Buffer.alloc(4);
    const n = fs.readSync(fd, buf, 0, 4, 0);
    fs.closeSync(fd);
    process.exit(n === 4 && buf[0] === 0x7f && buf[1] === 0x45 && buf[2] === 0x4c && buf[3] === 0x46 ? 0 : 1);
  ' "$rel_bin"
}

resolve_win_root() {
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -w "$REPO_ROOT" | tr -d '\r'
  else
    pwd -W | tr -d '\r'
  fi
}

count_cargo_passed_tests() {
  local log_file="$1"
  node -e '
    const fs = require("node:fs");
    const text = fs.readFileSync(process.argv[1], "utf8").replace(/\r/g, "");
    const re = /test result: ok\. (\d+) passed;/g;
    let total = 0;
    let matched = false;
    let m;
    while ((m = re.exec(text)) !== null) {
      matched = true;
      total += Number.parseInt(m[1], 10);
    }
    if (!matched || total <= 0) {
      process.exit(1);
    }
    process.stdout.write(String(total));
  ' "$log_file"
}

count_forge_passed_tests() {
  local log_file="$1"
  node -e '
    const fs = require("node:fs");
    const text = fs.readFileSync(process.argv[1], "utf8").replace(/\r/g, "");
    const re = /Suite result: ok\. (\d+) passed;/g;
    let total = 0;
    let m;
    while ((m = re.exec(text)) !== null) {
      total += Number.parseInt(m[1], 10);
    }
    if (total === 0) {
      const alt = /Ran (\d+) test/g;
      while ((m = alt.exec(text)) !== null) {
        total += Number.parseInt(m[1], 10);
      }
    }
    if (total <= 0) {
      process.exit(1);
    }
    process.stdout.write(String(total));
  ' "$log_file"
}

run_rust_suite() {
  local label="$1"
  shift
  local crates=("$@")
  local pkg_flags=()
  local crate
  for crate in "${crates[@]}"; do
    pkg_flags+=(-p "$crate")
  done

  echo "== [$label] cargo fmt (${crates[*]}) =="
  cargo fmt "${pkg_flags[@]}" -- --check

  echo "== [$label] cargo clippy (${crates[*]}) =="
  cargo clippy --locked --offline "${pkg_flags[@]}" --all-targets -- -D warnings

  echo "== [$label] cargo test (${crates[*]}) =="
  for crate in "${crates[@]}"; do
    local log_file
    log_file="$(mktemp)"
    if ! cargo test --locked --offline -p "$crate" 2>&1 | tee "$log_file"; then
      rm -f "$log_file"
      echo "ERROR: cargo test failed for $crate" >&2
      exit 1
    fi
    local passed
    if ! passed="$(count_cargo_passed_tests "$log_file")"; then
      rm -f "$log_file"
      echo "ERROR: vacuous test run (0 tests passed) for package $crate" >&2
      exit 1
    fi
    rm -f "$log_file"
    echo "PASS: $crate executed $passed test(s)"
  done
}

verify_route_id() {
  local route_id="$1"
  node -e '
    const fs = require("node:fs");
    const yaml = fs.readFileSync("spec/route-matrix.yaml", "utf8").replace(/\r\n/g, "\n");
    const route = process.argv[1];
    const escaped = route.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const re = new RegExp(`^\\s*(?:-\\s+)?(?:route_id|id)\\s*:\\s*["\x27]?${escaped}["\x27]?\\s*(?:#.*)?$`, "m");
    if (!re.test(yaml)) {
      console.error(`ERROR: route ID not found in spec/route-matrix.yaml: ${route}`);
      process.exit(1);
    }
  ' "$route_id"
}

verify_route_ids() {
  local route_id
  for route_id in "$@"; do
    verify_route_id "$route_id"
    echo "PASS: verified canonical route $route_id"
  done
}

run_forge_suite() {
  local match_path="$1"
  local local_forge=".orbitra/toolchain/foundry/forge"
  local local_forge_exe=".orbitra/toolchain/foundry/forge.exe"
  local distro="${ORBITRA_WSL_DISTRO:-Ubuntu}"
  local log_file
  log_file="$(mktemp)"

  echo "== [forge] forge test --offline --match-path '$match_path' =="

  if is_windows_bash && [ -f "$local_forge" ] && is_elf_binary "$local_forge"; then
    if ! command -v wsl >/dev/null 2>&1; then
      rm -f "$log_file"
      echo "ERROR: $local_forge is a Linux ELF binary on Windows, but wsl is not installed" >&2
      exit 1
    fi
    local win_root
    win_root="$(resolve_win_root)"
    if ! MSYS_NO_PATHCONV=1 wsl -d "$distro" --cd "$win_root" \
      ./.orbitra/toolchain/foundry/forge test --offline --match-path "$match_path" 2>&1 | tee "$log_file"; then
      rm -f "$log_file"
      echo "ERROR: forge test via wsl -d $distro failed for $match_path" >&2
      exit 1
    fi
  elif is_windows_bash && [ -f "$local_forge_exe" ]; then
    if ! "./$local_forge_exe" test --offline --match-path "$match_path" 2>&1 | tee "$log_file"; then
      rm -f "$log_file"
      echo "ERROR: forge test failed for $match_path" >&2
      exit 1
    fi
  elif [ -x "$local_forge" ]; then
    if ! "./$local_forge" test --offline --match-path "$match_path" 2>&1 | tee "$log_file"; then
      rm -f "$log_file"
      echo "ERROR: forge test failed for $match_path" >&2
      exit 1
    fi
  elif command -v forge >/dev/null 2>&1; then
    if ! forge test --offline --match-path "$match_path" 2>&1 | tee "$log_file"; then
      rm -f "$log_file"
      echo "ERROR: forge test failed for $match_path" >&2
      exit 1
    fi
  else
    rm -f "$log_file"
    echo "ERROR: forge binary not found in .orbitra/toolchain/foundry/ or PATH" >&2
    exit 1
  fi

  local passed
  if ! passed="$(count_forge_passed_tests "$log_file")"; then
    rm -f "$log_file"
    echo "ERROR: vacuous forge run (0 tests passed) for $match_path" >&2
    exit 1
  fi
  rm -f "$log_file"
  echo "PASS: forge executed $passed test(s) for $match_path"
}

verify_node_pkg() {
  local pkg_name="$1"
  local pkg_dir="$2"
  local scripts_list
  scripts_list="$(node -e '
    const fs = require("node:fs");
    const pkg = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
    const scripts = pkg.scripts || {};
    const ordered = ["typecheck", "build", "test"].filter((k) =>
      Object.prototype.hasOwnProperty.call(scripts, k)
    );
    if (ordered.length === 0) {
      console.error(`ERROR: ${process.argv[1]} has no typecheck/build/test scripts`);
      process.exit(1);
    }
    process.stdout.write(ordered.join(" "));
  ' "$pkg_dir/package.json")"

  local script_name
  for script_name in $scripts_list; do
    echo "== [node] pnpm --filter $pkg_name $script_name =="
    pnpm --filter "$pkg_name" "$script_name"
  done
}

check_workspace_test_counts() {
  echo "== [workspace] non-vacuous test count check (>0 tests per package) =="
  local packages
  packages="$(node -e '
    const fs = require("node:fs");
    const path = require("node:path");
    const root = fs.readFileSync("Cargo.toml", "utf8").replace(/\r\n/g, "\n");
    const m = root.match(/\[workspace\][\s\S]*?members\s*=\s*\[([\s\S]*?)\]/);
    if (!m) {
      console.error("ERROR: could not parse workspace members from Cargo.toml");
      process.exit(1);
    }
    const members = [];
    const re = /"([^"]+)"|\x27([^\x27]+)\x27/g;
    let tok;
    while ((tok = re.exec(m[1])) !== null) {
      members.push(tok[1] || tok[2]);
    }
    const names = [];
    for (const member of members) {
      const content = fs.readFileSync(path.join(member, "Cargo.toml"), "utf8").replace(/\r\n/g, "\n");
      const pkgSec = content.match(/\[package\][\s\S]*?(?=\n\[|$)/);
      const nameMatch = pkgSec && pkgSec[0].match(/^\s*name\s*=\s*"([^"]+)"/m);
      if (!nameMatch) {
        console.error(`ERROR: could not parse [package] name in ${member}/Cargo.toml`);
        process.exit(1);
      }
      names.push(nameMatch[1]);
    }
    process.stdout.write(names.join("\n"));
  ')"

  local total_pkgs=0
  local pkg
  while IFS= read -r pkg; do
    [ -n "$pkg" ] || continue
    total_pkgs=$((total_pkgs + 1))
    local list_out
    list_out="$(cargo test --locked --offline -p "$pkg" -- --list 2>&1)"
    local count
    count="$(printf '%s\n' "$list_out" | node -e '
      const fs = require("node:fs");
      const text = fs.readFileSync(0, "utf8").replace(/\r/g, "");
      const count = text.split("\n").filter((l) => /:\s+(?:test|benchmark)$/.test(l)).length;
      process.stdout.write(String(count));
    ')"
    if [ "$count" -le 0 ]; then
      echo "ERROR: workspace package $pkg has 0 tests (vacuous verification forbidden)" >&2
      exit 1
    fi
    echo "  workspace_test_count[$pkg]=$count"
  done <<< "$packages"

  if [ "$total_pkgs" -le 0 ]; then
    echo "ERROR: discovered 0 workspace packages" >&2
    exit 1
  fi
  echo "PASS: workspace_test_counts verified for $total_pkgs/$total_pkgs packages"
}

run_e01() {
  run_rust_suite "E01" "${E01_CRATES[@]}"
}

run_e02() {
  run_rust_suite "E02" "${E02_CRATES[@]}"
  run_forge_suite 'tests/e02/*.t.sol'
}

run_e03() {
  verify_route_ids "${E03_ROUTES[@]}"
  run_rust_suite "E03" "${E03_CRATES[@]}"
}

run_e04() {
  verify_route_ids "${E04_ROUTES[@]}"
  run_rust_suite "E04" "${E04_CRATES[@]}"
  run_forge_suite 'tests/e04/*.t.sol'
}

run_e05() {
  verify_route_ids "${E05_ROUTES[@]}"
  run_rust_suite "E05" "${E05_CRATES[@]}"
}

run_e06() {
  echo "== [E06] database migration and restore checks =="
  bash scripts/test-db.sh
  bash scripts/restore-check.sh
  run_rust_suite "E06" "${E06_CRATES[@]}"
}

run_e07() {
  run_rust_suite "E07" "${E07_CRATES[@]}"
  verify_node_pkg "@orbitra/generated-types" "packages/generated-types"
  echo "== [E07] pnpm --filter @orbitra/sdk typecheck && test =="
  pnpm --filter @orbitra/sdk typecheck
  pnpm --filter @orbitra/sdk test
}

run_e08() {
  echo "== [E08] pnpm --filter @orbitra/web typecheck && build && test =="
  pnpm --filter @orbitra/web typecheck
  pnpm --filter @orbitra/web build
  pnpm --filter @orbitra/web test
  if [ "${ORBITRA_RUN_PLAYWRIGHT:-0}" = "1" ]; then
    echo "== [E08] Playwright suite (ORBITRA_RUN_PLAYWRIGHT=1) =="
    local pw_script
    pw_script="$(node -e '
      const fs = require("node:fs");
      const pkg = JSON.parse(fs.readFileSync("apps/web/package.json", "utf8"));
      const scripts = pkg.scripts || {};
      const match = ["test:e2e", "e2e", "playwright"].find((k) =>
        Object.prototype.hasOwnProperty.call(scripts, k)
      );
      process.stdout.write(match || "");
    ')"
    if [ -n "$pw_script" ]; then
      pnpm --filter @orbitra/web run "$pw_script"
    else
      pnpm --filter @orbitra/web exec playwright test
    fi
  fi
}

run_all() {
  run_e01
  run_e02
  run_e03
  run_e04
  run_e05
  run_e06
  run_e07
  run_e08
  check_workspace_test_counts
  bash scripts/audit-coverage.sh
}

if [ "$#" -ne 1 ]; then
  usage
fi

TARGET="$1"
case "$TARGET" in
  E01) run_e01 ;;
  E02) run_e02 ;;
  E03) run_e03 ;;
  E04) run_e04 ;;
  E05) run_e05 ;;
  E06) run_e06 ;;
  E07) run_e07 ;;
  E08) run_e08 ;;
  ALL) run_all ;;
  *) usage ;;
esac
