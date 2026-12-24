"use client";

import { Orbitra, OrbitraUnavailableError } from "@orbitra/sdk";
import { SkeletonRows } from "../skeleton";
import { useCallback, useEffect, useState } from "react";
import { CCTP_VERIFIED_NOTE } from "../../cctp-proof";
import type { CanonicalRouteEntry } from "../../docs";
import { probe, routeFields, type ProbeResult } from "../../probe";
import { AlertBox, Card, Coin, Icon, Pill, toRouteView, type Tone } from "./kit";

interface CheckState {
  status: "OK" | "DEGRADED" | "UNKNOWN";
  detail: string;
  checkedAt: string | null;
  lastOkAt?: string | null;
}

/** Keeps the last good observation so a failed probe shows how stale it is. */
const observed = (next: ProbeResult, detail: string) => (prev: CheckState): CheckState => ({
  status: next.status,
  detail,
  checkedAt: next.checkedAt,
  lastOkAt: next.status === "OK" ? next.checkedAt : prev.lastOkAt,
});

const staleNote = (s: CheckState) =>
  s.status !== "OK" && s.lastOkAt ? (
    <p className="small">
      Last OK: {s.lastOkAt} ({Math.max(0, Math.round((Date.now() - Date.parse(s.lastOkAt)) / 1000))}s ago, stale)
    </p>
  ) : null;

const tone = (s: CheckState["status"]): Tone => (s === "OK" ? "success" : s === "DEGRADED" ? "warn" : "info");

type Capability = CanonicalRouteEntry["capability"];

