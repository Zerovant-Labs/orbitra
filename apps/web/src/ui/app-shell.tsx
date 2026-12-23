"use client";

/*
 * Orbitra authenticated app shell (reference sidebar / topbar / env bar presentation).
 *
 * Stable API for view authors (import from "../app-shell" inside src/ui/views/*):
 *   AppShellProvider            re-export of the real TreasuryProvider wrapper (controls.tsx)
 *   AppFrame({title, description, actions?, requireMembership?, children})
 *       Replaces WorkspaceFrame. Renders sidebar nav (grouped, icons, approvals/recovery
 *       counts), topbar (breadcrumb, mode pill, theme toggle, role badge, wallet avatar),
 *       treasury picker dialog, mobile drawer, status header line, page head (h1 + actions),
 *       LOCAL fixture controls / TESTNET session strip, toast, simulated-state banners,
 *       membership gate, loading/error states and the wallet confirmation host.
 *       Behavior and test ids are the same as WorkspaceFrame (same labels, same gates).
 *   GuardedNotice({guardResult}) reference-styled replacement for GuardedActionNotice
 *   FeedbackBanner({stateKey,nextStep?}) reference-styled WorkspaceFeedbackBanner
 *   APP_NAV_GROUPS              nav definition (label, href, icon)
 * Page content goes in `children`; use primitives from "./primitives" (Card, Table, ...).
 * `.app-content` is the page's <main id="main-content"> (skip link target).
 */

import { PageSkeleton } from "./skeleton";
import { openCommandMenu } from "./command-menu";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useId, useState, type ReactNode } from "react";
import {
  SCREEN_STATES,
  canRoleSatisfyPermission,
  sanitizeReturnPath,
  type PermissionGroup,
  useTreasury,
  type ActionGuardResult,
  type NetworkId,
  type Role,
  type ScreenStateKey,
} from "../client";
import { AppShellProvider as RealAppShellProvider, WorkspaceConfirmationHost } from "../controls";
import { GlobalWalletPickerDialog } from "../components/wallet-panel";
import { WalletTopTrigger } from "./wallet-top-trigger";
import {
  AlertBox,
  Brand,
  Button,
  IconButton,
  ButtonLink,
  Dialog,
  Icon,
  Pill,
  Toast,
  ThemeToggle,
  statusTone,
} from "./primitives";

export const AppShellProvider = RealAppShellProvider;

export interface AppNavItem {
  label: string;
  href: string;
  icon: string;
  /** UI-only visibility hint; server authorization stays authoritative. */
  permission: PermissionGroup;
  /** One line shown on the All features page. */
  desc: string;
  /** Rendered as an icon link in the sidebar footer instead of a row. */
  foot?: boolean;
}

/**
 * `flat` groups are always listed in the sidebar; the others share one open slot, so it never needs to scroll.
 * Groups with an `icon` are also linked from the Overview strip.
 */
