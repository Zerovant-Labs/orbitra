"use client";

import Link from "next/link";
import { useState } from "react";
import { SCREEN_STATES, TOAST_COPY, formatAtomicAmount, useTreasury, type ActionGuardResult } from "../../client";
import { AppFrame } from "../app-shell";
import { AlertBox, Badge, Card, CardHead, Field, GuardNotice, Icon, Kv, RefTimeline, Empty, FeedbackBanner } from "./transfer-bits";

function RawAmount({ amount, decimals, symbol }: { amount: string; decimals: number; symbol: string }) {
  const { setToast } = useTreasury();
  const [copied, setCopied] = useState(false);
  async function copyRaw() {
    try {
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(amount);
      }
    } catch {
      /* fall through to toast */
    }
    setCopied(true);
    setToast(TOAST_COPY.copied);
    window.setTimeout(() => setCopied(false), 1800);
  }
  return (
    <div className="flex wraprow">
      <span className="num">
        {formatAtomicAmount(amount, decimals)} {symbol}
      </span>
      <span className="small mono">({amount})</span>
      <button type="button" className="btn s ghost" onClick={copyRaw} aria-label={`Copy raw amount ${amount} ${symbol}`}>
        <Icon name="copy" size={13} /> {copied ? "Copied" : "Copy raw"}
      </button>
    </div>
  );
}

export function TransferDetailView({ intentId }: { intentId: string }) {
  const { state, guard, prepareIntentOperation, cancelTransferIntent } = useTreasury();
  const [cancelReason, setCancelReason] = useState("Superseded prior to dispatch");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const bundle = state.intents.find((i) => i.intent.id === intentId);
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
  const prepGuard = guard("prepare", { expectedNetwork: "stellar:testnet", hasUnknownSubmission: isUnknown });
  const submitGuard = guard("submit", { expectedNetwork: "stellar:testnet", hasUnknownSubmission: isUnknown });
  const cancelGuard = guard("cancel", { hasUnknownSubmission: isUnknown });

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

        <div className="app-headerline" style={{ marginBottom: 0 }}>
          <Badge status={bundle.intent.status} />
          <span className="mono">{bundle.intent.id}</span>
        </div>

        <Card labelledBy="td-amount-h">
          <CardHead title="Amount" id="td-amount-h" />
          <RawAmount amount={bundle.sourceGross} decimals={7} symbol="USDC" />
          <div style={{ marginTop: 12 }}>
            <Kv label="Actual fee"><span className="num">{bundle.actualFee}</span></Kv>
            <Kv label="Actual credit"><span className="num">{bundle.actualCredit}</span></Kv>
            <Kv label="Claim remaining"><span className="num">{bundle.claimRemaining}</span></Kv>
          </div>
        </Card>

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
                  Receipt observed {bundle.receipt.observedAt} · Net {bundle.receipt.actual} · Fee {bundle.receipt.fee}
                </p>
              ) : (
                <p className="small">{SCREEN_STATES.partial}</p>
              )}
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
              <Kv label="Beneficiary"><code>{bundle.beneficiary}</code></Kv>
            </Card>

            <Card>
              <CardHead title="Available actions" />
              <Field label="Cancellation reason" htmlFor="td-cancel-reason">
                <input id="td-cancel-reason" value={cancelReason} onChange={(e) => setCancelReason(e.target.value)} />
              </Field>
              <div className="flex wraprow" style={{ marginTop: 14 }}>
                <button
                  type="button"
                  className="btn primary"
                  disabled={!prepGuard.allowed || isUnknown}
                  onClick={() =>
                    setFeedback(
                      prepareIntentOperation(
                        bundle.intent.id,
                        bundle.intent.status === "AUTHORIZED" ? "RESERVE" : "DISPATCH"
                      )
                    )
                  }
                >
                  Prepare transaction
                </button>
                <button
                  type="button"
                  className="btn"
                  disabled={!submitGuard.allowed || isUnknown}
                  onClick={() => setFeedback(prepareIntentOperation(bundle.intent.id, "DISPATCH"))}
                >
                  Submit reference
                </button>
                <button
                  type="button"
                  className="btn danger"
                  disabled={!cancelGuard.allowed || isUnknown}
                  onClick={() => setFeedback(cancelTransferIntent(bundle.intent.id, cancelReason))}
                >
                  Cancel intent
                </button>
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
