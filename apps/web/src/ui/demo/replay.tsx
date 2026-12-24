"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import type { FixtureScenario } from "../../docs";
import { fmt } from "./format";
import { AlertBox, Button, Card, Icon, Kv, Pill, StatusBadge } from "../primitives";

// LAB-ENGINE-BEGIN (pure, import-free: loaded verbatim by tests/e08/E08-B.spec.ts)
export type LabRole = "ADMIN" | "OPERATOR" | "AUDITOR" | "AGENT" | "PUBLIC";
export type LabCaseId =
  | "happy"
  | "provider-lag"
  | "provider-outage"
  | "failed-action"
  | "stale-quote"
  | "lost-response"
  | "approval-rejected"
  | "capacity-failure"
  | "altered-recipient"
  | "duplicate-dispatch"
  | "revoked-agent"
  | "stale-oracle"
  | "role-denial"
  | "partial-legs";
export type LabOutcome = "COMPLETED" | "PENDING" | "RECOVERABLE" | "REJECTED" | "UNKNOWN";
export interface LabResult {
  label: "SIMULATED";
  caseId: LabCaseId;
  role: LabRole;
  outcome: LabOutcome;
  reasonCode: string;
  holdMade: boolean;
  signingCalls: 0;
  resubmitAllowed: boolean;
  expectedReason: string;
  matchesExpected: boolean;
  note: string;
}
export interface LabState {
  seed: number;
  role: LabRole;
  runs: readonly LabResult[];
}
export const LAB_SEED = 7;
export const LAB_ROLES: readonly LabRole[] = ["ADMIN", "OPERATOR", "AUDITOR", "AGENT", "PUBLIC"];
const APPROVERS: readonly LabRole[] = ["ADMIN", "OPERATOR"];
interface LabCaseSpec {
  label: string;
  outcome: LabOutcome;
  reason: string;
  hold: boolean;
  resubmit: boolean;
  note: string;
}
export const LAB_CASES: Record<LabCaseId, LabCaseSpec> = {
  happy: { label: "Completed deposit", outcome: "COMPLETED", reason: "OK", hold: true, resubmit: false, note: "Receipt and destination action both verified." },
  "provider-lag": { label: "Provider lag / delayed finality", outcome: "PENDING", reason: "DELIVERY_PENDING", hold: true, resubmit: false, note: "Missing evidence is UNKNOWN, not success. Hold stays." },
  "provider-outage": { label: "Provider outage", outcome: "UNKNOWN", reason: "PROVIDER_UNAVAILABLE", hold: true, resubmit: false, note: "No fallback provider after dispatch. Observe only." },
  "failed-action": { label: "Destination action failed", outcome: "RECOVERABLE", reason: "ACTION_FAILED_CLAIM_HELD", hold: true, resubmit: false, note: "Bridge transfer stays final. Net funds held as an eligible claim." },
  "stale-quote": { label: "Stale quote", outcome: "REJECTED", reason: "QUOTE_EXPIRED", hold: false, resubmit: true, note: "Rejected before dispatch. A new quote and policy evaluation are required." },
  "lost-response": { label: "Lost submit response", outcome: "UNKNOWN", reason: "SUBMISSION_UNKNOWN", hold: true, resubmit: false, note: "Ambiguous submission is never replayed. Reconcile from chain evidence." },
  "approval-rejected": { label: "Approval rejected", outcome: "REJECTED", reason: "APPROVAL_REJECTED", hold: false, resubmit: false, note: "No hold or debit is made." },
  "capacity-failure": { label: "Destination capacity exceeded", outcome: "RECOVERABLE", reason: "ACTION_CAPACITY_EXCEEDED", hold: true, resubmit: false, note: "Action reverted after receipt. Claim preserved." },
  "altered-recipient": { label: "Altered recipient", outcome: "REJECTED", reason: "RECIPIENT_NOT_ALLOWED", hold: false, resubmit: false, note: "The treasury contract returns Recipient for a beneficiary outside the policy list." },
  "duplicate-dispatch": { label: "Duplicate dispatch", outcome: "REJECTED", reason: "REPLAY", hold: false, resubmit: false, note: "The treasury contract returns Replay for a used nonce or intent. The first attempt is unchanged." },
  "revoked-agent": { label: "Revoked agent", outcome: "REJECTED", reason: "GRANT_REVOKED", hold: false, resubmit: false, note: "The treasury contract returns Approval for an intent under a revoked grant." },
  "stale-oracle": { label: "Stale price", outcome: "UNKNOWN", reason: "PRICE_UNKNOWN", hold: false, resubmit: false, note: "API risk check only: prices older than 60 s count as unknown. The treasury contract reads no price." },
  "role-denial": { label: "Auditor tries to approve", outcome: "REJECTED", reason: "ROLE_FORBIDDEN", hold: false, resubmit: false, note: "An auditor session cannot approve. No hold is made." },
  "partial-legs": { label: "Multi-leg, one leg rejected", outcome: "RECOVERABLE", reason: "LEG_REJECTED", hold: true, resubmit: false, note: "Applied legs stay closed; only the rejected leg can be retried or reclaimed. Model only: multi-leg dispatch is not deployed." },
};
export const LAB_CASE_IDS = Object.keys(LAB_CASES) as LabCaseId[];

