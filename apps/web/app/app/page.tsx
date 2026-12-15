import type { Metadata } from "next";
import { AppOverviewView, AppShellProvider } from "../../src/controls";

export const metadata: Metadata = {
  title: "Treasury overview | Orbitra",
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
