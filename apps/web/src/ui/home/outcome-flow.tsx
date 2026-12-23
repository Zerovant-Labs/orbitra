/** Illustration of one payment: send, prove delivery, deposit fails, claim held, reclaim. */
const NODES = [
  { x: 52, y: 36, label: "Send", cls: "" },
  { x: 180, y: 36, label: "Prove delivery", cls: "" },
  { x: 308, y: 36, label: "Deposit fails", cls: "bad-node" },
  { x: 308, y: 122, label: "Claim held", cls: "warn-node" },
  { x: 180, y: 122, label: "Reclaim", cls: "ok-node" },
];
const PATH = "M52 36H308V122H180";

export function OutcomeFlow() {
  return (
    <svg
      className="outcome-flow"
      viewBox="0 0 360 164"
      role="img"
      aria-label="Funds are sent and delivery is proven. If the deposit fails, the claim stays held until the beneficiary reclaims it."
    >
      <path className="of-track" d={PATH} />
      <path className="of-dash" d={PATH} />
      <circle className="of-dot" r="4">
        <animateMotion dur="7.5s" repeatCount="indefinite" path={PATH} />
      </circle>
      {NODES.map((n, i) => (
        <g key={n.label} className={n.cls}>
          <circle className="of-ring" cx={n.x} cy={n.y} r="13" style={{ animationDelay: `${i * 1.5}s` }} />
          <circle className="of-node" cx={n.x} cy={n.y} r="7" />
          <text x={n.x} y={n.y + 30} textAnchor="middle">
            {n.label}
          </text>
        </g>
      ))}
    </svg>
  );
}
