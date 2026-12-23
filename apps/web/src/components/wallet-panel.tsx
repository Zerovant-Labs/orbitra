"use client";

import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTreasury } from "../client";
import { Dialog, Icon, Pill, Button } from "../ui/primitives";
import {
  defaultStellarCandidates,
  ensureSharedWalletInitialized,
  getSharedWalletController,
  OrbitraWalletController,
  STELLAR_WALLET_CHOICE_META,
  walletConnectProjectId,
  type SanitizedWalletCandidate,
  type StellarWalletId,
  type WalletControllerSnapshot,
} from "../wallet-controller";

export const INITIAL_WALLET_SNAPSHOT: WalletControllerSnapshot = {
  status: "IDLE",
  scopeEpoch: 0,
  candidates: [],
  activeScope: null,
  unsignedPreparation: null,
  inFlightEvidence: [],
  lastError: null,
};

function walletChoiceSubtitle(
  candidate: SanitizedWalletCandidate,
  busy: boolean
): string {
  if (busy) {
    return candidate.transport === "walletconnect"
      ? "Opening QR pairing modal... Approve Stellar Testnet in your phone wallet."
      : "Opening wallet... Approve the connection request or pick another wallet.";
  }
  if (candidate.ecosystem === "stellar") {
    const meta = STELLAR_WALLET_CHOICE_META[candidate.id as StellarWalletId];
    if (candidate.id === "wallet_connect") {
      return meta?.tagline ?? "Varial, LOBSTR or Scopuly app on your phone over WalletConnect.";
    }
    if (candidate.transport === "web-popup") {
      return meta?.tagline ?? "Web wallet in a popup";
    }
    return candidate.installed
      ? `${meta?.tagline ?? "Browser extension"} · detected`
      : `${meta?.tagline ?? "Browser extension"} · check extension`;
  }
  return candidate.rdns
    ? "Ethereum Sepolia (EIP-6963 browser extension)"
    : "Ethereum Sepolia injected EVM wallet";
}

function StaticWalletMark({ id }: { id: string }) {
  switch (id) {
    case "varial":
      return (
        <svg viewBox="0 0 24 24" width={20} height={20} aria-hidden="true">
          <rect width="24" height="24" rx="6" fill="#ff7a45" fillOpacity="0.16" />
          <path d="M6.5 6.5L12 18L17.5 6.5h-2.7L12 12.6L9.2 6.5H6.5z" fill="#ff7a45" />
        </svg>
      );
    case "lobstr":
      return (
        <svg viewBox="0 0 24 24" width={20} height={20} aria-hidden="true">
          <rect width="24" height="24" rx="6" fill="#2b7fff" fillOpacity="0.16" />
          <circle cx="12" cy="12" r="5.5" fill="none" stroke="#3b82f6" strokeWidth="2.2" />
          <circle cx="12" cy="12" r="2" fill="#3b82f6" />
        </svg>
      );
    case "xbull":
      return (
        <svg viewBox="0 0 24 24" width={20} height={20} aria-hidden="true">
          <rect width="24" height="24" rx="6" fill="#f59e0b" fillOpacity="0.16" />
          <path d="M7 7l5 5 5-5M7 17l5-5 5 5" stroke="#f59e0b" strokeWidth="2" strokeLinecap="round" fill="none" />
        </svg>
      );
    case "hana":
      return (
        <svg viewBox="0 0 24 24" width={20} height={20} aria-hidden="true">
          <rect width="24" height="24" rx="6" fill="#ec4899" fillOpacity="0.16" />
          <path d="M8 6.5v11M16 6.5v11M8 12h8" stroke="#ec4899" strokeWidth="2.2" strokeLinecap="round" fill="none" />
        </svg>
      );
    case "albedo":
      return (
        <svg viewBox="0 0 24 24" width={20} height={20} aria-hidden="true">
          <rect width="24" height="24" rx="6" fill="#a855f7" fillOpacity="0.16" />
          <path d="M12 5.5l5.5 13h-2.4l-1.1-2.8H10L8.9 18.5H6.5L12 5.5zm0 4.3l-1.3 3.7h2.6L12 9.8z" fill="#a855f7" />
        </svg>
      );
    case "wallet_connect":
      return (
        <svg viewBox="0 0 24 24" width={20} height={20} aria-hidden="true">
          <rect width="24" height="24" rx="6" fill="#3b99fc" fillOpacity="0.16" />
          <path d="M7.5 10.2c2.5-2.5 6.5-2.5 9 0l.3.3-1 1-.3-.3c-1.9-1.9-5.1-1.9-7 0l-.3.3-1-1 .3-.3zm10.2 1.9l.9.9-3.9 3.9-.9-.9-1.8-1.8-1.8 1.8-.9.9-3.9-3.9.9-.9 3 3 1.8-1.8.9-.9.9.9 1.8 1.8 3-3z" fill="#3b99fc" />
        </svg>
      );
    default:
      return <Icon name="wallet" size={18} />;
  }
}

