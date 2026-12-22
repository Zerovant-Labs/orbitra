"use client";

import type { AgentToolResult } from "@orbitra/sdk/r3";
import { Empty, Kv, Pill } from "../primitives";
import { AlertBox } from "./transfer-bits";
import { ActionForm, Json, Loaded, R4Page, useLoad, type R4Action, type R4Ctx } from "./r4-bits";

const AMOUNT = { name: "amount", label: "Amount (smallest units)" };
const ASSET = { name: "asset", label: "Full asset id" };

function Tools({ r3, treasuryId, role }: R4Ctx) {
  const proposals = useLoad(() => r3().listAgentToolProposals(treasuryId));
  const tool = (id: string, label: string, fields: R4Action["fields"]): R4Action => ({
    id,
    label,
    fields,
    roles: ["OPERATOR", "AGENT"],
    run: (args, m) => r3().callAgentTool(treasuryId, id, { args: args as Record<string, string> }, m),
  });
  return (
    <>
      <AlertBox title="Limits of these tools" desc="Only the five tools below exist. They read treasury records or store a proposal. None can sign, send, approve, read secrets or files, or fetch a URL." />
      <ActionForm
        title="Call a tool"
        role={role}
        onDone={proposals.reload}
        actions={[
          tool("read_balances", "Read balances", []),
          tool("read_policy", "Read active policy", []),
          tool("read_intent", "Read one intent", [{ name: "intentId", label: "Intent id" }]),
          tool("propose_transfer", "Propose a transfer", [AMOUNT, ASSET, { name: "destination", label: "Destination" }]),
          tool("propose_replenishment", "Propose a replenishment", [{ name: "accountId", label: "Account id" }, AMOUNT, ASSET]),
        ]}
        result={(r: AgentToolResult) => (
          <>
            <AlertBox title={r.status === "PROPOSED" ? "Proposal stored. Nothing was sent or authorized." : "Read reply. It grants no authority."} tone="warn" />
            <Json value={r} />
          </>
        )}
      />
      <Loaded title="Stored proposals, newest first (at most 100)" state={proposals}>
        {(list) =>
          list.items.length === 0 ? (
            <Empty icon="shield" title="No proposals returned" description="The service returned an empty list." />
          ) : (
            list.items.map((p) => (
              <details key={p.proposalId}>
                <summary>
                  {p.tool} <Pill tone="warn">Proposal only</Pill> <span className="mono">{p.proposalId}</span>
                </summary>
                <Kv label="Proposed by"><span className="mono">{p.actorId}</span></Kv>
                <Kv label="Created">{String(p.createdAt)}</Kv>
                <Json value={p.args} />
              </details>
            ))
          )
        }
      </Loaded>
    </>
  );
}

export function AgentToolsView() {
  return (
    <R4Page title="Agent tools" description="Scoped read and proposal tools. A proposal never moves money.">
      {(ctx) => <Tools {...ctx} />}
    </R4Page>
  );
}
