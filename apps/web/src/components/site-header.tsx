"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";

const HEADER_LINKS: readonly { label: string; href: string; isPrimaryAction?: boolean }[] = [
  { label: "Product", href: "/product" },
  { label: "How it works", href: "/how-it-works" },
  { label: "Integrations", href: "/integrations" },
  { label: "Developers", href: "/developers" },
  { label: "Docs", href: "/docs" },
  { label: "Security", href: "/security" },
  { label: "Launch testnet app", href: "/app", isPrimaryAction: true },
];

export function SiteHeaderNav({ brandSlot }: { brandSlot?: ReactNode }) {
  const pathname = usePathname() || "/";
  const [menuOpen, setMenuOpen] = useState(false);
  const [theme, setTheme] = useState<"ember" | "light">("light");
  const toggleRef = useRef<HTMLButtonElement | null>(null);
  const drawerId = useId();
  const prevPathnameRef = useRef(pathname);

  useEffect(() => {
    try {
      const saved = window.localStorage.getItem("orbitra-hero-light");
      const next = saved === "ember" ? "ember" : "light";
      setTheme(next);
      document.documentElement.setAttribute("data-theme", next);
    } catch {
      document.documentElement.setAttribute("data-theme", "light");
    }

    const onThemeChange = (event: Event) => {
      const detail = (event as CustomEvent<string>).detail;
      setTheme(detail === "ember" ? "ember" : "light");
    };
    const onStorage = (event: StorageEvent) => {
      if (event.key !== "orbitra-hero-light") return;
      const next = event.newValue === "ember" ? "ember" : "light";
      setTheme(next);
      document.documentElement.setAttribute("data-theme", next);
    };
    window.addEventListener("orbitra-theme-change", onThemeChange);
    window.addEventListener("storage", onStorage);
    return () => {
      window.removeEventListener("orbitra-theme-change", onThemeChange);
      window.removeEventListener("storage", onStorage);
    };
  }, []);

  function toggleTheme() {
    const next = theme === "light" ? "ember" : "light";
    setTheme(next);
    document.documentElement.setAttribute("data-theme", next);
    try {
      window.localStorage.setItem("orbitra-hero-light", next);
    } catch {
      /* storage unavailable */
    }
    window.dispatchEvent(new CustomEvent("orbitra-theme-change", { detail: next }));
  }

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
          {brandSlot ?? <span className="orb-mono">Tallyrail</span>}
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
            aria-label={theme === "light" ? "Switch to Ember theme" : "Switch to Light theme"}
            aria-pressed={theme === "light"}
            onClick={toggleTheme}
          >
            {theme === "light" ? (
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z" />
              </svg>
            ) : (
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <circle cx="12" cy="12" r="4" />
                <path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41" />
              </svg>
            )}
            <span>{theme === "light" ? "Ember" : "Light"}</span>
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
              Tallyrail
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
