import { test } from "node:test";
import assert from "node:assert/strict";
import { StrKey } from "@stellar/stellar-sdk";
import { railConfigForEpoch, usdcToAtomic, vaultServes } from "../src/treasury-setup.ts";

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

test("a vault that serves another treasury is not ready", async () => {
  const treasury = "CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT";
  const config = new Uint8Array(196);
  const answer = (result) => async () => ({ json: async () => ({ result }) });
  const mine = `0x${Buffer.from(StrKey.decodeContract(treasury)).toString("hex")}`;
  assert.equal(await vaultServes(config, treasury, "http://rpc", answer(mine)), true);
  assert.equal(await vaultServes(config, treasury, "http://rpc", answer(`0x${"11".repeat(32)}`)), false);
});

test("a rail config of the wrong length names no vault", async () => {
  await assert.rejects(vaultServes(new Uint8Array(48), "CB64MD2LWZ2OUVJWY2HHWR2PGNWMLBALOLMUUCOFR4ECKJQ6OYUDUUA5", "http://rpc", async () => ({ json: async () => ({}) })), /rail config/);
});
