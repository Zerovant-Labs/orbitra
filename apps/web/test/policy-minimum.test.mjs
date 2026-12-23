import assert from "node:assert/strict";
import test from "node:test";
import { defaultMinimum, inMinimumUnits, minimumDecimals } from "../src/ui/views/policy-minimum.ts";

test("outbound minimum is 6-decimal; 7-decimal Stellar amounts are floored into it", () => {
  const routes = ["cctp-stellar-sepolia-usdc-v1"];
  assert.equal(minimumDecimals(routes), 6);
  assert.equal(inMinimumUnits("9900009", 7, routes), "990000");
  assert.equal(inMinimumUnits("9", 7, routes), "0");
  assert.equal(inMinimumUnits("990000", 6, ["its-stellar-sepolia-orbax-v1"]), "990000");
});

test("inbound minimum is 7-decimal; the 6-decimal Sepolia net is scaled up", () => {
  const routes = ["cctp-sepolia-stellar-usdc-v1"];
  assert.equal(minimumDecimals(routes), 7);
  assert.equal(inMinimumUnits("990000", 6, routes), "9900000");
});

test("default minimum is the same 0.99 USDC on every route", () => {
  assert.equal(defaultMinimum(["cctp-stellar-sepolia-usdc-v1"]), "990000");
  assert.equal(defaultMinimum(["cctp-sepolia-stellar-usdc-v1"]), "9900000");
});
