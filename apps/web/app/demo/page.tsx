import { Fragment } from "react";
import type { Metadata } from "next";
import Link from "next/link";
import { FIXTURE_SCENARIOS,
  LIVE_TESTNET_CONTRACTS,
  LIVE_TESTNET_PROOFS,
  getCanonicalUrl,
  getOrbitraMode,
} from "../../src/docs";
import { CCTP_CLI_PROOFS, CCTP_VERIFIED_NOTE, CCTP_WEB_NOTE, CCTP_WEB_PROOFS } from "../../src/cctp-proof";
import { DocsCodePanel } from "../../src/ui/docs/code-panel";
import { fmt, truncHash } from "../../src/ui/demo/format";
import { HISTORICAL_PROOFS } from "../../src/ui/demo/proof";
import { AlertBox, Asset, Card, Icon, Pill, Table } from "../../src/ui/primitives";
import { RecoveryGraphic } from "../../src/ui/home/sections";

export const metadata: Metadata = {
  title: "Inspect a testnet settlement | Tallyrail",
  description: "Follow a recorded transaction from approval through final receipt.",
  alternates: {
    canonical: getCanonicalUrl("/demo"),
  },
};

function ExplorerLink({ href, value }: { href: string; value: string }) {
  return (
    <a href={href} target="_blank" rel="noopener noreferrer" className="textlink mono" title={value}>
      {truncHash(value)} <Icon name="external" size={13} />
    </a>
  );
}

/** One recorded run, dispatch to terminal outcome, from a single intent and vault. */
function Chain({ id }: { id: "L03" | "L04" }) {
  const run = HISTORICAL_PROOFS.find((p) => p.id === id)!;
  return (
    <Card>
      <Pill tone="brand">HISTORICAL TESTNET</Pill>
      <h3 style={{ margin: "10px 0 6px" }}>{run.id}: {run.title}</h3>
      <p className="small">Recorded {run.observedAt}. Real transactions, separate from any sample data.</p>
      <ol>
        {run.txs.map((t) => (
          <li key={t.hash}>
            {t.step}:{" "}
            <ExplorerLink
              href={t.hash.startsWith("0x") ? `https://sepolia.etherscan.io/tx/${t.hash}` : `https://stellar.expert/explorer/testnet/tx/${t.hash}`}
              value={t.hash}
            />
          </li>
        ))}
      </ol>
    </Card>
  );
}

