import type { Metadata } from "next";
import { AgentsView, AppShellProvider } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Agent proposals | Orbitra",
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
