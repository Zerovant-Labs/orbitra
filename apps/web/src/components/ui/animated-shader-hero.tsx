"use client";

import Link from "next/link";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { OrbitraMark } from "../brand";

export type HeroLight = "ember" | "light";

export interface ShaderHeroVerdict {
  label: string;
  amount: string;
  verdict: string;
  state: "ok" | "no" | "warn";
}

export interface AnimatedShaderHeroProps {
  eyebrow?: string;
  headline?: string;
  subtitle?: string;
  operationalNote?: string;
  primaryCta?: { label: string; href: string };
  secondaryCta?: { label: string; href: string };
  verdicts?: readonly ShaderHeroVerdict[];
  modeBadge?: string;
  proofBadge?: string;
  rightSlot?: ReactNode;
  className?: string;
}

const DEFAULT_VERDICTS: readonly ShaderHeroVerdict[] = [
  { label: "CCTP 27->0 / ReferenceDeposit", amount: "1.000000 USDC", verdict: "Fixture settled", state: "ok" },
  { label: "OrbitraVault / 24h beneficiary escrow", amount: "1.990000 USDC", verdict: "Recoverable", state: "warn" },
  { label: "Soroban cap check before signing", amount: "7th-digit dust", verdict: "Rejected", state: "no" },
];

const COS45 = Math.SQRT1_2;
const SIN45 = Math.SQRT1_2;
const STORAGE_KEY = "orbitra-hero-light";

interface LightTheme {
  base: string;
  glowInner: string;
  glowMid: string;
  glowOuter: string;
  smoke: string[];
  smokeAlpha: number;
  embers: { core: string; glow: string; trail: string }[];
  isLight: boolean;
}

const THEMES: Record<HeroLight, LightTheme> = {
  ember: {
    base: "#0d0708",
    glowInner: "rgba(196, 52, 24, 0.34)",
    glowMid: "rgba(120, 22, 12, 0.16)",
    glowOuter: "rgba(120, 22, 12, 0.04)",
    smoke: ["#8c7a76", "#b79d93", "#b8472a", "#7e2a1f"],
    smokeAlpha: 1.0,
    embers: [
      { core: "#fff1d0", glow: "rgba(255, 170, 70, 0.8)", trail: "rgba(255, 90, 30, 0)" },
      { core: "#ffb347", glow: "rgba(255, 120, 40, 0.8)", trail: "rgba(255, 90, 30, 0)" },
      { core: "#ff5a2a", glow: "rgba(230, 50, 20, 0.8)", trail: "rgba(230, 50, 20, 0)" },
    ],
    isLight: false,
  },
  light: {
    base: "#f6f4ef",
    glowInner: "rgba(255, 202, 150, 0.42)",
    glowMid: "rgba(247, 214, 182, 0.22)",
    glowOuter: "rgba(246, 244, 239, 0)",
    smoke: ["#fffaf2", "#fce7d2", "#f4d5c0", "#e6ecf7"],
    smokeAlpha: 0.26,
    embers: [
      { core: "#ffffff", glow: "rgba(255, 186, 112, 0.52)", trail: "rgba(240, 164, 94, 0)" },
      { core: "#fff7e2", glow: "rgba(242, 154, 78, 0.48)", trail: "rgba(224, 128, 60, 0)" },
      { core: "#fff2d4", glow: "rgba(228, 126, 72, 0.44)", trail: "rgba(196, 108, 68, 0)" },
    ],
    isLight: true,
  },
};

function buildFallbackPuffCanvas(): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 256;
  const g = c.getContext("2d");
  if (!g) return c;
  const blobs: Array<[number, number, number, number]> = [
    [128, 128, 96, 0.34],
    [104, 112, 74, 0.28],
    [154, 118, 70, 0.26],
    [122, 152, 68, 0.24],
    [142, 92, 58, 0.22],
  ];
  for (const [bx, by, br, ba] of blobs) {
    const rg = g.createRadialGradient(bx, by, 4, bx, by, br);
    rg.addColorStop(0, `rgba(255,255,255,${ba})`);
    rg.addColorStop(0.55, `rgba(230,224,212,${ba * 0.48})`);
    rg.addColorStop(1, "rgba(255,255,255,0)");
    g.fillStyle = rg;
    g.beginPath();
    g.arc(bx, by, br, 0, Math.PI * 2);
    g.fill();
  }
  return c;
}

