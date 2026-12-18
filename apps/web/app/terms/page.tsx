import type { Metadata } from "next";
import Link from "next/link";
import { getCanonicalUrl } from "../../src/docs";

export const metadata: Metadata = {
  title: "Testnet terms | Orbitra",
  description: "Use test tokens only. Transfers may be irreversible. This prototype has no independent audit.",
  alternates: {
    canonical: getCanonicalUrl("/terms"),
  },
};

export default function TermsPage() {
  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-warning">Test assets only</span>
            <span className="orb-chip orb-chip-error">No independent audit</span>
          </div>
          <h1 className="orb-hero-title">Testnet terms</h1>
          <p className="orb-lead">
            Use test tokens only. Transfers may be irreversible. This prototype has no independent audit.
          </p>
          <div className="orb-row-wrap">
            <Link href="/docs/security/limitations" className="orb-btn orb-btn-primary">
              Read limitations
            </Link>
            <Link href="/privacy" className="orb-btn orb-btn-secondary">
              Prototype privacy
            </Link>
          </div>
        </header>

        <section className="orb-panel orb-col-6" aria-labelledby="terms-eligibility-h">
          <h2 id="terms-eligibility-h">Eligibility</h2>
          <p>
            Use dedicated test accounts and valueless test assets only. Test tokens (Stellar Testnet USDC, ORBLZ, ORBAX, test XLM, and Sepolia ETH) carry no financial value. Never submit private keys, seed phrases, or sensitive personal data.
          </p>
        </section>

        <section className="orb-panel orb-col-6" aria-labelledby="terms-risks-h">
          <h2 id="terms-risks-h">Risks</h2>
          <p>
            Inspect every transaction before signing. A source transfer may be irreversible once dispatched. Recovery is limited strictly to eligible balances received by the supported Sepolia OrbitraVault for outbound CCTP reference deposits. This prototype has not been independently audited. Stop using the app if the displayed network or recipient is incorrect.
          </p>
        </section>

        <section className="orb-panel orb-col-6" aria-labelledby="terms-thirdparties-h">
          <h2 id="terms-thirdparties-h">Third parties</h2>
          <p>
            Test networks can reset and external providers (Stellar, Ethereum Sepolia, Circle CCTP, LayerZero, and Axelar) can delay, pause, or reject transfers without notice. Orbitra makes no settlement time or reversal guarantee.
          </p>
        </section>

        <section className="orb-panel orb-col-6" aria-labelledby="terms-contact-h">
          <h2 id="terms-contact-h">Contact</h2>
          <p>
            Verified Zerovant Labs contact channels are omitted and unavailable until publication verification.
          </p>
        </section>
      </div>
    </div>
  );
}
