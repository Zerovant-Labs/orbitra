/** Decorative tiered network: Layer 1 -> Layer 0 rails -> Layer 1 -> unsupported Layer 2 branches. No data is encoded here. */
export const RAIL_X = [110, 270, 430];
const SOURCE_Y = 80;
const RAIL_Y = 230;
const DEST_Y = 380;
const L2_Y = 500;

const route = (x: number) =>
  `M270 ${SOURCE_Y} C270 160 ${x} 150 ${x} ${RAIL_Y} C${x} 310 270 300 270 ${DEST_Y}`;
const branch = (x: number) => `M270 ${DEST_Y} C270 440 ${x} 420 ${x} ${L2_Y}`;

const STAR = "M0 -12Q2 -2 12 0Q2 2 0 12Q-2 2 -12 0Q-2 -2 0 -12Z";
/* Stellar is a constellation: [x offset, y offset, star size]. The middle star sits under the policy tile. */
const SKY: [number, number, number][] = [
  [-242, 6, 0.55], [-196, -13, 1], [-150, 11, 0.6], [-104, -5, 0.85], [-54, 15, 0.5], [0, 0, 1],
  [54, -15, 0.5], [102, 9, 0.9], [148, -11, 0.55], [196, 12, 1.05], [242, -6, 0.6],
];
const DUST = [[-222, -20], [-170, 22], [-126, -19], [-80, 20], [-34, -18], [76, 19], [124, -22], [172, -20], [222, 22]];
/* Ethereum is a drift of faceted crystals, the shape of its own mark. */
const FACETS: [string, number][] = [
  ["M0 -18L-12 0L0 -5Z", 0.35],
  ["M0 -18L12 0L0 -5Z", 0.8],
  ["M-12 0L0 7V-5Z", 0.55],
  ["M12 0L0 7V-5Z", 1],
  ["M-12 4L0 18V11Z", 0.4],
  ["M12 4L0 18V11Z", 0.7],
];

function Crystal({ x, y, size }: { x: number; y: number; size: number }) {
  return (
    <g transform={`translate(${x} ${y}) scale(${size})`}>
      {FACETS.map(([d, o]) => (
        <path key={d} d={d} fillOpacity={o} />
      ))}
    </g>
  );
}

function Constellation() {
  const d = `M${SKY.map(([x, y]) => `${x} ${y}`).join("L")}`;
  return (
    <g className="ledger stellar" transform={`translate(270 ${SOURCE_Y})`}>
      <path className="thread" d={d} />
      {[0, 1].map((half) => (
        <g key={half} className={half ? "glint late" : "glint"}>
          {SKY.filter((_, i) => i % 2 === half).map(([x, y, size]) => (
            <g key={x} className="star" transform={`translate(${x} ${y}) scale(${size})`}>
              <circle className="halo" r="15" />
              <path d={STAR} />
            </g>
          ))}
          {DUST.filter((_, i) => i % 2 === half).map(([x, y]) => (
            <circle key={x} className="dust" cx={x} cy={y} r="1.4" />
          ))}
        </g>
      ))}
      <circle className="comet" r="3.4">
        <animateMotion dur="6s" repeatCount="indefinite" path={d} />
      </circle>
    </g>
  );
}

function Crystals() {
  const all = [-5, -4, -3, -2, -1, 1, 2, 3, 4, 5];
  return (
    <g className="ledger eth" transform={`translate(270 ${DEST_Y})`}>
      <path className="ribbon" d="M-250 0Q-225 -16 -200 0T-150 0T-100 0T-50 0T0 0T50 0T100 0T150 0T200 0T250 0" />
      <path className="ribbon twin" d="M-250 0Q-225 16 -200 0T-150 0T-100 0T-50 0T0 0T50 0T100 0T150 0T200 0T250 0" />
      {[0, 1].map((half) => (
        <g key={half} className={half ? "drift late" : "drift"}>
          {all.filter((_, i) => i % 2 === half).map((k) => (
            <Crystal key={k} x={k * 48} y={k % 2 ? -5 : 5} size={k % 2 ? 0.95 : 0.65} />
          ))}
        </g>
      ))}
    </g>
  );
}

/** A small satellite cluster for a Layer 2 that Tallyrail does not route to. */
function Cluster({ x }: { x: number }) {
  return (
    <g className="ledger l2" transform={`translate(${x} ${L2_Y})`}>
      <ellipse className="ring" rx="40" ry="11" />
      <Crystal x={0} y={-2} size={0.7} />
      <Crystal x={-28} y={3} size={0.4} />
      <Crystal x={28} y={3} size={0.4} />
    </g>
  );
}

/* One payment, four stages, on an 8s loop: send, verify, credit, record. */
const LOOP = "8s";
const STAGES = ["Send on Stellar", "Verify message", "Credit on Sepolia", "Record evidence"];
/* Signer nodes around the active rail: they light one after another during "verify". */
const SIGNERS: [number, number][] = [[-52, -22], [-60, 14], [52, -22], [60, 14]];
const INDEX_X = 514;
const INDEX_Y = 290;

