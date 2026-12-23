import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

test("request bodies send EVM addresses in lowercase", () => {
  const src = readFileSync(new URL("../src/session.ts", import.meta.url), "utf8");
  const fn = src.match(/export function lowercaseEvmAddress\(_key: string, value: unknown\): unknown \{\n  return (.+);\n\}/);
  assert.ok(fn, "replacer is defined");
  const lower = new Function("_key", "value", `return ${fn[1]};`);
  assert.equal(lower("", "0x06408059F448f2d12Ad66e95E17d1411C34be296"), "0x06408059f448f2d12ad66e95e17d1411c34be296");
  assert.equal(lower("", "GABC"), "GABC");
  assert.ok(src.includes("JSON.stringify(options.body, lowercaseEvmAddress)"));
});
