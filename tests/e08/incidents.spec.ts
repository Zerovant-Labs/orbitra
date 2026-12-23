import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { loadIncidents } from "../../apps/web/src/incidents.ts";

const inc = (n: number) => ({
  id: `i${n}`, orgId: "o", treasuryId: "t", code: "X", evidenceId: "h", openedAt: "2026-12-22T00:00:00Z", closed: false,
}) as never;
const src = (f: () => Promise<{ items: never[]; next: string }>) => ({ listIncidents: f });

describe("loadIncidents", () => {
  it("ready, with partial flag", async () => {
    const r = await loadIncidents(src(async () => ({ items: [inc(1)], next: "c2" })), "t");
    assert.deepEqual([r.kind, r.kind === "ready" && r.more], ["ready", true]);
  });
  it("empty is not 'none open'", async () => {
    assert.equal((await loadIncidents(src(async () => ({ items: [], next: "END" })), "t")).kind, "empty");
  });
  it("403 -> forbidden", async () => {
    const r = await loadIncidents(src(async () => { throw Object.assign(new Error("no"), { status: 403 }); }), "t");
    assert.equal(r.kind, "forbidden");
  });
  it("failure -> error, no invented rows", async () => {
    const r = await loadIncidents(src(async () => { throw new Error("down"); }), "t");
    assert.deepEqual(r, { kind: "error", message: "down" });
  });
  it("reports a missing route as unserved, never as empty", async () => {
    const r = await loadIncidents(src(async () => { throw Object.assign(new Error("nf"), { status: 404 }); }), "t");
    assert.equal(r.kind, "unserved");
  });
});
