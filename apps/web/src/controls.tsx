"use client";

import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode } from "react";
import {
  EMPTY_STATE_COPY,
  FIXTURE_IDS,
  SCREEN_STATES,
  TOAST_COPY,
  TreasuryProvider,
  buildReportSnapshot,
  formatAtomicAmount,
  hasSeventhDigitDust,
  isPositiveCanonicalAmount,
  readLastOrgId,
  resolveAssetDisplay,
  sanitizeReturnPath,
  useTreasury,
  type Action,
  type ActionGuardResult,
  type Balance,
  type Decision,
  type NetworkId,
  type Prepared,
  type Quote,
  type Role,
  type RouteId,
  type ScreenStateKey,
} from "./client";
import { WalletConfirmationDialog } from "./confirm";
import { WalletPickerPanel } from "./components/wallet-panel";
import { R3OnboardingAccessPanel, R3OrgSettingsPanel } from "./components/r3-org-panels";
import { R3FundingWizard } from "./components/r3-funding-wizard";
import type { Eip1193Provider } from "./wallet";
import { EvidenceTimeline, StatusChip, WorkspaceFeedbackBanner, statusToneForIntent } from "./timeline";

const APP_NAV_ITEMS: readonly { label: string; href: string }[] = [
  { label: "Overview", href: "/app" },
  { label: "Onboarding", href: "/app/onboarding" },
  { label: "Treasuries", href: "/app/treasuries" },
  { label: "Accounts", href: "/app/accounts" },
  { label: "Policies", href: "/app/policies" },
  { label: "Agents", href: "/app/agents" },
  { label: "Transfers", href: "/app/transfers" },
  { label: "Approvals", href: "/app/approvals" },
  { label: "Recovery", href: "/app/recovery" },
  { label: "Ledger", href: "/app/ledger" },
  { label: "Audit", href: "/app/audit" },
  { label: "Settings", href: "/app/settings" },
];

const ORBAX_STELLAR_ASSET =
  "stellar:testnet/credit/ORBAX:CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4";

export interface AssetMeta {
  readonly assetId: string;
  readonly symbol: string;
  readonly decimals: number;
}

const CANONICAL_ASSET_REGISTRY: ReadonlyMap<string, AssetMeta> = new Map<string, AssetMeta>([
  [
    FIXTURE_IDS.usdcStellarAsset,
    { assetId: FIXTURE_IDS.usdcStellarAsset, symbol: "USDC", decimals: 7 },
  ],
  [
    FIXTURE_IDS.usdcSepoliaAsset,
    { assetId: FIXTURE_IDS.usdcSepoliaAsset, symbol: "USDC", decimals: 6 },
  ],
  [
    FIXTURE_IDS.orblzAsset,
    { assetId: FIXTURE_IDS.orblzAsset, symbol: "ORBLZ", decimals: 7 },
  ],
  [
    "eip155:11155111/erc20/0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342",
    { assetId: "eip155:11155111/erc20/0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342", symbol: "ORBLZ", decimals: 6 },
  ],
  [
    ORBAX_STELLAR_ASSET,
    { assetId: ORBAX_STELLAR_ASSET, symbol: "ORBAX", decimals: 6 },
  ],
  [
    "eip155:11155111/erc20/0xd1b6312217c8ce503be60a067a3b70a663941d8a",
    { assetId: "eip155:11155111/erc20/0xd1b6312217c8ce503be60a067a3b70a663941d8a", symbol: "ORBAX", decimals: 6 },
  ],
]);

// Strict exact-key lookup only (AUD-007). Zero substring guesses and zero ASSET/0 fallback.
function resolveAssetMeta(assetId: string): AssetMeta | null {
  const entry = CANONICAL_ASSET_REGISTRY.get(assetId) ?? null;
  if (!entry || !entry.symbol.trim() || !Number.isInteger(entry.decimals) || entry.decimals < 0) {
    return null;
  }
  return entry;
}

function routeHasSevenToSixPrecisionLoss(route: RouteId): boolean {
  return route === "cctp-stellar-sepolia-usdc-v1" || route === "oft-stellar-sepolia-orblz-v1";
}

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

export function GuardedActionNotice({ guardResult }: { guardResult: ActionGuardResult }) {
  if (guardResult.allowed) {
    return null;
  }
  return (
    <div className="orb-alert orb-alert-warning" role="status">
      <strong>{guardResult.reason}</strong>
      <p className="orb-muted">{guardResult.nextStep}</p>
    </div>
  );
}

export function AssetBalanceChart({ balances }: { balances: readonly Balance[] }) {
  if (balances.length === 0) {
    return <p className="orb-muted">{SCREEN_STATES.empty}</p>;
  }

  return (
    <div className="orb-stack-24">
      {balances.map((item) => {
        const meta = resolveAssetMeta(item.observation.asset);
        const symbol = meta?.symbol ?? "UNKNOWN";
        const fmt = (raw: string) =>
          meta ? `${formatAtomicAmount(raw, meta.decimals)} ${meta.symbol}` : `${raw} (unknown precision)`;
        const avail = BigInt(item.available);
        const held = BigInt(item.held);
        const inFlight = BigInt(item.inFlight);
        const total = avail + held + inFlight;
        const pct = (val: bigint) =>
          val <= 0n || total <= 0n ? 0 : Math.max(2, Number((val * 100n) / total));

        return (
          <div key={item.observation.id} className="orb-stack-12">
            <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
              <span className="orb-code-id">{item.observation.asset}</span>
              <span className="orb-muted orb-num">Observed {item.observation.observedAt}</span>
            </div>
            <div className="orb-stack-8" role="img" aria-label={`${symbol} asset balance distribution`}>
              <div className="orb-stack-8">
                <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
                  <span>Available</span>
                  <span className="orb-num">{fmt(item.available)}</span>
                </div>
                <div className="orb-ledger-track">
                  <div
                    className="orb-ledger-bar-fill"
                    style={{ width: `${pct(avail)}%`, background: "var(--orb-accent)" }}
                  />
                </div>
              </div>
              <div className="orb-stack-8">
                <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
                  <span>Held</span>
                  <span className="orb-num">{fmt(item.held)}</span>
                </div>
                <div className="orb-ledger-track">
                  <div
                    className="orb-ledger-bar-fill"
                    style={{
                      width: `${pct(held)}%`,
                      background: "repeating-linear-gradient(45deg, var(--orb-warning), var(--orb-warning) 6px, transparent 6px, transparent 10px)",
                    }}
                  />
                </div>
              </div>
              <div className="orb-stack-8">
                <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
                  <span>In flight</span>
                  <span className="orb-num">{fmt(item.inFlight)}</span>
                </div>
                <div className="orb-ledger-track">
                  <div
                    className="orb-ledger-bar-fill"
                    style={{
                      width: `${pct(inFlight)}%`,
                      background: "repeating-linear-gradient(90deg, var(--orb-unknown), var(--orb-unknown) 4px, transparent 4px, transparent 8px)",
                    }}
                  />
                </div>
              </div>
            </div>
          </div>
        );
      })}
    </div>
  );
}

