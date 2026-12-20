"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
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
import { Button, ButtonLink, Card, CardHead, Field, FlowSteps, Icon, Kv, Pill } from "../primitives";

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
    connectBrowserWallet,
    issueWalletChallenge,
    verifyWalletSession,
    createTreasuryDraft,
    linkAccountAddress,
  } = useTreasury();

  const isLocal = state.mode === "LOCAL";
  const [challengeIssued, setChallengeIssued] = useState(false);
  const [challengeId, setChallengeId] = useState<string | undefined>(undefined);
  const [challengePayload, setChallengePayload] = useState<string | undefined>(undefined);
  const [walletAddr, setWalletAddr] = useState<string>(
    state.activeAddress || (isLocal ? FIXTURE_IDS.stellarAdmin : ""),
  );
  const [orgIdInput, setOrgIdInput] = useState<string>("");
  const [treasuryName, setTreasuryName] = useState(isLocal ? "Operations Treasury" : "");
  const [adminAddr, setAdminAddr] = useState<string>(isLocal ? FIXTURE_IDS.stellarAdmin : "");
  const [operatorAddr, setOperatorAddr] = useState<string>(isLocal ? FIXTURE_IDS.stellarOperator : "");
  const [bindAddr, setBindAddr] = useState<string>(isLocal ? FIXTURE_IDS.sepoliaBeneficiary : "");
  const [bindNet, setBindNet] = useState<NetworkId>("eip155:11155111");
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  useEffect(() => {
    if (state.mode === "TESTNET") {
      const remembered = readLastOrgId();
      if (remembered && !orgIdInput) {
        setOrgIdInput(remembered);
      }
    }
  }, [state.mode, orgIdInput]);

  useEffect(() => {
    if (state.activeAddress && !walletAddr) {
      setWalletAddr(state.activeAddress);
    }
    if (state.activeAddress && state.activeAddress.startsWith("G") && !adminAddr && state.mode === "TESTNET") {
      setAdminAddr(state.activeAddress);
    }
  }, [state.activeAddress, state.mode, walletAddr, adminAddr]);

  const createGuard = guard("createTreasury", { expectedNetwork: "stellar:testnet" });
  const linkGuard = guard("linkAccount", { expectedNetwork: bindNet });

  const verified = state.sessionAuthenticated;
  const done = verified ? 2 : challengeIssued ? 1 : 0;

  return (
    <AppFrame
      title="Set up your treasury"
      description="Connect a testnet wallet and verify its permissions."
      requireMembership={false}
    >
      <FlowSteps steps={["Connect", "Verify", "Create", "Link account", "Fund & policy"]} active={done} done={done} />
      {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}

      <div className="stack" style={{ marginBottom: 18 }}>
        <WalletPickerPanel
          onConnected={(addr, ecosystem) => {
            if (ecosystem === "stellar") {
              setWalletAddr(addr);
              if (state.mode === "TESTNET" && !adminAddr) {
                setAdminAddr(addr);
              }
            }
          }}
        />
        <R3OnboardingAccessPanel
          walletAddress={walletAddr}
          onWalletUpdated={(w) => setWalletAddr(w)}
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
                  onChange={(e) => setWalletAddr(e.target.value)}
                />
              </Field>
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
              <Button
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
                    const ch = await issueWalletChallenge(
                      targetAddr,
                      "SEP10",
                      orgIdInput.trim() || undefined,
                    );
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
              </Button>
              <Button
                variant="primary"
                disabled={!challengeIssued}
                onClick={() => {
                  void (async () => {
                    const res = await verifyWalletSession(walletAddr, "SEP10", challengeId, challengePayload);
                    setFeedback(res);
                    if (res.allowed && returnTo !== "/app") {
                      router.push(returnTo);
                    }
                  })();
                }}
              >
                Verify wallet
              </Button>
            </div>
            <p className="small" style={{ marginTop: 12 }}>
              {challengeIssued
                ? "SEP-10 single-use challenge issued (expires in 120s)."
                : "Request a SEP-10 challenge before verifying wallet proof."}
            </p>
            <hr />
            <section aria-labelledby="onb-network-h">
              <h2 id="onb-network-h" style={{ fontSize: 14, margin: "0 0 8px" }}>Network</h2>
              <Kv label="Active wallet network">
                <code>{state.activeNetwork}</code>
              </Kv>
              <Kv label="Wallet passphrase">
                <code>Test SDF Network ; September 2015</code>
              </Kv>
            </section>
          </Card>

          <Card aria-labelledby="onb-create-h">
            <CardHead title={<span id="onb-create-h">Create</span>} />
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
                <input
                  id="onb-admin-addr"
                  placeholder="G..."
                  value={adminAddr}
                  onChange={(e) => setAdminAddr(e.target.value)}
                />
              </Field>
              <Field label="Operator StrKey" htmlFor="onb-operator-addr">
                <input
                  id="onb-operator-addr"
                  placeholder="G..."
                  value={operatorAddr}
                  onChange={(e) => setOperatorAddr(e.target.value)}
                />
              </Field>
            </div>
            <div style={{ marginTop: 15 }}>
              <Button
                variant="primary"
                disabled={!createGuard.allowed}
                onClick={() => setFeedback(createTreasuryDraft(treasuryName, [adminAddr], [operatorAddr]))}
              >
                Create treasury
              </Button>
            </div>
          </Card>

          <Card aria-labelledby="onb-bind-h">
            <CardHead title={<span id="onb-bind-h">Bind</span>} />
            <GuardedNotice guardResult={linkGuard} />
            <div className="form-grid">
              <Field label="Account network" htmlFor="onb-bind-net">
                <select id="onb-bind-net" value={bindNet} onChange={(e) => setBindNet(e.target.value as NetworkId)}>
                  <option value="stellar:testnet">stellar:testnet</option>
                  <option value="eip155:11155111">eip155:11155111</option>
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
            <div style={{ marginTop: 15 }}>
              <Button
                variant="primary"
                disabled={!linkGuard.allowed}
                onClick={() => setFeedback(linkAccountAddress(bindAddr, bindNet))}
              >
                Link account
              </Button>
            </div>
          </Card>
        </div>

        <div className="stack">
          <Card>
            <CardHead title="Your setup" />
            <Kv label="Connection">
              {verified ? <Pill tone="success">Verified</Pill> : <Pill tone="warn">Not connected</Pill>}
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
