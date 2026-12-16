import type { Metadata } from "next";
import { AppShellProvider, TransferDetailView } from "../../../../src/controls";

export const metadata: Metadata = {
  title: "Transfer details | Orbitra",
  description: "Follow source finality, receipt and destination action separately.",
  robots: { index: false, follow: false },
};

export default async function TransferDetailsPage({
  params,
}: {
  params: Promise<{ intentId: string }>;
}) {
  const { intentId } = await params;
  return (
    <AppShellProvider>
      <TransferDetailView intentId={intentId} />
    </AppShellProvider>
  );
}
