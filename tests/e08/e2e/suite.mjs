// Journeys J01 to J10 against the real API, once per viewport. A failing check is recorded and the run continues.
import fs from "node:fs";
import path from "node:path";
import { axePath, newContext } from "./browser.mjs";
import { ORIGIN } from "./stack.mjs";
import { PUBNET, TESTNET, installTestWalletStub, newKey } from "./test-wallet-stub.mjs";
import { BENEFICIARY } from "./seed.mjs";
import { SCREENS, runScreens } from "./screens.mjs";

export const DEFERRED = "deferred: development stage, external verification pending";
export const VIEWPORTS = [
  { label: "desktop", width: 1280, height: 900 },
  { label: "mobile", width: 390, height: 844 },
];
const PUBLIC = ["/", "/product", "/how-it-works", "/integrations", "/developers", "/demo", "/security", "/status", "/about", "/privacy", "/terms", "/docs"];
const APP = ["", "/treasuries", "/accounts", "/policies", "/policies/new", "/agents", "/transfers", "/transfers/new", "/approvals", "/recovery", "/invoices", "/suppliers", "/incidents", "/ledger", "/audit", "/settings", ...SCREENS.map((s) => `/${s}`)];
const COMPLETE = /\bCOMPLETED\b|[Pp]ayment (is )?complete/;

const assert = (ok, msg) => {
  if (!ok) throw new Error(msg);
};

