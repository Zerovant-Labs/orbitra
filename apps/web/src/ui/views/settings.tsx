"use client";

import { useState } from "react";
import { useTreasury, type ActionGuardResult } from "../../client";
import { R3OrgSettingsPanel } from "../../components/r3-org-panels";
import { AppFrame, GuardedNotice } from "../app-shell";
import { Button, Card, StatusNotice, CardHead, Kv, Pill } from "../primitives";
import { Networks, TreasuryMembers } from "./more-ops";
import { R4Only } from "./r4-bits";

export function SettingsView() {
  const { state, activeTreasury, guard, toggleTreasuryPause, signOutSession } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);
  const unknownSubmission = state.intents.some((i) => i.intent.treasuryId === state.activeTreasuryId && i.intent.status === "SUBMISSION_UNKNOWN");
  const pauseGuard = guard("pause", { expectedNetwork: "stellar:testnet", bypassPause: true });
  const resumeGuard = guard("resume", { expectedNetwork: "stellar:testnet", bypassPause: true });
  const paused = Boolean(activeTreasury?.paused);
  const activeControlGuard = paused ? resumeGuard : pauseGuard;

  return (
    <AppFrame
      title="Settings"
      description="Manage organization members, session security and treasury controls."
    >
      <div className="stack">
{state.simulatedState === "stale" ? <StatusNotice kind="stale" nextStep="Refresh before signing." /> : null}
{state.role === "PUBLIC" && state.walletConnected ? <StatusNotice kind="denied" nextStep="Ask an administrator for a role that can change this screen.">Your role is read-only here.</StatusNotice> : null}
{unknownSubmission ? <StatusNotice kind="interrupted">A submission for this treasury is unresolved{state.mode === "LOCAL" ? " (LOCAL fixture)" : ""}.</StatusNotice> : null}
        {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}
        <R3OrgSettingsPanel />
        <R4Only>{(ctx) => <><TreasuryMembers {...ctx} /><Networks /></>}</R4Only>
        <div className="grid g2">
          <Card aria-labelledby="set-id-h">
            <CardHead title={<span id="set-id-h">Identity</span>} />
            <Kv label="Role">{state.role}</Kv>
            <Kv label="Mode">{state.mode}</Kv>
            <Kv label="Wallet">
              {state.walletConnected ? <Pill tone="success">Connected</Pill> : <Pill tone="warn">Disconnected</Pill>}
            </Kv>
            <Kv label="Network">{state.activeNetwork}</Kv>
            <Kv label="Treasury">{activeTreasury?.name ?? "None selected"}</Kv>
            <Kv label="Address">
              <span className="mono">{state.activeAddress || "Unavailable"}</span>
            </Kv>
          </Card>

          <Card aria-labelledby="set-pause-h">
            <CardHead
              title={<span id="set-pause-h">Pause</span>}
              action={
                activeTreasury ? (
                  paused ? (
                    <Pill tone="warn">Paused</Pill>
                  ) : (
                    <Pill tone="success">Enabled</Pill>
                  )
                ) : (
                  <Pill tone="warn">No treasury</Pill>
                )
              }
            />
            <GuardedNotice guardResult={activeControlGuard} />
            <p className="desc">
              Pausing stops new quotes, intents, and dispatches while leaving funded beneficiary recovery claims usable.
            </p>
            <div className="flex wraprow">
              <Button
                variant="danger"
                disabled={!activeTreasury || !pauseGuard.allowed || paused}
                onClick={() => setFeedback(toggleTreasuryPause(true))}
              >
                Pause transfers
              </Button>
              <Button
                variant="primary"
                disabled={!activeTreasury || !resumeGuard.allowed || !paused}
                onClick={() => setFeedback(toggleTreasuryPause(false))}
              >
                Resume transfers
              </Button>
            </div>
          </Card>

          <Card aria-labelledby="set-sess-h">
            <CardHead title={<span id="set-sess-h">Session</span>} />
            <p className="desc">Signing out clears local session credentials and unsigned transaction preparations.</p>
            <Button variant="danger" onClick={signOutSession}>
              Sign out
            </Button>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
