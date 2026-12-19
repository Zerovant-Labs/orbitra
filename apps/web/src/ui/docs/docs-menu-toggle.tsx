"use client";

import { useState } from "react";
import { Icon } from "../primitives";

/** Mobile "Contents" toggle: opens the single sidebar (#docs-nav) via the reference .open class. */
export function DocsMenuToggle() {
  const [open, setOpen] = useState(false);
  return (
    <button
      type="button"
      className="btn s mobile-only"
      aria-expanded={open}
      aria-controls="docs-nav"
      onClick={() => {
        const next = !open;
        document.getElementById("docs-nav")?.classList.toggle("open", next);
        setOpen(next);
      }}
    >
      <Icon name="menu" /> Contents
    </button>
  );
}
