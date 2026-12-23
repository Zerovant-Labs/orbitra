"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import {
  FIXTURE_IDS,
  readLastOrgId,
  sanitizeReturnPath,
  useTreasury,
  type ActionGuardResult,
  type NetworkId,
} from "../../client";
import { R3OnboardingAccessPanel } from "../../components/r3-org-panels";
import { WalletPickerPanel } from "../../components/wallet-panel";
import { AppFrame, GuardedNotice } from "../app-shell";
import { Button, ButtonLink, StatusNotice, Card, CardHead, Field, FlowSteps, Icon, Kv, Pill } from "../primitives";
import { useLocalDefault } from "./environment-values";

interface ConnectedWalletScope {
  network: NetworkId;
  ecosystem: "stellar" | "evm";
  address: string;
}

interface StellarAddressOption {
  address: string;
  label: string;
}

type CreateStatusState =
  | { phase: "idle" }
  | { phase: "submitting"; message: string }
  | { phase: "succeeded"; message: string; contractId?: string }
  | { phase: "failed"; message: string };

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

function addressMatchesNetwork(address: string, network: NetworkId): boolean {
  const trimmed = address.trim();
  if (!trimmed) return false;
  return network === "stellar:testnet" ? trimmed.startsWith("G") : trimmed.startsWith("0x");
}

