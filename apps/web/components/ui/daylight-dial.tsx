"use client"
// Daylight Dial by Louis Studios.
// 330 more hand-made React components at https://studios.lou15.com/?ref=21st-code
import * as React from "react"

/**
 * Daylight Dial
 * A weighty rotary theme knob. Turn it clockwise and night becomes day: the pointer sweeps over the
 * top, the glow travels with it, the scale dots light as it passes, the page tint crossfades and the
 * pixel moon on the face breaks apart and rebuilds itself as a pixel sun, pixel by pixel.
 * Canvas 2D, no dependencies beyond React.
 */

export type DaylightDialValue = "dark" | "light"

export interface DaylightDialProps
  extends Omit<React.HTMLAttributes<HTMLDivElement>, "onChange" | "defaultValue" | "color" | "onProgress"> {
  /** Current theme (controlled). "dark" turns the knob to the moon, "light" to the sun. Leave undefined to let the knob keep its own state. */
  value?: DaylightDialValue
  /** Starting theme when uncontrolled. */
  defaultValue?: DaylightDialValue
  /** Called with the new theme once the knob comes to rest on it after a drag, click, wheel or key press. */
  onChange?: (value: DaylightDialValue) => void
  /** Poses the knob at a blend between night (0) and day (1) and keeps it there, for scrubbing or mirroring another control. Leave undefined for normal use. */
  progress?: number
  /** Called every frame the knob moves with the blend from 0 (night) to 1 (day). Use it to crossfade your own page while the knob is being turned. */
  onProgress?: (progress: number) => void
  /** Paint the night or day backdrop behind the knob and crossfade it as the knob turns. Turn it off to set the knob on your own background, for example in a toolbar. Defaults to true. */
  scene?: boolean
  /** Turn the knob back and forth by itself on a 10 s loop, for previews. Stops for good once someone grabs, clicks or presses a key. Defaults to false. */
  autoplay?: boolean
  /** Fixed size of the whole piece in px (it is square). Leave undefined to fill the parent, with a 360 px minimum height. */
  size?: number
  /** Accessible name of the switch. The switch reads as on when the theme is light. */
  label?: string
  /** Night accent: the pointer bar, the lit scale dots and the glow while the knob points at night. */
  nightColor?: string
  /** Day accent: the pointer bar, the lit scale dots and the glow while the knob points at day. */
  dayColor?: string
  /** Backdrop colour at night, used when `scene` is on. */
  nightBackground?: string
  /** Backdrop colour by day, used when `scene` is on. */
  dayBackground?: string
  /** Ignore pointer, wheel and keyboard input. Defaults to false. */
  disabled?: boolean
}

// ─── Geometry (units of a 580 wide stage, measured from the reference) ──────────────────────────
const STAGE = 580
const CY_OFF = 24.5 // knob centre sits a little below the stage centre so the dial plus its scale is centred
const R_BEZEL = 178
const R_FACE = 151
const R_TICK_IN = 127
const R_TICK_OUT = 146.5
const TICKS = 96
const R_BAR_IN = 79
const R_BAR_OUT = 126
const BAR_W = 13
const R_DOTS = 213
const DOT_R = 6.4
const DOT_COUNT = 15
const DOT_STEP = 9.2
const A_DARK = -55.5 // pointer angle at night, degrees clockwise from twelve o'clock
const A_LIGHT = 55.5
const CELL = 11.2 // pixel art pitch
const CELL_SIZE = 10.6

// ─── Colours ─────────────────────────────────────────────────────────────────────────────────────
const NIGHT_ACCENT = "#9499f0"
const DAY_ACCENT = "#afafb6"
const NIGHT_BG = "#131219"
const DAY_BG = "#d3d0c9"
const NIGHT_FACE_TOP = "#4b4c55"
const NIGHT_FACE_BOTTOM = "#2a2b33"
const DAY_FACE_TOP = "#f6f5f1"
const DAY_FACE_BOTTOM = "#dbdbde"
const NIGHT_BEZEL = "#050507"
const DAY_BEZEL = "#c4c3bf"
const NIGHT_TICK = "#6c6e75"
const DAY_TICK = "#c6c3bc"
const NIGHT_DOT = "#1f1e25"
const DAY_DOT = "#bbb6ad"
const NIGHT_SHADOW = "#000000"
const DAY_SHADOW = "#8f8b82"
// Pixel moon tones: light, mid, deep, shade, star core.
const MOON_COLORS = ["#cdd0ea", "#a5a8d9", "#7070bc", "#423f84", "#eef1fa"]
// Pixel sun tones: highlight, yellow, orange, red, shade, ray light, ray dark.
const SUN_COLORS = ["#f9f0b6", "#a8a8ae", "#93939b", "#898993", "#a9574e", "#96969e", "#878791"]

