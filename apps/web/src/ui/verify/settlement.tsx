"use client";

import { useState } from "react";
import { answers, chainLinks, decision, headline, jsonHref, type SettlementReceipt } from "../../settlement";
import { Button, Card, Kv, Pill } from "../primitives";

/** One settlement receipt, live or recorded. `stepper` walks the public transactions one at a time; `edited` copies have no JSON to open. */
export function SettlementReceiptView({ receipt: r, stepper = false, edited = false }: { receipt: SettlementReceipt; stepper?: boolean; edited?: boolean }) {
  const [step, setStep] = useState(0);
  const recorded = r.evidence.mode === "RECORDED";
  const complete = r.evidence.completeness === "COMPLETE";
  const links = chainLinks(r);
  const at = Math.min(step, links.length - 1);
  const missing = r.evidence.missing ?? [];
  return (
    <Card>
      <div className="stack" style={{ overflowWrap: "anywhere" }}>
        <div className="flex wraprow">
          <Pill tone={recorded ? "warn" : "info"}>{recorded ? "RECORDED SNAPSHOT · not a live read" : "LIVE TESTNET READ"}</Pill>
          <Pill tone={complete ? "success" : "warn"}>EVIDENCE {r.evidence.completeness}</Pill>
        </div>
        <p className="small">
          {recorded ? "Captured" : "Observed"} {r.evidence.observedAt ?? "at an unknown time"}
          {r.evidence.finalizedBlock != null ? ` · finalized Sepolia block ${r.evidence.finalizedBlock}` : ""}
        </p>
        <div role="status">
          <h2 className="num">{headline(r)}</h2>
          <p>
            <strong>{decision(r)}</strong>
          </p>
        </div>
        <dl className="stack">
          {answers(r).map(([question, answer]) => (
            <div key={question}>
              <dt className="small">{question}</dt>
              <dd>{answer}</dd>
            </div>
          ))}
        </dl>
        {complete && r.explanation ? <p className="small">{r.explanation}</p> : null}
        {missing.length ? <p className="small">Missing: {missing.map((item) => item.replace(/\.$/, "")).join(", ")}.</p> : null}

        <h3>Public transactions</h3>
        <ol className="small">
          {links.map((l, i) => (
            <li key={`${i}-${l.url}`} aria-current={stepper && i === at ? "step" : undefined}>
              <a href={l.url} target="_blank" rel="noreferrer">
                {stepper && i === at ? <strong>{l.label}</strong> : l.label}
              </a>
            </li>
          ))}
        </ol>
        {stepper ? (
          <div className="flex wraprow">
            <Button size="s" disabled={at === 0} onClick={() => setStep(at - 1)}>
              Previous step
            </Button>
            <Button size="s" disabled={at === links.length - 1} onClick={() => setStep(at + 1)}>
              Next step
            </Button>
            <span className="small" role="status">
              Step {at + 1} of {links.length}: {links[at]?.label}
            </span>
          </div>
        ) : null}

        <details>
          <summary>Technical fields</summary>
          <Kv label="Source hash">{r.source.txHash}</Kv>
          <Kv label="Circle nonce">{r.delivery.nonce ?? "unknown"}</Kv>
          <Kv label="Intent digest">{r.binding.digest ?? "unknown"}</Kv>
          <Kv label="Vault">{r.binding.vault ?? "unknown"}</Kv>
          <Kv label="Deposit contract">{r.binding.target ?? "unknown"}</Kv>
          <Kv label="Beneficiary">{r.binding.beneficiary ?? "unknown"}</Kv>
        </details>
        {edited ? null : (
          <p className="small">
            <a href={jsonHref(r)} target="_blank" rel="noreferrer">
              Open JSON{recorded ? ` (recorded snapshot of ${r.evidence.observedAt?.slice(0, 10) ?? "unknown date"})` : ""}
            </a>
          </p>
        )}
        <p className="small">Public chain facts only. This page grants no authority to move funds.</p>
      </div>
    </Card>
  );
}