/** Visible only between two points of the loop. */
function During({ from, to, peak = 1 }: { from: number; to: number; peak?: number }) {
  const keys = from === 0 ? `0;${to};1` : to === 1 ? `0;${from};1` : `0;${from};${to};1`;
  const values = from === 0 ? `${peak};0;0` : to === 1 ? `0;${peak};${peak}` : `0;${peak};0;0`;
  return <animate attributeName="opacity" calcMode="discrete" dur={LOOP} repeatCount="indefinite" keyTimes={keys} values={values} />;
}

function Ripple({ y, at }: { y: number; at: number }) {
  return (
    <circle className="ripple" cx="270" cy={y} r="32" opacity="0">
      <animate attributeName="r" dur={LOOP} repeatCount="indefinite" keyTimes={`0;${at};${at + 0.2};1`} values="32;32;58;58" />
      <animate attributeName="opacity" dur={LOOP} repeatCount="indefinite" keyTimes={`0;${at};${at + 0.02};${at + 0.2};1`} values="0;0;.9;0;0" />
    </circle>
  );
}

function Live({ x, d, token }: { x: number; d: string; token: string }) {
  const observe = `M270 ${SOURCE_Y} C420 ${SOURCE_Y + 20} ${INDEX_X} 160 ${INDEX_X} ${INDEX_Y} C${INDEX_X} 350 420 ${DEST_Y - 10} 270 ${DEST_Y}`;
  return (
    <g className="live">
      <Ripple y={SOURCE_Y} at={0} />
      <Ripple y={DEST_Y} at={0.72} />
      <path className="observe" d={observe} />
      <g transform={`translate(${INDEX_X} ${INDEX_Y})`}>
        <rect className="indexer" x="-9" y="-9" width="18" height="18" rx="4" />
        <circle className="indexer-led" r="3.5" opacity=".25">
          <During from={0.75} to={1} />
        </circle>
        <text className="live-label" textAnchor="middle" y="23">Indexer</text>
      </g>
      {[`${SOURCE_Y}`, `${DEST_Y}`].map((y, i) => (
        <circle key={y} className="report" r="3" opacity="0">
          <During from={0.75} to={1} />
          <animateMotion dur={LOOP} repeatCount="indefinite" calcMode="linear" keyTimes="0;.75;1" keyPoints={i ? "1;1;.5" : "0;0;.5"} path={observe} />
        </circle>
      ))}
      {SIGNERS.map(([dx, dy], i) => (
        <g key={i}>
          <path className="signer-link" d={`M${x} 230L${x + dx} ${230 + dy}`} />
          <circle className="signer" cx={x + dx} cy={230 + dy} r="5" />
          <circle className="signer-on" cx={x + dx} cy={230 + dy} r="5" opacity="0">
            <During from={0.27 + i * 0.05} to={0.72} />
          </circle>
        </g>
      ))}
      <g opacity="1">
        <During from={0} to={0.75} />
        {[0.035, 0.018, 0].map((lag) => (
          <g key={lag} className={lag ? "token trail" : "token"} opacity={lag ? 0.35 : 1}>
            <circle r={lag ? 6 : 11} />
            {lag ? null : <text dy="3.8">{token}</text>}
            <animateMotion dur={LOOP} repeatCount="indefinite" calcMode="linear" keyTimes={`0;${lag};${0.25 + lag};${0.5 + lag};${0.73 + lag};1`} keyPoints="0;0;.5;.5;1;1" path={d} />
          </g>
        ))}
      </g>
      {STAGES.map((label, i) => (
        <text key={label} className="live-stage" x="270" y="14" textAnchor="middle" opacity="0">
          <During from={i / 4} to={(i + 1) / 4} />
          {`${i + 1}/4 ${label}`}
        </text>
      ))}
    </g>
  );
}

export function BridgeArt({ token, active }: { token: string; active: number }) {
  return (
    <svg className="bridge-art" viewBox="0 0 540 540" aria-hidden="true" focusable="false">
      <defs>
        <linearGradient id="flowGrad" gradientUnits="userSpaceOnUse" x1="270" y1={SOURCE_Y} x2="270" y2={DEST_Y}>
          <stop offset="0" stopColor="var(--stellar)" />
          <stop offset=".5" stopColor="#878790" />
          <stop offset="1" stopColor="var(--eth)" />
        </linearGradient>
      </defs>
      {RAIL_X.map((x, i) => (
        <path key={x} className={i === active ? "rail-path on" : "rail-path"} d={route(x)} />
      ))}
      {RAIL_X.map((x) => (
        <path key={x} className="branch" d={branch(x)} />
      ))}
      <Constellation />
      <Crystals />
      {RAIL_X.map((x) => (
        <Cluster key={x} x={x} />
      ))}
      <path className="back" d={`M270 ${DEST_Y} L472 ${DEST_Y}`} />
      <Live x={RAIL_X[active]} d={route(RAIL_X[active])} token={token} />
    </svg>
  );
}
