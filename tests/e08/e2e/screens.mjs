// Signed-in journeys for the governance, treasury-control and enterprise screens, once per viewport.
// Each: a read, a write where the screen has one, and a role the service refuses.
import { ACCOUNT, BENEFICIARY, USDC } from "./seed.mjs";
import { newKey } from "./test-wallet-stub.mjs";

const hex = (n) => `0x${n.toString(16).padStart(64, "0")}`;
const hexKey = () => `0x${Buffer.from(newKey().rawPublicKey()).toString("hex")}`;
const assert = (ok, msg) => {
  if (!ok) throw new Error(msg);
};

export async function runScreens({ check, shot, vp, data, open, signIn, go, main }) {
  const signedIn = async (role) => {
    const s = await open(data.keys[role]);
    await signIn(s.page);
    return s;
  };
  const admin = await signedIn("admin");
  const operator = await signedIn("operator");
  const auditor = await signedIn("auditor");
  const n = vp.label === "desktop" ? 1 : 2; // both viewports share one database

  const card = (page, title) => main(page).locator(".card", { has: page.getByRole("heading", { name: title, exact: true }) }).last();
  const text = async (loc) => (await loc.innerText()).replace(/\s+/g, " ");

  /** Operation forms start collapsed: open the one holding `el`, the way a person would. */
  const openTask = async (el) => {
    const shut = await el.evaluate((e) => Boolean(e.closest("details.task:not([open])")));
    if (shut) await el.locator("xpath=ancestor::details[1]/summary").click();
  };

  /** Fill controls by id suffix, `prefix` being the form's id prefix. */
  const fill = async (page, prefix, values) => {
    for (const [name, value] of Object.entries(values)) {
      const el = page.locator(`[id="${prefix}-${name}"]`);
      await openTask(el);
      if ((await el.evaluate((e) => e.tagName)) === "SELECT") await el.selectOption(value);
      else await el.fill(value);
    }
  };
  /** Submit and return the service's reply. */
  const send = async (page, button, method = "POST") => {
    await openTask(button);
    const reply = page.waitForResponse((r) => r.url().includes("/api/v1/") && r.request().method() === method);
    await button.click();
    const r = await reply;
    return { status: r.status(), body: await r.json().catch(() => null), sent: r.request().postData() };
  };
  const ok = (r) => assert(r.status < 300, `API answered ${r.status} ${r.body?.code} to ${r.sent}`);
  /** R4 form: choose the action, fill, submit. */
  const act = async (page, title, action, values, method) => {
    const prefix = `r4-${title.replace(/\W+/g, "-")}`;
    if (action) {
      await openTask(page.locator(`[id="${prefix}-action"]`));
      await page.selectOption(`[id="${prefix}-action"]`, action);
    }
    await fill(page, prefix, values);
    return send(page, card(page, title).locator('button[type="submit"]'), method);
  };

  /** The screen loads for this session with no failed section, no script error and no sideways scroll. */
  const visit = async (s, route, expected) => {
    s.errors.length = 0;
    await go(s.page, route);
    await main(s.page).getByText("Reading the service.").first().waitFor({ state: "detached" });
    const body = await text(main(s.page));
    for (const e of expected) assert(body.includes(e), `"${e}" not shown on /app${route}`);
    assert(!/Outcome unknown|Refused by the service|Not permitted|Not found in this treasury/.test(body), `a section failed to load: ${body.match(/.{0,80}(Outcome unknown|Refused by the service|Not permitted|Not found in this treasury).{0,80}/)?.[0]}`);
    const over = await s.page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    const wide = over > 1 && (await s.page.evaluate(() => [...document.querySelectorAll("#main-content *")]
      .filter((e) => e.getBoundingClientRect().right > document.documentElement.clientWidth + 1 && !e.closest(".table-scroll > *"))
      .slice(0, 4).map((e) => `${e.tagName}.${e.className} ${Math.round(e.getBoundingClientRect().right)} "${e.textContent.slice(0, 40)}"`).join("; ")));
    assert(over <= 1, `horizontal overflow ${over}px: ${wide}`);
    assert(s.errors.length === 0, s.errors.join(" | "));
  };

  /** The control is disabled for this role, and forcing the form past it is refused by the service. */
  const refused = async (page, form, button) => {
    assert(await button.isDisabled(), "the control is enabled for a role that may not use it");
    const reply = page.waitForResponse((r) => r.url().includes("/api/v1/") && r.request().method() !== "GET");
    await form.evaluate((f) => f.requestSubmit()); // skips the disabled button
    const status = (await reply).status();
    assert(status === 403, `the service answered ${status} to a forbidden role, expected 403`);
    await main(page).getByText(/Not permitted|FORBIDDEN|not allowed/i).first().waitFor();
  };
  const refusedR4 = async (s, route, title, action, values) => {
    await go(s.page, route);
    const prefix = `r4-${title.replace(/\W+/g, "-")}`;
    if (action) {
      await openTask(s.page.locator(`[id="${prefix}-action"]`));
      await s.page.selectOption(`[id="${prefix}-action"]`, action);
    }
    await fill(s.page, prefix, values);
    await refused(s.page, card(s.page, title).locator("form"), card(s.page, title).locator('button[type="submit"]'));
  };

  const screen = (name, fn) =>
    check("SCR", `${name}`, async () => {
      await fn();
      await shot(admin.page, `screen-${name.split(":")[0]}`);
    });

  await screen("governance: facts are unknown without a chain, a change is not recorded, auditor refused", async () => {
    await visit(admin, "/governance", ["On-chain governance state", "Unknown", "No proposals returned"]);
    const r = await act(admin.page, "Prepare a governance change", "PAUSE_ROUTE", { route: "cctp-stellar-sepolia-usdc-v1" });
    assert(r.status === 503, `expected an outage, API answered ${r.status} ${JSON.stringify(r.body)}`);
    await main(admin.page).getByText(/Outcome unknown/).first().waitFor();
    assert(!(await text(main(admin.page))).includes("Unsigned proposal recorded"), "a failed change shown as recorded");
    await refusedR4(auditor, "/governance", "Prepare a governance change", "PAUSE_ROUTE", { route: "cctp-stellar-sepolia-usdc-v1" });
  });

  await screen("limits: usage is read, forecast answered, a proposal needs the chain, auditor refused", async () => {
    await visit(admin, "/limits", ["Limits and usage", "Spend and holds by asset", "Active holds"]);
    const f = await act(admin.page, "Check an intent against limits", null, { intentId: data.intents.awaiting }, "GET");
    ok(f);
    await main(admin.page).getByText(/Would be refused|This is not an approval/).waitFor();
    const r = await act(admin.page, "Prepare a limit change or exception", "SET_ROLLING", { on: "true" });
    assert(r.status === 503, `expected an outage, API answered ${r.status} ${JSON.stringify(r.body)}`);
    await main(admin.page).getByText(/Outcome unknown/).first().waitFor();
    await refusedR4(auditor, "/limits", "Prepare a limit change or exception", "SET_ROLLING", { on: "true" });
  });

  await screen("risk: exposure is read, limits are stored and shown, auditor refused", async () => {
    await visit(admin, "/risk", ["Exposure against limits", "Last refusals"]);
    const limits = JSON.stringify([{ scope: "ROUTE", subject: "cctp-stellar-sepolia-usdc-v1", cap: `${n}000000000` }]);
    ok(await act(admin.page, "Risk controls", "limits", { limits }));
    await card(admin.page, "Exposure against limits").getByText(`${n}000000000`).waitFor();
    await refusedR4(auditor, "/risk", "Risk controls", "limits", { limits });
  });

  await screen("evidence: lists are read, a source is registered and listed, operator refused", async () => {
    await visit(admin, "/evidence", ["Evidence records", "Sources and signing keys", "Access log"]);
    const name = `E2E Evidence Source ${n}`;
    const values = { name, operator: `e2e-operator-${n}`, fieldMap: '{"amount":"amount"}' };
    ok(await act(admin.page, "Manage sources and acceptance rule", "source", values));
    await card(admin.page, "Sources and signing keys").getByText(name).waitFor();
    await refusedR4(operator, "/evidence", "Manage sources and acceptance rule", "source", values);
  });

  await screen("mandates: a department is created and read back, auditor refused", async () => {
    await visit(admin, "/mandates", ["Decide or release an order", "Issue a mandate or department"]);
    const values = { name: `E2E Department ${n}`, asset: USDC, limit: "5000000" };
    const r = await act(admin.page, "Issue a mandate or department", "department", values);
    ok(r);
    const id = r.body.id ?? r.body.departmentId;
    assert(id, `no department id in ${JSON.stringify(r.body)}`);
    await admin.page.fill("#lookup-Department-id", id);
    await main(admin.page).locator("form", { has: admin.page.locator("#lookup-Department-id") }).getByRole("button", { name: "Open" }).click();
    await main(admin.page).getByText("5000000").first().waitFor();
    await refusedR4(auditor, "/mandates", "Issue a mandate or department", "department", values);
  });

  await screen("inbound: observations are read, a receiver is approved and listed, operator refused", async () => {
    await visit(admin, "/inbound", ["No burns recorded", "Approve an inbound receiver"]);
    const values = { receiver: hex(0xa0 + n), planDigest: hex(0xb0 + n), forwarder: hex(0xc0 + n), sourceDomain: "0", nonce: hex(0xd0 + n), asset: hex(0xe0 + n), minNet: "1", maxNet: "1000" };
    ok(await act(admin.page, "Approve an inbound receiver", null, values));
    await card(admin.page, "Approved receivers").getByText(values.receiver).waitFor();
    await refusedR4(operator, "/inbound", "Approve an inbound receiver", null, values);
  });

  await screen("settlement: a plan is created and opened, auditor refused", async () => {
    await visit(admin, "/settlement", ["New settlement plan"]);
    const plan = { asset: USDC, net: "1000", fee: "10", sponsor: "0", r0: newKey().publicKey(), m0: "fixed", v0: "1000" };
    const prefix = "b06-New-settlement-plan";
    const form = (page) => card(page, "New settlement plan").locator("form");
    const create = (page) => form(page).locator('button[type="submit"]');
    await fill(admin.page, prefix, plan);
    const r = await send(admin.page, create(admin.page));
    ok(r);
    const id = r.body.id ?? r.body.planId;
    assert(id, `no plan id in ${JSON.stringify(r.body)}`);
    await admin.page.fill("#b06-open", id);
    await main(admin.page).locator("form", { has: admin.page.locator("#b06-open") }).getByRole("button", { name: "Open" }).click();
    await card(admin.page, "Settlement plan").getByText(/1 pending, of 1/).waitFor();
    await go(auditor.page, "/settlement");
    await fill(auditor.page, prefix, plan);
    await refused(auditor.page, form(auditor.page), create(auditor.page));
  });

  await screen("routing: comparison and provider counts are read, auditor may read", async () => {
    for (const s of [admin, auditor]) await visit(s, "/routing", ["Unexpired options considered", "Provider outcomes", "submitted in"]);
  });

  await screen("qualifications: both gates are blocked, auditor may read", async () => {
    for (const s of [admin, auditor]) {
      await visit(s, "/qualifications", ["External protocol deposit", "New USDC corridor", "Blocked"]);
      assert((await main(s.page).getByText("Qualified", { exact: true }).count()) === 0, "a gate shows as qualified");
    }
  });

  await screen("exposure: liabilities are read, a price is approved, stress runs, auditor refused", async () => {
    await visit(admin, "/exposure", ["Liabilities and concentration"]);
    const values = { asset: USDC, num: "1", den: "1", observedAt: String(Math.floor(Date.now() / 1000) - 5) };
    ok(await act(admin.page, "Approve a valuation", null, values));
    await refusedR4(auditor, "/exposure", "Approve a valuation", null, values);
    ok(await send(auditor.page, card(auditor.page, "Liquidity stress").locator('button[type="submit"]'), "GET"));
  });

  await screen("agent-tools: an operator stores a proposal that is listed, auditor refused", async () => {
    await visit(operator, "/agent-tools", ["Stored proposals", "Limits of these tools"]);
    const values = { amount: `100${n}`, asset: USDC, destination: BENEFICIARY };
    ok(await act(operator.page, "Call a tool", "propose_transfer", values));
    await main(operator.page).getByText("Proposal stored. Nothing was sent or authorized.").waitFor();
    await card(operator.page, "Stored proposals, newest first (at most 100)").getByText("Proposal only").first().waitFor();
    await refusedR4(auditor, "/agent-tools", "Call a tool", "propose_transfer", values);
  });

  await screen("funding: a mandate is recorded, a floor is checked, auditor refused", async () => {
    await visit(admin, "/funding", ["Planning records only", "Funding mandate"]);
    const values = { accountId: ACCOUNT, asset: USDC, weight: "1", cap: "1000", allowance: "1000", redistributeConsent: "false" };
    ok(await act(admin.page, "Funding mandate (consent and limits)", null, values));
    await main(admin.page).getByText("Mandate recorded").waitFor();
    await refusedR4(auditor, "/funding", "Funding mandate (consent and limits)", null, values);
  });

  await screen("forecasts: inputs are recorded, the backtest abstains, auditor cannot record", async () => {
    await visit(admin, "/forecasts", ["Record a forecast", "Backtest against later outcomes"]);
    const values = { asset: USDC, horizonDays: String(n * 7) };
    ok(await act(admin.page, "Record a forecast", null, values));
    await main(admin.page).getByText("Inputs recorded. No predicted number yet.").waitFor();
    await fill(admin.page, "r4-Backtest-against-later-outcomes", values);
    await card(admin.page, "Backtest against later outcomes").locator('button[type="submit"]').click();
    await main(admin.page).getByText("No forecast: the model abstains").waitFor();
    await refusedR4(auditor, "/forecasts", "Record a forecast", null, values);
  });

  /* b08 forms: `<id>-<field>` controls inside a card titled by heading. */
  const form = (page, id) => main(page).locator(`[aria-labelledby="${id}-h"]`);
  const post = async (page, id, values) => {
    await fill(page, id, values);
    return send(page, form(page, id).locator('button[type="submit"]'));
  };
  const refusedB08 = async (s, route, id, values) => {
    await go(s.page, route);
    await fill(s.page, id, values);
    await refused(s.page, form(s.page, id).locator("form"), form(s.page, id).locator('button[type="submit"]'));
  };

  await screen("orders: an evidence source is registered, an unknown order is named, operator refused", async () => {
    await visit(admin, "/orders", ["Order, consent and match", "Register evidence source"]);
    const values = { source: `e2e-src-${n}`, keyId: "k1", operator: `e2e-op-${n}`, publicKey: hexKey(), validFrom: "2026-01-01T00:00:00Z" };
    ok(await post(admin.page, "ms-src", values));
    await form(admin.page, "ms-src").getByText("Recorded by the service. This is not a payment.").waitFor();
    await openTask(admin.page.locator("#ord-read-orderId"));
    await admin.page.fill("#ord-read-orderId", "00000000-0000-4000-8e2e-0000000000aa");
    await form(admin.page, "ord-read").getByRole("button", { name: "Read order" }).click();
    await form(admin.page, "ord-read").getByRole("alert").getByText(/NOT_FOUND|not found/i).waitFor();
    await refusedB08(operator, "/orders", "ms-src", values);
  });

  await screen("enterprise: an ERP connection is created, an unknown object is named, operator refused", async () => {
    await visit(admin, "/enterprise", ["ERP connection", "Webhook delivery"]);
    const values = { publicKey: hexKey() };
    const r = await post(admin.page, "erp-new", values);
    ok(r);
    const connectionId = r.body.connectionId ?? r.body.id;
    assert(connectionId, `no connection id in ${JSON.stringify(r.body)}`);
    await fill(admin.page, "erp-read", { connectionId, externalId: "missing-1" });
    await form(admin.page, "erp-read").getByRole("button", { name: "Read object" }).click();
    await form(admin.page, "erp-read").getByRole("alert").waitFor();
    await refusedB08(operator, "/enterprise", "erp-new", values);
  });

  await check("SCR", "signed-out visitors see no record or control on the new screens", async () => {
    const x = await open();
    for (const route of SCREENS) {
      await go(x.page, `/${route}`);
      const body = await text(main(x.page));
      assert(body.includes("Session authentication required"), `/app/${route} has no sign-in gate: ${body.slice(-300)}`);
      assert((await main(x.page).locator('button[type="submit"]:enabled').count()) === 0, `/app/${route} offers a control signed out`);
    }
  });
}

export const SCREENS = ["governance", "limits", "risk", "evidence", "orders", "enterprise", "mandates", "inbound", "settlement", "routing", "qualifications", "exposure", "agent-tools", "funding", "forecasts"];
