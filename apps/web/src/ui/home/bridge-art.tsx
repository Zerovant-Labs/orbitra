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

/** A small satellite cluster for a Layer 2 that Orbitra does not route to. */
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

export function BridgeArt({ token, active }: { token: string; active: number }) {
  return (
    <svg className="bridge-art" viewBox="0 0 540 540" aria-hidden="true" focusable="false">
      <defs>
        <linearGradient id="flowGrad" gradientUnits="userSpaceOnUse" x1="270" y1={SOURCE_Y} x2="270" y2={DEST_Y}>
          <stop offset="0" stopColor="var(--stellar)" />
          <stop offset=".5" stopColor="#e8702f" />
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
      <g className="particles">
        {[0, 1, 2].map((i) => (
          <g key={`${active}-${i}`} className="token">
            <circle r="11" />
            <text dy="3.8">{token}</text>
            <animateMotion dur="4.8s" begin={`${-i * 1.6}s`} repeatCount="indefinite" path={route(RAIL_X[active])} />
          </g>
        ))}
      </g>
    </svg>
  );
}
