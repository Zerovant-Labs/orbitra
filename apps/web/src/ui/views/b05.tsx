"use client";

import { inboundView } from "../../r4c";
import { Empty, Kv, Pill } from "../primitives";
import { ActionForm, Loaded, R4Page, useLoad, type R4Ctx } from "./r4-bits";

function Inbound({ r3, treasuryId, role }: R4Ctx) {
  const receivers = useLoad(() => r3().listInboundReceivers(treasuryId));
  const observations = useLoad(() => r3().listInboundObservations(treasuryId));
  return (
    <>
      <Loaded title="Observed burns (latest 100)" state={observations}>
        {(d) =>
          d.items.length === 0 ? (
            <Empty icon="activity" title="No burns recorded" description="The service has recorded none. This does not prove that nothing was sent." />
          ) : (
            <>
              {d.items.map((o) => {
                const v = inboundView(o);
                return (
                  <Kv key={`${o.sourceDomain}-${o.nonce}`} label={`Domain ${o.sourceDomain}`}>
                    <Pill tone={v.tone}>{v.text}</Pill> <span className="mono">{o.nonce}</span>{" "}
                    <small>{o.receiverId ? `receiver ${o.receiverId}` : "unattributed"}</small>
                  </Kv>
                );
              })}
            </>
          )
        }
      </Loaded>
      <Loaded title="Approved receivers" state={receivers}>
        {(d) =>
          d.items.length === 0 ? (
            <Empty icon="shield" title="No approved receiver" description="Without one, inbound funds are quarantined." />
          ) : (
            <>
              {d.items.map((r) => (
                <Kv key={r.id} label={`Domain ${r.sourceDomain}`}>
                  <span className="mono">{r.receiver}</span> <small>net {r.minNet} to {r.maxNet}, nonce {r.nonce}, plan {r.planDigest}</small>
                </Kv>
              ))}
            </>
          )
        }
      </Loaded>
      <ActionForm
        title="Approve an inbound receiver"
        role={role}
        onDone={receivers.reload}
        actions={[{
          id: "register",
          label: "Approve receiver",
          note: "Consent to credit one burn: one finalized nonce, forwarder mint and typed hook matching all values below. Two matches quarantine the balance.",
          fields: [
            { name: "receiver", label: "Receiver hash" },
            { name: "planDigest", label: "Plan digest" },
            { name: "forwarder", label: "Forwarder hash" },
            { name: "sourceDomain", label: "Source CCTP domain", type: "int" },
            { name: "nonce", label: "Burn nonce" },
            { name: "asset", label: "Asset hash" },
            { name: "minNet", label: "Minimum net (atomic units)" },
            { name: "maxNet", label: "Maximum net (atomic units)" },
          ],
          roles: ["ADMIN"],
          run: (b, m) => r3().registerInboundReceiver(treasuryId, b, m),
        }]}
      />
    </>
  );
}

export function InboundScreen() {
  return (
    <R4Page title="Inbound attribution" description="Unattributed USDC is quarantined. Only an approved, finalized match is credited.">
      {(ctx) => <Inbound {...ctx} />}
    </R4Page>
  );
}
