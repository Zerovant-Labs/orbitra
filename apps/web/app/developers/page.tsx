import type { Metadata } from "next";
import Link from "next/link";
import { CodeBlockPanel } from "../../src/components/widgets";
import { API_VERSION, getCanonicalUrl, getOrbitraMode } from "../../src/docs";

export const metadata: Metadata = {
  title: "Build with Orbitra | Orbitra",
  description: "Request a quote, prepare a transfer and inspect its receipt with the SDK.",
  alternates: {
    canonical: getCanonicalUrl("/developers"),
  },
};

const QUICKSTART_TS = `import { Orbitra } from "@orbitra/sdk";

// Point ORBITRA_API_URL at a running orbitra-api instance (e.g. https://orbitra.79-137-204-191.nip.io).
const client = new Orbitra({ baseUrl: process.env.ORBITRA_API_URL });

const capabilities = await client.capabilities();
console.log(capabilities.routes.length, "routes returned");`;

const API_SAMPLE = `GET /healthz
GET /readyz
GET /api/v1/capabilities
GET /api/v1/routes`;

export default function DevelopersPage() {
  const mode = getOrbitraMode();
  const isTestnet = mode === "TESTNET";

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className="orb-chip orb-chip-accent">API {API_VERSION} · {mode}</span>
            <span className={isTestnet ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
              {isTestnet ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."}
            </span>
          </div>
          <h1 className="orb-hero-title">Build with Orbitra</h1>
          <p className="orb-lead">
            Request a quote, prepare a transfer and inspect its receipt with the SDK.
          </p>
          <div className="orb-row-wrap">
            <Link href="/docs/developers/api-reference" className="orb-btn orb-btn-primary">
              Open API reference
            </Link>
            <Link href="/docs/developers/sdk" className="orb-btn orb-btn-secondary">
              Read SDK guide
            </Link>
          </div>
        </header>

        <div className="orb-rail-nav" style={{ minWidth: 0 }}>
          <nav className="orb-panel" aria-label="Developer sections">
            <h2>Developer sections</h2>
            <ul className="orb-docs-nav-list">
              <li><a href="#dev-quickstart" className="orb-docs-nav-link">Quickstart</a></li>
              <li><a href="#dev-api" className="orb-docs-nav-link">API</a></li>
              <li><a href="#dev-events" className="orb-docs-nav-link">Events</a></li>
              <li><a href="#dev-examples" className="orb-docs-nav-link">Examples</a></li>
              <li><a href="#dev-source" className="orb-docs-nav-link">Source</a></li>
            </ul>
          </nav>
        </div>

        <div className="orb-rail-primary" style={{ minWidth: 0 }}>
          <section id="dev-quickstart" className="orb-panel" aria-labelledby="dev-quickstart-h">
            <h2 id="dev-quickstart-h">Quickstart</h2>
            <p>
              Install <code className="orb-mono">@orbitra/sdk</code> (TypeScript) or <code className="orb-mono">orbitra-sdk</code> (Rust) generated directly from OpenAPI 3.1.0. Standalone clients under <code className="orb-mono">examples/</code> support <code className="orb-mono">health</code>, <code className="orb-mono">routes</code>, <code className="orb-mono">quickstart</code>, and <code className="orb-mono">inspect</code>.
            </p>
            <CodeBlockPanel code={QUICKSTART_TS} language="typescript" />
          </section>

          <section id="dev-api" className="orb-panel" aria-labelledby="dev-api-h">
            <h2 id="dev-api-h">API</h2>
            <p>
              Public endpoints report service health, manifest capabilities, networks, assets, and route verification status. Authenticated mutations enforce session cookies, CSRF headers, and strict idempotency keys.
            </p>
            <CodeBlockPanel code={API_SAMPLE} language="http" />
          </section>

          <section id="dev-events" className="orb-panel" aria-labelledby="dev-events-h">
            <h2 id="dev-events-h">Events</h2>
            <p>
              State transitions validate against <code className="orb-mono" style={{ overflowWrap: "anywhere" }}>transition.schema.json</code> and expose causal history via <code className="orb-mono" style={{ overflowWrap: "anywhere" }}>/api/v1/intents/&#123;intentId&#125;/timeline</code>. Outbound webhooks remain disabled in H (Tier P only).
            </p>
            <Link href="/docs/developers/events-webhooks" className="orb-footer-link">
              View events and webhook boundaries
            </Link>
          </section>

          <section id="dev-examples" className="orb-panel" aria-labelledby="dev-examples-h">
            <h2 id="dev-examples-h">Examples</h2>
            <p>
              Review deterministic worked accounting examples and canonical HTTP fixture vectors under <code className="orb-mono">spec/fixtures/</code>.
            </p>
            <div className="orb-row-wrap">
              <Link href="/docs/developers/examples" className="orb-btn orb-btn-secondary">
                Worked examples
              </Link>
              <Link href="/docs/developers/errors" className="orb-btn orb-btn-secondary">
                Error catalog
              </Link>
            </div>
          </section>

          <section id="dev-source" className="orb-panel" aria-labelledby="dev-source-h">
            <h2 id="dev-source-h">Source</h2>
            <p>
              Monorepo workspace target: <code className="orb-mono">Zerovant-Labs/orbitra</code> (<code className="orb-mono">apps/web</code>, <code className="orb-mono">packages/sdk</code>, <code className="orb-mono">packages/generated-types</code>, <code className="orb-mono">crates/*</code>, <code className="orb-mono">contracts/*</code>).
            </p>
            <p className="orb-muted" style={{ overflowWrap: "anywhere" }}>
              {isTestnet
                ? "Connected to live TESTNET manifest routes (/api/v1/capabilities and /api/v1/routes)."
                : "Public repository link unavailable until publication verification."}
            </p>
          </section>
        </div>

        <aside className="orb-rail-context" aria-label="SDK status" style={{ minWidth: 0 }}>
          <section className="orb-panel">
            <h3>Schema pinning</h3>
            <p className="orb-muted">
              {isTestnet
                ? <>Generated from <code className="orb-mono" style={{ overflowWrap: "anywhere" }}>spec/openapi.yaml</code> (<code className="orb-mono">{API_VERSION}</code>). Live CCTP V2, LayerZero OFT V2, and Axelar ITS contracts verified on Stellar Testnet and Sepolia.</>
                : <>Generated from <code className="orb-mono" style={{ overflowWrap: "anywhere" }}>spec/openapi.yaml</code> (<code className="orb-mono">{API_VERSION}</code>). No unverified remote proof links are published.</>}
            </p>
            <span className={isTestnet ? "orb-chip orb-chip-success" : "orb-chip orb-chip-warning"}>
              {isTestnet ? "Live API · TESTNET" : "Local development · LOCAL"}
            </span>
          </section>
        </aside>
      </div>
    </div>
  );
}
