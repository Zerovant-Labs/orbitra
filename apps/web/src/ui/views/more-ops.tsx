"use client";

// Served operations that extend an existing screen. The service enforces every permission; the role check here only explains it.
import { useState } from "react";
import { useTreasury } from "../../client";
import { AlertBox, Button, Card, CardHead, Field, Kv } from "../primitives";
import { Lookup } from "./b04";
import { ActionForm, Json, Loaded, useLoad, type R4Ctx } from "./r4-bits";

export function Networks() {
  const view = useLoad(async () => {
    const res = await fetch("/api/v1/networks");
    if (!res.ok) throw { status: res.status };
    return (await res.json()) as { items: { id: string; providerIds: string[]; finality: string }[] };
  });
  return (
    <Loaded title="Supported networks" state={view}>
      {(n) =>
        n.items.map((x) => (
          <Kv key={x.id} label={x.id}>
            {x.finality} <small className="mono">{x.providerIds.join(", ")}</small>
          </Kv>
        ))
      }
    </Loaded>
  );
}

export function TreasuryMembers({ r3, treasuryId, role }: R4Ctx) {
  const view = useLoad(() => r3().listTreasuryMembers(treasuryId));
  const user = { name: "userId", label: "Organization user id", help: "Listed under organization members." };
  return (
    <>
      <Loaded title="Treasury members" state={view}>
        {(m) =>
          m.items.length === 0 ? <p>No treasury-level members.</p> : m.items.map((x) => <Kv key={x.userId} label={x.role}><span className="mono">{x.userId}</span></Kv>)
        }
      </Loaded>
      <ActionForm
        title="Edit treasury members"
        role={role}
        onDone={view.reload}
        result={() => <p>Recorded. The list above is reloaded.</p>}
        actions={[
          { id: "add", label: "Grant auditor access", fields: [user], roles: ["ADMIN"], run: (b, m) => r3().putTreasuryMember(treasuryId, b.userId, { role: "AUDITOR" }, m) },
          { id: "remove", label: "Remove treasury member", fields: [user], roles: ["ADMIN"], run: (b, m) => r3().deleteTreasuryMember(treasuryId, b.userId, m) },
        ]}
      />
    </>
  );
}

function Report({ treasuryId }: { treasuryId: string }) {
  const { getSessionClient } = useTreasury();
  const view = useLoad(async () => {
    const client = getSessionClient();
    if (!client) throw { status: 401 };
    return client.listReports(treasuryId);
  });
  return (
    <Loaded title="Treasury report" state={view}>
      {(r) => <Json value={r} />}
    </Loaded>
  );
}

export function Reports({ treasuryId }: R4Ctx) {
  const [open, setOpen] = useState(false);
  return open ? (
    <Report treasuryId={treasuryId} />
  ) : (
    <Card>
      <CardHead title="Reports" />
      <p className="desc">The service report for this treasury: ledger postings and their evidence.</p>
      <Button onClick={() => setOpen(true)}>Load report</Button>
    </Card>
  );
}

function Download({ treasuryId, id }: { treasuryId: string; id: string }) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  async function download() {
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/v1/treasuries/${encodeURIComponent(treasuryId)}/attachments/${encodeURIComponent(id)}`);
      if (!res.ok) throw new Error(((await res.json().catch(() => ({}))) as { message?: string }).message ?? `Request failed (${res.status}).`);
      const url = URL.createObjectURL(await res.blob());
      Object.assign(document.createElement("a"), { href: url, download: `invoice-${id}.pdf` }).click();
      URL.revokeObjectURL(url);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      {error ? <AlertBox title={error} tone="warn" role="alert" /> : null}
      <Button onClick={download} disabled={busy}>{busy ? "Downloading" : "Download PDF"}</Button>
    </>
  );
}

export function InvoiceFile({ treasuryId }: R4Ctx) {
  return (
    <Lookup label="Download invoice file by attachment id">
      {(id) => <Download key={id} treasuryId={treasuryId} id={id} />}
    </Lookup>
  );
}
