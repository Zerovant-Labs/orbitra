// Browser end-to-end run: scratch Postgres 17 + orbitra-api + production web build, all on 127.0.0.1.
//
//   ORBITRA_PLAYWRIGHT_CORE=/path/to/playwright-core pnpm --filter @orbitra/web test:e2e
//
// Optional: ORBITRA_AXE_CORE=/path/to/axe-core      accessibility rules
//           ORBITRA_E2E_OUT=/path/outside/the/repo  results.json and screenshots
//           ORBITRA_E2E_SKIP_BUILD=1                reuse the last TESTNET web build and API binary
// The run needs no live network: provider URLs point at a closed loopback port. Its results are local evidence only.
import fs from "node:fs";
import path from "node:path";
import { launch, loadPlaywright } from "./e2e/browser.mjs";
import { DEFERRED_STEPS, runSuite } from "./e2e/suite.mjs";
import { buildAll, startStack } from "./e2e/stack.mjs";
import { seed } from "./e2e/seed.mjs";

const out = process.env.ORBITRA_E2E_OUT;
if (out) fs.mkdirSync(out, { recursive: true });
const { version } = loadPlaywright(); // fail before the build when no browser driver is available
if (process.env.ORBITRA_E2E_SKIP_BUILD !== "1") buildAll();

let stack;
let browser;
const stop = async () => {
  await browser?.close().catch(() => {});
  await stack?.stop();
};
for (const sig of ["SIGINT", "SIGTERM"]) process.once(sig, () => void stop().then(() => process.exit(130)));

let results = [];
try {
  stack = await startStack();
  const data = seed(stack.sql);
  await stack.startApi();
  browser = await launch(stack.tlsPort);
  const versions = { ...stack.versions, playwrightCore: version, chromium: browser.version(), node: process.version };
  results = await runSuite({ browser, stack, data, shots: out });
  if (out) fs.writeFileSync(path.join(out, "results.json"), `${JSON.stringify({ versions, results, deferred: DEFERRED_STEPS }, null, 2)}\n`);
} catch (e) {
  console.error(e);
  if (stack) console.error(stack.logs.api.slice(-2_000), stack.logs.web.slice(-2_000));
  process.exitCode = 1;
} finally {
  await stop();
}
for (const d of DEFERRED_STEPS) console.log(`DEFERRED ${d.id} ${d.step} (${d.result})`);
const failed = results.filter((r) => r.result === "FAIL").length;
console.log(`${results.length - failed} passed, ${failed} failed, ${DEFERRED_STEPS.length} deferred`);
if (failed || results.length === 0) process.exitCode = 1;
