"use client";

import { defaultMinimum, inMinimumUnits, minimumDecimals } from "./policy-minimum";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useRouter } from "next/navigation";
import { FIXTURE_IDS, useTreasury, type Action, type RouteId } from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { AlertBox, Button, StatusNotice, ButtonLink, Card, CardHead, Field, Kv, Mono, Num, Pill } from "../primitives";
import { UNCONFIRMED_ASSET_TEXT, useAssetIds, useLocalDefault, type AssetKey } from "./environment-values";

const STELLAR_G_ADDRESS_RE = /^G[A-Z2-7]{55}$/;
const STELLAR_ACCOUNT_OR_CONTRACT_RE = /^[GC][A-Z2-7]{55}$/;
const EVM_ADDRESS_RE = /^0x[0-9a-fA-F]{40}$/;
const UTC_ISO_RE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?Z$/;
const UNSIGNED_INT_RE = /^\d+$/;

const DEFAULT_START_OFFSET_MS = 60 * 1000;
const DEFAULT_EXPIRY_OFFSET_MS = 14 * 24 * 60 * 60 * 1000;

type CanonicalAssetOption = {
  key: AssetKey;
  label: string;
  shortLabel: string;
  decimals: number;
  defaultRoute: RouteId;
  destinationKind: "evm" | "stellar";
};

const CANONICAL_ASSETS: CanonicalAssetOption[] = [
  {
    key: "usdcStellar",
    label: "Stellar USDC (7 decimals)",
    shortLabel: "Stellar USDC",
    decimals: 7,
    defaultRoute: "cctp-stellar-sepolia-usdc-v1",
    destinationKind: "evm",
  },
  {
    key: "orblz",
    label: "ORBLZ (7 decimals)",
    shortLabel: "ORBLZ",
    decimals: 7,
    defaultRoute: "oft-stellar-sepolia-orblz-v1",
    destinationKind: "evm",
  },
  {
    key: "orbax",
    label: "ORBAX (6 decimals)",
    shortLabel: "ORBAX",
    decimals: 6,
    defaultRoute: "its-stellar-sepolia-orbax-v1",
    destinationKind: "evm",
  },
  {
    key: "usdcSepolia",
    label: "Sepolia USDC (6 decimals)",
    shortLabel: "Sepolia USDC",
    decimals: 6,
    defaultRoute: "cctp-sepolia-stellar-usdc-v1",
    destinationKind: "stellar",
  },
];

const CANONICAL_ROUTES: {
  id: RouteId;
  label: string;
  assetKey: AssetKey;
  destinationKind: "evm" | "stellar";
}[] = [
  {
    id: "cctp-stellar-sepolia-usdc-v1",
    label: "cctp-stellar-sepolia-usdc-v1 (Stellar -> Sepolia USDC)",
    assetKey: "usdcStellar",
    destinationKind: "evm",
  },
  {
    id: "oft-stellar-sepolia-orblz-v1",
    label: "oft-stellar-sepolia-orblz-v1 (Stellar -> Sepolia ORBLZ)",
    assetKey: "orblz",
    destinationKind: "evm",
  },
  {
    id: "its-stellar-sepolia-orbax-v1",
    label: "its-stellar-sepolia-orbax-v1 (Stellar -> Sepolia ORBAX)",
    assetKey: "orbax",
    destinationKind: "evm",
  },
  {
    id: "cctp-sepolia-stellar-usdc-v1",
    label: "cctp-sepolia-stellar-usdc-v1 (Sepolia -> Stellar USDC)",
    assetKey: "usdcSepolia",
    destinationKind: "stellar",
  },
];

function formatUtcIsoSeconds(date: Date): string {
  return date.toISOString().replace(/\.\d{3}Z$/, "Z");
}

function buildDefaultUtcWindow(): { start: string; end: string } {
  const nowMs = Date.now();
  return {
    start: formatUtcIsoSeconds(new Date(nowMs + DEFAULT_START_OFFSET_MS)),
    end: formatUtcIsoSeconds(new Date(nowMs + DEFAULT_EXPIRY_OFFSET_MS)),
  };
}

