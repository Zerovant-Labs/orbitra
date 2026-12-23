import assert from "node:assert/strict";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { checkTx, parseTxHash } from "../../apps/web/src/verify-tx.ts";

const evidence = path.join(path.dirname(fileURLToPath(import.meta.url)), "../../evidence");
const published = "f72160cfbf26c3e16d2bb90a93611fcf14852eb3b165f9088c09f3af8efdccc0";
const answer = (status: number, body: unknown) => (async () => new Response(JSON.stringify(body), { status })) as typeof fetch;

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
