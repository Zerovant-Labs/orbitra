import { test } from "node:test";
import assert from "node:assert/strict";
import { submitSignedXdr } from "../src/submit-xdr.ts";

const reply = (result) => async () => ({ ok: true, status: 200, json: async () => ({ result }) });

test("returns the hash of an accepted transaction and refuses the rest", async () => {
  assert.equal(await submitSignedXdr("AAAA", reply({ status: "PENDING", hash: "ab" })), "ab");
  await assert.rejects(submitSignedXdr("AAAA", reply({ status: "ERROR", hash: "ab" })), /did not accept/);
  await assert.rejects(submitSignedXdr("AAAA", reply(undefined)), /did not accept/);
});
