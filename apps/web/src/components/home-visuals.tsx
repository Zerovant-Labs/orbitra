"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import type { CanonicalRouteEntry } from "../docs";

/* ---------- shared helpers ---------- */

function useInView<T extends HTMLElement>() {
  const ref = useRef<T | null>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (typeof IntersectionObserver === "undefined") {
      setSeen(true);
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          setSeen(true);
          io.disconnect();
        }
      },
      { threshold: 0.25 },
    );
    io.observe(el);
    return () => io.disconnect();
  }, []);
  return { ref, seen };
}

function fmt(atomic: string, decimals: number): string {
  const s = atomic.replace(/^0+(?=\d)/, "").padStart(decimals + 1, "0");
  return `${s.slice(0, -decimals)}.${s.slice(-decimals)}`;
}

const IconLock = () => (
  <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.6">
    <rect x="3" y="7" width="10" height="7" rx="1.5" />
    <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
  </svg>
);
const IconCross = () => (
  <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
    <path d="M4 4l8 8M12 4l-8 8" />
  </svg>
);
const IconCheck = () => (
  <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
    <path d="M3.5 8.5l3 3 6-7" />
  </svg>
);

/* ---------- 1. Problem: the transfer that stops at the deposit ---------- */

export function ProblemFlow({
  gross,
  fee,
  claim,
}: {
  gross: string;
  fee: string;
  claim: string;
}) {
  const { ref, seen } = useInView<HTMLDivElement>();
  return (
    <div
      ref={ref}
      className="orb-v-flow"
      data-play={seen ? "on" : "off"}
      role="img"
      aria-label={`Source sends ${fmt(gross, 7)} USDC. After the provider fee of ${fmt(fee, 6)} the deposit exceeds its capacity of 1.500000 and reverts. ${fmt(claim, 6)} stays locked in OrbitraVault.`}
    >
      <div className="orb-v-flow-track" aria-hidden="true">
        <span className="orb-v-line" />
        <span className="orb-v-line orb-v-line-warn" />
        <span className="orb-v-packet orb-v-packet-a" />
        <span className="orb-v-packet orb-v-packet-b" />
      </div>
      <div className="orb-v-flow-nodes" aria-hidden="true">
        <div className="orb-v-node">
          <small>Stellar sends</small>
          <b>{fmt(gross, 7)}</b>
          <span className="orb-v-tag">USDC</span>
        </div>
        <div className="orb-v-node">
          <small>Provider fee</small>
          <b>-{fmt(fee, 6)}</b>
          <span className="orb-v-tag">Circle CCTP</span>
        </div>
        <div className="orb-v-node orb-v-node-fail">
          <small>Deposit cap</small>
          <b>1.500000</b>
          <span className="orb-v-tag orb-v-tag-no">
            <IconCross /> Reverted
          </span>
        </div>
        <div className="orb-v-node orb-v-node-keep">
          <small>OrbitraVault</small>
          <b>{fmt(claim, 6)}</b>
          <span className="orb-v-tag orb-v-tag-warn">
            <IconLock /> Kept 24h
          </span>
        </div>
      </div>
    </div>
  );
}

/* ---------- 2. Process: four steps ---------- */

const STEPS = [
  { n: "01", t: "Cap", code: "per-tx / daily / lifetime", d: "An immutable Soroban policy sets per-intent, daily and lifetime caps." },
  { n: "02", t: "Digest", code: "ORBITRA/INTENT/1", d: "An authorized person approves the exact SHA-256 intent digest in their wallet." },
  { n: "03", t: "Arrive", code: "finality / delivery / delta", d: "Source finality, provider delivery and destination token delta are confirmed separately." },
  { n: "04", t: "Verify", code: "deposit or vault claim", d: "ReferenceDeposit executes, or the net claim stays in OrbitraVault." },
] as const;