export function labReset(role: LabRole = "ADMIN"): LabState {
  return { seed: LAB_SEED, role, runs: [] };
}
export function labSwitchRole(state: LabState, role: LabRole): LabState {
  return LAB_ROLES.includes(role) ? { ...state, role } : state;
}
/** Deterministic: result depends only on (case, role). Injected timeouts never satisfy an expected contract rejection. */
export function labRun(state: LabState, caseId: LabCaseId): LabState {
  const c = LAB_CASES[caseId];
  const mayApprove = APPROVERS.includes(state.role);
  const denied = !mayApprove && caseId !== "stale-quote";
  const reasonCode = denied ? "ROLE_FORBIDDEN" : c.reason;
  const result: LabResult = {
    label: "SIMULATED",
    caseId,
    role: state.role,
    outcome: denied ? "REJECTED" : c.outcome,
    reasonCode,
    holdMade: denied ? false : c.hold,
    signingCalls: 0,
    resubmitAllowed: denied ? false : c.resubmit,
    expectedReason: mayApprove ? c.reason : "ROLE_FORBIDDEN",
    matchesExpected: false,
    note: denied ? `Role ${state.role} cannot approve or dispatch. No hold made.` : c.note,
  };
  result.matchesExpected = result.reasonCode === result.expectedReason;
  return { ...state, runs: [...state.runs, result] };
}

export interface HistoricalRecord {
  recordId: string;
  specDigest: string;
  routeVersion: string;
  policyVersion: string;
  sourceGross: string;
  actualFee: string;
  actualCredit: string;
  status: string;
}
export interface ReplayPins {
  specDigest: string;
  routeVersion: string;
  policyVersion: string;
}
export interface ReplayResult {
  label: "HISTORICAL" | "SIMULATED";
  parity: "MATCH" | "MISMATCH" | "REFUSED";
  reasonCode: string;
  recomputedCredit: string | null;
  liveOutput: null;
}
/** Source has 7 decimals, destination/fee 6: credit = floor(gross/10) - fee. Parity refused when any pin differs. */
export function replayHistorical(rec: HistoricalRecord, pins: ReplayPins): ReplayResult {
  if (rec.specDigest !== pins.specDigest || rec.routeVersion !== pins.routeVersion || rec.policyVersion !== pins.policyVersion) {
    return { label: "SIMULATED", parity: "REFUSED", reasonCode: "REVISION_MISMATCH", recomputedCredit: null, liveOutput: null };
  }
  const credit = BigInt(rec.sourceGross) / 10n - BigInt(rec.actualFee);
  const ok = rec.status === "DENIED" ? rec.actualCredit === "0" : credit.toString() === rec.actualCredit;
  return { label: "HISTORICAL", parity: ok ? "MATCH" : "MISMATCH", reasonCode: ok ? "OK" : "CREDIT_DIFFERS", recomputedCredit: credit.toString(), liveOutput: null };
}
// LAB-ENGINE-END

const STATE_NOTE: Record<string, string> = {
  DRAFT: "Intent bound to route, asset, amount and beneficiary.",
  AWAITING_APPROVAL: "Waiting for the exact intent digest to be approved.",
  AUTHORIZED: "Approval consumed against the exact intent digest.",
  RESERVED: "Policy capacity held for the full gross amount.",
  FINALIZED: "Source transaction finalized on Stellar Testnet.",
  PENDING: "Waiting for provider delivery evidence.",
  RECEIVED: "Destination credit observed on Sepolia.",
  ACTION_PENDING: "Destination action submitted to the vault.",
  ACTION_FAILED: "Destination action failed after receipt. The bridge transfer stays final.",
  RECOVERABLE: "Net funds are held as an eligible claim in OrbitraVault.",
  RECLAIMED: "Beneficiary reclaimed the full claim from the vault.",
  COMPLETED: "ReferenceDeposit action completed and verified.",
  DENIED: "Policy denied the intent before any hold or debit.",
};

