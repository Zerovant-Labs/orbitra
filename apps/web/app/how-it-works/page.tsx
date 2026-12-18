import type { Metadata } from "next";
import Link from "next/link";
import { LifecycleChoreography } from "../../src/ecosystem";
import { getCanonicalUrl, getOrbitraMode } from "../../src/docs";

export const metadata: Metadata = {
  title: "Follow a transfer | Orbitra",
  description: "A signature starts a process. Final records show where it ended.",
  alternates: {
    canonical: getCanonicalUrl("/how-it-works"),
  },
};

export default function HowItWorksPage() {
  const mode = getOrbitraMode();
  const isTestnet = mode === "TESTNET";

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-accent">Workflow · {mode}</span>
            <span className={isTestnet ? "orb-chip orb-chip-success" : "orb-chip orb-chip-warning"}>
              {isTestnet ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "Documented specification"}
            </span>
          </div>
          <h1 className="orb-hero-title">Follow a transfer</h1>
          <p className="orb-lead">
            A signature starts a process. Final records show where it ended.
          </p>
          <div className="orb-row-wrap">
            <Link href="/demo" className="orb-btn orb-btn-primary">
              View testnet evidence
            </Link>
            <Link href="/docs/concepts/intent-lifecycle" className="orb-btn orb-btn-secondary">
              Intent lifecycle docs
            </Link>
          </div>
        </header>

        <div className="orb-span-full">
          <LifecycleChoreography />
        </div>

        <div className="orb-rail-nav">
          <nav className="orb-panel" aria-label="Transfer stages">
            <h2>Transfer stages</h2>
            <ul className="orb-docs-nav-list">
              <li><a href="#stage-authorize" className="orb-docs-nav-link">1. Authorize</a></li>
              <li><a href="#stage-send" className="orb-docs-nav-link">2. Send</a></li>
              <li><a href="#stage-receive" className="orb-docs-nav-link">3. Receive</a></li>
              <li><a href="#stage-deposit" className="orb-docs-nav-link">4. Deposit</a></li>
              <li><a href="#stage-resolve" className="orb-docs-nav-link">5. Resolve</a></li>
            </ul>
          </nav>
        </div>

        <div className="orb-rail-primary">
          <section id="stage-authorize" className="orb-panel" aria-labelledby="stage-authorize-h">
            <h2 id="stage-authorize-h">Authorize</h2>
            <p>
              An operator or bounded agent requests a deterministic quote and creates an intent binding the policy hash, route, gross amount, minimum net receipt, fee ceiling, and deadline. Distinct admins sign the <code className="orb-mono">ORBITRA/APPROVE/1</code> digest on-chain before any reservation or debit is permitted.
            </p>
          </section>

          <section id="stage-send" className="orb-panel" aria-labelledby="stage-send-h">
            <h2 id="stage-send-h">Send</h2>
            <p>
              The operator reserves capacity and prepares the dispatch transaction (<code className="orb-mono">PREPARED</code>). Before wallet broadcast, Orbitra acquires a broadcast lease so interrupted responses enter <code className="orb-mono">SUBMISSION_UNKNOWN</code> rather than risking a duplicate burn.
            </p>
          </section>

          <section id="stage-receive" className="orb-panel" aria-labelledby="stage-receive-h">
            <h2 id="stage-receive-h">Receive</h2>
            <p>
              Independent observers track the source transaction finality (<code className="orb-mono">FINALIZED</code>), provider delivery attestation or message proof (<code className="orb-mono">PENDING</code>, <code className="orb-mono">DELAYED</code> after 30 minutes, <code className="orb-mono">DELIVERED</code>), and actual destination token delta (<code className="orb-mono">RECEIVED</code>).
            </p>
          </section>

          <section id="stage-deposit" className="orb-panel" aria-labelledby="stage-deposit-h">
            <h2 id="stage-deposit-h">Deposit</h2>
            <p>
              On outbound CCTP <code className="orb-mono">REFERENCE_DEPOSIT</code> intents, <code className="orb-mono">OrbitraVault.receiveCctp</code> verifies the 92-byte <code className="orb-mono">ORB1</code> hook, credits the claim slot, and records <code className="orb-mono">ACTION_PENDING</code>. Calling <code className="orb-mono">execute</code> invokes <code className="orb-mono">ReferenceDeposit.deposit</code> (<code className="orb-mono">COMPLETED</code> on success, <code className="orb-mono">ACTION_FAILED</code> if rejected).
            </p>
          </section>

          <section id="stage-resolve" className="orb-panel" aria-labelledby="stage-resolve-h">
            <h2 id="stage-resolve-h">Resolve</h2>
            <p>
              When a deposit fails capacity checks or remains unexecuted for 24 hours, the claim enters <code className="orb-mono">RECOVERABLE</code>. The named beneficiary alone can retry the deposit or reclaim 100% of the funded net amount (<code className="orb-mono">RECLAIMED</code>). Any contradictory proof halts spends in <code className="orb-mono">RECONCILIATION_REQUIRED</code>.
            </p>
          </section>
        </div>

        <aside className="orb-rail-context" aria-label="Capability status">
          <section className="orb-panel">
            <h3>Verification notice</h3>
            <p className="orb-muted">
              {isTestnet
                ? "Live execution verified on Stellar Testnet and Ethereum Sepolia across CCTP V2, LayerZero OFT V2, and Axelar ITS (L01-L08)."
                : "No published testnet proof yet. Walkthrough stages currently reflect frozen local specifications and scenario fixtures."}
            </p>
            <span className={isTestnet ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
              {isTestnet ? "All 3 rails live verified" : "Live proof unavailable"}
            </span>
          </section>
        </aside>
      </div>
    </div>
  );
}
