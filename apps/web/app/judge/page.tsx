import type { Metadata } from "next";
import { FIXTURE_SCENARIOS, getCanonicalUrl } from "../../src/docs";
import { QuickPreview } from "../../src/ui/demo/preview";

export const metadata: Metadata = {
  title: "Quick Preview | Orbitra",
  description: "Step through a simulated settlement and recovery. No account or wallet.",
  alternates: { canonical: getCanonicalUrl("/judge") },
};

export default function JudgePage() {
  return (
    <>
      <div className="hero-sub">
        <div className="wrap">
          <h1>Quick Preview</h1>
          <p>Step through approval, delivery, a failed deposit and the beneficiary reclaim. The guided flow is simulated; recorded transactions are real testnet records.</p>
        </div>
      </div>
      <div className="wrap page-block">
        <QuickPreview scenarios={FIXTURE_SCENARIOS} />
      </div>
    </>
  );
}
