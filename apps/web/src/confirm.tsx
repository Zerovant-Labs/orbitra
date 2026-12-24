"use client";

import { DISCLAIMER } from "./disclaimer";
import { useEffect, useMemo, useRef, useState } from "react";
import { SCREEN_STATES, TESTNET_DISCLAIMER } from "./client";
import { StatusChip } from "./timeline";
import {
  subscribeWalletEvents,
  submitReference,
  verifyPrepared,
  WalletError,
  type Eip1193Provider,
  type ExpectedPreparedParams,
  type NetworkId,
  type Prepared,
  type SubmitReferenceResult,
} from "./wallet";

export interface WalletConfirmationDialogProps {
  readonly prepared: Prepared | null;
  readonly expected: ExpectedPreparedParams;
  readonly eip1193Provider?: Eip1193Provider | null;
  readonly existingUnknownTxHash?: string | null;
  readonly assetLabel?: string;
  readonly amountDisplay?: string;
  readonly beneficiaryDisplay?: string;
  readonly maxFeeDisplay?: string;
  readonly organizationDisplay?: string;
  readonly treasuryDisplay?: string;
  readonly policyDisplay?: string;
  readonly signAndBroadcast: (
    prepared: Prepared,
    helpers?: { onProgress?: (statusText: string) => void }
  ) => Promise<{
    outcome: "CONFIRMED" | "UNKNOWN";
    txHash: string;
  }>;
  readonly recordSubmittedReference: (payload: {
    preparationId: string;
    network: NetworkId;
    txHash: string;
  }) => Promise<void>;
  readonly onConfirmed: (result: SubmitReferenceResult) => void;
  readonly onCancel: () => void;
  readonly onDiscardUnsigned: (reason: string) => void;
  readonly onUnknownRecorded?: (info: { preparationId: string; txHash: string; message: string }) => void;
}

