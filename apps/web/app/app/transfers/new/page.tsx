import type { Metadata } from "next";
import { AppShellProvider, TransferForm } from "../../../../src/controls";

export const metadata: Metadata = {
  title: "New transfer | Orbitra",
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
