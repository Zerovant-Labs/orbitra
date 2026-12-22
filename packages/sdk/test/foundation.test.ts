import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  CONTRACT_ERRORS,
  DEFAULT_TERMINAL_STATUSES,
  IdempotencyGuard,
  IntentPoller,
  Orbitra,
  OrbitraError,
  OrbitraUnavailableError,
  POLL_BACKOFF_AFTER_MS,
  POLL_FAST_INTERVAL_MS,
  POLL_MAX_DURATION_MS,
  POLL_SLOW_INTERVAL_MS,
  deriveIdempotencyKey,
  pollIntent,
} from "../src/index.ts";

test("foundation SDK fails closed", async () => {
  await assert.rejects(new Orbitra().capabilities(), OrbitraUnavailableError);
});

function jsonResp(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function makeFakeClock() {
  let now = 0;
  const sleeps: number[] = [];
  return {
    nowMs: () => now,
    sleep: async (ms: number) => {
      sleeps.push(ms);
      now += ms;
    },
    sleeps,
    elapsed: () => now,
  };
}

function makePollMockClient(getStatus: () => string): Orbitra {
  return new Orbitra({
    baseUrl: "http://127.0.0.1:18087",
    fetch: async (input) => {
      const url = new URL(typeof input === "string" ? input : input.toString());
      if (url.pathname.endsWith("/timeline")) {
        return jsonResp(200, { items: [], next: "END" });
      }
      if (url.pathname.endsWith("/receipt")) {
        return jsonResp(200, {
          id: "00000000-0000-4000-8000-000000000901",
          orgId: "00000000-0000-4000-8000-000000000001",
          intentId: "00000000-0000-4000-8000-000000000077",
          messageId: "00000000-0000-4000-8000-000000000902",
          txId: "00000000-0000-4000-8000-000000000903",
          asset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238",
          actual: "995000",
          fee: "5000",
          beneficiary: "0x1212121212121212121212121212121212121212",
          observedAt: "2026-12-17T00:00:00Z",
        });
      }
      return jsonResp(200, {
        id: "00000000-0000-4000-8000-000000000077",
        orgId: "00000000-0000-4000-8000-000000000001",
        treasuryId: "00000000-0000-4000-8000-000000000002",
        quoteId: "00000000-0000-4000-8000-000000000003",
        policyId: "00000000-0000-4000-8000-000000000004",
        proposerId: "00000000-0000-4000-8000-000000000005",
        nonce: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        digest: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        deadline: "2026-12-17T01:00:00Z",
        status: getStatus(),
        revision: 1,
      });
    },
  });
}

test("exports POLL_* constants and terminal status set", () => {
  assert.equal(POLL_FAST_INTERVAL_MS, 5_000);
  assert.equal(POLL_BACKOFF_AFTER_MS, 120_000);
  assert.equal(POLL_SLOW_INTERVAL_MS, 30_000);
  assert.equal(POLL_MAX_DURATION_MS, 1_800_000);
  assert.equal(DEFAULT_TERMINAL_STATUSES.has("COMPLETED"), true);
});

test("deriveIdempotencyKey is deterministic and attempt-scoped", () => {
  const k0 = deriveIdempotencyKey("submit", "int_1", "0xaa", 0);
  assert.equal(k0, deriveIdempotencyKey("submit", "int_1", "0xaa", 0));
  assert.notEqual(k0, deriveIdempotencyKey("submit", "int_1", "0xaa", 1));
});

test("IdempotencyGuard replays cache and throws 409 IDEMPOTENCY_MISMATCH", async () => {
  const guard = new IdempotencyGuard();
  const key = deriveIdempotencyKey("submit", "int_2", "0xbb", 0);
  let runs = 0;
  const first = await guard.execute("submit", key, { amount: "100" }, async () => ({ run: ++runs }));
  const replay = await guard.execute("submit", key, { amount: "100" }, async () => ({ run: ++runs }));
  assert.deepEqual(replay, first);
  assert.equal(runs, 1);

  await assert.rejects(
    () => guard.execute("submit", key, { amount: "250" }, async () => ({ run: ++runs })),
    (err: unknown) => {
      assert.ok(err instanceof OrbitraError);
      assert.equal(err.status, 409);
      assert.equal(err.code, "IDEMPOTENCY_MISMATCH");
      return true;
    },
  );
});

test("pollIntent reaches TERMINAL, stops on RECOVERABLE when enabled, backs off, and stops on HIDDEN_TAB/TIMEOUT", async () => {
  const queue = ["ACTION_PENDING", "COMPLETED"];
  const c1 = makeFakeClock();
  const snap1 = await pollIntent(makePollMockClient(() => queue.shift() ?? "COMPLETED"), {
    intentId: "00000000-0000-4000-8000-000000000077",
    nowMs: c1.nowMs,
    sleep: c1.sleep,
    isHidden: () => false,
  });
  assert.equal(snap1.stopReason, "TERMINAL");
  assert.deepEqual(c1.sleeps, [5_000]);

  const c2 = makeFakeClock();
  const recQueue = ["ACTION_PENDING", "RECOVERABLE", "COMPLETED"];
  const poller = new IntentPoller(makePollMockClient(() => recQueue.shift() ?? "COMPLETED"), {
    intentId: "00000000-0000-4000-8000-000000000077",
    stopOnRecoverable: true,
    nowMs: c2.nowMs,
    sleep: c2.sleep,
    isHidden: () => false,
  });
  const snap2 = await poller.start();
  assert.equal(snap2.stopReason, "TERMINAL");
  assert.equal(snap2.intent?.status, "RECOVERABLE");
  assert.equal(c2.sleeps.length, 1);

  const c3 = makeFakeClock();
  const snap3 = await pollIntent(
    makePollMockClient(() => (c3.sleeps.includes(30_000) ? "COMPLETED" : "ACTION_PENDING")),
    {
      intentId: "00000000-0000-4000-8000-000000000077",
      backoffAfterMs: 120_000,
      nowMs: c3.nowMs,
      sleep: c3.sleep,
      isHidden: () => false,
    },
  );
  assert.equal(snap3.stopReason, "TERMINAL");
  assert.equal(c3.sleeps[0], 5_000);
  assert.equal(c3.sleeps.at(-1), 30_000);
  assert.ok(c3.elapsed() >= 150_000);

  const c4 = makeFakeClock();
  const hiddenSnap = await pollIntent(makePollMockClient(() => "ACTION_PENDING"), {
    intentId: "00000000-0000-4000-8000-000000000077",
    nowMs: c4.nowMs,
    sleep: c4.sleep,
    isHidden: () => true,
  });
  assert.equal(hiddenSnap.stopReason, "HIDDEN_TAB");

  const c5 = makeFakeClock();
  const timedOut = await pollIntent(makePollMockClient(() => "ACTION_PENDING"), {
    intentId: "00000000-0000-4000-8000-000000000077",
    maxDurationMs: 12_000,
    nowMs: c5.nowMs,
    sleep: c5.sleep,
    isHidden: () => false,
  });
  assert.equal(timedOut.stopReason, "TIMEOUT");
  assert.ok(c5.elapsed() >= 12_000);
});

test("CONTRACT_ERRORS matches the treasury policy contract enum", () => {
  const src = readFileSync(
    new URL("../../../contracts/stellar/treasury-policy/src/storage.rs", import.meta.url),
    "utf8",
  );
  const body = /pub enum ContractError \{([^}]*)\}/.exec(src)![1]!;
  const want = [...body.matchAll(/(\w+) = (\d+),/g)].map((m) => [m[2], m[1]]);
  assert.equal(want.length, 18);
  assert.deepEqual(Object.entries(CONTRACT_ERRORS).map(([n, e]) => [n, e!.name]), want);
  assert.equal(CONTRACT_ERRORS[17]?.code, "INVALID_REQUEST");
  assert.equal(CONTRACT_ERRORS[18]?.code, "STALE_QUOTE");
  assert.equal(CONTRACT_ERRORS[19], undefined);
});

