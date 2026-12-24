import type { LedgerEntry, Transition } from "./client";

/**
 * Gross held for an intent: the reservation posting that shares a transaction with its timeline.
 * The intent record carries no amount and the quote is only known to the browser that asked for it.
 */
/** Ledger and audit rows carry no intent id on the wire: match their evidence against intent history. */
export function intentIdByEvidence(
  intents: readonly { intent: { id: string; digest: string }; timeline: readonly { evidenceId?: string | null }[] }[]
): (evidenceId: string) => string {
  const norm = (v: string) => v.toLowerCase().replace(/^0x/, "");
  const ids = new Map<string, string>();
  for (const { intent, timeline } of intents) {
    for (const value of [intent.digest, ...timeline.map((t) => t.evidenceId)]) {
      if (!value) continue;
      const key = norm(value);
      if (/^0*$/.test(key)) continue;
      // Evidence shared by two intents identifies neither.
      ids.set(key, (ids.get(key) ?? intent.id) === intent.id ? intent.id : "");
    }
  }
  return (evidenceId) => ids.get(norm(evidenceId)) ?? "";
}

export function heldAmount(ledger: LedgerEntry[], timeline: Transition[]): string {
  const seen = new Set(timeline.map((t) => t.evidenceId));
  return ledger.find((e) => (e.credit === "held" || e.credit === "transit") && seen.has(e.evidenceId))?.amount ?? "";
}

/** Finality takes minutes; the API refuses a second payload after this hint lapses. */
const SENT_HOLD_MS = 30 * 60 * 1000;

export function rememberSent(
  storage: Pick<Storage, "getItem" | "setItem"> | null | undefined,
  intentId: string,
  phase: string,
  nowMs = Date.now()
): void {
  storage?.setItem(`orbitra.sent.${intentId}.${phase}`, String(nowMs));
}

export function sentRecently(
  storage: Pick<Storage, "getItem"> | null | undefined,
  intentId: string,
  phase: string,
  nowMs = Date.now()
): boolean {
  const at = Number(storage?.getItem(`orbitra.sent.${intentId}.${phase}`) ?? NaN);
  return nowMs - at < SENT_HOLD_MS;
}
