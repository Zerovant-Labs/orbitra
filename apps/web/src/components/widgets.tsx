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
  label: _label,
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
      document.querySelectorAll<HTMLElement>(".docs-main .article h2, .docs-main .article h3"),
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
    <>
      {items.map((item) => (
        <a
          key={item.id}
          href={`#${item.id}`}
          data-scroll={item.id}
          data-depth={item.depth}
          className={active === item.id ? "is-active" : undefined}
          aria-current={active === item.id ? "location" : undefined}
          style={item.depth === 3 ? { paddingLeft: 12 } : undefined}
        >
          {item.text}
        </a>
      ))}
    </>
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
    <div className="doc-search" role="search">
      <label htmlFor={inputId} className="field-label">
        Search all {entries.length} documentation pages
      </label>
      <input
        id={inputId}
        type="search"
        placeholder="Search policies, CCTP, recovery, errors..."
        autoComplete="off"
        value={query}
        onChange={(event) => setQuery(event.target.value)}
      />
      <p className="orb-sr-only" aria-live="polite">
        {normalized
          ? `${matches.length} matching documentation ${matches.length === 1 ? "page" : "pages"} for "${query.trim()}".`
          : ""}
      </p>
      <div className={normalized ? "doc-results open" : "doc-results"} id="doc-results" data-lenis-prevent>
        {normalized && matches.length === 0 ? (
          <p className="search-row small">No documentation pages match that query.</p>
        ) : null}
        {matches.map((item) => (
          <Link key={item.id} href={item.href} className="search-row">
            <b>{item.title}</b>
            <small>
              {item.section} - {item.description}
            </small>
          </Link>
        ))}
      </div>
    </div>
  );
}
