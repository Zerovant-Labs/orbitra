// Usage: node verify.mjs <txHash>...  Prints what /verify shows for each hash.
import { open } from "./wallet.mjs";
const w = await open("orb-op");
for (const h of process.argv.slice(2)) {
  await w.go("/verify?hash=" + h);
  await w.page.waitForTimeout(8000);
  const t = (await w.page.locator("body").innerText()).replace(/\n+/g, " | ");
  console.log(h.slice(0, 10), t.slice(0, 900));
}
await w.browser.close();
