/** First-load curtain: a layered chain network branches out from the Tallyrail mark. Pure CSS/SVG, decorative only. */
import type React from "react";
import { EthMark, StellarMark } from "./home/orbit-art";

type P = [number, number];
/* [name, angle in degrees, radius as a share of the half screen]. Unsupported chains: shown dim, never routed. */
const PASSIVE_L1: [string, number, number][] = [
  ["Solana", -112, 0.7], ["Avalanche", -76, 0.76], ["Sui", -142, 0.78], ["Aptos", -168, 0.86],
  ["NEAR", 162, 0.84], ["Cosmos", 134, 0.76], ["BNB Chain", 104, 0.74], ["Polkadot", 72, 0.76],
];
const L2: [string, number, number][] = [
  ["Linea", -47, 0.86], ["Base", -28, 0.68], ["Arbitrum", -10, 0.83],
  ["Optimism", 12, 0.82], ["Starknet", 31, 0.68], ["zkSync", 49, 0.86],
];
const RING = [0, 60, 120, 180, 240, 300];

const delay = (s: number) => ({ animationDelay: `${s.toFixed(2)}s` });
/* point at `len` from p, heading along angle a */
const step = (p: P, a: number, len: number): P => [Math.round(p[0] + Math.cos(a) * len), Math.round(p[1] + Math.sin(a) * len)];
/* a flowing curve that leaves `from` heading a0 and arrives at `to` heading a1, so branches join without kinks */
const flow = (from: P, a0: number, to: P, a1: number) => {
  const d = Math.hypot(to[0] - from[0], to[1] - from[1]);
  return `M${from}C${step(from, a0, d * 0.45)} ${step(to, a1 + Math.PI, d * 0.4)} ${to}`;
};
const mid = (a: P, b: P, t: number): P => [Math.round(a[0] + (b[0] - a[0]) * t), Math.round(a[1] + (b[1] - a[1]) * t)];

function Edge({ d, at, kind }: { d: string; at: number; kind: string }) {
  return <path className={`pre-edge ${kind}`} pathLength={1} d={d} style={delay(at)} />;
}

/** Twigs sprouting outwards from a chain: two generations, each continuing its parent's curve. */
function Twigs({ from, heading, len, at }: { from: P; heading: number; len: number; at: number }) {
  const first = [-0.7, 0, 0.7].map((s, i) => {
    const a = heading + s;
    return { a, p: step(from, a, len * (i === 1 ? 1.15 : 0.85)) };
  });
  const second = first.flatMap((parent) =>
    [-0.55, 0.55].map((s) => ({ parent, a: parent.a + s, p: step(parent.p, parent.a + s * 0.7, len * 0.62) })),
  );
  return (
    <g>
      {first.map((n, i) => (
        <Edge key={i} d={flow(from, heading, n.p, n.a)} at={at + i * 0.1} kind="twig" />
      ))}
      {second.map((n, i) => (
        <Edge key={i} d={flow(n.parent.p, n.parent.a, n.p, n.a)} at={at + 0.8 + i * 0.06} kind="twig" />
      ))}
      <g className="pre-pop" style={delay(at + 0.8)}>
        {first.map((n, i) => (
          <circle key={i} className="pre-block" cx={n.p[0]} cy={n.p[1]} r="5" />
        ))}
      </g>
      <g className="pre-fade" style={delay(at + 1.5)}>
        {second.map((n, i) => (
          <circle key={i} className="pre-leaf" cx={n.p[0]} cy={n.p[1]} r="3.5" />
        ))}
      </g>
    </g>
  );
}

