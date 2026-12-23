import Link from "next/link";
import type { ReactNode } from "react";
import { Icon, Coin, Pill, ChainBadge } from "./icon";
import { ROUTE_META } from "./route-meta";

export function Card({ className = "", children }: { className?: string; children: ReactNode }) {
  return <section className={`card ${className}`.trim()}>{children}</section>;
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
      <Link href={href} className="textlink">
        {label} <Icon name="arrow" size={15} />
      </Link>
    </Card>
  );
}

export function RouteTable({
  evidence,
  testnet,
}: {
  evidence: Record<string, { label: string; tone: string }>;
  testnet: boolean;
}) {
  return (
    <Card className="flush table-card">
      <div className="card-heading">
        <h3>Directed route matrix</h3>
        {testnet ? <Pill tone="success">Testnet proof records</Pill> : null}
      </div>
      <div className="table-scroll" tabIndex={0} role="region" aria-label="Directed route capabilities">
        <table>
          <thead>
            <tr>
              {["Provider / asset", "Direction", "Operation", "Precision", "Recovery", "Evidence"].map((h) => (
                <th key={h} scope="col">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {ROUTE_META.map((r) => {
              const ev = evidence[r.id];
              return (
                <tr key={r.id}>
                  <td>
                    <div className="flex">
                      <Coin symbol={r.symbol} />
                      <div>
                        <strong>{r.provider}</strong>
                        <span className="small">
                          {r.symbol} {"\u00b7"} {r.ids}
                        </span>
                      </div>
                    </div>
                  </td>
                  <td>
                    <span className="flex" style={{ gap: 8, flexWrap: "nowrap", whiteSpace: "nowrap" }}>
                      <ChainBadge name={r.from} />
                      <Icon name="arrow" size={15} />
                      <ChainBadge name={r.to} />
                    </span>
                  </td>
                  <td>{r.op}</td>
                  <td>{r.precision}</td>
                  <td>{r.recovery}</td>
                  <td>
                    {ev ? <Pill tone={ev.tone}>{ev.label}</Pill> : null}{" "}
                    <Link href={r.doc} className="textlink">
                      Source <Icon name="external" size={13} />
                    </Link>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </Card>
  );
}

export function Permissions() {
  const rows: string[][] = [
    ["Delegated agent", "\u2014", "\u2713", "\u2014", "\u2014"],
    ["Treasury admin", "\u2713", "\u2014", "\u2713", "\u2014"],
    ["Finance operator", "\u2014", "\u2014", "\u2014", "\u2713"],
  ];
  return (
    <div className="table-scroll" tabIndex={0} role="region" aria-label="Role permissions">
      <table>
        <thead>
          <tr>
            {["Role", "Set policy", "Propose", "Approve digest", "Dispatch"].map((h) => (
              <th key={h} scope="col">
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row[0]}>
              {row.map((x, i) => (
                <td key={i}>
                  {i === 0 ? (
                    <b>{x}</b>
                  ) : (
                    <span className={x === "\u2713" ? "checkdot" : "crossdot"}>{x}</span>
                  )}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function fmt(atomic: string, decimals: number): string {
  const s = atomic.replace(/^0+(?=\d)/, "").padStart(decimals + 1, "0");
  return `${s.slice(0, -decimals)}.${s.slice(-decimals)}`;
}

export function RecoveryGraphic({
  gross,
  fee,
  claim,
  badge = "Local fixture",
}: {
  gross: string;
  fee: string;
  claim: string;
  badge?: string;
}) {
  const Row = ({ icon, title, sub, children }: { icon: string; title: string; sub: string; children?: React.ReactNode }) => (
    <li>
      <span className="claim-dot">
        <Icon name={icon} size={17} />
      </span>
      <div className="claim-text">
        <b>{title}</b>
        <span className="small">{sub}</span>
      </div>
      {children}
    </li>
  );
  const Amount = ({ value, places }: { value: string; places: number }) => (
    <div className="claim-amount">
      <span className="metric">{fmt(value, places)}</span>
      <span className="small">USDC</span>
    </div>
  );

  return (
    <div className="claim">
      <div className="between claim-head">
        <h3>Reference deposit fails</h3>
        <Pill tone="brand">{badge}</Pill>
      </div>
      <ol className="claim-flow">
        <Row icon="transfer" title="Source gross" sub={`Provider fee \u2212${fmt(fee, 6)} USDC`}>
          <Amount value={gross} places={7} />
        </Row>
        <Row icon="shield" title="Vault net claim" sub="Deposit cap: 1.500000 USDC">
          <Amount value={claim} places={6} />
        </Row>
      </ol>
      <div className="claim-state">
        <Pill tone="warn">RECOVERABLE</Pill>
      </div>
      <ul className="claim-flow claim-actions">
        <Row icon="refresh" title="Retry deposit" sub="When the destination action can succeed." />
        <Row icon="clock" title="Beneficiary reclaim" sub="At once after a capacity rejection; otherwise 24 hours after funding. One reclaim." />
      </ul>
      <p className="small" style={{ marginTop: 12 }}>
        The bridge transfer stays final. Only the eligible net vault claim moves.
      </p>
    </div>
  );
}
