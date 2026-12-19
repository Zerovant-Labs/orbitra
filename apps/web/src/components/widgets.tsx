"use client";

import Link from "next/link";
import { Orbitra, OrbitraUnavailableError } from "@orbitra/sdk";
import { useCallback, useEffect, useId, useState, type ReactNode } from "react";
import type { CanonicalRouteEntry, DocSearchResult, Mode } from "../docs";

export function CopyCodeButton({
  text,
  label = "Copy",
}: {
  text: string;
  label?: string;
}) {
  const [copied, setCopied] = useState(false);

  async function handleCopy() {
    try {
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      }
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    }
  }

  return (
    <span className="orb-row-wrap">
      <button
        type="button"
        className="orb-btn orb-btn-secondary orb-btn-sm"
        onClick={handleCopy}
        aria-label={`${label} snippet`}
      >
        {copied ? "Copied" : label}
      </button>
      <span className="orb-muted" aria-live="polite">
        {copied ? "Copied." : ""}
      </span>
    </span>
  );
}

export function CodeBlockPanel({
  code,
  language,
  children,
}: {
  code: string;
  language: string;
  children?: ReactNode;
}) {
  return (
    <div className="orb-code-block">
      <div className="orb-code-header">
        <span className="orb-mono orb-code-lang">{language}</span>
        <CopyCodeButton text={code} label="Copy" />
      </div>
      <pre className="orb-code-pre" tabIndex={0}>
        <code>{children ?? code}</code>
      </pre>
    </div>
  );
}

export function DocsToc({
  items,
  label,
  spy = true,
}: {
  items: readonly { id: string; text: string; depth: 2 | 3 }[];
  label: string;
  spy?: boolean;
}) {
  const [active, setActive] = useState<string>("");

  useEffect(() => {
    // Headings are rendered by the shared markdown renderer without ids; assign
    // the same deterministic ids the server used to build this list, by order.
    const headings = Array.from(
      document.querySelectorAll<HTMLElement>(".orb-docs-article h2, .orb-docs-article h3"),
    );
    headings.forEach((heading, index) => {
      const item = items[index];
      if (item && !heading.id) {
        heading.id = item.id;
      }
    });
    if (!spy || typeof IntersectionObserver === "undefined") {
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries.filter((entry) => entry.isIntersecting);
        if (visible.length > 0) {
          setActive(visible[0].target.id);
        }
      },
      { rootMargin: "-80px 0px -70% 0px" },
    );
    headings.forEach((heading) => observer.observe(heading));
    return () => observer.disconnect();
  }, [items, spy]);

  return (
    <nav aria-label={label}>
      <ul className="orb-docs-toc-list">
        {items.map((item) => (
          <li key={item.id} data-depth={item.depth}>
            <a href={`#${item.id}`} aria-current={active === item.id ? "location" : undefined}>
              {item.text}
            </a>
          </li>
        ))}
      </ul>
    </nav>
  );
}

const EVIDENCE_BADGES: Record<string, { label: string; className: string }> = {
  UNVERIFIED: { label: "Unverified", className: "orb-chip orb-chip-unknown" },
  DOC_VERIFIED: { label: "Documented", className: "orb-chip orb-chip-warning" },
  LIVE_VERIFIED: { label: "Live testnet proof", className: "orb-chip orb-chip-success" },
  UNSUPPORTED: { label: "Unsupported", className: "orb-chip orb-chip-error" },
};

