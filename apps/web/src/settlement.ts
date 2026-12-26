// Public settlement receipt and deposit capacity, version 1: spec/fixtures/public-settlement/CONTRACT.md.
// Pure functions only: the offline /judge preview imports this file.
import { parseSettlement, verifySettlement } from "@orbitra/sdk";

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
  evidence: { mode: "LIVE" | "RECORDED"; completeness: Completeness; observedAt: string | null; finalizedBlock: number | null; missing?: string[] };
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

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;
// Transaction hashes become explorer links.
const SEPOLIA_TX = /^0x[0-9a-f]{64}$/i;
const optionalTx = (v: unknown) => v === null || v === undefined || (typeof v === "string" && SEPOLIA_TX.test(v));

/** A body that is not a version 1 receipt is no evidence at all. UNSUPPORTED carries nothing else. */
export function parseReceipt(body: unknown): SettlementReceipt | null {
  if (!isObject(body) || body.version !== 1 || !isObject(body.evidence)) return null;
  if (body.evidence.completeness === "UNSUPPORTED") return body as unknown as SettlementReceipt;
  const sections = [body.source, body.delivery, body.application, body.disposition, body.amounts, body.binding, body.eligibility];
  if (!sections.every(isObject)) return null;
  try {
    parseSettlement(body); // enums and base-unit amounts, shared with other consumers
  } catch {
    return null;
  }
  const r = body as unknown as SettlementReceipt;
  const { mode, missing } = r.evidence;
  const ok =
    (mode === "LIVE" || mode === "RECORDED") &&
    (missing === undefined || Array.isArray(missing)) &&
    /^[0-9a-f]{64}$/.test(r.source.txHash ?? "") &&
    // The only supported route: 7-decimal Stellar USDC to 6-decimal Sepolia USDC.
    r.source.decimals === 7 &&
    r.amounts.decimals === 6 &&
    optionalTx(r.delivery.txHash) &&
    optionalTx(r.disposition.txHash) &&
    Array.isArray(r.application.attempts) &&
    r.application.attempts.every((a) => SEPOLIA_TX.test(a.txHash));
  return ok ? r : null;
}

/** Base units to a decimal string with at least two places. Unknown is never zero. */
export function money(value: string | null | undefined, decimals: number): string {
  if (value === null || value === undefined || !/^\d+$/.test(value)) return "unknown";
  if (/^0+$/.test(value)) return "0";
  const padded = value.padStart(decimals + 1, "0");
  const frac = padded.slice(padded.length - decimals).replace(/0+$/, "");
  return `${BigInt(padded.slice(0, padded.length - decimals))}.${frac.padEnd(2, "0")}`;
}

/** An identical re-delivery counts once. Records that disagree both stay, so the conflict shows. */
export function uniqueAttempts(attempts: Attempt[]): Attempt[] {
  const seen = new Map(attempts.map((a) => [JSON.stringify(a).toLowerCase(), a]));
  return [...seen.values()].sort((a, b) => a.attempt - b.attempt);
}

export function headline(r: SettlementReceipt): string {
  if (r.evidence.completeness !== "COMPLETE") return "Delivery, deposit and reclaim not confirmed";
  if (r.source.status === "FAILED") return "The burn failed. Nothing was sent.";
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

/** The same evidence as JSON. A recorded receipt never points at the live read. */
export const jsonHref = (r: SettlementReceipt) =>
  `${r.evidence.mode === "LIVE" ? "/api/v1/public/settlements" : "/recorded"}/${r.source.txHash}`;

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

  const complete = r.evidence.completeness === "COMPLETE";
  const fact = (text: string) => (complete ? text : `Not confirmed while the evidence is ${r.evidence.completeness}.`);
  // A failed burn has no delivery or claim to read; "Unknown" would suggest money is out there.
  if (complete && r.source.status === "FAILED") {
    return [
      ["Did the USDC arrive?", "No. The burn failed."],
      ["Was the deposit completed?", "No. There was nothing to deposit."],
      ["Who controls the money, where, and how much?", "No USDC left the treasury in this transaction."],
      ["What can the beneficiary do next?", "Nothing to recover from this transaction."],
    ];
  }
  const next =
    !complete
      ? "No action is suggested while the evidence is incomplete."
      : r.nextAction === "WAIT"
        ? "Wait. No beneficiary action is indicated yet."
        : r.disposition.holder === "VAULT"
        ? `Retry or reclaim through the signed-in app${r.eligibility.reclaimAt ? ` (reclaim from ${r.eligibility.reclaimAt})` : ""}.${rejected.some((a) => a.reasonCode === 15) ? " Code 15 is a fixed cap: the same amount cannot succeed on retry." : ""}`
        : "Nothing further on this claim.";

  return [
    ["Did the USDC arrive?", fact(arrived)],
    ["Was the deposit completed?", fact(done)],
    ["Who controls the money, where, and how much?", fact(control)],
    ["What can the beneficiary do next?", next],
  ];
}

export type Link = { label: string; url: string };

