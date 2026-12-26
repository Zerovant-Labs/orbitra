import type { Metadata } from "next";
import Link from "next/link";
import { EVIDENCE_BADGE_MAP, LIVE_TESTNET_PROOFS, getCanonicalRoutes, getCanonicalUrl, getOrbitraMode } from "../src/docs";
import { CCTP_CLI_PROOFS, RECLAIM_EXAMPLE } from "../src/cctp-proof";
import { HeroStarfieldCanvas } from "../src/components/ui/animated-shader-hero";
import { FlowSteps } from "../src/ui/home/flow-steps";
import { HeroGraph } from "../src/ui/home/hero-graph";
import { Icon, Pill } from "../src/ui/home/icon";
import { EthMark, StellarMark } from "../src/ui/home/orbit-art";
import { OutcomeFlow } from "../src/ui/home/outcome-flow";
import { Card, Feature, RouteTable } from "../src/ui/home/sections";

export const metadata: Metadata = {
  title: "One treasury. Multiple chains. Verify every outcome. | Tallyrail",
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
            <p className="hero-answer">
              <strong>The transfer arrived but the deposit failed. Who has the money?</strong> On the CCTP route to Sepolia it stays in a
              vault, and only the named recipient can retry the deposit or take it. A treasury operator sets the limits, and a Soroban
              contract on Stellar must approve each payment before it leaves.
            </p>
            <div className="hero-buttons">
              <Link href="/judge" className="btn primary">
                Try the demo {"\u00b7"} No wallet <Icon name="arrow" size={19} />
              </Link>
              <Link href="/app" className="btn">
                Open testnet app
              </Link>
              <Link href={`/verify?hash=${RECLAIM_EXAMPLE}`} className="btn">
                <Icon name="checkcircle" size={17} /> Verify a real transfer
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
            <p>Cross-chain protocols</p>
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

      <div className="marquee" role="region" aria-label="Infrastructure Tallyrail works with">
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
              Funds landing is only half of a transfer. Tallyrail tracks each asset, waits for proof of delivery and tells you clearly what you can still do if something fails.
            </p>
          </div>
          <div className="grid g3">
            <Feature icon="shield" title="Policy at the source" desc="Immutable Soroban policies bind budget, route, fees, beneficiaries and authorization before any dispatch." href="/product" label="Understand policies" />
            <Feature icon="transfer" title="Independent rails" desc="Circle CCTP V2 for test USDC, LayerZero OFT for ORBLZ and Axelar ITS for ORBAX." href="/integrations" label="Explore routes" />
            <Feature icon="recovery" title="Recoverable settlement" desc="If a supported deposit fails after funds arrive, the eligible claim remains isolated in the vault." href="/demo" label="Inspect failure path" />
          </div>
          <div className="outcome-story">
            <h3>When a deposit fails.</h3>
            <p>
              The bridge can succeed and the deposit can still fail. On supported routes, Tallyrail keeps the funds set aside for the rightful recipient until they are retried or reclaimed.
            </p>
            <OutcomeFlow />
            <Link href="/demo" className="textlink">
              {isTestnet ? "Replay the failure scenario" : "Inspect the failure scenario"} <Icon name="arrow" />
            </Link>
          </div>
        </div>
      </section>

      <section className="section rule">
        <div className="wrap">
          <div className="section-intro">
            <div className="eyebrow">Settlement lifecycle</div>
            <h2>From intent to verified outcome.</h2>
            <p>Each step leaves a receipt, and arriving is never counted as finished.</p>
          </div>
          <FlowSteps />
        </div>
      </section>

      <section className="section rule">
        <div className="wrap">
          <div className="between wraprow section-title">
            <div>
              <div className="eyebrow">Routes</div>
              <h2>Three protocols, four directed routes.</h2>
              <p>Three one-way routes go from Stellar to Sepolia and one returns. Each states which asset moves and whom you are trusting.</p>
            </div>
            <Link href="/integrations" className="btn">
              Explore integrations <Icon name="arrow" />
            </Link>
          </div>
          <RouteTable evidence={evidence} testnet={isTestnet} />
          <p style={{ marginTop: 18 }}>
            Trust assumptions: each route depends on its provider (Circle attestation, LayerZero verification and execution, or Axelar verifiers). The
            contracts are not independently audited. <Link href="/security" className="textlink">Read the security boundaries</Link>.
          </p>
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
                  : "CCTP verified on testnet by CLI and through the web app. The walkthroughs on this site use sample data."}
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
              <Pill tone="brand">CCTP testnet round trip</Pill>
              <p className="small" style={{ margin: "14px 0" }}>Test tokens only. Run by CLI, not by this API or web app.</p>
              <ul>
                {CCTP_CLI_PROOFS.map((p) => (
                  <li key={p.url} style={{ marginBottom: 8 }}>
                    <a className="textlink" href={p.url} target="_blank" rel="noopener noreferrer">
                      {p.label} ({p.chain}) <Icon name="external" size={13} />
                    </a>
                  </li>
                ))}
              </ul>
              <Link className="textlink" href={`/verify?hash=${CCTP_CLI_PROOFS[0]!.url.split("/").pop()}`}>
                Verify a transaction here <Icon name="arrow" size={13} />
              </Link>
            </Card>
          )}
        </div>
      </section>

      <section className="section compact" style={{ paddingBottom: 96 }}>
        <div className="wrap">
          <Card className="cta-band">
            <div className="between wraprow" style={{ gap: 28 }}>
              <div>
                <div className="eyebrow">Get started</div>
                <h2>Build with Tallyrail.</h2>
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
