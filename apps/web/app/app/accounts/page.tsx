import type { Metadata } from "next";
import { AccountsView, AppShellProvider } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Accounts | Orbitra",
  description: "Check account control and the age of each balance.",
  robots: { index: false, follow: false },
};

export default function AccountsPage() {
  return (
    <AppShellProvider>
      <AccountsView />
    </AppShellProvider>
  );
}
