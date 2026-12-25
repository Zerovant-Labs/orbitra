import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { CAPACITY_REJECTED_REASON, claimReasons, claimVaults, fetchChainTimeMs, fetchVaultClaim, hasRemaining, ORBITRA_VAULT_ADDRESS, recoveryActions, timelockElapsed } from "../src/ui/views/recovery-model.ts";

const open = { mayRetry: true, mayReclaim: true, retryAllowed: true, reclaimAllowed: true, busy: false, timelockElapsed: true };

test("actions follow API flags, chain timelock and one-at-a-time", () => {
  assert.deepEqual(recoveryActions(open), { retry: true, reclaim: true });
  assert.deepEqual(recoveryActions({ ...open, busy: true }), { retry: false, reclaim: false });
  assert.deepEqual(recoveryActions({ ...open, timelockElapsed: false }), { retry: true, reclaim: false });
  assert.deepEqual(recoveryActions({ ...open, mayRetry: false, mayReclaim: false }), { retry: false, reclaim: false });
  // An unread claim or unknown chain time allows nothing.
  assert.deepEqual(recoveryActions({ ...open, timelockElapsed: null }), { retry: false, reclaim: false });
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

test("the shared vault is read only when the treasury is known to have no vault of its own", async () => {
  const own = `0x${"cd".repeat(20)}`;
  const down = async () => { throw new Error("rpc"); };
  assert.deepEqual(await claimVaults("TESTNET", "CTREASURY", async () => own), [own]);
  assert.deepEqual(await claimVaults("TESTNET", "CTREASURY", async () => null), [ORBITRA_VAULT_ADDRESS]);
  assert.deepEqual(await claimVaults("TESTNET", "CTREASURY", down), []);
  assert.deepEqual(await claimVaults("TESTNET", undefined, async () => own), []);
  assert.deepEqual(await claimVaults("LOCAL", undefined, down), [ORBITRA_VAULT_ADDRESS]);
});

test("a malformed claim amount is not remaining, and does not throw", () => {
  assert.equal(hasRemaining("1500000"), true);
  for (const bad of ["0", "000", "", "abc", "1.5", "-1", undefined]) assert.equal(hasRemaining(bad), false);
});

test("a capacity rejection keeps the reason the caller cannot act", () => {
  assert.deepEqual(claimReasons(true, "CLAIM_RECOVERABLE"), [CAPACITY_REJECTED_REASON]);
  assert.equal(claimReasons(true, "NOT_CLAIM_BENEFICIARY").length, 2);
  assert.match(claimReasons(true, "NOT_CLAIM_BENEFICIARY")[1], /Only the claim beneficiary/);
  assert.equal(claimReasons(false, "NOT_CLAIM_BENEFICIARY").length, 1);
});

test("the recovery RPC follows NEXT_PUBLIC_ORBITRA_SEPOLIA_RPC_URL", async () => {
  process.env.NEXT_PUBLIC_ORBITRA_SEPOLIA_RPC_URL = "https://rpc.example.test";
  const { SEPOLIA_RPC_URL } = await import("../src/submit-xdr.ts?sepolia-override");
  delete process.env.NEXT_PUBLIC_ORBITRA_SEPOLIA_RPC_URL;
  assert.equal(SEPOLIA_RPC_URL, "https://rpc.example.test");
});
