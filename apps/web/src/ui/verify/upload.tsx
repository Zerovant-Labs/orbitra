"use client";

import Link from "next/link";
import { useState } from "react";
import { checkBundle, MAX_BUNDLE_BYTES, type BundleCheck } from "./check";
import "./print.css";

export function BundleUploadView() {
  const [result, setResult] = useState<BundleCheck | null>(null);
  async function onFile(file: File | undefined) {
    setResult(null);
    if (!file) return;
    if (file.size > MAX_BUNDLE_BYTES) return setResult({ kind: "INVALID", reason: "File is larger than 256 KiB." });
    try {
      setResult(checkBundle(await file.text()));
    } catch {
      setResult({ kind: "INVALID", reason: "The file could not be read." });
    }
  }
  const checked = result?.kind === "CHECKED" ? result : null;
  return (
    <div className="stack receipt-print" style={{ maxWidth: 640, margin: "48px auto", padding: "0 20px" }}>
      <h1>Offline receipt check</h1>
      <p>
        <strong>OFFLINE INTEGRITY CHECK.</strong> The file stays in this browser. The check only tests that the bundle agrees with itself.
        It does not prove who issued it, that any transfer happened, or that anything is final now.
      </p>
      <label className="no-print">
        Sanitized receipt bundle (JSON)
        <input type="file" accept=".json,application/json" onChange={(e) => void onFile(e.target.files?.[0])} />
      </label>
      <div role="status">
        {result?.kind === "INVALID" ? <p>Not checked. {result.reason}</p> : null}
        {checked ? (
          <p>
            {checked.report.integrityOk ? "Offline integrity: checks passed." : "Offline integrity: checks FAILED. Do not rely on the values below."}{" "}
            Current finality: not established.
          </p>
        ) : null}
      </div>
      {checked ? (
        <>
          {checked.report.findings.length ? (
            <ul className="small">
              {checked.report.findings.map((f, i) => (
                <li key={i}><code>{f.code}</code> {f.detail}</li>
              ))}
            </ul>
          ) : null}
          <dl className="small" style={{ overflowWrap: "anywhere" }}>
            <dt>Receipt ID</dt>
            <dd>{checked.bundle.receipt.id}</dd>
            <dt>Transaction</dt>
            <dd>{checked.bundle.receipt.txId}</dd>
            <dt>Beneficiary</dt>
            <dd>{checked.bundle.receipt.beneficiary}</dd>
            <dt>Bundle digest</dt>
            <dd>{checked.bundle.bundleDigest}</dd>
            <dt>Asset</dt>
            <dd>{checked.bundle.receipt.asset}</dd>
            <dt>Gross amount</dt>
            <dd>Not recorded in this bundle.</dd>
            <dt>Fee (base units)</dt>
            <dd className="num">{checked.bundle.receipt.fee}</dd>
            <dt>Net received (base units)</dt>
            <dd className="num">{checked.bundle.receipt.actual}</dd>
            <dt>Finality recorded at capture</dt>
            <dd>{checked.bundle.finality ?? "none"}</dd>
            <dt>Observed at (as stated in the file)</dt>
            <dd className="num">{checked.bundle.receipt.observedAt}</dd>
          </dl>
          <p className="no-print">
            {checked.report.integrityOk ? (
              <>
                {/* The parsed bundle holds only allowlisted fields. */}
                <a download="orbitra-receipt-bundle.json" href={`data:application/json;charset=utf-8,${encodeURIComponent(JSON.stringify(checked.bundle))}`}>
                  Download sanitized bundle
                </a>{" "}
              </>
            ) : null}
            <button type="button" onClick={() => window.print()}>Print or save as PDF</button>
          </p>
        </>
      ) : null}
      <p className="small no-print"><Link href="/">Back to home</Link></p>
    </div>
  );
}