const SHORT_NAME: Record<string, string> = {
  success: "Completed deposit",
  recoverable: "Action failed / claim preserved",
  reclaimed: "Beneficiary reclaim",
  denial: "Policy denial",
};

const SOURCE_STAGES = new Set(["DRAFT", "AWAITING_APPROVAL", "AUTHORIZED", "RESERVED", "FINALIZED", "DENIED"]);

function chainFor(state: string): string {
  return SOURCE_STAGES.has(state) || state === "PENDING" ? "stellar:testnet" : "eip155:11155111";
}

function ReplayTimeline({ items, upto }: { items: readonly string[]; upto: number }) {
  return (
    <div className="timeline" role="list" aria-label="Replay timeline">
      {items.map((item, i) => {
        const reached = i <= upto;
        const bad = /FAILED|RECOVERABLE|DENIED/.test(item);
        return (
          <div className="event" role="listitem" key={item} aria-current={i === upto ? "step" : undefined}>
            <span className={`event-dot ${!reached ? "pending" : bad ? "warn" : ""}`.trim()}>
              <Icon name={!reached ? "clock" : bad ? "alert" : "check"} size={13} />
            </span>
            <div className="event-body">
              <b style={{ color: reached ? "var(--text)" : "var(--muted)" }}>{item.replaceAll("_", " ")}</b>
              <p>{STATE_NOTE[item] ?? "Evidence checkpoint"} ({chainFor(item)} fixture)</p>
            </div>
            <time>{i === upto ? "Current" : ""}</time>
          </div>
        );
      })}
    </div>
  );
}

export function SettlementReplay({ scenarios, preview = false }: { scenarios: readonly FixtureScenario[]; preview?: boolean }) {
  const [id, setId] = useState(scenarios[0]?.id ?? "success");
  const [step, setStep] = useState(() => (scenarios[0]?.milestones.length ?? 1) - 1);
  const [playing, setPlaying] = useState(false);
  const s = scenarios.find((x) => x.id === id) ?? scenarios[0];
  const last = (s?.milestones.length ?? 1) - 1;
  const p = Math.min(step, last);
  const running = playing && p < last;
  useEffect(() => {
    if (!running) return;
    const timer = setTimeout(() => setStep(p + 1), 2500);
    return () => clearTimeout(timer);
  }, [running, p]);
  if (!s) return null;
  const active = s.milestones[p];
  const receivedAt = s.milestones.indexOf("RECEIVED");
  const credited = receivedAt >= 0 && p >= receivedAt;

  return (
    <div id="replay-content">
      <Card>
        <div className="card-heading">
          <div>
            <h3>Interactive settlement replay</h3>
            <p className="small">SIMULATED · synthetic local fixture, not a historical or live transaction</p>
          </div>
          <StatusBadge status={active} />
        </div>
        <div className="tabs" role="group" aria-label="Fixture scenario selector">
          {scenarios.map((x) => (
            <button
              key={x.id}
              type="button"
              className="tab"
              aria-pressed={x.id === s.id}
              onClick={() => {
                setId(x.id);
                setStep(0);
                setPlaying(false);
              }}
            >
              {SHORT_NAME[x.id] ?? x.label}
            </button>
          ))}
        </div>
        <div className="grid g2" style={{ marginTop: 20 }}>
          <div>
            <ReplayTimeline items={s.milestones} upto={p} />
          </div>
          <div className="stack">
            <Card className="tight">
              <div className="metric-label">Gross source USDC</div>
              <div className="metric">{fmt(s.sourceGross, 7)}</div>
              <hr />
              <Kv label="Actual asset fee">{fmt(s.actualFee, 6)} USDC</Kv>
              <Kv label="Destination credit">{credited ? `${fmt(s.actualCredit, 6)} USDC` : "Not yet observed"}</Kv>
              <Kv label="Claim remaining">
                {active === "RECOVERABLE"
                  ? `${fmt(s.claimRemaining, 6)} USDC`
                  : active === "RECLAIMED"
                    ? `Before reclaim ${fmt(s.actualCredit, 6)} USDC, after reclaim 0.000000 USDC`
                    : "-"}
              </Kv>
              <Kv label="Fixture status">
                <StatusBadge status={active} />
              </Kv>
            </Card>
            <AlertBox title="Exact evidence boundary" tone="warn">
              {active === "RECOVERABLE"
                ? "The eligible claim is held on Sepolia. After a capacity rejection the beneficiary can reclaim at once. The bridge transfer is final."
                : active === "RECLAIMED"
                  ? `The beneficiary received ${fmt(s.actualCredit, 6)} USDC on Sepolia (synthetic). The claim is closed.`
                : active === "DENIED"
                  ? "No hold or debit is made when the policy denies an intent."
                  : `Replay moves through recorded local fixture stages. Intent ${s.intentId} is a synthetic fixture ID.`}
            </AlertBox>
          </div>
        </div>
        <div className="between wraprow" style={{ marginTop: 16 }}>
          <span className="small" aria-live="polite">
            Step {p + 1} / {s.milestones.length}
          </span>
          <div className="flex">
            <Button size="s" onClick={() => { setStep(0); setPlaying(false); }}>
              Reset
            </Button>
            {preview ? (
              <>
                <Button size="s" disabled={p === 0} onClick={() => { setStep(Math.max(0, p - 1)); setPlaying(false); }}>
                  Back
                </Button>
                <Button size="s" disabled={p >= last} onClick={() => setPlaying(!running)}>
                  <Icon name={running ? "pause" : "play"} size={14} /> {running ? "Pause" : "Play"}
                </Button>
              </>
            ) : null}
            <Button size="s" variant="primary" disabled={p >= last} onClick={() => setStep(Math.min(last, p + 1))}>
              <Icon name="play" size={14} /> Next stage
            </Button>
            {preview ? null : (
              <Link className="btn s" href="/app/transfers">
                Open transfers <Icon name="arrow" />
              </Link>
            )}
          </div>
        </div>
      </Card>
    </div>
  );
}

