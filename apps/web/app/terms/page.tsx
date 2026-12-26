import type { Metadata } from "next";
import { getCanonicalUrl, getOrbitraMode } from "../../src/docs";
import { LegalPage } from "../../src/ui/marketing/legal-page";
import { LiveBadge, Pill } from "../../src/ui/marketing/kit";

export const metadata: Metadata = {
  title: "Testnet terms | Tallyrail",
  description: "Use test tokens only. Transfers may be irreversible. Tallyrail has not been audited.",
  alternates: {
    canonical: getCanonicalUrl("/terms"),
  },
};

export default function TermsPage() {
  return (
    <LegalPage
      kicker="Terms"
      title="Testnet terms"
      desc="Use test tokens only. Transfers may be irreversible. Tallyrail has not been audited."
      badges={
        <>
          <Pill tone="warn">Test assets only</Pill>
          <Pill tone="error">No independent audit</Pill>
          <LiveBadge mode={getOrbitraMode()} />
        </>
      }
      links={[
        ["/docs/security/limitations", "Read limitations"],
        ["/privacy", "Privacy"],
      ]}
      sections={[
        [
          "Eligibility",
          "Use dedicated test accounts and valueless test assets only. Test tokens (Stellar Testnet USDC, ORBLZ, ORBAX, test XLM, and Sepolia ETH) carry no financial value. Never submit private keys, seed phrases, or sensitive personal data.",
        ],
        [
          "Risks",
          "Inspect every transaction before signing. A source transfer may be irreversible once dispatched. Recovery is limited strictly to eligible balances received by the supported Sepolia OrbitraVault for outbound CCTP reference deposits. Tallyrail has not been independently audited. Stop using the app if the displayed network or recipient is incorrect.",
        ],
        [
          "Third parties",
          "Test networks can reset and external providers (Stellar, Ethereum Sepolia, Circle CCTP, LayerZero, and Axelar) can delay, pause, or reject transfers without notice. Tallyrail makes no settlement time or reversal guarantee.",
        ],
        [
          "Contact",
          "Verified Zerovant Labs contact channels are omitted and unavailable until publication verification.",
        ],
      ]}
    />
  );
}
