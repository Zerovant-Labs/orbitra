#!/usr/bin/env node
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { verifyMatrix } from "./proof-matrix.mjs";

const EXPECTED_IDS = Array.from({ length: 13 }, (_, i) => `L-R3-${String(i + 1).padStart(2, "0")}`);
const HISTORICAL_IDS = ["L01", "L02", "L03", "L04", "L05", "L06", "L07", "L08"];
const DEADLINE_UTC = Date.parse("2026-12-29T20:00:00Z");

const SECRET_PATTERNS = [
  /(^|[^A-Z2-7])S[A-Z2-7]{55}([^A-Z2-7]|$)/,
  /-----BEGIN ([A-Z ]+ )?PRIVATE KEY-----/,
  /\bBearer\s+[A-Za-z0-9._-]{16,}/i,
  /__Host-orbitra=/i,
  /\b(mnemonic|seed_phrase|private_key)\b/i,
];

function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex");
}

function isRealHash(value, chain) {
  if (typeof value !== "string") return false;
  const okShape =
    chain === "ethereum-sepolia"
      ? /^0x[0-9a-fA-F]{64}$/.test(value)
      : /^[0-9a-fA-F]{64}$/.test(value);
  if (!okShape) return false;
  const stripped = value.replace(/^0x/, "").toLowerCase();
  return !/^([0-9a-f])\1{63}$/.test(stripped);
}

function isNonZeroAddress(value) {
  if (typeof value !== "string" || !value.trim()) return false;
  if (/^0x0{40}$/i.test(value.trim())) return false;
  return !/(REPLACE_ME|__UNSET__|TODO|TBD|<)/i.test(value);
}

function isPositiveBigInt(value) {
  try {
    return typeof value === "string" && /^\d+$/.test(value) && BigInt(value) > 0n;
  } catch {
    return false;
  }
}

function isNonNegativeBigInt(value) {
  try {
    return typeof value === "string" && /^\d+$/.test(value) && BigInt(value) >= 0n;
  } catch {
    return false;
  }
}

const WALLET_PROVIDER_ALIASES = new Map([
  ["freighter", "Varial"],
  ["varial", "Varial"],
]);

export function normalizeWalletProvider(name) {
  if (typeof name !== "string") return "";
  const trimmed = name.trim();
  if (!trimmed) return "";
  return WALLET_PROVIDER_ALIASES.get(trimmed.toLowerCase()) ?? trimmed;
}

function checkNoSecrets(text, label, errors) {
  for (const pat of SECRET_PATTERNS) {
    if (pat.test(text)) {
      errors.push(`${label}: matched secret/credential pattern ${pat}`);
    }
  }
  const stripped = text.replace(/WalletConnect.*(?:excluded|exclusion)|(?:excluded|exclusion).*WalletConnect/gi, "");
  if (/walletconnect|reown|web3modal/i.test(stripped) && !/SE-R3-01/.test(text)) {
    errors.push(`${label}: mentions WalletConnect/Reown/Web3Modal outside SE-R3-01 exclusion`);
  }
}

function checkRouteDecimals(id, checks, expected, errors) {
  const d = checks?.decimal_dust;
  if (!d) {
    errors.push(`${id}: checks.decimal_dust is required`);
    return;
  }
  if (
    checks.rail !== expected.rail ||
    checks.direction !== expected.direction ||
    checks.asset !== expected.asset
  ) {
    errors.push(`${id}: expected rail=${expected.rail} direction=${expected.direction} asset=${expected.asset}`);
  }
  if (
    d.stellar_decimals !== expected.stellarDecimals ||
    d.evm_decimals !== expected.evmDecimals ||
    d.dust_possible !== expected.dustPossible
  ) {
    errors.push(
      `${id}: decimal tuple mismatch (expected ${expected.stellarDecimals}/${expected.evmDecimals} dust=${expected.dustPossible})`
    );
  }
  if (!isPositiveBigInt(d.amount_source_minor) || !isPositiveBigInt(d.amount_dest_minor) || !isNonNegativeBigInt(d.dust_remainder_minor)) {
    errors.push(`${id}: invalid decimal_dust atomic amounts`);
    return;
  }
  const src = BigInt(d.amount_source_minor);
  const dst = BigInt(d.amount_dest_minor);
  const dust = BigInt(d.dust_remainder_minor);
  if (expected.mode === "out_7_to_6") {
    if (dust >= 10n || src !== dst * 10n + dust || d.dust_probe_rejected !== true) {
      errors.push(`${id}: 7->6 outbound conservation or dust_probe_rejected violated`);
    }
  } else if (expected.mode === "in_6_to_7") {
    if (dust !== 0n || dst !== src * 10n || d.dust_probe_verified !== true) {
      errors.push(`${id}: 6->7 inbound conservation or dust_probe_verified violated`);
    }
  } else if (dust !== 0n || src !== dst) {
    errors.push(`${id}: 6->6 exact parity violated`);
  }
}

