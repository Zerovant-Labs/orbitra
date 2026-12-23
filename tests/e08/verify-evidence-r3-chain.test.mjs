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
  assert.deepEqual(good, { ok: true, errors: [], checked: 2 });

  const bad = await verifyR3TransactionsOnChain(bundle({ source_tx_hash: MISSING, dest_tx_hash: REVERTED }), fakeFetch);
  assert.equal(bad.errors.length, 2, bad.errors.join("; "));

  const down = await verifyR3TransactionsOnChain(bundle({}), async () => { throw new Error("offline"); });
  assert.equal(down.ok, false);
});

test("committed R3 index is empty and fails closed on all 13 missing records", () => {
  const result = verifyR3EvidenceBundle(fileURLToPath(new URL("../..", import.meta.url)));
  assert.equal(result.ok, false);
  assert.equal(result.errors.length, 13, result.errors.join("; "));
  assert.ok(result.errors.every((e) => e.startsWith("Missing required R3 record")));
});
