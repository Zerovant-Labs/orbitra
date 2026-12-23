"use client";

import type { SettlementPlan, SettlementPlanInput, R3MutationOptions } from "@orbitra/sdk/r3";
import { useRef, useState } from "react";
import { idempotencyKeys, r4Failure, type R4Failure } from "../../r4";
import { AlertBox, Button, Card, CardHead, Field } from "../primitives";
import { checkPlan, MAX_LEGS, NETWORKS, type LegDraft, type PlanDraft } from "./b06-plan";
import { FailureNotice } from "./r4-bits";

const LEG: LegDraft = { recipient: "", mode: "bps", value: "", minShares: "" };

export function draftOf(p?: SettlementPlan): PlanDraft {
  if (!p) return { asset: "", network: NETWORKS[0], net: "", feeCap: "", sponsorAtoms: "0", legs: [LEG] };
  return {
    asset: p.asset,
    network: p.network,
    net: p.net,
    feeCap: p.feeCap,
    sponsorAtoms: p.sponsorAtoms,
    legs: p.legs.map((l) => ({
      recipient: l.recipient,
      mode: l.fixed != null ? "fixed" : "bps",
      value: String(l.fixed ?? l.bps),
      minShares: l.minShares ?? "",
    })),
  };
}

export function PlanEditor({ title, submitLabel, note, initial, role, send, onDone }: {
  title: string;
  submitLabel: string;
  note: string;
  initial?: SettlementPlan;
  role: string;
  send: (plan: SettlementPlanInput, m: R3MutationOptions) => Promise<SettlementPlan>;
  onDone: (p: SettlementPlan) => void;
}) {
  const [draft, setDraft] = useState(() => draftOf(initial));
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<R4Failure | null>(null);
  const keys = useRef(idempotencyKeys());
  const { errors, amounts, remainder, plan } = checkPlan(draft);
  const allowed = role === "ADMIN";
  const prefix = `b06-${title.replace(/\W+/g, "-")}`;

  const set = (patch: Partial<PlanDraft>) => setDraft((d) => ({ ...d, ...patch }));
  const setLeg = (i: number, patch: Partial<LegDraft>) => set({ legs: draft.legs.map((l, j) => (j === i ? { ...l, ...patch } : l)) });
  const text = (id: string, label: string, value: string, onChange: (v: string) => void, numeric = false, full = false) => (
    <Field label={label} htmlFor={`${prefix}-${id}`} full={full}>
      <input id={`${prefix}-${id}`} value={value} disabled={busy} inputMode={numeric ? "numeric" : undefined} onChange={(e) => onChange(e.target.value)} />
    </Field>
  );

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    // The service decides who may write, as in ActionForm; the button is disabled for other roles.
    if (errors.length) return;
    const signature = JSON.stringify([initial?.digest ?? null, plan]);
    setBusy(true);
    setFailure(null);
    try {
      const data = await send(plan as SettlementPlanInput, { idempotencyKey: keys.current.for(signature) });
      keys.current.settle(signature);
      onDone(data);
    } catch (err) {
      const f = r4Failure(err);
      keys.current.settle(signature, f);
      setFailure(f);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card>
      <CardHead title={title} />
      <form className="form-grid" onSubmit={submit}>
        {text("asset", "Asset", draft.asset, (asset) => set({ asset }))}
        <Field label="Network" htmlFor={`${prefix}-network`}>
          <select id={`${prefix}-network`} value={draft.network} disabled={busy} onChange={(e) => set({ network: e.target.value })}>
            {NETWORKS.map((n) => <option key={n} value={n}>{n}</option>)}
          </select>
        </Field>
        {text("net", "Net, base units", draft.net, (net) => set({ net }), true)}
        {text("fee", "Fee cap, base units", draft.feeCap, (feeCap) => set({ feeCap }), true)}
        {text("sponsor", "Sponsor amount, base units", draft.sponsorAtoms, (sponsorAtoms) => set({ sponsorAtoms }), true)}
        {draft.legs.map((l, i) => (
          <fieldset key={i} className="field full form-grid">
            <legend>Leg {i}{amounts ? `: receives ${amounts[i]}` : ""}</legend>
            {text(`r${i}`, "Recipient", l.recipient, (recipient) => setLeg(i, { recipient }), false, true)}
            <Field label="Share type" htmlFor={`${prefix}-m${i}`}>
              <select id={`${prefix}-m${i}`} value={l.mode} disabled={busy} onChange={(e) => setLeg(i, { mode: e.target.value as LegDraft["mode"] })}>
                <option value="bps">Basis points of the rest</option>
                <option value="fixed">Fixed base units</option>
              </select>
            </Field>
            {text(`v${i}`, l.mode === "bps" ? "Basis points" : "Fixed amount", l.value, (value) => setLeg(i, { value }), true)}
            {text(`s${i}`, "Minimum shares, deposit legs only (optional)", l.minShares, (minShares) => setLeg(i, { minShares }), true)}
            {draft.legs.length > 1 ? (
              <div className="field full">
                <Button type="button" disabled={busy} onClick={() => set({ legs: draft.legs.filter((_, j) => j !== i) })}>Remove leg {i}</Button>
              </div>
            ) : null}
          </fieldset>
        ))}
        <div className="field full">
          <Button type="button" disabled={busy || draft.legs.length >= MAX_LEGS} onClick={() => set({ legs: [...draft.legs, LEG] })}>Add leg</Button>
          <span className="help" role="status">
            {remainder === null ? "Enter the net to preview the split." : `Unallocated remainder: ${remainder} base units.`}
          </span>
          {errors.length ? <ul className="help">{errors.map((m) => <li key={m}>{m}</li>)}</ul> : null}
          <span className="help">{note}</span>
          {!allowed ? <span className="help">Needs role ADMIN. Your role is {role}.</span> : null}
          <Button type="submit" disabled={busy || !allowed || errors.length > 0}>{busy ? "Waiting for the service" : submitLabel}</Button>
        </div>
      </form>
      {failure ? (
        <>
          <FailureNotice failure={failure} />
          {failure.kind === "unknown" ? <AlertBox title="It may or may not have been recorded. Sending the same values again reuses the same request key." tone="warn" /> : null}
        </>
      ) : null}
    </Card>
  );
}
