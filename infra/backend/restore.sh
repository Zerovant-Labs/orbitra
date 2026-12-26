#!/usr/bin/env bash
set -euo pipefail

DRY_RUN=0
MOCK_MODE="${ORBITRA_RESTORE_MOCK:-0}"

REQUIRED_TABLES=(
  "treasuries"
  "intents"
  "ledger_entries"
  "audit_events"
  "indexer_checkpoints"
)

LIVE_REQUIRED_TABLES=(
  "orb_treasury"
  "orb_intent"
  "orb_ledger_entry"
  "orb_audit_event"
  "orb_indexer_checkpoint"
)

usage() {
  cat <<'EOF'
Usage:
  restore.sh backup <dsn> <out_dir> [--dry-run] [--mock]
  restore.sh verify <backup_dir> [--dry-run] [--mock]
  restore.sh restore <dsn> <backup_dir> [--dry-run] [--mock]
  restore.sh resume-checkpoint <dsn> <backup_dir> [--dry-run] [--mock]

Environment:
  ORBITRA_RESTORE_MOCK=1   Run deterministic local backup/verify/restore simulation
                           without requiring live pg_dump, pg_restore, or psql.
EOF
}

log_info() {
  printf '[orbitra-restore] %s\n' "$*"
}

log_err() {
  printf '[orbitra-restore] ERROR: %s\n' "$*" >&2
}

