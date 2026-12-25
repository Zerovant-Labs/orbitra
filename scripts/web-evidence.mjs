#!/usr/bin/env node
// Signed record of the web-app CCTP runs against config/testnet.manifest.json.
//   node scripts/web-evidence.mjs generate <signing-key>   re-reads every transaction on chain, writes and signs
//   node scripts/web-evidence.mjs verify                   signature, manifest and spec digests, on-chain status
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "..");
const at = (p) => path.join(ROOT, p);
const sha = (p) => createHash("sha256").update(fs.readFileSync(at(p))).digest("hex");
const OUT = "evidence/e01/testnet/web-release.json";
const NS = "orbitra-release-evidence";
const manifest = JSON.parse(fs.readFileSync(at("config/testnet.manifest.json"), "utf8"));
// The manifest keeps the spec sums it ran against beside it, as in verify-evidence.mjs.
const PINNED = "config/testnet.manifest.SHA256SUMS";
const SPEC_SUMS = fs.existsSync(at(PINNED)) ? PINNED : "spec/SHA256SUMS";

async function readChain(network, hash) {
  if (network === "Stellar") {
    const r = await (await fetch(`https://horizon-testnet.stellar.org/transactions/${hash}`)).json();
    if (r.successful !== true) throw new Error(`Stellar ${hash} not successful`);
    return { height: r.ledger, to: null, at: r.created_at };
  }
  const receipt = async (url) => {
    const res = await fetch(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "eth_getTransactionReceipt", params: [hash] }),
    });
    return (await res.json()).result;
  };
  // Public RPCs prune history and answer null; only then ask the archive host. A found receipt is never overridden.
  const r = (await receipt(manifest.runtime.sepoliaRpcUrl)) ?? (await receipt(process.env.ORBITRA_SEPOLIA_ARCHIVE_RPC_URL || "https://sepolia.drpc.org"));
  if (!r) throw new Error(`Sepolia ${hash} receipt unavailable on both RPCs`);
  if (r.status !== "0x1") throw new Error(`Sepolia ${hash} not successful`);
  return { height: Number(r.blockNumber), to: r.to };
}

// Sections and rows of the human-readable record are the only source of hashes.
function recorded() {
  const out = [];
  let section = "";
  for (const line of fs.readFileSync(at("evidence/e01/testnet/cctp-web.md"), "utf8").split("\n")) {
    if (line.startsWith("## ")) section = line.slice(3);
    const m = line.match(/^\|\s*([^|]+?)\s*\|\s*(Stellar|Sepolia)\s*\|\s*`((?:0x)?[0-9a-f]{64})`/);
    if (m) out.push({ run: section, step: m[1], network: m[2], hash: m[3] });
  }
  if (!out.length) throw new Error("no transactions found in cctp-web.md");
  return out;
}

const mode = process.argv[2];
if (mode === "generate") {
  const transactions = [];
  for (const t of recorded()) transactions.push({ ...t, ...(await readChain(t.network, t.hash)) });
  const record = {
    schema: "orbitra.web-evidence/1",
    generatedAt: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    generatedAtCommit: execFileSync("git", ["rev-parse", "HEAD"], { cwd: ROOT }).toString().trim(),
    specDigest: sha(SPEC_SUMS),
    configDigest: sha("config/testnet.manifest.json"),
    contracts: manifest.contracts,
    transactions,
    limitations: [
      "Covers CCTP only. LayerZero and Axelar were not run on this deployment.",
      "A scripted test wallet signed; no browser wallet extension was used.",
      "The runs happened on successive builds during testing, not all on generatedAtCommit.",
      "The rejected-deposit and reclaim run used a low-capacity vault pair and rail, not the manifest set.",
      "The Sepolia to Stellar run used a separate test treasury; its Stellar mint was sent outside the app.",
      "Retry after a rejected deposit was not exercised.",
    ],
  };
  fs.writeFileSync(at(OUT), `${JSON.stringify(record, null, 2)}\n`);
  fs.rmSync(at(`${OUT}.sig`), { force: true });
  execFileSync("ssh-keygen", ["-Y", "sign", "-n", NS, "-f", process.argv[3], at(OUT)], { stdio: "inherit" });
} else if (mode === "verify") {
  execFileSync(
    "ssh-keygen",
    ["-Y", "verify", "-f", at("evidence/lead/allowed-signers"), "-I", "orbitra-host-a", "-n", NS, "-s", at(`${OUT}.sig`)],
    { input: fs.readFileSync(at(OUT)), stdio: ["pipe", "inherit", "inherit"] },
  );
  const r = JSON.parse(fs.readFileSync(at(OUT), "utf8"));
  if (r.specDigest !== sha(SPEC_SUMS)) throw new Error("spec digest drift");
  if (r.configDigest !== sha("config/testnet.manifest.json")) throw new Error("manifest changed since signing");
  if (manifest.specDigest !== r.specDigest) throw new Error("manifest.specDigest differs");
  for (const t of r.transactions) await readChain(t.network, t.hash);
  console.log(`web-evidence OK: ${r.transactions.length} transactions`);
} else {
  console.error("usage: web-evidence.mjs generate <signing-key> | verify");
  process.exit(2);
}