export const APP_NAV_GROUPS: readonly {
  label: string;
  icon?: string;
  navIcon?: string;
  flat?: boolean;
  items: readonly AppNavItem[];
}[] = [
  {
    label: "Home",
    flat: true,
    items: [
      { label: "Overview", href: "/app", permission: "PUBLIC", icon: "grid", desc: "Balances, commitments and items that need action." },
      { label: "All features", href: "/app/features", permission: "PUBLIC", icon: "spark", desc: "Every screen in the workspace, with what it does." },
      { label: "Onboarding", href: "/app/onboarding", permission: "PUBLIC", icon: "wallet", desc: "Connect a testnet wallet and set up a treasury.", foot: true },
      { label: "Settings", href: "/app/settings", permission: "MEMBER", icon: "settings", desc: "Members, session, theme and pause controls.", foot: true },
    ],
  },
  {
    label: "Move money",
    flat: true,
    items: [
      { label: "Transfers", href: "/app/transfers", permission: "MEMBER", icon: "transfer", desc: "Create and track cross-chain transfer intents." },
      { label: "Approvals", href: "/app/approvals", permission: "HUMAN", icon: "checkcircle", desc: "Review the exact effect of a request, then approve or reject." },
      { label: "Recovery", href: "/app/recovery", permission: "HUMAN", icon: "recovery", desc: "Reclaim funds held when a destination action did not run." },
    ],
  },
  {
    label: "Rules",
    navIcon: "shield",
    items: [
      { label: "Policies", href: "/app/policies", permission: "MEMBER", icon: "shield", desc: "Spending limits, allowed routes and approval quorums." },
      { label: "Accounts", href: "/app/accounts", permission: "MEMBER", icon: "wallet", desc: "Linked wallets and the age of each balance." },
      { label: "Agents", href: "/app/agents", permission: "MEMBER", icon: "users", desc: "Bounded agents that propose transfers for human approval." },
    ],
  },
  {
    label: "Records",
    navIcon: "audit",
    items: [
      { label: "Ledger", href: "/app/ledger", permission: "HUMAN", icon: "ledger", desc: "Movements and fees reconciled per asset." },
      { label: "Audit", href: "/app/audit", permission: "HUMAN", icon: "audit", desc: "Who authorized each change, and when." },
      { label: "Evidence", href: "/app/evidence", permission: "HUMAN", icon: "audit", desc: "Signed evidence, its sources and who may read it." },
    ],
  },
  {
    label: "Treasury",
    icon: "layers",
    items: [
      { label: "Treasuries", href: "/app/treasuries", permission: "MEMBER", icon: "layers", desc: "Switch, create, pause and fund treasuries." },
      { label: "Funding pools", href: "/app/funding", permission: "HUMAN", icon: "wallet", desc: "Contributor mandates, shares and reserve floors." },
      { label: "Inbound", href: "/app/inbound", permission: "HUMAN", icon: "transfer", desc: "Match incoming USDC before it is credited." },
      { label: "Settlement", href: "/app/settlement", permission: "HUMAN", icon: "ledger", desc: "Multi-leg plans approved by digest." },
    ],
  },
  {
    label: "Risk and control",
    icon: "shield",
    items: [
      { label: "Governance", href: "/app/governance", permission: "HUMAN", icon: "shield", desc: "Admin quorum, delayed changes, pauses and upgrades." },
      { label: "Limits", href: "/app/limits", permission: "HUMAN", icon: "ledger", desc: "Spend caps, shared pools, holds and exceptions." },
      { label: "Risk", href: "/app/risk", permission: "HUMAN", icon: "shield", desc: "Outstanding exposure and risk holds." },
      { label: "Valuation and stress", href: "/app/exposure", permission: "HUMAN", icon: "ledger", desc: "Liabilities, concentration and liquidity stress." },
      { label: "Qualification", href: "/app/qualifications", permission: "HUMAN", icon: "checkcircle", desc: "Whether a new protocol or corridor may be used." },
      { label: "Incidents", href: "/app/incidents", permission: "HUMAN", icon: "audit", desc: "Operational incident records." },
    ],
  },
  {
    label: "Automation",
    icon: "spark",
    items: [
      { label: "Agent tools", href: "/app/agent-tools", permission: "MEMBER", icon: "users", desc: "Read and proposal tools that never move money." },
      { label: "Mandates", href: "/app/mandates", permission: "MEMBER", icon: "users", desc: "Rolling limits and signed decisions for agents." },
      { label: "Forecasts", href: "/app/forecasts", permission: "HUMAN", icon: "ledger", desc: "Advisory balance forecasts scored against outcomes." },
      { label: "Routing", href: "/app/routing", permission: "HUMAN", icon: "activity", desc: "Compare route fees and provider outcomes." },
    ],
  },
  {
    label: "Trade and payables",
    icon: "ledger",
    items: [
      { label: "Invoices", href: "/app/invoices", permission: "HUMAN", icon: "ledger", desc: "Payables bound to supplier, amount and due date." },
      { label: "Suppliers", href: "/app/suppliers", permission: "HUMAN", icon: "users", desc: "Payees verified before any payment." },
      { label: "Order controls", href: "/app/orders", permission: "HUMAN", icon: "checkcircle", desc: "Orders, milestones, holds and disputes." },
      { label: "Enterprise", href: "/app/enterprise", permission: "MEMBER", icon: "layers", desc: "Recurring proposals, payroll, ERP imports and webhooks." },
    ],
  },
];

