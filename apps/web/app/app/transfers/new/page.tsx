import type { Metadata } from "next";
import { AppShellProvider } from "../../../../src/controls";
import { TransferForm } from "../../../../src/ui/views/transfer-form";

export const metadata: Metadata = {
  title: "New transfer | Tallyrail",
  description: "Check the route, beneficiary, fee ceiling and minimum receipt.",
  robots: { index: false, follow: false },
};

export default function NewTransferPage() {
  return (
    <AppShellProvider>
      <TransferForm />
    </AppShellProvider>
  );
}
