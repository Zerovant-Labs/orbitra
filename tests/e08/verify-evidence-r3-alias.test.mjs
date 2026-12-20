import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { normalizeWalletProvider } from "../../scripts/verify-evidence-r3.mjs";

describe("normalizeWalletProvider (STUB-08a Freighter -> Varial alias)", () => {
  it("normalizes Freighter and Varial variants case-insensitively to Varial", () => {
    for (const input of [
      "Freighter",
      "freighter",
      "FREIGHTER",
      "  Freighter  ",
      "Varial",
      "varial",
      "VARIAL",
      "  Varial  ",
    ]) {
      assert.equal(normalizeWalletProvider(input), "Varial");
    }
  });

  it("preserves non-aliased wallet provider names (trimmed)", () => {
    assert.equal(normalizeWalletProvider("Albedo"), "Albedo");
    assert.equal(normalizeWalletProvider("xBull"), "xBull");
    assert.equal(normalizeWalletProvider("MetaMask"), "MetaMask");
    assert.equal(normalizeWalletProvider("  Rabby  "), "Rabby");
  });

  it("treats Freighter and Varial as equivalent in provider set checks", () => {
    const required = new Set(["Freighter", "MetaMask"].map(normalizeWalletProvider));
    const observedWithFreighter = new Set(["Freighter", "MetaMask"].map(normalizeWalletProvider));
    const observedWithVarial = new Set(["Varial", "MetaMask"].map(normalizeWalletProvider));
    const observedLowercaseVarial = new Set(["varial", "MetaMask"].map(normalizeWalletProvider));

    for (const req of required) {
      assert.equal(observedWithFreighter.has(req), true);
      assert.equal(observedWithVarial.has(req), true);
      assert.equal(observedLowercaseVarial.has(req), true);
    }
  });

  it("handles empty and non-string inputs safely", () => {
    assert.equal(normalizeWalletProvider(""), "");
    assert.equal(normalizeWalletProvider("   "), "");
    assert.equal(normalizeWalletProvider(null), "");
    assert.equal(normalizeWalletProvider(undefined), "");
    assert.equal(normalizeWalletProvider(42), "");
  });
});
