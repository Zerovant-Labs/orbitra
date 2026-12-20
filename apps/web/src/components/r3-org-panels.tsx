"use client";

import { useCallback, useEffect, useState } from "react";
import type { components } from "@orbitra/generated-types";
import { saveLastOrgId, useTreasury } from "../client";
import type { InvitationSummary, User } from "../session";
import type { OrbitraWalletController } from "../wallet-controller";

type Role = components["schemas"]["Role"];

interface FreighterSignProvider {
  signTransaction?: (
    xdr: string,
    opts?: { address?: string; networkPassphrase?: string }
  ) => Promise<string | { signedTxXdr?: string; error?: string }>;
}

const STELLAR_TESTNET_PASSPHRASE = "Test SDF Network ; September 2015";
const INVITE_ROLES: readonly Role[] = ["ADMIN", "OPERATOR", "AUDITOR", "DEVELOPER", "AGENT"];

function formatErr(err: unknown, fallback: string): string {
  if (err && typeof err === "object" && "message" in err && typeof err.message === "string") {
    return err.message;
  }
  return fallback;
}

function defaultInviteExpiryIso(): string {
  return new Date(Date.now() + 23 * 60 * 60 * 1000).toISOString();
}

async function signSep10Challenge(
  payloadXdr: string,
  wallet: string,
  controller: OrbitraWalletController | null
): Promise<string> {
  if (controller) {
    const scope = controller.getSnapshot().activeScope;
    if (scope?.ecosystem === "stellar" && scope.networkMatched) {
      const res = await controller.signStellarXdr(payloadXdr, STELLAR_TESTNET_PASSPHRASE);
      return res.signedTxXdr;
    }
  }
  const provider = (
    window as unknown as { freighterApi?: FreighterSignProvider }
  ).freighterApi;
  if (!provider?.signTransaction) {
    throw new Error(
      "Connect a compatible Stellar browser wallet (Varial / formerly Freighter, xBull, Hana, or Albedo) to sign the SEP-10 challenge."
    );
  }
  const signed = await provider.signTransaction(payloadXdr, {
    address: wallet,
    networkPassphrase: STELLAR_TESTNET_PASSPHRASE,
  });
  if (typeof signed !== "string" && signed?.error) {
    throw new Error(signed.error);
  }
  const signedXdr = typeof signed === "string" ? signed : signed?.signedTxXdr ?? "";
  if (!signedXdr) {
    throw new Error("Wallet did not return a signed SEP-10 envelope.");
  }
  return signedXdr;
}

