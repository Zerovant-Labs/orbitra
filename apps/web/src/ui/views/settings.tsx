"use client";

import { useEffect, useState } from "react";
import { useTreasury, type ActionGuardResult } from "../../client";
import { R3OrgSettingsPanel } from "../../components/r3-org-panels";
import { AppFrame, GuardedNotice } from "../app-shell";
import { Button, Card, StatusNotice, CardHead, Icon, Kv, Pill, applyTheme } from "../primitives";

export function SettingsView() {
  const { state, activeTreasury, guard, setTheme, toggleTreasuryPause, signOutSession } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);
  const unknownSubmission = state.intents.some((i) => i.intent.treasuryId === state.activeTreasuryId && i.intent.status === "SUBMISSION_UNKNOWN");
  const recoverableCount = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId && i.intent.status === "RECOVERABLE").length;
  const [current, setCurrent] = useState<"ember" | "light">("ember");

  useEffect(() => {
    const read = () => setCurrent(document.documentElement.dataset.theme === "light" ? "light" : "ember");
    read();
    const observer = new MutationObserver(read);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => observer.disconnect();
  }, []);

  const pauseGuard = guard("pause", { expectedNetwork: "stellar:testnet", bypassPause: true });
  const resumeGuard = guard("resume", { expectedNetwork: "stellar:testnet", bypassPause: true });
  const paused = Boolean(activeTreasury?.paused);
  const activeControlGuard = paused ? resumeGuard : pauseGuard;

  function choose(next: "ember" | "light") {
    setTheme(next);
    applyTheme(next);
  }

  return (
    <AppFrame
      title="Settings"
      description="Manage organization members, session security, appearance, and treasury controls."
    >
      <div className="stack">
{state.simulatedState === "stale" ? <StatusNotice kind="stale" nextStep="Refresh before signing." /> : null}
{state.role === "PUBLIC" && state.walletConnected ? <StatusNotice kind="denied" nextStep="Ask an administrator for a role that can change this screen.">Your role is read-only here.</StatusNotice> : null}
{unknownSubmission ? <StatusNotice kind="interrupted">A submission for this treasury is unresolved{state.mode === "LOCAL" ? " (LOCAL fixture)" : ""}.</StatusNotice> : null}
{recoverableCount > 0 ? <StatusNotice kind="recovery">{recoverableCount} funded claim(s) remain recoverable by their beneficiary.</StatusNotice> : null}
        {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}
        <R3OrgSettingsPanel />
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

          <Card aria-labelledby="set-theme-h">
            <CardHead title={<span id="set-theme-h">Theme</span>} />
            <p className="desc">Choose the workspace and public website color theme.</p>
            <span
              id="set-theme-tabs"
              style={{
                position: "absolute",
                width: 1,
                height: 1,
                overflow: "hidden",
                clip: "rect(0 0 0 0)",
                whiteSpace: "nowrap",
              }}
            >
              Change theme
            </span>
            <div className="tabs" role="group" aria-labelledby="set-theme-tabs">
              <button type="button" className="tab" aria-pressed={current === "ember"} onClick={() => choose("ember")}>
                <Icon name="moon" /> Ember
              </button>
              <button type="button" className="tab" aria-pressed={current === "light"} onClick={() => choose("light")}>
                <Icon name="sun" /> Light
              </button>
            </div>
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