function WalletCandidateRow({
  candidate,
  connectedId,
  busyId,
  disabled,
  onPick,
}: {
  candidate: SanitizedWalletCandidate;
  connectedId?: string;
  busyId: string | null;
  disabled: boolean;
  onPick: (c: SanitizedWalletCandidate) => void;
}) {
  const isStellar = candidate.ecosystem === "stellar";
  const stellarMeta = isStellar
    ? STELLAR_WALLET_CHOICE_META[candidate.id as StellarWalletId]
    : undefined;
  const iconSrc = candidate.iconDataUri || null;
  const isConnected = connectedId === candidate.id;
  const isBusy = busyId === candidate.id;

  return (
    <button
      type="button"
      className="wallet-choice"
      disabled={disabled}
      aria-busy={isBusy}
      data-wallet={candidate.id}
      onClick={() => onPick(candidate)}
    >
      <span className="wallet-icon" aria-hidden="true">
        {iconSrc ? (
          <img
            src={iconSrc}
            alt=""
            width={24}
            height={24}
            style={{ borderRadius: 6 }}
          />
        ) : (
          <StaticWalletMark id={candidate.id} />
        )}
      </span>
      <span className="wallet-meta">
        <strong>
          <span>{candidate.label}</span>
          {isConnected ? <Pill tone="success">Connected</Pill> : null}
          {!isStellar ? <Pill tone="info">Sepolia</Pill> : null}
          {candidate.transport === "walletconnect" ? <Pill tone="brand">Mobile QR</Pill> : null}
        </strong>
        <small>{walletChoiceSubtitle(candidate, isBusy)}</small>
        {stellarMeta?.phoneApps ? (
          <span className="wallet-phone-strip" aria-label="Supported mobile Stellar wallets">
            {stellarMeta.phoneApps.map((app) => (
              <img
                key={app.name}
                src={app.icon}
                alt={app.name}
                title={app.name}
                width={18}
                height={18}
              />
            ))}
          </span>
        ) : null}
      </span>
      <Icon name="arrow" size={16} />
    </button>
  );
}

