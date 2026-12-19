"use client";

import { useEffect, useState } from "react";
import type { CanonicalRouteEntry, Mode } from "../../docs";
import { AlertBox, Card, Empty, Pill, RouteTable, toRouteView } from "./kit";

const PROVIDERS = ["All providers", "Circle CCTP V2", "LayerZero OFT V2", "Axelar ITS"];
const DIRECTIONS = [
  { value: "all", label: "All networks", from: "" },
  { value: "stellar:testnet", label: "From Stellar Testnet", from: "Stellar" },
  { value: "eip155:11155111", label: "From Ethereum Sepolia", from: "Sepolia" },
];
const SAMPLES = ["1.0000000", "1.0000005", "0.0000010", "25.1234560"];

function convert(raw: string) {
  const v = raw.trim();
  if (!/^\d+(\.\d{1,7})?$/.test(v)) return { ok: false as const, msg: "Enter a non-negative decimal with at most 7 digits." };
  const [whole, frac = ""] = v.split(".");
  const padded = frac.padEnd(7, "0");
  if (padded[6] !== "0")
    return { ok: false as const, msg: "The seventh digit is dust. Enter an exactly representable amount." };
  const atomic7 = BigInt(whole + padded);
  if (atomic7 === 0n) return { ok: false as const, msg: "Amount must be greater than zero." };
  const atomic6 = atomic7 / 10n;
  const s6 = atomic6.toString().padStart(7, "0");
  return {
    ok: true as const,
    stellar: atomic7.toString(),
    sepolia: atomic6.toString(),
    human: `${s6.slice(0, -6)}.${s6.slice(-6)}`,
  };
}

export function IntegrationsExplorer({
  routes,
  mode,
}: {
  routes: readonly CanonicalRouteEntry[];
  mode: Mode;
}) {
  const [live, setLive] = useState<readonly CanonicalRouteEntry[]>(routes);
  const [provider, setProvider] = useState(PROVIDERS[0]);
  const [direction, setDirection] = useState(DIRECTIONS[0].value);
  const [amount, setAmount] = useState("1.0000005");

  useEffect(() => setLive(routes), [routes]);

  useEffect(() => {
    if (mode !== "TESTNET") return;
    let cancelled = false;
    (async () => {
      try {
        const res = await fetch("/api/v1/routes?limit=20", { cache: "no-store" });
        if (!res.ok || cancelled) return;
        const payload = (await res.json()) as
          | CanonicalRouteEntry["capability"][]
          | { items?: CanonicalRouteEntry["capability"][] };
        const caps = Array.isArray(payload) ? payload : Array.isArray(payload?.items) ? payload.items : null;
        if (!caps || cancelled) return;
        const byId = new Map(caps.map((c) => [c.route, c]));
        setLive(routes.map((e) => (byId.get(e.capability.route) ? { ...e, capability: byId.get(e.capability.route)! } : e)));
      } catch {
        /* keep server-rendered capabilities */
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [mode, routes]);

  const all = live.map(toRouteView);
  const rows = all.filter(
    (r) => (provider === PROVIDERS[0] || r.provider === provider) && (direction === "all" || r.from === DIRECTIONS.find((d) => d.value === direction)?.from),
  );
  const result = convert(amount);

  return (
    <>
      <Card className="tight">
        <div className="toolbar">
          <h2 className="field-label" style={{ margin: 0 }}>Network filter</h2>
          <span style={{ display: "inline-flex", alignItems: "center", gap: 10 }}>
            <label htmlFor="providerFilter" className="field-label">
              Provider
            </label>
            <select id="providerFilter" name="providerFilter" value={provider} onChange={(e) => setProvider(e.target.value)}>
              {PROVIDERS.map((p) => (
                <option key={p}>{p}</option>
              ))}
            </select>
          </span>
          <span style={{ display: "inline-flex", alignItems: "center", gap: 10 }}>
            <label htmlFor="directionFilter" className="field-label">
              Filter network
            </label>
            <select
              id="directionFilter"
              name="directionFilter"
              value={direction}
              onChange={(e) => setDirection(e.target.value)}
            >
              {DIRECTIONS.map((d) => (
                <option key={d.value} value={d.value}>{d.label}</option>
              ))}
            </select>
          </span>
          <span className="spacer" />
          <span className="small" aria-live="polite">
            {rows.length} of {all.length} routes
          </span>
        </div>
      </Card>

      <h2 className="nav-label" style={{ margin: 0 }}>Route matrix</h2>
      {rows.length ? (
        <RouteTable rows={rows} />
      ) : (
        <Card>
          <Empty title="No matching routes">
            <p>Change the provider or network filter.</p>
            <button
              type="button"
              className="btn"
              onClick={() => {
                setProvider(PROVIDERS[0]);
                setDirection(DIRECTIONS[0].value);
              }}
            >
              Clear filters
            </button>
          </Empty>
        </Card>
      )}

      <Card>
        <div className="card-heading">
          <h3>Precision conversion</h3>
          <Pill tone="brand">Exact integer arithmetic</Pill>
        </div>
        <div className="form-grid">
          <div className="field">
            <label htmlFor="precisionAmount">Stellar amount (7 decimals)</label>
            <input
              id="precisionAmount"
              name="precisionAmount"
              type="text"
              inputMode="decimal"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
            />
            <span className="help">The final digit must be zero for a six-decimal destination.</span>
          </div>
          <div id="precision-result" className="stack">
            {result.ok ? (
              <AlertBox title="Exactly representable" tone="success">
                {amount.trim()} on Stellar equals {result.human} on Sepolia ({result.stellar} to {result.sepolia} atomic units).
              </AlertBox>
            ) : (
              <AlertBox title="Invalid amount" tone="error">
                {result.msg}
              </AlertBox>
            )}
          </div>
        </div>
        <div className="toolbar" style={{ marginTop: 12 }}>
          {SAMPLES.map((x) => (
            <button key={x} type="button" className="btn s" onClick={() => setAmount(x)}>
              {x}
            </button>
          ))}
        </div>
      </Card>
    </>
  );
}
