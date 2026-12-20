import type { Metadata } from "next";
import { API_VERSION, getCanonicalUrl, getOrbitraMode } from "../../src/docs";
import { CodePanel } from "../../src/ui/marketing/code-panel";
import {
  BtnLink,
  Card,
  ExtLink,
  Feature,
  Icon,
  Kv,
  LiveBadge,
  Pill,
  PubSub,
  TextLink,
} from "../../src/ui/marketing/kit";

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
    <main id="main-content" tabIndex={-1}>
      <PubSub
        kicker="Developers"
        badges={
          <>
            <Pill tone="brand">
              API {API_VERSION} · {mode}
            </Pill>
            <LiveBadge mode={mode} />
          </>
        }
        title="Build with Orbitra"
        desc="Request a quote, prepare a transfer and inspect its receipt with the SDK. The typed API and clients share one schema."
        actions={
          <>
            <BtnLink href="/docs/developers/api-reference" primary>
              Open API reference <Icon name="arrow" />
            </BtnLink>
            <BtnLink href="/docs/developers/sdk">Read SDK guide</BtnLink>
          </>
        }
      />
      <div className="wrap page-block">
        <div className="grid g2">
          <Card id="dev-quickstart">
            <div className="card-heading">
              <h3>Quickstart · TypeScript SDK</h3>
              <Pill tone="brand">API {API_VERSION}</Pill>
            </div>
            <p style={{ marginBottom: 14 }}>
              Install <code>@orbitra/sdk</code> (TypeScript) or <code>orbitra-sdk</code> (Rust), generated from OpenAPI
              3.1.0. Standalone clients under <code>examples/</code> support <code>health</code>, <code>routes</code>,{" "}
              <code>quickstart</code> and <code>inspect</code>.
            </p>
            <CodePanel code={QUICKSTART_TS} language="TypeScript" />
            <div style={{ marginTop: 15 }}>
              <TextLink href="/docs/developers/sdk">SDK guide</TextLink>
            </div>
          </Card>
          <Card id="dev-api">
            <div className="card-heading">
              <h3>API · runtime endpoints</h3>
              <Pill tone="info">Read-only discovery</Pill>
            </div>
            <p style={{ marginBottom: 14 }}>
              Public endpoints report health, manifest capabilities, networks, assets and route verification status.
              Authenticated mutations enforce session cookies, CSRF headers and idempotency keys.
            </p>
            <CodePanel code={API_SAMPLE} language="HTTP" />
            <div style={{ marginTop: 15 }}>
              <TextLink href="/docs/developers/api-reference">API reference</TextLink>
            </div>
          </Card>
        </div>

        <div className="grid g3" style={{ marginTop: 17 }}>
          <Feature
            icon="activity"
            title="Events and timeline"
            desc="State transitions validate against transition.schema.json and expose causal history via the intent timeline. Outbound webhooks are not routed in this release."
            href="/docs/developers/events-webhooks"
            label="Event reference"
          />
          <Feature
            icon="alert"
            title="Error codes"
            desc="Handle denial, amount precision, unknown submission and discrepancy failures."
            href="/docs/developers/errors"
            label="Error reference"
          />
          <Feature
            icon="code"
            title="Examples"
            desc="Deterministic worked accounting examples and canonical HTTP fixture vectors under spec/fixtures/."
            href="/docs/developers/examples"
            label="View examples"
          />
        </div>

        <section className="section compact" id="dev-source">
          <Card>
            <h3>Source and canonical specification</h3>
            <Kv label="API version">
              <code>{API_VERSION}</code>
            </Kv>
            <Kv label="Schema">
              <code>spec/openapi.yaml</code>
            </Kv>
            <Kv label="Monorepo">
              <code>Zerovant-Labs/orbitra</code> (apps/web, packages/sdk, crates/*, contracts/*)
            </Kv>
            {isTestnet ? (
              <Kv label="Source">
                <ExtLink href="https://github.com/Zerovant-Labs/orbitra/tree/main/spec">spec/</ExtLink>
              </Kv>
            ) : null}
            <p className="small" style={{ margin: "12px 0" }}>
              {isTestnet
                ? "Connected to live TESTNET manifest routes (/api/v1/capabilities and /api/v1/routes)."
                : "Local development: no unverified remote proof links are published."}
            </p>
            <TextLink href="/docs">Browse all developer documentation</TextLink>
          </Card>
        </section>
      </div>
    </main>
  );
}
