"use client";

import { legsSummary } from "../../r4c";
import { useState } from "react";
import { Button, Card, Field, Kv, Pill } from "../primitives";
import { PlanEditor } from "./b06-editor";
import { dispatchLabel } from "./b06-plan";
import { ActionForm, Json, Loaded, R4Page, useLoad, type R4Ctx } from "./r4-bits";

const ADMIN = ["ADMIN"] as const;

function Plan({ r3, treasuryId, role, id }: R4Ctx & { id: string }) {
  const view = useLoad(() => r3().getSettlementPlan(treasuryId, id));
  const digest = view.load.kind === "ready" ? view.load.data.digest : null;
  // Consent binds only to the digest on screen.
  const shown = () => {
    if (!digest) throw { status: 409, code: "PLAN_NOT_LOADED", message: "Nothing was sent. The plan is not on screen.", nextStep: "Reload the plan." };
    return digest;
  };
  const note = digest ? `Acts on digest ${digest}` : "The plan is not loaded.";
  return (
    <>
      <Loaded title="Settlement plan" state={view}>
        {(p) => (
          <>
            <Kv label="Dispatch">
              <Pill tone="warn">{dispatchLabel(p.dispatch, p.legs)}</Pill> {legsSummary(p.legs)}
            </Kv>
            <Kv label="Totals"><span className="mono">net {p.net}, fee cap {p.feeCap}, sponsor {p.sponsorAtoms}</span></Kv>
            <Kv label="Asset and network"><span className="mono">{p.asset} {p.network}</span></Kv>
            <Kv label="Digest"><span className="mono">{p.digest}</span></Kv>
            <Kv label="Approvals">{p.approvals.length ? <span className="mono">{p.approvals.join(", ")}</span> : "none"}</Kv>
            <Kv label="Adapter">
              <span className="mono">{p.adapter ? `${p.adapter.address} v${p.adapter.version} ${p.adapter.codeHash}` : "not set"}</span>
            </Kv>
            {p.legs.map((l, i) => (
              <Kv key={l.legId} label={`Leg ${i}`}>
                <Pill tone={l.state === "APPLIED" ? "success" : l.state === "REJECTED" ? "error" : "warn"}>{l.state}</Pill>{" "}
                <span className="mono">{l.amount} to {l.recipient}</span>{" "}
                <small>
                  {l.fixed !== null ? `fixed ${l.fixed}` : `${l.bps} bps`}
                  {l.minShares ? `, min shares ${l.minShares}` : ""}
                  {l.reason ? `, ${l.reason}` : ""}
                  {l.resolution ? `, resolution ${l.resolution}` : ""}
                </small>
              </Kv>
            ))}
          </>
        )}
      </Loaded>
      <ActionForm
        title="Act on this plan"
        role={role}
        onDone={view.reload}
        result={() => <p>Recorded. The plan above is reloaded.</p>}
        actions={[
          { id: "approve", label: "Approve plan", note, fields: [], roles: ADMIN, run: (_, m) => r3().approveSettlementPlan(treasuryId, id, { digest: shown() }, m) },
          { id: "selfpay", label: "Switch to self pay", note, fields: [], roles: ADMIN, run: (_, m) => r3().selfPaySettlementPlan(treasuryId, id, { digest: shown() }, m) },
          {
            id: "lock",
            label: "Lock dispatch",
            note,
            fields: [
              { name: "address", label: "Reviewed adapter address" },
              { name: "codeHash", label: "Adapter code hash" },
              { name: "version", label: "Adapter version", type: "int" },
              { name: "operation", label: "Adapter operation" },
            ],
            roles: ADMIN,
            run: (b, m) => r3().lockSettlementDispatch(treasuryId, id, { digest: shown(), adapter: b as never }, m),
          },
          {
            id: "resolve",
            label: "Resolve rejected leg",
            note: `${note}. Legs are segregated: this touches one leg only.`,
            fields: [
              { name: "position", label: "Leg number", type: "int" },
              { name: "action", label: "Resolution", options: ["RETRY", "RECLAIM"] },
            ],
            roles: ADMIN,
            run: (b, m) => r3().resolveSettlementLeg(treasuryId, id, b.position, { digest: shown(), action: b.action }, m),
          },
        ]}
      />
      {view.load.kind === "ready" && view.load.data.dispatch !== "LOCKED" ? (
        <PlanEditor
          key={view.load.data.digest}
          title="Amend plan"
          submitLabel="Amend plan"
          note={`${note}. A changed plan has a new digest.`}
          initial={view.load.data}
          role={role}
          send={(plan, m) => r3().amendSettlementPlan(treasuryId, id, { digest: shown(), plan }, m)}
          onDone={view.reload}
        />
      ) : null}
    </>
  );
}

function Settlement(ctx: R4Ctx) {
  const { r3, treasuryId, role } = ctx;
  const [text, setText] = useState("");
  const [id, setId] = useState("");
  return (
    <>
      <Card>
        {/* The service has no list endpoint for plans, so one is opened by id. */}
        <form className="form-grid" onSubmit={(e) => { e.preventDefault(); setId(text.trim()); }}>
          <Field label="Settlement plan id" htmlFor="b06-open" help="The service cannot list plans yet. Creating a plan opens it here." full>
            <input id="b06-open" value={text} onChange={(e) => setText(e.target.value)} />
          </Field>
          <div className="field full"><Button type="submit" disabled={!text.trim()}>Open</Button></div>
        </form>
      </Card>
      {id ? <div className="stack" key={id}><Plan {...ctx} id={id} /></div> : null}
      <ActionForm
        title="Sponsor allowance and adapters"
        role={role}
        result={(d) => <Json value={d} />}
        actions={[
          {
            id: "allowance",
            label: "Set sponsor allowance",
            fields: [{ name: "allowance", label: "Allowance in atoms" }],
            roles: ADMIN,
            run: (b, m) => r3().setSponsorAllowance(treasuryId, b as never, m),
          },
          {
            id: "adapter",
            label: "Register or remove settlement adapter",
            note: "Records which reviewed adapter a plan may lock to. It moves no funds.",
            fields: [
              { name: "address", label: "Reviewed adapter address" },
              { name: "codeHash", label: "Adapter code hash" },
              { name: "version", label: "Adapter version", type: "int" },
              { name: "operation", label: "Adapter operation" },
              { name: "registered", label: "Registered", type: "bool" },
            ],
            roles: ADMIN,
            run: ({ registered, ...adapter }, m) => r3().setSettlementAdapter(treasuryId, { adapter, registered } as never, m),
          },
        ]}
      />
      <PlanEditor
        title="New settlement plan"
        submitLabel="Create plan"
        note="Records a plan. It moves no funds."
        role={role}
        send={(plan, m) => r3().createSettlementPlan(treasuryId, plan, m)}
        onDone={(p) => { setText(p.id); setId(p.id); }}
      />
    </>
  );
}

export function SettlementScreen() {
  return (
    <R4Page title="Segregated settlement" description="Multi-leg plans approved by digest, with each leg reported on its own.">
      {(ctx) => <Settlement {...ctx} />}
    </R4Page>
  );
}
