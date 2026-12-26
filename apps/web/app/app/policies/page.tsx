import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/ui/app-shell";
import { PoliciesView } from "../../../src/ui/views/policies";

export const metadata: Metadata = {
  title: "Spending policies | Tallyrail",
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