const explorer = (hash: string) =>
  hash.startsWith("0x") ? `https://sepolia.etherscan.io/tx/${hash}` : `https://stellar.expert/explorer/testnet/tx/${hash}`;

/** The public transactions behind the receipt, in order. Outcomes are named only when the evidence is COMPLETE. */
export function chainLinks(r: SettlementReceipt): Link[] {
  const complete = r.evidence.completeness === "COMPLETE";
  const links: Link[] = [{ label: `Stellar ${r.source.status === "BURNED" ? "burn" : "transaction"}`, url: explorer(r.source.txHash) }];
  if (r.delivery.txHash) links.push({ label: complete ? "Vault funded on Sepolia" : "Sepolia funding transaction", url: explorer(r.delivery.txHash) });
  for (const a of uniqueAttempts(r.application.attempts)) {
    const outcome = `: ${a.outcome.toLowerCase()}${a.reasonCode != null ? ` (code ${a.reasonCode})` : ""}`;
    links.push({ label: `Deposit attempt ${a.attempt}${complete ? outcome : ""}`, url: explorer(a.txHash) });
  }
  if (r.disposition.holder === "BENEFICIARY" && r.disposition.txHash) {
    links.push({ label: complete ? "Reclaimed by the beneficiary" : "Reclaim transaction", url: explorer(r.disposition.txHash) });
  }
  return links;
}

const PROBLEMS: Record<string, string> = {
  SOURCE_HASH_MISMATCH: "The source transaction differs from the approved one.",
  DIGEST_MISMATCH: "The digest differs from the approved one.",
  VAULT_MISMATCH: "The vault differs from the approved one.",
  TARGET_MISMATCH: "The deposit contract differs from the approved one.",
  BENEFICIARY_MISMATCH: "The beneficiary differs from the approved one.",
  AMOUNT_MISMATCH: "The amounts do not add up.",
  CONFLICTING: "The records contradict each other.",
  DUPLICATE_ATTEMPT: "Two different records claim the same attempt.",
  MISSING_EVIDENCE: "Evidence is missing.",
  MALFORMED: "The receipt is malformed.",
};

/**
 * Local consistency check of supplied evidence against an approved binding, using the SDK rules. It reads
 * no chain. Problems force CONTRADICTORY or UNAVAILABLE, which removes every retry or resend suggestion.
 */
export function checkReceipt(r: SettlementReceipt, approved: SettlementReceipt["binding"]): { receipt: SettlementReceipt; notes: string[] } {
  const attempts = uniqueAttempts(r.application.attempts);
  const receipt = { ...r, application: { ...r.application, attempts } };
  let reasons: string[];
  try {
    reasons = verifySettlement(parseSettlement(receipt), {
      digest: approved.digest ?? undefined,
      vault: approved.vault ?? undefined,
      target: approved.target ?? undefined,
      beneficiary: approved.beneficiary ?? undefined,
    }).reasons;
  } catch {
    reasons = ["MALFORMED"];
  }
  // Reasons that only restate the receipt's own completeness are not new problems.
  const found = reasons.filter((code) => code in PROBLEMS);
  if (r.disposition.holder === "BENEFICIARY" && !r.disposition.txHash && !found.includes("MISSING_EVIDENCE")) found.push("MISSING_EVIDENCE");
  const notes = found.map((code) => PROBLEMS[code]!);
  if (attempts.length < r.application.attempts.length) notes.push("A repeated log was ignored. Totals are unchanged.");
  if (!found.length) return { notes, receipt };
  const completeness: Completeness = found.every((code) => code === "MISSING_EVIDENCE") ? "UNAVAILABLE" : "CONTRADICTORY";
  return { notes, receipt: { ...receipt, evidence: { ...r.evidence, completeness }, nextAction: "REVIEW_EVIDENCE" } };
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
// `cap` is absent when the contract could not be read.
export type Capacity = { cap?: string | null; netMin: string | null; netMax: string | null; status: CapacityStatus; observedAt: string | null };

export function capacityStatus(cap: string | null, netMin: string | null, netMax: string | null): CapacityStatus {
  if (cap === null || netMin === null || netMax === null) return "UNCERTAIN";
  if (BigInt(netMin) > BigInt(cap)) return "EXCEEDS";
  return BigInt(netMax) > BigInt(cap) ? "UNCERTAIN" : "FITS";
}

/**
 * Why this quote must not reach a signature, or null. A testnet deposit quote without capacity is unknown,
 * not fine; LOCAL quotes carry none. The mode is fixed by the build, so a dropped backend cannot unlock it. The API enforces the same rule at reservation and dispatch.
 */
export function depositBlock(action: string, capacity: Capacity | undefined | null, mode: "LOCAL" | "TESTNET"): string | null {
  if (action !== "REFERENCE_DEPOSIT" || capacity?.status === "FITS" || (!capacity && mode === "LOCAL")) return null;
  return capacity?.status === "EXCEEDS"
    ? "This amount is over the deposit cap. The deposit would be rejected after the burn. Nothing is signed."
    : "The deposit capacity is not confirmed. Request a new quote and review it before signing.";
}
