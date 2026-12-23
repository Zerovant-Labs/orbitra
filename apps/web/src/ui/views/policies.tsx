"use client";

import { minimumDecimals } from "./policy-minimum";
import { useEffect, useMemo, useState } from "react";
import {
  FIXTURE_IDS,
  SCREEN_STATES,
  resolveAssetDisplay,
  useTreasury,
  type ActionGuardResult,
  type Decision,
} from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import {
  AlertBox,
  Asset,
  Button,
  ButtonLink,
  Card,
  CardHead,
  Empty,
  Field,
  Icon,
  Kv,
  Mono,
  Num,
  Pill,
  StatusBadge,
  StatusNotice,
  Table,
} from "../primitives";

const srOnly = {
  position: "absolute",
  width: 1,
  height: 1,
  overflow: "hidden",
  clip: "rect(0 0 0 0)",
  whiteSpace: "nowrap",
} as const;

const UNSIGNED_INT_RE = /^\d+$/;

function assetMeta(assetId: string) {
  const resolved = resolveAssetDisplay(assetId);
  const label =
    assetId === FIXTURE_IDS.usdcSepoliaAsset || assetId.startsWith("eip155:")
      ? `Sepolia ${resolved.symbol} (${resolved.decimals} decimals)`
      : `${resolved.symbol} (${resolved.decimals} decimals)`;
  return { ...resolved, label };
}

function formatAtomicUnits(raw: string, decimals: number): string {
  const trimmed = raw.trim();
  if (!UNSIGNED_INT_RE.test(trimmed)) return trimmed;
  const normalized = trimmed.replace(/^0+/, "") || "0";
  if (decimals <= 0) return normalized;
  const padded = normalized.padStart(decimals + 1, "0");
  const splitIdx = padded.length - decimals;
  const whole = padded.slice(0, splitIdx);
  const frac = padded.slice(splitIdx).replace(/0+$/, "");
  return frac.length > 0 ? `${whole}.${frac}` : whole;
}

function getUtcWindowStatus(startIso: string, endIso: string): { label: string; tone: "success" | "warn" } {
  const nowMs = Date.now();
  const startMs = Date.parse(startIso);
  const endMs = Date.parse(endIso);
  if (Number.isNaN(startMs) || Number.isNaN(endMs)) return { label: "Invalid UTC window", tone: "warn" };
  if (nowMs < startMs) return { label: "Upcoming (UTC)", tone: "warn" };
  if (nowMs > endMs) return { label: "Expired (UTC)", tone: "warn" };
  return { label: "In UTC window", tone: "success" };
}

function formatCompactUtc(iso: string): string {
  if (!iso) return "-";
  return iso.endsWith("Z") ? iso.replace("T", " ").replace(/Z$/, " UTC") : `${iso} UTC`;
}