export function WalletPickerBody({
  controller,
  onConnected,
  onWalletConnectPendingChange,
}: {
  controller?: OrbitraWalletController | null;
  onConnected?: (address: string, ecosystem: "stellar" | "evm") => void;
  onWalletConnectPendingChange?: (pending: boolean) => void;
}) {
  const ctrlRef = useRef<OrbitraWalletController | null>(null);
  const connectSeqRef = useRef(0);
  const [snap, setSnap] = useState<WalletControllerSnapshot>(() =>
    controller
      ? controller.getSnapshot()
      : { ...INITIAL_WALLET_SNAPSHOT, candidates: defaultStellarCandidates() }
  );
  const [busyId, setBusyId] = useState<string | null>(null);

  useEffect(() => {
    const resolved = controller ?? getSharedWalletController();
    ctrlRef.current = resolved;
    let cancelled = false;
    const unsub = resolved.subscribe((next) => {
      if (!cancelled) setSnap(next);
    });
    setSnap(resolved.getSnapshot());
    void ensureSharedWalletInitialized().then((ready) => {
      if (!cancelled) {
        ctrlRef.current = ready;
        setSnap(ready.getSnapshot());
      }
    });
    return () => {
      cancelled = true;
      unsub();
      ctrlRef.current = null;
    };
  }, [controller]);

  async function handleConnect(candidate: SanitizedWalletCandidate) {
    const resolved = ctrlRef.current;
    if (!resolved) return;
    const seq = ++connectSeqRef.current;
    const isWc = candidate.transport === "walletconnect";
    setBusyId(candidate.id);
    if (isWc) onWalletConnectPendingChange?.(true);
    try {
      const scope = await resolved.connect(candidate.ecosystem, candidate.id);
      if (connectSeqRef.current === seq && scope.networkMatched) {
        onConnected?.(scope.address, scope.ecosystem);
      }
    } catch {
      // Typed non-sensitive error captured in snapshot.lastError.
    } finally {
      if (isWc) onWalletConnectPendingChange?.(false);
      if (connectSeqRef.current === seq) {
        setBusyId(null);
      }
    }
  }

  function handleCancelConnect() {
    connectSeqRef.current += 1;
    onWalletConnectPendingChange?.(false);
    ctrlRef.current?.cancelConnect();
    setBusyId(null);
  }

  // Only wallets this browser actually has; detection is asynchronous and the list updates as they announce.
  const usable = snap.candidates.filter((c) => c.installed || c.id === snap.activeScope?.candidateId);
  const stellarWallets = usable.filter((c) => c.ecosystem === "stellar");
  const evmWallets = usable.filter((c) => c.ecosystem === "evm");
  const hasWcProject = walletConnectProjectId() !== null;
  const connectedId = snap.activeScope?.candidateId;

  return (
    <div className="wallet-picker-stack">
      {snap.inFlightEvidence.length > 0 ? (
        <div role="alert" className="alert warn">
          <strong>Do not send again. Checking the original transaction.</strong>{" "}
          {snap.inFlightEvidence.some((e) => e.originMismatch)
            ? "Active wallet or network differs from the original submission."
            : "Awaiting final ledger reconciliation."}
        </div>
      ) : null}

      {snap.status === "WRONG_NETWORK" && snap.activeScope ? (
        <div role="alert" className="alert warn">
          Switch your wallet to <code>{snap.activeScope.expectedNetworkId}</code> before signing.
        </div>
      ) : null}

      {snap.lastError ? (
        <div role="alert" className="alert warn">
          {snap.lastError.message}
        </div>
      ) : null}

      {snap.activeScope ? (
        <div className="card tight" style={{ padding: "12px 14px" }}>
          <div className="between wraprow" style={{ gap: 10 }}>
            <div style={{ minWidth: 0 }}>
              <div className="flex" style={{ gap: 8 }}>
                <Pill tone={snap.activeScope.networkMatched ? "success" : "warn"}>
                  {snap.activeScope.networkId}
                </Pill>
                <span className="small">{snap.status}</span>
              </div>
              <div className="mono small" style={{ marginTop: 6, overflowWrap: "anywhere" }}>
                {snap.activeScope.address}
              </div>
            </div>
            <Button
              size="s"
              onClick={() => {
                void ctrlRef.current?.disconnect();
              }}
            >
              Disconnect
            </Button>
          </div>
        </div>
      ) : null}

      {busyId !== null ? (
        <div className="flex wraprow" style={{ justifyContent: "space-between" }}>
          <span className="small">Waiting for wallet confirmation...</span>
          <Button size="s" onClick={handleCancelConnect}>
            Cancel
          </Button>
        </div>
      ) : null}

      <div className="wallet-picker-section">
        <div className="wallet-picker-section-title">Stellar Testnet</div>
        {stellarWallets.map((w) => (
          <WalletCandidateRow
            key={w.id}
            candidate={w}
            connectedId={connectedId}
            busyId={busyId}
            disabled={busyId !== null}
            onPick={(c) => void handleConnect(c)}
          />
        ))}
        {stellarWallets.every((w) => w.id === "albedo" || w.id === "wallet_connect") ? (
          <p className="small">
            No Stellar extension detected.{" "}
            <a className="textlink" href="https://www.freighter.app/" target="_blank" rel="noopener noreferrer">Install Varial (formerly Freighter)</a>
          </p>
        ) : null}
        {!hasWcProject ? (
          <p className="small" style={{ marginTop: 2 }}>
            Mobile WalletConnect QR activates automatically when <code>NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID</code> is configured.
          </p>
        ) : null}
      </div>

      <div className="wallet-picker-section">
        <div className="wallet-picker-section-title">Ethereum Sepolia (EIP-6963)</div>
        {evmWallets.length > 0 ? (
          evmWallets.map((w) => (
            <WalletCandidateRow
              key={w.id}
              candidate={w}
              connectedId={connectedId}
              busyId={busyId}
              disabled={busyId !== null}
              onPick={(c) => void handleConnect(c)}
            />
          ))
        ) : (
          <p className="small">
            No Ethereum wallet detected.{" "}
            <a className="textlink" href="https://metamask.io/download/" target="_blank" rel="noopener noreferrer">Install MetaMask</a>{" "}
            or use Rabby or Coinbase Wallet.
          </p>
        )}
      </div>

      <p className="small">
        Testnet assets only. Orbitra never asks for a seed phrase or secret key, and validates signer and digest before submission.
      </p>
    </div>
  );
}

export function WalletPickerPanel({
  onConnected,
}: {
  onConnected?: (address: string, ecosystem: "stellar" | "evm") => void;
}) {
  const { walletController } = useTreasury();
  return (
    <section className="card" aria-labelledby="r3-wallet-picker-h">
      <div className="card-heading">
        <h2 id="r3-wallet-picker-h">Browser &amp; mobile wallets</h2>
      </div>
      <WalletPickerBody controller={walletController} onConnected={onConnected} />
    </section>
  );
}

