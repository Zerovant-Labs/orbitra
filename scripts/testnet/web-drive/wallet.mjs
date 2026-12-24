// Testnet-only Freighter stand-in for driving the live app: signs with a real Stellar CLI identity.
import { createRequire } from "node:module";
import { execFileSync } from "node:child_process";
import { loadPlaywright } from "../../../tests/e08/e2e/browser.mjs";
const { Keypair, TransactionBuilder } = createRequire(new URL("../../../apps/web/package.json", import.meta.url))("@stellar/stellar-sdk");
export const { chromium } = loadPlaywright(); // set ORBITRA_PLAYWRIGHT_CORE if not installed in the repo
export const ORIGIN = process.env.ORBITRA_ORIGIN ?? "https://orbitra.127.0.0.1.nip.io:3443";
const TESTNET = "Test SDF Network ; September 2015";
const key = (name) => Keypair.fromSecret(execFileSync("stellar", ["keys", "show", name], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim());

export async function open(name) {
  const kp = key(name);
  const browser = await chromium.launch({ channel: "chrome" });
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, ignoreHTTPSErrors: true });
  const log = [];
  await context.exposeFunction("__wallet", async (msg) => {
    const net = { network: "TESTNET", networkPassphrase: TESTNET };
    switch (msg.type) {
      case "REQUEST_CONNECTION_STATUS": return { isConnected: true };
      case "REQUEST_ALLOWED_STATUS":
      case "SET_ALLOWED_STATUS": return { isAllowed: true };
      case "REQUEST_ACCESS":
      case "REQUEST_PUBLIC_KEY": return { publicKey: kp.publicKey() };
      case "REQUEST_NETWORK":
      case "REQUEST_NETWORK_DETAILS": return { networkDetails: net };
      case "SUBMIT_TRANSACTION": {
        if (msg.networkPassphrase !== TESTNET) return { apiError: { code: -1, message: "testnet only" } };
        const tx = TransactionBuilder.fromXDR(msg.transactionXdr, TESTNET);
        tx.sign(kp);
        log.push(`signed tx ${tx.hash().toString("hex")} ops=${tx.operations.map((o) => o.type)}`);
        return { signedTransaction: tx.toXDR(), signerAddress: kp.publicKey() };
      }
      default:
        log.push(`unhandled wallet request ${msg.type}`);
        return { apiError: { code: -1, message: "unsupported by test wallet" } };
    }
  });
  await context.addInitScript(() => {
    window.addEventListener("message", async (ev) => {
      if (ev.source !== window || ev.data?.source !== "FREIGHTER_EXTERNAL_MSG_REQUEST") return;
      const { messageId, source: _s, ...msg } = ev.data;
      const reply = await window.__wallet(msg);
      window.postMessage({ source: "FREIGHTER_EXTERNAL_MSG_RESPONSE", messagedId: messageId, ...reply }, window.location.origin);
    });
  });
  const page = await context.newPage();
  page.setDefaultTimeout(60000);
  page.on("console", (m) => m.type() === "error" && log.push("console " + m.text().slice(0, 160)));
  page.on("response", async (r) => { if (!r.url().includes("/api/v1/") || r.request().method() === "GET") return; let extra = ""; if (r.status() >= 400) extra = " " + (await r.text().catch(() => "")).slice(0, 400) + " REQ " + (r.request().postData() ?? "").slice(0, 900); log.push(`${r.request().method()} ${new URL(r.url()).pathname} ${r.status()}${extra}`); });
  const main = page.locator("main").last();
  const go = async (path) => { await page.goto(ORIGIN + path, { waitUntil: "networkidle", timeout: 180000 }); await page.waitForTimeout(2500); };
  const dump = async (tag) => {
    const t = (await page.locator("body").innerText()).replace(/\n+/g, " | ");
    const at = t.indexOf("Search");
    console.log(`--- ${tag}\n${t.slice(at > 0 && at < 1500 ? at : 0).slice(0, 1800)}`);
    console.log("LOG", log.splice(0).join("\n    "));
  };
  return { browser, context, page, main, go, dump, kp, log };
}

export async function connect(w) {
  await w.page.getByTestId("wallet-picker").click();
  await w.page.locator("dialog[open] button", { hasText: "Varial" }).first().click();
  await w.page.waitForTimeout(4000);
  if (await w.page.locator("dialog[open]").count()) {
    console.log("DIALOG", (await w.page.locator("dialog[open]").innerText()).replace(/\n+/g, " | ").slice(0, 500));
    await w.page.keyboard.press("Escape");
  }
}
export async function signIn(w, org) {
  await w.go("/app/onboarding");
  await connect(w);
  await w.page.fill("#onb-org-id", org);
  await w.page.getByRole("button", { name: "Connect wallet", exact: true }).last().click();
  await w.page.getByRole("button", { name: "Verify wallet" }).click();
  await w.main.getByText("Verified", { exact: true }).first().waitFor();
}
