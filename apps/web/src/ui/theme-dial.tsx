"use client";

/* The site's theme switcher: DaylightDial bound to <html data-theme> and localStorage "orb-theme". */

import dynamic from "next/dynamic";
import { useEffect, useRef, useState } from "react";
import type { DaylightDialValue } from "../../components/ui/daylight-dial";

const SIZE = 56;

// Canvas knob, loaded after hydration to keep it out of the initial bundle.
const DaylightDial = dynamic(() => import("../../components/ui/daylight-dial"), { ssr: false });

function applyTheme(next: DaylightDialValue, from: HTMLElement | null) {
  const root = document.documentElement;
  const resolved = next === "light" ? "light" : "ember";
  if (root.dataset.theme === resolved) return;
  const go = () => {
    root.dataset.theme = resolved;
    try {
      localStorage.setItem("orbitra-hero-light", resolved);
      localStorage.setItem("orb-theme", resolved);
    } catch {
      /* storage unavailable */
    }
    window.dispatchEvent(new CustomEvent("orbitra-theme-change", { detail: resolved }));
  };
  const doc = document as Document & {
    startViewTransition?: (cb: () => void) => { ready: Promise<void> };
  };
  if (!doc.startViewTransition || !from || window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    go();
    return;
  }
  const box = from.getBoundingClientRect();
  const x = box.left + box.width / 2;
  const y = box.top + box.height / 2;
  const r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  doc
    .startViewTransition(go)
    .ready.then(() => {
      root.animate(
        { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${r}px at ${x}px ${y}px)`] },
        {
          duration: 700,
          easing: "cubic-bezier(.65,0,.25,1)",
          pseudoElement: "::view-transition-new(root)",
        } as KeyframeAnimationOptions,
      );
    })
    .catch(() => {});
}

export function ThemeDial() {
  const ref = useRef<HTMLSpanElement | null>(null);
  // Unknown until mounted, so the knob starts on the real theme instead of turning to it.
  const [theme, setTheme] = useState<DaylightDialValue | null>(null);

  useEffect(() => {
    const read = () => setTheme(document.documentElement.dataset.theme === "light" ? "light" : "dark");
    read();
    const mo = new MutationObserver(read);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => mo.disconnect();
  }, []);

  return (
    <span ref={ref} className="theme-dial" data-action="theme" title="Switch color theme" data-lenis-prevent="">
      {theme ? (
        <DaylightDial
          value={theme}
          onChange={(next) => applyTheme(next, ref.current)}
          size={SIZE}
          scene={false}
          label="Light theme"
          // Deeper accents than the defaults by day so the pointer reads on a pale header.
          dayColor={theme === "light" ? "#888892" : undefined}
        />
      ) : null}
    </span>
  );
}
