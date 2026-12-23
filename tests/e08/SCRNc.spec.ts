import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { describe, it } from "node:test";

const src = (p: string) => readFile(new URL(`../../apps/web/${p}`, import.meta.url), "utf8");

describe("B04/B05/B06 screens", async () => {
  const { inboundView, legsSummary } = await import("../../apps/web/src/r4c.ts");

  it("never presents quarantined funds as credited", () => {
    const v = inboundView({ status: "QUARANTINED", reason: "UNSOLICITED", minted: "5" });
    assert.equal(v.tone, "warn");
    assert.match(v.text, /not credited \(UNSOLICITED\)/);
  });

  it("counts each leg separately and never claims completion", () => {
    assert.equal(legsSummary([{ state: "APPLIED" }, { state: "PENDING" }]), "1 applied, 0 rejected, 1 pending, of 2");
    assert.equal(legsSummary([]), "No legs reported");
  });

  it("binds settlement consent to the digest on screen and has no fixtures", async () => {
    const b06 = await src("src/ui/views/b06.tsx");
    assert.ok(!b06.includes('name: "digest"'));
    assert.match(b06, /PLAN_NOT_LOADED/);
    for (const v of ["b04", "b05", "b06"]) assert.doesNotMatch(await src(`src/ui/views/${v}.tsx`), /fixture|mock/i);
  });

  it("previews a split the way the service allocates it", async () => {
    const { checkPlan, dispatchLabel } = await import("../../apps/web/src/ui/views/b06-plan.ts");
    const leg = (n: number, mode: "fixed" | "bps", value: string) => ({ recipient: `0x${String(n).repeat(40)}`, mode, value, minShares: "" });
    const draft = { asset: "USDC", network: "eip155:11155111", net: "101", feeCap: "0", sponsorAtoms: "0" };
    const ok = checkPlan({ ...draft, legs: [leg(1, "fixed", "1"), leg(2, "bps", "3333"), leg(3, "bps", "3333"), leg(4, "bps", "3334")] });
    assert.deepEqual(ok.errors, []);
    assert.deepEqual(ok.amounts, [1n, 33n, 33n, 34n]);
    assert.equal(ok.remainder, 0n);
    assert.equal(checkPlan({ ...draft, legs: [leg(1, "fixed", "100")] }).remainder, 1n);
    for (const legs of [[leg(1, "bps", "9999")], [leg(1, "fixed", "102")], [leg(1, "bps", "5000"), leg(1, "bps", "5000")], [leg(0, "bps", "10000")]]) {
      assert.notDeepEqual(checkPlan({ ...draft, legs }).errors, []);
    }
    assert.equal(dispatchLabel("LOCKED", [{ state: "PENDING" }]), "Awaiting execution");
    assert.equal(dispatchLabel("LOCKED", [{ state: "APPLIED" }]), "Locked, not proof of payment");
  });
});
