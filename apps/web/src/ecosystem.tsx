"use client";

import { useCallback, useEffect, useId, useRef, useState, type PointerEvent } from "react";
import type { CanonicalRouteEntry, FixtureScenario } from "./docs";

type RailKey = "cctp" | "layerzero" | "axelar";
type NodeId = "policy" | RailKey | "vault" | "recovery";

interface RailTopologyMeta {
  key: RailKey;
  title: string;
  subtitle: string;
  routeId: string;
  providerIds: string;
  precision: string;
  vaultTitle: string;
  vaultDetail: string;
  recoveryTitle: string;
  recoveryDetail: string;
  recoveryEligible: boolean;
  blocker: string;
}

const RAIL_TOPOLOGIES: Record<RailKey, RailTopologyMeta> = {
  cctp: {
    key: "cctp",
    title: "Circle CCTP V2",
    subtitle: "USDC · Domain 27 -> 0",
    routeId: "cctp-stellar-sepolia-usdc-v1",
    providerIds: "Stellar Domain 27 -> Sepolia Domain 0",
    precision: "7 -> 6 decimals (7th-digit dust rejected)",
    vaultTitle: "OrbitraVault + ReferenceDeposit",
    vaultDetail: "Verifies 92B ORB1 hook, executes deposit, preserves claim on fail",
    recoveryTitle: "24h Beneficiary Reclaim",
    recoveryDetail: "Eligible: retry deposit or reclaim 100% net claim on Sepolia",
    recoveryEligible: true,
    blocker: "B01 provenance pending (LOCAL fixture mode)",
  },
  layerzero: {
    key: "layerzero",
    title: "LayerZero OFT V2",
    subtitle: "ORBLZ · EID 40600 -> 40161",
    routeId: "oft-stellar-sepolia-orblz-v1",
    providerIds: "Stellar EID 40600 -> Sepolia EID 40161",
    precision: "7 -> 6 shared decimals (fee capped pre-sign)",
    vaultTitle: "Sepolia OrbitraTestOFT",
    vaultDetail: "Peer-wired OFT credit verified by configured DVN quorum",
    recoveryTitle: "Destination Token Finality",
    recoveryDetail: "Transfer-only rail: delivered tokens credit beneficiary directly",
    recoveryEligible: false,
    blocker: "B02 DVN & executor authority pending (LOCAL)",
  },
  axelar: {
    key: "axelar",
    title: "Axelar ITS",
    subtitle: "ORBAX · stellar-2026-q1-2",
    routeId: "its-stellar-sepolia-orbax-v1",
    providerIds: "stellar-2026-q1-2 -> ethereum-sepolia",
    precision: "6 -> 6 shared decimals",
    vaultTitle: "ITS Hub & TokenManager",
    vaultDetail: "Amplifier verifier quorum + canonical interchain token delta",
    recoveryTitle: "Destination Token Finality",
    recoveryDetail: "Transfer-only rail: no escrowed OrbitraVault recovery slot",
    recoveryEligible: false,
    blocker: "B03 ITS registry & WASM digest pending (LOCAL)",
  },
};

export function usePointerSpotlight() {
  const onPointerMove = useCallback((event: PointerEvent<HTMLElement>) => {
    const el = event.currentTarget;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const x = Math.round(((event.clientX - rect.left) / rect.width) * 100);
    const y = Math.round(((event.clientY - rect.top) / rect.height) * 100);
    el.style.setProperty("--orb-mx", `${x}%`);
    el.style.setProperty("--orb-my", `${y}%`);
  }, []);

  const onPointerLeave = useCallback((event: PointerEvent<HTMLElement>) => {
    event.currentTarget.style.removeProperty("--orb-mx");
    event.currentTarget.style.removeProperty("--orb-my");
  }, []);

  return { onPointerMove, onPointerLeave };
}