export function WalletReviewModal() {
  const { state, signPreparedOperation, rejectPreparedOperation } = useTreasury();
  const prep = state.activePreparation;
  const headingRef = useRef<HTMLHeadingElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (prep) {
      previousFocusRef.current = document.activeElement as HTMLElement | null;
      headingRef.current?.focus();
    } else if (previousFocusRef.current) {
      previousFocusRef.current.focus();
      previousFocusRef.current = null;
    }
  }, [prep]);

  useEffect(() => {
    if (!prep) {
      return;
    }
    function handleKey(event: KeyboardEvent) {
      if (event.key === "Escape") {
        rejectPreparedOperation();
      }
    }
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [prep, rejectPreparedOperation]);

  if (!prep) {
    return null;
  }

  const isReclaim = prep.phase === "RECLAIM";
  const isPause = prep.phase === "PAUSE";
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

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="wallet-review-title"
      className="orb-modal-backdrop"
    >
      <div className="orb-panel orb-modal-sheet">
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 id="wallet-review-title" ref={headingRef} tabIndex={-1}>
            Wallet confirmation review
          </h2>
          <StatusChip label={prep.phase} tone="warning" />
        </div>
        <p>{promptText}</p>
        <dl className="orb-stack-8">
          <div>
            <dt className="orb-label">Network</dt>
            <dd className="orb-code-id" style={{ margin: 0 }}>{prep.network}</dd>
          </div>
          <div>
            <dt className="orb-label">Signer</dt>
            <dd className="orb-code-id" style={{ margin: 0 }}>{prep.signer}</dd>
          </div>
          <div>
            <dt className="orb-label">Digest</dt>
            <dd className="orb-code-id" style={{ margin: 0 }}>{prep.digest}</dd>
          </div>
          <div>
            <dt className="orb-label">Expires at</dt>
            <dd className="orb-num" style={{ margin: 0 }}>{prep.expiresAt}</dd>
          </div>
        </dl>
        <div className="orb-row-wrap">
          <button type="button" className="orb-btn orb-btn-primary" onClick={signPreparedOperation}>
            {confirmLabel}
          </button>
          <button type="button" className="orb-btn orb-btn-secondary" onClick={rejectPreparedOperation}>
            {cancelLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

export function WorkspaceFrame({
  title,
  description,
  requireMembership = true,
  children,
}: {
  title: string;
  description: string;
  requireMembership?: boolean;
  children: ReactNode;
}) {
  const pathname = usePathname() || "/app";
  const {
    state,
    activeTreasury,
    setRole,
    setWalletConnected,
    setActiveNetwork,
    setSimulatedState,
    switchTreasury,
    refreshObservations,
    clearToast,
    resetFixtures,
  } = useTreasury();

  const roleSelectId = useId();
  const netSelectId = useId();
  const simSelectId = useId();
  const treasurySelectId = useId();

  const membershipValid =
    state.walletConnected &&
    state.sessionAuthenticated &&
    state.role !== "PUBLIC" &&
    state.simulatedState !== "disconnected";

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
            <div className="orb-row-wrap">
              <StatusChip label={`Mode: ${state.mode}`} tone="accent" />
              <StatusChip label={`Role: ${state.role}`} tone={state.role === "PUBLIC" ? "unknown" : "accent"} />
              <StatusChip
                label={state.walletConnected ? `Wallet: ${state.activeNetwork}` : "Wallet disconnected"}
                tone={state.walletConnected ? "success" : "error"}
              />
              {activeTreasury?.paused ? <StatusChip label="Transfers paused" tone="warning" /> : null}
            </div>
            {state.lastObservedAt ? (
              <span className="orb-muted orb-num">Last observed: {state.lastObservedAt}</span>
            ) : null}
          </div>
          <h1>{title}</h1>
          <p className="orb-lead">{description}</p>
          <div
            className={state.mode === "TESTNET" ? "orb-alert" : "orb-alert orb-alert-warning"}
            role="status"
          >
            <strong>
              {state.mode === "TESTNET" ? "Live testnet workspace" : "Local fixture workspace"}
            </strong>
            <p className="orb-muted">
              {state.mode === "TESTNET"
                ? "Running in ORBITRA_MODE=TESTNET against /api/v1 on Stellar Testnet and Ethereum Sepolia (Circle CCTP V2, LayerZero OFT V2, and Axelar ITS active)."
                : "Running deterministic fixtures in ORBITRA_MODE=LOCAL. No live testnet funds move and no published testnet proof exists yet."}
            </p>
          </div>
        </header>

        {state.mode === "LOCAL" ? (
          <section className="orb-panel orb-span-full" aria-label="Workspace session and state controls">
          <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
            <div className="orb-row-wrap">
              <div className="orb-field">
                <label htmlFor={roleSelectId} className="orb-label">Actor role</label>
                <select
                  id={roleSelectId}
                  className="orb-select"
                  value={state.role}
                  onChange={(e) => setRole(e.target.value as Role)}
                >
                  <option value="ADMIN">ADMIN</option>
                  <option value="OPERATOR">OPERATOR</option>
                  <option value="AUDITOR">AUDITOR</option>
                  <option value="DEVELOPER">DEVELOPER</option>
                  <option value="AGENT">AGENT</option>
                  <option value="PUBLIC">PUBLIC</option>
                </select>
              </div>

              <div className="orb-field">
                <label htmlFor={netSelectId} className="orb-label">Wallet network</label>
                <select
                  id={netSelectId}
                  className="orb-select"
                  value={state.activeNetwork}
                  onChange={(e) => setActiveNetwork(e.target.value as NetworkId)}
                >
                  <option value="stellar:testnet">stellar:testnet</option>
                  <option value="eip155:11155111">eip155:11155111</option>
                </select>
              </div>

              <div className="orb-field">
                <label htmlFor={treasurySelectId} className="orb-label">Active treasury</label>
                <select
                  id={treasurySelectId}
                  className="orb-select"
                  value={state.activeTreasuryId}
                  onChange={(e) => switchTreasury(e.target.value)}
                >
                  {state.treasuries.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.name} ({t.paused ? "Paused" : "Active"})
                    </option>
                  ))}
                </select>
              </div>

              <div className="orb-field">
                <label htmlFor={simSelectId} className="orb-label">Screen state</label>
                <select
                  id={simSelectId}
                  className="orb-select"
                  value={state.simulatedState}
                  onChange={(e) => setSimulatedState(e.target.value as "normal" | ScreenStateKey)}
                >
                  <option value="normal">normal (fixture data)</option>
                  <option value="loading">loading</option>
                  <option value="empty">empty</option>
                  <option value="error">error</option>
                  <option value="stale">stale</option>
                  <option value="partial">partial</option>
                  <option value="forbidden">forbidden</option>
                  <option value="disconnected">disconnected</option>
                  <option value="network">network</option>
                  <option value="unknown">unknown</option>
                  <option value="rejected">rejected</option>
                  <option value="expired">expired</option>
                </select>
              </div>
            </div>

            <div className="orb-row-wrap">
              <button
                type="button"
                className="orb-btn orb-btn-secondary orb-btn-sm"
                onClick={() => setWalletConnected(!state.walletConnected)}
              >
                {state.walletConnected ? "Disconnect wallet" : "Connect wallet"}
              </button>
              <button
                type="button"
                className="orb-btn orb-btn-secondary orb-btn-sm"
                onClick={refreshObservations}
              >
                Refresh observations
              </button>
              <button
                type="button"
                className="orb-btn orb-btn-secondary orb-btn-sm"
                onClick={resetFixtures}
              >
                Reset fixtures
              </button>
            </div>
          </div>
        </section>
        ) : (
          <section className="orb-panel orb-span-full" aria-label="Testnet session status">
            <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
              <div className="orb-row-wrap">
                <span className="orb-chip orb-chip-accent">TESTNET</span>
                <span className="orb-muted">
                  {state.sessionAuthenticated
                    ? `Signed in as ${state.activeAddress} (${state.role})`
                    : "Sign in with Varial (formerly Freighter) or MetaMask to access live treasury state."}
                </span>
              </div>
              {state.sessionAuthenticated ? (
                <button
                  type="button"
                  className="orb-btn orb-btn-secondary orb-btn-sm"
                  onClick={refreshObservations}
                >
                  Refresh observations
                </button>
              ) : null}
            </div>
          </section>
        )}

        {state.toast ? (
          <div className="orb-alert orb-span-full" role="status" aria-live="polite">
            <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
              <span>{state.toast}</span>
              <button type="button" className="orb-btn orb-btn-secondary orb-btn-sm" onClick={clearToast}>
                Dismiss
              </button>
            </div>
          </div>
        ) : null}

        {state.simulatedState !== "normal" ? (
          <div className="orb-span-full">
            <WorkspaceFeedbackBanner
              stateKey={state.simulatedState}
              nextStep={
                state.simulatedState === "stale"
                  ? "Use Refresh observations before preparing or signing."
                  : state.simulatedState === "unknown"
                  ? "Inspect original hash in Transfers; do not resend."
                  : undefined
              }
            />
          </div>
        ) : null}

        <div className="orb-rail-nav">
          <nav className="orb-docs-sidebar" aria-label="Workspace navigation">
            <h2 className="orb-docs-section-title">Treasury workspace</h2>
            <ul className="orb-docs-nav-list">
              {APP_NAV_ITEMS.map((item) => {
                const active =
                  item.href === "/app"
                    ? pathname === "/app"
                    : pathname === item.href || pathname.startsWith(`${item.href}/`);
                return (
                  <li key={item.href}>
                    <Link
                      href={item.href}
                      className="orb-docs-nav-link"
                      aria-current={active ? "page" : undefined}
                    >
                      {item.label}
                    </Link>
                  </li>
                );
              })}
            </ul>
          </nav>
        </div>

        <div className="orb-docs-main">
          {requireMembership && !membershipValid ? (
            <section className="orb-panel" aria-labelledby="membership-gate-h">
              <h2 id="membership-gate-h">Session authentication required</h2>
              <WorkspaceFeedbackBanner
                stateKey={state.role === "PUBLIC" && state.walletConnected ? "forbidden" : "disconnected"}
                nextStep="Open Onboarding to authenticate your wallet and confirm active treasury membership before viewing private records."
              />
              <div className="orb-row-wrap">
                <Link
                  href={`/app/onboarding?returnTo=${encodeURIComponent(sanitizeReturnPath(pathname))}`}
                  className="orb-btn orb-btn-primary"
                >
                  Open onboarding
                </Link>
              </div>
            </section>
          ) : state.simulatedState === "loading" ? (
            <section className="orb-panel orb-stack-12" role="status" aria-busy="true" aria-label="Loading records">
              <p className="orb-muted">{SCREEN_STATES.loading}</p>
              <div className="orb-skeleton-line" style={{ width: "62%" }} />
              <div className="orb-skeleton-line" style={{ width: "100%" }} />
              <div className="orb-skeleton-line" style={{ width: "84%" }} />
            </section>
          ) : state.simulatedState === "error" ? (
            <section className="orb-panel">
              <WorkspaceFeedbackBanner
                stateKey="error"
                nextStep="Retry loading or check /status for service health."
              />
              <div>
                <button type="button" className="orb-btn orb-btn-secondary" onClick={() => setSimulatedState("normal")}>
                  Try again
                </button>
              </div>
            </section>
          ) : (
            children
          )}
        </div>
      </div>

      <WorkspaceConfirmationHost />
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

