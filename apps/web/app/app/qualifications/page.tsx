import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { QualificationsView } from "../../../src/ui/views/c01";

export const metadata: Metadata = {
  title: "Qualification | Tallyrail",
  description: "Protocol and corridor qualification gates.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <QualificationsView />
    </AppShellProvider>
  );
}