function makeTintedSprite(
  source: HTMLImageElement | HTMLCanvasElement,
  hexColor: string,
  alphaBoost = 1.0,
): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 256;
  const g = c.getContext("2d");
  if (!g) return c;
  g.globalAlpha = alphaBoost;
  g.drawImage(source, 0, 0, 256, 256);
  g.globalCompositeOperation = "source-in";
  g.fillStyle = hexColor;
  g.fillRect(0, 0, 256, 256);
  return c;
}

interface Ember {
  x: number;
  y: number;
  speed: number;
  size: number;
  tail: number;
  life: number;
  age: number;
  phase: number;
  tone: number;
}

function makeStarSprite(core: string, glow: string, isLight: boolean): HTMLCanvasElement {
  const S = 64;
  const c = document.createElement("canvas");
  c.width = S;
  c.height = S;
  const g = c.getContext("2d");
  if (!g) return c;
  const mid = S / 2;
  const rg = g.createRadialGradient(mid, mid, 0, mid, mid, mid);
  if (isLight) {
    rg.addColorStop(0, "rgba(255,255,255,0.98)");
    rg.addColorStop(0.16, "rgba(255,224,152,0.82)");
    rg.addColorStop(0.42, glow);
    rg.addColorStop(1, "rgba(255,198,128,0)");
  } else {
    rg.addColorStop(0, core);
    rg.addColorStop(0.28, glow);
    rg.addColorStop(1, "rgba(0,0,0,0)");
  }
  g.fillStyle = rg;
  g.beginPath();
  g.arc(mid, mid, mid, 0, Math.PI * 2);
  g.fill();
  if (isLight) {
    g.strokeStyle = "rgba(217,125,50,0.45)";
    g.lineWidth = 1;
    g.beginPath();
    g.moveTo(mid - 16, mid);
    g.lineTo(mid + 16, mid);
    g.moveTo(mid, mid - 16);
    g.lineTo(mid, mid + 16);
    g.stroke();
  }
  return c;
}

function makeDotSprite(core: string, glow: string, isLight: boolean): HTMLCanvasElement {
  const S = 32;
  const c = document.createElement("canvas");
  c.width = S;
  c.height = S;
  const g = c.getContext("2d");
  if (!g) return c;
  const mid = S / 2;
  const rg = g.createRadialGradient(mid, mid, 0, mid, mid, mid);
  if (isLight) {
    rg.addColorStop(0, "#ffffff");
    rg.addColorStop(0.26, "rgba(255,220,148,0.85)");
    rg.addColorStop(0.6, "rgba(240,164,94,0.22)");
    rg.addColorStop(1, "rgba(0,0,0,0)");
  } else {
    rg.addColorStop(0, core);
    rg.addColorStop(0.32, glow);
    rg.addColorStop(1, "rgba(0,0,0,0)");
  }
  g.fillStyle = rg;
  g.beginPath();
  g.arc(mid, mid, mid, 0, Math.PI * 2);
  g.fill();
  return c;
}

