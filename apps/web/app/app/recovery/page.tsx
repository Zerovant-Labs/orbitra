import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { RecoveryView } from "../../../src/ui/views/recovery";

export const metadata: Metadata = {
  title: "Recovery | Tallyrail",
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