function parseApprovers(raw: string): {
  approvers: string[];
  invalid: string[];
  duplicates: string[];
} {
  const tokens = raw
    .split(/[\n,]+/)
    .map((entry) => entry.trim())
    .filter((entry) => entry.length > 0);
  const seen = new Set<string>();
  const approvers: string[] = [];
  const invalid: string[] = [];
  const duplicates: string[] = [];
  for (const token of tokens) {
    if (!STELLAR_G_ADDRESS_RE.test(token)) {
      invalid.push(token);
      continue;
    }
    if (seen.has(token)) {
      duplicates.push(token);
      continue;
    }
    seen.add(token);
    approvers.push(token);
  }
  return { approvers, invalid, duplicates };
}

function compareAtomic(a: string, b: string): number {
  const na = a.trim().replace(/^0+/, "") || "0";
  const nb = b.trim().replace(/^0+/, "") || "0";
  if (na.length !== nb.length) return na.length - nb.length;
  if (na === nb) return 0;
  return na < nb ? -1 : 1;
}

function subtractAtomic(a: string, b: string): string | null {
  if (!UNSIGNED_INT_RE.test(a.trim()) || !UNSIGNED_INT_RE.test(b.trim())) return null;
  if (compareAtomic(a, b) < 0) return null;
  const da = (a.trim().replace(/^0+/, "") || "0").split("").reverse().map(Number);
  const db = (b.trim().replace(/^0+/, "") || "0").split("").reverse().map(Number);
  const out: number[] = [];
  let borrow = 0;
  for (let i = 0; i < da.length; i += 1) {
    let diff = da[i] - (db[i] ?? 0) - borrow;
    if (diff < 0) {
      diff += 10;
      borrow = 1;
    } else {
      borrow = 0;
    }
    out.push(diff);
  }
  return out.reverse().join("").replace(/^0+/, "") || "0";
}

function formatAtomicUnits(raw: string, decimals: number): string {
  const trimmed = raw.trim();
  if (!UNSIGNED_INT_RE.test(trimmed)) return "invalid";
  const normalized = trimmed.replace(/^0+/, "") || "0";
  if (decimals <= 0) return normalized;
  const padded = normalized.padStart(decimals + 1, "0");
  const splitIdx = padded.length - decimals;
  const whole = padded.slice(0, splitIdx);
  const frac = padded.slice(splitIdx).replace(/0+$/, "");
  return frac.length > 0 ? `${whole}.${frac}` : whole;
}

function formatUtcDuration(startIso: string, endIso: string): string {
  if (!UTC_ISO_RE.test(startIso.trim()) || !UTC_ISO_RE.test(endIso.trim())) return "Invalid UTC range";
  const startMs = Date.parse(startIso.trim());
  const endMs = Date.parse(endIso.trim());
  if (Number.isNaN(startMs) || Number.isNaN(endMs) || endMs <= startMs) return "Expiry must be after start";
  const totalMinutes = Math.round((endMs - startMs) / (60 * 1000));
  const days = Math.floor(totalMinutes / (60 * 24));
  const hours = Math.floor((totalMinutes % (60 * 24)) / 60);
  const minutes = totalMinutes % 60;
  const parts: string[] = [];
  if (days > 0) parts.push(`${days}d`);
  if (hours > 0) parts.push(`${hours}h`);
  if (minutes > 0 && days === 0) parts.push(`${minutes}m`);
  return `${parts.join(" ") || "<1m"} UTC`;
}

