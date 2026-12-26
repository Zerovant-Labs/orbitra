import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { SuppliersView } from "../../../src/ui/views/suppliers";

export const metadata: Metadata = {
  title: "Suppliers | Tallyrail",
  description: "Typed supplier and invoice workflows with independent verification.",
  robots: { index: false, follow: false },
};

export default function SuppliersPage() {
  return (
    <AppShellProvider>
      <SuppliersView />
    </AppShellProvider>
  );
}