export function EcosystemTopology({
  mode,
  routes,
}: {
  mode: string;
  routes: readonly CanonicalRouteEntry[];
}) {
  const [selectedRail, setSelectedRail] = useState<RailKey>("cctp");
  const [hoveredNode, setHoveredNode] = useState<NodeId | null>(null);
  const spotlight = usePointerSpotlight();
  const labelId = useId();

    const activeRail: RailKey =
    hoveredNode === "cctp" || hoveredNode === "layerzero" || hoveredNode === "axelar"
      ? hoveredNode
      : selectedRail;
  const baseMeta = RAIL_TOPOLOGIES[activeRail];
  const matchedRoute = routes.find((r) => r.capability.route === baseMeta.routeId);
  const meta: RailTopologyMeta =
    mode === "TESTNET" && activeRail === "cctp"
      ? {
          ...baseMeta,
          blocker: "LIVE_VERIFIED · Stellar CBLCHD... <-> Sepolia 0x1324eE... (L02-L04, L08)",
        }
      : matchedRoute && !matchedRoute.capability.available && mode === "TESTNET"
        ? {
            ...baseMeta,
            blocker: `${matchedRoute.blocker} (${baseMeta.key.toUpperCase()} disabled in manifest)`,
          }
        : baseMeta;

  function nodeRelation(node: NodeId): "active" | "connected" | "dimmed" {
    if (hoveredNode === node || (!hoveredNode && node === selectedRail)) {
      return "active";
    }
    if (node === "policy" || node === "vault") {
      return "connected";
    }
    if (node === "recovery") {
      return meta.recoveryEligible ? "connected" : "dimmed";
    }
    return node === activeRail ? "active" : "dimmed";
  }

  function telemetryHeadline(): string {
    if (hoveredNode === "policy") {
      return "Soroban Policy Contract · Verifies caps, allowlists, nonce & SHA-256 digest before reserve";
    }
    if (hoveredNode === "vault") {
      return `${meta.vaultTitle} · ${meta.vaultDetail}`;
    }
    if (hoveredNode === "recovery") {
      return `${meta.recoveryTitle} · ${meta.recoveryDetail}`;
    }
    return `${meta.title} · ${meta.providerIds}`;
  }

  return (
    <div
      className="orb-eco-stage orb-reactive-card"
      aria-labelledby={labelId}
      onPointerMove={spotlight.onPointerMove}
      onPointerLeave={spotlight.onPointerLeave}
    >
      <div className="orb-eco-header">
        <div className="orb-stack-4">
          <span id={labelId} className="orb-eco-title">
            Interactive Settlement Graph
          </span>
          <span className="orb-muted">Touch any node to trace bounds and neighboring reactions</span>
        </div>
        <span className="orb-chip orb-chip-accent">
          <span className="orb-beacon orb-beacon-accent" aria-hidden="true" />
          <span>{mode} · Fail-closed</span>
        </span>
      </div>

      <div className="orb-eco-rail-tabs" role="tablist" aria-label="Select settlement rail">
        {(["cctp", "layerzero", "axelar"] as const).map((key) => {
          const item = RAIL_TOPOLOGIES[key];
          const isSelected = selectedRail === key;
          return (
            <button
              key={key}
              type="button"
              role="tab"
              aria-selected={isSelected}
              className="orb-eco-tab"
              data-active={isSelected ? "true" : "false"}
              onClick={() => setSelectedRail(key)}
              onMouseEnter={() => setHoveredNode(key)}
              onMouseLeave={() => setHoveredNode(null)}
            >
              {item.title}
            </button>
          );
        })}
      </div>

      <div className="orb-eco-diagram">
        {/* Tier 1: Source Policy Authority */}
        <button
          type="button"
          className="orb-eco-node orb-eco-node-full"
          data-rel={nodeRelation("policy")}
          onMouseEnter={() => setHoveredNode("policy")}
          onMouseLeave={() => setHoveredNode(null)}
          onFocus={() => setHoveredNode("policy")}
          onBlur={() => setHoveredNode(null)}
        >
          <div className="orb-row-wrap" style={{ justifyContent: "space-between", width: "100%" }}>
            <span className="orb-eco-node-tag">1 · Source Authority (stellar:testnet)</span>
            <span className="orb-mono orb-muted">treasury-policy.wasm</span>
          </div>
          <strong>Digest Authorization &amp; Budget Hold</strong>
          <span className="orb-muted">
            Enforces per-intent cap, UTC daily window, and single-use dispatch nonce
          </span>
        </button>

        {/* Animated SVG Connector: Tier 1 -> Tier 2 */}
        <svg className="orb-eco-wires" viewBox="0 0 360 34" aria-hidden="true">
          <path
            d="M180 2 V16 H58 V32"
            className={`orb-eco-wire ${activeRail === "cctp" ? "orb-eco-wire-active" : ""}`}
          />
          <path
            d="M180 2 V32"
            className={`orb-eco-wire ${activeRail === "layerzero" ? "orb-eco-wire-active" : ""}`}
          />
          <path
            d="M180 2 V16 H302 V32"
            className={`orb-eco-wire ${activeRail === "axelar" ? "orb-eco-wire-active" : ""}`}
          />
        </svg>

        {/* Tier 2: Three Messaging / Token Rails */}
        <div className="orb-eco-mid-grid">
          {(["cctp", "layerzero", "axelar"] as const).map((key) => {
            const item = RAIL_TOPOLOGIES[key];
            const rel = nodeRelation(key);
            return (
              <button
                key={key}
                type="button"
                className="orb-eco-node"
                data-rel={rel}
                onClick={() => setSelectedRail(key)}
                onMouseEnter={() => setHoveredNode(key)}
                onMouseLeave={() => setHoveredNode(null)}
                onFocus={() => setHoveredNode(key)}
                onBlur={() => setHoveredNode(null)}
              >
                <span className="orb-eco-node-tag">{key.toUpperCase()}</span>
                <strong>{item.title}</strong>
                <span className="orb-muted">{item.subtitle}</span>
              </button>
            );
          })}
        </div>

        {/* Animated SVG Connector: Tier 2 -> Tier 3 */}
        <svg className="orb-eco-wires" viewBox="0 0 360 34" aria-hidden="true">
          <path
            d="M58 2 V16 H94 V32"
            className={`orb-eco-wire ${activeRail === "cctp" ? "orb-eco-wire-active" : ""}`}
          />
          <path
            d="M180 2 V16 H94 V32"
            className={`orb-eco-wire ${activeRail === "layerzero" ? "orb-eco-wire-active" : ""}`}
          />
          <path
            d="M302 2 V16 H94 V32"
            className={`orb-eco-wire ${activeRail === "axelar" ? "orb-eco-wire-active" : ""}`}
          />
          <path
            d="M94 16 H266 V32"
            className={`orb-eco-wire ${meta.recoveryEligible ? "orb-eco-wire-active" : ""}`}
          />
        </svg>

        {/* Tier 3: Destination Execution & Conditional Recovery */}
        <div className="orb-eco-bottom-grid">
          <button
            type="button"
            className="orb-eco-node"
            data-rel={nodeRelation("vault")}
            onMouseEnter={() => setHoveredNode("vault")}
            onMouseLeave={() => setHoveredNode(null)}
            onFocus={() => setHoveredNode("vault")}
            onBlur={() => setHoveredNode(null)}
          >
            <span className="orb-eco-node-tag">3 · Destination (eip155:11155111)</span>
            <strong>{meta.vaultTitle}</strong>
            <span className="orb-muted">{meta.vaultDetail}</span>
          </button>

          <button
            type="button"
            className="orb-eco-node"
            data-rel={nodeRelation("recovery")}
            onMouseEnter={() => setHoveredNode("recovery")}
            onMouseLeave={() => setHoveredNode(null)}
            onFocus={() => setHoveredNode("recovery")}
            onBlur={() => setHoveredNode(null)}
          >
            <span className="orb-eco-node-tag">
              4 · {meta.recoveryEligible ? "Escrow Safety" : "Transfer Guarantee"}
            </span>
            <strong>{meta.recoveryTitle}</strong>
            <span className="orb-muted">{meta.recoveryDetail}</span>
          </button>
        </div>
      </div>

      {/* Synchronized Live Telemetry Readout */}
      <div className="orb-eco-telemetry" role="status" aria-live="polite">
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <span className="orb-code-id">{meta.routeId}</span>
          <span className="orb-muted">{matchedRoute?.capability.actions.join(" + ")}</span>
        </div>
        <p className="orb-eco-telemetry-line">{telemetryHeadline()}</p>
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <span className="orb-muted">{meta.precision}</span>
          <span className="orb-muted">{meta.blocker}</span>
        </div>
      </div>
    </div>
  );
}

