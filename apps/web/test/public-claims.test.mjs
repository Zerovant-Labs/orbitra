import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { CCTP_WEB_PROOFS, RECLAIM_EXAMPLE } from "../src/cctp-proof.ts";
import { DISCLAIMER } from "../src/disclaimer.ts";

const read = (path) => readFile(new URL(path, import.meta.url), "utf8");

test("the exact disclaimer is on every public page and on the signing dialog", async () => {
  assert.equal(DISCLAIMER, "public testnet; unaudited; test assets only");
  assert.match(await read("../src/ui/public-shell.tsx"), /aria-label="Environment notice">\s*<strong>\{DISCLAIMER\}/);
  assert.match(await read("../src/confirm.tsx"), /\{DISCLAIMER\}/);
});

test("the /verify example and web proofs are the recorded ones, each naming its payment", async () => {
  const record = await read("../../../evidence/e01/testnet/cctp-web.md");
  assert.ok(record.includes(RECLAIM_EXAMPLE));
  for (const p of CCTP_WEB_PROOFS) {
    assert.ok(record.includes(p.url.split("/tx/")[1]), p.label);
    const intent = p.label.match(/ ([0-9a-f]{8})[ :]/)?.[1];
    assert.ok(intent && record.includes(intent), p.label);
  }
});

test("no public copy says every recovery waits a day", async () => {
  for (const file of ["../src/ui/home/hero-graph.tsx", "../app/product/page.tsx", "../src/ui/marketing/how-graph.tsx"]) {
    assert.doesNotMatch(await read(file), /reclaim(ed)? after 24 hours|24h timelock/);
  }
});

test("/demo never ends the recovery story at the rejection", async () => {
  const page = await read("../app/demo/page.tsx");
  assert.doesNotMatch(page, /Recorded ids=/);
  assert.match(page, /<Chain id="L03" \/>[\s\S]*<Chain id="L04" \/>/);
});

test("a closed claim names who received the money and offers no further action", async () => {
  const src = await read("../src/ui/demo/guided.tsx");
  assert.match(src, /s\.phase === "CLAIM" \? \(/);
  assert.doesNotMatch(src, /s\.phase === "CLAIM" \|\| s\.phase === "CLOSED"/);
  assert.match(src, /received \$\{usdc\(books\.reclaimed\)\} on Sepolia/);
  assert.match(src, /Previous example/);
});

test("hero links never wait for an entrance fade, and the splash can be skipped", async () => {
  const motion = await read("../src/motion/motion-layer.tsx");
  const line = motion.split("\n").find((l) => l.includes('".hero-lead,.hero-buttons"'));
  assert.ok(line && !line.includes("opacity"));
  assert.match(await read("../src/ui/preloader.tsx"), /addEventListener\("keydown",skip/);
});
