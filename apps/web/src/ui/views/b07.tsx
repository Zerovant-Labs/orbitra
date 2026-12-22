"use client";

import { useState, type ReactNode } from "react";
import type { EvidenceDisclosure } from "@orbitra/sdk/r3";
import { AlertBox, Button, Empty, Kv, Pill, Table } from "../primitives";
import { show } from "../../r4";
import { ActionForm, Json, Loaded, R4Page, useLoad, type R4Ctx } from "./r4-bits";

const READERS = ["ADMIN", "OPERATOR", "AUDITOR"];
const EVIDENCE = { name: "evidenceId", label: "Evidence id" };
const SOURCE = { name: "sourceId", label: "Source id" };
const KEY = { name: "keyId", label: "Key id" };
const SIGNATURE = { name: "signature", label: "Signature from the source key" };
const REASON = { name: "reason", label: "Reason" };

/** Cursor-paged list card. A page is never presented as the whole set. */
function Paged<T>({
  title,
  fetch,
  children,
}: {
  title: string;
  fetch: (cursor?: string) => Promise<{ items: T[]; next: string | null }>;
  children: (items: T[]) => ReactNode;
}) {
  const [cursor, setCursor] = useState<string | undefined>();
  const state = useLoad(() => fetch(cursor));
  const go = (c?: string) => {
    setCursor(c);
    state.reload();
  };
  return (
    <Loaded title={title} state={state}>
      {(page) => (
        <>
          {page.items.length ? children(page.items) : <Empty icon="audit" title="None returned" description="The service returned an empty page." />}
          {page.next && page.next !== "END" ? <Button onClick={() => go(page.next!)}>Next page (this list is partial)</Button> : null}
          {cursor ? <Button onClick={() => go(undefined)}>First page</Button> : null}
        </>
      )}
    </Loaded>
  );
}

function Disclosure({ d }: { d: EvidenceDisclosure }) {
  return (
    <>
      <AlertBox title={d.notice} tone="warn">Copies already read or downloaded cannot be taken back.</AlertBox>
      <Kv label="Status"><Pill tone={d.status === "ACCEPTED" ? "success" : "warn"}>{d.status}</Pill></Kv>
      <Kv label="Digest"><span className="mono">{d.digest}</span></Kv>
      <Kv label="Revealed fields"><Json value={d.revealed} /></Kv>
      <Kv label="Hidden fields: commitments only, values not verified"><Json value={{ hiddenCommitments: d.hiddenCommitments, hiddenUnverified: d.hiddenUnverified }} /></Kv>
      <Kv label="Source signature (verify independently)"><span className="mono">{d.signature}</span></Kv>
      <Kv label="Provenance"><Json value={d.provenance} /></Kv>
    </>
  );
}

