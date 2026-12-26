import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { LimitsScreen } from "../../../src/ui/views/b02";

export const metadata: Metadata = {
  title: "Limits and holds | Tallyrail",
  description: "Spend caps, pools, holds and exceptions.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <LimitsScreen />
    </AppShellProvider>
  );
}
