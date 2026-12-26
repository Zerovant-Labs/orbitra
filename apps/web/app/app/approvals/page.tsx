import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { ApprovalsView } from "../../../src/ui/views/approvals";

export const metadata: Metadata = {
  title: "Approvals | Tallyrail",
  description: "Confirm the exact effect and expiry of each request.",
  robots: { index: false, follow: false },
};

export default function ApprovalsPage() {
  return (
    <AppShellProvider>
      <ApprovalsView />
    </AppShellProvider>
  );
}
