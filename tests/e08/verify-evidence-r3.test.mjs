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

const G1 = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const G2 = "GBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBLJ4";
const G3 = "GCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCF7M";
const C1 = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
const C2 = "CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4";
const E1 = "0x1111111111111111111111111111111111111111";
const E2 = "0x2222222222222222222222222222222222222222";
const VAULT = "0x1324eE360C5e0B18fc793DE9712F3266447Da7BA";

function stH(b) { return `${b}a1`.repeat(16); }
function evH(b) { return `0x${`${b}b2`.repeat(16)}`; }

function makeTempBundle() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "orbitra-r3-ev-"));
  const r3 = path.join(root, "evidence", "r3");
  const artDir = path.join(r3, "artifacts");
  fs.mkdirSync(artDir, { recursive: true });
  fs.mkdirSync(path.join(root, "evidence", "lead"), { recursive: true });

  const files = {
    "export.csv": "id,amount\n1,1000000\n",
    "export.json": '{"rows":[{"id":1,"amount":"1000000"}]}\n',
    "desktop.png": "PNG_DESKTOP",
    "mobile.png": "PNG_MOBILE",
  };
  const artMeta = {};
  for (const [name, content] of Object.entries(files)) {
    fs.writeFileSync(path.join(artDir, name), content);
    artMeta[name] = { path: `evidence/r3/artifacts/${name}`, sha256: sha(content) };
  }

  const checksById = {
    "L-R3-01": {
      org_a: { org_id: "org-a", owner_id: "u1", register_status: 201 },
      org_b_id: "org-b",
      invite: { invite_id: "inv-1", invitee_id: "u2", role: "OPERATOR", accept_status: 200 },
      negatives: {
        cross_org: { actor_org_id: "org-b", target_org_id: "org-a", endpoint: "/api/v1/treasuries/t1", http_status: 403, error_code: "FORBIDDEN" },
        stale_scope_epoch: { submitted_scopeEpoch: 4, current_scopeEpoch: 5, http_status: 409, rejected: true },
      },
    },
    "L-R3-02": {
      chain: "stellar-testnet",
      isolation_mode: "isolated",
      contract_address: C1,
      other_org_contract_address: C2,
      deployer_address: G1,
      deploy_tx_hash: stH("02"),
      fund_tx_hash: stH("22"),
      funded_amount_minor: "10000000",
      post_balance_minor: "10000000",
    },
    "L-R3-03": {
      policy_version: 1,
      treasury_address: C1,
      lifecycle: {
        activate: { status: "PASS", tx_hash: stH("03") },
        simulate: { status: "PASS" },
        approve: { status: "PASS" },
        reserve: { status: "PASS" },
        dispatch: { status: "PASS", tx_hash: stH("33") },
        pause: { status: "PASS" },
        delegate: { status: "PASS" },
      },
      pause_blocks_dispatch: { blocked: true, http_status: 409 },
      delegate_action: { delegator_id: "u1", delegate_id: "agent-1", scope: "cctp-out" },
    },
    "L-R3-04": {
      rail: "CCTP",
      direction: "stellar-testnet->ethereum-sepolia",
      asset: "USDC",
      source_tx_hash: stH("04"),
      dest_tx_hash: evH("04"),
      attestation_status: "COMPLETE",
      recipient_address: E1,
      decimal_dust: {
        stellar_decimals: 7,
        evm_decimals: 6,
        dust_possible: true,
        amount_source_minor: "10000005",
        amount_dest_minor: "1000000",
        dust_remainder_minor: "5",
        dust_probe_rejected: true,
      },
    },
    "L-R3-05": {
      rail: "CCTP",
      direction: "ethereum-sepolia->stellar-testnet",
      asset: "USDC",
      source_tx_hash: evH("05"),
      dest_tx_hash: stH("05"),
      attestation_status: "COMPLETE",
      recipient_address: G1,
      decimal_dust: {
        stellar_decimals: 7,
        evm_decimals: 6,
        dust_possible: true,
        amount_source_minor: "1000000",
        amount_dest_minor: "10000000",
        dust_remainder_minor: "0",
        dust_probe_verified: true,
      },
    },
    "L-R3-06": {
      rail: "LZ_OFT",
      direction: "stellar-testnet->ethereum-sepolia",
      asset: "ORBLZ",
      source_tx_hash: stH("06"),
      dest_tx_hash: evH("06"),
      lz_guid: evH("66"),
      src_eid: 40217,
      dst_eid: 40161,
      recipient_address: E1,
      decimal_dust: {
        stellar_decimals: 7,
        evm_decimals: 6,
        dust_possible: true,
        amount_source_minor: "20000000",
        amount_dest_minor: "2000000",
        dust_remainder_minor: "0",
        dust_probe_rejected: true,
      },
    },
    "L-R3-07": {
      rail: "AXELAR_ITS",
      direction: "stellar-testnet->ethereum-sepolia",
      asset: "ORBAX",
      source_tx_hash: stH("07"),
      dest_tx_hash: evH("07"),
      its_token_id: evH("77"),
      axelar_message_id: "0xabc123-0",
      recipient_address: E1,
      decimal_dust: {
        stellar_decimals: 6,
        evm_decimals: 6,
        dust_possible: false,
        amount_source_minor: "5000000",
        amount_dest_minor: "5000000",
        dust_remainder_minor: "0",
      },
    },
    "L-R3-08": {
      vault_contract: "OrbitraVault",
      vault_address: VAULT,
      recovery_action: "reclaim",
      source_tx_hash: stH("08"),
      failed_dest_tx_hash: evH("08"),
      recovery_tx_hash: evH("88"),
      failed_at_utc: "2026-12-20T15:00:00Z",
      recovered_at_utc: "2026-12-21T15:05:00Z",
      failed_block_ts: 1797778800,
      recovery_block_ts: 1797865500,
      elapsed_seconds: 86700,
      simulated_time_warp: false,
      early_reclaim_negative: { elapsed_seconds: 120, reverted: true },
    },
    "L-R3-09": {
      stellar_wallets: [
        { provider: "Freighter", address: G1, network: "stellar-testnet", connect_ok: true, sign_tx_hash: stH("91") },
        { provider: "xBull", address: G2, network: "stellar-testnet", connect_ok: true, sign_tx_hash: stH("92") },
        { provider: "Albedo", address: G3, network: "stellar-testnet", connect_ok: true, sign_tx_hash: stH("93") },
      ],
      evm_wallets: [
        { provider: "MetaMask", address: E1, network: "ethereum-sepolia", connect_ok: true, sign_tx_hash: evH("94") },
        { provider: "Rabby", address: E2, network: "ethereum-sepolia", connect_ok: true, sign_tx_hash: evH("95") },
      ],
      negatives: {
        xdr_tamper: { original_xdr_sha256: "a".repeat(64), tampered_xdr_sha256: "b".repeat(64), http_status: 403, rejected: true },
        replay: { first_status: 200, replay_status: 401, rejected: true },
        stale_scope_epoch: { submitted_scopeEpoch: 2, current_scopeEpoch: 3, http_status: 409, rejected: true },
      },
    },
    "L-R3-10": {
      chain: "stellar-testnet",
      observed_statuses: [502, 409],
      ui_state_on_error: "SUBMISSION_UNKNOWN",
      ui_state_after_reload: "SUBMISSION_UNKNOWN",
      final_state: "SETTLED",
      reconciled_tx_hash: stH("10"),
      duplicate_tx_count: 0,
      negatives: {
        replay_submit: { http_status: 409, onchain_tx_count: 1, rejected: true },
        cross_org_reconcile: { http_status: 403, rejected: true },
      },
    },
    "L-R3-11": {
      cap_minor: "5000000",
      planner_proposal: { amount_minor: "3000000", approved_and_executed: true },
      rejects: {
        over_cap: { attempted_amount_minor: "6000000", http_status: 422, rejected: true },
        stale: { http_status: 409, rejected: true },
        revoked: { http_status: 403, rejected: true },
      },
    },
    "L-R3-12": {
      api_restart: { down_at: "2026-12-21T10:00:00Z", up_at: "2026-12-21T10:00:10Z", health_status: 200, in_flight_preserved: true },
      indexer_restart: { checkpoint_before: 100, checkpoint_after: 105, gap_count: 0, caught_up: true },
      pg_backup_restore: {
        restored_db_distinct: true,
        backup_sha256: "f".repeat(64),
        row_count_before: 42,
        row_count_after: 42,
        ledger_hash_match: true,
      },
      sdk_parity: { endpoints_tested: ["/healthz", "/api/v1/routes", "/api/v1/me"], mismatches: 0, parity_pass: true },
      exports: {
        csv: { artifact_path: artMeta["export.csv"].path, row_count: 1, sha256: artMeta["export.csv"].sha256 },
        json: { artifact_path: artMeta["export.json"].path, row_count: 1, sha256: artMeta["export.json"].sha256 },
      },
    },
    "L-R3-13": {
      url_https: "https://orbitra.79-137-204-191.nip.io",
      tls_valid: true,
      clean_profile: true,
      console_errors: 0,
      page_errors: 0,
      mixed_content_count: 0,
      desktop: {
        viewport: { w: 1440, h: 900 },
        flow_steps_completed: ["home", "onboarding", "routes", "demo"],
        screenshot_artifact_path: artMeta["desktop.png"].path,
      },
      mobile: {
        viewport: { w: 390, h: 844 },
        flow_steps_completed: ["home", "onboarding", "routes", "demo"],
        screenshot_artifact_path: artMeta["mobile.png"].path,
        horizontal_overflow: false,
      },
    },
  };

  const records = [];
  for (let i = 1; i <= 13; i++) {
    const id = `L-R3-${String(i).padStart(2, "0")}`;
    const txRefs =
      i >= 2 && i <= 9
        ? [{ role: "primary", chain: "stellar-testnet", tx_hash: stH(i.toString(16).padStart(2, "0")), explorer_url: `https://stellar.expert/explorer/testnet/tx/${stH(i.toString(16).padStart(2, "0"))}`, confirmed: true }]
        : [];
    const artifacts =
      i === 12
        ? [artMeta["export.csv"], artMeta["export.json"]]
        : i === 13
        ? [artMeta["desktop.png"], artMeta["mobile.png"]]
        : [];
    const rec = {
      schema_version: "r3.evidence.record.v1",
      id,
      release: "R3",
      category: `s10-${id.toLowerCase()}`,
      status: "PASS",
      executed_at_utc: "2026-12-21T16:00:00Z",
      operator: "zerovant-tester",
      scope_exceptions: ["SE-R3-01"],
      wallet: { chain: "none", provider: "none", address: null },
      tx_refs: txRefs,
      checks: checksById[id],
      artifacts,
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

test("verifyR3EvidenceBundle passes valid Section 10.2 13-record bundle and fails closed on violations", () => {
  const root = makeTempBundle();
  try {
    const ok = verifyR3EvidenceBundle(root);
    assert.equal(ok.ok, true, ok.errors.join("; "));
    assert.equal(ok.summary.total, 13);
    assert.equal(ok.summary.artifacts, 4);

    // 1. Short timelock on L-R3-08 fails.
    const idxPath = path.join(root, "evidence", "r3", "index.json");
    const updateSha = (id, mutate) => {
      const p = path.join(root, "evidence", "r3", `${id}.json`);
      const rec = JSON.parse(fs.readFileSync(p, "utf8"));
      mutate(rec);
      const raw = JSON.stringify(rec);
      fs.writeFileSync(p, raw);
      const idx = JSON.parse(fs.readFileSync(idxPath, "utf8"));
      idx.records.find((r) => r.id === id).sha256 = sha(raw);
      fs.writeFileSync(idxPath, JSON.stringify(idx));
    };

    updateSha("L-R3-08", (rec) => { rec.checks.elapsed_seconds = 100; });
    assert.ok(verifyR3EvidenceBundle(root).errors.some((e) => e.includes("L-R3-08")));

    // 2. Wrong ORBAX dust tuple on L-R3-07 fails.
    updateSha("L-R3-07", (rec) => { rec.checks.decimal_dust.dust_possible = true; });
    assert.ok(verifyR3EvidenceBundle(root).errors.some((e) => e.includes("L-R3-07")));

    // 3. Recycled tx hash across routes fails.
    updateSha("L-R3-05", (rec) => { rec.checks.dest_tx_hash = stH("04"); });
    assert.ok(verifyR3EvidenceBundle(root).errors.some((e) => e.includes("recycled tx hash")));

    // 4. Orphan file in evidence/lead/ fails.
    fs.writeFileSync(path.join(root, "evidence", "lead", "L-R3-99.json"), "{}");
    assert.ok(verifyR3EvidenceBundle(root).errors.some((e) => e.includes("historical violation")));

    // 5. Unreferenced artifact fails.
    fs.writeFileSync(path.join(root, "evidence", "r3", "artifacts", "stray.log"), "x");
    assert.ok(verifyR3EvidenceBundle(root).errors.some((e) => e.includes("Unreferenced artifact")));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
