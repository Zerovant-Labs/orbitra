"use client";

import Link from "next/link";
import { useState } from "react";
import type { FixtureScenario } from "../../docs";
import { Button, Card, Pill } from "../primitives";
import { GuidedJourney } from "./guided";
import { HistoricalProofPanel } from "./proof";
import { SettlementLab, SettlementReplay } from "./replay";

export function QuickPreview({ scenarios }: { scenarios: readonly FixtureScenario[] }) {
  // Remounting by key drops all preview state; nothing is persisted.
  const [run, setRun] = useState(0);
  return (
    <div className="stack">
      <div style={{ position: "sticky", bottom: 12, zIndex: 20 }}>
        <Card className="tight">
          <div className="between wraprow" role="note">
            <span>
              <Pill tone="warn">SIMULATED</Pill> Synthetic data. No account, wallet, signing or network writes.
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
      <div key={run} className="stack">
        <GuidedJourney />
        <HistoricalProofPanel />
        <SettlementReplay scenarios={scenarios} preview />
        <SettlementLab scenarios={scenarios} />
      </div>
    </div>
  );
}
