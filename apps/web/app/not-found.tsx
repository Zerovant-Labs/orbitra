import type { Metadata } from "next";
import Link from "next/link";

export const metadata: Metadata = {
  title: "Page unavailable | Orbitra",
  description: "Check the address or return to Orbitra.",
  robots: {
    index: false,
    follow: false,
  },
};

export default function NotFound() {
  return (
    <div className="orb-container">
      <div className="orb-grid">
        <header className="orb-hero-panel orb-span-full">
          <span className="orb-chip orb-chip-unknown">404 · Page unavailable</span>
          <h1 className="orb-hero-title">Page unavailable</h1>
          <p className="orb-lead">Check the address or return to Orbitra.</p>
          <div className="orb-row-wrap">
            <Link href="/" className="orb-btn orb-btn-primary">
              Return home
            </Link>
            <Link href="/docs" className="orb-btn orb-btn-secondary">
              Explore documentation
            </Link>
          </div>
        </header>

        <section className="orb-panel orb-col-6" aria-labelledby="notfound-nav-h">
          <h2 id="notfound-nav-h">Navigation</h2>
          <ul className="orb-docs-nav-list">
            <li><Link href="/product" className="orb-docs-nav-link">Product overview</Link></li>
            <li><Link href="/integrations" className="orb-docs-nav-link">Supported routes</Link></li>
            <li><Link href="/developers" className="orb-docs-nav-link">Developers</Link></li>
            <li><Link href="/status" className="orb-docs-nav-link">Service status</Link></li>
          </ul>
        </section>

        <section className="orb-panel orb-col-6" aria-labelledby="notfound-help-h">
          <h2 id="notfound-help-h">Help</h2>
          <p>
            The requested route does not exist in this public release or has not been published yet.
          </p>
          <p className="orb-muted">
            Private treasury workspace routes live under /app and require wallet sign-in in testnet mode.
          </p>
        </section>
      </div>
    </div>
  );
}
