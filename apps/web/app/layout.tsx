import type { Metadata } from "next";
import Link from "next/link";
import type { ReactNode } from "react";
import { SiteHeaderNav } from "./error";
import { FOOTER_GROUPS, getCanonicalOrigin, getOrbitraMode } from "../src/docs";
import "./theme.css";

export const metadata: Metadata = {
  metadataBase: new URL(getCanonicalOrigin()),
  title: {
    default: "Orbitra",
    template: "%s",
  },
  description: "Set treasury limits, follow funds across networks and verify the destination action.",
  openGraph: {
    title: "Orbitra | One treasury. Multiple chains.",
    description: "Move capital across chains. Know it settles.",
    type: "website",
    siteName: "Orbitra",
  },
  robots: {
    index: true,
    follow: true,
  },
};

export default function RootLayout({ children }: { children: ReactNode }) {
  const mode = getOrbitraMode();

  return (
    <html lang="en">
      <body>
        <a href="#main-content" className="orb-skip-link">
          Skip to main content
        </a>

        <SiteHeaderNav />

        <main id="main-content" tabIndex={-1} className="orb-main">
          {children}
        </main>

        <footer className="orb-footer">
          <div className="orb-container">
            <div className="orb-footer-groups">
              {FOOTER_GROUPS.map((group) => (
                <div key={group.title}>
                  <h2>{group.title}</h2>
                  <ul className="orb-footer-list">
                    {group.links.map((item) => (
                      <li key={item.href}>
                        <Link href={item.href} className="orb-footer-link">
                          {item.label}
                        </Link>
                      </li>
                    ))}
                  </ul>
                </div>
              ))}
            </div>

            <div className="orb-footer-meta">
              <div className="orb-row-wrap">
                <span className="orb-chip orb-chip-accent">Environment: {mode}</span>
                <span className="orb-chip orb-chip-unknown">No published testnet proof yet.</span>
                <span className="orb-chip orb-chip-warning">Test assets only · No independent audit</span>
              </div>
              <p className="orb-muted">
                Zerovant Labs built Orbitra for Stellar Hacks Full Orbit. External repository, explorer proof, and security reporting links are omitted and unavailable until publication verification.
              </p>
            </div>
          </div>
        </footer>
      </body>
    </html>
  );
}
