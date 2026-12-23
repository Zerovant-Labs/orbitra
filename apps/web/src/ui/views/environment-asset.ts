export interface EnvironmentAsset {
  id: string;
  decimals: number;
}

/** The one test asset /api/v1/assets lists for a network and symbol; null (no writes) if absent or ambiguous. */
export function pickAsset(items: unknown, network: string, symbol: string): EnvironmentAsset | null {
  if (!Array.isArray(items)) return null;
  const found = items.filter(
    (a) => a?.network === network && a.symbol === symbol && a.testOnly === true && typeof a.id === "string" && a.id !== "" && Number.isInteger(a.decimals),
  );
  return found.length === 1 ? { id: found[0].id, decimals: found[0].decimals } : null;
}

export function pickStellarUsdc(items: unknown): EnvironmentAsset | null {
  const found = pickAsset(items, "stellar:testnet", "USDC");
  return found?.id.startsWith("stellar:testnet/credit/USDC:") ? found : null;
}

export type FieldEntry = { value: string; local: boolean };

/** Mode reads LOCAL until the runtime answers, so a fixture set then is marked LOCAL-only. */
export function fieldEntry(mode: string, value: string, fixtures: readonly string[]): FieldEntry {
  return { value, local: mode === "LOCAL" && fixtures.includes(value) };
}

/** What the field shows: a LOCAL-only entry gives way to the fallback; typed input is never filtered. */
export function shownValue(mode: string, entry: FieldEntry | null, fallback: string): string {
  return !entry || (entry.local && mode !== "LOCAL") ? fallback : entry.value;
}
