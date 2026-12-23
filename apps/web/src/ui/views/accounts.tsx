"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import {
  FIXTURE_IDS,
  SCREEN_STATES,
  formatAtomicAmount,
  resolveAssetDisplay,
  useTreasury,
  type ActionGuardResult,
  type NetworkId,
} from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { Asset, StatusNotice, Button, Card, CardHead, Chain, Field, Icon, Kv, Pill, Table } from "../primitives";
import { useLocalDefault } from "./environment-values";

interface ConnectedWalletScope {
  network: NetworkId;
  ecosystem: "stellar" | "evm";
  address: string;
  providerName?: string;
}

interface LinkFeedbackNotice {
  tone: "success" | "warn";
  message: string;
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : null;
}

function readFirstString(record: Record<string, unknown> | null, keys: string[]): string | null {
  if (!record) return null;
  for (const key of keys) {
    const value = record[key];
    if (typeof value === "string" && value.trim()) return value.trim();
  }
  return null;
}

function truncateAddress(address: string): string {
  const trimmed = address.trim();
  if (trimmed.length <= 14) return trimmed;
  return `${trimmed.slice(0, 6)}...${trimmed.slice(-4)}`;
}

function normalizeNetwork(raw: unknown): NetworkId | null {
  if (typeof raw !== "string") return null;
  const lower = raw.trim().toLowerCase();
  if (lower === "stellar:testnet" || lower === "stellar" || lower.startsWith("stellar:")) {
    return "stellar:testnet";
  }
  if (
    lower === "eip155:11155111" ||
    lower === "evm" ||
    lower === "sepolia" ||
    lower.startsWith("eip155:")
  ) {
    return "eip155:11155111";
  }
  return null;
}

function addressMatchesNetwork(address: string, network: NetworkId): boolean {
  const trimmed = address.trim();
  if (!trimmed) return false;
  return network === "stellar:testnet" ? trimmed.startsWith("G") : trimmed.startsWith("0x");
}

function extractScopeFromObject(
  scopeObj: Record<string, unknown>,
  fallbackNetwork?: NetworkId | null,
): ConnectedWalletScope | null {
  if (scopeObj.connected === false) return null;
  const address = readFirstString(scopeObj, ["address", "publicKey", "account", "activeAddress"]);
  if (!address) return null;
  const resolvedNet =
    normalizeNetwork(scopeObj.network) ??
    normalizeNetwork(scopeObj.networkId) ??
    normalizeNetwork(scopeObj.caip2) ??
    normalizeNetwork(scopeObj.ecosystem) ??
    fallbackNetwork ??
    (address.startsWith("G")
      ? "stellar:testnet"
      : address.startsWith("0x")
        ? "eip155:11155111"
        : null);
  if (!resolvedNet || !addressMatchesNetwork(address, resolvedNet)) return null;
  return {
    network: resolvedNet,
    ecosystem: resolvedNet === "stellar:testnet" ? "stellar" : "evm",
    address,
    providerName: readFirstString(scopeObj, ["providerName", "walletName", "providerId"]) ?? undefined,
  };
}

function readWalletControllerActiveScope(
  treasury: unknown,
  activeNetwork: NetworkId | undefined,
  activeAddress: string | undefined,
): ConnectedWalletScope | null {
  const treasuryRec = asRecord(treasury);
  const stateRec = asRecord(treasuryRec?.state);
  const controllerRec = asRecord(
    treasuryRec?.walletController ?? stateRec?.walletController ?? treasuryRec?.wallet ?? stateRec?.wallet,
  );

  if (controllerRec) {
    let snapRec: Record<string, unknown> | null = controllerRec;
    if (typeof controllerRec.getSnapshot === "function") {
      snapRec = asRecord((controllerRec.getSnapshot as () => unknown)()) ?? controllerRec;
    }
    const activeScopeObj = asRecord(snapRec?.activeScope ?? controllerRec.activeScope);
    if (activeScopeObj) {
      const extracted = extractScopeFromObject(activeScopeObj);
      if (extracted) return extracted;
    }
  }

  if (activeNetwork && activeAddress && addressMatchesNetwork(activeAddress, activeNetwork)) {
    return {
      network: activeNetwork,
      ecosystem: activeNetwork === "stellar:testnet" ? "stellar" : "evm",
      address: activeAddress.trim(),
    };
  }
  return null;
}