// ─── Pixel maps: [column, row, tone] on a grid centred on the knob ───────────────────────────────
// Moon tones: a light, b mid, c deep, d shade, w star core. Each row: the row index, then "column+tone" cells.
const MOON_ROWS: [number, string][] = [
  [-7, "2a"],
  [-6, "3a 4b"],
  [-5, "3a 4b 5c"],
  [-4, "4a 5b 6c -3b"],
  [-3, "4a 5b 6c -4b -3w -2b"],
  [-2, "4a 5b 6b 7c -3b"],
  [-1, "3a 4b 5b 6b 7c"],
  [0, "3a 4b 5b 6b 7c"],
  [1, "2a 3b 4b 5b 6b 7c"],
  [2, "-7a 1a 2b 3c 4c 5b 6b 7d"],
  [3, "-6a -5a -1a 0a 1b 2b 3b 4a 5b 6c"],
  [4, "-6b -5a -4a -3a -2a -1b 0b 1b 2b 3b 4b 5c 6d"],
  [5, "-5b -4b -3b -2c -1c 0b 1b 2b 3b 4c 5d"],
  [6, "-4c -3b -2b -1a 0b 1b 2c 3c 4d"],
  [7, "-2d -1c 0c 1d 2d"],
]
// Sun tones: w highlight, y yellow, o orange, r red, d shade, k ray light, q ray dark.
const SUN_ROWS: [number, string][] = [
  [-8, "0k"],
  [-7, "0k"],
  [-6, "-6k 6k"],
  [-5, "-5k -1y 0y 1o 5k"],
  [-4, "-3y -2y -1y 0y 1o 2o 3o"],
  [-3, "-4y -3y -2w -1w 0y 1o 2o 3o 4r"],
  [-2, "-4y -3y -2w -1y 0y 1o 2o 3o 4r"],
  [-1, "-5y -4y -3y -2y -1o 0o 1o 2o 3o 4r 5r"],
  [0, "-8k -7k -5y -4y -3o -2o -1o 0o 1o 2o 3r 4r 5d 7q 8q"],
  [1, "-5o -4o -3o -2o -1o 0o 1o 2r 3r 4r 5d"],
  [2, "-4o -3o -2o -1o 0o 1r 2r 3r 4d"],
  [3, "-4o -3o -2o -1r 0r 1r 2r 3d 4d"],
  [4, "-3r -2r -1r 0r 1r 2d 3d"],
  [5, "-5k -1r 0d 1d 5q"],
  [6, "-6k 6q"],
  [7, "0q"],
  [8, "0q"],
]
const MOON_TONE: Record<string, number> = { a: 0, b: 1, c: 2, d: 3, w: 4 }
const SUN_TONE: Record<string, number> = { w: 0, y: 1, o: 2, r: 3, d: 4, k: 5, q: 6 }

type Cell = { x: number; y: number; t: number }
function parseRows(rows: [number, string][], tones: Record<string, number>): Cell[] {
  const out: Cell[] = []
  for (const [y, s] of rows) for (const tok of s.split(" ")) out.push({ x: parseInt(tok, 10), y, t: tones[tok.slice(-1)] })
  return out
}

// Each particle starts on a moon cell and ends on a sun cell. Pairs are matched shortest first, so
// cells the two pictures share only recolour and the rest flow across; the sun has more cells than
// the moon, so the leftovers start stacked on their nearest moon cell and split off from it.
type Particle = { mx: number; my: number; mt: number; sx: number; sy: number; st: number }
const PARTICLES: Particle[] = (() => {
  const moon = parseRows(MOON_ROWS, MOON_TONE)
  const sun = parseRows(SUN_ROWS, SUN_TONE)
  const pairs: [number, number, number][] = []
  moon.forEach((m, i) => sun.forEach((s, j) => pairs.push([(m.x - s.x) ** 2 + (m.y - s.y) ** 2 + 0.001 * (i + j), i, j])))
  pairs.sort((a, b) => a[0] - b[0])
  const usedM = new Set<number>(), usedS = new Set<number>()
  const out: Particle[] = []
  for (const [, i, j] of pairs) {
    if (usedM.has(i) || usedS.has(j)) continue
    usedM.add(i); usedS.add(j)
    out.push({ mx: moon[i].x, my: moon[i].y, mt: moon[i].t, sx: sun[j].x, sy: sun[j].y, st: sun[j].t })
  }
  sun.forEach((s, j) => {
    if (usedS.has(j)) return
    let best = 0, bd = Infinity
    moon.forEach((m, i) => { const d = (m.x - s.x) ** 2 + (m.y - s.y) ** 2; if (d < bd) { bd = d; best = i } })
    out.push({ mx: moon[best].x, my: moon[best].y, mt: moon[best].t, sx: s.x, sy: s.y, st: s.t })
  })
  return out
})()