const PINS: ReplayPins = { specDigest: "local-fixture-spec", routeVersion: "cctp-stellar-sepolia-usdc-v1", policyVersion: "1" };

export function SettlementLab({ scenarios }: { scenarios: readonly FixtureScenario[] }) {
  const [lab, setLab] = useState<LabState>(() => labReset());
  const [altered, setAltered] = useState(false);
  const s = scenarios[0];
  const last = lab.runs[lab.runs.length - 1];
  const rec: HistoricalRecord | null = s
    ? { recordId: "fixture-success", ...PINS, sourceGross: s.sourceGross, actualFee: s.actualFee, actualCredit: s.actualCredit, status: s.status }
    : null;
  const replay = rec ? replayHistorical(rec, altered ? { ...PINS, policyVersion: "2" } : PINS) : null;

  return (
    <div id="lab-content" className="stack">
      <Card>
        <div className="card-heading">
          <div>
            <h3>Settlement Lab</h3>
            <p className="small">SIMULATED · deterministic · no wallet, no signing provider, no network calls</p>
          </div>
          <Pill tone="warn">SIMULATED</Pill>
        </div>
        <label className="small" htmlFor="lab-role">Role</label>{" "}
        <select id="lab-role" value={lab.role} onChange={(e) => setLab(labSwitchRole(lab, e.target.value as LabRole))}>
          {LAB_ROLES.map((r) => (
            <option key={r} value={r}>{r}</option>
          ))}
        </select>
        <div className="tabs" role="group" aria-label="Lab cases" style={{ marginTop: 12 }}>
          {LAB_CASE_IDS.map((id) => (
            <button key={id} type="button" className="tab" onClick={() => setLab(labRun(lab, id))}>
              {LAB_CASES[id].label}
            </button>
          ))}
        </div>
        <div aria-live="polite" style={{ marginTop: 12 }}>
          {last ? (
            <Kv label="Last run">
              {last.label} · {last.outcome} · {last.reasonCode} · hold {last.holdMade ? "held" : "none"} · signing calls {last.signingCalls}
            </Kv>
          ) : (
            <p className="small">Pick a case. Expected outcomes are fixed by the case, not by wall-clock time.</p>
          )}
          {last ? <p className="small">{last.note}</p> : null}
        </div>
        <Button size="s" onClick={() => setLab(labReset(lab.role))}>Reset simulation</Button>
      </Card>
      <Card>
        <div className="card-heading">
          <h3>Synthetic replay</h3>
          <Pill tone="warn">SIMULATED</Pill>
        </div>
        <p className="small">Recomputes a synthetic fixture record. Not a historical or live transaction.</p>
        {replay ? (
          <Kv label="Parity">
            {replay.parity} · {replay.reasonCode}
            {replay.recomputedCredit ? ` · recomputed credit ${fmt(replay.recomputedCredit, 6)} USDC` : ""}
          </Kv>
        ) : null}
        <Button size="s" onClick={() => setAltered(!altered)}>
          {altered ? "Restore pinned revision" : "Alter policy revision"}
        </Button>
      </Card>
    </div>
  );
}
