import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { ExposureView } from "../../../src/ui/views/c02";

export const metadata: Metadata = {
  title: "Valuation and stress | Tallyrail",
  description: "Liabilities, concentration and stress shortfalls.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <ExposureView />
    </AppShellProvider>
  );
}
