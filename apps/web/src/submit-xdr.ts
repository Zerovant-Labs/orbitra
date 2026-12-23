/** Relays a signed testnet transaction. Acceptance is not confirmation: the indexer reads the result. */
export async function submitSignedXdr(signedXdr: string, fetcher: typeof fetch = fetch): Promise<string> {
  const res = await fetcher("https://soroban-testnet.stellar.org", {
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