interface ChoreographyStage {
  id: string;
  anchor: string;
  stepNo: string;
  label: string;
  boundary: string;
  machine: string;
  ledgerMove: string;
  safeguard: string;
}

const CHOREOGRAPHY_STAGES: readonly ChoreographyStage[] = [
  {
    id: "authorize",
    anchor: "#stage-authorize",
    stepNo: "01",
    label: "Authorize",
    boundary: "Stellar Testnet · treasury-policy.wasm",
    machine: "DRAFT -> AWAITING_APPROVAL -> AUTHORIZED",
    ledgerMove: "No debit or hold; policy caps evaluated off-chain then verified on-chain",
    safeguard: "Admins sign SHA-256 digest ORBITRA/INTENT/1 with strict expiry; agents cannot self-approve",
  },
  {
    id: "send",
    anchor: "#stage-send",
    stepNo: "02",
    label: "Send",
    boundary: "API Lease + Stellar Dispatch",
    machine: "RESERVED -> PREPARED -> SUBMITTED / SUBMISSION_UNKNOWN",
    ledgerMove: "free -> held (gross reserve) -> transit (after dispatch tx)",
    safeguard: "Broadcast lease freezes interrupted attempts into SUBMISSION_UNKNOWN to block duplicate burns",
  },
  {
    id: "receive",
    anchor: "#stage-receive",
    stepNo: "03",
    label: "Receive",
    boundary: "Provider Quorum -> Sepolia Destination",
    machine: "FINALIZED -> PENDING -> DELIVERED -> RECEIVED",
    ledgerMove: "transit -> fees (actualFee) + destination credit delta",
    safeguard: "Conflicting observer vs chain deltas trip RECONCILIATION_REQUIRED and halt further spends",
  },
  {
    id: "deposit",
    anchor: "#stage-deposit",
    stepNo: "04",
    label: "Deposit",
    boundary: "Ethereum Sepolia · OrbitraVault.sol",
    machine: "ACTION_PENDING -> COMPLETED (or ACTION_FAILED)",
    ledgerMove: "claim -> deposit (on success) or preserved in claim (on revert)",
    safeguard: "Vault verifies 92B ORB1 payload before forwarding to ReferenceDeposit.deposit",
  },
  {
    id: "resolve",
    anchor: "#stage-resolve",
    stepNo: "05",
    label: "Resolve",
    boundary: "Beneficiary Wallet · OrbitraVault.sol",
    machine: "RECOVERABLE -> RETRY_PENDING -> COMPLETED / RECLAIMED",
    ledgerMove: "claim -> beneficiary (100% of funded net amount after 24h or cap failure)",
    safeguard: "Only the named beneficiary wallet can retry or reclaim; original bridge stays immutable",
  },
];