function Network({ w, h, turn, className }: { w: number; h: number; turn: number; className: string }) {
  const c: P = [w / 2, h / 2];
  const at = (deg: number, r: number): P => {
    const a = ((deg + turn) * Math.PI) / 180;
    return [Math.round(c[0] + Math.cos(a) * r * (w / 2) * (turn ? 0.86 : 1)), Math.round(c[1] + Math.sin(a) * r * (h / 2) * (turn ? 0.9 : 0.93))];
  };
  const ringR = 86;
  const ring = RING.map((d): P => {
    const a = ((d + turn) * Math.PI) / 180;
    return [Math.round(c[0] + Math.cos(a) * ringR), Math.round(c[1] + Math.sin(a) * ringR)];
  });
  const near = (p: P) => ring.reduce((best, q) => (Math.hypot(q[0] - p[0], q[1] - p[1]) < Math.hypot(best[0] - p[0], best[1] - p[1]) ? q : best));
  const stellar = at(180, 0.42);
  const sepolia = at(0, 0.42);
  const twigLen = Math.min(w, h) * 0.09;
  const angle = (from: P, to: P) => Math.atan2(to[1] - from[1], to[0] - from[0]);
  const chains = [
    ...PASSIVE_L1.map(([name, deg, r], i) => ({ name, p: at(deg, r), from: near(at(deg, r)), layer: "l1", at: 0.7 + i * 0.09 })),
    ...L2.map(([name, deg, r], i) => ({ name, p: at(deg, r), from: sepolia, layer: "l2", at: 0.85 + i * 0.11 })),
  ];

  const reach = Math.max(w, h) * 0.75;
  /* exit direction for one branch; CSS applies it when the curtain lifts */
  const exitTo = (dx: number, dy: number, i = 0) =>
    ({ "--dx": `${Math.round(dx)}px`, "--dy": `${Math.round(dy)}px`, "--i": i }) as React.CSSProperties;

  return (
    <svg className={className} viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="xMidYMid slice">
      {chains.map((n, index) => {
        const out = angle(c, n.p);
        /* trunks leave their parent radially and arrive radially, so the twigs carry on the same line */
        const leave = n.layer === "l1" ? angle(c, n.from) : (angle(n.from, n.p) + angle(c, n.from)) / (Math.abs(angle(n.from, n.p) - angle(c, n.from)) > Math.PI ? 1 : 2);
        return (
          <g key={n.name} className="pre-passive" style={exitTo(Math.cos(out) * reach, Math.sin(out) * reach, index)}>
            <Edge d={flow(n.from, leave, n.p, out)} at={n.at} kind={n.layer} />
            <Twigs from={n.p} heading={out} len={twigLen} at={n.at + 1.3} />
            <g className="pre-fade" style={delay(n.at + 0.9)}>
              {[0.4, 0.62].map((k) => {
                const [x, y] = mid(n.from, n.p, k);
                return <circle key={k} className="pre-leaf" cx={x} cy={y} r="2.5" />;
              })}
            </g>
            <g transform={`translate(${n.p})`}>
              <g className="pre-pop" style={delay(n.at + 1.15)}>
                <circle className="pre-node" r={n.layer === "l1" ? 16 : 13} />
                <text className="pre-name" y={n.layer === "l1" ? 36 : 32}>{n.name}</text>
              </g>
            </g>
          </g>
        );
      })}

      <g className="pre-core" style={{ transformOrigin: `${c[0]}px ${c[1]}px` }}>
      {ring.map((p, i) => (
        <Edge key={i} d={`M${p}A${ringR} ${ringR} 0 0 1 ${ring[(i + 1) % 6]}`} at={i * 0.14} kind="l0" />
      ))}
      </g>
      <Edge d={`M${near(stellar)}L${stellar}`} at={0.7} kind="l1 live" />
      <Edge d={`M${near(sepolia)}L${sepolia}`} at={0.7} kind="l1 live" />
      {ring.map((p, i) => (
        <g key={i} transform={`translate(${p})`}>
          <circle className="pre-node l0 pre-pop" style={delay(i * 0.14)} r="8" />
        </g>
      ))}
      <circle className="pre-hub pre-core" style={{ transformOrigin: `${c[0]}px ${c[1]}px` }} cx={c[0]} cy={c[1]} r="50" />

      {/* the two chains Tallyrail settles between, lit and named */}
      {(
        [
          [stellar, "stellar", "Stellar Testnet", <StellarMark key="s" />],
          [sepolia, "eth", "Ethereum Sepolia", <EthMark key="e" />],
        ] as const
      ).map(([p, kind, name, mark]) => (
        <g key={kind} className="pre-side" style={exitTo((p[0] - c[0]) * 3.2, (p[1] - c[1]) * 3.2)}>
        <g className={`pre-main ${kind}`} transform={`translate(${p})`}>
          <g className="pre-pop" style={delay(1.1)}>
            <circle className="pulse" r="38" />
            <circle className="disc" r="38" />
            <svg x="-20" y="-20" width="40" height="40">{mark}</svg>
            <text y="64">{name}</text>
            <text className="tag" y="82">LAYER 1</text>
          </g>
        </g>
        </g>
      ))}

      {/* value crossing: Stellar -> Layer 0 -> Sepolia */}
      {[0, 1, 2].map((i) => (
        <circle key={i} className="pre-packet" r={6 - i} opacity="0">
          <set attributeName="opacity" to={String(1 - i * 0.28)} begin={`${2 + i * 0.12}s`} />
          <set attributeName="opacity" to="0" begin={`${4.2 + i * 0.12}s`} />
          <animateMotion
            dur="2.2s"
            begin={`${2 + i * 0.12}s`}
            fill="freeze"
            calcMode="spline"
            keyPoints="0;1"
            keyTimes="0;1"
            keySplines=".45 0 .55 1"
            path={`M${stellar}L${near(stellar)}A${ringR} ${ringR} 0 0 1 ${near(sepolia)}L${sepolia}`}
          />
        </circle>
      ))}
    </svg>
  );
}

