import assert from "node:assert/strict";
import test from "node:test";
import { proxyOrbitraApi } from "../src/upstream.ts";

test("proxy lets invoice PDFs past 64 KiB, and nothing else", async (t) => {
  process.env.ORBITRA_API_UPSTREAM = "http://127.0.0.1:1";
  t.mock.method(globalThis, "fetch", async () => new Response("{}", { status: 201 }));
  const send = async (path, size) =>
    (await proxyOrbitraApi(new Request("http://web" + path, { method: "POST", body: new Uint8Array(size) }), path)).status;
  const pdf = "/api/v1/treasuries/t1/attachments";
  assert.equal(await send(pdf, 200_000), 201);
  assert.equal(await send(pdf, 5 * 1024 * 1024 + 1), 413);
  assert.equal(await send("/api/v1/treasuries/t1/invoices", 65_537), 413);
});