export function LifecycleChoreography() {
  const [activeIndex, setActiveIndex] = useState(0);
  const stage = CHOREOGRAPHY_STAGES[activeIndex];

  return (
    <section className="orb-panel orb-reactive-card" aria-label="Interactive settlement choreography">
      <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
        <div className="orb-stack-4">
          <span className="orb-eco-title">Synchronized Lifecycle Map</span>
          <span className="orb-muted">
            Select a transfer stage to inspect its authorization boundary and accounting movement.
          </span>
        </div>
        <span className="orb-chip orb-chip-accent">
          <span className="orb-beacon orb-beacon-accent" aria-hidden="true" />
          <span>Stage {stage.stepNo} of 05</span>
        </span>
      </div>

      <div className="orb-step-rail" role="tablist" aria-label="Transfer stages switcher">
        {CHOREOGRAPHY_STAGES.map((item, idx) => {
          const isCurrent = idx === activeIndex;
          const isPast = idx < activeIndex;
          return (
            <button
              key={item.id}
              type="button"
              role="tab"
              aria-selected={isCurrent}
              className="orb-step-pill"
              data-state={isCurrent ? "active" : isPast ? "done" : "idle"}
              onClick={() => setActiveIndex(idx)}
              onMouseEnter={() => setActiveIndex(idx)}
            >
              <span className="orb-mono">{item.stepNo}</span>
              <span>{item.label}</span>
            </button>
          );
        })}
      </div>

      <div className="orb-choreo-detail" role="status" aria-live="polite">
        <div className="orb-choreo-cell">
          <span className="orb-eco-node-tag">Boundary</span>
          <strong>{stage.boundary}</strong>
        </div>
        <div className="orb-choreo-cell">
          <span className="orb-eco-node-tag">State Transition</span>
          <span className="orb-code-id">{stage.machine}</span>
        </div>
        <div className="orb-choreo-cell">
          <span className="orb-eco-node-tag">Ledger Accounting</span>
          <span>{stage.ledgerMove}</span>
        </div>
        <div className="orb-choreo-cell">
          <span className="orb-eco-node-tag">Safety Guardrail</span>
          <span>{stage.safeguard}</span>
        </div>
      </div>
    </section>
  );
}

