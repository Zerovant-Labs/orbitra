"use client";

import Link from "next/link";
import { useState } from "react";
import type { FixtureScenario } from "../../docs";
import { fmt } from "./format";
import { AlertBox, Button, Card, Icon, Kv, StatusBadge } from "../primitives";

const STATE_NOTE: Record<string, string> = {
  DRAFT: "Intent bound to route, asset, amount and beneficiary.",
  AWAITING_APPROVAL: "Waiting for the exact intent digest to be approved.",
  AUTHORIZED: "Approval consumed against the exact intent digest.",
  RESERVED: "Policy capacity held for the full gross amount.",
  FINALIZED: "Source transaction finalized on Stellar Testnet.",
  PENDING: "Waiting for provider delivery evidence.",
  RECEIVED: "Destination credit observed on Sepolia.",
  ACTION_PENDING: "Destination action submitted to the vault.",
  ACTION_FAILED: "Destination action failed after receipt. The bridge transfer stays final.",
  RECOVERABLE: "Net funds are held as an eligible claim in OrbitraVault.",
  RECLAIMED: "Beneficiary reclaimed the full claim from the vault.",
  COMPLETED: "ReferenceDeposit action completed and verified.",
  DENIED: "Policy denied the intent before any hold or debit.",
};

const SHORT_NAME: Record<string, string> = {
  success: "Completed deposit",
  recoverable: "Action failed / claim preserved",
  reclaimed: "Beneficiary reclaim",
  denial: "Policy denial",
};

const SOURCE_STAGES = new Set(["DRAFT", "AWAITING_APPROVAL", "AUTHORIZED", "RESERVED", "FINALIZED", "DENIED"]);

function chainFor(state: string): string {
  return SOURCE_STAGES.has(state) || state === "PENDING" ? "stellar:testnet" : "eip155:11155111";
}

function ReplayTimeline({ items, upto }: { items: readonly string[]; upto: number }) {
  return (
    <div className="timeline" role="list" aria-label="Replay timeline">
      {items.map((item, i) => {
        const reached = i <= upto;
        const bad = /FAILED|RECOVERABLE|DENIED/.test(item);
        return (
          <div className="event" role="listitem" key={item} aria-current={i === upto ? "step" : undefined}>
            <span className={`event-dot ${!reached ? "pending" : bad ? "warn" : ""}`.trim()}>
              <Icon name={!reached ? "clock" : bad ? "alert" : "check"} size={13} />
            </span>
            <div className="event-body">
              <b style={{ color: reached ? "var(--text)" : "var(--muted)" }}>{item.replaceAll("_", " ")}</b>
              <p>{STATE_NOTE[item] ?? "Evidence checkpoint"} ({chainFor(item)} fixture)</p>
            </div>
            <time>{i === upto ? "Current" : ""}</time>
          </div>
        );
      })}
    </div>
  );
}

export function SettlementReplay({ scenarios }: { scenarios: readonly FixtureScenario[] }) {
  const [id, setId] = useState(scenarios[0]?.id ?? "success");
  const [step, setStep] = useState(() => (scenarios[0]?.milestones.length ?? 1) - 1);
  const s = scenarios.find((x) => x.id === id) ?? scenarios[0];
  if (!s) return null;
  const last = s.milestones.length - 1;
  const p = Math.min(step, last);
  const active = s.milestones[p];
  const receivedAt = s.milestones.indexOf("RECEIVED");
  const credited = receivedAt >= 0 && p >= receivedAt;

  return (
    <div id="replay-content">
      <Card>
        <div className="card-heading">
          <div>
            <h3>Interactive settlement replay</h3>
            <p className="small">Local fixture · deterministic recording, not a new live transaction</p>
          </div>
          <StatusBadge status={active} />
        </div>
        <div className="tabs" role="group" aria-label="Fixture scenario selector">
          {scenarios.map((x) => (
            <button
              key={x.id}
              type="button"
              className="tab"
              aria-pressed={x.id === s.id}
              onClick={() => {
                setId(x.id);
                setStep(0);
              }}
            >
              {SHORT_NAME[x.id] ?? x.label}
            </button>
          ))}
        </div>
        <div className="grid g2" style={{ marginTop: 20 }}>
          <div>
            <ReplayTimeline items={s.milestones} upto={p} />
          </div>
          <div className="stack">
            <Card className="tight">
              <div className="metric-label">Gross source USDC</div>
              <div className="metric">{fmt(s.sourceGross, 7)}</div>
              <hr />
              <Kv label="Actual asset fee">{fmt(s.actualFee, 6)} USDC</Kv>
              <Kv label="Destination credit">{credited ? `${fmt(s.actualCredit, 6)} USDC` : "Not yet observed"}</Kv>
              <Kv label="Claim remaining">
                {active === "RECOVERABLE" ? `${fmt(s.claimRemaining, 6)} USDC` : active === "RECLAIMED" ? "0.000000 USDC" : "-"}
              </Kv>
              <Kv label="Fixture status">
                <StatusBadge status={active} />
              </Kv>
            </Card>
            <AlertBox title="Exact evidence boundary" tone="warn">
              {active === "RECOVERABLE"
                ? "The eligible claim is held on Sepolia. The bridge transfer is final."
                : active === "DENIED"
                  ? "No hold or debit is made when the policy denies an intent."
                  : `Replay moves through recorded local fixture stages. Intent ${s.intentId} is a synthetic fixture ID.`}
            </AlertBox>
          </div>
        </div>
        <div className="between wraprow" style={{ marginTop: 16 }}>
          <span className="small" aria-live="polite">
            Step {p + 1} / {s.milestones.length}
          </span>
          <div className="flex">
            <Button size="s" onClick={() => setStep(0)}>
              Reset
            </Button>
            <Button size="s" variant="primary" disabled={p >= last} onClick={() => setStep(Math.min(last, p + 1))}>
              <Icon name="play" size={14} /> Next stage
            </Button>
            <Link className="btn s" href="/app/transfers">
              Open transfers <Icon name="arrow" />
            </Link>
          </div>
        </div>
      </Card>
    </div>
  );
}
