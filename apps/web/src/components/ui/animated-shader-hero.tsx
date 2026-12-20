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

function useSmokeAndEmbers(light: HeroLight) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx =
      canvas.getContext("2d", { alpha: false }) ??
      canvas.getContext("2d");
    if (!ctx) return;
    const theme = THEMES[light];

    const reducedMotion =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;

    let sprites: HTMLCanvasElement[] = [];
    const buildSprites = (src: HTMLImageElement | HTMLCanvasElement) => {
      sprites = theme.smoke.map((hex, i) =>
        makeTintedSprite(src, hex, (i === 2 || i === 3 ? 0.9 : 1.0) * theme.smokeAlpha),
      );
    };
    buildSprites(buildFallbackPuffCanvas());

    let mounted = true;
    const puffImg = new Image();
    puffImg.onload = () => {
      if (mounted && puffImg.naturalWidth > 0 && puffImg.naturalHeight > 0) {
        buildSprites(puffImg);
      }
    };
    puffImg.src = "/textures/smoke-puff.png";

    let W = 1440;
    let H = 900;
    let pointerX = 0.5;
    let pointerY = 0.5;

    const clouds = Array.from({ length: 64 }, (_, idx) => {
      const layer = idx % 4;
      return {
        spriteIdx: layer,
        xFrac: (idx % 14) / 12.5 + (Math.random() - 0.5) * 0.14,
        yFrac: 0.1 + Math.random() * 1.1,
        size: layer === 0 ? 560 + Math.random() * 260 : 380 + Math.random() * 260,
        rot: Math.random() * Math.PI * 2,
        rotSpeed: (Math.random() - 0.5) * 0.12,
        riseSpeed: (16 + Math.random() * 22) * (layer === 0 ? 0.65 : 1.0),
        driftX: 8 + Math.random() * 14,
        alpha: layer === 0 ? 0.3 + Math.random() * 0.14 : 0.34 + Math.random() * 0.2,
        depth: 0.35 + layer * 0.24,
        phase: Math.random() * Math.PI * 2,
      };
    });

    const embers: Ember[] = [];
    const EMBER_COUNT = 120;

    const respawn = (e: Ember, initial: boolean) => {
      // Start below or left of the canvas so every ember crosses the frame on a 45 degree path.
      if (Math.random() < 0.7) {
        e.x = Math.random() * W * 1.0 - W * 0.05;
        e.y = H + 12 + Math.random() * 40;
      } else {
        e.x = -14 - Math.random() * 30;
        e.y = H * (0.25 + Math.random() * 0.85);
      }
      e.speed = 95 + Math.random() * 150;
      e.size = 1.6 + Math.random() * 2.6;
      e.tail = 22 + Math.random() * 40;
      e.life = 5 + Math.random() * 5;
      e.age = initial ? Math.random() * e.life : 0;
      if (initial) {
        // place initial embers along their own diagonal so the first frame is already populated
        const dist = e.speed * e.age;
        e.x += COS45 * dist;
        e.y -= SIN45 * dist;
      }
      e.phase = Math.random() * Math.PI * 2;
      e.tone = Math.floor(Math.random() * theme.embers.length);
    };

    for (let i = 0; i < EMBER_COUNT; i++) {
      const e = {} as Ember;
      respawn(e, true);
      embers.push(e);
    }

    const syncSize = () => {
      const rect = canvas.getBoundingClientRect();
      const cw = Math.max(1, rect.width || canvas.clientWidth || window.innerWidth || 1);
      const ch = Math.max(1, rect.height || canvas.clientHeight || window.innerHeight || 1);
      const dpr = Math.min(1.5, Math.max(1, window.devicePixelRatio || 1));
      const pw = Math.max(1, Math.round(cw * dpr));
      const ph = Math.max(1, Math.round(ch * dpr));
      W = cw;
      H = ch;
      if (canvas.width !== pw) {
        canvas.width = pw;
      }
      if (canvas.height !== ph) {
        canvas.height = ph;
      }
    };

    const onPointerMove = (e: PointerEvent) => {
      const rect = canvas.getBoundingClientRect();
      pointerX = (e.clientX - rect.left) / Math.max(1, rect.width);
      pointerY = (e.clientY - rect.top) / Math.max(1, rect.height);
    };

    let lastTs = performance.now();
    const onVisibilityChange = () => {
      if (!document.hidden) {
        lastTs = performance.now();
      }
    };

    syncSize();
    for (const e of embers) respawn(e, true);
    window.addEventListener("resize", syncSize);
    document.addEventListener("visibilitychange", onVisibilityChange);
    canvas.addEventListener("pointermove", onPointerMove, { passive: true });
    const resizeObserver =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(syncSize) : null;
    if (resizeObserver) {
      resizeObserver.observe(canvas.parentElement ?? canvas);
    }

    let simTime = 1.8;
    let rafId = 0;

    const renderFrame = (now: number) => {
      try {
        syncSize();
        const rawDt = (now - lastTs) / 1000;
        const dt =
          reducedMotion || !Number.isFinite(rawDt) ? 0 : Math.max(0, Math.min(0.05, rawDt));
        lastTs = now;
        simTime += dt;

        // Clear and paint the entire physical backing store under identity transform
        // so browser zoom, DPI shifts, or container resizes never leave un-cleared edge gutters.
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.globalAlpha = 1;
        ctx.globalCompositeOperation = "source-over";
        ctx.fillStyle = theme.base;
        ctx.fillRect(0, 0, canvas.width, canvas.height);

        const scaleX = canvas.width / Math.max(1, W);
        const scaleY = canvas.height / Math.max(1, H);
        ctx.setTransform(scaleX, 0, 0, scaleY, 0, 0);

        const gradRadius = Math.max(1, W * 0.8);
        const bgGrad = ctx.createRadialGradient(
          W * (theme.isLight ? 0.72 : 0.68),
          H * (theme.isLight ? 0.86 : 0.9),
          20,
          W * 0.62,
          H * 0.62,
          gradRadius,
        );
        bgGrad.addColorStop(0, theme.glowInner);
        bgGrad.addColorStop(0.45, theme.glowMid);
        bgGrad.addColorStop(0.85, theme.glowOuter);
        bgGrad.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = bgGrad;
        ctx.fillRect(0, 0, W, H);

        const px = (pointerX - 0.5) * 32;
        const py = (pointerY - 0.5) * 20;

        for (const c of clouds) {
          if (!reducedMotion) {
            c.yFrac -= (c.riseSpeed * dt) / Math.max(400, H);
            c.xFrac += (c.driftX * dt) / Math.max(600, W);
            c.rot += c.rotSpeed * dt;
            if (c.yFrac < -0.35) {
              c.yFrac = 1.18 + Math.random() * 0.15;
              c.xFrac = Math.random() * 1.1 - 0.08;
            }
            if (c.xFrac > 1.25) c.xFrac = -0.25;
          }
          const cx = c.xFrac * W + px * c.depth + Math.sin(simTime * 0.45 + c.phase) * 18;
          const cy = c.yFrac * H + py * c.depth;
          const edgeFade =
            Math.min(1, Math.max(0.1, (1.22 - c.yFrac) * 1.3)) *
            Math.min(1, Math.max(0.1, (c.yFrac + 0.3) * 1.4));
          const horiz = c.xFrac < 0.34 ? 0.55 : 1.08;
          const a = Math.min(0.7, c.alpha * edgeFade * horiz);
          if (a <= 0.01) continue;
          const sprite = sprites[c.spriteIdx] ?? sprites[0];
          if (!sprite || sprite.width <= 0 || sprite.height <= 0) continue;
          ctx.save();
          try {
            ctx.globalAlpha = a;
            ctx.translate(cx, cy);
            ctx.rotate(c.rot);
            ctx.drawImage(sprite, -c.size * 0.5, -c.size * 0.5, c.size, c.size);
          } finally {
            ctx.restore();
          }
        }

        // Embers / sunlit comet-stars fly up and to the right at 45 degrees (+x, -y).
        ctx.save();
        try {
          ctx.globalCompositeOperation = theme.isLight ? "source-over" : "lighter";
          ctx.lineCap = "round";
          for (let ei = 0; ei < embers.length; ei += 1) {
            const e = embers[ei];
            if (!reducedMotion) {
              e.age += dt;
              if (e.age >= e.life || e.y < -40 || e.x > W + 40) {
                respawn(e, false);
              }
              const flutter = Math.sin(simTime * 3 + e.phase) * 10;
              e.x += (COS45 * e.speed + flutter * 0.25) * dt;
              e.y -= (SIN45 * e.speed - flutter * 0.25) * dt;
            }
            const t = e.age / Math.max(0.001, e.life);
            const envelope = Math.min(1, t * 6) * Math.min(1, (1 - t) * 3.2);
            const twinkle = 0.75 + 0.25 * Math.sin(simTime * 6 + e.phase);
            const textSafe = e.x < W * 0.34 ? (theme.isLight ? 0.38 : 0.55) : 1.0;
            const alpha = Math.max(0, envelope * twinkle * textSafe);
            if (alpha <= 0.02 || !Number.isFinite(e.x) || !Number.isFinite(e.y)) continue;

            const tone = theme.embers[e.tone] ?? theme.embers[0];
            const tailLen = theme.isLight ? e.tail * 2.15 : e.tail;
            const tx = e.x - COS45 * tailLen;
            const ty = e.y + SIN45 * tailLen;

            if (theme.isLight) {
              // Layer 1: subtle warm amber under-streak so golden tails pop naturally over cream
              const outerTrail = ctx.createLinearGradient(tx, ty, e.x, e.y);
              outerTrail.addColorStop(0, "rgba(224, 134, 68, 0)");
              outerTrail.addColorStop(0.55, "rgba(232, 146, 76, 0.28)");
              outerTrail.addColorStop(0.88, "rgba(244, 174, 96, 0.58)");
              outerTrail.addColorStop(1, "rgba(255, 224, 168, 0.85)");
              ctx.globalAlpha = alpha * 0.82;
              ctx.strokeStyle = outerTrail;
              ctx.lineWidth = Math.max(1.2, e.size * 0.95);
              ctx.beginPath();
              ctx.moveTo(tx, ty);
              ctx.lineTo(e.x, e.y);
              ctx.stroke();

              // Razor-thin luminous inner filament
              const coreTrail = ctx.createLinearGradient(
                e.x - COS45 * tailLen * 0.65,
                e.y + SIN45 * tailLen * 0.65,
                e.x,
                e.y,
              );
              coreTrail.addColorStop(0, "rgba(255, 240, 204, 0)");
              coreTrail.addColorStop(0.75, "rgba(255, 232, 180, 0.72)");
              coreTrail.addColorStop(1, "rgba(255, 255, 255, 0.96)");
              ctx.globalAlpha = alpha * 0.9;
              ctx.strokeStyle = coreTrail;
              ctx.lineWidth = Math.max(0.75, e.size * 0.36);
              ctx.beginPath();
              ctx.moveTo(e.x - COS45 * tailLen * 0.65, e.y + SIN45 * tailLen * 0.65);
              ctx.lineTo(e.x, e.y);
              ctx.stroke();

              // Layer 2: sunlit apricot-gold atmospheric halo
              const haloR = Math.max(3, e.size * 5.2);
              const halo = ctx.createRadialGradient(e.x, e.y, 0, e.x, e.y, haloR);
              halo.addColorStop(0, "rgba(255, 255, 255, 0.95)");
              halo.addColorStop(0.18, "rgba(255, 224, 152, 0.78)");
              halo.addColorStop(0.45, tone.glow);
              halo.addColorStop(1, "rgba(255, 198, 128, 0)");
              ctx.globalAlpha = alpha * 0.92;
              ctx.fillStyle = halo;
              ctx.beginPath();
              ctx.arc(e.x, e.y, haloR, 0, Math.PI * 2);
              ctx.fill();

              // Layer 3: pinpoint bright white-gold star core + delicate 4-point diffraction glint
              const coreR = Math.max(1.0, e.size * 0.56);
              ctx.globalAlpha = Math.min(1, alpha * 1.15);
              ctx.fillStyle = "#ffffff";
              ctx.beginPath();
              ctx.arc(e.x, e.y, coreR, 0, Math.PI * 2);
              ctx.fill();

              if (ei % 6 === 0 && alpha > 0.35) {
                const glint = Math.max(4, e.size * 3.8);
                ctx.globalAlpha = alpha * 0.68;
                ctx.strokeStyle = "#d97d32";
                ctx.lineWidth = 0.8;
                ctx.beginPath();
                ctx.moveTo(e.x - glint, e.y);
                ctx.lineTo(e.x + glint, e.y);
                ctx.moveTo(e.x, e.y - glint);
                ctx.lineTo(e.x, e.y + glint);
                ctx.stroke();
              }
            } else {
              const trail = ctx.createLinearGradient(tx, ty, e.x, e.y);
              trail.addColorStop(0, tone.trail);
              trail.addColorStop(0.7, tone.glow);
              trail.addColorStop(1, tone.core);
              ctx.globalAlpha = alpha * 0.85;
              ctx.strokeStyle = trail;
              ctx.lineWidth = Math.max(1.2, e.size * 0.7);
              ctx.beginPath();
              ctx.moveTo(tx, ty);
              ctx.lineTo(e.x, e.y);
              ctx.stroke();

              const haloR = Math.max(1, e.size * 3.6);
              const halo = ctx.createRadialGradient(e.x, e.y, 0, e.x, e.y, haloR);
              halo.addColorStop(0, tone.core);
              halo.addColorStop(0.35, tone.glow);
              halo.addColorStop(1, "rgba(0,0,0,0)");
              ctx.globalAlpha = alpha;
              ctx.fillStyle = halo;
              ctx.beginPath();
              ctx.arc(e.x, e.y, haloR, 0, Math.PI * 2);
              ctx.fill();
            }
          }
        } finally {
          ctx.restore();
        }
      } finally {
        if (!reducedMotion && mounted) {
          rafId = requestAnimationFrame(renderFrame);
        }
      }
    };

    rafId = requestAnimationFrame(renderFrame);

    return () => {
      mounted = false;
      cancelAnimationFrame(rafId);
      resizeObserver?.disconnect();
      window.removeEventListener("resize", syncSize);
      document.removeEventListener("visibilitychange", onVisibilityChange);
      canvas.removeEventListener("pointermove", onPointerMove);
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
