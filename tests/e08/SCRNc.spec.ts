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
});
