import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { checkPlan } from "../src/ui/views/b06-plan.ts";

// Same vector as `split_5_4_shared_vector` in tests/e06/B06.rs.
const vector = JSON.parse(readFileSync(new URL("../../../spec/fixtures/split-5_4.json", import.meta.url), "utf8"));

test("plan preview splits the shared 5.4 vector exactly as the service does", () => {
  const { errors, amounts, remainder } = checkPlan({
    asset: vector.asset,
    network: "eip155:11155111",
    net: vector.net,
    feeCap: "0",
    sponsorAtoms: "0",
    legs: vector.legs.map((l, i) => ({
      recipient: `0x${String(i + 1).repeat(40)}`,
      mode: "bps",
      value: String(l.bps),
      minShares: "",
    })),
  });
  assert.deepEqual(errors, []);
  assert.deepEqual(amounts.map(String), vector.legs.map((l) => l.amount));
  assert.equal(remainder, 0n);
});
