"use client";

import Link from "next/link";
import { useEffect, useState, type FormEvent } from "react";
import { checkRouteRequest, useTreasury } from "../client";
import { resolveBroadcastOutcome, verifyPrepared } from "../wallet";
import { STELLAR_TESTNET_PASSPHRASE } from "../wallet-controller";
import { UNCONFIRMED_ASSET_TEXT, useAssetIds, type AssetKey } from "../ui/views/environment-values";

/** Stellar-outbound route that carries each fundable asset. */
function outboundRouteFor(asset: string): string {
  if (asset.includes("ORBAX")) return "its-stellar-sepolia-orbax-v1";
  if (asset.includes("ORBLZ")) return "oft-stellar-sepolia-orblz-v1";
  return "cctp-stellar-sepolia-usdc-v1";
}

type FundingPhase =
  | "IDLE"
  | "PREPARING"
  | "AWAITING_SIGNATURE"
  | "BROADCASTING"
  | "OBSERVING"
  | "FAILED"
  | "UNKNOWN";

interface PersistedFundingDraft {
  readonly preparationId: string;
  readonly treasuryId: string;
  readonly phase: FundingPhase;
  readonly expiresAt: string;
  readonly txHash?: string;
}

const STORAGE_KEY = "orbitra.r3.fundingDraft.v1";

function readDraft(treasuryId: string): PersistedFundingDraft | null {
  if (typeof window === "undefined") return null;
  try {
    const raw = window.sessionStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as PersistedFundingDraft;
    if (
      !parsed ||
      typeof parsed.preparationId !== "string" ||
      parsed.treasuryId !== treasuryId ||
      typeof parsed.expiresAt !== "string"
    ) {
      return null;
    }
    return parsed;
  } catch {
    return null;
  }
}

function saveDraft(draft: PersistedFundingDraft | null): void {
  if (typeof window === "undefined") return;
  try {
    if (!draft) {
      window.sessionStorage.removeItem(STORAGE_KEY);
      return;
    }
    // Never persist signedTxXdr or secret values (AUD-008).
    window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(draft));
  } catch {
    /* ignore storage quota failures */
  }
}

function isCanonicalPositiveInteger(raw: string): boolean {
  return /^[1-9][0-9]*$/.test(raw.trim());
}

