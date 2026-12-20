import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

test("foundation page exposes its operational status", async () => {
  const shell = await readFile(new URL("../src/ui/public-shell.tsx", import.meta.url), "utf8");
  assert.match(shell, /Treasury operations are unavailable/);
});
