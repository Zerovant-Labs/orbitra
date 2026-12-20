"use client";

import Link from "next/link";
import { useState } from "react";
import {
  EMPTY_STATE_COPY,
  FIXTURE_IDS,
  SCREEN_STATES,
  useTreasury,
  type ActionGuardResult,
} from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { AlertBox, Button, Card, CardHead, Field, Kv, Mono, Num, Pill, StatusBadge, Table } from "../primitives";

export function AgentsView() {
  const { state, guard, grantDelegation, revokeDelegation, generateAgentProposal } = useTreasury();
  const [agentUserId, setAgentUserId] = useState(
    state.mode === "LOCAL" ? "00000000-0000-4000-8000-000000000005" : "",
  );
  const [accountId, setAccountId] = useState(
    state.mode === "LOCAL" ? FIXTURE_IDS.primaryAccountId : "",
  );
  const [beneficiary, setBeneficiary] = useState(
    state.mode === "LOCAL" ? FIXTURE_IDS.sepoliaBeneficiary : "",
  );
  const [asset, setAsset] = useState(
    state.mode === "LOCAL" ? FIXTURE_IDS.usdcStellarAsset : "",
  );
  const [cap, setCap] = useState("10000000");
  const [target, setTarget] = useState("10000000");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const scopedDelegations = state.delegations.filter((d) => d.treasuryId === state.activeTreasuryId);
  const scopedProposals = state.proposals.filter((p) => p.treasuryId === state.activeTreasuryId);
  const activeGrant = scopedDelegations.find((d) => !d.revoked) ?? null;

  const delegateGuard = guard("delegate", { expectedNetwork: "stellar:testnet" });
  const revokeGuard = guard("revokeDelegation", { expectedNetwork: "stellar:testnet" });
  const proposeGuard = guard("propose", { hasActiveGrant: Boolean(activeGrant) });

  return (
    <AppFrame
      title="Agent proposals"
      description="Agents can propose transfers. A human must approve them."
    >
      <div className="app-split">
        <div className="stack">
          {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}

          <Card aria-labelledby="ag-targets-h">
            <CardHead
              title={<span id="ag-targets-h">Targets</span>}
              action={<Pill tone="success">{scopedDelegations.filter((d) => !d.revoked).length} active</Pill>}
            />
            {state.simulatedState === "empty" || scopedDelegations.length === 0 ? (
              <p className="small">{EMPTY_STATE_COPY.agents}</p>
            ) : (
              <Table
                label="Agent proposal grants"
                heads={["Route", "Per-proposal cap", "Status", ""]}
                rows={scopedDelegations.map((d) => [
                  <Mono key="r">{d.route}</Mono>,
                  <Num key="c">{d.cap}</Num>,
                  <StatusBadge key="s" status={d.revoked ? "REVOKED" : "ACTIVE"} />,
                  d.revoked ? (
                    "\u2014"
                  ) : (
                    <Button
                      key="rv"
                      size="s"
                      variant="danger"
                      disabled={!revokeGuard.allowed}
                      onClick={() => setFeedback(revokeDelegation(d.id))}
                    >
                      Revoke
                    </Button>
                  ),
                ])}
              />
            )}
          </Card>

          <Card aria-labelledby="ag-exp-h">
            <CardHead title={<span id="ag-exp-h">Explanation</span>} />
            {scopedProposals.length === 0 ? (
              <p className="small">{SCREEN_STATES.empty}</p>
            ) : (
              <div className="stack">
                {scopedProposals.map((p) => (
                  <div key={p.id} className="card" style={{ padding: 14 }}>
                    <p>{p.reason}</p>
                    <div className="flex wraprow" style={{ marginTop: 10 }}>
                      <Link href="/app/transfers/new" className="btn s">
                        Review transfer
                      </Link>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </Card>

          <Card aria-labelledby="ag-revoke-h">
            <CardHead title={<span id="ag-revoke-h">Revoke</span>} />
            <p className="small">
              Stop new proposals and invalidate unspent authority. Already sent transfers remain visible.
            </p>
            <GuardedNotice guardResult={revokeGuard} />
            <div style={{ marginTop: 12 }}>
              <Button
                variant="danger"
                disabled={!revokeGuard.allowed || !activeGrant}
                onClick={() => activeGrant && setFeedback(revokeDelegation(activeGrant.id))}
              >
                Revoke access
              </Button>
            </div>
          </Card>

          <Card aria-labelledby="ag-cost-h">
            <CardHead title={<span id="ag-cost-h">Cost</span>} />
            <Kv label="Authority">Proposal only</Kv>
            <p className="small" style={{ margin: "8px 0 12px" }}>
              Proposals carry an explicit fee ceiling and require human review before creating an intent.
            </p>
            <AlertBox title="No treasury signing key">
              An agent can propose within a bounded grant. The admin approves; the operator dispatches.
            </AlertBox>
          </Card>
        </div>

        <div className="stack">
          <Card aria-labelledby="ag-trigger-h">
            <CardHead title={<span id="ag-trigger-h">Manual trigger</span>} />
            <GuardedNotice guardResult={proposeGuard} />
            <div className="stack">
              <Field label="Source account ID" htmlFor="ag-account-id">
                <input id="ag-account-id" value={accountId} onChange={(e) => setAccountId(e.target.value)} />
              </Field>
              <Field label="Beneficiary address" htmlFor="ag-beneficiary">
                <input id="ag-beneficiary" placeholder="0x..." value={beneficiary} onChange={(e) => setBeneficiary(e.target.value)} />
              </Field>
              <Field label="Target destination balance (atomic units)" htmlFor="ag-target">
                <input id="ag-target" inputMode="numeric" value={target} onChange={(e) => setTarget(e.target.value)} />
              </Field>
              <Button
                variant="primary"
                disabled={!proposeGuard.allowed || !activeGrant || !accountId.trim() || !beneficiary.trim()}
                onClick={() => {
                  if (!activeGrant) return;
                  setFeedback(
                    generateAgentProposal(
                      activeGrant.id,
                      accountId.trim(),
                      beneficiary.trim(),
                      target
                    )
                  );
                }}
              >
                Generate proposal
              </Button>
            </div>
          </Card>

          <Card aria-labelledby="ag-grant-h">
            <CardHead title={<span id="ag-grant-h">Grant</span>} />
            <p className="small">
              This agent may suggest transfers within the displayed limits. Only authorized people can approve or sign.
            </p>
            <GuardedNotice guardResult={delegateGuard} />
            <div className="stack" style={{ marginTop: 12 }}>
              <Field label="Agent user UUID" htmlFor="ag-user-id">
                <input id="ag-user-id" value={agentUserId} onChange={(e) => setAgentUserId(e.target.value)} />
              </Field>
              <Field label="Asset identifier" htmlFor="ag-asset">
                <input id="ag-asset" value={asset} onChange={(e) => setAsset(e.target.value)} />
              </Field>
              <Field label="Per-proposal cap" htmlFor="ag-cap">
                <input id="ag-cap" inputMode="numeric" value={cap} onChange={(e) => setCap(e.target.value)} />
              </Field>
              <Button
                variant="primary"
                disabled={!delegateGuard.allowed || !agentUserId.trim() || !asset.trim()}
                onClick={() =>
                  setFeedback(
                    grantDelegation(
                      agentUserId.trim(),
                      "cctp-stellar-sepolia-usdc-v1",
                      asset.trim(),
                      cap,
                      "2026-12-28T12:00:00Z"
                    )
                  )
                }
              >
                Grant proposal access
              </Button>
            </div>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