export function R3FundingWizard() {
  const { state, getSessionClient, walletController, refreshWorkspace } = useTreasury();
  const assetIds = useAssetIds();
  const [assetKey, setAssetKey] = useState<AssetKey>("usdcStellar");
  const asset = assetIds[assetKey];
  const [amount, setAmount] = useState<string>("10000000");
  const [signer, setSigner] = useState<string>("");
  const [phase, setPhase] = useState<FundingPhase>("IDLE");
  const [draft, setDraft] = useState<PersistedFundingDraft | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const activeTreasury = state.treasuries.find((t) => t.id === state.activeTreasuryId) ?? null;
  const activeTreasuryId = activeTreasury?.id ?? "";
  const isAdmin = state.role === "ADMIN";
  const isTestnet = state.mode === "TESTNET";

  useEffect(() => {
    if (!walletController) return;
    const snap = walletController.getSnapshot();
    if (!signer && snap.activeScope?.ecosystem === "stellar") {
      setSigner(snap.activeScope.address);
    }
  }, [signer, walletController]);

  useEffect(() => {
    if (!activeTreasuryId) {
      setDraft(null);
      setPhase("IDLE");
      return;
    }
    const existing = readDraft(activeTreasuryId);
    if (existing) {
      setDraft(existing);
      setPhase(
        existing.phase === "BROADCASTING" || existing.phase === "UNKNOWN"
          ? "UNKNOWN"
          : existing.phase === "OBSERVING"
          ? "OBSERVING"
          : "IDLE"
      );
    } else {
      setDraft(null);
      setPhase("IDLE");
    }
  }, [activeTreasuryId]);

  async function recheckStatus() {
    if (!draft) return;
    try {
      const client = getSessionClient();
      if (!client) {
        setMessage("Sign in to re-check preparation status.");
        return;
      }
      const detail = await client.getPreparation(draft.preparationId);
      const next: PersistedFundingDraft = {
        ...draft,
        txHash: detail.txHash ?? draft.txHash,
        phase:
          detail.status === "FINALIZED"
            ? "OBSERVING"
            : detail.status === "SUBMISSION_UNKNOWN" || detail.status === "LEASED"
            ? "UNKNOWN"
            : detail.status === "FAILED_SOURCE" || detail.status === "EXPIRED"
            ? "FAILED"
            : "OBSERVING",
      };
      setDraft(next);
      saveDraft(next);
      setPhase(next.phase);
      setMessage(
        detail.status === "FINALIZED"
          ? "Funding approval finalized on Stellar. Approval does not credit balance; deposit tokens separately and wait for observation."
          : detail.status === "SUBMISSION_UNKNOWN"
          ? "Status unconfirmed - do not send again. Checking the original transaction."
          : `Preparation status: ${detail.status}`
      );
      await refreshWorkspace();
    } catch (err) {
      setMessage(err instanceof Error ? err.message : "Could not refresh preparation status.");
    }
  }

  async function handleSubmit(ev: FormEvent) {
    ev.preventDefault();
    if (!activeTreasuryId || !isAdmin) {
      setMessage("Select an active treasury with ADMIN role.");
      return;
    }
    if (!isCanonicalPositiveInteger(amount)) {
      setMessage("Enter a positive integer atomic amount.");
      return;
    }
    const effectiveSigner = signer.trim();
    if (!effectiveSigner.startsWith("G") || effectiveSigner.length !== 56) {
      setMessage("Connect or enter a valid Stellar G... signer address.");
      return;
    }
    if (draft && (phase === "UNKNOWN" || phase === "BROADCASTING")) {
      setMessage("Previous submission status is unconfirmed. Re-check status instead of sending again.");
      return;
    }

    const routeId = outboundRouteFor(asset);
    const catalog = state.routesCatalog;
    if (catalog && catalog.length > 0) {
      const gate = checkRouteRequest({
        route: routeId,
        asset,
        action: "TRANSFER",
        cap: catalog.find((c) => c.route === routeId),
        nowMs: Date.now(),
      });
      if (!gate.allowed) {
        setMessage(`${gate.reason} ${gate.nextStep}`);
        return;
      }
    }

    let stage: FundingPhase = "PREPARING";
    setPhase(stage);
    setMessage(null);
    try {
      const client = getSessionClient();
      if (!client) {
        setPhase("FAILED");
        setMessage("Sign in with an ADMIN session before preparing funding approval.");
        return;
      }
      const prepared = await client.prepareFunding(activeTreasuryId, {
        network: "stellar:testnet",
        asset,
        amount: amount.trim(),
        signer: effectiveSigner,
      });
      const nextDraft: PersistedFundingDraft = {
        preparationId: prepared.id,
        treasuryId: activeTreasuryId,
        phase: "AWAITING_SIGNATURE",
        expiresAt: prepared.expiresAt,
      };
      setDraft(nextDraft);
      saveDraft(nextDraft);

      if (!isTestnet) {
        stage = "OBSERVING";
        setPhase(stage);
        setMessage("LOCAL simulation prepared funding approval. No blockchain transaction broadcast; balance unchanged.");
        return;
      }

      stage = "AWAITING_SIGNATURE";
      setPhase(stage);
      if (!walletController) {
        throw new Error("Connect a Stellar browser wallet before signing.");
      }
      verifyPrepared(prepared, {
        network: "stellar:testnet",
        signer: effectiveSigner,
        digest: prepared.digest,
      });
      const { signedTxXdr } = await walletController.signStellarXdr(
        prepared.unsigned,
        STELLAR_TESTNET_PASSPHRASE
      );

      stage = "BROADCASTING";
      const broadcasting: PersistedFundingDraft = { ...nextDraft, phase: "BROADCASTING" };
      setDraft(broadcasting);
      saveDraft(broadcasting);
      setPhase(stage);

      const res = await client.broadcastPreparation(prepared.id, {
        signedTxXdr,
        network: "stellar:testnet",
      });
      stage = "OBSERVING";
      const resolved = await resolveBroadcastOutcome(client, prepared.id, res, {
        onProgress: (msg) => {
          const obsDraft: PersistedFundingDraft = {
            ...broadcasting,
            phase: "OBSERVING",
            txHash: res.result.txHash,
          };
          setDraft(obsDraft);
          saveDraft(obsDraft);
          setPhase("OBSERVING");
          setMessage(msg);
        },
      });
      const finalDetail = await client.getPreparation(prepared.id).catch(() => null);
      const obs: PersistedFundingDraft = {
        ...broadcasting,
        phase: "OBSERVING",
        txHash: resolved.txHash,
      };
      setDraft(obs);
      saveDraft(obs);
      setPhase(stage);
      setMessage(
        finalDetail?.status === "FINALIZED"
          ? "Funding approval finalized on Stellar. Approval does not credit balance; deposit tokens separately and wait for observation."
          : "Submitted to Stellar - awaiting finality observation. Approval authorizes funding and does not credit balance."
      );
      await refreshWorkspace();
    } catch (err) {
      const code = (err as { code?: string })?.code ?? "";
      const isUnknown = code === "SUBMISSION_UNKNOWN" || stage === "BROADCASTING";
      if (isUnknown) {
        setDraft((prev) => {
          if (!prev) return prev;
          const unk: PersistedFundingDraft = { ...prev, phase: "UNKNOWN" };
          saveDraft(unk);
          return unk;
        });
        setPhase("UNKNOWN");
        setMessage("Status unconfirmed - do not send again. Re-check the original preparation.");
      } else {
        setDraft((prev) => {
          if (!prev) return prev;
          const failed: PersistedFundingDraft = { ...prev, phase: "FAILED" };
          saveDraft(failed);
          return failed;
        });
        setPhase("FAILED");
        setMessage(
          code === "USER_REJECTED"
            ? "Signature cancelled in wallet. No transaction was sent."
            : err instanceof Error
            ? err.message
            : "Funding preparation failed."
        );
      }
    }
  }

  function clearDismissedDraft() {
    if (phase === "UNKNOWN" || phase === "BROADCASTING") return;
    setDraft(null);
    saveDraft(null);
    setPhase("IDLE");
    setMessage(null);
  }

  const busy = phase === "PREPARING" || phase === "AWAITING_SIGNATURE" || phase === "BROADCASTING";
  const lockedByUnknown = phase === "UNKNOWN";

  return (
    <section className="orb-panel" aria-labelledby="tr-funding-h">
      <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
        <h2 id="tr-funding-h">Funding approval</h2>
        <span className="orb-chip orb-chip-warning">Approval != balance credit</span>
      </div>
      <p className="orb-muted">
        Authorizes <code className="orb-mono">TreasuryPolicy::approve_funding</code> for the selected treasury. Depositing tokens and observing settled balance happen separately.
      </p>

      {!activeTreasury ? (
        <p className="orb-muted">Select an active treasury before preparing funding approval.</p>
      ) : (
        <div className="orb-stack-12">
          <div className="orb-notice">
            <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
              <strong>Destination treasury: {activeTreasury.name}</strong>
              <span className="orb-chip orb-chip-accent">{activeTreasury.paused ? "PAUSED" : "ACTIVE"}</span>
            </div>
            <p className="orb-mono orb-muted" style={{ overflowWrap: "anywhere", marginTop: "4px" }}>
              Contract: {activeTreasury.contract}
            </p>
            <ol className="orb-muted" style={{ marginTop: "8px", paddingLeft: "18px" }}>
              <li>
                <strong>Step 1 - Approve funding:</strong> authorize{" "}
                <code className="orb-mono">TreasuryPolicy::approve_funding</code> below. Approval does not move tokens or credit balance.
              </li>
              <li>
                <strong>Step 2 - Deposit tokens or bridge inbound:</strong> send Stellar Testnet tokens to the treasury contract above or use{" "}
                <Link href="/app/transfers/new">New transfer</Link> for Sepolia-&gt;Stellar CCTP inbound funding. Inbound{" "}
                <code className="orb-mono">cctp-sepolia-stellar-usdc-v1</code> checks live Sepolia USDC allowance first and prepares an ERC-20{" "}
                <code className="orb-mono">approve(SEPOLIA_MESSENGER, gross)</code> transaction (6 decimals) before{" "}
                <code className="orb-mono">depositForBurnWithHook</code> whenever allowance is below gross. Available balance updates only after independent observation.
              </li>
            </ol>
          </div>
          <form onSubmit={handleSubmit} className="orb-stack-12">
            <div className="orb-field">
              <label htmlFor="fund-asset" className="orb-label">Canonical asset</label>
              <select
                id="fund-asset"
                className="orb-select"
                value={assetKey}
                onChange={(e) => setAssetKey(e.target.value as AssetKey)}
                disabled={busy || lockedByUnknown}
              >
                <option value="usdcStellar">Stellar Testnet USDC (7 decimals)</option>
                <option value="orblz">Stellar Testnet ORBLZ (7 decimals)</option>
                <option value="orbax">Stellar Testnet ORBAX (6 decimals)</option>
              </select>
              {!asset ? <p className="orb-muted" role="status">{UNCONFIRMED_ASSET_TEXT}</p> : null}
            </div>
            <div className="orb-field">
              <label htmlFor="fund-amount" className="orb-label">Atomic integer amount</label>
              <input
                id="fund-amount"
                className="orb-input orb-mono"
                value={amount}
                onChange={(e) => setAmount(e.target.value)}
                inputMode="numeric"
                disabled={busy || lockedByUnknown}
              />
            </div>
            <div className="orb-field">
              <label htmlFor="fund-signer" className="orb-label">Admin Stellar signer (G...)</label>
              <input
                id="fund-signer"
                className="orb-input orb-mono"
                value={signer}
                onChange={(e) => setSigner(e.target.value)}
                placeholder="G..."
                disabled={busy || lockedByUnknown}
              />
            </div>
            <div className="orb-row-wrap">
              <button
                type="submit"
                className="orb-btn orb-btn-primary"
                disabled={!isAdmin || busy || lockedByUnknown || !asset}
                aria-disabled={!isAdmin || busy || lockedByUnknown || !asset}
              >
                {busy ? `Working (${phase})...` : "Prepare funding approval"}
              </button>
              {draft ? (
                <button type="button" className="orb-btn orb-btn-secondary" onClick={recheckStatus}>
                  Re-check status
                </button>
              ) : null}
              {draft && !lockedByUnknown && !busy ? (
                <button type="button" className="orb-btn orb-btn-secondary" onClick={clearDismissedDraft}>
                  Dismiss
                </button>
              ) : null}
            </div>
          </form>
        </div>
      )}

      {draft ? (
        <p className="orb-muted orb-mono" style={{ overflowWrap: "anywhere" }}>
          prep={draft.preparationId} · phase={phase}
          {draft.txHash ? ` · tx=${draft.txHash}` : ""}
        </p>
      ) : null}
      {message ? (
        <div
          className={lockedByUnknown ? "orb-alert orb-alert-warning" : "orb-alert"}
          role="status"
        >
          {message}
        </div>
      ) : null}
    </section>
  );
}
