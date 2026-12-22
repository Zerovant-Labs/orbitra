import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { OrbitraR3Client } from "../src/r3.ts";

// operationId -> verb and path template, read line by line from the spec.
function operations() {
  const out = new Map<string, { verb: string; path: string }>();
  let path = "";
  let verb = "";
  for (const line of readFileSync(new URL("../../../spec/openapi.yaml", import.meta.url), "utf8").split("\n")) {
    const key = line.trim().replace(/:$/, "").replace(/^['"]|['"]$/g, "");
    if (line.startsWith("  /")) path = key;
    else if (["get", "post", "put", "delete", "patch"].includes(key)) verb = key.toUpperCase();
    else if (key.startsWith("operationId:")) out.set(key.slice("operationId:".length).trim(), { verb, path });
  }
  return out;
}

test("every Rust service operation exists in the TypeScript client with the spec verb and path", async () => {
  // The Rust list is the shared inventory; crates/sdk/tests/spec_parity.rs checks it the same way.
  const rust = readFileSync(new URL("../../../crates/sdk/tests/spec_parity.rs", import.meta.url), "utf8");
  const ids = [...rust.matchAll(/check\("(\w+)"\);/g)].map((m) => m[1]);
  assert.ok(ids.length >= 100);
  const ops = operations();
  const seen: { verb: string; path: string }[] = [];
  const client = new OrbitraR3Client({
    baseUrl: "http://127.0.0.1:8087",
    csrf: `0x${"0".repeat(63)}3`,
    fetch: async (input, init) => {
      seen.push({ verb: init?.method ?? "GET", path: new URL(String(input)).pathname });
      return new Response("{}", { status: 200, headers: { "content-type": "application/json" } });
    },
  });
  for (const id of ids) {
    const op = ops.get(id);
    assert.ok(op, id);
    const method = (client as unknown as Record<string, (...args: unknown[]) => Promise<unknown>>)[id];
    assert.equal(typeof method, "function", id);
    const pathArgs = op.path.match(/\{\w+\}/g)?.length ?? 0;
    const args: unknown[] = [...Array(pathArgs).fill("1"), {}, {}, {}];
    seen.length = 0;
    await method.apply(client, args).catch(() => {}); // response decoding is not under test
    const [sent] = seen;
    assert.ok(sent, `${id} sent no request`);
    const want = new RegExp(`^${op.path.replace(/\{\w+\}/g, "[^/]+")}$`);
    assert.equal(sent.verb, op.verb, id);
    assert.match(sent.path, want, id);
  }
});
