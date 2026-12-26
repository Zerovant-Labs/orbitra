import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { AuditView } from "../../../src/ui/views/audit";

export const metadata: Metadata = {
  title: "Audit history | Tallyrail",
  description: "Inspect who authorized each change and which evidence supports it.",
  robots: { index: false, follow: false },
};

export default function AuditPage() {
  return (
    <AppShellProvider>
      <AuditView />
    </AppShellProvider>
  );
}
