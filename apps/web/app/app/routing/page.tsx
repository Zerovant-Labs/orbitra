import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { RoutingView } from "../../../src/ui/views/b09";

export const metadata: Metadata = {
  title: "Routing and providers | Tallyrail",
  description: "Route comparisons and provider outcome counts.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <RoutingView />
    </AppShellProvider>
  );
}
