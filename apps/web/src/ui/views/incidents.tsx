"use client";

import { useEffect, useState } from "react";
import { SNAPSHOT_MAX_AGE_MS, useTreasury } from "../../client";
import { loadIncidents, type IncidentsLoad } from "../../incidents";
import { AppFrame, GuardedNotice } from "../app-shell";
import { AlertBox, Card, Empty, Pill, Table } from "../primitives";

const NOTE =
  "An empty page is not evidence that there are none. Check Service status for live probes and the audit history for signed changes.";

export function IncidentsView() {
  const { state, guard, getSessionClient } = useTreasury();
  const incGuard = guard("audit", { isWrite: false });
  const treasuryId = state.activeTreasuryId;
  const [load, setLoad] = useState<IncidentsLoad | null>(null);
  const [fetchedAt, setFetchedAt] = useState<number | null>(null);
  const [now, setNow] = useState(() => Date.now());
  // The session client exists only in the browser; wait for mount so the server and first client render match.
  const [mounted, setMounted] = useState(false);
  useEffect(() => setMounted(true), []);
  const client = mounted ? getSessionClient() : undefined;
  const canRead = Boolean(client && state.sessionAuthenticated && treasuryId);

  useEffect(() => {
    if (!client || !canRead) {
      setLoad(null);
      return;
    }
    let cancelled = false;
    setLoad(null);
    void loadIncidents(client, treasuryId).then((r) => {
      if (cancelled) return;
      setLoad(r);
      setFetchedAt(Date.now());
      setNow(Date.now());
    });
    return () => {
      cancelled = true;
    };
  }, [client, canRead, treasuryId]);

  const stale = fetchedAt !== null && now - fetchedAt > SNAPSHOT_MAX_AGE_MS;

  let body;
  if (!canRead) {
    body = (
      <Empty
        icon="audit"
        title="Sign in to read incidents"
        description={`Incidents are read from the scoped incidents API and need an authenticated session on a treasury. Nothing is shown without one. ${NOTE}`}
      />
    );
  } else if (!load) {
    body = <Empty icon="audit" title="Loading incidents" description="Reading the incidents API." />;
  } else if (load.kind === "forbidden") {
    body = (
      <Empty
        icon="audit"
        title="No permission to read incidents"
        description="Your role cannot read incident records for this treasury."
      />
    );
  } else if (load.kind === "unserved") {
    body = (
      <AlertBox title="Incident records are not served yet" tone="warn" role="alert">
        This API answered 404 for incidents, so assigning and resolving are unavailable too. Incident status is unknown, not clear. {NOTE}
      </AlertBox>
    );
  } else if (load.kind === "error") {
    body = (
      <AlertBox title="Incident feed unavailable" tone="error" role="alert">
        {load.message} Incident status is unknown, not clear. {NOTE}
      </AlertBox>
    );
  } else if (load.kind === "empty") {
    body = <Empty icon="audit" title="No incidents returned" description={NOTE} />;
  } else {
    body = (
      <>
        <Table
          label="Incidents"
          heads={["Code", "State", "Opened", "Evidence"]}
          rows={load.items.map((i) => [
            i.code,
            <Pill key={i.id} tone={i.closed ? "" : "warn"}>{i.closed ? "Closed" : "Open"}</Pill>,
            i.openedAt,
            <span key={`${i.id}-e`} className="mono">{i.evidenceId}</span>,
          ])}
        />
        {load.more ? <p>More incidents exist than shown here. This list is partial.</p> : null}
      </>
    );
  }

  return (
    <AppFrame
      title="Incidents"
      description="Operational incident records for the active treasury. Read only."
    >
      <div className="stack">
        <GuardedNotice guardResult={incGuard} />
        {stale ? (
          <AlertBox title="Stale snapshot" tone="warn">
            This list was read more than a few minutes ago. Reload to refresh it.
          </AlertBox>
        ) : null}
        <Card>{body}</Card>
      </div>
    </AppFrame>
  );
}
