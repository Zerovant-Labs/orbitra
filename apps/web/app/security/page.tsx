import type { Metadata } from "next";
import { getCanonicalUrl, getOrbitraMode } from "../../src/docs";
import {
  AlertBox,
  BtnLink,
  Card,
  Feature,
  Icon,
  LiveBadge,
  Permissions,
  Pill,
  PubSub,
} from "../../src/ui/marketing/kit";

export const metadata: Metadata = {
  title: "Who can move funds? | Orbitra",
  description: "Wallet owners sign. Contracts check treasury permissions. Recovery depends on the route.",
  alternates: {
    canonical: getCanonicalUrl("/security"),
  },
};

export default function SecurityPage() {
  const mode = getOrbitraMode();

  return (
    <main id="main-content" tabIndex={-1}>
      <PubSub
        kicker="Security"
        badges={
          <>
            <Pill tone="brand">Security · {mode}</Pill>
            <Pill tone="warn">No independent audit</Pill>
            <LiveBadge mode={mode} />
          </>
        }
        title="Who can move funds?"
        desc="Wallet owners sign. Contracts check treasury permissions. Recovery depends on the route."
        actions={
          <>
            <BtnLink href="/docs/security/trust-model" primary>
              Read the trust model <Icon name="arrow" />
            </BtnLink>
            <BtnLink href="/docs/security/limitations">Review prototype limitations</BtnLink>
          </>
        }
      />
      <div className="wrap page-block stack">
        <div className="grid g3">
          <Feature
            icon="shield"
            title="Authority"
            desc="Only wallet-signed transactions against the Soroban treasury-policy contract can consume a nonce, hold funds or dispatch a cross-chain debit. API sessions use opaque cookies and CSRF tokens and never hold signing keys."
            href="/docs/concepts/policies"
            label="Spending policies"
          />
          <Feature
            icon="lock"
            title="Vault risks"
            desc="OrbitraVault is non-upgradeable with immutable source references. Only outbound CCTP transfers with REFERENCE_DEPOSIT create reclaimable claims, and a failed deposit retains 100% of the funded net amount for the named beneficiary."
            href="/docs/concepts/settlement-and-recovery"
            label="Read recovery rules"
          />
          <Feature
            icon="layers"
            title="Provider risk"
            desc="Circle attesters, LayerZero DVNs and executors, and Axelar Amplifier and ITS Hub are independent trust assumptions. Contradictory evidence forces RECONCILIATION_REQUIRED."
            href="/integrations"
            label="Review provider trust"
          />
        </div>

        <AlertBox title="No audit · unaudited prototype, test assets only" tone="warn">
          This prototype has not been independently audited. Use dedicated test accounts and valueless test assets only
          (testnet USDC, ORBLZ, ORBAX, test XLM, Sepolia ETH). Source transfers may be irreversible, and direct-credit
          routes cannot be reclaimed.
        </AlertBox>

        <Card>
          <h3>Role isolation</h3>
          <p className="desc">No agent holds treasury signing authority.</p>
          <Permissions />
        </Card>

        <Card id="sec-report">
          <h3>Report privately and verify release integrity</h3>
          <p className="desc">
            Review the versioned configuration, contract addresses, proof records and limitations. Security reports route
            through GitHub private vulnerability reporting once the public repository release is finalized; no external
            reporting link is published until publication approval.
          </p>
          <p className="small" style={{ marginBottom: 14 }}>
            {mode === "TESTNET"
              ? "CCTP V2, LayerZero OFT V2 and Axelar ITS contracts are verified on Stellar Testnet and Ethereum Sepolia. No independent audit."
              : "Artifact checksums, bytecode readbacks and explorer proofs require release sign-off before publication."}
          </p>
          <div className="flex wraprow">
            <BtnLink href="/docs/reference/release-evidence">Release evidence</BtnLink>
            <BtnLink href="/docs/reference/contract-addresses">Contract addresses</BtnLink>
          </div>
        </Card>
      </div>
    </main>
  );
}
