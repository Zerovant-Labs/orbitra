import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/ui/app-shell";
import { OnboardingView } from "../../../src/ui/views/onboarding";

export const metadata: Metadata = {
  title: "Set up your treasury | Tallyrail",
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
