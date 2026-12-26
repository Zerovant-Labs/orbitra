import type { Metadata } from "next";
import Link from "next/link";
import { TxCheckView } from "../../src/ui/verify/tx";
import { BundleUploadView } from "../../src/ui/verify/upload";

export const metadata: Metadata = {
  title: "Verify a transaction | Tallyrail",
  description: "Verify a testnet transaction hash, or check a receipt bundle offline.",
};

export default function VerifyUploadPage() {
  return (
    <>
      <div className="hero-sub receipt-print">
        <div className="wrap">
          <div className="breadcrumb">
            <Link href="/">Home</Link>
            <span> / </span>
            <span>Verify</span>
          </div>
          <h1>Verify a transaction</h1>
        </div>
      </div>
      <div className="wrap page-block">
        <TxCheckView />
        <h2 style={{ paddingTop: 36 }}>Offline receipt check</h2>
        <BundleUploadView />
      </div>
    </>
  );
}
