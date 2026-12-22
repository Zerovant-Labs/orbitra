"use client";

import type { Qualifications } from "@orbitra/sdk/r3";
import { Kv, Pill } from "../primitives";
import { Loaded, R4Page, useLoad, type R4Ctx } from "./r4-bits";

function Gate({ label, needs, gate }: { label: string; needs: string; gate: { qualified: boolean; reason: string | null } }) {
  return (
    <>
      <Kv label={label}>
        <Pill tone={gate.qualified ? "success" : "warn"}>{gate.qualified ? "Qualified" : "Blocked"}</Pill>{" "}
        <span className="mono">{gate.reason ?? "no reason given"}</span>
      </Kv>
      <Kv label="Required to qualify">{needs}</Kv>
    </>
  );
}

function Qualify({ r3, treasuryId }: R4Ctx) {
  const view = useLoad<Qualifications>(() => r3().getQualifications(treasuryId));
  return (
    <Loaded title="Qualification gates (read only)" state={view}>
      {(q) => (
        <>
          <Gate label="External protocol deposit" gate={q.protocolDeposit} needs="One human-approved protocol deployment and an independently queried increase of the beneficiary's shares." />
          <Gate label="New USDC corridor" gate={q.corridor} needs="Official support, verified deployment, asset and fees, a fresh mint, and delay and recovery drills on one direction." />
          <p>This page accepts no claim or upload that would open either gate.</p>
        </>
      )}
    </Loaded>
  );
}

export function QualificationsView() {
  return (
    <R4Page title="Protocol and corridor qualification" description="Whether an external deposit protocol or a new corridor may be used. Both stay blocked without verified evidence.">
      {(ctx) => <Qualify {...ctx} />}
    </R4Page>
  );
}
