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

function ruleNotice(r: InvoiceRuleResult | null) {
  return r && !r.allowed ? <AlertBox title={`${r.code ?? "REJECTED"}: ${r.reason}`} desc={r.nextStep} tone="warn" /> : null;
}

function useActorId(): string | null {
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

const CSV_COLUMNS = ["supplierId", "invoiceNumber", "asset", "scale", "amount", "dueAt", "attachmentId", "attachmentDigest"] as const;

function parseInvoiceCsv(text: string): CreateInvoiceInput[] {
  return text
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith("supplierId"))
    .map((line) => {
      const c = line.split(",").map((x) => x.trim());
      const row = Object.fromEntries(CSV_COLUMNS.map((k, i) => [k, c[i] ?? ""])) as Record<(typeof CSV_COLUMNS)[number], string>;
      return { ...row, scale: Number(row.scale) } as unknown as CreateInvoiceInput;
    });
}

export function InvoicesView() {
  const { guard, getSessionClient } = useTreasury();
  const dir = useSupplierDirectory();
  const createGuard = guard("createInvoice", { isWrite: true });
  const [supplierId, setSupplierId] = useState("");
  const [number, setNumber] = useState("");
  const [amount, setAmount] = useState("");
  const [dueAt, setDueAt] = useState("");
  const [file, setFile] = useState<File | null>(null);
  const [csv, setCsv] = useState("");
  const [csvKnown, setCsvKnown] = useState<Record<string, AttachmentFile>>({});
  const [note, setNote] = useState<InvoiceRuleResult | null>(null);
  const [report, setReport] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);

  async function create() {
    const client = getSessionClient();
    if (!client || busy) return;
    const sid = supplierId || dir.suppliers[0]?.id || "";
    setBusy(true);
    try {
      let attachment: AttachmentFile | null = null;
      if (file) attachment = await invoiceService.upload(client, dir.treasuryId, new Uint8Array(await file.arrayBuffer()));
      const input: CreateInvoiceInput = {
        supplierId: sid,
        invoiceNumber: number,
        asset: FIXTURE_IDS.usdcStellarAsset,
        scale: 7,
        amount,
        dueAt,
        attachmentId: attachment?.id ?? "",
        attachmentDigest: attachment?.digest ?? "",
      };
      const plan = planImportRows([input], dir.invoices, new Map(attachment ? [[attachment.id, attachment]] : []))[0];
      if (plan.reason === "DUPLICATE_INVOICE") {
        return setNote({ allowed: false, code: "DUPLICATE_INVOICE", reason: `Invoice already exists (${plan.duplicateOf}).`, nextStep: "Open the existing payable instead." });
      }
      if (plan.reason !== "OK") {
        return setNote({ allowed: false, reason: plan.reason, nextStep: "Fix the highlighted field.", code: plan.reason as InvoiceRuleResult["code"] });
      }
      await invoiceService.create(client, dir.treasuryId, input);
      setNote(null);
      await dir.reload();
    } catch (e) {
      const err = describeServiceError(e);
      setNote({ allowed: false, reason: err.message, nextStep: err.nextStep, code: err.code });
    } finally {
      setBusy(false);
    }
  }

  async function importCsv(dryRun: boolean) {
    const client = getSessionClient();
    if (!client || busy) return;
    const rows = parseInvoiceCsv(csv);
    const plans = planImportRows(rows, dir.invoices, new Map(rows.map((r) => [r.attachmentId, csvKnown[r.attachmentId] ?? { id: r.attachmentId, digest: r.attachmentDigest }])));
    setReport(plans.map((p) => `row ${p.index + 1}: ${p.reason}`));
    if (dryRun || plans.some((p) => p.reason !== "OK")) return;
    setBusy(true);
    try {
      const out = await invoiceService.import(client, dir.treasuryId, { dryRun: false, rows });
      setReport(out.map((r) => `row ${r.index + 1}: ${r.reason}`));
      setCsvKnown({});
      await dir.reload();
    } catch (e) {
      const err = describeServiceError(e);
      setNote({ allowed: false, reason: err.message, nextStep: err.nextStep, code: err.code });
    } finally {
      setBusy(false);
    }
  }

  return (
    <AppFrame title="Invoices" description="Each payable binds supplier, amount, due date and a private attachment digest.">
      <div className="stack">
        <GuardNotice guardResult={createGuard} />
        {ruleNotice(note)}
        {dir.error ? <AlertBox title={dir.error.message} desc={dir.error.nextStep} tone="warn" /> : null}
        <Card labelledBy="inv-new-h">
          <CardHead title="New payable" id="inv-new-h" />
          <div className="form-grid">
            <Field label="Supplier" htmlFor="inv-supplier">
              <select id="inv-supplier" value={supplierId} onChange={(e) => setSupplierId(e.target.value)}>
                {dir.suppliers.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
              </select>
            </Field>
            <Field label="Invoice number" htmlFor="inv-number"><input id="inv-number" value={number} onChange={(e) => setNumber(e.target.value)} /></Field>
            <Field label="Amount (smallest units)" htmlFor="inv-amount"><input id="inv-amount" value={amount} onChange={(e) => setAmount(e.target.value)} /></Field>
            <Field label="Due (UTC, ends in Z)" htmlFor="inv-due"><input id="inv-due" placeholder="2026-12-31T00:00:00Z" value={dueAt} onChange={(e) => setDueAt(e.target.value)} /></Field>
            <Field label="Invoice PDF (private)" htmlFor="inv-file" full>
              <input id="inv-file" type="file" accept="application/pdf" onChange={(e) => setFile(e.target.files?.[0] ?? null)} />
            </Field>
          </div>
          <button type="button" className="btn primary" disabled={!createGuard.allowed || busy} onClick={() => void create()}>
            {busy ? "Working..." : "Create payable"}
          </button>
        </Card>
        <Card labelledBy="inv-import-h">
          <CardHead title="Import (CSV)" id="inv-import-h" desc={`Columns: ${CSV_COLUMNS.join(",")}. Rows match existing payables by normalized supplier and invoice number.`} />
          <label htmlFor="inv-csv" className="small">CSV rows</label>
          <textarea id="inv-csv" rows={4} value={csv} onChange={(e) => setCsv(e.target.value)} />
          <div className="flex wraprow" style={{ marginTop: 8 }}>
            <button type="button" className="btn" disabled={busy} onClick={() => void importCsv(true)}>Check rows</button>
            <button type="button" className="btn primary" disabled={!createGuard.allowed || busy} onClick={() => void importCsv(false)}>Import</button>
          </div>
          {report.length ? <ul className="small">{report.map((r) => <li key={r}>{r}</li>)}</ul> : null}
        </Card>
        <Card labelledBy="inv-list-h">
          <CardHead title="Payables" id="inv-list-h" />
          {dir.invoices.length === 0 ? (
            <Empty title="No payables" desc={dir.status === "loading" ? "Loading..." : "Create a payable above."} />
          ) : (
            <div className="stack">
              {dir.invoices.map((i) => (
                <div key={i.id} className="between wraprow">
                  <span><strong>{i.invoiceNumber}</strong> · <span className="num">{i.outstanding}</span> / <span className="num">{i.amount}</span> · due <span className="num">{i.dueAt}</span>{isInvoiceOverdue(i, Date.now()) ? " · overdue" : ""}</span>
                  <Badge status={i.state} />
                </div>
              ))}
            </div>
          )}
        </Card>
      </div>
    </AppFrame>
  );
}

