import test from "node:test";
import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { verifyR3EvidenceBundle } from "../../scripts/verify-evidence-r3.mjs";

function sha(text) {
  return crypto.createHash("sha256").update(text).digest("hex");
}

function makeTempBundle() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "orbitra-r3-ev-"));
  const r3 = path.join(root, "evidence", "r3");
  const artDir = path.join(r3, "artifacts");
  fs.mkdirSync(artDir, { recursive: true });
  fs.mkdirSync(path.join(root, "evidence", "lead"), { recursive: true });

  const logContent = "redacted live check ok\n";
  const logSha = sha(logContent);
  fs.writeFileSync(path.join(artDir, "check.log"), logContent);

  const walletMap = {
    "L-R3-02": ["stellar-testnet", "Freighter", "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF"],
    "L-R3-03": ["stellar-testnet", "xBull", "GBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBLJ4"],
    "L-R3-04": ["stellar-testnet", "Albedo", "GCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCF7M"],
    "L-R3-05": ["ethereum-sepolia", "MetaMask", "0x1111111111111111111111111111111111111111"],
    "L-R3-06": ["ethereum-sepolia", "Rabby", "0x2222222222222222222222222222222222222222"],
  };

  const records = [];
  for (let i = 1; i <= 13; i++) {
    const id = `L-R3-${String(i).padStart(2, "0")}`;
    const hexByte = i.toString(16).padStart(2, "0");
    const stHash = `${hexByte}a1`.repeat(16);
    const evHash = `0x${`${hexByte}b2`.repeat(16)}`;
    const rec = {
      schema_version: "r3.evidence.record.v1",
      id,
      release: "R3",
      category:
        i === 1 ? "timelock" : i <= 4 ? "wallet_xlm" : i <= 6 ? "wallet_evm" : i <= 8 ? "decimals" : "adversarial",
      status: "PASS",
      executed_at_utc: "2026-12-21T16:00:00Z",
      operator: "zerovant-tester",
      scope_exceptions: ["SE-R3-01"],
      wallet: walletMap[id]
        ? { chain: walletMap[id][0], provider: walletMap[id][1], address: walletMap[id][2] }
        : { chain: "none", provider: "none", address: null },
      tx_refs:
        i === 1
          ? [
              { role: "initiate", chain: "ethereum-sepolia", tx_hash: evHash, explorer_url: `https://sepolia.etherscan.io/tx/${evHash}`, confirmed: true },
              { role: "finalize", chain: "ethereum-sepolia", tx_hash: `0x${"cd".repeat(32)}`, explorer_url: `https://sepolia.etherscan.io/tx/0x${"cd".repeat(32)}`, confirmed: true },
            ]
          : i <= 4
          ? [{ role: "primary", chain: "stellar-testnet", tx_hash: stHash, explorer_url: `https://stellar.expert/explorer/testnet/tx/${stHash}`, confirmed: true }]
          : i <= 8
          ? [{ role: "primary", chain: "ethereum-sepolia", tx_hash: evHash, explorer_url: `https://sepolia.etherscan.io/tx/${evHash}`, confirmed: true }]
          : [],
      timelock:
        i === 1
          ? {
              contract: "OrbitraVault",
              contract_address: "0x1324eE360C5e0B18fc793DE9712F3266447Da7BA",
              required_s: 86400,
              initiated_at_utc: "2026-12-20T15:00:00Z",
              finalized_at_utc: "2026-12-21T15:05:00Z",
              elapsed_s: 86700,
            }
          : null,
      asset_checks:
        i === 7
          ? [
              { symbol: "USDC", stellar_asset_ref: "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5", sepolia_contract: "0x1c7d4b196cb0c7b01d743fbc6116a902379c7238", stellar_decimals: 7, sepolia_decimals: 6, dust_warning_shown: true },
              { symbol: "ORBLZ", stellar_asset_ref: "CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO", sepolia_contract: "0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342", stellar_decimals: 7, sepolia_decimals: 6, dust_warning_shown: true },
            ]
          : i === 8
          ? [
              { symbol: "ORBAX", stellar_asset_ref: "CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4", sepolia_contract: "0xd1b6312217c8ce503be60a067a3b70a663941d8a", stellar_decimals: 6, sepolia_decimals: 6, dust_warning_shown: false },
            ]
          : null,
      adversarial:
        i >= 9
          ? {
              vector: ["replay_challenge", "xdr_tamper", "cross_org", "submission_unknown_resend", "stale_scope_epoch"][i - 9],
              http_statuses: i === 9 ? [401] : i === 10 ? [403] : i === 11 ? [403] : i === 12 ? [502, 409] : [200],
              expected_statuses: i === 9 ? [401] : i === 10 ? [403] : i === 11 ? [403] : i === 12 ? [502, 409] : [200],
              error_codes: i === 12 ? ["SUBMISSION_UNKNOWN"] : [],
              scope_epoch: i === 13 ? { active: 5, incoming_stale: 4, discarded: true } : null,
              state_unchanged: true,
            }
          : null,
      artifacts: i === 1 ? [{ path: "evidence/r3/artifacts/check.log", sha256: logSha }] : [],
      redacted: true,
    };
    const raw = JSON.stringify(rec, null, 2);
    const fname = `${id}.json`;
    fs.writeFileSync(path.join(r3, fname), raw);
    records.push({ id, file: `evidence/r3/${fname}`, sha256: sha(raw), status: "PASS" });
  }

  fs.writeFileSync(
    path.join(r3, "index.json"),
    JSON.stringify(
      {
        schema_version: "r3.evidence.index.v1",
        release: "R3",
        deadline_utc: "2026-12-29T20:00:00Z",
        historical_archive: { dir: "evidence/lead", ids: ["L01", "L02", "L03", "L04", "L05", "L06", "L07", "L08"], immutable: true },
        scope_exceptions: [{ code: "SE-R3-01", excluded: ["WalletConnect", "QR"], approved_by: "owner" }],
        records,
      },
      null,
      2
    )
  );
  return root;
}

test("verifyR3EvidenceBundle passes valid synthetic 13-record bundle and fails closed on every violation", () => {
  const root = makeTempBundle();
  try {
    const ok = verifyR3EvidenceBundle(root);
    assert.equal(ok.ok, true, ok.errors.join("; "));
    assert.equal(ok.summary.total, 13);

    // 1. Short timelock fails.
    const r1Path = path.join(root, "evidence", "r3", "L-R3-01.json");
    const r1 = JSON.parse(fs.readFileSync(r1Path, "utf8"));
    r1.timelock.elapsed_s = 100;
    const r1Bad = JSON.stringify(r1);
    fs.writeFileSync(r1Path, r1Bad);
    const idxPath = path.join(root, "evidence", "r3", "index.json");
    const idx = JSON.parse(fs.readFileSync(idxPath, "utf8"));
    idx.records[0].sha256 = sha(r1Bad);
    fs.writeFileSync(idxPath, JSON.stringify(idx));
    assert.equal(verifyR3EvidenceBundle(root).ok, false);

    // 2. Orphan file in evidence/lead/ fails.
    fs.writeFileSync(path.join(root, "evidence", "lead", "L-R3-99.json"), "{}");
    const resLead = verifyR3EvidenceBundle(root);
    assert.ok(resLead.errors.some((e) => e.includes("historical violation")));

    // 3. Unreferenced artifact fails.
    fs.writeFileSync(path.join(root, "evidence", "r3", "artifacts", "stray.log"), "x");
    const resArt = verifyR3EvidenceBundle(root);
    assert.ok(resArt.errors.some((e) => e.includes("Unreferenced artifact")));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
