import test from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { parseSettlement, verifySettlement } from "../src/index.ts";

const dir = new URL("../../../spec/fixtures/public-settlement/", import.meta.url);
const read = (file: string) => JSON.parse(readFileSync(new URL(file, dir), "utf8"));

function set(target: Record<string, unknown>, path: string, value: unknown): void {
  const [head, ...rest] = path.split(".") as [string, ...string[]];
  if (rest.length === 0) target[head] = value;
  else set(target[head] as Record<string, unknown>, rest.join("."), value);
}

test("shared parity cases", () => {
  const { cases } = read("parity/cases.json");
  assert.ok(cases.length >= 18);
  for (const c of cases) {
    const receipt = read(c.base ?? "recovered-rejection.json");
    for (const [path, value] of Object.entries(c.set)) set(receipt, path, value);
    const { currentFinality, ...report } = verifySettlement(parseSettlement(receipt), c.expected);
    assert.equal(currentFinality, "NOT_ESTABLISHED");
    assert.deepEqual(report, c.want, c.name);
  }
});

test("every recorded fixture is consistent", () => {
  for (const file of readdirSync(dir).filter((f) => f.endsWith(".json"))) {
    assert.deepEqual(verifySettlement(parseSettlement(read(file))).reasons, [], file);
  }
});

test("malformed responses are rejected", () => {
  for (const [path, value] of [["version", 2], ["amounts.net", "1.5"], ["amounts.net", "01"], ["disposition.holder", "NOBODY"], ["nextAction", null]] as const) {
    const receipt = read("recovered-rejection.json");
    set(receipt, path, value);
    assert.throws(() => parseSettlement(receipt), TypeError, path);
  }
});
