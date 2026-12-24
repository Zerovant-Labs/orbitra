import type { LedgerEntry, Transition } from "./client";

/**
 * Gross held for an intent: the reservation posting that shares a transaction with its timeline.
 * The intent record carries no amount and the quote is only known to the browser that asked for it.
 */
export function heldAmount(ledger: LedgerEntry[], timeline: Transition[]): string {
  const seen = new Set(timeline.map((t) => t.evidenceId));
  return ledger.find((e) => (e.credit === "held" || e.credit === "transit") && seen.has(e.evidenceId))?.amount ?? "";
}
