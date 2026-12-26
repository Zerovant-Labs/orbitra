"use client";
/* eslint-disable @typescript-eslint/no-explicit-any */
/*
 * Tallyrail motion layer - React 19 / Next port of the reference 03-motion-layer.js.
 * GSAP (+ScrollTrigger, SplitText, MotionPath, DrawSVG) choreography, Lenis smooth scroll,
 * Motion springs. Render <MotionLayer /> ONCE from the root layout. It renders only two
 * fixed chrome bars (.scroll-progress, .route-bar) and re-initialises on every pathname change.
 *
 * MARKUP CONTRACT (reference class names; markup must carry them):
 *  Document        main landmark must be `#main-content` (fallback: first <main>). Optional: `#toast.toast`
 *                  (animated when class "show" is added), `<dialog>` (animated when [open] is set).
 *  Chrome          `.pub-header` (gets .is-scrolled), `.pub-header .pub-nav` (entrance, first load only),
 *                  `.pub-links` + `a[aria-current=page]` (hover pill `.nav-hover` is injected),
 *                  `.app-layout` (marks the app: no entrance animation inside it),
 *                  `.sidebar-bottom` receives an injected `.stellar-note`; `.footer`, `.footer-glow`,
 *                  `.footer-wordmark`, `.footer-grid > div`.
 *  Home hero       `.hero-home` containing `.envbar .wrap`, `.hero-copy .eyebrow`, `.hero-title`,
 *                  `.hero-lead`, `.hero-buttons`, `.hero-note`, `#hero-graph`, `.orbits` (`.ring`,
 *                  `.core`, `.sat[data-orbit="<svg path id>"][data-offset]`), `.aurora i`, `.cursor-glow`,
 *                  `.prooftape > div` and `.prooftape .metric` (count-up), `.hero-copy`.
 *  Sub hero        `.hero-sub` with `.breadcrumb`, `.eyebrow`, `h1`, `.wrap > p`, `.hero-buttons`.
 *  Sections        `.section-intro`, `.section-title`, `.section > .wrap.grid > div:first-child`
 *                  (h2 split + `.eyebrow`, `> p`, `> a`, `> .textlink`, sibling `> .btn`).
 *  Batch reveal    `.card,.graph,.alert,.prooftape,.number-card,.flow-steps,.app-content > .stack > *,
 *                  .docs-index-grid > *,.article > *,.doc-pagination > *,.footer-grid > div` (top-level only;
 *                  excluded inside .hero-home/.hero-sub/.docs-nav/.docs-toc/.dialog-body/.app-head).
 *  Micro           `.progress span`, `.timeline .event/.event-dot`, `.status-track` children, `table tbody tr`,
 *                  `.number-card .metric` (count-up; data-count / data-suffix), `.feature-card .iconbox`
 *                  (+ svg path drawSVG), `.checkdot` in tables, `.code-panel pre code` (lines typed in),
 *                  `.page-block .grid.g2 > .stack:first-child > .card` whose text matches /Stage \d/
 *                  (how-it-works path, gets .how-stage/.how-col, `--how` var), `.marquee-track` (in `.marquee`).
 *  Flow (home)     `#home-flow` inside a section, `.path-node[data-action="process-step"][data-value=i]`
 *                  buttons (aria-pressed). Scroll progress CLICKS the matching button, so the React onClick
 *                  must set the step. `.flow-detail`, `.flow-big`, `.flow-progress i.on` animate on re-render.
 *  Graph           `.trace .path-node[data-action="graph-node"][data-value]`: hover/focus clicks it (preview),
 *                  `#hero-graph` children re-render animates (`.graph-detail`, `.path-node.selected`).
 *  Docs            `.docs-layout` with `.docs-nav`, `.docs-main`, `.docs-toc a[data-scroll=<id>]`,
 *                  `.article h2[id],h3[id]`; `[data-scroll]` anywhere smooth-scrolls to that id;
 *                  `#doc-results` re-render animates.
 *  Zones           `.prooftape`, `.cta-band`, `.hero-sub` (cursor spotlight, `.zone-glow` injected).
 *  Cards           `.card,.graph` (--mx/--my pointer vars), `.feature-card,.provider-card,.how-stage` (icon redraw),
 *  Press           `.path-node,.navitem,.workspace-picker,.tab` (--press spring).
 *  Tabs            `.tabs > .tab[aria-pressed=true] | .tab.active` gets an injected `.tab-ind`.
 *  Partial ids     elements with id in PARTIAL_IDS below re-animate when their children change.
 *  Decorate        `.pill` containing "testnet" gets .testnet; `.envbar strong`; `.coin.stellar|.xlm|.sepolia`.
 *  Lenis prevent   `dialog,.docs-nav,.table-scroll,.doc-results,.app-sidebar,pre,textarea,.route-list,[data-lenis-prevent]`.
 * Reduced motion: no GSAP choreography, no Lenis, no Motion springs (same as reference).
 */
import { useEffect, useRef } from "react";
import { usePathname } from "next/navigation";
import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import { SplitText } from "gsap/SplitText";
import { MotionPathPlugin } from "gsap/MotionPathPlugin";
import { DrawSVGPlugin } from "gsap/DrawSVGPlugin";
import Lenis from "lenis";
import { animate as mAnimate, stagger as mStagger } from "motion";

