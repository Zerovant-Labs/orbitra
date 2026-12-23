// Extra browser coverage on the same local stack as playwright-e2e.mjs:
//   the /judge preview writes nothing, asks no wallet and leaves a signed-in tab alone;
//   layout reflows at 360, 768, 1024 and 1440 px and at 200% zoom.
//
//   ORBITRA_PLAYWRIGHT_CORE=/path/to/playwright-core pnpm --filter @orbitra/web test:e2e:coverage
//
// Same optional variables as playwright-e2e.mjs. Chromium only; nothing leaves the machine.
import { launch, loadPlaywright, newContext } from "./browser.mjs";
import { SCREENS } from "./screens.mjs";
import { seed } from "./seed.mjs";
import { ORIGIN, buildAll, startStack } from "./stack.mjs";
import { installTestWalletStub } from "./test-wallet-stub.mjs";

const PUBLIC = ["/", "/product", "/how-it-works", "/integrations", "/developers", "/demo", "/judge", "/verify", "/security", "/status", "/about", "/privacy", "/terms", "/docs"];
const APP = ["", "/treasuries", "/accounts", "/policies", "/policies/new", "/agents", "/transfers", "/transfers/new", "/approvals", "/recovery", "/invoices", "/suppliers", "/incidents", "/ledger", "/audit", "/settings", ...SCREENS.map((s) => `/${s}`)];
// 200% zoom halves the CSS viewport and doubles the pixel ratio (1280x900 window).
const LAYOUTS = [
  ...[360, 768, 1024, 1440].map((width) => ({ label: `${width}px`, width, height: 900 })),
  { label: "200% zoom", width: 640, height: 450, scale: 2 },
];

const assert = (ok, msg) => {
  if (!ok) throw new Error(msg);
};

/** Page overflow, plus anything cut off past the right edge outside a horizontal scroller. */
const overflow = (page) => page.evaluate(() => {
  const width = document.documentElement.clientWidth;
  const scrolls = (el) => {
    for (let p = el.parentElement; p && p !== document.body && p !== document.documentElement; p = p.parentElement) {
      if (getComputedStyle(p).overflowX !== "visible") return true;
    }
    return false;
  };
  const cut = [...document.querySelectorAll("body :is(h1,h2,h3,p,a,button,input,select,textarea,table,td,li,pre,code)")]
    .filter((el) => {
      const box = el.getBoundingClientRect();
      // Off-canvas navigation and visually hidden text sit wholly outside; only partly visible boxes count.
      return box.width > 1 && box.left >= 0 && box.left < width && box.right > width + 1 && !scrolls(el);
    })
    .slice(0, 3)
    .map((el) => `${el.tagName.toLowerCase()}.${el.className} "${el.textContent.trim().slice(0, 30)}" right=${Math.round(el.getBoundingClientRect().right)}`);
  const page = document.documentElement.scrollWidth - width;
  return [...(page > 1 ? [`page scrolls sideways by ${page}px`] : []), ...cut];
});

/** Records every message any wallet connector could send, and every popup. */
async function watchWallet(context) {
  const asked = [];
  await context.exposeFunction("__orbitraWalletAsked", (what) => asked.push(what));
  await context.addInitScript(() => {
    window.addEventListener("message", (ev) => {
      if (ev.data?.source === "FREIGHTER_EXTERNAL_MSG_REQUEST") window.__orbitraWalletAsked(ev.data.type);
    });
    const open = window.open.bind(window);
    window.open = (...args) => {
      window.__orbitraWalletAsked(`window.open ${args[0]}`);
      return open(...args);
    };
  });
  return asked;
}

const stored = async (context, page) => JSON.stringify({
  cookies: (await context.cookies()).map((c) => [c.name, c.value]),
  storage: await page.evaluate(() => [{ ...localStorage }, { ...sessionStorage }]),
});

/** Presses every enabled control of the preview, over several passes so later steps unlock. */
async function driveEveryControl(page) {
  const main = page.locator("#main-content");
  let pressed = 0;
  for (let pass = 0; pass < 12; pass += 1) {
    for (const select of await main.locator("select:visible").all()) {
      const values = await select.locator("option").evaluateAll((o) => o.map((e) => e.value));
      await select.selectOption(values[pass % values.length]);
    }
    for (const button of await main.locator("button:visible:enabled").filter({ hasNotText: /reset|connect/i }).all()) {
      // A click can remove or disable the next button; that is not a failure here.
      if (await button.click({ timeout: 500 }).then(() => true, () => false)) pressed += 1;
    }
  }
  return pressed;
}