export function WalletConfirmationDialog({
  prepared,
  expected,
  eip1193Provider,
  existingUnknownTxHash,
  assetLabel,
  amountDisplay,
  beneficiaryDisplay,
  maxFeeDisplay,
  organizationDisplay,
  treasuryDisplay,
  policyDisplay,
  signAndBroadcast,
  recordSubmittedReference,
  onConfirmed,
  onCancel,
  onDiscardUnsigned,
  onUnknownRecorded,
}: WalletConfirmationDialogProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const headingRef = useRef<HTMLHeadingElement | null>(null);

  const [busy, setBusy] = useState(false);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);
  const [discardedReason, setDiscardedReason] = useState<string | null>(null);
  const [walletError, setWalletError] = useState<WalletError | null>(null);

  const verificationResult = useMemo(() => {
    if (!prepared) {
      return { ok: false as const, error: null };
    }
    try {
      verifyPrepared(prepared, expected);
      return { ok: true as const, error: null };
    } catch (err) {
      if (err instanceof WalletError) {
        return { ok: false as const, error: err };
      }
      return {
        ok: false as const,
        error: new WalletError(
          "TAMPERED_PREPARATION",
          "Prepared transaction could not be verified.",
          "Discard this preparation and try again."
        ),
      };
    }
  }, [prepared, expected]);

  useEffect(() => {
    setDiscardedReason(null);
    setWalletError(null);
    setStatusNotice(null);
    setBusy(false);

    if (!prepared) {
      return;
    }
    const opener = document.activeElement as HTMLElement | null;
    headingRef.current?.focus();
    // Cleanup, not a null check: the host unmounts this dialog when the request is cleared.
    return () => opener?.focus();
  }, [prepared?.id]);

  useEffect(() => {
    if (!prepared) {
      return;
    }
    const unsubscribe = subscribeWalletEvents(eip1193Provider, {
      onDiscardUnsigned: (reason) => {
        setDiscardedReason(reason);
        setWalletError(
          new WalletError(
            "STATE_DISCARDED",
            reason,
            "Reconnect the expected wallet and network before preparing again."
          )
        );
        onDiscardUnsigned(reason);
      },
    });
    return unsubscribe;
  }, [prepared, eip1193Provider, onDiscardUnsigned]);

  useEffect(() => {
    if (!prepared) {
      return;
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.preventDefault();
        if (!busy) {
          onCancel();
        }
        return;
      }

      if (event.key === "Tab" && containerRef.current) {
        const focusable = Array.from(
          containerRef.current.querySelectorAll<HTMLElement>(
            'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'
          )
        );
        if (focusable.length === 0) {
          event.preventDefault();
          return;
        }
        const first = focusable[0];
        const last = focusable[focusable.length - 1];
        if (event.shiftKey && document.activeElement === first) {
          event.preventDefault();
          last.focus();
        } else if (!event.shiftKey && document.activeElement === last) {
          event.preventDefault();
          first.focus();
        }
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [prepared, busy, onCancel]);

  if (!prepared) {
    return null;
  }

  const isReclaim = prepared.phase === "RECLAIM";
  const isPause = prepared.phase === "PAUSE";
  const promptText = isReclaim
    ? "Send the full claim to the displayed beneficiary?"
    : isPause
    ? "Pause new transfers? Existing claims remain accessible."
    : "Review this transaction. Verify the network, signer, asset, amount, beneficiary, maximum fees and expiry. A confirmed transfer may be irreversible.";
  const confirmLabel = isReclaim
    ? "Reclaim on destination"
    : isPause
    ? "Pause transfers"
    : "Sign in wallet";
  const cancelLabel = isReclaim ? "Cancel" : isPause ? "Keep active" : "Go back";

  const activeError = walletError ?? verificationResult.error;
  const blocked =
    busy ||
    Boolean(discardedReason) ||
    Boolean(existingUnknownTxHash) ||
    !verificationResult.ok ||
    activeError?.code === "SUBMISSION_UNKNOWN";

  async function handleConfirm() {
    if (!prepared || blocked) {
      return;
    }
    setBusy(true);
    setWalletError(null);
    setStatusNotice("Confirm or approve the transaction in your wallet...");
    try {
      const result = await submitReference({
        prepared,
        expected,
        discardedReason,
        existingUnknownTxHash,
        signAndBroadcast,
        recordSubmittedReference,
        onUnknownRecorded,
        onProgress: (msg) => setStatusNotice(msg),
      });
      onConfirmed(result);
    } catch (err) {
      if (err instanceof WalletError) {
        setWalletError(err);
      } else {
        setWalletError(
          new WalletError(
            "SUBMIT_FAILED",
            SCREEN_STATES.error,
            "Review wallet status and transaction history before trying again."
          )
        );
      }
    } finally {
      setStatusNotice(null);
      setBusy(false);
    }
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="orbitra-confirm-title"
      aria-describedby="orbitra-confirm-desc"
      style={{
        position: "fixed",
        inset: 0,
        zIndex: 60,
        background: "rgba(9, 19, 28, 0.72)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        padding: "var(--orb-space-16)",
      }}
    >
      <div
        ref={containerRef}
        className="orb-panel"
        style={{
          maxWidth: "580px",
          width: "100%",
          boxShadow: "var(--orb-shadow-popover)",
        }}
      >
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 id="orbitra-confirm-title" ref={headingRef} tabIndex={-1}>
            Wallet confirmation review
          </h2>
          <StatusChip label={prepared.phase} tone="warning" />
        </div>

        <p id="orbitra-confirm-desc">{promptText}</p>
        <p className="small"><strong>{DISCLAIMER}</strong></p>

        {existingUnknownTxHash ? (
          <div className="orb-alert orb-alert-error" role="alert">
            <strong>{SCREEN_STATES.unknown}</strong>
            <p className="orb-code-id">Existing reference: {existingUnknownTxHash}</p>
          </div>
        ) : null}

        {activeError ? (
          <div className="orb-alert orb-alert-error" role="alert">
            <strong>{activeError.displayMessage}</strong>
            <p>{activeError.nextStep}</p>
          </div>
        ) : null}

        {busy && statusNotice ? (
          <div className="orb-notice" role="status" aria-live="polite">
            <p>{statusNotice}</p>
          </div>
        ) : null}

        <dl className="orb-stack-8">
          {[
            ["Organization", organizationDisplay],
            ["Treasury", treasuryDisplay],
            ["Policy", policyDisplay],
          ].map(([label, value]) =>
            value ? (
              <div key={label}>
                <dt className="orb-label">{label}</dt>
                <dd className="orb-code-id" style={{ margin: 0 }}>{value}</dd>
              </div>
            ) : null,
          )}
          <div>
            <dt className="orb-label">Network</dt>
            <dd className="orb-code-id" style={{ margin: 0 }}>{prepared.network}</dd>
          </div>
          <div>
            <dt className="orb-label">Signer</dt>
            <dd className="orb-code-id" style={{ margin: 0 }}>{prepared.signer}</dd>
          </div>
          {assetLabel ? (
            <div>
              <dt className="orb-label">Asset</dt>
              <dd className="orb-code-id" style={{ margin: 0 }}>{assetLabel}</dd>
            </div>
          ) : null}
          {amountDisplay ? (
            <div>
              <dt className="orb-label">Amount</dt>
              <dd className="orb-num" style={{ margin: 0 }}>{amountDisplay}</dd>
            </div>
          ) : null}
          {beneficiaryDisplay ? (
            <div>
              <dt className="orb-label">Beneficiary</dt>
              <dd className="orb-code-id" style={{ margin: 0 }}>{beneficiaryDisplay}</dd>
            </div>
          ) : null}
          {maxFeeDisplay ? (
            <div>
              <dt className="orb-label">Maximum fees</dt>
              <dd className="orb-num" style={{ margin: 0 }}>{maxFeeDisplay}</dd>
            </div>
          ) : null}
          <div>
            <dt className="orb-label">Digest</dt>
            <dd className="orb-code-id" style={{ margin: 0 }}>{prepared.digest}</dd>
          </div>
          <div>
            <dt className="orb-label">Expires at</dt>
            <dd className="orb-num" style={{ margin: 0 }}>{prepared.expiresAt}</dd>
          </div>
        </dl>

        <p className="small">Orbitra is {TESTNET_DISCLAIMER}.</p>

        <div className="orb-row-wrap">
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={blocked}
            onClick={() => void handleConfirm()}
          >
            {busy ? (statusNotice ? "Confirming..." : "Waiting for wallet...") : confirmLabel}
          </button>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={busy}
            onClick={onCancel}
          >
            {cancelLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
