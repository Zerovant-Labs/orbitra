"use client";

import { useEffect, useState } from "react";
import { useTreasury, type ActionGuardResult } from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { Button, Card, CardHead, Icon, Kv, Pill, applyTheme } from "../primitives";

export function SettingsView() {
  const { state, activeTreasury, guard, setTheme, toggleTreasuryPause, signOutSession } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);
  const [current, setCurrent] = useState<"dark" | "light">("dark");
  useEffect(() => {
    const read = () => setCurrent(document.documentElement.dataset.theme === "light" ? "light" : "dark");
    read();
    // The top bar toggles the same attribute, so follow it.
    const observer = new MutationObserver(read);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => observer.disconnect();
  }, []);

  const pauseGuard = guard("pause", { expectedNetwork: "stellar:testnet", bypassPause: true });
  const resumeGuard = guard("resume", { expectedNetwork: "stellar:testnet", bypassPause: true });
  const paused = Boolean(activeTreasury?.paused);

  function choose(next: "dark" | "light") {
    setTheme(next === "dark" ? "dark" : "ember");
    applyTheme(next);
  }

  return (
    <AppFrame title="Settings" description="Review session security and treasury controls.">
      {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}
      <div className="grid g2">
        <Card aria-labelledby="set-id-h">
          <CardHead title={<span id="set-id-h">Identity</span>} />
          <Kv label="Role">{state.role}</Kv>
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
          <span id="set-theme-tabs" style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Change theme</span>
          <div className="tabs" role="group" aria-labelledby="set-theme-tabs">
            <button type="button" className="tab" aria-pressed={current === "dark"} onClick={() => choose("dark")}>
              <Icon name="moon" /> Graphite
            </button>
            <button type="button" className="tab" aria-pressed={current === "light"} onClick={() => choose("light")}>
              <Icon name="sun" /> Light
            </button>
          </div>
        </Card>

        <Card aria-labelledby="set-pause-h">
          <CardHead
            title={<span id="set-pause-h">Pause</span>}
            action={paused ? <Pill tone="warn">Paused</Pill> : <Pill tone="success">Enabled</Pill>}
          />
          <GuardedNotice guardResult={pauseGuard} />
          <p className="desc">
            Pausing stops new quotes, intents, and dispatches while leaving funded beneficiary recovery claims usable.
          </p>
          <div className="flex wraprow">
            <Button
              variant="danger"
              disabled={!pauseGuard.allowed || paused}
              onClick={() => setFeedback(toggleTreasuryPause(true))}
            >
              Pause transfers
            </Button>
            <Button
              variant="primary"
              disabled={!resumeGuard.allowed || !paused}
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
    </AppFrame>
  );
}
