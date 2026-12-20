#!/usr/bin/env node
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const REC_SCHEMA = "r3.evidence.record.v1";
const IDX_SCHEMA = "r3.evidence.index.v1";
const ID_RE = /^L-R3-(0[1-9]|1[0-3])$/;
const STATUS_RE = /^(PENDING|PASS|FAIL)$/;
const STELLAR_RE = /^[0-9a-fA-F]{64}$/;
const SEPOLIA_RE = /^0x[0-9a-fA-F]{64}$/;
const REPEAT_RE = /^([0-9a-f])\1{63}$/i;
const LEAD_RE = /(?:^|[\\/=])evidence[\\/]lead(?:[\\/]|$)/i;
const WC_QR_RE = /(?:wallet[-_ ]?connect|web3modal|reown|\bwc:|@walletconnect|\bqr(?:[-_ ]?(?:code|provider|modal|connect|pair|pairing|uri|wallet|session|login))?\b)/i;
const SECRET_RES = [/(^|[^A-Z2-7])S[A-Z2-7]{55}([^A-Z2-7]|$)/, /-----BEGIN ([A-Z ]+ )?PRIVATE KEY-----/, /\bBearer\s+[A-Za-z0-9._-]{16,}/i, /__Host-orbitra=/i];
const FLAGS = new Set(["id", "status", "category", "operator", "provider", "chain", "wallet", "stellar-tx", "sepolia-tx", "role", "executed-at", "root", "redacted", "notes"]);

const fail = (m) => { throw new Error(m); };
const inDir = (p, base) => { const r = path.relative(base, p); return r === "" || (!r.startsWith("..") && !path.isAbsolute(r)); };
const checkTx = (h, chain) => {
  const ok = chain === "ethereum-sepolia" ? SEPOLIA_RE.test(h) : STELLAR_RE.test(h);
  if (!ok || REPEAT_RE.test(h.replace(/^0x/, ""))) fail(`Invalid or dummy tx hash for ${chain}: ${h}`);
};
const checkSafe = (val) => {
  if (typeof val === "string") {
    for (const re of SECRET_RES) if (re.test(val)) fail("Secret pattern rejected");
    if (WC_QR_RE.test(val)) fail("WalletConnect/QR string rejected under SE-R3-01");
  } else if (Array.isArray(val)) val.forEach(checkSafe);
  else if (val && typeof val === "object") Object.values(val).forEach(checkSafe);
};

const parseArgs = (argv) => {
  const o = {};
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (LEAD_RE.test(a)) fail("Refusing to touch evidence/lead/");
    if (!a.startsWith("--")) fail(`Unexpected argument: ${a}`);
    const eq = a.indexOf("=");
    const k = eq >= 0 ? a.slice(2, eq) : a.slice(2);
    if (!FLAGS.has(k)) fail(`Unknown flag: --${k}`);
    const v = eq >= 0 ? a.slice(eq + 1) : argv[++i];
    if (v === undefined || (eq < 0 && v.startsWith("--"))) fail(`Missing value for --${k}`);
    if (LEAD_RE.test(v)) fail("Refusing to touch evidence/lead/");
    o[k] = v;
  }
  return o;
};

const main = () => {
  const o = parseArgs(process.argv.slice(2));
  if (!ID_RE.test(o.id || "")) fail("--id must be L-R3-01..L-R3-13");
  if (!STATUS_RE.test(o.status || "")) fail("--status must be PENDING|PASS|FAIL");
  if (!o.category?.trim() || !o.operator?.trim()) fail("--category and --operator are required");

  const root = path.resolve(o.root || process.cwd());
  const r3Dir = path.join(root, "evidence", "r3");
  const leadDir = path.join(root, "evidence", "lead");
  if (inDir(r3Dir, leadDir)) fail("Refusing to touch evidence/lead/");
  fs.mkdirSync(r3Dir, { recursive: true });

  const recPath = path.join(r3Dir, `${o.id}.json`);
  const prev = fs.existsSync(recPath) ? JSON.parse(fs.readFileSync(recPath, "utf8")) : {};
  const txRefs = Array.isArray(prev.tx_refs) ? [...prev.tx_refs] : [];
  if (o["stellar-tx"]) {
    checkTx(o["stellar-tx"], "stellar-testnet");
    txRefs.push({
      role: o.role || "primary",
      chain: "stellar-testnet",
      tx_hash: o["stellar-tx"],
      explorer_url: `https://stellar.expert/explorer/testnet/tx/${o["stellar-tx"]}`,
      confirmed: o.status === "PASS",
    });
  }
  if (o["sepolia-tx"]) {
    checkTx(o["sepolia-tx"], "ethereum-sepolia");
    txRefs.push({
      role: o.role || "primary",
      chain: "ethereum-sepolia",
      tx_hash: o["sepolia-tx"],
      explorer_url: `https://sepolia.etherscan.io/tx/${o["sepolia-tx"]}`,
      confirmed: o.status === "PASS",
    });
  }

  const executedAt = o["executed-at"] || new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
  if (Number.isNaN(Date.parse(executedAt))) fail("Invalid --executed-at timestamp");

  const rec = {
    schema_version: REC_SCHEMA,
    id: o.id,
    release: "R3",
    category: o.category.trim(),
    status: o.status,
    executed_at_utc: executedAt,
    operator: o.operator.trim(),
    scope_exceptions: ["SE-R3-01"],
    wallet: o.wallet || o.provider
      ? { chain: o.chain || "none", provider: o.provider || "none", address: o.wallet || null }
      : prev.wallet || { chain: "none", provider: "none", address: null },
    tx_refs: txRefs,
    timelock: prev.timelock ?? null,
    asset_checks: prev.asset_checks ?? null,
    adversarial: prev.adversarial ?? null,
    checks: prev.checks ?? null,
    artifacts: Array.isArray(prev.artifacts) ? prev.artifacts : [],
    notes: o.notes ?? prev.notes ?? null,
    redacted: o.redacted !== "false",
  };
  checkSafe(rec);
  fs.writeFileSync(recPath, `${JSON.stringify(rec, null, 2)}\n`, "utf8");

  const records = fs.readdirSync(r3Dir)
    .filter((f) => /^L-R3-\d{2}\.json$/.test(f))
    .sort()
    .map((f) => {
      const buf = fs.readFileSync(path.join(r3Dir, f));
      const parsed = JSON.parse(buf.toString("utf8"));
      return {
        id: parsed.id,
        file: `evidence/r3/${f}`,
        sha256: crypto.createHash("sha256").update(buf).digest("hex"),
        status: parsed.status,
      };
    });

  const idxPath = path.join(r3Dir, "index.json");
  const idx = {
    schema_version: IDX_SCHEMA,
    release: "R3",
    deadline_utc: "2026-12-29T20:00:00Z",
    historical_archive: {
      dir: "evidence/lead",
      ids: ["L01", "L02", "L03", "L04", "L05", "L06", "L07", "L08"],
      immutable: true,
    },
    scope_exceptions: [{ code: "SE-R3-01", excluded: ["WalletConnect", "QR"], approved_by: "owner" }],
    records,
  };
  fs.writeFileSync(idxPath, `${JSON.stringify(idx, null, 2)}\n`, "utf8");
  console.log(JSON.stringify({ recorded: rec.id, status: rec.status, index_records: records.length }));
};

try { main(); } catch (err) { console.error(`ERROR: ${err.message}`); process.exit(1); }