export function AppOverviewView() {
  const { state, activeTreasury } = useTreasury();
  const treasuryBalances = state.balances.filter((b) => b.observation.treasuryId === state.activeTreasuryId);
  const treasuryIntents = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const awaitingApprovals = treasuryIntents.filter((i) => i.intent.status === "AWAITING_APPROVAL");
  const exceptions = treasuryIntents.filter((i) =>
    ["RECOVERABLE", "SUBMISSION_UNKNOWN", "DELAYED", "RECONCILIATION_REQUIRED", "ACTION_FAILED"].includes(
      i.intent.status
    )
  );
  const isEmpty = state.simulatedState === "empty";

  return (
    <WorkspaceFrame
      title="Treasury overview"
      description="Review available funds, commitments and exceptions by asset."
      requireMembership={false}
    >
      <div className="orb-row-wrap">
        <Link href="/app/onboarding" className="orb-btn orb-btn-secondary">
          Get started
        </Link>
        <Link href="/app/transfers/new" className="orb-btn orb-btn-primary">
          New transfer
        </Link>
      </div>

      <section className="orb-panel" aria-labelledby="ov-treasury-h">
        <h2 id="ov-treasury-h">Treasury</h2>
        <p>
          <strong>{activeTreasury?.name ?? "No treasury selected"}</strong> · Contract{" "}
          <span className="orb-code-id">{activeTreasury?.contract ?? "Unavailable"}</span>
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="ov-freshness-h">
        <h2 id="ov-freshness-h">Freshness</h2>
        <p className="orb-num">Last observed: {state.lastObservedAt}</p>
        {treasuryBalances.some((b) => b.stale) ? (
          <WorkspaceFeedbackBanner stateKey="stale" nextStep="Refresh observations before signing." />
        ) : (
          <StatusChip label="Fixture snapshot current" tone="success" />
        )}
      </section>

      <section className="orb-panel" aria-labelledby="ov-balances-h">
        <h2 id="ov-balances-h">Balances</h2>
        {isEmpty || treasuryBalances.length === 0 ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          <div className="orb-stack-24">
            <AssetBalanceChart balances={treasuryBalances} />
            <div className="orb-table-wrap" tabIndex={0} role="region" aria-label="Treasury balances table">
              <table className="orb-table">
                <thead>
                  <tr>
                    <th scope="col">Asset</th>
                    <th scope="col">Available</th>
                    <th scope="col">Held</th>
                    <th scope="col">In flight</th>
                    <th scope="col">Received</th>
                  </tr>
                </thead>
                <tbody>
                  {treasuryBalances.map((b) => {
                    const meta = resolveAssetMeta(b.observation.asset);
                    const destDecimals = meta ? (meta.symbol === "ORBAX" ? 6 : 6) : null;
                    return (
                      <tr key={b.observation.id}>
                        <td><span className="orb-code-id">{b.observation.asset}</span></td>
                        <td>
                          {meta ? (
                            <RawAmountCell amount={b.available} decimals={meta.decimals} symbol={meta.symbol} />
                          ) : (
                            <span className="orb-num orb-mono">{b.available} (unknown precision)</span>
                          )}
                        </td>
                        <td className="orb-num">
                          {meta ? `${formatAtomicAmount(b.held, meta.decimals)} ${meta.symbol}` : `${b.held} (unknown precision)`}
                        </td>
                        <td className="orb-num">
                          {meta ? `${formatAtomicAmount(b.inFlight, meta.decimals)} ${meta.symbol}` : `${b.inFlight} (unknown precision)`}
                        </td>
                        <td className="orb-num">
                          {meta && destDecimals !== null ? `${formatAtomicAmount(b.received, destDecimals)} ${meta.symbol}` : `${b.received} (unknown precision)`}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </div>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="ov-approvals-h">
        <h2 id="ov-approvals-h">Approvals</h2>
        {isEmpty || awaitingApprovals.length === 0 ? (
          <p className="orb-muted">{EMPTY_STATE_COPY.approvals}</p>
        ) : (
          <ul className="orb-stack-8">
            {awaitingApprovals.map((item) => (
              <li key={item.intent.id}>
                <Link href={`/app/transfers/${item.intent.id}`}>{item.intent.id}</Link> - {item.summary}
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="ov-exceptions-h">
        <h2 id="ov-exceptions-h">Exceptions</h2>
        {isEmpty || exceptions.length === 0 ? (
          <p className="orb-muted">{EMPTY_STATE_COPY.claims}</p>
        ) : (
          <ul className="orb-stack-8">
            {exceptions.map((item) => (
              <li key={item.intent.id}>
                <StatusChip label={item.intent.status} tone={statusToneForIntent(item.intent.status)} />{" "}
                <Link href={`/app/transfers/${item.intent.id}`}>{item.intent.id}</Link> - {item.summary}
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="ov-recent-h">
        <h2 id="ov-recent-h">Recent</h2>
        {isEmpty || treasuryIntents.length === 0 ? (
          <p className="orb-muted">{EMPTY_STATE_COPY.transfers}</p>
        ) : (
          <ul className="orb-stack-8">
            {treasuryIntents.slice(0, 5).map((item) => (
              <li key={item.intent.id}>
                <Link href={`/app/transfers/${item.intent.id}`}>{item.intent.id}</Link> - {item.intent.status}
              </li>
            ))}
          </ul>
        )}
      </section>
    </WorkspaceFrame>
  );
}

export function OnboardingView() {
  const router = useRouter();
  const [returnTo, setReturnTo] = useState("/app");
  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    setReturnTo(sanitizeReturnPath(params.get("returnTo")));
  }, []);
  const {
    state,
    guard,
    connectBrowserWallet,
    issueWalletChallenge,
    verifyWalletSession,
    createTreasuryDraft,
    linkAccountAddress,
  } = useTreasury();

  const [challengeIssued, setChallengeIssued] = useState(false);
  const [challengeId, setChallengeId] = useState<string | undefined>(undefined);
  const [challengePayload, setChallengePayload] = useState<string | undefined>(undefined);
  const isTestnet = state.mode === "TESTNET";
  const [walletAddr, setWalletAddr] = useState<string>(
    state.activeAddress || (isTestnet ? "" : FIXTURE_IDS.stellarAdmin)
  );
  const [loginOrgId, setLoginOrgId] = useState<string>(isTestnet ? "" : FIXTURE_IDS.orgId);
  useEffect(() => {
    const saved = readLastOrgId();
    if (saved) {
      setLoginOrgId(saved);
    }
  }, []);
  const [treasuryName, setTreasuryName] = useState("Operations Treasury");
  const [adminAddr, setAdminAddr] = useState<string>(isTestnet ? "" : FIXTURE_IDS.stellarAdmin);
  const [operatorAddr, setOperatorAddr] = useState<string>(
    isTestnet ? "" : FIXTURE_IDS.stellarOperator
  );
  const [bindAddr, setBindAddr] = useState<string>(
    isTestnet ? "" : FIXTURE_IDS.sepoliaBeneficiary
  );
  const [bindNet, setBindNet] = useState<NetworkId>("eip155:11155111");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const createGuard = guard("createTreasury", { expectedNetwork: "stellar:testnet" });
  const linkGuard = guard("linkAccount", { expectedNetwork: bindNet });

  return (
    <WorkspaceFrame
      title="Set up your treasury"
      description="Connect a testnet wallet and verify its permissions."
      requireMembership={false}
    >
      {feedback && !feedback.allowed ? <GuardedActionNotice guardResult={feedback} /> : null}

      <WalletPickerPanel
        onConnected={(addr, ecosystem) => {
          if (ecosystem === "stellar") {
            setWalletAddr(addr);
            setAdminAddr((prev) => (!prev || prev === FIXTURE_IDS.stellarAdmin ? addr : prev));
          } else {
            setBindNet("eip155:11155111");
            setBindAddr(addr);
          }
        }}
      />

      <R3OnboardingAccessPanel
        walletAddress={walletAddr}
        onWalletUpdated={(w) => setWalletAddr(w)}
        onOrgSelected={(orgId) => setLoginOrgId(orgId)}
      />

      <section className="orb-panel" aria-labelledby="onb-connect-h">
        <h2 id="onb-connect-h">Connect</h2>
        <div className="orb-field">
          <label htmlFor="onb-login-org-id" className="orb-label">Organization ID (for sign in)</label>
          <input
            id="onb-login-org-id"
            className="orb-input"
            autoComplete="off"
            value={loginOrgId}
            onChange={(e) => setLoginOrgId(e.target.value)}
          />
        </div>
        <div className="orb-field">
          <label htmlFor="onb-wallet-addr" className="orb-label">Stellar G account address</label>
          <input
            id="onb-wallet-addr"
            className="orb-input"
            value={walletAddr}
            onChange={(e) => setWalletAddr(e.target.value)}
          />
        </div>
        <div className="orb-row-wrap">
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            onClick={() => {
              void (async () => {
                const walletRes = await connectBrowserWallet("SEP10");
                if (!walletRes.allowed) {
                  setFeedback(walletRes);
                  return;
                }
                const targetAddr = walletRes.address ?? walletAddr;
                if (walletRes.address && walletRes.address !== walletAddr) {
                  setWalletAddr(walletRes.address);
                }
                const ch = await issueWalletChallenge(targetAddr, "SEP10", loginOrgId);
                setFeedback(ch.guard);
                if (ch.guard.allowed) {
                  setChallengeId(ch.challengeId);
                  setChallengePayload(ch.payload);
                  setChallengeIssued(true);
                }
              })();
            }}
          >
            Connect wallet
          </button>
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={!challengeIssued}
            onClick={() => {
              void (async () => {
                const res = await verifyWalletSession(
                  walletAddr,
                  "SEP10",
                  challengeId,
                  challengePayload
                );
                setFeedback(res);
                if (res.allowed && returnTo !== "/app") {
                  router.push(returnTo);
                }
              })();
            }}
          >
            Verify wallet
          </button>
        </div>
        {challengeIssued ? (
          <p className="orb-muted">SEP-10 single-use challenge issued (expires in 120s).</p>
        ) : (
          <p className="orb-muted">Request a SEP-10 challenge before verifying wallet proof.</p>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="onb-network-h">
        <h2 id="onb-network-h">Network</h2>
        <p>
          Active wallet network: <code className="orb-mono">{state.activeNetwork}</code> · Passphrase:{" "}
          <code className="orb-mono">Test SDF Network ; September 2015</code>
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="onb-create-h">
        <h2 id="onb-create-h">Create</h2>
        <GuardedActionNotice guardResult={createGuard} />
        <div className="orb-field">
          <label htmlFor="onb-treasury-name" className="orb-label">Treasury name</label>
          <input
            id="onb-treasury-name"
            className="orb-input"
            value={treasuryName}
            onChange={(e) => setTreasuryName(e.target.value)}
          />
        </div>
        <div className="orb-field">
          <label htmlFor="onb-admin-addr" className="orb-label">Admin StrKey</label>
          <input
            id="onb-admin-addr"
            className="orb-input"
            value={adminAddr}
            onChange={(e) => setAdminAddr(e.target.value)}
          />
        </div>
        <div className="orb-field">
          <label htmlFor="onb-operator-addr" className="orb-label">Operator StrKey</label>
          <input
            id="onb-operator-addr"
            className="orb-input"
            value={operatorAddr}
            onChange={(e) => setOperatorAddr(e.target.value)}
          />
        </div>
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={!createGuard.allowed}
            onClick={() => setFeedback(createTreasuryDraft(treasuryName, [adminAddr], [operatorAddr]))}
          >
            Create treasury
          </button>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="onb-bind-h">
        <h2 id="onb-bind-h">Bind</h2>
        <GuardedActionNotice guardResult={linkGuard} />
        <div className="orb-field">
          <label htmlFor="onb-bind-net" className="orb-label">Account network</label>
          <select
            id="onb-bind-net"
            className="orb-select"
            value={bindNet}
            onChange={(e) => setBindNet(e.target.value as NetworkId)}
          >
            <option value="stellar:testnet">stellar:testnet</option>
            <option value="eip155:11155111">eip155:11155111</option>
          </select>
        </div>
        <div className="orb-field">
          <label htmlFor="onb-bind-addr" className="orb-label">Account address</label>
          <input
            id="onb-bind-addr"
            className="orb-input"
            value={bindAddr}
            onChange={(e) => setBindAddr(e.target.value)}
          />
        </div>
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={!linkGuard.allowed}
            onClick={() => setFeedback(linkAccountAddress(bindAddr, bindNet))}
          >
            Link account
          </button>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="onb-fund-h">
        <h2 id="onb-fund-h">Fund</h2>
        <p className="orb-muted">
          Assisted Sepolia inbound funding requires dedicated EOA confirmation and never consumes source treasury budget counters.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="onb-policy-h">
        <h2 id="onb-policy-h">Policy</h2>
        <p>Configure spending caps and beneficiary allowlists before preparing transfers.</p>
        <div>
          <Link href="/app/policies/new" className="orb-btn orb-btn-primary">
            Set policy
          </Link>
        </div>
      </section>
    </WorkspaceFrame>
  );
}

export function TreasuriesView() {
  const { state, switchTreasury } = useTreasury();

  return (
    <WorkspaceFrame
      title="Treasuries"
      description="Select one treasury to view its accounts and policies."
    >
      <section className="orb-panel" aria-labelledby="tr-env-h">
        <h2 id="tr-env-h">Environment</h2>
        <p>
          Mode <code className="orb-mono">{state.mode}</code> · Switching treasuries clears cached projections and reloads scope for the selected contract.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="tr-roles-h">
        <h2 id="tr-roles-h">Roles</h2>
        <p>
          Current actor role: <strong>{state.role}</strong> · Treasury administration actions require <code className="orb-mono">ADMIN</code>.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="tr-list-h">
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 id="tr-list-h">Treasury list</h2>
          <Link href="/app/onboarding" className="orb-btn orb-btn-primary">
            Create treasury
          </Link>
        </div>
        {state.simulatedState === "empty" ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          <div className="orb-stack-12">
            {state.treasuries.map((t) => {
              const selected = t.id === state.activeTreasuryId;
              return (
                <div key={t.id} className="orb-panel" style={{ padding: "var(--orb-space-16)" }}>
                  <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
                    <div className="orb-stack-8">
                      <strong>{t.name}</strong>
                      <span className="orb-code-id">{t.contract}</span>
                    </div>
                    <div className="orb-row-wrap">
                      <StatusChip label={t.paused ? "Paused" : "Active"} tone={t.paused ? "warning" : "success"} />
                      <button
                        type="button"
                        className={selected ? "orb-btn orb-btn-primary orb-btn-sm" : "orb-btn orb-btn-secondary orb-btn-sm"}
                        disabled={selected}
                        onClick={() => switchTreasury(t.id)}
                      >
                        {selected ? "Selected" : "Switch treasury"}
                      </button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <R3FundingWizard />
    </WorkspaceFrame>
  );
}

export function AccountsView() {
  const { state, guard, linkAccountAddress, unlinkAccountAddress } = useTreasury();
  const [address, setAddress] = useState<string>(
    state.mode === "TESTNET" ? "" : FIXTURE_IDS.stellarOperator
  );
  const [network, setNetwork] = useState<NetworkId>("stellar:testnet");
  const [unlinkReason, setUnlinkReason] = useState("Account rotated");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const scopedAccounts = state.accounts.filter((a) => a.treasuryId === state.activeTreasuryId);
  const scopedBalances = state.balances.filter((b) => b.observation.treasuryId === state.activeTreasuryId);
  const linkGuard = guard("linkAccount", { expectedNetwork: network });
  const unlinkGuard = guard("unlink", { expectedNetwork: "stellar:testnet" });

  return (
    <WorkspaceFrame
      title="Accounts"
      description="Check account control and the age of each balance."
    >
      {feedback && !feedback.allowed ? <GuardedActionNotice guardResult={feedback} /> : null}

      <section className="orb-panel" aria-labelledby="acc-bindings-h">
        <h2 id="acc-bindings-h">Bindings</h2>
        <GuardedActionNotice guardResult={linkGuard} />
        <div className="orb-row-wrap">
          <div className="orb-field" style={{ flex: "1 1 240px" }}>
            <label htmlFor="acc-addr" className="orb-label">Verified address</label>
            <input id="acc-addr" className="orb-input" value={address} onChange={(e) => setAddress(e.target.value)} />
          </div>
          <div className="orb-field">
            <label htmlFor="acc-net" className="orb-label">Network</label>
            <select
              id="acc-net"
              className="orb-select"
              value={network}
              onChange={(e) => setNetwork(e.target.value as NetworkId)}
            >
              <option value="stellar:testnet">stellar:testnet</option>
              <option value="eip155:11155111">eip155:11155111</option>
            </select>
          </div>
        </div>
        <div className="orb-row-wrap">
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={!linkGuard.allowed}
            onClick={() => setFeedback(linkAccountAddress(address, network))}
          >
            Link account
          </button>
        </div>

        <div className="orb-field">
          <label htmlFor="acc-unlink-reason" className="orb-label">Unlink reason</label>
          <input
            id="acc-unlink-reason"
            className="orb-input"
            value={unlinkReason}
            onChange={(e) => setUnlinkReason(e.target.value)}
          />
        </div>
        {state.simulatedState === "empty" || scopedAccounts.length === 0 ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          <div className="orb-table-wrap" tabIndex={0} role="region" aria-label="Account bindings">
            <table className="orb-table">
              <thead>
                <tr>
                  <th scope="col">Network</th>
                  <th scope="col">Address</th>
                  <th scope="col">Status</th>
                  <th scope="col">Action</th>
                </tr>
              </thead>
              <tbody>
                {scopedAccounts.map((acc) => (
                  <tr key={acc.id}>
                    <td><code className="orb-mono">{acc.network}</code></td>
                    <td><span className="orb-code-id">{acc.address}</span></td>
                    <td><StatusChip label={acc.enabled ? "Enabled" : "Unlinked"} tone={acc.enabled ? "success" : "unknown"} /></td>
                    <td>
                      <button
                        type="button"
                        className="orb-btn orb-btn-secondary orb-btn-sm"
                        disabled={!unlinkGuard.allowed || !acc.enabled}
                        onClick={() => setFeedback(unlinkAccountAddress(acc.id, unlinkReason))}
                      >
                        Unlink account
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="acc-signing-h">
        <h2 id="acc-signing-h">Signing capability</h2>
        <p>
          Primary login uses single-key Stellar SEP-10 accounts. Linked Sepolia EOAs sign destination actions and assisted inbound funding separately.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="acc-obs-h">
        <h2 id="acc-obs-h">Observations</h2>
        {scopedBalances.length === 0 ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          <ul className="orb-stack-8">
            {scopedBalances.map((b) => (
              <li key={b.observation.id}>
                Height <span className="orb-num">{b.observation.height}</span> · Observed{" "}
                <span className="orb-num">{b.observation.observed}</span> at {b.observation.observedAt}
              </li>
            ))}
          </ul>
        )}
      </section>
    </WorkspaceFrame>
  );
}

export function PoliciesView() {
  const { state, guard, simulatePolicyRules, preparePolicyPhase } = useTreasury();
  const [simGross, setSimGross] = useState("10000000");
  const [simDecision, setSimDecision] = useState<Decision | null>(null);
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  useEffect(() => {
    if (state.lastSimulationDecision) {
      setSimDecision(state.lastSimulationDecision);
    }
  }, [state.lastSimulationDecision]);

  const scopedPolicies = state.policies.filter((p) => p.treasuryId === state.activeTreasuryId);
  const activePolicies = scopedPolicies.filter((p) => p.state === "ACTIVE");
  const draftPolicies = scopedPolicies.filter((p) => p.state !== "ACTIVE");
  const selectedPolicy = activePolicies[0] ?? scopedPolicies[0] ?? null;

  const simGuard = guard("simulate", { isWrite: false });
  const activateGuard = guard("activate", { expectedNetwork: "stellar:testnet" });
  const revokeGuard = guard("revokePolicy", { expectedNetwork: "stellar:testnet" });

  return (
    <WorkspaceFrame
      title="Spending policies"
      description="Review version history before changing a spending limit."
    >
      <div className="orb-row-wrap">
        <Link href="/app/policies/new" className="orb-btn orb-btn-primary">
          New policy
        </Link>
      </div>

      {feedback && !feedback.allowed ? <GuardedActionNotice guardResult={feedback} /> : null}

      <section className="orb-panel" aria-labelledby="pol-active-h">
        <h2 id="pol-active-h">Active</h2>
        {activePolicies.length === 0 ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          activePolicies.map((p) => (
            <div key={p.id} className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
              <span>
                Version <strong className="orb-num">v{p.version}</strong> · Digest{" "}
                <span className="orb-code-id">{p.digest}</span>
              </span>
              <button
                type="button"
                className="orb-btn orb-btn-secondary orb-btn-sm"
                disabled={!revokeGuard.allowed}
                onClick={() => setFeedback(preparePolicyPhase(p.id, "REVOKE"))}
              >
                Revoke
              </button>
            </div>
          ))
        )}
      </section>

      <section className="orb-panel" aria-labelledby="pol-drafts-h">
        <h2 id="pol-drafts-h">Drafts</h2>
        {draftPolicies.length === 0 ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          draftPolicies.map((p) => (
            <div key={p.id} className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
              <span>
                Version <strong className="orb-num">v{p.version}</strong> ({p.state}) ·{" "}
                <span className="orb-code-id">{p.id}</span>
              </span>
              {p.state === "DRAFT" ? (
                <button
                  type="button"
                  className="orb-btn orb-btn-primary orb-btn-sm"
                  disabled={!activateGuard.allowed}
                  onClick={() => setFeedback(preparePolicyPhase(p.id, "ACTIVATE"))}
                >
                  Activate
                </button>
              ) : null}
            </div>
          ))
        )}
      </section>

      <section className="orb-panel" aria-labelledby="pol-details-h">
        <h2 id="pol-details-h">Details</h2>
        {selectedPolicy ? (
          <p>
            Asset <span className="orb-code-id">{selectedPolicy.rules.asset}</span> · Routes:{" "}
            {selectedPolicy.rules.routes.join(", ")} · Actions: {selectedPolicy.rules.actions.join(", ")}
          </p>
        ) : (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="pol-limits-h">
        <h2 id="pol-limits-h">Limits</h2>
        {selectedPolicy ? (
          <ul className="orb-stack-8">
            <li className="orb-num">Per intent: {selectedPolicy.rules.perIntent}</li>
            <li className="orb-num">Daily: {selectedPolicy.rules.daily}</li>
            <li className="orb-num">Exposure: {selectedPolicy.rules.exposure}</li>
            <li className="orb-num">Fee cap: {selectedPolicy.rules.feeCap}</li>
            <li className="orb-num">Minimum receipt: {selectedPolicy.rules.minimum}</li>
          </ul>
        ) : null}
      </section>

      <section className="orb-panel" aria-labelledby="pol-sim-h">
        <h2 id="pol-sim-h">Simulation</h2>
        <p className="orb-muted">
          This preview uses the displayed balances and limits. The treasury checks them again at dispatch.
        </p>
        <GuardedActionNotice guardResult={simGuard} />
        <div className="orb-field">
          <label htmlFor="pol-sim-gross" className="orb-label">Simulated gross atomic units</label>
          <input id="pol-sim-gross" className="orb-input" value={simGross} onChange={(e) => setSimGross(e.target.value)} />
        </div>
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={!simGuard.allowed || !selectedPolicy}
            onClick={() => {
              if (!selectedPolicy) return;
              const res = simulatePolicyRules(selectedPolicy.id, simGross);
              setFeedback(res.guard);
              if (res.decision) setSimDecision(res.decision);
            }}
          >
            Simulate
          </button>
        </div>
        {simDecision ? (
          <div className={simDecision.allowed ? "orb-alert" : "orb-alert orb-alert-error"} role="status">
            <strong>{simDecision.allowed ? "Simulation allowed" : "Simulation denied"}</strong>
            <p>{simDecision.reasons.join(" ")}</p>
          </div>
        ) : null}
      </section>

      <section className="orb-panel" aria-labelledby="pol-approval-h">
        <h2 id="pol-approval-h">Approval</h2>
        <GuardedActionNotice guardResult={activateGuard} />
        <p className="orb-muted">
          Threshold: {selectedPolicy?.rules.threshold ?? 1} distinct admin approval(s) required.
        </p>
      </section>
    </WorkspaceFrame>
  );
}

export function NewPolicyView() {
  const { state, guard, createPolicyDraft } = useTreasury();
  const router = useRouter();
  const errorSummaryRef = useRef<HTMLDivElement | null>(null);
  const isTestnet = state.mode === "TESTNET";

  // Ordered Rules fields: start, end, asset, routes, beneficiaries, actions, perIntent, daily, exposure, feeCap, nativeCap, minimum, threshold, approvers
  const [start, setStart] = useState("");
  const [end, setEnd] = useState("");
  useEffect(() => {
    const now = Date.now();
    const toIso = (ms: number) => new Date(ms).toISOString().replace(/\.\d{3}Z$/, "Z");
    setStart((prev) => prev || toIso(now + 60_000));
    setEnd((prev) => prev || toIso(now + 14 * 24 * 60 * 60 * 1000));
  }, []);
  const [asset, setAsset] = useState<string>(FIXTURE_IDS.usdcStellarAsset);
  const [route, setRoute] = useState<RouteId>("cctp-stellar-sepolia-usdc-v1");
  const [beneficiary, setBeneficiary] = useState<string>(
    isTestnet ? "" : FIXTURE_IDS.sepoliaBeneficiary
  );
  const [action, setAction] = useState<Action>("REFERENCE_DEPOSIT");
  const [perIntent, setPerIntent] = useState("30000000");
  const [daily, setDaily] = useState("40000000");
  const [exposure, setExposure] = useState("60000000");
  const [feeCap, setFeeCap] = useState("100000");
  const [nativeCap, setNativeCap] = useState("5000000");
  const [minimum, setMinimum] = useState("990000");
  const [threshold, setThreshold] = useState("1");
  const [approver, setApprover] = useState<string>(
    isTestnet ? (state.activeAddress.startsWith("G") ? state.activeAddress : "") : FIXTURE_IDS.stellarAdmin
  );
  const [submitError, setSubmitError] = useState<string | null>(null);

  const createGuard = guard("createPolicy", { expectedNetwork: "stellar:testnet" });

  function handleSave(event: FormEvent) {
    event.preventDefault();
    const res = createPolicyDraft({
      start,
      end,
      asset,
      routes: [route],
      beneficiaries: [beneficiary],
      actions: [action],
      perIntent,
      daily,
      exposure,
      feeCap,
      nativeCap,
      minimum,
      threshold: Number.parseInt(threshold, 10) || 0,
      approvers: [approver],
    });
    if (!res.allowed) {
      setSubmitError(`${res.reason} ${res.nextStep}`);
      window.setTimeout(() => errorSummaryRef.current?.focus(), 0);
      return;
    }
    setSubmitError(null);
    router.push("/app/policies");
  }

  return (
    <WorkspaceFrame
      title="New policy"
      description="Choose one asset and set limits in its native units."
    >
      <GuardedActionNotice guardResult={createGuard} />
      {submitError ? (
        <div ref={errorSummaryRef} tabIndex={-1} className="orb-alert orb-alert-error" role="alert">
          <strong>Check the highlighted fields.</strong>
          <p>{submitError}</p>
        </div>
      ) : null}

      <form onSubmit={handleSave} className="orb-stack-24" noValidate>
        <section className="orb-panel" aria-labelledby="np-asset-h">
          <h2 id="np-asset-h">Asset</h2>
          <div className="orb-field">
            <label htmlFor="np-asset" className="orb-label">Policy asset</label>
            <select id="np-asset" className="orb-select" value={asset} onChange={(e) => setAsset(e.target.value)}>
              <option value={FIXTURE_IDS.usdcStellarAsset}>Stellar Testnet USDC (7 decimals)</option>
              <option value={FIXTURE_IDS.orblzAsset}>ORBLZ (7 decimals)</option>
              <option value={ORBAX_STELLAR_ASSET}>ORBAX (6 decimals)</option>
            </select>
          </div>
        </section>

        <section className="orb-panel" aria-labelledby="np-ben-h">
          <h2 id="np-ben-h">Beneficiaries</h2>
          <div className="orb-field">
            <label htmlFor="np-beneficiary" className="orb-label">Allowlisted beneficiary address</label>
            <input id="np-beneficiary" className="orb-input" value={beneficiary} onChange={(e) => setBeneficiary(e.target.value)} />
          </div>
        </section>

        <section className="orb-panel" aria-labelledby="np-routes-h">
          <h2 id="np-routes-h">Routes</h2>
          <div className="orb-field">
            <label htmlFor="np-route" className="orb-label">Permitted route</label>
            <select id="np-route" className="orb-select" value={route} onChange={(e) => setRoute(e.target.value as RouteId)}>
              <option value="cctp-stellar-sepolia-usdc-v1">cctp-stellar-sepolia-usdc-v1</option>
              <option value="oft-stellar-sepolia-orblz-v1">oft-stellar-sepolia-orblz-v1</option>
              <option value="its-stellar-sepolia-orbax-v1">its-stellar-sepolia-orbax-v1</option>
            </select>
          </div>
          <div className="orb-field">
            <label htmlFor="np-action" className="orb-label">Permitted action</label>
            <select id="np-action" className="orb-select" value={action} onChange={(e) => setAction(e.target.value as Action)}>
              <option value="REFERENCE_DEPOSIT">REFERENCE_DEPOSIT</option>
              <option value="TRANSFER">TRANSFER</option>
            </select>
          </div>
        </section>

        <section className="orb-panel" aria-labelledby="np-caps-h">
          <h2 id="np-caps-h">Caps</h2>
          <div className="orb-field">
            <label htmlFor="np-per-intent" className="orb-label">Per-intent cap (atomic units)</label>
            <input id="np-per-intent" className="orb-input" value={perIntent} onChange={(e) => setPerIntent(e.target.value)} />
          </div>
          <div className="orb-field">
            <label htmlFor="np-daily" className="orb-label">Daily cap (atomic units)</label>
            <input id="np-daily" className="orb-input" value={daily} onChange={(e) => setDaily(e.target.value)} />
          </div>
          <div className="orb-field">
            <label htmlFor="np-exposure" className="orb-label">Lifetime exposure cap (atomic units)</label>
            <input id="np-exposure" className="orb-input" value={exposure} onChange={(e) => setExposure(e.target.value)} />
          </div>
          <div className="orb-field">
            <label htmlFor="np-fee-cap" className="orb-label">Fee ceiling (atomic units)</label>
            <input id="np-fee-cap" className="orb-input" value={feeCap} onChange={(e) => setFeeCap(e.target.value)} />
          </div>
          <div className="orb-field">
            <label htmlFor="np-native-cap" className="orb-label">Native gas cap (XLM stroops)</label>
            <input id="np-native-cap" className="orb-input" value={nativeCap} onChange={(e) => setNativeCap(e.target.value)} />
          </div>
          <div className="orb-field">
            <label htmlFor="np-minimum" className="orb-label">Minimum destination receipt (atomic units)</label>
            <input id="np-minimum" className="orb-input" value={minimum} onChange={(e) => setMinimum(e.target.value)} />
          </div>
        </section>

        <section className="orb-panel" aria-labelledby="np-approvers-h">
          <h2 id="np-approvers-h">Approvers</h2>
          <div className="orb-field">
            <label htmlFor="np-threshold" className="orb-label">Approval threshold</label>
            <input id="np-threshold" className="orb-input" value={threshold} onChange={(e) => setThreshold(e.target.value)} />
          </div>
          <div className="orb-field">
            <label htmlFor="np-approver" className="orb-label">Approver StrKey</label>
            <input id="np-approver" className="orb-input" value={approver} onChange={(e) => setApprover(e.target.value)} />
          </div>
        </section>

        <section className="orb-panel" aria-labelledby="np-dates-h">
          <h2 id="np-dates-h">Dates</h2>
          <div className="orb-field">
            <label htmlFor="np-start" className="orb-label">Start time (UTC RFC3339)</label>
            <input id="np-start" className="orb-input" value={start} onChange={(e) => setStart(e.target.value)} />
          </div>
          <div className="orb-field">
            <label htmlFor="np-end" className="orb-label">End time (UTC RFC3339)</label>
            <input id="np-end" className="orb-input" value={end} onChange={(e) => setEnd(e.target.value)} />
          </div>
        </section>

        <section className="orb-panel" aria-labelledby="np-review-h">
          <h2 id="np-review-h">Review</h2>
          <p className="orb-muted">
            Draft policies do not authorize transfers until activated by an administrator wallet signature.
          </p>
          <div className="orb-row-wrap">
            <button type="submit" className="orb-btn orb-btn-primary" disabled={!createGuard.allowed}>
              Save draft
            </button>
            <Link href="/app/policies" className="orb-btn orb-btn-secondary">
              Review policy
            </Link>
          </div>
        </section>
      </form>
    </WorkspaceFrame>
  );
}

export function AgentsView() {
  const { state, guard, grantDelegation, revokeDelegation, generateAgentProposal } = useTreasury();
  const isTestnet = state.mode === "TESTNET";
  const scopedAccounts = state.accounts.filter(
    (a) => a.treasuryId === state.activeTreasuryId && a.enabled
  );
  const [agentUserId, setAgentUserId] = useState(
    isTestnet ? "" : "00000000-0000-4000-8000-000000000005"
  );
  const [cap, setCap] = useState("10000000");
  const [target, setTarget] = useState("10000000");
  const [proposalAccountId, setProposalAccountId] = useState(
    isTestnet ? "" : FIXTURE_IDS.primaryAccountId
  );
  const [proposalBeneficiary, setProposalBeneficiary] = useState(
    isTestnet ? "" : FIXTURE_IDS.sepoliaBeneficiary
  );
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  useEffect(() => {
    if (!proposalAccountId && scopedAccounts.length > 0) {
      setProposalAccountId(scopedAccounts[0].id);
    }
  }, [proposalAccountId, scopedAccounts]);

  const scopedDelegations = state.delegations.filter((d) => d.treasuryId === state.activeTreasuryId);
  const scopedProposals = state.proposals.filter((p) => p.treasuryId === state.activeTreasuryId);
  const activeGrant = scopedDelegations.find((d) => !d.revoked) ?? null;

  const delegateGuard = guard("delegate", { expectedNetwork: "stellar:testnet" });
  const revokeGuard = guard("revokeDelegation", { expectedNetwork: "stellar:testnet" });
  const proposeGuard = guard("propose", { hasActiveGrant: Boolean(activeGrant) });
  const proposalReady =
    Boolean(activeGrant) &&
    proposalAccountId.trim().length > 0 &&
    proposalBeneficiary.trim().length > 0;

  return (
    <WorkspaceFrame
      title="Agent proposals"
      description="Agents can propose transfers. A human must approve them."
    >
      {feedback && !feedback.allowed ? <GuardedActionNotice guardResult={feedback} /> : null}

      <section className="orb-panel" aria-labelledby="ag-trigger-h">
        <h2 id="ag-trigger-h">Manual trigger</h2>
        <GuardedActionNotice guardResult={proposeGuard} />
        <div className="orb-field">
          <label htmlFor="ag-account" className="orb-label">Source linked account</label>
          <select
            id="ag-account"
            className="orb-select"
            value={proposalAccountId}
            onChange={(e) => setProposalAccountId(e.target.value)}
          >
            <option value="">Select linked account...</option>
            {scopedAccounts.map((acc) => (
              <option key={acc.id} value={acc.id}>
                {acc.network} · {acc.address}
              </option>
            ))}
          </select>
        </div>
        <div className="orb-field">
          <label htmlFor="ag-beneficiary" className="orb-label">Destination beneficiary</label>
          <input
            id="ag-beneficiary"
            className="orb-input"
            placeholder="0x..."
            value={proposalBeneficiary}
            onChange={(e) => setProposalBeneficiary(e.target.value)}
          />
        </div>
        <div className="orb-field">
          <label htmlFor="ag-target" className="orb-label">Target destination balance (atomic units)</label>
          <input id="ag-target" className="orb-input" value={target} onChange={(e) => setTarget(e.target.value)} />
        </div>
        {!proposalReady && isTestnet ? (
          <p className="orb-muted">Select a linked source account and enter a destination beneficiary before proposing.</p>
        ) : null}
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={!proposeGuard.allowed || !proposalReady}
            onClick={() => {
              if (!activeGrant || !proposalReady) return;
              setFeedback(
                generateAgentProposal(
                  activeGrant.id,
                  proposalAccountId.trim(),
                  proposalBeneficiary.trim(),
                  target
                )
              );
            }}
          >
            Generate proposal
          </button>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="ag-grant-h">
        <h2 id="ag-grant-h">Grant</h2>
        <p className="orb-muted">
          This agent may suggest transfers within the displayed limits. Only authorized people can approve or sign.
        </p>
        <GuardedActionNotice guardResult={delegateGuard} />
        <div className="orb-row-wrap">
          <div className="orb-field" style={{ flex: "1 1 220px" }}>
            <label htmlFor="ag-user-id" className="orb-label">Agent user UUID</label>
            <input id="ag-user-id" className="orb-input" value={agentUserId} onChange={(e) => setAgentUserId(e.target.value)} />
          </div>
          <div className="orb-field">
            <label htmlFor="ag-cap" className="orb-label">Per-proposal cap</label>
            <input id="ag-cap" className="orb-input" value={cap} onChange={(e) => setCap(e.target.value)} />
          </div>
        </div>
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={!delegateGuard.allowed}
            onClick={() =>
              setFeedback(
                grantDelegation(
                  agentUserId,
                  "cctp-stellar-sepolia-usdc-v1",
                  FIXTURE_IDS.usdcStellarAsset,
                  cap,
                  "2026-12-28T12:00:00Z"
                )
              )
            }
          >
            Grant proposal access
          </button>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="ag-targets-h">
        <h2 id="ag-targets-h">Targets</h2>
        {state.simulatedState === "empty" || scopedDelegations.length === 0 ? (
          <p className="orb-muted">{EMPTY_STATE_COPY.agents}</p>
        ) : (
          <ul className="orb-stack-8">
            {scopedDelegations.map((d) => (
              <li key={d.id}>
                <span className="orb-code-id">{d.route}</span> · Cap <span className="orb-num">{d.cap}</span> ·{" "}
                <StatusChip label={d.revoked ? "Revoked" : "Active"} tone={d.revoked ? "error" : "success"} />
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="ag-cost-h">
        <h2 id="ag-cost-h">Cost</h2>
        <p className="orb-muted">
          Proposals carry an explicit fee ceiling and require human review before creating an intent.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="ag-exp-h">
        <h2 id="ag-exp-h">Explanation</h2>
        {scopedProposals.length === 0 ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          <ul className="orb-stack-12">
            {scopedProposals.map((p) => (
              <li key={p.id} className="orb-panel" style={{ padding: "var(--orb-space-12)" }}>
                <p>{p.reason}</p>
                <div className="orb-row-wrap">
                  <Link href="/app/transfers/new" className="orb-btn orb-btn-secondary orb-btn-sm">
                    Review transfer
                  </Link>
                </div>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="ag-revoke-h">
        <h2 id="ag-revoke-h">Revoke</h2>
        <p className="orb-muted">
          Stop new proposals and invalidate unspent authority. Already sent transfers remain visible.
        </p>
        <GuardedActionNotice guardResult={revokeGuard} />
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={!revokeGuard.allowed || !activeGrant}
            onClick={() => activeGrant && setFeedback(revokeDelegation(activeGrant.id))}
          >
            Revoke access
          </button>
        </div>
      </section>
    </WorkspaceFrame>
  );
}

export function TransfersView() {
  const { state } = useTreasury();
  const [statusFilter, setStatusFilter] = useState<string>("ALL");
  const [searchId, setSearchId] = useState("");
  const [pageIdx, setPageIdx] = useState(0);

  const scoped = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const filtered = scoped.filter((item) => {
    const matchesStatus = statusFilter === "ALL" || item.intent.status === statusFilter;
    const q = searchId.trim().toLowerCase();
    const matchesQuery = !q || item.intent.id.toLowerCase().includes(q) || item.intent.digest.toLowerCase().includes(q);
    return matchesStatus && matchesQuery;
  });

  const pageSize = 4;
  const pageItems = filtered.slice(pageIdx * pageSize, (pageIdx + 1) * pageSize);

  return (
    <WorkspaceFrame
      title="Transfers"
      description="Find an intent by ID or filter by status."
    >
      <div className="orb-row-wrap">
        <Link href="/app/transfers/new" className="orb-btn orb-btn-primary">
          New transfer
        </Link>
      </div>

      <section className="orb-panel" aria-labelledby="trf-status-h">
        <h2 id="trf-status-h">Status</h2>
        <div className="orb-field">
          <label htmlFor="trf-status-filter" className="orb-label">Filter by status</label>
          <select
            id="trf-status-filter"
            className="orb-select"
            value={statusFilter}
            onChange={(e) => {
              setStatusFilter(e.target.value);
              setPageIdx(0);
            }}
          >
            <option value="ALL">All statuses</option>
            <option value="DRAFT">DRAFT</option>
            <option value="AWAITING_APPROVAL">AWAITING_APPROVAL</option>
            <option value="AUTHORIZED">AUTHORIZED</option>
            <option value="SUBMISSION_UNKNOWN">SUBMISSION_UNKNOWN</option>
            <option value="DELAYED">DELAYED</option>
            <option value="RECOVERABLE">RECOVERABLE</option>
            <option value="COMPLETED">COMPLETED</option>
            <option value="RECLAIMED">RECLAIMED</option>
            <option value="DENIED">DENIED</option>
          </select>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="trf-search-h">
        <h2 id="trf-search-h">Search</h2>
        <div className="orb-row-wrap">
          <div className="orb-field" style={{ flex: "1 1 240px" }}>
            <label htmlFor="trf-id-input" className="orb-label">Find intent by ID or digest</label>
            <input
              id="trf-id-input"
              className="orb-input"
              placeholder="00000000-0000-4000-8000-..."
              value={searchId}
              onChange={(e) => {
                setSearchId(e.target.value);
                setPageIdx(0);
              }}
            />
          </div>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            onClick={() => setPageIdx(0)}
          >
            Find transfer
          </button>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="trf-act-h">
        <h2 id="trf-act-h">Activity</h2>
        {state.simulatedState === "empty" || pageItems.length === 0 ? (
          <p className="orb-muted">{EMPTY_STATE_COPY.transfers}</p>
        ) : (
          <div className="orb-table-wrap" tabIndex={0} role="region" aria-label="Transfer intents">
            <table className="orb-table">
              <thead>
                <tr>
                  <th scope="col">Intent ID</th>
                  <th scope="col">Route</th>
                  <th scope="col">Gross</th>
                  <th scope="col">Status</th>
                </tr>
              </thead>
              <tbody>
                {pageItems.map((item) => (
                  <tr key={item.intent.id}>
                    <td>
                      <Link href={`/app/transfers/${item.intent.id}`} className="orb-code-id">
                        {item.intent.id}
                      </Link>
                    </td>
                    <td><span className="orb-code-id">{item.route}</span></td>
                    <td className="orb-num">{item.sourceGross}</td>
                    <td><StatusChip label={item.intent.status} tone={statusToneForIntent(item.intent.status)} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="trf-page-h">
        <h2 id="trf-page-h">Pagination</h2>
        <div className="orb-row-wrap" style={{ justifyContent: "space-between" }}>
          <span className="orb-muted orb-num">
            Page {pageIdx + 1} of {Math.max(1, Math.ceil(filtered.length / pageSize))}
          </span>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={(pageIdx + 1) * pageSize >= filtered.length}
            onClick={() => setPageIdx((p) => p + 1)}
          >
            Next page
          </button>
        </div>
      </section>
    </WorkspaceFrame>
  );
}

export function TransferForm() {
  const { state, guard, requestQuote, createTransferIntent, evaluateTransferIntent } = useTreasury();
  const router = useRouter();
  const isTestnet = state.mode === "TESTNET";
  const [accountId, setAccountId] = useState<string>(
    isTestnet ? "" : FIXTURE_IDS.primaryAccountId
  );
  const [asset, setAsset] = useState<string>(FIXTURE_IDS.usdcStellarAsset);
  const [route, setRoute] = useState<RouteId>("cctp-stellar-sepolia-usdc-v1");
  const [gross, setGross] = useState("10000000");
  const [beneficiary, setBeneficiary] = useState<string>(
    isTestnet ? "" : FIXTURE_IDS.sepoliaBeneficiary
  );
  const [action, setAction] = useState<Action>("REFERENCE_DEPOSIT");
  const [quote, setQuote] = useState<Quote | null>(null);
  const [createdIntentId, setCreatedIntentId] = useState<string | null>(null);
  const [decision, setDecision] = useState<Decision | null>(null);
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  useEffect(() => {
    const firstValid =
      state.accounts.find((a) => a.treasuryId === state.activeTreasuryId && a.enabled) ??
      state.accounts[0];
    if (firstValid && !state.accounts.some((a) => a.id === accountId && a.enabled)) {
      setAccountId(firstValid.id);
    }
  }, [state.accounts, state.activeTreasuryId, accountId]);

  useEffect(() => {
    if (state.lastQuote) {
      setQuote(state.lastQuote);
    }
  }, [state.lastQuote]);

  useEffect(() => {
    if (state.lastCreatedIntentId) {
      setCreatedIntentId(state.lastCreatedIntentId);
    }
  }, [state.lastCreatedIntentId]);

  useEffect(() => {
    if (state.lastSimulationDecision) {
      setDecision(state.lastSimulationDecision);
    }
  }, [state.lastSimulationDecision]);

  const activePolicy =
    state.policies.find((p) => p.treasuryId === state.activeTreasuryId && p.state === "ACTIVE") ??
    state.policies[0];
  const quoteGuard = guard("quote", { hasActiveGrant: state.delegations.some((d) => !d.revoked) });
  const createGuard = guard("createIntent", {
    requiresFreshQuote: true,
    quoteExpiresAt: quote?.expiresAt,
  });
  const evalGuard = guard("evaluate");

  const dustWarning =
    routeHasSevenToSixPrecisionLoss(route) &&
    isPositiveCanonicalAmount(gross) &&
    hasSeventhDigitDust(gross);
  const selectedAssetMeta = resolveAssetMeta(asset);

  return (
    <WorkspaceFrame
      title="New transfer"
      description="Check the route, beneficiary, fee ceiling and minimum receipt."
    >
      {feedback && !feedback.allowed ? <GuardedActionNotice guardResult={feedback} /> : null}

      <section className="orb-panel" aria-labelledby="nt-source-h">
        <h2 id="nt-source-h">Source</h2>
        <div className="orb-field">
          <label htmlFor="nt-account" className="orb-label">Source treasury account</label>
          <select id="nt-account" className="orb-select" value={accountId} onChange={(e) => setAccountId(e.target.value)}>
            {state.accounts.map((a) => (
              <option key={a.id} value={a.id}>{a.network} · {a.address}</option>
            ))}
          </select>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="nt-asset-h">
        <h2 id="nt-asset-h">Asset</h2>
        <div className="orb-field">
          <label htmlFor="nt-asset" className="orb-label">Source asset</label>
          <select id="nt-asset" className="orb-select" value={asset} onChange={(e) => setAsset(e.target.value)}>
            <option value={FIXTURE_IDS.usdcStellarAsset}>Stellar Testnet USDC (7 decimals)</option>
            <option value={FIXTURE_IDS.usdcSepoliaAsset}>Sepolia USDC (6 decimals)</option>
            <option value={FIXTURE_IDS.orblzAsset}>ORBLZ (7 decimals)</option>
            <option value={ORBAX_STELLAR_ASSET}>ORBAX (6 decimals)</option>
          </select>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="nt-dir-h">
        <h2 id="nt-dir-h">Direction</h2>
        <div className="orb-field">
          <label htmlFor="nt-route" className="orb-label">Directed route</label>
          <select id="nt-route" className="orb-select" value={route} onChange={(e) => setRoute(e.target.value as RouteId)}>
            <option value="cctp-stellar-sepolia-usdc-v1">cctp-stellar-sepolia-usdc-v1 (Stellar -&gt; Sepolia)</option>
            <option value="cctp-sepolia-stellar-usdc-v1">cctp-sepolia-stellar-usdc-v1 (Sepolia -&gt; Stellar)</option>
            <option value="oft-stellar-sepolia-orblz-v1">oft-stellar-sepolia-orblz-v1 (Stellar -&gt; Sepolia)</option>
            <option value="its-stellar-sepolia-orbax-v1">its-stellar-sepolia-orbax-v1 (Stellar -&gt; Sepolia)</option>
          </select>
        </div>
        <div className="orb-field">
          <label htmlFor="nt-ben" className="orb-label">Destination beneficiary</label>
          <input id="nt-ben" className="orb-input" value={beneficiary} onChange={(e) => setBeneficiary(e.target.value)} />
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="nt-amt-h">
        <h2 id="nt-amt-h">Amount</h2>
        <div className="orb-field">
          <label htmlFor="nt-gross" className="orb-label">
            Gross atomic units ({selectedAssetMeta ? `${selectedAssetMeta.decimals} decimals` : "unknown precision"})
          </label>
          <input id="nt-gross" className="orb-input" value={gross} onChange={(e) => setGross(e.target.value)} />
        </div>
        {dustWarning ? (
          <p className="orb-alert orb-alert-error" role="alert">
            Reject seventh-digit dust on 7-to-6 routes (amount must be divisible by 10).
          </p>
        ) : null}
        {!selectedAssetMeta ? (
          <p className="orb-alert orb-alert-error" role="alert">
            Unknown canonical asset metadata; quoting is disabled until asset precision is registered.
          </p>
        ) : null}
      </section>

      <section className="orb-panel" aria-labelledby="nt-action-h">
        <h2 id="nt-action-h">Action</h2>
        <div className="orb-field">
          <label htmlFor="nt-action" className="orb-label">Destination action</label>
          <select id="nt-action" className="orb-select" value={action} onChange={(e) => setAction(e.target.value as Action)}>
            <option value="REFERENCE_DEPOSIT">REFERENCE_DEPOSIT</option>
            <option value="TRANSFER">TRANSFER</option>
          </select>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="nt-quote-h">
        <h2 id="nt-quote-h">Quote</h2>
        <GuardedActionNotice guardResult={quoteGuard} />
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={!quoteGuard.allowed || !selectedAssetMeta}
            aria-disabled={!quoteGuard.allowed || !selectedAssetMeta}
            onClick={() => {
              if (!selectedAssetMeta) return;
              const res = requestQuote(route, accountId, asset, gross, beneficiary, action);
              setFeedback(res.guard);
              if (res.quote) setQuote(res.quote);
            }}
          >
            Get quote
          </button>
        </div>
        {quote ? (
          <div className="orb-stack-8">
            <p className="orb-num">Fee estimate: {quote.fee} · Fee ceiling: {quote.feeCap} · Minimum receipt: {quote.minimum}</p>
            <p className="orb-num orb-muted">Quote expires at: {quote.expiresAt} (120s window)</p>
          </div>
        ) : null}
      </section>

      <section className="orb-panel" aria-labelledby="nt-policy-h">
        <h2 id="nt-policy-h">Policy</h2>
        <GuardedActionNotice guardResult={createGuard} />
        <div className="orb-row-wrap">
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={!createGuard.allowed || !quote || !activePolicy || !selectedAssetMeta}
            aria-disabled={!createGuard.allowed || !quote || !activePolicy || !selectedAssetMeta}
            onClick={() => {
              if (!quote || !activePolicy || !selectedAssetMeta) return;
              const res = createTransferIntent(quote.id, activePolicy.id);
              setFeedback(res.guard);
              if (res.intentId) setCreatedIntentId(res.intentId);
            }}
          >
            Create intent
          </button>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={!evalGuard.allowed || !createdIntentId}
            onClick={() => {
              if (!createdIntentId) return;
              const res = evaluateTransferIntent(createdIntentId);
              setFeedback(res.guard);
              if (res.decision) setDecision(res.decision);
              if (res.guard.allowed) {
                router.push(`/app/transfers/${createdIntentId}`);
              }
            }}
          >
            Check policy
          </button>
        </div>
        {decision ? <p>{decision.reasons.join(" ")}</p> : null}
      </section>

      <section className="orb-panel" aria-labelledby="nt-approval-h">
        <h2 id="nt-approval-h">Approval</h2>
        <p className="orb-muted">
          Authorized human administrators review and sign the bound digest before any reservation or dispatch.
        </p>
      </section>
    </WorkspaceFrame>
  );
}

export function TransferDetailView({ intentId }: { intentId: string }) {
  const { state, guard, prepareIntentOperation, cancelTransferIntent, authorizeReserve } = useTreasury();
  const [authorization, setAuthorization] = useState("");
  const [cancelReason, setCancelReason] = useState("Superseded prior to dispatch");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const bundle = state.intents.find((i) => i.intent.id === intentId);
  if (!bundle) {
    return (
      <WorkspaceFrame
        title="Transfer details"
        description="Follow source finality, receipt and destination action separately."
      >
        <WorkspaceFeedbackBanner stateKey="error" nextStep="Check the treasury and intent identifier." />
        <div className="orb-row-wrap">
          <Link href="/app/transfers" className="orb-btn orb-btn-secondary">
            Back to transfers
          </Link>
        </div>
      </WorkspaceFrame>
    );
  }

  const isUnknown = bundle.intent.status === "SUBMISSION_UNKNOWN";
  const prepGuard = guard("prepare", {
    expectedNetwork: "stellar:testnet",
    hasUnknownSubmission: isUnknown,
  });
  const submitGuard = guard("submit", {
    expectedNetwork: "stellar:testnet",
    hasUnknownSubmission: isUnknown,
  });
  const cancelGuard = guard("cancel", { hasUnknownSubmission: isUnknown });

  return (
    <WorkspaceFrame
      title="Transfer details"
      description="Follow source finality, receipt and destination action separately."
    >
      {feedback && !feedback.allowed ? <GuardedActionNotice guardResult={feedback} /> : null}
      {isUnknown ? (
        <WorkspaceFeedbackBanner
          stateKey="unknown"
          nextStep="Check the original hash and account activity. Do not sign a replacement."
        />
      ) : null}

      <section className="orb-panel" aria-labelledby="td-amount-h">
        <h2 id="td-amount-h">Amount</h2>
        <RawAmountCell amount={bundle.sourceGross} decimals={7} symbol="USDC" />
        <p className="orb-num orb-muted">
          Actual fee: {bundle.actualFee} · Actual credit: {bundle.actualCredit} · Claim remaining: {bundle.claimRemaining}
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="td-auth-h">
        <h2 id="td-auth-h">Authority</h2>
        <GuardedActionNotice guardResult={prepGuard} />
        <p>
          Intent <span className="orb-code-id">{bundle.intent.id}</span> · Digest{" "}
          <span className="orb-code-id">{bundle.intent.digest}</span>
        </p>
        {bundle.intent.status === "AUTHORIZED" ? (
          <div className="orb-field">
            <p>
              If the proposer is not a treasury operator, the proposer signs this authorization before an operator
              prepares the reservation.
            </p>
            <div className="orb-row-wrap">
              <button
                type="button"
                className="orb-btn orb-btn-secondary"
                onClick={() => void authorizeReserve(bundle.intent.id).then(setAuthorization)}
              >
                Sign as proposer
              </button>
            </div>
            <p role="status" className="orb-muted">{authorization}</p>
          </div>
        ) : null}
        <div className="orb-field">
          <label htmlFor="td-cancel-reason" className="orb-label">Cancellation reason</label>
          <input id="td-cancel-reason" className="orb-input" value={cancelReason} onChange={(e) => setCancelReason(e.target.value)} />
        </div>
        <div className="orb-row-wrap">
          <button
            type="button"
            className="orb-btn orb-btn-primary"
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
            className="orb-btn orb-btn-secondary"
            disabled={!submitGuard.allowed || isUnknown}
            onClick={() => setFeedback(prepareIntentOperation(bundle.intent.id, "DISPATCH"))}
          >
            Submit reference
          </button>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={!cancelGuard.allowed || isUnknown}
            onClick={() => setFeedback(cancelTransferIntent(bundle.intent.id, cancelReason))}
          >
            Cancel intent
          </button>
          <Link href="/app/recovery" className="orb-btn orb-btn-secondary">
            View recovery
          </Link>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="td-timeline-h">
        <h2 id="td-timeline-h">Timeline</h2>
        <EvidenceTimeline transitions={bundle.timeline} mode={state.mode} />
      </section>

      <section className="orb-panel" aria-labelledby="td-proof-h">
        <h2 id="td-proof-h">Proof</h2>
        {state.mode === "TESTNET" ? (
          (() => {
            const unknownHash = state.unknownTxHashes[bundle.intent.id];
            const proofHashes = Array.from(
              new Set(
                [
                  unknownHash,
                  ...bundle.timeline.map((item) => item.evidenceId),
                ].filter((v): v is string => Boolean(v && v.length >= 16))
              )
            );
            return proofHashes.length > 0 ? (
              <ul className="orb-stack-8">
                {proofHashes.map((hash) => {
                  const isEvm = hash.startsWith("0x");
                  const isTx = /^(0x)?[0-9a-f]{64}$/i.test(hash);
                  return (
                    <li key={hash} className="orb-row-wrap">
                      <span className="orb-code-id">{hash}</span>
                      {isTx ? (
                        <a
                          href={
                            isEvm
                              ? `https://sepolia.etherscan.io/tx/${hash}`
                              : `https://stellar.expert/explorer/testnet/tx/${hash}`
                          }
                          target="_blank"
                          rel="noreferrer"
                          className="orb-footer-link"
                        >
                          Explorer
                        </a>
                      ) : null}
                    </li>
                  );
                })}
              </ul>
            ) : (
              <p className="orb-muted">
                Live testnet intent active. External explorer links appear after broadcast confirmation.
              </p>
            );
          })()
        ) : (
          <p className="orb-muted">
            No published testnet proof yet. External explorer links are omitted in local fixture mode.
          </p>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="td-action-h">
        <h2 id="td-action-h">Action</h2>
        <p>
          Action: <code className="orb-mono">{bundle.action}</code> · Beneficiary{" "}
          <span className="orb-code-id">{bundle.beneficiary}</span>
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="td-receipt-h">
        <h2 id="td-receipt-h">Receipt</h2>
        {bundle.receipt ? (
          <p className="orb-num">
            Receipt observed {bundle.receipt.observedAt} · Net {bundle.receipt.actual} · Fee {bundle.receipt.fee}
          </p>
        ) : (
          <p className="orb-muted">{SCREEN_STATES.partial}</p>
        )}
      </section>
    </WorkspaceFrame>
  );
}

export function ApprovalsView() {
  const { state, guard, prepareIntentOperation } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const scoped = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const pending = scoped.filter((i) => i.intent.status === "AWAITING_APPROVAL");
  const history = scoped.filter((i) => ["AUTHORIZED", "CANCELLED", "DENIED"].includes(i.intent.status));
  const approveGuard = guard("approve", { expectedNetwork: "stellar:testnet" });

  return (
    <WorkspaceFrame
      title="Approvals"
      description="Confirm the exact effect and expiry of each request."
    >
      {feedback && !feedback.allowed ? <GuardedActionNotice guardResult={feedback} /> : null}
      <GuardedActionNotice guardResult={approveGuard} />

      <section className="orb-panel" aria-labelledby="ap-pending-h">
        <h2 id="ap-pending-h">Pending</h2>
        {state.simulatedState === "empty" || pending.length === 0 ? (
          <p className="orb-muted">{EMPTY_STATE_COPY.approvals}</p>
        ) : (
          <div className="orb-stack-16">
            {pending.map((item) => (
              <div key={item.intent.id} className="orb-panel" style={{ padding: "var(--orb-space-16)" }}>
                <p>{item.summary}</p>
                <p className="orb-code-id orb-muted">Policy digest: {item.intent.digest}</p>
                <p className="orb-num orb-muted">Deadline: {item.intent.deadline}</p>
                <div className="orb-row-wrap">
                  <button
                    type="button"
                    className="orb-btn orb-btn-primary"
                    disabled={!approveGuard.allowed}
                    onClick={() => setFeedback(prepareIntentOperation(item.intent.id, "APPROVE", true))}
                  >
                    Approve
                  </button>
                  <button
                    type="button"
                    className="orb-btn orb-btn-secondary"
                    disabled={!approveGuard.allowed}
                    onClick={() => setFeedback(prepareIntentOperation(item.intent.id, "APPROVE", false))}
                  >
                    Reject
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="ap-digest-h">
        <h2 id="ap-digest-h">Policy digest</h2>
        <p className="orb-muted">
          Check the policy version and complete payment details. Approval applies to this intent only.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="ap-signer-h">
        <h2 id="ap-signer-h">Signer</h2>
        <p>Active signer: <span className="orb-code-id">{state.activeAddress}</span></p>
      </section>

      <section className="orb-panel" aria-labelledby="ap-decision-h">
        <h2 id="ap-decision-h">Decision</h2>
        <p className="orb-muted">
          Approve sends <code className="orb-mono">approve=true</code>; Reject sends <code className="orb-mono">approve=false</code> and invalidates unused authorization.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="ap-history-h">
        <h2 id="ap-history-h">History</h2>
        {history.length === 0 ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          <ul className="orb-stack-8">
            {history.map((item) => (
              <li key={item.intent.id}>
                <Link href={`/app/transfers/${item.intent.id}`}>{item.intent.id}</Link> - {item.intent.status}
              </li>
            ))}
          </ul>
        )}
      </section>
    </WorkspaceFrame>
  );
}

export function RecoveryView() {
  const { state, guard, prepareIntentOperation } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const scoped = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const eligible = scoped.filter((i) => i.recovery.claims.some((c) => c.state === "RECOVERABLE"));
  const reclaimedHistory = scoped.filter((i) => i.intent.status === "RECLAIMED");

  const isClaimBeneficiary =
    eligible.length > 0
      ? eligible.some((i) => i.beneficiary.toLowerCase() === state.activeAddress.toLowerCase())
      : state.mode !== "TESTNET" &&
        state.activeAddress.toLowerCase() === FIXTURE_IDS.sepoliaBeneficiary;
  const retryGuard = guard("retry", {
    expectedNetwork: "eip155:11155111",
    isBeneficiaryWallet: isClaimBeneficiary,
    bypassPause: true,
  });
  const reclaimGuard = guard("reclaim", {
    expectedNetwork: "eip155:11155111",
    isBeneficiaryWallet: isClaimBeneficiary,
    bypassPause: true,
  });

  return (
    <WorkspaceFrame
      title="Recovery"
      description="Only a funded claim can be reclaimed. The original bridge transfer stays final."
    >
      {feedback && !feedback.allowed ? <GuardedActionNotice guardResult={feedback} /> : null}
      <GuardedActionNotice guardResult={reclaimGuard} />

      <section className="orb-panel" aria-labelledby="rec-eligible-h">
        <h2 id="rec-eligible-h">Eligible claims</h2>
        {state.simulatedState === "empty" || eligible.length === 0 ? (
          <p className="orb-muted">{EMPTY_STATE_COPY.claims}</p>
        ) : (
          <div className="orb-stack-16">
            {eligible.map((item) => (
              <div key={item.intent.id} className="orb-panel" style={{ padding: "var(--orb-space-16)" }}>
                <p>{item.recovery.reason}</p>
                <p className="orb-num">Claim remaining: {formatAtomicAmount(item.claimRemaining, 6)} USDC ({item.claimRemaining})</p>
                <p className="orb-code-id">Beneficiary: {item.beneficiary}</p>
                <div className="orb-row-wrap">
                  <button
                    type="button"
                    className="orb-btn orb-btn-secondary"
                    disabled={!retryGuard.allowed || !item.recovery.mayRetry}
                    onClick={() => setFeedback(prepareIntentOperation(item.intent.id, "RETRY"))}
                  >
                    Retry deposit
                  </button>
                  <button
                    type="button"
                    className="orb-btn orb-btn-primary"
                    disabled={!reclaimGuard.allowed || !item.recovery.mayReclaim}
                    onClick={() => setFeedback(prepareIntentOperation(item.intent.id, "RECLAIM"))}
                  >
                    Reclaim funds
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="rec-amount-h">
        <h2 id="rec-amount-h">Amount</h2>
        <p className="orb-muted">
          No partial payout, recipient edit, token substitution, or fee deduction is permitted on funded vault claims.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="rec-ben-h">
        <h2 id="rec-ben-h">Beneficiary</h2>
        <p>
          Active wallet must match the immutable destination beneficiary EOA on <code className="orb-mono">eip155:11155111</code>.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="rec-exc-h">
        <h2 id="rec-exc-h">Exceptions</h2>
        <p className="orb-muted">
          A retry transaction that reverts before emitting an action result preserves the underlying funded claim and attempt sequence.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="rec-hist-h">
        <h2 id="rec-hist-h">History</h2>
        {reclaimedHistory.length === 0 ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          <ul className="orb-stack-8">
            {reclaimedHistory.map((item) => (
              <li key={item.intent.id}>
                <Link href={`/app/transfers/${item.intent.id}`}>{item.intent.id}</Link> - Reclaimed on destination
              </li>
            ))}
          </ul>
        )}
      </section>
    </WorkspaceFrame>
  );
}

function downloadJsonSnapshot(filename: string, payload: unknown, onDone: () => void) {
  try {
    const json = JSON.stringify(payload, null, 2);
    const blob = new Blob([json], { type: "application/json;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = filename;
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    URL.revokeObjectURL(url);
  } catch {
    // Non-DOM fallback
  } finally {
    onDone();
  }
}

export function LedgerView() {
  const { state, guard, setToast } = useTreasury();
  const entries = state.ledger.filter((e) => e.treasuryId === state.activeTreasuryId);
  const reportGuard = guard("reports", { isWrite: false });

  return (
    <WorkspaceFrame
      title="Reconciliation"
      description="Compare actual movements and fees in each asset."
    >
      <section className="orb-panel" aria-labelledby="led-asset-h">
        <h2 id="led-asset-h">Asset</h2>
        <p className="orb-muted">
          Postings remain isolated per asset. Balances never combine currencies.
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="led-totals-h">
        <h2 id="led-totals-h">Totals</h2>
        <p className="orb-num">Snapshot entries: {entries.length} · As of {state.lastObservedAt}</p>
      </section>

      <section className="orb-panel" aria-labelledby="led-entries-h">
        <h2 id="led-entries-h">Entries</h2>
        {state.simulatedState === "empty" || entries.length === 0 ? (
          <p className="orb-muted">{EMPTY_STATE_COPY.ledger}</p>
        ) : (
          <div className="orb-table-wrap" tabIndex={0} role="region" aria-label="Ledger postings">
            <table className="orb-table">
              <thead>
                <tr>
                  <th scope="col">Asset</th>
                  <th scope="col">Debit</th>
                  <th scope="col">Credit</th>
                  <th scope="col">Amount</th>
                  <th scope="col">Occurred at</th>
                </tr>
              </thead>
              <tbody>
                {entries.map((entry) => (
                  <tr key={entry.id}>
                    <td><span className="orb-code-id">{entry.asset}</span></td>
                    <td>{entry.debit}</td>
                    <td>{entry.credit}</td>
                    <td className="orb-num">{entry.amount}</td>
                    <td className="orb-num">{entry.occurredAt}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="led-disc-h">
        <h2 id="led-disc-h">Discrepancies</h2>
        <p className="orb-muted">Zero open discrepancies in current fixture snapshot.</p>
      </section>

      <section className="orb-panel" aria-labelledby="led-exp-h">
        <h2 id="led-exp-h">Export</h2>
        <p className="orb-muted">Download a private report for this treasury. Store it securely.</p>
        <GuardedActionNotice guardResult={reportGuard} />
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={!reportGuard.allowed}
            onClick={() =>
              downloadJsonSnapshot("orbitra-ledger-report.json", buildReportSnapshot(state), () =>
                setToast(TOAST_COPY.downloaded)
              )
            }
          >
            Download report
          </button>
        </div>
      </section>
    </WorkspaceFrame>
  );
}

export function AuditView() {
  const { state, guard, setToast } = useTreasury();
  const events = state.audit.filter((e) => e.treasuryId === state.activeTreasuryId);
  const auditGuard = guard("audit", { isWrite: false });

  return (
    <WorkspaceFrame
      title="Audit history"
      description="Inspect who authorized each change and which evidence supports it."
    >
      <GuardedActionNotice guardResult={auditGuard} />

      <section className="orb-panel" aria-labelledby="aud-actor-h">
        <h2 id="aud-actor-h">Actor</h2>
        {state.simulatedState === "empty" || events.length === 0 ? (
          <p className="orb-muted">{SCREEN_STATES.empty}</p>
        ) : (
          <div className="orb-table-wrap" tabIndex={0} role="region" aria-label="Audit events">
            <table className="orb-table">
              <thead>
                <tr>
                  <th scope="col">Actor</th>
                  <th scope="col">Kind</th>
                  <th scope="col">Occurred at</th>
                  <th scope="col">Digest</th>
                  <th scope="col">Trace ID</th>
                </tr>
              </thead>
              <tbody>
                {events.map((ev) => (
                  <tr key={ev.id}>
                    <td>{ev.actor}</td>
                    <td>{ev.kind}</td>
                    <td className="orb-num">{ev.occurredAt}</td>
                    <td><span className="orb-code-id">{ev.digest}</span></td>
                    <td><span className="orb-code-id">{ev.traceId}</span></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="orb-panel" aria-labelledby="aud-time-h">
        <h2 id="aud-time-h">Time</h2>
        <p className="orb-num">Snapshot timestamp: {state.lastObservedAt}</p>
      </section>

      <section className="orb-panel" aria-labelledby="aud-ver-h">
        <h2 id="aud-ver-h">Version</h2>
        <p className="orb-muted">Append-only hash-chained audit records linked to policy digests.</p>
      </section>

      <section className="orb-panel" aria-labelledby="aud-trace-h">
        <h2 id="aud-trace-h">Trace</h2>
        <p className="orb-muted">Every entry preserves non-secret trace IDs for cross-system inspection.</p>
      </section>

      <section className="orb-panel" aria-labelledby="aud-exp-h">
        <h2 id="aud-exp-h">Export</h2>
        <p className="orb-muted">Download a private report for this treasury. Store it securely.</p>
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={!auditGuard.allowed}
            onClick={() =>
              downloadJsonSnapshot("orbitra-audit-report.json", buildReportSnapshot(state), () =>
                setToast(TOAST_COPY.downloaded)
              )
            }
          >
            Download audit
          </button>
        </div>
      </section>
    </WorkspaceFrame>
  );
}

export function SettingsView() {
  const { state, activeTreasury, guard, setTheme, toggleTreasuryPause, signOutSession } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const pauseGuard = guard("pause", { expectedNetwork: "stellar:testnet", bypassPause: true });
  const resumeGuard = guard("resume", { expectedNetwork: "stellar:testnet", bypassPause: true });

  return (
    <WorkspaceFrame
      title="Settings"
      description="Review session security and treasury controls."
    >
      {feedback && !feedback.allowed ? <GuardedActionNotice guardResult={feedback} /> : null}

      <section className="orb-panel" aria-labelledby="set-id-h">
        <h2 id="set-id-h">Identity</h2>
        <p>
          Role: <strong>{state.role}</strong> · Address:{" "}
          <span className="orb-code-id">{state.activeAddress}</span>
        </p>
      </section>

      <section className="orb-panel" aria-labelledby="set-theme-h">
        <h2 id="set-theme-h">Theme</h2>
        <div className="orb-field">
          <label htmlFor="set-theme-select" className="orb-label">Color theme</label>
          <select
            id="set-theme-select"
            className="orb-select"
            value={state.theme}
            onChange={(e) => setTheme(e.target.value as "ember" | "light")}
          >
            <option value="ember">Ember</option>
            <option value="light">Light</option>
          </select>
        </div>
        <div>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            onClick={() =>
              setTheme(state.theme === "light" ? "ember" : "light")
            }
          >
            Change theme
          </button>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="set-pause-h">
        <h2 id="set-pause-h">Pause</h2>
        <GuardedActionNotice guardResult={pauseGuard} />
        <p className="orb-muted">
          Pausing stops new quotes, intents, and dispatches while leaving funded beneficiary recovery claims usable.
        </p>
        <div className="orb-row-wrap">
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={!pauseGuard.allowed || Boolean(activeTreasury?.paused)}
            onClick={() => setFeedback(toggleTreasuryPause(true))}
          >
            Pause transfers
          </button>
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={!resumeGuard.allowed || !activeTreasury?.paused}
            onClick={() => setFeedback(toggleTreasuryPause(false))}
          >
            Resume transfers
          </button>
        </div>
      </section>

      <section className="orb-panel" aria-labelledby="set-sess-h">
        <h2 id="set-sess-h">Session</h2>
        <p className="orb-muted">
          Signing out clears local session credentials and unsigned transaction preparations.
        </p>
        <div>
          <button type="button" className="orb-btn orb-btn-secondary" onClick={signOutSession}>
            Sign out
          </button>
        </div>
      </section>

      <R3OrgSettingsPanel />
    </WorkspaceFrame>
  );
}