function Evidence({ r3, treasuryId, role }: R4Ctx) {
  // Bumping the generation refetches every list after a change.
  const [generation, setGeneration] = useState(0);
  const changed = () => setGeneration((n) => n + 1);
  const admin = role === "ADMIN";

  async function download(evidenceId: string) {
    const bytes = await r3().downloadEvidenceDocument(treasuryId, evidenceId);
    const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: "application/pdf" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = `evidence-${evidenceId}.pdf`;
    link.click();
    URL.revokeObjectURL(url);
    return { downloadedBytes: bytes.length, note: "This copy stays with you even if access is later revoked." };
  }

  return (
    <>
      <Paged key={`e${generation}`} title="Evidence records" fetch={(c) => r3().listEvidence(treasuryId, c)}>
        {(items) => (
          <Table
            label="Evidence"
            heads={["Evidence", "Status", "Independent operators", "Source and key", "Digest", "Signed, accepted"]}
            rows={items.map((i) => [
              <span key="i" className="mono">{i.id}</span>,
              <span key="s">
                <Pill tone={i.status === "ACCEPTED" ? "success" : "warn"}>{i.status}</Pill> {i.reviewReason}
              </span>,
              i.independentVotes,
              <span key="k" className="mono">
                {i.sourceId} {i.keyId} {i.keyRevokedAt ? <Pill tone="error">Key revoked {String(i.keyRevokedAt)}</Pill> : null}
              </span>,
              <span key="d" className="mono">{i.digest}</span>,
              `${String(i.signedAt)} / ${String(i.acceptedAt)}`,
            ])}
          />
        )}
      </Paged>
      <ActionForm
        title="Read evidence"
        role={role}
        result={(d) => (d && "revealed" in d ? <Disclosure d={d} /> : <Json value={d} />)}
        actions={[
          {
            id: "disclose",
            label: "Disclose selected fields",
            note: "Every read is logged. Auditors need an unexpired grant.",
            read: true,
            roles: READERS,
            fields: [EVIDENCE, { name: "fields", label: "Field names, comma separated", optional: true }],
            run: (b) => r3().discloseEvidence(treasuryId, b.evidenceId, b.fields),
          },
          {
            id: "document",
            label: "Download document",
            note: "A download cannot be revoked afterwards.",
            read: true,
            roles: READERS,
            fields: [EVIDENCE],
            run: (b) => download(b.evidenceId),
          },
        ]}
      />
      <ActionForm
        title="Submit, attest and use evidence"
        role={role}
        onDone={changed}
        actions={[
          {
            id: "submit",
            label: "Submit signed evidence",
            roles: ["ADMIN", "OPERATOR"],
            fields: [
              SOURCE,
              KEY,
              { name: "documentId", label: "Document id", optional: true },
              { name: "fields", label: "Salted fields", type: "json", help: '[{"name":"…","value":"…","salt":"32 hex"}] including evidenceId, treasuryId and signedAt' },
              SIGNATURE,
            ],
            run: (b, m) => r3().submitEvidence(treasuryId, b, m),
          },
          {
            id: "attest",
            label: "Add an attestation",
            note: "Keys under one operator count as one vote.",
            roles: ["ADMIN", "OPERATOR"],
            fields: [EVIDENCE, SOURCE, KEY, { name: "signedAt", label: "Signed at" }, SIGNATURE],
            run: ({ evidenceId, ...b }, m) => r3().attestEvidence(treasuryId, evidenceId, b as never, m),
          },
          {
            id: "review",
            label: "Open or clear a review",
            note: "The submitter cannot clear their own evidence.",
            roles: ["OPERATOR"],
            fields: [EVIDENCE, { name: "action", label: "Review action", options: ["OPEN", "CLEAR"] }, REASON],
            run: ({ evidenceId, ...b }, m) => r3().reviewEvidence(treasuryId, evidenceId, b as never, m),
          },
          {
            id: "payment",
            label: "Consume the external payment id",
            note: "One stable payment is consumed once. A conflicting amount is disputed.",
            roles: ["OPERATOR"],
            fields: [EVIDENCE, { name: "digest", label: "Evidence digest" }],
            run: ({ evidenceId, ...b }, m) => r3().consumeEvidencePayment(treasuryId, evidenceId, b as never, m),
          },
          {
            id: "accept",
            label: "Accept evidence for an invoice",
            note: "Uses the rule revision pinned when the invoice was created.",
            roles: ["OPERATOR"],
            fields: [{ name: "invoiceId", label: "Invoice id" }, EVIDENCE],
            run: ({ invoiceId, ...b }, m) => r3().acceptInvoiceEvidence(treasuryId, invoiceId, b as never, m),
          },
        ]}
      />
      <Paged key={`s${generation}`} title="Sources and signing keys" fetch={(c) => r3().listEvidenceSources(treasuryId, c)}>
        {(items) =>
          items.map((s) => (
            <details key={s.id}>
              <summary>
                {s.name}, operator {s.operator}, correlation group {s.correlationGroup} <span className="mono">{s.id}</span>
              </summary>
              <Kv label="Field mapping"><Json value={s.fieldMap} /></Kv>
              {s.keys.length ? (
                <Table
                  label={`Keys of ${s.name}`}
                  heads={["Key", "Public key", "Valid from", "Revoked"]}
                  rows={s.keys.map((k) => [k.keyId, <span key="p" className="mono">{k.publicKey}</span>, String(k.validFrom), k.revokedAt ? `${String(k.revokedAt)}: ${show(k.revokeReason)}` : "No"])}
                />
              ) : (
                <p>No keys returned.</p>
              )}
            </details>
          ))
        }
      </Paged>
      <ActionForm
        title="Manage sources and acceptance rule"
        role={role}
        onDone={changed}
        actions={[
          {
            id: "source",
            label: "Register a source",
            roles: ["ADMIN"],
            fields: [
              { name: "name", label: "Name" },
              { name: "operator", label: "Operator" },
              { name: "correlationGroup", label: "Correlation group", optional: true },
              { name: "fieldMap", label: "Field mapping", type: "json", help: '{"source field":"mapped field"}' },
            ],
            run: (b, m) => r3().createEvidenceSource(treasuryId, b, m),
          },
          {
            id: "key",
            label: "Add a signing key",
            roles: ["ADMIN"],
            fields: [SOURCE, KEY, { name: "publicKey", label: "Public key (0x and 64 hex)" }, { name: "validFrom", label: "Valid from" }],
            run: ({ sourceId, ...b }, m) => r3().createEvidenceKey(treasuryId, sourceId, b as never, m),
          },
          {
            id: "revoke-key",
            label: "Revoke a signing key",
            note: "Later verdicts are rejected. Earlier contested evidence is flagged for review, not deleted.",
            roles: ["ADMIN"],
            fields: [SOURCE, KEY, { name: "effectiveAt", label: "Effective at" }, REASON],
            run: ({ sourceId, keyId, ...b }, m) => r3().revokeEvidenceKey(treasuryId, sourceId, keyId, b as never, m),
          },
          {
            id: "rule",
            label: "Publish an attestor threshold",
            note: "Existing obligations keep the revision they were created under.",
            roles: ["ADMIN"],
            fields: [
              { name: "revision", label: "Current revision (0 for the first)", type: "int" },
              { name: "threshold", label: "Independent operators required (2 to 10)", type: "int" },
            ],
            run: (b, m) => r3().publishEvidenceRule(treasuryId, b, m),
          },
        ]}
      />
      {admin ? (
        <>
          <Paged key={`g${generation}`} title="Auditor access grants" fetch={(c) => r3().listEvidenceGrants(treasuryId, c)}>
            {(items) => (
              <Table
                label="Grants"
                heads={["Grant", "Member", "Evidence", "Fields", "Expires", "Revoked"]}
                rows={items.map((g) => [<span key="i" className="mono">{g.id}</span>, g.userId, g.evidenceIds.join(", "), g.fields.join(", "), String(g.expiresAt), g.revokedAt ? String(g.revokedAt) : "No"])}
              />
            )}
          </Paged>
          <ActionForm
            title="Grant or revoke access"
            role={role}
            onDone={changed}
            actions={[
              {
                id: "grant",
                label: "Grant expiring access",
                note: "Replaces the member's earlier grant. Downloaded copies cannot be recalled.",
                roles: ["ADMIN"],
                fields: [
                  { name: "userId", label: "Member user id" },
                  { name: "evidenceIds", label: "Evidence ids (1 to 50)", type: "list" },
                  { name: "fields", label: "Field names (1 to 32; add document for the file)", type: "list" },
                  { name: "expiresAt", label: "Expires at" },
                ],
                run: (b, m) => r3().createEvidenceGrant(treasuryId, b, m),
              },
              {
                id: "revoke-grant",
                label: "Revoke a grant",
                note: "Stops later reads. Existing copies remain.",
                roles: ["ADMIN"],
                fields: [{ name: "grantId", label: "Grant id" }, REASON],
                run: ({ grantId, ...b }, m) => r3().revokeEvidenceGrant(treasuryId, grantId, b as never, m),
              },
            ]}
          />
          <Paged key={`l${generation}`} title="Access log" fetch={(c) => r3().listEvidenceAccess(treasuryId, c)}>
            {(items) => (
              <Table
                label="Access log"
                heads={["At", "Member", "Evidence", "Fields", "Outcome"]}
                rows={items.map((a) => [String(a.at), a.userId, a.evidenceId, a.fields.join(", "), a.outcome])}
              />
            )}
          </Paged>
        </>
      ) : null}
    </>
  );
}

export function EvidenceScreen() {
  return (
    <R4Page title="Evidence and access" description="Signed evidence, its sources and rules, and who may read it.">
      {(ctx) => <Evidence {...ctx} />}
    </R4Page>
  );
}
