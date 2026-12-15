import type { Metadata } from "next";
import Link from "next/link";
import { getCanonicalUrl } from "../../src/docs";

export const metadata: Metadata = {
  title: "Prototype privacy | Orbitra",
  description: "We process wallet addresses and transaction references to reconcile testnet activity.",
  alternates: {
    canonical: getCanonicalUrl("/privacy"),
  },
};

export default function PrivacyPage() {
  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-accent">Transparency</span>
            <span className="orb-chip orb-chip-unknown">Prototype policy</span>
          </div>
          <h1 className="orb-hero-title">Prototype privacy</h1>
          <p className="orb-lead">
            We process wallet addresses and transaction references to reconcile testnet activity.
          </p>
          <div className="orb-row-wrap">
            <Link href="/security" className="orb-btn orb-btn-primary">
              Review security
            </Link>
            <Link href="/terms" className="orb-btn orb-btn-secondary">
              Testnet terms
            </Link>
          </div>
        </header>

        <section className="orb-panel orb-col-6" aria-labelledby="privacy-data-h">
          <h2 id="privacy-data-h">Data</h2>
          <p>
            Orbitra uses connected wallet addresses, account permissions, challenge proofs, and transaction references to show testnet activity. Your wallet keeps your signing credentials. We never store KYC documents, use advertising trackers, or load third-party recording scripts. Authenticated sessions use a required __Host-orbitra HttpOnly session cookie.
          </p>
        </section>

        <section className="orb-panel orb-col-6" aria-labelledby="privacy-retention-h">
          <h2 id="privacy-retention-h">Retention</h2>
          <p>
            We retain operational request logs for 7 days and encrypted backups for 30 days. Expired challenge and session records are deleted within 24 hours. We retain financial reconciliation evidence for 90 days after the event, with longer retention for unresolved claims or required preservation.
          </p>
        </section>

        <section className="orb-panel orb-col-6" aria-labelledby="privacy-chains-h">
          <h2 id="privacy-chains-h">Public chains</h2>
          <p>
            Public network addresses and transaction references may remain visible on Stellar Testnet and Ethereum Sepolia after you disconnect. Public test networks are subject to resets. Only approved demonstration records are published.
          </p>
        </section>

        <section className="orb-panel orb-col-6" aria-labelledby="privacy-contact-h">
          <h2 id="privacy-contact-h">Contact</h2>
          <p>
            Verified Zerovant Labs support and data deletion request channels are unavailable in local mode until owner publication approval.
          </p>
        </section>
      </div>
    </div>
  );
}
