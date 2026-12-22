// Pure helpers for the B04/B05/B06 screens. Only what the service reported counts.

export function inboundView(o: { status: "CREDITED" | "QUARANTINED"; reason: string | null; minted: string }) {
  if (o.status === "CREDITED") return { tone: "success" as const, text: `Credited ${o.minted}` };
  return { tone: "warn" as const, text: `Quarantined ${o.minted}, held and not credited (${o.reason ?? "no reason given"})` };
}

export function legsSummary(legs: readonly { state: "PENDING" | "APPLIED" | "REJECTED" }[]): string {
  const n = (s: string) => legs.filter((l) => l.state === s).length;
  if (legs.length === 0) return "No legs reported";
  return `${n("APPLIED")} applied, ${n("REJECTED")} rejected, ${n("PENDING")} pending, of ${legs.length}`;
}
