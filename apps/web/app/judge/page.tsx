import type { Metadata } from "next";
import { FIXTURE_SCENARIOS, getCanonicalUrl } from "../../src/docs";
import { RecordedCase } from "../../src/ui/demo/case";
import { QuickPreview } from "../../src/ui/demo/preview";

export const metadata: Metadata = {
  title: "Quick Preview | Tallyrail",
  description: "A recorded testnet rejection and reclaim, the same input prevented, and a simulated walkthrough. No account or wallet.",
  alternates: { canonical: getCanonicalUrl("/judge") },
};

export default function JudgePage() {
  return (
    <>
      <div className="hero-sub">
        <div className="wrap">
          <h1>Quick Preview</h1>
          <p>Five successful transactions, zero deposited. Should finance pay again? Replay the recorded testnet case, then step through the simulated flow. No account or wallet.</p>
        </div>
      </div>
      <div className="wrap page-block">
        <div className="stack">
          <RecordedCase />
          <h2 style={{ paddingTop: 36 }}>Simulated walkthrough</h2>
          <QuickPreview scenarios={FIXTURE_SCENARIOS} />
        </div>
      </div>
    </>
  );
}
