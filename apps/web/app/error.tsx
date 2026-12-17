"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { Orbitra, OrbitraUnavailableError } from "@orbitra/sdk";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import type { CanonicalRouteEntry, DocSearchResult } from "../src/docs";

export function OrbitraLogoMark({ standalone = false }: { standalone?: boolean }) {
  return (
    <svg
      width="32"
      height="32"
      viewBox="0 0 32 32"
      fill="none"
      className="orb-brand-mark"
      aria-hidden={standalone ? undefined : true}
      role={standalone ? "img" : undefined}
      aria-label={standalone ? "Orbitra" : undefined}
    >
      <ellipse
        cx="16"
        cy="16"
        rx="12"
        ry="6.5"
        transform="rotate(-28 16 16)"
        stroke="currentColor"
        strokeWidth="2"
      />
      <ellipse
        cx="16"
        cy="16"
        rx="12"
        ry="6.5"
        transform="rotate(28 16 16)"
        stroke="currentColor"
        strokeWidth="2"
      />
      <rect
        x="13"
        y="13"
        width="6"
        height="6"
        fill="currentColor"
        stroke="currentColor"
        strokeWidth="2"
      />
    </svg>
  );
}

const HEADER_LINKS: readonly { label: string; href: string; isPrimaryAction?: boolean }[] = [
  { label: "Product", href: "/product" },
  { label: "How it works", href: "/how-it-works" },
  { label: "Integrations", href: "/integrations" },
  { label: "Developers", href: "/developers" },
  { label: "Docs", href: "/docs" },
  { label: "Security", href: "/security" },
  { label: "Launch testnet app", href: "/app", isPrimaryAction: true },
];

