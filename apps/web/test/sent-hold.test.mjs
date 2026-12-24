import test from "node:test";
import assert from "node:assert/strict";
import { intentIdByEvidence, rememberSent, sentRecently } from "../src/intent-amount.ts";

test("a sent step stays hidden per intent and phase, then lapses", () => {
  const data = new Map();
  const storage = { getItem: (k) => data.get(k) ?? null, setItem: (k, v) => data.set(k, v), removeItem: (k) => data.delete(k) };
  assert.equal(sentRecently(storage, "a", "DISPATCH", 1000), false);
  rememberSent(storage, "a", "DISPATCH", 1000);
  assert.equal(sentRecently(storage, "a", "DISPATCH", 2000), true);
  assert.equal(sentRecently(storage, "a", "MINT", 2000), false);
  assert.equal(sentRecently(storage, "a", "DISPATCH", 1000 + 31 * 60 * 1000), false);
});

test("evidence maps to one intent only", () => {
  const of = intentIdByEvidence([
    { intent: { id: "i1", digest: "0xAA" }, timeline: [{ evidenceId: "0x01" }, { evidenceId: "0xbb" }] },
    { intent: { id: "i2", digest: "0xcc" }, timeline: [{ evidenceId: "0xbb" }] },
  ]);
  assert.equal(of("aa"), "i1");
  assert.equal(of("0x01"), "i1");
  assert.equal(of("0xbb"), "");
  assert.equal(of("0xdd"), "");
});
