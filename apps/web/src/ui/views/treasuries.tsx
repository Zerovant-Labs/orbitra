"use client";

import { SCREEN_STATES, useTreasury } from "../../client";
import { R3FundingWizard } from "../../components/r3-funding-wizard";
import { R3OrgSettingsPanel } from "../../components/r3-org-panels";
import { AppFrame } from "../app-shell";
import { Button, ButtonLink, Card, Icon, Kv, Pill } from "../primitives";

export function TreasuriesView() {
  const { state, switchTreasury } = useTreasury();

  return (
    <AppFrame
      title="Treasuries"
      description="Select one treasury to view its accounts and policies."
      actions={
        <ButtonLink variant="primary" href="/app/onboarding">
          <Icon name="plus" /> Create treasury
        </ButtonLink>
      }
    >
      <div className="stack">
        <R3OrgSettingsPanel />
        <R3FundingWizard />
        <section aria-labelledby="tr-list-h">
          <h2 id="tr-list-h" style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)" }}>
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
                  <div className="iconbox"><Icon name="plus" size={22} /></div>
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
            <h3 id="tr-env-h">Environment</h3>
            <p className="desc">
              Mode <code>{state.mode}</code> · Switching treasuries clears cached projections and reloads scope for the selected contract.
            </p>
          </Card>
          <Card aria-labelledby="tr-roles-h">
            <h3 id="tr-roles-h">Roles</h3>
            <p className="desc">
              Current actor role: <strong>{state.role}</strong> · Treasury administration actions require <code>ADMIN</code>.
            </p>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