export function ProcessTrack() {
  const [active, setActive] = useState(0);
  const [manual, setManual] = useState(false);
  useEffect(() => {
    if (manual) return;
    if (window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches) return;
    const id = window.setInterval(() => setActive((a) => (a + 1) % STEPS.length), 2800);
    return () => window.clearInterval(id);
  }, [manual]);
  const pct = (active / (STEPS.length - 1)) * 100;
  return (
    <div className="orb-v-track">
      <div className="orb-v-track-rail" aria-hidden="true">
        <span style={{ width: `${pct}%` }} />
      </div>
      <ol className="orb-v-steps">
        {STEPS.map((s, i) => (
          <li key={s.n}>
            <button
              type="button"
              className="orb-v-step"
              data-state={i < active ? "done" : i === active ? "on" : "off"}
              aria-current={i === active ? "step" : undefined}
              onClick={() => {
                setManual(true);
                setActive(i);
              }}
            >
              <span className="orb-v-step-n">{s.n}</span>
              <strong>{s.t}</strong>
              <code>{s.code}</code>
            </button>
          </li>
        ))}
      </ol>
      <p className="orb-v-track-detail" key={active}>
        {STEPS[active].d}
      </p>
    </div>
  );
}

/* ---------- 3. Policy: who may do what ---------- */

const CAPS = ["Set policy", "Propose", "Approve digest", "Dispatch"] as const;
const ROLES: readonly { name: string; allow: readonly boolean[]; note: string }[] = [
  { name: "Delegated Agent", allow: [false, true, false, false], note: "Proposes inside a time-limited grant. Holds no treasury key." },
  { name: "Treasury Admin", allow: [true, false, true, false], note: "Activates policy versions and approves exact intent digests." },
  { name: "Finance Operator", allow: [false, false, false, true], note: "Reserves capacity and dispatches approved transfers under single-use nonces." },
];

export function RoleMatrix() {
  const [row, setRow] = useState(0);
  return (
    <div className="orb-v-matrix">
      <div className="orb-v-matrix-grid" role="table" aria-label="Role permissions">
        <div role="row" className="orb-v-matrix-head">
          <span role="columnheader" />
          {CAPS.map((c) => (
            <span role="columnheader" key={c}>
              {c}
            </span>
          ))}
        </div>
        {ROLES.map((r, i) => (
          <div
            role="row"
            key={r.name}
            className="orb-v-matrix-row"
            data-on={i === row}
            onMouseEnter={() => setRow(i)}
            onFocus={() => setRow(i)}
            tabIndex={0}
          >
            <span role="rowheader">{r.name}</span>
            {r.allow.map((ok, j) => (
              <span role="cell" key={j} className="orb-v-cell" data-ok={ok} aria-label={ok ? "allowed" : "not allowed"}>
                {ok ? <IconCheck /> : <IconCross />}
              </span>
            ))}
          </div>
        ))}
      </div>
      <p className="orb-v-matrix-note">{ROLES[row].note}</p>
    </div>
  );
}

/* ---------- 4. Routes: rails and the dust check ---------- */

function chainLabel(id: string): string {
  return id.startsWith("stellar") ? "Stellar" : "Sepolia";
}
function assetLabel(route: string): string {
  if (route.includes("usdc")) return "USDC";
  if (route.includes("orblz")) return "ORBLZ";
  return "ORBAX";
}
function providerLabel(p: string): string {
  if (p === "CCTP_V2") return "Circle CCTP";
  if (p === "LZ_OFT_V2") return "LayerZero OFT";
  return "Axelar ITS";
}

