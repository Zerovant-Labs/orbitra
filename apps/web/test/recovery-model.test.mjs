import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { fetchChainTimeMs, fetchVaultClaim, ORBITRA_VAULT_ADDRESS, recoveryActions, timelockElapsed } from "../src/ui/views/recovery-model.ts";

const open = { mayRetry: true, mayReclaim: true, retryAllowed: true, reclaimAllowed: true, busy: false, timelockElapsed: true };

test("actions follow API flags, chain timelock and one-at-a-time", () => {
  assert.deepEqual(recoveryActions(open), { retry: true, reclaim: true });
  assert.deepEqual(recoveryActions({ ...open, busy: true }), { retry: false, reclaim: false });
  assert.deepEqual(recoveryActions({ ...open, timelockElapsed: false }), { retry: true, reclaim: false });
  assert.deepEqual(recoveryActions({ ...open, mayRetry: false, mayReclaim: false }), { retry: false, reclaim: false });
  assert.equal(recoveryActions({ ...open, timelockElapsed: null }).reclaim, true);
});

test("chain time comes from the block, never the local clock", async () => {
  const reply = (body, ok = true) => async () => ({ ok, json: async () => body });
  assert.equal(await fetchChainTimeMs(reply({ result: { timestamp: "0x64" } })), 100_000);
  assert.equal(await fetchChainTimeMs(reply({ error: {} })), null);
  assert.equal(await fetchChainTimeMs(reply({}, false)), null);
  assert.equal(await fetchChainTimeMs(async () => { throw new Error("offline"); }), null);
});

test("unlock time comes from the vault claim; anything unexpected is unknown", async () => {
  const manifest = JSON.parse(readFileSync(new URL("../../../config/testnet.manifest.json", import.meta.url)));
  assert.equal(ORBITRA_VAULT_ADDRESS, manifest.contracts.sepolia.orbitraVault);
  const ben = `0x${"ab".repeat(20)}`;
  const word = (v) => v.toString(16).padStart(64, "0");
  const claim = (fundedAt, state, who = ben) => async () => ({
    ok: true,
    json: async () => ({ result: `0x${word(BigInt(who))}${word(1)}${word(5)}${word(fundedAt)}${word(0)}${word(state)}` }),
  });
  const digest = `0x${"11".repeat(32)}`;
  assert.deepEqual(await fetchVaultClaim(digest, ben, claim(100, 1)), { fundedAtMs: 100_000, recoverable: false, capacityRejected: false });
  assert.deepEqual(await fetchVaultClaim(digest, ben, claim(100, 2)), { fundedAtMs: 100_000, recoverable: true, capacityRejected: false });
  assert.equal(await fetchVaultClaim(digest, ben, claim(0, 0)), null);
  assert.equal(await fetchVaultClaim(digest, ben, claim(100, 4)), null);
  assert.equal(await fetchVaultClaim(digest, ben, claim(100, 1, `0x${"cd".repeat(20)}`)), null);
  assert.equal(await fetchVaultClaim("nope", ben, claim(100, 1)), null);
  assert.equal(await fetchVaultClaim(digest, ben, async () => ({ ok: true, json: async () => ({ result: "0x" }) })), null);
  assert.equal(await fetchVaultClaim(digest, ben, async () => { throw new Error("offline"); }), null);
});

test("a recoverable claim has no 24h hold; a funded one does", () => {
  assert.equal(timelockElapsed({ recoverable: true }, null, false), true);
  assert.equal(timelockElapsed({ recoverable: false }, 1, false), false);
  assert.equal(timelockElapsed(null, 1, false), null);
});

test("a capacity-rejected claim offers reclaim only; a timed-out one can still retry", async () => {
  const ben = `0x${"ab".repeat(20)}`;
  const word = (v) => v.toString(16).padStart(64, "0");
  const claim = (lastAttempt) => async () => ({
    ok: true,
    json: async () => ({ result: `0x${word(BigInt(ben))}${word(1)}${word(5)}${word(100)}${word(lastAttempt)}${word(2)}` }),
  });
  const rejected = await fetchVaultClaim(`0x${"11".repeat(32)}`, ben, claim(1));
  assert.equal(rejected.capacityRejected, true);
  assert.deepEqual(recoveryActions({ ...open, capacityRejected: true }), { retry: false, reclaim: true });
  assert.equal((await fetchVaultClaim(`0x${"11".repeat(32)}`, ben, claim(0))).capacityRejected, false);
});

test("a claim in the treasury's own vault is read there, so a capacity rejection removes retry", async () => {
  const ben = `0x${"ab".repeat(20)}`;
  const own = `0x${"cd".repeat(20)}`;
  const word = (v) => v.toString(16).padStart(64, "0");
  // Only the treasury's vault holds this claim; every other vault answers an empty slot.
  const chain = async (_url, init) => {
    const held = JSON.parse(init.body).params[0].to === own;
    const words = held ? [BigInt(ben), 1, 5, 100, 1, 2] : [0, 0, 0, 0, 0, 0];
    return { ok: true, json: async () => ({ result: `0x${words.map(word).join("")}` }) };
  };
  const claim = await fetchVaultClaim(`0x${"11".repeat(32)}`, ben, chain, "http://rpc", [own, ORBITRA_VAULT_ADDRESS]);
  assert.deepEqual(claim, { fundedAtMs: 100_000, recoverable: true, capacityRejected: true });
  assert.equal(recoveryActions({ ...open, capacityRejected: claim.capacityRejected }).retry, false);
});
