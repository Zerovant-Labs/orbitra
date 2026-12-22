// Pure helpers for the B09/C01/C02 screens. An unmeasured or unvalued figure stays unknown.

/** A count over its denominator. With nothing submitted there is no rate, so none is shown. */
export function share(n: string | number, of: string | number): string {
  return String(of) === "0" ? `${n} of 0 (no rate)` : `${n} of ${of}`;
}

export function bpsText(bps: number | null): string {
  return bps === null ? "Unknown" : `${bps} bps`;
}

/** The service takes a gas asset and amount together or not at all. */
export function gasQuery(body: Record<string, unknown>): { gasAsset: string; gasDue: string } | undefined {
  const { gasAsset, gasDue } = body as { gasAsset?: string; gasDue?: string };
  if (!gasAsset && !gasDue) return undefined;
  if (!gasAsset || !gasDue) throw { status: 400, code: "INVALID_INPUT", message: "Enter both a gas asset and a gas amount, or neither." };
  return { gasAsset, gasDue };
}
