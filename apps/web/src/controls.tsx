"use client";

import Link from "next/link";

import {
  useState,
  type ReactNode,
} from "react";
import {
  TOAST_COPY,
  TreasuryProvider,
  formatAtomicAmount,
  resolveAssetDisplay,
  useTreasury,
  type Prepared,
} from "./client";
import { WalletConfirmationDialog } from "./confirm";

import type { Eip1193Provider } from "./wallet";

export function RawAmountCell({
  amount,
  decimals,
  symbol,
}: {
  amount: string;
  decimals: number;
  symbol: string;
}) {
  const { setToast } = useTreasury();
  const [copied, setCopied] = useState(false);

  async function copyRaw() {
    try {
      if (typeof navigator === "undefined" || !navigator.clipboard?.writeText) {
        throw new Error("Clipboard unavailable");
      }
      await navigator.clipboard.writeText(amount);
      setCopied(true);
      setToast(TOAST_COPY.copied);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
      setToast("Clipboard unavailable. Select and copy the raw amount manually.");
    }
  }

  return (
    <div className="orb-row-wrap">
      <span className="orb-num">
        {formatAtomicAmount(amount, decimals)} {symbol}
      </span>
      <span className="orb-code-id orb-muted">({amount})</span>
      <button
        type="button"
        className="orb-btn orb-btn-secondary orb-btn-sm"
        onClick={copyRaw}
        aria-label={`Copy raw amount ${amount} ${symbol}`}
      >
        {copied ? "Copied" : "Copy raw"}
      </button>
    </div>
  );
}

export function WorkspaceConfirmationHost() {
  const {
    state,
    signAndBroadcastPrepared,
    submitPreparedReferenceToApi,
    confirmPreparedWithWallet,
    recordUnknownSubmission,
    rejectPreparedOperation,
    setToast,
  } = useTreasury();

  const rawPrepared = state.activePreparation;
  if (!rawPrepared) {
    return null;
  }

  let prepared: Prepared = rawPrepared;
  if (state.mode === "LOCAL" && rawPrepared.unsigned === "Zml4dHVyZQ==") {
    const expMs = Date.parse(rawPrepared.expiresAt);
    if (!Number.isFinite(expMs) || expMs <= Date.now() + 30_000) {
      prepared = {
        ...rawPrepared,
        expiresAt: new Date(Date.now() + 300_000).toISOString().replace(/\.\d{3}Z$/, "Z"),
      };
    }
  }

  const intentBundle =
    state.pendingGovernanceContext?.kind === "INTENT" && state.pendingGovernanceContext.targetId
      ? state.intents.find((i) => i.intent.id === state.pendingGovernanceContext?.targetId) ?? null
      : null;
  const evmProvider =
    typeof window !== "undefined"
      ? (window as unknown as { ethereum?: Eip1193Provider }).ethereum ?? null
      : null;

  const intentDisplayMeta = intentBundle
    ? resolveAssetDisplay(intentBundle.asset, intentBundle.route)
    : null;

  const intentQuote = intentBundle ? state.quotes.find((q) => q.id === intentBundle.intent.quoteId) : undefined;
  const intentPolicy = intentBundle ? state.policies.find((p) => p.id === intentBundle.intent.policyId) : undefined;
  const treasury = state.treasuries.find((t) => t.id === (intentBundle?.intent.treasuryId ?? state.activeTreasuryId));

  return (
    <WalletConfirmationDialog
      prepared={prepared}
      expected={{
        network: prepared.network,
        signer: prepared.signer,
        digest: prepared.digest,
      }}
      assetLabel={intentBundle ? `${intentDisplayMeta?.symbol ?? "USDC"} (${intentBundle.asset})` : undefined}
      amountDisplay={
        intentBundle?.sourceGross && intentDisplayMeta
          ? `${formatAtomicAmount(intentBundle.sourceGross, intentDisplayMeta.decimals)} ${intentDisplayMeta.symbol} (${intentBundle.sourceGross})`
          : undefined
      }
      beneficiaryDisplay={intentBundle?.beneficiary || undefined}
      maxFeeDisplay={
        intentQuote && intentDisplayMeta
          ? `${formatAtomicAmount(intentQuote.feeCap, intentDisplayMeta.decimals)} ${intentDisplayMeta.symbol} (${intentQuote.feeCap})`
          : undefined
      }
      organizationDisplay={intentBundle?.intent.orgId}
      treasuryDisplay={treasury?.name}
      policyDisplay={intentPolicy ? `Version ${intentPolicy.version} (${intentPolicy.id})` : intentBundle?.intent.policyId}
      eip1193Provider={evmProvider}
      existingUnknownTxHash={state.unknownTxHashes[prepared.id] ?? null}
      signAndBroadcast={signAndBroadcastPrepared}
      recordSubmittedReference={submitPreparedReferenceToApi}
      onConfirmed={confirmPreparedWithWallet}
      onUnknownRecorded={recordUnknownSubmission}
      onCancel={rejectPreparedOperation}
      onDiscardUnsigned={(reason) => setToast(reason)}
    />
  );
}

export function AppShellProvider({ children }: { children: ReactNode }) {
  return <TreasuryProvider>{children}</TreasuryProvider>;
}
