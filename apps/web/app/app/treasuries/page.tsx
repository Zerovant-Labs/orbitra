import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/ui/app-shell";
import { TreasuriesView } from "../../../src/ui/views/treasuries";

export const metadata: Metadata = {
  title: "Treasuries | Tallyrail",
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
