"use client";

import Link from "next/link";
import { useState } from "react";
import {
  EMPTY_STATE_COPY,
  FIXTURE_IDS,
  SCREEN_STATES,
  formatAtomicAmount,
  getRouteMeta,
  resolveAssetDisplay,
  useTreasury,
  type ActionGuardResult,
  type RouteId,
} from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { AlertBox, Button, StatusNotice, Card, CardHead, Field, Kv, Mono, Num, Pill, StatusBadge, Table } from "../primitives";

function defaultAssetForRoute(route: RouteId): string {
  switch (route) {
    case "cctp-sepolia-stellar-usdc-v1":
      return FIXTURE_IDS.usdcSepoliaAsset;
    case "oft-stellar-sepolia-orblz-v1":
      return FIXTURE_IDS.orblzAsset;
    case "its-stellar-sepolia-orbax-v1":
      return FIXTURE_IDS.orbaxAsset;
    case "cctp-stellar-sepolia-usdc-v1":
    default:
      return FIXTURE_IDS.usdcStellarAsset;
  }
}

export function AgentsView() {
  const { state, guard, grantDelegation, revokeDelegation, generateAgentProposal } = useTreasury();
  const unknownSubmission = state.intents.some((i) => i.intent.treasuryId === state.activeTreasuryId && i.intent.status === "SUBMISSION_UNKNOWN");
  const recoverableCount = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId && i.intent.status === "RECOVERABLE").length;
  const [agentUserId, setAgentUserId] = useState(
    state.mode === "LOCAL" ? "00000000-0000-4000-8000-000000000005" : "",
  );
  const [accountId, setAccountId] = useState(
    state.mode === "LOCAL" ? FIXTURE_IDS.primaryAccountId : "",
  );
  const [beneficiary, setBeneficiary] = useState(
    state.mode === "LOCAL" ? FIXTURE_IDS.sepoliaBeneficiary : "",
  );
  const [grantRoute, setGrantRoute] = useState<RouteId>("cctp-stellar-sepolia-usdc-v1");
  const [asset, setAsset] = useState<string>(FIXTURE_IDS.usdcStellarAsset);
  const [cap, setCap] = useState("10000000");
  const [target, setTarget] = useState("10000000");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const scopedDelegations = state.delegations.filter((d) => d.treasuryId === state.activeTreasuryId);
  const scopedProposals = state.proposals.filter((p) => p.treasuryId === state.activeTreasuryId);
  const activeGrant = scopedDelegations.find((d) => !d.revoked) ?? null;
  // SET-07: a proposal may only draw on an enabled account of the active treasury.
  const accountInTreasury = state.accounts.some(
    (a) => a.id === accountId.trim() && a.treasuryId === state.activeTreasuryId && a.enabled,
  );

  const delegateGuard = guard("delegate", { expectedNetwork: "stellar:testnet" });
  const revokeGuard = guard("revokeDelegation", { expectedNetwork: "stellar:testnet" });
  const proposeGuard = guard("propose", { hasActiveGrant: Boolean(activeGrant) });

  const grantRouteMeta = getRouteMeta(grantRoute);
  const grantAssetMeta = resolveAssetDisplay(asset, grantRoute);
  const activeGrantAssetMeta = activeGrant
    ? resolveAssetDisplay(activeGrant.asset, activeGrant.route)
    : null;

  function handleGrantRouteChange(nextRoute: RouteId) {
    setGrantRoute(nextRoute);
    setAsset(defaultAssetForRoute(nextRoute));
    if (state.mode === "LOCAL") {
      setBeneficiary(
        nextRoute === "cctp-sepolia-stellar-usdc-v1"
          ? FIXTURE_IDS.stellarAdmin
          : FIXTURE_IDS.sepoliaBeneficiary
      );
    }
  }

  return (
    <AppFrame
      title="Agent proposals"
      description="Agents can propose transfers. A human must approve them."
    >
      <div className="app-split">
        <div className="stack">
{state.simulatedState === "stale" ? <StatusNotice kind="stale" nextStep="Refresh before signing." /> : null}
{state.role === "PUBLIC" && state.walletConnected ? <StatusNotice kind="denied" nextStep="Ask an administrator for a role that can change this screen.">Your role is read-only here.</StatusNotice> : null}
{unknownSubmission ? <StatusNotice kind="interrupted">A submission for this treasury is unresolved{state.mode === "LOCAL" ? " (LOCAL fixture)" : ""}.</StatusNotice> : null}
{recoverableCount > 0 ? <StatusNotice kind="recovery">{recoverableCount} funded claim(s) remain recoverable by their beneficiary.</StatusNotice> : null}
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
                rows={scopedDelegations.map((d) => {
                  const meta = resolveAssetDisplay(d.asset, d.route);
                  return [
                    <Mono key="r">{d.route}</Mono>,
                    <span key="c" className="num">
                      {formatAtomicAmount(d.cap, meta.decimals)} {meta.symbol} ({meta.decimals} dp · {d.cap})
                    </span>,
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
                  ];
                })}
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
              Proposals carry an explicit fee ceiling and require human review before creating an intent. Agents never hold approval, dispatch, retry, or beneficiary reclaim keys.
            </p>
            <AlertBox title="No treasury signing key">
              An agent can propose within a bounded grant. The admin approves; the operator dispatches; only the immutable Sepolia beneficiary may claim OrbitraVault funds.
            </AlertBox>
          </Card>
        </div>

        <div className="stack">
          <Card aria-labelledby="ag-trigger-h">
            <CardHead title={<span id="ag-trigger-h">Manual trigger</span>} />
            <GuardedNotice guardResult={proposeGuard} />
            <div className="stack">
              <Field label="Source account ID" htmlFor="ag-account-id">
                <input id="ag-account-id" value={accountId} onChange={(e) => setAccountId(e.target.value)} aria-invalid={!!accountId.trim() && !accountInTreasury} />
                {accountId.trim() && !accountInTreasury ? (
                  <small role="alert">Account is not an enabled account of this treasury. Cross-treasury funding is rejected.</small>
                ) : null}
              </Field>
              <Field label="Beneficiary address" htmlFor="ag-beneficiary">
                <input id="ag-beneficiary" placeholder="0x... or G..." value={beneficiary} onChange={(e) => setBeneficiary(e.target.value)} />
              </Field>
              <Field
                label={`Target destination balance (${activeGrantAssetMeta ? `${activeGrantAssetMeta.decimals} decimals · ${activeGrantAssetMeta.symbol}` : "atomic units"})`}
                htmlFor="ag-target"
              >
                <input id="ag-target" inputMode="numeric" value={target} onChange={(e) => setTarget(e.target.value)} />
              </Field>
              <Button
                variant="primary"
                disabled={!proposeGuard.allowed || !activeGrant || !accountInTreasury || !beneficiary.trim()}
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
              <Field label="Permitted route" htmlFor="ag-route">
                <select
                  id="ag-route"
                  value={grantRoute}
                  onChange={(e) => handleGrantRouteChange(e.target.value as RouteId)}
                >
                  <option value="cctp-stellar-sepolia-usdc-v1">cctp-stellar-sepolia-usdc-v1 (7-&gt;6 · USDC)</option>
                  <option value="cctp-sepolia-stellar-usdc-v1">cctp-sepolia-stellar-usdc-v1 (6-&gt;7 · USDC)</option>
                  <option value="oft-stellar-sepolia-orblz-v1">oft-stellar-sepolia-orblz-v1 (7-&gt;6 · ORBLZ)</option>
                  <option value="its-stellar-sepolia-orbax-v1">its-stellar-sepolia-orbax-v1 (6-&gt;6 · ORBAX)</option>
                </select>
              </Field>
              <Field
                label={`Asset identifier (${grantAssetMeta.decimals} decimals · ${grantAssetMeta.symbol})`}
                htmlFor="ag-asset"
              >
                <input id="ag-asset" value={asset} onChange={(e) => setAsset(e.target.value)} />
              </Field>
              <Field
                label={`Per-proposal cap (${grantRouteMeta.sourceDecimals} decimals · ${grantRouteMeta.symbol})`}
                htmlFor="ag-cap"
              >
                <input id="ag-cap" inputMode="numeric" value={cap} onChange={(e) => setCap(e.target.value)} />
              </Field>
              <Button
                variant="primary"
                disabled={!delegateGuard.allowed || !agentUserId.trim() || !asset.trim()}
                onClick={() => {
                  const expiresAtUtc = new Date(Date.now() + 7 * 24 * 60 * 60 * 1000)
                    .toISOString()
                    .replace(/\.\d{3}Z$/, "Z");
                  setFeedback(
                    grantDelegation(
                      agentUserId.trim(),
                      grantRoute,
                      asset.trim(),
                      cap,
                      expiresAtUtc
                    )
                  );
                }}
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
