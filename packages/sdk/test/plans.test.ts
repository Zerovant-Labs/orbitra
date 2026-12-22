import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { Orbitra, receiptLegsComplete, type Leg, type Receipt, type ReceiptLeg } from "../src/index.ts";

const spec = readFileSync(new URL("../../../spec/openapi.yaml", import.meta.url), "utf8");
const fixtures = JSON.parse(readFileSync(new URL("../../../spec/fixtures/http.json", import.meta.url), "utf8")) as Record<
  string,
  { path: string; method: string; headers: Record<string, string>; body?: unknown; status: number; response: unknown }
>;

test("fixture keys equal spec operationIds (no hard-coded count)", () => {
  const ops = [...spec.matchAll(/^\s+operationId: (\w+)$/gm)].map((x) => x[1]).sort();
  assert.deepEqual(Object.keys(fixtures).sort(), ops);
});

test("plan/allocation methods match spec fixtures", async () => {
  let current = "";
  const client = new Orbitra({
    baseUrl: "http://127.0.0.1:18087",
    fetch: async (input, init) => {
      const fx = fixtures[current]!;
      const u = new URL(typeof input === "string" ? input : input.toString());
      assert.equal(u.pathname, fx.path);
      assert.equal(init?.method, fx.method);
      const body = init?.body ? JSON.parse(String(init.body)) : undefined;
      if (fx.body && Object.keys(fx.body as object).length > 0) assert.deepEqual(body, fx.body);
      else assert.equal(body, undefined);
      return new Response(JSON.stringify(fx.response), { status: fx.status, headers: { "content-type": "application/json" } });
    },
    csrf: fixtures.createPlan!.headers["X-Orbitra-CSRF"] as `0x${string}`,
  });
  const path = (n: string) => ({ treasuryId: "00000000-0000-4000-8000-000000000001", [n]: "00000000-0000-4000-8000-000000000001" });
  const headers = { "Idempotency-Key": "00000000-0000-4000-8000-000000000002" };
  current = "createPlan";
  const plan = await client.createPlan({
    path: path("invoiceId") as never,
    headers,
    body: (fixtures.createPlan!.body as never),
  });
  assert.equal(plan.legs[0]!.fixed, "1000000");
  assert.equal(plan.legs[0]!.bps, undefined);
  current = "bindPlan";
  assert.equal((await client.bindPlan({ path: path("planId") as never, headers, body: fixtures.bindPlan!.body as never })).revision, 1);
  current = "reserveAllocation";
  assert.equal(
    (await client.reserveAllocation({ path: path("invoiceId") as never, headers, body: fixtures.reserveAllocation!.body as never })).state,
    "HELD",
  );
  current = "checkAllocationDispatchable";
  assert.equal((await client.checkAllocationDispatchable({ path: path("allocationId") as never, headers })).accepted, true);
});

const leg = (over: Partial<ReceiptLeg> = {}): ReceiptLeg => ({
  legId: "0x01",
  beneficiary: "b",
  net: "1",
  scale: 7,
  asset: "a",
  state: "FUNDED",
  finality: "FINAL",
  attempt: 1,
  ...over,
});

test("receiptLegsComplete mirrors rail-common rule (mutations)", () => {
  assert.equal(receiptLegsComplete(undefined), false);
  assert.equal(receiptLegsComplete([]), false);
  assert.equal(receiptLegsComplete([leg()]), true);
  assert.equal(receiptLegsComplete([leg({ finality: "UNKNOWN" })]), false);
  assert.equal(receiptLegsComplete([leg({ finality: "PROVISIONAL" })]), true);
  assert.equal(receiptLegsComplete([leg({ beneficiary: "" })]), false);
  assert.equal(receiptLegsComplete([leg({ legId: "" })]), false);
  assert.equal(receiptLegsComplete(Array.from({ length: 6 }, () => leg())), false);
  assert.equal(receiptLegsComplete(Array.from({ length: 5 }, () => leg())), true);
});

test("types: optional Leg fixed/bps and Receipt.legs; v1 shapes still typecheck", () => {
  const a: Leg = { position: 1, beneficiary: "b", payeeVersionId: "p", minimum: "1", bps: 10 };
  const b: Leg = { position: 1, beneficiary: "b", payeeVersionId: "p", minimum: "1", fixed: "1" };
  const v1: Receipt = {
    id: "i", orgId: "o", intentId: "n", messageId: "m", txId: "t", asset: "a", actual: "1", fee: "0", beneficiary: "b", observedAt: "t",
  };
  assert.ok(a.bps === 10 && b.fixed === "1" && v1.legs === undefined);
  assert.equal(receiptLegsComplete(({ ...v1, legs: [leg()] } as Receipt).legs), true);
});