// ─── Colour helpers ──────────────────────────────────────────────────────────────────────────────
type RGBA = [number, number, number, number]
const colourCache = new Map<string, RGBA>()
let probe: CanvasRenderingContext2D | null = null
function rgba(c: string): RGBA {
  const hit = colourCache.get(c)
  if (hit) return hit
  let v: RGBA = [0, 0, 0, 1]
  const s = c.trim()
  const hex = /^#([0-9a-f]{3,8})$/i.exec(s)
  const fn = /^rgba?\(([^)]+)\)$/i.exec(s)
  if (hex) {
    let h = hex[1]
    if (h.length <= 4) h = h.split("").map((x) => x + x).join("")
    v = [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1]
  } else if (fn) {
    const p = fn[1].split(/[\s,/]+/).filter(Boolean).map(parseFloat)
    v = [p[0], p[1], p[2], p[3] ?? 1]
  } else if (typeof document !== "undefined") {
    if (!probe) probe = document.createElement("canvas").getContext("2d")
    if (probe) {
      probe.fillStyle = "#000000" // ls:keep
      probe.fillStyle = s
      const n = String(probe.fillStyle)
      if (n !== s) v = rgba(n)
    }
  }
  colourCache.set(c, v)
  return v
}
function mix(a: string, b: string, t: number, alpha = 1): string {
  const A = rgba(a), B = rgba(b)
  const k = Math.min(1, Math.max(0, t))
  return `rgba(${Math.round(A[0] + (B[0] - A[0]) * k)},${Math.round(A[1] + (B[1] - A[1]) * k)},${Math.round(A[2] + (B[2] - A[2]) * k)},${((A[3] + (B[3] - A[3]) * k) * alpha).toFixed(3)})`
}
const clamp01 = (x: number) => (x < 0 ? 0 : x > 1 ? 1 : x)
const smooth = (a: number, b: number, x: number) => { const t = clamp01((x - a) / (b - a)); return t * t * (3 - 2 * t) }
const rad = (deg: number) => (deg * Math.PI) / 180
const pOf = (angle: number) => (angle - A_DARK) / (A_LIGHT - A_DARK)
const angleOf = (p: number) => A_DARK + (A_LIGHT - A_DARK) * p

// ─── Physics ─────────────────────────────────────────────────────────────────────────────────────
// Damped springs, as [angular frequency in rad/s, damping ratio]. Held: the knob trails the hand and
// overshoots a touch. Free: the snap to an end after a release, click or key press.
const SPRING_HELD: [number, number] = [26, 0.5]
const SPRING_FREE: [number, number] = [17, 0.6]
const PIXEL_FAST = 50 // the pixels nearest the pointer follow at this frequency
const PIXEL_SLOW = 8.5 // ... and the far side of the picture at this one, so the change sweeps away from the pointer
const PIXEL_HOP = 30 // how fast a pixel flies once its turn comes
const PIXEL_DAMP = 0.72
const DOT_FADE = 0.12 // seconds a scale dot keeps glowing after the pointer passed it
const TINT_LAG = 0.045 // seconds the page tint trails the knob
const STEP = 1 / 240

// The demo, 10 s: turn to day at 0.41 s, a small nudge at 2.6 s, back to night at 5.0 s, a nudge at 7.4 s.
const DEMO_PERIOD = 10
function demoTarget(t: number): { p: number; held: boolean } {
  const ramp = (t0: number, d: number, a: number, b: number) => a + (b - a) * smooth(0, 1, (t - t0) / d)
  if (t < 0.41) return { p: 0, held: false }
  if (t < 0.75) return { p: ramp(0.42, 0.21, 0, 1), held: true }
  if (t < 2.6) return { p: 1, held: false }
  if (t < 3.05) return { p: ramp(2.6, 0.3, 1, 0.8), held: true }
  if (t < 5.0) return { p: 1, held: false }
  if (t < 5.35) return { p: ramp(5.0, 0.21, 1, 0), held: true }
  if (t < 7.4) return { p: 0, held: false }
  if (t < 7.85) return { p: ramp(7.4, 0.3, 0, 0.2), held: true }
  return { p: 0, held: false }
}

type Sim = {
  angle: number; vel: number; target: number; held: boolean
  tint: number // backdrop blend, trailing the knob a little
  dir: number // which way the knob is heading, smoothed: -1 to night, 1 to day
  m: Float32Array; mv: Float32Array // per particle morph 0 (moon) .. 1 (sun) and its velocity
  g: Float32Array; gv: Float32Array // per particle lagged target: far pixels wait, then go
  heat: Float32Array
  settleAt: number // ms timestamp after which a nudge springs to the nearer end, 0 when none
  committed: DaylightDialValue
  requested: DaylightDialValue | null
  requestedAt: number
}