async function run({ browser, data }) {
  let failed = 0;
  const external = [];
  const check = async (name, fn) => {
    try {
      await fn();
      console.log(`PASS ${name}`);
    } catch (e) {
      failed += 1;
      console.log(`FAIL ${name}\n     ${String(e.message ?? e).split("\n").slice(0, 4).join(" ").slice(0, 900)}`);
    }
  };
  const go = async (page, route) => {
    await page.goto(route);
    await page.waitForLoadState("networkidle");
    await page.locator('#main-content [aria-busy="true"]').first().waitFor({ state: "detached" });
  };
  const signedIn = async (layout, ip) => {
    const context = await newContext(browser, layout, external);
    await context.setExtraHTTPHeaders({ "x-real-ip": ip });
    const wallet = await installTestWalletStub(context, data.keys.admin);
    const page = await context.newPage();
    page.setDefaultTimeout(10_000);
    await go(page, "/app/onboarding");
    await page.getByTestId("top-left-wallet-picker").click();
    await page.locator("dialog[open] button", { hasText: "Varial" }).first().click();
    const main = page.locator("#main-content");
    await main.getByText("Wallet: stellar:testnet").waitFor();
    if (await page.locator("dialog[open]").count()) await page.keyboard.press("Escape");
    await page.locator("dialog[open]").waitFor({ state: "detached" });
    await page.fill("#onb-org-id", data.org);
    await page.getByRole("button", { name: "Connect wallet", exact: true }).last().click();
    await page.getByRole("button", { name: "Verify wallet" }).click();
    await main.getByText("Verified", { exact: true }).first().waitFor();
    return { context, page, wallet };
  };

  await check("G06 preview makes no write, no wallet call, and leaves a signed-in tab unchanged", async () => {
    const { context, page: app, wallet } = await signedIn({ width: 1280, height: 900 }, "10.1.0.1");
    // In-app navigation keeps the session, which lives in page memory.
    await app.locator('a[href="/app/transfers"]').first().click();
    await app.waitForURL(/\/app\/transfers$/);
    await app.waitForLoadState("networkidle");
    await app.locator('#main-content [aria-busy="true"]').first().waitFor({ state: "detached" });
    const before = { text: await app.locator("#main-content").innerText(), stored: await stored(context, app), signed: wallet.signed };

    const asked = await watchWallet(context);
    const preview = await context.newPage();
    const writes = [];
    const apiCalls = [];
    for (const page of [app, preview]) {
      page.on("request", (r) => {
        if (!["GET", "HEAD", "OPTIONS"].includes(r.method())) writes.push(`${r.method()} ${r.url()}`);
        if (page === preview && new URL(r.url()).pathname.startsWith("/api/v1/")) apiCalls.push(r.url());
      });
    }
    preview.on("websocket", (s) => writes.push(`websocket ${s.url()}`));
    await go(preview, "/judge");
    const pages = context.pages().length;
    const previewBefore = await stored(context, preview); // sessionStorage is per tab
    const pressed = await driveEveryControl(preview);
    assert(pressed >= 10, `only ${pressed} preview controls pressed`);
    await preview.getByRole("button", { name: "Reset preview" }).click();
    await preview.waitForLoadState("networkidle");

    assert(writes.length === 0, `writes: ${writes.join(" | ")}`);
    assert(apiCalls.length === 0, `preview read the API: ${apiCalls.join(" | ")}`);
    assert(asked.length === 0, `wallet was contacted: ${asked.join(", ")}`);
    assert(wallet.signed === before.signed && wallet.refused === 0, "wallet was asked to sign");
    assert(context.pages().length === pages, "preview opened another window");
    const now = [await stored(context, app), await stored(context, preview)];
    assert(now[0] === before.stored, `signed-in tab cookies or storage changed: ${before.stored} -> ${now[0]}`);
    assert(now[1] === previewBefore, `preview changed cookies or storage: ${previewBefore} -> ${now[1]}`);
    await app.bringToFront();
    assert(new URL(app.url()).pathname === "/app/transfers", `signed-in tab moved to ${app.url()}`);
    const after = await app.locator("#main-content").innerText();
    assert(after === before.text, `signed-in tab content changed: ${JSON.stringify(before.text.slice(0, 250))} -> ${JSON.stringify(after.slice(0, 250))}`);
    assert(!/SIMULATED|INV-1042/.test(after), "simulated data reached the signed-in tab");
    await context.close();
  });

  let ip = 0;
  for (const layout of LAYOUTS) {
    const contextFor = async () => {
      const context = await browser.newContext({
        baseURL: ORIGIN,
        viewport: { width: layout.width, height: layout.height },
        deviceScaleFactor: layout.scale ?? 1,
        ignoreHTTPSErrors: true,
      });
      await context.route((url) => url.origin !== ORIGIN && url.protocol.startsWith("http"), (route) => route.abort());
      return context;
    };
    await check(`G09 ${layout.label} public pages fit`, async () => {
      const context = await contextFor();
      const page = await context.newPage();
      const bad = [];
      for (const route of PUBLIC) {
        await go(page, route);
        const found = await overflow(page);
        if (found.length) bad.push(`${route}: ${found.join("; ")}`);
      }
      await context.close();
      assert(bad.length === 0, bad.join(" | "));
    });
    await check(`G09 ${layout.label} workspace screens fit`, async () => {
      ip += 1;
      const { context, page } = await signedIn({ width: layout.width, height: layout.height }, `10.1.1.${ip}`);
      const bad = [];
      for (const route of APP) {
        // pushState keeps the in-memory session; a full load would sign out.
        await page.evaluate((to) => window.next.router.push(to), `/app${route}`);
        await page.waitForURL((u) => u.pathname === `/app${route}`);
        await page.waitForLoadState("networkidle");
        await page.locator('#main-content [aria-busy="true"]').first().waitFor({ state: "detached" });
        const found = await overflow(page);
        if (found.length) bad.push(`/app${route}: ${found.join("; ")}`);
      }
      await context.close();
      assert(bad.length === 0, bad.join(" | "));
    });
  }
  return failed;
}

loadPlaywright(); // fail before the build when no browser driver is available
if (process.env.ORBITRA_E2E_SKIP_BUILD !== "1") buildAll();
let stack;
let browser;
const stop = async () => {
  await browser?.close().catch(() => {});
  await stack?.stop();
};
for (const sig of ["SIGINT", "SIGTERM"]) process.once(sig, () => void stop().then(() => process.exit(130)));
try {
  stack = await startStack();
  const data = seed(stack.sql);
  await stack.startApi();
  browser = await launch(stack.tlsPort);
  const failed = await run({ browser, data });
  console.log(`${failed} failed`);
  if (failed) process.exitCode = 1;
} catch (e) {
  console.error(e);
  process.exitCode = 1;
} finally {
  await stop();
}
