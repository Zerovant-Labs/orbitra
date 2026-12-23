"use client";

import { useState, type ReactNode } from "react";
import {
  describeServiceError,
  epochSeconds,
  isOutcomeUnknown,
  parseLines,
  tradeService as api,
  useSupplierDirectory,
  useTreasury,
  type OperationId,
} from "../../client";
import type { OrbitraSessionClient } from "../../session";
import { AppFrame } from "../app-shell";
import { Pill } from "../primitives";
import { AlertBox, Card, CardHead, Field, GuardNotice } from "./transfer-bits";
import { useActorId } from "./approvals";

export type Values = Record<string, string>;
export type FieldSpec = {
  k: string;
  label: string;
  area?: boolean;
  /** [value, label] pairs render a select. */
  options?: readonly (readonly [string, string])[];
  help?: string;
  optional?: boolean;
};

/** Renders a server reply as it is. Field names are the contract names. */
function Reply({ value, name = "" }: { value: unknown; name?: string }): ReactNode {
  if (value === null || value === undefined) return "none";
  if (typeof value === "boolean") return value ? "yes" : "no";
  if (typeof value === "number" && /(At|By|due|Due)$/.test(name)) return `${new Date(value * 1000).toISOString()} (${value})`;
  if (Array.isArray(value)) {
    if (!value.length) return "none";
    return <ol>{value.map((v, i) => <li key={i}><Reply value={v} name={name} /></li>)}</ol>;
  }
  if (typeof value === "object") {
    return (
      <dl>
        {Object.entries(value).map(([k, v]) => (
          <div key={k}><dt><strong>{k}</strong></dt><dd style={{ overflowWrap: "anywhere" }}><Reply value={v} name={k} /></dd></div>
        ))}
      </dl>
    );
  }
  return String(value);
}

type State<R> =
  | { kind: "idle" | "pending" }
  | { kind: "done"; reply: R; values: Values }
  | { kind: "failed"; unknown: boolean; title: string; desc: string };

export function ActionForm<R>({
  id, title, desc, fields = [], op, write = true, submitLabel, confirm, run, after,
}: {
  id: string;
  title: string;
  desc?: string;
  fields?: readonly FieldSpec[];
  op: OperationId;
  write?: boolean;
  submitLabel: string;
  confirm?: string;
  run: (c: OrbitraSessionClient, treasuryId: string, v: Values) => Promise<R>;
  after?: (reply: R, values: Values) => ReactNode;
}) {
  const { state, guard, getSessionClient } = useTreasury();
  const g = guard(op, { isWrite: write });
  const [v, setV] = useState<Values>({});
  const [s, setS] = useState<State<R>>({ kind: "idle" });
  const value = (f: FieldSpec) => v[f.k] ?? "";
  const ready = fields.every((f) => f.optional || value(f).trim());

  async function submit() {
    const client = getSessionClient();
    const tid = state.activeTreasuryId;
    if (!client || !tid || s.kind === "pending") return;
    if (confirm && !window.confirm(confirm)) return;
    // Multi-line bodies are signed or digested byte for byte, so they are not trimmed.
    const values = Object.fromEntries(fields.map((f) => [f.k, f.area ? value(f) : value(f).trim()]));
    setS({ kind: "pending" });
    let sent = false;
    try {
      const request = run(client, tid, values);
      sent = true;
      setS({ kind: "done", reply: await request, values });
    } catch (e) {
      const err = describeServiceError(e);
      const unknown = write && sent && isOutcomeUnknown(e);
      setS({ kind: "failed", unknown, title: unknown ? "Outcome unknown" : `${err.code}: ${err.message}`, desc: unknown ? `${err.code}: ${err.message} Do not assume it failed. Read the record first. Submitting the same values again reuses the same request key.` : err.nextStep });
    }
  }

  return (
    <Card labelledBy={`${id}-h`}>
      {/* Closed by default so a page of operations reads as a list of tasks. */}
      <details className="task">
      <summary>
        <CardHead title={title} id={`${id}-h`} desc={desc} action={<Pill tone={!write ? "info" : confirm ? "error" : ""} dot={false}>{!write ? "Read" : confirm ? "Cannot undo" : "Change"}</Pill>} />
      </summary>
      <GuardNotice guardResult={g} />
      <form onSubmit={(e) => { e.preventDefault(); void submit(); }}>
        <div className="form-grid">
          {fields.map((f) => {
            const fid = `${id}-${f.k}`;
            const set = (e: { target: { value: string } }) => setV({ ...v, [f.k]: e.target.value });
            return (
              <Field key={f.k} label={f.optional ? `${f.label} (optional)` : f.label} htmlFor={fid} help={f.help} full={f.area}>
                {f.options ? (
                  <select id={fid} value={value(f)} onChange={set}><option value="" />{f.options.map(([val, label]) => <option key={val} value={val}>{label}</option>)}</select>
                ) : f.area ? (
                  <textarea id={fid} rows={4} value={value(f)} onChange={set} />
                ) : (
                  <input id={fid} value={value(f)} onChange={set} />
                )}
              </Field>
            );
          })}
        </div>
        <button type="submit" className="btn primary" disabled={!g.allowed || !ready || !state.activeTreasuryId || s.kind === "pending"}>{submitLabel}</button>
      </form>
      {s.kind === "pending" ? <p className="small" role="status">Sent. Waiting for the service; nothing is confirmed yet.</p> : null}
      {s.kind === "failed" ? <AlertBox title={s.title} desc={s.desc} tone={s.unknown ? "warn" : "error"} role="alert" /> : null}
      {s.kind === "done" ? (
        <div className="small" role="status">
          <p>{write ? "Recorded by the service. This is not a payment." : "Read from the service."}</p>
          {after?.(s.reply, s.values)}
          <Reply value={s.reply} />
        </div>
      ) : null}
      </details>
    </Card>
  );
}