export function RouteRails({
  routes,
  badges,
}: {
  routes: readonly CanonicalRouteEntry[];
  badges: Record<string, { label: string; tone: string }>;
}) {
  return (
    <ul className="orb-v-rails">
      {routes.map((r, i) => {
        const badge = badges[r.capability.evidence];
        const escrow = r.capability.actions.includes("REFERENCE_DEPOSIT" as never);
        return (
          <li key={r.capability.route} className="orb-v-rail" style={{ ["--i" as string]: i }}>
            <span className="orb-v-end">{chainLabel(r.capability.source)}</span>
            <span className="orb-v-wire" aria-hidden="true">
              <i />
            </span>
            <span className="orb-v-hub">
              <b>{providerLabel(r.provider)}</b>
              <small>
                {assetLabel(r.capability.route)} / {r.providerIds}
              </small>
            </span>
            <span className="orb-v-wire" aria-hidden="true">
              <i />
            </span>
            <span className="orb-v-end">{chainLabel(r.capability.destination)}</span>
            <span className="orb-v-rail-meta">
              <span className="orb-v-tag" data-escrow={escrow}>
                {escrow ? (
                  <>
                    <IconLock /> Vault escrow
                  </>
                ) : (
                  "Direct credit"
                )}
              </span>
              <span className={`orb-chip orb-chip-${badge.tone}`}>{badge.label}</span>
              <span
                className={
                  r.capability.available ? "orb-chip orb-chip-success" : "orb-chip orb-chip-error"
                }
              >
                {r.capability.available ? "Available" : "Unavailable"}
              </span>
            </span>
          </li>
        );
      })}
    </ul>
  );
}

const DUST_PRESETS = ["1.0000000", "1.0000005", "0.0000010", "25.1234560"] as const;

function checkDust(input: string): { ok: boolean; atomic?: string; reason?: string } {
  const m = /^(\d+)\.(\d{7})$/.exec(input);
  if (!m) return { ok: false, reason: "INVALID_AMOUNT" };
  if (m[2][6] !== "0") return { ok: false, reason: "INVALID_AMOUNT: 7th digit is dust" };
  const atomic = `${m[1]}${m[2].slice(0, 6)}`.replace(/^0+(?=\d)/, "");
  if (atomic === "0") return { ok: false, reason: "INVALID_AMOUNT: zero" };
  return { ok: true, atomic };
}

export function DustCheck() {
  const [value, setValue] = useState<string>("1.0000005");
  const res = checkDust(value);
  return (
    <div className="orb-v-dust">
      <div className="orb-v-dust-head">
        <span>Stellar 7 decimals to EVM 6 decimals</span>
        <div role="group" aria-label="Sample amounts" className="orb-v-dust-presets">
          {DUST_PRESETS.map((p) => (
            <button key={p} type="button" aria-pressed={value === p} onClick={() => setValue(p)}>
              {p}
            </button>
          ))}
        </div>
      </div>
      <div className="orb-v-dust-line" data-ok={res.ok} aria-live="polite">
        <code className="orb-v-digits">
          {value.slice(0, -1)}
          <mark data-dust={value.slice(-1) !== "0"}>{value.slice(-1)}</mark>
        </code>
        <span className="orb-v-dust-arrow" aria-hidden="true" />
        <span className="orb-v-dust-out">
          {res.ok ? (
            <>
              <IconCheck /> {res.atomic} atomic units
            </>
          ) : (
            <>
              <IconCross /> {res.reason}
            </>
          )}
        </span>
      </div>
    </div>
  );
}

/* ---------- 5. Recovery fork ---------- */

export function RecoveryFork() {
  const { ref, seen } = useInView<HTMLDivElement>();
  return (
    <div ref={ref} className="orb-v-fork" data-play={seen ? "on" : "off"}>
      <svg viewBox="0 0 360 170" role="img" aria-label="A reverted deposit leads to either an immediate retry or a reclaim after 24 hours.">
        <path className="orb-v-fork-path" d="M92 85 H138 C168 85 168 38 200 38 H262" />
        <path className="orb-v-fork-path orb-v-fork-path-b" d="M92 85 H138 C168 85 168 132 200 132 H236" />
        <circle cx="66" cy="85" r="26" className="orb-v-fork-origin" />
        <path d="M58 77l16 16M74 77l-16 16" className="orb-v-fork-x" />
        <g className="orb-v-fork-retry">
          <rect x="262" y="20" width="92" height="36" rx="8" />
          <text x="308" y="43" textAnchor="middle">
            Retry now
          </text>
        </g>
        <g className="orb-v-fork-timer">
          <circle cx="236" cy="132" r="0.1" />
          <circle cx="262" cy="132" r="18" className="orb-v-ring-bg" />
          <circle cx="262" cy="132" r="18" className="orb-v-ring" pathLength="100" />
          <text x="262" y="136" textAnchor="middle" className="orb-v-ring-t">
            24h
          </text>
          <rect x="288" y="114" width="66" height="36" rx="8" />
          <text x="321" y="137" textAnchor="middle">
            Reclaim
          </text>
        </g>
      </svg>
      <p className="orb-v-fork-note">
        <IconLock /> The bridge transfer stays final. Only the vault claim moves.
      </p>
    </div>
  );
}

