// Guided Acme / INV-1042 walkthrough. Pure and import-free: no network, no wallet, no storage.
export const CASE = {
  org: "Acme Finance (fictional)",
  invoice: "INV-1042",
  supplier: "Northwind Parts (fictional supplier)",
  operator: "Finance operator",
  approvers: ["Approver A", "Approver B", "Approver C"],
  beneficiary: "sim-beneficiary-01",
  network: "Stellar Testnet to Sepolia (simulated)",
} as const;
// Whole simulated USDC. shortcut: integers only, use 7-decimal BigInt if real amounts ever feed this.
export const POLICY = { single: 25_000, daily: 50_000, outstanding: 30_000, quorum: 2, feeBps: 50 } as const;
export const FEE = 10;

export type Phase = "PROPOSE" | "APPROVE" | "DELIVER" | "CLAIM" | "CLOSED";
export interface Journey {
  phase: Phase;
  amount: number;
  approvals: readonly string[];
  capacityCleared: boolean;
  resolution: "NONE" | "APPLIED" | "RECLAIMED";
  /** Last refusal, or null when the last action was accepted. */
  refusal: { code: string; detail: string } | null;
}
export type JourneyAction =
  | { type: "propose"; amount: number }
  | { type: "approve"; who: string }
  | { type: "deposit" | "clearCapacity" | "retry" | "reclaim" };

export const journeyStart: Journey = { phase: "PROPOSE", amount: 10_000, approvals: [], capacityCleared: false, resolution: "NONE", refusal: null };

const usdc = (n: number) => `${n.toLocaleString("en-US")} USDC`;

export function policyRefusal(amount: number): Journey["refusal"] {
  if (!Number.isSafeInteger(amount) || amount <= FEE)
    return { code: "AMOUNT_INVALID", detail: `Enter a whole amount above the ${usdc(FEE)} fee.` };
  for (const [code, rule, limit] of [
    ["SINGLE_CAP_EXCEEDED", "single payment cap", POLICY.single],
    ["OUTSTANDING_CAP_EXCEEDED", "outstanding cap", POLICY.outstanding],
    ["DAILY_CAP_EXCEEDED", "daily cap", POLICY.daily],
  ] as const)
    if (amount > limit)
      return { code, detail: `Rule: ${rule}. Observed: ${usdc(amount)}. Limit: ${usdc(limit)}. Next: lower the amount.` };
  if (FEE * 10_000 > amount * POLICY.feeBps)
    return { code: "FEE_CEILING_EXCEEDED", detail: `Rule: fee ceiling 0.5%. Observed: ${usdc(FEE)} on ${usdc(amount)}. Next: raise the amount to at least ${usdc((FEE * 10_000) / POLICY.feeBps)}.` };
  return null;
}

export function journeyStep(s: Journey, a: JourneyAction): Journey {
  const refuse = (code: string, detail: string): Journey => ({ ...s, refusal: { code, detail } });
  const ok = (next: Partial<Journey>): Journey => ({ ...s, ...next, refusal: null });
  if (a.type === "retry" || a.type === "reclaim") {
    if (s.phase === "CLOSED") return refuse("CLAIM_CLOSED", "This claim is already closed. Nothing moves a second time.");
    if (s.phase !== "CLAIM") return refuse("NO_CLAIM", "There is no claim yet.");
    if (a.type === "reclaim") return ok({ phase: "CLOSED", resolution: "RECLAIMED" });
    if (!s.capacityCleared) return refuse("ACTION_CAPACITY_EXCEEDED", "Deposit capacity has not cleared. The claim stays held.");
    return ok({ phase: "CLOSED", resolution: "APPLIED" });
  }
  if (a.type === "propose" && s.phase === "PROPOSE") {
    const refusal = policyRefusal(a.amount);
    return refusal ? { ...s, amount: a.amount, refusal } : ok({ amount: a.amount, phase: "APPROVE" });
  }
  if (a.type === "approve" && s.phase === "APPROVE") {
    if (!(CASE.approvers as readonly string[]).includes(a.who)) return refuse("ROLE_FORBIDDEN", `${a.who} is not an approver.`);
    if (s.approvals.includes(a.who)) return refuse("DUPLICATE_APPROVAL", `${a.who} already approved.`);
    const approvals = [...s.approvals, a.who];
    return ok({ approvals, phase: approvals.length >= POLICY.quorum ? "DELIVER" : "APPROVE" });
  }
  if (a.type === "deposit" && s.phase === "DELIVER") return ok({ phase: "CLAIM" });
  if (a.type === "clearCapacity" && s.phase === "CLAIM") return ok({ capacityCleared: true });
  return refuse("OUT_OF_ORDER", "That step is not available now.");
}

export function ledger(s: Journey) {
  const net = s.amount - FEE;
  const delivered = s.phase === "CLAIM" || s.phase === "CLOSED";
  return {
    gross: s.amount,
    fee: delivered ? FEE : 0,
    credit: delivered ? net : 0,
    applied: s.resolution === "APPLIED" ? net : 0,
    reclaimed: s.resolution === "RECLAIMED" ? net : 0,
    liability: s.phase === "CLAIM" ? net : 0,
  };
}
