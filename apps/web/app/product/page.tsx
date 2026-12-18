import type { Metadata } from "next";
import Link from "next/link";
import { getCanonicalRoutes, getCanonicalUrl, getOrbitraMode } from "../../src/docs";

export const metadata: Metadata = {
  title: "One treasury. Multiple chains. | Orbitra",
  description: "See balances, approve proposals and reconcile each outcome.",
  alternates: {
    canonical: getCanonicalUrl("/product"),
  },
};

export default function ProductPage() {
  const mode = getOrbitraMode();
  const isTestnet = mode === "TESTNET";
  const routes = getCanonicalRoutes(mode);
  const enabledCount = routes.filter((r) => r.capability.available).length;

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-accent">Product · {mode}</span>
            <span className={isTestnet ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
              {isTestnet ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."}
            </span>
          </div>
          <h1 className="orb-hero-title">One treasury. Multiple chains.</h1>
          <p className="orb-lead">
            See balances, approve proposals and reconcile each outcome.
          </p>
          <div className="orb-row-wrap">
            <Link href="/how-it-works" className="orb-btn orb-btn-primary">
              See the workflow
            </Link>
            <Link href="/integrations" className="orb-btn orb-btn-secondary">
              Supported routes
            </Link>
          </div>
        </header>

        <div className="orb-rail-nav">
          <nav className="orb-panel" aria-label="Product sections">
            <h2>On this page</h2>
            <ul className="orb-docs-nav-list">
              <li><a href="#product-treasury" className="orb-docs-nav-link">Treasury</a></li>
              <li><a href="#product-limits" className="orb-docs-nav-link">Limits</a></li>
              <li><a href="#product-fees" className="orb-docs-nav-link">Fees</a></li>
              <li><a href="#product-execution" className="orb-docs-nav-link">Execution</a></li>
              <li><a href="#product-claims" className="orb-docs-nav-link">Claims</a></li>
            </ul>
          </nav>
        </div>

        <div className="orb-rail-primary">
          <section id="product-treasury" className="orb-panel" aria-labelledby="product-treasury-h">
            <h2 id="product-treasury-h">Treasury</h2>
            <p>
              Each organization isolates test capital inside dedicated Soroban treasury contracts (<code className="orb-mono">treasury-policy.wasm</code>) with explicit role separation across administrators, operators, auditors, and bounded agents.
            </p>
            <p className="orb-muted">
              Balances are tracked strictly per native asset without cross-currency conversion or aggregated USD valuations.
            </p>
          </section>

          <section id="product-limits" className="orb-panel" aria-labelledby="product-limits-h">
            <h2 id="product-limits-h">Limits</h2>
            <p>
              Immutable policy versions enforce per-intent caps, UTC daily spending limits, lifetime exposure ceilings, destination allowlists, approved actions, and distinct admin approval thresholds.
            </p>
            <p className="orb-muted">
              A reservation holds gross capacity prior to dispatch; concurrent attempts exceeding daily capacity are denied atomically before debit.
            </p>
          </section>

          <section id="product-fees" className="orb-panel" aria-labelledby="product-fees-h">
            <h2 id="product-fees-h">Fees</h2>
            <p>
              All amounts use canonical integer strings in atomic units. Seven-to-six decimal routes reject seventh-digit dust before signing, and operator native gas (XLM and Sepolia ETH) is accounted separately from transfer principal.
            </p>
          </section>

          <section id="product-execution" className="orb-panel" aria-labelledby="product-execution-h">
            <h2 id="product-execution-h">Execution</h2>
            <p>
              Every transfer moves through deterministic quote evaluation, wallet digest approval (<code className="orb-mono">ORBITRA/INTENT/1</code>), single-use dispatch nonce, independent source and destination observation, and double-entry ledger reconciliation.
            </p>
          </section>

          <section id="product-claims" className="orb-panel" aria-labelledby="product-claims-h">
            <h2 id="product-claims-h">Claims</h2>
            <p>
              Outbound Circle CCTP transfers executing <code className="orb-mono">REFERENCE_DEPOSIT</code> fund a segregated claim slot in <code className="orb-mono">OrbitraVault.sol</code>. If the reference deposit fails or stalls for 24 hours, the named beneficiary can retry or reclaim 100% of the net claim.
            </p>
          </section>
        </div>

        <aside className="orb-rail-context" aria-label="Product context">
          <section className="orb-panel">
            <h3>Route readiness</h3>
            <p className="orb-muted">
              {routes.length} documented testnet routes configured; {enabledCount} currently enabled in {mode} mode.
            </p>
            <span className={enabledCount > 0 ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
              {enabledCount > 0 ? `${enabledCount} routes operational` : "Unavailable until G2-G4"}
            </span>
          </section>
          <section className="orb-panel">
            <h3>Related pages</h3>
            <Link href="/security" className="orb-footer-link">Security model</Link>
            <Link href="/demo" className="orb-footer-link">
              {isTestnet ? "Inspect live testnet proof" : "Inspect fixture settlement"}
            </Link>
          </section>
        </aside>
      </div>
    </div>
  );
}