export function SuppliersView() {
  const { guard, getSessionClient } = useTreasury();
  const dir = useSupplierDirectory();
  const actorId = useActorId();
  const writeGuard = guard("createSupplier", { isWrite: true });
  const verifyGuard = guard("verifyPayee", { isWrite: true });
  const [name, setName] = useState("");
  const [payeeAddr, setPayeeAddr] = useState<Record<string, string>>({});
  const [sig, setSig] = useState<Record<string, string>>({});
  const [note, setNote] = useState<InvoiceRuleResult | null>(null);

  async function run(fn: () => Promise<InvoiceRuleResult | void>) {
    try {
      const r = await fn();
      setNote(r && !r.allowed ? r : null);
      await dir.reload();
    } catch (e) {
      const err = describeServiceError(e);
      setNote({ allowed: false, reason: err.message, nextStep: err.nextStep, code: err.code });
    }
  }

  function verify(payee: Payee) {
    const client = getSessionClient();
    if (!client) return;
    void run(async () => {
      const out = await verifyPayeeWithSignature({
        client,
        treasuryId: dir.treasuryId,
        payee,
        supplier: dir.suppliers.find((s) => s.id === payee.supplierId),
        actorId,
        sign: async () => sig[payee.id] ?? "",
      });
      return out.result;
    });
  }

  return (
    <AppFrame title="Suppliers" description="Payee changes need independent verification before any payment.">
      <div className="stack">
        <GuardNotice guardResult={writeGuard} />
        {ruleNotice(note)}
        {dir.error ? <AlertBox title={dir.error.message} desc={dir.error.nextStep} tone="warn" /> : null}
        <Card labelledBy="sup-new-h">
          <CardHead title="New supplier" id="sup-new-h" />
          <Field label="Supplier name" htmlFor="sup-name"><input id="sup-name" value={name} onChange={(e) => setName(e.target.value)} /></Field>
          <button
            type="button"
            className="btn primary"
            disabled={!writeGuard.allowed || !name.trim() || !actorId}
            onClick={() => {
              const c = getSessionClient();
              if (c && actorId) void run(async () => { await supplierService.create(c, dir.treasuryId, { name: name.trim(), ownerId: actorId }); setName(""); });
            }}
          >
            Create supplier
          </button>
        </Card>
        {dir.suppliers.length === 0 ? (
          <Empty title="No suppliers" desc={dir.status === "loading" ? "Loading..." : "Create a supplier above."} />
        ) : (
          dir.suppliers.map((s) => {
            const payees = dir.payees.filter((p) => p.supplierId === s.id).sort((a, b) => b.version - a.version);
            return (
              <Card key={s.id} labelledBy={`sup-${s.id}`}>
                <CardHead title={s.name} id={`sup-${s.id}`} action={<Badge status={s.status} />} />
                {payees.map((p, idx) => (
                  <div key={p.id} className="stack" style={{ marginBottom: 12 }}>
                    <div className="between wraprow">
                      <span className="small mono">v{p.version} · {p.network} · {p.address}</span>
                      <Badge status={idx > 0 && p.state === "VERIFIED" ? "SUPERSEDED" : p.state} />
                    </div>
                    {p.state === "PROPOSED" ? (
                      <div className="flex wraprow">
                        <label htmlFor={`sig-${p.id}`} className="small">Payee signature</label>
                        <input id={`sig-${p.id}`} value={sig[p.id] ?? ""} onChange={(e) => setSig((x) => ({ ...x, [p.id]: e.target.value }))} />
                        <button type="button" className="btn" disabled={!verifyGuard.allowed} onClick={() => verify(p)}>Verify payee</button>
                      </div>
                    ) : null}
                  </div>
                ))}
                <div className="flex wraprow">
                  <label htmlFor={`pa-${s.id}`} className="small">Propose payee address</label>
                  <input id={`pa-${s.id}`} value={payeeAddr[s.id] ?? ""} onChange={(e) => setPayeeAddr((x) => ({ ...x, [s.id]: e.target.value }))} />
                  <button
                    type="button"
                    className="btn"
                    disabled={!writeGuard.allowed || !(payeeAddr[s.id] ?? "").trim()}
                    onClick={() => {
                      const c = getSessionClient();
                      const address = (payeeAddr[s.id] ?? "").trim();
                      if (c) void run(async () => { await supplierService.revisePayee(c, dir.treasuryId, s.id, { revision: s.revision, network: "stellar:testnet", asset: FIXTURE_IDS.usdcStellarAsset, address }); });
                    }}
                  >
                    Propose payee
                  </button>
                </div>
              </Card>
            );
          })
        )}
      </div>
    </AppFrame>
  );
}
