import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const read = (path) => readFile(new URL(path, import.meta.url), "utf8");

test("quick preview is simulated, offline and linked from home", async () => {
  const sources = await Promise.all(
    ["../app/judge/page.tsx", "../src/ui/demo/preview.tsx", "../src/ui/demo/replay.tsx", "../src/ui/demo/journey.ts", "../src/ui/demo/guided.tsx"].map(read),
  );
  assert.match(sources[1], /SIMULATED/);
  for (const source of sources) {
    assert.doesNotMatch(source, /fetch\(|sendBeacon|XMLHttpRequest|WebSocket|localStorage|wallet-controller|from "[^"]*(client|session|wallet)"/);
  }
  assert.match(await read("../app/page.tsx"), /href="\/judge"/);
});