export function SiteHeaderNav() {
  const pathname = usePathname() || "/";
  const [menuOpen, setMenuOpen] = useState(false);
  const [themeMode, setThemeMode] = useState<"system" | "light" | "dark">("system");
  const toggleRef = useRef<HTMLButtonElement | null>(null);
  const drawerId = useId();
  const prevPathnameRef = useRef(pathname);

  useEffect(() => {
    const attr = document.documentElement.getAttribute("data-theme");
    if (attr === "light" || attr === "dark") {
      setThemeMode(attr);
    }
  }, []);

  const cycleTheme = useCallback(() => {
    const prefersDark =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-color-scheme: dark)")?.matches;
    const currentEffective =
      themeMode === "system" ? (prefersDark ? "dark" : "light") : themeMode;
    const next = currentEffective === "dark" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", next);
    setThemeMode(next);
  }, [themeMode]);

  useEffect(() => {
    if (prevPathnameRef.current !== pathname) {
      prevPathnameRef.current = pathname;
      setMenuOpen(false);
    }
  }, [pathname]);

  useEffect(() => {
    if (!menuOpen) {
      return;
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        setMenuOpen(false);
        toggleRef.current?.focus();
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [menuOpen]);

  function isActive(href: string): boolean {
    if (href === "/") {
      return pathname === "/";
    }
    if (href === "/docs") {
      return pathname === "/docs" || pathname.startsWith("/docs/");
    }
    if (href === "/app") {
      return pathname === "/app" || pathname.startsWith("/app/");
    }
    return pathname === href;
  }

  return (
    <header className="orb-header">
      <div className="orb-container orb-header-inner">
        <Link
          href="/"
          className="orb-brand"
          aria-current={pathname === "/" ? "page" : undefined}
        >
          <OrbitraLogoMark />
          <span>Orbitra</span>
        </Link>

        <nav className="orb-nav-desktop" aria-label="Primary">
          <ul className="orb-nav-list">
            {HEADER_LINKS.map((item) => (
              <li key={item.href}>
                <Link
                  href={item.href}
                  className={
                    item.isPrimaryAction
                      ? "orb-btn orb-btn-primary orb-btn-sm"
                      : "orb-nav-link"
                  }
                  aria-current={isActive(item.href) ? "page" : undefined}
                >
                  {item.label}
                </Link>
              </li>
            ))}
          </ul>
        </nav>

        <div className="orb-header-actions">
          <button
            type="button"
            className="orb-theme-toggle"
            onClick={cycleTheme}
            aria-label="Toggle color theme"
            title="Switch between light and dark theme"
          >
            <span aria-hidden="true">{themeMode === "light" ? "Light" : themeMode === "dark" ? "Dark" : "Theme"}</span>
          </button>

          <button
            ref={toggleRef}
            type="button"
            className="orb-menu-toggle"
            aria-expanded={menuOpen}
            aria-controls={drawerId}
            aria-label={menuOpen ? "Close navigation menu" : "Open navigation menu"}
            onClick={() => setMenuOpen((prev) => !prev)}
          >
            <span>{menuOpen ? "Close" : "Menu"}</span>
          </button>
        </div>
      </div>

      <nav
        id={drawerId}
        className="orb-mobile-drawer"
        aria-label="Mobile navigation"
        hidden={!menuOpen}
      >
        <ul className="orb-mobile-nav-list">
          <li>
            <Link
              href="/"
              className="orb-nav-link"
              aria-current={pathname === "/" ? "page" : undefined}
              onClick={() => setMenuOpen(false)}
            >
              Orbitra
            </Link>
          </li>
          {HEADER_LINKS.map((item) => (
            <li key={item.href}>
              <Link
                href={item.href}
                className={
                  item.isPrimaryAction ? "orb-btn orb-btn-primary" : "orb-nav-link"
                }
                aria-current={isActive(item.href) ? "page" : undefined}
                onClick={() => setMenuOpen(false)}
              >
                {item.label}
              </Link>
            </li>
          ))}
        </ul>
      </nav>
    </header>
  );
}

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
}: {
  code: string;
  language: string;
}) {
  return (
    <div className="orb-code-block">
      <div className="orb-code-header">
        <span className="orb-mono">{language}</span>
        <CopyCodeButton text={code} label="Copy" />
      </div>
      <pre className="orb-code-pre">
        <code>{code}</code>
      </pre>
    </div>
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
}: {
  routes: readonly CanonicalRouteEntry[];
}) {
  const [networkFilter, setNetworkFilter] = useState<string>("all");
  const [providerFilter, setProviderFilter] = useState<string>("all");
  const [selectedRouteId, setSelectedRouteId] = useState<string>(
    routes[0]?.capability.route ?? ""
  );
  const filterId = useId();

  const filtered = routes.filter((entry) => {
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
    routes[0];

  return (
    <div className="orb-stack-24">
      <section className="orb-panel orb-reactive-card" aria-labelledby="integrations-filter-heading">
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <div className="orb-stack-8">
            <h2 id="integrations-filter-heading">Network filter</h2>
            <p className="orb-muted" aria-live="polite">
              Showing {filtered.length} of {routes.length} documented testnet routes. All routes remain unavailable until live proof closes.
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
            { id: "LAYERZERO_OFT", label: "LayerZero OFT" },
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
                            <span className="orb-chip orb-chip-error">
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
                  <span>{inspected.blocker} (Live tx omitted)</span>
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
  const [loading, setLoading] = useState(false);
  const [apiState, setApiState] = useState<EndpointCheckState>({
    status: "UNKNOWN",
    detail: "No live API observation in local static mode. Unknown means we lack recent evidence.",
    checkedAt: initialCheckedAt,
  });
  const [indexingState, setIndexingState] = useState<EndpointCheckState>({
    status: "UNKNOWN",
    detail: "Indexer checkpoints unavailable in ORBITRA_MODE=LOCAL.",
    checkedAt: initialCheckedAt,
  });
  const [sdkNotice, setSdkNotice] = useState<string>(
    "Foundation SDK client returns DEPENDENCY_UNAVAILABLE in local mode."
  );
  const [latencyMs, setLatencyMs] = useState<number | null>(null);
  const [specDigest, setSpecDigest] = useState<string | null>(null);

  const refreshStatus = useCallback(async () => {
    setLoading(true);
    const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
    const nowIso = new Date().toISOString().replace(/\.\d{3}Z$/, "Z");

    try {
      const sdk = new Orbitra();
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
      const [healthRes, readyRes] = await Promise.all([
        fetch("/healthz", { cache: "no-store", signal: AbortSignal.timeout(4000) }),
        fetch("/readyz", { cache: "no-store", signal: AbortSignal.timeout(4000) }),
      ]);
      const elapsed = Math.max(
        1,
        Math.round((typeof performance !== "undefined" ? performance.now() : Date.now()) - t0)
      );
      setLatencyMs(elapsed);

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
          detail: "Live API endpoints (/healthz, /readyz) did not return JSON in local web mode. Unknown means we lack recent evidence.",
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
        detail: "Could not reach backend API in local mode. Unknown means we lack recent evidence.",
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
  }, []);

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
          <span className="orb-chip orb-chip-unknown">No published testnet proof yet.</span>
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
          Local configuration disables all cross-chain routes until live testnet proof and operator sign-off are published.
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
              {routes.map((entry) => {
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
                      <span className="orb-chip orb-chip-error">Unavailable</span>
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
          No published testnet proof yet. Open release blockers B01 through B04 gate Circle CCTP, LayerZero OFT, Axelar ITS, and host verification.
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
    <section className="orb-panel" aria-labelledby="docs-search-heading">
      <h2 id="docs-search-heading">Search</h2>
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

export default function GlobalError({
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  return (
    <div className="orb-container">
      <section className="orb-panel" aria-labelledby="global-error-heading">
        <span className="orb-chip orb-chip-error">Error boundary</span>
        <h1 id="global-error-heading">We could not load these records.</h1>
        <p className="orb-lead">
          We could not load these records. Try again or return to the Orbitra home page.
        </p>
        <div className="orb-row-wrap">
          <button type="button" className="orb-btn orb-btn-primary" onClick={reset}>
            Try again
          </button>
          <Link href="/" className="orb-btn orb-btn-secondary">
            Return home
          </Link>
        </div>
      </section>
    </div>
  );
}
