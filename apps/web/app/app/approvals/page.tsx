import type { Metadata } from "next";
import { AppShellProvider, ApprovalsView } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Approvals | Orbitra",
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