const EXTRA_CRUMBS: Record<string, string> = {
  "/app/policies/new": "New policy",
  "/app/transfers/new": "New transfer",
};

const NAV_ITEMS = APP_NAV_GROUPS.flatMap((g) => g.items);

/** Longest-prefix route match; unknown /app routes default to allowed (page-level guards still apply). */
export function routeAllowedForRole(pathname: string, role: Role): boolean {
  const hit = NAV_ITEMS.filter((i) => pathname === i.href || pathname.startsWith(`${i.href}/`)).sort(
    (a, b) => b.href.length - a.href.length,
  )[0];
  return !hit || canRoleSatisfyPermission(role, hit.permission);
}

function crumbFor(pathname: string): string {
  if (EXTRA_CRUMBS[pathname]) return EXTRA_CRUMBS[pathname];
  for (const g of APP_NAV_GROUPS) {
    for (const it of g.items) {
      if (it.href === pathname) return it.label;
    }
  }
  if (pathname.startsWith("/app/transfers/")) return "Transfer details";
  return "Workspace";
}

export function GuardedNotice({ guardResult }: { guardResult: ActionGuardResult }) {
  if (guardResult.allowed) return null;
  return (
    <AlertBox title={guardResult.reason} tone="warn">
      {guardResult.nextStep}
    </AlertBox>
  );
}

export function FeedbackBanner({ stateKey, nextStep }: { stateKey: ScreenStateKey; nextStep?: string }) {
  const tone: "" | "warn" | "error" =
    stateKey === "error" || stateKey === "forbidden" || stateKey === "rejected"
      ? "error"
      : stateKey === "stale" ||
        stateKey === "partial" ||
        stateKey === "expired" ||
        stateKey === "network" ||
        stateKey === "unknown"
      ? "warn"
      : "";
  return (
    <AlertBox
      title={SCREEN_STATES[stateKey]}
      tone={tone}
      role={stateKey === "error" || stateKey === "forbidden" ? "alert" : "status"}
    >
      {nextStep}
    </AlertBox>
  );
}