const STELLAR_D = "M12.003 1.716c-1.37 0-2.7.27-3.948.78A10.18 10.18 0 0 0 2.66 7.901a10.136 10.136 0 0 0-.797 3.954c0 .258.01.516.027.775a1.942 1.942 0 0 1-1.055 1.88L0 14.934v1.902l2.463-1.26.072-.032v.005l.77-.39.758-.385.066-.039 14.807-7.56 1.666-.847 3.392-1.732V2.694L17.792 5.86 3.744 13.025l-.104.055-.017-.115a8.286 8.286 0 0 1-.071-1.105c0-2.255.88-4.377 2.474-5.977a8.462 8.462 0 0 1 2.71-1.82 8.513 8.513 0 0 1 3.2-.654h.067a8.41 8.41 0 0 1 4.09 1.055l1.628-.83.126-.066a10.11 10.11 0 0 0-5.845-1.853zM24 7.143 5.047 16.808l-1.666.847L0 19.382v1.902l3.282-1.671 2.91-1.485 14.058-7.153.105-.055.016.115c.05.369.072.743.072 1.11 0 2.255-.88 4.383-2.475 5.978a8.461 8.461 0 0 1-2.71 1.82 8.305 8.305 0 0 1-3.2.654h-.06c-1.441 0-2.86-.369-4.102-1.061l-.066.033-1.683.857c.594.418 1.232.776 1.903 1.062a10.11 10.11 0 0 0 3.947.797 10.09 10.09 0 0 0 7.17-2.975 10.136 10.136 0 0 0 2.969-7.18c0-.259-.005-.523-.027-.781a1.942 1.942 0 0 1 1.055-1.88L24 9.044z";
const ETH_D = "M11.944 17.97L4.58 13.62 11.943 24l7.37-10.38-7.372 4.35h.003zM12.056 0L4.69 12.223l7.365 4.354 7.365-4.35L12.056 0z";
const markSvg = (d: string) => '<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="' + d + '"/></svg>';
const STELLAR_SVG = markSvg(STELLAR_D);
const ETH_SVG = markSvg(ETH_D);
const esc = (s: string) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] as string);

const EASE = "power3.out";
const spring = (o: Record<string, number> = {}) => ({ type: "spring" as const, stiffness: 420, damping: 32, mass: 0.9, ...o });
const OVF = /(auto|scroll|overlay)/;
const PARTIAL_IDS = new Set(["hero-graph", "home-flow", "replay-content", "quote-summary", "transfer-form-error", "policy-result", "policy-form-error", "precision-result", "audit-table", "transfer-table", "doc-results"]);

function innerCanScroll(el: any, dx: number, dy: number) {
  const horiz = Math.abs(dx) > Math.abs(dy);
  for (let n = el instanceof Element ? el : el && el.parentElement; n && n !== document.body && n !== document.documentElement; n = n.parentElement) {
    if (horiz) { if (n.scrollWidth > n.clientWidth + 1 && OVF.test(getComputedStyle(n).overflowX) && (dx < 0 ? n.scrollLeft > 0 : n.scrollLeft + n.clientWidth < n.scrollWidth - 1)) return true; }
    else if (n.scrollHeight > n.clientHeight + 1 && OVF.test(getComputedStyle(n).overflowY) && (dy < 0 ? n.scrollTop > 0 : n.scrollTop + n.clientHeight < n.scrollHeight - 1)) return true;
  }
  return false;
}

const getMain = () => (document.getElementById("main-content") || document.querySelector("main")) as HTMLElement | null;

/* module-level singletons shared by effects (one MotionLayer is mounted) */
const S: { lenis: Lenis | null; marquee: any[]; seenHeader: boolean; lastPath: string | null; first: boolean } =
  { lenis: null, marquee: [], seenHeader: false, lastPath: null, first: true };

