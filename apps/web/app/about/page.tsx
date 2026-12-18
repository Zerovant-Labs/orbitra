import type { Metadata } from "next";
import Link from "next/link";
import { OrbitraLockup } from "../../src/components/brand";
import { getCanonicalUrl, getOrbitraMode } from "../../src/docs";

export const metadata: Metadata = {
  title: "About Orbitra | Orbitra",
  description: "Zerovant Labs built Orbitra for Stellar Hacks Full Orbit. The project is independent.",
  alternates: {
    canonical: getCanonicalUrl("/about"),
  },
};

export default function AboutPage() {
  const mode = getOrbitraMode();

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-hero-split">
            <div className="orb-stack-16">
              <div className="orb-row-wrap">
                <span className="orb-chip orb-chip-accent">Zerovant Labs · {mode}</span>
                <span className={mode === "TESTNET" ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
                  {mode === "TESTNET" ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."}
                </span>
              </div>
              <h1 className="orb-hero-title">About Orbitra</h1>
              <p className="orb-lead">
                Zerovant Labs built Orbitra for Stellar Hacks Full Orbit. The project is independent.
              </p>
              <div className="orb-row-wrap">
                <Link href="/product" className="orb-btn orb-btn-primary">
                  Explore the product
                </Link>
                <Link href="/demo" className="orb-btn orb-btn-secondary">
                  Inspect testnet demo
                </Link>
              </div>
            </div>
            <div className="orb-brand-showcase">
              <OrbitraLockup height={220} title="Orbitra" />
            </div>
          </div>
        </header>

        <section className="orb-panel orb-col-4" aria-labelledby="about-purpose-h">
          <h2 id="about-purpose-h">Purpose</h2>
          <p>
            Orbitra is the policy-controlled, recoverable settlement layer for cross-chain treasury operations. Treasuries need enforceable limits, clear separation between bridge delivery and destination business execution, and safe reclaim when an eligible destination deposit fails.
          </p>
        </section>

        <section className="orb-panel orb-col-4" aria-labelledby="about-contributors-h">
          <h2 id="about-contributors-h">Contributors</h2>
          <p>
            Developed by Zerovant Labs for Stellar Hacks Full Orbit. Individual contributor profiles and external team links are omitted until publication approval.
          </p>
        </section>

        <section className="orb-panel orb-col-4" aria-labelledby="about-attribution-h">
          <h2 id="about-attribution-h">Attribution</h2>
          <p>
            Orbitra is an independent project and implies no Stellar Development Foundation endorsement. Built using Stellar Soroban, Circle CCTP V2, LayerZero V2, Axelar ITS, PostgreSQL, Rust, and Next.js. No partner logos or unverified adoption claims are displayed.
          </p>
        </section>
      </div>
    </div>
  );
}
