import Link from "next/link";
import type { ReactNode } from "react";
import { CCTP_VERIFIED_NOTE } from "../../cctp-proof";
import type { CanonicalRouteEntry } from "../../docs";

const ICONS: Record<string, string> = {
  arrow: "M5 12h14m-6-6 6 6-6 6",
  external: "M13 5h6v6m0-6-9 9m7 0v5H5V7h5",
  wallet: "M3 6h17v14H3zM3 6V4h14v2m3 5h-6v5h6",
  shield: "m12 3 8 3v6c0 4-3 7-8 9-5-2-8-5-8-9V6zm-3 9 2 2 4-4",
  transfer: "M3 7h16l-4-4m4 4-4 4M21 17H5l4-4m-4 4 4 4",
  checkcircle: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zm-5-10 3 3 6-6",
  recovery: "M3 12a9 9 0 1 1 9 9M3 5v7h7m2-5v5l3 2",
  ledger: "M4 4h16v16H4zm4 0v16m3-12h6m-6 4h6m-6 4h6",
  audit: "M7 3h10v4H7zm-2 2H3v16h18V5h-2M7 12h10m-10 4h7",
  code: "m9 6-6 6 6 6m6-12 6 6-6 6",
  clock: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zm0-15v5l4 2",
  alert: "M12 3 2 21h20zM12 9v5m0 3v1",
  lock: "M6 11h12v10H6zm2 0V7a4 4 0 0 1 8 0v4",
  copy: "M8 8h12v12H8zM16 8V4H4v12h4",
  refresh: "M21 12a9 9 0 0 1-16 6m-2-6A9 9 0 0 1 19 6m-1-4v5h-5M6 22v-5h5",
  activity: "M2 12h5l3-8 4 16 3-8h5",
  spark: "m12 2 2.7 7.3L22 12l-7.3 2.7L12 22l-2.7-7.3L2 12l7.3-2.7z",
  layers: "m12 3 10 5-10 5L2 8zm-10 9 10 5 10-5M2 16l10 5 10-5",
  folder: "M3 5h7l2 3h9v12H3z",
  play: "m7 4 13 8-13 8z",
  users: "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2m20 0v-2a4 4 0 0 0-3-3.87M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zm8-8a4 4 0 0 1 0 8",
  book: "M4 4h7a3 3 0 0 1 1 2 3 3 0 0 1 1-2h7v15h-7l-1 2-1-2H4zM12 6v15",
};

export type IconName = keyof typeof ICONS;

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
      <path d={ICONS[name] ?? ICONS.spark} />
    </svg>
  );
}

export type Tone = "" | "success" | "error" | "warn" | "info" | "brand";

export function Pill({ children, tone = "" }: { children: ReactNode; tone?: Tone }) {
  return (
    <span className={`pill ${tone}`.trim()}>
      <i className="dot" aria-hidden="true" />
      {children}
    </span>
  );
}

export function Card({
  children,
  className = "",
  ...rest
}: { children: ReactNode; className?: string } & React.HTMLAttributes<HTMLElement>) {
  return (
    <section className={`card ${className}`.trim()} {...rest}>
      {children}
    </section>
  );
}

export function Kv({ label, children }: { label: ReactNode; children: ReactNode }) {
  return (
    <div className="kv">
      <span>{label}</span>
      <span>{children}</span>
    </div>
  );
}

export function AlertBox({
  title,
  children,
  tone = "",
}: {
  title: ReactNode;
  children: ReactNode;
  tone?: "" | "success" | "warn" | "error";
}) {
  return (
    <div className={`alert ${tone}`.trim()} role="status">
      <Icon name={tone === "success" ? "checkcircle" : tone ? "alert" : "activity"} size={19} />
      <div>
        <b>{title}</b>
        <p>{children}</p>
      </div>
    </div>
  );
}

const COIN_LABEL: Record<string, string> = {
  USDC: "$",
  ORBLZ: "LZ",
  ORBAX: "AX",
  STELLAR: "\u2733",
  SEPOLIA: "\u25C7",
  XLM: "\u2733",
};