/* ---------- 6. Teams ---------- */

const TEAM = [
  { role: "Admin", a: "ActivatePolicy v+1", b: "ApproveDigest 0x...a697" },
  { role: "Operator", a: "ReserveCapacity", b: "Dispatch nonce+1" },
  { role: "Auditor", a: "Read ledger", b: "Export JSON snapshot" },
  { role: "Developer", a: "quote()  prepare()", b: "receipt()" },
  { role: "Agent", a: "Propose deficit transfer", b: "inside time-limited grant" },
] as const;

export function TeamTabs() {
  const [i, setI] = useState(0);
  return (
    <div className="orb-v-team">
      <div role="tablist" aria-label="Roles" className="orb-v-team-tabs">
        {TEAM.map((t, k) => (
          <button
            key={t.role}
            role="tab"
            type="button"
            aria-selected={i === k}
            onClick={() => setI(k)}
            onKeyDown={(e) => {
              if (e.key === "ArrowRight") setI((i + 1) % TEAM.length);
              if (e.key === "ArrowLeft") setI((i + TEAM.length - 1) % TEAM.length);
            }}
          >
            {t.role}
          </button>
        ))}
      </div>
      <div role="tabpanel" className="orb-v-team-card" key={i}>
        <code>{TEAM[i].a}</code>
        <code>{TEAM[i].b}</code>
      </div>
    </div>
  );
}

/* ---------- 7. Proof stamp ---------- */

export function ProofStamp({ mode }: { mode: string }) {
  const isTestnet = mode === "TESTNET";
  const verifiedGates = new Set([0, 1, 2, 3, 4, 7]);
  return (
    <div className="orb-v-proof">
      <dl>
        <div>
          <dt>Spec digest</dt>
          <dd>
            <code>0xe03188...cd691</code>
          </dd>
        </div>
        <div>
          <dt>Mode</dt>
          <dd>
            <code>{mode}</code>
          </dd>
        </div>
        <div>
          <dt>Live proofs</dt>
          <dd>
            <code>{isTestnet ? "6 / 8" : "0 / 8"}</code>
          </dd>
        </div>
      </dl>
      <div
        className="orb-v-proof-cells"
        aria-label={
          isTestnet
            ? "Live proofs L01 to L08: L01-L05 and L08 verified on CCTP V2, L06-L07 gated on B02/B03"
            : "Live proofs L01 to L08: none published"
        }
      >
        {Array.from({ length: 8 }, (_, k) => {
          const verified = isTestnet && verifiedGates.has(k);
          const gateTitle = !isTestnet
            ? `L0${k + 1}: not published`
            : verified
              ? `L0${k + 1}: live verified`
              : `L0${k + 1}: gated (${k === 5 ? "B02 LayerZero" : "B03 Axelar"})`;
          return (
            <span key={k} data-verified={verified ? "true" : "false"} title={gateTitle}>
              L0{k + 1}
            </span>
          );
        })}
      </div>
    </div>
  );
}

export function BuildLinks() {
  return (
    <div className="orb-row-wrap">
      <Link href="/app" className="orb-btn orb-btn-primary">
        Launch testnet app
      </Link>
      <Link href="/docs" className="orb-btn orb-btn-secondary">
        Explore the docs
      </Link>
    </div>
  );
}
