import type { Metadata } from "next";
import { AppShellProvider, OnboardingView } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Set up your treasury | Orbitra",
  description: "Connect a testnet wallet and verify its permissions.",
  robots: { index: false, follow: false },
};

export default function OnboardingPage() {
  return (
    <AppShellProvider>
      <OnboardingView />
    </AppShellProvider>
  );
}