redact_dsn() {
  local raw="$1"
  if [[ "$raw" =~ ^(postgres(ql)?://)[^@/]+@(.+)$ ]]; then
    printf '%s[REDACTED]@%s' "${BASH_REMATCH[1]}" "${BASH_REMATCH[3]}"
  else
    printf '%s' "$raw"
  fi
}

compute_sha256() {
  local target="$1"
  if [[ ! -f "$target" ]]; then
    log_err "cannot hash missing file: $target"
    return 1
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$target" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$target" | awk '{print $1}'
  elif command -v openssl >/dev/null 2>&1; then
    openssl dgst -sha256 "$target" | awk '{print $NF}'
  else
    log_err "no sha256 utility available (sha256sum, shasum, openssl)"
    return 1
  fi
}

write_checksums() {
  local dir="$1"
  local tmp_file
  tmp_file="$(mktemp)"
  local files=("schema.sql" "data.sql" "orbitra.dump" "manifest.env")
  local f
  for f in "${files[@]}"; do
    if [[ ! -f "$dir/$f" ]]; then
      rm -f "$tmp_file"
      log_err "expected backup artifact missing before checksum generation: $dir/$f"
      return 1
    fi
    local digest
    digest="$(compute_sha256 "$dir/$f")"
    printf '%s  %s\n' "$digest" "$f" >>"$tmp_file"
  done
  mv "$tmp_file" "$dir/checksums.sha256"
}

write_mock_backup_artifacts() {
  local out_dir="$1"
  cat >"$out_dir/schema.sql" <<'EOF'
-- Tallyrail deterministic schema snapshot
CREATE TABLE IF NOT EXISTS treasuries (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  name TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL
);
CREATE TABLE IF NOT EXISTS intents (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  treasury_id TEXT NOT NULL,
  status TEXT NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL
);
CREATE TABLE IF NOT EXISTS ledger_entries (
  id TEXT PRIMARY KEY,
  row_no BIGINT NOT NULL,
  org_id TEXT NOT NULL,
  treasury_id TEXT NOT NULL,
  amount BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS audit_events (
  id TEXT PRIMARY KEY,
  row_no BIGINT NOT NULL,
  org_id TEXT NOT NULL,
  treasury_id TEXT NOT NULL,
  action TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS indexer_checkpoints (
  chain_id TEXT PRIMARY KEY,
  last_seq BIGINT NOT NULL,
  checkpoint_hash TEXT NOT NULL
);
EOF

  cat >"$out_dir/data.sql" <<'EOF'
-- Tallyrail deterministic data snapshot
INSERT INTO treasuries (id, org_id, name, created_at) VALUES ('tr_001', 'org_001', 'primary', '2026-01-01T00:00:00Z');
INSERT INTO intents (id, org_id, treasury_id, status, updated_at) VALUES ('int_001', 'org_001', 'tr_001', 'settled', '2026-01-01T00:01:00Z');
INSERT INTO ledger_entries (id, row_no, org_id, treasury_id, amount) VALUES ('led_001', 1, 'org_001', 'tr_001', 10000);
INSERT INTO audit_events (id, row_no, org_id, treasury_id, action) VALUES ('aud_001', 2, 'org_001', 'tr_001', 'intent_settled');
INSERT INTO indexer_checkpoints (chain_id, last_seq, checkpoint_hash) VALUES ('orbitra-main', 42, 'chk_000042');
EOF

  printf 'PGDMP_MOCK_ORBITRA_V1\nschema=1\ncheckpoint_seq=42\ncheckpoint_hash=chk_000042\n' >"$out_dir/orbitra.dump"

  cat >"$out_dir/manifest.env" <<'EOF'
SCHEMA_VERSION=1
SCHEMA_MODE=mock
ROW_COUNT_TREASURIES=1
ROW_COUNT_INTENTS=1
ROW_COUNT_LEDGER_ENTRIES=1
ROW_COUNT_AUDIT_EVENTS=1
ROW_COUNT_INDEXER_CHECKPOINTS=1
INDEXER_CHECKPOINT_SEQ=42
INDEXER_CHECKPOINT_HASH=chk_000042
EOF
}

query_live_table_count() {
  local dsn="$1"
  local table_name="$2"
  psql "$dsn" -Atqc "SELECT COUNT(*) FROM ${table_name};"
}

cmd_backup() {
  local dsn="$1"
  local out_dir="$2"
  local safe_dsn
  safe_dsn="$(redact_dsn "$dsn")"

  if [[ -z "$dsn" || -z "$out_dir" ]]; then
    log_err "backup requires <dsn> and <out_dir>"
    return 1
  fi

  if [[ "$DRY_RUN" -eq 1 ]]; then
    log_info "dry-run: would backup $safe_dsn into $out_dir (mock=$MOCK_MODE)"
    return 0
  fi

  mkdir -p "$out_dir"

  if [[ "$MOCK_MODE" == "1" ]]; then
    write_mock_backup_artifacts "$out_dir"
    write_checksums "$out_dir"
    log_info "mock backup complete at $out_dir for $safe_dsn"
    return 0
  fi

  local tool
  for tool in pg_dump psql; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      log_err "required PostgreSQL client tool not found: $tool"
      return 1
    fi
  done

  pg_dump --schema-only --no-owner --dbname="$dsn" --file="$out_dir/schema.sql"
  pg_dump --data-only --inserts --no-owner --dbname="$dsn" --file="$out_dir/data.sql"
  pg_dump --format=custom --no-owner --dbname="$dsn" --file="$out_dir/orbitra.dump"

  local c_treasuries c_intents c_ledger c_audit c_checkpoints seq hash
  c_treasuries="$(query_live_table_count "$dsn" "orb_treasury")"
  c_intents="$(query_live_table_count "$dsn" "orb_intent")"
  c_ledger="$(query_live_table_count "$dsn" "orb_ledger_entry")"
  c_audit="$(query_live_table_count "$dsn" "orb_audit_event")"
  c_checkpoints="$(query_live_table_count "$dsn" "orb_indexer_checkpoint")"
  seq="$(psql "$dsn" -Atqc "SELECT COALESCE(MAX(height), 0) FROM orb_indexer_checkpoint;")"
  hash="$(psql "$dsn" -Atqc "SELECT COALESCE((SELECT block_hash FROM orb_indexer_checkpoint ORDER BY height DESC, row_no DESC LIMIT 1), 'none');")"

  cat >"$out_dir/manifest.env" <<EOF
SCHEMA_VERSION=1
SCHEMA_MODE=live
ROW_COUNT_TREASURIES=${c_treasuries}
ROW_COUNT_INTENTS=${c_intents}
ROW_COUNT_LEDGER_ENTRIES=${c_ledger}
ROW_COUNT_AUDIT_EVENTS=${c_audit}
ROW_COUNT_INDEXER_CHECKPOINTS=${c_checkpoints}
INDEXER_CHECKPOINT_SEQ=${seq}
INDEXER_CHECKPOINT_HASH=${hash}
EOF

  write_checksums "$out_dir"
  log_info "backup complete at $out_dir for $safe_dsn"
}

verify_checksums_strict() {
  local backup_dir="$1"
  local checksum_file="$backup_dir/checksums.sha256"

  if [[ ! -f "$checksum_file" || ! -s "$checksum_file" ]]; then
    log_err "missing or empty checksum manifest: $checksum_file"
    return 1
  fi

  local listed_files=()
  local line expected_hash rel_path actual_hash
  while IFS= read -r line || [[ -n "$line" ]]; do
    [[ -z "$line" ]] && continue
    expected_hash="$(printf '%s' "$line" | awk '{print $1}')"
    rel_path="$(printf '%s' "$line" | awk '{print $2}')"
    if [[ -z "$expected_hash" || -z "$rel_path" ]]; then
      log_err "malformed checksum line in $checksum_file: $line"
      return 1
    fi
    if [[ ! -f "$backup_dir/$rel_path" ]]; then
      log_err "checksum manifest references missing file: $backup_dir/$rel_path"
      return 1
    fi
    actual_hash="$(compute_sha256 "$backup_dir/$rel_path")"
    if [[ "$actual_hash" != "$expected_hash" ]]; then
      log_err "sha256 mismatch for $rel_path (expected $expected_hash, got $actual_hash)"
      return 1
    fi
    listed_files+=("$rel_path")
  done <"$checksum_file"

  local candidate base found item
  while IFS= read -r -d '' candidate; do
    base="$(basename "$candidate")"
    found=0
    for item in "${listed_files[@]}"; do
      if [[ "$item" == "$base" ]]; then
        found=1
        break
      fi
    done
    if [[ "$found" -eq 0 ]]; then
      log_err "untracked SQL/dump artifact not covered by checksums.sha256: $base"
      return 1
    fi
  done < <(find "$backup_dir" -maxdepth 1 -type f \( -name '*.sql' -o -name '*.dump' \) -print0)
}

load_manifest_env() {
  local manifest_file="$1"
  local key val
  SCHEMA_VERSION=""
  SCHEMA_MODE="mock"
  ROW_COUNT_TREASURIES=""
  ROW_COUNT_INTENTS=""
  ROW_COUNT_LEDGER_ENTRIES=""
  ROW_COUNT_AUDIT_EVENTS=""
  ROW_COUNT_INDEXER_CHECKPOINTS=""
  INDEXER_CHECKPOINT_SEQ=""
  INDEXER_CHECKPOINT_HASH=""

  while IFS='=' read -r key val || [[ -n "$key" ]]; do
    [[ -z "$key" || "$key" == \#* ]] && continue
    val="${val%$'\r'}"
    case "$key" in
      SCHEMA_VERSION) SCHEMA_VERSION="$val" ;;
      SCHEMA_MODE) SCHEMA_MODE="$val" ;;
      ROW_COUNT_TREASURIES) ROW_COUNT_TREASURIES="$val" ;;
      ROW_COUNT_INTENTS) ROW_COUNT_INTENTS="$val" ;;
      ROW_COUNT_LEDGER_ENTRIES) ROW_COUNT_LEDGER_ENTRIES="$val" ;;
      ROW_COUNT_AUDIT_EVENTS) ROW_COUNT_AUDIT_EVENTS="$val" ;;
      ROW_COUNT_INDEXER_CHECKPOINTS) ROW_COUNT_INDEXER_CHECKPOINTS="$val" ;;
      INDEXER_CHECKPOINT_SEQ) INDEXER_CHECKPOINT_SEQ="$val" ;;
      INDEXER_CHECKPOINT_HASH) INDEXER_CHECKPOINT_HASH="$val" ;;
      *)
        log_err "unexpected key in manifest.env: $key"
        return 1
        ;;
    esac
  done <"$manifest_file"
}