export function R3OnboardingAccessPanel({
  walletAddress,
  onWalletUpdated,
  onOrgSelected,
}: {
  walletAddress: string;
  onWalletUpdated?: (wallet: string) => void;
  onOrgSelected?: (orgId: string) => void;
}) {
  const { state, getSessionClient, refreshWorkspace, walletController } = useTreasury();

  const [regOrgName, setRegOrgName] = useState("");
  const [regWallet, setRegWallet] = useState(walletAddress);
  const [regBusy, setRegBusy] = useState(false);

  // Invitation token stays strictly in React memory; never written to storage or URL.
  const [invOrgId, setInvOrgId] = useState("");
  const [invWallet, setInvWallet] = useState(walletAddress);
  const [invToken, setInvToken] = useState("");
  const [invBusy, setInvBusy] = useState(false);
  const [inviteOpen, setInviteOpen] = useState(false);

  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (walletAddress && walletAddress.startsWith("G")) {
      setRegWallet(walletAddress);
      setInvWallet(walletAddress);
    }
  }, [walletAddress]);

  async function handleRegisterOrg() {
    setErrorMsg(null);
    setStatusMsg(null);
    const trimmedName = regOrgName.trim();
    const trimmedWallet = regWallet.trim();
    if (!trimmedName || !trimmedWallet) {
      setErrorMsg("Enter both an organization name and a Stellar G address.");
      return;
    }
    const client = getSessionClient();
    if (!client || !state.backendReachable) {
      setErrorMsg("Backend API is unreachable. Start the Orbitra API before registering.");
      return;
    }
    setRegBusy(true);
    try {
      const ch = await client.registerChallenge({
        wallet: trimmedWallet,
        orgName: trimmedName,
        kind: "SEP10",
      });
      const signedXdr = await signSep10Challenge(ch.payload, trimmedWallet, walletController);
      const identity = await client.registerVerify({
        challengeId: ch.id,
        signature: signedXdr,
        orgName: trimmedName,
      });
      saveLastOrgId(identity.user.orgId);
      onOrgSelected?.(identity.user.orgId);
      onWalletUpdated?.(trimmedWallet);
      setRegOrgName("");
      await refreshWorkspace();
      setStatusMsg(
        `Organization created and verified. Active organization: ${identity.user.orgId}.`
      );
    } catch (err) {
      setErrorMsg(formatErr(err, "Organization registration failed."));
    } finally {
      setRegBusy(false);
    }
  }

  async function handleAcceptInvite() {
    setErrorMsg(null);
    setStatusMsg(null);
    const trimmedOrg = invOrgId.trim();
    const trimmedWallet = invWallet.trim();
    const trimmedToken = invToken.trim();
    if (!trimmedOrg || !trimmedWallet || !trimmedToken) {
      setErrorMsg("Enter organization ID, invited Stellar G address, and invitation token.");
      return;
    }
    const client = getSessionClient();
    if (!client || !state.backendReachable) {
      setErrorMsg("Backend API is unreachable. Start the Orbitra API before accepting an invite.");
      return;
    }
    setInvBusy(true);
    try {
      const ch = await client.inviteChallenge({
        orgId: trimmedOrg,
        wallet: trimmedWallet,
        inviteToken: trimmedToken,
        kind: "SEP10",
      });
      const signedXdr = await signSep10Challenge(ch.payload, trimmedWallet, walletController);
      const identity = await client.inviteAccept({
        challengeId: ch.id,
        signature: signedXdr,
      });
      saveLastOrgId(identity.user.orgId);
      onOrgSelected?.(identity.user.orgId);
      setInvToken("");
      onWalletUpdated?.(trimmedWallet);
      await refreshWorkspace();
      setStatusMsg(
        `Invitation accepted as ${identity.user.role} in organization ${identity.user.orgId}.`
      );
    } catch (err) {
      setErrorMsg(formatErr(err, "Invitation acceptance failed."));
    } finally {
      setInvBusy(false);
    }
  }

  return (
    <section className="orb-panel" aria-labelledby="r3-org-access-h">
      <div className="orb-row-wrap">
        <h2 id="r3-org-access-h">Organization access</h2>
        <span className="orb-chip orb-chip-unknown">SEP-10</span>
      </div>
      <p className="orb-muted">
        Register a new organization or accept a single-use administrator invitation using your
        Stellar wallet. Invitation tokens stay in memory only and are never saved to browser storage.
      </p>

      {errorMsg ? (
        <div role="alert" className="orb-notice">
          {errorMsg}
        </div>
      ) : null}
      {statusMsg ? (
        <div role="status" className="orb-notice">
          {statusMsg}
        </div>
      ) : null}

      <div className="orb-stack-8">
        <h3 className="orb-label">Create organization</h3>
        <div className="orb-field">
          <label htmlFor="r3-reg-org-name" className="orb-label">
            Organization name
          </label>
          <input
            id="r3-reg-org-name"
            className="orb-input"
            autoComplete="organization"
            placeholder="Zerovant Treasury"
            value={regOrgName}
            onChange={(e) => setRegOrgName(e.target.value)}
          />
        </div>
        <div className="orb-field">
          <label htmlFor="r3-reg-wallet" className="orb-label">
            Administrator Stellar G address
          </label>
          <input
            id="r3-reg-wallet"
            className="orb-input"
            autoComplete="off"
            value={regWallet}
            onChange={(e) => setRegWallet(e.target.value)}
          />
        </div>
        <div className="orb-row-wrap">
          <button
            type="button"
            className="orb-btn orb-btn-primary"
            disabled={regBusy || !state.backendReachable}
            onClick={() => {
              void handleRegisterOrg();
            }}
          >
            {regBusy ? "Registering..." : "Create organization"}
          </button>
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            aria-expanded={inviteOpen}
            aria-controls="r3-accept-invite-panel"
            onClick={() => setInviteOpen((prev) => !prev)}
          >
            {inviteOpen ? "Hide invite" : "Invite"}
          </button>
        </div>
      </div>

      {inviteOpen ? (
        <div id="r3-accept-invite-panel" className="orb-stack-8">
          <h3 className="orb-label">Accept invitation</h3>
          <div className="orb-field">
            <label htmlFor="r3-inv-org-id" className="orb-label">
              Organization ID
            </label>
            <input
              id="r3-inv-org-id"
              className="orb-input"
              autoComplete="off"
              placeholder="00000000-0000-4000-8000-..."
              value={invOrgId}
              onChange={(e) => setInvOrgId(e.target.value)}
            />
          </div>
          <div className="orb-field">
            <label htmlFor="r3-inv-wallet" className="orb-label">
              Invited Stellar G address
            </label>
            <input
              id="r3-inv-wallet"
              className="orb-input"
              autoComplete="off"
              value={invWallet}
              onChange={(e) => setInvWallet(e.target.value)}
            />
          </div>
          <div className="orb-field">
            <label htmlFor="r3-inv-token" className="orb-label">
              Invitation token (memory only)
            </label>
            <input
              id="r3-inv-token"
              type="password"
              className="orb-input"
              autoComplete="off"
              value={invToken}
              onChange={(e) => setInvToken(e.target.value)}
            />
          </div>
          <div className="orb-row-wrap">
            <button
              type="button"
              className="orb-btn orb-btn-secondary"
              disabled={invBusy || !state.backendReachable}
              onClick={() => {
                void handleAcceptInvite();
              }}
            >
              {invBusy ? "Accepting..." : "Accept invitation"}
            </button>
            {invToken ? (
              <button
                type="button"
                className="orb-btn orb-btn-secondary orb-btn-sm"
                onClick={() => setInvToken("")}
              >
                Clear token
              </button>
            ) : null}
          </div>
        </div>
      ) : null}
    </section>
  );
}