function useSmokeAndEmbers(light: HeroLight) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d", { alpha: false });
    if (!ctx) return;
    const theme = THEMES[light];

    const reducedMotion =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;

    const starSprites = theme.embers.map((tone) =>
      makeStarSprite(tone.core, tone.glow, theme.isLight),
    );
    const dotSprites = theme.embers.map((tone) =>
      makeDotSprite(tone.core, tone.glow, theme.isLight),
    );

    const bgCanvas = document.createElement("canvas");
    let W = 1440;
    let H = 900;

    const rebuildBackdrop = () => {
      bgCanvas.width = Math.max(1, W);
      bgCanvas.height = Math.max(1, H);
      const bg = bgCanvas.getContext("2d");
      if (!bg) return;
      bg.fillStyle = theme.base;
      bg.fillRect(0, 0, W, H);
      const r = Math.max(1, W * 0.85);
      const g = bg.createRadialGradient(
        W * (theme.isLight ? 0.72 : 0.68),
        H * (theme.isLight ? 0.86 : 0.9),
        20,
        W * 0.62,
        H * 0.62,
        r,
      );
      g.addColorStop(0, theme.glowInner);
      g.addColorStop(0.45, theme.glowMid);
      g.addColorStop(0.85, theme.glowOuter);
      g.addColorStop(1, "rgba(0,0,0,0)");
      bg.fillStyle = g;
      bg.fillRect(0, 0, W, H);

      if (!theme.isLight) {
        const g2 = bg.createRadialGradient(W * 0.22, H * 0.18, 10, W * 0.22, H * 0.18, W * 0.55);
        g2.addColorStop(0, "rgba(180, 70, 42, 0.2)");
        g2.addColorStop(1, "rgba(0,0,0,0)");
        bg.fillStyle = g2;
        bg.fillRect(0, 0, W, H);
      }
    };

    const embers: Ember[] = [];
    const EMBER_COUNT = 42;

    const respawn = (e: Ember, initial: boolean) => {
      const fromBottom = Math.random() < 0.72;
      if (fromBottom) {
        e.x = Math.random() * W * 1.05 - W * 0.1;
        e.y = H + 20 + Math.random() * 80;
      } else {
        e.x = -20 - Math.random() * 60;
        e.y = Math.random() * H * 0.95 + H * 0.1;
      }
      e.speed = 46 + Math.random() * 76;
      e.size = 1.6 + Math.random() * 2.4;
      e.life = 5.5 + Math.random() * 7.5;
      e.age = initial ? Math.random() * e.life : 0;
      if (initial) {
        const travel = e.speed * e.age;
        e.x += COS45 * travel;
        e.y -= SIN45 * travel;
      }
      e.tone = Math.floor(Math.random() * theme.embers.length);
      e.phase = Math.random() * Math.PI * 2;
      e.tail = theme.isLight ? 42 + Math.random() * 62 : 20 + Math.random() * 34;
    };

    for (let i = 0; i < EMBER_COUNT; i += 1) {
      const e = {} as Ember;
      respawn(e, true);
      embers.push(e);
    }

    const syncSize = () => {
      const host = canvas.parentElement ?? canvas;
      const rect = host.getBoundingClientRect();
      const cssW = Math.max(1, Math.round(rect.width || window.innerWidth));
      const cssH = Math.max(1, Math.round(rect.height || 640));
      if (canvas.width !== cssW || canvas.height !== cssH) {
        W = cssW;
        H = cssH;
        canvas.width = cssW;
        canvas.height = cssH;
        rebuildBackdrop();
      }
    };

    let mounted = true;
    let inView = true;
    let lastTs = performance.now();
    let rafId = 0;

    const schedule = () => {
      if (!reducedMotion && mounted && inView && !document.hidden && rafId === 0) {
        lastTs = performance.now();
        rafId = requestAnimationFrame(renderFrame);
      }
    };

    const renderFrame = (now: number) => {
      rafId = 0;
      try {
        const rawDt = (now - lastTs) / 1000;
        const dt = reducedMotion || !Number.isFinite(rawDt) ? 0 : Math.max(0, Math.min(0.05, rawDt));
        lastTs = now;

        ctx.globalCompositeOperation = "source-over";
        ctx.globalAlpha = 1;
        ctx.drawImage(bgCanvas, 0, 0);

        ctx.globalCompositeOperation = theme.isLight ? "source-over" : "lighter";
        ctx.lineCap = "round";

        for (let ei = 0; ei < embers.length; ei += 1) {
          const e = embers[ei];
          if (!reducedMotion) {
            e.age += dt;
            if (e.age >= e.life || e.y < -50 || e.x > W + 50) {
              respawn(e, false);
            }
            e.x += COS45 * e.speed * dt;
            e.y -= SIN45 * e.speed * dt;
          }
          const t = e.age / Math.max(0.001, e.life);
          const envelope = Math.min(1, t * 6) * Math.min(1, (1 - t) * 3.0);
          const textSafe = e.x < W * 0.34 ? (theme.isLight ? 0.36 : 0.5) : 1.0;
          const alpha = Math.max(0, envelope * textSafe);
          if (alpha <= 0.02 || !Number.isFinite(e.x) || !Number.isFinite(e.y)) continue;

          const tx = e.x - COS45 * e.tail;
          const ty = e.y + SIN45 * e.tail;

          ctx.globalAlpha = alpha * (theme.isLight ? 0.42 : 0.45);
          ctx.strokeStyle = theme.isLight ? "#e89a56" : "#ff8a4c";
          ctx.lineWidth = Math.max(1.0, e.size * (theme.isLight ? 0.58 : 0.5));
          ctx.beginPath();
          ctx.moveTo(tx, ty);
          ctx.lineTo(e.x, e.y);
          ctx.stroke();

          if (theme.isLight) {
            ctx.globalAlpha = alpha * 0.65;
            ctx.strokeStyle = "#fff1cf";
            ctx.lineWidth = 0.85;
            ctx.beginPath();
            ctx.moveTo(e.x - COS45 * e.tail * 0.45, e.y + SIN45 * e.tail * 0.45);
            ctx.lineTo(e.x, e.y);
            ctx.stroke();
          }

          const hasGlint = ei % 5 === 0;
          const sprite = hasGlint ? starSprites[e.tone] : dotSprites[e.tone];
          if (sprite) {
            const drawSize = e.size * (hasGlint ? 13 : 9);
            ctx.globalAlpha = alpha;
            ctx.drawImage(sprite, e.x - drawSize * 0.5, e.y - drawSize * 0.5, drawSize, drawSize);
          }
        }
      } finally {
        if (!reducedMotion && mounted && inView && !document.hidden) {
          rafId = requestAnimationFrame(renderFrame);
        }
      }
    };

    syncSize();
    rebuildBackdrop();
    for (const e of embers) respawn(e, true);
    renderFrame(performance.now());

    const onVisibilityChange = () => {
      if (document.hidden) {
        if (rafId !== 0) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
      } else {
        schedule();
      }
    };

    const io =
      typeof IntersectionObserver !== "undefined"
        ? new IntersectionObserver(
            (entries) => {
              inView = entries.some((entry) => entry.isIntersecting);
              if (!inView && rafId !== 0) {
                cancelAnimationFrame(rafId);
                rafId = 0;
              } else if (inView) {
                schedule();
              }
            },
            { threshold: 0.01 },
          )
        : null;
    if (io) io.observe(canvas.parentElement ?? canvas);

    window.addEventListener("resize", syncSize, { passive: true });
    document.addEventListener("visibilitychange", onVisibilityChange);

    return () => {
      mounted = false;
      if (rafId !== 0) cancelAnimationFrame(rafId);
      io?.disconnect();
      window.removeEventListener("resize", syncSize);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, [light]);

  return canvasRef;
}

