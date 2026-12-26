import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { FeaturesView } from "../../../src/ui/views/features";

export const metadata: Metadata = {
  title: "All features | Tallyrail",
  description: "Every workspace screen and what it does.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <FeaturesView />
    </AppShellProvider>
  );
}