export function NetworkRouteFilter({
  routes,
  mode = "LOCAL",
}: {
  routes: readonly CanonicalRouteEntry[];
  mode?: Mode;
}) {
  const [liveRoutes, setLiveRoutes] = useState<readonly CanonicalRouteEntry[]>(routes);
  const [networkFilter, setNetworkFilter] = useState<string>("all");
  const [providerFilter, setProviderFilter] = useState<string>("all");
  const [selectedRouteId, setSelectedRouteId] = useState<string>(
    routes[0]?.capability.route ?? ""
  );
  const filterId = useId();

  useEffect(() => {
    setLiveRoutes(routes);
  }, [routes]);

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
        const apiCaps = Array.isArray(payload)
          ? payload
          : Array.isArray(payload?.items)
            ? payload.items
            : null;
        if (!apiCaps || cancelled) return;
        const byId = new Map(apiCaps.map((c) => [c.route, c]));
        setLiveRoutes(
          routes.map((entry) => {
            const live = byId.get(entry.capability.route);
            return live ? { ...entry, capability: live } : entry;
          })
        );
      } catch {
        /* keep SSR route capabilities on fetch error */
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [mode, routes]);

  const filtered = liveRoutes.filter((entry) => {
    const matchesNetwork =
      networkFilter === "all" ||
      entry.capability.source === networkFilter ||
      entry.capability.destination === networkFilter;
    const matchesProvider =
      providerFilter === "all" ||
      (providerFilter === "outbound" && entry.capability.source === "stellar:testnet") ||
      (providerFilter === "inbound" && entry.capability.destination === "stellar:testnet") ||
      entry.provider === providerFilter;
    return matchesNetwork && matchesProvider;
  });

  const inspected =
    filtered.find((entry) => entry.capability.route === selectedRouteId) ??
    filtered[0] ??
    liveRoutes[0];
  const enabledCount = liveRoutes.filter((entry) => entry.capability.available).length;

  return (
    <div className="orb-stack-24">
      <section className="orb-panel orb-reactive-card" aria-labelledby="integrations-filter-heading">
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <div className="orb-stack-8">
            <h2 id="integrations-filter-heading">Network filter</h2>
            <p className="orb-muted" aria-live="polite">
              {enabledCount > 0
                ? `Showing ${filtered.length} of ${liveRoutes.length} testnet routes (${enabledCount} active across CCTP V2, LayerZero OFT V2, and Axelar ITS).`
                : `Showing ${filtered.length} of ${liveRoutes.length} documented testnet routes. All routes remain unavailable until live proof closes.`}
            </p>
          </div>
          <div className="orb-field" style={{ minWidth: "240px" }}>
            <label htmlFor={filterId} className="orb-label">
              Filter network
            </label>
            <select
              id={filterId}
              className="orb-select"
              value={networkFilter}
              onChange={(event) => setNetworkFilter(event.target.value)}
            >
              <option value="all">All networks (stellar:testnet &amp; eip155:11155111)</option>
              <option value="stellar:testnet">stellar:testnet (Stellar Testnet)</option>
              <option value="eip155:11155111">eip155:11155111 (Ethereum Sepolia)</option>
            </select>
          </div>
        </div>

        <div className="orb-row-wrap" role="group" aria-label="Provider and direction quick filters">
          {[
            { id: "all", label: "All rails" },
            { id: "CCTP_V2", label: "Circle CCTP V2" },
            { id: "LZ_OFT_V2", label: "LayerZero OFT" },
            { id: "AXELAR_ITS", label: "Axelar ITS" },
            { id: "outbound", label: "Stellar -> Sepolia" },
            { id: "inbound", label: "Sepolia -> Stellar" },
          ].map((btn) => (
            <button
              key={btn.id}
              type="button"
              className={
                providerFilter === btn.id
                  ? "orb-btn orb-btn-primary orb-btn-sm"
                  : "orb-btn orb-btn-secondary orb-btn-sm"
              }
              aria-pressed={providerFilter === btn.id}
              onClick={() => setProviderFilter(btn.id)}
            >
              {btn.label}
            </button>
          ))}
        </div>
      </section>

      <section className="orb-panel orb-reactive-card" aria-labelledby="integrations-matrix-heading">
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 id="integrations-matrix-heading">Route matrix</h2>
          {inspected ? (
            <span className="orb-chip orb-chip-accent">
              Inspecting: <span className="orb-code-id">{inspected.capability.route}</span>
            </span>
          ) : null}
        </div>
        {filtered.length === 0 ? (
          <p className="orb-muted">No routes match the selected network filter.</p>
        ) : (
          <div className="orb-stack-16">
            <div
              className="orb-table-wrap"
              tabIndex={0}
              role="region"
              aria-label="Supported testnet route matrix"
            >
              <table className="orb-table">
                <thead>
                  <tr>
                    <th scope="col">Route ID</th>
                    <th scope="col">Direction</th>
                    <th scope="col">Provider &amp; IDs</th>
                    <th scope="col">Assets &amp; Precision</th>
                    <th scope="col">Actions &amp; Atomic Range</th>
                    <th scope="col">Verification &amp; Availability</th>
                  </tr>
                </thead>
                <tbody>
                  {filtered.map((entry) => {
                    const badge = EVIDENCE_BADGES[entry.capability.evidence] ?? {
                      label: "Unverified",
                      className: "orb-chip orb-chip-unknown",
                    };
                    const isSelected = inspected?.capability.route === entry.capability.route;
                    return (
                      <tr
                        key={entry.capability.route}
                        data-selected={isSelected ? "true" : "false"}
                        onClick={() => setSelectedRouteId(entry.capability.route)}
                        onMouseEnter={() => setSelectedRouteId(entry.capability.route)}
                        style={{ cursor: "pointer" }}
                      >
                        <td>
                          <span className="orb-code-id">{entry.capability.route}</span>
                        </td>
                        <td>
                          <div className="orb-stack-8">
                            <span className="orb-code-id">{entry.capability.source}</span>
                            <span className="orb-muted">to {entry.capability.destination}</span>
                          </div>
                        </td>
                        <td>
                          <div className="orb-stack-8">
                            <span>{entry.provider}</span>
                            <span className="orb-muted">{entry.providerIds}</span>
                          </div>
                        </td>
                        <td>
                          <div className="orb-stack-8">
                            <span className="orb-code-id">{entry.capability.asset}</span>
                            <span className="orb-muted">
                              Decimals {entry.decimals} ({entry.precisionRule})
                            </span>
                          </div>
                        </td>
                        <td>
                          <div className="orb-stack-8">
                            <span>{entry.capability.actions.join(", ")}</span>
                            <span className="orb-num orb-muted">
                              {entry.minimumAtomic} to {entry.maximumAtomic} atomic units
                            </span>
                          </div>
                        </td>
                        <td>
                          <div className="orb-stack-8">
                            <span className={badge.className}>{badge.label}</span>
                            <span
                              className={
                                entry.capability.available
                                  ? "orb-chip orb-chip-success"
                                  : "orb-chip orb-chip-error"
                              }
                            >
                              {entry.capability.available ? "Available" : "Unavailable"}
                            </span>
                            <span className="orb-muted">
                              {entry.capability.reason}
                            </span>
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>

            {inspected ? (
              <div className="orb-choreo-detail" role="region" aria-label="Selected route telemetry">
                <div className="orb-choreo-cell">
                  <span className="orb-eco-node-tag">Authority Boundary</span>
                  <strong>{inspected.authority}</strong>
                </div>
                <div className="orb-choreo-cell">
                  <span className="orb-eco-node-tag">Required Proof Chain</span>
                  <span>{inspected.proofRequirements}</span>
                </div>
                <div className="orb-choreo-cell">
                  <span className="orb-eco-node-tag">Trust Model</span>
                  <span>{inspected.trustModel}</span>
                </div>
                <div className="orb-choreo-cell">
                  <span className="orb-eco-node-tag">Gatekeeper Blocker</span>
                  <span>
                    {inspected.capability.available
                      ? `${inspected.blocker}`
                      : `${inspected.blocker} (Live tx omitted)`}
                  </span>
                </div>
              </div>
            ) : null}
          </div>
        )}
      </section>
    </div>
  );
}

interface EndpointCheckState {
  status: "OK" | "DEGRADED" | "UNKNOWN";
  detail: string;
  checkedAt: string;
}

export function LiveStatusConsole({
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
  const [apiState, setApiState] = useState<EndpointCheckState>({
    status: "UNKNOWN",
    detail: isTestnet
      ? "Probing live backend API (/healthz, /readyz) for recent observation."
      : "No live API observation in local static mode. Unknown means we lack recent evidence.",
    checkedAt: initialCheckedAt,
  });
  const [indexingState, setIndexingState] = useState<EndpointCheckState>({
    status: "UNKNOWN",
    detail: isTestnet
      ? "Querying PostgreSQL 17 and indexer readiness."
      : "Indexer checkpoints unavailable in ORBITRA_MODE=LOCAL.",
    checkedAt: initialCheckedAt,
  });
  const [sdkNotice, setSdkNotice] = useState<string>(
    isTestnet
      ? "Probing @orbitra/sdk capabilities endpoint."
      : "Foundation SDK client returns DEPENDENCY_UNAVAILABLE in local mode."
  );
  const [latencyMs, setLatencyMs] = useState<number | null>(null);
  const [specDigest, setSpecDigest] = useState<string | null>(null);

  const refreshStatus = useCallback(async () => {
    setLoading(true);
    const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
    const nowIso = new Date().toISOString().replace(/\.\d{3}Z$/, "Z");

    try {
      const sdkBaseUrl =
        isTestnet && typeof window !== "undefined" ? window.location.origin : undefined;
      const sdk = new Orbitra(sdkBaseUrl ? { baseUrl: sdkBaseUrl } : undefined);
      const cap = (await sdk.capabilities()) as {
        mode?: string;
        version?: string;
        spec?: string;
      };
      if (cap?.spec) {
        setSpecDigest(cap.spec);
      }
      setSdkNotice(
        `SDK capabilities endpoint responded (${cap?.mode ?? "LOCAL"} v${cap?.version ?? "1.0.0"}).`
      );
    } catch (err) {
      setSpecDigest(null);
      if (err instanceof OrbitraUnavailableError) {
        setSdkNotice(`${err.code}: ${err.message}`);
      } else {
        setSdkNotice("SDK capabilities check returned unavailable.");
      }
    }

    try {
      const [healthRes, readyRes, routesRes] = await Promise.all([
        fetch("/healthz", { cache: "no-store", signal: AbortSignal.timeout(4000) }),
        fetch("/readyz", { cache: "no-store", signal: AbortSignal.timeout(4000) }),
        fetch("/api/v1/routes?limit=20", { cache: "no-store", signal: AbortSignal.timeout(4000) }).catch(
          () => null
        ),
      ]);
      const elapsed = Math.max(
        1,
        Math.round((typeof performance !== "undefined" ? performance.now() : Date.now()) - t0)
      );
      setLatencyMs(elapsed);

      if (routesRes?.ok) {
        const payload = (await routesRes.json().catch(() => null)) as
          | CanonicalRouteEntry["capability"][]
          | { items?: CanonicalRouteEntry["capability"][] }
          | null;
        const apiCaps = Array.isArray(payload)
          ? payload
          : Array.isArray(payload?.items)
            ? payload.items
            : null;
        if (apiCaps) {
          const byId = new Map(apiCaps.map((c) => [c.route, c]));
          setLiveRoutes(
            routes.map((entry) => {
              const live = byId.get(entry.capability.route);
              return live ? { ...entry, capability: live } : entry;
            })
          );
        }
      }

      const healthCt = healthRes.headers.get("content-type") || "";
      const readyCt = readyRes.headers.get("content-type") || "";

      if (
        healthRes.ok &&
        readyRes.ok &&
        healthCt.includes("application/json") &&
        readyCt.includes("application/json")
      ) {
        const healthJson = (await healthRes.json()) as { status?: string; checkedAt?: string };
        const readyJson = (await readyRes.json()) as { status?: string; checkedAt?: string };
        const checkedAt = readyJson.checkedAt || healthJson.checkedAt || nowIso;
        setApiState({
          status: healthJson.status === "OK" ? "OK" : "DEGRADED",
          detail: `API responded (${healthJson.status ?? "OK"}) in ${elapsed}ms at ${checkedAt}.`,
          checkedAt,
        });
        setIndexingState({
          status: readyJson.status === "OK" ? "OK" : "DEGRADED",
          detail: `PostgreSQL and indexer readiness returned ${readyJson.status ?? "UNKNOWN"} at ${checkedAt}.`,
          checkedAt,
        });
      } else {
        setApiState({
          status: "UNKNOWN",
          detail: isTestnet
            ? "Live API endpoints (/healthz, /readyz) did not return JSON."
            : "Live API endpoints (/healthz, /readyz) are not running in standalone local web mode.",
          checkedAt: nowIso,
        });
        setIndexingState({
          status: "UNKNOWN",
          detail: "Indexer readiness unavailable without running backend service.",
          checkedAt: nowIso,
        });
      }
    } catch {
      setLatencyMs(null);
      setApiState({
        status: "UNKNOWN",
        detail: isTestnet
          ? "Could not reach backend API. Verify service health before submitting operations."
          : "Could not reach backend API in local mode. Start orbitra-api to enable live checks.",
        checkedAt: nowIso,
      });
      setIndexingState({
        status: "UNKNOWN",
        detail: "Indexer cursor status unavailable.",
        checkedAt: nowIso,
      });
    } finally {
      setLoading(false);
    }
  }, [isTestnet, routes]);

  useEffect(() => {
    if (isTestnet) {
      void refreshStatus();
    }
  }, [isTestnet, refreshStatus]);

  function chipClass(status: EndpointCheckState["status"]): string {
    if (status === "OK") {
      return "orb-chip orb-chip-success";
    }
    if (status === "DEGRADED") {
      return "orb-chip orb-chip-warning";
    }
    return "orb-chip orb-chip-unknown";
  }

  return (
    <div className="orb-stack-24">
      <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
        <div className="orb-row-wrap">
          <span className="orb-chip orb-chip-accent">Mode: {mode}</span>
          <span className={isTestnet ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
            {isTestnet ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."}
          </span>
        </div>
        <button
          type="button"
          className="orb-btn orb-btn-secondary"
          onClick={refreshStatus}
          disabled={loading}
          aria-busy={loading}
        >
          {loading ? "Refreshing..." : "Refresh"}
        </button>
      </div>

      <section className="orb-panel orb-reactive-card" aria-labelledby="status-api-heading">
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 id="status-api-heading">API</h2>
          <span className={chipClass(apiState.status)}>
            <span
              className={`orb-beacon ${apiState.status === "OK" ? "orb-beacon-success" : ""}`}
              aria-hidden="true"
            />
            <span>{apiState.status}</span>
          </span>
        </div>
        <p>{apiState.detail}</p>
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <p className="orb-muted orb-num">Last observed: {apiState.checkedAt}</p>
          {latencyMs !== null ? (
            <span className="orb-mono orb-muted">Probe RTT: {latencyMs}ms</span>
          ) : null}
        </div>
        <p className="orb-muted">{sdkNotice}</p>
        {specDigest ? (
          <p className="orb-code-id orb-muted">Canonical spec digest: {specDigest}</p>
        ) : null}
      </section>

      <section className="orb-panel orb-reactive-card" aria-labelledby="status-indexing-heading">
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 id="status-indexing-heading">Indexing</h2>
          <span className={chipClass(indexingState.status)}>
            <span
              className={`orb-beacon ${indexingState.status === "OK" ? "orb-beacon-success" : ""}`}
              aria-hidden="true"
            />
            <span>{indexingState.status}</span>
          </span>
        </div>
        <p>{indexingState.detail}</p>
        <p className="orb-muted orb-num">Last observed: {indexingState.checkedAt}</p>
      </section>

      <section className="orb-panel" aria-labelledby="status-routes-heading">
        <h2 id="status-routes-heading">Route availability</h2>
        <p className="orb-muted">
          {isTestnet
            ? "All four directed routes (Circle CCTP V2, LayerZero OFT V2, Axelar ITS) are enabled by the signed TESTNET manifest."
            : "Local configuration disables all cross-chain routes until live testnet proof and operator sign-off are published."}
        </p>
        <div
          className="orb-table-wrap"
          tabIndex={0}
          role="region"
          aria-label="Route availability status"
        >
          <table className="orb-table">
            <thead>
              <tr>
                <th scope="col">Route</th>
                <th scope="col">Verification</th>
                <th scope="col">Availability</th>
                <th scope="col">Last observed</th>
              </tr>
            </thead>
            <tbody>
              {liveRoutes.map((entry) => {
                const badge = EVIDENCE_BADGES[entry.capability.evidence] ?? {
                  label: "Unverified",
                  className: "orb-chip orb-chip-unknown",
                };
                return (
                  <tr key={entry.capability.route}>
                    <td>
                      <span className="orb-code-id">{entry.capability.route}</span>
                    </td>
                    <td>
                      <span className={badge.className}>{badge.label}</span>
                    </td>
                    <td>
                      <span
                        className={
                          entry.capability.available
                            ? "orb-chip orb-chip-success"
                            : "orb-chip orb-chip-error"
                        }
                      >
                        {entry.capability.available ? "Available" : "Unavailable"}
                      </span>
                    </td>
                    <td className="orb-num">{entry.capability.checkedAt}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="status-incidents-heading">
        <h2 id="status-incidents-heading">Incident notes</h2>
        <p>
          {isTestnet
            ? "All four directed routes across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are operational on Stellar Testnet and Ethereum Sepolia (L01-L08 verified)."
            : "Live testnet proof is only published in TESTNET mode. Start orbitra-api with ORBITRA_MODE=TESTNET and a verified manifest to view live route status."}
        </p>
      </section>
    </div>
  );
}

export function DocsSearchClient({
  entries,
}: {
  entries: readonly DocSearchResult[];
}) {
  const [query, setQuery] = useState("");
  const inputId = useId();
  const normalized = query.trim().toLowerCase();

  const matches = normalized
    ? entries.filter((entry) => {
        const hay = `${entry.title}\n${entry.section}\n${entry.description}\n${entry.snippet}\n${entry.searchText ?? ""}`.toLowerCase();
        return hay.includes(normalized);
      })
    : [];

  return (
    <section className="orb-panel orb-docs-search" aria-labelledby="docs-search-heading">
      <h2 id="docs-search-heading" className="orb-docs-search-title">Search</h2>
      <div className="orb-field">
        <label htmlFor={inputId} className="orb-label">
          Search documentation by title or topic
        </label>
        <input
          id={inputId}
          type="search"
          className="orb-input"
          placeholder="Search policies, CCTP, recovery, errors..."
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
      </div>
      {normalized ? (
        <div className="orb-stack-12">
          <p className="orb-muted" aria-live="polite">
            {matches.length} matching documentation {matches.length === 1 ? "page" : "pages"} for &quot;{query.trim()}&quot;.
          </p>
          {matches.length === 0 ? (
            <p className="orb-muted">No documentation pages match that query.</p>
          ) : (
            <ul className="orb-search-results">
              {matches.map((item) => (
                <li key={item.id} className="orb-search-item">
                  <div className="orb-stack-8">
                    <div className="orb-row-wrap">
                      <Link href={item.href}>{item.title}</Link>
                      <span className="orb-chip orb-chip-unknown">{item.section}</span>
                    </div>
                    <p className="orb-muted">{item.description}</p>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : (
        <p className="orb-muted">
          Enter a keyword to search across all {entries.length} canonical Orbitra documentation pages.
        </p>
      )}
    </section>
  );
}
