import Link from "next/link";
import type { Metadata } from "next";
import {
  LIVE_TESTNET_CONTRACTS,
  LIVE_TESTNET_PROOFS,
  getCanonicalRoutes,
  getCanonicalUrl,
  getOrbitraMode,
} from "../../src/docs";
import { IntegrationsExplorer } from "../../src/ui/marketing/integrations-explorer";
import {
  AlertBox,
  BtnLink,
  Card,
  Coin,
  DataTable,
  ExtLink,
  Icon,
  Kv,
  LiveBadge,
  Pill,
  PubSub,
  TextLink,
  toRouteView,
  trunc,
} from "../../src/ui/marketing/kit";

export const metadata: Metadata = {
  title: "Supported routes | Tallyrail",
  description: "Check the asset, direction and evidence before you send.",
  alternates: {
    canonical: getCanonicalUrl("/integrations"),
  },
};

const chainLabel = (id: string) => (id.startsWith("stellar") ? "Stellar Testnet" : "Ethereum Sepolia");

export default function IntegrationsPage() {
  const mode = getOrbitraMode();
  const isTestnet = mode === "TESTNET";
  const routes = getCanonicalRoutes(mode);
  const views = routes.map(toRouteView);
  const providerCards = ["CCTP_V2", "LZ_OFT_V2", "AXELAR_ITS"]
    .map((k) => views.find((r) => r.providerKey === k))
    .filter((r): r is NonNullable<typeof r> => Boolean(r));

  return (
    <div>
      <PubSub
        kicker="Integrations"
        badges={
          <>
            <Pill tone="brand">Testnet routes · {mode}</Pill>
            <LiveBadge mode={mode} />
          </>
        }
        title="Supported routes"
        desc="Check the asset, direction and evidence before you send. Explore supported testnet assets, directed paths, precision and trust assumptions."
        actions={
          <>
            <BtnLink href="/demo" primary>
              Inspect proof <Icon name="external" />
            </BtnLink>
            <BtnLink href="/docs/reference/route-capabilities">Route capability reference</BtnLink>
          </>
        }
      />
      <div className="wrap page-block stack">
        <div className="grid g3">
          {providerCards.map((r) => (
            <Card key={r.id} className="provider-card">
              <div className="between">
                <Coin symbol={r.symbol} />
                <Pill tone={r.available ? "success" : "warn"}>{r.available ? "Testnet" : "Documented"}</Pill>
              </div>
              <h3 style={{ margin: "17px 0 7px" }}>{r.provider}</h3>
              <p>{r.trust}</p>
              <hr />
              <Kv label="Asset">{r.symbol}</Kv>
              <Kv label="Precision">{r.precision}</Kv>
              <TextLink href={r.doc}>Integration guide</TextLink>
            </Card>
          ))}
        </div>

        <IntegrationsExplorer routes={routes} mode={mode} />

        <Card>
          <h3>Provider trust and boundaries</h3>
          <p className="desc">
            Each route relies on explicit external protocol assumptions and has no automatic fallback after irreversible
            source submission.
          </p>
          <div className="grid g3" style={{ marginTop: 17 }}>
            {providerCards.map((r) => (
              <div key={r.id}>
                <b>{r.provider}</b>
                <p style={{ marginTop: 6 }}>
                  {r.trust}. Required evidence: {r.proof}.
                </p>
              </div>
            ))}
          </div>
          <hr />
          <AlertBox title="Unsupported" tone="warn">
            Mainnet networks, USDT0, exact-output quotes and arbitrary GMP execution. ORBLZ and ORBAX are test tokens
            only.
          </AlertBox>
        </Card>

        <Card>
          <h3>References</h3>
          <div className="flex wraprow" style={{ marginTop: 12, gap: 18 }}>
            <TextLink href="/docs/integrations/cctp">Circle CCTP V2 integration</TextLink>
            <TextLink href="/docs/integrations/layerzero">LayerZero OFT V2 integration</TextLink>
            <TextLink href="/docs/integrations/axelar">Axelar ITS integration</TextLink>
            <TextLink href="/docs/reference/contract-addresses">Pinned contract addresses</TextLink>
          </div>
        </Card>

        {isTestnet ? (
          <>
            <Card className="flush table-card">
              <div className="card-heading">
                <div>
                  <h3>Recorded testnet transactions</h3>
                  <p className="small">Published in the repository. Explorer links open the original records.</p>
                </div>
                <Pill tone="brand">Repository evidence</Pill>
              </div>
              <DataTable
                label="Recorded transaction evidence"
                heads={["Evidence", "Network", "Transaction", "Details"]}
                rows={LIVE_TESTNET_PROOFS.map((p) => [
                  <div key="e">
                    <Pill tone="brand">{p.id}</Pill>
                    <div style={{ marginTop: 6, maxWidth: 260, whiteSpace: "normal" }}>
                      <strong>{p.label}</strong>
                    </div>
                  </div>,
                  chainLabel(p.chain),
                  <ExtLink key="t" href={p.explorerUrl} className="textlink mono">
                    {trunc(p.txHash)}
                  </ExtLink>,
                  <span key="d" className="small" style={{ maxWidth: 350 }}>
                    {p.detail}
                  </span>,
                ])}
              />
            </Card>
            <Card className="flush table-card">
              <div className="card-heading">
                <div>
                  <h3>Pinned testnet contracts</h3>
                  <p className="small">Addresses from the current repository.</p>
                </div>
              </div>
              <DataTable
                label="Testnet contracts"
                heads={["Contract", "Network", "Address", "Purpose"]}
                rows={LIVE_TESTNET_CONTRACTS.map((c) => [
                  <b key="l">{c.label}</b>,
                  chainLabel(c.chain),
                  <ExtLink key="a" href={c.explorerUrl} className="textlink mono">
                    {trunc(c.address)}
                  </ExtLink>,
                  <span key="d" className="small" style={{ maxWidth: 360 }}>
                    {c.detail}
                  </span>,
                ])}
              />
            </Card>
          </>
        ) : (
          <AlertBox title="CCTP verified on testnet" tone="warn">
            Stellar to Sepolia and back, run by CLI, not by this API or web app. This preview runs on sample data.{" "}
            <Link href="/demo#demo-hashes" className="textlink">
              View the transactions
            </Link>
            .
          </AlertBox>
        )}
      </div>
    </div>
  );
}