interface ReplayStepView {
  state: string;
  chain: string;
  nodeIndex: 0 | 1 | 2 | 3;
  note: string;
  buckets: {
    held: number;
    transit: number;
    fees: number;
    claim: number;
    deposit: number;
    beneficiary: number;
  };
}

function deriveReplaySteps(scenarioId: "success" | "recoverable" | "reclaimed"): ReplayStepView[] {
  const isRecovery = scenarioId !== "success";
  return [
    {
      state: "DRAFT",
      chain: "stellar:testnet",
      nodeIndex: 0,
      note: isRecovery
        ? "Intent binds 20,000,000 atomic USDC gross against ReferenceDeposit cap 15,000,000 (on Sepolia)."
        : "Intent binds 10,000,000 atomic USDC gross with ReferenceDeposit destination action.",
      buckets: { held: 0, transit: 0, fees: 0, claim: 0, deposit: 0, beneficiary: 0 },
    },
    {
      state: "RESERVED",
      chain: "stellar:testnet",
      nodeIndex: 0,
      note: "Soroban policy verifies daily limit and holds full gross principal (free -> held).",
      buckets: { held: 100, transit: 0, fees: 0, claim: 0, deposit: 0, beneficiary: 0 },
    },
    {
      state: "FINALIZED",
      chain: "stellar:testnet",
      nodeIndex: 1,
      note: "Stellar TokenMessengerV2 burns USDC with 92-byte ORB1 hook attached (held -> transit).",
      buckets: { held: 0, transit: 100, fees: 0, claim: 0, deposit: 0, beneficiary: 0 },
    },
    {
      state: "RECEIVED",
      chain: "eip155:11155111",
      nodeIndex: 2,
      note: "Circle attestation mints USDC into OrbitraVault.sol; protocol fee accounted separately.",
      buckets: { held: 0, transit: 0, fees: 1, claim: 99, deposit: 0, beneficiary: 0 },
    },
    isRecovery
      ? {
          state: scenarioId === "reclaimed" ? "RECLAIMED" : "RECOVERABLE",
          chain: "eip155:11155111",
          nodeIndex: 3,
          note:
            scenarioId === "reclaimed"
              ? "Deposit rejected on capacity check; after 24h beneficiary reclaimed 1,990,000 USDC."
              : "ReferenceDeposit rejected capacity check; 1,990,000 USDC preserved as RECOVERABLE.",
          buckets:
            scenarioId === "reclaimed"
              ? { held: 0, transit: 0, fees: 1, claim: 0, deposit: 0, beneficiary: 99 }
              : { held: 0, transit: 0, fees: 1, claim: 99, deposit: 0, beneficiary: 0 },
        }
      : {
          state: "COMPLETED",
          chain: "eip155:11155111",
          nodeIndex: 3,
          note: "OrbitraVault executes ReferenceDeposit.deposit; 995,000 USDC settled in full.",
          buckets: { held: 0, transit: 0, fees: 1, claim: 0, deposit: 99, beneficiary: 0 },
        },
  ];
}