export async function runSuite({ browser, stack, data, shots }) {
  const results = [];
  const external = [];
  let client = 0;

  for (const vp of VIEWPORTS) {
    const contexts = [];
    const check = async (id, name, fn) => {
      const started = Date.now();
      let row;
      try {
        await fn();
        row = { id, viewport: vp.label, name, result: "PASS" };
      } catch (e) {
        row = { id, viewport: vp.label, name, result: "FAIL", detail: String(e.message ?? e).split("\n").slice(0, 4).join(" ").slice(0, 600) };
      }
      row.ms = Date.now() - started;
      results.push(row);
      console.log(`${row.result} ${vp.label} ${id} ${name}${row.detail ? `\n     ${row.detail}` : ""}`);
    };
    const shot = (page, name) => shots && page.screenshot({ path: path.join(shots, `${vp.label}-${name}.png`), fullPage: true });

    /** Fresh browser profile with its own test wallet, client address and error log. */
    const open = async (keypair) => {
      const context = await newContext(browser, vp, external);
      contexts.push(context);
      client += 1;
      await context.setExtraHTTPHeaders({ "x-real-ip": `10.0.0.${client}` });
      const wallet = keypair ? await installTestWalletStub(context, keypair) : null;
      const page = await context.newPage();
      page.setDefaultTimeout(10_000);
      const errors = [];
      page.on("pageerror", (e) => errors.push(`${page.url()} ${e.message}`));
      page.on("console", (m) => m.type() === "error" && errors.push(`${page.url()} ${m.text()} ${m.location().url}`));
      return { context, page, wallet, errors };
    };
    const main = (page) => page.locator("#main-content");
    const settle = async (page) => {
      await page.locator('#main-content [aria-busy="true"]').first().waitFor({ state: "detached" });
    };
    const go = async (page, route) => {
      await page.goto(`/app${route}`);
      await page.waitForLoadState("networkidle");
      await settle(page);
    };
    const pickWallet = async (page) => {
      await page.getByTestId("top-left-wallet-picker").click();
      await page.locator("dialog[open] button", { hasText: "Varial" }).first().click();
    };
    const connectWallet = async (page) => {
      await pickWallet(page);
      await main(page).getByText("Wallet: stellar:testnet").waitFor();
      if (await page.locator("dialog[open]").count()) await page.keyboard.press("Escape");
      await page.locator("dialog[open]").waitFor({ state: "detached" });
    };
    const beginLogin = async (page, org) => {
      await go(page, "/onboarding");
      await connectWallet(page);
      await page.fill("#onb-org-id", org);
      await page.getByRole("button", { name: "Connect wallet", exact: true }).last().click();
    };
    const verified = (page) => main(page).getByText("Verified", { exact: true }).first();
    const signIn = async (page, org = data.org) => {
      await beginLogin(page, org);
      await page.getByRole("button", { name: "Verify wallet" }).click();
      await verified(page).waitFor();
    };
    const visibleIntent = (page, id) => main(page).getByText(id.slice(-6)).first();

    /* ---------------------------------------------------------------- public site */
    const anon = await open();
    const links = new Map();
    const anchors = new Map(); // ids in the rendered page; the docs body is filled in by the browser
    for (const route of PUBLIC) {
      await check("PUB", `${route} loads clean`, async () => {
        anon.errors.length = 0;
        const res = await anon.page.goto(route);
        await anon.page.waitForLoadState("networkidle");
        assert(res.status() === 200, `status ${res.status()}`);
        const facts = await anon.page.evaluate(() => ({
          h1: document.querySelectorAll("h1").length,
          mains: document.querySelectorAll("main").length,
          overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
          brand: /orbitra/i.test(document.title),
          dead: [...document.querySelectorAll("a")].filter((a) => ["", "#", null].includes(a.getAttribute("href"))).map((a) => a.textContent.trim()),
          links: [...document.querySelectorAll("a[href]")].map((a) => a.href),
          ids: [...document.querySelectorAll("[id]")].map((e) => e.id),
        }));
        anchors.set(route, new Set(facts.ids));
        for (const l of facts.links) links.set(l, route);
        assert(facts.h1 === 1, `${facts.h1} h1 elements`);
        assert(facts.mains === 1, `${facts.mains} main landmarks`);
        assert(facts.overflow <= 1, `horizontal overflow ${facts.overflow}px`);
        assert(facts.brand, "title lacks Orbitra");
        assert(facts.dead.length === 0, `links without a destination: ${facts.dead.join(", ")}`);
        // This stack runs no indexer, so /status correctly observes a 503 from /readyz.
        const errors = anon.errors.filter((e) => !(route === "/status" && /status of 503 .*\/readyz$/.test(e)));
        assert(errors.length === 0, errors.join(" | "));
      });
    }
    await check("PUB", "every internal link and anchor resolves", async () => {
      const broken = [];
      const pages = new Map();
      for (const [href, from] of links) {
        const url = new URL(href);
        if (url.origin !== ORIGIN) continue;
        if (!pages.has(url.pathname)) {
          pages.set(url.pathname, await anon.page.evaluate(async (u) => {
            const r = await fetch(u);
            return { status: r.status, body: await r.text() };
          }, url.pathname + url.search));
        }
        const target = pages.get(url.pathname);
        if (target.status !== 200) broken.push(`${href} ${target.status} (on ${from})`);
        else if (url.hash.length > 1 && !anchors.get(url.pathname)?.has(decodeURIComponent(url.hash.slice(1))) && !target.body.includes(`id="${decodeURIComponent(url.hash.slice(1))}"`)) broken.push(`${href} has no such anchor (on ${from})`);
      }
      assert(broken.length === 0, broken.join(" | "));
    });
    await check("PUB", "primary call to action and header navigation work by click", async () => {
      await anon.page.goto("/");
      const cta = anon.page.locator('main a[href^="/app"]').first();
      await cta.click();
      await anon.page.waitForURL(/\/app/);
      await anon.page.goto("/");
      if (vp.label === "mobile") {
        await anon.page.getByRole("button", { name: /menu/i }).first().click();
        await anon.page.locator('dialog[open] a[href="/integrations"], nav a[href="/integrations"]:visible').first().click();
      } else {
        await anon.page.locator('header a[href="/integrations"]').first().click();
      }
      await anon.page.waitForURL(/\/integrations$/);
    });
    await check("PUB", "unknown route shows a useful 404", async () => {
      const res = await anon.page.goto("/no-such-page");
      assert(res.status() === 404, `status ${res.status()}`);
      assert(await anon.page.locator('main a[href="/"], main a[href^="/docs"]').first().isVisible(), "no way back");
    });
    await check("PUB", "signed-out workspace shows a sign-in gate and no records", async () => {
      for (const route of APP) {
        await go(anon.page, route);
        const text = await main(anon.page).innerText();
        assert(!text.includes("E2E Treasury") && !COMPLETE.test(text), `/app${route} shows records to an anonymous visitor`);
        assert((await anon.page.locator("main").count()) === 1, `/app${route} has nested main landmarks`);
      }
      await go(anon.page, "/transfers");
      await anon.page.getByRole("heading", { name: "Session authentication required" }).waitFor();
    });

    /* ---------------------------------------------------------------- wallet and login */
    const admin = await open(data.keys.admin);
    await check("WALLET", "wrong network is named and cannot sign in", async () => {
      admin.wallet.passphrase = PUBNET;
      await go(admin.page, "/onboarding");
      await pickWallet(admin.page);
      await admin.page.getByText("Switch wallet to Stellar Testnet.").first().waitFor();
      await shot(admin.page, "wrong-network");
      assert(admin.wallet.signed === 0, "wallet was asked to sign on the wrong network");
      assert(!(await verified(admin.page).isVisible()), "session shown as verified");
      admin.wallet.passphrase = TESTNET;
    });
    await check("WALLET", "rejected signature leaves the session unverified", async () => {
      admin.wallet.reject = true;
      await admin.page.reload();
      await beginLogin(admin.page, data.org);
      await admin.page.getByRole("button", { name: "Verify wallet" }).click();
      await main(admin.page).getByText("Signature declined. No confirmation received.").first().waitFor();
      assert(!(await verified(admin.page).isVisible()), "session shown as verified");
      admin.wallet.reject = false;
    });
    await check("J01", "administrator signs in with a real SEP-10 challenge", async () => {
      await signIn(admin.page);
      assert(admin.wallet.signed === 1, `signed ${admin.wallet.signed} challenges`);
      await go(admin.page, "");
      await main(admin.page).getByText("E2E Treasury Alpha").first().waitFor();
      await shot(admin.page, "overview");
    });

    const founder = newKey();
    const orgName = `E2E New Org ${vp.label}`;
    await check("J01", "a new organization registers, invites a member and the invitation is single use", async () => {
      const f = await open(founder);
      await go(f.page, "/onboarding");
      await connectWallet(f.page);
      await f.page.fill("#r3-reg-org-name", orgName);
      await f.page.fill("#r3-reg-wallet", founder.publicKey());
      await f.page.getByRole("button", { name: "Create organization" }).click();
      await verified(f.page).waitFor();
      const org = await f.page.inputValue("#onb-org-id");
      const invitee = newKey();
      await go(f.page, "/settings");
      await f.page.fill("#r3-admin-inv-wallet", invitee.publicKey());
      await f.page.selectOption("#r3-admin-inv-role", "AUDITOR");
      const created = f.page.waitForResponse((r) => r.url().includes("/invitations") && r.request().method() === "POST");
      await f.page.getByRole("button", { name: "Create invitation" }).click();
      const invitation = await (await created).json();
      const token = invitation.token ?? invitation.secret;
      assert(token, `no one-time token in the response (${Object.keys(invitation).join(",")})`);
      const accept = async (who) => {
        const g = await open(who);
        await go(g.page, "/onboarding");
        await connectWallet(g.page);
        await g.page.getByRole("button", { name: "Invite", exact: true }).click();
        await g.page.fill("#r3-inv-org-id", org);
        await g.page.fill("#r3-inv-wallet", who.publicKey());
        await g.page.fill("#r3-inv-token", token);
        await g.page.getByRole("button", { name: "Accept invitation" }).click();
        return g;
      };
      const first = await accept(invitee);
      await verified(first.page).waitFor();
      const second = await accept(newKey());
      await second.page.locator('#main-content [role="alert"]').first().waitFor();
      assert(!(await verified(second.page).isVisible()), "a used invitation signed somebody in");
    });
    await check("J01", "creating a treasury without a chain node reports the outage and shows no treasury", async () => {
      const f = await open(founder);
      await go(f.page, "/onboarding");
      const orgId = stack.sql(`SELECT id FROM orb_organization WHERE name = '${orgName}' LIMIT 1;`);
      await signIn(f.page, orgId);
      await f.page.fill("#onb-treasury-name", "E2E Pending Treasury");
      await f.page.fill("#onb-admin-addr", founder.publicKey());
      await f.page.fill("#onb-operator-addr", newKey().publicKey());
      await f.page.getByRole("button", { name: "Create treasury" }).click();
      await main(f.page).getByText(/required service is unavailable/i).first().waitFor();
      assert(f.wallet.refused === 0, "a transaction reached the wallet");
      await go(f.page, "/treasuries");
      assert(!(await main(f.page).innerText()).includes("E2E Pending Treasury"), "unconfirmed treasury is listed");
      await shot(f.page, "empty-treasuries");
    });
    await check("J01", "linking a Stellar account signs only the ownership challenge", async () => {
      // Both viewports share one database and the API rightly refuses to link an address twice. It also
      // keeps bindings in memory, so the earlier viewport's row is removed and the API restarted.
      if (stack.sql(`DELETE FROM orb_account_binding WHERE address = '${data.keys.admin.publicKey()}' RETURNING id;`)) {
        await stack.stopApi();
        await stack.startApi();
        await signIn(admin.page);
      }
      await go(admin.page, "/accounts");
      const before = admin.wallet.signed;
      await admin.page.waitForFunction(() => document.querySelector("#acc-addr")?.value); // filled once the wallet is restored
      // The address can be pre-filled from the session before the signer is back; linking then has nothing to sign with.
      await admin.page.waitForFunction(() => /Active wallet scope\s*stellar:testnet/.test(document.querySelector("#main-content")?.innerText ?? ""));
      const linked = admin.page.waitForResponse((r) => r.url().endsWith("/accounts") && r.request().method() === "POST");
      await admin.page.getByRole("button", { name: /Link Stellar account/ }).click();
      assert((await linked).status() < 300, `API answered ${(await linked).status()}`);
      const done = main(admin.page).locator("table").getByText(data.keys.admin.publicKey());
      await done.first().waitFor();
      assert(admin.wallet.refused === 0 && admin.wallet.signed - before <= 1, "unexpected signing request");
    });

    /* ---------------------------------------------------------------- policy */
    await check("J02", "active policy is shown and a new draft is saved by the API", async () => {
      await go(admin.page, "/policies");
      await main(admin.page).getByText("Version v1").first().waitFor();
      await go(admin.page, "/policies/new");
      const p = admin.page;
      await p.getByLabel("Policy asset").selectOption({ label: "Stellar USDC (7 decimals)" });
      await p.getByLabel("Allowlisted beneficiary address").fill(BENEFICIARY);
      await p.getByLabel(/Approver StrKey/).fill(data.keys.admin.publicKey());
      const drafts = () => Number(stack.sql(`SELECT count(*) FROM orb_policy_version WHERE treasury_id = '${data.treasury}' AND state = 'DRAFT';`));
      const before = drafts();
      const saved = p.waitForResponse((r) => r.url().endsWith("/policies") && r.request().method() === "POST");
      await p.getByRole("button", { name: "Save draft" }).dblclick();
      assert((await saved).status() < 300, `API answered ${(await saved).status()}`);
      await p.waitForLoadState("networkidle");
      assert(drafts() === before + 1, `double click stored ${drafts() - before} drafts`);
      await go(p, "/policies");
      await main(p).getByText("DRAFT", { exact: true }).first().waitFor();
      await shot(p, "policies");
    });
    await check("J02", "activation without a chain node reports the outage and stays a draft", async () => {
      await go(admin.page, "/policies");
      await admin.page.getByRole("button", { name: /^Activate/ }).first().click();
      await admin.page.getByText(/unavailable|could not/i).first().waitFor();
      assert((await main(admin.page).getByText("Version v1").count()) > 0, "active policy changed without confirmation");
    });

    /* ---------------------------------------------------------------- pay */
    const operator = await open(data.keys.operator);
    const quoteForm = async (page) => {
      await go(page, "/transfers/new");
      await page.fill("#nt-ben", BENEFICIARY);
      await page.fill("#nt-gross", "20000000");
    };
    // Only this reply is supplied by the test: a real quote needs provider fees, which need the network.
    const supplyQuote = async (page) => {
      await page.route("**/api/v1/quotes", (route) => {
        const body = route.request().postDataJSON();
        const at = new Date(Date.now() + 120_000).toISOString().replace(/\.\d{3}Z$/, "Z");
        return route.fulfill({
          status: 201,
          json: {
            id: "00000000-0000-4000-8e2e-0000000000f1", orgId: data.org, ...body, destinationAsset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238",
            fee: "10000", feeCap: "100000", nativeAsset: "stellar:testnet/native/XLM", nativeCap: "5000000", minimum: "1900000", expiresAt: at, snapshot: `0x${"0".repeat(63)}1`,
          },
        });
      });
    };
    await check("J03", "quote without provider access fails visibly and creates nothing", async () => {
      await signIn(operator.page);
      await quoteForm(operator.page);
      const reply = operator.page.waitForResponse((r) => r.url().endsWith("/api/v1/quotes"));
      await operator.page.getByRole("button", { name: "Get quote" }).click();
      const status = (await reply).status();
      assert(status >= 400, `expected an outage, API answered ${status}`);
      await operator.page.locator("#toast, .toast").first().waitFor();
      await main(operator.page).getByText("No quote yet").waitFor();
      assert(await operator.page.getByRole("button", { name: "Create intent" }).isDisabled(), "intent can be created without a quote");
    });
    await check("J03", "expired quote cannot become an intent", async () => {
      await operator.page.clock.install({ time: new Date() });
      await supplyQuote(operator.page);
      await quoteForm(operator.page);
      await operator.page.getByRole("button", { name: "Get quote" }).click();
      await main(operator.page).getByText(/Quote expires at/).waitFor();
      await operator.page.clock.fastForward(180_000);
      let posted = 0;
      operator.page.on("request", (r) => {
        if (r.url().endsWith("/intents") && r.method() === "POST") posted += 1;
      });
      const create = operator.page.getByRole("button", { name: "Create intent" });
      if (await create.isEnabled()) await create.click();
      await main(operator.page).getByText("Quote expired. Get a new quote.").first().waitFor();
      assert(posted === 0, "an intent was requested from an expired quote");
      await shot(operator.page, "expired-quote");
      await operator.page.unroute("**/api/v1/quotes");
    });
    await check("J03", "amounts come from the API or are marked as not reported", async () => {
      await go(admin.page, "/transfers");
      const text = await main(admin.page).innerText();
      assert(!text.includes("987654321"), "the policy per-payment limit is shown as the transfer amount");
    });
    await check("J03", "completion is shown only with a completed receipt", async () => {
      await go(admin.page, `/transfers/${data.intents.completed}`);
      await main(admin.page).getByText("COMPLETED", { exact: true }).first().waitFor();
      await main(admin.page).getByText(/Receipt observed/).waitFor();
      await shot(admin.page, "receipt");
      await go(admin.page, `/transfers/${data.intents.completedNoReceipt}`);
      assert(!COMPLETE.test(await main(admin.page).innerText()), "detail shows completion without a receipt");
      await go(admin.page, "/transfers");
      const row = main(admin.page).locator("tr", { hasText: data.intents.completedNoReceipt });
      assert(!COMPLETE.test(await row.innerText()), "list shows completion without a receipt");
      await go(admin.page, "");
      const stat = main(admin.page).locator(".card, .stat", { hasText: "Completed transfers" }).last();
      await stat.scrollIntoViewIfNeeded();
      await admin.page.waitForTimeout(2_000); // the number counts up when it scrolls into view
      const shown = (await stat.innerText()).replace(/\s+/g, " ");
      assert(/Completed transfers 1\b/.test(shown), `overview counts completions without a receipt: ${shown}`);
    });
    await check("J03", "a final transfer offers no signing or cancellation", async () => {
      await go(admin.page, `/transfers/${data.intents.completed}`);
      for (const name of ["Prepare transaction", "Submit reference", "Cancel intent"]) {
        assert(await admin.page.getByRole("button", { name }).isDisabled(), `${name} is enabled on a completed transfer`);
      }
    });

    /* ---------------------------------------------------------------- recovery, unknown submission */
    await check("J04", "failed action keeps the claim visible and only its beneficiary may act", async () => {
      await go(admin.page, "/recovery");
      await visibleIntent(admin.page, data.intents.failed).waitFor();
      const text = await main(admin.page).innerText();
      assert(text.includes("1.990000 USDC"), "claim amount missing");
      assert(!COMPLETE.test(text), "failed payment shown as complete");
      for (const name of [/Retry/, /Reclaim/]) assert(await main(admin.page).getByRole("button", { name }).first().isDisabled(), `${name} enabled for a non-beneficiary`);
      await shot(admin.page, "recovery");
    });
    await check("J05", "unknown submission blocks resending", async () => {
      await go(admin.page, `/transfers/${data.intents.unknown}`);
      await main(admin.page).getByText("Submission unresolved. Do not send again.").first().waitFor();
      for (const name of ["Prepare transaction", "Submit reference", "Cancel intent"]) assert(await admin.page.getByRole("button", { name }).isDisabled(), `${name} enabled`);
      for (const route of ["", "/transfers", "/policies", "/agents", "/settings"]) {
        await go(admin.page, route);
        await main(admin.page).getByText("Checking the original transaction").first().waitFor();
        assert(!/LOCAL fixture/i.test(await main(admin.page).innerText()), `/app${route} calls live records LOCAL fixtures`);
      }
      await shot(admin.page, "unknown-submission");
    });
    await check("J05", "after an API and browser restart the same intent is still unresolved", async () => {
      await stack.stopApi();
      await stack.startApi();
      const again = await open(data.keys.admin);
      await signIn(again.page);
      await go(again.page, `/transfers/${data.intents.unknown}`);
      await main(again.page).getByText("Submission unresolved. Do not send again.").first().waitFor();
      await signIn(admin.page);
    });
    await check("J05", "a payment row can be found by its intent identifier", async () => {
      await go(admin.page, "/transfers");
      await admin.page.fill("#trf-id-input", data.intents.unknown);
      await main(admin.page).getByText("1 records").waitFor();
    });

    /* ---------------------------------------------------------------- rails, lab, suppliers */
    await check("J06", "each rail states its direction and none claims a live result", async () => {
      await anon.page.goto("/integrations");
      const text = await anon.page.locator("main").innerText();
      for (const rail of ["CCTP", "LayerZero", "Axelar"]) assert(text.includes(rail), `${rail} missing`);
      await go(admin.page, "/transfers/new");
      const options = await admin.page.locator("#nt-route option").allInnerTexts();
      assert(options.length === 4 && options.every((o) => o.includes("->")), options.join(" | "));
    });
    await check("J07", "Lab: the split payment replay is labelled as Lab", async () => {
      await anon.page.goto("/demo");
      assert(/\blab\b/i.test(await anon.page.locator("main").innerText()), "no Lab label");
    });
    await check("J08", "supplier and proposed payee are stored, and an unverified payee cannot be paid", async () => {
      const name = `E2E Supplier ${vp.label}`;
      await signIn(operator.page);
      await go(operator.page, "/suppliers");
      await operator.page.fill("#sup-name", name);
      assert(await operator.page.getByRole("button", { name: "Create supplier" }).isDisabled(), "operator is offered an administrator action");
      const p = admin.page;
      await go(p, "/suppliers");
      assert(!(await main(p).innerText()).includes("Check the highlighted fields."), "the supplier list fails to load");
      await p.fill("#sup-name", name);
      await p.getByRole("button", { name: "Create supplier" }).click();
      const card = main(p).locator(".card", { hasText: name }).last();
      await card.waitFor();
      await card.getByLabel("Propose payee address").fill(newKey().publicKey());
      await card.getByRole("button", { name: "Propose payee" }).click();
      await card.getByText("PROPOSED").waitFor();
      await go(p, "/suppliers");
      await main(p).getByText("PROPOSED").first().waitFor();
      await shot(p, "suppliers");
      await go(p, "/invoices");
      assert(!(await main(p).innerText()).includes("Check the highlighted fields."), "the invoice directory fails to load");
    });

    /* ---------------------------------------------------------------- authority, evidence */
    await check("J09", "pausing without a chain node changes nothing", async () => {
      await go(admin.page, "/settings");
      await admin.page.getByRole("button", { name: "Pause transfers" }).click();
      await admin.page.getByText(/unavailable|could not/i).first().waitFor();
      await go(admin.page, "/settings");
      assert(!(await main(admin.page).innerText()).includes("Transfers paused"), "treasury shown as paused without confirmation");
    });
    await check("J10", "public verification refuses missing and unknown tokens", async () => {
      const id = "00000000-0000-4000-8e2e-000000000803";
      await anon.page.goto(`/verify/${id}`);
      await anon.page.getByText("This link has no access token. Ask the sender for the full link.").waitFor();
      assert((await anon.page.locator("main").count()) === 1, "nested main landmarks");
      await anon.page.goto("/");
      await anon.page.goto(`/verify/${id}#token=${"0".repeat(64)}`);
      await anon.page.getByText("This link is revoked, expired or unknown. Nothing is shown and future reads are refused.").waitFor();
      await shot(anon.page, "verify-denied");
    });
    await check("J10", "ledger and audit show persisted entries", async () => {
      await go(admin.page, "/ledger");
      await main(admin.page).getByText("500000000").first().waitFor();
      await go(admin.page, "/audit");
      await admin.page.getByRole("button", { name: "Download audit" }).waitFor();
    });

    /* ---------------------------------------------------------------- screen states */
    await check("STATE", "loading: records are announced as loading until the API answers", async () => {
      let release;
      const gate = new Promise((r) => (release = r));
      await admin.page.route("**/api/v1/treasuries?**", async (route) => {
        await gate;
        await route.continue();
      });
      try {
        await admin.page.goto("/app/transfers");
        await main(admin.page).locator('[aria-busy="true"]').waitFor();
        assert(!/No matching transfers|authentication required/i.test(await main(admin.page).innerText()), "an unloaded list looks empty or signed out");
      } finally {
        release();
        await admin.page.unrouteAll({ behavior: "wait" });
      }
      await visibleIntent(admin.page, data.intents.unknown).waitFor();
    });
    await check("STATE", "switching treasury loads that treasury, including its empty state", async () => {
      const pick = async (name) => {
        if (vp.label === "mobile") await admin.page.getByRole("button", { name: "Open workspace navigation" }).click();
        await admin.page.getByRole("button", { name: "Switch treasury" }).first().click();
        await admin.page.locator("dialog[open]").getByText(name).click();
      };
      await go(admin.page, "/transfers");
      await pick("E2E Treasury Beta");
      await main(admin.page).getByText("No matching transfers").waitFor();
      await shot(admin.page, "empty-transfers");
      await pick("E2E Treasury Alpha");
      await visibleIntent(admin.page, data.intents.unknown).waitFor();
    });
    await check("STATE", "stale balances are labelled stale", async () => {
      await go(admin.page, "/accounts");
      await main(admin.page).getByText(/Data may be stale/).first().waitFor();
      assert(!/LOCAL fixture/i.test(await main(admin.page).innerText()), "live balances are called LOCAL fixtures");
    });
    await check("STATE", "a failed section is named instead of shown as empty", async () => {
      await admin.page.route("**/ledger?**", (route) => route.fulfill({ status: 503, json: { code: "DEPENDENCY_UNAVAILABLE", message: "A required service is unavailable.", nextStep: "Retry.", retryable: true, traceId: data.org } }));
      await go(admin.page, "/ledger");
      await main(admin.page).getByText(/Could not load: ledger/i).first().waitFor();
      await admin.page.unroute("**/ledger?**");
    });
    await check("STATE", "no permission: an auditor cannot create, approve or pause", async () => {
      const a = await open(data.keys.auditor);
      await signIn(a.page);
      await go(a.page, "/transfers/new");
      const text = await main(a.page).innerText();
      assert(/Not available to role AUDITOR|Your role cannot perform this action/.test(text), "no permission message");
      const quote = a.page.getByRole("button", { name: "Get quote" });
      assert((await quote.count()) === 0 || (await quote.isDisabled()), "auditor can request a quote");
      await go(a.page, "/settings");
      const pause = a.page.getByRole("button", { name: "Pause transfers" });
      assert((await pause.count()) === 0 || (await pause.isDisabled()), "auditor can pause");
      await shot(a.page, "no-permission");
    });
    await check("STATE", "incident feed outage is not shown as an all-clear", async () => {
      await admin.page.route("**/incidents?**", (route) => route.fulfill({ status: 503, json: { code: "DEPENDENCY_UNAVAILABLE", message: "A required service is unavailable.", nextStep: "Retry.", retryable: true, traceId: data.org } }));
      await go(admin.page, "/incidents");
      await main(admin.page).getByText("Incident status is unknown, not clear.", { exact: false }).waitFor();
      await admin.page.unroute("**/incidents?**");
    });
    await check("STATE", "members are listed from the API", async () => {
      await go(admin.page, "/settings");
      await main(admin.page).getByText(data.keys.auditor.publicKey()).first().waitFor();
      await shot(admin.page, "members");
    });
    await check("STATE", "sign out removes private records, and reconnecting the wallet does not restore them", async () => {
      const d = await open(data.keys.developer);
      await signIn(d.page);
      await go(d.page, "/settings");
      await d.page.getByRole("button", { name: "Sign out" }).click();
      const gone = async () => !(await d.page.locator("body").innerText()).includes("E2E Treasury Alpha");
      await d.page.waitForTimeout(500);
      assert(await gone(), "treasury name still visible after sign out");
      await pickWallet(d.page);
      await d.page.waitForTimeout(1_000);
      assert(await gone(), "treasury visible after reconnecting without a session");
      await d.page.keyboard.press("Escape");
      assert(!/Role: ?(ADMIN|OPERATOR|AUDITOR|DEVELOPER)/.test(await d.page.locator("header").first().innerText()), "role still shown");
    });

    await runScreens({ check, shot, vp, data, open, signIn, go, main });

    /* ---------------------------------------------------------------- accessibility */
    await check("A11Y", "keyboard: skip link first, visible focus, logical order", async () => {
      for (const [page, url] of [[anon.page, "/"], [admin.page, "/app/transfers/new"]]) {
        await page.goto(url);
        await page.waitForLoadState("networkidle");
        await page.locator(".preloader").first().waitFor({ state: "hidden" }); // home splash covers the page at first
        const seen = [];
        for (let i = 0; i < 25; i++) {
          await page.keyboard.press("Tab");
          seen.push(await page.evaluate(() => {
            const el = document.activeElement;
            const s = getComputedStyle(el);
            const r = el.getBoundingClientRect();
            return {
              tag: el.tagName, text: (el.getAttribute("aria-label") || el.textContent || "").trim().slice(0, 40), positive: el.tabIndex > 0,
              ring: (s.outlineStyle !== "none" && parseFloat(s.outlineWidth) > 0) || s.boxShadow !== "none", hidden: r.width === 0 || s.visibility === "hidden",
            };
          }));
        }
        assert(/skip/i.test(seen[0].text), `${url}: first stop is "${seen[0].text}"`);
        // The theme dial draws its ring on a canvas, so compare pixels instead of CSS.
        // 25 Tabs can wrap a short mobile page and reach the dial twice, so judge every stop on it.
        const dials = seen.filter((e) => e.text === "Light theme" && !e.ring);
        if (dials.length) {
          const knob = page.getByRole("switch", { name: "Light theme" }).first();
          const picture = async () => (await knob.locator("xpath=..").screenshot({ animations: "disabled" })).toString("base64");
          await knob.blur();
          await page.waitForTimeout(400);
          const plain = await picture();
          await page.keyboard.press("Shift+Tab");
          await page.keyboard.press("Tab");
          await knob.focus();
          await page.waitForTimeout(400);
          const ring = (await picture()) !== plain;
          for (const d of dials) d.ring = ring;
        }
        const bad = seen.filter((e) => e.tag !== "BODY" && (!e.ring || e.hidden || e.positive));
        assert(bad.length === 0, `${url}: ${JSON.stringify(bad.slice(0, 3))}`);
        assert(new Set(seen.map((e) => e.tag + e.text)).size > 5, `${url}: focus is trapped`);
      }
    });
    await check("A11Y", "every form control has a name", async () => {
      const bad = [];
      for (const route of ["/onboarding", ...APP]) {
        await go(admin.page, route);
        bad.push(...(await admin.page.evaluate(() =>
          [...document.querySelectorAll("input:not([type=hidden]),select,textarea,button")]
            .filter((e) => e.offsetParent !== null)
            .filter((e) => !(e.labels?.length || e.getAttribute("aria-label") || e.getAttribute("aria-labelledby") || (e.tagName === "BUTTON" && e.textContent.trim())))
            .map((e) => `${location.pathname} ${e.outerHTML.slice(0, 120)}`),
        )));
      }
      assert(bad.length === 0, bad.join(" | "));
    });
    await check("A11Y", "wallet dialog closes with Escape and returns focus", async () => {
      const trigger = admin.page.getByTestId("top-left-wallet-picker");
      await trigger.focus();
      await admin.page.keyboard.press("Enter");
      await admin.page.locator("dialog[open]").waitFor();
      await admin.page.keyboard.press("Escape");
      await admin.page.locator("dialog[open]").waitFor({ state: "detached" });
      assert(await trigger.evaluate((e) => e === document.activeElement), "focus did not return to the trigger");
    });
    await check("A11Y", "workspace screens do not scroll sideways", async () => {
      const bad = [];
      for (const route of ["/onboarding", ...APP, `/transfers/${data.intents.completed}`]) {
        await go(admin.page, route);
        const over = await admin.page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        if (over > 1) bad.push(`/app${route} ${over}px`);
      }
      assert(bad.length === 0, bad.join(" | "));
    });
    if (axePath()) {
      await check("A11Y", "axe-core reports no serious or critical violation", async () => {
        const source = fs.readFileSync(axePath(), "utf8");
        const bad = [];
        for (const [page, urls] of [[anon.page, PUBLIC], [admin.page, ["/onboarding", ...APP, `/transfers/${data.intents.completed}`].map((r) => `/app${r}`)]]) {
          await page.emulateMedia({ reducedMotion: "reduce" });
          for (const url of urls) {
            await page.goto(url);
            await page.waitForLoadState("networkidle");
            await page.evaluate(source);
            const { violations } = await page.evaluate(() => window.axe.run(document, { resultTypes: ["violations"] }));
            for (const v of violations) if (["serious", "critical"].includes(v.impact)) bad.push(`${url} ${v.id} x${v.nodes.length} ${v.nodes[0].target.join(" ")}`);
          }
        }
        assert(bad.length === 0, `${bad.length}: ${bad.join(" | ")}`);
      });
    }

    /* ---------------------------------------------------------------- API outage (last: it stops the API) */
    await check("STATE", "API outage during a session keeps records but says they could not be refreshed", async () => {
      await go(admin.page, "/transfers");
      await stack.stopApi();
      await admin.page.locator("details.workbench summary").click();
      await admin.page.getByRole("button", { name: "Refresh observations" }).click();
      await main(admin.page).getByText(/Could not load/i).first().waitFor();
      await shot(admin.page, "api-outage");
    });
    await check("STATE", "API outage at page load shows an error, not an empty or signed-out workspace", async () => {
      await admin.page.goto("/app/transfers");
      await main(admin.page).getByText("We could not load these records. Try again.").first().waitFor();
    });
    await check("STATE", "API outage: nobody can become verified", async () => {
      const x = await open(newKey());
      await x.page.goto("/app/onboarding");
      await x.page.waitForTimeout(1_500);
      await connectWallet(x.page);
      await x.page.fill("#onb-org-id", data.org);
      await x.page.getByRole("button", { name: "Connect wallet", exact: true }).last().click();
      const verify = x.page.getByRole("button", { name: "Verify wallet" });
      await x.page.waitForTimeout(500);
      if (await verify.isEnabled()) await verify.click();
      await x.page.waitForTimeout(1_000);
      assert(!(await verified(x.page).isVisible()), "wallet shown as Verified while the API is down");
      assert(!/Role: ?ADMIN/.test(await x.page.locator("header").first().innerText()), "administrator role granted offline");
    });
    await stack.startApi();
    for (const c of contexts) await c.close();
  }

  // The recovery view reads the vault over Sepolia RPC; the context aborts it, so nothing leaves.
  const offMachine = [...new Set(external)].filter((u) => u !== "https://ethereum-sepolia-rpc.publicnode.com/");
  results.push({ id: "NET", viewport: "all", name: "no request left the machine", result: offMachine.length ? "FAIL" : "PASS", ...(offMachine.length ? { detail: `blocked: ${offMachine.join(" ")}` } : {}) });
  console.log(`${offMachine.length ? "FAIL" : "PASS"} all NET no request left the machine ${offMachine.join(" ")}`);
  return results;
}

export const DEFERRED_STEPS = [
  ["J01", "create a treasury contract and confirm it on chain"],
  ["J02", "sign and confirm policy activation and revocation"],
  ["J03", "live quote, approval signature, dispatch, attestation and confirmed receipt"],
  ["J04", "beneficiary retry and reclaim signatures"],
  ["J05", "resolve an interrupted broadcast from chain evidence"],
  ["J06", "one live transfer on each rail"],
  ["J07", "Lab: three-leg payment on testnet"],
  ["J08", "payee ownership proof by a second person and a conflicting chain receipt"],
  ["J09", "delegation use, pause and resume confirmed on chain"],
  ["J10", "shared receipt opened from a confirmed payment by an outside reviewer"],
].map(([id, step]) => ({ id, step, result: DEFERRED }));
