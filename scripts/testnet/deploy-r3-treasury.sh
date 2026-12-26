#!/usr/bin/env bash
set -euo pipefail

# Tallyrail R3 Isolated Treasury & Rail Adapter Deployer
# - Dry-run by default (pass --execute to broadcast Soroban transactions and write R3 manifest)
# - Supports deterministic precomputation (--precompute-only) for cross-chain Sepolia pairing
# - Deploys isolated TreasuryPolicy + optional isolated rail-cctp / rail-layerzero / rail-axelar
# - Testnet only: refuses any other network passphrase or RPC host, dry runs included
# - NEVER writes config/testnet.manifest.json (app), config/testnet.r2.1.manifest.json or evidence/lead/

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd -P)"

APP_MANIFEST="${REPO_ROOT}/config/testnet.manifest.json"
FROZEN_R2_1_MANIFEST="${REPO_ROOT}/config/testnet.r2.1.manifest.json"
FROZEN_R2_1_POLICY="CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ"
FROZEN_EVIDENCE_DIR="${REPO_ROOT}/evidence/lead"
TESTNET_PASSPHRASE="Test SDF Network ; September 2015"
# LayerZero and Axelar sets deployed 2026-12-25 that neither manifest names.
ISOLATED_DEPLOYED_IDS=(
  CBUJO53ERDZSNGUIDA6NZ3TCGSEUNE6GMZBKLR3E25HG2DKWVX7MSYCC CC5KYOMARTCLMO3D52LRDZNXOCXGNU6YAMSVSNNO2QOVCDGXBXWLVZDD
  CBVS44AT2ZSSGX473ZEHP3SOFU6DC7ISWRNP2J7MT3MRY5ZJ7XZXY5KO 0x1607b2D4711bDf78B1A7566FE62d69B2d181Ad96
  CCWKONMYEMDF7N5TDNHWB6CBUMJRDF3HPG43POOMSBF2DKWA47TOMQOX CD66YZDOIBTGKN3ADUWWTQDH3H3MQ3VENUUJV2F77QEK66QI5T3GMM27
  CBDEHONV64PFY7NL3E27WNSLVKDGAZ4L7X6E7LZIH3P4TGOIUZBRUL2U 0x2f8019418101851d400B7dF352040E9d65F81D0b
)
DEFAULT_XLM_SAC="CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC"
DEFAULT_LZ_ENDPOINT="CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV"
DEFAULT_AXELAR_PROVIDER="CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP"

EXECUTE=0
PRECOMPUTE_ONLY=0
TREASURY_ID=""
TREASURY_ROLE="isolated-r3-treasury"
NETWORK="${STELLAR_NETWORK:-testnet}"
RPC_URL="${ORBITRA_SOROBAN_RPC_URL:-https://soroban-testnet.stellar.org}"
NETWORK_PASSPHRASE="${STELLAR_NETWORK_PASSPHRASE:-$TESTNET_PASSPHRASE}"
SOURCE_ACCOUNT="${ORBITRA_STELLAR_SOURCE_ALIAS:-}"

ADMINS_JSON="${ORBITRA_R3_ADMINS_JSON:-}"
OPERATORS_JSON="${ORBITRA_R3_OPERATORS_JSON:-}"
EPOCH_HEX="${ORBITRA_R3_EPOCH_HEX:-}"

POLICY_WASM="${ORBITRA_R3_POLICY_WASM:-}"
POLICY_WASM_HASH="${ORBITRA_R3_POLICY_WASM_HASH:-}"
POLICY_SALT="${ORBITRA_R3_POLICY_SALT:-}"

DEPLOY_RAIL_CCTP=0
RAIL_CCTP_ID="${ORBITRA_R3_RAIL_CCTP_ID:-}"
CCTP_WASM="${ORBITRA_R3_CCTP_WASM:-}"
CCTP_WASM_HASH="${ORBITRA_R3_CCTP_WASM_HASH:-}"
CCTP_SALT="${ORBITRA_R3_CCTP_SALT:-}"
CCTP_PROVIDER="${ORBITRA_R3_CCTP_PROVIDER:-}"
CCTP_TOKEN="${ORBITRA_R3_CCTP_TOKEN:-}"
CCTP_CONFIG_HEX="${ORBITRA_R3_CCTP_CONFIG_HEX:-}"
CCTP_REFERENCE_DEPOSIT_EVM="${ORBITRA_R3_CCTP_REFERENCE_DEPOSIT_EVM:-PENDING_DEPLOYMENT}"

DEPLOY_RAIL_LZ=0
RAIL_LZ_ID="${ORBITRA_R3_RAIL_LZ_ID:-}"
LZ_WASM="${ORBITRA_R3_LZ_WASM:-}"
LZ_WASM_HASH="${ORBITRA_R3_LZ_WASM_HASH:-}"
LZ_SALT="${ORBITRA_R3_LZ_SALT:-}"
LZ_ENDPOINT="${ORBITRA_R3_LZ_ENDPOINT:-$DEFAULT_LZ_ENDPOINT}"
LZ_XLM_SAC="${ORBITRA_R3_LZ_XLM_SAC:-$DEFAULT_XLM_SAC}"
LZ_SAC_TOKEN="${ORBITRA_R3_LZ_SAC_TOKEN:-}"
LZ_REMOTE_PEER_B32="${ORBITRA_R3_LZ_REMOTE_PEER_B32:-}"

DEPLOY_RAIL_AXELAR=0
RAIL_AXELAR_ID="${ORBITRA_R3_RAIL_AXELAR_ID:-}"
AXELAR_WASM="${ORBITRA_R3_AXELAR_WASM:-}"
AXELAR_WASM_HASH="${ORBITRA_R3_AXELAR_WASM_HASH:-}"
AXELAR_SALT="${ORBITRA_R3_AXELAR_SALT:-}"
AXELAR_PROVIDER="${ORBITRA_R3_AXELAR_PROVIDER:-$DEFAULT_AXELAR_PROVIDER}"
AXELAR_TOKEN="${ORBITRA_R3_AXELAR_TOKEN:-}"
AXELAR_CONFIG_HEX="${ORBITRA_R3_AXELAR_CONFIG_HEX:-}"
AXELAR_TOKEN_ID_HEX="${ORBITRA_R3_AXELAR_TOKEN_ID_HEX:-PENDING_DEPLOYMENT}"

CUSTOM_RAILS_JSON="${ORBITRA_R3_RAILS_JSON:-}"
ALLOW_EMPTY_RAILS=0