verify_schema_and_manifest_parity() {
  local backup_dir="$1"
  local schema_file="$backup_dir/schema.sql"
  local data_file="$backup_dir/data.sql"
  local manifest_file="$backup_dir/manifest.env"

  if [[ ! -f "$schema_file" || ! -s "$schema_file" ]]; then
    log_err "missing or empty schema.sql in $backup_dir"
    return 1
  fi
  if [[ ! -f "$data_file" ]]; then
    log_err "missing data.sql in $backup_dir"
    return 1
  fi
  if [[ ! -f "$manifest_file" || ! -s "$manifest_file" ]]; then
    log_err "missing or empty manifest.env in $backup_dir"
    return 1
  fi

  local key val
  local SCHEMA_VERSION=""
  local SCHEMA_MODE="mock"
  local ROW_COUNT_TREASURIES=""
  local ROW_COUNT_INTENTS=""
  local ROW_COUNT_LEDGER_ENTRIES=""
  local ROW_COUNT_AUDIT_EVENTS=""
  local ROW_COUNT_INDEXER_CHECKPOINTS=""
  local INDEXER_CHECKPOINT_SEQ=""
  local INDEXER_CHECKPOINT_HASH=""

  while IFS='=' read -r key val || [[ -n "$key" ]]; do
    [[ -z "$key" ]] && continue
    val="${val%$'\r'}"
    case "$key" in
      SCHEMA_VERSION) SCHEMA_VERSION="$val" ;;
      SCHEMA_MODE) SCHEMA_MODE="$val" ;;
      ROW_COUNT_TREASURIES) ROW_COUNT_TREASURIES="$val" ;;
      ROW_COUNT_INTENTS) ROW_COUNT_INTENTS="$val" ;;
      ROW_COUNT_LEDGER_ENTRIES) ROW_COUNT_LEDGER_ENTRIES="$val" ;;
      ROW_COUNT_AUDIT_EVENTS) ROW_COUNT_AUDIT_EVENTS="$val" ;;
      ROW_COUNT_INDEXER_CHECKPOINTS) ROW_COUNT_INDEXER_CHECKPOINTS="$val" ;;
      INDEXER_CHECKPOINT_SEQ) INDEXER_CHECKPOINT_SEQ="$val" ;;
      INDEXER_CHECKPOINT_HASH) INDEXER_CHECKPOINT_HASH="$val" ;;
    esac
  done <"$manifest_file"

  local tbl
  local expected_cp_table="indexer_checkpoints"
  if [[ "$SCHEMA_MODE" == "live" ]]; then
    expected_cp_table="orb_indexer_checkpoint"
    for tbl in "${LIVE_REQUIRED_TABLES[@]}"; do
      if ! grep -Eq "CREATE TABLE (IF NOT EXISTS )?([a-zA-Z0-9_]+\.)?${tbl}[[:space:]]*\(" "$schema_file"; then
        log_err "schema.sql missing required live table definition: $tbl"
        return 1
      fi
    done
  else
    for tbl in "${REQUIRED_TABLES[@]}"; do
      if ! grep -Eq "CREATE TABLE (IF NOT EXISTS )?([a-zA-Z0-9_]+\.)?${tbl}[[:space:]]*\(" "$schema_file"; then
        log_err "schema.sql missing required table definition: $tbl"
        return 1
      fi
    done
  fi

  for key in \
    SCHEMA_VERSION \
    ROW_COUNT_TREASURIES \
    ROW_COUNT_INTENTS \
    ROW_COUNT_LEDGER_ENTRIES \
    ROW_COUNT_AUDIT_EVENTS \
    ROW_COUNT_INDEXER_CHECKPOINTS \
    INDEXER_CHECKPOINT_SEQ; do
    val="${!key}"
    if [[ ! "$val" =~ ^[0-9]+$ ]]; then
      log_err "invalid or missing integer field in manifest.env: $key='$val'"
      return 1
    fi
  done

  if [[ -z "$INDEXER_CHECKPOINT_HASH" ]]; then
    log_err "missing INDEXER_CHECKPOINT_HASH in manifest.env"
    return 1
  fi

  if [[ "$ROW_COUNT_INDEXER_CHECKPOINTS" -gt 0 ]]; then
    if ! grep -Fq "$expected_cp_table" "$data_file"; then
      log_err "${expected_cp_table} parity mismatch: manifest count=$ROW_COUNT_INDEXER_CHECKPOINTS but data.sql has no ${expected_cp_table} rows"
      return 1
    fi
    if [[ "$INDEXER_CHECKPOINT_HASH" != "none" ]] && ! grep -Fq "$INDEXER_CHECKPOINT_HASH" "$data_file"; then
      log_err "${expected_cp_table} hash parity mismatch: expected '$INDEXER_CHECKPOINT_HASH' in data.sql"
      return 1
    fi
  fi

  if [[ -f "$backup_dir/orbitra.dump" && "$MOCK_MODE" == "1" ]]; then
    if ! grep -Fq "checkpoint_seq=${INDEXER_CHECKPOINT_SEQ}" "$backup_dir/orbitra.dump"; then
      log_err "orbitra.dump checkpoint_seq parity mismatch against manifest.env"
      return 1
    fi
  fi
}

