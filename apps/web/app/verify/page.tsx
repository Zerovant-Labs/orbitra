import type { Metadata } from "next";
import Link from "next/link";
import { BundleUploadView } from "../../src/ui/verify/upload";

export const metadata: Metadata = {
  title: "Offline receipt check | Orbitra",
  description: "Check the integrity of a sanitized receipt bundle in your browser.",
};

export default function VerifyUploadPage() {
  return (
    <>
      <div className="hero-sub receipt-print">
        <div className="wrap">
          <div className="breadcrumb">
            <Link href="/">Home</Link>
            <span> / </span>
            <span>Receipt check</span>
          </div>
          <h1>Offline receipt check</h1>
        </div>
      </div>
      <div className="wrap page-block">
        <BundleUploadView />
      </div>
    </>
  );
}
