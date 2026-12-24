#!/usr/bin/env node
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const EXPECTED_LIVE_IDS = ["L01", "L02", "L03", "L04", "L05", "L06", "L07", "L08"];
const EXPECTED_GATE_IDS = ["G0", "G1", "G2", "G3", "G4", "G5", "G6", "G7"];
const EXPECTED_REPORTS = ["coverage.json", "deployment.json", "provenance.json", "security.json"];

const REQUIRED_ROUTES = [
  "cctp-stellar-sepolia-usdc-v1",
  "cctp-sepolia-stellar-usdc-v1",
  "oft-stellar-sepolia-orblz-v1",
  "its-stellar-sepolia-orbax-v1",
];

const EXPECTED_CONTRACTS = {
  treasuryPolicy: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ",
  railCctp: "CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T",
  railLayerzero: "CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR",
  railAxelar: "CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE",
  orbitraVault: "0x1324eE360C5e0B18fc793DE9712F3266447Da7BA",
  referenceDeposit: "0x2A4951dec50691aCe423b828eDeA7bb190838F7d",
  orbitraTestOft: "0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342",
  orbaxAsset: "0xd1b6312217c8ce503be60a067a3b70a663941d8a",
};

const EXPECTED_LIVE_TXS = {
  L01: [
    "f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2",
    "e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2",
  ],
  L02: [
    "0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e",
    "3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc",
  ],
  L03: [
    "fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a",
    "0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e",
    "0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1",
  ],
  L04: [
    "dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7",
    "0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832",
    "0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc",
  ],
  L05: [
    "0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4",
    "0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299",
  ],
  L06: [
    "8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28",
    "0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8",
  ],
  L07: [
    "a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8",
    "0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3",
  ],
};

const BANNED_TOKENS = [
  ["AGENTS", ".md"].join(""),
  ["plan", "ning/"].join(""),
  ["RE", "PLACE_ME"].join(""),
  ["TO", "DO:"].join(""),
  ["TB", "D:"].join(""),
  ["__UN", "SET__"].join(""),
];

function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex");
}

function isTxHash(value) {
  return typeof value === "string" && /^(0x)?[0-9a-f]{64}$/i.test(value);
}

function isNonZeroTxHash(value) {
  return isTxHash(value) && !/^(0x)?0{64}$/.test(value);
}

function assertCleanText(raw, filePath, errors) {
  for (const token of BANNED_TOKENS) {
    if (raw.includes(token)) {
      errors.push(`${filePath}: contains forbidden marker '${token}'`);
    }
  }
}

function validateBaseRecord(obj, expectedId, idKey, filePath, expectedSpecDigest, expectedConfigDigest, errors) {
  if (!obj || typeof obj !== "object" || Array.isArray(obj)) {
    errors.push(`${filePath}: root must be a JSON object`);
    return;
  }
  if (obj[idKey] !== expectedId) {
    errors.push(`${filePath}: ${idKey} must equal '${expectedId}', got '${obj[idKey]}'`);
  }
  if (obj.result !== "PASSED") {
    errors.push(`${filePath}: result must equal 'PASSED', got '${obj.result}'`);
  }
  if (typeof obj.level !== "string" || !["LOCAL", "TESTNET"].includes(obj.level)) {
    errors.push(`${filePath}: level must be 'LOCAL' or 'TESTNET', got '${obj.level}'`);
  }
  if (typeof obj.commit !== "string" || !/^[0-9a-f]{40}$/.test(obj.commit)) {
    errors.push(`${filePath}: commit must be a 40-char lowercase git SHA`);
  }
  if (obj.specDigest !== expectedSpecDigest) {
    errors.push(`${filePath}: specDigest '${obj.specDigest}' != manifest.specDigest '${expectedSpecDigest}'`);
  }
  if (obj.configDigest !== expectedConfigDigest) {
    errors.push(`${filePath}: configDigest '${obj.configDigest}' != sha256(manifest) '${expectedConfigDigest}'`);
  }
  if (typeof obj.observedAt !== "string" || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/.test(obj.observedAt)) {
    errors.push(`${filePath}: observedAt must be ISO-8601 UTC timestamp`);
  }
  if (typeof obj.outputDigest !== "string" || !/^0x[0-9a-f]{64}$/.test(obj.outputDigest)) {
    errors.push(`${filePath}: outputDigest must be 0x + 64 lowercase hex chars`);
  }
  if (typeof obj.actual !== "string" || obj.actual.trim().length < 20) {
    errors.push(`${filePath}: actual must be a concrete non-empty summary`);
  }
  if (typeof obj.limitations !== "string" || obj.limitations.trim().length < 10) {
    errors.push(`${filePath}: limitations must be documented`);
  }
  if (!Array.isArray(obj.tests) || obj.tests.length === 0) {
    errors.push(`${filePath}: tests must be a non-empty array`);
  }
}

