import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { AgentToolsView } from "../../../src/ui/views/c03";

export const metadata: Metadata = {
  title: "Agent tools | Tallyrail",
  description: "Scoped read and proposal tools.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <AgentToolsView />
    </AppShellProvider>
  );
}
