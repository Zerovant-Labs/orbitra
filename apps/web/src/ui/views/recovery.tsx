"use client";

import Link from "next/link";
import { useState } from "react";
import {
  EMPTY_STATE_COPY,
  FIXTURE_IDS,
  SCREEN_STATES,
  formatAtomicAmount,
  useTreasury,
  type ActionGuardResult,
} from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { AlertBox, Asset, Button, Card, Empty, Icon, Kv, StatusBadge, Table } from "../primitives";

export function RecoveryView() {
  const { state, guard, prepareIntentOperation } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const scoped = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const eligible = scoped.filter((i) => i.recovery.claims.some((c) => c.state === "RECOVERABLE"));
  const reclaimedHistory = scoped.filter((i) => i.intent.status === "RECLAIMED");

  const expectedBeneficiary =
    eligible[0]?.recovery.claims[0]?.beneficiary ??
    (state.mode === "LOCAL" ? FIXTURE_IDS.sepoliaBeneficiary : "");
  const isBeneficiary =
    Boolean(expectedBeneficiary) &&
    state.activeAddress.toLowerCase() === expectedBeneficiary.toLowerCase();

  const retryGuard = guard("retry", {
    expectedNetwork: "eip155:11155111",
    isBeneficiaryWallet: isBeneficiary,
    bypassPause: true,
  });
  const reclaimGuard = guard("reclaim", {
    expectedNetwork: "eip155:11155111",
    isBeneficiaryWallet: isBeneficiary,
    bypassPause: true,
  });

  const noClaims = state.simulatedState === "empty" || eligible.length === 0;

  return (
    <AppFrame
      title="Recovery"
      description="Only a funded claim can be reclaimed. The original bridge transfer stays final."
    >
      <div className="stack">
        {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}
        <GuardedNotice guardResult={reclaimGuard} />

        <AlertBox title="Beneficiary recovery only" tone="warn">
          This path applies to supported outbound Circle CCTP deposits with a funded claim. Retry or reclaim moves only
          the eligible net claim, never reverses the original bridge transfer.
        </AlertBox>

        <div className="grid g3">
          <Card className="app-stat">
            <div className="card-heading">
              <span className="metric-label">Eligible claims</span>
              <span className="iconbox"><Icon name="recovery" /></span>
            </div>
            <div className="metric">{noClaims ? 0 : eligible.length}</div>
            <div className="metric-foot">Funded destination claims</div>
          </Card>
          <Card className="app-stat" aria-labelledby="rec-amount-h">
            <div className="card-heading">
              <h3 id="rec-amount-h" className="metric-label">Amount</h3>
              <span className="iconbox"><Icon name="wallet" /></span>
            </div>
            <div className="metric" style={{ fontSize: 16 }}>Full claim only</div>
            <div className="metric-foot">
              No partial payout, recipient edit, token substitution, or fee deduction is permitted on funded vault claims.
            </div>
          </Card>
          <Card className="app-stat" aria-labelledby="rec-ben-h">
            <div className="card-heading">
              <h3 id="rec-ben-h" className="metric-label">Beneficiary</h3>
              <span className="iconbox"><Icon name="lock" /></span>
            </div>
            <div className="metric" style={{ fontSize: 16 }}>Immutable EOA</div>
            <div className="metric-foot">
              Active wallet must match the immutable destination beneficiary EOA on{" "}
              <code>eip155:11155111</code>.
            </div>
          </Card>
        </div>

        <section aria-labelledby="rec-eligible-h" className="stack">
          <h2 id="rec-eligible-h" className="metric-label" style={{ margin: 0 }}>Eligible claims</h2>
          {noClaims ? (
            <Card>
              <Empty
                title="No eligible claims"
                description={EMPTY_STATE_COPY.claims}
                icon="recovery"
              />
            </Card>
          ) : (
            eligible.map((item) => (
              <Card key={item.intent.id}>
                <div className="between wraprow">
                  <div>
                    <h3>{item.summary}</h3>
                    <p className="small mono">{item.intent.id}</p>
                  </div>
                  <StatusBadge status="RECOVERABLE" />
                </div>
                <p style={{ marginTop: 12 }}>{item.recovery.reason}</p>
                <div className="grid g2" style={{ marginTop: 12, columnGap: 28 }}>
                  <div>
                    <Kv label="Net claim">
                      <span className="num">
                        {formatAtomicAmount(item.claimRemaining, 6)} USDC ({item.claimRemaining})
                      </span>
                    </Kv>
                    <Kv label="Actual fee">
                      <span className="num">{formatAtomicAmount(item.actualFee, 6)} USDC</span>
                    </Kv>
                  </div>
                  <div>
                    <Kv label="Beneficiary"><code>{item.beneficiary}</code></Kv>
                    <Kv label="Destination chain">Ethereum Sepolia</Kv>
                    <Kv label="Action">{item.action}</Kv>
                  </div>
                </div>
                <div className="flex wraprow" style={{ marginTop: 16 }}>
                  <Link href={`/app/transfers/${item.intent.id}`} className="btn">View evidence</Link>
                  <Button
                    variant="primary"
                    disabled={!retryGuard.allowed || !item.recovery.mayRetry}
                    onClick={() => setFeedback(prepareIntentOperation(item.intent.id, "RETRY"))}
                  >
                    Retry deposit
                  </Button>
                  <Button
                    disabled={!reclaimGuard.allowed || !item.recovery.mayReclaim}
                    onClick={() => setFeedback(prepareIntentOperation(item.intent.id, "RECLAIM"))}
                  >
                    Reclaim funds
                  </Button>
                </div>
              </Card>
            ))
          )}
        </section>

        <Card aria-labelledby="rec-exc-h">
          <div className="card-heading"><h3 id="rec-exc-h">Exceptions</h3></div>
          <p className="small">
            A retry transaction that reverts before emitting an action result preserves the underlying funded claim and
            attempt sequence.
          </p>
        </Card>

        <Card className="flush table-card" aria-labelledby="rec-hist-h">
          <div className="card-heading"><h3 id="rec-hist-h">History</h3></div>
          {reclaimedHistory.length === 0 ? (
            <p className="small" style={{ padding: "0 22px 20px" }}>{SCREEN_STATES.empty}</p>
          ) : (
            <Table
              label="Recovery history"
              heads={["Intent", "Outcome", "Asset", "Claim remaining"]}
              rows={reclaimedHistory.map((item) => [
                <Link key="l" href={`/app/transfers/${item.intent.id}`} className="table-detail-link">
                  {item.intent.id}
                </Link>,
                <StatusBadge key="s" status="RECLAIMED" />,
                <Asset key="a" symbol="USDC" />,
                <span key="c" className="num">{formatAtomicAmount(item.claimRemaining, 6)}</span>,
              ])}
            />
          )}
        </Card>
      </div>
    </AppFrame>
  );
}
