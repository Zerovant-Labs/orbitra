import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { LedgerView } from "../../../src/ui/views/ledger";

export const metadata: Metadata = {
  title: "Reconciliation | Tallyrail",
  description: "Compare actual movements and fees in each asset.",
  robots: { index: false, follow: false },
};

export default function LedgerPage() {
  return (
    <AppShellProvider>
      <LedgerView />
    </AppShellProvider>
  );
}