export function StatusConsole({
  mode,
  routes,
}: {
  mode: string;
  routes: readonly CanonicalRouteEntry[];
}) {
  const isTestnet = mode === "TESTNET";
  const [loading, setLoading] = useState(false);
  const [liveRoutes, setLiveRoutes] = useState<readonly CanonicalRouteEntry[]>(routes);
  const [api, setApi] = useState<CheckState>({
    status: "UNKNOWN",
    detail: isTestnet
      ? "Probing live backend API (/healthz, /readyz) for recent observation."
      : "No live API observation in local static mode. Unknown means we lack recent evidence.",
    checkedAt: null,
  });
  const [indexing, setIndexing] = useState<CheckState>({
    status: "UNKNOWN",
    detail: isTestnet
      ? "Querying PostgreSQL 17 and indexer readiness."
      : "Indexer checkpoints unavailable in ORBITRA_MODE=LOCAL.",
    checkedAt: null,
  });
  const [sdkNotice, setSdkNotice] = useState(
    isTestnet
      ? "Probing @orbitra/sdk capabilities endpoint."
      : "Foundation SDK client returns DEPENDENCY_UNAVAILABLE in local mode.",
  );
  const [routesObserved, setRoutesObserved] = useState(false);
  const [latencyMs, setLatencyMs] = useState<number | null>(null);
  const [specDigest, setSpecDigest] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    const t0 = performance.now();

    try {
      const base = isTestnet && typeof window !== "undefined" ? window.location.origin : undefined;
      const sdk = new Orbitra(base ? { baseUrl: base } : undefined);
      const cap = (await sdk.capabilities()) as { mode?: string; version?: string; spec?: string };
      if (cap?.spec) setSpecDigest(cap.spec);
      setSdkNotice(`SDK capabilities endpoint responded (${cap?.mode ?? "LOCAL"} v${cap?.version ?? "1.0.0"}).`);
    } catch (err) {
      setSpecDigest(null);
      setSdkNotice(
        err instanceof OrbitraUnavailableError
          ? `${err.code}: ${err.message}`
          : "SDK capabilities check returned unavailable.",
      );
    }

    const timed = probe("/healthz").then((r) => {
      setLatencyMs(Math.max(1, Math.round(performance.now() - t0)));
      return r;
    });
    const [health, ready, caps] = await Promise.all([
      timed,
      probe("/readyz"),
      fetch("/api/v1/routes?limit=20", { cache: "no-store", signal: AbortSignal.timeout(4000) })
        .then(async (res) => {
          if (!res.ok) return null;
          const payload = (await res.json()) as Capability[] | { items?: Capability[] } | null;
          return Array.isArray(payload) ? payload : Array.isArray(payload?.items) ? payload.items : null;
        })
        .catch(() => null),
    ]);

    setApi(observed(health, `/healthz: ${health.reason}.`));
    setIndexing(observed(ready, `/readyz (PostgreSQL and indexer): ${ready.reason}.`));
    setRoutesObserved(caps !== null);
    if (caps) {
      const byId = new Map(caps.map((c) => [c.route, c]));
      setLiveRoutes(routes.map((e) => (byId.get(e.capability.route) ? { ...e, capability: byId.get(e.capability.route)! } : e)));
    }
    setLoading(false);
  }, [isTestnet, routes]);

  useEffect(() => {
    if (isTestnet) void refresh();
  }, [isTestnet, refresh]);

  const views = liveRoutes.map((e) => ({ v: toRouteView(e), checkedAt: e.capability.checkedAt }));
  const confirmed =
    routesObserved && api.status === "OK" && indexing.status === "OK" && views.every(({ v }) => v.available);

  return (
    <div className="wrap page-block stack">
      <div className="between wraprow">
        <div className="flex wraprow">
          <Pill tone="brand">Mode: {mode}</Pill>
          <Pill tone="info">
            {isTestnet ? "Historical testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : CCTP_VERIFIED_NOTE}
          </Pill>
        </div>
        <button type="button" className="btn primary" onClick={refresh} disabled={loading} aria-busy={loading}>
          <Icon name="refresh" /> {loading ? "Refreshing..." : "Refresh"}
        </button>
      </div>

      <AlertBox title="Observations come from this browser" tone="warn">
        Results reflect the probes made when this page loaded or was refreshed. Unknown means we lack recent evidence. No
        uptime percentage is published.
      </AlertBox>

      <div className="grid g2">
        <Card aria-labelledby="status-api-heading">
          <div className="between">
            <Icon name="activity" size={20} />
            <Pill tone={tone(api.status)}>{api.status}</Pill>
          </div>
          <h3 id="status-api-heading" style={{ margin: "14px 0 5px" }}>
            API
          </h3>
          {loading ? (
            <SkeletonRows rows={1} />
          ) : (
          <div className="reveal">
          <p className="small">{api.detail}</p>
          <p className="small">Last observed: {api.checkedAt ?? "not yet observed"}</p>
          {staleNote(api)}
          {latencyMs !== null ? <p className="small mono">Probe RTT: {latencyMs}ms</p> : null}
          <p className="small">{sdkNotice}</p>
          {specDigest ? <p className="small mono">Canonical spec digest: {specDigest}</p> : null}
          </div>
          )}
        </Card>
        <Card aria-labelledby="status-indexing-heading">
          <div className="between">
            <Icon name="ledger" size={20} />
            <Pill tone={tone(indexing.status)}>{indexing.status}</Pill>
          </div>
          <h3 id="status-indexing-heading" style={{ margin: "14px 0 5px" }}>
            Indexing
          </h3>
          {loading ? (
            <SkeletonRows rows={1} />
          ) : (
            <div className="reveal">
              <p className="small">{indexing.detail}</p>
              <p className="small">Last observed: {indexing.checkedAt ?? "not yet observed"}</p>
              {staleNote(indexing)}
            </div>
          )}
        </Card>
      </div>

      <Card aria-labelledby="status-routes-heading">
        <div className="card-heading">
          <div>
            <h3 id="status-routes-heading">Route availability</h3>
            <p className="small">
              {isTestnet
                ? "All four directed routes are enabled by the signed TESTNET manifest. Enabled is not the same as healthy now."
                : "Local configuration disables all cross-chain routes until live testnet proof and operator sign-off are published."}
            </p>
          </div>
          <Pill tone="brand">Capability records</Pill>
        </div>
        {loading ? <SkeletonRows rows={views.length} /> : views.map(({ v, checkedAt }) => (
          <div
            key={v.id}
            className="stack reveal"
            style={{ padding: "15px 0", borderTop: "1px solid var(--line)" }}
          >
            <div className="between wraprow">
              <div className="flex">
                <Coin symbol={v.symbol} />
                <div>
                  <b>{v.provider}</b>
                  <div className="small">
                    {v.from} → {v.to} · <span className="mono">{v.id}</span>
                  </div>
                </div>
              </div>
              <div className="flex wraprow">
                <Pill tone={v.evidence === "LIVE_VERIFIED" ? "success" : v.evidence === "UNSUPPORTED" ? "error" : "warn"}>
                  {v.evidence === "LIVE_VERIFIED" ? "Live testnet proof" : v.evidence === "UNSUPPORTED" ? "Unsupported" : "Documented"}
                </Pill>
                <Pill tone={!routesObserved ? "info" : v.available ? "success" : "error"}>
                  {!routesObserved ? "Availability unknown" : v.available ? "Available" : "Unavailable"}
                </Pill>
              </div>
            </div>
            <div className="small">{routesObserved ? "Last observed" : "Manifest record, not a probe"}: {checkedAt}</div>
            <details className="small">
              <summary>Details</summary>
              {routeFields(routesObserved ? v.reason : null, indexing.status).map(([label, value]) => (
                <div key={label}>
                  {label}: {value}
                </div>
              ))}
            </details>
          </div>
        ))}
      </Card>

      <Card aria-labelledby="status-incidents-heading">
        <div className="between">
          <Icon name="alert" size={20} />
          <Pill tone={confirmed ? "success" : "info"}>{confirmed ? "Probes OK" : "Unconfirmed"}</Pill>
        </div>
        <h3 id="status-incidents-heading" style={{ margin: "14px 0 5px" }}>
          Incident notes
        </h3>
        <p className="small">
          {!isTestnet
            ? "Live testnet proof is only published in TESTNET mode. Start orbitra-api with ORBITRA_MODE=TESTNET and a verified manifest to view live route status."
            : confirmed
              ? "API, readiness and route probes answered OK when this page last checked."
              : "Current route health is not confirmed. L01-L08 are historical testnet transfers, not a live health signal."}
        </p>
      </Card>
    </div>
  );
}
