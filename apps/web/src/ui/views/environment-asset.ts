export interface EnvironmentAsset {
  id: string;
  decimals: number;
}

/** The one Stellar testnet USDC that /api/v1/assets lists; null (no writes) if absent or ambiguous. */
export function pickStellarUsdc(items: unknown): EnvironmentAsset | null {
  if (!Array.isArray(items)) return null;
  const found = items.filter(
    (a) => a?.network === "stellar:testnet" && a.symbol === "USDC" && a.testOnly === true && String(a.id).startsWith("stellar:testnet/credit/USDC:") && Number.isInteger(a.decimals),
  );
  return found.length === 1 ? { id: found[0].id, decimals: found[0].decimals } : null;
}
