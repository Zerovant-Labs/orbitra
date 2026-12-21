"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import {
  EMPTY_STATE_COPY,
  FIXTURE_IDS,
  ORBITRA_VAULT_RECLAIM_TIMELOCK_SECONDS,
  SCREEN_STATES,
  computeVaultReclaimTimelock,
  effectiveClaim,
  formatAtomicAmount,
  getRouteRecoveryUnsupportedReason,
  parseTimestampMs,
  resolveAssetDisplay,
  supportsVaultRecovery,
  useTreasury,
  type ActionGuardResult,
  type IntentBundle,
} from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { AlertBox, Asset, Button, Card, Empty, Icon, Kv, Pill, StatusBadge, Table } from "../primitives";

function resolveDepositTimestampMs(item: IntentBundle): number | null {
  const fromReceipt = item.receipt?.observedAt ? parseTimestampMs(item.receipt.observedAt) : null;
  if (fromReceipt !== null) return fromReceipt;
  const matching = item.timeline.find((t) =>
    ["RECEIVED", "ACTION_FAILED", "RECOVERABLE", "COMPLETED"].includes(t.next)
  );
  return matching ? parseTimestampMs(matching.observedAt) : null;
}

export function RecoveryView() {
  const { state, guard, prepareIntentOperation } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);
  const [nowMs, setNowMs] = useState<number>(() => Date.now());

  useEffect(() => {
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const activeOrgId = state.treasuries.find((t) => t.id === state.activeTreasuryId)?.orgId ?? "";
  const scoped = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const eligible = scoped.filter(
    (i) => supportsVaultRecovery(i.route) && i.recovery.claims.some((c) => c.state === "RECOVERABLE")
  );
  const nonVaultExceptions = scoped.filter(
    (i) =>
      !supportsVaultRecovery(i.route) &&
      ["ACTION_FAILED", "RECOVERABLE", "RECONCILIATION_REQUIRED"].includes(i.intent.status)
  );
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
          Retry and Reclaim apply strictly to outbound Circle CCTP deposits with a funded OrbitraVault claim on{" "}
          <code>cctp-stellar-sepolia-usdc-v1</code> after its {ORBITRA_VAULT_RECLAIM_TIMELOCK_SECONDS.toLocaleString("en-US")}s (24h) timelock. Direct OFT, ITS, and inbound routes have no destination escrow claim.
        </AlertBox>

        <div className="grid g3">
          <Card className="app-stat">
            <div className="card-heading">
              <span className="metric-label">Eligible claims</span>
              <span className="iconbox"><Icon name="recovery" /></span>
            </div>
            <div className="metric">{noClaims ? 0 : eligible.length}</div>
            <div className="metric-foot">
              Funded OrbitraVault claims · effective claim{" "}
              {noClaims ? "0" : effectiveClaim(eligible.flatMap((i) => i.recovery.claims), activeOrgId).toString()}
            </div>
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
              Active wallet must match the immutable destination beneficiary EOA on <code>eip155:11155111</code>.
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
            eligible.map((item) => {
              const display = resolveAssetDisplay(item.asset, item.route);
              const depositMs = resolveDepositTimestampMs(item);
              const timelock = computeVaultReclaimTimelock(depositMs, nowMs);
              const canReclaimNow = reclaimGuard.allowed && item.recovery.mayReclaim && timelock.isReclaimEligible;

              return (
                <Card key={item.intent.id}>
                  <div className="between wraprow">
                    <div>
                      <h3>{item.summary}</h3>
                      <p className="small mono">{item.intent.id}</p>
                    </div>
                    <div className="flex" style={{ gap: 8 }}>
                      <StatusBadge status="RECOVERABLE" />
                      <Pill tone={timelock.isReclaimEligible ? "success" : "warn"}>
                        {timelock.isReclaimEligible ? "Timelock elapsed" : "Timelock active"}
                      </Pill>
                    </div>
                  </div>
                  <p style={{ marginTop: 12 }}>{item.recovery.reason}</p>
                  <div className="grid g2" style={{ marginTop: 12, columnGap: 28 }}>
                    <div>
                      <Kv label="Net claim">
                        <span className="num">
                          {formatAtomicAmount(item.claimRemaining, display.destDecimals)} {display.symbol} ({item.claimRemaining})
                        </span>
                      </Kv>
                      <Kv label="Actual fee">
                        <span className="num">
                          {formatAtomicAmount(item.actualFee, display.destDecimals)} {display.symbol}
                        </span>
                      </Kv>
                      <Kv label="Vault timelock">
                        <span className="num">{timelock.countdownLabel}</span>
                      </Kv>
                    </div>
                    <div>
                      <Kv label="Beneficiary"><code>{item.beneficiary}</code></Kv>
                      <Kv label="Route"><code>{item.route}</code></Kv>
                      <Kv label="Unlock (UTC)">
                        <span className="mono small">{timelock.unlockUtc ?? "Awaiting confirmed deposit timestamp"}</span>
                      </Kv>
                      <Kv label="Unlock (Local)">
                        <span className="mono small">{timelock.unlockLocal ?? "Locked until confirmed deposit"}</span>
                      </Kv>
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
                      disabled={!canReclaimNow}
                      title={!timelock.isReclaimEligible ? timelock.countdownLabel : undefined}
                      onClick={() => setFeedback(prepareIntentOperation(item.intent.id, "RECLAIM"))}
                    >
                      Reclaim funds
                    </Button>
                  </div>
                </Card>
              );
            })
          )}
        </section>

        {nonVaultExceptions.length > 0 ? (
          <Card aria-labelledby="rec-nonvault-h">
            <div className="card-heading"><h3 id="rec-nonvault-h">Non-escrow routes (no Retry / Reclaim)</h3></div>
            <div className="stack">
              {nonVaultExceptions.map((item) => (
                <div key={item.intent.id} className="kv">
                  <span className="mono">{item.route} · {item.intent.id}</span>
                  <span className="small">{getRouteRecoveryUnsupportedReason(item.route)}</span>
                </div>
              ))}
            </div>
          </Card>
        ) : null}

        <Card aria-labelledby="rec-exc-h">
          <div className="card-heading"><h3 id="rec-exc-h">Exceptions</h3></div>
          <p className="small">
            A retry transaction that reverts before emitting an action result preserves the underlying funded claim and attempt sequence. Reclaim unlocks only after 86,400 seconds from destination deposit confirmation.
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
              rows={reclaimedHistory.map((item) => {
                const display = resolveAssetDisplay(item.asset, item.route);
                return [
                  <Link key="l" href={`/app/transfers/${item.intent.id}`} className="table-detail-link">
                    {item.intent.id}
                  </Link>,
                  <StatusBadge key="s" status="RECLAIMED" />,
                  <Asset key="a" symbol={display.symbol} />,
                  <span key="c" className="num">{formatAtomicAmount(item.claimRemaining, display.destDecimals)}</span>,
                ];
              })}
            />
          )}
        </Card>
      </div>
    </AppFrame>
  );
}
