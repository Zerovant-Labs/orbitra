import type { Metadata } from "next";
import Link from "next/link";
import { EVIDENCE_BADGE_MAP, FIXTURE_SCENARIOS, LIVE_TESTNET_PROOFS, getCanonicalRoutes, getCanonicalUrl, getOrbitraMode } from "../src/docs";
import { HeroStarfieldCanvas } from "../src/components/ui/animated-shader-hero";
import { FlowSteps } from "../src/ui/home/flow-steps";
import { HeroGraph } from "../src/ui/home/hero-graph";
import { Icon, Pill } from "../src/ui/home/icon";
import { EthMark, StellarMark } from "../src/ui/home/orbit-art";
import { Card, Feature, Permissions, RecoveryGraphic, RouteTable } from "../src/ui/home/sections";

export const metadata: Metadata = {
  title: "One treasury. Multiple chains. Verify every outcome. | Orbitra",
  description: "Know where every payment went, even when a deposit fails.",
  alternates: { canonical: getCanonicalUrl("/") },
};

const RAILS = [
  "Circle CCTP V2",
  "LayerZero OFT V2",
  "Axelar ITS",
  "Soroban policy",
  "Ethereum Sepolia",
  "Stellar Testnet",
  "OrbitraVault",
  "Exact-digest approval",
  "PostgreSQL reconciliation",
];

const TONE: Record<string, string> = { unknown: "", warning: "warn", success: "success", error: "error" };

