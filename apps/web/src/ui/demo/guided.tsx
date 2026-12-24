"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { AlertBox, Button, Card, Field, Kv, Pill } from "../primitives";
import { CASE, FEE, POLICY, journeyStart, journeyStep, ledger, type Journey, type JourneyAction, type Phase } from "./journey";

const TITLES: Record<Phase, string> = {
  PROPOSE: "Propose the payment",
  APPROVE: "Collect two approvals",
  DELIVER: "Delivery, then the deposit",
  CLAIM: "Deposit rejected: resolve the claim",
  CLOSED: "Claim closed",
};
const ORDER = Object.keys(TITLES) as Phase[];
const NEXT: Record<Phase, string> = {
  PROPOSE: "the finance operator",
  APPROVE: "two approvers",
  DELIVER: "the vault, which attempts the deposit",
  CLAIM: "only the beneficiary",
  CLOSED: "nobody; the claim is closed",
};
const usdc = (n: number) => `${n.toLocaleString("en-US")} USDC`;

export function GuidedJourney() {
  // History gives Back for free; Next is whichever action the step offers.
  const [history, setHistory] = useState<Journey[]>([journeyStart]);
  const [amount, setAmount] = useState(String(journeyStart.amount));
  const s = history[history.length - 1] ?? journeyStart;
  const [wentBack, setWentBack] = useState(false);
  const act = (a: JourneyAction) => {
    setWentBack(false);
    setHistory([...history, journeyStep(s, a)]);
  };
  const books = ledger(s);
  const step = ORDER.indexOf(s.phase) + 1;
  // The button just pressed disappears with its step; keep keyboard users on the new one.
  const heading = useRef<HTMLHeadingElement>(null);
  const moved = useRef(false);
  useEffect(() => {
    if (moved.current) heading.current?.focus();
    moved.current = true;
  }, [s.phase]);

  return (
    <Card>
      <div className="card-heading">
        <div>
          <h3 ref={heading} tabIndex={-1}>
            {CASE.invoice}: {TITLES[s.phase]}
          </h3>
          <p className="small">
            {CASE.org} paying {CASE.supplier} · step {step} of {ORDER.length}
          </p>
          <p className="small">Acts next: {NEXT[s.phase]}.</p>
        </div>
        <Pill tone="warn">SIMULATED</Pill>
      </div>

      <div className="grid g2" style={{ alignItems: "start" }}>
        <div className="stack" style={{ alignContent: "start", justifyContent: "flex-start" }}>
          {s.phase === "PROPOSE" ? (
            <form
              className="stack"
              onSubmit={(e) => {
                e.preventDefault();
                act({ type: "propose", amount: Number(amount) });
              }}
            >
              <Field label="Gross amount (simulated USDC)" htmlFor="journey-amount" help={`Single payment cap ${usdc(POLICY.single)}. Try 25001.`}>
                <input id="journey-amount" inputMode="numeric" value={amount} onChange={(e) => setAmount(e.target.value)} />
              </Field>
              <Button type="submit" variant="primary">
                Check policy
              </Button>
            </form>
          ) : null}

          {s.phase === "APPROVE" ? (
            <>
              <p className="small">
                {s.approvals.length} of {POLICY.quorum} simulated approvals. The {CASE.operator.toLowerCase()} and the agent cannot approve.
              </p>
              <div className="flex wraprow">
                {CASE.approvers.map((who) => (
                  <Button key={who} disabled={s.approvals.includes(who)} onClick={() => act({ type: "approve", who })}>
                    {s.approvals.includes(who) ? `${who} approved` : `Approve as ${who}`}
                  </Button>
                ))}
              </div>
            </>
          ) : null}

          {s.phase === "DELIVER" ? (
            <>
              <ol className="small">
                <li>Budget reserved: {usdc(s.amount)}</li>
                <li>Stellar source finality (simulated)</li>
                <li>Provider message delivered (simulated)</li>
                <li>Destination vault received {usdc(s.amount - FEE)}</li>
              </ol>
              <p className="small">Delivery is not the deposit. The deposit is a separate action.</p>
              <Button variant="primary" onClick={() => act({ type: "deposit" })}>
                Run the deposit (capacity is full)
              </Button>
            </>
          ) : null}

          {s.phase === "CLAIM" ? (
            <>
              <p className="small">
                Delivery succeeded. The deposit failed with ACTION_CAPACITY_EXCEEDED. Only the beneficiary ({CASE.beneficiary}) can resolve
                the claim of {usdc(s.amount - FEE)}. Recovery never reverses the bridge transfer.
              </p>
              <div className="flex wraprow">
                <Button disabled={s.capacityCleared} onClick={() => act({ type: "clearCapacity" })}>
                  {s.capacityCleared ? "Capacity cleared" : "Simulate capacity clearing"}
                </Button>
                <Button onClick={() => act({ type: "retry" })}>Retry deposit</Button>
                <Button onClick={() => act({ type: "reclaim" })}>Reclaim to beneficiary</Button>
              </div>
            </>
          ) : null}

          {s.phase === "CLOSED" ? (
            <p>
              <strong>
                {s.resolution === "RECLAIMED"
                  ? `${CASE.beneficiary} received ${usdc(books.reclaimed)} on Sepolia (simulated).`
                  : `${usdc(books.applied)} was applied to the deposit on Sepolia (simulated).`}
              </strong>{" "}
              The claim is closed. A second retry or reclaim is refused and moves nothing.
            </p>
          ) : null}

          <div aria-live="polite">
            {s.refusal ? (
              <AlertBox title={`${wentBack ? "Previous example. " : ""}Denied: ${s.refusal.code}`} tone="error">
                {s.refusal.detail}
              </AlertBox>
            ) : null}
          </div>
        </div>

        <div className="stack" style={{ alignContent: "start", justifyContent: "flex-start" }}>
          <Card className="tight">
            <Kv label="Signer">{CASE.operator} proposes, {POLICY.quorum} of {CASE.approvers.length} approve</Kv>
            <Kv label="Recipient">{CASE.beneficiary}</Kv>
            <Kv label="Network">{CASE.network}</Kv>
            <Kv label="Fee">{usdc(FEE)}</Kv>
            <Kv label="Per payment">{usdc(POLICY.single)} · treasury-policy contract, every payment</Kv>
            <Kv label="Daily">{usdc(POLICY.daily)} · contract: sent this UTC day plus all open holds</Kv>
            <Kv label="Exposure">{usdc(POLICY.exposure)} · contract: all ever sent per asset plus open holds; it does not go down</Kv>
            <Kv label="Fee ceiling">{usdc(POLICY.feeCap)} per payment · contract: a fixed amount, not a percentage</Kv>
            <Kv label="Approvals">{POLICY.quorum} · contract counts policy approvers</Kv>
            <p className="small">This preview simulates those checks. Nothing reaches a contract.</p>
            <Kv label="Remaining daily allowance">
              {usdc(POLICY.daily - (s.phase === "PROPOSE" || s.phase === "APPROVE" ? 0 : s.amount))}
            </Kv>
          </Card>
          <Card className="tight">
            <div className="metric-label">Ledger summary (simulated)</div>
            <Kv label="Gross">{usdc(books.gross)}</Kv>
            <Kv label="Fee deducted">{usdc(books.fee)}</Kv>
            <Kv label="Destination credit">{usdc(books.credit)}</Kv>
            <Kv label="Applied to deposit">{usdc(books.applied)}</Kv>
            <Kv label="Reclaimed">{usdc(books.reclaimed)}</Kv>
            <Kv label="Outstanding liability">{usdc(books.liability)}</Kv>
            <Kv label={`Invoice ${CASE.invoice}`}>Open. A deposit or reclaim does not mark it paid.</Kv>
          </Card>
        </div>
      </div>

      <div className="between wraprow" style={{ marginTop: 16 }}>
        <Button size="s" disabled={history.length === 1} onClick={() => { setWentBack(true); setHistory(history.slice(0, -1)); }}>
          Back
        </Button>
        <span className="flex wraprow">
          <Button size="s" onClick={() => { setWentBack(false); setHistory([journeyStart]); setAmount(String(journeyStart.amount)); }}>
            Start over
          </Button>
          <Link className="btn s" href="/app/onboarding">
            Open my testnet workspace
          </Link>
        </span>
      </div>
    </Card>
  );
}