export function AppFrame({
  title,
  description,
  actions,
  requireMembership = true,
  children,
}: {
  title: string;
  description: string;
  actions?: ReactNode;
  requireMembership?: boolean;
  children: ReactNode;
}) {
  const pathname = usePathname() || "/app";
  const {
    state,
    activeTreasury,
    setRole,
    setWalletConnected,
    setActiveNetwork,
    setSimulatedState,
    switchTreasury,
    refreshObservations,
    clearToast,
    resetFixtures,
    walletController,
    walletPickerOpen,
    openWalletPicker,
    closeWalletPicker,
  } = useTreasury();
  // Onboarding keeps its forms mounted; every other screen waits for the first answer from the API.
  const dataPending = state.load.status === "loading" && pathname !== "/app/onboarding";
  const loadFailed = state.load.status === "error" && pathname !== "/app/onboarding";

  const roleSelectId = useId();
  const netSelectId = useId();
  const simSelectId = useId();
  const treasurySelectId = useId();

  const [drawerOpen, setDrawerOpen] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);

  useEffect(() => {
    setDrawerOpen(false);
  }, [pathname]);

  useEffect(() => {
    if (!drawerOpen) return;
    const opener = document.activeElement as HTMLElement | null;
    const drawer = document.getElementById("sidebar");
    drawer?.querySelector<HTMLElement>(".workspace-picker")?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setDrawerOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      if (drawer?.contains(document.activeElement)) opener?.focus();
    };
  }, [drawerOpen]);

  const membershipValid =
    state.walletConnected &&
    state.sessionAuthenticated &&
    state.role !== "PUBLIC" &&
    state.simulatedState !== "disconnected";

  const approvalsCount = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId && i.intent.status === "AWAITING_APPROVAL").length;
  const recoveryCount = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId && i.intent.status === "RECOVERABLE").length;
  const counts: Record<string, number> = {
    "/app/approvals": approvalsCount,
    "/app/recovery": recoveryCount,
  };

  const isActive = (href: string) =>
    href === "/app" ? pathname === "/app" : pathname === href || pathname.startsWith(`${href}/`);
  const navLink = (item: AppNavItem, iconOnly = false) => {
    const name = iconOnly ? { "aria-label": item.label, title: item.label } : {};
    if (!canRoleSatisfyPermission(state.role, item.permission)) {
      return (
        <span
          key={item.href}
          className="navitem disabled"
          aria-disabled="true"
          {...(iconOnly ? { role: "img", "aria-label": `${item.label} (not available)` } : {})}
          title={iconOnly ? `${item.label}: not available to role ${state.role}` : `Not available to role ${state.role}`}
        >
          <Icon name={item.icon} />
          {iconOnly ? null : <span>{item.label}</span>}
        </span>
      );
    }
    const active = isActive(item.href);
    const count = counts[item.href];
    return (
      <Link
        key={item.href}
        href={item.href}
        className={`navitem ${active ? "active" : ""}`.trim()}
        aria-current={active ? "page" : undefined}
        {...name}
      >
        <Icon name={item.icon} />
        {iconOnly ? null : <span>{item.label}</span>}
        {count !== undefined ? <span className="count">{count}</span> : null}
      </Link>
    );
  };

  const treasuryName = activeTreasury?.name ?? "No treasury";
  const isLocal = state.mode === "LOCAL";

  return (
    <div className="app-layout">
      <div className={`backdrop ${drawerOpen ? "open" : ""}`.trim()} onClick={() => setDrawerOpen(false)} />
      <aside
        className={`app-sidebar ${drawerOpen ? "open" : ""}`.trim()}
        id="sidebar"
        aria-label="Workspace navigation"
        data-lenis-prevent
      >
        <Brand />
        <button
          type="button"
          className="workspace-picker"
          onClick={() => setPickerOpen(true)}
          aria-label={`${treasuryName} ${isLocal ? "Fixture workspace" : "Testnet workspace"}, switch treasury`}
        >
          <span className="workspace-letter">{treasuryName.slice(0, 1).toUpperCase()}</span>
          <div>
            <strong>{treasuryName}</strong>
            <small>{isLocal ? "Fixture workspace" : "Testnet workspace"}</small>
          </div>
          <Icon name="chevron" size={16} />
        </button>

        <nav aria-label="Treasury workspace">
          {APP_NAV_GROUPS.map((group) => {
            const Group = group.flat ? "div" : "details";
            const holdsPage = group.items.some((i) => isActive(i.href));
            return (
              <Group
                className="nav-group"
                key={group.label}
                {...(group.flat ? {} : { name: "app-nav", open: holdsPage || undefined })}
              >
                {!group.flat ? (
                  <summary className="navitem">
                    <Icon name={group.icon ?? group.navIcon ?? "grid"} />
                    <span>{group.label}</span>
                    <Icon name="chevron" size={14} />
                  </summary>
                ) : group.label !== "Home" ? (
                  <div className="nav-label">{group.label}</div>
                ) : null}
                {group.items.filter((i) => !i.foot).map((item) => navLink(item))}
              </Group>
            );
          })}
        </nav>

        <div className="sidebar-bottom">
          {NAV_ITEMS.filter((i) => i.foot).map((item) => navLink(item, true))}
          <Link href="/docs" className="navitem" aria-label="Documentation" title="Documentation">
            <Icon name="book" />
          </Link>
          <Link href="/" className="navitem" aria-label="Product site" title="Product site">
            <Icon name="home" />
          </Link>
        </div>
      </aside>

      <div className="app-main">
        <header className="app-top">
          <div className="flex app-top-left">
            <button
              type="button"
              className="btn icon ghost mobile-only"
              aria-label="Open workspace navigation"
              aria-expanded={drawerOpen}
              aria-controls="sidebar"
              onClick={() => setDrawerOpen((v) => !v)}
            >
              <Icon name="menu" size={18} />
            </button>
            <div className="breadcrumb">
              <Link href="/app">Workspace</Link>
              <span>/</span>
              <span>{crumbFor(pathname)}</span>
            </div>
          </div>
          <div className="right">
            <Pill tone="brand">{isLocal ? "LOCAL FIXTURES" : "TESTNET"}</Pill>
            <IconButton icon="search" label="Search pages (Cmd/Ctrl+K)" onClick={openCommandMenu} />
            <ThemeToggle />
            {/* One account control: signed out it opens wallet setup, signed in it opens settings. */}
            {state.role === "PUBLIC" ? (
              <button type="button" className="btn s" onClick={openWalletPicker} aria-label="Not signed in. Open wallet setup">
                <Icon name="users" size={14} />
                <span className="role-label">Sign in</span>
              </button>
            ) : (
              <Link href="/app/settings" className="btn s" aria-label={`Role ${state.role}. Open settings`} title="Account and settings">
                <Icon name="users" size={14} />
                <span className="role-label">{state.role}</span>
              </Link>
            )}
            <WalletTopTrigger
              connected={Boolean(walletController?.getSnapshot().activeScope) || state.walletConnected}
              address={walletController?.getSnapshot().activeScope?.address || state.activeAddress}
              networkId={walletController?.getSnapshot().activeScope?.networkId || state.activeNetwork}
              networkMatched={walletController?.getSnapshot().activeScope?.networkMatched ?? true}
              onClick={openWalletPicker}
            />
          </div>
        </header>

        <main className="app-content" id="main-content" tabIndex={-1}>
          <div className="app-head">
            <div>
              <h1>{title}</h1>
              <p>{description}</p>
            </div>
            <div className="flex wraprow">{actions}</div>
          </div>

          <div className="stack" style={{ marginBottom: 18 }}>
            

            {state.simulatedState !== "normal" ? (
              <FeedbackBanner
                stateKey={state.simulatedState}
                nextStep={
                  state.simulatedState === "stale"
                    ? "Use Refresh observations before preparing or signing."
                    : state.simulatedState === "unknown"
                    ? "Inspect original hash in Transfers; do not resend."
                    : undefined
                }
              />
            ) : null}
            {state.load.failed.length > 0 ? (
              <FeedbackBanner
                stateKey="partial"
                nextStep={`Could not load: ${state.load.failed.join(", ")}. Those records may be missing or out of date. Refresh before relying on them.`}
              />
            ) : null}
            {state.load.forbidden.length > 0 ? (
              <FeedbackBanner stateKey="forbidden" nextStep={`Your role cannot read: ${state.load.forbidden.join(", ")}.`} />
            ) : null}
          </div>

          {dataPending ? (
            <PageSkeleton label={SCREEN_STATES.loading} stats={pathname === "/app"} />
          ) : loadFailed ? (
            <section className="card stack">
              <FeedbackBanner stateKey="error" nextStep="The Orbitra service did not answer. Retry or check Service status." />
              <div>
                <Button onClick={() => window.location.reload()}>Try again</Button>
              </div>
            </section>
          ) : requireMembership && !membershipValid ? (
            <section className="card" aria-labelledby="membership-gate-h">
              <div className="empty">
                <div className="iconbox">
                  <Icon name="lock" size={23} />
                </div>
                <h3 id="membership-gate-h">Session authentication required</h3>
                <div style={{ maxWidth: 460, margin: "9px auto 18px", textAlign: "left" }}>
                  <FeedbackBanner
                    stateKey={state.role === "PUBLIC" && state.walletConnected ? "forbidden" : "disconnected"}
                    nextStep="Open Onboarding to authenticate your wallet and confirm active treasury membership before viewing private records."
                  />
                </div>
                <ButtonLink
                  variant="primary"
                  href={`/app/onboarding?returnTo=${encodeURIComponent(sanitizeReturnPath(pathname))}`}
                >
                  Open onboarding <Icon name="arrow" />
                </ButtonLink>
              </div>
            </section>
          ) : !routeAllowedForRole(pathname, state.role) ? (
            <section className="card" aria-labelledby="route-denied-h">
              <div className="empty">
                <div className="iconbox">
                  <Icon name="lock" size={23} />
                </div>
                <h3 id="route-denied-h">Not available to role {state.role}</h3>
                <div style={{ maxWidth: 460, margin: "9px auto 18px", textAlign: "left" }}>
                  <FeedbackBanner
                    stateKey="forbidden"
                    nextStep="Switch to an authorized role or ask a treasury admin. The server enforces access independently."
                  />
                </div>
                <ButtonLink variant="primary" href="/app">
                  Back to overview <Icon name="arrow" />
                </ButtonLink>
              </div>
            </section>
          ) : state.simulatedState === "loading" ? (
            <PageSkeleton stats={pathname === "/app"} />
          ) : state.simulatedState === "error" ? (
            <section className="card stack">
              <FeedbackBanner stateKey="error" nextStep="Retry loading or check /status for service health." />
              <div>
                <Button onClick={() => setSimulatedState("normal")}>Try again</Button>
              </div>
            </section>
          ) : (
            <div className="stack">{children}</div>
          )}

          {/* Session and fixture controls sit below the work, not above it. */}
          <details className="workbench" open={state.simulatedState !== "normal" || undefined}>
              <summary>
                <Icon name="alert" size={16} />
                <b>{isLocal ? "Local fixture workspace" : "Live testnet workspace"}</b>
                <span className="small">
                  {isLocal
                    ? "No live testnet funds move and no published testnet proof exists yet."
                    : "Stellar Testnet and Ethereum Sepolia. Test assets only."}
                </span>
                <Pill tone={state.walletConnected ? "success" : "error"}>
                  {state.walletConnected ? `Wallet: ${state.activeNetwork}` : "Wallet disconnected"}
                </Pill>
                {activeTreasury?.paused ? <Pill tone="warn">Transfers paused</Pill> : null}
                <span className="flex num small">
                  <Icon name="clock" size={13} /> Last observed: {state.lastObservedAt}
                </span>
                <span className="workbench-toggle">{isLocal ? "Fixture controls" : "Session"}</span>
              </summary>
            {isLocal ? (
              <section className="card" aria-label="Workspace session and state controls">
                <div className="between wraprow">
                  <div className="flex wraprow" style={{ alignItems: "flex-end" }}>
                    <div className="field">
                      <label htmlFor={roleSelectId}>Actor role</label>
                      <select id={roleSelectId} value={state.role} onChange={(e) => setRole(e.target.value as Role)}>
                        <option value="ADMIN">ADMIN</option>
                        <option value="OPERATOR">OPERATOR</option>
                        <option value="AUDITOR">AUDITOR</option>
                        <option value="DEVELOPER">DEVELOPER</option>
                        <option value="AGENT">AGENT</option>
                        <option value="PUBLIC">PUBLIC</option>
                      </select>
                    </div>
                    <div className="field">
                      <label htmlFor={netSelectId}>Wallet network</label>
                      <select
                        id={netSelectId}
                        value={state.activeNetwork}
                        onChange={(e) => setActiveNetwork(e.target.value as NetworkId)}
                      >
                        <option value="stellar:testnet">stellar:testnet</option>
                        <option value="eip155:11155111">eip155:11155111</option>
                      </select>
                    </div>
                    <div className="field">
                      <label htmlFor={treasurySelectId}>Active treasury</label>
                      <select
                        id={treasurySelectId}
                        value={state.activeTreasuryId}
                        onChange={(e) => switchTreasury(e.target.value)}
                      >
                        {state.treasuries.map((t) => (
                          <option key={t.id} value={t.id}>
                            {t.name} ({t.paused ? "Paused" : "Active"})
                          </option>
                        ))}
                      </select>
                    </div>
                    <div className="field">
                      <label htmlFor={simSelectId}>Screen state</label>
                      <select
                        id={simSelectId}
                        value={state.simulatedState}
                        onChange={(e) => setSimulatedState(e.target.value as "normal" | ScreenStateKey)}
                      >
                        <option value="normal">normal (fixture data)</option>
                        <option value="loading">loading</option>
                        <option value="empty">empty</option>
                        <option value="error">error</option>
                        <option value="stale">stale</option>
                        <option value="partial">partial</option>
                        <option value="forbidden">forbidden</option>
                        <option value="disconnected">disconnected</option>
                        <option value="network">network</option>
                        <option value="unknown">unknown</option>
                        <option value="rejected">rejected</option>
                        <option value="expired">expired</option>
                      </select>
                    </div>
                  </div>
                  <div className="flex wraprow">
                    <Button size="s" onClick={() => setWalletConnected(!state.walletConnected)}>
                      {state.walletConnected ? "Disconnect wallet" : "Connect wallet"}
                    </Button>
                    <Button size="s" onClick={refreshObservations}>
                      Refresh observations
                    </Button>
                    <Button size="s" onClick={resetFixtures}>
                      Reset fixtures
                    </Button>
                  </div>
                </div>
              </section>
            ) : (
              <section className="card" aria-label="Testnet session status">
                <div className="between wraprow">
                  <div className="flex wraprow">
                    <Pill tone="brand">TESTNET</Pill>
                    <span className="small" style={{ overflowWrap: "anywhere" }}>
                      {state.sessionAuthenticated
                        ? `Signed in as ${state.activeAddress} (${state.role})`
                        : "Sign in with Varial (formerly Freighter) or MetaMask to access live treasury state."}
                    </span>
                  </div>
                  {state.sessionAuthenticated ? (
                    <Button size="s" onClick={refreshObservations}>
                      Refresh observations
                    </Button>
                  ) : null}
                </div>
              </section>
            )}

            </details>
          <div className="notice-footer between wraprow">
            <span>
              {isLocal
                ? "Local fixtures. Simulated values, no wallet or API connection."
                : "Unaudited testnet. Funds shown are test assets; transfers may be irreversible."}
            </span>
            <span>
              <Link className="textlink" href="/status">
                Service status
              </Link>{" "}
              &middot;{" "}
              <Link className="textlink" href="/security">
                Security
              </Link>
            </span>
          </div>
        </main>
      </div>

      {state.toast ? <Toast message={state.toast} onDismiss={clearToast} /> : null}

      <Dialog open={pickerOpen} onClose={() => setPickerOpen(false)} title="Switch treasury">
        {state.treasuries.length === 0 ? (
          <p className="small">No treasuries available yet. Create one from Onboarding.</p>
        ) : (
          <div className="route-list">
            {state.treasuries.map((t) => (
              <a
                key={t.id}
                href="#"
                onClick={(e) => {
                  e.preventDefault();
                  switchTreasury(t.id);
                  setPickerOpen(false);
                  setDrawerOpen(false);
                }}
                aria-current={t.id === state.activeTreasuryId ? "true" : undefined}
              >
                <span>{t.name}</span>
                <Pill tone={statusTone(t.paused ? "PAUSED" : "ACTIVE")}>{t.paused ? "Paused" : "Active"}</Pill>
              </a>
            ))}
          </div>
        )}
        <div style={{ marginTop: 14 }}>
          <ButtonLink href="/app/treasuries" size="s">
            Manage treasuries <Icon name="arrow" size={14} />
          </ButtonLink>
        </div>
      </Dialog>

      <GlobalWalletPickerDialog
        open={walletPickerOpen}
        onClose={closeWalletPicker}
        controller={walletController}
      />

      <WorkspaceConfirmationHost />
    </div>
  );
}
