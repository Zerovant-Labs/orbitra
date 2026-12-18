import type { Metadata } from "next";
import Link from "next/link";
import { AnimatedShaderHero } from "../src/components/ui/animated-shader-hero";
import {
  BuildLinks,
  DustCheck,
  ProblemFlow,
  ProcessTrack,
  ProofStamp,
  RecoveryFork,
  RoleMatrix,
  RouteRails,
  TeamTabs,
} from "../src/components/home-visuals";
import { EcosystemTopology } from "../src/ecosystem";
import {
  EVIDENCE_BADGE_MAP,
  FIXTURE_SCENARIOS,
  getCanonicalRoutes,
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
  const isTestnet = mode === "TESTNET";
  const routes = getCanonicalRoutes(mode);
  const recoverable =
    FIXTURE_SCENARIOS.find((s) => s.id === "recoverable") ?? FIXTURE_SCENARIOS[1];

  return (
    <>
      <AnimatedShaderHero
        eyebrow="Cross-chain treasury infrastructure"
        modeBadge={`Mode: ${mode}`}
        proofBadge={
          isTestnet ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."
        }
        headline="Move capital across chains. Know it settles."
        subtitle="Set treasury limits, follow funds across networks and verify the destination action."
        operationalNote={
          isTestnet
            ? "Live testnet active across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS (Stellar Testnet <-> Sepolia)."
            : "Local fixture mode. Treasury operations are unavailable until testnet gates close."
        }
        primaryCta={{ label: "Launch testnet app", href: "/app" }}
        secondaryCta={{ label: "Explore the docs", href: "/docs" }}
        rightSlot={<EcosystemTopology mode={mode} routes={routes} />}
      />

      <div className="orb-container orb-landing-sections">
        <div className="orb-grid">
          <section
            className="orb-panel orb-reactive-card orb-span-full"
            aria-labelledby="home-problem-heading"
          >
            <span className="orb-chip orb-chip-warning">
              {isTestnet ? "Problem · Verified failure pattern" : "Problem · Local fixture"}
            </span>
            <h2 id="home-problem-heading">A transfer can arrive before the job is done.</h2>
            <p>In this example the funds arrived and the deposit failed.</p>
            <ProblemFlow
              gross={recoverable.sourceGross}
              fee={recoverable.actualFee}
              claim={recoverable.claimRemaining}
            />
          </section>

          <section
            className="orb-panel orb-reactive-card orb-col-6"
            aria-labelledby="home-process-heading"
          >
            <span className="orb-chip orb-chip-accent">Process</span>
            <h2 id="home-process-heading">From intent to verified outcome.</h2>
            <p>Set limits, authorize the transfer, confirm arrival and check the deposit.</p>
            <ProcessTrack />
          </section>

          <section
            className="orb-panel orb-reactive-card orb-col-6"
            aria-labelledby="home-policy-heading"
          >
            <span className="orb-chip orb-chip-accent">Policy</span>
            <h2 id="home-policy-heading">
              Human-defined policy. Agents propose. Authorized people decide.
            </h2>
            <RoleMatrix />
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
            <RouteRails routes={routes} badges={EVIDENCE_BADGE_MAP} />
            <DustCheck />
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
            <RecoveryFork />
          </section>

          <section
            className="orb-panel orb-reactive-card orb-col-6"
            aria-labelledby="home-teams-heading"
          >
            <span className="orb-chip orb-chip-accent">Teams</span>
            <h2 id="home-teams-heading">For finance teams, fintechs and developers.</h2>
            <p>Plan treasury movements, inspect exceptions and export records.</p>
            <TeamTabs />
          </section>

          <section
            className="orb-panel orb-reactive-card orb-col-6"
            aria-labelledby="home-proof-heading"
          >
            <span className={isTestnet ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
              Proof
            </span>
            <h2 id="home-proof-heading">Inspect the evidence.</h2>
            <p>View transaction references and the deployment record.</p>
            <ProofStamp mode={mode} />
            <p className="orb-muted">
              {isTestnet
                ? "All eight live proof records (L01-L08 across CCTP V2, LayerZero OFT V2, and Axelar ITS) verified on Stellar Testnet and Ethereum Sepolia."
                : "No published testnet proof yet."}
            </p>
            <Link href="/demo" className="orb-btn orb-btn-secondary">
              {isTestnet ? "Inspect live testnet proofs" : "Inspect fixture walkthrough"}
            </Link>
          </section>

          <section
            className="orb-panel orb-reactive-card orb-col-6"
            aria-labelledby="home-build-heading"
          >
            <span className="orb-chip orb-chip-warning">Build</span>
            <h2 id="home-build-heading">Build with Orbitra.</h2>
            <p>Test assets only. No independent audit.</p>
            <BuildLinks />
          </section>
        </div>
      </div>
    </>
  );
}
