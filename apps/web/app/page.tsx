import type { Metadata } from "next";
import Link from "next/link";
import { EcosystemTopology } from "../src/ecosystem";
import {
  CANONICAL_ROUTES,
  EVIDENCE_BADGE_MAP,
  FIXTURE_SCENARIOS,
  getCanonicalUrl,
  getOrbitraMode,
} from "../src/docs";

export const metadata: Metadata = {
  title: "Move capital across chains. Know it settles. | Orbitra",
  description: "Set treasury limits, follow funds across networks and verify the destination action.",
  alternates: {
    canonical: getCanonicalUrl("/"),
  },
};

export default function HomePage() {
  const mode = getOrbitraMode();
  const recoverable = FIXTURE_SCENARIOS.find((s) => s.id === "recoverable") ?? FIXTURE_SCENARIOS[1];

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <section className="orb-hero-panel orb-span-full" aria-labelledby="home-hero-heading">
          <div className="orb-hero-split">
            <div className="orb-stack-16">
              <div className="orb-row-wrap">
                <span className="orb-eyebrow">Cross-chain treasury infrastructure</span>
                <span className="orb-chip orb-chip-accent">
                  <span className="orb-beacon orb-beacon-accent" aria-hidden="true" />
                  <span>Mode: {mode}</span>
                </span>
                <span className="orb-chip orb-chip-unknown">No published testnet proof yet.</span>
              </div>
              <h1 id="home-hero-heading" className="orb-hero-title">
                Move capital across chains. Know it settles.
              </h1>
              <p className="orb-lead">
                Set treasury limits, follow funds across networks and verify the destination action.
              </p>
              <div className="orb-alert orb-alert-warning" role="status">
                <strong>Operational status</strong>
                <p>
                  Local fixture mode. Treasury operations are unavailable until testnet verification and operator approval close. No published testnet proof yet.
                </p>
              </div>
              <div className="orb-row-wrap">
                <Link href="/app" className="orb-btn orb-btn-primary">
                  Launch testnet app
                </Link>
                <Link href="/docs" className="orb-btn orb-btn-secondary">
                  Explore the docs
                </Link>
              </div>
            </div>

            <EcosystemTopology mode={mode} routes={CANONICAL_ROUTES} />
          </div>
        </section>

        <section
          className="orb-panel orb-reactive-card orb-col-6"
          aria-labelledby="home-problem-heading"
        >
          <span className="orb-chip orb-chip-warning">Problem · Local fixture</span>
          <h2 id="home-problem-heading">
            A transfer can arrive before the job is done.
          </h2>
          <p>
            In this example the funds arrived and the deposit failed.
          </p>
          <p className="orb-muted">{recoverable.summary}</p>
          <div className="orb-table-wrap" tabIndex={0} role="region" aria-label="Recoverable fixture example">
            <table className="orb-table">
              <thead>
                <tr>
                  <th scope="col">Metric</th>
                  <th scope="col">Atomic units</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td>Source gross</td>
                  <td className="orb-num">{recoverable.sourceGross} (7 decimals)</td>
                </tr>
                <tr>
                  <td>Provider fee</td>
                  <td className="orb-num">{recoverable.actualFee} (6 decimals)</td>
                </tr>
                <tr>
                  <td>Claim remaining</td>
                  <td className="orb-num">{recoverable.claimRemaining} ({recoverable.status})</td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>

        <section
          className="orb-panel orb-reactive-card orb-col-6"
          aria-labelledby="home-process-heading"
        >
          <span className="orb-chip orb-chip-accent">Process</span>
          <h2 id="home-process-heading">From intent to verified outcome.</h2>
          <p>
            Set limits, authorize the transfer, confirm arrival and check the deposit.
          </p>
          <ol className="orb-stack-8">
            <li>Define an immutable Soroban policy with per-intent, daily, and lifetime caps.</li>
            <li>Approve an exact SHA-256 intent digest (<code className="orb-mono">ORBITRA/INTENT/1</code>) in wallet.</li>
            <li>Confirm source finality, provider delivery, and destination token delta separately.</li>
            <li>Verify ReferenceDeposit execution or preserve the net claim in OrbitraVault.</li>
          </ol>
        </section>

        <section
          className="orb-panel orb-reactive-card orb-span-full"
          aria-labelledby="home-policy-heading"
        >
          <div className="orb-policy-split">
            <div className="orb-stack-12">
              <span className="orb-chip orb-chip-accent" style={{ alignSelf: "flex-start" }}>Policy</span>
              <h2 id="home-policy-heading">
                Human-defined policy. Agents propose. Authorized people decide.
              </h2>
              <p>
                Delegated agents read finalized balances and propose bounded deficit transfers inside active grants. Agents never hold approval authority or treasury signing keys.
              </p>
              <p className="orb-muted">
                Distinct administrators approve each intent digest; operators dispatch within strict nonce and deadline bounds.
              </p>
            </div>
            <div className="orb-role-strip" role="list" aria-label="Role enforcement boundaries">
              <div className="orb-role-row" role="listitem">
                <strong>Treasury Admin</strong>
                <span className="orb-muted">Activates policy versions and approves exact SHA-256 intent digests.</span>
              </div>
              <div className="orb-role-row" role="listitem">
                <strong>Finance Operator</strong>
                <span className="orb-muted">Reserves capacity and dispatches approved transfers under single-use nonces.</span>
              </div>
              <div className="orb-role-row" role="listitem">
                <strong>Delegated Agent</strong>
                <span className="orb-muted">Submits bounded deficit proposals inside time-limited grants with zero key custody.</span>
              </div>
            </div>
          </div>
        </section>

        <section
          className="orb-panel orb-reactive-card orb-span-full"
          aria-labelledby="home-routes-heading"
        >
          <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
            <div className="orb-stack-8">
              <h2 id="home-routes-heading">Three routes, different assets.</h2>
              <p>
                Circle CCTP carries test USDC. LayerZero OFT uses ORBLZ. Axelar ITS uses ORBAX. Check the verification badge before use.
              </p>
            </div>
            <Link href="/integrations" className="orb-btn orb-btn-secondary">
              Filter supported routes
            </Link>
          </div>
          <div className="orb-table-wrap" tabIndex={0} role="region" aria-label="Configured routes summary">
            <table className="orb-table">
              <thead>
                <tr>
                  <th scope="col">Route</th>
                  <th scope="col">Provider</th>
                  <th scope="col">Operation</th>
                  <th scope="col">Verification</th>
                  <th scope="col">Availability</th>
                </tr>
              </thead>
              <tbody>
                {CANONICAL_ROUTES.map((entry) => {
                  const badge = EVIDENCE_BADGE_MAP[entry.capability.evidence];
                  return (
                    <tr key={entry.capability.route}>
                      <td>
                        <span className="orb-code-id">{entry.capability.route}</span>
                      </td>
                      <td>{entry.provider}</td>
                      <td>{entry.capability.actions.join(", ")}</td>
                      <td>
                        <span className={`orb-chip orb-chip-${badge.tone}`}>
                          {badge.label}
                        </span>
                      </td>
                      <td>
                        <span className="orb-chip orb-chip-error">Unavailable</span>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </section>

        <section
          className="orb-panel orb-reactive-card orb-col-6"
          aria-labelledby="home-recovery-heading"
        >
          <span className="orb-chip orb-chip-warning">Recovery</span>
          <h2 id="home-recovery-heading">When a deposit fails.</h2>
          <p>
            Eligible vault funds can be retried or reclaimed by their beneficiary. This cannot undo the bridge transfer.
          </p>
          <p className="orb-muted">
            Only outbound Circle CCTP transfers with <code className="orb-mono">REFERENCE_DEPOSIT</code> create segregated claims inside <code className="orb-mono">OrbitraVault</code> on Sepolia.
          </p>
        </section>

        <section
          className="orb-panel orb-reactive-card orb-col-6"
          aria-labelledby="home-teams-heading"
        >
          <span className="orb-chip orb-chip-accent">Teams</span>
          <h2 id="home-teams-heading">For finance teams, fintechs and developers.</h2>
          <p>
            Plan treasury movements, inspect exceptions and export records.
          </p>
          <p className="orb-muted">
            Enforces separate roles for Treasury Admin, Finance Operator, Read-Only Auditor, Integration Developer, and Delegated Agent.
          </p>
        </section>

        <section
          className="orb-panel orb-reactive-card orb-col-6"
          aria-labelledby="home-proof-heading"
        >
          <span className="orb-chip orb-chip-unknown">Proof</span>
          <h2 id="home-proof-heading">Inspect the evidence.</h2>
          <p>
            View transaction references and the deployment record.
          </p>
          <div className="orb-alert orb-alert-unknown">
            <strong>No published testnet proof yet.</strong>
            <p className="orb-muted">
              Live explorer links and deployment hashes are omitted until live gates L01-L08 are verified.
            </p>
          </div>
          <Link href="/demo" className="orb-btn orb-btn-secondary">
            Inspect fixture walkthrough
          </Link>
        </section>

        <section
          className="orb-panel orb-reactive-card orb-col-6"
          aria-labelledby="home-build-heading"
        >
          <span className="orb-chip orb-chip-warning">Build</span>
          <h2 id="home-build-heading">Build with Orbitra.</h2>
          <p>
            Test assets only. No independent audit.
          </p>
          <div className="orb-row-wrap">
            <Link href="/app" className="orb-btn orb-btn-primary">
              Launch testnet app
            </Link>
            <Link href="/docs" className="orb-btn orb-btn-secondary">
              Explore the docs
            </Link>
          </div>
        </section>
      </div>
    </div>
  );
}
