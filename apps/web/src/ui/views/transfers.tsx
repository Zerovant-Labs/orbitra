"use client";

import Link from "next/link";
import { useState } from "react";
import { EMPTY_STATE_COPY, useTreasury, NOT_REPORTED, shownStatus } from "../../client";
import { AppFrame } from "../app-shell";
import { StatusNotice } from "../primitives";
import { Badge, Card, Empty, Icon, Pill } from "./transfer-bits";

const STATUSES = [
  "DRAFT",
  "AWAITING_APPROVAL",
  "AUTHORIZED",
  "SUBMISSION_UNKNOWN",
  "DELAYED",
  "RECOVERABLE",
  "COMPLETED",
  "RECLAIMED",
  "DENIED",
];

export function TransfersView() {
  const { state } = useTreasury();
  const [statusFilter, setStatusFilter] = useState<string>("ALL");
  const [searchId, setSearchId] = useState("");
  const [pageIdx, setPageIdx] = useState(0);

  const scoped = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const filtered = scoped.filter((item) => {
    const matchesStatus = statusFilter === "ALL" || shownStatus(item) === statusFilter;
    const q = searchId.trim().toLowerCase();
    const matchesQuery =
      !q || item.intent.id.toLowerCase().includes(q) || item.intent.digest.toLowerCase().includes(q);
    return matchesStatus && matchesQuery;
  });

  const unknownCount = scoped.filter((i) => i.intent.status === "SUBMISSION_UNKNOWN").length;
  const recoverableCount = scoped.filter((i) => i.intent.status === "RECOVERABLE").length;

  const pageSize = 4;
  const pageItems = filtered.slice(pageIdx * pageSize, (pageIdx + 1) * pageSize);
  const pages = Math.max(1, Math.ceil(filtered.length / pageSize));

  return (
    <AppFrame
      title="Transfers"
      description="Find an intent by ID or filter by status."
      actions={
        <Link href="/app/transfers/new" className="btn primary">
          <Icon name="plus" /> New transfer
        </Link>
      }
    >
      {unknownCount > 0 ? (
        <StatusNotice kind="interrupted" nextStep="Open the intent to read persisted evidence. Payment stays unresolved until the chain shows success or proved failure.">
          {unknownCount} {state.mode === "LOCAL" ? "LOCAL fixture " : ""}transfer{unknownCount === 1 ? "" : "s"} with unknown submission.
        </StatusNotice>
      ) : null}
      {recoverableCount > 0 ? (
        <StatusNotice kind="recovery" nextStep="Review eligible claims in Recovery. Not a bridge reversal.">
          {recoverableCount} transfer{recoverableCount === 1 ? "" : "s"} funded at the destination with the action unexecuted.
        </StatusNotice>
      ) : null}
      <Card className="flush table-card">
        <div className="card-heading">
          <div>
            <h3 id="trf-act-h">Transfer intents</h3>
            <p className="small">Each row follows a specific directed route.</p>
          </div>
          <Pill label={`${filtered.length} records`} tone="info" />
        </div>
        <div className="toolbar">
          <h4 style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Search</h4>
          <input
            id="trf-id-input"
            type="search"
            aria-label="Find intent by ID or digest"
            placeholder="Search intent ID or digest..."
            value={searchId}
            onChange={(e) => {
              setSearchId(e.target.value);
              setPageIdx(0);
            }}
          />
          <h4 style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Status</h4>
          <select
            id="trf-status-filter"
            aria-label="Filter by status"
            value={statusFilter}
            onChange={(e) => {
              setStatusFilter(e.target.value);
              setPageIdx(0);
            }}
          >
            <option value="ALL">All statuses</option>
            {STATUSES.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
          <button type="button" className="btn s" onClick={() => setPageIdx(0)}>
            Find transfer
          </button>
        </div>
        <div id="transfer-table">
          <h4 style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Activity</h4>
          {state.simulatedState === "empty" || pageItems.length === 0 ? (
            <Empty
              title="No matching transfers"
              desc={EMPTY_STATE_COPY.transfers}
              action={
                <Link href="/app/transfers/new" className="btn primary">
                  New transfer
                </Link>
              }
            />
          ) : (
            <div className="table-scroll" tabIndex={0} role="region" aria-label="Transfer intents">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Intent ID</th>
                    <th scope="col">Route</th>
                    <th scope="col">Gross</th>
                    <th scope="col">Status</th>
                    <th scope="col" />
                  </tr>
                </thead>
                <tbody>
                  {pageItems.map((item) => (
                    <tr key={item.intent.id}>
                      <td>
                        <Link href={`/app/transfers/${item.intent.id}`} className="table-detail-link mono">
                          {item.intent.id}
                        </Link>
                      </td>
                      <td>
                        <span className="small mono">{item.route}</span>
                      </td>
                      <td>
                        <span className="num">{item.sourceGross || NOT_REPORTED}</span>
                      </td>
                      <td>
                        <Badge status={shownStatus(item)} />
                        {item.intent.status === "SUBMISSION_UNKNOWN" ? (
                          <div className="small">Checking the original transaction</div>
                        ) : null}
                      </td>
                      <td>
                        <Link
                          href={`/app/transfers/${item.intent.id}`}
                          className="btn s ghost"
                          aria-label={`View intent ${item.intent.id}`}
                        >
                          View <Icon name="arrow" size={15} />
                        </Link>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
        <div className="between" style={{ padding: "15px 18px", borderTop: "1px solid var(--line)" }}>
          <h4 style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Pagination</h4>
          <span className="small num">
            Page {pageIdx + 1} of {pages}
          </span>
          <button
            type="button"
            className="btn s"
            disabled={(pageIdx + 1) * pageSize >= filtered.length}
            onClick={() => setPageIdx((p) => p + 1)}
          >
            Next page
          </button>
        </div>
      </Card>
    </AppFrame>
  );
}