export function InteractiveSettlementReplay({
  scenarios,
}: {
  scenarios: readonly FixtureScenario[];
}) {
  const [scenarioId, setScenarioId] = useState<"success" | "reclaimed">("success");
  const [stepIdx, setStepIdx] = useState<number>(0);
  const [playing, setPlaying] = useState(false);
  const timerRef = useRef<number | null>(null);

  const steps = deriveReplaySteps(scenarioId);
  const activeStep = steps[Math.min(stepIdx, steps.length - 1)];
  const scenario =
    scenarios.find((s) => s.id === scenarioId) ?? scenarios[0];

  useEffect(() => {
    if (!playing) {
      if (timerRef.current !== null) {
        window.clearInterval(timerRef.current);
        timerRef.current = null;
      }
      return;
    }
    timerRef.current = window.setInterval(() => {
      setStepIdx((prev) => {
        if (prev + 1 >= steps.length) {
          setPlaying(false);
          return prev;
        }
        return prev + 1;
      });
    }, 1100);
    return () => {
      if (timerRef.current !== null) {
        window.clearInterval(timerRef.current);
        timerRef.current = null;
      }
    };
  }, [playing, steps.length]);

  const nodes = [
    { label: "Stellar Policy", sub: "treasury-policy" },
    { label: "CCTP Attester", sub: "Domain 27 -> 0" },
    { label: "OrbitraVault", sub: "Sepolia Vault" },
    {
      label: scenarioId === "success" ? "ReferenceDeposit" : "Beneficiary Claim",
      sub: scenarioId === "success" ? "Final Deposit" : "100% Recovery",
    },
  ];

  const bucketRows: { label: string; pct: number; tone: string }[] = [
    { label: "Held Reserve", pct: activeStep.buckets.held, tone: "var(--orb-warning)" },
    { label: "Bridge Transit", pct: activeStep.buckets.transit, tone: "var(--orb-accent)" },
    { label: "Provider Fees", pct: activeStep.buckets.fees, tone: "var(--orb-unknown)" },
    { label: "Vault Claim", pct: activeStep.buckets.claim, tone: "var(--orb-warning)" },
    {
      label: scenarioId === "success" ? "Deposited" : "Beneficiary Credit",
      pct: scenarioId === "success" ? activeStep.buckets.deposit : activeStep.buckets.beneficiary,
      tone: "var(--orb-success)",
    },
  ];

  return (
    <section className="orb-panel orb-reactive-card" aria-label="Interactive settlement replay simulator">
      <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
        <div className="orb-stack-4">
          <span className="orb-eco-title">Interactive Settlement Simulation (Local Fixtures)</span>
          <span className="orb-muted">
            Step through atomic state transitions and synchronized double-entry ledger updates.
          </span>
        </div>
        <span className="orb-chip orb-chip-warning">Synthetic fixture · {scenario.intentId}</span>
      </div>

      <div className="orb-row-wrap" role="group" aria-label="Fixture scenario selector">
        <button
          type="button"
          className={scenarioId === "success" ? "orb-btn orb-btn-primary orb-btn-sm" : "orb-btn orb-btn-secondary orb-btn-sm"}
          onClick={() => {
            setPlaying(false);
            setScenarioId("success");
            setStepIdx(0);
          }}
        >
          Completed deposit (995,000 net)
        </button>
        <button
          type="button"
          className={scenarioId === "reclaimed" ? "orb-btn orb-btn-primary orb-btn-sm" : "orb-btn orb-btn-secondary orb-btn-sm"}
          onClick={() => {
            setPlaying(false);
            setScenarioId("reclaimed");
            setStepIdx(0);
          }}
        >
          Recovery claim (1,990,000 net)
        </button>
      </div>

      <div className="orb-replay-pipeline" aria-label="Settlement node progression">
        {nodes.map((node, idx) => {
          const state =
            idx < activeStep.nodeIndex
              ? "done"
              : idx === activeStep.nodeIndex
              ? "active"
              : "idle";
          return (
            <div key={node.label} className="orb-replay-node" data-state={state}>
              <span className="orb-eco-node-tag">Node {idx + 1}</span>
              <strong>{node.label}</strong>
              <span className="orb-muted">{node.sub}</span>
            </div>
          );
        })}
      </div>

      <div className="orb-step-rail" role="group" aria-label="Replay step selector">
        {steps.map((s, idx) => (
          <button
            key={s.state}
            type="button"
            className="orb-step-pill"
            data-state={idx === stepIdx ? "active" : idx < stepIdx ? "done" : "idle"}
            onClick={() => {
              setPlaying(false);
              setStepIdx(idx);
            }}
          >
            <span className="orb-mono">0{idx + 1}</span>
            <span>{s.state}</span>
          </button>
        ))}
      </div>

      <div className="orb-choreo-detail" role="status" aria-live="polite">
        <div className="orb-stack-8">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-accent">{activeStep.state}</span>
            <span className="orb-code-id orb-muted">{activeStep.chain}</span>
          </div>
          <p>{activeStep.note}</p>
        </div>

        <div className="orb-stack-8">
          {bucketRows.map((b) => (
            <div key={b.label} className="orb-ledger-meter">
              <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
                <span className="orb-muted">{b.label}</span>
                <span className="orb-num">{b.pct}%</span>
              </div>
              <div className="orb-ledger-track">
                <div
                  className="orb-ledger-bar-fill"
                  style={{ width: `${b.pct}%`, background: b.tone }}
                />
              </div>
            </div>
          ))}
        </div>
      </div>

      <div className="orb-row-wrap">
        <button
          type="button"
          className="orb-btn orb-btn-secondary orb-btn-sm"
          disabled={stepIdx === 0}
          onClick={() => {
            setPlaying(false);
            setStepIdx((i) => Math.max(0, i - 1));
          }}
        >
          Previous step
        </button>
        <button
          type="button"
          className="orb-btn orb-btn-primary orb-btn-sm"
          disabled={stepIdx >= steps.length - 1}
          onClick={() => {
            setPlaying(false);
            setStepIdx((i) => Math.min(steps.length - 1, i + 1));
          }}
        >
          Next step
        </button>
        <button
          type="button"
          className="orb-btn orb-btn-secondary orb-btn-sm"
          onClick={() => {
            if (stepIdx >= steps.length - 1) {
              setStepIdx(0);
            }
            setPlaying((p) => !p);
          }}
        >
          {playing ? "Pause sequence" : "Play sequence"}
        </button>
        <button
          type="button"
          className="orb-btn orb-btn-secondary orb-btn-sm"
          onClick={() => {
            setPlaying(false);
            setStepIdx(0);
          }}
        >
          Reset
        </button>
      </div>
    </section>
  );
}
