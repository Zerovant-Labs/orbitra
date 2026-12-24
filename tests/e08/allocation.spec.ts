import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { register } from "node:module";

register(
  `data:text/javascript;charset=utf-8,${encodeURIComponent(`
export async function resolve(s, c, n) {
  if (c.parentURL && c.parentURL.includes("/apps/web/src/") && s.startsWith("./") && !/\\.(tsx?|js|json)$/.test(s)) {
    try { return await n(s + ".ts", c); } catch { return n(s, c); }
  }
  return n(s, c);
}`)}`,
  import.meta.url,
);

const svc = await import("../../apps/web/src/client.ts");
const { SessionError } = await import("../../apps/web/src/session.ts");

const H = "a".repeat(64);
const err = (status: number, code: string) =>
  new SessionError(status, { code, message: `m-${code}`, nextStep: "n", retryable: false, traceId: "t" } as never);

function fake(handlers: Record<string, (body: unknown) => unknown>) {
  const calls: string[] = [];
  const c = {
    async requestJson(_m: string, path: string, o?: { body?: unknown }) {
      const key = Object.keys(handlers).find((k) => path.endsWith(k));
      calls.push(path);
      if (!key) throw new Error(`unexpected ${path}`);
      return { data: handlers[key](o?.body) };
    },
  };
  return { c: c as never, calls };
}

const plan = { id: "p1", revision: 3, digest: H };
const input = { revision: 3, quoteId: "q", policyId: "pol", deadline: "2026-12-31T00:00:00Z", legs: [] };
const a = { invoiceId: "i1", plan: input, nonce: H, payeeId: "pe", legId: H, factId: H, amount: "100" };

describe("allocateInvoice", () => {
  it("with a quote: plan -> bind holds, no second reserve", async () => {
    let bound: unknown;
    const { c, calls } = fake({
      "/plans": () => plan,
      "/intents": (b) => ((bound = b), { id: "x", revision: 4 }),
      "/allocations": () => { throw new Error("must not reserve"); },
    });
    const r = await svc.allocateInvoice(c, "t1", a);
    assert.equal(r.ok, true);
    assert.deepEqual(bound, { revision: 3, digest: H, nonce: H });
    assert.equal(calls.length, 2);
  });
  it("stops at bind failure", async () => {
    const { c } = fake({ "/plans": () => plan, "/intents": () => { throw err(409, "STATE_CONFLICT"); } });
    const r = await svc.allocateInvoice(c, "t1", a);
    assert.equal((r as { stage: string }).stage, "bind");
  });
  it("without a quote: direct reserve only; PAYEE_STALE is surfaced with stage", async () => {
    const direct = { ...a, plan: { ...input, quoteId: "" } };
    const ok = fake({ "/allocations": () => ({ id: "al1", state: "HELD", amount: "100" }) });
    assert.equal((await svc.allocateInvoice(ok.c, "t1", direct)).ok, true);
    assert.equal(ok.calls.length, 1);
    const stale = fake({ "/allocations": () => { throw err(409, "PAYEE_STALE"); } });
    const r = await svc.allocateInvoice(stale.c, "t1", direct);
    assert.equal((r as { stage: string }).stage, "reserve");
    assert.equal((r as { error: { code: string } }).error.code, "PAYEE_STALE");
  });
});

describe("previewDispatch", () => {
  it("accepted -> dispatchable but states nothing was sent", async () => {
    const { c } = fake({ "/dispatch-check": () => ({ id: "al1", accepted: true }) });
    const p = await svc.previewDispatch(c, "t1", "al1");
    assert.equal(p.dispatchable, true);
    assert.match(p.reason, /Nothing has been sent/);
  });
  for (const code of ["PAYEE_STALE", "STATE_CONFLICT", "SUBMISSION_UNKNOWN", "DUTY_CONFLICT"]) {
    it(`${code} blocks with next step`, async () => {
      const { c } = fake({ "/dispatch-check": () => { throw err(409, code); } });
      const p = await svc.previewDispatch(c, "t1", "al1");
      assert.equal(p.dispatchable, false);
      assert.equal(p.code, code);
      assert.ok(p.nextStep.length > 0);
    });
  }
  it("SUBMISSION_UNKNOWN says do not resend", async () => {
    const { c } = fake({ "/dispatch-check": () => { throw err(409, "SUBMISSION_UNKNOWN"); } });
    assert.match((await svc.previewDispatch(c, "t1", "al1")).nextStep, /Do not resend/);
  });
  it("accepted:false and transport failure never allow dispatch", async () => {
    assert.equal((await svc.previewDispatch(fake({ "/dispatch-check": () => ({ id: "x", accepted: false }) }).c, "t", "a")).dispatchable, false);
    assert.equal((await svc.previewDispatch(fake({ "/dispatch-check": () => { throw new Error("net"); } }).c, "t", "a")).dispatchable, false);
  });
});

describe("receiptLegsView", () => {
  const leg = (o = {}) => ({ legId: H, beneficiary: "G", net: "5", scale: 7, asset: "x", state: "APPLIED", finality: "FINAL", factId: H, attempt: 1, ...o });
  it("absent/empty legs = not yet evidenced", () => {
    for (const r of [null, undefined, {}, { legs: [] }]) {
      const v = svc.receiptLegsView(r as never);
      assert.equal(v.evidenced, false);
      assert.equal(v.label, "Not yet evidenced");
    }
  });
  it("complete only when APPLIED + FINAL + event ref on every leg", () => {
    assert.equal(svc.receiptLegsView({ legs: [leg()] } as never).evidenced, true);
    for (const o of [{ finality: "PROVISIONAL" }, { state: "FUNDED" }, { factId: undefined }]) {
      const v = svc.receiptLegsView({ legs: [leg(), leg(o)] } as never);
      assert.equal(v.evidenced, false);
    }
    assert.equal(svc.receiptLegsView({ legs: [leg({ factId: undefined })] } as never).rows[0].eventRef, null);
  });
});