export default function HomePage() {
  const mode = getOrbitraMode();
  const isTestnet = mode === "TESTNET";
  const routes = getCanonicalRoutes(mode);
  const evidence: Record<string, { label: string; tone: string }> = {};
  for (const r of routes) {
    const b = EVIDENCE_BADGE_MAP[r.capability.evidence];
    evidence[r.capability.route] = { label: b.label, tone: TONE[b.tone] ?? "" };
  }
  const recoverable = FIXTURE_SCENARIOS.find((s) => s.id === "recoverable") ?? FIXTURE_SCENARIOS[1];
  const proofs = LIVE_TESTNET_PROOFS.slice(3, 6);

  return (
    <>
      <section className="hero hero-home">
        <HeroStarfieldCanvas className="orb-hero-starfield" />
        <div className="aurora" aria-hidden="true">
          <i />
          <i />
          <i />
        </div>
        <div className="hero-grid" aria-hidden="true" />
        <div className="cursor-glow" aria-hidden="true" />
        <div className="wrap hero-inner" style={{ marginTop: 44 }}>
          <div className="hero-copy">
            <div className="eyebrow">
              <span className="eyebrow-chains" aria-hidden="true">
                <span className="chain-mark stellar"><StellarMark /></span>
                <span className="chain-mark eth"><EthMark /></span>
              </span>
              Cross-chain treasury infrastructure
            </div>
            <h1 className="hero-title">
              <span className="line">One treasury.</span>
              <span className="line">Multiple chains.</span>
              <span className="line payoff">
                <em>Verify every outcome.</em>
              </span>
            </h1>
            <p className="hero-lead">
              Know where every payment went, even when a deposit fails.
            </p>
            <div className="hero-buttons">
              <Link href="/app" className="btn primary">
                Launch testnet app <Icon name="arrow" size={19} />
              </Link>
              <Link href="/judge" className="btn">
                Quick preview
              </Link>
              <Link href="/docs" className="btn">
                <Icon name="book" size={17} /> Explore the docs
              </Link>
            </div>
            <div className="hero-note">
              <span>
                <Icon name="shield" size={15} /> Policy-enforced
              </span>
              <span>
                <Icon name="checkcircle" size={15} /> Evidence-driven
              </span>
              <span>
                <Icon name="recovery" size={15} /> Bounded recovery
              </span>
            </div>
          </div>
          <div className="hero-visual">
            <div id="hero-graph">
              <HeroGraph evidence={evidence} />
            </div>
          </div>
        </div>
        <div className="wrap prooftape">
          <div>
            <div className="metric" data-count="3">3</div>
            <p>Independent settlement rails</p>
          </div>
          <div>
            <div className="metric" data-count="4">4</div>
            <p>Directed testnet routes</p>
          </div>
          <div>
            <div className="metric" data-count="2">2</div>
            <p>Networks {"\u00b7"} Stellar &amp; Sepolia</p>
          </div>
          <div>
            <div className="metric" data-count="1">1</div>
            <p>Resolution per claim: retry or reclaim</p>
          </div>
        </div>
      </section>

      <div className="marquee" role="region" aria-label="Infrastructure Orbitra works with">
        <div className="marquee-track">
          {[0, 1].map((k) =>
            RAILS.map((r) => (
              <span key={`${k}-${r}`} className="marquee-item" aria-hidden={k ? "true" : undefined}>
                <i />
                {r}
              </span>
            )),
          )}
        </div>
      </div>

      <section className="section">
        <div className="wrap">
          <div className="section-intro">
            <div className="eyebrow">Designed for treasury operations</div>
            <h2>
              A transfer can arrive before the job is done.
            </h2>
            <p>
              Funds landing is only half of a transfer. Orbitra tracks each asset, waits for proof of delivery and tells you clearly what you can still do if something fails.
            </p>
          </div>
          <div className="grid g3">
            <Feature icon="shield" title="Policy at the source" desc="Immutable Soroban policies bind budget, route, fees, beneficiaries and authorization before any dispatch." href="/product" label="Understand policies" />
            <Feature icon="transfer" title="Independent rails" desc="Circle CCTP V2 for test USDC, LayerZero OFT for ORBLZ and Axelar ITS for ORBAX." href="/integrations" label="Explore routes" />
            <Feature icon="recovery" title="Recoverable settlement" desc="If a supported deposit fails after funds arrive, the eligible claim remains isolated in the vault." href="/demo" label="Inspect failure path" />
          </div>
        </div>
      </section>

      <section className="section rule">
        <div className="wrap">
          <div className="section-intro">
            <div className="eyebrow">Settlement lifecycle</div>
            <h2>From intent to verified outcome.</h2>
            <p>Each step leaves a receipt, and arriving is never counted as finished.</p>
            <span className="flow-scroll-hint" aria-hidden="true">
              <i />
              Scroll to step through
            </span>
          </div>
          <div id="home-flow">
            <FlowSteps />
          </div>
        </div>
      </section>

      <section className="section rule">
        <div className="wrap grid g2 recovery-split" style={{ alignItems: "center", gap: 48 }}>
          <div>
            <div className="eyebrow">Recovery boundaries</div>
            <h2 style={{ fontSize: "clamp(32px,4vw,52px)", letterSpacing: "-.05em" }}>
              When a deposit fails.
            </h2>
            <p style={{ fontSize: "16.5px", margin: "18px 0 22px" }}>
              The bridge can succeed and the deposit can still fail. On supported routes, Orbitra keeps the funds set aside for the rightful recipient until they are retried or reclaimed.
            </p>
            <Link href="/demo" className="textlink">
              {isTestnet ? "Replay the failure scenario" : "Inspect the failure scenario"} <Icon name="arrow" />
            </Link>
          </div>
          <RecoveryGraphic
            gross={recoverable.sourceGross}
            fee={recoverable.actualFee}
            claim={recoverable.claimRemaining}
          />
        </div>
      </section>

      <section className="section rule">
        <div className="wrap">
          <div className="between wraprow section-title">
            <div>
              <div className="eyebrow">Evidence</div>
              <h2>Inspect the evidence.</h2>
              <p>
                {isTestnet
                  ? "Recorded testnet transactions with explorer links."
                  : "No published testnet proof yet. Fixture walkthroughs are not live evidence."}
              </p>
            </div>
            <Link href="/demo" className="btn">
              {isTestnet ? "View all proof references" : "Inspect fixture walkthrough"} <Icon name="arrow" />
            </Link>
          </div>
          {isTestnet ? (
            <div className="grid g3">
              {proofs.map((p) => (
                <Card key={p.id}>
                  <div className="between">
                    <Pill tone="brand">{p.id}</Pill>
                    <span className="good">
                      <Icon name="checkcircle" size={20} />
                    </span>
                  </div>
                  <h3 style={{ margin: "16px 0 8px" }}>{p.label}</h3>
                  <p className="small">{p.detail}</p>
                  <a className="textlink" href={p.explorerUrl} target="_blank" rel="noopener noreferrer" style={{ marginTop: 16 }}>
                    Explorer <Icon name="external" size={13} />
                  </a>
                </Card>
              ))}
            </div>
          ) : (
            <Card>
              <div className="between">
                <Pill tone="warn">Unverified</Pill>
              </div>
              <h3 style={{ margin: "16px 0 8px" }}>No published testnet proof yet.</h3>
              <p className="small">Transaction references appear here once testnet proof is published.</p>
            </Card>
          )}
        </div>
      </section>

      <section className="section rule">
        <div className="wrap">
          <div className="between wraprow section-title">
            <div>
              <div className="eyebrow">Routes</div>
              <h2>Three routes, different assets.</h2>
              <p>Four one-way routes. Each states which asset moves and whom you are trusting.</p>
            </div>
            <Link href="/integrations" className="btn">
              Explore integrations <Icon name="arrow" />
            </Link>
          </div>
          <RouteTable evidence={evidence} testnet={isTestnet} />
        </div>
      </section>

      <section className="section rule">
        <div className="wrap">
          <div className="section-intro">
            <div className="eyebrow">Separation of duties</div>
            <h2>
              Human-defined policy. Agents propose. Authorized people decide.
            </h2>
          </div>
          <p style={{ marginBottom: 18 }}>
            Trust assumptions: each route depends on its provider (Circle attestation, LayerZero verification and execution, or Axelar verifiers). The
            contracts are not independently audited. <Link href="/security" className="textlink">Read the security boundaries</Link>.
          </p>
          <Card className="flush">
            <Permissions />
          </Card>
        </div>
      </section>

      <section className="section rule">
        <div className="wrap">
          <div className="section-intro">
            <div className="eyebrow">Who it is for</div>
            <h2>For finance teams, fintechs and developers.</h2>
          </div>
          <div className="grid g3">
            <Feature icon="shield" title="Treasury admin" desc="Review policy versions and approve exact intent digests." href="/app/policies" label="Review policies" />
            <Feature icon="transfer" title="Finance operator" desc="Prepare and sign dispatch transactions after authorization." href="/app/transfers" label="Inspect transfers" />
            <Feature icon="audit" title="Auditor" desc="Inspect events, evidence, account balances and reconciliation." href="/app/audit" label="Explore audit trail" />
          </div>
        </div>
      </section>

      <section className="section compact" style={{ paddingBottom: 96 }}>
        <div className="wrap">
          <Card className="cta-band">
            <div className="between wraprow" style={{ gap: 28 }}>
              <div>
                <div className="eyebrow">Get started</div>
                <h2>Build with Orbitra.</h2>
                <p style={{ marginTop: 10, fontSize: 16 }}>
                  Start with the versioned SDK. Testnet assets only, and not yet independently audited.
                </p>
              </div>
              <div className="hero-buttons">
                <Link href="/developers" className="btn">
                  Developer portal <Icon name="arrow" />
                </Link>
                <Link href="/app" className="btn primary">
                  Launch testnet app <Icon name="arrow" />
                </Link>
              </div>
            </div>
          </Card>
        </div>
      </section>
    </>
  );
}
