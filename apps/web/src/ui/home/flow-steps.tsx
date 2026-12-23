import Link from "next/link";
import { Icon } from "./icon";

// Order and branch names follow planning/financial/settlement-state-machine.md.
export type Tone = "main" | "deny" | "wait" | "recover" | "reclaim" | "hold" | "proof";
/** Line style carries meaning: solid = the path taken, dashed = held or waiting, dotted = ends or observes. */
export type Edge = readonly [tone: Tone, path: string, style?: "dash" | "dot"];
export type Commit = { tone: Tone; lane: 0 | 1 | 2; branch: string; title: string; text: string };
const COMMITS: readonly Commit[] = [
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
export const x = (lane: number) => 14 + lane * 28;
export const y = (row: number) => row * ROW + ROW / 2;
/** A side rail that leaves the main line at `from`, runs down `lane`, and rejoins at `to`. */
export const rail = (lane: number, from: number, to: number) =>
  `${bend(0, from, lane, from + 1)}V${y(to - 1)}${bend(lane, to - 1, 0, to)}`;
export const bend = (fromLane: number, fromRow: number, toLane: number, toRow: number) =>
  `M${x(fromLane)} ${y(fromRow)}C${x(fromLane)} ${y(fromRow) + 34} ${x(toLane)} ${y(toRow) - 34} ${x(toLane)} ${y(toRow)}`;

const EDGES: readonly Edge[] = [
  ["main", `M${x(0)} ${y(0)}V${y(13)}`],
  ["hold", rail(3, 3, 13), "dash"],
  ["proof", rail(4, 4, 13), "dot"],
  ["deny", bend(0, 0, 1, 1), "dot"],
  ["wait", bend(0, 4, 1, 5) + bend(1, 5, 0, 6), "dash"],
  ["wait", bend(0, 6, 1, 7) + bend(1, 7, 0, 8), "dash"],
  ["recover", `${bend(0, 9, 1, 10)}V${y(12)}${bend(1, 12, 0, 13)}`],
  ["reclaim", `${bend(1, 10, 2, 11)}V${y(12)}`, "dash"],
];
/** Rows where the indexer records evidence, drawn as ticks on the dotted rail. */
const PROOF_ROWS = [6, 8, 9, 12];

/** Commit-graph list: the drawing is decorative, the list carries the text. The first edge is the main line. */
export function GitGraph({ commits, edges, proofRows = [] }: { commits: readonly Commit[]; edges: readonly Edge[]; proofRows?: readonly number[] }) {
  return (
    <figure className="gitflow-wrap">
    <div className="gitflow">
      <svg width="140" height={commits.length * ROW} aria-hidden="true">
        {edges.map(([tone, d, style], i) => (
          <path key={i} className={`gf-edge gf-${tone}${style ? ` gf-${style}` : ""}`} d={d} />
        ))}
        {proofRows.map((row) => (
          <circle key={row} className="gf-tick gf-proof" cx={x(4)} cy={y(row)} r="3.5" />
        ))}
        <circle className="gf-pulse" r="4">
          <animateMotion dur="7s" repeatCount="indefinite" path={edges[0]![1]} />
        </circle>
        {commits.map((c, i) => (
          <circle key={c.title} className={`gf-node gf-${c.tone}`} cx={x(c.lane)} cy={y(i)} r="7" />
        ))}
      </svg>
      <ol>
        {commits.map((c) => (
          <li key={c.title} className={`gf-${c.tone}`}>
            <h3>{c.title}</h3>
            <p>{c.text}</p>
            <span className="gf-branch">{c.branch}</span>
          </li>
        ))}
      </ol>
    </div>
    <figcaption className="gf-legend">
      <span><i /> path taken</span>
      <span><i className="dash" /> held or waiting</span>
      <span><i className="fine" /> ends or evidence</span>
    </figcaption>
    </figure>
  );
}

export function FlowSteps() {
  return (
    <>
      <GitGraph commits={COMMITS} edges={EDGES} proofRows={PROOF_ROWS} />
      <Link href="/how-it-works" className="textlink">
        Explore the lifecycle <Icon name="arrow" />
      </Link>
    </>
  );
}
