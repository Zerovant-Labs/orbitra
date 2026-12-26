import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { InboundScreen } from "../../../src/ui/views/b05";

export const metadata: Metadata = {
  title: "Inbound attribution | Tallyrail",
  description: "Inbound receivers and observed burns.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <InboundScreen />
    </AppShellProvider>
  );
}
