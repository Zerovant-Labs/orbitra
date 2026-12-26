import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/ui/app-shell";
import { AgentsView } from "../../../src/ui/views/agents";

export const metadata: Metadata = {
  title: "Agent proposals | Tallyrail",
  description: "Agents can propose transfers. A human must approve them.",
  robots: { index: false, follow: false },
};

export default function AgentsPage() {
  return (
    <AppShellProvider>
      <AgentsView />
    </AppShellProvider>
  );
}
