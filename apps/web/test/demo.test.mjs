import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8");

test("/demo labels synthetic replay, orders reclaim states, explains eligibility", () => {
  const page = read("../app/demo/page.tsx");
  const replay = read("../src/ui/demo/replay.tsx");
  assert.ok(!replay.includes("Historical replay"), "fixture replay must not be called historical");
  assert.ok(replay.includes("<h3>Synthetic replay</h3>"));
  assert.ok(page.indexOf("Before reclaim") > 0 && page.indexOf("Before reclaim") < page.indexOf("After reclaim"));
  assert.match(page, /Immediate eligibility[\s\S]*Timed eligibility/);
  assert.doesNotMatch(read("../src/ui/home/sections.tsx"), /After 24 hours, one eligible reclaim/);
});
