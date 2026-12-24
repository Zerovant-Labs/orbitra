"use client";

import Link from "next/link";
import { useState } from "react";
import {
  allocateInvoice,
  previewDispatch,
  type Allocation,
  type DispatchPreview,
  EMPTY_STATE_COPY,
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
import { ruleNotice, useActorId } from "./approvals";
import { NO_ASSET_NOTICE, useStellarUsdc } from "./suppliers";
import { InvoiceFile } from "./more-ops";
import { R4Only } from "./r4-bits";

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

const randHash = () => "0x" + Array.from(globalThis.crypto.getRandomValues(new Uint8Array(32)), (b) => b.toString(16).padStart(2, "0")).join("");

function AllocatePanel({ dir }: { dir: ReturnType<typeof useSupplierDirectory> }) {
  const { guard, getSessionClient } = useTreasury();
  const g = guard("reserveAllocation", { isWrite: true });
  const [f, setF] = useState({ invoiceId: "", payeeId: "", quoteId: "", policyId: "", deadline: "", legId: "", amount: "", milestoneId: "" });
  const [msg, setMsg] = useState<string | null>(null);
  const [alloc, setAlloc] = useState<Allocation | null>(null);
  const [preview, setPreview] = useState<DispatchPreview | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF({ ...f, [k]: e.target.value });

  async function allocate() {
    const client = getSessionClient();
    const invoice = dir.invoices.find((i) => i.id === f.invoiceId);
    const payee = dir.payees.find((p) => p.id === f.payeeId);
    if (!client || busy || !invoice || !payee) return;
    setBusy(true);
    setPreview(null);
    const r = await allocateInvoice(client, dir.treasuryId, {
      invoiceId: invoice.id,
      plan: { revision: invoice.revision, quoteId: f.quoteId, policyId: f.policyId, deadline: f.deadline, legs: [{ position: 0, beneficiary: payee.address, payeeVersionId: payee.id, minimum: f.amount, fixed: f.amount }] },
      nonce: randHash(),
      payeeId: payee.id,
      legId: f.legId,
      milestoneId: f.milestoneId,
      factId: randHash(),
      amount: f.amount,
    });
    setBusy(false);
    if (r.ok) {
      setAlloc(r.allocation ?? null);
      setMsg(r.allocation ? "Amount held for this payment leg. Nothing has been sent." : "Plan bound and amount held. Nothing has been sent.");
    } else {
      setAlloc(null);
      setMsg(`Stopped at ${r.stage}: ${r.error.message} ${r.error.nextStep}`);
    }
  }

  async function check() {
    const client = getSessionClient();
    if (!client || !alloc || busy) return;
    setBusy(true);
    setPreview(await previewDispatch(client, dir.treasuryId, alloc.id));
    setBusy(false);
  }

  return (
    <Card labelledBy="inv-alloc-h">
      <CardHead title="Allocate payment" id="inv-alloc-h" desc="Hold an amount for one leg, or add a quote, policy and deadline to hold it through a bound plan. Holding is not payment." />
      <GuardNotice guardResult={g} />
      <div className="form-grid">
        <Field label="Invoice" htmlFor="al-inv"><select id="al-inv" value={f.invoiceId} onChange={set("invoiceId")}><option value="" />{dir.invoices.map((i) => <option key={i.id} value={i.id}>{i.invoiceNumber}</option>)}</select></Field>
        <Field label="Verified payee" htmlFor="al-payee"><select id="al-payee" value={f.payeeId} onChange={set("payeeId")}><option value="" />{dir.payees.filter((p) => p.state === "VERIFIED").map((p) => <option key={p.id} value={p.id}>{p.address}</option>)}</select></Field>
        <Field label="Amount (smallest units)" htmlFor="al-amt"><input id="al-amt" value={f.amount} onChange={set("amount")} /></Field>
        <Field label="Quote ID" htmlFor="al-quote"><input id="al-quote" value={f.quoteId} onChange={set("quoteId")} /></Field>
        <Field label="Policy ID" htmlFor="al-pol"><input id="al-pol" value={f.policyId} onChange={set("policyId")} /></Field>
        <Field label="Deadline (UTC, ends in Z)" htmlFor="al-dl"><input id="al-dl" value={f.deadline} onChange={set("deadline")} /></Field>
        <Field label="Leg ID (0x + 64 hex)" htmlFor="al-leg"><input id="al-leg" value={f.legId} onChange={set("legId")} /></Field>
        <Field label="Milestone ID (required if the invoice has milestones)" htmlFor="al-ms"><input id="al-ms" value={f.milestoneId} onChange={set("milestoneId")} /></Field>
      </div>
      <div className="flex wraprow">
        <button type="button" className="btn primary" disabled={!g.allowed || busy || !f.invoiceId || !f.payeeId || (!f.quoteId && !isValidHash(f.legId))} onClick={() => void allocate()}>{busy ? "Working..." : "Hold allocation"}</button>
        <button type="button" className="btn" disabled={!alloc || busy} onClick={() => void check()}>Check before dispatch</button>
      </div>
      {msg ? <p className="small" role="status">{msg}</p> : null}
      {alloc ? <p className="small">Allocation <code>{alloc.id}</code> · {alloc.state} · {alloc.amount}</p> : null}
      {preview ? (
        <AlertBox title={preview.dispatchable ? "Dispatch check passed" : `Not dispatchable${preview.code ? ` (${preview.code})` : ""}`} desc={`${preview.reason} ${preview.nextStep}`} tone={preview.dispatchable ? "success" : "warn"} />
      ) : null}
    </Card>
  );
}

export function InvoicesView() {
  const { guard, getSessionClient } = useTreasury();
  const dir = useSupplierDirectory();
  const usdc = useStellarUsdc(dir.status);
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
    if (!client || busy || !usdc) return;
    const sid = supplierId || dir.suppliers[0]?.id || "";
    setBusy(true);
    try {
      let attachment: AttachmentFile | null = null;
      if (file) attachment = await invoiceService.upload(client, dir.treasuryId, new Uint8Array(await file.arrayBuffer()));
      const input: CreateInvoiceInput = {
        supplierId: sid,
        invoiceNumber: number,
        asset: usdc.id,
        scale: usdc.decimals,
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
        {!usdc && dir.status !== "loading" ? <AlertBox title={NO_ASSET_NOTICE.title} desc={NO_ASSET_NOTICE.desc} tone="warn" /> : null}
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
          <button type="button" className="btn primary" disabled={!createGuard.allowed || busy || !usdc} onClick={() => void create()}>
            {busy ? "Working..." : "Create payable"}
          </button>
        </Card>
        <Card labelledBy="inv-import-h">
          <CardHead title="Import (CSV)" id="inv-import-h" desc={`Columns: ${CSV_COLUMNS.join(", ")}. Rows match existing payables by normalized supplier and invoice number.`} />
          <label htmlFor="inv-csv" className="small">CSV rows</label>
          <textarea id="inv-csv" rows={4} value={csv} onChange={(e) => setCsv(e.target.value)} />
          <div className="flex wraprow" style={{ marginTop: 8 }}>
            <button type="button" className="btn" disabled={busy} onClick={() => void importCsv(true)}>Check rows</button>
            <button type="button" className="btn primary" disabled={!createGuard.allowed || busy} onClick={() => void importCsv(false)}>Import</button>
          </div>
          {report.length ? <ul className="small">{report.map((r) => <li key={r}>{r}</li>)}</ul> : null}
        </Card>
        <AllocatePanel dir={dir} />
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
      <R4Only>{(ctx) => <InvoiceFile {...ctx} />}</R4Only>
    </AppFrame>
  );
}
