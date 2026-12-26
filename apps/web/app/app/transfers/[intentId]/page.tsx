import type { Metadata } from "next";
import { AppShellProvider } from "../../../../src/controls";
import { TransferDetailView } from "../../../../src/ui/views/transfer-detail";

export const metadata: Metadata = {
  title: "Transfer details | Tallyrail",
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