ORBITRA_VAULT_EVM="${ORBITRA_R3_VAULT_EVM:-PENDING_DEPLOYMENT}"
ORBITRA_TEST_OFT_EVM="${ORBITRA_R3_TEST_OFT_EVM:-PENDING_DEPLOYMENT}"

MANIFEST_OUT="${ORBITRA_R3_MANIFEST_OUT:-${REPO_ROOT}/config/testnet.r3.manifest.json}"
ENTRY_OUT=""

usage() {
  cat <<'EOF'
Usage: deploy-r3-treasury.sh --treasury-id <ID> [OPTIONS]

Default mode is DRY-RUN (zero on-chain writes, zero disk writes).
Pass --execute to upload/deploy contracts and update --manifest-out.

Core Options:
  --treasury-id <ID>             Logical treasury key in R3 manifest (e.g., T1, T2) [required]
  --role <LABEL>                 Role tag (default: isolated-r3-treasury)
  --execute                      Broadcast transactions and write --manifest-out
  --precompute-only              Print deterministic Soroban deployer ID/salts notice without deploying
  --network <NAME>               Stellar network name (default: testnet)
  --rpc-url <URL>                Soroban RPC URL
  --network-passphrase <STR>     Stellar network passphrase
  --source-account <ACCT>        Deployer identity alias (ORBITRA_STELLAR_SOURCE_ALIAS)
  --admins-json <JSON>           JSON array of Stellar admin G-addresses (ORBITRA_R3_ADMINS_JSON)
  --operators-json <JSON>        JSON array of Stellar operator G-addresses (ORBITRA_R3_OPERATORS_JSON)
  --epoch <HEX64>                32-byte hex epoch BytesN<32> (ORBITRA_R3_EPOCH_HEX)
  --policy-wasm <PATH>           Path to treasury_policy.wasm
  --policy-wasm-hash <HEX64>     Existing uploaded treasury-policy wasm hash
  --policy-salt <HEX64>          Deterministic 32-byte hex salt for TreasuryPolicy

Isolated Rail Options:
  --deploy-rail-cctp             Upload/deploy an isolated rail-cctp bound to this treasury
  --cctp-wasm <PATH>             Path to rail_cctp.wasm
  --cctp-wasm-hash <HEX64>       Existing uploaded rail-cctp wasm hash
  --cctp-salt <HEX64>            Deterministic 32-byte hex salt for rail-cctp
  --cctp-provider <ADDR>         Provider address for rail-cctp __constructor
  --cctp-token <ADDR>            Token address for rail-cctp __constructor
  --cctp-config-hex <HEX>        Hex-encoded config Bytes for rail-cctp __constructor
  --cctp-reference-deposit <0x>  EVM reference deposit metadata (default: PENDING_DEPLOYMENT)
  --rail-cctp-id <C_ADDR>        Use an already-deployed isolated rail-cctp for THIS treasury

  --deploy-rail-layerzero        Upload/deploy isolated rail-layerzero (OftRailContract) bound to this treasury
  --lz-wasm <PATH>               Path to rail_layerzero.wasm
  --lz-wasm-hash <HEX64>         Existing uploaded rail-layerzero wasm hash
  --lz-salt <HEX64>              Deterministic 32-byte hex salt for rail-layerzero
  --lz-endpoint <ADDR>           Endpoint address for OftRailContract::__constructor
  --lz-xlm-sac <ADDR>            Native XLM SAC address for OftRailContract::__constructor
  --lz-sac-token <ADDR>          SAC token address for OftRailContract::__constructor
  --lz-remote-peer-b32 <HEX64>   32-byte padded Sepolia OrbitraTestOFT address
  --rail-layerzero-id <C_ADDR>   Use an already-deployed isolated rail-layerzero for THIS treasury

  --deploy-rail-axelar           Upload/deploy isolated rail-axelar bound to this treasury
  --axelar-wasm <PATH>           Path to rail_axelar.wasm
  --axelar-wasm-hash <HEX64>     Existing uploaded rail-axelar wasm hash
  --axelar-salt <HEX64>          Deterministic 32-byte hex salt for rail-axelar
  --axelar-provider <ADDR>       Provider address for rail-axelar __constructor
  --axelar-token <ADDR>          Token address for rail-axelar __constructor
  --axelar-config-hex <HEX>      Hex-encoded config Bytes for rail-axelar __constructor
  --axelar-token-id-hex <HEX64>  Axelar token_id metadata (default: PENDING_DEPLOYMENT)
  --rail-axelar-id <C_ADDR>      Use an already-deployed isolated rail-axelar for THIS treasury

  --rails-json <JSON>            Explicit rail slots: {"cctp":C..,"oft":C..,"its":C..} (validated disjoint)
  --allow-empty-rails            Permit a run with every rail slot null
  --orbitra-vault-evm <0xADDR>   Dedicated Sepolia OrbitraVault address (default: PENDING_DEPLOYMENT)
  --orbitra-test-oft-evm <0x>    Dedicated Sepolia OrbitraTestOFT address (default: PENDING_DEPLOYMENT)

Output Options:
  --manifest-out <PATH>          R3 manifest path (default: config/testnet.r3.manifest.json)
  --entry-out <PATH>             Optional standalone single-treasury JSON file (in --execute mode)
  -h, --help                     Show this help
EOF
}

die() {
  echo "ERROR: $*" >&2
  exit 1
}

require_cmd() {
  command -v "$1" >/dev/null 2>&1 || die "Required command not found: $1"
}

resolve_abs_path() {
  local raw="$1"
  if command -v python3 >/dev/null 2>&1; then
    python3 -c 'import os, sys; print(os.path.realpath(os.path.abspath(sys.argv[1])))' "$raw"
  elif command -v realpath >/dev/null 2>&1; then
    realpath -m "$raw"
  else
    printf '%s\n' "$raw"
  fi
}

guard_immutable_paths() {
  local target="$1"
  [[ -z "$target" ]] && return 0
  local abs_target abs_app abs_r21 abs_evidence
  abs_target="$(resolve_abs_path "$target")"
  abs_app="$(resolve_abs_path "$APP_MANIFEST")"
  abs_r21="$(resolve_abs_path "$FROZEN_R2_1_MANIFEST")"
  abs_evidence="$(resolve_abs_path "$FROZEN_EVIDENCE_DIR")"

  if [[ "$abs_target" == "$abs_app" ]]; then
    die "Refusing to write to the app manifest: $abs_app"
  fi
  if [[ "$abs_target" == "$abs_r21" ]]; then
    die "Refusing to write to frozen R2.1 manifest: $abs_r21"
  fi
  if [[ "$abs_target" == "$abs_evidence" || "$abs_target" == "${abs_evidence}/"* ]]; then
    die "Refusing to write inside frozen historical evidence directory: $abs_evidence"
  fi
}

