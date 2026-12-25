/** Browser Soroban RPC. Inlined at build; `next.config.ts` allows an https override in connect-src. */
export const SOROBAN_RPC_URL = process.env.NEXT_PUBLIC_ORBITRA_SOROBAN_RPC_URL || "https://soroban-testnet.stellar.org";

/** Browser Sepolia RPC for reads; same build-time override rule as the Soroban one. */
export const SEPOLIA_RPC_URL = process.env.NEXT_PUBLIC_ORBITRA_SEPOLIA_RPC_URL || "https://ethereum-sepolia-rpc.publicnode.com";

/** Relays a signed testnet transaction. Acceptance is not confirmation: the indexer reads the result. */
export async function submitSignedXdr(signedXdr: string, fetcher: typeof fetch = fetch): Promise<string> {
  const res = await fetcher(SOROBAN_RPC_URL, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "sendTransaction", params: { transaction: signedXdr } }),
  });
  const result = (await res.json())?.result;
  if (!res.ok || (result?.status !== "PENDING" && result?.status !== "DUPLICATE") || !result.hash) {
    throw new Error(`The network did not accept the transaction (${result?.status ?? res.status}).`);
  }
  return result.hash as string;
}
