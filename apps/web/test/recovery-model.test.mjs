import assert from "node:assert/strict";
import test from "node:test";
import { fetchChainTimeMs, recoveryActions } from "../src/ui/views/recovery-model.ts";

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