export function R3OrgSettingsPanel() {
  const { state, getSessionClient, refreshWorkspace, walletController } = useTreasury();

  const [switchOrgId, setSwitchOrgId] = useState("");
  const [activeOrgId, setActiveOrgId] = useState<string>("");
  const [members, setMembers] = useState<User[]>([]);
  const [invitations, setInvitations] = useState<InvitationSummary[]>([]);

  const [inviteWallet, setInviteWallet] = useState("");
  const [inviteRole, setInviteRole] = useState<Role>("OPERATOR");
  const [inviteExpiresAt, setInviteExpiresAt] = useState(() => defaultInviteExpiryIso());
  // Shown once on creation; never stored in localStorage/sessionStorage.
  const [oneTimeToken, setOneTimeToken] = useState<string | null>(null);

  const [busy, setBusy] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const loadDirectory = useCallback(
    async (orgId: string) => {
      const client = getSessionClient();
      if (!client || !orgId || !state.backendReachable || !state.sessionAuthenticated) {
        return;
      }
      if (state.role !== "ADMIN") {
        return;
      }
      setErrorMsg(null);
      try {
        const [mRes, iRes] = await Promise.all([
          client.listOrgMembers(orgId),
          client.listOrgInvitations(orgId),
        ]);
        setMembers(mRes.items);
        setInvitations(iRes.items);
      } catch (err) {
        setErrorMsg(formatErr(err, "Unable to load organization directory."));
      }
    },
    [getSessionClient, state.backendReachable, state.role, state.sessionAuthenticated]
  );

  useEffect(() => {
    const client = getSessionClient();
    const orgId = client?.getCurrentIdentity()?.user.orgId ?? "";
    setActiveOrgId(orgId);
    if (orgId && !switchOrgId) {
      setSwitchOrgId(orgId);
    }
    if (orgId && state.role === "ADMIN" && state.backendReachable && state.sessionAuthenticated) {
      void loadDirectory(orgId);
    }
  }, [
    getSessionClient,
    loadDirectory,
    state.backendReachable,
    state.role,
    state.sessionAuthenticated,
    switchOrgId,
  ]);

  async function handleSwitchOrg() {
    setErrorMsg(null);
    setStatusMsg(null);
    const targetOrg = switchOrgId.trim();
    if (!targetOrg) {
      setErrorMsg("Enter the organization ID to switch to.");
      return;
    }
    const client = getSessionClient();
    if (!client || !state.backendReachable || !state.sessionAuthenticated) {
      setErrorMsg("Authenticate against the Orbitra API before switching organizations.");
      return;
    }
    setBusy(true);
    try {
      const nextIdentity = await client.selectOrganization(targetOrg);
      saveLastOrgId(nextIdentity.user.orgId);
      setActiveOrgId(nextIdentity.user.orgId);
      setOneTimeToken(null);
      await refreshWorkspace();
      setStatusMsg(
        `Switched active organization to ${nextIdentity.user.orgId} (role: ${nextIdentity.user.role}). CSRF token rotated.`
      );
      if (nextIdentity.user.role === "ADMIN") {
        await loadDirectory(nextIdentity.user.orgId);
      } else {
        setMembers([]);
        setInvitations([]);
      }
    } catch (err) {
      setErrorMsg(formatErr(err, "Organization switch failed."));
    } finally {
      setBusy(false);
    }
  }

  async function handleCreateInvite() {
    setErrorMsg(null);
    setStatusMsg(null);
    setOneTimeToken(null);
    const client = getSessionClient();
    if (!client || !activeOrgId || state.role !== "ADMIN" || !state.backendReachable) {
      setErrorMsg("Administrator session on an active organization is required.");
      return;
    }
    const trimmedWallet = inviteWallet.trim();
    if (!trimmedWallet) {
      setErrorMsg("Enter the Stellar G address to invite.");
      return;
    }
    setBusy(true);
    try {
      const created = await client.createOrgInvitation(activeOrgId, {
        wallet: trimmedWallet,
        role: inviteRole,
        expiresAt: inviteExpiresAt.trim() || defaultInviteExpiryIso(),
      });
      setOneTimeToken(created.token);
      setInviteWallet("");
      setInviteExpiresAt(defaultInviteExpiryIso());
      await loadDirectory(activeOrgId);
      setStatusMsg("Invitation created. Copy the single-use token now; it will not be shown again.");
    } catch (err) {
      setErrorMsg(formatErr(err, "Failed to create invitation."));
    } finally {
      setBusy(false);
    }
  }

  async function handleRevokeInvite(invitationId: string) {
    setErrorMsg(null);
    setStatusMsg(null);
    const client = getSessionClient();
    if (!client || !activeOrgId || state.role !== "ADMIN" || !state.backendReachable) {
      return;
    }
    setBusy(true);
    try {
      await client.revokeOrgInvitation(activeOrgId, invitationId);
      await loadDirectory(activeOrgId);
      setStatusMsg("Invitation revoked.");
    } catch (err) {
      setErrorMsg(formatErr(err, "Failed to revoke invitation."));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="orb-panel" aria-labelledby="r3-org-settings-h">
      <div className="orb-row-wrap">
        <h2 id="r3-org-settings-h">Organization management</h2>
        {activeOrgId ? <span className="orb-code-id">{activeOrgId}</span> : null}
      </div>

      {errorMsg ? (
        <div role="alert" className="orb-notice">
          {errorMsg}
        </div>
      ) : null}
      {statusMsg ? (
        <div role="status" className="orb-notice">
          {statusMsg}
        </div>
      ) : null}

      <div className="orb-stack-8">
        <h3 className="orb-label">Switch organization</h3>
        <div className="orb-field">
          <label htmlFor="r3-switch-org-id" className="orb-label">
            Target organization ID
          </label>
          <input
            id="r3-switch-org-id"
            className="orb-input"
            autoComplete="off"
            value={switchOrgId}
            onChange={(e) => setSwitchOrgId(e.target.value)}
          />
        </div>
        <div className="orb-row-wrap">
          <button
            type="button"
            className="orb-btn orb-btn-secondary"
            disabled={busy || !state.backendReachable || !state.sessionAuthenticated}
            onClick={() => {
              void handleSwitchOrg();
            }}
          >
            Switch organization
          </button>
          {activeOrgId && state.role === "ADMIN" ? (
            <button
              type="button"
              className="orb-btn orb-btn-secondary orb-btn-sm"
              disabled={busy}
              onClick={() => {
                void loadDirectory(activeOrgId);
              }}
            >
              Refresh members
            </button>
          ) : null}
        </div>
      </div>

      {state.role === "ADMIN" && activeOrgId ? (
        <>
          <div className="orb-stack-8">
            <h3 className="orb-label">Members ({members.length})</h3>
            {members.length === 0 ? (
              <p className="orb-muted">No members loaded yet.</p>
            ) : (
              <div className="orb-stack-8">
                {members.map((m) => (
                  <div key={m.id} className="orb-row-wrap">
                    <span className="orb-code-id">{m.wallet}</span>
                    <span className="orb-chip orb-chip-accent">{m.role}</span>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div className="orb-stack-8">
            <h3 className="orb-label">Invitations ({invitations.length})</h3>
            {oneTimeToken ? (
              <div role="alert" className="orb-notice">
                <p>
                  <strong>One-time invitation token:</strong>{" "}
                  <code className="orb-mono">{oneTimeToken}</code>
                </p>
                <button
                  type="button"
                  className="orb-btn orb-btn-secondary orb-btn-sm"
                  onClick={() => setOneTimeToken(null)}
                >
                  Clear token
                </button>
              </div>
            ) : null}

            <div className="orb-field">
              <label htmlFor="r3-admin-inv-wallet" className="orb-label">
                Invitee Stellar G address
              </label>
              <input
                id="r3-admin-inv-wallet"
                className="orb-input"
                autoComplete="off"
                value={inviteWallet}
                onChange={(e) => setInviteWallet(e.target.value)}
              />
            </div>
            <div className="orb-field">
              <label htmlFor="r3-admin-inv-role" className="orb-label">
                Role
              </label>
              <select
                id="r3-admin-inv-role"
                className="orb-select"
                value={inviteRole}
                onChange={(e) => setInviteRole(e.target.value as Role)}
              >
                {INVITE_ROLES.map((r) => (
                  <option key={r} value={r}>
                    {r}
                  </option>
                ))}
              </select>
            </div>
            <div className="orb-field">
              <label htmlFor="r3-admin-inv-exp" className="orb-label">
                Expires at (UTC ISO-8601, max 24h)
              </label>
              <input
                id="r3-admin-inv-exp"
                className="orb-input"
                autoComplete="off"
                value={inviteExpiresAt}
                onChange={(e) => setInviteExpiresAt(e.target.value)}
              />
            </div>
            <div>
              <button
                type="button"
                className="orb-btn orb-btn-primary orb-btn-sm"
                disabled={busy}
                onClick={() => {
                  void handleCreateInvite();
                }}
              >
                Create invitation
              </button>
            </div>

            {invitations.length > 0 ? (
              <div className="orb-stack-8">
                {invitations.map((inv) => {
                  const statusLabel = inv.revokedAt
                    ? "REVOKED"
                    : inv.usedAt
                    ? "USED"
                    : "ACTIVE";
                  return (
                    <div key={inv.id} className="orb-row-wrap">
                      <span className="orb-code-id">{inv.wallet}</span>
                      <span className="orb-chip orb-chip-unknown">{inv.role}</span>
                      <span className="orb-chip orb-chip-unknown">{statusLabel}</span>
                      <span className="orb-muted">{inv.expiresAt}</span>
                      {statusLabel === "ACTIVE" ? (
                        <button
                          type="button"
                          className="orb-btn orb-btn-secondary orb-btn-sm"
                          disabled={busy}
                          onClick={() => {
                            void handleRevokeInvite(inv.id);
                          }}
                        >
                          Revoke
                        </button>
                      ) : null}
                    </div>
                  );
                })}
              </div>
            ) : null}
          </div>
        </>
      ) : (
        <p className="orb-muted">
          Authenticate as an organization ADMIN to view members and manage invitations.
        </p>
      )}
    </section>
  );
}
