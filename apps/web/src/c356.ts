// Wording for the C03/C05/C06 screens. A missing number or empty reply is never shown as a result.

export function replenishmentView(r: { proposal: { id: string; asset: string; shortfall: string } | null }) {
  return r.proposal
    ? { title: "Replenishment proposed", text: `${r.proposal.id}: short ${r.proposal.shortfall} of ${r.proposal.asset}. Nothing was funded or authorized.` }
    : { title: "No new proposal", text: "The reply gives no reason. This is not proof that the balance is above the floor: cooldown, pause or a missing active policy also return nothing." };
}

export const FUNDING_DECISIONS = {
  PENDING: "Threshold not reached and the deadline has not passed.",
  REVOKED_HELD: "A participant is revoked. The pool stays held until its deadline.",
  THRESHOLD_MET: "The threshold is met. Nothing was dispatched and no spend is authorized.",
  BLOCKED: "The pool is blocked. Planned shares are released. Shares with an unknown submission stay held.",
} as const;

export function forecastRows(b: {
  verdict: "ADVISORY" | "ABSTAIN";
  observations: number | string;
  modelAbsError: string;
  baselineAbsError: string;
  forecasts: readonly { id: string; madeAt: number; horizonAt: number; predicted: string | null; actual: string | null }[];
}) {
  const scored = Number(b.observations) > 0;
  const time = (s: number) => new Date(s * 1000).toISOString();
  return {
    // Zero observations would otherwise read as a perfect score.
    modelError: scored ? b.modelAbsError : "not measured",
    baselineError: scored ? b.baselineAbsError : "not measured",
    rows: b.forecasts.map((f) => ({
      id: f.id,
      made: time(f.madeAt),
      horizon: time(f.horizonAt),
      predicted: b.verdict === "ADVISORY" && f.predicted !== null ? f.predicted : "withheld",
      actual: f.actual ?? "not observed",
    })),
  };
}
