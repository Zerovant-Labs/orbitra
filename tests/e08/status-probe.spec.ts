import assert from "node:assert/strict";
import test from "node:test";
import { probe } from "../../apps/web/src/probe.ts";

const reply = (body: string, status: number) => (async () => new Response(body, { status })) as typeof fetch;

test("status probe separates degraded, proxy error, non-JSON and timeout from OK", async () => {
  const cases: [typeof fetch, string, RegExp][] = [
    [reply('{"status":"OK"}', 200), "OK", /200/],
    [reply('{"status":"DEGRADED"}', 503), "DEGRADED", /503/],
    [reply('{"status":"OK"}', 500), "DEGRADED", /500/],
    [reply('{"code":"DEPENDENCY_UNAVAILABLE"}', 503), "UNKNOWN", /DEPENDENCY_UNAVAILABLE/],
    [reply("<html>", 200), "UNKNOWN", /not JSON/],
    [reply("null", 200), "UNKNOWN", /without a status/],
    [(async () => { throw new DOMException("t", "TimeoutError"); }) as typeof fetch, "UNKNOWN", /timed out/],
  ];
  for (const [fetcher, status, reason] of cases) {
    const got = await probe("/readyz", fetcher);
    assert.equal(got.status, status);
    assert.match(got.reason, reason);
  }
});
