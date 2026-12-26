import type { Metadata } from "next";
import Link from "next/link";
import { getOrbitraMode } from "../src/docs";
import { CCTP_VERIFIED_NOTE } from "../src/cctp-proof";
import { Icon } from "../src/ui/home/icon";

export const metadata: Metadata = {
  title: "Page unavailable | Tallyrail",
  description: "Check the address or return to Tallyrail.",
  robots: {
    index: false,
    follow: false,
  },
};

export default function NotFound() {
  return (
    <div className="wrap section">
      <div className="card" style={{ maxWidth: 650, margin: "45px auto", textAlign: "center", padding: 45 }}>
        <div className="iconbox large" style={{ margin: "0 auto 22px" }}>
          <Icon name="spark" size={28} />
        </div>
        <div className="eyebrow">404 {"\u00b7"} Page unavailable</div>
        <h1>Page unavailable</h1>
        <p style={{ margin: "15px auto 24px" }}>Check the address or return to Tallyrail.</p>
        {getOrbitraMode() === "LOCAL" ? <p className="small">{CCTP_VERIFIED_NOTE} This preview runs on sample data.</p> : null}
        <h2 className="nav-label">Navigation</h2>
        <div className="flex wraprow" style={{ justifyContent: "center" }}>
          <Link href="/" className="btn primary">
            Return home
          </Link>
          <Link href="/docs" className="btn">
            Explore documentation
          </Link>
          <Link href="/product" className="btn">
            Product overview
          </Link>
          <Link href="/integrations" className="btn">
            Supported routes
          </Link>
          <Link href="/status" className="btn">
            Service status
          </Link>
        </div>
        <h2 className="nav-label" style={{ marginTop: 28 }}>Help</h2>
        <p className="small">
          The requested route does not exist in this public release or has not been published yet. Private treasury
          workspace routes live under /app and require wallet sign-in in testnet mode.
        </p>
      </div>
    </div>
  );
}
