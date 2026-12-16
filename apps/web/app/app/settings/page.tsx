import type { Metadata } from "next";
import { AppShellProvider, SettingsView } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Settings | Orbitra",
  description: "Review session security and treasury controls.",
  robots: { index: false, follow: false },
};

export default function SettingsPage() {
  return (
    <AppShellProvider>
      <SettingsView />
    </AppShellProvider>
  );
}
