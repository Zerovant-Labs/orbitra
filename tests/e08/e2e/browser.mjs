// Playwright is deliberately not a repository dependency. Point ORBITRA_PLAYWRIGHT_CORE at an installed
// playwright-core package whose browser revision is in the local Playwright cache.
import path from "node:path";
import { createRequire } from "node:module";
import { HOST, ORIGIN, webDir } from "./stack.mjs";

const require = createRequire(path.join(webDir, "package.json"));

export function loadPlaywright() {
  const from = process.env.ORBITRA_PLAYWRIGHT_CORE || "playwright-core";
  try {
    return { chromium: require(from).chromium, version: require(path.join(from, "package.json")).version };
  } catch (e) {
    throw new Error(`playwright-core not loadable from "${from}"; set ORBITRA_PLAYWRIGHT_CORE to its directory (${e.message})`);
  }
}

/** Accessibility engine: the pinned axe-core dev dependency; ORBITRA_AXE_CORE overrides its directory. */
export const axePath = () =>
  process.env.ORBITRA_AXE_CORE ? path.join(process.env.ORBITRA_AXE_CORE, "axe.min.js") : require.resolve("axe-core/axe.min.js");

export const launch = (tlsPort) =>
  loadPlaywright().chromium.launch({
    headless: true,
    args: [`--host-resolver-rules=MAP ${HOST} 127.0.0.1:${tlsPort}, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`],
  });

export async function newContext(browser, { width, height }, external = []) {
  const context = await browser.newContext({
    baseURL: ORIGIN,
    viewport: { width, height },
    ignoreHTTPSErrors: true,
    hasTouch: width < 600,
    isMobile: width < 600,
  });
  // No request may leave the machine: record it and drop it.
  await context.route((url) => url.origin !== ORIGIN && url.protocol.startsWith("http"), (route) => {
    external.push(route.request().url());
    return route.abort();
  });
  return context;
}
