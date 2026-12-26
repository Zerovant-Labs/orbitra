// Server side: read one testnet transaction from fixed public endpoints. The hash is the only outside input.
import fs from "node:fs";
import path from "node:path";
import { Address, xdr } from "@stellar/stellar-sdk";

const HORIZON = "https://horizon-testnet.stellar.org";
// publicnode prunes old receipts, so a null there is asked again elsewhere.
const SEPOLIA_RPCS = ["https://ethereum-sepolia-rpc.publicnode.com", "https://sepolia.drpc.org"];
const SEPOLIA_USDC = "0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const TRANSFER_TOPIC = "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef";

export type TxCheck = {
  chain: "Stellar testnet" | "Ethereum Sepolia";
  hash: string;
  outcome: "SUCCESS" | "FAILED" | "PENDING" | "NOT_FOUND" | "UNKNOWN";
  block: number | null;
  time: string | null;
  contract: string | null;
  amounts: string[];
  explorer: string;
  /** Files under evidence/ that contain this hash; null when evidence/ is not on this server. */
  evidence: string[] | null;
};

/** 0x-prefixed is Sepolia, bare hex is Stellar, anything else is rejected. */
export function parseTxHash(input: string): { hash: string; sepolia: boolean } | null {
  const m = /^(0x)?([0-9a-f]{64})$/.exec(input.trim().toLowerCase());
  return m ? { hash: m[0], sepolia: Boolean(m[1]) } : null;
}

const units = (v: bigint, decimals: number) => {
  const s = v.toString().padStart(decimals + 1, "0");
  return `${s.slice(0, -decimals)}.${s.slice(-decimals)}`.replace(/\.?0+$/, "");
};

let evidenceCache: [string, string][] | null = null;
export function findEvidence(dir: string, hash: string): string[] | null {
  if (!fs.existsSync(dir)) return null;
  evidenceCache ??= (fs.readdirSync(dir, { recursive: true, encoding: "utf8" }) as string[])
    .filter((f) => /\.(json|jsonl|md|log)$/.test(f))
    .map((f) => [`evidence/${f}`, fs.readFileSync(path.join(dir, f), "utf8").toLowerCase()]);
  const needle = hash.replace(/^0x/, "");
  return evidenceCache.filter(([, text]) => text.includes(needle)).map(([f]) => f).sort();
}

type Chain = Omit<TxCheck, "evidence">;
type Fetch = typeof fetch;
const opts = () => ({ cache: "no-store" as const, redirect: "error" as const, signal: AbortSignal.timeout(10_000) });

async function stellar(base: Chain, get: Fetch): Promise<Chain> {
  const res = await get(`${HORIZON}/transactions/${base.hash}`, opts());
  if (res.status === 404) return { ...base, outcome: "NOT_FOUND" };
  if (!res.ok) return base;
  const tx = await res.json();
  if (typeof tx.successful !== "boolean") return base;
  const out: Chain = { ...base, outcome: tx.successful ? "SUCCESS" : "FAILED", block: tx.ledger, time: tx.created_at };
  // Details are optional: if they cannot be read, the status above still stands.
  try {
    const ops = await get(`${HORIZON}/transactions/${base.hash}/operations?limit=20&include_failed=true`, opts());
    for (const op of (await ops.json())._embedded.records) {
      const target = op.parameters?.[0];
      if (!out.contract && target?.type === "Address") {
        const address = Address.fromScVal(xdr.ScVal.fromXDR(target.value, "base64")).toString();
        if (address.startsWith("C")) out.contract = address;
      }
      // A failed transaction moved nothing, whatever its operations asked for.
      if (!tx.successful) continue;
      for (const c of op.asset_balance_changes ?? (op.amount ? [op] : [])) {
        out.amounts.push(`${c.type ?? op.type} ${c.amount} ${c.asset_code ?? (c.asset_type === "native" ? "XLM" : "?")}`);
      }
    }
  } catch {
    // contract and amounts stay unknown
  }
  return out;
}

async function sepolia(base: Chain, get: Fetch): Promise<Chain> {
  // The first answer wins. A null counts only when every endpoint gave one.
  const rpc = async (method: string) => {
    let failed = false;
    for (const url of SEPOLIA_RPCS) {
      try {
        const res = await get(url, {
          ...opts(),
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params: [base.hash] }),
        });
        const body = await res.json();
        if (!res.ok || body.error || body.result === undefined) failed = true;
        else if (body.result) return body.result;
      } catch {
        failed = true;
      }
    }
    if (failed) throw new Error("rpc");
    return null;
  };
  const receipt = await rpc("eth_getTransactionReceipt");
  if (!receipt) {
    const tx = await rpc("eth_getTransactionByHash");
    // Mined but no receipt anywhere: the result is unknown, not pending.
    return { ...base, outcome: !tx ? "NOT_FOUND" : tx.blockNumber ? "UNKNOWN" : "PENDING" };
  }
  const amounts: string[] = [];
  for (const log of receipt.logs ?? []) {
    if (log.topics?.[0] !== TRANSFER_TOPIC || log.topics.length !== 3 || log.data.length !== 66) continue;
    const value = BigInt(log.data);
    amounts.push(log.address.toLowerCase() === SEPOLIA_USDC ? `transfer ${units(value, 6)} USDC` : `transfer ${value} base units of ${log.address}`);
  }
  return {
    ...base,
    outcome: receipt.status === "0x1" ? "SUCCESS" : receipt.status === "0x0" ? "FAILED" : "UNKNOWN",
    block: Number(receipt.blockNumber),
    contract: receipt.to ?? receipt.contractAddress ?? null,
    amounts,
  };
}

export async function checkTx(
  { hash, sepolia: isSepolia }: { hash: string; sepolia: boolean },
  evidenceDir: string,
  get: Fetch = fetch,
): Promise<TxCheck> {
  const base: Chain = {
    chain: isSepolia ? "Ethereum Sepolia" : "Stellar testnet",
    hash,
    outcome: "UNKNOWN",
    block: null,
    time: null,
    contract: null,
    amounts: [],
    explorer: isSepolia ? `https://sepolia.etherscan.io/tx/${hash}` : `https://stellar.expert/explorer/testnet/tx/${hash}`,
  };
  // A provider that fails or answers nonsense leaves the outcome UNKNOWN, never success.
  const chain = await (isSepolia ? sepolia : stellar)(base, get).catch(() => base);
  let files: string[] | null = null;
  try {
    files = findEvidence(evidenceDir, hash);
  } catch {
    // unreadable evidence does not fail the chain lookup
  }
  return { ...chain, evidence: files };
}
