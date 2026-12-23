"use client";

import { useState } from "react";
import type { GovernanceProposal } from "@orbitra/sdk/r3";
import { useTreasury } from "../../client";
import { submitSignedXdr } from "../../submit-xdr";
import { AlertBox, Button, Empty, Kv, Pill } from "../primitives";
import { Lookup } from "./b04";
import { ActionForm, FactRow, Json, Loaded, R4Page, useLoad, type R4Action, type R4Ctx } from "./r4-bits";

const ROUTES = [
  "cctp-stellar-sepolia-usdc-v1",
  "cctp-sepolia-stellar-usdc-v1",
  "oft-stellar-sepolia-orblz-v1",
  "its-stellar-sepolia-orbax-v1",
] as const;
const ASSET = { name: "asset", label: "Full asset id (a ticker is not accepted)" };
const ROUTE = { name: "route", label: "Route", options: ROUTES };
const POLICY = { name: "policyId", label: "Policy id" };

/** The controller rejects a signed XDR that differs from the recorded one; the chain decides the outcome. */
function SignProposal({ p }: { p: GovernanceProposal }) {
  const { walletController } = useTreasury();
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState("");
  async function sign() {
    setBusy(true);
    setNote("");
    try {
      const scope = walletController?.getSnapshot().activeScope;
      if (!walletController || scope?.address !== p.signer) throw new Error(`Connect the signer wallet ${p.signer}.`);
      const { signedTxXdr } = await walletController.signStellarXdr(p.unsigned);
      const hash = await submitSignedXdr(signedTxXdr);
      setNote(`Submitted ${hash}. Reload for the chain result.`);
    } catch (e) {
      setNote(e instanceof Error ? e.message : "Signing failed.");
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <Button disabled={busy} onClick={() => void sign()}>{busy ? "Signing..." : "Sign and submit"}</Button>
      {note ? <p role="status" className="mono">{note}</p> : null}
    </>
  );
}

/** An unsigned transaction record. It grants nothing until it is signed and the chain confirms it. */
export function ProposalCard({ p }: { p: GovernanceProposal }) {
  const expired = p.expiresAt !== null && Date.parse(String(p.expiresAt)) < Date.now();
  const tone = p.result.status === "CONFIRMED" ? "success" : p.result.status === "FAILED" ? "error" : "warn";
  return (
    <details>
      <summary>
        {p.action} <Pill tone={tone}>{p.result.status}</Pill> {expired ? <Pill tone="error">Expired, do not sign</Pill> : null}{" "}
        <span className="mono">{p.id}</span>
      </summary>
      <Kv label="Authority">{p.grantsAuthority ? "Reported as granting authority" : "None. This record does not authorize anything."}</Kv>
      <Kv label="Result">{p.result.reason ?? "no reason given"}{p.result.ledger ? `, ledger ${p.result.ledger}` : ""}</Kv>
      <Kv label="Change"><Json value={{ params: p.params, effect: p.effect }} /></Kv>
      <Kv label="Network and contract"><span className="mono">{p.network} {p.contract} {p.function}</span></Kv>
      <Kv label="Signer"><span className="mono">{p.signer}</span></Kv>
      <Kv label="Config digest"><span className="mono">{p.digest}</span></Kv>
      {p.quorum ? <Kv label="Admin quorum"><Json value={p.quorum} /></Kv> : null}
      <Kv label="Created, expires">{String(p.createdAt ?? "unknown")}, {String(p.expiresAt ?? "unknown")}</Kv>
      <Kv label="Expected transaction hash"><span className="mono">{p.expectedTxHash ?? "not known"}</span></Kv>
      <Kv label="Unsigned transaction">
        <textarea readOnly rows={3} value={p.unsigned} aria-label={`Unsigned transaction for proposal ${p.id}`} />
      </Kv>
      {!expired && p.network === "stellar:testnet" && p.result.status !== "CONFIRMED" && p.result.status !== "FAILED" && p.unsigned !== "AWAITING_QUORUM" ? <SignProposal p={p} /> : null}
      {p.unsigned === "AWAITING_QUORUM" ? <p>Needs admin approvals first: use Approve a config change with this proposal id, then propose the change again.</p> : null}
    </details>
  );
}

function Proposal({ r3, treasuryId, id }: R4Ctx & { id: string }) {
  const one = useLoad(() => r3().getGovernanceProposal(treasuryId, id));
  return (
    <Loaded title="Proposal" state={one}>
      {(p) => <ProposalCard p={p} />}
    </Loaded>
  );
}

function Governance({ r3, treasuryId, role }: R4Ctx) {
  const view = useLoad(() => r3().getGovernance(treasuryId));
  const [before, setBefore] = useState<string | undefined>();
  const list = useLoad(() => r3().listGovernanceProposals(treasuryId, before));
  const propose = (id: string, label: string, fields: R4Action["fields"], note?: string): R4Action => ({
    id,
    label,
    note,
    fields,
    roles: ["ADMIN"],
    run: (body, m) => r3().createGovernanceProposal(treasuryId, { ...body, action: id } as never, m),
  });
  const actions = [
    propose("QUEUE_POLICY", "Queue policy", [POLICY], "Loosening waits for the contract delay. A mixed change counts as loosening."),
    propose("ACTIVATE_PENDING", "Activate pending policy", [POLICY], "The contract refuses before the delay has passed."),
    propose("VETO_PENDING", "Veto pending policy", []),
    propose("CANCEL_PENDING", "Cancel pending policy", []),
    propose("CFG_APPROVE", "Approve a config change", [
      { name: "proposalId", label: "Proposal id" },
      { name: "cfgSeq", label: "Config sequence", type: "int" },
      { name: "until", label: "Approval valid until" },
    ], "Each admin approves the same digest. One person counts once."),
    propose("SET_THRESHOLD", "Set admin quorum", [{ name: "threshold", label: "Threshold (1 to 8)", type: "int" }]),
    propose("SET_GUARDIANS", "Set guardians", [{ name: "guardians", label: "Guardian addresses (0 to 4)", type: "list", optional: true }]),
    propose("ROTATE_ADMINS", "Rotate admins", [{ name: "admins", label: "Admin addresses (2 to 8)", type: "list" }], "A set of one key is refused."),
    propose("SET_RAILS", "Set rails", [
      { name: "cctp", label: "CCTP rail address", optional: true },
      { name: "oft", label: "OFT rail address", optional: true },
      { name: "its", label: "ITS rail address", optional: true },
    ], "Fill at least one. An empty route has no rail."),
    propose("UPGRADE_BOUND", "Upgrade to reviewed WASM", [
      { name: "wasmHash", label: "Reviewed WASM hash" },
      { name: "rehearsedState", label: "Rehearsed state digest" },
    ], "A mismatched artifact is refused."),
    propose("ROLLBACK", "Roll back WASM", [{ name: "previousWasmHash", label: "Previous WASM hash" }]),
    propose("PAUSE_ROUTE", "Pause route", [ROUTE], "Pause stops new exposure. Recovery of funded claims stays available."),
    propose("UNPAUSE_ROUTE", "Unpause route", [ROUTE]),
    propose("PAUSE_ASSET", "Pause asset on all routes", [ASSET]),
    propose("UNPAUSE_ASSET", "Unpause asset", [ASSET]),
  ];

  return (
    <>
      <Loaded title="On-chain governance state" state={view}>
        {(g) => (
          <>
            <Kv label="Contract"><span className="mono">{g.contract}</span></Kv>
            <Kv label="Read at">{String(g.asOf)}</Kv>
            <Kv label="Indexer">
              ledger {g.indexer.finalizedLedger ?? "unknown"}, updated {String(g.indexer.updatedAt ?? "unknown")}
              {g.indexer.fault ? <>, fault {JSON.stringify(g.indexer.fault)}</> : null}
            </Kv>
            <FactRow label="Admins" fact={g.admins} />
            <FactRow label="Admin set version" fact={g.adminsVersion} />
            <FactRow label="Admin quorum" fact={g.adminQuorum} />
            <FactRow label="Payment operators" fact={g.operators} />
            <FactRow label="Guardians" fact={g.guardians} />
            <FactRow label="Treasury paused" fact={g.treasuryPaused} />
            {g.routePauses.map((r) => <FactRow key={r.route} label={`Route paused: ${r.route}`} fact={r.paused} />)}
            <FactRow label="Asset pauses" fact={g.assetPauses} />
            <FactRow label="Active policy" fact={g.activePolicy} />
            <FactRow label="Pending policy and activation time" fact={g.pendingPolicy} />
            <FactRow label="Contract WASM" fact={g.contractWasm} />
            {g.latestQueueProposal ? <Kv label="Latest queue proposal"><ProposalCard p={g.latestQueueProposal} /></Kv> : null}
          </>
        )}
      </Loaded>
      <ActionForm
        title="Prepare a governance change"
        actions={actions}
        role={role}
        onDone={list.reload}
        result={(p: GovernanceProposal) => (
          <>
            <AlertBox title="Unsigned proposal recorded. Nothing has changed on chain." tone="warn" />
            <ProposalCard p={p} />
          </>
        )}
      />
      <Lookup label="Open one proposal by id">
        {(id) => <Proposal r3={r3} treasuryId={treasuryId} role={role} id={id} />}
      </Lookup>
      <Loaded title="Proposals, newest first (includes limit proposals)" state={list}>
        {(page) => (
          <>
            {page.items.length === 0 ? <Empty icon="shield" title="No proposals returned" description="None on this page." /> : null}
            {page.items.map((p) => <ProposalCard key={p.id} p={p} />)}
            {page.next ? (
              <Button onClick={() => { setBefore(page.next ?? undefined); list.reload(); }}>Show older</Button>
            ) : null}
            {before ? <Button onClick={() => { setBefore(undefined); list.reload(); }}>Back to newest</Button> : null}
          </>
        )}
      </Loaded>
    </>
  );
}

export function GovernanceView() {
  return (
    <R4Page title="Governance" description="Admin quorum, delayed changes, pauses and upgrades. The contract is the authority; this page prepares unsigned changes.">
      {(ctx) => <Governance {...ctx} />}
    </R4Page>
  );
}
