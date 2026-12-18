"use client";

import Link from "next/link";
import { OrbitraMark, OrbitraWordmark } from "../src/components/brand";

export function OrbitraLogoMark({ standalone = false }: { standalone?: boolean }) {
  return (
    <OrbitraMark
      className="orb-brand-mark"
      height={30}
      title={standalone ? "Orbitra" : undefined}
    />
  );
}

export function OrbitraLogoWordmark({ standalone = false }: { standalone?: boolean }) {
  return (
    <OrbitraWordmark
      className="orb-brand-word"
      height={13}
      title={standalone ? "Orbitra" : undefined}
    />
  );
}

export default function GlobalError({
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  return (
    <div className="orb-container">
      <section className="orb-panel" aria-labelledby="global-error-heading">
        <span className="orb-chip orb-chip-error">Error boundary</span>
        <h1 id="global-error-heading">We could not load these records.</h1>
        <p className="orb-lead">
          We could not load these records. Try again or return to the Orbitra home page.
        </p>
        <div className="orb-row-wrap">
          <button type="button" className="orb-btn orb-btn-primary" onClick={reset}>
            Try again
          </button>
          <Link href="/" className="orb-btn orb-btn-secondary">
            Return home
          </Link>
        </div>
      </section>
    </div>
  );
}
