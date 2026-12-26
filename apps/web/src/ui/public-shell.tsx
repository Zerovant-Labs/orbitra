"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { DISCLAIMER } from "../disclaimer";
import { CommandMenu, openCommandMenu, type CommandSection } from "./command-menu";
import { Icon, Pill } from "./home/icon";
import {  EthMark, StellarMark } from "./home/orbit-art";
import "./public.css";
import { ThemeToggle } from "./primitives";

export interface PublicShellProps {
  children: ReactNode;
  mode: string;
  navItems: readonly { label: string; href: string; isPrimaryAction?: boolean }[];
  footerGroups: readonly { title: string; links: readonly { label: string; href: string }[] }[];
  docLinks: CommandSection["links"];
}

const WORKSPACE_LINKS = [
  ["Overview", ""], ["Onboarding", "/onboarding"], ["Treasuries", "/treasuries"], ["Accounts", "/accounts"],
  ["Policies", "/policies"], ["New policy", "/policies/new"], ["Agents", "/agents"], ["Transfers", "/transfers"],
  ["New transfer", "/transfers/new"], ["Approvals", "/approvals"], ["Recovery", "/recovery"], ["Ledger", "/ledger"],
  ["Invoices", "/invoices"], ["Suppliers", "/suppliers"], ["Incidents", "/incidents"],
  ["Audit", "/audit"], ["Settings", "/settings"],
  ["Governance", "/governance"], ["Limits", "/limits"], ["Risk", "/risk"], ["Evidence", "/evidence"], ["Agent tools", "/agent-tools"],
  ["Funding pools", "/funding"], ["Forecasts", "/forecasts"], ["Routing", "/routing"], ["Qualification", "/qualifications"],
  ["Valuation and stress", "/exposure"], ["Mandates", "/mandates"], ["Inbound", "/inbound"], ["Settlement", "/settlement"],
  ["Order controls", "/orders"], ["Enterprise", "/enterprise"], ["All features", "/features"],
].map(([label, path]) => ({ label, href: `/app${path}` }));

function Logo() {
  return (
    <Link href="/" className="brand">
      <span className="mark" aria-hidden="true" />
      <span>
        tallyrail<span className="accent">.</span>
      </span>
    </Link>
  );
}

const NAV_GLYPHS: Record<string, string> = {
  "/product": "M12 3l2.2 6.3L20.5 12l-6.3 2.7L12 21l-2.2-6.3L3.5 12l6.3-2.7z",
  "/how-it-works": "M5 6a2 2 0 1 0 .1 0M19 18a2 2 0 1 0 .1 0M7 8h8a3 3 0 0 1 0 6H9a3 3 0 0 0 0 6h8",
  "/integrations": "M9 7H7a5 5 0 0 0 0 10h2M15 7h2a5 5 0 0 1 0 10h-2M8 12h8",
  "/developers": "M8 8l-4 4 4 4M16 8l4 4-4 4M13.5 5l-3 14",
  "/docs": "M5 4h9l5 5v11H5zM14 4v5h5M8.5 13h7M8.5 16.5h5",
  "/security": "M12 3l8 3v6c0 4.5-3.4 7.7-8 9-4.6-1.3-8-4.5-8-9V6zM8.8 12l2.3 2.3 4.3-4.6",
};

