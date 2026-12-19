"use client";

import { useState } from "react";
import { SCREEN_STATES, TOAST_COPY, buildReportSnapshot, useTreasury } from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { Button, Card, Empty, Icon, Pill, Table, Toolbar, ToolbarSpacer } from "../primitives";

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

export function AuditView() {
  const { state, guard, setToast } = useTreasury();
  const events = state.audit.filter((e) => e.treasuryId === state.activeTreasuryId);
  const auditGuard = guard("audit", { isWrite: false });

  const [query, setQuery] = useState("");
  const [actor, setActor] = useState("");
  const actors = Array.from(new Set(events.map((e) => e.actor)));
  const q = query.trim().toLowerCase();
  const filtered = events.filter(
    (e) =>
      (!actor || e.actor === actor) &&
      (!q || [e.kind, e.actor, e.traceId, e.digest].some((v) => String(v).toLowerCase().includes(q)))
  );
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
              onClick={() =>
                downloadJsonSnapshot("orbitra-audit-report.json", buildReportSnapshot(state), () =>
                  setToast(TOAST_COPY.downloaded)
                )
              }
            >
              <Icon name="download" size={15} /> Download audit
            </Button>
          </Toolbar>
        </Card>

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
              heads={["Actor", "Kind", "Occurred at", "Digest", "Trace ID"]}
              rows={filtered.map((ev) => [
                <Pill key="a" tone="info">{ev.actor}</Pill>,
                <b key="k">{ev.kind}</b>,
                <span key="t" className="num">{ev.occurredAt}</span>,
                <code key="d">{ev.digest}</code>,
                <code key="r">{ev.traceId}</code>,
              ])}
            />
          )}
        </Card>

        <div className="grid g3">
          <Card aria-labelledby="aud-time-h">
            <div className="card-heading"><h3 id="aud-time-h">Time</h3></div>
            <p className="small num">Snapshot timestamp: {state.lastObservedAt}</p>
          </Card>
          <Card aria-labelledby="aud-ver-h">
            <div className="card-heading"><h3 id="aud-ver-h">Version</h3></div>
            <p className="small">Append-only hash-chained audit records linked to policy digests.</p>
          </Card>
          <Card aria-labelledby="aud-trace-h">
            <div className="card-heading"><h3 id="aud-trace-h">Trace</h3></div>
            <p className="small">Every entry preserves non-secret trace IDs for cross-system inspection.</p>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}
