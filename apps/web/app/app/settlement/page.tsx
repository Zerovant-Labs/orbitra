import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { SettlementScreen } from "../../../src/ui/views/b06";

export const metadata: Metadata = {
  title: "Segregated settlement | Tallyrail",
  description: "Multi-leg settlement plans.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <SettlementScreen />
    </AppShellProvider>
  );
}
