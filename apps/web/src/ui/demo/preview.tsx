"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import type { FixtureScenario } from "../../docs";
import { Button, Card, Pill } from "../primitives";
import { GuidedJourney } from "./guided";
import { HistoricalProofPanel } from "./proof";
import { SettlementLab, SettlementReplay } from "./replay";

const VIEWS = [
  ["guided", "Guided flow"],
  ["recorded", "Recorded transactions"],
  ["replay", "Replay"],
  ["lab", "Settlement Lab"],
] as const;

export function QuickPreview({ scenarios }: { scenarios: readonly FixtureScenario[] }) {
  // Remounting by key drops all preview state; nothing is persisted.
  const [run, setRun] = useState(0);
  const [view, setView] = useState<string>("guided");
  useEffect(() => {
    const sync = () => {
      const hash = window.location.hash.slice(1);
      setView(VIEWS.some(([id]) => id === hash) ? hash : "guided");
    };
    sync();
    window.addEventListener("hashchange", sync);
    window.addEventListener("popstate", sync);
    return () => {
      window.removeEventListener("hashchange", sync);
      window.removeEventListener("popstate", sync);
    };
  }, []);
  return (
    <div className="stack">
      <div style={{ position: "sticky", bottom: 12, zIndex: 20 }}>
        <Card className="tight">
          <div className="between wraprow" role="note">
            <span>
              <Pill tone="warn">SIMULATED</Pill> Guided flow and lab use synthetic data. No account, wallet, signing or network writes.
            </span>
            <span className="flex">
              <Button size="s" onClick={() => setRun(run + 1)}>
                Reset preview
              </Button>
              <Link className="btn s" href="/">
                Exit preview
              </Link>
            </span>
          </div>
        </Card>
      </div>
      <nav className="preview-tabs" aria-label="Preview sections">
        {VIEWS.map(([id, label]) => (
          <button key={id} type="button" aria-pressed={view === id} onClick={() => { window.history.replaceState(window.history.state, "", `#${id}`); setView(id); }}>
            {label}
          </button>
        ))}
      </nav>
      {/* Panels stay mounted so switching keeps each one's progress. */}
      <div key={run}>
        <div id="guided" hidden={view !== "guided"}>
          <GuidedJourney />
        </div>
        <div id="recorded" hidden={view !== "recorded"}>
          <HistoricalProofPanel />
        </div>
        <div id="replay" hidden={view !== "replay"}>
          <SettlementReplay scenarios={scenarios} preview />
        </div>
        <div id="lab" hidden={view !== "lab"}>
          <SettlementLab scenarios={scenarios} />
        </div>
      </div>
    </div>
  );
}
