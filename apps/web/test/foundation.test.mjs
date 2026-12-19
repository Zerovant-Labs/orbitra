import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

test("foundation page exposes its operational status", async () => {
  const page = await readFile(new URL("../src/ui/public-shell.tsx", import.meta.url), "utf8");
  assert.match(page, /Treasury operations are unavailable/);
});
