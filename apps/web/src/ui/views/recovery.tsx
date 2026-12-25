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
  resolveAssetDisplay,
  supportsVaultRecovery,
  useTreasury,
  type ActionGuardResult,
  type IntentBundle,
} from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { AlertBox, Asset, Button, Card, Empty, Icon, Kv, Pill, StatusBadge, Table } from "../primitives";
import { treasuryVault } from "../../treasury-setup";
import { RECOVERY_RPC_URL, claimReasons, claimVaults, fetchChainTimeMs, fetchVaultClaim, hasRemaining, recoveryActions, timelockElapsed } from "./recovery-model";

export function RecoveryView() {
  const { state, guard, prepareIntentOperation, clearToast } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);
  const [chainNowMs, setChainNowMs] = useState<number | null>(null);
  const [vaultClaims, setVaultClaims] = useState<Record<string, Awaited<ReturnType<typeof fetchVaultClaim>>>>({});
  const [requested, setRequested] = useState(false);

  // Release once the request produced a preparation to sign, or failed with a message.
  useEffect(() => {
    if (state.toast || state.activePreparation) setRequested(false);
  }, [state.toast, state.activePreparation]);
  const busy = requested || Boolean(state.activePreparation);

  const resolve = (intentId: string, phase: "RETRY" | "RECLAIM") => {
    clearToast();
    const result = prepareIntentOperation(intentId, phase);
    setFeedback(result);
    if (result.allowed) setRequested(true);
  };

  const activeOrgId = state.treasuries.find((t) => t.id === state.activeTreasuryId)?.orgId ?? "";
  const scoped = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const eligible = scoped.filter(
    (i) =>
      supportsVaultRecovery(i.route) &&
      i.recovery.claims.some((c) => c.state === "RECOVERABLE" && hasRemaining(c.remaining))
  );
  const nonVaultExceptions = scoped.filter(
    (i) =>
      !supportsVaultRecovery(i.route) &&
      ["ACTION_FAILED", "RECOVERABLE", "RECONCILIATION_REQUIRED"].includes(i.intent.status)
  );
  const reclaimedHistory = scoped.filter((i) => i.intent.status === "RECLAIMED");

  const guardFor = (op: "retry" | "reclaim", beneficiary: string) =>
    guard(op, {
      expectedNetwork: "eip155:11155111",
      isBeneficiaryWallet:
        beneficiary !== "" && state.activeAddress.toLowerCase() === beneficiary.toLowerCase(),
      bypassPause: true,
    });
  const pageGuard = guardFor(
    "reclaim",
    eligible[0]?.recovery.claims[0]?.beneficiary ??
      (state.mode === "LOCAL" ? FIXTURE_IDS.sepoliaBeneficiary : "")
  );

  const noClaims = state.simulatedState === "empty" || eligible.length === 0;

  // The vault keys claims by intent digest.
  const claimKeys = eligible
    .map((i) => `${i.intent.digest}:${i.recovery.claims.find((c) => c.state === "RECOVERABLE")?.beneficiary}`)
    .join(",");

  const treasuryContract = state.treasuries.find((t) => t.id === state.activeTreasuryId)?.contract;

  // Block time and vault claims, re-read every 30s; time advances locally in between.
  useEffect(() => {
    if (noClaims) return;
    let anchor: { chain: number; at: number } | null = null;
    let live = true;
    const read = async () => {
      const chain = await fetchChainTimeMs();
      anchor = chain === null ? null : { chain, at: performance.now() };
      if (live) setChainNowMs(chain);
      const vaults = await claimVaults(state.mode, treasuryContract, treasuryVault);
      const entries = await Promise.all(
        claimKeys.split(",").map(async (key) => {
          const [digest, beneficiary] = key.split(":");
          return [digest, await fetchVaultClaim(digest, beneficiary, fetch, RECOVERY_RPC_URL, vaults)] as const;
        })
      );
      if (live) setVaultClaims(Object.fromEntries(entries));
    };
    void read();
    const poll = window.setInterval(() => void read(), 30_000);
    const tick = window.setInterval(() => {
      if (anchor) setChainNowMs(anchor.chain + performance.now() - anchor.at);
    }, 1000);
    return () => {
      live = false;
      window.clearInterval(poll);
      window.clearInterval(tick);
    };
  }, [noClaims, claimKeys, treasuryContract, state.mode]);

  return (
    <AppFrame
      title="Recovery"
      description="Only a funded claim can be reclaimed. The original bridge transfer stays final."
    >
      <div className="stack">
        {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}
        <GuardedNotice guardResult={pageGuard} />

        <AlertBox title="Beneficiary recovery only" tone="warn">
          Retry and Reclaim apply strictly to outbound Circle CCTP deposits with a funded OrbitraVault claim on{" "}
          <code>cctp-stellar-sepolia-usdc-v1</code>. A claim marked recoverable can be reclaimed at once; a still-funded claim opens {ORBITRA_VAULT_RECLAIM_TIMELOCK_SECONDS.toLocaleString("en-US")}s (24h) after the destination deposit. Direct OFT, ITS, and inbound routes have no destination escrow claim.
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
              {noClaims ? "0" : effectiveClaim(eligible.flatMap((i) => i.recovery.claims).filter((c) => hasRemaining(c.remaining)), activeOrgId).toString()}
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
              const vault = vaultClaims[item.intent.digest] ?? null;
              const timelock = computeVaultReclaimTimelock(vault?.fundedAtMs ?? null, chainNowMs ?? 0);
              const elapsed = timelockElapsed(vault, chainNowMs, timelock.isReclaimEligible);
              const countdown = vault?.recoverable
                ? "Open now (vault marks the claim recoverable)"
                : vault === null
                  ? "Unknown (vault claim not read)"
                  : chainNowMs === null
                    ? "Chain time unavailable"
                    : timelock.countdownLabel;
              const claims = item.recovery.claims.filter((c) => c.state === "RECOVERABLE" && hasRemaining(c.remaining));
              const beneficiary = claims[0].beneficiary;
              const isActor = state.activeAddress.toLowerCase() === beneficiary.toLowerCase();
              const can = recoveryActions({
                mayRetry: item.recovery.mayRetry,
                mayReclaim: item.recovery.mayReclaim,
                retryAllowed: guardFor("retry", beneficiary).allowed,
                reclaimAllowed: guardFor("reclaim", beneficiary).allowed,
                busy,
                // LOCAL claims are simulated and have no chain state to confirm.
                timelockElapsed: state.mode === "LOCAL" ? (elapsed ?? true) : elapsed,
                capacityRejected: vault?.capacityRejected,
              });

              return (
                <Card key={item.intent.id}>
                  <div className="between wraprow">
                    <div>
                      <h3>{item.summary}</h3>
                      <p className="small mono">{item.intent.id}</p>
                    </div>
                    <div className="flex" style={{ gap: 8 }}>
                      <StatusBadge status="RECOVERABLE" />
                      <Pill tone={elapsed ? "success" : "warn"}>
                        {elapsed === null ? "Timelock unknown" : elapsed ? "Timelock elapsed" : "Timelock active"}
                      </Pill>
                    </div>
                  </div>
                  {claimReasons(vault?.capacityRejected, item.recovery.reason).map((reason) => (
                    <p key={reason} style={{ marginTop: 12 }}>{reason}</p>
                  ))}
                  <div className="grid g2" style={{ marginTop: 12, columnGap: 28 }}>
                    <div>
                      {claims.map((claim) => (
                        <Kv key={claim.id} label="Claim">
                          <span className="num">
                            {formatAtomicAmount(claim.remaining, display.destDecimals)} of{" "}
                            {formatAtomicAmount(claim.funded, display.destDecimals)} {display.symbol} remaining ({claim.remaining})
                          </span>{" "}
                          <code className="small">{claim.id}</code>
                        </Kv>
                      ))}
                      <Kv label="Actual fee">
                        <span className="num">
                          {formatAtomicAmount(item.actualFee, display.destDecimals)} {display.symbol}
                        </span>
                      </Kv>
                      <Kv label="Vault timelock">
                        <span className="num">{countdown}</span>
                      </Kv>
                    </div>
                    <div>
                      <Kv label="Who can act">
                        <span className="small">
                          Only <code>{beneficiary}</code>.{" "}
                          {isActor ? "Your wallet matches." : "Your wallet does not match."}
                        </span>
                      </Kv>
                      <Kv label="Route"><code>{item.route}</code></Kv>
                      <Kv label="Unlock (UTC)">
                        <span className="mono small">{vault?.recoverable ? "Open now" : (timelock.unlockUtc ?? "Unknown")}</span>
                      </Kv>
                      <Kv label="Unlock (Local)">
                        <span className="mono small">{vault?.recoverable ? "Open now" : (timelock.unlockLocal ?? "Unknown")}</span>
                      </Kv>
                    </div>
                  </div>
                  {state.mode !== "LOCAL" && elapsed === null ? (
                    <p className="small" role="status">Retry and Reclaim stay off until the vault claim and chain time are read.</p>
                  ) : null}
                  <div className="flex wraprow" style={{ marginTop: 16 }}>
                    <Link href={`/app/transfers/${item.intent.id}`} className="btn">View evidence</Link>
                    <Button
                      variant="primary"
                      disabled={!can.retry}
                      onClick={() => resolve(item.intent.id, "RETRY")}
                    >
                      Retry deposit
                    </Button>
                    <Button
                      disabled={!can.reclaim}
                      title={elapsed === false ? countdown : undefined}
                      onClick={() => resolve(item.intent.id, "RECLAIM")}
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
