import Link from "next/link";
import { Icon } from "./icon";

// Order and branch names follow planning/financial/settlement-state-machine.md.
const STEPS: readonly { phase: string; icon: string; title: string; text: string; branch?: string }[] = [
  { phase: "authorize", icon: "shield", title: "Intent", text: "Exact payment checked against policy.", branch: "Or denied" },
  { phase: "authorize", icon: "lock", title: "Approval", text: "Approvers sign that exact digest." },
  { phase: "authorize", icon: "checkcircle", title: "Reservation", text: "The contract holds the budget." },
  { phase: "move", icon: "arrow", title: "Source submission", text: "Operator signs and sends.", branch: "Unknown until observed" },
  { phase: "move", icon: "transfer", title: "Delivery", text: "Provider delivers the message.", branch: "May be delayed" },
  { phase: "move", icon: "checkcircle", title: "Receipt", text: "Actual token credit is matched." },
  { phase: "settle", icon: "recovery", title: "Action", text: "The reference deposit runs.", branch: "Fails: recoverable, then retry or reclaim" },
  { phase: "settle", icon: "checkcircle", title: "Completed", text: "Only with final proof." },
];

export function FlowSteps() {
  return (
    <>
      <ol className="lifecycle">
        {STEPS.map((s, i) => (
          <li key={s.title} className={`lc-step lc-${s.phase}`} style={{ "--i": i } as React.CSSProperties}>
            {i < STEPS.length - 1 ? (
              <svg className="lc-link" aria-hidden="true">
                <line x1="0" y1="0" x2="100%" y2="100%" />
              </svg>
            ) : null}
            <span className="lc-node">
              <svg viewBox="0 0 44 44" aria-hidden="true">
                <circle cx="22" cy="22" r="20" />
              </svg>
              <Icon name={s.icon} size={19} />
            </span>
            <div>
              <h3>{s.title}</h3>
              <p>{s.text}</p>
              {s.branch ? <span className="lc-branch">{s.branch}</span> : null}
            </div>
          </li>
        ))}
      </ol>
      <Link href="/how-it-works" className="textlink">
        Explore the lifecycle <Icon name="arrow" />
      </Link>
    </>
  );
}
