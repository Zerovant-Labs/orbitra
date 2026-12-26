import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { OrderControlsView } from "../../../src/ui/views/b08";

export const metadata: Metadata = {
  title: "Order controls | Tallyrail",
  description: "Supplier consent, invoice matching, milestones, disputes and deadlines.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <OrderControlsView />
    </AppShellProvider>
  );
}
