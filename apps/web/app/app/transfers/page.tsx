import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { TransfersView } from "../../../src/ui/views/transfers";

export const metadata: Metadata = {
  title: "Transfers | Tallyrail",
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
