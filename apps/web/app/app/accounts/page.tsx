import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/ui/app-shell";
import { AccountsView } from "../../../src/ui/views/accounts";

export const metadata: Metadata = {
  title: "Accounts | Tallyrail",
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