export function Coin({ symbol }: { symbol: string }) {
  const s = symbol.toUpperCase();
  return <span className={`coin ${s.toLowerCase()}`}>{COIN_LABEL[s] ?? s.slice(0, 2)}</span>;
}

export function Asset({ symbol }: { symbol: string }) {
  return (
    <span className="asset">
      <Coin symbol={symbol} />
      {symbol}
    </span>
  );
}

export function Chain({ name }: { name: string }) {
  return (
    <span className="routebadge">
      <Coin symbol={name} />
      {name}
    </span>
  );
}

export function RouteArrow({ from, to }: { from: string; to: string }) {
  return (
    <span className="flex wraprow" style={{ gap: 8 }}>
      <Chain name={from} />
      <Icon name="arrow" size={15} />
      <Chain name={to} />
    </span>
  );
}

export function DataTable({
  heads,
  rows,
  label,
}: {
  heads: ReactNode[];
  rows: ReactNode[][];
  label: string;
}) {
  return (
    <div className="table-scroll stack-mobile" tabIndex={0} role="region" aria-label={label}>
      <table>
        <thead>
          <tr>
            {heads.map((h, i) => (
              <th key={i} scope="col">
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, i) => (
            <tr key={i}>
              {row.map((cell, j) => (
                <td key={j} data-label={typeof heads[j] === "string" ? (heads[j] as string) : undefined}>{cell}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function Empty({ title, children }: { title: ReactNode; children?: ReactNode }) {
  return (
    <div className="empty">
      <div className="iconbox">
        <Icon name="folder" size={23} />
      </div>
      <h3>{title}</h3>
      {children}
    </div>
  );
}

export function PubSub({
  kicker,
  title,
  desc,
  actions,
  badges,
}: {
  kicker: string;
  title: ReactNode;
  desc: ReactNode;
  actions?: ReactNode;
  badges?: ReactNode;
}) {
  return (
    <div className="hero-sub">
      <div className="wrap">
        <div className="breadcrumb">
          <Link href="/">Home</Link>
          <span> / </span>
          <span>{kicker}</span>
        </div>
        <div className="eyebrow">{kicker}</div>
        {badges ? (
          <div className="flex wraprow" style={{ marginBottom: 14 }}>
            {badges}
          </div>
        ) : null}
        <h1>{title}</h1>
        <p>{desc}</p>
        {actions ? <div className="hero-buttons">{actions}</div> : null}
      </div>
    </div>
  );
}

export function LiveBadge({ mode }: { mode: string }) {
  return mode === "TESTNET" ? (
    <Pill tone="success">Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS</Pill>
  ) : (
    <Pill tone="info">{CCTP_VERIFIED_NOTE}</Pill>
  );
}

export function BtnLink({
  href,
  children,
  primary = false,
}: {
  href: string;
  children: ReactNode;
  primary?: boolean;
}) {
  return (
    <Link href={href} className={`btn ${primary ? "primary" : ""}`.trim()}>
      {children}
    </Link>
  );
}

export function TextLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <Link href={href} className="textlink">
      {children} <Icon name="arrow" size={15} />
    </Link>
  );
}

export function ExtLink({
  href,
  children,
  className = "textlink",
}: {
  href: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <a href={href} target="_blank" rel="noopener noreferrer" className={className}>
      {children} <Icon name="external" size={13} />
    </a>
  );
}

export function Feature({
  icon,
  title,
  desc,
  href,
  label,
}: {
  icon: string;
  title: string;
  desc: string;
  href: string;
  label: string;
}) {
  return (
    <Card className="feature-card">
      <div className="iconbox large">
        <Icon name={icon} size={23} />
      </div>
      <h3>{title}</h3>
      <p>{desc}</p>
      <TextLink href={href}>{label}</TextLink>
    </Card>
  );
}

export function Permissions() {
  const rows = [
    ["Delegated agent", "-", "\u2713", "-", "-"],
    ["Treasury admin", "\u2713", "-", "\u2713", "-"],
    ["Finance operator", "-", "-", "-", "\u2713"],
  ];
  return (
    <DataTable
      label="Role permissions"
      heads={["Role", "Set policy", "Propose", "Approve digest", "Dispatch"]}
      rows={rows.map((row) =>
        row.map((x, i) =>
          i === 0 ? (
            <b key={i}>{x}</b>
          ) : (
            <span key={i} className={x === "\u2713" ? "checkdot" : "crossdot"}>
              {x}
            </span>
          ),
        ),
      )}
    />
  );
}

export function trunc(s: string, n = 8) {
  return s.length > n * 2 + 3 ? `${s.slice(0, n)}\u2026${s.slice(-n)}` : s;
}

/* ---- route view model derived from canonical route data ---- */

export interface RouteView {
  id: string;
  provider: string;
  providerKey: string;
  symbol: string;
  from: string;
  to: string;
  ids: string;
  precision: string;
  op: string;
  recovery: string;
  proof: string;
  trust: string;
  doc: string;
  available: boolean;
  evidence: string;
  reason: string;
}

const PROVIDER_LABEL: Record<string, string> = {
  CCTP_V2: "Circle CCTP V2",
  LZ_OFT_V2: "LayerZero OFT V2",
  AXELAR_ITS: "Axelar ITS",
};
const PROVIDER_DOC: Record<string, string> = {
  CCTP_V2: "/docs/integrations/cctp",
  LZ_OFT_V2: "/docs/integrations/layerzero",
  AXELAR_ITS: "/docs/integrations/axelar",
};

function chainName(network: string) {
  return network.startsWith("stellar") ? "Stellar" : "Sepolia";
}

export function toRouteView(e: CanonicalRouteEntry): RouteView {
  const c = e.capability;
  const symbol = (c.route.match(/-([a-z]+)-v\d+$/)?.[1] ?? "usdc").toUpperCase();
  const withDeposit = c.actions.includes("REFERENCE_DEPOSIT");
  return {
    id: c.route,
    provider: PROVIDER_LABEL[e.provider] ?? e.provider,
    providerKey: e.provider,
    symbol,
    from: chainName(c.source),
    to: chainName(c.destination),
    ids: e.providerIds.replaceAll("->", "\u2192"),
    precision: e.decimals.replaceAll("->", "\u2192"),
    op: withDeposit ? "Transfer + reference deposit" : "Direct credit",
    recovery: withDeposit ? "Beneficiary vault claim" : "None - final delivery",
    proof: e.proofRequirements,
    trust: e.trustModel,
    doc: PROVIDER_DOC[e.provider] ?? "/docs/integrations/overview",
    available: c.available,
    evidence: c.evidence,
    reason: c.reason,
  };
}

export function RouteTable({ rows, badge }: { rows: RouteView[]; badge?: ReactNode }) {
  const live = rows.length > 0 && rows.every((r) => r.available && r.evidence === "LIVE_VERIFIED");
  return (
    <Card className="flush table-card">
      <div className="card-heading">
        <h3>Directed route matrix</h3>
        {badge ??
          (live ? <Pill tone="success">Testnet proof records</Pill> : <Pill tone="warn">Documented specification</Pill>)}
      </div>
      <DataTable
        label="Directed route capabilities"
        heads={["Provider / asset", "Direction", "Operation", "Precision", "Recovery", "Evidence"]}
        rows={rows.map((r) => [
          <div className="flex" key="p">
            <Coin symbol={r.symbol} />
            <div>
              <strong>{r.provider}</strong>
              <span className="small">
                {r.symbol} · {r.ids}
              </span>
            </div>
          </div>,
          <RouteArrow key="d" from={r.from} to={r.to} />,
          r.op,
          r.precision,
          r.recovery,
          <TextLink key="e" href={r.doc}>
            Source
          </TextLink>,
        ])}
      />
    </Card>
  );
}
