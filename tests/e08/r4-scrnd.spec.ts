import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { bpsText, gasQuery, share } from "../../apps/web/src/r4d.ts";

describe("B09/C01/C02 screen helpers", () => {
  it("shows no rate without a denominator and keeps unknown unknown", () => {
    assert.equal(share("0", "0"), "0 of 0 (no rate)");
    assert.equal(share(2, "5"), "2 of 5");
    assert.equal(bpsText(null), "Unknown");
    assert.equal(bpsText(0), "0 bps");
  });

  it("sends gas inputs together or not at all", () => {
    assert.equal(gasQuery({}), undefined);
    assert.deepEqual(gasQuery({ gasAsset: "a", gasDue: "1" }), { gasAsset: "a", gasDue: "1" });
    assert.throws(() => gasQuery({ gasAsset: "a" }));
    assert.throws(() => gasQuery({ gasDue: "1" }));
  });
});