export function PublicShell({ children, mode, navItems, footerGroups, docLinks }: PublicShellProps) {
  const pathname = usePathname() || "/";
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const [query, setQuery] = useState("");
  const [scrolled, setScrolled] = useState(false);

  useEffect(() => {
    if (dialogRef.current?.open) dialogRef.current.close();
  }, [pathname]);

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 12);
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);

  const routes = [
    ...new Map(
      [{ label: "Home", href: "/" }, ...navItems, ...footerGroups.flatMap((g) => g.links)].map((r) => [r.href, r]),
    ).values(),
  ];
  const commandMenu = (
    <CommandMenu
      sections={[
        { title: "Public website", links: routes.filter((r) => r.href.startsWith("/") && !/^\/(app|docs\/)/.test(r.href)) },
        { title: "Treasury workspace", links: WORKSPACE_LINKS },
        { title: "Documentation", links: docLinks },
      ]}
    />
  );

  // Workspace routes render their own application shell.
  if (pathname === "/app" || pathname.startsWith("/app/")) {
    // Known workspace pages put <main id="main-content"> on their content column, so "Skip to content" passes the sidebar.
    const known = pathname === "/app" || WORKSPACE_LINKS.some((l) => l.href !== "/app" && (pathname === l.href || pathname.startsWith(`${l.href}/`)));
    const Wrap = known ? "div" : "main";
    return (
      <Wrap id={known ? undefined : "main"} tabIndex={known ? undefined : -1}>
        {children}
        {commandMenu}
      </Wrap>
    );
  }

  const links = navItems.filter((n) => !n.isPrimaryAction);
  const primary = navItems.find((n) => n.isPrimaryAction);
  const isActive = (href: string) =>
    href === "/docs" ? pathname === "/docs" || pathname.startsWith("/docs/") : pathname === href;
  const testnet = mode === "TESTNET";
  const needle = query.trim().toLowerCase();
  const openMenu = () => {
    setQuery("");
    dialogRef.current?.showModal();
  };

  return (
    <>
      <aside className="sitebanner" aria-label="Environment notice">
        <strong>{DISCLAIMER}</strong>
        {pathname === "/" ? (
          <>
            <span>
              {testnet
                ? "Recorded testnet transactions: CCTP V2, OFT V2 and Axelar ITS. Dates differ; see each record."
                : "CCTP transfers verified on testnet, Stellar to Sepolia and back. This preview runs on sample data."}
            </span>
            <Link href="/demo" className="textlink">
              {testnet ? "View proof records" : "View fixture walkthrough"} {"\u2192"}
            </Link>
          </>
        ) : null}
      </aside>
      <header className={`pub-header ${scrolled ? "is-scrolled" : ""}`.trim()}>
        <div className="wrap pub-nav">
          <Logo />
          <nav className="pub-links" aria-label="Primary">
            {links.map((l) => (
              <Link key={l.href} href={l.href} aria-current={isActive(l.href) ? "page" : undefined}>
                <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
                  <path d={NAV_GLYPHS[l.href]} />
                </svg>
                {l.label}
              </Link>
            ))}
          </nav>
          <div className="pub-actions">
            <button
              type="button"
              className="nav-search"
              aria-label="Search pages"
              title="Search pages (Cmd/Ctrl+K)"
              onClick={openCommandMenu}
            >
              <Icon name="search" size={16} />
              <span>Search</span>
              <kbd>⌘K</kbd>
            </button>
            <ThemeToggle />
            {primary ? (
              <Link href={primary.href} className="btn primary">
                {primary.label} <Icon name="arrow" size={16} />
              </Link>
            ) : null}
            <button
              type="button"
              className="btn icon mobile-only"
              data-action="public-menu"
              aria-label="Open menu"
              onClick={openMenu}
            >
              <Icon name="menu" />
            </button>
          </div>
        </div>
      </header>

      <dialog ref={dialogRef} id="public-menu" aria-labelledby="public-menu-title">
        <div className="dialog-head between">
          <h3 id="public-menu-title">Navigate Tallyrail</h3>
          <button
            type="button"
            className="btn icon ghost"
            aria-label="Close menu"
            title="Close menu"
            onClick={() => dialogRef.current?.close()}
          >
            <Icon name="close" size={18} />
          </button>
        </div>
        <div className="dialog-body">
          <input
            type="search"
            aria-label="Search pages"
            placeholder="Search by name or path"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <div className="route-list">
            {routes
              .filter((r) => `${r.label} ${r.href}`.toLowerCase().includes(needle))
              .map((r) => (
                <Link key={r.href} href={r.href} onClick={() => dialogRef.current?.close()}>
                  <span>{r.label}</span>
                  <code>{r.href}</code>
                </Link>
              ))}
          </div>
        </div>
      </dialog>

      <main id="main-content" tabIndex={-1}>
        {children}
      </main>
      {commandMenu}

      <footer className="footer">
        <div className="wrap">
          <div className="footer-grid">
            <div>
              <Logo />
              <p>
                Policy-controlled, recoverable cross-chain treasury infrastructure. Built by Zerovant Labs.
              </p>
            </div>
            {footerGroups.map((g) => (
              <div key={g.title}>
                <h4>{g.title}</h4>
                {g.links.map((l) => (
                  <Link key={l.href} href={l.href}>
                    {l.label}
                  </Link>
                ))}
              </div>
            ))}
          </div>
          <div className="footer-glow" aria-hidden="true" />
          <div className="footer-wordmark" aria-hidden="true">
            orbitra
          </div>
          <div className="bottomline">
            <span className="flex" style={{ gap: 14, flexWrap: "wrap" }}>
              <span>
                {"\u00a9"} 2026 Zerovant Labs {"\u00b7"} Test assets only {"\u00b7"} No independent audit
              </span>
              <a className="stellar-note" href="https://stellar.org" target="_blank" rel="noopener noreferrer">
                <StellarMark />
                Built on Stellar
              </a>
              <a className="stellar-note" href="https://ethereum.org" target="_blank" rel="noopener noreferrer">
                <EthMark />
                Delivers to Ethereum Sepolia
              </a>
            </span>
            <span className="flex">
              <Pill tone="brand">{testnet ? "TESTNET" : "LOCAL FIXTURE"}</Pill>
              <Link href="/status">Service status</Link>
              <Link href="/verify">Verify a transaction</Link>
              <a href="https://github.com/Zerovant-Labs/tallyrail" target="_blank" rel="noopener noreferrer">
                GitHub {"\u2197"}
              </a>
            </span>
          </div>
        </div>
      </footer>
    </>
  );
}
