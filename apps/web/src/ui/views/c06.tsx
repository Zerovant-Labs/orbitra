"use client";

import type { ForecastBacktest, ForecastRecorded } from "@orbitra/sdk/r3";
import { forecastRows } from "../../c356";
import { Empty, Kv, Pill } from "../primitives";
import { AlertBox } from "./transfer-bits";
import { ActionForm, R4Page, type R4Ctx } from "./r4-bits";

const SCOPE = [
  { name: "asset", label: "Full asset id" },
  { name: "horizonDays", label: "Horizon in days (1 to 90)", type: "int" },
] as const;

function Backtest({ data }: { data: ForecastBacktest }) {
  const v = forecastRows(data);
  return (
    <>
      <AlertBox
        title={data.verdict === "ABSTAIN" ? "No forecast: the model abstains" : "Advisory forecast. It authorizes nothing."}
        desc={data.reason ?? undefined}
        tone="warn"
      />
      <Kv label="Verdict"><Pill tone="warn">{data.verdict}</Pill></Kv>
      <Kv label="Scored observations">{String(data.observations)}</Kv>
      <Kv label="Model, unchanged-balance baseline (absolute error)"><span className="mono">{v.modelError}, {v.baselineError}</span></Kv>
      {v.rows.length === 0 ? <Empty icon="activity" title="No forecasts recorded" description="Nothing for this asset and horizon." /> : null}
      {v.rows.map((r) => (
        <Kv key={r.id} label={`Made ${r.made}, for ${r.horizon}`}>
          Predicted <span className="mono">{r.predicted}</span>, actual <span className="mono">{r.actual}</span>
        </Kv>
      ))}
    </>
  );
}

function Forecasts({ r3, treasuryId, role }: R4Ctx) {
  return (
    <>
      <ActionForm
        title="Record a forecast"
        role={role}
        actions={[{
          id: "record",
          label: "Record today's forecast",
          note: "Uses fresh balances, invoices due by the horizon and held allocations. One per asset and horizon each day. Inbound money is not modeled.",
          roles: ["ADMIN", "OPERATOR"],
          fields: SCOPE,
          run: (body, m) => r3().createForecast(treasuryId, body, m),
        }]}
        result={(f: ForecastRecorded) => (
          <>
            <AlertBox title="Inputs recorded. No predicted number yet." desc="Read the backtest to see whether the evidence supports one." tone="warn" />
            <Kv label="Balance, outflows"><span className="mono">{f.balance}, {f.outflows} {f.asset}</span></Kv>
          </>
        )}
      />
      <ActionForm
        title="Backtest against later outcomes"
        role={role}
        actions={[{
          id: "backtest",
          label: "Read backtest",
          read: true,
          roles: ["ADMIN", "OPERATOR", "AUDITOR", "DEVELOPER"],
          fields: SCOPE,
          run: (b) => r3().getForecasts(treasuryId, b.asset, b.horizonDays),
        }]}
        result={(data: ForecastBacktest) => <Backtest data={data} />}
      />
    </>
  );
}

export function ForecastsView() {
  return (
    <R4Page title="Forecasts" description="Advisory balance forecasts, scored against what happened. No forecast can authorize spend.">
      {(ctx) => <Forecasts {...ctx} />}
    </R4Page>
  );
}
