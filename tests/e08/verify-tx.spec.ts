import assert from "node:assert/strict";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { checkTx, parseTxHash } from "../../apps/web/src/verify-tx.ts";

const evidence = path.join(path.dirname(fileURLToPath(import.meta.url)), "../../evidence");
const published = "f72160cfbf26c3e16d2bb90a93611fcf14852eb3b165f9088c09f3af8efdccc0";
const answer = (status: number, body: unknown) => (async () => new Response(JSON.stringify(body), { status })) as typeof fetch;

test("verify-tx: unreadable evidence files do not fail the lookup", async () => {
  const notADirectory = fileURLToPath(import.meta.url);
  const r = await checkTx({ hash: published, sepolia: false }, notADirectory, answer(404, {}));
  assert.deepEqual([r.outcome, r.evidence], ["NOT_FOUND", null]);
});

test("verify-tx lists no token movement for a failed Stellar transaction", async () => {
  const get = (async (url) =>
    new Response(
      JSON.stringify(
        String(url).includes("/operations")
          ? { _embedded: { records: [{ type: "payment", amount: "5.0000000", asset_code: "USDC" }] } }
          : { successful: false, ledger: 1, created_at: "2026-12-24T00:00:00Z" },
      ),
    )) as typeof fetch;
  const r = await checkTx({ hash: published, sepolia: false }, evidence, get);
  assert.deepEqual([r.outcome, r.amounts], ["FAILED", []]);
});

test("verify-tx accepts only a 32-byte hex hash", () => {
  assert.equal(parseTxHash(published)?.sepolia, false);
  assert.equal(parseTxHash(`0x${published}`)?.sepolia, true);
  for (const bad of ["", "abc", `${published}0`, "https://example.com", `../${published}`]) assert.equal(parseTxHash(bad), null);
});

test("verify-tx never reports success it did not read", async () => {
  for (const sepolia of [false, true]) {
    const q = { hash: sepolia ? `0x${published}` : published, sepolia };
    for (const get of [answer(500, {}), answer(200, {}), (async () => { throw new Error("down"); }) as typeof fetch]) {
      assert.equal((await checkTx(q, evidence, get)).outcome, "UNKNOWN");
    }
  }
  assert.equal((await checkTx({ hash: published, sepolia: false }, evidence, answer(404, {}))).outcome, "NOT_FOUND");
  assert.equal((await checkTx({ hash: `0x${published}`, sepolia: true }, evidence, answer(200, { result: null }))).outcome, "NOT_FOUND");
});

test("verify-tx matches published evidence", async () => {
  const r = await checkTx({ hash: published, sepolia: false }, evidence, answer(404, {}));
  assert.ok(r.evidence?.includes("evidence/e01/testnet/cctp-live.json"));
});

test("verify-tx: a pruned Sepolia node does not turn a mined transaction into pending or missing", async () => {
  const q = { hash: `0x${published}`, sepolia: true };
  // [first endpoint (pruned), second endpoint] answers, keyed by method.
  const nodes = (pruned: object, second: object | null) =>
    (async (url, init) => {
      const method = JSON.parse(String(init?.body)).method as string;
      if (String(url).includes("publicnode")) return new Response(JSON.stringify({ result: (pruned as never)[method] ?? null }));
      if (!second) throw new Error("down");
      return new Response(JSON.stringify({ result: (second as never)[method] ?? null }));
    }) as typeof fetch;
  const mined = { eth_getTransactionByHash: { blockNumber: "0x1" } };
  const receipt = { eth_getTransactionReceipt: { status: "0x1", blockNumber: "0x1", logs: [] } };
  assert.equal((await checkTx(q, evidence, nodes(mined, receipt))).outcome, "SUCCESS");
  assert.equal((await checkTx(q, evidence, nodes({}, receipt))).outcome, "SUCCESS");
  // No endpoint has the receipt: it is mined, so the result is unknown.
  assert.equal((await checkTx(q, evidence, nodes(mined, {}))).outcome, "UNKNOWN");
  // One endpoint is down: its silence does not prove the transaction is missing.
  assert.equal((await checkTx(q, evidence, nodes({}, null))).outcome, "UNKNOWN");
  assert.equal((await checkTx(q, evidence, nodes({ eth_getTransactionByHash: { blockNumber: null } }, {}))).outcome, "PENDING");
});
