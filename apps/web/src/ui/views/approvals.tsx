"use client";

import Link from "next/link";
import { useState } from "react";
import { EMPTY_STATE_COPY, SCREEN_STATES, useTreasury, type ActionGuardResult } from "../../client";
import { AppFrame } from "../app-shell";
import { AlertBox, Badge, Card, CardHead, Empty, GuardNotice, Icon, Kv } from "./transfer-bits";

export function ApprovalsView() {
  const { state, guard, prepareIntentOperation, cancelTransferIntent } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);
  const [busyIntentId, setBusyIntentId] = useState<string | null>(null);
  const [busyOp, setBusyOp] = useState<"APPROVE" | "VOID" | "CANCEL" | null>(null);
  const [rejectReasons, setRejectReasons] = useState<Record<string, string>>({});

  const scoped = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const pending = scoped.filter((i) => i.intent.status === "AWAITING_APPROVAL");
  const authorizedCount = scoped.filter((i) => i.intent.status === "AUTHORIZED").length;
  const deniedCount = scoped.filter((i) => i.intent.status === "DENIED").length;
  const cancelledCount = scoped.filter((i) => i.intent.status === "CANCELLED").length;
  const history = scoped.filter((i) => ["AUTHORIZED", "CANCELLED", "DENIED"].includes(i.intent.status));

  const approveGuard = guard("approve", { expectedNetwork: "stellar:testnet" });

  async function handleDecision(intentId: string, approve: boolean) {
    if (busyIntentId) return;
    if (!approveGuard.allowed) {
      setFeedback(approveGuard);
      return;
    }
    setBusyIntentId(intentId);
    setBusyOp(approve ? "APPROVE" : "VOID");
    setFeedback(null);
    try {
      const res = await Promise.resolve(prepareIntentOperation(intentId, "APPROVE", approve));
      setFeedback(res);
    } catch (error) {
      setFeedback({
        allowed: false,
        errorCode: "INTERNAL",
        reason: error instanceof Error ? error.message : "Failed to prepare approval decision.",
        nextStep: "Verify your Stellar testnet wallet and API connectivity, then retry.",
      });
    } finally {
      setBusyIntentId(null);
      setBusyOp(null);
    }
  }

  async function handleCancelOffchain(intentId: string) {
    if (busyIntentId) return;
    const reason = (rejectReasons[intentId] ?? "").trim() || "Rejected by approver";
    setBusyIntentId(intentId);
    setBusyOp("CANCEL");
    setFeedback(null);
    try {
      const res = await Promise.resolve(cancelTransferIntent(intentId, reason));
      setFeedback(res);
    } finally {
      setBusyIntentId(null);
      setBusyOp(null);
    }
  }

  return (
    <AppFrame
      title="Approvals"
      description="Confirm the exact effect and UTC expiry of each request."
    >
      <div className="stack">
        {feedback && !feedback.allowed ? <GuardNotice guardResult={feedback} /> : null}
        {feedback && feedback.allowed ? (
          <AlertBox
            title="Approval decision prepared"
            desc={feedback.nextStep || "Confirm and sign in the wallet confirmation dialog."}
            tone="success"
          />
        ) : null}
        <GuardNotice guardResult={approveGuard} />

        <div className="grid g3">
          <Card className="app-stat">
            <div className="card-heading">
              <span className="metric-label">Pending review</span>
              <span className="iconbox"><Icon name="checkcircle" /></span>
            </div>
            <div className="metric">{pending.length}</div>
            <div className="metric-foot">Exact digest review</div>
          </Card>
          <Card className="app-stat">
            <div className="card-heading">
              <span className="metric-label">Authorized</span>
              <span className="iconbox"><Icon name="check" /></span>
            </div>
            <div className="metric">{authorizedCount}</div>
            <div className="metric-foot">Awaiting operator dispatch</div>
          </Card>
          <Card className="app-stat">
            <div className="card-heading">
              <span className="metric-label">Denied</span>
              <span className="iconbox"><Icon name="alert" /></span>
            </div>
            <div className="metric">{deniedCount}</div>
            <div className="metric-foot">Policy denials {"\u00b7"} {cancelledCount} cancelled/voided</div>
          </Card>
        </div>

        <Card labelledBy="ap-pending-h">
          <CardHead title="Pending" id="ap-pending-h" />
          {state.simulatedState === "empty" || pending.length === 0 ? (
            <Empty
              title="No pending approvals"
              desc={EMPTY_STATE_COPY.approvals}
              action={<Link href="/app/transfers" className="btn">Browse transfers</Link>}
            />
          ) : (
            <div className="stack">
              {pending.map((item) => {
                const isBusy = busyIntentId === item.intent.id;
                const reasonValue = rejectReasons[item.intent.id] ?? "";
                return (
                  <div key={item.intent.id} className="card">
                    <div className="between wraprow">
                      <div>
                        <h3>{item.summary}</h3>
                        <p className="small mono">{item.intent.id}</p>
                      </div>
                      <Badge status={item.intent.status} />
                    </div>
                    <div style={{ marginTop: 15 }}>
                      <Kv label="Policy digest"><code>{item.intent.digest}</code></Kv>
                      <Kv label="Deadline (UTC)"><span className="num">{item.intent.deadline}</span></Kv>
                    </div>
                    <div style={{ marginTop: 12 }}>
                      <label htmlFor={`ap-reject-reason-${item.intent.id}`} className="small" style={{ display: "block", marginBottom: 4 }}>
                        Rejection / void note (optional)
                      </label>
                      <input
                        id={`ap-reject-reason-${item.intent.id}`}
                        type="text"
                        value={reasonValue}
                        disabled={isBusy}
                        placeholder="Optional reason (default: Rejected by approver)"
                        onChange={(e) => setRejectReasons((prev) => ({ ...prev, [item.intent.id]: e.target.value }))}
                      />
                    </div>
                    <div className="flex wraprow" style={{ marginTop: 16 }}>
                      <Link href={`/app/transfers/${item.intent.id}`} className="btn">View intent</Link>
                      <button
                        type="button"
                        className="btn danger"
                        disabled={!approveGuard.allowed || isBusy}
                        title="Prepare on-chain Soroban void rejection"
                        onClick={() => void handleDecision(item.intent.id, false)}
                      >
                        {isBusy && busyOp === "VOID" ? "Preparing void..." : "Reject"}
                      </button>
                      <button
                        type="button"
                        className="btn"
                        disabled={isBusy}
                        title="Cancel pre-dispatch intent off-chain"
                        onClick={() => void handleCancelOffchain(item.intent.id)}
                      >
                        {isBusy && busyOp === "CANCEL" ? "Cancelling..." : "Cancel intent"}
                      </button>
                      <button
                        type="button"
                        className="btn primary"
                        disabled={!approveGuard.allowed || isBusy}
                        onClick={() => void handleDecision(item.intent.id, true)}
                      >
                        <Icon name="check" /> {isBusy && busyOp === "APPROVE" ? "Preparing..." : "Approve"}
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </Card>

        <div className="grid g3">
          <Card labelledBy="ap-digest-h">
            <CardHead title="Policy digest" id="ap-digest-h" />
            <p className="small">Check the policy version and complete payment details. Approval applies to the bound digest only.</p>
          </Card>
          <Card labelledBy="ap-signer-h">
            <CardHead title="Signer" id="ap-signer-h" />
            <Kv label="Active signer"><code>{state.activeAddress || "Disconnected"}</code></Kv>
          </Card>
          <Card labelledBy="ap-decision-h">
            <CardHead title="Decision" id="ap-decision-h" />
            <p className="small">Approve signs the quorum vote; Reject prepares an on-chain void.</p>
          </Card>
        </div>

        <Card labelledBy="ap-history-h">
          <CardHead title="History" id="ap-history-h" />
          {state.simulatedState === "empty" || history.length === 0 ? (
            <p className="small">{SCREEN_STATES.empty}</p>
          ) : (
            <div className="stack">
              {history.map((item) => (
                <div key={item.intent.id} className="card">
                  <div className="between wraprow">
                    <div>
                      <h3>{item.summary}</h3>
                      <p className="small mono">{item.intent.id}</p>
                    </div>
                    <Badge status={item.intent.status} />
                  </div>
                  <div style={{ marginTop: 12 }}>
                    <Kv label="Policy digest"><code>{item.intent.digest}</code></Kv>
                    <Kv label="Deadline (UTC)"><span className="num">{item.intent.deadline}</span></Kv>
                  </div>
                  <div className="flex wraprow" style={{ marginTop: 12 }}>
                    <Link href={`/app/transfers/${item.intent.id}`} className="btn">View intent</Link>
                  </div>
                </div>
              ))}
            </div>
          )}
        </Card>
      </div>
    </AppFrame>
  );
}
