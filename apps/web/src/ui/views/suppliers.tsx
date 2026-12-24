"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import {
  EMPTY_STATE_COPY,
  SCREEN_STATES,
  describeServiceError,
  evaluateInvoiceDecision,
  invoiceService,
  isInvoiceOverdue,
  isValidHash,
  planImportRows,
  remainingAfterAcceptance,
  supplierService,
  useSupplierDirectory,
  useTreasury,
  verifyPayeeWithSignature,
  type ActionGuardResult,
  type AttachmentFile,
  type CreateInvoiceInput,
  type InvoiceDecision,
  type InvoiceRuleResult,
  type Payee,
  type PayeeProof,
} from "../../client";
import { AppFrame } from "../app-shell";
import { AlertBox, Badge, Card, CardHead, Empty, Field, GuardNotice, Icon, Kv } from "./transfer-bits";
import { ruleNotice, useActorId } from "./approvals";
import { pickStellarUsdc, type EnvironmentAsset } from "./environment-asset";

export const NO_ASSET_NOTICE = {
  title: "USDC asset not confirmed",
  desc: "This environment has not listed its Stellar testnet USDC, so payee and payable writes are off. Reload to retry.",
};

export function useStellarUsdc(reloadKey: string): EnvironmentAsset | null {
  const { state, getSessionClient } = useTreasury();
  const [asset, setAsset] = useState<EnvironmentAsset | null>(null);
  useEffect(() => {
    let live = true;
    setAsset(null);
    getSessionClient()
      ?.requestJson<{ items: unknown }>("GET", "/api/v1/assets")
      .then((r) => live && setAsset(pickStellarUsdc(r.data.items)))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [getSessionClient, state.mode, reloadKey]);
  return asset;
}

export function SuppliersView() {
  const { guard, getSessionClient } = useTreasury();
  const dir = useSupplierDirectory();
  const actorId = useActorId();
  const usdc = useStellarUsdc(dir.status);
  const writeGuard = guard("createSupplier", { isWrite: true });
  const verifyGuard = guard("verifyPayee", { isWrite: true });
  const [name, setName] = useState("");
  const [payeeAddr, setPayeeAddr] = useState<Record<string, string>>({});
  const [sig, setSig] = useState<Record<string, string>>({});
  const [proofs, setProofs] = useState<Record<string, PayeeProof>>({});
  const [note, setNote] = useState<InvoiceRuleResult | null>(null);

  async function run(fn: () => Promise<InvoiceRuleResult | void>) {
    try {
      const r = await fn();
      setNote(r && !r.allowed ? r : null);
      await dir.reload();
    } catch (e) {
      const err = describeServiceError(e);
      setNote({ allowed: false, reason: err.message, nextStep: err.nextStep, code: err.code });
    }
  }

  // The payee signs the challenge off-app, so it has to be shown before the signature exists.
  function challenge(payee: Payee) {
    const client = getSessionClient();
    if (!client) return;
    void run(async () => {
      const proof = await supplierService.challenge(client, dir.treasuryId, payee.id, dir.suppliers.find((s) => s.id === payee.supplierId)?.revision ?? payee.version);
      setProofs((x) => ({ ...x, [payee.id]: proof }));
    });
  }

  function verify(payee: Payee) {
    const client = getSessionClient();
    if (!client) return;
    void run(async () => {
      const out = await verifyPayeeWithSignature({
        client,
        treasuryId: dir.treasuryId,
        payee,
        supplier: dir.suppliers.find((s) => s.id === payee.supplierId),
        actorId,
        proof: proofs[payee.id],
        sign: async () => sig[payee.id] ?? "",
      });
      return out.result;
    });
  }

  return (
    <AppFrame title="Suppliers" description="Payee changes need independent verification before any payment.">
      <div className="stack">
        <GuardNotice guardResult={writeGuard} />
        {!usdc && dir.status !== "loading" ? <AlertBox title={NO_ASSET_NOTICE.title} desc={NO_ASSET_NOTICE.desc} tone="warn" /> : null}
        {ruleNotice(note)}
        {dir.error ? <AlertBox title={dir.error.message} desc={dir.error.nextStep} tone="warn" /> : null}
        <Card labelledBy="sup-new-h">
          <CardHead title="New supplier" id="sup-new-h" />
          <Field label="Supplier name" htmlFor="sup-name"><input id="sup-name" value={name} onChange={(e) => setName(e.target.value)} /></Field>
          <button
            type="button"
            className="btn primary"
            disabled={!writeGuard.allowed || !name.trim() || !actorId}
            onClick={() => {
              const c = getSessionClient();
              if (c && actorId) void run(async () => { await supplierService.create(c, dir.treasuryId, { name: name.trim(), ownerId: actorId }); setName(""); });
            }}
          >
            Create supplier
          </button>
        </Card>
        {dir.suppliers.length === 0 ? (
          <Empty title="No suppliers" desc={dir.status === "loading" ? "Loading..." : "Create a supplier above."} />
        ) : (
          dir.suppliers.map((s) => {
            const payees = dir.payees.filter((p) => p.supplierId === s.id).sort((a, b) => b.version - a.version);
            return (
              <Card key={s.id} labelledBy={`sup-${s.id}`}>
                <CardHead title={s.name} id={`sup-${s.id}`} action={<Badge status={s.status} />} />
                {payees.map((p, idx) => (
                  <div key={p.id} className="stack" style={{ marginBottom: 12 }}>
                    <div className="between wraprow">
                      <span className="small mono">v{p.version} · {p.network} · {p.address}</span>
                      <Badge status={idx > 0 && p.state === "VERIFIED" ? "SUPERSEDED" : p.state} />
                    </div>
                    {p.state === "PROPOSED" ? (
                      <div className="stack">
                        <button type="button" className="btn" disabled={!verifyGuard.allowed} onClick={() => challenge(p)}>Get message to sign</button>
                        {proofs[p.id] ? (
                          <>
                            <p className="small">The payee signs the decoded bytes of this base64 message with the address above (raw ed25519, base64 signature). Expires {proofs[p.id].expiresAt}.</p>
                            <code className="small mono" style={{ wordBreak: "break-all" }}>{proofs[p.id].challenge}</code>
                            <div className="flex wraprow">
                              <label htmlFor={`sig-${p.id}`} className="small">Payee signature</label>
                              <input id={`sig-${p.id}`} value={sig[p.id] ?? ""} onChange={(e) => setSig((x) => ({ ...x, [p.id]: e.target.value }))} />
                              <button type="button" className="btn" disabled={!verifyGuard.allowed} onClick={() => verify(p)}>Verify payee</button>
                            </div>
                          </>
                        ) : null}
                      </div>
                    ) : null}
                  </div>
                ))}
                <div className="flex wraprow">
                  <label htmlFor={`pa-${s.id}`} className="small">Propose payee address</label>
                  <input id={`pa-${s.id}`} value={payeeAddr[s.id] ?? ""} onChange={(e) => setPayeeAddr((x) => ({ ...x, [s.id]: e.target.value }))} />
                  <button
                    type="button"
                    className="btn"
                    disabled={!writeGuard.allowed || !usdc || !(payeeAddr[s.id] ?? "").trim()}
                    onClick={() => {
                      const c = getSessionClient();
                      const address = (payeeAddr[s.id] ?? "").trim();
                      if (c && usdc) void run(async () => { await supplierService.revisePayee(c, dir.treasuryId, s.id, { revision: s.revision, network: "stellar:testnet", asset: usdc.id, address }); });
                    }}
                  >
                    Propose payee
                  </button>
                </div>
              </Card>
            );
          })
        )}
      </div>
    </AppFrame>
  );
}
