import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { IncidentsView } from "../../../src/ui/views/incidents";

export const metadata: Metadata = {
  title: "Incidents | Tallyrail",
  description: "Operational incident records for the active treasury.",
  robots: { index: false, follow: false },
};

export default function IncidentsPage() {
  return (
    <AppShellProvider>
      <IncidentsView />
    </AppShellProvider>
  );
}
