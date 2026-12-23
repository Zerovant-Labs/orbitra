import type { Metadata } from "next";
import { BundleUploadView } from "../../src/ui/verify/upload";

export const metadata: Metadata = {
  title: "Offline receipt check | Orbitra",
  description: "Check the integrity of a sanitized receipt bundle in your browser.",
};

export default function VerifyUploadPage() {
  return <BundleUploadView />;
}
