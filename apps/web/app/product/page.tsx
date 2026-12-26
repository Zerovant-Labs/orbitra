import type { Metadata } from "next";
import { getCanonicalRoutes, getCanonicalUrl, getOrbitraMode } from "../../src/docs";
import {
  AlertBox,
  BtnLink,
  Card,
  Feature,
  Icon,
  LiveBadge,
  Permissions,
  Pill,
  PubSub,
  RouteTable,
  toRouteView,
} from "../../src/ui/marketing/kit";

export const metadata: Metadata = {
  title: "One treasury. Multiple chains. | Tallyrail",
  description: "See balances, approve proposals and reconcile each outcome.",
  alternates: {
    canonical: getCanonicalUrl("/product"),
  },
};

export default function ProductPage() {
  const mode = getOrbitraMode();
  const routes = getCanonicalRoutes(mode);
  const enabledCount = routes.filter((r) => r.capability.available).length;

  return (
    <div>
      <PubSub
        kicker="Product"
        badges={
          <>
            <Pill tone="brand">Product · {mode}</Pill>
            <LiveBadge mode={mode} />
          </>
        }
        title="One treasury. Multiple chains."
        desc="See balances, approve proposals and reconcile each outcome. Define who can move funds, enforce asset-specific limits, and reconcile every result against observed chain evidence."
        actions={
          <>
            <BtnLink href="/how-it-works" primary>
              See the workflow <Icon name="arrow" />
            </BtnLink>
            <BtnLink href="/integrations">Supported routes</BtnLink>
          </>
        }
      />
      <div className="wrap page-block">
        <div className="grid g3">
          <Feature
            icon="wallet"
            title="Treasury"
            desc="Each organization isolates test capital inside dedicated Soroban treasury contracts. Balances are tracked per native asset with no cross-currency conversion or USD valuation."
            href="/app/accounts"
            label="View accounts"
          />
          <Feature
            icon="shield"
            title="Limits"
            desc="Immutable policy versions enforce per-intent, UTC daily and lifetime exposure caps, destination allowlists, approved actions and admin approval thresholds."
            href="/app/policies"
            label="View policies"
          />
          <Feature
            icon="ledger"
            title="Fees"
            desc="Amounts are canonical integer strings in atomic units. Seven-to-six decimal routes reject dust before signing, and operator native gas is accounted separately."
            href="/app/ledger"
            label="View ledger"
          />
          <Feature
            icon="transfer"
            title="Execution"
            desc="Every transfer binds a wallet digest approval (ORBITRA/INTENT/1), a single-use dispatch nonce, independent source and destination observation and ledger reconciliation."
            href="/app/transfers/new"
            label="Prepare a transfer"
          />
          <Feature
            icon="recovery"
            title="Claims"
            desc="A failed or stalled outbound CCTP reference deposit keeps a segregated OrbitraVault claim that only the named beneficiary can retry or reclaim: at once after a capacity rejection, otherwise 24 hours after funding."
            href="/app/recovery"
            label="View recovery"
          />
          <Feature
            icon="audit"
            title="Release evidence"
            desc="Inspect published testnet proofs, contract references and explicit limitations."
            href="/demo"
            label="Inspect records"
          />
        </div>

        <section className="section compact">
          <div className="section-title">
            <h2>Role boundaries</h2>
            <p>Each actor has an explicit permission.</p>
          </div>
          <Card className="flush">
            <Permissions />
          </Card>
        </section>

        <section className="section compact">
          <div className="section-title">
            <h2>Route readiness</h2>
            <p>
              {routes.length} documented testnet routes configured; {enabledCount} currently enabled in {mode} mode.
            </p>
          </div>
          <RouteTable rows={routes.map(toRouteView)} />
          <div style={{ marginTop: 16 }}>
            <AlertBox title="Capabilities differ by route" tone="warn">
              Recovery applies only to outbound CCTP reference deposits. Direct-credit routes are final on verified
              delivery.
            </AlertBox>
          </div>
        </section>
      </div>
    </div>
  );
}