export function verifyR3EvidenceBundle(repoRoot) {
  const errors = [];
  const leadDir = path.join(repoRoot, "evidence", "lead");
  const r3Dir = path.join(repoRoot, "evidence", "r3");

  // Historical separation: no L-R3-* files inside evidence/lead/.
  if (fs.existsSync(leadDir)) {
    const walkLead = (dir) => {
      for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) walkLead(full);
        else if (/L-R3-/i.test(entry.name)) {
          errors.push(`historical violation: ${path.relative(repoRoot, full)} inside evidence/lead/`);
        }
      }
    };
    walkLead(leadDir);
  }

  const indexPath = path.join(r3Dir, "index.json");
  if (!fs.existsSync(indexPath)) {
    return {
      ok: false,
      errors: [`Missing ${path.relative(repoRoot, indexPath)}`],
      summary: { total: 0, expected: EXPECTED_IDS.length, artifacts: 0 },
    };
  }

  const indexRaw = fs.readFileSync(indexPath, "utf8");
  checkNoSecrets(indexRaw, "evidence/r3/index.json", errors);
  let index;
  try {
    index = JSON.parse(indexRaw);
  } catch (err) {
    return {
      ok: false,
      errors: [`Invalid JSON in evidence/r3/index.json: ${err.message}`],
      summary: { total: 0, expected: EXPECTED_IDS.length, artifacts: 0 },
    };
  }

  if (index.schema_version !== "r3.evidence.index.v1") {
    errors.push(`index.schema_version must be r3.evidence.index.v1, got ${index.schema_version}`);
  }
  if (index.release !== "R3") {
    errors.push(`index.release must be R3, got ${index.release}`);
  }
  const hasSeR301 =
    Array.isArray(index.scope_exceptions) &&
    index.scope_exceptions.some((ex) => ex && ex.code === "SE-R3-01");
  if (!hasSeR301) {
    errors.push("index.scope_exceptions must declare SE-R3-01");
  }

  const records = Array.isArray(index.records) ? index.records : [];
  const expectedSet = new Set(EXPECTED_IDS);
  const seenIds = new Set();
  for (const entry of records) {
    const id = entry?.id;
    if (seenIds.has(id)) errors.push(`Duplicate record id in index.json: ${id}`);
    seenIds.add(id);
    if (HISTORICAL_IDS.includes(id)) {
      errors.push(`Historical R2.1 ID ${id} must not appear in evidence/r3/index.json`);
    }
    if (!expectedSet.has(id)) {
      errors.push(`Unexpected record id in index.json: ${id}`);
    }
  }
  for (const id of EXPECTED_IDS) {
    if (!seenIds.has(id)) errors.push(`Missing required R3 record in index.json: ${id}`);
  }

  const diskJsonFiles = fs
    .readdirSync(r3Dir)
    .filter((f) => /^L-R3-.*\.json$/.test(f))
    .sort();
  const indexedFiles = records
    .map((r) => (typeof r?.file === "string" ? path.posix.basename(r.file) : ""))
    .filter(Boolean)
    .sort();
  for (const f of diskJsonFiles) {
    if (!indexedFiles.includes(f)) errors.push(`Orphaned file on disk not in index.json: evidence/r3/${f}`);
  }
  for (const f of indexedFiles) {
    if (!diskJsonFiles.includes(f)) errors.push(`Indexed file missing on disk: evidence/r3/${f}`);
  }

  const referencedArtifacts = new Set();
  const routeTxHashes = new Set();
  const recordById = new Map();

  for (const entry of records) {
    const abs = path.join(repoRoot, entry.file);
    if (!fs.existsSync(abs)) {
      errors.push(`Missing record file: ${entry.file}`);
      continue;
    }
    const buf = fs.readFileSync(abs);
    const actualSha = sha256Hex(buf);
    if (actualSha !== entry.sha256) {
      errors.push(`${entry.id}: sha256 mismatch (index=${entry.sha256}, disk=${actualSha})`);
    }
    const raw = buf.toString("utf8");
    checkNoSecrets(raw, entry.file, errors);
    let rec;
    try {
      rec = JSON.parse(raw);
    } catch (err) {
      errors.push(`${entry.file}: invalid JSON: ${err.message}`);
      continue;
    }
    recordById.set(entry.id, rec);

    if (rec.schema_version !== "r3.evidence.record.v1") {
      errors.push(`${entry.id}: invalid schema_version ${rec.schema_version}`);
    }
    if (rec.id !== entry.id || rec.release !== "R3" || rec.redacted !== true) {
      errors.push(`${entry.id}: id/release/redacted contract violated`);
    }
    if (entry.status !== "PASS" || rec.status !== "PASS") {
      errors.push(`${entry.id}: status must be PASS (index=${entry.status}, rec=${rec.status})`);
    }
    const execTs = Date.parse(rec.executed_at_utc);
    if (!Number.isFinite(execTs) || execTs > DEADLINE_UTC) {
      errors.push(`${entry.id}: invalid or post-deadline executed_at_utc ${rec.executed_at_utc}`);
    }

    const txRefs = Array.isArray(rec.tx_refs) ? rec.tx_refs : [];
    const needsTx = /^L-R3-0[2-9]$/.test(entry.id);
    if (needsTx && txRefs.length === 0) {
      errors.push(`${entry.id}: requires at least one live tx_ref`);
    }
    for (const tx of txRefs) {
      if (!isRealHash(tx.tx_hash, tx.chain)) {
        errors.push(`${entry.id}: invalid or fabricated tx_hash ${tx.tx_hash}`);
      }
      const expectedPrefix =
        tx.chain === "ethereum-sepolia"
          ? "https://sepolia.etherscan.io/tx/"
          : "https://stellar.expert/explorer/testnet/tx/";
      if (tx.explorer_url !== `${expectedPrefix}${tx.tx_hash}` || tx.confirmed !== true) {
        errors.push(`${entry.id}: invalid explorer_url or unconfirmed tx ${tx.tx_hash}`);
      }
    }

    const c = rec.checks;
    if (entry.id === "L-R3-01") {
      const ok =
        c &&
        [200, 201].includes(c.org_a?.register_status) &&
        [200, 201].includes(c.invite?.accept_status) &&
        c.org_a?.org_id &&
        c.org_b_id &&
        c.org_a.org_id !== c.org_b_id &&
        c.negatives?.cross_org?.actor_org_id === c.org_b_id &&
        c.negatives?.cross_org?.target_org_id === c.org_a.org_id &&
        [403, 404].includes(c.negatives?.cross_org?.http_status) &&
        typeof c.negatives?.cross_org?.error_code === "string" &&
        c.negatives.cross_org.error_code.length > 0 &&
        Number.isInteger(c.negatives?.stale_scope_epoch?.submitted_scopeEpoch) &&
        Number.isInteger(c.negatives?.stale_scope_epoch?.current_scopeEpoch) &&
        c.negatives.stale_scope_epoch.submitted_scopeEpoch < c.negatives.stale_scope_epoch.current_scopeEpoch &&
        c.negatives.stale_scope_epoch.rejected === true;
      if (!ok) errors.push("L-R3-01: register+invite+cross-org+stale scopeEpoch contract violated");
    } else if (entry.id === "L-R3-02") {
      const ok =
        c &&
        c.chain === "stellar-testnet" &&
        c.isolation_mode === "isolated" &&
        isNonZeroAddress(c.contract_address) &&
        isNonZeroAddress(c.other_org_contract_address) &&
        c.contract_address !== c.other_org_contract_address &&
        isNonZeroAddress(c.deployer_address) &&
        isRealHash(c.deploy_tx_hash, "stellar-testnet") &&
        isRealHash(c.fund_tx_hash, "stellar-testnet") &&
        c.deploy_tx_hash !== c.fund_tx_hash &&
        isPositiveBigInt(c.funded_amount_minor) &&
        isPositiveBigInt(c.post_balance_minor) &&
        BigInt(c.post_balance_minor) >= BigInt(c.funded_amount_minor);
      if (!ok) errors.push("L-R3-02: isolated treasury deploy+fund contract violated");
    } else if (entry.id === "L-R3-03") {
      const stages = ["activate", "simulate", "approve", "reserve", "dispatch", "pause", "delegate"];
      const allPass = c?.lifecycle && stages.every((k) => c.lifecycle[k]?.status === "PASS");
      const ok =
        allPass &&
        c.policy_version >= 1 &&
        isNonZeroAddress(c.treasury_address) &&
        isRealHash(c.lifecycle.activate?.tx_hash, "stellar-testnet") &&
        isRealHash(c.lifecycle.dispatch?.tx_hash, "stellar-testnet") &&
        c.pause_blocks_dispatch?.blocked === true &&
        [403, 409, 423].includes(c.pause_blocks_dispatch?.http_status) &&
        c.delegate_action?.delegator_id &&
        c.delegate_action?.delegate_id &&
        c.delegate_action.delegator_id !== c.delegate_action.delegate_id;
      if (!ok) errors.push("L-R3-03: policy lifecycle/pause/delegate contract violated");
    } else if (entry.id === "L-R3-04") {
      checkRouteDecimals(entry.id, c, { rail: "CCTP", direction: "stellar-testnet->ethereum-sepolia", asset: "USDC", stellarDecimals: 7, evmDecimals: 6, dustPossible: true, mode: "out_7_to_6" }, errors);
      if (!isRealHash(c?.source_tx_hash, "stellar-testnet") || !isRealHash(c?.dest_tx_hash, "ethereum-sepolia") || c?.attestation_status !== "COMPLETE" || !isNonZeroAddress(c?.recipient_address)) {
        errors.push("L-R3-04: missing verified CCTP outbound hashes/attestation/recipient");
      } else {
        for (const h of [c.source_tx_hash, c.dest_tx_hash]) {
          if (routeTxHashes.has(h)) errors.push(`L-R3-04: recycled tx hash ${h}`);
          routeTxHashes.add(h);
        }
      }
    } else if (entry.id === "L-R3-05") {
      checkRouteDecimals(entry.id, c, { rail: "CCTP", direction: "ethereum-sepolia->stellar-testnet", asset: "USDC", stellarDecimals: 7, evmDecimals: 6, dustPossible: true, mode: "in_6_to_7" }, errors);
      if (!isRealHash(c?.source_tx_hash, "ethereum-sepolia") || !isRealHash(c?.dest_tx_hash, "stellar-testnet") || c?.attestation_status !== "COMPLETE" || !isNonZeroAddress(c?.recipient_address)) {
        errors.push("L-R3-05: missing verified CCTP inbound hashes/attestation/recipient");
      } else {
        for (const h of [c.source_tx_hash, c.dest_tx_hash]) {
          if (routeTxHashes.has(h)) errors.push(`L-R3-05: recycled tx hash ${h}`);
          routeTxHashes.add(h);
        }
      }
    } else if (entry.id === "L-R3-06") {
      checkRouteDecimals(entry.id, c, { rail: "LZ_OFT", direction: "stellar-testnet->ethereum-sepolia", asset: "ORBLZ", stellarDecimals: 7, evmDecimals: 6, dustPossible: true, mode: "out_7_to_6" }, errors);
      if (!isRealHash(c?.source_tx_hash, "stellar-testnet") || !isRealHash(c?.dest_tx_hash, "ethereum-sepolia") || !isRealHash(c?.lz_guid, "ethereum-sepolia") || c?.src_eid === c?.dst_eid || !isNonZeroAddress(c?.recipient_address)) {
        errors.push("L-R3-06: missing verified LayerZero OFT hashes/guid/eids/recipient");
      } else {
        for (const h of [c.source_tx_hash, c.dest_tx_hash]) {
          if (routeTxHashes.has(h)) errors.push(`L-R3-06: recycled tx hash ${h}`);
          routeTxHashes.add(h);
        }
      }
    } else if (entry.id === "L-R3-07") {
      checkRouteDecimals(entry.id, c, { rail: "AXELAR_ITS", direction: "stellar-testnet->ethereum-sepolia", asset: "ORBAX", stellarDecimals: 6, evmDecimals: 6, dustPossible: false, mode: "exact_6_to_6" }, errors);
      if (!isRealHash(c?.source_tx_hash, "stellar-testnet") || !isRealHash(c?.dest_tx_hash, "ethereum-sepolia") || !isRealHash(c?.its_token_id, "ethereum-sepolia") || !c?.axelar_message_id || !isNonZeroAddress(c?.recipient_address)) {
        errors.push("L-R3-07: missing verified Axelar ITS hashes/tokenId/messageId/recipient");
      } else {
        for (const h of [c.source_tx_hash, c.dest_tx_hash]) {
          if (routeTxHashes.has(h)) errors.push(`L-R3-07: recycled tx hash ${h}`);
          routeTxHashes.add(h);
        }
      }
    } else if (entry.id === "L-R3-08") {
      const failMs = Date.parse(c?.failed_at_utc);
      const recMs = Date.parse(c?.recovered_at_utc);
      const wallElapsed = Math.floor((recMs - failMs) / 1000);
      const blockElapsed = (c?.recovery_block_ts ?? 0) - (c?.failed_block_ts ?? 0);
      const ok =
        c &&
        c.vault_contract === "OrbitraVault" &&
        isNonZeroAddress(c.vault_address) &&
        ["retry", "reclaim"].includes(c.recovery_action) &&
        isRealHash(c.source_tx_hash, "stellar-testnet") &&
        isRealHash(c.failed_dest_tx_hash, "ethereum-sepolia") &&
        isRealHash(c.recovery_tx_hash, "ethereum-sepolia") &&
        c.failed_dest_tx_hash !== c.recovery_tx_hash &&
        c.simulated_time_warp === false &&
        Number.isFinite(failMs) &&
        Number.isFinite(recMs) &&
        recMs <= DEADLINE_UTC &&
        wallElapsed >= 86400 &&
        blockElapsed >= 86400 &&
        c.elapsed_seconds >= 86400 &&
        c.early_reclaim_negative?.reverted === true &&
        c.early_reclaim_negative?.elapsed_seconds < 86400;
      if (!ok) errors.push("L-R3-08: real >=86400s OrbitraVault recovery or early-reclaim negative violated");
    } else if (entry.id === "L-R3-09") {
      const sw = Array.isArray(c?.stellar_wallets) ? c.stellar_wallets : [];
      const ew = Array.isArray(c?.evm_wallets) ? c.evm_wallets : [];
      const sNames = new Set(sw.filter((w) => w?.connect_ok === true && isNonZeroAddress(w?.address) && isRealHash(w?.sign_tx_hash, "stellar-testnet")).map((w) => normalizeWalletProvider(w.provider)));
      const eNames = new Set(ew.filter((w) => w?.connect_ok === true && isNonZeroAddress(w?.address) && isRealHash(w?.sign_tx_hash, "ethereum-sepolia")).map((w) => normalizeWalletProvider(w.provider)));
      const walletsOk =
        sNames.has("Varial") &&
        sNames.has("xBull") &&
        (sNames.has("Hana") || sNames.has("Albedo")) &&
        eNames.has("MetaMask") &&
        (eNames.has("Rabby") || eNames.has("CoinbaseWallet"));
      const neg = c?.negatives;
      const negOk =
        neg?.xdr_tamper?.rejected === true &&
        [400, 403, 409, 422].includes(neg.xdr_tamper.http_status) &&
        neg.xdr_tamper.original_xdr_sha256 !== neg.xdr_tamper.tampered_xdr_sha256 &&
        neg?.replay?.rejected === true &&
        [400, 401, 403, 409].includes(neg.replay.replay_status) &&
        neg?.stale_scope_epoch?.rejected === true &&
        neg.stale_scope_epoch.submitted_scopeEpoch < neg.stale_scope_epoch.current_scopeEpoch;
      if (!walletsOk || !negOk) errors.push("L-R3-09: multi-wallet matrix (3 Stellar + 2 EVM) or wallet negatives violated");
    } else if (entry.id === "L-R3-10") {
      const st = Array.isArray(c?.observed_statuses) ? c.observed_statuses : [];
      const ok =
        c &&
        st.includes(502) &&
        st.includes(409) &&
        st.every((s) => s === 502 || s === 409) &&
        c.ui_state_on_error === "SUBMISSION_UNKNOWN" &&
        c.ui_state_after_reload === "SUBMISSION_UNKNOWN" &&
        ["CONFIRMED", "SETTLED"].includes(c.final_state) &&
        isRealHash(c.reconciled_tx_hash, c.chain) &&
        c.duplicate_tx_count === 0 &&
        c.negatives?.replay_submit?.rejected === true &&
        c.negatives?.replay_submit?.http_status === 409 &&
        c.negatives?.replay_submit?.onchain_tx_count === 1 &&
        c.negatives?.cross_org_reconcile?.rejected === true &&
        [403, 404].includes(c.negatives?.cross_org_reconcile?.http_status);
      if (!ok) errors.push("L-R3-10: SUBMISSION_UNKNOWN [502,409] reload+reconcile contract violated");
    } else if (entry.id === "L-R3-11") {
      const ok =
        c &&
        isPositiveBigInt(c.cap_minor) &&
        isPositiveBigInt(c.planner_proposal?.amount_minor) &&
        BigInt(c.planner_proposal.amount_minor) <= BigInt(c.cap_minor) &&
        c.planner_proposal?.approved_and_executed === true &&
        c.rejects?.over_cap?.rejected === true &&
        BigInt(c.rejects?.over_cap?.attempted_amount_minor || "0") > BigInt(c.cap_minor) &&
        c.rejects?.stale?.rejected === true &&
        c.rejects?.revoked?.rejected === true;
      if (!ok) errors.push("L-R3-11: bounded agent grant/planner/rejects contract violated");
    } else if (entry.id === "L-R3-12") {
      const ok =
        c &&
        Date.parse(c.api_restart?.up_at) > Date.parse(c.api_restart?.down_at) &&
        c.api_restart?.health_status === 200 &&
        c.api_restart?.in_flight_preserved === true &&
        c.indexer_restart?.checkpoint_after >= c.indexer_restart?.checkpoint_before &&
        c.indexer_restart?.gap_count === 0 &&
        c.indexer_restart?.caught_up === true &&
        c.pg_backup_restore?.restored_db_distinct === true &&
        /^[0-9a-f]{64}$/i.test(c.pg_backup_restore?.backup_sha256 || "") &&
        c.pg_backup_restore?.row_count_before > 0 &&
        c.pg_backup_restore?.row_count_after === c.pg_backup_restore?.row_count_before &&
        c.pg_backup_restore?.ledger_hash_match === true &&
        Array.isArray(c.sdk_parity?.endpoints_tested) &&
        c.sdk_parity.endpoints_tested.length >= 3 &&
        c.sdk_parity.mismatches === 0 &&
        c.sdk_parity.parity_pass === true &&
        c.exports?.csv?.row_count > 0 &&
        c.exports?.json?.row_count > 0;
      if (!ok) errors.push("L-R3-12: restart/PG backup-restore/SDK parity/exports contract violated");
    } else if (entry.id === "L-R3-13") {
      const ok =
        c &&
        typeof c.url_https === "string" &&
        c.url_https.startsWith("https://") &&
        c.tls_valid === true &&
        c.clean_profile === true &&
        c.console_errors === 0 &&
        c.page_errors === 0 &&
        c.mixed_content_count === 0 &&
        c.desktop?.viewport?.w >= 1280 &&
        c.mobile?.viewport?.w <= 430 &&
        c.mobile?.horizontal_overflow === false &&
        Array.isArray(c.desktop?.flow_steps_completed) &&
        c.desktop.flow_steps_completed.length >= 4 &&
        Array.isArray(c.mobile?.flow_steps_completed) &&
        c.mobile.flow_steps_completed.length >= 4 &&
        Boolean(c.desktop?.screenshot_artifact_path) &&
        Boolean(c.mobile?.screenshot_artifact_path) &&
        c.desktop.screenshot_artifact_path !== c.mobile.screenshot_artifact_path;
      if (!ok) errors.push("L-R3-13: clean-browser HTTPS desktop+mobile contract violated");
    }

    for (const art of Array.isArray(rec.artifacts) ? rec.artifacts : []) {
      referencedArtifacts.add(art.path);
      const artAbs = path.join(repoRoot, art.path);
      if (!fs.existsSync(artAbs)) {
        errors.push(`${entry.id}: missing artifact ${art.path}`);
        continue;
      }
      const artBuf = fs.readFileSync(artAbs);
      if (sha256Hex(artBuf) !== art.sha256) {
        errors.push(`${entry.id}: artifact sha256 mismatch for ${art.path}`);
      }
      if (/\.(json|log|txt|csv|md)$/i.test(art.path)) {
        checkNoSecrets(artBuf.toString("utf8"), art.path, errors);
      }
    }
  }

  // Bidirectional artifact check.
  const artifactsDir = path.join(r3Dir, "artifacts");
  if (fs.existsSync(artifactsDir)) {
    for (const f of fs.readdirSync(artifactsDir)) {
      const rel = `evidence/r3/artifacts/${f}`;
      if (!referencedArtifacts.has(rel)) {
        errors.push(`Unreferenced artifact file on disk: ${rel}`);
      }
    }
  }

  // Confirm L-R3-12 export files and L-R3-13 screenshots are actually registered in artifacts[].
  const r12 = recordById.get("L-R3-12")?.checks;
  if (r12?.exports) {
    for (const p of [r12.exports.csv?.artifact_path, r12.exports.json?.artifact_path]) {
      if (p && !referencedArtifacts.has(p)) {
        errors.push(`L-R3-12: export artifact not registered in artifacts[]: ${p}`);
      }
    }
  }
  const r13 = recordById.get("L-R3-13")?.checks;
  if (r13) {
    for (const p of [r13.desktop?.screenshot_artifact_path, r13.mobile?.screenshot_artifact_path]) {
      if (p && !referencedArtifacts.has(p)) {
        errors.push(`L-R3-13: screenshot artifact not registered in artifacts[]: ${p}`);
      }
    }
  }

  return {
    ok: errors.length === 0,
    errors,
    summary: { total: records.length, expected: EXPECTED_IDS.length, artifacts: referencedArtifacts.size },
  };
}

