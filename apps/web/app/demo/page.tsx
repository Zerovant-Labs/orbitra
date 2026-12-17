import type { Metadata } from "next";
import Link from "next/link";
import { InteractiveSettlementReplay } from "../../src/ecosystem";
import { FIXTURE_SCENARIOS, getCanonicalUrl, getOrbitraMode } from "../../src/docs";

export const metadata: Metadata = {
  title: "Inspect a testnet settlement | Orbitra",
  description: "Follow a recorded transaction from approval through final receipt.",
  alternates: {
    canonical: getCanonicalUrl("/demo"),
  },
};

export default function DemoPage() {
  const mode = getOrbitraMode();
  const successScenario = FIXTURE_SCENARIOS[0];
  const reclaimScenario = FIXTURE_SCENARIOS[2];

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-accent">Environment: {mode}</span>
            <span className="orb-chip orb-chip-unknown">No published testnet proof yet.</span>
          </div>
          <h1 className="orb-hero-title">Inspect a testnet settlement</h1>
          <p className="orb-lead">
            Follow a recorded transaction from approval through final receipt.
          </p>
          <div className="orb-row-wrap">
            <Link href="/docs/reference/release-evidence" className="orb-btn orb-btn-primary">
              View release evidence
            </Link>
            <Link href="/status" className="orb-btn orb-btn-secondary">
              Check service status
            </Link>
          </div>
        </header>

        <div className="orb-rail-nav">
          <nav className="orb-panel" aria-label="Demo sections">
            <h2>Walkthrough sections</h2>
            <ul className="orb-docs-nav-list">
              <li><a href="#demo-env" className="orb-docs-nav-link">Environment</a></li>
              <li><a href="#demo-hashes" className="orb-docs-nav-link">Verified hashes</a></li>
              <li><a href="#demo-action" className="orb-docs-nav-link">Action</a></li>
              <li><a href="#demo-reclaim" className="orb-docs-nav-link">Reclaim</a></li>
              <li><a href="#demo-replay" className="orb-docs-nav-link">Replay guide</a></li>
            </ul>
          </nav>
        </div>

        <div className="orb-rail-primary">
          <section id="demo-env" className="orb-panel" aria-labelledby="demo-env-h">
            <h2 id="demo-env-h">Environment</h2>
            <p>
              Orbitra is running in local fixture mode (<code className="orb-mono">ORBITRA_MODE={mode}</code>). Testnet deployment manifests and live provider transactions have not been executed or published yet.
            </p>
            <span className="orb-chip orb-chip-warning">Local fixture preview · Not live testnet data</span>
          </section>

          <section id="demo-hashes" className="orb-panel" aria-labelledby="demo-hashes-h">
            <h2 id="demo-hashes-h">Verified hashes</h2>
            <div className="orb-alert orb-alert-unknown">
              <strong>No published testnet proof yet.</strong>
              <p>
                Live transaction hashes and external explorer links are omitted until live gates L01 through L08 pass and operator proofs are signed.
              </p>
            </div>
          </section>

          <section id="demo-action" className="orb-panel" aria-labelledby="demo-action-h">
            <h2 id="demo-action-h">Action</h2>
            <p>{successScenario.summary}</p>
            <p className="orb-muted">
              Synthetic fixture ID: <span className="orb-code-id">{successScenario.intentId}</span> ({successScenario.units})
            </p>
            <ol aria-label="Completed fixture timeline">
              {successScenario.milestones.map((step, index) => (
                <li
                  key={step}
                  aria-label={`${step}, 2026-12-18T12:00:00Z, ${index < 5 ? "stellar:testnet" : "eip155:11155111"}`}
                >
                  <span className="orb-num">Step {index + 1}:</span> {step} - 2026-12-18T12:00:00Z ({index < 5 ? "stellar:testnet" : "eip155:11155111"} fixture)
                </li>
              ))}
            </ol>
          </section>

          <section id="demo-reclaim" className="orb-panel" aria-labelledby="demo-reclaim-h">
            <h2 id="demo-reclaim-h">Reclaim</h2>
            <p>{reclaimScenario.summary}</p>
            <p className="orb-muted">
              Synthetic fixture ID: <span className="orb-code-id">{reclaimScenario.intentId}</span> - Remaining claim: <span className="orb-num">{reclaimScenario.claimRemaining}</span>
            </p>
            <ol aria-label="Reclaim fixture timeline">
              {reclaimScenario.milestones.map((step, index) => (
                <li
                  key={step}
                  aria-label={`${step}, 2026-12-18T12:00:00Z, ${index < 5 ? "stellar:testnet" : "eip155:11155111"}`}
                >
                  <span className="orb-num">Step {index + 1}:</span> {step} - 2026-12-18T12:00:00Z ({index < 5 ? "stellar:testnet" : "eip155:11155111"} fixture)
                </li>
              ))}
            </ol>
          </section>

          <InteractiveSettlementReplay scenarios={FIXTURE_SCENARIOS} />

          <section id="demo-replay" className="orb-panel" aria-labelledby="demo-replay-h">
            <h2 id="demo-replay-h">Replay guide</h2>
            <p>
              Reproduce local fixture verification from a clean checkout using the verified worker script and fixture suite.
            </p>
            <div className="orb-code-block">
              <div className="orb-code-header">
                <span className="orb-mono">bash</span>
              </div>
              <pre className="orb-code-pre">
                <code>{`bash scripts/verify-worker.sh E08\npnpm --filter @orbitra/web build`}</code>
              </pre>
            </div>
          </section>
        </div>

        <aside className="orb-rail-context" aria-label="Fixture inventory">
          <section className="orb-panel">
            <h3>Fixture summary</h3>
            <ul className="orb-stack-8">
              {FIXTURE_SCENARIOS.map((item) => (
                <li key={item.id}>
                  <strong>{item.status}</strong>: <span className="orb-num">{item.sourceGross}</span> gross / <span className="orb-num">{item.actualCredit}</span> credit
                </li>
              ))}
            </ul>
            <p className="orb-muted">
              All values above are synthetic local fixtures, not published testnet evidence.
            </p>
          </section>
        </aside>
      </div>
    </div>
  );
}