test("incident methods match spec fixtures, send mutation headers and map errors", async () => {
  const fixtures = JSON.parse(readFileSync(new URL("../../../spec/fixtures/http.json", import.meta.url), "utf8"));
  const id = "00000000-0000-4000-8000-000000000001";
  const headers = fixtures.assignIncident.headers;
  let op = "";
  let query = "";
  let fail: { status: number; code: string } | undefined;
  const client = new Orbitra({
    baseUrl: "http://127.0.0.1:18087",
    sleep: async () => {},
    fetch: async (input, init) => {
      const fx = fixtures[op];
      const url = new URL(String(input));
      const h = new Headers(init?.headers);
      assert.equal(init?.method, fx.method);
      assert.equal(url.pathname, fx.path);
      assert.equal(url.search, query);
      assert.equal(h.get("idempotency-key"), fx.headers["Idempotency-Key"] ?? null);
      assert.equal(h.get("x-orbitra-csrf"), fx.headers["X-Orbitra-CSRF"] ?? null);
      if (init?.method === "POST") assert.deepEqual(JSON.parse(String(init.body)), fx.body);
      return fail
        ? jsonResp(fail.status, { code: fail.code, message: "m", nextStep: "n", retryable: false, traceId: id })
        : jsonResp(fx.status, fx.response);
    },
  });
  const calls: Record<string, () => Promise<unknown>> = {
    incidents: () => client.incidents({ path: { treasuryId: id }, query: { cursor: "c1", q: "open" } }),
    assignIncident: () =>
      client.assignIncident({ path: { treasuryId: id }, headers, body: fixtures.assignIncident.body }),
    resolveIncident: () =>
      client.resolveIncident({ path: { treasuryId: id, incidentId: id }, headers, body: fixtures.resolveIncident.body }),
  };
  for (const [name, call] of Object.entries(calls)) {
    op = name;
    query = name === "incidents" ? "?cursor=c1&q=open" : "";
    fail = undefined;
    assert.deepEqual(await call(), fixtures[name].response);
    fail = { status: 409, code: "STATE_CONFLICT" };
    await assert.rejects(
      call,
      (e: unknown) => e instanceof OrbitraError && e.status === 409 && e.code === "STATE_CONFLICT" && e.traceId === id,
    );
    fail = { status: 503, code: "DEPENDENCY_UNAVAILABLE" };
    await assert.rejects(call, OrbitraUnavailableError);
  }
});
