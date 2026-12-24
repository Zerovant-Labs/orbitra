"use client";

import { useState, type ReactNode } from "react";
import { Button, Card, CardHead, Field, Kv, Pill } from "../primitives";
import { ActionForm, Loaded, R4Page, useLoad, type R4Ctx } from "./r4-bits";

const ADMIN = ["ADMIN"] as const;
const PROPOSERS = ["ADMIN", "OPERATOR", "AGENT"] as const;
const AMOUNT_HELP = "Atomic units, whole number.";

/** Id entry for records the service has no list route for. */
export function Lookup({ label, children }: { label: string; children: (id: string) => ReactNode }) {
  const [text, setText] = useState("");
  const [id, setId] = useState("");
  const inputId = `lookup-${label.replace(/\W+/g, "-")}`;
  return (
    <>
      <Card>
        <form className="form-grid" onSubmit={(e) => { e.preventDefault(); setId(text.trim()); }}>
          <Field label={label} htmlFor={inputId} full>
            <input id={inputId} value={text} onChange={(e) => setText(e.target.value)} />
          </Field>
          <div className="field full"><Button type="submit" disabled={!text.trim()}>Open</Button></div>
        </form>
      </Card>
      {id ? <div className="stack" key={id}>{children(id)}</div> : null}
    </>
  );
}

function Mandate({ r3, treasuryId, role, id }: R4Ctx & { id: string }) {
  const view = useLoad(() => r3().getMandateAllowance(treasuryId, id));
  const order = [
    { name: "intentId", label: "Intent id" },
    { name: "merchantAlias", label: "Verified merchant alias" },
    { name: "maxTotalDebit", label: "Maximum total debit", help: AMOUNT_HELP },
    { name: "expiresAt", label: "Order expires at (RFC 3339)" },
  ];
  return (
    <>
      <Loaded title="Rolling allowance" state={view}>
        {(a) => (
          <>
            <Kv label="State">
              {a.revoked ? <Pill tone="error">Revoked</Pill> : <Pill>Revision {a.revision}</Pill>} expires {a.expiresAt}
            </Kv>
            <Kv label="Remaining"><strong className="mono">{a.remaining}</strong></Kv>
            <Kv label="Consumed of cap"><span className="mono">{a.consumed} of {a.cap}</span> <small>Unresolved dispatches stay consumed.</small></Kv>
          </>
        )}
      </Loaded>
      <ActionForm
        title="Orders under this mandate"
        role={role}
        onDone={view.reload}
        actions={[
          {
            id: "order",
            label: "Place order",
            note: "Holds the total debit and binds it to one intent. It grants no authority to move funds.",
            fields: order,
            roles: PROPOSERS,
            run: (b, m) => r3().placeMandateOrder(treasuryId, id, b, m),
          },
          {
            id: "machine",
            label: "Place machine order",
            note: "Signed by the mandate machine key. Next sequence in the current epoch only.",
            fields: [
              { name: "epoch", label: "Epoch", type: "int" },
              { name: "seq", label: "Sequence", type: "int" },
              { name: "destination", label: "Destination" },
              { name: "signature", label: "Machine signature" },
              ...order,
            ],
            roles: PROPOSERS,
            run: ({ epoch, seq, destination, signature, ...o }, m) =>
              r3().placeMachineOrder(treasuryId, id, { epoch, seq, destination, signature, order: o }, m),
          },
          {
            id: "defense",
            label: "Freeze route (preauthorized defense)",
            note: "Only the route and trigger named in the mandate. Payout, unpause and mandate changes are refused.",
            fields: [
              { name: "route", label: "Route" },
              { name: "trigger", label: "Trigger" },
            ],
            roles: PROPOSERS,
            run: (b, m) => r3().runMandateDefense(treasuryId, id, { ...b, action: "FREEZE_ROUTE" }, m),
          },
          {
            id: "revoke",
            label: "Revoke mandate",
            fields: [],
            roles: ADMIN,
            run: (_, m) => r3().revokeMandate(treasuryId, id, m),
          },
        ]}
      />
    </>
  );
}

