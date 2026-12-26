// Public settlement receipt, version 1 (spec/fixtures/public-settlement/CONTRACT.md).
// Mirrors crates/sdk `settlement`; shared cases live in spec/fixtures/public-settlement/parity.
// parseSettlement reads an API response. verifySettlement checks that the supplied evidence agrees
// with itself and with the caller's own expected values. Neither fetches live chain data.

const COMPLETENESS = ["COMPLETE", "PENDING", "UNAVAILABLE", "AMBIGUOUS", "CONTRADICTORY", "UNSUPPORTED"] as const;
const SOURCE = ["BURNED", "FAILED", "UNKNOWN"] as const;
const DELIVERY = ["PENDING", "ATTESTED", "FUNDED", "UNKNOWN"] as const;
const APPLICATION = ["NOT_ATTEMPTED", "DEPOSITED", "REJECTED", "UNKNOWN"] as const;
const HOLDER = ["IN_TRANSIT", "VAULT", "APPLICATION", "BENEFICIARY", "UNKNOWN"] as const;
const ACTION = ["NONE", "WAIT", "BENEFICIARY_MAY_RETRY_OR_RECLAIM", "DO_NOT_PAY_AGAIN_REVIEW", "REVIEW_EVIDENCE"] as const;

export type SettlementNextAction = (typeof ACTION)[number];

export interface SettlementAttempt {
  attempt: number;
  outcome: "DEPOSITED" | "REJECTED";
  txHash: string;
  logIndex: number | null;
}

/** The fields verification reads. Amounts are base-unit integer strings; unknown is null. */
export interface Settlement {
  completeness: (typeof COMPLETENESS)[number];
  sourceTxHash: string | null;
  sourceStatus: (typeof SOURCE)[number];
  sourceAmount: string | null;
  delivery: (typeof DELIVERY)[number];
  application: (typeof APPLICATION)[number];
  attempts: SettlementAttempt[];
  holder: (typeof HOLDER)[number];
  claimState: number | null;
  holderAddress: string | null;
  holderAmount: string | null;
  gross: string | null;
  fee: string | null;
  net: string | null;
  deposited: string | null;
  reclaimed: string | null;
  digest: string | null;
  vault: string | null;
  target: string | null;
  beneficiary: string | null;
  nextAction: SettlementNextAction;
}

/** Values the caller already trusts, for example from its own approval record. */
export interface SettlementExpected {
  sourceTxHash?: string;
  digest?: string;
  vault?: string;
  target?: string;
  beneficiary?: string;
}

export interface SettlementReport {
  outcome: "DEPOSITED" | "RECLAIMED" | "HELD_IN_VAULT" | "BURN_FAILED" | "UNVERIFIED";
  /** Empty exactly when outcome is not UNVERIFIED. */
  reasons: string[];
  net: string | null;
  deposited: string | null;
  reclaimed: string | null;
  nextAction: SettlementNextAction;
  currentFinality: "NOT_ESTABLISHED";
}

type Obj = Record<string, unknown>;

function fail(what: string): never {
  throw new TypeError(`Settlement receipt: invalid ${what}.`);
}
function obj(v: unknown, what: string): Obj {
  if (v === null || v === undefined) return {};
  if (typeof v !== "object" || Array.isArray(v)) fail(what);
  return v as Obj;
}
function text(v: unknown, what: string): string | null {
  if (v === null || v === undefined) return null;
  return typeof v === "string" ? v : fail(what);
}
function units(v: unknown, what: string): string | null {
  const s = text(v, what);
  return s === null || /^(0|[1-9][0-9]{0,37})$/.test(s) ? s : fail(what);
}
function int(v: unknown, what: string): number | null {
  if (v === null || v === undefined) return null;
  return typeof v === "number" && Number.isSafeInteger(v) && v >= 0 ? v : fail(what);
}
function pick<T extends string>(v: unknown, all: readonly T[], what: string): T {
  return all.includes(v as T) ? (v as T) : fail(what);
}