normalize_hex_32() {
  local val="${1#0x}"
  val="${val#0X}"
  [[ "$val" =~ ^[0-9a-fA-F]{64}$ ]] || die "Expected 32-byte (64-char) hex string, got: $1"
  printf '%s' "$val" | tr '[:upper:]' '[:lower:]'
}

normalize_hex_even() {
  local val="${1#0x}"
  val="${val#0X}"
  [[ -n "$val" && $(( ${#val} % 2 )) -eq 0 && "$val" =~ ^[0-9a-fA-F]+$ ]] || \
    die "Expected non-empty even-length hex string, got: $1"
  printf '%s' "$val" | tr '[:upper:]' '[:lower:]'
}

gen_salt_hex() {
  if command -v openssl >/dev/null 2>&1; then
    openssl rand -hex 32
  elif command -v python3 >/dev/null 2>&1; then
    python3 -c 'import os; print(os.urandom(32).hex())'
  else
    od -An -tx1 -N32 /dev/urandom | tr -d ' \n'
  fi
}

default_wasm_path() {
  local crate_snake="$1"
  local cand
  for cand in \
    "${REPO_ROOT}/target/wasm32v1-none/release/${crate_snake}.wasm" \
    "${REPO_ROOT}/target/wasm32-unknown-unknown/release/${crate_snake}.wasm"; do
    if [[ -f "$cand" ]]; then
      printf '%s\n' "$cand"
      return 0
    fi
  done
  printf '%s\n' "${REPO_ROOT}/target/wasm32v1-none/release/${crate_snake}.wasm"
}

validate_stellar_contract_id() {
  local cid="$1"
  local label="$2"
  [[ "$cid" =~ ^C[A-Z2-7]{55}$ ]] || die "Invalid Stellar contract ID for ${label}: ${cid}"
}

validate_json_address_array() {
  local json="$1"
  local label="$2"
  jq -e 'type == "array" and length > 0 and all(type == "string" and length > 0)' <<<"$json" >/dev/null 2>&1 || \
    die "${label} must be a non-empty JSON array of address strings"
}

load_forbidden_ids() {
  local forbidden=("$FROZEN_R2_1_POLICY" "${ISOLATED_DEPLOYED_IDS[@]}")
  if [[ -f "$APP_MANIFEST" ]]; then
    while IFS= read -r line; do
      [[ -n "$line" && "$line" != "null" ]] && forbidden+=("$line")
    done < <(jq -r '[
      .contracts.stellar.treasuryPolicy,
      .contracts.stellar.railCctp,
      .contracts.stellar.railLayerzero,
      .contracts.stellar.railAxelar,
      .contracts.stellar.orblzSac,
      .contracts.stellar.orbaxIts,
      .contracts.sepolia.orbitraVault,
      .contracts.sepolia.referenceDeposit,
      .contracts.sepolia.orbitraTestOft,
      .contracts.sepolia.orbaxInterchainAsset
    ] | .[]? // empty' "$APP_MANIFEST" "$FROZEN_R2_1_MANIFEST" 2>/dev/null || true)
  fi
  if [[ -f "$MANIFEST_OUT" ]]; then
    while IFS= read -r line; do
      [[ -n "$line" && "$line" != "null" && "$line" != "PENDING_DEPLOYMENT" ]] && forbidden+=("$line")
    done < <(jq -r --arg self "$TREASURY_ID" '
      .treasuries // {} | to_entries[] | select(.key != $self) | .value |
      [
        .stellar.treasury_policy.contract_id,
        .stellar.rails.cctp.contract_id,
        .stellar.rails.layerzero.contract_id,
        .stellar.rails.axelar.contract_id,
        (.stellar.policy_allowlisted_rails // [] | .[]),
        .evm.orbitra_vault.address,
        .evm.orbitra_test_oft.address
      ] | .[]? // empty
    ' "$MANIFEST_OUT" 2>/dev/null || true)
  fi
  printf '%s\n' "${forbidden[@]}"
}

assert_not_reused() {
  local candidate="$1"
  local label="$2"
  [[ -z "$candidate" || "$candidate" == "PENDING_DEPLOYMENT" || "$candidate" == "null" ]] && return 0
  local lower_cand
  lower_cand="$(printf '%s' "$candidate" | tr '[:upper:]' '[:lower:]')"
  local f
  while IFS= read -r f; do
    [[ -z "$f" ]] && continue
    if [[ "$(printf '%s' "$f" | tr '[:upper:]' '[:lower:]')" == "$lower_cand" ]]; then
      die "Isolation violation: ${label} (${candidate}) collides with frozen R2.1 or sibling R3 treasury artifact (${f})"
    fi
  done < <(load_forbidden_ids)
}

assert_epoch_unique() {
  local candidate_epoch="$1"
  [[ -f "$MANIFEST_OUT" ]] || return 0
  local conflict
  conflict="$(jq -r --arg self "$TREASURY_ID" --arg ep "$candidate_epoch" '
    .treasuries // {} | to_entries[] | select(.key != $self) |
    select((.value.epoch_hex // "" | ascii_downcase) == ($ep | ascii_downcase)) | .key
  ' "$MANIFEST_OUT" 2>/dev/null || true)"
  if [[ -n "$conflict" ]]; then
    die "Isolation violation: epoch ${candidate_epoch} is already assigned to treasury ${conflict} in ${MANIFEST_OUT}"
  fi
}

upload_wasm_if_needed() {
  local wasm_path="$1"
  local existing_hash="$2"
  local label="$3"
  if [[ -n "$existing_hash" ]]; then
    normalize_hex_32 "$existing_hash"
    return 0
  fi
  if [[ "$EXECUTE" -eq 0 ]]; then
    echo "[DRY-RUN] stellar contract upload --wasm ${wasm_path} --source-account ${SOURCE_ACCOUNT:-<SOURCE_ACCOUNT>} --rpc-url ${RPC_URL} --network-passphrase '${NETWORK_PASSPHRASE}'" >&2
    printf 'PENDING_DEPLOYMENT\n'
    return 0
  fi
  [[ -f "$wasm_path" ]] || die "Missing WASM file for ${label}: ${wasm_path}"
  local h
  h="$(stellar contract upload \
    --wasm "$wasm_path" \
    --source-account "$SOURCE_ACCOUNT" \
    --rpc-url "$RPC_URL" \
    --network-passphrase "$NETWORK_PASSPHRASE" | tail -n1 | tr -d '[:space:]')"
  normalize_hex_32 "$h"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --treasury-id) TREASURY_ID="$2"; shift 2 ;;
    --role) TREASURY_ROLE="$2"; shift 2 ;;
    --execute) EXECUTE=1; shift ;;
    --precompute-only) PRECOMPUTE_ONLY=1; shift ;;
    --network) NETWORK="$2"; shift 2 ;;
    --rpc-url) RPC_URL="$2"; shift 2 ;;
    --network-passphrase) NETWORK_PASSPHRASE="$2"; shift 2 ;;
    --source-account) SOURCE_ACCOUNT="$2"; shift 2 ;;
    --admins-json) ADMINS_JSON="$2"; shift 2 ;;
    --operators-json) OPERATORS_JSON="$2"; shift 2 ;;
    --epoch) EPOCH_HEX="$2"; shift 2 ;;
    --policy-wasm) POLICY_WASM="$2"; shift 2 ;;
    --policy-wasm-hash) POLICY_WASM_HASH="$2"; shift 2 ;;
    --policy-salt) POLICY_SALT="$2"; shift 2 ;;

    --deploy-rail-cctp) DEPLOY_RAIL_CCTP=1; shift ;;
    --cctp-wasm) CCTP_WASM="$2"; shift 2 ;;
    --cctp-wasm-hash) CCTP_WASM_HASH="$2"; shift 2 ;;
    --cctp-salt) CCTP_SALT="$2"; shift 2 ;;
    --cctp-provider) CCTP_PROVIDER="$2"; shift 2 ;;
    --cctp-token) CCTP_TOKEN="$2"; shift 2 ;;
    --cctp-config-hex) CCTP_CONFIG_HEX="$2"; shift 2 ;;
    --cctp-reference-deposit) CCTP_REFERENCE_DEPOSIT_EVM="$2"; shift 2 ;;
    --rail-cctp-id) RAIL_CCTP_ID="$2"; shift 2 ;;

    --deploy-rail-layerzero) DEPLOY_RAIL_LZ=1; shift ;;
    --lz-wasm) LZ_WASM="$2"; shift 2 ;;
    --lz-wasm-hash) LZ_WASM_HASH="$2"; shift 2 ;;
    --lz-salt) LZ_SALT="$2"; shift 2 ;;
    --lz-endpoint) LZ_ENDPOINT="$2"; shift 2 ;;
    --lz-xlm-sac) LZ_XLM_SAC="$2"; shift 2 ;;
    --lz-sac-token) LZ_SAC_TOKEN="$2"; shift 2 ;;
    --lz-remote-peer-b32) LZ_REMOTE_PEER_B32="$2"; shift 2 ;;
    --rail-layerzero-id) RAIL_LZ_ID="$2"; shift 2 ;;

    --deploy-rail-axelar) DEPLOY_RAIL_AXELAR=1; shift ;;
    --axelar-wasm) AXELAR_WASM="$2"; shift 2 ;;
    --axelar-wasm-hash) AXELAR_WASM_HASH="$2"; shift 2 ;;
    --axelar-salt) AXELAR_SALT="$2"; shift 2 ;;
    --axelar-provider) AXELAR_PROVIDER="$2"; shift 2 ;;
    --axelar-token) AXELAR_TOKEN="$2"; shift 2 ;;
    --axelar-config-hex) AXELAR_CONFIG_HEX="$2"; shift 2 ;;
    --axelar-token-id-hex) AXELAR_TOKEN_ID_HEX="$2"; shift 2 ;;
    --rail-axelar-id) RAIL_AXELAR_ID="$2"; shift 2 ;;

    --rails-json) CUSTOM_RAILS_JSON="$2"; shift 2 ;;
    --allow-empty-rails) ALLOW_EMPTY_RAILS=1; shift ;;
    --orbitra-vault-evm) ORBITRA_VAULT_EVM="$2"; shift 2 ;;
    --orbitra-test-oft-evm) ORBITRA_TEST_OFT_EVM="$2"; shift 2 ;;
    --manifest-out) MANIFEST_OUT="$2"; shift 2 ;;
    --entry-out) ENTRY_OUT="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "Unknown option: $1" ;;
  esac