const HORIZON_URL = "https://horizon-testnet.stellar.org";
const SEPOLIA_RPC_URL = "https://ethereum-sepolia-rpc.publicnode.com";

// What a record claims about each transaction, beyond its existence.
function claimsOf(rec) {
  const claims = [];
  const claim = (hash, want) => typeof hash === "string" && claims.push({ hash, ...want });
  const c = rec.checks ?? {};
  for (const w of [...(c.stellar_wallets ?? []), ...(c.evm_wallets ?? [])]) claim(w.sign_tx_hash, { sender: w.address });
  claim(c.deploy_tx_hash, { sender: c.deployer_address });
  claim(c.fund_tx_hash, { amount: c.funded_amount_minor, recipient: c.contract_address });
  for (const stage of ["activate", "dispatch"]) claim(c.lifecycle?.[stage]?.tx_hash, { contract: c.treasury_address });
  if (c.vault_address) {
    for (const h of [c.failed_dest_tx_hash, c.recovery_tx_hash]) claim(h, { contract: c.vault_address });
  }
  if (c.decimal_dust) {
    claim(c.source_tx_hash, { amount: c.decimal_dust.amount_source_minor, asset: c.asset });
    claim(c.dest_tx_hash, { amount: c.decimal_dust.amount_dest_minor, recipient: c.recipient_address, asset: c.asset });
  }
  return claims;
}

