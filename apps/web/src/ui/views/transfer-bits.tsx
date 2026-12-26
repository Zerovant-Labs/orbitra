"use client";

import Link from "next/link";
import { useEffect, useState, type ReactNode } from "react";
import { quoteSecondsLeft } from "../../session";
import { TIMELINE_LABELS, type ActionGuardResult, type Transition } from "../../client";
import { SCREEN_STATES, type ScreenStateKey } from "../../client";

const ICONS: Record<string, string> = {
  alert: "M12 9v4m0 4h.01M10.3 3.9 2.4 18a2 2 0 0 0 1.7 3h15.8a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z",
  activity: "M22 12h-4l-3 9L9 3l-3 9H2",
  check: "m5 12 5 5 9-10",
  clock: "M12 7v5l3 2m6-2a9 9 0 1 1-18 0 9 9 0 0 1 18 0z",
  arrow: "M5 12h14m-6-6 6 6-6 6",
  plus: "M12 5v14M5 12h14",
  copy: "M8 8h12v12H8zM4 16V4h12",
  folder: "M3 6h6l2 2h10v11H3z",
  checkcircle: "M22 11v1a10 10 0 1 1-6-9m6 1L12 14l-3-3",
};

export function Icon({ name, size = 17 }: { name: string; size?: number }) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={ICONS[name] ?? ICONS.activity} />
    </svg>
  );
}

export function statusTone(s: string): "success" | "error" | "warn" | "info" {
  if (/COMPLETED|RECLAIMED|ACTIVE|VERIFIED|READY|DELIVERED|AUTHORIZED|LINKED|BALANCED/.test(s)) return "success";
  if (/DENIED|FAILED|REVOKED|ERROR|BLOCKED/.test(s)) return "error";
  if (/RECOVERABLE|AWAITING|PENDING|DELAYED|HOLD|SUBMISSION_UNKNOWN/.test(s)) return "warn";
  return "info";
}

export function Pill({ label, tone = "info" }: { label: string; tone?: string }) {
  return (
    <span className={`pill ${tone}`}>
      <i className="dot" aria-hidden="true" />
      {label}
    </span>
  );
}

export function Badge({ status }: { status: string }) {
  return <Pill label={status.replaceAll("_", " ")} tone={statusTone(status)} />;
}

export function Card({
  className = "",
  children,
  labelledBy,
}: {
  className?: string;
  children: ReactNode;
  labelledBy?: string;
}) {
  return (
    <section className={`card ${className}`.trim()} aria-labelledby={labelledBy}>
      {children}
    </section>
  );
}

export function CardHead({ title, id, desc, action }: { title: string; id?: string; desc?: string; action?: ReactNode }) {
  return (
    <div className="card-heading">
      {desc ? (
        <div>
          <h3 id={id}>{title}</h3>
          <p className="small">{desc}</p>
        </div>
      ) : (
        <h3 id={id}>{title}</h3>
      )}
      {action}
    </div>
  );
}

export function Kv({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="kv">
      <span>{label}</span>
      <span>{children}</span>
    </div>
  );
}

export function Field({
  label,
  htmlFor,
  help,
  full,
  children,
}: {
  label: string;
  htmlFor: string;
  help?: string;
  full?: boolean;
  children: ReactNode;
}) {
  return (
    <div className={`field ${full ? "full" : ""}`.trim()}>
      <label htmlFor={htmlFor}>{label}</label>
      {children}
      {help ? <span className="help">{help}</span> : null}
    </div>
  );
}

export function AlertBox({
  title,
  desc,
  tone = "",
  role = "status",
}: {
  title: string;
  desc?: ReactNode;
  tone?: "" | "success" | "warn" | "error";
  role?: "status" | "alert";
}) {
  const ic = tone === "success" ? "checkcircle" : tone === "warn" || tone === "error" ? "alert" : "activity";
  return (
    <div className={`alert ${tone}`.trim()} role={role}>
      <Icon name={ic} size={19} />
      <div>
        <b>{title}</b>
        {desc ? <p>{desc}</p> : null}
      </div>
    </div>
  );
}

