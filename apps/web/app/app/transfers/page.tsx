import type { Metadata } from "next";
import { AppShellProvider, TransfersView } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Transfers | Orbitra",
  description: "Find an intent by ID or filter by status.",
  robots: { index: false, follow: false },
};

export default function TransfersPage() {
  return (
    <AppShellProvider>
      <TransfersView />
    </AppShellProvider>
  );
}
