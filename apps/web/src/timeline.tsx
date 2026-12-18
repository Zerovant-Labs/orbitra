"use client";

import { SCREEN_STATES, TIMELINE_LABELS, type ScreenStateKey, type Transition } from "./client";

export function StatusChip({
  label,
  tone = "unknown",
}: {
  label: string;
  tone?: "accent" | "success" | "warning" | "error" | "unknown";
}) {
  const icon =
    tone === "success"
      ? "OK"
      : tone === "warning"
      ? "!"
      : tone === "error"
      ? "X"
      : tone === "accent"
      ? "*"
      : "?";

  return (
    <span className={`orb-chip orb-chip-${tone}`}>
      {(tone === "accent" || tone === "success") ? (
        <span className={`orb-beacon orb-beacon-${tone}`} aria-hidden="true" />
      ) : null}
      <span aria-hidden="true" className="orb-mono">[{icon}]</span>
      <span>{label}</span>
    </span>
  );
}

export function statusToneForIntent(status: string): "accent" | "success" | "warning" | "error" | "unknown" {
  switch (status) {
    case "COMPLETED":
    case "AUTHORIZED":
      return "success";
    case "DENIED":
    case "FAILED_SOURCE":
    case "ACTION_FAILED":
    case "RECONCILIATION_REQUIRED":
      return "error";
    case "RECOVERABLE":
    case "DELAYED":
    case "AWAITING_APPROVAL":
    case "RETRY_PENDING":
      return "warning";
    case "SUBMISSION_UNKNOWN":
      return "unknown";
    default:
      return "accent";
  }
}

export function WorkspaceFeedbackBanner({
  stateKey,
  nextStep,
}: {
  stateKey: ScreenStateKey;
  nextStep?: string;
}) {
  const message = SCREEN_STATES[stateKey];
  const alertClass =
    stateKey === "error" || stateKey === "forbidden" || stateKey === "rejected"
      ? "orb-alert orb-alert-error"
      : stateKey === "stale" || stateKey === "partial" || stateKey === "expired" || stateKey === "network"
      ? "orb-alert orb-alert-warning"
      : stateKey === "unknown"
      ? "orb-alert orb-alert-unknown"
      : "orb-alert";

  return (
    <div className={alertClass} role={stateKey === "error" || stateKey === "forbidden" ? "alert" : "status"}>
      <strong>{message}</strong>
      {nextStep ? <p className="orb-muted">{nextStep}</p> : null}
    </div>
  );
}

function inferChainForMachine(machine: Transition["machine"], stateText: string): string {
  if (
    machine === "receipt" ||
    machine === "action" ||
    machine === "recovery" ||
    stateText === "DELIVERED" ||
    stateText === "RECEIVED" ||
    stateText === "ACTION_PENDING" ||
    stateText === "ACTION_FAILED" ||
    stateText === "RECOVERABLE" ||
    stateText === "RETRY_PENDING" ||
    stateText === "COMPLETED" ||
    stateText === "RECLAIMED"
  ) {
    return "eip155:11155111";
  }
  return "stellar:testnet";
}

export function EvidenceTimeline({
  transitions,
  mode = "LOCAL",
}: {
  transitions: readonly Transition[];
  mode?: "LOCAL" | "TESTNET";
}) {
  if (transitions.length === 0) {
    return <p className="orb-muted">{SCREEN_STATES.empty}</p>;
  }

  return (
    <ol className="orb-timeline-list" aria-label="Evidence timeline">
      {transitions.map((item) => {
        const displayLabel = TIMELINE_LABELS[item.next] ?? item.next;
        const chain = inferChainForMachine(item.machine, item.next);
        const accessibleName = `${displayLabel} (${item.next}), ${item.observedAt}, ${chain}`;

        return (
          <li
            key={`${item.id}-${item.revision}`}
            className="orb-panel orb-reactive-card orb-timeline-item"
            aria-label={accessibleName}
          >
            <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
              <div className="orb-row-wrap">
                <StatusChip label={displayLabel} tone={statusToneForIntent(item.next)} />
                <span className="orb-mono orb-muted">{item.machine} · rev {item.revision}</span>
              </div>
              <span className="orb-num orb-muted">{item.observedAt}</span>
            </div>
            <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
              <span className="orb-muted">
                Chain: <code className="orb-mono">{chain}</code> · Actor: {item.actor}
              </span>
              <span className="orb-code-id orb-muted">
                Evidence: {item.evidenceId}
              </span>
            </div>
            <p className="orb-muted">
              {mode === "LOCAL"
                ? "Local fixture evidence · External explorer proof link omitted until testnet verification."
                : "Testnet observation verified."}
            </p>
          </li>
        );
      })}
    </ol>
  );
}
