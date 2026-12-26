import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { EnterpriseView } from "../../../src/ui/views/c04";

export const metadata: Metadata = {
  title: "Enterprise | Tallyrail",
  description: "Recurring proposals, payroll, ERP imports and webhooks.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <EnterpriseView />
    </AppShellProvider>
  );
}
