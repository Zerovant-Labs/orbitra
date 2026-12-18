import type { Metadata } from "next";
import { LiveStatusConsole } from "../../src/components/widgets";
import { getCanonicalRoutes, getCanonicalUrl, getOrbitraMode } from "../../src/docs";

export const metadata: Metadata = {
  title: "Service status | Orbitra",
  description: "Each result includes its last observation. Unknown means we lack recent evidence.",
  alternates: {
    canonical: getCanonicalUrl("/status"),
  },
};

export default function Status() {
  const mode = getOrbitraMode();
  const isTestnet = mode === "TESTNET";
  const routes = getCanonicalRoutes(mode);
  const initialCheckedAt = "2026-12-18T12:00:00Z";

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <div className="orb-row-wrap">
            <span className={isTestnet ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
              {isTestnet
                ? "Status · Live testnet API & route checks"
                : "Status · Unknown means no recent observation"}
            </span>
          </div>
          <h1 className="orb-hero-title">Service status</h1>
          <p className="orb-lead">
            Each result includes its last observation. Unknown means we lack recent evidence.
          </p>
        </header>

        <div className="orb-span-full">
          <LiveStatusConsole
            mode={mode}
            routes={routes}
            initialCheckedAt={initialCheckedAt}
          />
        </div>
      </div>
    </div>
  );
}
