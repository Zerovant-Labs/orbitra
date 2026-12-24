// Testnet-only: finish a DISPATCHED outbound CCTP intent in the web app, signing Sepolia with `cast`.
// Usage: ORBITRA_ORG_ID=... SEPOLIA_DEPLOYER_ADDRESS=0x... node mint.mjs <intentId> [stellar identity]
// The signer must be the intent's beneficiary. Needs `cast` on PATH, a keystore account
// ($ETH_KEYSTORE_ACCOUNT, default orbitra-sepolia) and its password file ($ETH_PASSWORD).
import { execFileSync } from "node:child_process";
import os from "node:os";
import { open, signIn } from "./wallet.mjs";
import { org, confirmWallet } from "./lib.mjs";

const FROM = process.env.SEPOLIA_DEPLOYER_ADDRESS;
if (!FROM) throw new Error("set SEPOLIA_DEPLOYER_ADDRESS");
const RPC = process.env.ORBITRA_SEPOLIA_RPC_URL ?? "https://ethereum-sepolia-rpc.publicnode.com";
const KEYSTORE = `${os.homedir()}/.foundry/keystores/${process.env.ETH_KEYSTORE_ACCOUNT ?? "orbitra-sepolia"}`;
const PASSWORD = process.env.ETH_PASSWORD ?? `${os.homedir()}/.config/orbitra/keystore.pass`;
const cast = (...a) => execFileSync("cast", [...a, "--rpc-url", RPC], { encoding: "utf8" }).trim();
const [intent, who = "orb-op"] = process.argv.slice(2);
if (!intent) throw new Error("usage: node mint.mjs <intentId> [identity]");

const w = await open(who);
await w.context.exposeFunction("__evm", ({ method, params }) => {
  if (method === "eth_accounts" || method === "eth_requestAccounts") return [FROM];
  if (method === "eth_chainId") return "0xaa36a7";
  if (method === "wallet_switchEthereumChain") return null;
  if (method === "eth_sendTransaction") {
    const tx = params[0];
    if (tx.from?.toLowerCase() !== FROM.toLowerCase() || (tx.chainId && Number(tx.chainId) !== 11155111)) throw new Error("wrong signer or chain");
    const hash = cast("send", tx.to, tx.data ?? "0x", "--value", String(BigInt(tx.value ?? 0)), "--async",
      "--keystore", KEYSTORE, "--password-file", PASSWORD);
    console.log("SEPOLIA TX", hash, "to", tx.to);
    return hash;
  }
  return JSON.parse(cast("rpc", method, ...(params ?? []).map((p) => JSON.stringify(p))));
});
await w.context.addInitScript(() => {
  const provider = { request: (a) => window.__evm(a), on() {}, removeListener() {} };
  window.ethereum = provider;
  const announce = () => window.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
    detail: Object.freeze({ info: { uuid: "0a1b2c3d-0000-4000-8000-000000000001", name: "Cast Wallet", rdns: "test.cast", icon: "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg'/>" }, provider }),
  }));
  window.addEventListener("eip6963:requestProvider", announce);
  announce();
});

await signIn(w, org);
await w.go("/app/transfers/" + intent);
await w.page.getByTestId("wallet-picker").click();

await w.page.locator("dialog[open] button", { hasText: /Cast Wallet|Injected EVM/ }).first().click();
await w.page.waitForTimeout(4000);
if (await w.page.locator("dialog[open]").count()) await w.page.keyboard.press("Escape");

const main = w.page.locator("main").last();
const status = async () => (await main.innerText()).match(/\b(COMPLETED|ACTION_FAILED|ACTION FAILED|RECEIVED|DELIVERED|DELAYED|PENDING|FINALIZED|DISPATCHED|RECONCILIATION[ _]REQUIRED|RESERVED)\b/)?.[0];
for (const step of ["Mint on Sepolia", "Apply deposit"]) {
  const button = main.getByRole("button", { name: step, exact: true });
  for (let i = 0; i < (step === "Mint on Sepolia" && (await status()) === "RECEIVED" ? 0 : 30) && !(await button.count() && await button.isEnabled()); i++) {
    await w.page.waitForTimeout(10000);
    await w.page.reload({ waitUntil: "networkidle" });
    if (/RECONCILIATION/.test(await status() ?? "")) break;
  }
  console.log(step, "status", await status(), "buttons", await button.count());
  if (!(await button.count())) continue;
  w.log.splice(0);
  await button.click();
  await w.page.waitForTimeout(8000);
  if (await w.page.locator("[role=dialog]", { hasText: "Wallet confirmation review" }).count()) await confirmWallet(w, 15000);
  console.log(w.log.join("\n").slice(0, 1200));
}
for (let i = 0; i < 30 && !/COMPLETED|FAILED|RECONCILIATION/.test(await status() ?? ""); i++) {
  await w.page.waitForTimeout(10000);
  await w.page.reload({ waitUntil: "networkidle" });
}
console.log("final", await status());
console.log("SCREEN", (await main.innerText()).replace(/\n+/g, " | ").slice(0, 900));
await w.browser.close();
