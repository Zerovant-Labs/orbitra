"use client";

import Link from "next/link";
import { useState } from "react";
import { Icon } from "./icon";

const STEPS: readonly [string, string, string][] = [
  ["Define policy", "Set asset-specific per-intent, daily and lifetime caps, beneficiary allowlists, fee ceilings and minimum receipt.", "shield"],
  ["Approve digest", "An agent proposes inside a limited grant. The admin approves the exact digest; the operator dispatches.", "lock"],
  ["Observe delivery", "Confirm source finality and the provider message. Match the destination token credit independently.", "transfer"],
  ["Verify outcome", "Check reference deposit completion, or preserve an eligible net vault claim when the action fails.", "checkcircle"],
];

export function FlowSteps() {
  const [step, setStep] = useState(0);
  const [title, desc, ico] = STEPS[step];
  return (
    <div className="grid g2">
      <section className="card">
        <div className="stack">
          {STEPS.map(([t, d], i) => (
            <button
              key={t}
              type="button"
              className={`path-node ${step === i ? "selected" : ""}`}
              data-action="process-step"
              data-value={i}
              aria-pressed={step === i}
              onClick={() => setStep(i)}
            >
              <span className="node-icon">{i + 1}</span>
              <span>
                <b>{t}</b>
                <span className="small">{d}</span>
              </span>
            </button>
          ))}
        </div>
      </section>
      <section className="card flow-detail">
        <div className="flow-big" aria-hidden="true">
          0{step + 1}
        </div>
        <div className="iconbox large">
          <Icon name={ico} size={25} />
        </div>
        <h2 style={{ margin: "20px 0 12px" }}>{title}</h2>
        <p>{desc}</p>
        <div className="flow-progress" aria-hidden="true">
          {STEPS.map((_, i) => (
            <i key={i} className={i <= step ? "on" : ""} />
          ))}
        </div>
        <hr />
        <Link href="/how-it-works" className="textlink">
          Explore the lifecycle <Icon name="arrow" />
        </Link>
      </section>
    </div>
  );
}
