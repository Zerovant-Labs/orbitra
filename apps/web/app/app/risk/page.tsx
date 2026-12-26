import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { RiskScreen } from "../../../src/ui/views/b03";

export const metadata: Metadata = {
  title: "Risk and exposure | Tallyrail",
  description: "Outstanding exposure and risk holds.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <RiskScreen />
    </AppShellProvider>
  );
}
