// One outbound Stellar -> Sepolia transfer up to DISPATCHED: quote, intent, approve, reserve, dispatch.
// Usage: ORBITRA_ORG_ID=... ORBITRA_BENEFICIARY=0x... node flow.mjs [approver identity] [operator identity]
// The approver must differ from the operator: the contract refuses self-approval.
import { open, signIn } from "./wallet.mjs";
import { org, confirmWallet } from "./lib.mjs";
const [approverName = "orb-admin", operatorName = "orb-op"] = process.argv.slice(2);
const beneficiary = process.env.ORBITRA_BENEFICIARY;
if (!beneficiary) throw new Error("set ORBITRA_BENEFICIARY to a linked Sepolia wallet on the policy allowlist (link it in /app/accounts)");
const gross = process.env.ORBITRA_GROSS ?? "10000000"; // 1 USDC, 7 decimals
const t0 = Date.now(), at = (s) => console.log(`[${Math.round((Date.now() - t0) / 1000)}s] ${s}`);
const admin = await open(approverName), op = await open(operatorName);
await signIn(admin, org); await signIn(op, org);
const status = async (w) => (await w.page.locator("main").innerText()).match(/\b(AWAITING APPROVAL|AUTHORIZED|RESERVED|SUBMITTED|DISPATCHED|SOURCE_[A-Z_]+|SOURCE [A-Z ]+|ATTEST[A-Z ]*|COMPLETED|DELIVERED|FAILED|CANCELLED|DENIED|UNKNOWN)\b/)?.[0];
const wallet = async (w) => {
  const dlg = w.page.locator("[role=dialog]", { hasText: "Wallet confirmation review" });
  await dlg.first().waitFor({ timeout: 30000 });
  await confirmWallet(w, 8000);
};
await op.go("/app/transfers/new");
const p = op.page;
await p.fill("#nt-ben", beneficiary);
await p.fill("#nt-gross", gross);
at("quote");
for (const name of ["Get quote", "Create intent", "Check policy"]) {
  const b = p.getByRole("button", { name }).first();
  await p.waitForFunction((n) => [...document.querySelectorAll("button")].some((x) => x.textContent.trim() === n && !x.disabled), name, { timeout: 30000 })
    .catch(async (e) => { at(await p.locator(".toast, [role=alert]").allInnerTexts().then((t) => t.join(" | "))); throw e; });
  await b.click(); at(name);
  await p.waitForTimeout(3000);
}
await p.waitForURL(/transfers\/[0-9a-f-]{36}/, { timeout: 30000 });
const path = new URL(p.url()).pathname; at(path);
await admin.go("/app/approvals");
const card = admin.page.locator("main div, main section, main li, main article").filter({ hasText: path.split("/").pop() }).filter({ has: admin.page.getByRole("button", { name: "Approve", exact: true }) }).last();
await card.getByRole("button", { name: "Approve", exact: true }).click();
await wallet(admin); at("approved");
for (const phase of ["reserve", "dispatch"]) {
  for (let i = 0; i < 20; i++) {
    await op.go(path); await op.page.waitForTimeout(3000);
    const s = await status(op); at(`${phase}: status ${s}`);
    if ((phase === "reserve" && s === "AUTHORIZED") || (phase === "dispatch" && s === "RESERVED")) break;
  }
  await op.page.locator("main").getByRole("button", { name: "Prepare transaction" }).click();
  at("prepare " + phase);
  await wallet(op); at("signed " + phase);
  await op.page.waitForTimeout(6000);
}
for (let i = 0; i < 30; i++) {
  await op.page.waitForTimeout(10000); await op.go(path); await op.page.waitForTimeout(3000);
  at(`after: ${await status(op)}`);
}
console.log((await op.page.locator("main").innerText()).replace(/\n+/g, " | ").slice(0, 1200));
await admin.browser.close(); await op.browser.close();
