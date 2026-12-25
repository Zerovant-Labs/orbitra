// Public settlement receipt and deposit capacity, version 1: spec/fixtures/public-settlement/CONTRACT.md.
// Pure functions only: the offline /judge preview imports this file.

export type Completeness = "COMPLETE" | "PENDING" | "UNAVAILABLE" | "AMBIGUOUS" | "CONTRADICTORY" | "UNSUPPORTED";
export type NextAction = "NONE" | "WAIT" | "BENEFICIARY_MAY_RETRY_OR_RECLAIM" | "DO_NOT_PAY_AGAIN_REVIEW" | "REVIEW_EVIDENCE";

export type Attempt = {
  attempt: number;
  outcome: string;
  reasonCode: number | null;
  txHash: string;
  block: number | string | null;
  logIndex: number | null;
};

export type SettlementReceipt = {
  version: 1;
  evidence: { mode: "LIVE" | "RECORDED"; completeness: Completeness; observedAt: string | null; finalizedBlock: number | string | null; missing?: string[] };
  source: { txHash: string; status: "BURNED" | "FAILED" | "UNKNOWN"; ledger: number | null; decimals: number; amount: string | null };
  delivery: { state: "PENDING" | "ATTESTED" | "FUNDED" | "UNKNOWN"; nonce: string | null; txHash: string | null };
  application: { result: "NOT_ATTEMPTED" | "DEPOSITED" | "REJECTED" | "UNKNOWN"; attempts: Attempt[] };
  disposition: {
    holder: "IN_TRANSIT" | "VAULT" | "APPLICATION" | "BENEFICIARY" | "UNKNOWN";
    claimState: number | null;
    address: string | null;
    amount: string | null;
    txHash: string | null;
  };
  amounts: { decimals: number; gross: string | null; fee: string | null; net: string | null; deposited: string | null; reclaimed: string | null };
  binding: { digest: string | null; vault: string | null; target: string | null; beneficiary: string | null; depositCap: string | null };
  eligibility: { reclaimAt: string | null };
  nextAction: NextAction;
  explanation: string;
};

const COMPLETENESS: readonly string[] = ["COMPLETE", "PENDING", "UNAVAILABLE", "AMBIGUOUS", "CONTRADICTORY", "UNSUPPORTED"];
const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

/** A body that is not a version 1 receipt is no evidence at all. UNSUPPORTED carries nothing else. */
export function parseReceipt(body: unknown): SettlementReceipt | null {
  if (!isObject(body) || body.version !== 1 || !isObject(body.evidence)) return null;
  if (!COMPLETENESS.includes(body.evidence.completeness as string)) return null;
  if (body.evidence.completeness !== "UNSUPPORTED") {
    const sections = [body.source, body.delivery, body.application, body.disposition, body.amounts, body.binding, body.eligibility];
    if (!sections.every(isObject) || !Array.isArray((body.application as Record<string, unknown>).attempts)) return null;
  }
  return body as unknown as SettlementReceipt;
}

/** Base units to a decimal string with at least two places. Unknown is never zero. */
export function money(value: string | null | undefined, decimals: number): string {
  if (value === null || value === undefined || !/^\d+$/.test(value)) return "unknown";
  if (/^0+$/.test(value)) return "0";
  const padded = value.padStart(decimals + 1, "0");
  const frac = padded.slice(padded.length - decimals).replace(/0+$/, "");
  return `${BigInt(padded.slice(0, padded.length - decimals))}.${frac.padEnd(2, "0")}`;
}

/** Repeated or re-delivered logs count once. */
export function uniqueAttempts(attempts: Attempt[]): Attempt[] {
  const seen = new Map(attempts.map((a) => [`${a.txHash.toLowerCase()}:${a.logIndex}`, a]));
  return [...seen.values()].sort((a, b) => a.attempt - b.attempt);
}

export function headline(r: SettlementReceipt): string {
  const d = r.amounts.decimals;
  const delivered = r.delivery.state === "FUNDED" ? money(r.amounts.net, d) : "not confirmed";
  const reclaimed = money(r.amounts.reclaimed, d);
  const where = reclaimed !== "0" && reclaimed !== "unknown" ? " on Sepolia" : "";
  return `Delivered ${delivered} · Deposited ${money(r.amounts.deposited, d)} · Reclaimed ${reclaimed}${where}`;
}

