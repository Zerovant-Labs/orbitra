"use client";

import type { FundingEvaluation, FundingPool, Replenishment } from "@orbitra/sdk/r3";
import { FUNDING_DECISIONS, replenishmentView } from "../../c356";
import { Kv } from "../primitives";
import { AlertBox } from "./transfer-bits";
import { ActionForm, R4Page, type R4Ctx } from "./r4-bits";

const ADMIN = ["ADMIN"];
const WRITERS = ["ADMIN", "OPERATOR"];
const ID = { name: "id", label: "Id" };
const ASSET = { name: "asset", label: "Full asset id" };

function Funding({ r3, treasuryId, role }: R4Ctx) {
  return (
    <>
      <AlertBox title="Planning records only" desc="Nothing on this page moves or authorizes money. No route here marks a share as committed or refunds a source on chain. The service has no list of mandates or pools, so keep the ids from each reply." />
      <ActionForm
        title="Funding mandate (consent and limits)"
        role={role}
        actions={[{
          id: "mandate",
          label: "Record mandate",
          note: "One account and one asset per mandate.",
          roles: ADMIN,
          fields: [
            { name: "accountId", label: "Account id" },
            ASSET,
            { name: "weight", label: "Weight", type: "int" },
            { name: "cap", label: "Cap (smallest units)" },
            { name: "allowance", label: "Allowance (smallest units)" },
            { name: "redistributeConsent", label: "Consents to cover another contributor's shortfall", type: "bool" },
          ],
          run: (body, m) => r3().createFundingMandate(treasuryId, body, m),
        }]}
        result={(r: { id: string }) => <AlertBox title="Mandate recorded" desc={r.id} />}
      />
      <ActionForm
        title="Revoke a mandate"
        role={role}
        actions={[{ id: "revoke", label: "Revoke mandate", roles: ADMIN, fields: [ID], run: (b, m) => r3().revokeFundingMandate(treasuryId, b.id, m) }]}
        result={(r: { id: string }) => <AlertBox title="Mandate revoked" desc={r.id} />}
      />
      <ActionForm
        title="Plan a funding pool"
        role={role}
        actions={[{
          id: "pool",
          label: "Plan pool",
          note: "Weighted shares within balance, allowance and cap. A shortfall goes only to consenting contributors, otherwise the service refuses.",
          roles: WRITERS,
          fields: [
            ASSET,
            { name: "amount", label: "Threshold amount (smallest units)" },
            { name: "deadline", label: "Deadline", type: "int", help: "Unix time in seconds, in the future." },
            { name: "mandates", label: "Mandate ids", type: "list" },
          ],
          run: (body, m) => r3().createFundingPool(treasuryId, body, m),
        }]}
        result={(p: FundingPool) => (
          <>
            <AlertBox title={`Pool ${p.id} planned. Nothing is committed.`} tone="warn" />
            <Kv label="Threshold"><span className="mono">{p.amount} {p.asset}</span></Kv>
            {p.allocations.map((a) => <Kv key={a.mandateId} label={`Mandate ${a.mandateId}`}><span className="mono">{a.amount}</span></Kv>)}
          </>
        )}
      />
      <ActionForm
        title="Evaluate a pool"
        role={role}
        actions={[{ id: "evaluate", label: "Evaluate now", note: "Rechecks revocations and the deadline. It can record refunds and release planned shares.", roles: WRITERS, fields: [ID], run: (b, m) => r3().evaluateFundingPool(treasuryId, b.id, m) }]}
        result={(e: FundingEvaluation) => (
          <>
            <AlertBox title={e.decision} desc={FUNDING_DECISIONS[e.decision]} tone="warn" />
            {e.refunds.map((r) => (
              <Kv key={r.mandateId} label={`Refund entry, mandate ${r.mandateId}`}>
                <span className="mono">{r.amount} {r.asset}</span> <small>recorded, not proof the money was returned</small>
              </Kv>
            ))}
          </>
        )}
      />
      <ActionForm
        title="Replenishment below a reserve floor"
        role={role}
        actions={[{ id: "replenish", label: "Check floor", note: "At most one proposal per cooldown. Needs a fresh balance observation.", roles: WRITERS, fields: [ASSET, { name: "floor", label: "Floor (smallest units)" }], run: (body, m) => r3().proposeReplenishment(treasuryId, body, m) }]}
        result={(r: Replenishment) => {
          const v = replenishmentView(r);
          return <AlertBox title={v.title} desc={v.text} tone="warn" />;
        }}
      />
    </>
  );
}

export function FundingView() {
  return (
    <R4Page title="Funding pools" description="Contributor mandates, weighted shares, thresholds and reserve floors.">
      {(ctx) => <Funding {...ctx} />}
    </R4Page>
  );
}