cmd_verify() {
  local backup_dir="$1"
  if [[ -z "$backup_dir" || ! -d "$backup_dir" ]]; then
    log_err "verify requires an existing <backup_dir>: $backup_dir"
    return 1
  fi

  verify_checksums_strict "$backup_dir"
  verify_schema_and_manifest_parity "$backup_dir"
  if [[ "$MOCK_MODE" != "1" && -f "$backup_dir/orbitra.dump" ]] && command -v pg_restore >/dev/null 2>&1; then
    pg_restore --list "$backup_dir/orbitra.dump" >/dev/null
  fi
  log_info "verified backup checksums, schema, row counts, and indexer_checkpoints parity in $backup_dir"
}

cmd_restore() {
  local dsn="$1"
  local backup_dir="$2"
  local safe_dsn
  safe_dsn="$(redact_dsn "$dsn")"

  if [[ -z "$dsn" || -z "$backup_dir" ]]; then
    log_err "restore requires <dsn> and <backup_dir>"
    return 1
  fi

  cmd_verify "$backup_dir"

  if [[ "$DRY_RUN" -eq 1 ]]; then
    log_info "dry-run: pre-flight verify passed; would restore $backup_dir to $safe_dsn"
    return 0
  fi

  if [[ "$MOCK_MODE" == "1" ]]; then
    log_info "mock restore complete for $backup_dir -> $safe_dsn (parity verified)"
    return 0
  fi

  local tool
  for tool in pg_restore psql; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      log_err "required PostgreSQL client tool not found: $tool"
      return 1
    fi
  done

  psql "$dsn" --set=ON_ERROR_STOP=1 -c "DO \$\$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'orbitra_runtime') THEN CREATE ROLE orbitra_runtime NOLOGIN; END IF; END \$\$;"
  psql "$dsn" --set=ON_ERROR_STOP=1 --file="$backup_dir/schema.sql"
  if [[ -f "$backup_dir/orbitra.dump" ]]; then
    pg_restore --data-only --disable-triggers --exit-on-error --dbname="$dsn" "$backup_dir/orbitra.dump"
  else
    psql "$dsn" --set=ON_ERROR_STOP=1 --file="$backup_dir/data.sql"
  fi

  load_manifest_env "$backup_dir/manifest.env"

  local live_treasuries live_intents live_ledger live_audit live_checkpoints live_seq
  live_treasuries="$(query_live_table_count "$dsn" "orb_treasury")"
  live_intents="$(query_live_table_count "$dsn" "orb_intent")"
  live_ledger="$(query_live_table_count "$dsn" "orb_ledger_entry")"
  live_audit="$(query_live_table_count "$dsn" "orb_audit_event")"
  live_checkpoints="$(query_live_table_count "$dsn" "orb_indexer_checkpoint")"
  live_seq="$(psql "$dsn" -Atqc "SELECT COALESCE(MAX(height), 0) FROM orb_indexer_checkpoint;")"

  if [[ "$live_treasuries" != "$ROW_COUNT_TREASURIES" ]] ||
     [[ "$live_intents" != "$ROW_COUNT_INTENTS" ]] ||
     [[ "$live_ledger" != "$ROW_COUNT_LEDGER_ENTRIES" ]] ||
     [[ "$live_audit" != "$ROW_COUNT_AUDIT_EVENTS" ]] ||
     [[ "$live_checkpoints" != "$ROW_COUNT_INDEXER_CHECKPOINTS" ]] ||
     [[ "$live_seq" != "$INDEXER_CHECKPOINT_SEQ" ]]; then
    log_err "post-restore parity mismatch against manifest.env (live seq=$live_seq expected=$INDEXER_CHECKPOINT_SEQ)"
    return 1
  fi

  log_info "restore and post-restore parity check succeeded for $safe_dsn"
}

