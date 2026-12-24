"use client";

import { useEffect, useState } from "react";
import type { TxCheck } from "../../verify-tx";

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

  async function check(value: string) {
    setState({ busy: true });
    try {
      const res = await fetch(`/api/verify-tx?hash=${encodeURIComponent(value.trim())}`);
      const body = await res.json();
      setState(res.ok ? { result: body as TxCheck } : { error: body.error ?? "The check failed." });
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
  return (
    <div className="stack" style={{ maxWidth: 640, paddingTop: 28 }}>
      <p>Read a testnet transaction from public Stellar Horizon or a Sepolia RPC. A Sepolia hash starts with 0x; a Stellar hash does not.</p>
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
      <div role="status">
        {state.error ? <p>{state.error}</p> : null}
        {r ? <p><strong>{OUTCOME[r.outcome]}</strong></p> : null}
      </div>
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
    </div>
  );
}
