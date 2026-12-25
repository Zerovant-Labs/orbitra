import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const read = (path) => readFile(new URL(path, import.meta.url), "utf8");

test("quick preview is simulated, offline and linked from home", async () => {
  const sources = await Promise.all(
    ["../app/judge/page.tsx", "../src/ui/demo/preview.tsx", "../src/ui/demo/replay.tsx", "../src/ui/demo/journey.ts", "../src/ui/demo/guided.tsx", "../src/ui/demo/proof.tsx", "../src/ui/demo/case.tsx", "../src/ui/verify/settlement.tsx", "../src/settlement.ts", "../src/settlement-cases.ts"].map(read),
  );
  assert.match(sources[1], /SIMULATED/);
  for (const source of sources) {
    assert.doesNotMatch(source, /fetch\(|sendBeacon|XMLHttpRequest|WebSocket|localStorage|wallet-controller|from "[^"]*(client|session|wallet)"/);
  }
  assert.match(await read("../app/page.tsx"), /href="\/judge"/);
});

test("historical proof panel matches the recorded evidence", async () => {
  const panel = await read("../src/ui/demo/proof.tsx");
  assert.match(panel, /HISTORICAL TESTNET/);
  const shown = [...panel.matchAll(/hash: "([^"]+)"/g)].map((m) => m[1]);
  const records = await Promise.all(["L03", "L04"].map(async (id) => JSON.parse(await read(`../../../evidence/lead/live/${id}.json`))));
  assert.deepEqual(shown, records.flatMap((r) => r.txHashes));
  for (const r of records) assert.ok(panel.includes(r.observedAt) && panel.includes(r.commit));
});

test("the first-load curtain does not cover /judge", async () => {
  const { readFile } = await import("node:fs/promises");
  const src = await readFile(new URL("../src/ui/preloader.tsx", import.meta.url), "utf8");
  assert.match(src, /location\.pathname==="\/judge"\)\{el\.style\.display="none"/);
});
