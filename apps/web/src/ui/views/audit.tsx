"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import { SCREEN_STATES, SNAPSHOT_MAX_AGE_MS, TOAST_COPY, auditChainBreak, parseTimestampMs, snapshotDigest, useTreasury, verifyPublicShare, type PublicVerifyOutcome } from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { Button, Card, Empty, Icon, Pill, Table, Toolbar, ToolbarSpacer } from "../primitives";
import { intentIdByEvidence } from "../../intent-amount";

function downloadJsonSnapshot(filename: string, payload: unknown, onDone: () => void) {
  try {
    const json = JSON.stringify(payload, null, 2);
    const blob = new Blob([json], { type: "application/json;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = filename;
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    URL.revokeObjectURL(url);
  } catch {
    // Non-DOM fallback
  } finally {
    onDone();
  }
}

function IntentLink({ id }: { id: string }) {
  return id ? <Link href={`/app/transfers/${id}`} className="textlink mono" title={id}>{id.slice(0, 8)}</Link> : <span>—</span>;
}

export function AuditView() {
  const { state, guard, setToast } = useTreasury();
  const events = state.audit.filter((e) => e.treasuryId === state.activeTreasuryId);
  const auditGuard = guard("audit", { isWrite: false });

  const [query, setQuery] = useState("");
  const [actor, setActor] = useState("");
  const actors = Array.from(new Set(events.map((e) => e.actor)));
  const intentOf = intentIdByEvidence(state.intents);
  const q = query.trim().toLowerCase();
  const filtered = events.filter(
    (e) =>
      (!actor || e.actor === actor) &&
      (!q || [e.kind, e.actor, e.traceId, e.digest, intentOf(e.evidenceId)].some((v) => String(v).toLowerCase().includes(q)))
  );
  const chainBreak = auditChainBreak(events);
  const asOfMs = parseTimestampMs(state.lastObservedAt);
  const stale = asOfMs === null || Date.now() - asOfMs > SNAPSHOT_MAX_AGE_MS;
  const none = state.simulatedState === "empty" || events.length === 0;

  return (
    <AppFrame
      title="Audit history"
      description="Inspect who authorized each change and which evidence supports it."
    >
      <div className="stack">
        <GuardedNotice guardResult={auditGuard} />

        <Card className="tight" aria-labelledby="aud-actor-h">
          <h2 id="aud-actor-h" style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)" }}>Actor</h2>
          <Toolbar>
            <input
              type="search"
              aria-label="Filter audit events"
              placeholder="Search kind, actor or trace..."
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            <select aria-label="Filter by actor" value={actor} onChange={(e) => setActor(e.target.value)}>
              <option value="">All actors</option>
              {actors.map((a) => (
                <option key={a} value={a}>{a}</option>
              ))}
            </select>
            <ToolbarSpacer />
            <h4 style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Export</h4>
            <Button
              size="s"
              disabled={!auditGuard.allowed}
              onClick={async () => {
                // Export only the events the filter shows for this treasury; the digest lets a reader detect later edits.
                const snap = { asOf: state.lastObservedAt, stale, verifiedOffline: false, events: filtered };
                const digest = await snapshotDigest(snap);
                downloadJsonSnapshot("orbitra-audit-report.json", { ...snap, digest }, () => setToast(TOAST_COPY.downloaded));
              }}
            >
              <Icon name="download" size={15} /> Download audit
            </Button>
          </Toolbar>
        </Card>

        {chainBreak >= 0 ? (
          <p className="small" role="alert">Audit chain break at event {chainBreak + 1}: its previous digest does not match the prior event. Treat later events as unverified.</p>
        ) : null}
        {stale ? (
          <p className="small" role="status">This snapshot is stale or has no observation time. Exports are marked stale and are not verified offline.</p>
        ) : null}

        <Card className="flush table-card">
          <div className="card-heading">
            <h3>Audit events</h3>
            <Pill tone="brand">{filtered.length} shown</Pill>
          </div>
          {none ? (
            <p className="small" style={{ padding: "0 22px 20px" }}>{SCREEN_STATES.empty}</p>
          ) : filtered.length === 0 ? (
            <Empty title="No matching audit events" description="Change the search or actor filter." />
          ) : (
            <Table
              label="Audit events"
              heads={["Actor", "Kind", "Intent", "Occurred at", "Digest", "Trace ID"]}
              rows={filtered.map((ev) => [
                <Pill key="a" tone="info">{ev.actor}</Pill>,
                <b key="k">{ev.kind}</b>,
                <IntentLink key="i" id={intentOf(ev.evidenceId)} />,
                <span key="t" className="num">{ev.occurredAt}</span>,
                <code key="d">{ev.digest}</code>,
                <code key="r">{ev.traceId}</code>,
              ])}
            />
          )}
        </Card>

        <Card aria-labelledby="aud-about-h">
          <div className="card-heading"><h3 id="aud-about-h">About these records</h3></div>
          <p className="small num">Snapshot timestamp: {state.lastObservedAt}</p>
          <p className="small">Append-only hash-chained audit records linked to policy digests. Every entry preserves non-secret trace IDs for cross-system inspection.</p>
        </Card>
      </div>
    </AppFrame>
  );
}

const VERIFY_COPY: Record<PublicVerifyOutcome["kind"] | "LOADING" | "NO_TOKEN", string> = {
  LOADING: "Checking this receipt with the Tallyrail service.",
  NO_TOKEN: "This link has no access token. Ask the sender for the full link.",
  SHOWN: "The service returned this shared receipt view.",
  DENIED: "This link is revoked, expired or unknown. Nothing is shown and future reads are refused.",
  OFFLINE: "The Tallyrail service could not be reached. This page cannot confirm anything offline. Retry when online.",
  ERROR: "The service returned an error. Nothing was verified. Retry later.",
};

/** Public receipt verification. The token stays in the URL fragment, so it is not sent to page servers or logged in referrers. */
export function PublicVerifyView({ receiptId }: { receiptId: string }) {
  const [outcome, setOutcome] = useState<PublicVerifyOutcome | "LOADING" | "NO_TOKEN">("LOADING");
  useEffect(() => {
    const token = new URLSearchParams(window.location.hash.replace(/^#/, "")).get("token");
    if (!token) return setOutcome("NO_TOKEN");
    let live = true;
    verifyPublicShare(fetch, receiptId, token).then((o) => live && setOutcome(o));
    return () => {
      live = false;
    };
  }, [receiptId]);
  const kind = typeof outcome === "string" ? outcome : outcome.kind;
  const shown = typeof outcome === "object" && outcome.kind === "SHOWN" ? outcome.projection : null;
  return (
    <div className="stack" style={{ maxWidth: 640, margin: "48px auto", padding: "0 20px" }}>
      <h1>Receipt verification</h1>
      <p role="status">{VERIFY_COPY[kind]}</p>
      {shown ? (
        <dl className="small">
          <dt>Status</dt>
          <dd>{shown.status}</dd>
          <dt>Scope</dt>
          <dd>{shown.scope}</dd>
          {shown.amount !== undefined ? (
            <>
              <dt>Amount</dt>
              <dd className="num">{shown.amount}{shown.scale !== undefined ? ` (scale ${shown.scale})` : ""}</dd>
            </>
          ) : null}
          {shown.verifiedAt ? (
            <>
              <dt>Checked at</dt>
              <dd className="num">{shown.verifiedAt}</dd>
            </>
          ) : null}
        </dl>
      ) : null}
      <p className="small">Transactions on public chains are visible to anyone who knows where to look. This view hides names, invoice details and links, but it cannot hide on-chain activity.</p>
    </div>
  );
}
