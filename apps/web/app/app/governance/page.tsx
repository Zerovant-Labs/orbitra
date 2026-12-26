import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { GovernanceView } from "../../../src/ui/views/b01";

export const metadata: Metadata = {
  title: "Governance | Tallyrail",
  description: "Admin quorum, delayed changes, pauses and upgrades.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <GovernanceView />
    </AppShellProvider>
  );
}
