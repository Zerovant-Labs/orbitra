"use client";

import Link from "next/link";
import { useState } from "react";
import { EMPTY_STATE_COPY, SCREEN_STATES, useTreasury, type ActionGuardResult } from "../../client";
import { AppFrame } from "../app-shell";
import { AlertBox, Badge, Card, CardHead, Empty, GuardNotice, Icon, Kv } from "./transfer-bits";

export function ApprovalsView() {
  const { state, guard, prepareIntentOperation } = useTreasury();
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  const scoped = state.intents.filter((i) => i.intent.treasuryId === state.activeTreasuryId);
  const pending = scoped.filter((i) => i.intent.status === "AWAITING_APPROVAL");
  const history = scoped.filter((i) => ["AUTHORIZED", "CANCELLED", "DENIED"].includes(i.intent.status));
  const approveGuard = guard("approve", { expectedNetwork: "stellar:testnet" });

  return (
    <AppFrame
      title="Approvals"
      description="Confirm the exact effect and expiry of each request."
    >
      <div className="stack">
        {feedback && !feedback.allowed ? <GuardNotice guardResult={feedback} /> : null}
        <GuardNotice guardResult={approveGuard} />

        <div className="grid g3">
          <Card className="app-stat">
            <div className="card-heading">
              <span className="metric-label">Pending review</span>
              <span className="iconbox"><Icon name="checkcircle" /></span>
            </div>
            <div className="metric">{pending.length}</div>
            <div className="metric-foot">Exact digest review</div>
          </Card>
          <Card className="app-stat">
            <div className="card-heading">
              <span className="metric-label">Authorized</span>
              <span className="iconbox"><Icon name="check" /></span>
            </div>
            <div className="metric">{scoped.filter((i) => i.intent.status === "AUTHORIZED").length}</div>
            <div className="metric-foot">Awaiting operator dispatch</div>
          </Card>
          <Card className="app-stat">
            <div className="card-heading">
              <span className="metric-label">Denied</span>
              <span className="iconbox"><Icon name="alert" /></span>
            </div>
            <div className="metric">{scoped.filter((i) => i.intent.status === "DENIED").length}</div>
            <div className="metric-foot">Policy denials</div>
          </Card>
        </div>

        <Card labelledBy="ap-pending-h">
          <CardHead title="Pending" id="ap-pending-h" />
          {state.simulatedState === "empty" || pending.length === 0 ? (
            <Empty
              title="No pending approvals"
              desc={EMPTY_STATE_COPY.approvals}
              action={<Link href="/app/transfers" className="btn">Browse transfers</Link>}
            />
          ) : (
            <div className="stack">
              {pending.map((item) => (
                <div key={item.intent.id} className="card">
                  <div className="between wraprow">
                    <div>
                      <h3>{item.summary}</h3>
                      <p className="small mono">{item.intent.id}</p>
                    </div>
                    <Badge status={item.intent.status} />
                  </div>
                  <div style={{ marginTop: 15 }}>
                    <Kv label="Policy digest"><code>{item.intent.digest}</code></Kv>
                    <Kv label="Deadline"><span className="num">{item.intent.deadline}</span></Kv>
                  </div>
                  <div className="flex wraprow" style={{ marginTop: 16 }}>
                    <Link href={`/app/transfers/${item.intent.id}`} className="btn">View intent</Link>
                    <button
                      type="button"
                      className="btn danger"
                      disabled={!approveGuard.allowed}
                      onClick={() => setFeedback(prepareIntentOperation(item.intent.id, "APPROVE", false))}
                    >
                      Reject
                    </button>
                    <button
                      type="button"
                      className="btn primary"
                      disabled={!approveGuard.allowed}
                      onClick={() => setFeedback(prepareIntentOperation(item.intent.id, "APPROVE", true))}
                    >
                      <Icon name="check" /> Approve
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </Card>

        <div className="grid g2">
          <Card labelledBy="ap-digest-h">
            <CardHead title="Policy digest" id="ap-digest-h" />
            <p>Check the policy version and complete payment details. Approval applies to this intent only.</p>
          </Card>
          <Card labelledBy="ap-signer-h">
            <CardHead title="Signer" id="ap-signer-h" />
            <Kv label="Active signer"><code>{state.activeAddress}</code></Kv>
          </Card>
        </div>

        <Card labelledBy="ap-decision-h">
          <CardHead title="Decision" id="ap-decision-h" />
          <AlertBox
            title="Approve or reject"
            desc={
              <>
                Approve sends <code>approve=true</code>; Reject sends <code>approve=false</code> and invalidates unused authorization.
              </>
            }
          />
        </Card>

        <Card labelledBy="ap-history-h">
          <CardHead title="History" id="ap-history-h" />
          {history.length === 0 ? (
            <p className="small">{SCREEN_STATES.empty}</p>
          ) : (
            <div className="table-scroll" tabIndex={0} role="region" aria-label="Approval history">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Intent</th>
                    <th scope="col">Status</th>
                  </tr>
                </thead>
                <tbody>
                  {history.map((item) => (
                    <tr key={item.intent.id}>
                      <td>
                        <Link href={`/app/transfers/${item.intent.id}`} className="table-detail-link">
                          {item.intent.id}
                        </Link>
                      </td>
                      <td><Badge status={item.intent.status} /></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </Card>
      </div>
    </AppFrame>
  );
}