/** The steps after connecting: network, ownership sign-in and account link. Uses the existing signing calls. */
function WalletSetupSteps() {
  const { state, walletController, activeTreasury, guard, issueWalletChallenge, verifyWalletSession, linkAccountAddressAsync } = useTreasury();
  const [busy, setBusy] = useState<"signin" | "link" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const scope = walletController?.getSnapshot().activeScope;
  const address = scope?.address ?? (state.walletConnected ? state.activeAddress : "");
  const network = state.activeNetwork;
  const matched = Boolean(address) && (scope?.networkMatched ?? true);
  const stellar = address.startsWith("G");
  const signedIn = state.sessionAuthenticated;
  const linked = state.accounts.some((a) => a.treasuryId === state.activeTreasuryId && a.enabled && a.address === address);
  const linkGuard = guard("linkAccount", { expectedNetwork: network });

  async function run(kind: "signin" | "link", work: () => Promise<{ allowed: boolean; reason?: string }>) {
    setBusy(kind);
    setError(null);
    try {
      const res = await work();
      if (!res.allowed) setError(res.reason ?? "The request was refused.");
    } catch (err) {
      setError(err instanceof Error ? err.message : "The request failed. Nothing was changed.");
    } finally {
      setBusy(null);
    }
  }

  const signIn = () =>
    run("signin", async () => {
      const ch = await issueWalletChallenge(address, "SEP10");
      if (!ch.guard.allowed) return ch.guard;
      return verifyWalletSession(address, "SEP10", ch.challengeId, ch.payload);
    });

  const steps: { title: string; done: boolean; detail: string; action?: ReactNode }[] = [
    { title: "Connect", done: Boolean(address), detail: address ? `${address.slice(0, 6)}...${address.slice(-4)}` : "Choose a wallet above." },
    { title: "Network", done: matched, detail: !address ? "Checked after you connect." : matched ? network : `Switch your wallet to ${network}.` },
    {
      title: "Sign in",
      done: signedIn,
      detail: signedIn ? `Signed in as ${state.role}.` : address && !stellar ? "Sign-in uses a Stellar wallet." : "Sign a message to prove you own the wallet. It moves no funds.",
      action: !signedIn && matched && stellar ? <Button size="s" disabled={busy !== null} onClick={() => void signIn()}>{busy === "signin" ? "Waiting for signature..." : "Sign in"}</Button> : null,
    },
    {
      title: "Link account",
      done: linked,
      detail: linked
        ? `Linked to ${activeTreasury?.name ?? "this treasury"}.`
        : !activeTreasury
          ? "Needs a treasury. Create one in Onboarding."
          : signedIn && !linkGuard.allowed
            ? (linkGuard.reason ?? "Your role cannot link accounts.")
            : "Adds this address to the active treasury.",
      action: !linked && matched && signedIn && activeTreasury && linkGuard.allowed ? (
        <Button size="s" disabled={busy !== null} onClick={() => void run("link", () => linkAccountAddressAsync(address, network))}>
          {busy === "link" ? "Waiting for signature..." : "Link this account"}
        </Button>
      ) : null,
    },
  ];

  return (
    <div aria-label="Wallet setup steps" role="group" >
      <ol className="wallet-steps">
        {steps.map((s, i) => (
          <li key={s.title} data-done={s.done || undefined}>
            <span className="wallet-step-num" aria-hidden="true">{s.done ? "\u2713" : i + 1}</span>
            <div>
              <b>{s.title}</b>
              <span className="sr-only">{s.done ? " (done)" : " (to do)"}</span>
              <p className="small">{s.detail}</p>
            </div>
            {s.action}
          </li>
        ))}
      </ol>
      {error ? <p className="small" role="alert">{error}</p> : null}
    </div>
  );
}

export function GlobalWalletPickerDialog({
  open,
  onClose,
  controller,
  onConnected,
}: {
  open: boolean;
  onClose: () => void;
  controller?: OrbitraWalletController | null;
  onConnected?: (address: string, ecosystem: "stellar" | "evm") => void;
}) {
  const [wcModalActive, setWcModalActive] = useState(false);

  useEffect(() => {
    if (!open) setWcModalActive(false);
  }, [open]);

  return (
    <Dialog
      open={open}
      suspended={wcModalActive}
      onClose={onClose}
      title="Connect a wallet"
      titleId="global-wallet-picker-title"
    >
      {/* Stays open after connecting so sign-in and linking happen in the same place. */}
      <WalletSetupSteps />
      <WalletPickerBody
        controller={controller}
        onWalletConnectPendingChange={setWcModalActive}
        onConnected={(addr, eco) => {
          setWcModalActive(false);
          onConnected?.(addr, eco);
        }}
      />
    </Dialog>
  );
}
