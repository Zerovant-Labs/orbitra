"use client";

import Link from "next/link";
import { useState } from "react";
import {
  FIXTURE_IDS,
  SCREEN_STATES,
  formatAtomicAmount,
  useTreasury,
  type ActionGuardResult,
  type NetworkId,
} from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { Asset, Button, Card, CardHead, Chain, Field, Icon, Kv, Pill, Table } from "../primitives";

export function AccountsView() {
  const { state, guard, linkAccountAddress, unlinkAccountAddress } = useTreasury();
  const [address, setAddress] = useState<string>(
    state.mode === "LOCAL" ? FIXTURE_IDS.stellarOperator : "",
  );
  const [network, setNetwork] = useState<NetworkId>("stellar:testnet");
  const [unlinkReason, setUnlinkReason] = useState("Account rotated");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const scopedAccounts = state.accounts.filter((a) => a.treasuryId === state.activeTreasuryId);
  const scopedBalances = state.balances.filter((b) => b.observation.treasuryId === state.activeTreasuryId);
  const linkGuard = guard("linkAccount", { expectedNetwork: network });
  const unlinkGuard = guard("unlink", { expectedNetwork: "stellar:testnet" });
  const none = state.simulatedState === "empty" || scopedAccounts.length === 0;

  return (
    <AppFrame
      title="Accounts"
      description="Check account control and the age of each balance."
      actions={
        <Link className="btn" href="/app/onboarding">
          Onboarding <Icon name="arrow" />
        </Link>
      }
    >
      {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}
      <div className="app-split">
        <div className="stack">
          <Card className="table-card flush" aria-labelledby="acc-bindings-h">
            <div className="card-heading">
              <h3 id="acc-bindings-h">Bindings</h3>
              <Pill tone="info">{none ? 0 : scopedAccounts.length} linked</Pill>
            </div>
            {none ? (
              <p className="small" style={{ padding: "0 20px 20px" }}>{SCREEN_STATES.empty}</p>
            ) : (
              <Table
                label="Account bindings"
                heads={["Network", "Address", "Status", "Action"]}
                rows={scopedAccounts.map((acc) => [
                  <Chain key="n" name={acc.network} />,
                  <span key="a" className="mono">{acc.address}</span>,
                  <Pill key="s" tone={acc.enabled ? "success" : ""}>{acc.enabled ? "Enabled" : "Unlinked"}</Pill>,
                  <Button
                    key="u"
                    size="s"
                    variant="danger"
                    disabled={!unlinkGuard.allowed || !acc.enabled}
                    onClick={() => setFeedback(unlinkAccountAddress(acc.id, unlinkReason))}
                  >
                    Unlink account
                  </Button>,
                ])}
              />
            )}
          </Card>

          <Card aria-labelledby="acc-obs-h">
            <CardHead title={<span id="acc-obs-h">Observations</span>} />
            {scopedBalances.length === 0 ? (
              <p className="small">{SCREEN_STATES.empty}</p>
            ) : (
              <>
                <Table
                  label="Native asset balances"
                  heads={["Asset", "Available", "Held", "In flight", "Observed"]}
                  rows={scopedBalances.map((b) => {
                    const asset = b.observation.asset;
                    const symbol = asset.includes("USDC") ? "USDC" : asset.includes("ORBAX") ? "ORBAX" : "ORBLZ";
                    return [
                      <Asset key="a" symbol={symbol} />,
                      <span key="v" className="num">{formatAtomicAmount(b.available, 7)}</span>,
                      <span key="h" className="num">{formatAtomicAmount(b.held, 7)}</span>,
                      <span key="f" className="num">{formatAtomicAmount(b.inFlight, 7)}</span>,
                      <span key="o" className="small">
                        Height <span className="num">{b.observation.height}</span> · Observed{" "}
                        <span className="num">{b.observation.observed}</span> at {b.observation.observedAt}
                      </span>,
                    ];
                  })}
                />
                <p className="small" style={{ marginTop: 15 }}>Balances shown in native units with observation heights.</p>
              </>
            )}
          </Card>
        </div>

        <div className="stack">
          <Card>
            <CardHead title="Link account" />
            <div className="stack">
              <GuardedNotice guardResult={linkGuard} />
              <Field label="Network" htmlFor="acc-net">
                <select id="acc-net" value={network} onChange={(e) => setNetwork(e.target.value as NetworkId)}>
                  <option value="stellar:testnet">stellar:testnet</option>
                  <option value="eip155:11155111">eip155:11155111</option>
                </select>
              </Field>
              <Field label="Verified address" htmlFor="acc-addr">
                <input id="acc-addr" value={address} onChange={(e) => setAddress(e.target.value)} />
              </Field>
              <Button
                variant="primary"
                disabled={!linkGuard.allowed}
                onClick={() => setFeedback(linkAccountAddress(address, network))}
              >
                Link account
              </Button>
              <Field label="Unlink reason" htmlFor="acc-unlink-reason">
                <input id="acc-unlink-reason" value={unlinkReason} onChange={(e) => setUnlinkReason(e.target.value)} />
              </Field>
            </div>
          </Card>
          <Card aria-labelledby="acc-signing-h">
            <CardHead title={<span id="acc-signing-h">Signing capability</span>} />
            <Kv label="Session">{state.sessionAuthenticated ? "Verified" : "Disconnected"}</Kv>
            <Kv label="Role">{state.role}</Kv>
            <Kv label="Source authority">Soroban contract</Kv>
            <Kv label="Destination beneficiary">Linked address</Kv>
            <p className="small" style={{ marginTop: 12 }}>
              Primary login uses single-key Stellar SEP-10 accounts. Linked Sepolia EOAs sign destination actions and assisted inbound funding separately.
            </p>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