cmd_resume_checkpoint() {
  local dsn="$1"
  local backup_dir="$2"
  local safe_dsn
  safe_dsn="$(redact_dsn "$dsn")"

  if [[ -z "$dsn" || -z "$backup_dir" ]]; then
    log_err "resume-checkpoint requires <dsn> and <backup_dir>"
    return 1
  fi

  cmd_verify "$backup_dir"

  load_manifest_env "$backup_dir/manifest.env"

  if [[ "$DRY_RUN" -eq 1 ]]; then
    log_info "dry-run: verified checkpoint seq=$INDEXER_CHECKPOINT_SEQ hash=$INDEXER_CHECKPOINT_HASH for $safe_dsn"
    return 0
  fi

  if [[ "$MOCK_MODE" == "1" ]]; then
    log_info "resumed indexer checkpoint seq=$INDEXER_CHECKPOINT_SEQ hash=$INDEXER_CHECKPOINT_HASH for $safe_dsn"
    return 0
  fi

  if ! command -v psql >/dev/null 2>&1; then
    log_err "required PostgreSQL client tool not found: psql"
    return 1
  fi

  local live_seq live_hash
  live_seq="$(psql "$dsn" -Atqc "SELECT COALESCE(MAX(height), 0) FROM orb_indexer_checkpoint;")"
  live_hash="$(psql "$dsn" -Atqc "SELECT COALESCE((SELECT block_hash FROM orb_indexer_checkpoint ORDER BY height DESC, row_no DESC LIMIT 1), 'none');")"

  if [[ "$live_seq" -lt "$INDEXER_CHECKPOINT_SEQ" ]] ||
     { [[ "$live_seq" -eq "$INDEXER_CHECKPOINT_SEQ" ]] && [[ "$live_hash" != "$INDEXER_CHECKPOINT_HASH" ]]; }; then
    log_err "live checkpoint regression/mismatch (live seq=$live_seq hash=$live_hash, expected seq>=$INDEXER_CHECKPOINT_SEQ hash=$INDEXER_CHECKPOINT_HASH)"
    return 1
  fi

  log_info "resumed indexer checkpoint seq=$live_seq hash=$live_hash for $safe_dsn"
}

