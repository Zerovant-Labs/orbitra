export const org = process.env.ORBITRA_ORG_ID;
if (!org) throw new Error("set ORBITRA_ORG_ID");
export async function confirmWallet(w, wait = 30000) {
  const d = w.page.locator("[role=dialog]", { hasText: "Wallet confirmation review" });
  await d.waitFor({ timeout: 30000 }).catch(() => {});
  if (!(await d.count())) return console.log("no wallet review dialog");
  console.log("REVIEW", (await d.innerText()).replace(/\n+/g, " | ").slice(0, 300));
  await d.getByRole("button").first().click();
  await w.page.waitForTimeout(wait);
}
export async function show(w, tag) {
  const t = (await w.main.innerText()).replace(/\n+/g, " | ");
  console.log(`--- ${tag}\n${t.slice(0, 1600)}`);
  console.log("BUTTONS", (await w.main.getByRole("button").allInnerTexts()).filter(Boolean).join(" / "));
  console.log("INPUTS", await w.page.evaluate(() => [...document.querySelector("main:last-of-type, main").querySelectorAll("input,select,textarea")].map((e) => `${e.id || e.name}=${e.value.slice(0, 20)}`).join(" ")));
  console.log("LOG", w.log.splice(0).filter((l) => !/WebSocket|manageData/.test(l)).join("\n    "));
}
