"use client";

import Link from "next/link";
import { EMPTY_STATE_COPY, SCREEN_STATES, formatAtomicAmount, resolveAssetDisplay, shownStatus, useTreasury, type Balance } from "../../client";
import { FeatureGroups } from "./features";
import { AppFrame, FeedbackBanner } from "../app-shell";
import { Asset, StatusNotice, Card, CardHead, Icon, Kv, Pill, Stat, StatusBadge, Table, ButtonLink } from "../primitives";
import { ChainStrip } from "../chain-strip";
import { RawAmountCell } from "../../controls";

const VH: React.CSSProperties = { position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" };

function BalanceBars({ balances }: { balances: readonly Balance[] }) {
  return (
    <div className="bar-lines">
      {balances.map((b) => {
        const meta = resolveAssetDisplay(b.observation.asset);
        const symbol = meta.symbol;
        const avail = BigInt(b.available);
        const held = BigInt(b.held);
        const flight = BigInt(b.inFlight);
        const total = avail + held + flight || 1n;
        const pct = (v: bigint) => Number((v * 10000n) / total) / 100;
        return (
          <div key={b.observation.id}>
            <div className="bar-title">
              <span>
                <Asset symbol={symbol} />
              </span>
              <span>
                <b className="num" style={{ color: "var(--text)" }}>
                  {formatAtomicAmount(b.available, meta.decimals)} {symbol}
                </b>{" "}
                available
              </span>
            </div>
            <div
              className="progress"
              role="img"
              aria-label={`${symbol} asset balance distribution`}
            >
              <span style={{ width: `${pct(avail)}%` }} />
              <span className="held" style={{ width: `${pct(held)}%` }} />
              <span className="flight" style={{ width: `${pct(flight)}%` }} />
            </div>
            <div className="between small" style={{ marginTop: 7 }}>
              <span>
                Held <span className="num">{formatAtomicAmount(b.held, meta.decimals)} {symbol}</span>
              </span>
              <span>
                In flight <span className="num">{formatAtomicAmount(b.inFlight, meta.decimals)} {symbol}</span>
              </span>
            </div>
            <div className="small num" style={{ marginTop: 4 }}>Observed {b.observation.observedAt}</div>
          </div>
        );
      })}
    </div>
  );
}

export function AppOverviewView() {
  const { state, activeTreasury } = useTreasury();
  const balances = state.balances.filter((b) => b.observation.treasuryId === state.activeTreasuryId);
  const intents = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const awaiting = intents.filter((i) => i.intent.status === "AWAITING_APPROVAL");
  const exceptions = intents.filter((i) =>
    ["RECOVERABLE", "SUBMISSION_UNKNOWN", "DELAYED", "RECONCILIATION_REQUIRED", "ACTION_FAILED"].includes(i.intent.status)
  );
  const recoverable = intents.filter((i) => i.intent.status === "RECOVERABLE");
  const completed = intents.filter((i) => shownStatus(i) === "COMPLETED");
  const isEmpty = state.simulatedState === "empty";
  // No successful read yet: show unknown, never zero.
  const observed = Boolean(state.lastObservedAt) && (state.mode === "LOCAL" || state.sessionAuthenticated);
  const count = (n: number) => (observed ? String(isEmpty ? 0 : n) : "\u2014");
  const staleBalances = balances.some((b) => b.stale);
  const name = activeTreasury?.name ?? "No treasury selected";
  const accountCount = state.accounts.filter((a) => a.treasuryId === state.activeTreasuryId).length;

  return (
    <AppFrame
      title="Treasury overview"
      description="Review available funds, commitments and exceptions by asset."
      requireMembership={false}
      actions={
        <>
          <ButtonLink variant="primary" href="/app/transfers/new">
            <Icon name="plus" size={16} /> New transfer
          </ButtonLink>
          <ButtonLink href="/app/onboarding">Get started</ButtonLink>
          <ButtonLink href="/app/features">All features</ButtonLink>
        </>
      }
    >
      <div className="grid g4">
        <Stat label="Assets tracked" value={count(balances.length)} foot={observed ? "Observed balances" : "Not read yet"} icon="layers" />
        <Stat
          label="Pending approvals"
          value={count(awaiting.length)}
          foot={
            <Link className="textlink" href="/app/approvals">
              Review queue <Icon name="arrow" size={13} />
            </Link>
          }
          icon="checkcircle"
        />
        <Stat
          label="Exceptions"
          value={count(exceptions.length)}
          foot={
            recoverable.length && !isEmpty ? (
              <span className="warning">{recoverable.length} recoverable</span>
            ) : (
              observed ? "No eligible claims" : "Not read yet"
            )
          }
          icon="recovery"
        />
        <Stat
          label="Completed transfers"
          value={count(completed.length)}
          foot="This treasury"
          icon="transfer"
        />
      </div>

      {observed ? null : (
        <Card>
          <CardHead title="Not connected to a treasury" />
          <p className="small">Nothing has been read yet. Sign in with a member wallet, or try the demo without one.</p>
          <div className="flex wraprow" style={{ gap: 8, marginTop: 12 }}>
            <ButtonLink variant="primary" href="/app/onboarding">Sign in</ButtonLink>
            <ButtonLink href="/judge">Demo without a wallet</ButtonLink>
          </div>
        </Card>
      )}

      {observed ? (
      <div className="app-split" style={{ marginTop: 16 }}>
        <div className="stack">
        <Card>
          <CardHead title="Action required" />
          {exceptions.some((i) => i.intent.status === "SUBMISSION_UNKNOWN") ? (
            <StatusNotice kind="interrupted" nextStep="Open the intent to compare persisted evidence. Payment stays unresolved.">
              A {state.mode === "LOCAL" ? "LOCAL fixture " : ""}submission has unknown outcome.
            </StatusNotice>
          ) : null}
          {recoverable.length > 0 ? (
            <StatusNotice kind="recovery" nextStep="Review eligible claims in Recovery.">
              {recoverable.length} funded transfer{recoverable.length === 1 ? "" : "s"} with the action unexecuted.
            </StatusNotice>
          ) : null}
          <section aria-labelledby="ov-approvals-h">
            <h2 id="ov-approvals-h" style={VH}>Approvals</h2>
            {isEmpty || awaiting.length === 0 ? (
              <p className="small">{EMPTY_STATE_COPY.approvals}</p>
            ) : (
              awaiting.map((item) => (
                <div className="list-row" key={item.intent.id}>
                  <span className="iconbox"><Icon name="checkcircle" /></span>
                  <div>
                    <b>{item.summary}</b>
                    <p>
                      <Link href={`/app/transfers/${item.intent.id}`}>{item.intent.id}</Link> · Awaiting digest approval
                    </p>
                    <Link className="textlink" href="/app/approvals">
                      Review approval <Icon name="arrow" size={13} />
                    </Link>
                  </div>
                </div>
              ))
            )}
          </section>
          <hr />
          <section aria-labelledby="ov-exceptions-h">
            <h4 id="ov-exceptions-h">Exceptions</h4>
            {isEmpty || exceptions.length === 0 ? (
              <p className="small" style={{ marginTop: 12 }}>{EMPTY_STATE_COPY.claims}</p>
            ) : (
              exceptions.map((item) => (
                <div className="list-row" key={item.intent.id}>
                  <span className="iconbox"><Icon name="recovery" /></span>
                  <div>
                    <b><StatusBadge status={item.intent.status} /></b>
                    <p>
                      <Link href={`/app/transfers/${item.intent.id}`}>{item.intent.id}</Link> - {item.summary}
                    </p>
                    <Link className="textlink" href="/app/recovery">
                      Open recovery <Icon name="arrow" size={13} />
                    </Link>
                  </div>
                </div>
              ))
            )}
          </section>
        </Card>
        <Card className="flush table-card" aria-labelledby="ov-recent-h">
          <div className="card-heading">
            <div>
              <h3 id="ov-recent-h">Recent transfers</h3>
              <p className="small">Latest intent and observed settlement state</p>
            </div>
            <Link className="textlink" href="/app/transfers">
              View all <Icon name="arrow" size={14} />
            </Link>
          </div>
          {isEmpty || intents.length === 0 ? (
            <p className="small" style={{ padding: "0 20px 20px" }}>{EMPTY_STATE_COPY.transfers}</p>
          ) : (
            <Table
              label="Recent transfers"
              heads={["Intent", "Summary", "Status"]}
              rows={intents.slice(0, 5).map((item) => [
                <Link key="i" className="textlink mono" href={`/app/transfers/${item.intent.id}`} title={item.intent.id} aria-label={`Intent ${item.intent.id}`}>
                  …{item.intent.id.slice(-6)}
                </Link>,
                <span key="s" className="small">{item.summary}</span>,
                <StatusBadge key="st" status={shownStatus(item)} />,
              ])}
            />
          )}
        </Card>
        </div>
        <div className="stack">
        <Card aria-labelledby="ov-balances-h">
          <div className="card-heading">
            <h3 id="ov-balances-h">Balances</h3>
            <Link className="textlink" href="/app/accounts">
              Accounts <Icon name="arrow" size={14} />
            </Link>
          </div>
          {isEmpty || balances.length === 0 ? (
            <p className="small">{SCREEN_STATES.empty}</p>
          ) : (
            <>
              <p className="small" style={{ marginBottom: 20 }}>Native units · independent asset accounting</p>
              <BalanceBars balances={balances} />
              <hr />
              <div className="mini-legend">
                <span><i className="swatch" />Available</span>
                <span><i className="swatch held" />Held</span>
                <span><i className="swatch flight" />In flight</span>
              </div>
              <details className="exact">
                <summary>Exact amounts</summary>
                <Table
                  label="Treasury balances table"
                  heads={["Asset", "Available", "Held", "In flight", "Received"]}
                  rows={balances.map((b) => {
                    const meta = resolveAssetDisplay(b.observation.asset);
                    const symbol = meta.symbol;
                    return [
                      <span key="a" title={b.observation.asset}><Asset symbol={symbol} /></span>,
                      <RawAmountCell key="v" amount={b.available} decimals={meta.decimals} symbol={symbol} />,
                      <span key="h" className="num">{formatAtomicAmount(b.held, meta.decimals)} {symbol}</span>,
                      <span key="f" className="num">{formatAtomicAmount(b.inFlight, meta.decimals)} {symbol}</span>,
                      <span key="r" className="num">{formatAtomicAmount(b.received, meta.destDecimals)} {symbol}</span>,
                    ];
                  })}
                />
              </details>
            </>
          )}
        </Card>
        <Card aria-labelledby="ov-treasury-h">
          <div className="card-heading">
            <h3 id="ov-treasury-h">Treasury</h3>
            <Link className="textlink" href="/app/treasuries">
              Manage <Icon name="arrow" size={14} />
            </Link>
          </div>
          <div className="flex">
            <span className="workspace-letter" style={{ width: 44, height: 44 }}>
              {name.slice(0, 1).toUpperCase()}
            </span>
            <div>
              <h3>
                <strong>{name}</strong>
              </h3>
              <ChainStrip />
            </div>
          </div>
          <hr />
          <Kv label="Contract">
            <span className="mono">{activeTreasury?.contract ?? "Unavailable"}</span>
          </Kv>
          <Kv label="Account bindings">{accountCount}</Kv>
          <section aria-labelledby="ov-freshness-h">
            <h2 id="ov-freshness-h" style={VH}>Freshness</h2>
            <Kv label="Snapshot freshness">
              {staleBalances ? <Pill tone="warn">Stale</Pill> : <Pill tone="info">{state.mode === "LOCAL" ? "Fixture snapshot current" : "No stale observations"}</Pill>}
            </Kv>
            <p className="small num">Last observed: {state.lastObservedAt || "not yet"}</p>
            {staleBalances ? (
              <FeedbackBanner stateKey="stale" nextStep="Refresh observations before signing." />
            ) : null}
          </section>
          <Kv label="Authority">Soroban TreasuryPolicy</Kv>
        </Card>
        </div>
      </div>
      ) : null}
      <FeatureGroups />
    </AppFrame>
  );
}
