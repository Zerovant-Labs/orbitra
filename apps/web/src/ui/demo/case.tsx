"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { CHANGES, capacityStatus, checkReceipt, money } from "../../settlement";
import { RECORDED_APPLIED, RECORDED_REJECTION } from "../../settlement-cases";
import { Card, Kv, Pill } from "../primitives";
import { SettlementReceiptView } from "../verify/settlement";

const MODES = [
  ["replay", "Replay recorded case"],
  ["live", "Check live hash"],
  ["changed", "Try changed evidence"],
] as const;
const CASES = [
  ["rejection", "Recorded failure"],
  ["prevented", "Same input, prevented"],
  ["success", "Verified success"],
] as const;

function Tabs<T extends string>({ label, items, value, onChange }: { label: string; items: readonly (readonly [T, string])[]; value: T; onChange: (v: T) => void }) {
  return (
    <div className="preview-tabs" role="group" aria-label={label}>
      {items.map(([id, text]) => (
        <button key={id} type="button" aria-pressed={value === id} onClick={() => onChange(id)}>
          {text}
        </button>
      ))}
    </div>
  );
}

/** The preflight's own arithmetic on the recorded input. No transaction exists for this case. */
function Prevented() {
  const { net } = RECORDED_REJECTION.amounts;
  const cap = RECORDED_REJECTION.binding.depositCap;
  const status = capacityStatus(cap, net, net);
  return (
    <Card>
      <div className="stack">
        <div className="flex wraprow">
          <Pill tone="warn">PREFLIGHT CALCULATION · no transaction</Pill>
          <Pill tone={status === "FITS" ? "success" : "error"}>CAPACITY {status}</Pill>
        </div>
        <h2>Stopped before the burn. No signature requested.</h2>
        <Kv label="Amount that would arrive">{money(net, 6)} USDC</Kv>
        <Kv label="Deposit cap">{money(cap, 6)} USDC</Kv>
        <p>
          The recorded transfer passed this input, paid for delivery and was rejected twice. With the check, nothing leaves the treasury. An
          amount of {money(cap, 6)} USDC or less fits the cap.
        </p>
      </div>
    </Card>
  );
}

export function RecordedCase() {
  const [mode, setMode] = useState<(typeof MODES)[number][0]>("replay");
  const [which, setWhich] = useState<(typeof CASES)[number][0]>("rejection");
  const [change, setChange] = useState(CHANGES[0]![0]);
  const [hash, setHash] = useState(RECORDED_REJECTION.source.txHash);
  const router = useRouter();
  const live = `/verify?hash=${encodeURIComponent(hash.trim())}`;
  const edit = CHANGES.find(([id]) => id === change)!;
  const checked = checkReceipt(edit[2](RECORDED_REJECTION), RECORDED_REJECTION.binding);
  return (
    <section className="stack" aria-label="Recorded case">
      <Tabs label="What to do with the case" items={MODES} value={mode} onChange={setMode} />

      {mode === "replay" ? (
        <>
          <Tabs label="Case" items={CASES} value={which} onChange={setWhich} />
          {which === "rejection" ? <SettlementReceiptView key="rejection" receipt={RECORDED_REJECTION} stepper /> : null}
          {which === "prevented" ? <Prevented /> : null}
          {which === "success" ? <SettlementReceiptView key="success" receipt={RECORDED_APPLIED} stepper /> : null}
        </>
      ) : null}

      {mode === "live" ? (
        <Card>
          {/* A link, not a submit button: the preview itself never reads the network. */}
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              router.push(live);
            }}
          >
            <label>
              Stellar testnet burn hash
              <input value={hash} onChange={(e) => setHash(e.target.value)} spellCheck={false} autoComplete="off" />
            </label>
            <p className="small">Leaves this preview. The verify page reads public testnet and needs no wallet.</p>
            <div>
              <Link className="btn primary" href={live}>
                Check on the verify page
              </Link>
            </div>
          </form>
        </Card>
      ) : null}

      {mode === "changed" ? (
        <>
          <label>
            Change the recorded evidence
            <select value={change} onChange={(e) => setChange(e.target.value)}>
              {CHANGES.map(([id, text]) => (
                <option key={id} value={id}>
                  {text}
                </option>
              ))}
            </select>
          </label>
          <p className="small">A consistency check of the edited copy in your browser, against the recorded approval. It reads no chain.</p>
          <div role="status">
            {checked.notes.length ? (
              <ul>
                {checked.notes.map((n) => (
                  <li key={n}>{n}</li>
                ))}
              </ul>
            ) : (
              <p>No inconsistency found.</p>
            )}
          </div>
          <SettlementReceiptView key={change} receipt={checked.receipt} edited />
        </>
      ) : null}
    </section>
  );
}
