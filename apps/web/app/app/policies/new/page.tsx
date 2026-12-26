import type { Metadata } from "next";
import { AppShellProvider } from "../../../../src/ui/app-shell";
import { NewPolicyView } from "../../../../src/ui/views/new-policy";

export const metadata: Metadata = {
  title: "New policy | Tallyrail",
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
