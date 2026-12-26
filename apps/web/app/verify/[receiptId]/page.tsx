import type { Metadata } from "next";
import Link from "next/link";
import { PublicVerifyView } from "../../../src/ui/views/audit";
import "../../../src/ui/verify/print.css";

export const metadata: Metadata = {
  title: "Receipt verification | Tallyrail",
  description: "Verify a shared Tallyrail receipt with the service.",
  robots: { index: false, follow: false },
  referrer: "no-referrer",
};

export default async function VerifyPage({ params }: { params: Promise<{ receiptId: string }> }) {
  const { receiptId } = await params;
  return (
    <div className="receipt-print">
      <PublicVerifyView receiptId={receiptId} />
      <p className="small no-print" style={{ textAlign: "center" }}>
        <Link href="/verify">Have a receipt bundle file? Run an offline integrity check.</Link>
      </p>
    </div>
  );
}
