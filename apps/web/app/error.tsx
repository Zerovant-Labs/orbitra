"use client";

import Link from "next/link";
import { Icon } from "../src/ui/home/icon";

export default function GlobalError({
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  return (
    <div className="wrap section">
      <section
        className="card"
        style={{ maxWidth: 650, margin: "45px auto", textAlign: "center", padding: 45 }}
        aria-labelledby="global-error-heading"
      >
        <div className="iconbox large" style={{ margin: "0 auto 22px" }}>
          <Icon name="refresh" size={28} />
        </div>
        <div className="eyebrow">Error boundary</div>
        <h1 id="global-error-heading">We could not load these records.</h1>
        <p style={{ margin: "15px auto 24px" }}>
          We could not load these records. Try again or return to the Tallyrail home page.
        </p>
        <div className="flex wraprow" style={{ justifyContent: "center" }}>
          <button type="button" className="btn primary" onClick={reset}>
            Try again
          </button>
          <Link href="/" className="btn">
            Return home
          </Link>
        </div>
      </section>
    </div>
  );
}
