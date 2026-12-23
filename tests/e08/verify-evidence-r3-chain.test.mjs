import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { verifyR3EvidenceBundle, verifyR3TransactionsOnChain } from "../../scripts/verify-evidence-r3.mjs";

const OK = "a1".repeat(32);
const MISSING = "b2".repeat(32);
const REVERTED = `0x${"c3".repeat(32)}`;

function bundle(checks) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "r3chain-"));
  fs.mkdirSync(path.join(root, "evidence/r3"), { recursive: true });
  fs.writeFileSync(path.join(root, "evidence/r3/r.json"), JSON.stringify({ tx_refs: [{ tx_hash: OK, confirmed: true }], checks }));
  fs.writeFileSync(path.join(root, "evidence/r3/index.json"), JSON.stringify({ records: [{ id: "L-R3-08", file: "evidence/r3/r.json" }] }));
  return root;
}

const reply = (status, body) => ({ status, ok: status < 300, json: async () => body });
const fakeFetch = async (url, init) => {
  if (!init.method) return url.endsWith(OK) ? reply(200, { successful: true }) : reply(404);
  const { method } = JSON.parse(init.body);
  return reply(200, { result: method === "eth_chainId" ? "0xaa36a7" : { status: "0x0" } });
};

test("confirmed:true is not proof; hashes must exist and succeed on chain", async () => {
  const good = await verifyR3TransactionsOnChain(bundle({ failed_dest_tx_hash: REVERTED }), fakeFetch);
  assert.deepEqual(good, { ok: true, errors: [], unchecked: [], checked: 2 });

  const bad = await verifyR3TransactionsOnChain(bundle({ source_tx_hash: MISSING, dest_tx_hash: REVERTED }), fakeFetch);
  assert.equal(bad.errors.length, 2, bad.errors.join("; "));

  const down = await verifyR3TransactionsOnChain(bundle({}), async () => { throw new Error("offline"); });
  assert.equal(down.ok, false);
});

test("sender, contract, amount and recipient must match the chain", async () => {
  const evmHash = `0x${"d4".repeat(32)}`;
  const vault = `0x${"11".repeat(20)}`;
  const recipient = `0x${"22".repeat(20)}`;
  const contract = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
  const sender = "GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN";
  const chain = async (url, init) => {
    if (init.method) {
      const { method } = JSON.parse(init.body);
      const log = {
        topics: [
          "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef",
          `0x${"0".repeat(64)}`,
          `0x${"0".repeat(24)}${recipient.slice(2)}`,
        ],
        data: "0xf4240",
      };
      const receipt = { status: "0x1", from: recipient, to: vault, logs: [log] };
      return reply(200, { result: method === "eth_chainId" ? "0xaa36a7" : receipt });
    }
    if (!url.endsWith("/operations")) return reply(200, { successful: true, source_account: sender });
    // CDLZ... is the testnet XLM SAC; its ScVal is what Horizon returns for a call to it.
    const value = "AAAAEgAAAAHXkotywnA8z+r365/0701QSlWouXn8m0UOoshCtNHOYQ==";
    return reply(200, {
      _embedded: { records: [{ parameters: [{ value }], asset_balance_changes: [{ amount: "1.0000000", to: contract }] }] },
    });
  };
  const run = (checks) => verifyR3TransactionsOnChain(bundle(checks), chain);
  const checks = (o) => ({
    deploy_tx_hash: OK,
    deployer_address: o.sender,
    fund_tx_hash: OK,
    funded_amount_minor: o.amount,
    contract_address: contract,
    treasury_address: o.contract,
    lifecycle: { dispatch: { tx_hash: OK } },
    vault_address: o.vault,
    recovery_tx_hash: evmHash,
    dest_tx_hash: evmHash,
    recipient_address: recipient,
    decimal_dust: { amount_dest_minor: o.evmAmount },
  });
  const good = { sender, contract, vault, amount: "10000000", evmAmount: "1000000" };
  assert.deepEqual((await run(checks(good))).errors, []);

  const bad = await run(
    checks({
      sender: `G${"A".repeat(55)}`,
      contract: `C${"A".repeat(55)}`,
      vault: `0x${"33".repeat(20)}`,
      amount: "1",
      evmAmount: "2",
    })
  );
  assert.equal(bad.errors.length, 5, bad.errors.join("; "));
});

test("committed R3 index is empty and fails closed on all 13 missing records", () => {
  const result = verifyR3EvidenceBundle(fileURLToPath(new URL("../..", import.meta.url)));
  assert.equal(result.ok, false);
  assert.equal(result.errors.length, 13, result.errors.join("; "));
  assert.ok(result.errors.every((e) => e.startsWith("Missing required R3 record")));
});
