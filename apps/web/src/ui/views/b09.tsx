"use client";

import type { ProviderStats, RouteComparisons } from "@orbitra/sdk/r3";
import { share } from "../../r4d";
import { AlertBox, Card, CardHead, Empty, Kv, Pill } from "../primitives";
import { Loaded, R4Page, useLoad, type R4Ctx } from "./r4-bits";

function Routing({ r3, treasuryId }: R4Ctx) {
  const options = useLoad<RouteComparisons>(() => r3().compareRoutes(treasuryId));
  const stats = useLoad<ProviderStats>(() => r3().getProviderStats(treasuryId));
  return (
    <>
      <Loaded title="Comparable route options (unexpired quotes)" state={options}>
        {(c) => (
          <>
            <Kv label="Unexpired options considered">{String(c.optionCount)}</Kv>
            {c.groups.length === 0 ? (
              <Empty icon="activity" title="No comparable option" description="Routes are compared only when asset, direction, action, finality, native fee and recovery class all match." />
            ) : (
              c.groups.map((group, i) => (
                <div key={i}>
                  {group.map((o) => (
                    <Kv key={o.route} label={o.route}>
                      fee <span className="mono">{String(o.fee)}</span> atomic units, delivery time <Pill tone="warn">Not measured</Pill>
                    </Kv>
                  ))}
                </div>
              ))
            )}
          </>
        )}
      </Loaded>
      <Loaded title="Provider outcomes" state={stats}>
        {(s) => (
          <>
            <p>Counts of your own transfers with a recorded source submission. Pending is never counted as success.</p>
            {s.providers.map((p) => (
              <details key={p.route} open={String(p.submitted) !== "0"}>
                <summary>
                  <span className="mono">{p.route}</span>: {String(p.submitted)} submitted in {Math.round(p.windowSecs / 86400)} days
                </summary>
                <Kv label="Delivered (receipt recorded)">{share(p.delivered, p.submitted)}</Kv>
                <Kv label="Action complete">{share(p.actionComplete, p.submitted)}</Kv>
                <Kv label="Delayed at any point">{share(p.delayed, p.submitted)}</Kv>
                <Kv label="Unresolved">{share(p.unresolved, p.submitted)}</Kv>
                <Kv label="Recovered">{share(p.recovered, p.submitted)}</Kv>
                <Kv label="Pending">{share(p.pending, p.submitted)}</Kv>
                <Kv label="Source failed">{share(p.sourceFailed, p.submitted)}</Kv>
              </details>
            ))}
          </>
        )}
      </Loaded>
      <Card>
        <CardHead title="SDK and developer sandbox" />
        <AlertBox title="Not run or checked by this page" tone="warn">
          The proposal-to-receipt examples and sandbox isolation are checks for a clean host. This screen records no result for them.
        </AlertBox>
        <Kv label="SDK reads behind this page"><span className="mono">OrbitraR3Client.compareRoutes, getProviderStats</span></Kv>
        <Kv label="Runnable examples"><span className="mono">examples/rust, examples/typescript</span> (see <span className="mono">examples/README.md</span>)</Kv>
      </Card>
    </>
  );
}

export function RoutingView() {
  return (
    <R4Page title="Routing and providers" description="Like-for-like route fees and provider outcome counts. Informational: nothing here changes spending authority.">
      {(ctx) => <Routing {...ctx} />}
    </R4Page>
  );
}
