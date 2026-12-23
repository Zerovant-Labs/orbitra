import { test } from "node:test";
import assert from "node:assert/strict";
import { railConfigForEpoch, usdcToAtomic } from "../src/treasury-setup.ts";

test("a new rail carries this treasury's epoch at bytes 68..100 and nothing else changes", () => {
  const ref = Uint8Array.from({ length: 196 }, (_, i) => i % 251);
  const out = railConfigForEpoch(ref, "0x" + "ab".repeat(32));
  assert.deepEqual([...out.slice(68, 100)], Array(32).fill(0xab));
  assert.deepEqual([...out.slice(0, 68), ...out.slice(100)], [...ref.slice(0, 68), ...ref.slice(100)]);
  assert.throws(() => railConfigForEpoch(ref, "0x" + "00".repeat(32)));
  assert.throws(() => railConfigForEpoch(ref.slice(1), "ab".repeat(32)));
});

test("USDC input becomes 7-decimal atomic units", () => {
  assert.equal(usdcToAtomic("5"), 50_000_000n);
  assert.equal(usdcToAtomic("0.0000001"), 1n);
  for (const bad of ["0", "-1", "1.00000001", "1e3", ""]) assert.throws(() => usdcToAtomic(bad), bad);
});
