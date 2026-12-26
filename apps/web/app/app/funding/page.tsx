import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { FundingView } from "../../../src/ui/views/c05";

export const metadata: Metadata = {
  title: "Funding pools | Tallyrail",
  description: "Contributor mandates, funding pools and reserve floors.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <FundingView />
    </AppShellProvider>
  );
}
