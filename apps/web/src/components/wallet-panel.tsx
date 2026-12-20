"use client";

import { useEffect, useRef, useState } from "react";
import { useTreasury } from "../client";
import {
  OrbitraWalletController,
  type SanitizedWalletCandidate,
  type WalletControllerSnapshot,
} from "../wallet-controller";

const INITIAL_SNAPSHOT: WalletControllerSnapshot = {
  status: "IDLE",
  scopeEpoch: 0,
  candidates: [],
  activeScope: null,
  unsignedPreparation: null,
  inFlightEvidence: [],
  lastError: null,
};

export function WalletPickerPanel({
  onConnected,
}: {
  onConnected?: (address: string, ecosystem: "stellar" | "evm") => void;
}) {
  const { walletController: sharedController } = useTreasury();
  const ctrlRef = useRef<OrbitraWalletController | null>(null);
  const connectSeqRef = useRef(0);
  const [snap, setSnap] = useState<WalletControllerSnapshot>(INITIAL_SNAPSHOT);
  const [busyId, setBusyId] = useState<string | null>(null);

  useEffect(() => {
    const controller = sharedController ?? new OrbitraWalletController();
    const ownsController = sharedController === null;
    ctrlRef.current = controller;
    let cancelled = false;
    const unsub = controller.subscribe((next) => {
      if (!cancelled) {
        setSnap(next);
      }
    });
    setSnap(controller.getSnapshot());
    if (ownsController || controller.getSnapshot().candidates.length === 0) {
      void controller.init().then(() => {
        if (!cancelled) {
          setSnap(controller.getSnapshot());
        }
      });
    }
    return () => {
      cancelled = true;
      unsub();
      if (ownsController) {
        controller.dispose();
      }
      ctrlRef.current = null;
    };
  }, [sharedController]);

  async function handleConnect(candidate: SanitizedWalletCandidate) {
    const controller = ctrlRef.current;
    if (!controller) return;
    const seq = ++connectSeqRef.current;
    setBusyId(candidate.id);
    try {
      const scope = await controller.connect(candidate.ecosystem, candidate.id);
      if (connectSeqRef.current === seq && scope.networkMatched) {
        onConnected?.(scope.address, scope.ecosystem);
      }
    } catch {
      // Controller records typed non-sensitive error in snapshot.lastError.
    } finally {
      if (connectSeqRef.current === seq) {
        setBusyId(null);
      }
    }
  }

  function handleCancelConnect() {
    connectSeqRef.current += 1;
    ctrlRef.current?.cancelConnect();
    setBusyId(null);
  }

  const stellarWallets = snap.candidates.filter((c) => c.ecosystem === "stellar");
  const evmWallets = snap.candidates.filter((c) => c.ecosystem === "evm");

  return (
    <section className="orb-panel" aria-labelledby="r3-wallet-picker-h">
      <div className="orb-row-wrap">
        <h2 id="r3-wallet-picker-h">Browser wallets</h2>
        <span
          className={
            snap.status === "READY"
              ? "orb-chip orb-chip-success"
              : snap.status === "WRONG_NETWORK"
              ? "orb-chip orb-chip-warning"
              : "orb-chip orb-chip-unknown"
          }
        >
          {snap.status}
        </span>
        {busyId !== null ? (
          <button
            type="button"
            className="orb-btn orb-btn-secondary orb-btn-sm"
            onClick={handleCancelConnect}
          >
            Cancel
          </button>
        ) : null}
      </div>

      {snap.inFlightEvidence.length > 0 ? (
        <div role="alert" className="orb-notice">
          <strong>Do not send again. Checking the original transaction.</strong>{" "}
          {snap.inFlightEvidence.some((e) => e.originMismatch)
            ? "Active wallet or network differs from the original submission."
            : "Awaiting final ledger reconciliation."}
        </div>
      ) : null}

      {snap.status === "WRONG_NETWORK" && snap.activeScope ? (
        <div role="alert" className="orb-notice">
          Switch your wallet to{" "}
          <code className="orb-mono">{snap.activeScope.expectedNetworkId}</code> before signing.
        </div>
      ) : null}

      {snap.lastError ? (
        <p role="alert" className="orb-muted">
          {snap.lastError.message}
        </p>
      ) : null}

      {snap.activeScope ? (
        <div className="orb-row-wrap">
          <span className="orb-code-id">{snap.activeScope.address}</span>
          <span className="orb-chip orb-chip-accent">{snap.activeScope.networkId}</span>
          <button
            type="button"
            className="orb-btn orb-btn-secondary orb-btn-sm"
            onClick={() => {
              void ctrlRef.current?.disconnect();
            }}
          >
            Disconnect
          </button>
        </div>
      ) : null}

      <div className="orb-stack-8">
        <p className="orb-label">Stellar Testnet (Varial, formerly Freighter · xBull · Hana · Albedo)</p>
        <div className="orb-row-wrap">
          {stellarWallets.map((w) => (
            <button
              key={w.id}
              type="button"
              className="orb-btn orb-btn-secondary orb-btn-sm"
              disabled={busyId !== null}
              onClick={() => {
                void handleConnect(w);
              }}
            >
              {busyId === w.id ? `Connecting ${w.label}...` : w.label}
              {!w.installed ? (w.id === "varial" ? " (formerly Freighter; check extension)" : " (check extension)") : ""}
            </button>
          ))}
        </div>
      </div>

      <div className="orb-stack-8">
        <p className="orb-label">Ethereum Sepolia (EIP-6963)</p>
        <div className="orb-row-wrap">
          {evmWallets.length > 0 ? (
            evmWallets.map((w) => (
              <button
                key={w.id}
                type="button"
                className="orb-btn orb-btn-secondary orb-btn-sm"
                disabled={busyId !== null}
                onClick={() => {
                  void handleConnect(w);
                }}
              >
                {busyId === w.id ? `Connecting ${w.label}...` : w.label}
              </button>
            ))
          ) : (
            <span className="orb-muted">No injected EVM wallet detected in this browser.</span>
          )}
        </div>
      </div>
    </section>
  );
}
