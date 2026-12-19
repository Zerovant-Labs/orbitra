#!/usr/bin/env node
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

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

function checkNoSecrets(text, label, errors) {
  for (const pat of SECRET_PATTERNS) {
    if (pat.test(text)) {
      errors.push(`${label}: matched secret/credential pattern ${pat}`);
    }
  }
  if (/walletconnect|reown|web3modal/i.test(text.replace(/WalletConnect.*excluded|excluded.*WalletConnect/gi, ""))) {
    // Allow explicit SE-R3-01 exclusion notes only.
    if (!/SE-R3-01/.test(text)) {
      errors.push(`${label}: mentions WalletConnect/Reown/QR outside SE-R3-01 exclusion`);
    }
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
  const recordIds = records.map((r) => r?.id);
  const expectedSet = new Set(EXPECTED_IDS);
  const seenIds = new Set();
  for (const id of recordIds) {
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
  const walletsSeen = new Map();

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
    const needsTx = /^L-R3-0[1-8]$/.test(entry.id);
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

    if (entry.id === "L-R3-01") {
      const tl = rec.timelock;
      if (!tl || tl.contract !== "OrbitraVault" || !isNonZeroAddress(tl.contract_address)) {
        errors.push("L-R3-01: timelock must reference non-zero OrbitraVault");
      } else {
        const initMs = Date.parse(tl.initiated_at_utc);
        const finMs = Date.parse(tl.finalized_at_utc);
        const elapsed = Math.floor((finMs - initMs) / 1000);
        if (tl.required_s !== 86400 || !Number.isFinite(initMs) || !Number.isFinite(finMs) || elapsed < 86400 || tl.elapsed_s !== elapsed) {
          errors.push(`L-R3-01: real >=86400s timelock violated (elapsed=${elapsed}, field=${tl.elapsed_s})`);
        }
        const roles = new Set(txRefs.map((t) => t.role));
        if (!roles.has("initiate") || !roles.has("finalize")) {
          errors.push("L-R3-01: requires both initiate and finalize tx_refs");
        }
      }
    }

    if (/^L-R3-0[2-6]$/.test(entry.id)) {
      if (!rec.wallet || !isNonZeroAddress(rec.wallet.address)) {
        errors.push(`${entry.id}: requires non-zero wallet.address`);
      } else {
        walletsSeen.set(entry.id, rec.wallet.provider);
      }
    }

    if (entry.id === "L-R3-07") {
      const checks = Array.isArray(rec.asset_checks) ? rec.asset_checks : [];
      for (const sym of ["USDC", "ORBLZ"]) {
        const c = checks.find((x) => x.symbol === sym);
        if (!c || c.stellar_decimals !== 7 || c.sepolia_decimals !== 6 || c.dust_warning_shown !== true || !isNonZeroAddress(c.stellar_asset_ref) || !isNonZeroAddress(c.sepolia_contract)) {
          errors.push(`L-R3-07: ${sym} must verify 7/6 decimals with dust_warning_shown=true`);
        }
      }
    }

    if (entry.id === "L-R3-08") {
      const checks = Array.isArray(rec.asset_checks) ? rec.asset_checks : [];
      const c = checks.find((x) => x.symbol === "ORBAX");
      if (!c || c.stellar_decimals !== 6 || c.sepolia_decimals !== 6 || c.dust_warning_shown !== false || !isNonZeroAddress(c.stellar_asset_ref) || !isNonZeroAddress(c.sepolia_contract)) {
        errors.push("L-R3-08: ORBAX must verify 6/6 decimals with dust_warning_shown=false");
      }
    }

    if (/^L-R3-(09|10|11|12|13)$/.test(entry.id)) {
      const adv = rec.adversarial;
      if (!adv || adv.state_unchanged !== true) {
        errors.push(`${entry.id}: adversarial.state_unchanged must be true`);
      } else if (entry.id === "L-R3-09" && !adv.http_statuses?.every((s) => s === 401 || s === 403)) {
        errors.push("L-R3-09: replay challenge must return 401 or 403");
      } else if (entry.id === "L-R3-10" && !adv.http_statuses?.every((s) => s === 400 || s === 403)) {
        errors.push("L-R3-10: XDR tamper/wrong signer must return 400 or 403");
      } else if (entry.id === "L-R3-11" && !adv.http_statuses?.every((s) => s === 403 || s === 404)) {
        errors.push("L-R3-11: cross-org access must return 403 or 404");
      } else if (
        entry.id === "L-R3-12" &&
        (JSON.stringify(adv.http_statuses) !== "[502,409]" || !adv.error_codes?.includes("SUBMISSION_UNKNOWN"))
      ) {
        errors.push("L-R3-12: SUBMISSION_UNKNOWN resend block must log [502,409] and SUBMISSION_UNKNOWN");
      } else if (
        entry.id === "L-R3-13" &&
        (!adv.scope_epoch || adv.scope_epoch.discarded !== true || !(adv.scope_epoch.incoming_stale < adv.scope_epoch.active))
      ) {
        errors.push("L-R3-13: stale scopeEpoch must be discarded with incoming_stale < active");
      }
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
    }
  }

  // Wallet matrix checks.
  if (walletsSeen.size === 5) {
    if (walletsSeen.get("L-R3-02") !== "Freighter") errors.push("L-R3-02 must use Freighter");
    if (walletsSeen.get("L-R3-03") !== "xBull") errors.push("L-R3-03 must use xBull");
    if (!["Hana", "Albedo"].includes(walletsSeen.get("L-R3-04"))) {
      errors.push("L-R3-04 must use Hana or Albedo");
    }
    if (walletsSeen.get("L-R3-05") !== "MetaMask") errors.push("L-R3-05 must use MetaMask");
    if (!["Rabby", "CoinbaseWallet"].includes(walletsSeen.get("L-R3-06"))) {
      errors.push("L-R3-06 must use Rabby or CoinbaseWallet");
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

  return {
    ok: errors.length === 0,
    errors,
    summary: { total: records.length, expected: EXPECTED_IDS.length, artifacts: referencedArtifacts.size },
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const rootArg = process.argv[2] ? path.resolve(process.argv[2]) : path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const result = verifyR3EvidenceBundle(rootArg);
  if (!result.ok) {
    console.error(`R3 evidence verification FAILED (${result.errors.length} error(s)):`);
    for (const err of result.errors) {
      console.error(`  - ${err}`);
    }
    process.exit(1);
  }
  console.log(`R3 evidence verification PASSED: ${result.summary.total}/${result.summary.expected} records, ${result.summary.artifacts} artifacts`);
}
