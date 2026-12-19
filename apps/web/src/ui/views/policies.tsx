"use client";

import { useEffect, useState } from "react";
import { SCREEN_STATES, useTreasury, type ActionGuardResult, type Decision } from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import {
  AlertBox,
  Asset,
  Button,
  ButtonLink,
  Card,
  CardHead,
  Empty,
  Field,
  Icon,
  Kv,
  Mono,
  Num,
  Pill,
  StatusBadge,
  Table,
} from "../primitives";

const srOnly = {
  position: "absolute",
  width: 1,
  height: 1,
  overflow: "hidden",
  clip: "rect(0 0 0 0)",
  whiteSpace: "nowrap",
} as const;

export function PoliciesView() {
  const { state, guard, simulatePolicyRules, preparePolicyPhase } = useTreasury();
  const [simGross, setSimGross] = useState("10000000");
  const [simDecision, setSimDecision] = useState<Decision | null>(null);
  const [feedback, setFeedback] = useState<ActionGuardResult | null>(null);

  useEffect(() => {
    if (state.lastSimulationDecision) {
      setSimDecision(state.lastSimulationDecision);
    }
  }, [state.lastSimulationDecision]);

  const scopedPolicies = state.policies.filter((p) => p.treasuryId === state.activeTreasuryId);
  const activePolicies = scopedPolicies.filter((p) => p.state === "ACTIVE");
  const selectedPolicy = activePolicies[0] ?? scopedPolicies[0] ?? null;

  const simGuard = guard("simulate", { isWrite: false });
  const activateGuard = guard("activate", { expectedNetwork: "stellar:testnet" });
  const revokeGuard = guard("revokePolicy", { expectedNetwork: "stellar:testnet" });

  return (
    <AppFrame
      title="Spending policies"
      description="Review version history before changing a spending limit."
      actions={
        <ButtonLink href="/app/policies/new" variant="primary">
          <Icon name="plus" /> New policy
        </ButtonLink>
      }
    >
      <div className="app-split">
        <div className="stack">
          {feedback && !feedback.allowed ? <GuardedNotice guardResult={feedback} /> : null}

          <Card aria-labelledby="pol-active-h">
            <CardHead
              title={<span id="pol-active-h">Active</span>}
              action={activePolicies.length > 0 ? <Pill tone="success">ACTIVE</Pill> : <Pill tone="warn">None</Pill>}
            />
            {activePolicies.length === 0 ? (
              <Empty
                title="No active policy"
                description={SCREEN_STATES.empty}
                action={
                  <ButtonLink href="/app/policies/new" variant="primary">
                    New policy
                  </ButtonLink>
                }
              />
            ) : (
              activePolicies.map((p) => (
                <div key={p.id}>
                  <div className="flex">
                    <div className="iconbox large">
                      <Icon name="shield" size={24} />
                    </div>
                    <div style={{ minWidth: 0, overflowWrap: "anywhere" }}>
                      <h3>
                        Version <Num>v{p.version}</Num>
                      </h3>
                      <p>
                        Digest <Mono>{p.digest}</Mono> · immutable after activation
                      </p>
                    </div>
                  </div>
                  <hr />
                  <Kv label="Asset">
                    <Mono>{p.rules.asset}</Mono>
                  </Kv>
                  <Kv label="Routes">{p.rules.routes.join(", ")}</Kv>
                  <Kv label="Actions">{p.rules.actions.join(", ")}</Kv>
                  <div style={{ marginTop: 12 }}>
                    <Button
                      variant="danger"
                      disabled={!revokeGuard.allowed}
                      onClick={() => setFeedback(preparePolicyPhase(p.id, "REVOKE"))}
                    >
                      Revoke
                    </Button>
                  </div>
                </div>
              ))
            )}
          </Card>

          {/* Screen-reader section outline: drafts and per-version details live in the cards around it. */}
          <div style={srOnly}>
            <h2>Drafts</h2>
            <p>{scopedPolicies.filter((p) => p.state === "DRAFT").length} draft version(s), listed under Policy versions.</p>
            <h2>Details</h2>
          </div>

          <Card aria-labelledby="pol-limits-h">
            <CardHead title={<span id="pol-limits-h">Limits</span>} />
            {selectedPolicy ? (
              <>
                <Kv label="Per intent">
                  <Num>{selectedPolicy.rules.perIntent}</Num>
                </Kv>
                <Kv label="Daily">
                  <Num>{selectedPolicy.rules.daily}</Num>
                </Kv>
                <Kv label="Exposure">
                  <Num>{selectedPolicy.rules.exposure}</Num>
                </Kv>
                <Kv label="Fee cap">
                  <Num>{selectedPolicy.rules.feeCap}</Num>
                </Kv>
                <Kv label="Minimum receipt">
                  <Num>{selectedPolicy.rules.minimum}</Num>
                </Kv>
              </>
            ) : (
              <p className="small">{SCREEN_STATES.empty}</p>
            )}
          </Card>

          <Card aria-labelledby="pol-versions-h">
            <CardHead title={<span id="pol-versions-h">Policy versions</span>} />
            {scopedPolicies.length === 0 ? (
              <p className="small">{SCREEN_STATES.empty}</p>
            ) : (
              <Table
                label="Policy version history"
                heads={["Version", "Asset", "Status", "Per intent", "Action"]}
                rows={scopedPolicies.map((p) => [
                  <Mono key="v">v{p.version}</Mono>,
                  <Asset key="a" symbol={assetSymbol(p.rules.asset)} />,
                  <StatusBadge key="s" status={p.state} />,
                  <Num key="c">{p.rules.perIntent}</Num>,
                  p.state === "DRAFT" ? (
                    <Button
                      key="act"
                      size="s"
                      variant="primary"
                      disabled={!activateGuard.allowed}
                      onClick={() => setFeedback(preparePolicyPhase(p.id, "ACTIVATE"))}
                    >
                      Activate
                    </Button>
                  ) : (
                    "\u2014"
                  ),
                ])}
              />
            )}
          </Card>
        </div>

        <div className="stack">
          <Card aria-labelledby="pol-sim-h">
            <CardHead title={<span id="pol-sim-h">Simulation</span>} />
            <p className="small">
              This preview uses the displayed balances and limits. The treasury checks them again at dispatch.
            </p>
            <GuardedNotice guardResult={simGuard} />
            <div className="stack">
              <Field label="Simulated gross atomic units" htmlFor="pol-sim-gross">
                <input
                  id="pol-sim-gross"
                  inputMode="numeric"
                  value={simGross}
                  onChange={(e) => setSimGross(e.target.value)}
                />
              </Field>
              <Button
                variant="primary"
                disabled={!simGuard.allowed || !selectedPolicy}
                onClick={() => {
                  if (!selectedPolicy) return;
                  const res = simulatePolicyRules(selectedPolicy.id, simGross);
                  setFeedback(res.guard);
                  if (res.decision) setSimDecision(res.decision);
                }}
              >
                Simulate
              </Button>
              {simDecision ? (
                <AlertBox
                  title={simDecision.allowed ? "Simulation allowed" : "Simulation denied"}
                  tone={simDecision.allowed ? "success" : "error"}
                >
                  {simDecision.reasons.join(" ")}
                </AlertBox>
              ) : null}
            </div>
          </Card>

          <Card aria-labelledby="pol-approval-h">
            <CardHead title={<span id="pol-approval-h">Approval</span>} />
            <GuardedNotice guardResult={activateGuard} />
            <Kv label="Required threshold">{selectedPolicy?.rules.threshold ?? 1}</Kv>
            <p className="small" style={{ marginTop: 8 }}>
              Threshold: {selectedPolicy?.rules.threshold ?? 1} distinct admin approval(s) required.
            </p>
          </Card>
        </div>
      </div>
    </AppFrame>
  );
}

function assetSymbol(assetId: string): string {
  if (/orblz/i.test(assetId)) return "ORBLZ";
  if (/orbax/i.test(assetId)) return "ORBAX";
  return "USDC";
}