done

require_cmd jq
[[ -n "$TREASURY_ID" ]] || die "--treasury-id is required (e.g., T1 or T2)"
# Both checks run in every mode, so a dry run shows the refusal. The URL is not echoed: it can hold an API key.
[[ "$NETWORK_PASSPHRASE" == "$TESTNET_PASSPHRASE" ]] || \
  die "Refusing to run: network passphrase is not '${TESTNET_PASSPHRASE}'"
[[ "$RPC_URL" =~ ^https://soroban-testnet\.stellar\.org(:443)?(/.*)?$ ]] || \
  die "Refusing to run: RPC host is not on the testnet allowlist (soroban-testnet.stellar.org)"
guard_immutable_paths "$MANIFEST_OUT"
guard_immutable_paths "$ENTRY_OUT"

if [[ "$EXECUTE" -eq 1 && "$PRECOMPUTE_ONLY" -eq 1 ]]; then
  die "--execute and --precompute-only are mutually exclusive"
fi

if [[ "$EXECUTE" -eq 1 ]]; then
  require_cmd stellar
  [[ -n "$SOURCE_ACCOUNT" ]] || die "--source-account (or ORBITRA_STELLAR_SOURCE_ALIAS) is required"
fi

[[ -n "$POLICY_WASM" ]] || POLICY_WASM="$(default_wasm_path treasury_policy)"
[[ -n "$CCTP_WASM" ]] || CCTP_WASM="$(default_wasm_path rail_cctp)"
[[ -n "$LZ_WASM" ]] || LZ_WASM="$(default_wasm_path rail_layerzero)"
[[ -n "$AXELAR_WASM" ]] || AXELAR_WASM="$(default_wasm_path rail_axelar)"

if [[ -n "$POLICY_SALT" ]]; then POLICY_SALT="$(normalize_hex_32 "$POLICY_SALT")"; else POLICY_SALT="$(gen_salt_hex)"; fi
if [[ "$DEPLOY_RAIL_CCTP" -eq 1 ]]; then
  [[ -z "$RAIL_CCTP_ID" ]] || die "Cannot combine --deploy-rail-cctp with --rail-cctp-id"
  if [[ -n "$CCTP_SALT" ]]; then CCTP_SALT="$(normalize_hex_32 "$CCTP_SALT")"; else CCTP_SALT="$(gen_salt_hex)"; fi
fi
if [[ "$DEPLOY_RAIL_LZ" -eq 1 ]]; then
  [[ -z "$RAIL_LZ_ID" ]] || die "Cannot combine --deploy-rail-layerzero with --rail-layerzero-id"
  if [[ -n "$LZ_SALT" ]]; then LZ_SALT="$(normalize_hex_32 "$LZ_SALT")"; else LZ_SALT="$(gen_salt_hex)"; fi
fi
if [[ "$DEPLOY_RAIL_AXELAR" -eq 1 ]]; then
  [[ -z "$RAIL_AXELAR_ID" ]] || die "Cannot combine --deploy-rail-axelar with --rail-axelar-id"
  if [[ -n "$AXELAR_SALT" ]]; then AXELAR_SALT="$(normalize_hex_32 "$AXELAR_SALT")"; else AXELAR_SALT="$(gen_salt_hex)"; fi
fi

PREDICTED_POLICY_ID="PENDING_DEPLOYMENT"
# Rails bind the treasury at construction, so its ID must be known before it is deployed.
if [[ "$EXECUTE" -eq 1 ]]; then
  PREDICTED_POLICY_ID="$(stellar contract id wasm --salt "$POLICY_SALT" --source-account "$SOURCE_ACCOUNT" \
    --rpc-url "$RPC_URL" --network-passphrase "$NETWORK_PASSPHRASE")"
  validate_stellar_contract_id "$PREDICTED_POLICY_ID" "predicted TreasuryPolicy"
  assert_not_reused "$PREDICTED_POLICY_ID" "predicted TreasuryPolicy"
fi
PREDICTED_CCTP_ID="null"
PREDICTED_LZ_ID="null"
PREDICTED_AXELAR_ID="null"

if [[ -n "$RAIL_CCTP_ID" ]]; then
  validate_stellar_contract_id "$RAIL_CCTP_ID" "rail-cctp"
  assert_not_reused "$RAIL_CCTP_ID" "rail-cctp"
  PREDICTED_CCTP_ID="$RAIL_CCTP_ID"
fi
if [[ -n "$RAIL_LZ_ID" ]]; then
  validate_stellar_contract_id "$RAIL_LZ_ID" "rail-layerzero"
  assert_not_reused "$RAIL_LZ_ID" "rail-layerzero"
  PREDICTED_LZ_ID="$RAIL_LZ_ID"
fi
if [[ -n "$RAIL_AXELAR_ID" ]]; then
  validate_stellar_contract_id "$RAIL_AXELAR_ID" "rail-axelar"
  assert_not_reused "$RAIL_AXELAR_ID" "rail-axelar"
  PREDICTED_AXELAR_ID="$RAIL_AXELAR_ID"
fi

if [[ "$PRECOMPUTE_ONLY" -eq 1 ]]; then
  jq -n \
    --arg treasury_id "$TREASURY_ID" \
    --arg network "$NETWORK" \
    --arg deployer "${SOURCE_ACCOUNT:-PENDING_DEPLOYMENT}" \
    --arg policy_salt "$POLICY_SALT" \
    --arg cctp_salt "${CCTP_SALT:-}" \
    --arg lz_salt "${LZ_SALT:-}" \
    --arg axelar_salt "${AXELAR_SALT:-}" \
    '{
      mode: "precompute-only",
      treasury_id: $treasury_id,
      network: $network,
      deployer: $deployer,
      salts: {
        treasury_policy: $policy_salt,
        rail_cctp: (if $cctp_salt == "" then null else $cctp_salt end),
        rail_layerzero: (if $lz_salt == "" then null else $lz_salt end),
        rail_axelar: (if $axelar_salt == "" then null else $axelar_salt end)
      },
      note: "Pass generated Soroban C-address derived from deployer + salt into Sepolia OrbitraVault/OrbitraTestOFT deployment before --execute."
    }'
  exit 0
fi

[[ -n "$ADMINS_JSON" ]] || die "--admins-json (or ORBITRA_R3_ADMINS_JSON) is required"
[[ -n "$OPERATORS_JSON" ]] || die "--operators-json (or ORBITRA_R3_OPERATORS_JSON) is required"
[[ -n "$EPOCH_HEX" ]] || die "--epoch (or ORBITRA_R3_EPOCH_HEX) is required"

validate_json_address_array "$ADMINS_JSON" "--admins-json"
validate_json_address_array "$OPERATORS_JSON" "--operators-json"
EPOCH_HEX="$(normalize_hex_32 "$EPOCH_HEX")"
assert_epoch_unique "$EPOCH_HEX"

assert_not_reused "$ORBITRA_VAULT_EVM" "orbitraVault"
assert_not_reused "$ORBITRA_TEST_OFT_EVM" "orbitraTestOft"

if [[ "$DEPLOY_RAIL_CCTP" -eq 1 ]]; then
  [[ -n "$CCTP_PROVIDER" && -n "$CCTP_TOKEN" && -n "$CCTP_CONFIG_HEX" ]] || \
    die "--deploy-rail-cctp requires --cctp-provider, --cctp-token, and --cctp-config-hex"
  CCTP_CONFIG_HEX="$(normalize_hex_even "$CCTP_CONFIG_HEX")"
fi

if [[ "$DEPLOY_RAIL_LZ" -eq 1 ]]; then
  [[ -n "$LZ_ENDPOINT" && -n "$LZ_XLM_SAC" && -n "$LZ_SAC_TOKEN" ]] || \
    die "--deploy-rail-layerzero requires --lz-endpoint, --lz-xlm-sac, and --lz-sac-token"
  if [[ "$EXECUTE" -eq 1 ]]; then
    [[ -n "$LZ_REMOTE_PEER_B32" ]] || die "--deploy-rail-layerzero with --execute requires --lz-remote-peer-b32"
  fi
  if [[ -n "$LZ_REMOTE_PEER_B32" ]]; then
    LZ_REMOTE_PEER_B32="$(normalize_hex_32 "$LZ_REMOTE_PEER_B32")"
  else
    LZ_REMOTE_PEER_B32="PENDING_DEPLOYMENT"
  fi
fi

if [[ "$DEPLOY_RAIL_AXELAR" -eq 1 ]]; then
  [[ -n "$AXELAR_PROVIDER" && -n "$AXELAR_TOKEN" && -n "$AXELAR_CONFIG_HEX" ]] || \
    die "--deploy-rail-axelar requires --axelar-provider, --axelar-token, and --axelar-config-hex"
  AXELAR_CONFIG_HEX="$(normalize_hex_even "$AXELAR_CONFIG_HEX")"
fi

if [[ -n "$CUSTOM_RAILS_JSON" ]]; then
  jq -e 'type == "object" and (keys - ["cctp", "its", "oft"] == [])' <<<"$CUSTOM_RAILS_JSON" >/dev/null || \
    die "--rails-json must be an object with only cctp, oft and its"
  while IFS= read -r r; do
    validate_stellar_contract_id "$r" "--rails-json entry"
    assert_not_reused "$r" "--rails-json entry"
  done < <(jq -r '.[] // empty' <<<"$CUSTOM_RAILS_JSON")
fi

POLICY_WASM_HASH="$(upload_wasm_if_needed "$POLICY_WASM" "$POLICY_WASM_HASH" "treasury-policy")"
if [[ "$DEPLOY_RAIL_CCTP" -eq 1 ]]; then
  CCTP_WASM_HASH="$(upload_wasm_if_needed "$CCTP_WASM" "$CCTP_WASM_HASH" "rail-cctp")"
fi
if [[ "$DEPLOY_RAIL_LZ" -eq 1 ]]; then
  LZ_WASM_HASH="$(upload_wasm_if_needed "$LZ_WASM" "$LZ_WASM_HASH" "rail-layerzero")"
fi
if [[ "$DEPLOY_RAIL_AXELAR" -eq 1 ]]; then
  AXELAR_WASM_HASH="$(upload_wasm_if_needed "$AXELAR_WASM" "$AXELAR_WASM_HASH" "rail-axelar")"
fi

DEPLOYED_CCTP_ID="null"
DEPLOYED_LZ_ID="null"
DEPLOYED_AXELAR_ID="null"
COLLECTED_RAILS=()

if [[ "$DEPLOY_RAIL_CCTP" -eq 1 ]]; then
  if [[ "$EXECUTE" -eq 1 ]]; then
    DEPLOYED_CCTP_ID="$(stellar contract deploy \
      --wasm-hash "$CCTP_WASM_HASH" \
      --salt "$CCTP_SALT" \
      --source-account "$SOURCE_ACCOUNT" \
      --rpc-url "$RPC_URL" \
      --network-passphrase "$NETWORK_PASSPHRASE" \
      -- \
      --treasury "$PREDICTED_POLICY_ID" \
      --provider "$CCTP_PROVIDER" \
      --token "$CCTP_TOKEN" \
      --config "$CCTP_CONFIG_HEX" | tail -n1 | tr -d '[:space:]')"
    validate_stellar_contract_id "$DEPLOYED_CCTP_ID" "deployed rail-cctp"
    assert_not_reused "$DEPLOYED_CCTP_ID" "deployed rail-cctp"
  else
    DEPLOYED_CCTP_ID="PENDING_DEPLOYMENT"
    echo "[DRY-RUN] stellar contract deploy --wasm-hash ${CCTP_WASM_HASH} --salt ${CCTP_SALT} --source-account ${SOURCE_ACCOUNT:-<SOURCE_ACCOUNT>} -- --treasury <PREDICTED_POLICY_ID> --provider ${CCTP_PROVIDER} --token ${CCTP_TOKEN} --config ${CCTP_CONFIG_HEX}" >&2
  fi
  COLLECTED_RAILS+=("$DEPLOYED_CCTP_ID")
elif [[ -n "$RAIL_CCTP_ID" ]]; then
  DEPLOYED_CCTP_ID="$RAIL_CCTP_ID"
  COLLECTED_RAILS+=("$DEPLOYED_CCTP_ID")
fi

if [[ "$DEPLOY_RAIL_LZ" -eq 1 ]]; then
  if [[ "$EXECUTE" -eq 1 ]]; then
    DEPLOYED_LZ_ID="$(stellar contract deploy \
      --wasm-hash "$LZ_WASM_HASH" \
      --salt "$LZ_SALT" \
      --source-account "$SOURCE_ACCOUNT" \
      --rpc-url "$RPC_URL" \
      --network-passphrase "$NETWORK_PASSPHRASE" \
      -- \
      --treasury "$PREDICTED_POLICY_ID" \
      --endpoint "$LZ_ENDPOINT" \
      --xlm_sac "$LZ_XLM_SAC" \
      --sac_token "$LZ_SAC_TOKEN" \
      --remote_peer_b32 "$LZ_REMOTE_PEER_B32" \
      --epoch "$EPOCH_HEX" | tail -n1 | tr -d '[:space:]')"
    validate_stellar_contract_id "$DEPLOYED_LZ_ID" "deployed rail-layerzero"
    assert_not_reused "$DEPLOYED_LZ_ID" "deployed rail-layerzero"
  else
    DEPLOYED_LZ_ID="PENDING_DEPLOYMENT"
    echo "[DRY-RUN] stellar contract deploy --wasm-hash ${LZ_WASM_HASH} --salt ${LZ_SALT} --source-account ${SOURCE_ACCOUNT:-<SOURCE_ACCOUNT>} -- --treasury <PREDICTED_POLICY_ID> --endpoint ${LZ_ENDPOINT} --xlm_sac ${LZ_XLM_SAC} --sac_token ${LZ_SAC_TOKEN} --remote_peer_b32 ${LZ_REMOTE_PEER_B32} --epoch ${EPOCH_HEX}" >&2
  fi
  COLLECTED_RAILS+=("$DEPLOYED_LZ_ID")
elif [[ -n "$RAIL_LZ_ID" ]]; then
  DEPLOYED_LZ_ID="$RAIL_LZ_ID"
  COLLECTED_RAILS+=("$DEPLOYED_LZ_ID")
fi

if [[ "$DEPLOY_RAIL_AXELAR" -eq 1 ]]; then
  if [[ "$EXECUTE" -eq 1 ]]; then
    DEPLOYED_AXELAR_ID="$(stellar contract deploy \
      --wasm-hash "$AXELAR_WASM_HASH" \
      --salt "$AXELAR_SALT" \
      --source-account "$SOURCE_ACCOUNT" \
      --rpc-url "$RPC_URL" \
      --network-passphrase "$NETWORK_PASSPHRASE" \
      -- \
      --treasury "$PREDICTED_POLICY_ID" \
      --provider "$AXELAR_PROVIDER" \
      --token "$AXELAR_TOKEN" \
      --config "$AXELAR_CONFIG_HEX" | tail -n1 | tr -d '[:space:]')"
    validate_stellar_contract_id "$DEPLOYED_AXELAR_ID" "deployed rail-axelar"
    assert_not_reused "$DEPLOYED_AXELAR_ID" "deployed rail-axelar"
  else
    DEPLOYED_AXELAR_ID="PENDING_DEPLOYMENT"
    echo "[DRY-RUN] stellar contract deploy --wasm-hash ${AXELAR_WASM_HASH} --salt ${AXELAR_SALT} --source-account ${SOURCE_ACCOUNT:-<SOURCE_ACCOUNT>} -- --treasury <PREDICTED_POLICY_ID> --provider ${AXELAR_PROVIDER} --token ${AXELAR_TOKEN} --config ${AXELAR_CONFIG_HEX}" >&2
  fi
  COLLECTED_RAILS+=("$DEPLOYED_AXELAR_ID")
elif [[ -n "$RAIL_AXELAR_ID" ]]; then
  DEPLOYED_AXELAR_ID="$RAIL_AXELAR_ID"
  COLLECTED_RAILS+=("$DEPLOYED_AXELAR_ID")
fi

# Each rail goes to its own typed slot; the manifest keeps the flat allowlist.
SLOTS_JSON="$(jq -cn --arg cctp "$DEPLOYED_CCTP_ID" --arg oft "$DEPLOYED_LZ_ID" --arg its "$DEPLOYED_AXELAR_ID" \
  '{cctp: $cctp, oft: $oft, its: $its} | map_values(if . == "null" then null else . end)')"
if [[ ${#COLLECTED_RAILS[@]} -gt 0 ]]; then
  [[ -z "$CUSTOM_RAILS_JSON" ]] || die "Do not combine --rails-json with per-rail flags"
elif [[ -n "$CUSTOM_RAILS_JSON" ]]; then
  SLOTS_JSON="$(jq -c '{cctp: .cctp, oft: .oft, its: .its}' <<<"$CUSTOM_RAILS_JSON")"
elif [[ "$ALLOW_EMPTY_RAILS" -ne 1 ]]; then
  die "No isolated rails configured. Pass --deploy-rail-* / --rail-*-id / --rails-json / --allow-empty-rails."
fi
FINAL_RAILS_JSON="$(jq -c '[.cctp, .oft, .its | select(. != null)]' <<<"$SLOTS_JSON")"

if [[ "$EXECUTE" -eq 1 ]]; then
  DEPLOYED_POLICY_ID="$(stellar contract deploy \
    --wasm-hash "$POLICY_WASM_HASH" \
    --salt "$POLICY_SALT" \
    --source-account "$SOURCE_ACCOUNT" \
    --rpc-url "$RPC_URL" \
    --network-passphrase "$NETWORK_PASSPHRASE" \
    -- \
    --admins "$ADMINS_JSON" \
    --operators "$OPERATORS_JSON" \
    --epoch "$EPOCH_HEX" \
    --rails "$SLOTS_JSON" | tail -n1 | tr -d '[:space:]')"
  validate_stellar_contract_id "$DEPLOYED_POLICY_ID" "deployed TreasuryPolicy"
  assert_not_reused "$DEPLOYED_POLICY_ID" "deployed TreasuryPolicy"
  [[ "$DEPLOYED_POLICY_ID" == "$PREDICTED_POLICY_ID" ]] || \
    die "TreasuryPolicy ${DEPLOYED_POLICY_ID} is not the ${PREDICTED_POLICY_ID} the rails were bound to"
  ENTRY_STATUS="DEPLOYED"
else
  DEPLOYED_POLICY_ID="PENDING_DEPLOYMENT"
  ENTRY_STATUS="PENDING_DEPLOYMENT"
  echo "[DRY-RUN] stellar contract deploy --wasm-hash ${POLICY_WASM_HASH} --salt ${POLICY_SALT} --source-account ${SOURCE_ACCOUNT:-<SOURCE_ACCOUNT>} -- --admins '${ADMINS_JSON}' --operators '${OPERATORS_JSON}' --epoch ${EPOCH_HEX} --rails '${SLOTS_JSON}'" >&2
fi

CCTP_ENABLED=false; [[ "$DEPLOYED_CCTP_ID" != "null" ]] && CCTP_ENABLED=true
LZ_ENABLED=false; [[ "$DEPLOYED_LZ_ID" != "null" ]] && LZ_ENABLED=true
AXELAR_ENABLED=false; [[ "$DEPLOYED_AXELAR_ID" != "null" ]] && AXELAR_ENABLED=true

ENTRY_JSON="$(jq -n \
  --arg treasury_id "$TREASURY_ID" \
  --arg role "$TREASURY_ROLE" \
  --arg status "$ENTRY_STATUS" \
  --arg epoch_hex "$EPOCH_HEX" \
  --argjson admins "$ADMINS_JSON" \
  --argjson operators "$OPERATORS_JSON" \
  --arg deployer "${SOURCE_ACCOUNT:-PENDING_DEPLOYMENT}" \
  --arg policy_id "$DEPLOYED_POLICY_ID" \
  --arg policy_salt "$POLICY_SALT" \
  --arg policy_wasm_hash "$POLICY_WASM_HASH" \
  --argjson policy_rails "$FINAL_RAILS_JSON" \
  --argjson cctp_enabled "$CCTP_ENABLED" \
  --arg cctp_id "$DEPLOYED_CCTP_ID" \
  --arg cctp_salt "${CCTP_SALT:-PENDING_DEPLOYMENT}" \
  --arg cctp_wasm_hash "${CCTP_WASM_HASH:-}" \
  --arg cctp_provider "${CCTP_PROVIDER:-PENDING_DEPLOYMENT}" \
  --arg cctp_token "${CCTP_TOKEN:-PENDING_DEPLOYMENT}" \
  --arg cctp_ref_dep "$CCTP_REFERENCE_DEPOSIT_EVM" \
  --argjson lz_enabled "$LZ_ENABLED" \
  --arg lz_id "$DEPLOYED_LZ_ID" \
  --arg lz_salt "${LZ_SALT:-PENDING_DEPLOYMENT}" \
  --arg lz_wasm_hash "${LZ_WASM_HASH:-}" \
  --arg lz_endpoint "${LZ_ENDPOINT:-PENDING_DEPLOYMENT}" \
  --arg lz_xlm_sac "${LZ_XLM_SAC:-PENDING_DEPLOYMENT}" \
  --arg lz_sac_token "${LZ_SAC_TOKEN:-PENDING_DEPLOYMENT}" \
  --arg lz_remote_peer "${LZ_REMOTE_PEER_B32:-PENDING_DEPLOYMENT}" \
  --argjson axelar_enabled "$AXELAR_ENABLED" \
  --arg axelar_id "$DEPLOYED_AXELAR_ID" \
  --arg axelar_salt "${AXELAR_SALT:-PENDING_DEPLOYMENT}" \
  --arg axelar_wasm_hash "${AXELAR_WASM_HASH:-}" \
  --arg axelar_provider "${AXELAR_PROVIDER:-PENDING_DEPLOYMENT}" \
  --arg axelar_token "${AXELAR_TOKEN:-PENDING_DEPLOYMENT}" \
  --arg axelar_token_id "$AXELAR_TOKEN_ID_HEX" \
  --arg vault_evm "$ORBITRA_VAULT_EVM" \
  --arg oft_evm "$ORBITRA_TEST_OFT_EVM" \
  '{
    treasury_id: $treasury_id,
    role: $role,
    status: $status,
    epoch_hex: $epoch_hex,
    admins: $admins,
    operators: $operators,
    stellar: {
      deployer: $deployer,
      treasury_policy: {
        contract_id: $policy_id,
        salt_hex: $policy_salt,
        wasm_hash: $policy_wasm_hash,
        deploy_tx_hash: "PENDING_DEPLOYMENT"
      },
      rails: {
        cctp: (if $cctp_enabled then {
          enabled: true,
          contract_id: $cctp_id,
          salt_hex: $cctp_salt,
          wasm_hash: (if $cctp_wasm_hash == "" then "PENDING_DEPLOYMENT" else $cctp_wasm_hash end),
          provider: $cctp_provider,
          token: $cctp_token,
          source_domain: 27,
          destination_domain: 0,
          reference_deposit_evm: $cctp_ref_dep,
          deploy_tx_hash: "PENDING_DEPLOYMENT"
        } else { enabled: false, contract_id: null } end),
        layerzero: (if $lz_enabled then {
          enabled: true,
          contract_id: $lz_id,
          salt_hex: $lz_salt,
          wasm_hash: (if $lz_wasm_hash == "" then "PENDING_DEPLOYMENT" else $lz_wasm_hash end),
          endpoint: $lz_endpoint,
          xlm_sac: $lz_xlm_sac,
          sac_token: $lz_sac_token,
          remote_peer_b32: $lz_remote_peer,
          epoch_hex: $epoch_hex,
          deploy_tx_hash: "PENDING_DEPLOYMENT"
        } else { enabled: false, contract_id: null } end),
        axelar: (if $axelar_enabled then {
          enabled: true,
          contract_id: $axelar_id,
          salt_hex: $axelar_salt,
          wasm_hash: (if $axelar_wasm_hash == "" then "PENDING_DEPLOYMENT" else $axelar_wasm_hash end),
          provider: $axelar_provider,
          token: $axelar_token,
          token_id_hex: $axelar_token_id,
          deploy_tx_hash: "PENDING_DEPLOYMENT"
        } else { enabled: false, contract_id: null } end)
      },
      policy_allowlisted_rails: $policy_rails
    },
    evm: {
      orbitra_vault: (if ($cctp_enabled or $axelar_enabled) then {
        enabled: true,
        address: $vault_evm,
        source_treasury_b32: "PENDING_DEPLOYMENT",
        source_messenger_b32: "PENDING_DEPLOYMENT",
        source_token_b32: "PENDING_DEPLOYMENT",
        reference_deposit: $cctp_ref_dep,
        deploy_tx_hash: "PENDING_DEPLOYMENT"
      } else { enabled: false, address: null } end),
      orbitra_test_oft: (if $lz_enabled then {
        enabled: true,
        address: $oft_evm,
        peer_stellar_b32: "PENDING_DEPLOYMENT",
        set_peer_tx_hash: "PENDING_DEPLOYMENT",
        deploy_tx_hash: "PENDING_DEPLOYMENT"
      } else { enabled: false, address: null } end)
    },
    capabilities: {
      cctp: $cctp_enabled,
      layerzero: $lz_enabled,
      axelar: $axelar_enabled
    }
  }')"

echo "$ENTRY_JSON"

if [[ "$EXECUTE" -eq 1 ]]; then
  mkdir -p "$(dirname "$MANIFEST_OUT")"
  if [[ -n "$ENTRY_OUT" ]]; then
    mkdir -p "$(dirname "$ENTRY_OUT")"
    printf '%s\n' "$ENTRY_JSON" > "$ENTRY_OUT"
  fi
  if [[ -f "$MANIFEST_OUT" ]]; then
    BASE_MANIFEST="$(cat "$MANIFEST_OUT")"
  else
    BASE_MANIFEST="$(jq -n \
      --arg net "$NETWORK" \
      --arg pp "$NETWORK_PASSPHRASE" \
      --arg rpc "$RPC_URL" \
      --arg r21_policy "$FROZEN_R2_1_POLICY" \
      '{
        schema_version: "r3-isolation.v1",
        manifest_version: 1,
        release: "R3-Closure-2",
        isolation_policy: "strict-1to1-per-treasury",
        networks: {
          stellar: { network: $net, network_passphrase: $pp, rpc_url: $rpc },
          evm: { network: "sepolia", chain_id: 11155111 }
        },
        r2_1_provenance: {
          source_manifest: "config/testnet.r2.1.manifest.json",
          evidence_dir: "evidence/lead/",
          status: "FROZEN_DO_NOT_MUTATE",
          treasury_policy: $r21_policy
        },
        shared_artifacts: {},
        treasuries: {}
      }')"
  fi
  TMP_FILE="${MANIFEST_OUT}.tmp.$$"
  jq --arg id "$TREASURY_ID" --argjson entry "$ENTRY_JSON" \
     --arg pwh "$POLICY_WASM_HASH" \
     --arg cwh "${CCTP_WASM_HASH:-}" \
     --arg lwh "${LZ_WASM_HASH:-}" \
     --arg awh "${AXELAR_WASM_HASH:-}" '
    .treasuries[$id] = $entry
    | (if $pwh != "" and $pwh != "PENDING_DEPLOYMENT" then .shared_artifacts.treasury_policy_wasm_hash = $pwh else . end)
    | (if $cwh != "" and $cwh != "PENDING_DEPLOYMENT" then .shared_artifacts.rail_cctp_wasm_hash = $cwh else . end)
    | (if $lwh != "" and $lwh != "PENDING_DEPLOYMENT" then .shared_artifacts.rail_layerzero_wasm_hash = $lwh else . end)
    | (if $awh != "" and $awh != "PENDING_DEPLOYMENT" then .shared_artifacts.rail_axelar_wasm_hash = $awh else . end)
  ' <<<"$BASE_MANIFEST" > "$TMP_FILE"
  mv "$TMP_FILE" "$MANIFEST_OUT"
  echo "Wrote isolated R3 treasury entry '${TREASURY_ID}' to ${MANIFEST_OUT}" >&2
else
  echo "[DRY-RUN] No transactions submitted and no manifest files modified (target on --execute: ${MANIFEST_OUT})." >&2
fi
