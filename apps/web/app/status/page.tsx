import type { Metadata } from "next";
import { getCanonicalRoutes, getCanonicalUrl, getOrbitraMode } from "../../src/docs";
import { BtnLink, PubSub } from "../../src/ui/marketing/kit";
import { StatusConsole } from "../../src/ui/marketing/status-console";

export const metadata: Metadata = {
  title: "Service status | Orbitra",
  description: "Each result includes its last observation. Unknown means we lack recent evidence.",
  alternates: {
    canonical: getCanonicalUrl("/status"),
  },
};

export default function Status() {
  const mode = getOrbitraMode();
  const routes = getCanonicalRoutes(mode);
  const initialCheckedAt = "2026-12-18T12:00:00Z";

  return (
    <main id="main-content" tabIndex={-1}>
      <PubSub
        kicker="Service status"
        title="Service status"
        desc="Each result includes its last observation. Unknown means we lack recent evidence. Runtime health is distinct from past transaction verification."
        actions={<BtnLink href="/demo">Published proof records</BtnLink>}
      />
      <StatusConsole mode={mode} routes={routes} initialCheckedAt={initialCheckedAt} />
    </main>
  );
}
