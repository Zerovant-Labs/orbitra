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
    base: "#0c0b0e",
    glowInner: "rgba(232, 168, 146, 0.11)",
    glowMid: "rgba(182, 138, 168, 0.05)",
    glowOuter: "rgba(12, 11, 14, 0)",
    smoke: ["#524854", "#6e5c68", "#8f6d6c", "#3d3540"],
    smokeAlpha: 0.48,
    embers: [
      { core: "#fff7e6", glow: "rgba(255, 198, 138, 0.82)", trail: "rgba(255, 164, 108, 0)" },
      { core: "#ffe2bd", glow: "rgba(248, 168, 116, 0.76)", trail: "rgba(232, 136, 98, 0)" },
      { core: "#ffd0b8", glow: "rgba(226, 146, 168, 0.68)", trail: "rgba(210, 120, 150, 0)" },
    ],
    isLight: false,
  },
  light: {
    base: "#f2ede4",
    glowInner: "rgba(255, 202, 150, 0.36)",
    glowMid: "rgba(247, 214, 182, 0.18)",
    glowOuter: "rgba(242, 237, 228, 0)",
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

function withRgbaAlpha(color: string, alpha: number): string {
  const m = color.match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)/);
  if (!m) return color;
  return `rgba(${m[1]}, ${m[2]}, ${m[3]}, ${alpha})`;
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
    rg.addColorStop(0, "rgba(255,255,255,1)");
    rg.addColorStop(0.14, "rgba(255,232,172,0.92)");
    rg.addColorStop(0.36, "rgba(235,142,58,0.52)");
    rg.addColorStop(0.68, "rgba(235,142,58,0.14)");
    rg.addColorStop(1, "rgba(235,142,58,0)");
  } else {
    rg.addColorStop(0, core);
    rg.addColorStop(0.22, glow);
    rg.addColorStop(0.55, withRgbaAlpha(glow, 0.22));
    rg.addColorStop(1, "rgba(0,0,0,0)");
  }
  g.fillStyle = rg;
  g.beginPath();
  g.arc(mid, mid, mid, 0, Math.PI * 2);
  g.fill();
  if (isLight) {
    g.strokeStyle = "rgba(210,112,38,0.58)";
    g.lineWidth = 1.1;
    g.beginPath();
    g.moveTo(mid - 18, mid);
    g.lineTo(mid + 18, mid);
    g.moveTo(mid, mid - 18);
    g.lineTo(mid, mid + 18);
    g.stroke();
  }
  return c;
}

function makeDotSprite(core: string, glow: string, isLight: boolean): HTMLCanvasElement {
  const S = 48;
  const c = document.createElement("canvas");
  c.width = S;
  c.height = S;
  const g = c.getContext("2d");
  if (!g) return c;
  const mid = S / 2;
  const rg = g.createRadialGradient(mid, mid, 0, mid, mid, mid);
  if (isLight) {
    rg.addColorStop(0, "#ffffff");
    rg.addColorStop(0.18, "rgba(255,222,148,0.92)");
    rg.addColorStop(0.45, "rgba(228,130,52,0.42)");
    rg.addColorStop(1, "rgba(228,130,52,0)");
  } else {
    rg.addColorStop(0, core);
    rg.addColorStop(0.28, glow);
    rg.addColorStop(0.65, withRgbaAlpha(glow, 0.18));
    rg.addColorStop(1, "rgba(0,0,0,0)");
  }
  g.fillStyle = rg;
  g.beginPath();
  g.arc(mid, mid, mid, 0, Math.PI * 2);
  g.fill();
  return c;
}

// Pre-rendered diagonal tapered comet tail pointing bottom-left -> top-right (head at top-right).
function makeTailSprite(core: string, glow: string, isLight: boolean): HTMLCanvasElement {
  const S = 64;
  const c = document.createElement("canvas");
  c.width = S;
  c.height = S;
  const g = c.getContext("2d");
  if (!g) return c;
  const grad = g.createLinearGradient(4, S - 4, S - 4, 4);
  if (isLight) {
    grad.addColorStop(0, "rgba(228,130,52,0)");
    grad.addColorStop(0.45, "rgba(232,138,58,0.28)");
    grad.addColorStop(0.84, "rgba(242,164,82,0.68)");
    grad.addColorStop(1, "rgba(255,248,224,0.95)");
  } else {
    grad.addColorStop(0, "rgba(255,90,30,0)");
    grad.addColorStop(0.42, withRgbaAlpha(glow, 0.26));
    grad.addColorStop(0.82, glow);
    grad.addColorStop(1, core);
  }
  g.strokeStyle = grad;
  g.lineCap = "round";
  g.lineWidth = isLight ? 3.2 : 3.0;
  g.beginPath();
  g.moveTo(4, S - 4);
  g.lineTo(S - 4, 4);
  g.stroke();
  return c;
}