// Horizon renders a contract call's target as a base64 ScVal: SCV_ADDRESS, contract type, 32-byte id.
function contractScVal(strkey) {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
  const bits = [...strkey].map((ch) => alphabet.indexOf(ch).toString(2).padStart(5, "0")).join("");
  const id = Buffer.from(bits.slice(8, 8 + 256).match(/.{8}/g).map((b) => parseInt(b, 2)));
  return Buffer.concat([Buffer.from([0, 0, 0, 18, 0, 0, 0, 1]), id]).toString("base64");
}

const ERC20_TRANSFER = "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef";
const lower = (v) => String(v).toLowerCase();

// A record's own `confirmed: true` is a claim. Every *tx_hash it names is looked up on the public testnets,
// and its sender, called contract, amount and recipient are matched where the record states them.
// shortcut: token contract identity and contract-creation ids are not matched; records do not name the token.
export async function verifyR3TransactionsOnChain(repoRoot, fetchImpl = fetch) {
  const sepoliaUrl = process.env.ORBITRA_SEPOLIA_RPC_URL || SEPOLIA_RPC_URL;
  const wanted = new Map(); // hash -> { id, mayFail }
  const collect = (node, id) => {
    for (const [key, value] of Object.entries(node ?? {})) {
      if (value && typeof value === "object") collect(value, id);
      else if (key.endsWith("tx_hash") && typeof value === "string") {
        const mayFail = key.startsWith("failed_") && (wanted.get(value)?.mayFail ?? true);
        wanted.set(value, { id, mayFail });
      }
    }
  };
  const index = JSON.parse(fs.readFileSync(path.join(repoRoot, "evidence/r3/index.json"), "utf8"));
  const claims = [];
  for (const entry of index.records) {
    const rec = JSON.parse(fs.readFileSync(path.join(repoRoot, entry.file), "utf8"));
    collect(rec, entry.id);
    claims.push(...claimsOf(rec).map((c) => ({ ...c, id: entry.id })));
  }

  const getJson = async (url, init) => {
    const res = await fetchImpl(url, { ...init, signal: AbortSignal.timeout(15000) });
    if (res.status === 404) return null;
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return res.json();
  };
  const rpc = async (method, params) => {
    const body = await getJson(sepoliaUrl, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
    });
    if (!body || body.error) throw new Error(body?.error?.message ?? "no RPC response");
    return body.result;
  };

  const errors = [];
  const unchecked = [];
  const found = new Map(); // hash -> chain data of each successful transaction
  let sepoliaChecked = false;
  for (const [hash, { id, mayFail }] of wanted) {
    try {
      let succeeded = null;
      if (hash.startsWith("0x")) {
        if (!sepoliaChecked) {
          if ((await rpc("eth_chainId", [])) !== "0xaa36a7") throw new Error("RPC is not Sepolia");
          sepoliaChecked = true;
        }
        const receipt = await rpc("eth_getTransactionReceipt", [hash]);
        if (receipt) {
          succeeded = receipt.status === "0x1";
          if (succeeded || mayFail) found.set(hash, receipt);
        }
      } else {
        const tx = await getJson(`${HORIZON_URL}/transactions/${hash}`);
        if (tx) {
          succeeded = tx.successful === true;
          if (succeeded || mayFail) found.set(hash, tx);
        }
      }
      if (succeeded === null) errors.push(`${id}: transaction not found on testnet: ${hash}`);
      else if (!succeeded && !mayFail) errors.push(`${id}: transaction failed on testnet: ${hash}`);
    } catch (err) {
      errors.push(`${id}: could not check ${hash} on testnet: ${err.message}`);
    }
  }

  for (const { id, hash, sender, contract, amount, recipient, asset } of claims) {
    const tx = found.get(hash);
    if (!tx) continue; // missing or failed: reported above
    const evm = hash.startsWith("0x");
    const mismatch = (what) => errors.push(`${id}: ${what} does not match the record: ${hash}`);
    try {
      if (sender && lower(evm ? tx.from : tx.source_account) !== lower(sender)) mismatch("sender");
      if (evm) {
        if (contract && lower(tx.to) !== lower(contract)) mismatch("destination contract");
        if (amount === undefined) continue;
        const moved = (tx.logs ?? []).some(
          (log) =>
            log.topics?.[0] === ERC20_TRANSFER &&
            BigInt(log.data) === BigInt(amount) &&
            (!recipient || lower(log.topics[2]?.slice(-40)) === lower(recipient).slice(2))
        );
        if (!moved) mismatch("transferred amount or recipient");
      } else if (contract || amount !== undefined) {
        const ops = (await getJson(`${HORIZON_URL}/transactions/${hash}/operations`))?._embedded?.records ?? [];
        if (contract && !ops.some((op) => op.parameters?.[0]?.value === contractScVal(contract))) {
          mismatch("destination contract");
        }
        if (amount === undefined) continue;
        const changes = ops.flatMap((op) => op.asset_balance_changes ?? []);
        // Horizon reports balance changes for Stellar assets only; the ORBAX ITS token is not one.
        if (changes.length === 0 && asset === "ORBAX") unchecked.push(`${id}: amount not visible on Horizon: ${hash}`);
        else if (
          !changes.some(
            (ch) => BigInt(ch.amount.replace(".", "")) === BigInt(amount) && (!recipient || ch.to === recipient)
          )
        ) {
          mismatch("transferred amount or recipient");
        }
      }
    } catch (err) {
      errors.push(`${id}: could not check claims of ${hash}: ${err.message}`);
    }
  }
  return { ok: errors.length === 0, errors, unchecked, checked: wanted.size };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const offline = args.includes("--offline");
  const dir = args.find((a) => !a.startsWith("--"));
  const rootArg = dir ? path.resolve(dir) : path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const result = verifyR3EvidenceBundle(rootArg);
  if (!result.ok) {
    console.error(`R3 evidence verification FAILED (${result.errors.length} error(s)):`);
    for (const err of result.errors) {
      console.error(`  - ${err}`);
    }
    process.exit(1);
  }
  const matrixFile = path.join(rootArg, "evidence/proof-matrix.json");
  if (fs.existsSync(matrixFile)) {
    const m = verifyMatrix(rootArg, JSON.parse(fs.readFileSync(matrixFile, "utf8")));
    if (!m.ok) {
      console.error("proof matrix verification FAILED:");
      for (const f of m.failures) console.error(`  - ${f.component}: ${f.reason} -> ${f.action}`);
      process.exit(1);
    }
  }
  let chainNote = "OFFLINE: transactions NOT checked on chain";
  if (!offline) {
    const onChain = await verifyR3TransactionsOnChain(rootArg);
    if (!onChain.ok) {
      console.error(`R3 on-chain verification FAILED (${onChain.errors.length} error(s)):`);
      for (const err of onChain.errors) console.error(`  - ${err}`);
      process.exit(1);
    }
    for (const note of onChain.unchecked) console.warn(`  ! NOT checked: ${note}`);
    chainNote = `${onChain.checked} transactions checked on testnet, ${onChain.unchecked.length} claim(s) not checkable`;
  }
  console.log(`R3 evidence verification PASSED: ${result.summary.total}/${result.summary.expected} records, ${result.summary.artifacts} artifacts; ${chainNote}`);
}