export function MotionLayer() {
  const pathname = usePathname();
  const progRef = useRef<HTMLDivElement>(null);
  const barRef = useRef<HTMLDivElement>(null);
  const routeApi = useRef<{ run: (path: string) => void } | null>(null);

  /* ------------------------------ global (mount once) ------------------------------ */
  useEffect(() => {
    const RM = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const ANIM = !RM;
    const G = gsap;
    gsap.registerPlugin(ScrollTrigger, SplitText, MotionPathPlugin, DrawSVGPlugin);
    G.config({ nullTargetWarn: false });
    const ST = ScrollTrigger, MP = MotionPathPlugin;
    const ac = new AbortController();
    const sig = { signal: ac.signal };
    const prog = progRef.current!, bar = barRef.current!;
    let lenis: Lenis | null = null;

    /* Lenis */
    if (!RM) {
      try {
        lenis = new Lenis({
          lerp: 0.18, wheelMultiplier: 1, smoothWheel: true, anchors: false,
          prevent: (n: any) => !!(n && n.closest && n.closest("dialog")),
          virtualScroll: ({ event, deltaX, deltaY }: any) => !(event && event.type === "wheel" && innerCanScroll(event.target, deltaX, deltaY)),
        } as any);
        (window as any).__lenis = lenis;
        lenis.on("scroll", () => ST.update());
        G.ticker.add(tick);
        G.ticker.lagSmoothing(0);
        lenis.on("scroll", ({ velocity }: any) => { S.marquee.forEach((tw) => { if (tw.__hover) return; tw.timeScale(1 + Math.min(Math.abs(velocity) / 8, 3)); }); });
      } catch { lenis = null; }
    }
    function tick(t: number) { lenis && lenis.raf(t * 1000); }
    S.lenis = lenis;

    const onScroll = () => {
      const y = window.scrollY, max = document.documentElement.scrollHeight - innerHeight;
      prog.style.transform = "scaleX(" + (max > 0 ? Math.min(1, y / max) : 0) + ")";
      const h = document.querySelector(".pub-header");
      if (h) h.classList.toggle("is-scrolled", y > 12);
    };
    addEventListener("scroll", onScroll, { passive: true, signal: ac.signal });
    onScroll();

    /* smooth anchor scroll for [data-scroll] */
    addEventListener("click", (e) => {
      const s = (e.target as Element).closest?.("[data-scroll]") as HTMLElement | null;
      if (!s || (e as any).__orbSynthetic) return;
      const t = document.getElementById(s.dataset.scroll!);
      if (!t) return;
      e.preventDefault(); e.stopImmediatePropagation();
      if (lenis) lenis.scrollTo(t, { offset: -104, duration: 0.9 }); else t.scrollIntoView({ behavior: RM ? "auto" : "smooth" });
    }, { capture: true, signal: ac.signal });

    /* pointer effects */
    let pm: PointerEvent | null = null;
    document.addEventListener("pointermove", (e) => {
      if (pm) { pm = e; return; }
      pm = e;
      requestAnimationFrame(() => {
        const ev = pm!; pm = null;
        const c = (ev.target as Element).closest?.(".card,.graph") as HTMLElement | null;
        if (c) { const r = c.getBoundingClientRect(); c.style.setProperty("--mx", ev.clientX - r.left + "px"); c.style.setProperty("--my", ev.clientY - r.top + "px"); }
      });
    }, { passive: true, signal: ac.signal });
    const pressSel = ".path-node,.navitem,.workspace-picker,.tab";
    const press = (el: Element, v: number) => { if (RM) return; mAnimate(el as any, { "--press": v } as any, spring({ stiffness: 700, damping: 28 }) as any); };
    document.addEventListener("pointerdown", (e) => {
      const el = (e.target as Element).closest?.(pressSel) as any;
      if (el && !el.disabled) {
        press(el, 0.965);
        const up = () => { press(el, 1); removeEventListener("pointerup", up); removeEventListener("pointercancel", up); };
        addEventListener("pointerup", up); addEventListener("pointercancel", up);
      }
    }, { passive: true, signal: ac.signal });

    /* graph preview: hovering/focusing a stage selects it (React onClick owns the state) */

    /* tabs */
    const tabMemory = new Map<string, any>();
    const routeKey = () => location.pathname;
    function syncTabs(scope: ParentNode, animate: boolean) {
      scope.querySelectorAll<HTMLElement>(".tabs").forEach((t) => {
        const act = t.querySelector<HTMLElement>(".tab[aria-pressed=true],.tab.active");
        const key = routeKey() + "|" + [...document.querySelectorAll(".tabs")].indexOf(t);
        let ind = t.querySelector<HTMLElement>(".tab-ind");
        if (!act) { ind && ind.remove(); t.classList.remove("has-ind"); return; }
        if (!ind) { ind = document.createElement("span"); ind.className = "tab-ind"; ind.setAttribute("aria-hidden", "true"); t.prepend(ind); }
        t.classList.add("has-ind");
        const box = { x: act.offsetLeft, y: act.offsetTop, w: act.offsetWidth, h: act.offsetHeight };
        const prev = tabMemory.get(key); tabMemory.set(key, box);
        const apply = (b: any) => { ind!.style.transform = "translate(" + b.x + "px," + b.y + "px)"; ind!.style.width = b.w + "px"; ind!.style.height = b.h + "px"; };
        if (animate && prev && !RM && (prev.x !== box.x || prev.y !== box.y || prev.w !== box.w)) {
          apply(prev);
          mAnimate(ind as any, { transform: "translate(" + box.x + "px," + box.y + "px)", width: box.w + "px", height: box.h + "px" } as any, spring({ stiffness: 500, damping: 38 }) as any);
        } else apply(box);
      });
    }
    addEventListener("resize", () => syncTabs(document, false), { passive: true, signal: ac.signal });

    function decorate(scope: ParentNode | null) {
      if (!scope || !(scope as any).querySelectorAll) return;
      scope.querySelectorAll(".pill").forEach((p) => { if (/testnet/i.test(p.textContent || "")) p.classList.add("testnet"); });
      scope.querySelectorAll(".envbar strong").forEach((s) => { if (/testnet/i.test(s.textContent || "")) s.classList.add("testnet-text"); });
      scope.querySelectorAll(".coin.stellar,.coin.xlm").forEach((c) => { if (!c.querySelector("svg")) { c.innerHTML = STELLAR_SVG; c.setAttribute("title", "Stellar"); } });
      scope.querySelectorAll(".coin.sepolia").forEach((c) => { if (!c.querySelector("svg")) { c.innerHTML = ETH_SVG; c.setAttribute("title", "Ethereum Sepolia"); } });
      const sb = scope.querySelector(".sidebar-bottom");
      if (sb && !sb.querySelector(".stellar-note")) sb.insertAdjacentHTML("beforeend", '<a class="stellar-note" href="https://stellar.org" target="_blank" rel="noopener noreferrer">' + STELLAR_SVG + "Stellar Testnet " + ETH_SVG + "Sepolia</a>");
    }

    /* toast + dialog (Motion springs) driven by attribute changes */
    /* React reuses nodes across updates, so a second from() would capture the half-faded value of the
       first as its destination. Reset to the stylesheet state before tweening again. */
    function reFrom(targets: any, vars: any) {
      const list = targets instanceof Element ? [targets] : Array.from(targets as ArrayLike<Element>);
      if (!list.length) return;
      G.killTweensOf(list);
      G.set(list, { clearProps: "opacity,transform,boxShadow" });
      G.from(list, vars);
    }
    function onPartial(target: HTMLElement) {
      if (!target || !target.isConnected) return;
      decorate(target); syncTabs(target, true);
      /* GSAP re-parents hidden targets to measure them, which the observer reads as a new update: endless loop. */
      if (!ANIM || !target.getClientRects().length) return;
      const id = target.id;
      if (id === "hero-graph") {
        const sel = target.querySelector(".path-node.selected");
        const gd = target.querySelector(".graph-detail"); if (gd) reFrom(gd, { opacity: 0, y: 6, duration: 0.5, ease: EASE });
        if (sel) { reFrom(sel, { boxShadow: "0 0 0 14px transparent", duration: 0.6, ease: EASE }); const ni = sel.querySelector(".node-icon"); if (ni) reFrom(ni, { scale: 0.6, duration: 0.6, ease: EASE }); }
        reFrom(target.querySelectorAll(".spot.rail .path-node b, .spot.rail .path-node .small, .spot.destination .path-node b"), { opacity: 0, x: -6, duration: 0.45, stagger: 0.03, ease: EASE });
        return;
      }
      if (id === "home-flow") {
        const right = target.querySelector(".flow-detail");
        if (right) {
          reFrom(right.querySelectorAll(".iconbox,h2,p,hr,.textlink"), { opacity: 0, y: 14, duration: 0.7, stagger: 0.05, ease: EASE });
          const fb = right.querySelector(".flow-big"); if (fb) reFrom(fb, { yPercent: 35, opacity: 0, duration: 0.75, ease: EASE });
          reFrom(right.querySelectorAll(".flow-progress i.on"), { scaleX: 0, duration: 0.6, stagger: 0.06, ease: EASE });
        }
        const ni = target.querySelector(".path-node.selected .node-icon"); if (ni) reFrom(ni, { scale: 0.5, duration: 0.7, ease: EASE });
        return;
      }
      if (id === "replay-content") {
        reFrom(target.querySelectorAll(".event"), { opacity: 0, x: -10, duration: 0.5, stagger: 0.035, ease: EASE });
        reFrom(target.querySelectorAll(".event-dot:not(.pending)"), { scale: 0.4, duration: 0.6, stagger: 0.035, ease: EASE });
        reFrom(target.querySelectorAll(".grid.g2 > .stack > *"), { opacity: 0, y: 10, duration: 0.6, stagger: 0.06, ease: EASE });
        return;
      }
      if (id === "doc-results") { reFrom(target.children, { opacity: 0, y: 6, duration: 0.35, stagger: 0.02, ease: EASE }); return; }
      const kids = [...target.children].slice(0, 30);
      if (kids.length) reFrom(kids, { opacity: 0, y: 10, duration: 0.6, stagger: 0.04, ease: EASE, clearProps: "transform,opacity" });
      if (/table/.test(id)) reFrom(target.querySelectorAll("tbody tr"), { opacity: 0, x: -8, duration: 0.5, stagger: 0.03, ease: EASE });
    }
    /* React updates the DOM in place (the reference replaced innerHTML), so partial-update
       animations are triggered by ANY mutation inside a PARTIAL_ID element, coalesced per frame. */
    const PARTIAL_SEL = [...PARTIAL_IDS].map((i) => "#" + i).join(",");
    const INJECTED = /(^|\s)(tab-ind|nav-hover|zone-glow|stellar-note)(\s|$)/;
    const pendingPartial = new Set<HTMLElement>();
    let partialRaf = 0;
    const queuePartial = (n: Node | null) => {
      const el = n && (n.nodeType === 1 ? (n as Element) : n.parentElement);
      const host = el && (el.closest?.(PARTIAL_SEL) as HTMLElement | null);
      if (!host) return;
      pendingPartial.add(host);
      if (!partialRaf) partialRaf = requestAnimationFrame(() => {
        partialRaf = 0;
        const list = [...pendingPartial]; pendingPartial.clear();
        list.forEach(onPartial);
        mo.takeRecords(); /* ignore mutations caused by our own decorate/syncTabs */
      });
    };
    const mo = new MutationObserver((muts) => {
      muts.forEach((m) => {
        const t = m.target as HTMLElement;
        if (m.type === "childList") {
          const added = [...m.addedNodes].filter((n) => !(n.nodeType === 1 && INJECTED.test((n as Element).className || "")));
          if (added.length) queuePartial(t);
        } else if (m.type === "characterData") {
          queuePartial(t);
        } else if (m.type === "attributes" && m.attributeName === "aria-pressed" && t.classList.contains("tab")) {
          /* every tab group moves its indicator, not only those inside a PARTIAL_ID region */
          const group = t.closest(".tabs")?.parentElement; if (group) syncTabs(group, true);
        } else if (m.type === "attributes" && !RM) {
          if (m.attributeName === "open" && t.tagName === "DIALOG" && (t as HTMLDialogElement).open) {
            lenis && lenis.stop(); t.setAttribute("data-lenis-prevent", "");
            mAnimate(t as any, { opacity: [0, 1], y: [18, 0], scale: [0.965, 1] } as any, spring({ stiffness: 380, damping: 30 }) as any);
            const kids = t.querySelectorAll(".dialog-body > *, .dialog-body .route-list a");
            if (kids.length && kids.length < 60) mAnimate(kids as any, { opacity: [0, 1], y: [8, 0] } as any, { delay: mStagger(0.025, { startDelay: 0.06 }), duration: 0.4, ease: [0.22, 1, 0.36, 1] } as any);
            decorate(t);
          } else if (m.attributeName === "open" && t.tagName === "DIALOG") { lenis && lenis.start(); }
          else if (m.attributeName === "class" && t.id === "toast" && t.classList.contains("show") && !(t as any).__shown) {
            (t as any).__shown = true;
            mAnimate(t as any, { opacity: [0, 1], y: [24, 0], scale: [0.96, 1] } as any, spring({ stiffness: 500, damping: 30 }) as any);
          } else if (m.attributeName === "class" && t.id === "toast" && !t.classList.contains("show")) { (t as any).__shown = false; }
          else if (m.attributeName === "aria-pressed" || m.attributeName === "class") {
            if (!INJECTED.test(t.className || "") && t.tagName !== "BODY") queuePartial(t);
          }
        }
      });
    });
    mo.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["open", "class", "aria-pressed"] });

    /* ------------------------------ per-route init ------------------------------ */
    let ctx: gsap.Context | null = null;
    let routeAc: AbortController | null = null;
    let splits: any[] = [];
    let cleanupExtra: Array<() => void> = [];

    const isTop = (el: Element) => !el.parentElement!.closest(".card,.graph,.alert,.prooftape");
    function countUp(el: HTMLElement, delay = 0, useST = false) {
      const raw = (el.dataset.count || el.textContent || "").trim();
      const m = raw.match(/^(\d+)(?:\.(\d+))?([a-zA-Z%]*)$/); if (!m) return;
      const end = parseFloat(m[1] + (m[2] ? "." + m[2] : "")), dec = m[2] ? m[2].length : 0, suf = el.dataset.suffix || m[3] || "";
      if (end === 0) return;
      /* Write into React's own text nodes (textContent would detach them), and yield to any newer value. */
      const nodes = [...el.childNodes]; if (!nodes.length || nodes.some((n) => n.nodeType !== 3)) return;
      const orig = nodes.map((n) => n.nodeValue), wrote = [...orig];
      const o = { v: 0 }; const fmt = (v: number) => v.toFixed(dec) + suf;
      const write = (s: string) => nodes.forEach((n, i) => { n.nodeValue = wrote[i] = i ? "" : s; });
      let done = false;
      const restore = () => { if (done) return; done = true; nodes.forEach((n, i) => { if (n.nodeValue === wrote[i]) n.nodeValue = orig[i]; }); };
      write(fmt(0));
      cleanupExtra.push(restore);
      const cfg: any = { v: end, duration: dec ? 1.6 : 1.3, delay, ease: "power3.out", onUpdate: () => { if (done) return; if (nodes.some((n, i) => n.nodeValue !== wrote[i])) { restore(); tw.kill(); return; } write(fmt(o.v)); }, onComplete: restore };
      if (useST) cfg.scrollTrigger = { trigger: el, start: "top 92%", once: true };
      const tw: gsap.core.Tween = G.to(o, cfg);
    }
    function splitLines(el: Element) {
      try { const s = SplitText.create(el, { type: "lines,words", linesClass: "split-line", wordsClass: "w", mask: "lines", autoSplit: false } as any); splits.push(s); return s; } catch { return null; }
    }

    function enterPage() {
      const main = getMain(); if (!main) return;
      // The app is a working tool: no entrance animation or progress bar there, only CSS state transitions.
      if (document.querySelector(".app-layout")) return;
      G.fromTo(bar, { scaleX: 0, opacity: 1 }, { scaleX: 1, duration: 0.7, ease: "power2.inOut", onComplete: () => { G.to(bar, { opacity: 0, duration: 0.3 }); } });
      const header = document.querySelector(".pub-header .pub-nav");
      if (header && !S.seenHeader) { G.from(header, { y: -24, opacity: 0, duration: 0.75, ease: EASE }); S.seenHeader = true; }

      const hero = main.querySelector(".hero-home") as HTMLElement | null;
      if (hero) {
        const tl = G.timeline({ defaults: { ease: EASE } });
        const h1 = hero.querySelector(".hero-title"); const sp = h1 && splitLines(h1);
        const q = (s: string) => hero.querySelector(s);
        const eb = q(".envbar .wrap"); if (eb) tl.from(eb, { y: -10, opacity: 0, duration: 0.6 }, 0);
        const ey = q(".hero-copy .eyebrow"); if (ey) tl.from(ey, { y: 16, opacity: 0, duration: 0.68 }, 0.05);
        if (sp) tl.from(sp.words, { yPercent: 115, duration: 0.94, stagger: 0.06 }, 0.12);
        else if (h1) tl.from(h1, { y: 30, opacity: 0, duration: 0.75 }, 0.12);
        // Lead and links move but never hide, so they are readable and clickable at once.
        tl.from(hero.querySelectorAll(".hero-lead,.hero-buttons"), { y: 22, duration: 0.75, stagger: 0.09 }, 0.55);
        tl.from(hero.querySelectorAll(".hero-note"), { y: 22, opacity: 0, duration: 0.75 }, 0.73);
        const hg = q("#hero-graph"); if (hg) tl.from(hg, { y: 24, opacity: 0, duration: 0.83 }, 0.3);
        tl.from(hero.querySelectorAll(".orbits .ring"), { scale: 0.6, opacity: 0, transformOrigin: "50% 50%", duration: 1.5, stagger: 0.12, ease: EASE }, 0.25);
        const core = q(".orbits .core"); if (core) tl.from(core, { scale: 0, opacity: 0, transformOrigin: "50% 50%", duration: 1.5 }, 0.2);
        tl.from(hero.querySelectorAll(".aurora i"), { opacity: 0, scale: 0.6, duration: 1.8, stagger: 0.2, ease: "power2.out" }, 0);
        tl.from(hero.querySelectorAll(".prooftape > div"), { y: 30, opacity: 0, duration: 0.75, stagger: 0.08 }, 0.85);
        hero.querySelectorAll<HTMLElement>(".prooftape .metric").forEach((m, i) => countUp(m, 1 + i * 0.08));
      }

      const sub = main.querySelector(".hero-sub");
      if (sub) {
        const tl = G.timeline({ defaults: { ease: EASE } });
        const h1 = sub.querySelector("h1"); const sp = h1 && splitLines(h1);
        tl.from(sub.querySelectorAll(".breadcrumb,.eyebrow"), { y: 14, opacity: 0, duration: 0.6, stagger: 0.06 }, 0);
        if (sp) tl.from(sp.words, { yPercent: 110, duration: 0.83, stagger: 0.04 }, 0.08); else if (h1) tl.from(h1, { y: 24, opacity: 0, duration: 0.68 }, 0.08);
        tl.from(sub.querySelectorAll(":scope .wrap > p,:scope .hero-buttons"), { y: 18, duration: 0.68, stagger: 0.08 }, 0.35);
      }

      const docs = main.querySelector(".docs-layout");
      if (docs) {
        G.from(docs.querySelectorAll(".docs-nav > *"), { x: -12, opacity: 0, duration: 0.6, stagger: 0.012, ease: EASE });
        G.from(docs.querySelectorAll(".docs-main > .between,.docs-main > .doc-search,.docs-main > .eyebrow,.docs-main > h1,.docs-main > .lead,.docs-main > .flex"), { y: 18, opacity: 0, duration: 0.6, stagger: 0.05, ease: EASE });
        G.from(docs.querySelectorAll(".docs-toc > *"), { x: 12, opacity: 0, duration: 0.6, stagger: 0.03, delay: 0.2, ease: EASE });
      }

      main.querySelectorAll(".section-intro,.section-title,.section > .wrap.grid > div:first-child").forEach((si) => {
        if (si.closest(".hero-home,.hero-sub")) return;
        const h2 = si.querySelector("h2"); const sp = h2 && splitLines(h2);
        const tl = G.timeline({ defaults: { ease: EASE }, scrollTrigger: { trigger: si, start: "top 85%", once: true } });
        tl.from(si.querySelectorAll(".eyebrow"), { y: 14, opacity: 0, duration: 0.6 }, 0);
        if (sp) tl.from(sp.words, { yPercent: 110, duration: 0.83, stagger: 0.035 }, 0.05);
        tl.from(si.querySelectorAll(":scope > p,:scope > div > p,:scope > a,:scope > .textlink"), { y: 16, opacity: 0, duration: 0.68, stagger: 0.08 }, 0.3);
        const btn = si.parentElement?.querySelector(":scope > .btn"); if (btn) tl.from(btn, { opacity: 0, x: 16, duration: 0.6 }, 0.3);
      });

      const skip = ".hero-home,.hero-sub,.docs-nav,.docs-toc,.dialog-body";
      const items = [...main.querySelectorAll(".card,.graph,.alert,.prooftape,.number-card,.flow-steps,.app-content > .stack > *,.docs-index-grid > *,.article > *,.article > .orb-markdown > *,.doc-pagination > *,.footer-grid > div")]
        .filter((el) => isTop(el) && !el.closest(skip) && !el.closest(".app-content > .app-head"));
      const uniq = [...new Set(items)];
      if (uniq.length) {
        G.set(uniq, { opacity: 0, y: 34 });
        ST.batch(uniq, { start: "top 94%", once: true, interval: 0.08, batchMax: 8, onEnter: (b: any) => G.to(b, { opacity: 1, y: 0, duration: 0.79, stagger: 0.075, ease: EASE, overwrite: true, clearProps: "transform" }) });
      }

      const st = (el: Element, extra: any = {}) => ({ scrollTrigger: { trigger: el, start: "top 90%", once: true }, ...extra });
      main.querySelectorAll(".progress").forEach((p) => G.from(p.querySelectorAll("span"), { width: 0, duration: 1.2, ease: EASE, stagger: 0.1, ...st(p, { delay: 0.2 }) }));
      main.querySelectorAll(".timeline").forEach((t) => {
        G.from(t.querySelectorAll(".event"), { x: -14, opacity: 0, duration: 0.6, stagger: 0.08, ease: EASE, ...st(t, { delay: 0.15 }) });
        G.from(t.querySelectorAll(".event-dot"), { scale: 0, duration: 0.7, stagger: 0.08, ease: EASE, ...st(t, { delay: 0.2 }) });
      });
      main.querySelectorAll(".status-track").forEach((t) => G.from(t.children, { scaleY: 0, duration: 0.6, stagger: 0.015, ease: EASE, ...st(t) }));
      main.querySelectorAll("table").forEach((tb) => { const rows = tb.querySelectorAll("tbody tr"); if (rows.length && rows.length < 40) G.from(rows, { opacity: 0, y: 10, duration: 0.7, stagger: 0.045, ease: EASE, ...st(tb, { delay: 0.25 }) }); });
      main.querySelectorAll<HTMLElement>(".number-card .metric").forEach((m) => countUp(m, 0.3, true));
      main.querySelectorAll(".feature-card .iconbox").forEach((ib) => G.from(ib, { scale: 0.4, opacity: 0, duration: 0.83, ease: EASE, ...st(ib, { delay: 0.15 }) }));

      new Set(main.querySelectorAll(".feature-card .iconbox svg path,.hero-sub ~ .wrap .iconbox svg path")).forEach((p) => {
        G.from(p, { drawSVG: "0% 0%", duration: 1.05, ease: "power2.inOut", ...st(p, { delay: 0.25 }) } as any);
      });
      main.querySelectorAll("table").forEach((tb) => { const dots = tb.querySelectorAll(".checkdot"); if (dots.length) G.from(dots, { scale: 0, duration: 0.6, stagger: 0.09, ease: EASE, ...st(tb, { delay: 0.45 }) }); });
      main.querySelectorAll<HTMLElement>(".code-panel pre code").forEach((code) => {
        if (code.dataset.lined) return;
        const lines = (code.textContent || "").split("\n"); if (lines.length > 40) return;
        if (code.children.length) {
          /* syntax-highlighted markup: wrap each line in .ln, keeping token spans, only when no token spans a newline */
          if ([...code.children].some((c) => (c.textContent || "").includes("\n"))) return;
          const rows: string[] = [""];
          code.childNodes.forEach((n) => {
            if (n.nodeType === 3) { (n.textContent || "").split("\n").forEach((part, i) => { if (i > 0) rows.push(""); rows[rows.length - 1] += esc(part); }); }
            else rows[rows.length - 1] += (n as Element).outerHTML;
          });
          code.dataset.lined = "1"; code.innerHTML = rows.map((r) => '<span class="ln">' + (r || "&nbsp;") + "</span>").join("");
        } else {
          code.dataset.lined = "1"; code.innerHTML = lines.map((l) => '<span class="ln">' + (esc(l) || "&nbsp;") + "</span>").join("");
        }
        G.from(code.querySelectorAll(".ln"), { opacity: 0, x: -8, duration: 0.5, stagger: 0.05, ease: EASE, ...st(code, { delay: 0.2 }) });
      });
      const stages = [...main.querySelectorAll(".page-block .grid.g2 > .stack:first-child > .card")].filter((c) => /Stage \d/.test(c.textContent || ""));
      stages.forEach((s) => s.classList.add("how-stage"));
      if (stages.length) {
        const col = stages[0].parentElement!; col.classList.add("how-col");
        G.fromTo(col, { "--how": 0 }, { "--how": 1, ease: "none", scrollTrigger: { trigger: col, start: "top 70%", end: "bottom 60%", scrub: true } });
        stages.forEach((s) => ST.create({ trigger: s, start: "top 65%", onEnter: () => s.classList.add("is-on"), onLeaveBack: () => s.classList.remove("is-on") }));
      }
      const wm = document.querySelector(".footer-wordmark");
      if (wm) G.fromTo(wm, { yPercent: 45, opacity: 0, clipPath: "inset(0 0 100% 0)" }, { yPercent: 0, opacity: 1, clipPath: "inset(0 0 -20% 0)", duration: 1.2, ease: EASE, scrollTrigger: { trigger: wm, start: "top 98%", once: true } });
    }

    function enterLight() {
      const main = getMain();
      if (main) G.from(main.querySelectorAll(".page-block > *"), { opacity: 0.4, duration: 0.45, ease: "power2.out", stagger: 0.02, clearProps: "opacity" });
    }

    function spotZone(zone: HTMLElement | null, texts: Iterable<HTMLElement>, on: (el: any, t: string, f: any) => void) {
      if (!zone || !matchMedia("(pointer:fine)").matches) return;
      if (getComputedStyle(zone).position === "static") zone.style.position = "relative";
      const glow = document.createElement("span"); glow.className = "zone-glow"; glow.setAttribute("aria-hidden", "true"); zone.prepend(glow);
      cleanupExtra.push(() => glow.remove());
      const arr = [...texts]; arr.forEach((t) => t.classList.add("spot-text"));
      const gx = G.quickTo(glow, "x", { duration: 0.6, ease: "power3" }), gy = G.quickTo(glow, "y", { duration: 0.6, ease: "power3" });
      const r = { v: 0 }; const setR = (v: number) => G.to(r, { v, duration: 0.7, ease: "power3.out", overwrite: true, onUpdate: () => arr.forEach((t) => t.style.setProperty("--gr", r.v + "px")) });
      on(zone, "pointerenter", () => { zone.classList.add("is-lit"); setR(240); });
      on(zone, "pointerleave", () => { zone.classList.remove("is-lit"); setR(0); });
      on(zone, "pointermove", (ev: PointerEvent) => {
        const z = zone.getBoundingClientRect(); gx(ev.clientX - z.left); gy(ev.clientY - z.top);
        arr.forEach((t) => { const b = t.getBoundingClientRect(); t.style.setProperty("--gx", ev.clientX - b.left + "px"); t.style.setProperty("--gy", ev.clientY - b.top + "px"); });
      });
    }

    function navHover(on: (el: any, t: string, f: any, o?: any) => void) {
      const links = document.querySelector(".pub-links") as HTMLElement | null; if (!links) return;
      links.querySelectorAll(".nav-hover").forEach((n) => n.remove());
      const pill = document.createElement("span"); pill.className = "nav-hover"; pill.setAttribute("aria-hidden", "true"); links.prepend(pill); links.classList.add("has-pill");
      cleanupExtra.push(() => { pill.remove(); links.classList.remove("has-pill"); });
      let cur: HTMLElement | null = null, shown = false;
      const homeLink = () => links.querySelector("a[aria-current=page]") as HTMLElement | null;
      const dur = RM ? 0 : 1;
      function moveTo(a: HTMLElement | null, instant?: boolean) {
        if (!a) { if (shown) G.to(pill, { autoAlpha: 0, scale: 0.94, duration: 0.2 * dur, overwrite: true }); shown = false; cur = null; return; }
        const x = a.offsetLeft, w = a.offsetWidth;
        if (!shown || instant) { G.set(pill, { x, width: w }); G.to(pill, { autoAlpha: 1, scale: 1, duration: 0.22 * dur, overwrite: "auto" }); }
        else G.to(pill, { x, width: w, autoAlpha: 1, scale: 1, duration: 0.5 * dur, ease: EASE, overwrite: true });
        shown = true; cur = a;
      }
      G.set(pill, { autoAlpha: 0, scale: 0.94 });
      moveTo(homeLink(), true);
      on(links, "pointerover", (ev: any) => { const a = ev.target.closest("a"); if (a && a !== cur) moveTo(a); });
      on(links, "focusin", (ev: any) => { const a = ev.target.closest("a"); if (a && a !== cur) moveTo(a); });
      on(links, "pointerleave", () => moveTo(homeLink()));
      on(links, "focusout", (ev: any) => { if (!links.contains(ev.relatedTarget)) moveTo(homeLink()); });
      const re = () => { if (cur && cur.isConnected) moveTo(cur, true); };
      on(window, "resize", re, { passive: true });
      if (document.fonts) document.fonts.ready.then(re);
    }

    function ambient(on: (el: any, t: string, f: any, o?: any) => void) {
      const main = getMain(); if (!main) return;
      const fine = matchMedia("(pointer:fine)").matches;
      const hero = main.querySelector(".hero-home") as HTMLElement | null;
      if (hero) {
        const sc = { trigger: hero, start: "top top", end: "bottom top", scrub: true };
        const hc = hero.querySelector(".hero-copy"); if (hc) G.to(hc, { yPercent: -10, autoAlpha: 0.2, ease: "none", scrollTrigger: { ...sc } });
      }
      S.marquee = [];
      main.querySelectorAll(".marquee-track").forEach((tr) => {
        const tw: any = G.to(tr, { xPercent: -50, duration: 40, ease: "none", repeat: -1, scrollTrigger: { trigger: tr.parentElement, start: "top bottom", end: "bottom top", toggleActions: "play pause resume pause" } }); S.marquee.push(tw);
        const mq = tr.parentElement!;
        on(mq, "pointerenter", () => { tw.__hover = true; G.to(tw, { timeScale: 0.15, duration: 0.6 }); });
        on(mq, "pointerleave", () => { tw.__hover = false; G.to(tw, { timeScale: 1, duration: 0.6 }); });
      });
      const flow = main.querySelector("#home-flow") as HTMLElement | null;
      if (flow) {
        const sec = flow.parentElement as HTMLElement, N = 4;
        let cur = -1;
        const buttons = () => [...flow.querySelectorAll<HTMLElement>('[data-action="process-step"]')];
        const setStep = (i: number) => {
          i = Math.max(0, Math.min(N - 1, i)); if (cur === i) return; cur = i;
          const b = buttons()[i];
          if (b && b.getAttribute("aria-pressed") !== "true") { (b as any).__orbSynthetic = true; b.click(); }
        };
        const pinOK = matchMedia("(min-width:821px)").matches && sec.offsetHeight < innerHeight - 60;
        let trig: ScrollTrigger | null = null;
        if (pinOK) {
          trig = ST.create({ trigger: sec, start: "center center+=34", end: "+=" + innerHeight * 1.6, pin: true, pinSpacing: true, anticipatePin: 1, onUpdate: (s) => setStep(Math.floor(s.progress * N * 0.999)) });
        } else {
          flow.querySelectorAll(".path-node").forEach((n, i) => ST.create({ trigger: n, start: "top 60%", end: "bottom 60%", onToggle: (s) => { if (s.isActive) setStep(i); } }));
        }
        on(flow, "click", (ev: any) => {
          const b = ev.target.closest('[data-action="process-step"]'); if (!b || b.__orbSynthetic) { if (b) b.__orbSynthetic = false; return; }
          if (!trig || !lenis) return;
          const i = +b.dataset.value; lenis.scrollTo(trig.start + (trig.end - trig.start) * ((i + 0.5) / N), { duration: 0.75 });
        }, true);
      }
      const docs = main.querySelector(".docs-layout");
      if (docs) docs.querySelectorAll<HTMLElement>(".article h2[id],.article h3[id]").forEach((h) => {
        ST.create({ trigger: h, start: "top 140px", end: "bottom 140px", onToggle: (s) => { if (!s.isActive) return; docs.querySelectorAll<HTMLElement>(".docs-toc a").forEach((a) => a.classList.toggle("is-active", a.dataset.scroll === h.id)); } });
      });
      spotZone(main.querySelector(".prooftape"), main.querySelectorAll<HTMLElement>(".prooftape .metric"), on);
      const cta = main.querySelector(".cta-band") as HTMLElement | null; if (cta) spotZone(cta, cta.querySelectorAll<HTMLElement>("h2"), on);
      spotZone(main.querySelector(".hero-sub"), [], on);
      if (fine) main.querySelectorAll<HTMLElement>(".feature-card,.provider-card,.how-stage").forEach((cardEl) => {
        const svgp = cardEl.querySelectorAll(".iconbox svg path");
        on(cardEl, "pointerenter", () => { if (svgp.length) G.fromTo(svgp, { drawSVG: "0% 0%" }, { drawSVG: "0% 100%", duration: 0.68, ease: "power2.inOut", overwrite: true } as any); });
      });
      const foot = document.querySelector(".footer") as HTMLElement | null;
      if (foot && fine) {
        const glow = foot.querySelector(".footer-glow"), wm = foot.querySelector(".footer-wordmark") as HTMLElement | null;
        if (glow && wm) {
          const fx = G.quickTo(glow, "x", { duration: 0.68, ease: "power3" }), fy = G.quickTo(glow, "y", { duration: 0.68, ease: "power3" });
          const gp = { x: 0, y: 0 };
          const gxT = G.quickTo(gp, "x", { duration: 0.5, ease: "power3", onUpdate: () => wm.style.setProperty("--gx", gp.x + "px") }), gyT = G.quickTo(gp, "y", { duration: 0.5, ease: "power3", onUpdate: () => wm.style.setProperty("--gy", gp.y + "px") });
          const gr = { r: 150 }; const setR = (v: number) => G.to(gr, { r: v, duration: 0.7, ease: "power3.out", overwrite: true, onUpdate: () => wm.style.setProperty("--gr", gr.r + "px") });
          on(foot, "pointerenter", () => setR(320)); on(foot, "pointerleave", () => setR(150));
          on(foot, "pointermove", (ev: PointerEvent) => { const r = foot.getBoundingClientRect(); fx(ev.clientX - r.left); fy(ev.clientY - r.top); const w = wm.getBoundingClientRect(); gxT(ev.clientX - w.left); gyT(ev.clientY - w.top); });
        }
      }
    }

    function teardown() {
      if (ctx) { ctx.revert(); ctx = null; }
      splits.forEach((s) => { try { s.revert(); } catch { /* noop */ } }); splits = [];
      ST.getAll().forEach((t) => t.kill());
      routeAc && routeAc.abort(); routeAc = null;
      cleanupExtra.forEach((f) => f()); cleanupExtra = [];
      S.marquee = [];
    }

    function run(path: string) {
      const changed = path !== S.lastPath; S.lastPath = path;
      teardown();
      const ra = (routeAc = new AbortController());
      const on = (el: any, t: string, f: any, o?: any) => el.addEventListener(t, f, typeof o === "boolean" ? { capture: o, signal: ra.signal } : { ...(o || {}), signal: ra.signal });
      if (!location.hash && changed && !S.first) { if (lenis) lenis.scrollTo(0, { immediate: true, force: true }); }
      const root = document.body;
      decorate(root); syncTabs(root, false); navHover(on); onScroll();
      mo.takeRecords();
      const start = () => {
        if (ANIM) ctx = G.context(() => { ambient(on); try { changed ? enterPage() : enterLight(); } catch (e) { console.error("ENTER", e); } });
        requestAnimationFrame(() => ST.refresh());
        /* SMIL keeps painting offscreen; pause each diagram until it scrolls into view. */
        const io = new IntersectionObserver((es) => es.forEach((e) => { const svg = e.target as SVGSVGElement; e.isIntersecting ? svg.unpauseAnimations() : svg.pauseAnimations(); }));
        new Set([...document.querySelectorAll("main animate, main animateMotion")].map((a) => (a as SVGElement).ownerSVGElement!)).forEach((svg) => io.observe(svg));
        cleanupExtra.push(() => io.disconnect());
      };
      S.first = false;
      start();
    }
    routeApi.current = { run };
    if (document.fonts?.ready) document.fonts.ready.then(() => { syncTabs(document, false); ST.refresh(); });
    /* initial route init happens in the pathname effect below (runs after this one) */

    return () => {
      routeApi.current = null;
      teardown();
      mo.disconnect();
      ac.abort();
      G.ticker.remove(tick);
      lenis && lenis.destroy();
      if ((window as any).__lenis === lenis) delete (window as any).__lenis;
      S.lenis = null; S.first = true; S.lastPath = null; S.seenHeader = false;
      document.querySelectorAll(".nav-hover,.zone-glow").forEach((n) => n.remove());
    };
  }, []);

  /* ------------------------------ per route ------------------------------ */
  useEffect(() => {
    const api = routeApi.current; if (!api) return;
    /* wait one frame so the new route's DOM (and fonts/layout) is committed */
    const id = requestAnimationFrame(() => routeApi.current?.run(pathname));
    return () => cancelAnimationFrame(id);
  }, [pathname]);

  return (
    <>
      <div ref={progRef} className="scroll-progress" aria-hidden="true" />
      <div ref={barRef} className="route-bar" aria-hidden="true" />
    </>
  );
}

export default MotionLayer;
