import type { Metadata } from "next";
import { getCanonicalUrl, getOrbitraMode } from "../../src/docs";
import { LegalPage } from "../../src/ui/marketing/legal-page";
import { LiveBadge, Pill } from "../../src/ui/marketing/kit";

export const metadata: Metadata = {
  title: "Prototype privacy | Orbitra",
  description: "We process wallet addresses and transaction references to reconcile testnet activity.",
  alternates: {
    canonical: getCanonicalUrl("/privacy"),
  },
};

export default function PrivacyPage() {
  return (
    <LegalPage
      kicker="Privacy"
      title="Prototype privacy"
      desc="We process wallet addresses and transaction references to reconcile testnet activity."
      badges={
        <>
          <Pill tone="brand">Transparency</Pill>
          <Pill tone="info">Prototype policy</Pill>
          <LiveBadge mode={getOrbitraMode()} />
        </>
      }
      links={[
        ["/security", "Review security"],
        ["/terms", "Testnet terms"],
      ]}
      sections={[
        [
          "Data",
          "Orbitra uses connected wallet addresses, account permissions, challenge proofs, and transaction references to show testnet activity. Your wallet keeps your signing credentials. We never store KYC documents, use advertising trackers, or load third-party recording scripts. Authenticated sessions use a required __Host-orbitra HttpOnly session cookie.",
        ],
        [
          "Retention",
          "We retain operational request logs for 7 days and encrypted backups for 30 days. Expired challenge and session records are deleted within 24 hours. We retain financial reconciliation evidence for 90 days after the event, with longer retention for unresolved claims or required preservation.",
        ],
        [
          "Public chains",
          "Public network addresses and transaction references may remain visible on Stellar Testnet and Ethereum Sepolia after you disconnect. Public test networks are subject to resets. Only approved demonstration records are published.",
        ],
        [
          "Contact",
          "Verified Zerovant Labs support and data deletion request channels are unavailable in local mode until owner publication approval.",
        ],
      ]}
    />
  );
}
