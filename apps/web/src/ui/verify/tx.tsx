"use client";

import { useEffect, useRef, useState } from "react";
import { RECLAIM_EXAMPLE } from "../../cctp-proof";
import { parseReceipt, type SettlementReceipt } from "../../settlement";
import { RECORDED_REJECTION } from "../../settlement-cases";
import type { TxCheck } from "../../verify-tx";
import { SettlementReceiptView } from "./settlement";

const OUTCOME: Record<TxCheck["outcome"], string> = {
  SUCCESS: "Succeeded on chain.",
  FAILED: "Failed on chain.",
  PENDING: "Pending. Not yet in a block.",
  NOT_FOUND: "Not found on this network. This is not a success.",
  UNKNOWN: "Unknown. The network could not be read, so nothing is confirmed.",
};

export function TxCheckView() {
  const [hash, setHash] = useState("");
  const [state, setState] = useState<{ busy?: boolean; error?: string; result?: TxCheck }>({});
  const [copied, setCopied] = useState("");

  // Only a bare (Stellar) hash can have a settlement receipt. A failed read never shows the recorded case.
  const [settlement, setSettlement] = useState<{ receipt?: SettlementReceipt; unavailable?: boolean }>({});
  const latest = useRef("");

  async function settle(value: string) {
    setSettlement({});
    if (!/^[0-9a-f]{64}$/.test(value)) return;
    let receipt: SettlementReceipt | null = null;
    try {
      const res = await fetch(`/api/v1/public/settlements/${value}`, { signal: AbortSignal.timeout(30_000) });
      if (res.ok) receipt = parseReceipt(await res.json());
    } catch {
      // unreadable is unavailable
    }
    if (latest.current === value) setSettlement(receipt ? { receipt } : { unavailable: true });
  }

  async function check(value: string) {
    latest.current = value.trim().toLowerCase();
    void settle(latest.current);
    setState({ busy: true });
    setCopied("");
    try {
      const res = await fetch(`/api/verify-tx?hash=${encodeURIComponent(value.trim())}`);
      const body = await res.json();
      setState(res.ok ? { result: body as TxCheck } : { error: body.error ?? "The check failed." });
      // A public record link: the hash is already public on both explorers.
      if (res.ok) window.history.replaceState(window.history.state, "", `/verify?hash=${(body as TxCheck).hash}`);
    } catch {
      setState({ error: "The check failed. Nothing is confirmed." });
    }
  }

  useEffect(() => {
    const query = new URLSearchParams(window.location.search);
    const given = query.get("tx") ?? query.get("hash");
    if (given) {
      setHash(given);
      void check(given);
    }
  }, []);

  const r = state.result;
  const link = r ? `${window.location.origin}/verify?hash=${r.hash}` : "";
  async function copy() {
    try {
      await navigator.clipboard.writeText(link);
      setCopied("Link copied.");
    } catch {
      setCopied("Copy is blocked. Select the link and copy it by hand.");
    }
  }
  return (
    <div className="stack" style={{ maxWidth: 640, paddingTop: 28 }}>
      <p>Read a testnet transaction from public Stellar Horizon or a Sepolia RPC. A Sepolia hash starts with 0x; a Stellar hash does not. A Stellar CCTP burn also gets a settlement receipt: delivery, deposit and who holds the money.</p>
      <form
        className="stack no-print"
        onSubmit={(e) => {
          e.preventDefault();
          void check(hash);
        }}
      >
        <label>
          Transaction hash
          <input value={hash} onChange={(e) => setHash(e.target.value)} required spellCheck={false} autoComplete="off" />
        </label>
        <div>
          <button type="submit" className="btn primary" disabled={state.busy}>{state.busy ? "Checking…" : "Verify transaction"}</button>
        </div>
      </form>
      <div className="no-print">
        <button
          type="button"
          className="btn s"
          disabled={state.busy}
          onClick={() => {
            setHash(RECLAIM_EXAMPLE);
            void check(RECLAIM_EXAMPLE);
          }}
        >
          Check a real example: 1 USDC reclaim
        </button>{" "}
        <button
          type="button"
          className="btn s"
          disabled={state.busy}
          onClick={() => {
            latest.current = "";
            setHash("");
            setState({});
            setSettlement({ receipt: RECORDED_REJECTION });
          }}
        >
          Open the recorded case (snapshot of {RECORDED_REJECTION.evidence.observedAt?.slice(0, 10)})
        </button>
        <p className="small">
          A Sepolia reclaim by the beneficiary, made through the web app with a scripted wallet. It used a separate low-capacity vault, not
          the manifest vault, and is not the L04 record on the demo page.
        </p>
      </div>
      <div role="status">
        {settlement.unavailable ? (
          <p>
            <strong>Settlement receipt unavailable.</strong> Nothing is confirmed about delivery or deposit. Do not resend on this basis.
          </p>
        ) : null}
        {settlement.receipt?.evidence.completeness === "UNSUPPORTED" ? (
          <p>No settlement receipt for this transaction. The single-transaction check is below.</p>
        ) : null}
        {state.error ? <p>{state.error}</p> : null}
        {r ? <p><strong>{OUTCOME[r.outcome]}</strong></p> : null}
      </div>
      {settlement.receipt && settlement.receipt.evidence.completeness !== "UNSUPPORTED" ? (
        <SettlementReceiptView key={`${settlement.receipt.evidence.mode}:${settlement.receipt.source.txHash}`} receipt={settlement.receipt} />
      ) : null}
      {r ? <h2>Single transaction</h2> : null}
      {r ? (
        <dl className="small" style={{ overflowWrap: "anywhere" }}>
          <dt>Network</dt>
          <dd>{r.chain}</dd>
          <dt>{r.chain === "Stellar testnet" ? "Ledger" : "Block"}</dt>
          <dd className="num">{r.block ?? "unknown"}{r.time ? ` (${r.time})` : ""}</dd>
          <dt>Contract called</dt>
          <dd>{r.contract ?? "unknown"}</dd>
          <dt>Token movements</dt>
          <dd>{r.amounts.length ? r.amounts.map((a, i) => <div key={i}>{a}</div>) : "none decoded"}</dd>
          <dt>Published evidence</dt>
          <dd>
            {r.evidence === null ? "Evidence files are not available on this server." : r.evidence.length ? r.evidence.map((f) => <div key={f}>{f}</div>) : "This hash is not in the published evidence."}
          </dd>
          <dt>Explorer</dt>
          <dd><a href={r.explorer} target="_blank" rel="noreferrer">{r.explorer}</a></dd>
        </dl>
      ) : null}
      {r ? (
        <>
          <p className="small">
            Checked: transaction status, block and token movements from a public {r.chain === "Stellar testnet" ? "Horizon server" : "RPC"}.
            Not checked: signatures, contract events, the intent behind it, or final credit. Published evidence means a repository file
            contains this hash.
          </p>
          <div className="stack no-print">
            <label>
              Record link
              <input readOnly value={link} onFocus={(e) => e.target.select()} />
            </label>
            <div className="flex wraprow">
              <button type="button" className="btn s" onClick={() => void copy()}>Copy link</button>
              <button type="button" className="btn s" onClick={() => window.print()}>Print</button>
            </div>
            <p className="small" role="status">{copied}</p>
          </div>
        </>
      ) : null}
    </div>
  );
}
