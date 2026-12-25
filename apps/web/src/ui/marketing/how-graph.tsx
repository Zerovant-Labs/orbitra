"use client";

import { useState } from "react";
import { Icon, Pill, type RouteView } from "./kit";

type NodeKey = "source" | "rail" | "destination" | "recovery";

export function SettlementGraph({
  rails,
  modeLabel,
}: {
  rails: RouteView[];
  modeLabel: string;
}) {
  const [rail, setRail] = useState(0);
  const [node, setNode] = useState<NodeKey>("source");
  const r = rails[rail];
  if (!r) return null;
  const isCctp = r.op.startsWith("Transfer +");

  const details: Record<NodeKey, string> = {
    source:
      "The Soroban policy binds the exact intent digest, reserves the budget, enforces caps and consumes a single-use nonce.",
    rail: `${r.trust}. Required evidence: ${r.proof}.`,
    destination: isCctp
      ? "OrbitraVault verifies the ORB1 hook and checks the ReferenceDeposit outcome."
      : "Destination credit requires independently observed delivery and token balance delta.",
    recovery: isCctp
      ? "Only the funded net claim can be retried or reclaimed: at once after a capacity rejection, otherwise 24 hours after funding. Source transfer stays final."
      : "This direct-credit route has no vault reclaim path.",
  };

  const pathNode = ({
    k,
    ico,
    title,
    sub,
  }: {
    k: NodeKey;
    ico: string;
    title: string;
    sub: string;
  }) => (
    <button
      type="button"
      className={`path-node ${node === k ? "selected" : ""}`}
      data-action="graph-node"
      data-value={k}
      aria-pressed={node === k}
      onClick={() => setNode(k)}
    >
      <span className="node-icon">
        <Icon name={ico} size={18} />
      </span>
      <span>
        <b>{title}</b>
        <span className="small">{sub}</span>
      </span>
    </button>
  );

  return (
    <div className="graph">
      <div className="graph-head between">
        <div>
          <h3>Settlement trace</h3>
          <span className="small">Explore the authorization and delivery path</span>
        </div>
        <Pill tone="brand">{modeLabel}</Pill>
      </div>
      <div className="tabs" aria-label="Select settlement rail">
        {rails.map((x, i) => (
          <button
            key={x.id}
            type="button"
            className="tab"
            data-action="rail"
            data-value={i}
            aria-pressed={i === rail}
            onClick={() => setRail(i)}
          >
            {x.provider}
          </button>
        ))}
      </div>
      <div className="graph-body">
        {pathNode({ k: "source", ico: "shield", title: "Treasury policy", sub: "Stellar · digest + budget hold" })}
        <div className="node-line" />
        <div className="route-row">
          {pathNode({ k: "rail", ico: "transfer", title: r.provider, sub: `${r.symbol} · ${r.ids}` })}
          <span className="arrow">
            <Icon name="arrow" size={20} />
          </span>
          {pathNode({ k: "destination", ico: "checkcircle", title: isCctp ? "OrbitraVault" : "Destination credit", sub: "Ethereum Sepolia" })}
        </div>
        <div className="node-line" />
        {pathNode({ k: "recovery", ico: isCctp ? "recovery" : "checkcircle", title: isCctp ? "Retry or beneficiary reclaim" : "Final delivery", sub: isCctp ? "Reclaim: at once after a capacity rejection, else 24h" : "No vault claim for direct transfer" })}
      </div>
      <div className="graph-detail" aria-live="polite">
        {details[node]}
      </div>
      <div className="graph-bottom between">
        <span className="small mono">{r.id}</span>
        {r.available && r.evidence === "LIVE_VERIFIED" ? (
          <Pill tone="success">Evidence available</Pill>
        ) : (
          <Pill tone="warn">Documented, no live proof</Pill>
        )}
      </div>
    </div>
  );
}