main() {
  if [[ $# -lt 1 ]]; then
    usage >&2
    exit 1
  fi

  local subcmd="$1"
  shift

  local positional=()
  local arg
  for arg in "$@"; do
    case "$arg" in
      --dry-run)
        DRY_RUN=1
        ;;
      --mock)
        MOCK_MODE=1
        ;;
      -h|--help)
        usage
        exit 0
        ;;
      *)
        positional+=("$arg")
        ;;
    esac
  done

  case "$subcmd" in
    backup)
      if [[ "${#positional[@]}" -ne 2 ]]; then
        log_err "usage: restore.sh backup <dsn> <out_dir> [--dry-run] [--mock]"
        exit 1
      fi
      cmd_backup "${positional[0]}" "${positional[1]}"
      ;;
    verify)
      if [[ "${#positional[@]}" -ne 1 ]]; then
        log_err "usage: restore.sh verify <backup_dir> [--dry-run] [--mock]"
        exit 1
      fi
      cmd_verify "${positional[0]}"
      ;;
    restore)
      if [[ "${#positional[@]}" -ne 2 ]]; then
        log_err "usage: restore.sh restore <dsn> <backup_dir> [--dry-run] [--mock]"
        exit 1
      fi
      cmd_restore "${positional[0]}" "${positional[1]}"
      ;;
    resume-checkpoint|resume_checkpoint)
      if [[ "${#positional[@]}" -ne 2 ]]; then
        log_err "usage: restore.sh resume-checkpoint <dsn> <backup_dir> [--dry-run] [--mock]"
        exit 1
      fi
      cmd_resume_checkpoint "${positional[0]}" "${positional[1]}"
      ;;
    -h|--help)
      usage
      ;;
    *)
      log_err "unknown subcommand: $subcmd"
      usage >&2
      exit 1
      ;;
  esac
}

main "$@"
