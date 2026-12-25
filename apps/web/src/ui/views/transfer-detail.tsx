"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import {
  SCREEN_STATES,
  formatAtomicAmount,
  getRouteMeta,
  receiptLegsView,
  resolveAssetDisplay,
  useTreasury,
  type ActionGuardResult,
  type NetworkId,
  NOT_REPORTED,
  shownStatus,
} from "../../client";
import { DEFAULT_TERMINAL_STATUSES, planSigningResume, quoteSecondsLeft } from "../../session";
import { sentRecently } from "../../intent-amount";
import { AppFrame } from "../app-shell";
import {
  AlertBox,
  Badge,
  Card,
  CardHead,
  Empty,
  FeedbackBanner,
  Field,
  GuardNotice,
  Icon,
  Kv,
  QuoteClock,
  RefTimeline,
} from "./transfer-bits";
import { heldAmount } from "../../intent-amount";

type CopyStatus = "idle" | "copied" | "failed";

function RawAmount({ amount, decimals, symbol }: { amount: string; decimals: number; symbol: string }) {
  const { setToast } = useTreasury();
  const [copyStatus, setCopyStatus] = useState<CopyStatus>("idle");

  async function copyRaw() {
    let ok = false;
    try {
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(amount);
        ok = true;
      }
    } catch {
      ok = false;
    }
    if (ok) {
      setCopyStatus("copied");
      setToast("Copied.");
    } else {
      setCopyStatus("failed");
      setToast("Clipboard unavailable. Copy the raw integer shown beside the formatted amount.");
    }
    window.setTimeout(() => setCopyStatus("idle"), 2000);
  }

  return (
    <div className="flex wraprow" style={{ alignItems: "center", gap: 8 }}>
      <span className="num">
        {formatAtomicAmount(amount, decimals)} {symbol}
      </span>
      <span className="small mono">({amount})</span>
      <button type="button" className="btn s ghost" onClick={() => void copyRaw()} aria-label={`Copy raw amount ${amount} ${symbol}`}>
        <Icon name="copy" size={13} /> {copyStatus === "copied" ? "Copied" : copyStatus === "failed" ? "Copy failed" : "Copy raw"}
      </button>
    </div>
  );
}

