import type { Metadata } from "next";
import { AppShellProvider, LedgerView } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Reconciliation | Orbitra",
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