/** Anything short of COMPLETE never suggests a retry or a resend, whatever nextAction says. */
export function decision(r: SettlementReceipt): string {
  switch (r.evidence.completeness) {
    case "PENDING":
      return "Wait. The evidence is not final. Do not resend.";
    case "UNAVAILABLE":
      return "A source could not be read. Nothing more is confirmed. Do not resend.";
    case "AMBIGUOUS":
      return "More than one record matches. Review the evidence. Do not resend.";
    case "CONTRADICTORY":
      return "The records conflict. Review the evidence. Do not resend.";
    case "UNSUPPORTED":
      return "No settlement receipt exists for this kind of transaction.";
  }
  switch (r.nextAction) {
    case "DO_NOT_PAY_AGAIN_REVIEW":
      return "Do not pay again. Review the invoice.";
    case "BENEFICIARY_MAY_RETRY_OR_RECLAIM":
      return "Do not pay again. The beneficiary may retry or reclaim.";
    case "WAIT":
      return "Wait. Do not resend.";
    case "REVIEW_EVIDENCE":
      return "Review the evidence before any action.";
    case "NONE":
      if (r.source.status === "FAILED") return "The burn failed. No USDC left the treasury in this transaction.";
      return r.application.result === "DEPOSITED" ? "Deposit confirmed. Do not pay again." : "No action is indicated.";
    default:
      return "Review the evidence before any action.";
  }
}

/** The four questions a payment reviewer has to answer. */
export function answers(r: SettlementReceipt): [string, string][] {
  const d = r.amounts.decimals;
  const attempts = uniqueAttempts(r.application.attempts);
  const rejected = attempts.filter((a) => a.outcome === "REJECTED");
  const held = money(r.disposition.amount, d);
  const to = r.disposition.address ?? "unknown";

  const arrived = {
    FUNDED: `Yes. ${money(r.amounts.net, d)} USDC reached the Sepolia vault.`,
    ATTESTED: "Not yet. Circle attested the burn; the Sepolia vault is not funded.",
    PENDING: "Not yet.",
    UNKNOWN: "Unknown.",
  }[r.delivery.state] ?? "Unknown.";

  const done = {
    DEPOSITED: `Yes. ${money(r.amounts.deposited, d)} USDC was deposited.`,
    REJECTED: `No. Rejected ${rejected.length} time(s)${rejected[0]?.reasonCode != null ? `, code ${rejected[0].reasonCode}` : ""}.`,
    NOT_ATTEMPTED: "Not attempted.",
    UNKNOWN: "Unknown.",
  }[r.application.result] ?? "Unknown.";

  const control = {
    BENEFICIARY: `The beneficiary ${to} received ${held} USDC on Sepolia, as of the observed block. Later spending is not tracked. A return to Stellar is a separate transfer.`,
    VAULT: `The vault holds ${held} USDC on Sepolia for beneficiary ${to}.`,
    APPLICATION: `The deposit contract holds ${held} USDC on Sepolia, credited to ${r.binding.beneficiary ?? "an unknown account"}.`,
    IN_TRANSIT: "In transit between chains. The Stellar treasury no longer holds it.",
    UNKNOWN: "Unknown.",
  }[r.disposition.holder] ?? "Unknown.";

  const next =
    r.evidence.completeness !== "COMPLETE"
      ? "No action is suggested while the evidence is incomplete."
      : r.disposition.holder === "VAULT"
        ? `Retry or reclaim through the signed-in app${r.eligibility.reclaimAt ? ` (reclaim from ${r.eligibility.reclaimAt})` : ""}.${rejected.some((a) => a.reasonCode === 15) ? " Code 15 is a fixed cap: the same amount cannot succeed on retry." : ""}`
        : "Nothing further on this claim.";

  return [
    ["Did the USDC arrive?", arrived],
    ["Was the deposit completed?", done],
    ["Who controls the money, where, and how much?", control],
    ["What can the beneficiary do next?", next],
  ];
}

export type Link = { label: string; url: string };

const explorer = (hash: string) =>
  hash.startsWith("0x") ? `https://sepolia.etherscan.io/tx/${hash}` : `https://stellar.expert/explorer/testnet/tx/${hash}`;

/** The public transactions behind the receipt, in order. */
export function chainLinks(r: SettlementReceipt): Link[] {
  const links: Link[] = [{ label: `Stellar ${r.source.status === "BURNED" ? "burn" : "transaction"}`, url: explorer(r.source.txHash) }];
  if (r.delivery.txHash) links.push({ label: "Vault funded on Sepolia", url: explorer(r.delivery.txHash) });
  for (const a of uniqueAttempts(r.application.attempts)) {
    const why = a.reasonCode != null ? ` (code ${a.reasonCode})` : "";
    links.push({ label: `Deposit attempt ${a.attempt}: ${a.outcome.toLowerCase()}${why}`, url: explorer(a.txHash) });
  }
  if (r.disposition.holder === "BENEFICIARY" && r.disposition.txHash) {
    links.push({ label: "Reclaimed by the beneficiary", url: explorer(r.disposition.txHash) });
  }
  return links;
}

/**
 * Local consistency check of supplied evidence against an approved binding. It reads no chain.
 * Problems force CONTRADICTORY or UNAVAILABLE, which removes every retry or resend suggestion.
 */