/** Parse only: throws TypeError on a malformed response. Unknown extra fields are ignored. */
export function parseSettlement(input: string | unknown): Settlement {
  const r = obj(typeof input === "string" ? (JSON.parse(input) as unknown) : input, "receipt");
  if (r.version !== 1) fail("version");
  const evidence = obj(r.evidence, "evidence");
  const source = obj(r.source, "source");
  const delivery = obj(r.delivery, "delivery");
  const application = obj(r.application, "application");
  const disposition = obj(r.disposition, "disposition");
  const amounts = obj(r.amounts, "amounts");
  const binding = obj(r.binding, "binding");
  const attempts = application.attempts ?? [];
  if (!Array.isArray(attempts)) fail("application.attempts");
  return {
    completeness: pick(evidence.completeness, COMPLETENESS, "evidence.completeness"),
    sourceTxHash: text(source.txHash, "source.txHash"),
    sourceStatus: pick(source.status ?? "UNKNOWN", SOURCE, "source.status"),
    sourceAmount: units(source.amount, "source.amount"),
    delivery: pick(delivery.state ?? "UNKNOWN", DELIVERY, "delivery.state"),
    application: pick(application.result ?? "UNKNOWN", APPLICATION, "application.result"),
    attempts: attempts.map((value: unknown): SettlementAttempt => {
      const a = obj(value, "attempt");
      return {
        attempt: int(a.attempt, "attempt.attempt") ?? fail("attempt.attempt"),
        outcome: pick(a.outcome, ["DEPOSITED", "REJECTED"] as const, "attempt.outcome"),
        txHash: text(a.txHash, "attempt.txHash") ?? fail("attempt.txHash"),
        logIndex: int(a.logIndex, "attempt.logIndex"),
      };
    }),
    holder: pick(disposition.holder ?? "UNKNOWN", HOLDER, "disposition.holder"),
    claimState: int(disposition.claimState, "disposition.claimState"),
    holderAddress: text(disposition.address, "disposition.address"),
    holderAmount: units(disposition.amount, "disposition.amount"),
    gross: units(amounts.gross, "amounts.gross"),
    fee: units(amounts.fee, "amounts.fee"),
    net: units(amounts.net, "amounts.net"),
    deposited: units(amounts.deposited, "amounts.deposited"),
    reclaimed: units(amounts.reclaimed, "amounts.reclaimed"),
    digest: text(binding.digest, "binding.digest"),
    vault: text(binding.vault, "binding.vault"),
    target: text(binding.target, "binding.target"),
    beneficiary: text(binding.beneficiary, "binding.beneficiary"),
    nextAction: pick(r.nextAction, ACTION, "nextAction"),
  };
}

const differs = (got: string | null, want: string | null | undefined) =>
  got !== null && want !== null && want !== undefined && got.toLowerCase() !== want.toLowerCase();