/* Runs inline, before the app bundle, so a slow network still shows progress.
   Counts up in random steps while the network branches, waits at 99 until the page has really loaded,
   then shows 100 and lifts the curtain. */
const PROGRESS = `(function(){
var el=document.querySelector(".preloader");if(!el||el.dataset.run)return;el.dataset.run="1";
// Inside the app the splash is for arriving only: a later full load in the same tab skips it.
var seen=false;try{seen=!!sessionStorage.getItem("orb-splash");sessionStorage.setItem("orb-splash","1")}catch(e){}
if((seen&&location.pathname.indexOf("/app")===0)||location.pathname.indexOf("/verify")===0||location.pathname==="/judge"){el.style.display="none";return}
var skip=function(){el.style.display="none"};addEventListener("keydown",skip,{once:true});el.addEventListener("pointerdown",skip,{once:true});
var num=el.querySelector(".pre-num"),bar=el.querySelector(".pre-bar i"),msg=el.querySelector(".pre-msg");
var MIN=4800,t0=Date.now(),p=0,loaded=false;
function ready(){(document.fonts&&document.fonts.ready?document.fonts.ready:Promise.resolve()).then(function(){loaded=true})}
if(document.readyState==="complete")ready();else addEventListener("load",ready);
function show(){num.textContent=p;bar.style.transform="scaleX("+p/100+")"}
(function tick(){
var age=Date.now()-t0;
if(loaded&&age>=MIN){p=100;show();msg.textContent="Ready";el.classList.add("is-done");
setTimeout(function(){el.style.display="none";el.querySelectorAll("svg").forEach(function(s){s.pauseAnimations&&s.pauseAnimations()})},1600);return}
var goal=Math.min(99,Math.round(99*age/MIN));
if(p<goal)p=Math.min(goal,p+1+Math.floor(Math.random()*7));
show();
if(p>=99&&age>MIN+1200)msg.textContent=navigator.onLine===false?"You are offline. Waiting for the network":"Slow network. Still loading the page";
setTimeout(tick,60+Math.random()*180)
})()})()`;

export function Preloader() {
  return (
    <div className="preloader" aria-hidden="true" suppressHydrationWarning>
      <link rel="preload" as="image" href="/brand/tallyrail-mark.svg" crossOrigin="anonymous" />
      <Network w={1440} h={900} turn={0} className="pre-wide" />
      <Network w={600} h={1100} turn={90} className="pre-tall" />
      <span className="pre-logo" />
      <p className="pre-note">
        Layer 0 · Layer 1 · Layer 2 <span>Tallyrail settles between Stellar Testnet and Ethereum Sepolia. Dimmed chains are not supported.</span>
      </p>
      <div className="pre-count">
        <span className="pre-value">
          <b className="pre-num" suppressHydrationWarning>
            0
          </b>
          %
        </span>
        <span className="pre-bar">
          <i suppressHydrationWarning />
        </span>
        <span className="pre-msg" suppressHydrationWarning>
          Loading · click to skip
        </span>
      </div>
      <noscript>
        <style>{".preloader{display:none}"}</style>
      </noscript>
      <script dangerouslySetInnerHTML={{ __html: PROGRESS }} />
    </div>
  );
}
