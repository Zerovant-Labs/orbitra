import type { Metadata } from "next";
import Link from "next/link";
import { PublicVerifyView } from "../../../src/ui/views/audit";

export const metadata: Metadata = {
  title: "Receipt verification | Orbitra",
  description: "Verify a shared Orbitra receipt with the service.",
  robots: { index: false, follow: false },
  referrer: "no-referrer",
};

export default async function VerifyPage({ params }: { params: Promise<{ receiptId: string }> }) {
  const { receiptId } = await params;
  return (
    <>
      <PublicVerifyView receiptId={receiptId} />
      <p className="small" style={{ textAlign: "center" }}>
        <Link href="/verify">Have a receipt bundle file? Run an offline integrity check.</Link>
      </p>
    </>
  );
}
