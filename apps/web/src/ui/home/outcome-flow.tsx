import { GitGraph, bend, rail, x, y, type Commit, type Edge } from "./flow-steps";

const COMMITS: readonly Commit[] = [
  { tone: "main", lane: 0, branch: "main", title: "Payment sent", text: "Signed and submitted on the source chain." },
  { tone: "main", lane: 0, branch: "main", title: "Delivery proven", text: "The bridge succeeded and funds arrived." },
  { tone: "main", lane: 0, branch: "main", title: "Deposit", text: "The destination action runs." },
  { tone: "deny", lane: 1, branch: "failed", title: "Deposit fails", text: "The bridge can succeed and this can still fail." },
  { tone: "wait", lane: 1, branch: "held", title: "Claim held", text: "Set aside for the rightful recipient." },
  { tone: "recover", lane: 1, branch: "retry", title: "Retried", text: "The deposit runs again." },
  { tone: "reclaim", lane: 2, branch: "reclaim", title: "Reclaimed", text: "Or the recipient takes them on Sepolia." },
  { tone: "main", lane: 0, branch: "main", title: "Completed", text: "Only with final proof." },
];

const EDGES: readonly Edge[] = [
  ["main", `M${x(0)} ${y(0)}V${y(7)}`],
  ["proof", rail(4, 0, 7), "dot"],
  ["hold", rail(3, 1, 7), "dash"],
  ["deny", bend(0, 2, 1, 3), "dot"],
  ["wait", `M${x(1)} ${y(3)}V${y(4)}`, "dash"],
  ["recover", `M${x(1)} ${y(4)}V${y(6)}${bend(1, 6, 0, 7)}`],
  ["reclaim", `${bend(1, 4, 2, 5)}V${y(6)}`, "dash"],
];

export function OutcomeFlow() {
  return <GitGraph commits={COMMITS} edges={EDGES} proofRows={[1, 3, 5]} />;
}
