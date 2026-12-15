import type { Metadata } from "next";
import { AppShellProvider, NewPolicyView } from "../../../../src/controls";

export const metadata: Metadata = {
  title: "New policy | Orbitra",
  description: "Choose one asset and set limits in its native units.",
  robots: { index: false, follow: false },
};

export default function NewPolicyPage() {
  return (
    <AppShellProvider>
      <NewPolicyView />
    </AppShellProvider>
  );
}
