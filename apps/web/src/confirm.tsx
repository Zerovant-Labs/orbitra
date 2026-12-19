"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import { SCREEN_STATES } from "./client";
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
  readonly signAndBroadcast: (prepared: Prepared) => Promise<{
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
  signAndBroadcast,
  recordSubmittedReference,
  onConfirmed,
  onCancel,
  onDiscardUnsigned,
  onUnknownRecorded,
}: WalletConfirmationDialogProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const headingRef = useRef<HTMLHeadingElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);

  const [busy, setBusy] = useState(false);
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
    setBusy(false);

    if (prepared) {
      previousFocusRef.current = document.activeElement as HTMLElement | null;
      headingRef.current?.focus();
    } else if (previousFocusRef.current) {
      previousFocusRef.current.focus();
      previousFocusRef.current = null;
    }
  }, [prepared]);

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
    try {
      const result = await submitReference({
        prepared,
        expected,
        discardedReason,
        existingUnknownTxHash,
        signAndBroadcast,
        recordSubmittedReference,
        onUnknownRecorded,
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
        background: "color-mix(in srgb, var(--bg) 70%, transparent)",
        backdropFilter: "blur(6px)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        padding: "var(--orb-space-16)",
      }}
    >
      <div
        ref={containerRef}
        className="card"
        style={{
          maxWidth: "580px",
          width: "100%",
          boxShadow: "var(--shadow-lg)",
        }}
      >
        <div className="flex wraprow" style={{ justifyContent: "space-between" }}>
          <h2 id="orbitra-confirm-title" ref={headingRef} tabIndex={-1} style={{ fontSize: "var(--orb-text-22, 22px)", letterSpacing: "-.02em" }}>
            Wallet confirmation review
          </h2>
          <StatusChip label={prepared.phase} tone="warning" />
        </div>

        <p id="orbitra-confirm-desc">{promptText}</p>

        {existingUnknownTxHash ? (
          <div className="alert error" role="alert">
            <strong>{SCREEN_STATES.unknown}</strong>
            <p className="mono small">Existing reference: {existingUnknownTxHash}</p>
          </div>
        ) : null}

        {activeError ? (
          <div className="alert error" role="alert">
            <strong>{activeError.displayMessage}</strong>
            <p>{activeError.nextStep}</p>
          </div>
        ) : null}

        <dl className="stack">
          <div>
            <dt className="small">Network</dt>
            <dd className="mono small" style={{ margin: 0 }}>{prepared.network}</dd>
          </div>
          <div>
            <dt className="small">Signer</dt>
            <dd className="mono small" style={{ margin: 0 }}>{prepared.signer}</dd>
          </div>
          {assetLabel ? (
            <div>
              <dt className="small">Asset</dt>
              <dd className="mono small" style={{ margin: 0 }}>{assetLabel}</dd>
            </div>
          ) : null}
          {amountDisplay ? (
            <div>
              <dt className="small">Amount</dt>
              <dd className="num" style={{ margin: 0 }}>{amountDisplay}</dd>
            </div>
          ) : null}
          {beneficiaryDisplay ? (
            <div>
              <dt className="small">Beneficiary</dt>
              <dd className="mono small" style={{ margin: 0 }}>{beneficiaryDisplay}</dd>
            </div>
          ) : null}
          {maxFeeDisplay ? (
            <div>
              <dt className="small">Maximum fees</dt>
              <dd className="num" style={{ margin: 0 }}>{maxFeeDisplay}</dd>
            </div>
          ) : null}
          <div>
            <dt className="small">Digest</dt>
            <dd className="mono small" style={{ margin: 0 }}>{prepared.digest}</dd>
          </div>
          <div>
            <dt className="small">Expires at</dt>
            <dd className="num" style={{ margin: 0 }}>{prepared.expiresAt}</dd>
          </div>
        </dl>

        <div className="flex wraprow">
          <button
            type="button"
            className="btn primary"
            disabled={blocked}
            onClick={() => void handleConfirm()}
          >
            {busy ? "Waiting for wallet..." : confirmLabel}
          </button>
          <button
            type="button"
            className="btn"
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
