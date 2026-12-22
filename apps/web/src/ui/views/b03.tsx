"use client";

import { Empty, Kv, Pill, Table } from "../primitives";
import { show } from "../../r4";
import { ActionForm, Loaded, R4Page, useLoad, type R4Ctx } from "./r4-bits";

const none = (what: string) => <Empty icon="shield" title={`No ${what} returned`} description="The service reported none. That is not a safety check." />;

function Risk({ r3, treasuryId, role }: R4Ctx) {
  const view = useLoad(() => r3().getRisk(treasuryId));
  const signed = [
    { name: "sourceId", label: "Source id" },
    { name: "keyId", label: "Key id" },
  ];
  const signature = { name: "signature", label: "Signature from the source key" };

  return (
    <>
      <Loaded title="Exposure against limits" state={view}>
        {(r) => (
          <>
            <Kv label="Enforcement">
              {r.enforced ? <Pill tone="success">Enforced, revision {r.limitRevision}</Pill> : <Pill tone="warn">Not enforced: no limit revision</Pill>}
            </Kv>
            <Kv label="Read at">{String(r.asOf)}</Kv>
            <h3>Limits (route and supplier in atoms; provider and network in micro-USD)</h3>
            {r.limits.length ? <Table label="Risk limits" heads={["Scope", "Subject", "Cap"]} rows={r.limits.map((l) => [l.scope, l.subject, l.cap])} /> : none("limits")}
            <h3>Outstanding by route (atoms, unresolved dispatches included)</h3>
            {r.exposure.routes.length ? <Table label="Route exposure" heads={["Route", "Outstanding"]} rows={r.exposure.routes.map((x) => [x.route, x.amount])} /> : none("route exposure")}
            <h3>Outstanding by provider, network or supplier (micro-USD)</h3>
            {r.exposure.microUsd.length ? (
              <Table label="Shared exposure" heads={["Scope", "Subject", "Outstanding"]} rows={r.exposure.microUsd.map((x) => [x.scope, x.subject, x.amount ?? <Pill key="u" tone="warn">Unknown</Pill>])} />
            ) : none("shared exposure")}
            <h3>Prices</h3>
            {r.prices.length ? (
              <Table label="Prices" heads={["Asset", "Micro-USD"]} rows={r.prices.map((p) => [p.asset, p.microUsd ?? <Pill key="u" tone="warn">Unknown: {p.unknown}</Pill>])} />
            ) : none("prices")}
            <h3>Breakers and depeg holds</h3>
            {r.monitors.length ? (
              <Table
                label="Monitors"
                heads={["Kind", "Subject", "State", "Detail", "Last observed"]}
                rows={r.monitors.map((m) => [m.kind, m.subject, <Pill key="b" tone={m.blocked ? "error" : "success"}>{m.blocked ? "Blocking" : "Not blocking"}</Pill>, show(m.state), String(m.lastObservedAt)])}
              />
            ) : none("monitor states")}
            <h3>Last refusals</h3>
            {r.refusals.length ? (
              <Table label="Refusals" heads={["Intent", "Phase", "Revision", "Rule, used, requested, limit", "At"]} rows={r.refusals.map((x) => [<span key="i" className="mono">{x.intentId}</span>, x.phase, x.limitRevision, show(x.reasons), String(x.at)])} />
            ) : none("refusals")}
          </>
        )}
      </Loaded>
      <ActionForm
        title="Risk controls"
        role={role}
        onDone={view.reload}
        actions={[
          {
            id: "limits",
            label: "Replace exposure limits",
            note: "This is the complete set: caps left out are removed. A route with no cap is refused once limits are enforced.",
            roles: ["ADMIN"],
            fields: [{ name: "limits", label: "Limits", type: "json", help: '[{"scope":"ROUTE|PROVIDER|NETWORK|SUPPLIER","subject":"…","cap":"…"}]' }],
            run: (b, m) => r3().setRiskLimits(treasuryId, b, m),
          },
          {
            id: "observation",
            label: "Submit a signed price or probe",
            roles: ["ADMIN", "OPERATOR"],
            fields: [
              ...signed,
              { name: "kind", label: "Kind", options: ["PRICE", "PROBE"] },
              { name: "subject", label: "Subject (asset id, or cctp, oft, its)" },
              { name: "value", label: "Value (micro-USD price; probe 0 fail, 1 ok)" },
              { name: "observedAt", label: "Observed at" },
              signature,
            ],
            run: (b, m) => r3().submitRiskObservation(treasuryId, b, m),
          },
          {
            id: "verdict",
            label: "Submit an external verdict",
            note: "An ALLOW never overrides a local denial. A DENY is permanent for that intent.",
            roles: ["ADMIN", "OPERATOR"],
            fields: [
              ...signed,
              { name: "intentId", label: "Intent id" },
              { name: "actorId", label: "Actor id" },
              { name: "quoteId", label: "Quote id" },
              { name: "nonce", label: "Nonce" },
              { name: "verdict", label: "Verdict", options: ["ALLOW", "DENY"] },
              { name: "expiresAt", label: "Expires at" },
              signature,
            ],
            run: (b, m) => r3().submitRiskVerdict(treasuryId, b, m),
          },
          {
            id: "breaker",
            label: "Reset a tripped breaker",
            note: "Refused until 5 quiet minutes and three good probes. The reset is audited.",
            roles: ["ADMIN"],
            fields: [{ name: "provider", label: "Provider", options: ["cctp", "oft", "its"] }, { name: "reason", label: "Reason" }],
            run: (b, m) => r3().resetRiskBreaker(treasuryId, b, m),
          },
          {
            id: "depeg",
            label: "Acknowledge depeg recovery",
            note: "Refused until three consecutive samples are back within tolerance.",
            roles: ["ADMIN", "OPERATOR"],
            fields: [{ name: "asset", label: "Full asset id" }],
            run: (b, m) => r3().acknowledgeDepeg(treasuryId, b, m),
          },
        ]}
      />
    </>
  );
}

export function RiskScreen() {
  return (
    <R4Page title="Risk and exposure" description="Outstanding exposure, price and provider holds, and recent refusals.">
      {(ctx) => <Risk {...ctx} />}
    </R4Page>
  );
}
