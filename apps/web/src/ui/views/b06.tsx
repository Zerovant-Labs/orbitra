"use client";

import { legsSummary } from "../../r4c";
import { Kv, Pill } from "../primitives";
import { Lookup } from "./b04";
import { ActionForm, Loaded, R4Page, useLoad, type R4Ctx } from "./r4-bits";

const ADMIN = ["ADMIN"] as const;
const PLAN_FIELDS = 'Plan: {"asset","network","net","feeCap","sponsorAtoms","legs":[{"recipient","network","fixed" or "bps","minShares"}]}';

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
              <Pill tone="warn">{p.dispatch === "LOCKED" ? "Locked, not proof of payment" : "Not locked"}</Pill> {legsSummary(p.legs)}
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
        actions={[
          { id: "approve", label: "Approve plan", note, fields: [], roles: ADMIN, run: (_, m) => r3().approveSettlementPlan(treasuryId, id, { digest: shown() }, m) },
          {
            id: "amend",
            label: "Amend plan",
            note: `${note}. A changed plan has a new digest.`,
            fields: [{ name: "plan", label: PLAN_FIELDS, type: "json" }],
            roles: ADMIN,
            run: (b, m) => r3().amendSettlementPlan(treasuryId, id, { digest: shown(), plan: b.plan }, m),
          },
          { id: "selfpay", label: "Switch to self pay", note, fields: [], roles: ADMIN, run: (_, m) => r3().selfPaySettlementPlan(treasuryId, id, { digest: shown() }, m) },
          {
            id: "lock",
            label: "Lock dispatch",
            note,
            fields: [{ name: "adapter", label: 'Reviewed adapter: {"address","codeHash","version"}', type: "json" }],
            roles: ADMIN,
            run: (b, m) => r3().lockSettlementDispatch(treasuryId, id, { digest: shown(), adapter: b.adapter }, m),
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
    </>
  );
}

function Settlement(ctx: R4Ctx) {
  const { r3, treasuryId, role } = ctx;
  return (
    <>
      <Lookup label="Settlement plan id">{(id) => <Plan {...ctx} id={id} />}</Lookup>
      <ActionForm
        title="New settlement plan"
        role={role}
        actions={[{
          id: "create",
          label: "Create plan",
          note: "Records a plan. It moves no funds. Open the returned id to review and approve it.",
          fields: [{ name: "plan", label: PLAN_FIELDS, type: "json" }],
          roles: ADMIN,
          run: (b, m) => r3().createSettlementPlan(treasuryId, b.plan, m),
        }]}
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
