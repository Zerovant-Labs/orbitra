import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { MandatesScreen } from "../../../src/ui/views/b04";

export const metadata: Metadata = {
  title: "Agent mandates | Tallyrail",
  description: "Agent spending limits and orders.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <MandatesScreen />
    </AppShellProvider>
  );
}
