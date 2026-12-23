import assert from "node:assert/strict";
import test from "node:test";
import { minimumInAssetUnits, MINIMUM_DECIMALS } from "../src/ui/views/policy-minimum.ts";

test("policy minimum is 6-decimal; caps are in asset units", () => {
  assert.equal(MINIMUM_DECIMALS, 6);
  assert.equal(minimumInAssetUnits("990000", 7), "9900000"); // 0.99 Stellar USDC / ORBLZ
  assert.equal(minimumInAssetUnits("990000", 6), "990000"); // ORBAX / Sepolia USDC
});
