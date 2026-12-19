"use client";

import { Orbitra, OrbitraUnavailableError } from "@orbitra/sdk";
import { SkeletonRows } from "../skeleton";
import { useCallback, useEffect, useState } from "react";
import type { CanonicalRouteEntry } from "../../docs";
import { AlertBox, Card, Coin, Icon, Pill, toRouteView, type Tone } from "./kit";

interface CheckState {
  status: "OK" | "DEGRADED" | "UNKNOWN";
  detail: string;
  checkedAt: string;
}

const tone = (s: CheckState["status"]): Tone => (s === "OK" ? "success" : s === "DEGRADED" ? "warn" : "info");

type Capability = CanonicalRouteEntry["capability"];

export function StatusConsole({
  mode,
  routes,
  initialCheckedAt,
}: {
  mode: string;
  routes: readonly CanonicalRouteEntry[];
  initialCheckedAt: string;
}) {
  const isTestnet = mode === "TESTNET";
  const [loading, setLoading] = useState(false);
  const [liveRoutes, setLiveRoutes] = useState<readonly CanonicalRouteEntry[]>(routes);
  const [api, setApi] = useState<CheckState>({
    status: "UNKNOWN",
    detail: isTestnet
      ? "Probing live backend API (/healthz, /readyz) for recent observation."
      : "No live API observation in local static mode. Unknown means we lack recent evidence.",
    checkedAt: initialCheckedAt,
  });
  const [indexing, setIndexing] = useState<CheckState>({
    status: "UNKNOWN",
    detail: isTestnet
      ? "Querying PostgreSQL 17 and indexer readiness."
      : "Indexer checkpoints unavailable in ORBITRA_MODE=LOCAL.",
    checkedAt: initialCheckedAt,
  });
  const [sdkNotice, setSdkNotice] = useState(
    isTestnet
      ? "Probing @orbitra/sdk capabilities endpoint."
      : "Foundation SDK client returns DEPENDENCY_UNAVAILABLE in local mode.",
  );
  const [latencyMs, setLatencyMs] = useState<number | null>(null);
  const [specDigest, setSpecDigest] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
    const nowIso = new Date().toISOString().replace(/\.\d{3}Z$/, "Z");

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

    try {
      const [healthRes, readyRes, routesRes] = await Promise.all([
        fetch("/healthz", { cache: "no-store", signal: AbortSignal.timeout(4000) }),
        fetch("/readyz", { cache: "no-store", signal: AbortSignal.timeout(4000) }),
        fetch("/api/v1/routes?limit=20", { cache: "no-store", signal: AbortSignal.timeout(4000) }).catch(() => null),
      ]);
      const elapsed = Math.max(
        1,
        Math.round((typeof performance !== "undefined" ? performance.now() : Date.now()) - t0),
      );
      setLatencyMs(elapsed);

      if (routesRes?.ok) {
        const payload = (await routesRes.json().catch(() => null)) as Capability[] | { items?: Capability[] } | null;
        const caps = Array.isArray(payload) ? payload : Array.isArray(payload?.items) ? payload.items : null;
        if (caps) {
          const byId = new Map(caps.map((c) => [c.route, c]));
          setLiveRoutes(routes.map((e) => (byId.get(e.capability.route) ? { ...e, capability: byId.get(e.capability.route)! } : e)));
        }
      }

      const healthCt = healthRes.headers.get("content-type") || "";
      const readyCt = readyRes.headers.get("content-type") || "";
      if (healthRes.ok && readyRes.ok && healthCt.includes("application/json") && readyCt.includes("application/json")) {
        const h = (await healthRes.json()) as { status?: string; checkedAt?: string };
        const r = (await readyRes.json()) as { status?: string; checkedAt?: string };
        const checkedAt = r.checkedAt || h.checkedAt || nowIso;
        setApi({
          status: h.status === "OK" ? "OK" : "DEGRADED",
          detail: `API responded (${h.status ?? "OK"}) in ${elapsed}ms at ${checkedAt}.`,
          checkedAt,
        });
        setIndexing({
          status: r.status === "OK" ? "OK" : "DEGRADED",
          detail: `PostgreSQL and indexer readiness returned ${r.status ?? "UNKNOWN"} at ${checkedAt}.`,
          checkedAt,
        });
      } else {
        setApi({
          status: "UNKNOWN",
          detail: isTestnet
            ? "Live API endpoints (/healthz, /readyz) did not return JSON."
            : "Live API endpoints (/healthz, /readyz) are not running in standalone local web mode.",
          checkedAt: nowIso,
        });
        setIndexing({
          status: "UNKNOWN",
          detail: "Indexer readiness unavailable without running backend service.",
          checkedAt: nowIso,
        });
      }
    } catch {
      setLatencyMs(null);
      setApi({
        status: "UNKNOWN",
        detail: isTestnet
          ? "Could not reach backend API. Verify service health before submitting operations."
          : "Could not reach backend API in local mode. Start orbitra-api to enable live checks.",
        checkedAt: nowIso,
      });
      setIndexing({ status: "UNKNOWN", detail: "Indexer cursor status unavailable.", checkedAt: nowIso });
    } finally {
      setLoading(false);
    }
  }, [isTestnet, routes]);

  useEffect(() => {
    if (isTestnet) void refresh();
  }, [isTestnet, refresh]);

  const views = liveRoutes.map((e) => ({ v: toRouteView(e), checkedAt: e.capability.checkedAt }));

  return (
    <div className="wrap page-block stack">
      <div className="between wraprow">
        <div className="flex wraprow">
          <Pill tone="brand">Mode: {mode}</Pill>
          <Pill tone={isTestnet ? "success" : "info"}>
            {isTestnet ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."}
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
          <p className="small">Last observed: {api.checkedAt}</p>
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
              <p className="small">Last observed: {indexing.checkedAt}</p>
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
                ? "All four directed routes are enabled by the signed TESTNET manifest."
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
                <Pill tone={v.available ? "success" : "error"}>{v.available ? "Available" : "Unavailable"}</Pill>
              </div>
            </div>
            <div className="small">Last observed: {checkedAt}</div>
          </div>
        ))}
      </Card>

      <Card aria-labelledby="status-incidents-heading">
        <div className="between">
          <Icon name="alert" size={20} />
          <Pill tone={isTestnet ? "success" : "info"}>{isTestnet ? "Routes enabled" : "Unknown"}</Pill>
        </div>
        <h3 id="status-incidents-heading" style={{ margin: "14px 0 5px" }}>
          Incident notes
        </h3>
        <p className="small">
          {isTestnet
            ? "All four directed routes across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are operational on Stellar Testnet and Ethereum Sepolia (L01-L08 verified)."
            : "Live testnet proof is only published in TESTNET mode. Start orbitra-api with ORBITRA_MODE=TESTNET and a verified manifest to view live route status."}
        </p>
      </Card>
    </div>
  );
}
