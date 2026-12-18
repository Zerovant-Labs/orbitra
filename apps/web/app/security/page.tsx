import type { Metadata } from "next";
import Link from "next/link";
import { getCanonicalUrl, getOrbitraMode } from "../../src/docs";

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
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-accent">Security · {mode}</span>
            <span className="orb-chip orb-chip-warning">No independent audit</span>
          </div>
          <h1 className="orb-hero-title">Who can move funds?</h1>
          <p className="orb-lead">
            Wallet owners sign. Contracts check treasury permissions. Recovery depends on the route.
          </p>
          <div className="orb-row-wrap">
            <Link href="/docs/security/trust-model" className="orb-btn orb-btn-primary">
              Read the trust model
            </Link>
            <Link href="/docs/security/limitations" className="orb-btn orb-btn-secondary">
              Review prototype limitations
            </Link>
          </div>
        </header>

        <div className="orb-rail-nav">
          <nav className="orb-panel" aria-label="Security topics">
            <h2>Security topics</h2>
            <ul className="orb-docs-nav-list">
              <li><a href="#sec-authority" className="orb-docs-nav-link">Authority</a></li>
              <li><a href="#sec-vault" className="orb-docs-nav-link">Vault risks</a></li>
              <li><a href="#sec-provider" className="orb-docs-nav-link">Provider risk</a></li>
              <li><a href="#sec-audit" className="orb-docs-nav-link">No audit</a></li>
              <li><a href="#sec-report" className="orb-docs-nav-link">Report privately</a></li>
            </ul>
          </nav>
        </div>

        <div className="orb-rail-primary">
          <section id="sec-authority" className="orb-panel" aria-labelledby="sec-authority-h">
            <h2 id="sec-authority-h">Authority</h2>
            <p>
              Only wallet-signed transactions against the Soroban <code className="orb-mono">treasury-policy</code> contract can consume a nonce, hold funds, or dispatch a cross-chain debit. Backend API sessions use 256-bit opaque cookies (<code className="orb-mono">__Host-orbitra</code>), CSRF tokens, and PostgreSQL row-level security, and never hold signing keys.
            </p>
            <p className="orb-muted">
              Storage durability enforces persistent nonce tombstones and denies unsafe resource simulations (<code className="orb-mono">ORB-REQ-033</code>).
            </p>
          </section>

          <section id="sec-vault" className="orb-panel" aria-labelledby="sec-vault-h">
            <h2 id="sec-vault-h">Vault risks</h2>
            <p>
              <code className="orb-mono">OrbitraVault.sol</code> is non-upgradeable with immutable <code className="orb-mono">sourceMessenger</code>, <code className="orb-mono">sourceTreasury</code>, <code className="orb-mono">sourceToken</code>, and <code className="orb-mono">referenceDeposit</code> references. Only outbound Circle CCTP transfers with <code className="orb-mono">REFERENCE_DEPOSIT</code> create reclaimable claims.
            </p>
            <p className="orb-muted">
              If <code className="orb-mono">ReferenceDeposit.deposit</code> rejects for capacity limits, the vault retains 100% of the funded net amount for the named beneficiary. Unexpected execution reverts leave the prior claim state intact.
            </p>
          </section>

          <section id="sec-provider" className="orb-panel" aria-labelledby="sec-provider-h">
            <h2 id="sec-provider-h">Provider risk</h2>
            <p>
              Circle attesters, LayerZero DVNs and executors, and Axelar Amplifier and ITS Hub represent independent external trust assumptions. Contradictory evidence or drifted manifests immediately force <code className="orb-mono">RECONCILIATION_REQUIRED</code> and block promotion (<code className="orb-mono">ORB-REQ-034</code>).
            </p>
          </section>

          <section id="sec-audit" className="orb-panel" aria-labelledby="sec-audit-h">
            <h2 id="sec-audit-h">No audit</h2>
            <div className="orb-alert orb-alert-warning">
              <strong>Prototype without independent audit</strong>
              <p>
                This prototype has not been independently audited. Use dedicated test accounts and valueless test assets only (<code className="orb-mono">USDC</code> testnet, <code className="orb-mono">ORBLZ</code>, <code className="orb-mono">ORBAX</code>, test <code className="orb-mono">XLM</code>, Sepolia <code className="orb-mono">ETH</code>).
              </p>
            </div>
          </section>

          <section id="sec-report" className="orb-panel" aria-labelledby="sec-report-h">
            <h2 id="sec-report-h">Report privately</h2>
            <p>
              Security reports route through GitHub private vulnerability reporting once the public repository release is finalized.
            </p>
            <p className="orb-muted">
              External vulnerability reporting link unavailable until repository publication approval.
            </p>
          </section>
        </div>

        <aside className="orb-rail-context" aria-label="Evidence status">
          <section className="orb-panel">
            <h3>Release integrity</h3>
            <span className={mode === "TESTNET" ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
              {mode === "TESTNET" ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."}
            </span>
            <p className="orb-muted">
              {mode === "TESTNET"
                ? "CCTP V2, LayerZero OFT V2, and Axelar ITS contracts verified on Stellar Testnet and Ethereum Sepolia. No independent audit."
                : "Artifact checksums, bytecode readbacks, and explorer proofs require G0-G7 sign-off before publication."}
            </p>
          </section>
        </aside>
      </div>
    </div>
  );
}