/** Local consistency check of supplied evidence. It does not read any chain. */
export function verifySettlement(s: Settlement, expected: SettlementExpected = {}): SettlementReport {
  const reasons = new Set<string>();
  const check = (bad: boolean, code: string) => {
    if (bad) reasons.add(code);
  };
  check(differs(s.sourceTxHash, expected.sourceTxHash), "SOURCE_HASH_MISMATCH");
  check(differs(s.digest, expected.digest), "DIGEST_MISMATCH");
  check(differs(s.vault, expected.vault), "VAULT_MISMATCH");
  check(differs(s.target, expected.target), "TARGET_MISMATCH");
  check(differs(s.beneficiary, expected.beneficiary), "BENEFICIARY_MISMATCH");

  let outcome: SettlementReport["outcome"] = "UNVERIFIED";
  if (s.completeness !== "COMPLETE") {
    reasons.add(s.completeness);
    check(s.nextAction === "BENEFICIARY_MAY_RETRY_OR_RECLAIM", "UNSAFE_ADVICE");
  } else if (s.sourceStatus === "FAILED") {
    check(s.delivery === "ATTESTED" || s.delivery === "FUNDED" || s.attempts.length > 0, "CONFLICTING");
    check(s.nextAction !== "NONE", "UNSAFE_ADVICE");
    outcome = "BURN_FAILED";
  } else {
    const required = [s.sourceTxHash, s.sourceAmount, s.gross, s.fee, s.net, s.deposited, s.reclaimed,
      s.holderAmount, s.digest, s.vault, s.target, s.beneficiary];
    const missing = s.sourceStatus !== "BURNED" || s.delivery !== "FUNDED" || s.holder === "UNKNOWN" ||
      s.application === "UNKNOWN" || required.includes(null);
    check(missing, "MISSING_EVIDENCE");
    if (!missing) {
      const [sent, gross, fee, net, deposited, reclaimed, held] = [s.sourceAmount, s.gross, s.fee, s.net,
        s.deposited, s.reclaimed, s.holderAmount].map((v) => BigInt(v as string)) as bigint[];
      // Stellar USDC has 7 decimals, the destination 6.
      check(sent !== gross! * 10n || gross !== fee! + net! || held !== net || deposited! + reclaimed! > net!,
        "AMOUNT_MISMATCH");

      check(s.attempts.some((a, i) => i > 0 && a.attempt <= s.attempts[i - 1]!.attempt) ||
        new Set(s.attempts.map((a) => `${a.txHash.toLowerCase()}/${a.logIndex}`)).size !== s.attempts.length,
        "DUPLICATE_ATTEMPT");

      const done = s.application === "DEPOSITED";
      const back = reclaimed! > 0n;
      const last = s.attempts.at(-1)?.outcome;
      check(
        deposited !== (done ? net : 0n) ||
          (back && (reclaimed !== net || done || s.holder !== "BENEFICIARY")) ||
          (done ? last !== "DEPOSITED" : s.attempts.some((a) => a.outcome === "DEPOSITED")) ||
          s.attempts.slice(0, -1).some((a) => a.outcome === "DEPOSITED") ||
          (s.application === "REJECTED" && last !== "REJECTED") ||
          s.holder === "IN_TRANSIT" ||
          (s.holder === "APPLICATION" && !done) ||
          (s.holder === "BENEFICIARY" && !done && !back) ||
          (s.holder === "VAULT" && (done || back)) ||
          (s.claimState !== null && ((s.claimState === 3) !== done || (s.claimState === 4) !== back)),
        "CONFLICTING",
      );

      check(s.holder === "BENEFICIARY" && differs(s.holderAddress, s.beneficiary), "BENEFICIARY_MISMATCH");
      check(s.holder === "VAULT" && differs(s.holderAddress, s.vault), "VAULT_MISMATCH");
      check(s.holder === "APPLICATION" && differs(s.holderAddress, s.target), "TARGET_MISMATCH");

      outcome = done ? "DEPOSITED" : back ? "RECLAIMED" : "HELD_IN_VAULT";
      const allowed: SettlementNextAction[] = done ? ["NONE"] : back ? ["DO_NOT_PAY_AGAIN_REVIEW"]
        : ["WAIT", "BENEFICIARY_MAY_RETRY_OR_RECLAIM"];
      check(!allowed.includes(s.nextAction), "UNSAFE_ADVICE");
    }
  }

  const ok = reasons.size === 0;
  const amounts = ok && outcome !== "BURN_FAILED";
  return {
    outcome: ok ? outcome : "UNVERIFIED",
    reasons: [...reasons],
    net: amounts ? s.net : null,
    deposited: amounts ? s.deposited : null,
    reclaimed: amounts ? s.reclaimed : null,
    nextAction: ok ? s.nextAction : reasons.size === 1 && reasons.has("PENDING") ? "WAIT" : "REVIEW_EVIDENCE",
    currentFinality: "NOT_ESTABLISHED",
  };
}