export default function DemoPage() {
  const mode = getOrbitraMode();
  const isTestnet = mode === "TESTNET";
  const success = FIXTURE_SCENARIOS.find((s) => s.id === "success") ?? FIXTURE_SCENARIOS[0];
  const reclaim = FIXTURE_SCENARIOS.find((s) => s.id === "recoverable") ?? FIXTURE_SCENARIOS[1];
  const reclaimed = FIXTURE_SCENARIOS.find((s) => s.id === "reclaimed") ?? FIXTURE_SCENARIOS[2];

  return (
    <>
      <div className="hero-sub">
        <div className="wrap">
          <div className="breadcrumb">
            <Link href="/">Home</Link>
            <span> / </span>
            <span>Testnet demo</span>
          </div>
          <div className="eyebrow">
            <i className="dot" aria-hidden="true" /> Environment: {mode}
          </div>
          <h1>Inspect a testnet settlement</h1>
          <p>Follow a recorded transaction from approval through final receipt.</p>
          <div className="hero-buttons">
            <Link href="/docs/reference/release-evidence" className="btn primary">
              View release evidence <Icon name="external" />
            </Link>
            <Link href="/status" className="btn">
              Check service status
            </Link>
          </div>
        </div>
      </div>

      <div className="wrap page-block stack">
        <section id="demo-env" aria-labelledby="demo-env-h" className="stack">
          <h2 id="demo-env-h">Environment</h2>
          {isTestnet ? (
            <AlertBox title="Testnet mode" tone="success">
              Tallyrail is running with ORBITRA_MODE={mode} against Stellar Testnet (stellar:testnet) and Ethereum Sepolia
              (eip155:11155111). Historical testnet proof L01-L08 covers CCTP V2, OFT V2 and Axelar ITS. See Service status for current health.
            </AlertBox>
          ) : (
            <AlertBox title="Sample data preview" tone="warn">
              Tallyrail is running with ORBITRA_MODE={mode}, so the replay below is a deterministic local fixture.{" "}
              {CCTP_VERIFIED_NOTE} Those transactions are listed below.
            </AlertBox>
          )}
        </section>

        <section id="demo-hashes" aria-labelledby="demo-hashes-h" className="stack">
          <h2 id="demo-hashes-h">Verified hashes</h2>
          {isTestnet ? (
            <Card className="flush table-card">
              <div className="card-heading">
                <div>
                  <h3>Recorded testnet transactions</h3>
                  <p className="small">
                    Verified on Stellar Testnet and Ethereum Sepolia. Explorer links open the original records.
                  </p>
                </div>
                <Pill tone="brand">Repository evidence</Pill>
              </div>
              <Table
                label="Verified testnet transactions"
                heads={["Evidence", "Network", "Transaction", "Details"]}
                rows={LIVE_TESTNET_PROOFS.map((item) => [
                  <Fragment key="e">
                    <Pill tone="brand">{item.id}</Pill>
                    <div style={{ marginTop: 6, maxWidth: 260, whiteSpace: "normal" }}>
                      <strong>{item.label}</strong>
                    </div>
                  </Fragment>,
                  item.chain,
                  <ExplorerLink key="tx" href={item.explorerUrl} value={item.txHash} />,
                  <span key="d" className="small" style={{ maxWidth: 350 }}>{item.detail}</span>,
                ])}
              />
            </Card>
          ) : null}
          {isTestnet ? (
            <Card className="flush table-card">
              <div className="card-heading">
                <div>
                  <h3>Paid through the web app</h3>
                  <p className="small">{CCTP_WEB_NOTE}</p>
                </div>
              </div>
              <Table
                label="Web app transactions"
                heads={["Step", "Network", "Transaction"]}
                rows={CCTP_WEB_PROOFS.map((p) => [p.label, p.chain, <ExplorerLink key="tx" href={p.url} value={p.url.split("/tx/")[1]!} />])}
              />
            </Card>
          ) : null}
          <Card className="flush table-card">
            <div className="card-heading">
              <div>
                <h3>CCTP round trip</h3>
                <p className="small">Test tokens only. Contracts were driven by CLI, not by this API or web app.</p>
              </div>
            </div>
            <Table
              label="CCTP round trip transactions"
              heads={["Step", "Network", "Transaction"]}
              rows={CCTP_CLI_PROOFS.map((p) => [p.label, p.chain, <ExplorerLink key="tx" href={p.url} value={p.url.split("/tx/")[1]} />])}
            />
          </Card>
        </section>

        <section id="demo-action" aria-labelledby="demo-action-h" className="stack">
          <h2 id="demo-action-h">Action</h2>
          {isTestnet ? (
            <Chain id="L03" />
          ) : (
            <>
              <p>{success.summary}</p>
              <p className="small">
                Synthetic fixture ID: <span className="mono">{success.intentId}</span> ({success.units})
              </p>
              <p>
                <Link href="/judge#replay" className="textlink">
                  Step through the synthetic replay in Quick Preview <Icon name="arrow" />
                </Link>
              </p>
              <p>
                <Link href="/judge#recorded" className="textlink">
                  Recorded testnet runs L03 and L04, each complete <Icon name="arrow" />
                </Link>
              </p>
            </>
          )}
        </section>

        <section id="demo-lab" aria-labelledby="demo-lab-h" className="stack">
          <h2 id="demo-lab-h">Settlement Lab</h2>
          <p>
            Try simulated rejection cases for each role.{" "}
            <Link href="/judge#lab" className="textlink">
              Open the Settlement Lab <Icon name="arrow" />
            </Link>
          </p>
        </section>

        <section id="demo-reclaim" aria-labelledby="demo-reclaim-h" className="stack">
          <h2 id="demo-reclaim-h">Reclaim</h2>
          {isTestnet ? (
            <Chain id="L04" />
          ) : (
            <>
              <p>{reclaim.summary}</p>
              <p className="small">
                SIMULATED: two synthetic fixtures with the same amounts, shown in order. Not historical records.
              </p>
              <ol>
                <li>
                  Before reclaim: RECOVERABLE, open claim <span className="num">{fmt(reclaim.claimRemaining, 6)}</span> USDC
                  (fixture <span className="mono">{reclaim.intentId}</span>)
                </li>
                <li>
                  After reclaim: RECLAIMED, remaining claim <span className="num">{fmt(reclaimed.claimRemaining, 6)}</span> USDC
                  (fixture <span className="mono">{reclaimed.intentId}</span>)
                </li>
              </ol>
              <p>
                Immediate eligibility: a capacity rejection makes the claim RECOVERABLE, so the beneficiary can reclaim at once.
                Timed eligibility: a claim that is still FUNDED becomes reclaimable 24 hours after funding. Only the beneficiary
                can reclaim, once.
              </p>
              <RecoveryGraphic gross={reclaim.sourceGross} fee={reclaim.actualFee} claim={reclaim.actualCredit} />
            </>
          )}
        </section>

        <section id="demo-replay" aria-labelledby="demo-replay-h" className="stack">
          <h2 id="demo-replay-h">Replay guide</h2>
          {isTestnet ? null : (
            <>
              <p>Reproduce local fixture verification from a clean checkout using the verified worker script and fixture suite.</p>
              <DocsCodePanel
                language="bash"
                code={"bash scripts/verify-worker.sh E08\npnpm --filter @orbitra/web build"}
              />
            </>
          )}
          {isTestnet ? (
            <Card className="flush table-card">
              <div className="card-heading">
                <div>
                  <h3>Pinned testnet contracts</h3>
                  <p className="small">Live contract registry from the current repository.</p>
                </div>
              </div>
              <Table
                label="Testnet contracts"
                heads={["Contract", "Network", "Address", "Purpose"]}
                rows={LIVE_TESTNET_CONTRACTS.map((c) => [
                  <b key="l">{c.label}</b>,
                  c.chain,
                  <ExplorerLink key="a" href={c.explorerUrl} value={c.address} />,
                  <span key="d" className="small" style={{ maxWidth: 360 }}>{c.detail}</span>,
                ])}
              />
            </Card>
          ) : (
            <Card>
              <div className="card-heading">
                <h3>Fixture summary</h3>
                <Pill tone="warn">Not live testnet data</Pill>
              </div>
              <ul>
                {FIXTURE_SCENARIOS.map((item) => (
                  <li key={item.id}>
                    <strong>{item.status}</strong>: <span className="num">{fmt(item.sourceGross, 7)}</span> gross /{" "}
                    <span className="num">{fmt(item.actualCredit, 6)}</span> credit
                  </li>
                ))}
              </ul>
              <p className="small">All values above are synthetic local fixtures, not published testnet evidence.</p>
            </Card>
          )}
        </section>
      </div>
    </>
  );
}
