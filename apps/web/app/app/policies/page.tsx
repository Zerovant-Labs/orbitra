import type { Metadata } from "next";
import { AppShellProvider, PoliciesView } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Spending policies | Orbitra",
  description: "Review version history before changing a spending limit.",
  robots: { index: false, follow: false },
};

export default function PoliciesPage() {
  return (
    <AppShellProvider>
      <PoliciesView />
    </AppShellProvider>
  );
}