function readActiveWalletScope(
  walletController: unknown,
  activeNetwork: NetworkId,
  activeAddress: string
): ConnectedWalletScope | null {
  const ctrlRec = asRecord(walletController);
  if (ctrlRec && typeof ctrlRec.getSnapshot === "function") {
    const snap = asRecord((ctrlRec.getSnapshot as () => unknown)());
    const scope = asRecord(snap?.activeScope);
    const addr = readFirstString(scope, ["address"]);
    const net = readFirstString(scope, ["networkId"]);
    if (addr && (net === "stellar:testnet" || net === "eip155:11155111")) {
      return {
        network: net,
        ecosystem: net === "stellar:testnet" ? "stellar" : "evm",
        address: addr,
      };
    }
  }
  if (activeAddress && addressMatchesNetwork(activeAddress, activeNetwork)) {
    return {
      network: activeNetwork,
      ecosystem: activeNetwork === "stellar:testnet" ? "stellar" : "evm",
      address: activeAddress.trim(),
    };
  }
  return null;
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
    activeTreasury,
    guard,
    walletController,
    openWalletPicker,
    connectBrowserWallet,
    issueWalletChallenge,
    verifyWalletSession,
    createTreasuryDraftAsync,
    linkAccountAddressAsync,
  } = useTreasury();

  const isLocal = state.mode === "LOCAL";
  const activeScope = readActiveWalletScope(walletController, state.activeNetwork, state.activeAddress);
  const connectedStellarAddress =
    activeScope?.ecosystem === "stellar"
      ? activeScope.address
      : state.activeAddress.startsWith("G")
        ? state.activeAddress
        : "";
  const connectedSepoliaAddress =
    activeScope?.ecosystem === "evm"
      ? activeScope.address
      : state.activeAddress.startsWith("0x")
        ? state.activeAddress
        : "";

  const [showInlineWalletPicker, setShowInlineWalletPicker] = useState(false);
  const [challengeIssued, setChallengeIssued] = useState(false);
  const [challengeId, setChallengeId] = useState<string | undefined>(undefined);
  const [challengePayload, setChallengePayload] = useState<string | undefined>(undefined);
  const [challengeAddress, setChallengeAddress] = useState<string | undefined>(undefined);
  const [connectingWallet, setConnectingWallet] = useState(false);
  const [verifyingWallet, setVerifyingWallet] = useState(false);
  const [connectError, setConnectError] = useState<string | null>(null);

  const [walletAddr, setWalletAddr] = useLocalDefault(state.mode, connectedStellarAddress || FIXTURE_IDS.stellarAdmin, connectedStellarAddress);
  const [orgIdInput, setOrgIdInput] = useState<string>("");
  const [treasuryName, setTreasuryName] = useState(isLocal ? "Operations Treasury" : "");
  const [adminAddr, setAdminAddr] = useLocalDefault(state.mode, FIXTURE_IDS.stellarAdmin, connectedStellarAddress);
  const [operatorAddr, setOperatorAddr] = useLocalDefault(state.mode, FIXTURE_IDS.stellarOperator);
  const [creatingTreasury, setCreatingTreasury] = useState(false);
  const [createStatus, setCreateStatus] = useState<CreateStatusState>({ phase: "idle" });

  const [bindAddr, setBindAddr] = useLocalDefault(state.mode, FIXTURE_IDS.sepoliaBeneficiary, connectedSepoliaAddress);
  const [bindNet, setBindNet] = useState<NetworkId>("eip155:11155111");
  const [linkingBind, setLinkingBind] = useState(false);
  const [bindNotice, setBindNotice] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const hydratedOrgIdRef = useRef(false);
  useEffect(() => {
    if (state.mode === "TESTNET" && !hydratedOrgIdRef.current) {
      const remembered = readLastOrgId();
      if (remembered) {
        hydratedOrgIdRef.current = true;
        setOrgIdInput((current) => current || remembered);
      }
    }
  }, [state.mode]);

  const lastSyncedStellarRef = useRef<string>(connectedStellarAddress);
  useEffect(() => {
    if (!connectedStellarAddress) return;
    const prevSynced = lastSyncedStellarRef.current;
    lastSyncedStellarRef.current = connectedStellarAddress;
    setWalletAddr((current) => {
      const trimmed = current.trim();
      if (!trimmed || !trimmed.startsWith("G") || trimmed === prevSynced) return connectedStellarAddress;
      return current;
    });
    if (state.mode === "TESTNET") {
      setAdminAddr((current) => {
        const trimmed = current.trim();
        if (!trimmed || !trimmed.startsWith("G") || trimmed === prevSynced) return connectedStellarAddress;
        return current;
      });
    }
  }, [connectedStellarAddress, state.mode]);

  function selectStellarAddress(nextAddr: string, syncAdminWhenEmpty = false) {
    const trimmed = nextAddr.trim();
    setWalletAddr(trimmed);
    setConnectError(null);
    if (trimmed !== challengeAddress) {
      setChallengeIssued(false);
      setChallengeId(undefined);
      setChallengePayload(undefined);
      setChallengeAddress(undefined);
    }
    if (syncAdminWhenEmpty && state.mode === "TESTNET" && trimmed.startsWith("G")) {
      setAdminAddr((current) => (current.trim() ? current : trimmed));
    }
  }

  const stellarOptions: StellarAddressOption[] = [];
  const seenStellar = new Set<string>();
  const pushStellarOption = (address: string | null | undefined, label: string) => {
    const trimmed = address?.trim() ?? "";
    if (!trimmed || !trimmed.startsWith("G") || seenStellar.has(trimmed)) return;
    seenStellar.add(trimmed);
    stellarOptions.push({ address: trimmed, label });
  };
  pushStellarOption(connectedStellarAddress, "Active Stellar wallet");
  for (const acc of state.accounts) {
    if (acc.network === "stellar:testnet" && acc.enabled) {
      pushStellarOption(acc.address, "Linked Stellar account");
    }
  }
  if (isLocal) {
    pushStellarOption(FIXTURE_IDS.stellarAdmin, "Fixture admin");
    pushStellarOption(FIXTURE_IDS.stellarOperator, "Fixture operator");
  }

  const createGuard = guard("createTreasury", { expectedNetwork: "stellar:testnet" });
  const linkGuard = guard("linkAccount", { expectedNetwork: bindNet });

  const verified = state.sessionAuthenticated;
  const challengeMatchesWallet =
    challengeIssued && (!challengeAddress || challengeAddress === walletAddr.trim());
  const hasActiveTreasury = Boolean(activeTreasury);
  const hasLinkedAccount = Boolean(
    state.activeTreasuryId && state.accounts.some((a) => a.treasuryId === state.activeTreasuryId && a.enabled),
  );
  const done = verified ? (hasActiveTreasury ? (hasLinkedAccount ? 4 : 3) : 2) : challengeMatchesWallet ? 1 : 0;

  const matchingBindWalletAddress =
    bindNet === "eip155:11155111" ? connectedSepoliaAddress : connectedStellarAddress;

  async function handleConnectAndChallenge() {
    if (connectingWallet) return;
    setConnectingWallet(true);
    setConnectError(null);
    try {
      const walletRes = await connectBrowserWallet("SEP10");
      if (!walletRes.allowed) {
        setFeedback(walletRes);
        return;
      }
      const targetAddr = (walletRes.address ?? walletAddr).trim();
      if (walletRes.address && walletRes.address.trim() !== walletAddr.trim()) {
        selectStellarAddress(walletRes.address, true);
      } else if (state.mode === "TESTNET" && targetAddr.startsWith("G") && !adminAddr.trim()) {
        setAdminAddr(targetAddr);
      }
      const ch = await issueWalletChallenge(targetAddr, "SEP10", orgIdInput.trim() || undefined);
      setFeedback(ch.guard);
      if (ch.guard.allowed) {
        setChallengeId(ch.challengeId);
        setChallengePayload(ch.payload);
        setChallengeAddress(targetAddr);
        setChallengeIssued(true);
      }
    } catch (error) {
      setConnectError(
        error instanceof Error ? error.message : "Failed to connect Stellar wallet or issue SEP-10 challenge.",
      );
    } finally {
      setConnectingWallet(false);
    }
  }

  async function handleVerifyWallet() {
    if (verifyingWallet || !challengeMatchesWallet) return;
    setVerifyingWallet(true);
    setConnectError(null);
    try {
      const res = await verifyWalletSession(walletAddr.trim(), "SEP10", challengeId, challengePayload);
      setFeedback(res);
      if (res.allowed && returnTo !== "/app") {
        router.push(returnTo);
      }
    } catch (error) {
      setConnectError(
        error instanceof Error ? error.message : "Failed to verify SEP-10 wallet signature.",
      );
    } finally {
      setVerifyingWallet(false);
    }
  }

  async function handleCreateTreasury() {
    if (creatingTreasury || !createGuard.allowed) return;
    const trimmedName = treasuryName.trim();
    const trimmedAdmin = adminAddr.trim();
    const trimmedOperator = operatorAddr.trim();
    setCreatingTreasury(true);
    setFeedback(null);
    setCreateStatus({
      phase: "submitting",
      message:
        state.mode === "TESTNET"
          ? "Preparing Soroban CreateContractV2 deployment. Sign in your Stellar wallet when prompted..."
          : "Creating fixture preview treasury draft...",
    });
    try {
      const admins = trimmedAdmin ? [trimmedAdmin] : [];
      const operators = trimmedOperator ? [trimmedOperator] : [];
      const res = await createTreasuryDraftAsync(trimmedName, admins, operators);
      setFeedback(res);
      if (res.allowed) {
        setCreateStatus({
          phase: "succeeded",
          message:
            state.mode === "TESTNET"
              ? `CreateContractV2 preparation opened for "${trimmedName || "Treasury"}". Complete the wallet confirmation modal.`
              : `Created fixture treasury "${trimmedName || "Treasury"}".`,
          contractId: activeTreasury?.contract,
        });
      } else {
        setCreateStatus({
          phase: "failed",
          message: res.reason || "Treasury creation was blocked by guard.",
        });
      }
    } catch (error) {
      setCreateStatus({
        phase: "failed",
        message: error instanceof Error ? error.message : "Unexpected error creating treasury.",
      });
    } finally {
      setCreatingTreasury(false);
    }
  }

  async function handleBindAccount() {
    if (linkingBind || !linkGuard.allowed) return;
    setLinkingBind(true);
    setBindNotice(null);
    try {
      const targetAddr = bindAddr.trim();
      const res = await linkAccountAddressAsync(targetAddr, bindNet);
      setFeedback(res);
      if (res.allowed) {
        setBindNotice(
          bindNet === "eip155:11155111"
            ? `Sepolia EOA SIWE linked for ${truncateAddress(targetAddr)}.`
            : `Stellar SEP-10 linked for ${truncateAddress(targetAddr)}.`,
        );
      } else if (res.reason) {
        setBindNotice(res.reason);
      }
    } catch (error) {
      setBindNotice(error instanceof Error ? error.message : "Failed to link account.");
    } finally {
      setLinkingBind(false);
    }
  }

  return (
    <AppFrame
      title="Set up your treasury"
      description="Connect a testnet wallet and verify its permissions."
      requireMembership={false}
    >
      <FlowSteps steps={["Connect", "Verify", "Create", "Link account", "Fund & policy"]} active={done} done={done} />
      {state.simulatedState === "stale" ? <StatusNotice kind="stale" nextStep="Refresh before signing." /> : null}
      {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}

      <div className="stack" style={{ marginBottom: 18 }}>
        <Card aria-labelledby="onb-wallet-sync-h">
          <div className="card-heading">
            <h3 id="onb-wallet-sync-h">Active wallet</h3>
            <Pill tone={connectedStellarAddress ? "success" : "warn"}>
              {connectedStellarAddress
                ? "Stellar connected"
                : connectedSepoliaAddress
                  ? "Sepolia active"
                  : "Not connected"}
            </Pill>
          </div>
          <div className="flex wraprow" style={{ alignItems: "center", justifyContent: "space-between", gap: 12 }}>
            <p className="small" style={{ margin: 0 }}>
              {connectedStellarAddress ? (
                <>
                  Synced with top-left Wallet Picker:{" "}
                  <span className="mono">{truncateAddress(connectedStellarAddress)}</span>
                </>
              ) : connectedSepoliaAddress ? (
                <>
                  Top-left picker is on Sepolia (<span className="mono">{truncateAddress(connectedSepoliaAddress)}</span>). Switch to Stellar Testnet to sign in.
                </>
              ) : (
                "Use the top-left Wallet Picker to connect a desktop extension or mobile WalletConnect wallet."
              )}
            </p>
            <div className="flex wraprow" style={{ gap: 8 }}>
              <Button size="s" onClick={openWalletPicker}>
                Open wallet picker
              </Button>
              <Button size="s" onClick={() => setShowInlineWalletPicker((open) => !open)}>
                {showInlineWalletPicker ? "Hide inline picker" : "Inline picker"}
              </Button>
            </div>
          </div>
          {showInlineWalletPicker ? (
            <div style={{ marginTop: 14 }}>
              <WalletPickerPanel
                onConnected={(addr, ecosystem) => {
                  if (ecosystem === "stellar") {
                    selectStellarAddress(addr, true);
                    setShowInlineWalletPicker(false);
                  } else if (ecosystem === "evm" && bindNet === "eip155:11155111") {
                    setBindAddr(addr);
                  }
                }}
              />
            </div>
          ) : null}
        </Card>

        <R3OnboardingAccessPanel
          walletAddress={walletAddr}
          onWalletUpdated={(w) => selectStellarAddress(w, true)}
          onOrgSelected={(orgId) => setOrgIdInput(orgId)}
        />
      </div>

      <div className="app-split">
        <div className="stack">
          <Card aria-labelledby="onb-connect-h">
            <div className="card-heading">
              <h3 id="onb-connect-h">Connect</h3>
              <Pill tone={verified ? "success" : "warn"}>{verified ? "Verified" : "Not verified"}</Pill>
            </div>
            <div className="stack">
              <Field label="Stellar G account address" htmlFor="onb-wallet-addr">
                <input
                  id="onb-wallet-addr"
                  placeholder="G..."
                  value={walletAddr}
                  onChange={(e) => selectStellarAddress(e.target.value, false)}
                />
              </Field>
              {stellarOptions.length > 0 ? (
                <div className="flex wraprow" style={{ gap: 8, alignItems: "center" }}>
                  <span className="small">Select Stellar address:</span>
                  {stellarOptions.map((opt) => {
                    const selected = walletAddr.trim() === opt.address;
                    return (
                      <Button
                        key={opt.address}
                        size="s"
                        variant={selected ? "primary" : undefined}
                        disabled={selected}
                        onClick={() => selectStellarAddress(opt.address, true)}
                      >
                        {opt.label}: {truncateAddress(opt.address)}
                      </Button>
                    );
                  })}
                </div>
              ) : null}
              {state.mode === "TESTNET" ? (
                <Field
                  label="Organization ID (for sign in)"
                  htmlFor="onb-org-id"
                  help="Auto-filled from your last verified sign-in. Create an organization above if this is your first visit."
                >
                  <input
                    id="onb-org-id"
                    placeholder="UUID of your organization"
                    value={orgIdInput}
                    onChange={(e) => setOrgIdInput(e.target.value)}
                  />
                </Field>
              ) : null}
            </div>
            <div className="flex wraprow" style={{ marginTop: 13 }}>
              <Button disabled={connectingWallet} onClick={() => void handleConnectAndChallenge()}>
                {connectingWallet ? "Requesting SEP-10..." : "Connect wallet"}
              </Button>
              <Button
                variant="primary"
                disabled={!challengeMatchesWallet || verifyingWallet}
                onClick={() => void handleVerifyWallet()}
              >
                {verifyingWallet ? "Verifying..." : "Verify wallet"}
              </Button>
            </div>
            <p className="small" style={{ marginTop: 12 }}>
              {connectError
                ? connectError
                : challengeMatchesWallet
                  ? "SEP-10 single-use challenge issued (expires in 120s)."
                  : "Request a SEP-10 challenge before verifying wallet proof."}
            </p>
            <hr />
            <section aria-labelledby="onb-network-h">
              <h2 id="onb-network-h" style={{ fontSize: 14, margin: "0 0 8px" }}>Network</h2>
              <Kv label="Active wallet network"><code>{state.activeNetwork}</code></Kv>
              <Kv label="Wallet passphrase"><code>Test SDF Network ; September 2015</code></Kv>
            </section>
          </Card>

          <Card aria-labelledby="onb-create-h">
            <div className="card-heading">
              <h3 id="onb-create-h">Create</h3>
              <Pill tone={state.mode === "TESTNET" ? "brand" : "info"}>
                {state.mode === "TESTNET" ? "Soroban CreateContractV2" : "Fixture draft"}
              </Pill>
            </div>
            <GuardedNotice guardResult={createGuard} />
            <div className="form-grid">
              <Field label="Treasury name" htmlFor="onb-treasury-name" help="Name visible to members." full>
                <input
                  id="onb-treasury-name"
                  placeholder="Operations Treasury"
                  value={treasuryName}
                  onChange={(e) => setTreasuryName(e.target.value)}
                />
              </Field>
              <Field label="Admin StrKey" htmlFor="onb-admin-addr">
                <input id="onb-admin-addr" placeholder="G..." value={adminAddr} onChange={(e) => setAdminAddr(e.target.value)} />
              </Field>
              <Field label="Operator StrKey" htmlFor="onb-operator-addr">
                <input id="onb-operator-addr" placeholder="G..." value={operatorAddr} onChange={(e) => setOperatorAddr(e.target.value)} />
              </Field>
            </div>
            <div style={{ marginTop: 15 }}>
              <Button variant="primary" disabled={!createGuard.allowed || creatingTreasury} onClick={() => void handleCreateTreasury()}>
                {creatingTreasury ? "Preparing..." : "Create treasury"}
              </Button>
            </div>
            {createStatus.phase !== "idle" ? (
              <p role="status" aria-live="polite" className="small" style={{ marginTop: 10 }}>
                {createStatus.message}
              </p>
            ) : null}
          </Card>

          <Card aria-labelledby="onb-bind-h">
            <CardHead title={<span id="onb-bind-h">Bind</span>} />
            <GuardedNotice guardResult={linkGuard} />
            <div className="form-grid">
              <Field label="Account network" htmlFor="onb-bind-net">
                <select
                  id="onb-bind-net"
                  value={bindNet}
                  onChange={(e) => {
                    const nextNet = e.target.value as NetworkId;
                    setBindNet(nextNet);
                    setBindNotice(null);
                    if (nextNet === "eip155:11155111" && connectedSepoliaAddress) {
                      setBindAddr(connectedSepoliaAddress);
                    } else if (nextNet === "stellar:testnet" && connectedStellarAddress) {
                      setBindAddr(connectedStellarAddress);
                    } else if (!addressMatchesNetwork(bindAddr, nextNet)) {
                      setBindAddr(
                        isLocal
                          ? nextNet === "eip155:11155111"
                            ? FIXTURE_IDS.sepoliaBeneficiary
                            : FIXTURE_IDS.stellarOperator
                          : ""
                      );
                    }
                  }}
                >
                  <option value="stellar:testnet">stellar:testnet (SEP-10)</option>
                  <option value="eip155:11155111">eip155:11155111 (EIP-1193 SIWE)</option>
                </select>
              </Field>
              <Field label="Account address" htmlFor="onb-bind-addr">
                <input
                  id="onb-bind-addr"
                  placeholder={bindNet === "eip155:11155111" ? "0x..." : "G..."}
                  value={bindAddr}
                  onChange={(e) => setBindAddr(e.target.value)}
                />
              </Field>
            </div>
            {matchingBindWalletAddress && bindAddr.trim().toLowerCase() !== matchingBindWalletAddress.toLowerCase() ? (
              <div style={{ marginTop: 8 }}>
                <Button size="s" onClick={() => setBindAddr(matchingBindWalletAddress)}>
                  Pre-fill connected {bindNet === "eip155:11155111" ? "Sepolia" : "Stellar"} address ({truncateAddress(matchingBindWalletAddress)})
                </Button>
              </div>
            ) : null}
            <div style={{ marginTop: 15 }}>
              <Button variant="primary" disabled={!linkGuard.allowed || linkingBind} onClick={() => void handleBindAccount()}>
                {linkingBind ? "Linking account..." : "Link account"}
              </Button>
            </div>
            {bindNotice ? (
              <p role="status" aria-live="polite" className="small" style={{ marginTop: 10 }}>
                {bindNotice}
              </p>
            ) : null}
          </Card>
        </div>

        <div className="stack">
          <Card>
            <CardHead title="Your setup" />
            <Kv label="Connection">
              {verified ? <Pill tone="success">Verified</Pill> : <Pill tone="warn">Not connected</Pill>}
            </Kv>
            <Kv label="Active Stellar">
              {walletAddr.trim().startsWith("G") ? <span className="mono">{truncateAddress(walletAddr)}</span> : "None selected"}
            </Kv>
            <Kv label="Treasury">{activeTreasury?.name ?? "None selected"}</Kv>
            <Kv label="Role">{state.role}</Kv>
            <Kv label="Mode">
              <Pill tone="brand">{state.mode === "TESTNET" ? "Live testnet" : "Fixture preview"}</Pill>
            </Kv>
          </Card>
          <Card aria-labelledby="onb-fund-h">
            <div className="iconbox"><Icon name="wallet" size={20} /></div>
            <h3 id="onb-fund-h" style={{ margin: "14px 0 8px" }}>Fund</h3>
            <p>
              Assisted Sepolia inbound funding requires dedicated EOA confirmation and never consumes source treasury budget counters.
            </p>
            <div style={{ marginTop: 13 }}>
              <Link className="textlink" href="/app/transfers/new">
                Prepare inbound transfer <Icon name="arrow" />
              </Link>
            </div>
          </Card>
          <Card aria-labelledby="onb-policy-h">
            <div className="iconbox"><Icon name="shield" size={20} /></div>
            <h3 id="onb-policy-h" style={{ margin: "14px 0 8px" }}>Policy</h3>
            <p>Configure spending caps and beneficiary allowlists before preparing transfers.</p>
            <div style={{ marginTop: 13 }}>
              <ButtonLink variant="primary" href="/app/policies/new">
                Set policy <Icon name="arrow" />
              </ButtonLink>
            </div>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