export function PoliciesView() {
  const { state, guard, simulatePolicyRules, preparePolicyPhase } = useTreasury();
  const unknownSubmission = state.intents.some((i) => i.intent.treasuryId === state.activeTreasuryId && i.intent.status === "SUBMISSION_UNKNOWN");
  const recoverableCount = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId && i.intent.status === "RECOVERABLE").length;
  const [simGross, setSimGross] = useState("10000000");
  const [simDecision, setSimDecision] = useState<Decision | null>(null);
  const [simError, setSimError] = useState<string | null>(null);
  const [isSimulating, setIsSimulating] = useState(false);
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);
  const [busyPolicyId, setBusyPolicyId] = useState<string | null>(null);
  const [selectedPolicyId, setSelectedPolicyId] = useState<string | null>(null);

  useEffect(() => {
    if (state.lastSimulationDecision) setSimDecision(state.lastSimulationDecision);
  }, [state.lastSimulationDecision]);

  const scopedPolicies = useMemo(
    () =>
      state.policies
        .filter((p) => p.treasuryId === state.activeTreasuryId)
        .slice()
        .sort((a, b) => b.version - a.version),
    [state.policies, state.activeTreasuryId],
  );
  const activePolicies = scopedPolicies.filter((p) => p.state === "ACTIVE");
  const draftPolicies = scopedPolicies.filter((p) => p.state === "DRAFT");
  const selectedPolicy =
    scopedPolicies.find((p) => p.id === selectedPolicyId) ?? activePolicies[0] ?? scopedPolicies[0] ?? null;

  const createGuard = guard("createPolicy", { expectedNetwork: "stellar:testnet" });
  const simGuard = guard("simulate", { isWrite: false });
  const activateGuard = guard("activate", { expectedNetwork: "stellar:testnet" });
  const revokeGuard = guard("revokePolicy", { expectedNetwork: "stellar:testnet" });

  const lifecycleGuardNotice = !activateGuard.allowed
    ? activateGuard
    : !revokeGuard.allowed
      ? revokeGuard
      : null;

  async function handlePolicyPhase(policyId: string, phase: "ACTIVATE" | "REVOKE") {
    if (busyPolicyId) return;
    const phaseGuard = phase === "ACTIVATE" ? activateGuard : revokeGuard;
    if (!phaseGuard.allowed) {
      setFeedback(phaseGuard);
      return;
    }
    setBusyPolicyId(policyId);
    setFeedback(null);
    try {
      const res = await Promise.resolve(preparePolicyPhase(policyId, phase));
      setFeedback(res);
    } catch (error) {
      setFeedback({
        allowed: false,
        errorCode: "INTERNAL",
        reason: error instanceof Error ? error.message : `Failed to prepare policy ${phase.toLowerCase()}.`,
        nextStep: "Verify your Stellar testnet wallet and API connectivity, then retry.",
      });
    } finally {
      setBusyPolicyId(null);
    }
  }

  async function handleSimulate() {
    if (!selectedPolicy || isSimulating) return;
    if (!simGuard.allowed) {
      setFeedback(simGuard);
      return;
    }
    const trimmed = simGross.trim();
    if (!UNSIGNED_INT_RE.test(trimmed) || /^0+$/.test(trimmed)) {
      setSimError("Enter a positive integer gross amount in atomic units.");
      return;
    }
    setSimError(null);
    setIsSimulating(true);
    try {
      const res = await Promise.resolve(simulatePolicyRules(selectedPolicy.id, trimmed));
      setFeedback(res.guard);
      if (res.decision) setSimDecision(res.decision);
    } catch (error) {
      setSimError(error instanceof Error ? error.message : "Policy simulation failed.");
    } finally {
      setIsSimulating(false);
    }
  }

  const selectedAsset = selectedPolicy ? assetMeta(selectedPolicy.rules.asset) : null;

  return (
    <AppFrame
      title="Spending policies"
      description="Review version history, UTC effective windows, and multi-approver quorums before changing a spending limit."
      actions={
        createGuard.allowed ? (
          <ButtonLink href="/app/policies/new" variant="primary">
            <Icon name="plus" /> New policy
          </ButtonLink>
        ) : (
          <Button variant="primary" disabled title={createGuard.reason}>
            <Icon name="plus" /> New policy
          </Button>
        )
      }
    >
      <div className="app-split">
        <div className="stack">
{state.simulatedState === "stale" ? <StatusNotice kind="stale" nextStep="Refresh before signing." /> : null}
{state.role === "PUBLIC" && state.walletConnected ? <StatusNotice kind="denied" nextStep="Ask an administrator for a role that can change this screen.">Your role is read-only here.</StatusNotice> : null}
{unknownSubmission ? <StatusNotice kind="interrupted">A submission for this treasury is unresolved{state.mode === "LOCAL" ? " (LOCAL fixture)" : ""}.</StatusNotice> : null}
{recoverableCount > 0 ? <StatusNotice kind="recovery">{recoverableCount} funded claim(s) remain recoverable by their beneficiary.</StatusNotice> : null}
          {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}
          {lifecycleGuardNotice && (!feedback || feedback.allowed) ? (
            <GuardedNotice guardResult={lifecycleGuardNotice} />
          ) : null}

          <Card aria-labelledby="pol-active-h">
            <CardHead
              title={<span id="pol-active-h">Active</span>}
              action={activePolicies.length > 0 ? <Pill tone="success">ACTIVE</Pill> : <Pill tone="warn">None</Pill>}
            />
            {activePolicies.length === 0 ? (
              <Empty
                title="No active policy"
                description={SCREEN_STATES.empty}
                action={
                  createGuard.allowed ? (
                    <ButtonLink href="/app/policies/new" variant="primary">New policy</ButtonLink>
                  ) : (
                    <Button variant="primary" disabled title={createGuard.reason}>New policy</Button>
                  )
                }
              />
            ) : (
              activePolicies.map((p) => {
                const meta = assetMeta(p.rules.asset);
                const windowStatus = getUtcWindowStatus(p.rules.start, p.rules.end);
                const approvers = p.rules.approvers ?? [];
                return (
                  <div key={p.id}>
                    <div className="flex">
                      <div className="iconbox large"><Icon name="shield" size={24} /></div>
                      <div style={{ minWidth: 0, overflowWrap: "anywhere" }}>
                        <h3>Version <Num>v{p.version}</Num></h3>
                        <p>Digest <Mono>{p.digest}</Mono> {"\u00b7"} immutable after activation</p>
                      </div>
                    </div>
                    <hr />
                    <Kv label="Asset"><span>{meta.label} {"\u00b7"} <Mono>{p.rules.asset}</Mono></span></Kv>
                    <Kv label="Routes">{p.rules.routes.join(", ")}</Kv>
                    <Kv label="Actions">{p.rules.actions.join(", ")}</Kv>
                    <Kv label="Beneficiaries">
                      <div className="stack" style={{ gap: 4 }}>
                        {p.rules.beneficiaries.map((addr) => <Mono key={addr}>{addr}</Mono>)}
                      </div>
                    </Kv>
                    <Kv label="Window (UTC)">
                      <span><Mono>{p.rules.start}</Mono> to <Mono>{p.rules.end}</Mono> <Pill tone={windowStatus.tone}>{windowStatus.label}</Pill></span>
                    </Kv>
                    <Kv label="Quorum"><Num>{p.rules.threshold}</Num> of <Num>{approvers.length}</Num> approver(s)</Kv>
                    <Kv label="Approvers">
                      <div className="stack" style={{ gap: 4 }}>
                        {approvers.map((addr) => <Mono key={addr}>{addr}</Mono>)}
                      </div>
                    </Kv>
                    <div style={{ marginTop: 12 }}>
                      <Button
                        variant="danger"
                        disabled={!revokeGuard.allowed || busyPolicyId === p.id}
                        title={revokeGuard.allowed ? undefined : revokeGuard.reason}
                        onClick={() => void handlePolicyPhase(p.id, "REVOKE")}
                      >
                        {busyPolicyId === p.id ? "Preparing revoke..." : "Revoke"}
                      </Button>
                    </div>
                  </div>
                );
              })
            )}
          </Card>

          <div style={srOnly}>
            <h2>Drafts</h2>
            <p>{draftPolicies.length} draft version(s), listed under Policy versions.</p>
            <h2>Details</h2>
          </div>

          <Card aria-labelledby="pol-limits-h">
            <CardHead
              title={<span id="pol-limits-h">Limits and governance{selectedPolicy ? ` (v${selectedPolicy.version})` : ""}</span>}
              action={selectedPolicy ? <StatusBadge status={selectedPolicy.state} /> : undefined}
            />
            {selectedPolicy && selectedAsset ? (
              <>
                <Kv label="Asset"><span>{selectedAsset.label} {"\u00b7"} <Mono>{selectedPolicy.rules.asset}</Mono></span></Kv>
                <Kv label="Per intent"><span><Num>{selectedPolicy.rules.perIntent}</Num> ({formatAtomicUnits(selectedPolicy.rules.perIntent, selectedAsset.decimals)} {selectedAsset.symbol})</span></Kv>
                <Kv label="Daily"><span><Num>{selectedPolicy.rules.daily}</Num> ({formatAtomicUnits(selectedPolicy.rules.daily, selectedAsset.decimals)} {selectedAsset.symbol})</span></Kv>
                <Kv label="Exposure"><span><Num>{selectedPolicy.rules.exposure}</Num> ({formatAtomicUnits(selectedPolicy.rules.exposure, selectedAsset.decimals)} {selectedAsset.symbol})</span></Kv>
                <Kv label="Fee cap"><span><Num>{selectedPolicy.rules.feeCap}</Num> ({formatAtomicUnits(selectedPolicy.rules.feeCap, selectedAsset.decimals)} {selectedAsset.symbol})</span></Kv>
                <Kv label="Native cap"><Num>{selectedPolicy.rules.nativeCap}</Num></Kv>
                <Kv label="Minimum receipt"><span><Num>{selectedPolicy.rules.minimum}</Num> ({formatAtomicUnits(selectedPolicy.rules.minimum, minimumDecimals(selectedPolicy.rules.routes))} {selectedAsset.symbol})</span></Kv>
                <Kv label="Window (UTC)"><span><Mono>{selectedPolicy.rules.start}</Mono> to <Mono>{selectedPolicy.rules.end}</Mono> (UTC)</span></Kv>
                <Kv label="Quorum"><Num>{selectedPolicy.rules.threshold}</Num> of <Num>{(selectedPolicy.rules.approvers ?? []).length}</Num> approver(s)</Kv>
                <Kv label="Approvers">
                  <div className="stack" style={{ gap: 4 }}>
                    {(selectedPolicy.rules.approvers ?? []).map((addr) => <Mono key={addr}>{addr}</Mono>)}
                  </div>
                </Kv>
              </>
            ) : (
              <p className="small">{SCREEN_STATES.empty}</p>
            )}
          </Card>

          <Card aria-labelledby="pol-versions-h">
            <CardHead title={<span id="pol-versions-h">Policy versions</span>} />
            {scopedPolicies.length === 0 ? (
              <p className="small">{SCREEN_STATES.empty}</p>
            ) : (
              <Table
                label="Policy version history"
                heads={["Version", "Asset", "Status", "Window (UTC)", "Quorum", "Per intent", "Action"]}
                rows={scopedPolicies.map((p) => {
                  const meta = assetMeta(p.rules.asset);
                  const approverCount = (p.rules.approvers ?? []).length;
                  const isBusy = busyPolicyId === p.id;
                  return [
                    <button key="v" type="button" className="btn" onClick={() => setSelectedPolicyId(p.id)} aria-pressed={selectedPolicy?.id === p.id}>
                      <Mono>v{p.version}</Mono>
                    </button>,
                    <span key="a"><Asset symbol={meta.symbol} /> <span className="small">({meta.decimals}d)</span></span>,
                    <StatusBadge key="s" status={p.state} />,
                    <span key="w" className="small">{formatCompactUtc(p.rules.start)} - {formatCompactUtc(p.rules.end)}</span>,
                    <Num key="q">{p.rules.threshold}/{approverCount}</Num>,
                    <Num key="c">{p.rules.perIntent}</Num>,
                    p.state === "DRAFT" ? (
                      <Button key="act" size="s" variant="primary" disabled={!activateGuard.allowed || isBusy} title={activateGuard.allowed ? undefined : activateGuard.reason} onClick={() => void handlePolicyPhase(p.id, "ACTIVATE")}>
                        {isBusy ? "Preparing..." : "Activate"}
                      </Button>
                    ) : p.state === "ACTIVE" ? (
                      <Button key="rev" size="s" variant="danger" disabled={!revokeGuard.allowed || isBusy} title={revokeGuard.allowed ? undefined : revokeGuard.reason} onClick={() => void handlePolicyPhase(p.id, "REVOKE")}>
                        {isBusy ? "Preparing..." : "Revoke"}
                      </Button>
                    ) : (
                      <span key="imm" className="small">Immutable</span>
                    ),
                  ];
                })}
              />
            )}
          </Card>
        </div>

        <aside className="stack">
          <Card aria-labelledby="pol-sim-h">
            <CardHead title={<span id="pol-sim-h">Simulation</span>} action={selectedPolicy ? <Mono>v{selectedPolicy.version}</Mono> : undefined} />
            <GuardedNotice guardResult={simGuard} />
            {selectedPolicy && selectedAsset ? (
              <div className="stack">
                <p className="small">Test a gross atomic-unit amount against <strong>v{selectedPolicy.version}</strong> ({selectedAsset.label}).</p>
                <Field label="Gross amount (atomic units)" htmlFor="pol-sim-gross">
                  <input id="pol-sim-gross" inputMode="numeric" value={simGross} onChange={(e) => setSimGross(e.target.value)} />
                  <p className="small" style={{ marginTop: 4 }}>= {formatAtomicUnits(simGross, selectedAsset.decimals)} {selectedAsset.symbol}</p>
                </Field>
                <div>
                  <Button type="button" variant="primary" disabled={!simGuard.allowed || isSimulating} onClick={() => void handleSimulate()}>
                    {isSimulating ? "Simulating..." : "Simulate"}
                  </Button>
                </div>
                {simError ? <AlertBox title="Simulation error" tone="error" role="alert">{simError}</AlertBox> : null}
                {simDecision ? (
                  <AlertBox
                    title={simDecision.allowed ? "Simulation: ALLOW" : "Simulation: DENY"}
                    tone={simDecision.allowed ? "success" : "warn"}
                    role="status"
                  >
                    {simDecision.reasons.join(" ")}
                  </AlertBox>
                ) : null}
              </div>
            ) : (
              <p className="small">{SCREEN_STATES.empty}</p>
            )}
          </Card>

          <Card aria-labelledby="pol-approval-h">
            <CardHead title={<span id="pol-approval-h">Approval</span>} />
            <GuardedNotice guardResult={activateGuard} />
            <p className="small">
              Threshold: <Num>{selectedPolicy?.rules.threshold ?? 1}</Num> distinct approver signature(s) required across{" "}
              <Num>{(selectedPolicy?.rules.approvers ?? []).length}</Num> configured approver(s).
            </p>
          </Card>
        </aside>
      </div>
    </AppFrame>
  );
}
