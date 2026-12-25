"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import {
  FIXTURE_IDS,
  findPayeeForBeneficiary,
  formatAtomicAmount,
  getRouteMeta,
  hasSeventhDigitDust,
  isPositiveCanonicalAmount,
  payeeUsability,
  routeRequiresSeventhDigitDustGuard,
  useSupplierDirectory,
  useTreasury,
  type Action,
  type ActionGuardResult,
  type Decision,
  type Quote,
  type RouteId,
} from "../../client";
import { depositBlock, money, type Capacity } from "../../settlement";
import { AppFrame } from "../app-shell";
import { AlertBox, Card, CardHead, Empty, Field, GuardNotice, Kv, Pill } from "./transfer-bits";
import { UNCONFIRMED_ASSET_TEXT, useAssetIds, useLocalDefault, type AssetKey } from "./environment-values";

export function TransferForm() {
  const { state, guard, requestQuote, createTransferIntent, evaluateTransferIntent } = useTreasury();
  const router = useRouter();
  const [accountId, setAccountId] = useLocalDefault(state.mode, FIXTURE_IDS.primaryAccountId);
  const assetIds = useAssetIds();
  const [assetKey, setAssetKey] = useState<AssetKey>("usdcStellar");
  const asset = assetIds[assetKey];
  const [route, setRoute] = useState<RouteId>("cctp-stellar-sepolia-usdc-v1");
  const [gross, setGross] = useLocalDefault(state.mode, "10000000");
  const [beneficiary, setBeneficiary] = useLocalDefault(state.mode, FIXTURE_IDS.sepoliaBeneficiary);
  const [action, setAction] = useState<Action>("REFERENCE_DEPOSIT");
  const [quote, setQuote] = useState<Quote | null>(null);
  const [createdIntentId, setCreatedIntentId] = useState<string | null>(null);
  // Inputs the shown quote was requested for. Any edit hides the quote, its intent and its decision.
  // shortcut: an older reply arriving after a newer request is not detected; add a request id if seen.
  const [quotedFor, setQuotedFor] = useState("");
  const [decision, setDecision] = useState<Decision | null>(null);
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  useEffect(() => {
    const activeAccounts = state.accounts.filter((a) => a.treasuryId === state.activeTreasuryId && a.enabled);
    const firstValid = activeAccounts[0];
    if (firstValid && !activeAccounts.some((a) => a.id === accountId)) {
      setAccountId(firstValid.id);
    } else if (!firstValid && accountId !== "") {
      setAccountId("");
    }
  }, [state.accounts, state.activeTreasuryId, accountId]);

  useEffect(() => {
    if (state.lastQuote) setQuote(state.lastQuote);
  }, [state.lastQuote]);

  useEffect(() => {
    if (state.lastCreatedIntentId) setCreatedIntentId(state.lastCreatedIntentId);
  }, [state.lastCreatedIntentId]);

  useEffect(() => {
    if (state.lastSimulationDecision) setDecision(state.lastSimulationDecision);
  }, [state.lastSimulationDecision]);

  const inputs = JSON.stringify([route, accountId, assetKey, beneficiary, gross, action]);
  const current = quotedFor === inputs;
  const activePolicy = state.policies.find(
    (p) => p.treasuryId === state.activeTreasuryId && p.state === "ACTIVE",
  );
  const routeMeta = getRouteMeta(route);
  const quoteGuard = guard("quote", { hasActiveGrant: state.delegations.some((d) => !d.revoked) });
  const balance = state.balances.find(
    (b) => b.observation.treasuryId === state.activeTreasuryId && b.observation.accountId === accountId && b.observation.asset === asset,
  );
  const createGuard = guard("createIntent", {
    requiresFreshQuote: true,
    quoteExpiresAt: current ? quote?.expiresAt : undefined,
  });
  const evalGuard = guard("evaluate");
  // shortcut: capacity is read off the quote until the generated Quote type carries it.
  const capacity = current ? (quote as (Quote & { capacity?: Capacity }) | null)?.capacity : undefined;
  const capacityBlock = quote && current ? depositBlock(quote.action, capacity, state.mode !== "LOCAL" && state.backendReachable && state.sessionAuthenticated) : null;
  // A beneficiary that is a known supplier payee must be its latest verified version.
  const directory = useSupplierDirectory();
  const knownPayee = findPayeeForBeneficiary(directory.payees, beneficiary);
  const payeeCheck = knownPayee ? payeeUsability(knownPayee, directory.payees) : null;
  const payeeBlocked = payeeCheck !== null && !payeeCheck.allowed;

  const dustGuardActive = routeRequiresSeventhDigitDustGuard(route);
  const dustWarning =
    dustGuardActive && isPositiveCanonicalAmount(gross) && hasSeventhDigitDust(gross, route);
  const formattedGross = isPositiveCanonicalAmount(gross)
    ? `${formatAtomicAmount(gross, routeMeta.sourceDecimals)} ${routeMeta.symbol}`
    : "-";

  const steps = ["Route & amount", "Quote", "Policy check", "Approval", "Dispatch"];
  const stepClass = (i: number) =>
    i === 0 ? (quote && current ? "done" : "active") : i === 1 ? (quote && current ? (createdIntentId ? "done" : "active") : "") : i === 2 ? (createdIntentId && current ? (decision ? "done" : "active") : "") : i === 3 && decision && current ? "active" : "";

  function handleRouteSelect(nextRoute: RouteId) {
    setRoute(nextRoute);
    const sourceNetwork = nextRoute === "cctp-sepolia-stellar-usdc-v1" ? "eip155:11155111" : "stellar:testnet";
    const source = state.accounts.find(
      (a) => a.treasuryId === state.activeTreasuryId && a.enabled && a.network === sourceNetwork,
    );
    if (source) setAccountId(source.id);
    if (nextRoute === "cctp-stellar-sepolia-usdc-v1") {
      setAssetKey("usdcStellar");
      if (state.mode === "LOCAL") setBeneficiary(FIXTURE_IDS.sepoliaBeneficiary);
    } else if (nextRoute === "cctp-sepolia-stellar-usdc-v1") {
      setAssetKey("usdcSepolia");
      setAction("TRANSFER");
      if (state.mode === "LOCAL") setBeneficiary(FIXTURE_IDS.stellarAdmin);
    } else if (nextRoute === "oft-stellar-sepolia-orblz-v1") {
      setAssetKey("orblz");
      setAction("TRANSFER");
      if (state.mode === "LOCAL") setBeneficiary(FIXTURE_IDS.sepoliaBeneficiary);
    } else if (nextRoute === "its-stellar-sepolia-orbax-v1") {
      setAssetKey("orbax");
      setAction("TRANSFER");
      if (state.mode === "LOCAL") setBeneficiary(FIXTURE_IDS.sepoliaBeneficiary);
    }
  }

  return (
    <AppFrame
      title="New transfer"
      description="Check the route, beneficiary, fee ceiling and minimum receipt."
      actions={
        <Link href="/app/transfers" className="btn">
          &larr; Transfers
        </Link>
      }
    >
      <div className="flow-steps">
        {steps.map((x, i) => (
          <div key={x} className={`flowstep ${stepClass(i)}`.trim()}>
            {i + 1} · {x}
          </div>
        ))}
      </div>

      {feedback && !feedback.allowed ? (
        <div style={{ marginBottom: 16 }}>
          <GuardNotice guardResult={feedback} />
        </div>
      ) : null}

      <div className="app-split">
        <div className="stack">
          <Card labelledBy="nt-source-h">
            <CardHead title="Source" id="nt-source-h" />
            <div role="group" aria-label="Transfer direction" className="flex wraprow" style={{ gap: 8, marginBottom: 12 }}>
              {([["cctp-stellar-sepolia-usdc-v1", "Stellar \u2192 Sepolia"], ["cctp-sepolia-stellar-usdc-v1", "Sepolia \u2192 Stellar"]] as const).map(([id, label]) => {
                const on = routeMeta.destNetwork === (id === "cctp-stellar-sepolia-usdc-v1" ? "eip155:11155111" : "stellar:testnet");
                return (
                  <button key={id} type="button" className={`btn s ${on ? "primary" : ""}`} aria-pressed={on} onClick={() => handleRouteSelect(id)}>
                    {label} USDC
                  </button>
                );
              })}
            </div>
            {routeMeta.destNetwork === "stellar:testnet" ? (
              <p className="small" style={{ marginBottom: 12 }}>Assisted funding: your Ethereum wallet signs on Sepolia. The active policy must still list this route.</p>
            ) : null}
            <div className="form-grid">
              <Field label="Source treasury account" htmlFor="nt-account" full>
                <select id="nt-account" value={accountId} onChange={(e) => setAccountId(e.target.value)}>
                  {state.accounts
                    .filter((a) => a.treasuryId === state.activeTreasuryId && a.enabled)
                    .map((a) => (
                      <option key={a.id} value={a.id}>
                        {a.network} · {a.address}
                      </option>
                    ))}
                </select>
              </Field>
              <h4 style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Asset</h4>
              <Field label="Source asset" htmlFor="nt-asset">
                <select id="nt-asset" value={assetKey} onChange={(e) => setAssetKey(e.target.value as AssetKey)}>
                  <option value="usdcStellar">Stellar Testnet USDC (7 decimals)</option>
                  <option value="usdcSepolia">Sepolia USDC (6 decimals)</option>
                  <option value="orblz">ORBLZ (7 decimals)</option>
                  <option value="orbax">ORBAX (6 decimals)</option>
                </select>
              </Field>
              {!asset ? <p className="small" role="status">{UNCONFIRMED_ASSET_TEXT}</p> : null}
              <h4 style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Direction</h4>
              <Field label="Directed route" htmlFor="nt-route">
                <select id="nt-route" value={route} onChange={(e) => handleRouteSelect(e.target.value as RouteId)}>
                  <option value="cctp-stellar-sepolia-usdc-v1">cctp-stellar-sepolia-usdc-v1 (Stellar -&gt; Sepolia · 7-&gt;6)</option>
                  <option value="cctp-sepolia-stellar-usdc-v1">cctp-sepolia-stellar-usdc-v1 (Sepolia -&gt; Stellar · 6-&gt;7)</option>
                  <option value="oft-stellar-sepolia-orblz-v1">oft-stellar-sepolia-orblz-v1 (Stellar -&gt; Sepolia · 7-&gt;6)</option>
                  <option value="its-stellar-sepolia-orbax-v1">its-stellar-sepolia-orbax-v1 (Stellar -&gt; Sepolia · 6-&gt;6)</option>
                </select>
              </Field>
              <Field
                label="Destination beneficiary"
                htmlFor="nt-ben"
                help={
                  routeMeta.destNetwork === "stellar:testnet"
                    ? "Enter a Stellar G/C address matching policy allowlist."
                    : "Enter a Sepolia 0x EOA/contract address matching policy allowlist."
                }
                full
              >
                <input id="nt-ben" value={beneficiary} onChange={(e) => setBeneficiary(e.target.value)} />
              </Field>
            </div>
          </Card>

          <Card labelledBy="nt-amt-h">
            <CardHead title="Amount and destination action" id="nt-amt-h" />
            <div className="form-grid">
              <Field
                label={`Gross atomic units (${routeMeta.sourceDecimals} decimals · ${routeMeta.symbol})`}
                htmlFor="nt-gross"
                help={`Preview: ${formattedGross} (${routeMeta.conversionLabel} precision)`}
              >
                <input id="nt-gross" inputMode="numeric" value={gross} onChange={(e) => setGross(e.target.value)} />
              </Field>
              <h4 style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Action</h4>
              <Field label="Destination action" htmlFor="nt-action">
                <select id="nt-action" value={action} onChange={(e) => setAction(e.target.value as Action)}>
                  {route === "cctp-stellar-sepolia-usdc-v1" ? (
                    <option value="REFERENCE_DEPOSIT">REFERENCE_DEPOSIT</option>
                  ) : null}
                  <option value="TRANSFER">TRANSFER</option>
                </select>
              </Field>
            </div>
            <div className="data-note" style={{ marginTop: 14 }}>
              {dustGuardActive
                ? `Normalization (${routeMeta.conversionLabel}) on ${route} rejects seventh-digit dust (amount must be divisible by 10).`
                : `${route} uses native ${routeMeta.sourceDecimals}-decimal precision (${routeMeta.conversionLabel}) with no seventh-digit truncation.`}
            </div>
            {routeMeta.requiresSepoliaErc20Approve ? (
              <div style={{ marginTop: 12 }}>
                <AlertBox
                  title="Inbound Sepolia ERC-20 allowance pre-step"
                  desc="Dispatching cctp-sepolia-stellar-usdc-v1 checks live Sepolia USDC allowance for SEPOLIA_MESSENGER first. If allowance is below the transfer gross, the backend prepares Phase::Approve (approve) before depositForBurnWithHook."
                  tone="warn"
                />
              </div>
            ) : null}
            {dustWarning ? (
              <div style={{ marginTop: 12 }}>
                <AlertBox
                  title="Invalid amount"
                  desc="Reject seventh-digit dust on 7-to-6 routes (amount must be divisible by 10)."
                  tone="error"
                  role="alert"
                />
              </div>
            ) : null}
          </Card>

          <Card labelledBy="nt-quote-h">
            <CardHead title="Quote" id="nt-quote-h" />
            <GuardNotice guardResult={quoteGuard} />
            <div className="flex wraprow" style={{ marginTop: quoteGuard.allowed ? 0 : 12 }}>
              <button
                type="button"
                className="btn primary"
                disabled={!quoteGuard.allowed || dustWarning || !asset}
                onClick={() => {
                  const res = requestQuote(route, accountId, asset, gross, beneficiary, action);
                  setFeedback(res.guard);
                  setQuotedFor(inputs);
                  setQuote(res.quote ?? null);
                  setCreatedIntentId(null);
                  setDecision(null);
                }}
              >
                Get quote
              </button>
            </div>
          </Card>

          <Card labelledBy="nt-policy-h">
            <CardHead title="Policy" id="nt-policy-h" />
            <GuardNotice guardResult={createGuard} />
            {payeeBlocked ? <AlertBox title={`${payeeCheck?.code}: ${payeeCheck?.reason}`} desc={payeeCheck?.nextStep ?? ""} tone="warn" /> : null}
            <div className="flex wraprow" style={{ marginTop: createGuard.allowed ? 0 : 12 }}>
              <button
                type="button"
                className="btn primary"
                disabled={!createGuard.allowed || !quote || !current || !activePolicy || payeeBlocked || capacityBlock !== null}
                onClick={() => {
                  if (!quote || !activePolicy) return;
                  const res = createTransferIntent(quote.id, activePolicy.id);
                  setFeedback(res.guard);
                  if (res.intentId) setCreatedIntentId(res.intentId);
                }}
              >
                Create intent
              </button>
              <button
                type="button"
                className="btn"
                disabled={!evalGuard.allowed || !createdIntentId || !current || capacityBlock !== null}
                onClick={() => {
                  if (!createdIntentId) return;
                  const res = evaluateTransferIntent(createdIntentId);
                  setFeedback(res.guard);
                  if (res.decision) setDecision(res.decision);
                  if (res.guard.allowed) router.push(`/app/transfers/${createdIntentId}`);
                }}
              >
                Check policy
              </button>
            </div>
            {decision && current ? <p style={{ marginTop: 12 }}>{decision.reasons.join(" ")}</p> : null}
          </Card>
        </div>

        <div className="stack">
          <div id="quote-summary">
            {quote && current ? (
              <Card>
                <CardHead title="Quote preview" action={<Pill label="Quote" tone="brand" />} />
                <Kv label="Route"><code>{quote.route}</code></Kv>
                <Kv label="Gross"><span className="num">{formatAtomicAmount(quote.gross, routeMeta.sourceDecimals)} {routeMeta.symbol}</span></Kv>
                {capacity ? (
                  <>
                    <Kv label="Net arriving">
                      <span className="num">
                        {money(capacity.netMin, 6)}{capacity.netMin === capacity.netMax ? "" : ` to ${money(capacity.netMax, 6)}`} {routeMeta.symbol}
                      </span>
                    </Kv>
                    <Kv label="Deposit cap"><span className="num">{money(capacity.cap, 6)} {routeMeta.symbol}</span></Kv>
                    <Kv label="Capacity check">{capacity.status === "FITS" ? "Fits the cap" : capacity.status === "EXCEEDS" ? "Over the cap" : "Not confirmed"}</Kv>
                  </>
                ) : quote.action === "REFERENCE_DEPOSIT" ? (
                  <Kv label="Capacity check">Not read</Kv>
                ) : null}
                {capacityBlock ? <AlertBox title="Signing blocked" desc={capacityBlock} tone="error" role="alert" /> : null}
                <Kv label="Fee estimate"><span className="num">{formatAtomicAmount(quote.fee, routeMeta.sourceDecimals)} {routeMeta.symbol} ({quote.fee})</span></Kv>
                <Kv label="Fee ceiling"><span className="num">{quote.feeCap}</span></Kv>
                <Kv label="Minimum receipt"><span className="num">{formatAtomicAmount(quote.minimum, routeMeta.destDecimals)} ({quote.minimum})</span></Kv>
                <Kv label="Expiry">
                  <span className="num">Quote expires at: {quote.expiresAt} (120s window)</span>
                </Kv>
                <AlertBox
                  title="Review required"
                  desc="A quote is not authorization. Create an intent and check policy before admin approval. A dispatched source transfer cannot be reversed."
                />
              </Card>
            ) : (
              <Card>
                <CardHead title="Quote preview" />
                <Empty title="No quote yet" desc="Enter a route, beneficiary and amount, then request a quote." />
              </Card>
            )}
          </div>
          <Card labelledBy="nt-approval-h">
            <CardHead title="Approval" id="nt-approval-h" />
            <Kv label="Active policy">{activePolicy ? <Pill label={activePolicy.state} tone="success" /> : "None"}</Kv>
            {balance ? (
              <Kv label="Source balance">
                <span className="num">
                  {formatAtomicAmount(balance.available, routeMeta.sourceDecimals)} available, {formatAtomicAmount(balance.held, routeMeta.sourceDecimals)} held {routeMeta.symbol}
                </span>
              </Kv>
            ) : (
              <Kv label="Source balance">Not observed</Kv>
            )}
            <Kv label="Replay protection">Single-use nonce</Kv>
            <Kv label="Destination action">
              {routeMeta.supportsVaultRecovery ? "OrbitraVault verified deposit" : "Direct destination settlement"}
            </Kv>
            <AlertBox
              title="Human approval"
              desc="Authorized human administrators review and sign the bound digest before any reservation or dispatch."
              tone="warn"
            />
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
