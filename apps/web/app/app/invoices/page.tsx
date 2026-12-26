import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { InvoicesView } from "../../../src/ui/views/invoices";

export const metadata: Metadata = {
  title: "Invoices | Tallyrail",
  description: "Typed supplier and invoice workflows with independent verification.",
  robots: { index: false, follow: false },
};

export default function InvoicesPage() {
  return (
    <AppShellProvider>
      <InvoicesView />
    </AppShellProvider>
  );
}
