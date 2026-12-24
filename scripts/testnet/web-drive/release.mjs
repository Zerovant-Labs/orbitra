// Cancel intents and release their on-chain holds, so they stop counting against the daily cap.
import { open, signIn } from "./wallet.mjs";
import { org, confirmWallet } from "./lib.mjs";
const ids = process.argv.slice(2);
if (!ids.length) throw new Error("usage: node release.mjs <intentId>...");
const w = await open("orb-admin"); // the on-chain void needs the treasury's first admin
await signIn(w, org);
for (const id of ids) {
  await w.go("/app/transfers/" + id); await w.page.waitForTimeout(4000);
  w.log.splice(0);
  const b = w.page.locator("main").getByRole("button", { name: /Release on-chain hold|Cancel/ });
  if (!(await b.count()) || !(await b.isEnabled())) { console.log(id.slice(0, 4), "no release button"); continue; }
  await b.click(); await w.page.waitForTimeout(8000);
  if (await w.page.locator("[role=dialog]", { hasText: "Wallet confirmation review" }).count()) await confirmWallet(w, 10000);
  console.log(id.slice(0, 4), w.log.filter((l) => /POST/.test(l)).join(" ; ").slice(0, 400));
}
await w.browser.close();
