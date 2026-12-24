"use client";

import { epochSeconds, parseLines, tradeService as api, useSupplierDirectory } from "../../client";
import { AppFrame } from "../app-shell";
import { AlertBox } from "./transfer-bits";
import { ActionForm, ScopedForms, type FieldSpec, type Values } from "./b08";

const ID = (k: string, label: string): FieldSpec => ({ k, label });
const SIG: FieldSpec = { k: "signature", label: "ERP signature (128 hex)", help: "Raw Ed25519 signature made by the ERP connection key." };
const schedule = [ID("scheduleId", "Schedule ID")];
const run = [ID("runId", "Payroll run ID")];
const webhook = [ID("webhookId", "Webhook ID")];

export function EnterpriseView() {
  const dir = useSupplierDirectory();

  return (
    <AppFrame title="Enterprise" description="Recurring proposals, private payroll, ERP imports and webhooks. None of these sends money.">
      <ScopedForms>
        {dir.error ? <AlertBox title={dir.error.message} desc={dir.error.nextStep} tone="warn" /> : null}

        <ActionForm id="rec-new" title="New recurring schedule" desc="One proposal per period. No automatic dispatch." op="createInvoice" submitLabel="Create schedule"
          fields={[
            { k: "supplierId", label: "Supplier", options: dir.suppliers.map((s) => [s.id, s.name] as const) },
            { k: "payeeId", label: "Payee", options: dir.payees.map((p) => [p.id, `${p.address} v${p.version} ${p.state}`] as const) },
            ID("asset", "Asset"),
            ID("amount", "Amount (smallest units)"),
            { k: "due", label: "Due times, one per line (UTC, ends in Z)", area: true },
          ]}
          run={(c, t, v) => {
            const payee = dir.payees.find((p) => p.id === v.payeeId && p.supplierId === v.supplierId);
            if (!payee) throw new Error("That payee does not belong to the chosen supplier.");
            return api.createRecurring(c, t, { supplierId: v.supplierId, payeeVersion: payee.version, asset: v.asset, amount: v.amount, due: parseLines(v.due, ["due"]).map((r) => epochSeconds(r.due)) });
          }} />
        <ActionForm id="rec-read" title="Schedule and proposals" op="invoices" write={false} submitLabel="Read schedule" fields={schedule}
          run={(c, t, v) => api.recurring(c, t, v.scheduleId)}
          after={(r) => <AlertBox title={r.stopped ? "Stopped" : "Active"} desc="A proposal is a stored record awaiting approval. Approving it and creating the payment is not implemented." />} />
        <ActionForm id="rec-run" title="Propose this period" desc="Rechecks supplier, funding and approval requirements." op="createInvoice" submitLabel="Run now" fields={schedule}
          run={(c, t, v) => api.runRecurring(c, t, v.scheduleId)} />
        <ActionForm id="rec-skip" title="Skip next period" op="createInvoice" submitLabel="Skip" confirm="Skip the next period?" fields={schedule}
          run={(c, t, v) => api.skipRecurring(c, t, v.scheduleId)} />
        <ActionForm id="rec-stop" title="Stop schedule" op="createInvoice" submitLabel="Stop" confirm="Stop this schedule? It will not propose again." fields={schedule}
          run={(c, t, v) => api.stopRecurring(c, t, v.scheduleId)} />

        <ActionForm id="pay-new" title="New payroll run" desc="Admin only. Rows are private. No payroll payment path exists, so nothing is paid." op="createSupplier" submitLabel="Store run"
          fields={[ID("period", "Period (YYYY-MM)"), ID("asset", "Asset"), { k: "rows", label: "Rows: employeeId,gross,deductions,net", area: true }]}
          run={(c, t, v) => api.createPayroll(c, t, { period: v.period, asset: v.asset, rows: parseLines(v.rows, ["employeeId", "gross", "deductions", "net"]) as { employeeId: string; gross: string; deductions: string; net: string }[] })} />
        <ActionForm id="pay-sum" title="Employer summary" desc="Admin only. Totals are not reconciled against finalized debits." op="createSupplier" write={false} submitLabel="Read summary" fields={run}
          run={(c, t, v) => api.payrollSummary(c, t, v.runId)} />
        <ActionForm id="pay-exp" title="Row export" desc="Requires an export right granted by another admin." op="createSupplier" write={false} submitLabel="Export rows" fields={run}
          run={(c, t, v) => api.payrollExport(c, t, v.runId)} />
        <ActionForm id="pay-slip" title="My payslip" desc="Only the employee can read their own payslip." op="invoices" write={false} submitLabel="Read payslip" fields={[...run, ID("employeeId", "Your employee ID")]}
          run={(c, t, v) => api.payslip(c, t, v.runId, v.employeeId)} />
        <ActionForm id="pay-right" title="Export right" desc="Admin only. You cannot grant it to yourself." op="createSupplier" submitLabel="Apply"
          fields={[ID("userId", "User ID"), { k: "allow", label: "Change", options: [["grant", "Grant export"], ["revoke", "Revoke export"]] }]}
          run={(c, t, v) => api.setExportRight(c, t, v.userId, v.allow === "grant")} />

        <ActionForm id="erp-new" title="ERP connection" desc="Admin only." op="createSupplier" submitLabel="Create connection" fields={[ID("publicKey", "ERP public key")]}
          run={(c, t, v) => api.createErp(c, t, v.publicKey)} />
        <ActionForm id="erp-imp" title="Signed ERP import" desc="The same external ID and body returns the existing obligation. A different body conflicts." op="createInvoice" submitLabel="Import"
          fields={[ID("connectionId", "Connection ID"), ID("externalId", "External ID"), { k: "body", label: "Invoice JSON, exactly as signed", area: true }, SIG]}
          run={(c, t, v) => api.erpImport(c, t, v.connectionId, { externalId: v.externalId, body: v.body, signature: v.signature })} />
        <ActionForm id="erp-evt" title="Signed ERP event" desc="ERP events can only hold payment." op="createInvoice" submitLabel="Apply event"
          fields={[ID("connectionId", "Connection ID"), ID("externalId", "External ID"), ID("seq", "Sequence"), { k: "status", label: "Status", options: [["POSTED", "Posted"], ["ON_HOLD", "On hold"], ["CANCELLED", "Cancelled"]] }, SIG]}
          run={(c, t, v) => api.erpEvent(c, t, v.connectionId, { externalId: v.externalId, seq: Number(v.seq), status: v.status as "POSTED" | "ON_HOLD" | "CANCELLED", signature: v.signature })} />
        <ActionForm id="erp-read" title="ERP object state" op="invoices" write={false} submitLabel="Read object" fields={[ID("connectionId", "Connection ID"), ID("externalId", "External ID")]}
          run={(c, t, v) => api.erpObject(c, t, v.connectionId, v.externalId)}
          after={(o) => <AlertBox title={o.holdsPayment ? "Payment held by ERP state" : "No ERP hold"} tone={o.holdsPayment ? "warn" : ""} />} />

        <AlertBox title="Webhook delivery" desc="Signed events are sent to verified endpoints, and retried for 30 days. The service needs its webhook key configured. Delivery to an external HTTPS endpoint has not been confirmed for this release." />
        <ActionForm id="wh-new" title="Register webhook endpoint" desc="Admin only. Public HTTPS hosts only." op="createSupplier" submitLabel="Register" fields={[ID("url", "URL")]}
          run={(c, t, v) => api.registerWebhook(c, t, v.url)}
          after={(r) => (r.secret ? <AlertBox title="Copy the signing secret now" desc="It is shown only in this first reply." tone="warn" /> : null)} />
        <ActionForm id="wh-ver" title="Ownership answer" desc="Status 0 and an empty answer make the server probe the URL. A relayed answer is accepted only from a local loopback deployment." op="createSupplier" submitLabel="Verify"
          fields={[...webhook, ID("status", "HTTP status the endpoint returned"), ID("answer", "Answer the endpoint returned")]}
          run={(c, t, v: Values) => api.verifyWebhook(c, t, v.webhookId, { status: Number(v.status), answer: v.answer })} />
        <ActionForm id="wh-del" title="Delivery log" op="createSupplier" write={false} submitLabel="Read deliveries" fields={webhook}
          run={(c, t, v) => api.webhookDeliveries(c, t, v.webhookId)}
          after={() => <p>Stored entries are queued records, not proof of delivery.</p>} />
        <ActionForm id="wh-off" title="Disable endpoint" op="createSupplier" submitLabel="Disable" confirm="Disable this webhook endpoint?" fields={webhook}
          run={(c, t, v) => api.disableWebhook(c, t, v.webhookId)} />
      </ScopedForms>
    </AppFrame>
  );
}
