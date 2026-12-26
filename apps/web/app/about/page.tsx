import type { Metadata } from "next";
import { getCanonicalUrl, getOrbitraMode } from "../../src/docs";
import { LegalPage } from "../../src/ui/marketing/legal-page";
import { LiveBadge, Pill } from "../../src/ui/marketing/kit";

export const metadata: Metadata = {
  title: "About Tallyrail | Tallyrail",
  description: "Tallyrail is built by Zerovant Labs, an independent project.",
  alternates: {
    canonical: getCanonicalUrl("/about"),
  },
};

export default function AboutPage() {
  const mode = getOrbitraMode();
  return (
    <LegalPage
      kicker="About"
      title="About Tallyrail"
      desc="Tallyrail is built by Zerovant Labs, an independent project."
      badges={
        <>
          <Pill tone="brand">Zerovant Labs · {mode}</Pill>
          <LiveBadge mode={mode} />
        </>
      }
      links={[
        ["/product", "Explore the product"],
        ["/demo", "Inspect testnet demo"],
      ]}
      sections={[
        [
          "Purpose",
          "Tallyrail is the policy-controlled, recoverable settlement layer for cross-chain treasury operations. Treasuries need enforceable limits, clear separation between bridge delivery and destination business execution, and safe reclaim when an eligible destination deposit fails.",
        ],
        [
          "Contributors",
          "Developed by Zerovant Labs. Individual contributor profiles and external team links are omitted until publication approval.",
        ],
        [
          "Attribution",
          "Tallyrail is an independent project and implies no Stellar Development Foundation endorsement. Built using Stellar Soroban, Circle CCTP V2, LayerZero V2, Axelar ITS, PostgreSQL, Rust, and Next.js. No partner logos or unverified adoption claims are displayed.",
        ],
      ]}
    />
  );
}
