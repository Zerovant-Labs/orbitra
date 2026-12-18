import type { Metadata } from "next";
import { AppShellProvider, TreasuriesView } from "../../../src/controls";

export const metadata: Metadata = {
  title: "Treasuries | Orbitra",
  description: "Select one treasury to view its accounts and policies.",
  robots: { index: false, follow: false },
};

export default function TreasuriesPage() {
  return (
    <AppShellProvider>
      <TreasuriesView />
    </AppShellProvider>
  );
}