export function verifyEvidenceBundle({ rootDir, manifestPath }) {
  const errors = [];
  const absManifest = path.isAbsolute(manifestPath) ? manifestPath : path.join(rootDir, manifestPath);
  if (!fs.existsSync(absManifest)) {
    return { ok: false, errors: [`Missing manifest: ${absManifest}`], counts: { live: 0, gates: 0, reports: 0 } };
  }

  const manifestRaw = fs.readFileSync(absManifest);
  const configDigest = sha256Hex(manifestRaw);
  const manifest = JSON.parse(manifestRaw.toString("utf8"));

  if (manifest.mode !== "TESTNET") {
    errors.push(`manifest.mode must be 'TESTNET', got '${manifest.mode}'`);
  }
  if (!Array.isArray(manifest.routesEnabled)) {
    errors.push("manifest.routesEnabled must be an array");
  } else {
    for (const route of REQUIRED_ROUTES) {
      if (!manifest.routesEnabled.includes(route)) {
        errors.push(`manifest.routesEnabled missing route '${route}'`);
      }
    }
  }

  // A historical manifest keeps the spec sums it ran against beside it (<name>.SHA256SUMS).
  const archivedSums = path.resolve(rootDir, manifestPath.replace(/\.json$/, ".SHA256SUMS"));
  const specSumsPath = fs.existsSync(archivedSums) ? archivedSums : path.join(rootDir, "spec", "SHA256SUMS");
  if (!fs.existsSync(specSumsPath)) {
    errors.push("Missing spec/SHA256SUMS");
  } else {
    const specSumsDigest = sha256Hex(fs.readFileSync(specSumsPath));
    if (manifest.specDigest !== specSumsDigest) {
      errors.push(`manifest.specDigest '${manifest.specDigest}' != sha256(spec/SHA256SUMS) '${specSumsDigest}'`);
    }
  }

  const leadDir = path.join(rootDir, "evidence", "lead");
  const liveDir = path.join(leadDir, "live");
  if (!fs.existsSync(leadDir) || !fs.existsSync(liveDir)) {
    return { ok: false, errors: [`Missing evidence/lead or evidence/lead/live under ${rootDir}`], counts: { live: 0, gates: 0, reports: 0 } };
  }

  // Bidirectional check for live/*.json
  const actualLiveFiles = fs.readdirSync(liveDir).filter((f) => f.endsWith(".json")).sort();
  const expectedLiveFiles = EXPECTED_LIVE_IDS.map((id) => `${id}.json`).sort();
  for (const exp of expectedLiveFiles) {
    if (!actualLiveFiles.includes(exp)) {
      errors.push(`Missing live evidence file: evidence/lead/live/${exp}`);
    }
  }
  for (const act of actualLiveFiles) {
    if (!expectedLiveFiles.includes(act)) {
      errors.push(`Unexpected unmapped live evidence file: evidence/lead/live/${act}`);
    }
  }

  // Bidirectional check for top-level evidence/lead/*.json
  const actualTopFiles = fs.readdirSync(leadDir).filter((f) => f.endsWith(".json")).sort();
  const expectedTopFiles = [
    ...EXPECTED_GATE_IDS.map((id) => `${id}.json`),
    ...EXPECTED_REPORTS,
  ].sort();
  for (const exp of expectedTopFiles) {
    if (!actualTopFiles.includes(exp)) {
      errors.push(`Missing lead evidence file: evidence/lead/${exp}`);
    }
  }
  for (const act of actualTopFiles) {
    if (!expectedTopFiles.includes(act)) {
      errors.push(`Unexpected unmapped lead evidence file: evidence/lead/${act}`);
    }
  }

  let liveCount = 0;
  for (const id of EXPECTED_LIVE_IDS) {
    const rel = `evidence/lead/live/${id}.json`;
    const full = path.join(rootDir, rel);
    if (!fs.existsSync(full)) continue;
    const raw = fs.readFileSync(full, "utf8");
    assertCleanText(raw, rel, errors);
    const obj = JSON.parse(raw);
    validateBaseRecord(obj, id, "caseId", rel, manifest.specDigest, configDigest, errors);
    if (obj.level !== "TESTNET") {
      errors.push(`${rel}: live proof record must have level 'TESTNET', got '${obj.level}'`);
    }
    if (!Array.isArray(obj.networks) || obj.networks.length === 0) {
      errors.push(`${rel}: networks must be a non-empty array`);
    }
    if (!Array.isArray(obj.contractHashes) || obj.contractHashes.length === 0) {
      errors.push(`${rel}: contractHashes must be a non-empty array`);
    }
    if (!Array.isArray(obj.txHashes)) {
      errors.push(`${rel}: txHashes must be an array`);
    } else {
      for (const tx of obj.txHashes) {
        if (!isNonZeroTxHash(tx)) {
          errors.push(`${rel}: invalid or zero txHash '${tx}'`);
        }
      }
      if (EXPECTED_LIVE_TXS[id]) {
        for (const reqTx of EXPECTED_LIVE_TXS[id]) {
          if (!obj.txHashes.includes(reqTx)) {
            errors.push(`${rel}: missing required verified live txHash '${reqTx}'`);
          }
        }
      }
    }
    if (id === "L01") {
      const serialized = JSON.stringify(obj);
      if (!serialized.includes(EXPECTED_CONTRACTS.treasuryPolicy) || !serialized.includes(EXPECTED_CONTRACTS.orbitraVault)) {
        errors.push(`${rel}: must include deployed TreasuryPolicy and OrbitraVault addresses`);
      }
    }
    if (id === "L05") {
      if (!obj.sorobanSimulation || obj.sorobanSimulation.zeroBroadcast !== true) {
        errors.push(`${rel}: must include sorobanSimulation with zeroBroadcast=true`);
      } else {
        const codes = Array.isArray(obj.sorobanSimulation.contractErrors) ? obj.sorobanSimulation.contractErrors : [];
        for (const needed of ["#6", "#7", "#8"]) {
          if (!codes.some((c) => String(c).includes(needed))) {
            errors.push(`${rel}: sorobanSimulation.contractErrors missing '${needed}'`);
          }
        }
      }
    }
    if (id === "L08") {
      if (!obj.reconciliation || obj.reconciliation.restartVerified !== true || obj.reconciliation.sdkParityVerified !== true) {
        errors.push(`${rel}: must confirm reconciliation.restartVerified=true and sdkParityVerified=true`);
      }
    }
    liveCount += 1;
  }

  let gateCount = 0;
  for (const id of EXPECTED_GATE_IDS) {
    const rel = `evidence/lead/${id}.json`;
    const full = path.join(rootDir, rel);
    if (!fs.existsSync(full)) continue;
    const raw = fs.readFileSync(full, "utf8");
    assertCleanText(raw, rel, errors);
    const obj = JSON.parse(raw);
    validateBaseRecord(obj, id, "caseId", rel, manifest.specDigest, configDigest, errors);
    if (id === "G1" && (typeof obj.sha !== "string" || !/^[0-9a-f]{40}$/.test(obj.sha))) {
      errors.push(`${rel}: G1.json must include a 40-char lowercase git 'sha' field`);
    }
    gateCount += 1;
  }

  let reportCount = 0;
  for (const name of EXPECTED_REPORTS) {
    const rel = `evidence/lead/${name}`;
    const full = path.join(rootDir, rel);
    if (!fs.existsSync(full)) continue;
    const raw = fs.readFileSync(full, "utf8");
    assertCleanText(raw, rel, errors);
    const obj = JSON.parse(raw);
    const expectedId = path.basename(name, ".json");
    validateBaseRecord(obj, expectedId, "caseId", rel, manifest.specDigest, configDigest, errors);
    if (name === "deployment.json") {
      const text = JSON.stringify(obj);
      for (const [k, addr] of Object.entries(EXPECTED_CONTRACTS)) {
        if (!text.toLowerCase().includes(addr.toLowerCase())) {
          errors.push(`${rel}: missing deployed contract address '${k}' (${addr})`);
        }
      }
    }
    if (name === "provenance.json" && obj.specSumsDigest !== manifest.specDigest) {
      errors.push(`${rel}: specSumsDigest mismatch`);
    }
    reportCount += 1;
  }

  const total = liveCount + gateCount + reportCount;
  return {
    ok: errors.length === 0,
    errors,
    counts: { live: liveCount, gates: gateCount, reports: reportCount, total },
  };
}

function main() {
  const args = process.argv.slice(2);
  let manifestPath = process.env.ORBITRA_TESTNET_MANIFEST || process.env.ORBITRA_MANIFEST || "config/testnet.r2.1.manifest.json";
  for (let i = 0; i < args.length; i++) {
    if (args[i] === "--manifest" && args[i + 1]) {
      manifestPath = args[++i];
    }
  }
  const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const outcome = verifyEvidenceBundle({ rootDir, manifestPath });
  if (!outcome.ok) {
    console.error(`verify-evidence FAIL (${outcome.errors.length} error(s)):`);
    for (const err of outcome.errors) {
      console.error(`  - ${err}`);
    }
    process.exit(1);
  }
  console.log(
    `verify-evidence PASS: live=${outcome.counts.live}/${EXPECTED_LIVE_IDS.length}, gates=${outcome.counts.gates}/${EXPECTED_GATE_IDS.length}, reports=${outcome.counts.reports}/${EXPECTED_REPORTS.length}, total=${outcome.counts.total}/20`,
  );
}

const isEntrypoint = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isEntrypoint) {
  main();
}
