import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/ui/app-shell";
import { SettingsView } from "../../../src/ui/views/settings";

export const metadata: Metadata = {
  title: "Settings | Tallyrail",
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
