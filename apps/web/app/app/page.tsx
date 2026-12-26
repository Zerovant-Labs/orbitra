import type { Metadata } from "next";
import { AppShellProvider } from "../../src/ui/app-shell";
import { AppOverviewView } from "../../src/ui/views/overview";

export const metadata: Metadata = {
  title: "Treasury overview | Tallyrail",
  description: "Review available funds, commitments and exceptions by asset.",
  robots: { index: false, follow: false },
};

export default function AppOverviewPage() {
  return (
    <AppShellProvider>
      <AppOverviewView />
    </AppShellProvider>
  );
}