export function TransferDetailView({ intentId }: { intentId: string }) {
  const { state, guard, prepareIntentOperation, cancelTransferIntent, refreshIfIntentChanged } = useTreasury();
  const [cancelReason, setCancelReason] = useState("Superseded prior to dispatch");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const bundle = state.intents.find(
    (i) => i.intent.id === intentId && i.intent.treasuryId === state.activeTreasuryId,
  );
  // Confirmations arrive through the indexer, so watch until the intent is terminal.
  const watched = state.mode === "TESTNET" && bundle && !DEFAULT_TERMINAL_STATUSES.has(bundle.intent.status) ? bundle.intent : null;
  const watchedStatus = watched?.status;
  const watchedRevision = watched?.revision;
  useEffect(() => {
    if (watchedStatus === undefined || watchedRevision === undefined) return;
    const poll = window.setInterval(() => void refreshIfIntentChanged(intentId, watchedStatus, watchedRevision), 8_000);
    return () => window.clearInterval(poll);
  }, [intentId, watchedStatus, watchedRevision, refreshIfIntentChanged]);
  // QuoteClock ticks by itself; re-render the page at expiry too, so the dispatch button closes with it.
  const quoteExpiresAt = bundle?.quoteExpiresAt;
  const [, setExpiredQuote] = useState<string>();
  useEffect(() => {
    const left = quoteSecondsLeft(quoteExpiresAt, Date.now());
    if (!left) return;
    const timer = window.setTimeout(() => setExpiredQuote(quoteExpiresAt), left * 1000);
    return () => window.clearTimeout(timer);
  }, [quoteExpiresAt]);
  const title = "Transfer details";
  const description = "Follow source finality, receipt and destination action separately.";
  const back = (
    <Link href="/app/transfers" className="btn">
      &larr; All transfers
    </Link>
  );

  if (!bundle) {
    return (
      <AppFrame title={title} description={description} actions={back}>
        <div className="stack">
          <FeedbackBanner stateKey="error" nextStep="Check the treasury and intent identifier." />
          <Card>
            <Empty
              title="No matching intent"
              desc="Choose an available transfer from the list."
              action={
                <Link href="/app/transfers" className="btn primary">
                  Back to transfers
                </Link>
              }
            />
          </Card>
        </div>
      </AppFrame>
    );
  }

  const isUnknown = bundle.intent.status === "SUBMISSION_UNKNOWN";
  const isFinal = DEFAULT_TERMINAL_STATUSES.has(bundle.intent.status);
  const routeMeta = getRouteMeta(bundle.route);
  const assetDisplay = resolveAssetDisplay(bundle.asset, bundle.route);
  // After an outbound CCTP burn nobody else submits the Sepolia side: the beneficiary mints, then deposits.
  // Inbound, anyone relays the attested mint into the treasury contract.
  const inbound = bundle.route === "cctp-sepolia-stellar-usdc-v1";
  const destinationPhase =
    state.mode !== "TESTNET" || (!inbound && bundle.route !== "cctp-stellar-sepolia-usdc-v1")
      ? null
      : ["FINALIZED", "PENDING", "DELAYED", "DELIVERED"].includes(bundle.intent.status)
      ? "MINT"
      : bundle.intent.status === "RECEIVED"
      ? "DEPOSIT"
      : null;
  // Sepolia → Stellar is assisted funding: the treasury contract holds nothing, so there is no reserve step.
  const nextPhase =
    destinationPhase ??
    (bundle.intent.status === "AUTHORIZED" && !(state.mode === "TESTNET" && bundle.route === "cctp-sepolia-stellar-usdc-v1")
      ? "RESERVE"
      : "DISPATCH");
  // Cancelled in the record only: the hold was released by a person and never confirmed by the contract.
  const holdLeftOnChain =
    bundle.intent.status === "CANCELLED" &&
    bundle.timeline.some((t) => t.next === "RELEASED" && t.actor === "HUMAN") &&
    !bundle.timeline.some((t) => t.next === "CANCELLED" && t.actor === "CONTRACT");
  const expectedPrepNetwork: NetworkId =
    (destinationPhase && !inbound) || (nextPhase === "DISPATCH" && inbound)
      ? "eip155:11155111"
      : "stellar:testnet";

  const resume = planSigningResume({
    status: bundle.intent.status,
    activeWallet: state.activeAddress,
    // Live Stellar signing belongs to a treasury operator, not to the linked treasury account; the API enforces which one.
    expectedWallet:
      state.mode === "TESTNET" && expectedPrepNetwork === "stellar:testnet"
        ? state.role === "OPERATOR" ? state.activeAddress : ""
        : state.accounts.find((a) => a.network === expectedPrepNetwork && a.treasuryId === state.activeTreasuryId)?.address ??
          "",
    approvalExpiresAt: bundle.intent.deadline,
    nowMs: Date.now(),
  });
  const prepGuard = guard("prepare", { expectedNetwork: expectedPrepNetwork, hasUnknownSubmission: isUnknown });
  const cancelGuard = guard("cancel", { hasUnknownSubmission: isUnknown });

  const awaitsDispatch = ["AWAITING_APPROVAL", "AUTHORIZED", "RESERVED"].includes(bundle.intent.status);
  const quoteExpired = quoteSecondsLeft(bundle.quoteExpiresAt, Date.now()) === 0;

  const sourceGross = bundle.sourceGross || heldAmount(state.ledger, bundle.timeline);

  const alreadySent =
    state.mode === "TESTNET" && sentRecently(typeof window === "undefined" ? null : window.localStorage, bundle.intent.id, nextPhase);
  const prepareError = state.prepareError?.intentId === bundle.intent.id ? state.prepareError.message : "";

  const unknownHash = state.unknownTxHashes[bundle.intent.id];
  const proofHashes = Array.from(
    new Set(
      [unknownHash, ...bundle.timeline.map((item) => item.evidenceId)].filter((v): v is string =>
        Boolean(v && v.length >= 16)
      )
    )
  );

  return (
    <AppFrame title={title} description={description} actions={back}>
      <div className="stack">
        {feedback && !feedback.allowed ? <GuardNotice guardResult={feedback} /> : null}
        {isUnknown ? (
          <FeedbackBanner
            stateKey="unknown"
            nextStep="Check the original hash and account activity. Do not sign a replacement."
          />
        ) : null}

        {destinationPhase ? (
          <AlertBox
            title={destinationPhase === "DEPOSIT" ? "Waiting for the deposit" : inbound ? "Waiting for the Stellar mint" : "Waiting for the Sepolia mint"}
            desc={
              inbound
                ? "Sign with your Stellar wallet. The mint pays the treasury contract and needs Circle's attestation of the finalized burn."
                : "Switch to the beneficiary's Sepolia wallet and sign. The mint needs Circle's attestation, about a minute after dispatch."
            }
          />
        ) : resume.action === "BLOCK" ? (
          <AlertBox title="Signing blocked" desc={resume.reason} tone="warn" />
        ) : resume.action === "POLL" ? (
          <AlertBox title="Resuming from server state" desc={resume.reason} />
        ) : null}

        {awaitsDispatch ? <QuoteClock expiresAt={bundle.quoteExpiresAt} /> : null}

        <div className="app-headerline" style={{ marginBottom: 0 }}>
          <Badge status={shownStatus(bundle)} />
          <span className="mono">{bundle.intent.id}</span>
        </div>

        <Card labelledBy="td-amount-h">
          <CardHead title="Amount" id="td-amount-h" />
          {sourceGross ? (
            <RawAmount amount={sourceGross} decimals={assetDisplay.decimals} symbol={assetDisplay.symbol} />
          ) : (
            <p className="small">{NOT_REPORTED}</p>
          )}
          <div style={{ marginTop: 12 }}>
            <Kv label="Actual fee">
              <span className="num">
                {formatAtomicAmount(bundle.actualFee, assetDisplay.destDecimals)} {assetDisplay.symbol} ({bundle.actualFee})
              </span>
            </Kv>
            <Kv label="Actual credit">
              <span className="num">
                {formatAtomicAmount(bundle.actualCredit, assetDisplay.destDecimals)} {assetDisplay.symbol} ({bundle.actualCredit})
              </span>
            </Kv>
            <Kv label="Claim remaining">
              <span className="num">
                {formatAtomicAmount(bundle.claimRemaining, assetDisplay.destDecimals)} {assetDisplay.symbol} ({bundle.claimRemaining})
              </span>
            </Kv>
          </div>
        </Card>

        {routeMeta.requiresSepoliaErc20Approve ? (
          <AlertBox
            title="Inbound CCTP ERC-20 approve pre-step"
            desc="When preparing DISPATCH on cctp-sepolia-stellar-usdc-v1, if Sepolia USDC allowance for SEPOLIA_MESSENGER is below gross, the first preparation returns Phase::Approve. Sign approve in your Sepolia wallet, then prepare DISPATCH again to run depositForBurnWithHook."
            tone="warn"
          />
        ) : null}

        <div className="app-split">
          <div className="stack">
            <Card labelledBy="td-timeline-h">
              <CardHead title="Timeline" id="td-timeline-h" />
              <RefTimeline transitions={bundle.timeline} mode={state.mode} />
              <div style={{ marginTop: 6 }}>
                <AlertBox
                  title="Evidence distinction"
                  desc="Finality, receipt and destination action are recorded separately."
                />
              </div>
            </Card>

            <Card labelledBy="td-proof-h">
              <CardHead title="Proof" id="td-proof-h" />
              {state.mode === "TESTNET" ? (
                proofHashes.length > 0 ? (
                  <div>
                    {proofHashes.map((hash) => {
                      const isEvm = hash.startsWith("0x");
                      const isTx = /^(0x)?[0-9a-f]{64}$/i.test(hash);
                      return (
                        <div key={hash} className="kv">
                          <span className="mono">{hash}</span>
                          <span>
                            {isTx ? (
                              <>
                              <a href={`/verify?hash=${hash}`} className="textlink">
                                Verify
                              </a>{" "}
                              <a
                                href={
                                  isEvm
                                    ? `https://sepolia.etherscan.io/tx/${hash}`
                                    : `https://stellar.expert/explorer/testnet/tx/${hash}`
                                }
                                target="_blank"
                                rel="noreferrer"
                                className="textlink"
                              >
                                Explorer <Icon name="arrow" size={13} />
                              </a>
                              </>
                            ) : null}
                          </span>
                        </div>
                      );
                    })}
                  </div>
                ) : (
                  <p className="small">
                    Live testnet intent active. External explorer links appear after broadcast confirmation.
                  </p>
                )
              ) : (
                <p className="small">
                  No published testnet proof yet. External explorer links are omitted in local fixture mode.
                </p>
              )}
            </Card>

            <Card labelledBy="td-receipt-h">
              <CardHead title="Receipt" id="td-receipt-h" />
              {bundle.receipt ? (
                <p className="num">
                  Receipt observed {bundle.receipt.observedAt} · Net {formatAtomicAmount(bundle.receipt.actual, assetDisplay.destDecimals)} ({bundle.receipt.actual}) · Fee {bundle.receipt.fee}
                </p>
              ) : (
                <p className="small">{SCREEN_STATES.partial}</p>
              )}
              {bundle.receipt ? (() => {
                const v = receiptLegsView(bundle.receipt);
                return (
                  <div>
                    <p className="small">{v.label}</p>
                    {v.rows.map((r) => (
                      <p key={r.legId} className="small num">
                        Leg <code>{r.legId}</code> · {r.state} · finality {r.finality} · event {r.eventRef ? <code>{r.eventRef}</code> : "no event reference yet"}
                      </p>
                    ))}
                  </div>
                );
              })() : null}
            </Card>
          </div>

          <div className="stack">
            <Card labelledBy="td-auth-h">
              <CardHead title="Authority" id="td-auth-h" />
              <GuardNotice guardResult={prepGuard} />
              <Kv label="Intent"><code>{bundle.intent.id}</code></Kv>
              <Kv label="Digest"><code>{bundle.intent.digest}</code></Kv>
              <Kv label="Route"><code>{bundle.route}</code></Kv>
            </Card>

            <Card labelledBy="td-action-h">
              <CardHead title="Action" id="td-action-h" />
              <Kv label="Action"><code>{bundle.action}</code></Kv>
              <Kv label="Beneficiary"><code>{bundle.beneficiary || NOT_REPORTED}</code></Kv>
            </Card>

            <Card>
              <CardHead title="Available actions" />
              {alreadySent && !isFinal ? (
                <p className="small" role="status">Transaction sent. Waiting for confirmation on chain; do not sign it again.</p>
              ) : null}
              {prepareError ? <p className="small" role="alert">{prepareError}</p> : null}
              <Field label="Cancellation reason" htmlFor="td-cancel-reason">
                <input id="td-cancel-reason" value={cancelReason} onChange={(e) => setCancelReason(e.target.value)} />
              </Field>
              <div className="flex wraprow" style={{ marginTop: 14 }}>
                {alreadySent ? null : <button
                  type="button"
                  className="btn primary"
                  disabled={!prepGuard.allowed || isUnknown || isFinal || bundle.intent.status === "AWAITING_APPROVAL" || (nextPhase === "DISPATCH" && quoteExpired)}
                  onClick={() => setFeedback(prepareIntentOperation(bundle.intent.id, nextPhase))}
                >
                  {destinationPhase === "MINT"
                    ? inbound
                      ? "Mint on Stellar"
                      : "Mint on Sepolia"
                    : destinationPhase === "DEPOSIT"
                    ? "Apply deposit"
                    : "Prepare transaction"}
                </button>}
                <button
                  type="button"
                  className="btn danger"
                  disabled={!cancelGuard.allowed || isUnknown || isFinal}
                  onClick={() => setFeedback(cancelTransferIntent(bundle.intent.id, cancelReason))}
                >
                  Cancel intent
                </button>
                {state.mode === "TESTNET" && holdLeftOnChain ? (
                  <button
                    type="button"
                    className="btn"
                    disabled={!prepGuard.allowed}
                    onClick={() => setFeedback(prepareIntentOperation(bundle.intent.id, "VOID"))}
                  >
                    Release on-chain hold
                  </button>
                ) : null}
                <Link href="/app/recovery" className="btn">
                  View recovery
                </Link>
              </div>
            </Card>
          </div>
        </div>
      </div>
    </AppFrame>
  );
}
