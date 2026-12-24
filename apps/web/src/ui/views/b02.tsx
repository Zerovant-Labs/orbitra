"use client";

import type { GovernanceProposal, LimitsPreflight } from "@orbitra/sdk/r3";
import { AlertBox, Empty, Kv, Pill, Table } from "../primitives";
import { ProposalCard } from "./b01";
import { ActionForm, FactRow, Loaded, R4Page, useLoad, type R4Action, type R4Ctx } from "./r4-bits";
import { factView } from "../../r4";

function Fact({ fact }: { fact: Parameters<typeof factView>[0] }) {
  const v = factView(fact);
  return (
    <span>
      {v.known ? v.text : <Pill tone="warn">{v.text}</Pill>}
      <br />
      <small>{v.detail}</small>
    </span>
  );
}

function Limits({ r3, treasuryId, role }: R4Ctx) {
  const view = useLoad(() => r3().getLimits(treasuryId));
  const propose = (id: string, label: string, fields: R4Action["fields"], note?: string): R4Action => ({
    id,
    label,
    note,
    fields,
    roles: ["ADMIN"],
    run: (body, m) => r3().createLimitProposal(treasuryId, { ...body, action: id } as never, m),
  });
  const atoms = (name: string, label: string) => ({ name, label: `${label} (atomic units)` });

  return (
    <>
      <Loaded title="Limits and usage (amounts in atomic units)" state={view}>
        {(l) => (
          <>
            <Kv label="Read at">{String(l.asOf)}</Kv>
            <FactRow label="Active policy" fact={l.activePolicy} />
            <FactRow label="Rolling 24h window" fact={l.rollingWindow} />
            <FactRow label="Weekly limit" fact={l.weeklyLimit} />
            <FactRow label="Monthly limit" fact={l.monthlyLimit} />
            <FactRow label="Higher quorum from amount" fact={l.riskQuorum} />
            <FactRow label="Department pools" fact={l.pools} />
            <FactRow label="Payee groups" fact={l.payeeGroups} />
            <FactRow label="Exceptions" fact={l.exceptions} />
            <h3>Spend and holds by asset</h3>
            {Object.keys(l.usage).length === 0 ? (
              <Empty icon="ledger" title="No usage returned" description="Not evidence that nothing was spent: only intents prepared through this service are counted." />
            ) : (
              <Table
                label="Usage by asset"
                heads={["Asset", "Held", "Rolling 24h", "UTC day", "UTC week", "UTC month", "Total"]}
                rows={Object.entries(l.usage).map(([asset, u]) => [
                  <span key="a" className="mono">{asset}</span>,
                  ...[u.held, u.rolling24h, u.utcDay, u.utcWeek, u.utcMonth, u.total].map((f, i) => <Fact key={i} fact={f} />),
                ])}
              />
            )}
            <h3>Active holds</h3>
            {!l.holds.complete ? (
              <AlertBox title="This list is partial. Sums are lower bounds." tone="warn">
                Direct contract calls are not seen by this service.
              </AlertBox>
            ) : null}
            {l.holds.items.length === 0 ? (
              <Empty icon="ledger" title="No holds returned" description="The service reported no holds it knows of." />
            ) : (
              <Table
                label="Holds"
                heads={["Intent", "Asset", "Amount", "Expires", "Chain observation"]}
                rows={l.holds.items.map((h) => [
                  <span key="i" className="mono">{h.intentId}</span>,
                  <span key="a" className="mono">{h.asset}</span>,
                  h.amount,
                  String(h.expiresAt ?? "unknown"),
                  <Fact key="o" fact={h.observation} />,
                ])}
              />
            )}
          </>
        )}
      </Loaded>
      <ActionForm
        title="Check an intent against limits"
        role={role}
        actions={[
          {
            id: "preflight",
            label: "Forecast",
            note: "A forecast only. The contract decides at dispatch.",
            read: true,
            roles: ["ADMIN", "OPERATOR", "AUDITOR", "DEVELOPER"],
            fields: [{ name: "intentId", label: "Intent id" }],
            run: (b) => r3().preflightLimits(treasuryId, b.intentId),
          },
        ]}
        result={(p: LimitsPreflight) => (
          <>
            <AlertBox title={p.outcome === "WOULD_REFUSE" ? `Would be refused: ${p.refusedBy.join(", ")}` : "Unknown. This is not an approval."} tone="warn" />
            <Table
              label="Limit checks"
              heads={["Rule", "Outcome", "Limit", "Would use at least"]}
              rows={p.checks.map((c) => [c.rule, <Pill key="o" tone={c.outcome === "WITHIN" ? "" : "warn"}>{c.outcome}</Pill>, c.limit ?? "unknown", c.wouldUseAtLeast ?? "unknown"])}
            />
          </>
        )}
      />
      <ActionForm
        title="Prepare a limit change or exception"
        role={role}
        actions={[
          propose("SET_LIMITS", "Set limits", [
            atoms("payeeCap", "Cap per payee"),
            { name: "groups", label: "Payee groups", type: "json", help: 'Up to 16: [{"id":"…","aliases":["0x…"]}]. Aliases share one cap. [] is allowed only when the cap per payee is 0.' },
            atoms("riskAt", "Higher quorum from cumulative amount"),
            { name: "riskQuorum", label: "Higher quorum size", type: "int" },
            atoms("weekly", "Weekly limit"),
            atoms("monthly", "Monthly limit"),
          ]),
          propose("SET_POOL", "Set department pool", [
            { name: "poolId", label: "Pool id", help: "0x and 64 hex, not all zero." },
            atoms("cap", "Pool cap"),
            { name: "members", label: "Member addresses (1 to 8)", type: "list" },
          ]),
          propose("SET_ROLLING", "Switch rolling 24h window", [{ name: "on", label: "Rolling window on", type: "bool" }]),
          propose("APPROVE_EXCEPTION", "Approve one exception", [
            { name: "digest", label: "Exact intent digest" },
            { name: "rule", label: "Soft rule", options: ["WEEKLY", "MONTHLY", "PAYEE_CAP"] },
            { name: "until", label: "Expires at" },
          ], "Two different reviewers, never the proposer. Single use. Asset bans, wrong payee and missing funds cannot be excepted."),
          propose("RELEASE_STALE", "Release an expired hold", [{ name: "digest", label: "Intent digest" }], "An unknown dispatch keeps its hold."),
        ]}
        onDone={view.reload}
        result={(p: GovernanceProposal) => (
          <>
            <AlertBox title="Unsigned proposal recorded. No limit has changed on chain." tone="warn">It is also listed under Governance.</AlertBox>
            <ProposalCard p={p} />
          </>
        )}
      />
    </>
  );
}

export function LimitsScreen() {
  return (
    <R4Page title="Limits and holds" description="Spend caps, shared pools, holds and exceptions for the active treasury.">
      {(ctx) => <Limits {...ctx} />}
    </R4Page>
  );
}
