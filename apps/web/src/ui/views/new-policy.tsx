"use client";

import { useRef, useState, type FormEvent } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { FIXTURE_IDS, useTreasury, type Action, type RouteId } from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { AlertBox, Button, ButtonLink, Card, CardHead, Field, Kv } from "../primitives";

export function NewPolicyView() {
  const { state, guard, createPolicyDraft } = useTreasury();
  const router = useRouter();
  const errorSummaryRef = useRef<HTMLDivElement | null>(null);

  // Ordered Rules fields: start, end, asset, routes, beneficiaries, actions, perIntent, daily, exposure, feeCap, nativeCap, minimum, threshold, approvers
  const [start, setStart] = useState("2026-12-18T12:00:00Z");
  const [end, setEnd] = useState("2026-12-29T12:00:00Z");
  const [asset, setAsset] = useState<string>(
    state.mode === "LOCAL" ? FIXTURE_IDS.usdcStellarAsset : "",
  );
  const [route, setRoute] = useState<RouteId>("cctp-stellar-sepolia-usdc-v1");
  const [beneficiary, setBeneficiary] = useState<string>(
    state.mode === "LOCAL" ? FIXTURE_IDS.sepoliaBeneficiary : "",
  );
  const [action, setAction] = useState<Action>("REFERENCE_DEPOSIT");
  const [perIntent, setPerIntent] = useState("30000000");
  const [daily, setDaily] = useState("40000000");
  const [exposure, setExposure] = useState("60000000");
  const [feeCap, setFeeCap] = useState("100000");
  const [nativeCap, setNativeCap] = useState("5000000");
  const [minimum, setMinimum] = useState("990000");
  const [threshold, setThreshold] = useState("1");
  const [approver, setApprover] = useState<string>(
    state.mode === "LOCAL" ? FIXTURE_IDS.stellarAdmin : "",
  );
  const [submitError, setSubmitError] = useState<string | null>(null);

  const createGuard = guard("createPolicy", { expectedNetwork: "stellar:testnet" });
  const nextVersion = Math.max(0, ...state.policies.filter((p) => p.treasuryId === state.activeTreasuryId).map((p) => p.version)) + 1;
  const assetLabel = asset === FIXTURE_IDS.orblzAsset ? "ORBLZ" : "Stellar Testnet USDC";

  function handleSave(event: FormEvent) {
    event.preventDefault();
    const res = createPolicyDraft({
      start,
      end,
      asset,
      routes: [route],
      beneficiaries: [beneficiary],
      actions: [action],
      perIntent,
      daily,
      exposure,
      feeCap,
      nativeCap,
      minimum,
      threshold: Number.parseInt(threshold, 10) || 0,
      approvers: [approver],
    });
    if (!res.allowed) {
      setSubmitError(`${res.reason} ${res.nextStep}`);
      window.setTimeout(() => errorSummaryRef.current?.focus(), 0);
      return;
    }
    setSubmitError(null);
    router.push("/app/policies");
  }

  return (
    <AppFrame
      title="New policy"
      description="Choose one asset and set limits in its native units."
      actions={
        <ButtonLink href="/app/policies">{"\u2190"} Policies</ButtonLink>
      }
    >
      <div className="app-split">
        <form onSubmit={handleSave} className="stack" noValidate>
          <GuardedNotice guardResult={createGuard} />
          {submitError ? (
            <div ref={errorSummaryRef} tabIndex={-1}>
              <AlertBox title="Check the highlighted fields." tone="error" role="alert">
                {submitError}
              </AlertBox>
            </div>
          ) : null}

          <Card aria-labelledby="np-asset-h">
            <CardHead title={<span id="np-asset-h">Asset and permitted destination</span>} />
            <div className="form-grid">
              <Field label="Policy asset" htmlFor="np-asset">
                <select id="np-asset" value={asset} onChange={(e) => setAsset(e.target.value)}>
                  <option value={FIXTURE_IDS.usdcStellarAsset}>Stellar Testnet USDC (7 decimals)</option>
                  <option value={FIXTURE_IDS.orblzAsset}>ORBLZ (7 decimals)</option>
                </select>
              </Field>
              <Field label="Permitted route" htmlFor="np-route">
                <select id="np-route" value={route} onChange={(e) => setRoute(e.target.value as RouteId)}>
                  <option value="cctp-stellar-sepolia-usdc-v1">cctp-stellar-sepolia-usdc-v1</option>
                  <option value="oft-stellar-sepolia-orblz-v1">oft-stellar-sepolia-orblz-v1</option>
                  <option value="its-stellar-sepolia-orbax-v1">its-stellar-sepolia-orbax-v1</option>
                </select>
              </Field>
              <Field label="Allowlisted beneficiary address" htmlFor="np-beneficiary" full>
                <input id="np-beneficiary" value={beneficiary} onChange={(e) => setBeneficiary(e.target.value)} />
              </Field>
              <Field label="Permitted action" htmlFor="np-action">
                <select id="np-action" value={action} onChange={(e) => setAction(e.target.value as Action)}>
                  <option value="REFERENCE_DEPOSIT">REFERENCE_DEPOSIT</option>
                  <option value="TRANSFER">TRANSFER</option>
                </select>
              </Field>
            </div>
          </Card>

          <Card aria-labelledby="np-caps-h">
            <CardHead title={<span id="np-caps-h">Spending caps {"\u00b7"} atomic units</span>} />
            <div className="form-grid">
              <Field label="Per-intent cap (atomic units)" htmlFor="np-per-intent">
                <input id="np-per-intent" inputMode="numeric" value={perIntent} onChange={(e) => setPerIntent(e.target.value)} />
              </Field>
              <Field label="Daily cap (atomic units)" htmlFor="np-daily">
                <input id="np-daily" inputMode="numeric" value={daily} onChange={(e) => setDaily(e.target.value)} />
              </Field>
              <Field label="Lifetime exposure cap (atomic units)" htmlFor="np-exposure">
                <input id="np-exposure" inputMode="numeric" value={exposure} onChange={(e) => setExposure(e.target.value)} />
              </Field>
              <Field label="Fee ceiling (atomic units)" htmlFor="np-fee-cap">
                <input id="np-fee-cap" inputMode="numeric" value={feeCap} onChange={(e) => setFeeCap(e.target.value)} />
              </Field>
              <Field label="Native gas cap (XLM stroops)" htmlFor="np-native-cap">
                <input id="np-native-cap" inputMode="numeric" value={nativeCap} onChange={(e) => setNativeCap(e.target.value)} />
              </Field>
              <Field label="Minimum destination receipt (atomic units)" htmlFor="np-minimum">
                <input id="np-minimum" inputMode="numeric" value={minimum} onChange={(e) => setMinimum(e.target.value)} />
              </Field>
            </div>
          </Card>

          <Card aria-labelledby="np-approvers-h">
            <CardHead title={<span id="np-approvers-h">Approvers and validity</span>} />
            <div className="form-grid">
              <Field label="Approval threshold" htmlFor="np-threshold">
                <input id="np-threshold" value={threshold} onChange={(e) => setThreshold(e.target.value)} />
              </Field>
              <Field label="Approver StrKey" htmlFor="np-approver">
                <input id="np-approver" value={approver} onChange={(e) => setApprover(e.target.value)} />
              </Field>
              <Field label="Start time (UTC RFC3339)" htmlFor="np-start">
                <input id="np-start" value={start} onChange={(e) => setStart(e.target.value)} />
              </Field>
              <Field label="End time (UTC RFC3339)" htmlFor="np-end">
                <input id="np-end" value={end} onChange={(e) => setEnd(e.target.value)} />
              </Field>
            </div>
          </Card>

          <Card aria-labelledby="np-review-h">
            <h3 id="np-review-h" style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Save draft</h3>
            <p className="small">
              Draft policies do not authorize transfers until activated by an administrator wallet signature.
            </p>
            <div className="flex wraprow" style={{ marginTop: 16 }}>
              <ButtonLink href="/app/policies">Cancel</ButtonLink>
              <Button type="submit" variant="primary" disabled={!createGuard.allowed}>
                Save draft
              </Button>
            </div>
          </Card>
        </form>

        <div className="stack">
          <Card>
            <CardHead title="Review policy" />
            <Kv label="New version">v{nextVersion}</Kv>
            <Kv label="Asset">{assetLabel}</Kv>
            <Kv label="Route">{route}</Kv>
            <Kv label="Action">{action}</Kv>
            <Kv label="Threshold">{threshold}</Kv>
            <Kv label="Activation">Separate admin action</Kv>
            <Kv label="Accounting">Per asset, exact units</Kv>
            <AlertBox title="Draft first" tone="warn">
              Saving a draft does not activate the policy or affect any budget.
            </AlertBox>
          </Card>
          <Card>
            <h3>Native unit conversion</h3>
            <p className="small" style={{ marginTop: 8 }}>
              For Stellar USDC with seven decimals, 10,000,000 atomic units = 1.0000000 USDC. Destination fees and
              receipt use six decimals for outbound CCTP.
            </p>
            <Link href="/docs/concepts/money-fees-and-finality" className="textlink" style={{ marginTop: 12, display: "inline-flex" }}>
              Money and fees {"\u2192"}
            </Link>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
