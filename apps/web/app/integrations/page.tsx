import type { Metadata } from "next";
import Link from "next/link";
import { NetworkRouteFilter } from "../error";
import { CANONICAL_ROUTES, getCanonicalUrl, getOrbitraMode } from "../../src/docs";

export const metadata: Metadata = {
  title: "Supported routes | Orbitra",
  description: "Check the asset, direction and evidence before you send.",
  alternates: {
    canonical: getCanonicalUrl("/integrations"),
  },
};

export default function IntegrationsPage() {
  const mode = getOrbitraMode();

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-accent">Testnet routes · {mode}</span>
            <span className="orb-chip orb-chip-unknown">No published testnet proof yet.</span>
          </div>
          <h1 className="orb-hero-title">Supported routes</h1>
          <p className="orb-lead">
            Check the asset, direction and evidence before you send.
          </p>
          <div className="orb-row-wrap">
            <Link href="/demo" className="orb-btn orb-btn-primary">
              Inspect proof
            </Link>
            <Link href="/docs/reference/route-capabilities" className="orb-btn orb-btn-secondary">
              Route capability reference
            </Link>
          </div>
        </header>

        <div className="orb-span-full">
          <NetworkRouteFilter routes={CANONICAL_ROUTES} />
        </div>

        <section
          className="orb-panel orb-col-6"
          aria-labelledby="integrations-trust-heading"
        >
          <h2 id="integrations-trust-heading">Provider trust</h2>
          <p>
            Each route relies on explicit external protocol assumptions and has zero automatic fallback after irreversible source submission.
          </p>
          <ul className="orb-stack-8">
            <li>Circle CCTP V2: Circle attestation service and USDC issuer, Standard finality threshold &gt;= 2000.</li>
            <li>LayerZero OFT V2: Mutually configured DVNs, OFT peer wiring, and source executor (<code className="orb-mono">ORBLZ</code> test token only).</li>
            <li>Axelar ITS: Amplifier verifiers, ITS Hub, and native token managers (<code className="orb-mono">ORBAX</code> test token only).</li>
            <li>Unsupported: Mainnet networks, USDT0, exact-output quotes, and arbitrary GMP execution.</li>
          </ul>
        </section>

        <section
          className="orb-panel orb-col-6"
          aria-labelledby="integrations-refs-heading"
        >
          <h2 id="integrations-refs-heading">References</h2>
          <p>
            Pinned upstream specifications and contract manifests are documented internally; external live explorer proof links remain omitted until verified testnet evidence is published.
          </p>
          <div className="orb-stack-8">
            <Link href="/docs/integrations/cctp" className="orb-footer-link">Circle CCTP V2 integration</Link>
            <Link href="/docs/integrations/layerzero" className="orb-footer-link">LayerZero OFT V2 integration</Link>
            <Link href="/docs/integrations/axelar" className="orb-footer-link">Axelar ITS integration</Link>
            <Link href="/docs/reference/contract-addresses" className="orb-footer-link">Pinned contract addresses</Link>
          </div>
          <p className="orb-muted">
            No published testnet proof yet. External explorer URLs are unavailable in local mode.
          </p>
        </section>
      </div>
    </div>
  );
}
