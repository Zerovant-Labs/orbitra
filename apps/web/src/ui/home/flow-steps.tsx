import Link from "next/link";
import { Icon } from "./icon";

// Order and branch names follow planning/financial/settlement-state-machine.md.
type Tone = "main" | "deny" | "wait" | "recover" | "reclaim";
const COMMITS: readonly { tone: Tone; lane: 0 | 1 | 2; branch: string; title: string; text: string }[] = [
  { tone: "main", lane: 0, branch: "main", title: "Intent", text: "Exact payment checked against policy." },
  { tone: "deny", lane: 1, branch: "denied", title: "Denied", text: "Outside policy. Nothing is signed or sent." },
  { tone: "main", lane: 0, branch: "main", title: "Approval", text: "Approvers sign that exact digest." },
  { tone: "main", lane: 0, branch: "main", title: "Reservation", text: "The contract holds the budget." },
  { tone: "main", lane: 0, branch: "main", title: "Source submission", text: "Operator signs and sends." },
  { tone: "wait", lane: 1, branch: "unknown", title: "Submission unknown", text: "Held until observed. Never resent." },
  { tone: "main", lane: 0, branch: "main", title: "Delivery", text: "Provider delivers the message." },
  { tone: "wait", lane: 1, branch: "delayed", title: "Delayed", text: "Still pending, not counted as arrived." },
  { tone: "main", lane: 0, branch: "main", title: "Receipt", text: "Actual token credit is matched." },
  { tone: "main", lane: 0, branch: "main", title: "Action", text: "The reference deposit runs." },
  { tone: "recover", lane: 1, branch: "recovery", title: "Recoverable", text: "Action failed. Funds stay in the vault claim." },
  { tone: "recover", lane: 1, branch: "recovery", title: "Retry", text: "Beneficiary runs the deposit again." },
  { tone: "reclaim", lane: 2, branch: "reclaim", title: "Reclaim", text: "Or takes the funds back instead." },
  { tone: "main", lane: 0, branch: "main", title: "Completed", text: "Only with final proof." },
];

const ROW = 60;
const x = (lane: number) => 14 + lane * 30;
const y = (row: number) => row * ROW + ROW / 2;
const bend = (fromLane: number, fromRow: number, toLane: number, toRow: number) =>
  `M${x(fromLane)} ${y(fromRow)}C${x(fromLane)} ${y(fromRow) + 34} ${x(toLane)} ${y(toRow) - 34} ${x(toLane)} ${y(toRow)}`;

const EDGES: readonly [Tone, string][] = [
  ["main", `M${x(0)} ${y(0)}V${y(13)}`],
  ["deny", bend(0, 0, 1, 1)],
  ["wait", bend(0, 4, 1, 5) + bend(1, 5, 0, 6)],
  ["wait", bend(0, 6, 1, 7) + bend(1, 7, 0, 8)],
  ["recover", `${bend(0, 9, 1, 10)}V${y(12)}${bend(1, 12, 0, 13)}`],
  ["reclaim", `${bend(1, 10, 2, 11)}V${y(12)}`],
];

export function FlowSteps() {
  return (
    <>
      <div className="gitflow">
        <svg width="88" height={COMMITS.length * ROW} aria-hidden="true">
          {EDGES.map(([tone, d], i) => (
            <path key={i} className={`gf-edge gf-${tone}`} d={d} />
          ))}
          <circle className="gf-pulse" r="4">
            <animateMotion dur="7s" repeatCount="indefinite" path={EDGES[0]![1]} />
          </circle>
          {COMMITS.map((c, i) => (
            <circle key={c.title} className={`gf-node gf-${c.tone}`} cx={x(c.lane)} cy={y(i)} r="7" />
          ))}
        </svg>
        <ol>
          {COMMITS.map((c) => (
            <li key={c.title} className={`gf-${c.tone}`}>
              <h3>{c.title}</h3>
              <p>{c.text}</p>
              <span className="gf-branch">{c.branch}</span>
            </li>
          ))}
        </ol>
      </div>
      <Link href="/how-it-works" className="textlink">
        Explore the lifecycle <Icon name="arrow" />
      </Link>
    </>
  );
}