export function HeroStarfieldCanvas({ className = "orb-hero-starfield" }: { className?: string }) {
  const [light, setLight] = useState<HeroLight>("ember");

  useEffect(() => {
    const read = () => {
      const attr = document.documentElement.getAttribute("data-theme");
      setLight(attr === "light" ? "light" : "ember");
    };
    read();
    const mo = new MutationObserver(read);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    const onThemeChange = (event: Event) => {
      const detail = (event as CustomEvent<string>).detail;
      setLight(detail === "light" ? "light" : "ember");
    };
    window.addEventListener("orbitra-theme-change", onThemeChange);
    return () => {
      mo.disconnect();
      window.removeEventListener("orbitra-theme-change", onThemeChange);
    };
  }, []);

  const canvasRef = useSmokeAndEmbers(light);
  return <canvas ref={canvasRef} className={className} aria-hidden="true" />;
}

export function AnimatedShaderHero({
  eyebrow = "Cross-chain treasury infrastructure",
  headline = "Move capital across chains. Know it settles.",
  subtitle = "Set treasury limits, follow funds across networks and verify the destination action.",
  operationalNote,
  primaryCta = { label: "Launch testnet app", href: "/app" },
  secondaryCta = { label: "Explore the docs", href: "/docs" },
  verdicts = DEFAULT_VERDICTS,
  modeBadge,
  proofBadge = "No published testnet proof yet.",
  rightSlot,
  className = "",
}: AnimatedShaderHeroProps) {
  const [light, setLight] = useState<HeroLight>("ember");
  const canvasRef = useSmokeAndEmbers(light);
  const [index, setIndex] = useState(0);

  useEffect(() => {
    try {
      const saved = window.localStorage.getItem(STORAGE_KEY);
      const next: HeroLight = saved === "light" ? "light" : "ember";
      setLight(next);
      document.documentElement.setAttribute("data-theme", next);
    } catch {
      document.documentElement.setAttribute("data-theme", "ember");
    }

    const onThemeChange = (event: Event) => {
      const detail = (event as CustomEvent<string>).detail;
      const next: HeroLight = detail === "light" ? "light" : "ember";
      setLight(next);
    };
    const onStorage = (event: StorageEvent) => {
      if (event.key !== STORAGE_KEY) return;
      const next: HeroLight = event.newValue === "light" ? "light" : "ember";
      setLight(next);
      document.documentElement.setAttribute("data-theme", next);
    };
    window.addEventListener("orbitra-theme-change", onThemeChange);
    window.addEventListener("storage", onStorage);
    return () => {
      window.removeEventListener("orbitra-theme-change", onThemeChange);
      window.removeEventListener("storage", onStorage);
    };
  }, []);

  const chooseLight = useCallback((next: HeroLight) => {
    setLight(next);
    document.documentElement.setAttribute("data-theme", next);
    try {
      window.localStorage.setItem(STORAGE_KEY, next);
    } catch {
      /* storage unavailable */
    }
    window.dispatchEvent(new CustomEvent("orbitra-theme-change", { detail: next }));
  }, []);

  useEffect(() => {
    if (verdicts.length <= 1) return;
    const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;
    if (reduced) return;
    const id = window.setInterval(() => setIndex((p) => (p + 1) % verdicts.length), 3600);
    return () => window.clearInterval(id);
  }, [verdicts.length]);

  const current = verdicts[index] ?? verdicts[0];

  return (
    <section
      className={`orb-landing ${className}`.trim()}
      data-light={light}
      aria-labelledby="home-hero-heading"
    >
      <canvas ref={canvasRef} className="orb-landing-shader" aria-hidden="true" />
      <div className="orb-landing-scrim" aria-hidden="true" />

      <div className="orb-container orb-landing-bar">
        <div className="orb-light-switch" role="group" aria-label="Hero lighting">
          <button
            type="button"
            aria-pressed={light === "ember"}
            onClick={() => chooseLight("ember")}
          >
            Ember
          </button>
          <button type="button" aria-pressed={light === "light"} onClick={() => chooseLight("light")}>
            Light
          </button>
        </div>
      </div>

      <div className="orb-container orb-landing-grid">
        <div className="orb-landing-copy">
          <div className="orb-landing-eyebrow-row">
            <OrbitraMark className="orb-landing-emblem" height={30} />
            <span className="orb-landing-eyebrow">{eyebrow}</span>
          </div>
          <div className="orb-landing-pills">
            {modeBadge ? <span className="orb-landing-pill">{modeBadge}</span> : null}
            {proofBadge ? <span className="orb-landing-pill orb-landing-pill-muted">{proofBadge}</span> : null}
          </div>

          <h1 id="home-hero-heading">{headline}</h1>
          <p className="orb-lead orb-landing-sub">{subtitle}</p>

          {operationalNote ? (
            <p className="orb-landing-note" role="status">
              {operationalNote}
            </p>
          ) : null}

          <div className="orb-landing-actions">
            <Link href={primaryCta.href} className="orb-landing-cta-primary">
              {primaryCta.label}
            </Link>
            <Link href={secondaryCta.href} className="orb-landing-cta-secondary">
              {secondaryCta.label}
            </Link>
          </div>

          <div className="orb-request" data-state={current.state} role="status" aria-live="polite">
            <span>{current.label}</span>
            <b>{current.amount}</b>
            <em>{current.verdict}</em>
          </div>
        </div>

        {rightSlot ? <div className="orb-landing-topo">{rightSlot}</div> : null}
      </div>
    </section>
  );
}

export default AnimatedShaderHero;
