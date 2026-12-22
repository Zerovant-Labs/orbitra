"use client";

import Link from "next/link";
import { useState } from "react";
import {
  EMPTY_STATE_COPY,
  FIXTURE_IDS,
  SCREEN_STATES,
  describeServiceError,
  evaluateInvoiceDecision,
  invoiceService,
  isInvoiceOverdue,
  isValidHash,
  planImportRows,
  remainingAfterAcceptance,
  supplierService,
  useSupplierDirectory,
  useTreasury,
  verifyPayeeWithSignature,
  type ActionGuardResult,
  type AttachmentFile,
  type CreateInvoiceInput,
  type InvoiceDecision,
  type InvoiceRuleResult,
  type Payee,
} from "../../client";
import { AppFrame } from "../app-shell";
import { AlertBox, Badge, Card, CardHead, Empty, Field, GuardNotice, Icon, Kv } from "./transfer-bits";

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

        <InvoiceAcceptancePanel />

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

export function ruleNotice(r: InvoiceRuleResult | null) {
  return r && !r.allowed ? <AlertBox title={`${r.code ?? "REJECTED"}: ${r.reason}`} desc={r.nextStep} tone="warn" /> : null;
}

export function useActorId(): string | null {
  const { getSessionClient } = useTreasury();
  return getSessionClient()?.getCurrentIdentity()?.user.id ?? null;
}

/** Finance acceptance of invoices: independent reviewer, verified payee, partial amounts up to the outstanding balance. */
function InvoiceAcceptancePanel() {
  const { guard, getSessionClient } = useTreasury();
  const dir = useSupplierDirectory();
  const actorId = useActorId();
  const [amount, setAmount] = useState<Record<string, string>>({});
  const [factId, setFactId] = useState<Record<string, string>>({});
  const [legId, setLegId] = useState<Record<string, string>>({});
  const [note, setNote] = useState<InvoiceRuleResult | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const decideGuard = guard("decideInvoice", { isWrite: true });
  const pending = dir.invoices.filter((i) => i.state === "FINANCE_ACCEPTANCE_PENDING" || i.state === "PARTIAL");

  async function decide(invoiceId: string, decision: InvoiceDecision) {
    const invoice = dir.invoices.find((i) => i.id === invoiceId);
    const client = getSessionClient();
    if (!invoice || !client || busy) return;
    const supplier = dir.suppliers.find((s) => s.id === invoice.supplierId);
    const supplierPayees = dir.payees.filter((p) => p.supplierId === invoice.supplierId);
    const payee = supplierPayees.sort((a, b) => b.version - a.version)[0];
    const accepted = decision === "ACCEPT" ? (amount[invoiceId] ?? "") : invoice.outstanding;
    const rule = evaluateInvoiceDecision({ invoice, decision, amount: accepted, actorId, supplier, payee, payees: supplierPayees });
    if (!rule.allowed) return setNote(rule);
    const fact = (factId[invoiceId] ?? "").trim();
    const leg = (legId[invoiceId] ?? "").trim();
    if (!isValidHash(fact) || !isValidHash(leg)) {
      return setNote({ allowed: false, code: "EVIDENCE_INCOMPLETE", reason: "Receipt fact and leg identifiers are required.", nextStep: "Paste the 0x-prefixed identifiers from the verified receipt." });
    }
    setBusy(invoiceId);
    try {
      await invoiceService.decide(client, dir.treasuryId, invoiceId, { revision: invoice.revision, decision, factId: fact, legId: leg, amount: accepted, reason: `${decision} by finance` });
      setNote(null);
      await dir.reload();
    } catch (e) {
      const err = describeServiceError(e);
      setNote({ allowed: false, reason: err.message, nextStep: err.nextStep, code: err.code });
    } finally {
      setBusy(null);
    }
  }

  return (
    <Card labelledBy="ap-invoices-h">
      <CardHead title="Invoice acceptance" id="ap-invoices-h" desc="Finance accepts verified receipts; partial acceptance leaves the rest payable." />
      <GuardNotice guardResult={decideGuard} />
      {ruleNotice(note)}
      {dir.error ? <AlertBox title={dir.error.message} desc={dir.error.nextStep} tone="warn" /> : null}
      {pending.length === 0 ? (
        <Empty title="No invoices awaiting acceptance" desc="Invoices appear here after verified receipt evidence." />
      ) : (
        <div className="stack">
          {pending.map((inv) => {
            const accepted = amount[inv.id] ?? "";
            const preview = accepted ? remainingAfterAcceptance(inv.outstanding, accepted) : null;
            return (
              <div key={inv.id} className="card">
                <div className="between wraprow">
                  <div>
                    <h3>{inv.invoiceNumber}</h3>
                    <p className="small mono">{inv.id}</p>
                  </div>
                  <Badge status={inv.state} />
                </div>
                <Kv label="Outstanding"><span className="num">{inv.outstanding}</span> of <span className="num">{inv.amount}</span></Kv>
                <Kv label="Due (UTC)"><span className="num">{inv.dueAt}</span>{isInvoiceOverdue(inv, Date.now()) ? " · overdue" : ""}</Kv>
                <div className="form-grid">
                  <Field label="Accepted amount" htmlFor={`ia-amt-${inv.id}`} help={preview ? (preview.ok ? `Remaining payable: ${preview.remaining}` : `At most ${preview.max}`) : undefined}>
                    <input id={`ia-amt-${inv.id}`} value={accepted} onChange={(e) => setAmount((p) => ({ ...p, [inv.id]: e.target.value }))} />
                  </Field>
                  <Field label="Receipt fact" htmlFor={`ia-fact-${inv.id}`}>
                    <input id={`ia-fact-${inv.id}`} value={factId[inv.id] ?? ""} onChange={(e) => setFactId((p) => ({ ...p, [inv.id]: e.target.value }))} />
                  </Field>
                  <Field label="Receipt leg" htmlFor={`ia-leg-${inv.id}`}>
                    <input id={`ia-leg-${inv.id}`} value={legId[inv.id] ?? ""} onChange={(e) => setLegId((p) => ({ ...p, [inv.id]: e.target.value }))} />
                  </Field>
                </div>
                <div className="flex wraprow" style={{ marginTop: 12 }}>
                  <button type="button" className="btn danger" disabled={!decideGuard.allowed || busy === inv.id} onClick={() => void decide(inv.id, "DISPUTE")}>Dispute</button>
                  <button type="button" className="btn primary" disabled={!decideGuard.allowed || busy === inv.id} onClick={() => void decide(inv.id, "ACCEPT")}>
                    {busy === inv.id ? "Submitting..." : "Accept"}
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </Card>
  );
}
