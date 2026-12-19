import type { Metadata } from "next";
import Link from "next/link";
import type { ReactNode } from "react";
import { SiteHeaderNav } from "../src/components/site-header";
import { OrbitraMark, OrbitraWordmark } from "../src/components/brand";
import { FOOTER_GROUPS, getCanonicalOrigin, getOrbitraMode } from "../src/docs";
import { parseUpstreamOrigin } from "../src/upstream";
import "./theme.css";

export const dynamic = "force-dynamic";

export function generateMetadata(): Metadata {
  return {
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
      images: [
        {
          url: "/brand/orbitra-og.png",
          width: 1200,
          height: 630,
          alt: "Orbitra cross-chain treasury settlement lockup",
        },
      ],
    },
    twitter: {
      card: "summary_large_image",
      title: "Orbitra | One treasury. Multiple chains.",
      description: "Move capital across chains. Know it settles.",
      images: ["/brand/orbitra-og.png"],
    },
    robots: {
      index: true,
      follow: true,
    },
  };
}

export default function RootLayout({ children }: { children: ReactNode }) {
  const mode = getOrbitraMode();
  const rawUpstream =
    process.env.ORBITRA_API_UPSTREAM?.trim() ||
    process.env.ORBITRA_API_URL?.trim();
  const apiConfigured = parseUpstreamOrigin(rawUpstream) !== null;

  return (
    <html
      lang="en"
      data-theme="ember"
      data-orbitra-mode={mode}
      data-orbitra-api={apiConfigured ? "configured" : "none"}
    >
      <body>
        <a href="#main-content" className="orb-skip-link">
          Skip to main content
        </a>

        <SiteHeaderNav
          brandSlot={
            <>
              <OrbitraMark className="orb-brand-mark" height={30} />
              <OrbitraWordmark className="orb-brand-word" height={13} />
              <span className="orb-sr-only">Orbitra</span>
            </>
          }
        />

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
                <span className={mode === "TESTNET" ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
                  {mode === "TESTNET" ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."}
                </span>
                <span className="orb-chip orb-chip-warning">Test assets only · No independent audit</span>
              </div>
              <p className="orb-muted">
                {mode === "TESTNET"
                  ? "Zerovant Labs built Orbitra for Stellar Hacks Full Orbit. Live testnet proof covers Circle CCTP V2, LayerZero OFT V2, and Axelar ITS on Stellar Testnet and Ethereum Sepolia (contracts verified in /demo)."
                  : "Zerovant Labs built Orbitra for Stellar Hacks Full Orbit. External repository, explorer proof, and security reporting links are omitted and unavailable until publication verification."}
              </p>
            </div>
          </div>
        </footer>
      </body>
    </html>
  );
}