/** Drops every form and reply when the treasury, user or session changes, so private rows never carry over. */
export function ScopedForms({ children }: { children: ReactNode }) {
  const { state } = useTreasury();
  const actor = useActorId();
  if (!state.sessionAuthenticated) {
    return <AlertBox title="Sign in to use these controls." desc="Open Onboarding, connect your testnet wallet and verify." tone="warn" />;
  }
  return <div className="stack" key={`${state.activeTreasuryId}:${actor}`}>{children}</div>;
}

const termsLines = (text: string) => parseLines(text, ["sku", "quantity", "unitPrice"]) as { sku: string; quantity: string; unitPrice: string }[];
const ID = (k: string, label: string): FieldSpec => ({ k, label });
const SIG: FieldSpec = { k: "signature", label: "Signature (128 hex)", help: "Raw Ed25519 signature made outside this screen. A browser wallet message signature will be refused." };

function TaskGroup({ id, title, note, children }: { id: string; title: string; note: string; children: ReactNode }) {
  return (
    <section className="task-group" id={id} aria-labelledby={`${id}-h2`}>
      <h2 id={`${id}-h2`}>{title}</h2>
      <p>{note}</p>
      <div className="task-list">{children}</div>
    </section>
  );
}

export function OrderControlsView() {
  const dir = useSupplierDirectory();
  const suppliers = dir.suppliers.map((s) => [s.id, s.name] as const);
  const invoices = dir.invoices.map((i) => [i.id, i.invoiceNumber] as const);
  const supplier: FieldSpec = { k: "supplierId", label: "Supplier", options: suppliers };
  const invoice: FieldSpec = { k: "invoiceId", label: "Invoice", options: invoices };
  const lines: FieldSpec = { k: "lines", label: "Lines: sku,quantity,unitPrice", area: true, help: "One line per row. Price in smallest units." };
  const terms: FieldSpec[] = [
    supplier,
    { k: "payeeId", label: "Payee (destination)", options: dir.payees.map((p) => [p.id, `${p.address} v${p.version} ${p.state}`] as const) },
    ID("currency", "Currency"),
    lines,
    ID("deliverBy", "Deliver by (UTC, ends in Z)"),
    ID("acceptBy", "Acceptance deadline"),
    ID("evidenceBy", "Evidence deadline"),
    ID("executeBy", "Execution deadline"),
  ];
  const termsBody = (v: Values) => ({
    supplierId: v.supplierId,
    payeeId: v.payeeId,
    currency: v.currency,
    lines: termsLines(v.lines),
    deliverBy: epochSeconds(v.deliverBy),
    acceptBy: epochSeconds(v.acceptBy),
    evidenceBy: epochSeconds(v.evidenceBy),
    executeBy: epochSeconds(v.executeBy),
  });

  return (
    <AppFrame title="Order controls" description="Nothing is paid from this screen. Holds, dispatch and finance acceptance stay blocked until the service's rules pass.">
      <ScopedForms>
        {dir.error ? <AlertBox title={dir.error.message} desc={dir.error.nextStep} tone="warn" /> : null}
        <nav className="task-jump" aria-label="Order control groups">
          {[["og-orders", "Orders"], ["og-evidence", "Milestones and evidence"], ["og-batch", "Invoice batch"], ["og-rights", "Allocations and disputes"]].map(([href, label]) => (
            <a key={href} className="btn s" href={`#${href}`}>{label}</a>
          ))}
        </nav>
        <TaskGroup id="og-orders" title="Orders" note="Terms, supplier consent and the three-way match.">
          <ActionForm id="ord-read" title="Order, consent and match" op="invoices" write={false} submitLabel="Read order" fields={[ID("orderId", "Order ID")]}
            run={(c, t, v) => api.order(c, t, v.orderId)}
            after={(o) => (
              <AlertBox
                title={o.matched ? "Order, invoice and delivery match" : "Payment blocked: order, invoice and delivery do not match"}
                desc={`Revision ${o.revision}. Terms digest ${o.termsDigest}. Deadlines still open: acceptance ${o.open.acceptance ? "yes" : "no"}, evidence ${o.open.evidence ? "yes" : "no"}, execution ${o.open.execution ? "yes" : "no"}. A passed deadline does not remove funded rights.`}
                tone={o.matched ? "success" : "warn"}
              />
            )} />
          <ActionForm id="ord-new" title="New order" desc="The supplier must accept these exact terms." op="createInvoice" submitLabel="Create order" fields={terms}
            run={(c, t, v) => api.createOrder(c, t, termsBody(v))} />
          <ActionForm id="ord-rev" title="Revise order" desc="A new revision voids the earlier supplier acceptance." op="createInvoice" submitLabel="Publish revision"
            fields={[ID("orderId", "Order ID"), ID("expectedRevision", "Revision you are replacing"), ...terms]}
            run={(c, t, v) => api.reviseOrder(c, t, v.orderId, { ...termsBody(v), expectedRevision: Number(v.expectedRevision) })} />
          <ActionForm id="ord-dec" title="Supplier decision" desc="Relay the payee key's signed accept or reject of one terms digest. Rejection holds payment." op="createInvoice" submitLabel="Record decision"
            fields={[ID("orderId", "Order ID"), ID("termsDigest", "Terms digest (0x + 64 hex)"), { k: "verdict", label: "Verdict", options: [["ACCEPT", "Accept"], ["REJECT", "Reject"]] }, ID("signedAt", "Signed at (UTC, ends in Z)"), SIG]}
            run={(c, t, v) => api.decideOrder(c, t, v.orderId, { termsDigest: v.termsDigest, verdict: v.verdict as "ACCEPT" | "REJECT", signedAt: epochSeconds(v.signedAt), signature: v.signature })} />
          <ActionForm id="ord-link" title="Link invoice to order" op="createInvoice" submitLabel="Link invoice" fields={[ID("orderId", "Order ID"), invoice]}
            run={(c, t, v) => api.linkInvoice(c, t, v.orderId, { invoiceId: v.invoiceId })} />
          <ActionForm id="ord-doc" title="Signed invoice or delivery" desc="The payee key signs an invoice. Your wallet key signs a delivery, and the order creator cannot." op="createInvoice" submitLabel="Add document"
            fields={[ID("orderId", "Order ID"), { k: "kind", label: "Document", options: [["INVOICE", "Invoice"], ["DELIVERY", "Accepted delivery"]] }, supplier, ID("currency", "Currency"), lines, SIG]}
            run={(c, t, v) => api.addDocument(c, t, v.orderId, { kind: v.kind as "INVOICE" | "DELIVERY", supplierId: v.supplierId, currency: v.currency, lines: termsLines(v.lines), signature: v.signature })} />
        </TaskGroup>
        <TaskGroup id="og-evidence" title="Milestones and evidence" note="Installments and the independent sources that accept them.">
          <ActionForm id="ms-read" title="Milestones and evidence" op="invoices" write={false} submitLabel="Read milestones" fields={[invoice]}
            run={(c, t, v) => api.milestones(c, t, v.invoiceId)} />
          <ActionForm id="ms-set" title="Set milestones" desc="Amounts must not exceed the invoice. Accepted installments are kept. Use revision 0 to create." op="createInvoice" submitLabel="Save milestones"
            fields={[invoice, ID("expectedRevision", "Current revision"), { k: "items", label: "Items: id,amount,threshold", area: true, help: "Threshold is the number of independent sources required. Leave it out for no evidence condition." }]}
            run={(c, t, v) => api.setMilestones(c, t, v.invoiceId, {
              expectedRevision: Number(v.expectedRevision),
              items: parseLines(v.items, ["id", "amount", "threshold"], 1).map((r) => ({ id: r.id, amount: r.amount, ...(r.threshold ? { threshold: Number(r.threshold) } : {}) })),
            })} />
          <ActionForm id="ms-src" title="Register evidence source" desc="Admin only. Eligible sources must be independent." op="createSupplier" submitLabel="Register source"
            fields={[ID("source", "Source"), ID("keyId", "Key ID"), ID("operator", "Operator"), { k: "correlationGroup", label: "Correlation group", optional: true }, ID("publicKey", "Public key"), ID("validFrom", "Valid from (UTC, ends in Z)")]}
            run={(c, t, v) => api.addSource(c, t, { source: v.source, keyId: v.keyId, operator: v.operator, ...(v.correlationGroup ? { correlationGroup: v.correlationGroup } : {}), publicKey: v.publicKey, validFrom: epochSeconds(v.validFrom) })} />
          <ActionForm id="ms-rev" title="Revoke evidence source" op="createSupplier" submitLabel="Revoke" confirm="Revoke this evidence source?" fields={[ID("sourceId", "Source record ID")]}
            run={(c, t, v) => api.revokeSource(c, t, v.sourceId)} />
          <ActionForm id="ms-vd" title="Evidence verdict" desc="Contradicting valid verdicts put the milestone in dispute." op="createInvoice" submitLabel="Submit verdict"
            fields={[invoice, ID("milestoneId", "Milestone ID"), ID("evidenceId", "Evidence ID"), ID("revision", "Milestone revision"), ID("source", "Source"), ID("keyId", "Key ID"), { k: "pass", label: "Result", options: [["pass", "Pass"], ["fail", "Fail"]] }, ID("signedAt", "Signed at (UTC, ends in Z)"), SIG]}
            run={(c, t, v) => api.addVerdict(c, t, v.invoiceId, v.milestoneId, { evidenceId: v.evidenceId, revision: Number(v.revision), source: v.source, keyId: v.keyId, pass: v.pass === "pass", signedAt: epochSeconds(v.signedAt), signature: v.signature })} />
        </TaskGroup>
        <TaskGroup id="og-batch" title="Invoice batch" note="Check a CSV first, then approve exactly that text.">
          <ActionForm id="csv-check" title="Invoice batch (CSV)" desc="Header: supplierId,invoiceNumber,asset,scale,amount,dueAt,attachmentId,attachmentDigest. The check writes nothing." op="importInvoices" submitLabel="Check rows"
            fields={[{ k: "csv", label: "CSV", area: true }]}
            run={(c, t, v) => api.checkBatch(c, t, v.csv)}
            after={(r, v) => (
              <ActionForm key={r.digest} id="csv-ok" title="Approve this batch" desc={`Imports exactly the checked text. Digest ${r.digest}. ${r.rows.filter((x) => x.reason).length} of ${r.rows.length} rows have a reason.`} op="importInvoices" submitLabel="Approve and import"
                run={(c, t) => api.importBatch(c, t, v.csv, r.digest)} />
            )} />
        </TaskGroup>
        <TaskGroup id="og-rights" title="Allocations and disputes" note="What can still be undone, and disputes that hold payment.">
          <ActionForm id="al-read" title="Allocation rights" desc="Which actions are still reversible and what the beneficiary may do." op="invoices" write={false} submitLabel="Read rights" fields={[ID("allocationId", "Allocation ID")]}
            run={(c, t, v) => api.rights(c, t, v.allocationId)}
            after={(r) => <AlertBox title={`${r.stage}: ${r.explanation}`} desc={`Beneficiary right: ${r.beneficiaryRight}.${r.openDisputeId ? ` Open dispute ${r.openDisputeId} holds reserve, dispatch and finance acceptance.` : ""}`} />} />
          <ActionForm id="al-cancel" title="Cancel before dispatch" desc="Releases unused capacity only when the service can prove nothing was handed off." op="createInvoice" submitLabel="Cancel allocation" confirm="Cancel this allocation?" fields={[ID("allocationId", "Allocation ID")]}
            run={(c, t, v) => api.cancelAllocation(c, t, v.allocationId)} />
          <ActionForm id="dsp-open" title="Open dispute" desc="Does not reverse a dispatched payment. Beneficiary rights are preserved." op="createInvoice" submitLabel="Open dispute" fields={[ID("allocationId", "Allocation ID"), ID("reason", "Reason")]}
            run={(c, t, v) => api.dispute(c, t, v.allocationId, v.reason)} />
          <ActionForm id="dsp-res" title="Resolve dispute" desc="An operator other than the opener." op="createInvoice" submitLabel="Resolve" fields={[ID("disputeId", "Dispute ID"), ID("resolution", "Resolution")]}
            run={(c, t, v) => api.resolveDispute(c, t, v.disputeId, v.resolution)} />
        </TaskGroup>
      </ScopedForms>
    </AppFrame>
  );
}