export function NewPolicyView() {
  const { state, guard, createPolicyDraftAsync } = useTreasury();
  const router = useRouter();
  const errorSummaryRef = useRef<HTMLDivElement | null>(null);

  const [start, setStart] = useState("");
  const [end, setEnd] = useState("");
  const assetIds = useAssetIds();
  const [assetKey, setAssetKey] = useState<AssetKey | "">(state.mode === "LOCAL" ? "usdcStellar" : "");
  const asset = assetKey ? assetIds[assetKey] : "";
  const [route, setRoute] = useState<RouteId>("cctp-stellar-sepolia-usdc-v1");
  const [beneficiary, setBeneficiary] = useLocalDefault(state.mode, FIXTURE_IDS.sepoliaBeneficiary);
  const [action, setAction] = useState<Action>("REFERENCE_DEPOSIT");
  const [perIntent, setPerIntent] = useState("30000000");
  const [daily, setDaily] = useState("40000000");
  const [exposure, setExposure] = useState("60000000");
  const [feeCap, setFeeCap] = useState("100000");
  // Gas is paid on the source chain: XLM stroops outbound, ETH wei for Sepolia → Stellar.
  const [nativeCapInput, setNativeCap] = useState<string | null>(null);
  const inbound = route === "cctp-sepolia-stellar-usdc-v1";
  const nativeCap = nativeCapInput ?? (inbound ? "100000000000000" : "5000000");
  const [minimumInput, setMinimum] = useState<string | null>(null);
  const minimum = minimumInput ?? defaultMinimum([route]);
  const [threshold, setThreshold] = useState("1");
  const [approversText, setApproversText] = useLocalDefault(state.mode, FIXTURE_IDS.stellarAdmin);

  const [dryRunGross, setDryRunGross] = useState("10000000");
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [submitStatus, setSubmitStatus] = useState<string | null>(null);

  useEffect(() => {
    const defaults = buildDefaultUtcWindow();
    setStart((current) => (current ? current : defaults.start));
    setEnd((current) => (current ? current : defaults.end));
  }, []);

  const createGuard = guard("createPolicy", { expectedNetwork: "stellar:testnet" });
  const nextVersion =
    Math.max(0, ...state.policies.filter((p) => p.treasuryId === state.activeTreasuryId).map((p) => p.version)) + 1;

  const selectedAssetMeta = asset ? (CANONICAL_ASSETS.find((item) => item.key === assetKey) ?? null) : null;
  const selectedRouteMeta = CANONICAL_ROUTES.find((item) => item.id === route) ?? CANONICAL_ROUTES[0];
  const activeDecimals = selectedAssetMeta?.decimals ?? 7;
  const assetLabel = selectedAssetMeta ? selectedAssetMeta.label : "Unselected asset";

  const parsedApprovers = useMemo(() => parseApprovers(approversText), [approversText]);
  const approverCount = parsedApprovers.approvers.length;
  const maxThreshold = Math.max(1, approverCount);

  const validationErrors = useMemo(() => {
    const errors: string[] = [];
    if (!asset.trim()) errors.push("Select a policy asset.");
    if (selectedAssetMeta && selectedRouteMeta && selectedRouteMeta.assetKey !== selectedAssetMeta.key) {
      errors.push(
        `Route ${selectedRouteMeta.id} does not match ${selectedAssetMeta.shortLabel}. Select ${selectedAssetMeta.defaultRoute} or switch the asset.`,
      );
    }
    const trimmedBeneficiary = beneficiary.trim();
    if (!trimmedBeneficiary) {
      errors.push("Enter an allowlisted beneficiary address.");
    } else if (selectedRouteMeta.destinationKind === "evm" && !EVM_ADDRESS_RE.test(trimmedBeneficiary)) {
      errors.push("Beneficiary must be a valid 0x EVM address (40 hex characters) for Stellar -> Sepolia routes.");
    } else if (selectedRouteMeta.destinationKind === "stellar" && !STELLAR_ACCOUNT_OR_CONTRACT_RE.test(trimmedBeneficiary)) {
      errors.push("Beneficiary must be a valid Stellar G-address or C-address for Sepolia -> Stellar routes.");
    }

    const capFields: { label: string; value: string; positive?: boolean }[] = [
      { label: "Per-intent cap", value: perIntent, positive: true },
      { label: "Daily cap", value: daily, positive: true },
      { label: "Lifetime exposure cap", value: exposure, positive: true },
      { label: "Fee cap", value: feeCap },
      { label: "Native fee cap", value: nativeCap },
      { label: "Minimum receipt", value: minimum },
    ];
    let allCapsNumeric = true;
    for (const field of capFields) {
      const val = field.value.trim();
      if (!UNSIGNED_INT_RE.test(val)) {
        errors.push(`${field.label} must be a non-negative integer in atomic units.`);
        allCapsNumeric = false;
      } else if (field.positive && compareAtomic(val, "0") <= 0) {
        errors.push(`${field.label} must be greater than 0.`);
      }
    }
    if (allCapsNumeric) {
      if (compareAtomic(perIntent, daily) > 0) errors.push("Per-intent cap cannot exceed the daily cap.");
      if (compareAtomic(daily, exposure) > 0) errors.push("Daily cap cannot exceed the lifetime exposure cap.");
      if (compareAtomic(minimum.trim(), inMinimumUnits(perIntent, activeDecimals, [route])) > 0) errors.push("Minimum receipt cannot exceed the per-intent cap.");
    }

    const startTrimmed = start.trim();
    const endTrimmed = end.trim();
    const startValid = UTC_ISO_RE.test(startTrimmed) && !Number.isNaN(Date.parse(startTrimmed));
    const endValid = UTC_ISO_RE.test(endTrimmed) && !Number.isNaN(Date.parse(endTrimmed));
    if (!startValid) errors.push("Start time must be a valid UTC ISO-8601 timestamp ending in Z.");
    if (!endValid) errors.push("Expiry time must be a valid UTC ISO-8601 timestamp ending in Z.");
    if (startValid && endValid) {
      const startMs = Date.parse(startTrimmed);
      const endMs = Date.parse(endTrimmed);
      if (endMs <= startMs) errors.push("Expiry time must be strictly after start time (UTC).");
      if (endMs <= Date.now()) errors.push("Expiry time must be in the future (UTC).");
    }

    if (parsedApprovers.invalid.length > 0) {
      errors.push(`Invalid Stellar G-address(es): ${parsedApprovers.invalid.join(", ")}.`);
    }
    if (parsedApprovers.duplicates.length > 0) {
      errors.push(`Duplicate approver address(es): ${parsedApprovers.duplicates.join(", ")}.`);
    }
    if (approverCount === 0) errors.push("Add at least one valid Stellar G-address approver.");

    const thresholdTrimmed = threshold.trim();
    if (!UNSIGNED_INT_RE.test(thresholdTrimmed)) {
      errors.push("Quorum threshold must be a whole number.");
    } else {
      const parsedThreshold = Number.parseInt(thresholdTrimmed, 10);
      if (parsedThreshold < 1) errors.push("Quorum threshold must be at least 1.");
      else if (approverCount > 0 && parsedThreshold > approverCount) {
        errors.push(`Quorum threshold (${parsedThreshold}) cannot exceed the number of valid approvers (${approverCount}).`);
      }
    }
    return errors;
  }, [asset, selectedAssetMeta, selectedRouteMeta, beneficiary, perIntent, daily, exposure, feeCap, nativeCap, minimum, route, start, end, parsedApprovers, approverCount, threshold]);

  const dryRunSimulation = useMemo(() => {
    const grossTrimmed = dryRunGross.trim();
    const reasons: string[] = [];
    if (!UNSIGNED_INT_RE.test(grossTrimmed) || compareAtomic(grossTrimmed, "0") <= 0) {
      return { allowed: false, reasons: ["Enter a positive atomic-unit gross amount to run a dry-run check."], estimatedNet: null as string | null };
    }
    if (validationErrors.length > 0) {
      return { allowed: false, reasons: ["Resolve draft validation errors before simulating against these rules."], estimatedNet: null as string | null };
    }
    if (compareAtomic(grossTrimmed, perIntent) > 0) reasons.push("EXCEEDS_PER_INTENT_CAP");
    if (compareAtomic(grossTrimmed, daily) > 0) reasons.push("EXCEEDS_DAILY_CAP");
    if (compareAtomic(grossTrimmed, exposure) > 0) reasons.push("EXCEEDS_EXPOSURE_CAP");
    const netAfterFeeCap = subtractAtomic(grossTrimmed, feeCap);
    if (netAfterFeeCap === null) reasons.push("GROSS_BELOW_FEE_CAP");
    else if (compareAtomic(inMinimumUnits(netAfterFeeCap, activeDecimals, [route]), minimum.trim()) < 0) reasons.push("NET_BELOW_MINIMUM_RECEIPT");
    return { allowed: reasons.length === 0, reasons, estimatedNet: netAfterFeeCap };
  }, [dryRunGross, validationErrors.length, perIntent, daily, exposure, feeCap, minimum, activeDecimals, route]);

  function handleAssetChange(nextAsset: string) {
    const match = CANONICAL_ASSETS.find((item) => item.key === nextAsset);
    setAssetKey(match?.key ?? "");
    if (match) {
      setRoute(match.defaultRoute);
      if (state.mode === "LOCAL") {
        setBeneficiary(match.destinationKind === "stellar" ? FIXTURE_IDS.stellarAdmin : FIXTURE_IDS.sepoliaBeneficiary);
      }
    }
  }

  function handleResetWindow() {
    const defaults = buildDefaultUtcWindow();
    setStart(defaults.start);
    setEnd(defaults.end);
  }

  async function handleSave(event: FormEvent) {
    event.preventDefault();
    if (isSubmitting) return;
    if (!createGuard.allowed) {
      setSubmitStatus(null);
      setSubmitError([createGuard.reason, createGuard.nextStep].filter(Boolean).join(" "));
      window.setTimeout(() => errorSummaryRef.current?.focus(), 0);
      return;
    }
    if (validationErrors.length > 0) {
      setSubmitStatus(null);
      setSubmitError(validationErrors.join(" "));
      window.setTimeout(() => errorSummaryRef.current?.focus(), 0);
      return;
    }

    const parsedThreshold = Number.parseInt(threshold.trim(), 10);
    setIsSubmitting(true);
    setSubmitError(null);
    setSubmitStatus("Persisting policy draft and verifying rules with backend...");

    try {
      const res = await createPolicyDraftAsync({
        start: start.trim(),
        end: end.trim(),
        asset: asset.trim(),
        routes: [route],
        beneficiaries: [beneficiary.trim()],
        actions: [action],
        perIntent: perIntent.trim(),
        daily: daily.trim(),
        exposure: exposure.trim(),
        feeCap: feeCap.trim(),
        nativeCap: nativeCap.trim(),
        minimum: minimum.trim(),
        threshold: parsedThreshold,
        approvers: parsedApprovers.approvers,
      });

      if (!res.allowed) {
        setSubmitStatus(null);
        setSubmitError([res.reason, res.nextStep].filter(Boolean).join(" "));
        window.setTimeout(() => errorSummaryRef.current?.focus(), 0);
        return;
      }

      setSubmitError(null);
      setSubmitStatus(
        res.reason ? `Policy draft v${nextVersion} saved. ${res.reason}` : `Policy draft v${nextVersion} persisted.`,
      );
      router.push("/app/policies");
    } catch (error) {
      setSubmitStatus(null);
      setSubmitError(error instanceof Error ? error.message : "Unexpected error persisting policy draft.");
      window.setTimeout(() => errorSummaryRef.current?.focus(), 0);
    } finally {
      setIsSubmitting(false);
    }
  }

  return (
    <AppFrame
      title="New policy"
      description="Choose one canonical asset, set atomic-unit limits, configure the UTC window, and define multi-approver quorum."
      actions={<ButtonLink href="/app/policies">{"\u2190"} Policies</ButtonLink>}
    >
      <div className="app-split">
        <form onSubmit={(e) => void handleSave(e)} className="stack" noValidate>
          {state.simulatedState === "stale" ? <StatusNotice kind="stale" nextStep="Refresh before signing." /> : null}
{state.role === "PUBLIC" && state.walletConnected ? <StatusNotice kind="denied" nextStep="Ask an administrator for a role that can change this screen.">Your role is read-only here.</StatusNotice> : null}
          <GuardedNotice guardResult={createGuard} />
          {submitError ? (
            <div ref={errorSummaryRef} tabIndex={-1}>
              <AlertBox title="Check the highlighted fields." tone="error" role="alert">
                {submitError}
              </AlertBox>
            </div>
          ) : null}
          {submitStatus && !submitError ? (
            <AlertBox title="Policy persistence" role="status">
              {submitStatus}
            </AlertBox>
          ) : null}

          <Card aria-labelledby="np-asset-h">
            <CardHead title={<span id="np-asset-h">Asset and permitted destination</span>} />
            <div className="form-grid">
              <Field label="Policy asset" htmlFor="np-asset">
                <select id="np-asset" value={asset ? assetKey : ""} onChange={(e) => handleAssetChange(e.target.value)}>
                  {asset === "" ? <option value="">Select a canonical asset</option> : null}
                  {CANONICAL_ASSETS.filter((item) => assetIds[item.key]).map((item) => (
                    <option key={item.key} value={item.key}>{item.label}</option>
                  ))}
                </select>
              </Field>
              {!asset ? <p className="small" role="status">{UNCONFIRMED_ASSET_TEXT}</p> : null}
              <Field label="Permitted route" htmlFor="np-route">
                <select id="np-route" value={route} onChange={(e) => setRoute(e.target.value as RouteId)}>
                  {CANONICAL_ROUTES.map((item) => (
                    <option key={item.id} value={item.id}>{item.label}</option>
                  ))}
                </select>
              </Field>
              <Field label="Allowlisted beneficiary address" htmlFor="np-beneficiary" full>
                <input
                  id="np-beneficiary"
                  value={beneficiary}
                  placeholder={selectedRouteMeta.destinationKind === "stellar" ? "G... or C..." : "0x..."}
                  onChange={(e) => setBeneficiary(e.target.value)}
                />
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
            <CardHead title={<span id="np-caps-h">Caps &middot; Spending limits ({activeDecimals} decimals)</span>} />
            <div className="form-grid">
              <Field label="Per-intent cap (atomic units)" htmlFor="np-per-intent">
                <input id="np-per-intent" inputMode="numeric" value={perIntent} onChange={(e) => setPerIntent(e.target.value)} />
                <p className="small" style={{ marginTop: 4 }}>= {formatAtomicUnits(perIntent, activeDecimals)} {selectedAssetMeta?.shortLabel ?? "units"}</p>
              </Field>
              <Field label="Daily cap (atomic units)" htmlFor="np-daily">
                <input id="np-daily" inputMode="numeric" value={daily} onChange={(e) => setDaily(e.target.value)} />
                <p className="small" style={{ marginTop: 4 }}>= {formatAtomicUnits(daily, activeDecimals)} {selectedAssetMeta?.shortLabel ?? "units"}</p>
              </Field>
              <Field label="Lifetime exposure cap (atomic units)" htmlFor="np-exposure">
                <input id="np-exposure" inputMode="numeric" value={exposure} onChange={(e) => setExposure(e.target.value)} />
                <p className="small" style={{ marginTop: 4 }}>= {formatAtomicUnits(exposure, activeDecimals)} {selectedAssetMeta?.shortLabel ?? "units"}</p>
              </Field>
              <Field label="Fee ceiling (atomic units)" htmlFor="np-fee-cap">
                <input id="np-fee-cap" inputMode="numeric" value={feeCap} onChange={(e) => setFeeCap(e.target.value)} />
                <p className="small" style={{ marginTop: 4 }}>= {formatAtomicUnits(feeCap, activeDecimals)} {selectedAssetMeta?.shortLabel ?? "units"}</p>
              </Field>
              <Field label={inbound ? "Native gas cap (ETH wei)" : "Native gas cap (XLM stroops)"} htmlFor="np-native-cap">
                <input id="np-native-cap" inputMode="numeric" value={nativeCap} onChange={(e) => setNativeCap(e.target.value)} />
              </Field>
              <Field label="Minimum destination receipt (atomic units)" htmlFor="np-minimum">
                <input id="np-minimum" inputMode="numeric" value={minimum} onChange={(e) => setMinimum(e.target.value)} />
                <p className="small" style={{ marginTop: 4 }}>= {formatAtomicUnits(minimum, minimumDecimals([route]))} {selectedAssetMeta?.shortLabel ?? "units"} ({minimumDecimals([route])}-decimal destination units)</p>
              </Field>
            </div>
          </Card>

          <Card aria-labelledby="np-approvers-h">
            <CardHead
              title={<span id="np-approvers-h">Approvers and quorum</span>}
              action={
                approverCount > 0 && parsedApprovers.invalid.length === 0 ? (
                  <Pill tone="success">{approverCount} valid</Pill>
                ) : (
                  <Pill tone="warn">Check approvers</Pill>
                )
              }
            />
            <div className="form-grid">
              <Field label="Approval threshold" htmlFor="np-threshold">
                <input
                  id="np-threshold"
                  type="number"
                  inputMode="numeric"
                  min={1}
                  max={maxThreshold}
                  step={1}
                  value={threshold}
                  onChange={(e) => setThreshold(e.target.value)}
                />
              </Field>
              <Field label="Approver StrKey(s) (comma or newline separated)" htmlFor="np-approvers" full>
                <textarea
                  id="np-approvers"
                  rows={4}
                  value={approversText}
                  placeholder={"G...\nG..."}
                  onChange={(e) => setApproversText(e.target.value)}
                />
                <p className="small" style={{ marginTop: 4 }}>
                  Parsed: <Num>{approverCount}</Num> valid approver(s).
                </p>
                {parsedApprovers.invalid.length > 0 ? (
                  <p className="small" style={{ marginTop: 4 }} role="alert">
                    Invalid address(es): <Mono>{parsedApprovers.invalid.join(", ")}</Mono>
                  </p>
                ) : null}
                {parsedApprovers.duplicates.length > 0 ? (
                  <p className="small" style={{ marginTop: 4 }} role="alert">
                    Duplicate address(es): <Mono>{parsedApprovers.duplicates.join(", ")}</Mono>
                  </p>
                ) : null}
              </Field>
            </div>
          </Card>

          <Card aria-labelledby="np-window-h">
            <CardHead
              title={<span id="np-window-h">Dates &middot; Effective window (UTC)</span>}
              action={<Button type="button" size="s" onClick={handleResetWindow}>Reset to now + 60s / +14d UTC</Button>}
            />
            <p className="small" style={{ marginBottom: 12 }}>
              All policy timestamps use UTC RFC3339 / ISO-8601 format ending in <Mono>Z</Mono>.
            </p>
            <div className="form-grid">
              <Field label="Start time (UTC RFC3339)" htmlFor="np-start">
                <input id="np-start" value={start} placeholder="YYYY-MM-DDTHH:MM:SSZ" onChange={(e) => setStart(e.target.value)} />
              </Field>
              <Field label="End time (UTC RFC3339)" htmlFor="np-end">
                <input id="np-end" value={end} placeholder="YYYY-MM-DDTHH:MM:SSZ" onChange={(e) => setEnd(e.target.value)} />
              </Field>
            </div>
          </Card>

          <div className="flex">
            <Button type="submit" variant="primary" disabled={!createGuard.allowed || isSubmitting}>
              {isSubmitting ? "Saving draft..." : "Save draft"}
            </Button>
            <ButtonLink href="/app/policies">Cancel</ButtonLink>
          </div>
        </form>

        <aside className="stack">
          <Card aria-labelledby="np-summary-h">
            <CardHead
              title={<span id="np-summary-h">Review policy</span>}
              action={validationErrors.length === 0 ? <Pill tone="success">Valid</Pill> : <Pill tone="warn">{validationErrors.length} issue(s)</Pill>}
            />
            <Kv label="Draft version"><Mono>v{nextVersion}</Mono></Kv>
            <Kv label="Asset">{assetLabel}</Kv>
            <Kv label="Route"><Mono>{route}</Mono></Kv>
            <Kv label="Action">{action}</Kv>
            <Kv label="Window (UTC)">
              <span><Mono>{start || "Loading UTC..."}</Mono> to <Mono>{end || "Loading UTC..."}</Mono> ({formatUtcDuration(start, end)})</span>
            </Kv>
            <Kv label="Quorum"><Num>{threshold.trim() || "0"}</Num> of <Num>{approverCount}</Num> approver(s)</Kv>
          </Card>

          <Card aria-labelledby="np-sim-h">
            <CardHead
              title={<span id="np-sim-h">Inline validation and dry-run</span>}
              action={dryRunSimulation.allowed ? <Pill tone="success">ALLOW</Pill> : <Pill tone="warn">BLOCKED</Pill>}
            />
            <Field label="Sample gross amount (atomic units)" htmlFor="np-dryrun-gross">
              <input id="np-dryrun-gross" inputMode="numeric" value={dryRunGross} onChange={(e) => setDryRunGross(e.target.value)} />
              <p className="small" style={{ marginTop: 4 }}>= {formatAtomicUnits(dryRunGross, activeDecimals)} {selectedAssetMeta?.shortLabel ?? "units"}</p>
            </Field>
            <div style={{ marginTop: 12 }}>
              {validationErrors.length > 0 ? (
                <AlertBox title="Validation issues" tone="warn">
                  {validationErrors.join(" ")}
                </AlertBox>
              ) : dryRunSimulation.allowed ? (
                <AlertBox title="Dry-run passed" tone="success">
                  Sample intent passes draft caps. Estimated minimum net receipt: {dryRunSimulation.estimatedNet ?? "0"} atomic units.
                </AlertBox>
              ) : (
                <AlertBox title="Dry-run denied" tone="warn">
                  Reason code(s): {dryRunSimulation.reasons.join(", ")}
                </AlertBox>
              )}
            </div>
          </Card>
        </aside>
      </div>
    </AppFrame>
  );
}
