import assert from "node:assert/strict";
import test from "node:test";
import { Orbitra, OrbitraUnavailableError } from "../src/index.ts";

test("foundation SDK fails closed", async () => {
  await assert.rejects(new Orbitra().capabilities(), OrbitraUnavailableError);
});
