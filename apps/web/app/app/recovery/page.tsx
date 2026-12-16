import type { Metadata } from "next";
import { AppShellProvider, RecoveryView } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Recovery | Orbitra",
  description: "Only a funded claim can be reclaimed. The original bridge transfer stays final.",
  robots: { index: false, follow: false },
};

export default function RecoveryPage() {
  return (
    <AppShellProvider>
      <RecoveryView />
    </AppShellProvider>
  );
}