function Department({ r3, treasuryId, role, id }: R4Ctx & { id: string }) {
  const view = useLoad(() => r3().getDepartment(treasuryId, id));
  return (
    <>
      <Loaded title="Department budget" state={view}>
        {(d) => (
          <>
            <Kv label="Remaining"><strong className="mono">{d.remaining}</strong></Kv>
            <Kv label="Consumed of limit"><span className="mono">{d.consumed} of {d.limit}</span></Kv>
            <Kv label="Asset"><span className="mono">{d.asset}</span></Kv>
          </>
        )}
      </Loaded>
      <ActionForm
        title="Human hold on this department"
        role={role}
        onDone={view.reload}
        actions={[{
          id: "hold",
          label: "Hold budget",
          note: "Agents of this department cannot consume a held amount.",
          fields: [
            { name: "reference", label: "Reference hash" },
            { name: "amount", label: "Amount", help: AMOUNT_HELP },
          ],
          roles: ["ADMIN", "OPERATOR"],
          run: (b, m) => r3().holdDepartmentBudget(treasuryId, id, b, m),
        }]}
      />
    </>
  );
}

function Mandates(ctx: R4Ctx) {
  const { r3, treasuryId, role } = ctx;
  return (
    <>
      <Lookup label="Mandate id">{(id) => <Mandate {...ctx} id={id} />}</Lookup>
      <ActionForm
        title="Decide or release an order"
        role={role}
        actions={[
          {
            id: "decide",
            label: "Record signed decision",
            note: "Bound to actor, mandate revision and intent digest. BLOCK releases the hold.",
            fields: [
              { name: "orderId", label: "Order id" },
              { name: "actor", label: "Actor id" },
              { name: "ruleRevision", label: "Mandate revision", type: "int" },
              { name: "intentDigest", label: "Intent digest" },
              { name: "verdict", label: "Verdict", options: ["ALLOW", "HOLD", "BLOCK"] },
              { name: "seq", label: "Decision sequence", type: "int" },
              { name: "signature", label: "Decision signature" },
            ],
            roles: PROPOSERS,
            run: ({ orderId, ...b }, m) => r3().decideMandateOrder(treasuryId, orderId, b, m),
          },
          {
            id: "release",
            label: "Release unused hold",
            fields: [{ name: "orderId", label: "Order id" }],
            roles: PROPOSERS,
            run: (b, m) => r3().releaseMandateOrder(treasuryId, b.orderId, m),
          },
        ]}
      />
      <ActionForm
        title="Issue a mandate or department"
        role={role}
        actions={[
          {
            id: "mandate",
            label: "Create mandate",
            note: "A mandate only narrows what an agent may dispatch.",
            fields: [
              { name: "agentUserId", label: "Agent user id" },
              { name: "asset", label: "Full asset id" },
              { name: "cap", label: "Rolling window cap", help: AMOUNT_HELP },
              { name: "windowSecs", label: "Window seconds", type: "int" },
              { name: "expiresAt", label: "Expires at (RFC 3339)" },
              { name: "merchants", label: 'Merchants: [{"alias","recipient","verified"}]', type: "json" },
              { name: "networks", label: "Networks", type: "list" },
              { name: "actions", label: "Actions", type: "list" },
              { name: "decisionKey", label: "Decision public key (0x + 64 hex)" },
              { name: "departmentId", label: "Department id", optional: true },
              { name: "machine", label: 'Machine signer: {"key","epoch","destination"}', type: "json", optional: true },
              { name: "defense", label: 'Defense grant: {"route","trigger","ttlSecs"}', type: "json", optional: true },
            ],
            roles: ADMIN,
            run: (b, m) => r3().createMandate(treasuryId, b, m),
          },
          {
            id: "department",
            label: "Create department",
            fields: [
              { name: "name", label: "Name" },
              { name: "asset", label: "Full asset id" },
              { name: "limit", label: "Limit", help: AMOUNT_HELP },
            ],
            roles: ADMIN,
            run: (b, m) => r3().createDepartment(treasuryId, b, m),
          },
        ]}
      />
      <Lookup label="Department id">{(id) => <Department {...ctx} id={id} />}</Lookup>
    </>
  );
}

export function MandatesScreen() {
  return (
    <R4Page title="Agent mandates" description="Rolling limits, scoped orders, signed decisions and shared department budgets.">
      {(ctx) => <Mandates {...ctx} />}
    </R4Page>
  );
}
