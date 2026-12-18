import type { Metadata } from "next";
import Link from "next/link";
import { InteractiveSettlementReplay } from "../../src/ecosystem";
import {
  FIXTURE_SCENARIOS,
  LIVE_TESTNET_CONTRACTS,
  LIVE_TESTNET_PROOFS,
  getCanonicalUrl,
  getOrbitraMode,
} from "../../src/docs";

export const metadata: Metadata = {
  title: "Inspect a testnet settlement | Orbitra",
  description: "Follow a recorded transaction from approval through final receipt.",
  alternates: {
    canonical: getCanonicalUrl("/demo"),
  },
};

export default function DemoPage() {
  const mode = getOrbitraMode();
  const isTestnet = mode === "TESTNET";
  const successScenario = FIXTURE_SCENARIOS[0];
  const reclaimScenario = FIXTURE_SCENARIOS[2];

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-accent">Environment: {mode}</span>
            <span className={isTestnet ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
              {isTestnet ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."}
            </span>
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
            {isTestnet ? (
              <>
                <p>
                  Orbitra is running in live testnet mode (<code className="orb-mono">ORBITRA_MODE={mode}</code>) against Stellar Testnet (<code className="orb-mono">stellar:testnet</code>) and Ethereum Sepolia (<code className="orb-mono">eip155:11155111</code>).
                </p>
                <span className="orb-chip orb-chip-success">Live testnet telemetry · 4 routes operational (L01-L08)</span>
              </>
            ) : (
              <>
                <p>
                  Orbitra is running in local fixture mode (<code className="orb-mono">ORBITRA_MODE={mode}</code>). Testnet deployment manifests and live provider transactions have not been executed or published yet.
                </p>
                <span className="orb-chip orb-chip-warning">Local fixture preview · Not live testnet data</span>
              </>
            )}
          </section>

          <section id="demo-hashes" className="orb-panel" aria-labelledby="demo-hashes-h">
            <h2 id="demo-hashes-h">Verified hashes</h2>
            {isTestnet ? (
              <div className="orb-stack-16">
                <div className="orb-alert" role="status">
                  <strong>Live testnet proof verified on Stellar Testnet and Ethereum Sepolia.</strong>
                  <p>
                    Deployed contracts and recorded settlements across CCTP V2 (L01 upgrade, L02 funding, L03 ReferenceDeposit COMPLETED, L04 over-cap RECLAIMED), LayerZero OFT V2 (L06 DELIVERED), Axelar ITS (L07 executed), and L1 FAILED adversarial checks.
                  </p>
                </div>
                <div className="orb-table-wrap" tabIndex={0} role="region" aria-label="Verified testnet transactions">
                  <table className="orb-table">
                    <thead>
                      <tr>
                        <th scope="col">Gate</th>
                        <th scope="col">Network</th>
                        <th scope="col">Transaction / Proof</th>
                        <th scope="col">Detail</th>
                      </tr>
                    </thead>
                    <tbody>
                      {LIVE_TESTNET_PROOFS.map((item) => (
                        <tr key={item.id}>
                          <td><span className="orb-chip orb-chip-success">{item.id}</span></td>
                          <td><span className="orb-code-id">{item.chain}</span></td>
                          <td>
                            <a href={item.explorerUrl} target="_blank" rel="noreferrer" className="orb-footer-link">
                              <span className="orb-code-id">{item.txHash}</span>
                            </a>
                          </td>
                          <td>{item.detail}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            ) : (
              <div className="orb-alert orb-alert-unknown">
                <strong>No published testnet proof yet.</strong>
                <p>
                  Live transaction hashes and external explorer links are omitted until live gates L01 through L08 pass and operator proofs are signed.
                </p>
              </div>
            )}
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
            <h3>{isTestnet ? "Live contract registry" : "Fixture summary"}</h3>
            {isTestnet ? (
              <>
                <ul className="orb-stack-8">
                  {LIVE_TESTNET_CONTRACTS.map((item) => (
                    <li key={item.address}>
                      <strong>{item.label}:</strong>{" "}
                      <a href={item.explorerUrl} target="_blank" rel="noreferrer" className="orb-footer-link">
                        <span className="orb-code-id">{item.address}</span>
                      </a>
                    </li>
                  ))}
                </ul>
                <p className="orb-muted">
                  Interactive replay scenarios below mirror these exact atomic bounds.
                </p>
              </>
            ) : (
              <>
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
              </>
            )}
          </section>
        </aside>
      </div>
    </div>
  );
}
