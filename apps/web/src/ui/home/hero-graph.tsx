"use client";

import { useEffect, useRef, useState } from "react";
import { Icon, Pill } from "./icon";
import { BridgeArt, RAIL_X } from "./bridge-art";
import { EthMark, StellarMark } from "./orbit-art";
import { ROUTE_META } from "./route-meta";

type NodeKey = "source" | "rail" | "destination" | "recovery";
const TAB_INDEXES = [0, 2, 3];
/* our own glyphs for the rails; deliberately not the providers' logos */
const GLYPHS = [
  "M4 12a8 8 0 0 1 13.7-5.6L20 9M20 4v5h-5M20 12a8 8 0 0 1-13.7 5.6L4 15M4 20v-5h5",
  "M12 3 21 8l-9 5-9-5zM3 12.5l9 5 9-5M3 17l9 5 9-5",
  "M12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM12 9.5V4M14.2 13.3l4.8 2.7M9.8 13.3 5 16M12 2.5a1.5 1.5 0 1 0 0 .1M20.3 16.7a1.5 1.5 0 1 0 .1 0M3.7 16.7a1.5 1.5 0 1 0 .1 0",
];
const L2 = ["Base", "Arbitrum", "Optimism"];

export interface HeroGraphProps {
  /** route id -> evidence label from the canonical registry */
  evidence: Record<string, { label: string; tone: string }>;
}

export function HeroGraph({ evidence }: HeroGraphProps) {
  const [rail, setRail] = useState(0);
  const [node, setNode] = useState<NodeKey>("source");
  const r = ROUTE_META[rail];
  const slot = Math.max(0, TAB_INDEXES.indexOf(rail));
  const ev = evidence[r.id] ?? { label: "Unverified", tone: "" };

  const details: Record<NodeKey, string> = {
    source:
      "The Soroban policy binds the exact intent digest, reserves the budget, enforces caps and consumes a single-use nonce.",
    rail: `${r.trust}. Required evidence: ${r.proof}.`,
    destination: r.vault
      ? "OrbitraVault verifies the ORB1 hook and checks the ReferenceDeposit outcome."
      : "Destination credit requires independently observed delivery and token balance delta.",
    recovery: r.vault
      ? "Only the funded net claim can be retried or reclaimed: at once after a capacity rejection, otherwise 24 hours after funding. Source transfer stays final."
      : "This direct-credit route has no vault reclaim path.",
  };

  const pathNode = ({
    k,
    ico,
    title,
    sub,
    mark,
  }: {
    k: NodeKey;
    ico: string;
    title: string;
    sub: string;
    mark?: React.ReactNode;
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
        {mark ?? <Icon name={ico} size={18} />}
      </span>
      <span>
        <b>{title}</b>
        <span className="small">{sub}</span>
      </span>
    </button>
  );

  const node_ = (k: NodeKey, ico: string, title: string, sub: string, mark?: React.ReactNode) =>
    pathNode({ k, ico, title, sub, mark });

  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = root.current;
    if (!el) return;
    const io = new IntersectionObserver(([entry]) => {
      el.toggleAttribute("data-paused", !entry.isIntersecting);
      const svg = el.querySelector<SVGSVGElement>(".bridge-art");
      if (entry.isIntersecting) svg?.unpauseAnimations();
      else svg?.pauseAnimations();
    });
    io.observe(el);
    return () => io.disconnect();
  }, []);

  return (
    <div className="trace" ref={root}>
      <div className="trace-head between">
        <div>
          <h3>Settlement trace</h3>
          <span className="small">Explore the authorization and delivery path</span>
        </div>
      </div>
      <div className="tabs" aria-label="Select settlement rail">
        {TAB_INDEXES.map((i) => (
          <button
            key={i}
            type="button"
            className="tab"
            data-action="rail"
            data-value={i}
            aria-pressed={i === rail}
            onClick={() => setRail(i)}
          >
            {ROUTE_META[i].provider}
          </button>
        ))}
      </div>
      <div className="flowmap">
        <span className="chain-name from">
          <span className="chain-mark stellar"><StellarMark /></span>
          <span>
            <small>Layer 1</small>Stellar Testnet
          </span>
        </span>
        <span className="chain-name mid">
          <span>
            <small>Layer 0</small>Interop rails
          </span>
        </span>
        <span className="chain-name to">
          <span className="chain-mark eth"><EthMark /></span>
          <span>
            <small>Layer 1</small>Ethereum Sepolia
          </span>
        </span>
        <BridgeArt token={r.symbol === "USDC" ? "$" : r.symbol.slice(-2)} active={slot} />
        {TAB_INDEXES.map((i, n) =>
          i === rail ? null : (
            <button
              key={i}
              type="button"
              className="station"
              style={{ left: `${(RAIL_X[n] / 540) * 100}%` }}
              aria-label={`Show ${ROUTE_META[i].provider}`}
              onClick={() => setRail(i)}
            >
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <path d={GLYPHS[n]} />
              </svg>
              <span>{ROUTE_META[i].provider.split(" ")[n === 0 ? 1 : 0]}</span>
            </button>
          ),
        )}
        {L2.map((name, n) => (
          <span key={name} className="l2-name" style={{ left: `${(RAIL_X[n] / 540) * 100}%` }}>
            {name}
          </span>
        ))}
        <span className="l2-note">Layer 2 · not supported</span>
        <div className="spot source">{node_("source", "shield", "Treasury policy", "Digest + budget hold", <StellarMark />)}</div>
        <div className="spot rail" style={{ left: `${(RAIL_X[slot] / 540) * 100}%` }}>{node_("rail", "transfer", r.provider, `${r.symbol} · ${r.ids}`, (
          <svg viewBox="0 0 24 24" fill="none" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" style={{ fill: "none", stroke: "currentColor" }} aria-hidden="true">
            <path d={GLYPHS[slot]} />
          </svg>
        ))}</div>
        <div className="spot destination">
          {node_(
            "destination",
            "checkcircle",
            r.vault ? "OrbitraVault" : "Destination credit",
            r.vault ? "Verified deposit" : "Observed balance",
            <EthMark />,
          )}
        </div>
        <div className="spot recovery">
          {node_(
            "recovery",
            r.vault ? "recovery" : "checkcircle",
            r.vault ? "Retry or reclaim" : "Final delivery",
            r.vault ? "Recipient only · net funds" : "No vault claim",
          )}
        </div>
      </div>
      <div className="graph-detail" aria-live="polite">
        {details[node]}
      </div>
      <div className="trace-foot between">
        <span className="small mono">{r.id}</span>
        <Pill tone={ev.tone}>{ev.label}</Pill>
      </div>
    </div>
  );
}