export function DaylightDial({
  value,
  defaultValue = "dark",
  onChange,
  progress,
  onProgress,
  scene = true,
  autoplay = false,
  size,
  label = "Light theme",
  nightColor = NIGHT_ACCENT,
  dayColor = DAY_ACCENT,
  nightBackground = NIGHT_BG,
  dayBackground = DAY_BG,
  disabled = false,
  className,
  style,
  ...rest
}: DaylightDialProps) {
  const rootRef = React.useRef(null as HTMLDivElement | null)
  const canvasRef = React.useRef(null as HTMLCanvasElement | null)
  const knobRef = React.useRef(null as HTMLDivElement | null)
  const [box, setBox] = React.useState({ w: size ?? 0, h: size ?? 0 })
  const [own, setOwn] = React.useState(defaultValue as DaylightDialValue)
  const [focusRing, setFocusRing] = React.useState(false)
  const [grabbing, setGrabbing] = React.useState(false)
  const current = value ?? own

  const start = current === "light" ? 1 : 0
  const sim = React.useRef({
    angle: angleOf(progress ?? start), vel: 0, tint: progress ?? start, dir: 0, target: angleOf(progress ?? start), held: false,
    m: new Float32Array(PARTICLES.length).fill(smooth(0.35, 0.65, progress ?? start)),
    mv: new Float32Array(PARTICLES.length),
    g: new Float32Array(PARTICLES.length).fill(smooth(0.35, 0.65, progress ?? start)),
    gv: new Float32Array(PARTICLES.length),
    heat: new Float32Array(DOT_COUNT),
    settleAt: 0, committed: current, requested: null, requestedAt: 0,
  } as Sim)

  // Everything the frame loop reads lives in one ref, so the loop never restarts on a re-render.
  const live = React.useRef({ value, progress, onChange, onProgress, scene, nightColor, dayColor, nightBackground, dayBackground, focusRing, demo: autoplay, reduced: false, setOwn })
  live.current = { ...live.current, value, progress, onChange, onProgress, scene, nightColor, dayColor, nightBackground, dayBackground, focusRing, setOwn }

  const kickRef = React.useRef((() => {}) as () => void)
  const kick = () => kickRef.current()

  // A new controlled value or pose turns the knob there.
  React.useEffect(() => {
    const s = sim.current
    s.committed = current
    s.requested = null
    if (progress === undefined && !s.held && !s.settleAt) s.target = angleOf(current === "light" ? 1 : 0)
    kick()
  }, [current, progress])
  React.useEffect(() => { live.current.demo = autoplay; kick() }, [autoplay])
  React.useEffect(() => { kick() }, [scene, nightColor, dayColor, nightBackground, dayBackground, focusRing, box.w, box.h])

  // Size: fill the parent, or a fixed square.
  React.useEffect(() => {
    if (size) { setBox({ w: size, h: size }); return }
    const el = rootRef.current
    if (!el) return
    const read = () => { const r = el.getBoundingClientRect(); setBox((b) => (Math.abs(b.w - r.width) < 0.5 && Math.abs(b.h - r.height) < 0.5 ? b : { w: r.width, h: r.height })) }
    read()
    if (typeof ResizeObserver === "undefined") { window.addEventListener("resize", read); return () => window.removeEventListener("resize", read) }
    const ro = new ResizeObserver(read)
    ro.observe(el)
    return () => ro.disconnect()
  }, [size])

  const k = Math.min(box.w, box.h) / STAGE
  const cx = box.w / 2
  const cy = box.h / 2 + CY_OFF * k

  // ─── Frame loop ──────────────────────────────────────────────────────────────────────────────
  React.useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const ctx = canvas.getContext("2d")
    if (!ctx) return
    let raf = 0, running = false, last = 0, acc = 0, visible = true, onScreen = true
    let demoStart = -1
    let lastP = -1
    const mq = typeof matchMedia !== "undefined" ? matchMedia("(prefers-reduced-motion: reduce)") : null
    live.current.reduced = !!mq?.matches

    const commitIfResting = (now: number) => {
      const s = sim.current, L = live.current
      if (s.held || s.settleAt || L.progress !== undefined) return
      if (Math.abs(s.vel) > 2 || Math.abs(s.angle - s.target) > 0.4) return
      const end: DaylightDialValue = s.target >= 0 ? "light" : "dark"
      if (end !== s.committed && s.requested !== end) {
        if (L.value === undefined) { s.committed = end; L.setOwn(end) }
        else { s.requested = end; s.requestedAt = now }
        L.onChange?.(end)
      }
      // Controlled and the parent kept the old value: turn back to it.
      if (s.requested && L.value !== undefined && L.value !== s.requested && now - s.requestedAt > 120) {
        s.requested = null
        s.target = angleOf(L.value === "light" ? 1 : 0)
      }
    }

    const step = (dt: number, now: number) => {
      const s = sim.current, L = live.current
      if (L.demo && !L.reduced) {
        if (demoStart < 0) demoStart = now
        const d = demoTarget(((now - demoStart) / 1000) % DEMO_PERIOD)
        s.target = angleOf(d.p); s.held = d.held
      } else demoStart = -1
      if (L.progress !== undefined) { s.target = angleOf(clamp01(L.progress)); s.held = true }
      if (s.settleAt && now >= s.settleAt && !s.held) {
        s.settleAt = 0
        s.target = angleOf(pOf(s.target) >= 0.5 ? 1 : 0)
      }
      if (L.reduced) {
        s.angle = s.target; s.vel = 0
        const M = smooth(0.35, 0.65, clamp01(pOf(s.angle)))
        s.m.fill(M); s.mv.fill(0); s.g.fill(M); s.gv.fill(0)
        for (let i = 0; i < DOT_COUNT; i++) s.heat[i] = dotTarget(i, s.angle)
        s.tint = clamp01(pOf(s.angle))
        s.dir = 0
        return
      }
      const [w0, z] = s.held ? SPRING_HELD : SPRING_FREE
      const a = -w0 * w0 * (s.angle - s.target) - 2 * z * w0 * s.vel
      s.vel += a * dt
      s.angle += s.vel * dt
      const p = clamp01(pOf(s.angle))
      // The picture starts to change early in a turn, whichever way it goes.
      const want = s.vel > 40 ? 1 : s.vel < -40 ? -1 : 0
      s.dir += (want - s.dir) * (1 - Math.exp(-dt / 0.05))
      const M = morphTarget(p, s.dir)
      const tip = rad(s.angle)
      const tx = Math.sin(tip) * 9, ty = -Math.cos(tip) * 9 // pointer tip in grid cells
      for (let i = 0; i < PARTICLES.length; i++) {
        const q = PARTICLES[i]
        const m = s.m[i]
        const px = q.mx + (q.sx - q.mx) * m, py = q.my + (q.sy - q.my) * m
        const dist = Math.min(1, Math.hypot(px - tx, py - ty) / 17)
        // Stage one: a critically damped lag whose speed depends on the distance to the pointer, so
        // the change starts beside the pointer and rolls across the picture.
        const w = PIXEL_FAST + (PIXEL_SLOW - PIXEL_FAST) * dist
        s.gv[i] += (-w * w * (s.g[i] - M) - 2 * w * s.gv[i]) * dt
        s.g[i] += s.gv[i] * dt
        // Stage two: the pixel itself springs after it with a little give.
        const acc2 = -PIXEL_HOP * PIXEL_HOP * (m - s.g[i]) - 2 * PIXEL_DAMP * PIXEL_HOP * s.mv[i]
        s.mv[i] += acc2 * dt
        s.m[i] += s.mv[i] * dt
      }
      s.tint += (p - s.tint) * (1 - Math.exp(-dt / TINT_LAG))
      const fade = Math.exp(-dt / DOT_FADE)
      for (let i = 0; i < DOT_COUNT; i++) s.heat[i] = Math.max(dotTarget(i, s.angle), s.heat[i] * fade)
    }

    const isSettled = () => {
      const s = sim.current, L = live.current
      if (L.demo && !L.reduced) return false
      if (s.held && L.progress === undefined) return false
      if (s.settleAt || s.requested) return false
      if (Math.abs(s.vel) > 0.02 || Math.abs(s.angle - s.target) > 0.01) return false
      const M = morphTarget(clamp01(pOf(s.angle)), s.dir)
      if (Math.abs(s.dir) > 0.001) return false
      for (let i = 0; i < PARTICLES.length; i++) if (Math.abs(s.m[i] - M) > 0.0005 || Math.abs(s.mv[i]) > 0.002 || Math.abs(s.g[i] - M) > 0.0005) return false
      for (let i = 0; i < DOT_COUNT; i++) if (Math.abs(s.heat[i] - dotTarget(i, s.angle)) > 0.002) return false
      if (Math.abs(s.tint - clamp01(pOf(s.angle))) > 0.0005) return false
      return true
    }

    const frame = (now: number) => {
      raf = 0
      const dt = last ? Math.min(0.1, (now - last) / 1000) : 1 / 60
      last = now
      acc += dt
      while (acc >= STEP) { step(STEP, now); acc -= STEP }
      commitIfResting(now)
      const p = clamp01(pOf(sim.current.angle))
      if (Math.abs(p - lastP) > 1e-5) { lastP = p; live.current.onProgress?.(p) }
      draw()
      if (!isSettled() && visible && onScreen) raf = requestAnimationFrame(frame)
      else { running = false; last = 0; acc = 0 }
    }

    const draw = () => {
      const s = sim.current, L = live.current
      const W = canvas.clientWidth, H = canvas.clientHeight
      if (!W || !H) return
      const dpr = Math.min(3, window.devicePixelRatio || 1)
      const bw = Math.round(W * dpr), bh = Math.round(H * dpr)
      if (canvas.width !== bw || canvas.height !== bh) { canvas.width = bw; canvas.height = bh }
      const u = (Math.min(W, H) / STAGE) * dpr
      const ox = (W * dpr) / 2, oy = (H * dpr) / 2 + CY_OFF * u
      ctx.setTransform(1, 0, 0, 1, 0, 0)
      ctx.clearRect(0, 0, bw, bh)
      ctx.setTransform(u, 0, 0, u, ox, oy) // knob centre is 0,0; one unit is one reference pixel
      const p = clamp01(pOf(s.angle))
      const accent = mix(L.nightColor, L.dayColor, p)
      // The backdrop tint follows the knob frame by frame.
      const root = rootRef.current
      const tint = L.scene ? mix(L.nightBackground, L.dayBackground, s.tint) : ""
      if (root && root.dataset.tint !== tint) { root.dataset.tint = tint; root.style.background = tint }
      const ang = rad(s.angle)
      const sinA = Math.sin(ang), cosA = Math.cos(ang)

      // Ambient haze around the knob (scene only).
      if (L.scene) {
        const g = ctx.createRadialGradient(0, -20, 120, 0, -20, 300)
        g.addColorStop(0, mix(L.nightColor, L.dayColor, p, 0.11 - 0.06 * p))
        g.addColorStop(1, mix(L.nightColor, L.dayColor, p, 0))
        ctx.fillStyle = g
        ctx.fillRect(-STAGE, -STAGE, STAGE * 2, STAGE * 2)
      }

      // The glow travels with the pointer along the scale.
      const gx = sinA * R_DOTS, gy = -cosA * R_DOTS
      // Falloff measured on the reference: strength * e^(-r / reach), reach 85 at night and 64 by day.
      const reach = 85 - 15 * p
      const gr = reach * 3
      const gs = 0.62 + 0.38 * p
      const glow = ctx.createRadialGradient(gx, gy, 0, gx, gy, gr)
      for (const f of [0, 0.06, 0.14, 0.25, 0.38, 0.52, 0.68, 0.84]) glow.addColorStop(f, mix(L.nightColor, L.dayColor, p, gs * Math.exp(-f * 3)))
      glow.addColorStop(1, mix(L.nightColor, L.dayColor, p, 0))
      ctx.fillStyle = glow
      ctx.fillRect(gx - gr, gy - gr, gr * 2, gr * 2)
      // Hot core around the lit dot.
      const coreR = 26 + 6 * p
      const core = ctx.createRadialGradient(gx, gy, 0, gx, gy, coreR)
      core.addColorStop(0, mix(L.nightColor, L.dayColor, p, 0.55 + 0.35 * p))
      core.addColorStop(0.5, mix(L.nightColor, L.dayColor, p, 0.2 + 0.25 * p))
      core.addColorStop(1, mix(L.nightColor, L.dayColor, p, 0))
      ctx.fillStyle = core
      ctx.fillRect(gx - coreR, gy - coreR, coreR * 2, coreR * 2)

      // Scale dots; each lights as the pointer passes and fades behind it.
      const sf = s.tint // surfaces follow the trailing tint, the accent follows the pointer
      const dotBase = mix(NIGHT_DOT, DAY_DOT, sf)
      for (let i = 0; i < DOT_COUNT; i++) {
        const a = rad(-((DOT_COUNT - 1) / 2) * DOT_STEP + i * DOT_STEP)
        const x = Math.sin(a) * R_DOTS, y = -Math.cos(a) * R_DOTS
        const h = s.heat[i]
        if (h > 0.02) {
          const halo = ctx.createRadialGradient(x, y, 0, x, y, DOT_R * 3.2)
          halo.addColorStop(0, mix(L.nightColor, L.dayColor, p, 0.55 * h))
          halo.addColorStop(1, mix(L.nightColor, L.dayColor, p, 0))
          ctx.fillStyle = halo
          ctx.beginPath(); ctx.arc(x, y, DOT_R * 3.2, 0, Math.PI * 2); ctx.fill()
        }
        ctx.fillStyle = mixRGBA(dotBase, accent, h * h * (3 - 2 * h))
        ctx.beginPath(); ctx.arc(x, y, DOT_R, 0, Math.PI * 2); ctx.fill()
      }

      // Bezel with its soft shadow.
      ctx.save()
      ctx.shadowColor = mix(NIGHT_SHADOW, DAY_SHADOW, sf, 0.55 - 0.2 * sf)
      ctx.shadowBlur = (22 - 8 * sf) * u
      ctx.shadowOffsetY = 3 * u
      const bez = ctx.createRadialGradient(0, 0, R_FACE, 0, 0, R_BEZEL)
      bez.addColorStop(0, mix(NIGHT_BEZEL, DAY_BEZEL, sf))
      bez.addColorStop(0.75, mix(NIGHT_BEZEL, DAY_BEZEL, sf))
      bez.addColorStop(1, mix(NIGHT_BEZEL, DAY_BG, sf, 1))
      ctx.fillStyle = bez
      ctx.beginPath(); ctx.arc(0, 0, R_BEZEL, 0, Math.PI * 2); ctx.fill()
      ctx.restore()
      // A lit lip on the bezel's upper edge.
      const lip = ctx.createLinearGradient(0, -R_BEZEL, 0, R_BEZEL)
      lip.addColorStop(0, mix(NIGHT_BEZEL, "#eeede9", sf, 0.9 * sf))
      lip.addColorStop(0.5, mix(NIGHT_BEZEL, "#eeede9", sf, 0))
      ctx.strokeStyle = lip
      ctx.lineWidth = 1.4
      ctx.beginPath(); ctx.arc(0, 0, R_BEZEL - 0.8, 0, Math.PI * 2); ctx.stroke()

      // Face.
      const face = ctx.createLinearGradient(0, -R_FACE, 0, R_FACE)
      face.addColorStop(0, mix(NIGHT_FACE_TOP, DAY_FACE_TOP, sf))
      face.addColorStop(1, mix(NIGHT_FACE_BOTTOM, DAY_FACE_BOTTOM, sf))
      ctx.fillStyle = face
      ctx.beginPath(); ctx.arc(0, 0, R_FACE, 0, Math.PI * 2); ctx.fill()
      // Soft sheen on the face, brightest a little above the centre.
      const sheen = ctx.createRadialGradient(-10, -40, 0, 0, -10, R_FACE)
      sheen.addColorStop(0, mix(NIGHT_FACE_TOP, "#ffffff", sf, 0.1 + 0.55 * sf))
      sheen.addColorStop(1, mix(NIGHT_FACE_TOP, "#ffffff", sf, 0))
      ctx.fillStyle = sheen
      ctx.beginPath(); ctx.arc(0, 0, R_FACE, 0, Math.PI * 2); ctx.fill()
      // Fine ridges round the rim; they turn with the knob.
      const tg = ctx.createLinearGradient(0, -R_FACE, 0, R_FACE)
      tg.addColorStop(0, mix(NIGHT_TICK, DAY_TICK, sf, 0.95))
      tg.addColorStop(1, mix(NIGHT_TICK, DAY_TICK, sf, 0.5 + 0.4 * sf))
      ctx.strokeStyle = tg
      ctx.lineWidth = 2.3
      ctx.lineCap = "butt"
      ctx.beginPath()
      for (let i = 0; i < TICKS; i++) {
        const a = ang + (i / TICKS) * Math.PI * 2
        const sx = Math.sin(a), cy0 = -Math.cos(a)
        ctx.moveTo(sx * R_TICK_IN, cy0 * R_TICK_IN)
        ctx.lineTo(sx * R_TICK_OUT, cy0 * R_TICK_OUT)
      }
      ctx.stroke()
      // By day each ridge catches light on one flank.
      if (sf > 0.02) {
        ctx.strokeStyle = mix(DAY_FACE_TOP, "#ffffff", sf, 0.85 * sf)
        ctx.lineWidth = 1.3
        ctx.beginPath()
        for (let i = 0; i < TICKS; i++) {
          const a = ang + ((i + 0.42) / TICKS) * Math.PI * 2
          const sx = Math.sin(a), cy0 = -Math.cos(a)
          ctx.moveTo(sx * R_TICK_IN, cy0 * R_TICK_IN)
          ctx.lineTo(sx * R_TICK_OUT, cy0 * R_TICK_OUT)
        }
        ctx.stroke()
      }
      // Rim shading: a dark hairline where the face meets the bezel.
      ctx.strokeStyle = mix("#000000", "#b9b6ae", sf, 0.45)
      ctx.lineWidth = 1.5
      ctx.beginPath(); ctx.arc(0, 0, R_FACE - 0.5, 0, Math.PI * 2); ctx.stroke()

      // Pointer bar.
      ctx.strokeStyle = accent
      ctx.lineWidth = BAR_W
      ctx.lineCap = "round"
      ctx.beginPath()
      ctx.moveTo(sinA * (R_BAR_IN + BAR_W / 2), -cosA * (R_BAR_IN + BAR_W / 2))
      ctx.lineTo(sinA * (R_BAR_OUT - BAR_W / 2), -cosA * (R_BAR_OUT - BAR_W / 2))
      ctx.stroke()

      // Pixels: each one flies from its moon cell to its sun cell and recolours on the way.
      for (let i = 0; i < PARTICLES.length; i++) {
        const q = PARTICLES[i]
        const m = s.m[i]
        const mc = clamp01(m)
        const x = (q.mx + (q.sx - q.mx) * m) * CELL, y = (q.my + (q.sy - q.my) * m) * CELL
        const sz = CELL_SIZE * (1 - 0.1 * Math.sin(Math.PI * mc))
        // The colour turns with the lagged target, a beat before the pixel arrives.
        ctx.fillStyle = mixRGBA(MOON_COLORS[q.mt], SUN_COLORS[q.st], smooth(0.3, 0.7, s.g[i]))
        roundRect(ctx, x - sz / 2, y - sz / 2, sz, sz, 1.5)
      }

      // Focus ring in the knob's own style.
      if (L.focusRing) {
        ctx.strokeStyle = accent
        ctx.lineWidth = 3
        ctx.beginPath(); ctx.arc(0, 0, R_BEZEL + 7, 0, Math.PI * 2); ctx.stroke()
      }
    }

    const run = () => {
      if (!running) draw()
      if (running || !visible || !onScreen) return
      running = true
      raf = requestAnimationFrame(frame)
    }
    kickRef.current = run

    const onVis = () => { visible = !document.hidden; if (visible) run() }
    document.addEventListener("visibilitychange", onVis)
    const onMq = () => { live.current.reduced = !!mq?.matches; run() }
    mq?.addEventListener?.("change", onMq)
    let io: IntersectionObserver | null = null
    if (typeof IntersectionObserver !== "undefined") {
      io = new IntersectionObserver((e) => { onScreen = e[0]?.isIntersecting ?? true; if (onScreen) run() })
      io.observe(canvas)
    }
    run()
    return () => {
      kickRef.current = () => {}
      if (raf) cancelAnimationFrame(raf)
      document.removeEventListener("visibilitychange", onVis)
      mq?.removeEventListener?.("change", onMq)
      io?.disconnect()
    }
  }, [])

  // ─── Input ───────────────────────────────────────────────────────────────────────────────────
  const takeOver = () => { live.current.demo = false; sim.current.held = false }
  const drag = React.useRef(null as { id: number; last: number; raw: number; x0: number; y0: number; t0: number; moved: boolean } | null)
  const pointerAngle = (e: { clientX: number; clientY: number }) => {
    const r = rootRef.current!.getBoundingClientRect()
    const dx = e.clientX - (r.left + cx), dy = e.clientY - (r.top + cy)
    return { a: (Math.atan2(dx, -dy) * 180) / Math.PI, d: Math.hypot(dx, dy) }
  }
  const rubber = (a: number) => {
    if (a > A_LIGHT) return A_LIGHT + Math.min(14, (a - A_LIGHT) * 0.22)
    if (a < A_DARK) return A_DARK - Math.min(14, (A_DARK - a) * 0.22)
    return a
  }
  const toggle = () => {
    const s = sim.current
    s.settleAt = 0
    s.held = false
    s.target = angleOf(pOf(s.target) >= 0.5 ? 0 : 1)
    kick()
  }
  const nudge = (dp: number) => {
    const s = sim.current
    s.held = false
    s.target = angleOf(Math.min(1.08, Math.max(-0.08, pOf(s.target) + dp)))
    s.settleAt = performance.now() + 380
    kick()
  }

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (disabled || progress !== undefined || e.button > 0) return
    takeOver()
    const { a } = pointerAngle(e)
    drag.current = { id: e.pointerId, last: a, raw: sim.current.angle, x0: e.clientX, y0: e.clientY, t0: performance.now(), moved: false }
    try { e.currentTarget.setPointerCapture(e.pointerId) } catch {}
    sim.current.settleAt = 0
    setGrabbing(true)
  }
  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = drag.current
    if (!d || d.id !== e.pointerId) return
    if (!d.moved && Math.hypot(e.clientX - d.x0, e.clientY - d.y0) < 4) return
    d.moved = true
    const { a, d: dist } = pointerAngle(e)
    if (dist < 14 * k) return // too close to the centre to read an angle
    let delta = a - d.last
    if (delta > 180) delta -= 360
    if (delta < -180) delta += 360
    d.last = a
    d.raw += delta
    const s = sim.current
    s.held = true
    s.target = rubber(d.raw)
    kick()
  }
  const endDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = drag.current
    if (!d || d.id !== e.pointerId) return
    drag.current = null
    setGrabbing(false)
    const s = sim.current
    s.held = false
    if (!d.moved && performance.now() - d.t0 < 600 && e.type === "pointerup") { toggle(); return }
    const proj = pOf(s.angle) + (s.vel / (A_LIGHT - A_DARK)) * 0.12
    s.target = angleOf(proj >= 0.5 ? 1 : 0)
    kick()
  }
  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (disabled || progress !== undefined) return
    const k2 = e.key
    if (k2 === " " || k2 === "Enter") { e.preventDefault(); takeOver(); if (!e.repeat) toggle(); return }
    if (k2 === "ArrowRight" || k2 === "ArrowUp") { e.preventDefault(); takeOver(); nudge(0.34); return }
    if (k2 === "ArrowLeft" || k2 === "ArrowDown") { e.preventDefault(); takeOver(); nudge(-0.34); return }
    if (k2 === "Home" || k2 === "End") {
      e.preventDefault(); takeOver()
      const s = sim.current
      s.settleAt = 0; s.held = false; s.target = angleOf(k2 === "End" ? 1 : 0); kick()
    }
  }
  // Wheel needs a non-passive listener to keep the page from scrolling under the knob.
  React.useEffect(() => {
    const el = knobRef.current
    if (!el) return
    const onWheel = (e: WheelEvent) => {
      if (disabled || live.current.progress !== undefined) return
      e.preventDefault()
      takeOver()
      const unit = e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? 400 : 1
      const dy = (Math.abs(e.deltaY) > Math.abs(e.deltaX) ? e.deltaY : -e.deltaX) * unit
      nudge(Math.max(-0.3, Math.min(0.3, -dy / 420)))
    }
    el.addEventListener("wheel", onWheel, { passive: false })
    return () => el.removeEventListener("wheel", onWheel)
  }, [disabled])

  // First paint only; after that the frame loop owns the backdrop so it can follow the knob.
  const [bg] = React.useState(() => (scene ? (current === "light" ? dayBackground : nightBackground) : undefined))
  const knobD = 2 * R_BEZEL * k

  return (
    <div
      ref={rootRef}
      className={className}
      {...rest}
      style={{
        position: "relative",
        width: size ?? "100%",
        height: size ?? "100%",
        minHeight: size ? undefined : 360,
        overflow: "hidden",
        background: bg,
        WebkitTapHighlightColor: "transparent",
        ...style,
      }}
    >
      <canvas ref={canvasRef} aria-hidden="true" style={{ position: "absolute", inset: 0, width: "100%", height: "100%", display: "block", pointerEvents: "none" }} />
      <div
        ref={knobRef}
        role="switch"
        aria-checked={current === "light"}
        aria-label={label}
        aria-disabled={disabled || undefined}
        tabIndex={disabled ? -1 : 0}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onKeyDown={onKeyDown}
        // Synthetic clicks (assistive tech, element.click()) carry detail 0; pointer clicks are handled above.
        onClick={(e) => { if (e.detail === 0 && !disabled && progress === undefined) { takeOver(); toggle() } }}
        onFocus={(e) => { let v = true; try { v = e.currentTarget.matches(":focus-visible") } catch {} setFocusRing(v) }}
        onBlur={() => setFocusRing(false)}
        style={{
          position: "absolute",
          left: cx - knobD / 2,
          top: cy - knobD / 2,
          width: knobD,
          height: knobD,
          borderRadius: "50%",
          outline: "none",
          touchAction: "none",
          userSelect: "none",
          cursor: disabled ? "default" : grabbing ? "grabbing" : "grab",
        }}
      />
    </div>
  )
}

function morphTarget(p: number, dir: number): number {
  const shift = 0.06 * dir
  return smooth(0.35 - shift, 0.65 - shift, p)
}
function dotTarget(i: number, angle: number): number {
  const a = -((DOT_COUNT - 1) / 2) * DOT_STEP + i * DOT_STEP
  const d = Math.abs(a - angle) / DOT_STEP
  return d < 1 ? 1 - 0.62 * d * d * (3 - 2 * d) : Math.max(0, 0.38 * (1.6 - d) / 0.6)
}
function mixRGBA(a: string, b: string, t: number): string { return mix(a, b, t) }
function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath()
  if (typeof (ctx as any).roundRect === "function") (ctx as any).roundRect(x, y, w, h, r)
  else ctx.rect(x, y, w, h)
  ctx.fill()
}

export default DaylightDial