function makeHazeSprite(hex: string, alpha: number): HTMLCanvasElement {
  const S = 192;
  const c = document.createElement("canvas");
  c.width = S;
  c.height = S;
  const g = c.getContext("2d");
  if (!g) return c;
  const mid = S / 2;
  const rg = g.createRadialGradient(mid, mid, 6, mid, mid, mid);
  rg.addColorStop(0, hex);
  rg.addColorStop(0.55, hex);
  rg.addColorStop(1, "rgba(0,0,0,0)");
  g.globalAlpha = alpha;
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
    const ctx = canvas.getContext("2d", { alpha: true });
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
    const tailSprites = theme.embers.map((tone) =>
      makeTailSprite(tone.core, tone.glow, theme.isLight),
    );
    const hazeSprites = theme.isLight
      ? [
          makeHazeSprite("#f8dec4", 0.24),
          makeHazeSprite("#f5cfb2", 0.18),
          makeHazeSprite("#e6ecf7", 0.16),
        ]
      : [
          makeHazeSprite("#e6b3a3", 0.055),
          makeHazeSprite("#b89ec4", 0.045),
          makeHazeSprite("#7d6c7a", 0.05),
        ];

    const bgCanvas = document.createElement("canvas");
    let W = 1440;
    let H = 900;

    const rebuildBackdrop = () => {
      bgCanvas.width = Math.max(1, W);
      bgCanvas.height = Math.max(1, H);
      const bg = bgCanvas.getContext("2d");
      if (!bg) return;
      if (theme.isLight) {
        bg.fillStyle = theme.base;
        bg.fillRect(0, 0, W, H);
      } else {
        bg.clearRect(0, 0, W, H);
      }
      const r = Math.max(1, W * 0.85);
      const g = bg.createRadialGradient(
        W * (theme.isLight ? 0.7 : 0.68),
        H * (theme.isLight ? 0.84 : 0.9),
        20,
        W * 0.6,
        H * 0.62,
        r,
      );
      g.addColorStop(0, theme.glowInner);
      g.addColorStop(0.45, theme.glowMid);
      g.addColorStop(0.85, theme.glowOuter);
      g.addColorStop(1, "rgba(0,0,0,0)");
      bg.fillStyle = g;
      bg.fillRect(0, 0, W, H);

      if (theme.isLight) {
        const g2 = bg.createRadialGradient(W * 0.26, H * 0.2, 20, W * 0.26, H * 0.2, W * 0.55);
        g2.addColorStop(0, "rgba(255, 228, 198, 0.34)");
        g2.addColorStop(1, "rgba(246, 244, 239, 0)");
        bg.fillStyle = g2;
        bg.fillRect(0, 0, W, H);
      } else {
        const g2 = bg.createRadialGradient(W * 0.24, H * 0.26, 20, W * 0.24, H * 0.26, W * 0.74);
        g2.addColorStop(0, "rgba(224, 166, 148, 0.06)");
        g2.addColorStop(0.55, "rgba(170, 142, 190, 0.03)");
        g2.addColorStop(1, "rgba(0,0,0,0)");
        bg.fillStyle = g2;
        bg.fillRect(0, 0, W, H);
      }
    };

    // Only 6 soft low-res drifting haze clouds for atmospheric depth (0.15ms/frame total!)
    const hazes = Array.from({ length: 6 }, (_, i) => ({
      spriteIdx: i % hazeSprites.length,
      xFrac: 0.1 + (i * 0.17) % 0.9,
      yFrac: 0.2 + (i * 0.19) % 0.8,
      size: 460 + (i % 3) * 160,
      speed: 8 + (i % 3) * 4,
      phase: i * 1.1,
    }));

    const embers: Ember[] = [];
    const EMBER_COUNT = 120;

    const respawn = (e: Ember, initial: boolean) => {
      const fromBottom = Math.random() < 0.72;
      if (fromBottom) {
        e.x = Math.random() * W * 1.08 - W * 0.12;
        e.y = H + 20 + Math.random() * 80;
      } else {
        e.x = -20 - Math.random() * 60;
        e.y = Math.random() * H * 0.95 + H * 0.1;
      }
      e.speed = 50 + Math.random() * 92;
      e.size = 1.4 + Math.random() * 2.8;
      e.life = 5.0 + Math.random() * 7.0;
      e.age = initial ? Math.random() * e.life : 0;
      if (initial) {
        const travel = e.speed * e.age;
        e.x += COS45 * travel;
        e.y -= SIN45 * travel;
      }
      e.tone = Math.floor(Math.random() * theme.embers.length);
      e.phase = Math.random() * Math.PI * 2;
      e.tail = theme.isLight ? 28 + Math.random() * 44 : 18 + Math.random() * 32;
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
    let simTime = 1.8;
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
        simTime += dt;

        ctx.globalCompositeOperation = "source-over";
        ctx.globalAlpha = 1;
        if (theme.isLight) {
          ctx.fillStyle = theme.base;
          ctx.fillRect(0, 0, canvas.width, canvas.height);
        } else {
          ctx.clearRect(0, 0, canvas.width, canvas.height);
        }
        ctx.drawImage(bgCanvas, 0, 0, canvas.width, canvas.height);

        // Soft ambient atmospheric haze (6 cached sprites)
        for (const h of hazes) {
          if (!reducedMotion) {
            h.yFrac -= (h.speed * dt) / Math.max(400, H);
            if (h.yFrac < -0.35) h.yFrac = 1.25;
          }
          const hx = h.xFrac * W + Math.sin(simTime * 0.35 + h.phase) * 28;
          const hy = h.yFrac * H;
          const hs = hazeSprites[h.spriteIdx];
          if (hs) {
            ctx.drawImage(hs, hx - h.size * 0.5, hy - h.size * 0.5, h.size, h.size);
          }
        }

        // 120 glowing, fluttering, twinkling fireflies using ONLY cached sprites (zero gradient allocs!)
        ctx.globalCompositeOperation = theme.isLight ? "source-over" : "lighter";

        for (let ei = 0; ei < embers.length; ei += 1) {
          const e = embers[ei];
          if (!reducedMotion) {
            e.age += dt;
            if (e.age >= e.life || e.y < -50 || e.x > W + 50) {
              respawn(e, false);
            }
            const flutter = Math.sin(simTime * 3 + e.phase) * 10;
            e.x += (COS45 * e.speed + flutter * 0.25) * dt;
            e.y -= (SIN45 * e.speed - flutter * 0.25) * dt;
          }
          const t = e.age / Math.max(0.001, e.life);
          const envelope = Math.min(1, t * 6) * Math.min(1, (1 - t) * 3.2);
          const twinkle = 0.72 + 0.28 * Math.sin(simTime * 6 + e.phase);
          // Smoothly calm stars behind left hero copy and right open-orbit graph without boxed frosted glass.
          let textSafe = 1.0;
          if (e.x < W * 0.48 && e.y < H * 0.78) {
            textSafe = Math.min(textSafe, theme.isLight ? 0.38 : 0.58);
          } else if (W >= 900 && e.x >= W * 0.48 && e.x <= W * 0.96 && e.y >= H * 0.04 && e.y <= H * 0.78) {
            textSafe = Math.min(textSafe, theme.isLight ? 0.24 : 0.46);
          }
          const alpha = Math.max(0, envelope * twinkle * textSafe);
          if (alpha <= 0.02 || !Number.isFinite(e.x) || !Number.isFinite(e.y)) continue;

          ctx.globalAlpha = alpha * (theme.isLight ? 0.78 : 0.85);
          const tailSprite = tailSprites[e.tone];
          if (tailSprite) {
            const box = e.tail;
            ctx.drawImage(tailSprite, e.x - box * 0.9375, e.y - box * 0.0625, box, box);
          }

          const hasGlint = ei % 5 === 0;
          const sprite = hasGlint ? starSprites[e.tone] : dotSprites[e.tone];
          if (sprite) {
            const drawSize = e.size * (hasGlint ? 12.5 : 9.2);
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

    const ro =
      typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(syncSize)
        : null;
    if (ro) ro.observe(canvas.parentElement ?? canvas);

    window.addEventListener("resize", syncSize, { passive: true });
    document.addEventListener("visibilitychange", onVisibilityChange);

    return () => {
      mounted = false;
      if (rafId !== 0) cancelAnimationFrame(rafId);
      io?.disconnect();
      ro?.disconnect();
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
  proofBadge = "CCTP verified on testnet by CLI, both directions.",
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
