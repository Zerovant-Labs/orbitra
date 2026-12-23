"use client";

import { useState } from "react";
import { SCREEN_STATES, useTreasury, type ActionGuardResult } from "../../client";
import { R3FundingWizard } from "../../components/r3-funding-wizard";
import { TreasurySetup } from "../../components/treasury-setup";
import { AppFrame, GuardedNotice } from "../app-shell";
import { StatusNotice, Button, ButtonLink, Card, CardHead, Chain, Icon, Kv, Pill } from "../primitives";

function readOptionalField(record: unknown, keys: string[]): string | null {
  if (!record || typeof record !== "object") return null;
  const map = record as Record<string, unknown>;
  for (const key of keys) {
    const value = map[key];
    if (typeof value === "string" && value.trim().length > 0) return value;
    if (typeof value === "number" && Number.isFinite(value)) return String(value);
  }
  return null;
}

function formatAssetSymbol(asset: string): string {
  if (asset.includes("USDC")) return "USDC";
  if (asset.includes("ORBAX")) return "ORBAX";
  if (asset.includes("ORBLZ")) return "ORBLZ";
  return asset;
}

export function TreasuriesView() {
  const { state, activeTreasury, guard, switchTreasury, toggleTreasuryPause } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const pauseGuard = guard("pause", { expectedNetwork: "stellar:testnet", bypassPause: true });
  const resumeGuard = guard("resume", { expectedNetwork: "stellar:testnet", bypassPause: true });
  const paused = Boolean(activeTreasury?.paused);
  const activeControlGuard = paused ? resumeGuard : pauseGuard;

  const scopedAccounts = state.accounts.filter((a) => a.treasuryId === state.activeTreasuryId);
  const enabledAccounts = scopedAccounts.filter((a) => a.enabled);
  const boundNetworks = Array.from(new Set(enabledAccounts.map((a) => a.network)));
  const scopedBalances = state.balances.filter((b) => b.observation.treasuryId === state.activeTreasuryId);
  const observedAssets = Array.from(new Set(scopedBalances.map((b) => formatAssetSymbol(b.observation.asset))));

  const latestObservation = scopedBalances.reduce<typeof scopedBalances[number]["observation"] | null>(
    (best, item) => {
      if (!best) return item.observation;
      const currentHeight = Number(item.observation.height);
      const bestHeight = Number(best.height);
      if (Number.isFinite(currentHeight) && Number.isFinite(bestHeight)) {
        return currentHeight >= bestHeight ? item.observation : best;
      }
      return best;
    },
    null,
  );

  const treasuryEpoch = readOptionalField(activeTreasury, ["epoch", "policyEpoch", "scopeEpoch", "revision"]);

  return (
    <AppFrame
      title="Treasuries"
      description="Manage active treasury isolation, pause controls, funding, and workspace switching."
      actions={
        <ButtonLink variant="primary" href="/app/onboarding">
          <Icon name="plus" /> Create treasury
        </ButtonLink>
      }
    >
      <div className="stack">
        {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}
        {state.role === "PUBLIC" ? (
          <StatusNotice kind="denied" nextStep="Connect a wallet with a treasury role to change pause or funding.">
            Read-only: the PUBLIC role cannot change treasuries.
          </StatusNotice>
        ) : null}

        <div className="grid g2">
          <Card aria-labelledby="tr-active-h">
            <CardHead
              title={<span id="tr-active-h">Active treasury</span>}
              action={
                activeTreasury ? (
                  <Pill tone={paused ? "warn" : "success"}>{paused ? "Paused" : "Active"}</Pill>
                ) : (
                  <Pill tone="warn">None selected</Pill>
                )
              }
            />
            {activeTreasury ? (
              <div className="stack">
                <Kv label="Name">{activeTreasury.name}</Kv>
                <Kv label="Contract">
                  <span className="mono">{activeTreasury.contract}</span>
                </Kv>
                <Kv label="Scope / epoch">
                  {treasuryEpoch
                    ? `Epoch ${treasuryEpoch}`
                    : latestObservation
                      ? `Height ${latestObservation.height} (${latestObservation.observedAt})`
                      : "Isolated per contract"}
                </Kv>
                <Kv label="Isolated rails">
                  {boundNetworks.length > 0 ? (
                    <span className="flex wraprow">
                      {boundNetworks.map((net) => (
                        <Chain key={net} name={net} />
                      ))}
                    </span>
                  ) : (
                    <Pill>No bound rails</Pill>
                  )}
                </Kv>
                <Kv label="Bound accounts">
                  {enabledAccounts.length} enabled ({scopedAccounts.length} total)
                </Kv>
                <Kv label="Observed assets">
                  {observedAssets.length > 0 ? observedAssets.join(", ") : "Awaiting observation"}
                </Kv>
                <div className="flex wraprow">
                  <ButtonLink href="/app/accounts">Inspect accounts</ButtonLink>
                  <ButtonLink href="/app/settings">Organization settings</ButtonLink>
                </div>
              </div>
            ) : (
              <div className="stack">
                <p className="desc">
                  No treasury is currently active. Switch to a treasury below or create one to isolate account bindings
                  and spending policy.
                </p>
                <div className="flex wraprow">
                  <ButtonLink variant="primary" href="/app/onboarding">
                    <Icon name="plus" /> Create treasury
                  </ButtonLink>
                </div>
              </div>
            )}
          </Card>

          <Card aria-labelledby="tr-controls-h">
            <CardHead
              title={<span id="tr-controls-h">Treasury controls</span>}
              action={
                activeTreasury ? (
                  paused ? (
                    <Pill tone="warn">Paused</Pill>
                  ) : (
                    <Pill tone="success">Transfers enabled</Pill>
                  )
                ) : (
                  <Pill tone="warn">Unavailable</Pill>
                )
              }
            />
            <div className="stack">
              <GuardedNotice guardResult={activeControlGuard} />
              <p className="desc">
                Pausing halts new quotes, intents, and dispatches for the active treasury while keeping funded
                beneficiary recovery claims usable.
              </p>
              <Kv label="Active network">{state.activeNetwork}</Kv>
              <Kv label="Actor role">{state.role}</Kv>
              <div className="flex wraprow">
                <Button
                  variant="danger"
                  disabled={!activeTreasury || !pauseGuard.allowed || paused}
                  onClick={() => setFeedback(toggleTreasuryPause(true))}
                >
                  Pause treasury
                </Button>
                <Button
                  variant="primary"
                  disabled={!activeTreasury || !resumeGuard.allowed || !paused}
                  onClick={() => setFeedback(toggleTreasuryPause(false))}
                >
                  Resume treasury
                </Button>
              </div>
            </div>
          </Card>
        </div>

        <TreasurySetup />

        <R3FundingWizard />

        <section aria-labelledby="tr-list-h">
          <h2
            id="tr-list-h"
            style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)" }}
          >
            Treasury list
          </h2>
          {state.simulatedState === "empty" || state.treasuries.length === 0 ? (
            <Card>
              <p className="small">{SCREEN_STATES.empty}</p>
            </Card>
          ) : (
            <div className="grid g3">
              {state.treasuries.map((t) => {
                const selected = t.id === state.activeTreasuryId;
                const linkedCount = state.accounts.filter((a) => a.treasuryId === t.id && a.enabled).length;
                return (
                  <Card key={t.id}>
                    <div className="between">
                      <span className="workspace-letter" style={{ width: 45, height: 45, fontSize: 17 }}>
                        {t.name.slice(0, 1).toUpperCase()}
                      </span>
                      <Pill tone={t.paused ? "warn" : "success"}>{t.paused ? "Paused" : "Active"}</Pill>
                    </div>
                    <h3 style={{ margin: "17px 0 8px" }}>{t.name}</h3>
                    <p className="mono small">{t.contract}</p>
                    <hr />
                    <Kv label="Role">{state.role}</Kv>
                    <Kv label="Bound accounts">{linkedCount}</Kv>
                    <Kv label="Selection">
                      <Pill tone={selected ? "success" : ""}>{selected ? "Selected" : "Available"}</Pill>
                    </Kv>
                    <Button variant="primary" disabled={selected} onClick={() => switchTreasury(t.id)}>
                      {selected ? "Selected" : "Switch treasury"}
                    </Button>
                  </Card>
                );
              })}
              <Card>
                <div className="empty">
                  <div className="iconbox">
                    <Icon name="plus" size={22} />
                  </div>
                  <h3>Create another treasury</h3>
                  <p>Isolate account bindings and spending policy for a new workspace.</p>
                  <ButtonLink href="/app/onboarding">Get started</ButtonLink>
                </div>
              </Card>
            </div>
          )}
        </section>

        <div className="grid g2">
          <Card aria-labelledby="tr-env-h">
            <h3 id="tr-env-h">Environment isolation</h3>
            <p className="desc">
              Mode <code>{state.mode}</code> - Switching treasuries clears cached projections and reloads rail bindings
              and policy scope for the selected contract.
            </p>
          </Card>
          <Card aria-labelledby="tr-roles-h">
            <h3 id="tr-roles-h">Roles and organization</h3>
            <p className="desc">
              Current actor role: <strong>{state.role}</strong> - Treasury administration actions require{" "}
              <code>ADMIN</code>. Manage organization members and invitations in Settings.
            </p>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