function readGuardMessage(result: ActionGuardResult): string | null {
  const rec = asRecord(result);
  return readFirstString(rec, ["message", "reason", "detail", "summary"]);
}

export function AccountsView() {
  const treasury = useTreasury();
  const { state, guard, linkAccountAddressAsync, unlinkAccountAddress, openWalletPicker } = treasury;
  const [address, setAddress] = useLocalDefault(state.mode, FIXTURE_IDS.stellarOperator);
  const [network, setNetwork] = useState<NetworkId>("stellar:testnet");
  const [unlinkReason, setUnlinkReason] = useState("Account rotated");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);
  const [linkNotice, setLinkNotice] = useState<LinkFeedbackNotice | null>(null);
  const [linking, setLinking] = useState(false);
  const [unlinkingId, setUnlinkingId] = useState<string | null>(null);

  const activeWalletScope = readWalletControllerActiveScope(
    treasury,
    state.activeNetwork,
    state.activeAddress,
  );
  const matchingWalletScope =
    activeWalletScope && activeWalletScope.network === network ? activeWalletScope : null;
  const connectedScopeNetwork = activeWalletScope?.network ?? null;
  const connectedScopeAddress = activeWalletScope?.address ?? "";

  useEffect(() => {
    if (!connectedScopeAddress || connectedScopeNetwork !== network) return;
    setAddress((current) => {
      const trimmed = current.trim();
      if (!trimmed || !addressMatchesNetwork(trimmed, network)) {
        return connectedScopeAddress;
      }
      return current;
    });
  }, [connectedScopeAddress, connectedScopeNetwork, network]);

  const scopedAccounts = state.accounts.filter((a) => a.treasuryId === state.activeTreasuryId);
  const scopedBalances = state.balances.filter((b) => b.observation.treasuryId === state.activeTreasuryId);
  const linkGuard = guard("linkAccount", { expectedNetwork: network });
  const unlinkGuard = guard("unlink", { expectedNetwork: "stellar:testnet" });
  const none = state.simulatedState === "empty" || scopedAccounts.length === 0;
  const isSepoliaSelected = network === "eip155:11155111";

  function handleNetworkChange(nextNetwork: NetworkId) {
    setNetwork(nextNetwork);
    setLinkNotice(null);
    if (activeWalletScope && activeWalletScope.network === nextNetwork) {
      setAddress(activeWalletScope.address);
      return;
    }
    setAddress((current) => {
      const trimmed = current.trim();
      if (trimmed && addressMatchesNetwork(trimmed, nextNetwork)) return current;
      if (state.mode === "LOCAL") {
        return nextNetwork === "eip155:11155111"
          ? FIXTURE_IDS.sepoliaBeneficiary
          : FIXTURE_IDS.stellarOperator;
      }
      return "";
    });
  }

  async function handleLinkAccount() {
    if (linking || !linkGuard.allowed) return;
    const targetAddress = address.trim();
    setLinking(true);
    setLinkNotice(null);
    try {
      const res = await linkAccountAddressAsync(targetAddress, network);
      setFeedback(res);
      const detail = readGuardMessage(res);
      if (res.allowed) {
        setLinkNotice({
          tone: "success",
          message:
            detail ??
            (isSepoliaSelected
              ? `Sepolia EOA linked for ${truncateAddress(targetAddress)} via EIP-1193 SIWE.`
              : `Stellar account linked for ${truncateAddress(targetAddress)} via SEP-10.`),
        });
      } else {
        setLinkNotice({
          tone: "warn",
          message: detail ?? "Account linking was blocked or rejected.",
        });
      }
    } catch (error) {
      setLinkNotice({
        tone: "warn",
        message: error instanceof Error ? error.message : "Account linking failed while verifying wallet ownership.",
      });
    } finally {
      setLinking(false);
    }
  }

  async function handleUnlinkAccount(accountId: string) {
    if (unlinkingId || !unlinkGuard.allowed) return;
    setUnlinkingId(accountId);
    try {
      const res = await Promise.resolve(unlinkAccountAddress(accountId, unlinkReason));
      setFeedback(res);
    } catch (error) {
      setLinkNotice({
        tone: "warn",
        message: error instanceof Error ? error.message : "Failed to unlink account.",
      });
    } finally {
      setUnlinkingId(null);
    }
  }

  const alreadyPreFilled = Boolean(
    matchingWalletScope && address.trim().toLowerCase() === matchingWalletScope.address.toLowerCase(),
  );

  return (
    <AppFrame
      title="Accounts"
      description="Check account control and the age of each balance."
      actions={
        <Link className="btn" href="/app/onboarding">
          Onboarding <Icon name="arrow" />
        </Link>
      }
    >
      {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}
      {scopedBalances.some((b) => b.stale) ? (
        <StatusNotice kind="stale" nextStep="Refresh observations before linking or signing.">
          One or more account balances are older than the freshness window.
        </StatusNotice>
      ) : null}
      <div className="app-split">
        <div className="stack">
          <Card className="table-card flush" aria-labelledby="acc-bindings-h">
            <div className="card-heading">
              <h3 id="acc-bindings-h">Bindings</h3>
              <Pill tone="info">{none ? 0 : scopedAccounts.length} linked</Pill>
            </div>
            {none ? (
              <p className="small" style={{ padding: "0 20px 20px" }}>{SCREEN_STATES.empty}</p>
            ) : (
              <Table
                label="Account bindings"
                heads={["Network", "Address", "Status", "Action"]}
                rows={scopedAccounts.map((acc) => [
                  <Chain key="n" name={acc.network} />,
                  <span key="a" className="mono">{acc.address}</span>,
                  <Pill key="s" tone={acc.enabled ? "success" : ""}>{acc.enabled ? "Enabled" : "Unlinked"}</Pill>,
                  <Button
                    key="u"
                    size="s"
                    variant="danger"
                    disabled={!unlinkGuard.allowed || !acc.enabled || unlinkingId === acc.id}
                    onClick={() => void handleUnlinkAccount(acc.id)}
                  >
                    {unlinkingId === acc.id ? "Unlinking..." : "Unlink account"}
                  </Button>,
                ])}
              />
            )}
          </Card>

          <Card aria-labelledby="acc-obs-h">
            <CardHead title={<span id="acc-obs-h">Observations</span>} />
            {scopedBalances.length === 0 ? (
              <p className="small">{SCREEN_STATES.empty}</p>
            ) : (
              <>
                <Table
                  label="Native asset balances"
                  heads={["Asset", "Available", "Held", "In flight", "Observed"]}
                  rows={scopedBalances.map((b) => {
                    const meta = resolveAssetDisplay(b.observation.asset);
                    const netLabel = b.observation.asset.startsWith("eip155:")
                      ? "Sepolia"
                      : "Stellar";
                    return [
                      <div key="a" className="flex" style={{ gap: 8, alignItems: "center", flexWrap: "wrap" }}>
                        <Asset symbol={meta.symbol} />
                        <span className="small">
                          {netLabel} ({meta.decimals} dp)
                        </span>
                      </div>,
                      <span key="v" className="num">{formatAtomicAmount(b.available, meta.decimals)}</span>,
                      <span key="h" className="num">{formatAtomicAmount(b.held, meta.decimals)}</span>,
                      <span key="f" className="num">{formatAtomicAmount(b.inFlight, meta.decimals)}</span>,
                      <span key="o" className="small">
                        Height <span className="num">{b.observation.height}</span> - Observed{" "}
                        <span className="num">{b.observation.observed}</span> at {b.observation.observedAt}
                      </span>,
                    ];
                  })}
                />
                <p className="small" style={{ marginTop: 15 }}>
                  Balances shown in native units (ORBAX and Sepolia USDC: 6 decimals; Stellar USDC and ORBLZ: 7 decimals) with observation heights.
                </p>
              </>
            )}
          </Card>
        </div>

        <div className="stack">
          <Card>
            <div className="card-heading">
              <h3>Link account</h3>
              <Pill tone="info">{isSepoliaSelected ? "EIP-1193 SIWE" : "Stellar SEP-10"}</Pill>
            </div>
            <div className="stack">
              <GuardedNotice guardResult={linkGuard} />
              <Field label="Network" htmlFor="acc-net">
                <select
                  id="acc-net"
                  value={network}
                  onChange={(e) => handleNetworkChange(e.target.value as NetworkId)}
                >
                  <option value="stellar:testnet">stellar:testnet (Stellar Testnet - SEP-10)</option>
                  <option value="eip155:11155111">eip155:11155111 (Sepolia EVM - EIP-1193 SIWE)</option>
                </select>
              </Field>
              <p className="small" style={{ margin: 0 }}>
                {isSepoliaSelected
                  ? "Sepolia linking uses an EIP-1193 SIWE (Sign-In with Ethereum) challenge-verify flow on eip155:11155111 without replacing your primary Stellar SEP-10 session."
                  : "Stellar Testnet linking binds a Stellar G account on stellar:testnet (Test SDF Network ; September 2015) using SEP-10 verification."}
              </p>
              <Field
                label={isSepoliaSelected ? "Verified Sepolia EOA address" : "Verified Stellar G address"}
                htmlFor="acc-addr"
              >
                <input
                  id="acc-addr"
                  placeholder={isSepoliaSelected ? "0x..." : "G..."}
                  value={address}
                  onChange={(e) => setAddress(e.target.value)}
                />
              </Field>
              {matchingWalletScope ? (
                <div className="flex wraprow" style={{ alignItems: "center", gap: 8 }}>
                  <Button
                    size="s"
                    disabled={alreadyPreFilled}
                    onClick={() => setAddress(matchingWalletScope.address)}
                  >
                    {alreadyPreFilled
                      ? `Pre-filled (${truncateAddress(matchingWalletScope.address)})`
                      : `Pre-fill from connected ${isSepoliaSelected ? "Sepolia" : "Stellar"} wallet`}
                  </Button>
                </div>
              ) : (
                <div className="flex wraprow" style={{ alignItems: "center", gap: 8 }}>
                  <Button size="s" onClick={openWalletPicker}>
                    Open top-left wallet picker
                  </Button>
                </div>
              )}
              <Button
                variant="primary"
                disabled={!linkGuard.allowed || linking}
                onClick={() => void handleLinkAccount()}
              >
                {linking
                  ? isSepoliaSelected
                    ? "Verifying SIWE link..."
                    : "Linking Stellar account..."
                  : isSepoliaSelected
                    ? "Link Sepolia EOA (SIWE)"
                    : "Link Stellar account (SEP-10)"}
              </Button>
              {linkNotice ? (
                <div role="status" aria-live="polite" className="flex wraprow" style={{ alignItems: "center", gap: 8 }}>
                  <Pill tone={linkNotice.tone}>{linkNotice.tone === "success" ? "Linked" : "Notice"}</Pill>
                  <span className="small">{linkNotice.message}</span>
                </div>
              ) : null}
              <Field label="Unlink reason" htmlFor="acc-unlink-reason">
                <input id="acc-unlink-reason" value={unlinkReason} onChange={(e) => setUnlinkReason(e.target.value)} />
              </Field>
            </div>
          </Card>
          <Card aria-labelledby="acc-signing-h">
            <CardHead title={<span id="acc-signing-h">Signing capability</span>} />
            <Kv label="Session">{state.sessionAuthenticated ? "Verified" : "Disconnected"}</Kv>
            <Kv label="Role">{state.role}</Kv>
            <Kv label="Active wallet scope">
              {activeWalletScope ? (
                <span>
                  <code>{activeWalletScope.network}</code>{" "}
                  <span className="mono">{truncateAddress(activeWalletScope.address)}</span>
                </span>
              ) : (
                "None connected"
              )}
            </Kv>
            <Kv label="Source authority">Soroban contract</Kv>
            <Kv label="Destination beneficiary">Linked address</Kv>
            <p className="small" style={{ marginTop: 12 }}>
              Primary login uses single-key Stellar Testnet SEP-10 accounts. Sepolia EOAs are linked separately through EIP-1193 SIWE challenge-verify without replacing your Stellar session.
            </p>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