export function checkReceipt(r: SettlementReceipt, approved: SettlementReceipt["binding"]): { receipt: SettlementReceipt; notes: string[] } {
  const conflicts: string[] = [];
  const gaps: string[] = [];
  const same = (a: string | null, b: string | null) => (a ?? "").toLowerCase() === (b ?? "").toLowerCase();
  if (!same(r.binding.beneficiary, approved.beneficiary) || (r.disposition.holder === "BENEFICIARY" && !same(r.disposition.address, approved.beneficiary))) {
    conflicts.push("The beneficiary differs from the approved one.");
  }
  if (!same(r.binding.vault, approved.vault)) conflicts.push("The vault differs from the approved one.");
  if (!same(r.binding.digest, approved.digest)) conflicts.push("The digest differs from the approved one.");

  const { gross, fee, net, deposited, reclaimed } = r.amounts;
  if (gross === null || fee === null || net === null || deposited === null || reclaimed === null) {
    gaps.push("An amount is missing.");
  } else {
    if (BigInt(gross) !== BigInt(fee) + BigInt(net)) conflicts.push("Gross is not fee plus net.");
    if (BigInt(deposited) + BigInt(reclaimed) > BigInt(net)) conflicts.push("Deposit and reclaim together exceed what arrived.");
    const scale = 10n ** BigInt(r.source.decimals - r.amounts.decimals);
    if (r.source.amount !== null && BigInt(r.source.amount) !== BigInt(gross) * scale) conflicts.push("The burned amount differs from the gross amount.");
  }
  if (r.disposition.holder === "BENEFICIARY" && !r.disposition.txHash) gaps.push("The reclaim transaction is missing.");

  const attempts = uniqueAttempts(r.application.attempts);
  const notes = [...conflicts, ...gaps];
  if (attempts.length < r.application.attempts.length) notes.push("A repeated log was ignored. Totals are unchanged.");
  const completeness: Completeness = conflicts.length ? "CONTRADICTORY" : gaps.length ? "UNAVAILABLE" : r.evidence.completeness;
  return {
    notes,
    receipt: {
      ...r,
      application: { ...r.application, attempts },
      evidence: { ...r.evidence, completeness },
      nextAction: conflicts.length || gaps.length ? "REVIEW_EVIDENCE" : r.nextAction,
    },
  };
}

const OTHER = `0x${"1".repeat(40)}`;

/** The changes a reviewer can try on the recorded case. */
export const CHANGES: readonly [string, string, (r: SettlementReceipt) => SettlementReceipt][] = [
  ["repeat", "A rejection log arrives twice", (r) => ({ ...r, application: { ...r.application, attempts: [...r.application.attempts, ...r.application.attempts.slice(-1)] } })],
  ["beneficiary", "A different beneficiary", (r) => ({ ...r, disposition: { ...r.disposition, address: OTHER } })],
  ["vault", "A different vault", (r) => ({ ...r, binding: { ...r.binding, vault: OTHER } })],
  ["amount", "A changed amount", (r) => ({ ...r, amounts: { ...r.amounts, gross: "2500000", net: "2500000" } })],
  ["missing", "The reclaim record is missing", (r) => ({ ...r, disposition: { ...r.disposition, txHash: null }, amounts: { ...r.amounts, reclaimed: null } })],
  ["conflict", "Deposited and reclaimed both claimed", (r) => ({ ...r, application: { ...r.application, result: "DEPOSITED" }, amounts: { ...r.amounts, deposited: r.amounts.net } })],
];

export type CapacityStatus = "FITS" | "EXCEEDS" | "UNCERTAIN";
export type Capacity = { cap: string | null; netMin: string | null; netMax: string | null; status: CapacityStatus; observedAt: string | null };

export function capacityStatus(cap: string | null, netMin: string | null, netMax: string | null): CapacityStatus {
  if (cap === null || netMin === null || netMax === null) return "UNCERTAIN";
  if (BigInt(netMin) > BigInt(cap)) return "EXCEEDS";
  return BigInt(netMax) > BigInt(cap) ? "UNCERTAIN" : "FITS";
}

/**
 * Why this quote must not reach a signature, or null. A live deposit quote without capacity is unknown,
 * not fine; simulated quotes carry none. The API enforces the same rule at reservation and dispatch.
 */
export function depositBlock(action: string, capacity: Capacity | undefined | null, live: boolean): string | null {
  if (action !== "REFERENCE_DEPOSIT" || capacity?.status === "FITS" || (!capacity && !live)) return null;
  return capacity?.status === "EXCEEDS"
    ? "This amount is over the deposit cap. The deposit would be rejected after the burn. Nothing is signed."
    : "The deposit capacity is not confirmed. Request a new quote and review it before signing.";
}