/** Guard notice: same condition and text as the legacy GuardedActionNotice. */
export function GuardNotice({ guardResult }: { guardResult: ActionGuardResult }) {
  if (guardResult.allowed) return null;
  return <AlertBox title={guardResult.reason} desc={guardResult.nextStep} tone="warn" />;
}

export function FeedbackBanner({ stateKey, nextStep }: { stateKey: ScreenStateKey; nextStep?: string }) {
  const tone =
    stateKey === "error" || stateKey === "forbidden" || stateKey === "rejected"
      ? "error"
      : stateKey === "stale" || stateKey === "partial" || stateKey === "expired" || stateKey === "network" || stateKey === "unknown"
      ? "warn"
      : "";
  return (
    <AlertBox
      title={SCREEN_STATES[stateKey]}
      desc={nextStep}
      tone={tone}
      role={stateKey === "error" || stateKey === "forbidden" ? "alert" : "status"}
    />
  );
}

export function Empty({ title, desc, action }: { title: string; desc: string; action?: ReactNode }) {
  return (
    <div className="empty">
      <div className="iconbox">
        <Icon name="folder" size={23} />
      </div>
      <h3>{title}</h3>
      <p>{desc}</p>
      {action}
    </div>
  );
}

function inferChain(machine: Transition["machine"], stateText: string): string {
  if (
    machine === "receipt" ||
    machine === "action" ||
    machine === "recovery" ||
    ["DELIVERED", "RECEIVED", "ACTION_PENDING", "ACTION_FAILED", "RECOVERABLE", "RETRY_PENDING", "COMPLETED", "RECLAIMED"].includes(stateText)
  ) {
    return "eip155:11155111";
  }
  return "stellar:testnet";
}

/** Reference-styled evidence timeline; same data and accessible names as EvidenceTimeline. */
export function RefTimeline({ transitions, mode }: { transitions: readonly Transition[]; mode: "LOCAL" | "TESTNET" }) {
  if (transitions.length === 0) return <p className="small">{SCREEN_STATES.empty}</p>;
  return (
    <ol className="timeline" aria-label="Evidence timeline" style={{ listStyle: "none", margin: 0, padding: 0 }}>
      {transitions.map((item) => {
        const label = TIMELINE_LABELS[item.next] ?? item.next;
        const chain = inferChain(item.machine, item.next);
        const warn = /FAILED|RECOVERABLE|DENIED/.test(item.next);
        return (
          <li
            key={`${item.id}-${item.revision}`}
            className="event"
            aria-label={`${label} (${item.next}), ${item.observedAt}, ${chain}`}
          >
            <span className={`event-dot ${warn ? "warn" : ""}`.trim()}>
              <Icon name={warn ? "alert" : "check"} size={13} />
            </span>
            <div className="event-body">
              <b>{label}</b>
              <p>
                {item.machine} · rev {item.revision} · Chain: <code>{chain}</code> · Actor: {item.actor}
              </p>
              <p>Evidence: <code>{item.evidenceId}</code></p>
              <p>
                {mode === "LOCAL"
                  ? "Local fixture evidence · External explorer proof link omitted until testnet verification."
                  : "Recorded by the Tallyrail service. Compare the evidence hash with the chain before relying on it."}
              </p>
            </div>
            <time>{item.observedAt}</time>
          </li>
        );
      })}
    </ol>
  );
}

export function BackLink({ href, label }: { href: string; label: string }) {
  return (
    <Link href={href} className="btn">
      {label}
    </Link>
  );
}

/** Dispatch needs an unexpired quote, so both signers see the time left. */
export function QuoteClock({ expiresAt }: { expiresAt: string | undefined }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, []);
  const left = quoteSecondsLeft(expiresAt, now);
  if (left === null) {
    return <AlertBox title="Quote time unknown" desc="Dispatch must happen within 120 seconds of the quote." />;
  }
  return left > 0 ? (
    <AlertBox title={`Quote expires in ${left} s`} desc="Complete approval and dispatch before it expires." />
  ) : (
    <AlertBox title="Quote expired" desc="Dispatch will be refused. Cancel this intent and create a new one with a fresh quote." tone="warn" />
  );
}
