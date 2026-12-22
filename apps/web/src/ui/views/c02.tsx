"use client";

import Link from "next/link";
import type { Exposure, LiquidityStress } from "@orbitra/sdk/r3";
import { bpsText, gasQuery } from "../../r4d";
import { Empty, Kv, Pill } from "../primitives";
import { ActionForm, Loaded, R4Page, useLoad, type R4Ctx } from "./r4-bits";

const ASSET = "Full asset id (a ticker is not accepted)";

function Exposures({ r3, treasuryId, role }: R4Ctx) {
  const exposure = useLoad<Exposure>(() => r3().getExposure(treasuryId));
  return (
    <>
      <Loaded title="Liabilities and concentration" state={exposure}>
        {(x) => (
          <>
            <Kv label="Total liability value (reference atomic units)">
              {x.totalValue === null ? <Pill tone="warn">Unknown: at least one liability has no usable price</Pill> : <span className="mono">{String(x.totalValue)}</span>}
            </Kv>
            {x.liabilities.length === 0 ? <Empty icon="ledger" title="No open liabilities" description="The service returned none." /> : null}
            {x.liabilities.map((l) => (
              <Kv key={l.asset} label={l.asset}>
                owed <span className="mono">{String(l.amount)}</span>,{" "}
                {l.value === null ? <Pill tone="error">{`Blocked: ${l.blocked ?? "no usable price"}`}</Pill> : <>value <span className="mono">{String(l.value)}</span></>}
              </Kv>
            ))}
            <p>Share of valued finalized balances from one snapshot. Unknown means a missing or stale price, a zero total or mixed observation times, and supports no approval.</p>
            {Object.entries(x.concentrationBps).map(([asset, bps]) => (
              <Kv key={asset} label={`Concentration: ${asset}`}>
                {bps === null ? <Pill tone="warn">{bpsText(bps)}</Pill> : bpsText(bps)}
              </Kv>
            ))}
          </>
        )}
      </Loaded>
      <ActionForm
        title="Liquidity stress"
        role={role}
        actions={[{
          id: "stress",
          label: "Run stress report",
          note: "Assumes all open claims execute, no receipts arrive and the entered gas doubles. Assets are never netted. The service observes no gas price.",
          read: true,
          roles: ["ADMIN", "OPERATOR", "AUDITOR"],
          fields: [
            { name: "gasAsset", label: "Gas asset id", optional: true },
            { name: "gasDue", label: "Gas due (atomic units)", optional: true },
          ],
          run: async (body) => r3().getLiquidityStress(treasuryId, gasQuery(body)),
        }]}
        result={(s: LiquidityStress) =>
          s.shortfalls.length === 0 ? (
            <Empty icon="activity" title="No assets in the report" description="No balance or claim was returned, so this shows nothing about liquidity." />
          ) : (
            <>
              {s.shortfalls.map((r) => (
                <Kv key={r.asset} label={r.asset}>
                  <Pill tone={String(r.shortfall) === "0" ? "success" : "error"}>shortfall {String(r.shortfall)}</Pill>
                </Kv>
              ))}
            </>
          )
        }
      />
      <ActionForm
        title="Approve a valuation"
        role={role}
        onDone={exposure.reload}
        actions={[{
          id: "valuation",
          label: "Record approved price",
          note: "Your write is the approval. Price is num / den reference units per asset atomic unit. It is used for one hour from the observation time.",
          roles: ["ADMIN"],
          fields: [
            { name: "asset", label: ASSET },
            { name: "num", label: "Numerator" },
            { name: "den", label: "Denominator" },
            { name: "observedAt", label: "Observed at (Unix seconds)", type: "int" },
          ],
          run: (body, m) => r3().approveValuation(treasuryId, body, m),
        }]}
      />
      <Kv label="Weekly and monthly limits">
        Enforced by the policy contract and shown with their usage on <Link href="/app/limits">Limits</Link>. Weeks reset Monday 00:00 UTC, months on the first at 00:00 UTC.
      </Kv>
    </>
  );
}

export function ExposureView() {
  return (
    <R4Page title="Valuation and stress" description="Per-asset liabilities, concentration and stress shortfalls. Reports only: nothing here authorizes a payment.">
      {(ctx) => <Exposures {...ctx} />}
    </R4Page>
  );
}
