import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { EvidenceScreen } from "../../../src/ui/views/b07";

export const metadata: Metadata = {
  title: "Evidence and access | Tallyrail",
  description: "Signed evidence and who may read it.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <EvidenceScreen />
    </AppShellProvider>
  );
}
