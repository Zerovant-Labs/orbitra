import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { AppFrame } from "../../../src/ui/app-shell";
import { Card, Empty } from "../../../src/ui/primitives";

export const metadata: Metadata = {
  title: "Incidents | Orbitra",
  description: "Operational incident records for the active treasury. This build has no incident feed.",
  robots: { index: false, follow: false },
};

export default function IncidentsPage() {
  return (
    <AppShellProvider>
      <AppFrame
        title="Incidents"
        description="Operational incident records for the active treasury, read through the scoped incidents API."
      >
        <Card>
          <Empty
            icon="audit"
            title="No incident feed in this build"
            description="This web build does not read GET /api/v1/treasuries/{treasuryId}/incidents yet, so this page cannot show whether an incident is open. An empty page is not evidence that there are none. Check Service status for live probes and the audit history for signed changes."
          />
        </Card>
      </AppFrame>
    </AppShellProvider>
  );
}
