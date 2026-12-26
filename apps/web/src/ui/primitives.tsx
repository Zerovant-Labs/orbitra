"use client";

/*
 * Tallyrail UI primitives (React ports of the reference helpers in 01-core-views.js).
 * All markup uses the reference classes from app/orbitra-ui.css.
 *
 * Stable API (import from "../primitives" inside src/ui/views/*):
 *   Icon({name,size?})                       svg icon; names in ICON_NAMES (unknown -> "spark")
 *   Button({variant?,size?,...button props}) variant: "default"|"primary"|"ghost"|"danger"; size: "md"|"s"
 *   ButtonLink({href,variant?,size?})        next/link styled as .btn
 *   IconButton({icon,label,...})             .btn.icon.ghost with aria-label + title
 *   Pill({tone?,children,dot?})              tone: ""|"success"|"warn"|"error"|"info"|"brand"
 *   StatusBadge({status})                    canonical Status/ClaimState/PolicyState string -> toned Pill
 *   statusTone(status)                       -> "success"|"error"|"warn"|"info"
 *   Card({className?,as?,children}) / CardHead({title,action?})
 *   Stat({label,value,foot,icon})            .card.app-stat metric tile
 *   Kv({label,children})                     .kv row
 *   Table({heads,rows,label})                .table-scroll wrapper; rows are ReactNode[][]
 *   Empty({title,description,icon?,action?}) .empty block
 *   AlertBox({title,tone?,children})         .alert (tone: ""|"success"|"warn"|"error")
 *   Coin({symbol}) / Asset({symbol}) / Chain({name})  token + chain badges
 *   RouteArrow({from,to})
 *   Toolbar({children}) / ToolbarSpacer
 *   Field({label,htmlFor,help?,full?,children})  .field wrapper
 *   FlowSteps({steps,active,done?})          .flow-steps progress strip
 *   Mono({children}) / Num({children})       monospace helpers
 *   Dialog({open,onClose,title,titleId?,titleRef?,footer?,children,closeOnEscape?}) native <dialog>
 *   Toast({message,tone?,onDismiss?})        .toast.show
 *   ThemeToggle()                            toggles data-theme on <html>, localStorage "orb-theme"
 *   Brand()                                  logo mark + wordmark linking to "/"
 */

import Link from "next/link";
import {
  useEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type ReactNode,
  type Ref,
  isValidElement,
} from "react";

/* ------------------------------ icons ------------------------------ */

export const ICONS = {
  arrow: "M5 12h14m-6-6 6 6-6 6",
  external: "M13 5h6v6m0-6-9 9m7 0v5H5V7h5",
  home: "M3 10 12 3l9 7v10h-6v-6H9v6H3z",
  grid: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
  wallet: "M3 6h17v14H3zM3 6V4h14v2m3 5h-6v5h6",
  shield: "m12 3 8 3v6c0 4-3 7-8 9-5-2-8-5-8-9V6zm-3 9 2 2 4-4",
  users:
    "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2m20 0v-2a4 4 0 0 0-3-3.87M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zm8-8a4 4 0 0 1 0 8",
  transfer: "M3 7h16l-4-4m4 4-4 4M21 17H5l4-4m-4 4 4 4",
  check: "m5 12 4 4L19 6",
  checkcircle: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zm-5-10 3 3 6-6",
  recovery: "M3 12a9 9 0 1 1 9 9M3 5v7h7m2-5v5l3 2",
  ledger: "M4 4h16v16H4zm4 0v16m3-12h6m-6 4h6m-6 4h6",
  audit: "M7 3h10v4H7zm-2 2H3v16h18V5h-2M7 12h10m-10 4h7",
  settings:
    "M12 3v3m0 12v3M3 12h3m12 0h3M5.6 5.6l2.1 2.1m8.6 8.6 2.1 2.1M5.6 18.4l2.1-2.1m8.6-8.6 2.1-2.1M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8z",
  plus: "M12 5v14M5 12h14",
  search: "M10.5 17.5a7 7 0 1 0 0-14 7 7 0 0 0 0 14zm5-2 5 5",
  moon: "M20 15a8 8 0 0 1-11-11 9 9 0 1 0 11 11z",
  sun: "M12 3v2m0 14v2M3 12h2m14 0h2M5.6 5.6l1.5 1.5m9.8 9.8 1.5 1.5M5.6 18.4l1.5-1.5m9.8-9.8 1.5-1.5M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8z",
  menu: "M4 6h16M4 12h16M4 18h16",
  close: "m6 6 12 12M18 6 6 18",
  chevron: "m8 10 4 4 4-4",
  folder: "M3 5h7l2 3h9v12H3z",
  code: "m9 6-6 6 6 6m6-12 6 6-6 6",
  clock: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zm0-15v5l4 2",
  alert: "M12 3 2 21h20zM12 9v5m0 3v1",
  lock: "M6 11h12v10H6zm2 0V7a4 4 0 0 1 8 0v4",
  link: "M10 13a4 4 0 0 0 6 0l4-4a4 4 0 0 0-6-6l-2 2m2 6a4 4 0 0 0-6 0l-4 4a4 4 0 0 0 6 6l2-2",
  copy: "M8 8h12v12H8zM16 8V4H4v12h4",
  download: "M12 3v12m-5-5 5 5 5-5M4 17v4h16v-4",
  refresh: "M21 12a9 9 0 0 1-16 6m-2-6A9 9 0 0 1 19 6m-1-4v5h-5M6 22v-5h5",
  book: "M4 4h7a3 3 0 0 1 1 2 3 3 0 0 1 1-2h7v15h-7l-1 2-1-2H4zM12 6v15",
  activity: "M2 12h5l3-8 4 16 3-8h5",
  spark: "m12 2 2.7 7.3L22 12l-7.3 2.7L12 22l-2.7-7.3L2 12l7.3-2.7z",
  layers: "m12 3 10 5-10 5L2 8zm-10 9 10 5 10-5M2 16l10 5 10-5",
  chart: "M3 3v18h18M7 16l4-5 4 2 5-7",
  pause: "M8 5v14m8-14v14",
  play: "m7 4 13 8-13 8z",
} as const;

export type IconName = keyof typeof ICONS;
export const ICON_NAMES = Object.keys(ICONS) as IconName[];

export function Icon({ name, size = 17 }: { name: IconName | string; size?: number }) {
  const d = (ICONS as Record<string, string>)[name] ?? ICONS.spark;
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={d} />
    </svg>
  );
}

/* ------------------------------ buttons ------------------------------ */

export type ButtonVariant = "default" | "primary" | "ghost" | "danger";
export type ButtonSize = "md" | "s";

export function btnClass(variant: ButtonVariant = "default", size: ButtonSize = "md", extra = ""): string {
  return ["btn", variant === "default" ? "" : variant, size === "s" ? "s" : "", extra]
    .filter(Boolean)
    .join(" ");
}

export function Button({
  variant = "default",
  size = "md",
  className = "",
  type = "button",
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: ButtonVariant; size?: ButtonSize }) {
  // eslint-disable-next-line react/button-has-type
  return <button type={type} className={btnClass(variant, size, className)} {...rest} />;
}

export function ButtonLink({
  href,
  variant = "default",
  size = "md",
  className = "",
  children,
  ...rest
}: {
  href: string;
  variant?: ButtonVariant;
  size?: ButtonSize;
  className?: string;
  children: ReactNode;
} & Omit<React.AnchorHTMLAttributes<HTMLAnchorElement>, "href" | "className">) {
  return (
    <Link href={href} className={btnClass(variant, size, className)} {...rest}>
      {children}
    </Link>
  );
}

export function IconButton({
  icon,
  label,
  className = "",
  ...rest
}: { icon: IconName | string; label: string } & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children">) {
  return (
    <button
      type="button"
      className={`btn icon ghost ${className}`.trim()}
      aria-label={label}
      title={label}
      {...rest}
    >
      <Icon name={icon} size={18} />
    </button>
  );
}

/* ------------------------------ pills / status ------------------------------ */

export type PillTone = "" | "success" | "warn" | "error" | "info" | "brand";

export function Pill({ tone = "", dot = true, children }: { tone?: PillTone; dot?: boolean; children: ReactNode }) {
  return (
    <span className={`pill ${tone}`.trim()}>
      {dot ? <i className="dot" aria-hidden="true" /> : null}
      {children}
    </span>
  );
}

export function statusTone(status: string): "success" | "error" | "warn" | "info" {
  if (/COMPLETED|RECLAIMED|ACTIVE|VERIFIED|READY|DELIVERED|AUTHORIZED|LINKED|BALANCED|CLAIMED/.test(status)) return "success";
  if (/DENIED|FAILED|REVOKED|ERROR|BLOCKED|REJECTED|CANCELLED|EXPIRED|REQUIRED/.test(status) && !/ACTION_PENDING/.test(status)) {
    return /RECONCILIATION_REQUIRED/.test(status) ? "warn" : "error";
  }
  if (/RECOVERABLE|AWAITING|PENDING|DELAYED|HOLD|SUBMISSION_UNKNOWN|UNKNOWN|PAUSED/.test(status)) return "warn";
  return "info";
}

export function StatusBadge({ status }: { status: string }) {
  return <Pill tone={statusTone(status)}>{status.replaceAll("_", " ")}</Pill>;
}

/* ------------------------------ cards / data ------------------------------ */

export function Card({
  className = "",
  as: Tag = "section",
  children,
  ...rest
}: {
  className?: string;
  as?: "section" | "div" | "article" | "aside";
  children: ReactNode;
} & Omit<React.HTMLAttributes<HTMLElement>, "className">) {
  return (
    <Tag className={`card ${className}`.trim()} {...rest}>
      {children}
    </Tag>
  );
}

export function CardHead({ title, action }: { title: ReactNode; action?: ReactNode }) {
  return (
    <div className="card-heading">
      <h3>{title}</h3>
      {action}
    </div>
  );
}

export function Stat({
  label,
  value,
  foot,
  icon,
}: {
  label: ReactNode;
  value: ReactNode;
  foot?: ReactNode;
  icon: IconName | string;
}) {
  return (
    <Card className="app-stat">
      <div className="card-heading">
        <span className="metric-label">{label}</span>
        <span className="iconbox">
          <Icon name={icon} size={17} />
        </span>
      </div>
      <div className="metric">{value}</div>
      {foot ? <div className="metric-foot">{foot}</div> : null}
    </Card>
  );
}

export function Kv({ label, children }: { label: ReactNode; children: ReactNode }) {
  return (
    <div className="kv">
      <span>{label}</span>
      <span>{children}</span>
    </div>
  );
}

function isNumberCell(cell: ReactNode): boolean {
  if (typeof cell === "number") return true;
  if (isValidElement<{ children?: ReactNode }>(cell)) return isNumberCell(cell.props.children);
  return typeof cell === "string" && /^-?\d[\d,]*(\.\d+)?$/.test(cell);
}

export function Table({
  heads,
  rows,
  label = "Data table",
}: {
  heads: ReactNode[];
  rows: ReactNode[][];
  label?: string;
}) {
  // Columns that hold only numbers are right-aligned, header included.
  const num = heads.map((_, c) => rows.length > 0 && rows.every((r) => isNumberCell(r[c])));
  return (
    <div className="table-scroll" tabIndex={0} role="region" aria-label={label}>
      <table>
        <thead>
          <tr>
            {heads.map((h, i) => (
              <th key={i} scope="col" className={num[i] ? "num" : undefined}>
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, r) => (
            <tr key={r}>
              {row.map((cell, c) => (
                <td key={c} className={num[c] ? "num" : undefined}>{cell}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function Empty({
  title,
  description,
  icon = "folder",
  action,
}: {
  title: ReactNode;
  description?: ReactNode;
  icon?: IconName | string;
  action?: ReactNode;
}) {
  return (
    <div className="empty">
      <div className="iconbox">
        <Icon name={icon} size={23} />
      </div>
      <h3>{title}</h3>
      {description ? <p>{description}</p> : null}
      {action}
    </div>
  );
}

export function AlertBox({
  title,
  tone = "",
  children,
  role = "status",
}: {
  title: ReactNode;
  tone?: "" | "success" | "warn" | "error";
  children?: ReactNode;
  role?: "status" | "alert";
}) {
  const ic = tone === "success" ? "checkcircle" : tone === "warn" || tone === "error" ? "alert" : "activity";
  return (
    <div className={`alert ${tone}`.trim()} role={role}>
      <Icon name={ic} size={19} />
      <div>
        <b>{title}</b>
        {children ? <p>{children}</p> : null}
      </div>
    </div>
  );
}

const STATUS_NOTICE: Record<"stale" | "interrupted" | "recovery" | "denied", { title: string; tone: "warn" | "error" | ""; role: "status" | "alert" }> = {
  stale: { title: "Data may be stale", tone: "warn", role: "status" },
  interrupted: { title: "Checking the original transaction", tone: "warn", role: "status" },
  recovery: { title: "Recovery in progress", tone: "", role: "status" },
  denied: { title: "Access denied", tone: "error", role: "alert" },
};

/** Shared stale / interrupted / recovery / denied feedback. Interrupted always states resend is disabled. */
export function StatusNotice({
  kind,
  children,
  nextStep,
}: {
  kind: keyof typeof STATUS_NOTICE;
  children?: ReactNode;
  nextStep?: ReactNode;
}) {
  const c = STATUS_NOTICE[kind];
  return (
    <AlertBox title={c.title} tone={c.tone} role={c.role}>
      {children}
      {kind === "interrupted" ? " Resend, release and replacement are disabled until the original is resolved." : null}
      {nextStep ? <> {nextStep}</> : null}
    </AlertBox>
  );
}

/* ------------------------------ coins / chains ------------------------------ */

const COIN_GLYPH: Record<string, string> = {
  USDC: "$",
  ORBLZ: "LZ",
  ORBAX: "AX",
  STELLAR: "\u2733",
  SEPOLIA: "\u25C7",
  XLM: "\u2733",
};

export function Coin({ symbol }: { symbol: string }) {
  const key = symbol.toUpperCase();
  return <span className={`coin ${symbol.toLowerCase()}`}>{COIN_GLYPH[key] ?? symbol.slice(0, 2)}</span>;
}

export function Asset({ symbol }: { symbol: string }) {
  return (
    <span className="asset">
      <Coin symbol={symbol} />
      {symbol}
    </span>
  );
}

/** Chain badge. Accepts "Stellar"/"Sepolia" or CAIP ids ("stellar:testnet", "eip155:11155111"). */
export function Chain({ name }: { name: string }) {
  const label = name.startsWith("stellar") ? "Stellar" : name.startsWith("eip155") ? "Sepolia" : name;
  return (
    <span className="routebadge">
      <Coin symbol={label.toUpperCase()} />
      {label}
    </span>
  );
}

export function RouteArrow({ from, to }: { from: string; to: string }) {
  return (
    <span className="flex wraprow" style={{ gap: 8 }}>
      <Chain name={from} />
      <Icon name="arrow" size={15} />
      <Chain name={to} />
    </span>
  );
}

/* ------------------------------ layout helpers ------------------------------ */

export function Toolbar({ children, ...rest }: { children: ReactNode } & React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div className="toolbar" {...rest}>
      {children}
    </div>
  );
}

export function ToolbarSpacer() {
  return <span className="spacer" />;
}

export function Field({
  label,
  htmlFor,
  help,
  full = false,
  children,
}: {
  label: ReactNode;
  htmlFor?: string;
  help?: ReactNode;
  full?: boolean;
  children: ReactNode;
}) {
  return (
    <div className={`field ${full ? "full" : ""}`.trim()}>
      <label htmlFor={htmlFor}>{label}</label>
      {children}
      {help ? <span className="help">{help}</span> : null}
    </div>
  );
}

export function FlowSteps({
  steps,
  active = 0,
  done = 0,
}: {
  steps: string[];
  active?: number;
  /** Steps with index < done render as completed. */
  done?: number;
}) {
  return (
    <div className="flow-steps">
      {steps.map((s, i) => (
        <div key={s} className={`flowstep ${i < done ? "done" : i === active ? "active" : ""}`.trim()}>
          {i < done ? "\u2713 " : ""}
          {s}
        </div>
      ))}
    </div>
  );
}

export function Mono({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <span className={`mono ${className}`.trim()}>{children}</span>;
}

export function Num({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <span className={`num ${className}`.trim()}>{children}</span>;
}

export function Brand({ href = "/" }: { href?: string }) {
  return (
    <Link href={href} className="brand">
      <span className="mark" aria-hidden="true" />
      <span>
        tallyrail<span className="accent">.</span>
      </span>
    </Link>
  );
}

/* ------------------------------ dialog ------------------------------ */

export function Dialog({
  open,
  onClose,
  title,
  titleId = "modal-title",
  titleRef,
  footer,
  children,
  closeOnEscape = true,
  headExtra,
  suspended = false,
}: {
  open: boolean;
  onClose: () => void;
  title: ReactNode;
  titleId?: string;
  titleRef?: Ref<HTMLHeadingElement>;
  footer?: ReactNode;
  children: ReactNode;
  closeOnEscape?: boolean;
  headExtra?: ReactNode;
  suspended?: boolean;
}) {
  const ref = useRef<HTMLDialogElement | null>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (open && !suspended && !el.open) {
      el.showModal();
    } else if ((!open || suspended) && el.open) {
      el.close();
    }
  }, [open, suspended]);

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onCancel={(e) => {
        e.preventDefault();
        if (closeOnEscape && !suspended) onClose();
      }}
      onClose={() => {
        if (open && !suspended) onClose();
      }}
    >
      {open ? (
        <>
          <div className="dialog-head between">
            <h3 id={titleId} ref={titleRef} tabIndex={-1}>
              {title}
            </h3>
            <div className="flex" style={{ gap: 8 }}>
              {headExtra}
              <IconButton icon="close" label="Close dialog" onClick={onClose} />
            </div>
          </div>
          <div className="dialog-body">{children}</div>
          {footer ? <div className="dialog-foot">{footer}</div> : null}
        </>
      ) : null}
    </dialog>
  );
}

/* ------------------------------ toast ------------------------------ */

export function Toast({
  message,
  tone = "success",
  onDismiss,
}: {
  message: ReactNode;
  tone?: "success" | "error";
  onDismiss?: () => void;
}) {
  // The reference hides its toast after 4200ms; errors stay until dismissed.
  useEffect(() => {
    if (!onDismiss || tone === "error") return;
    const id = window.setTimeout(onDismiss, 4200);
    return () => window.clearTimeout(id);
  }, [message, tone, onDismiss]);
  return (
    <div className={`toast show ${tone === "error" ? "error" : ""}`.trim()} role={tone === "error" ? "alert" : "status"}>
      <span>{message}</span>
      {onDismiss ? (
        <button type="button" className="btn s ghost" onClick={onDismiss}>
          Dismiss
        </button>
      ) : null}
    </div>
  );
}

/* ------------------------------ theme ------------------------------ */

export function applyTheme(next: "ember" | "light") {
  const resolved = next === "ember" ? "ember" : "light";
  document.documentElement.dataset.theme = resolved;
  try {
    localStorage.setItem("orbitra-hero-light", resolved);
    localStorage.setItem("orb-theme", resolved);
  } catch {
    /* storage unavailable */
  }
  window.dispatchEvent(new CustomEvent("orbitra-theme-change", { detail: resolved }));
}

/** Theme change as a circle that opens from the button; instant where unsupported or motion is reduced. */
function revealTheme(next: "ember" | "light", from: Element) {
  const doc = document as Document & { startViewTransition?: (cb: () => void) => { ready: Promise<void> } };
  if (!doc.startViewTransition || window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    applyTheme(next);
    return;
  }
  const box = from.getBoundingClientRect();
  const x = box.left + box.width / 2;
  const y = box.top + box.height / 2;
  const r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  doc
    .startViewTransition(() => applyTheme(next))
    .ready.then(() => {
      document.documentElement.animate(
        { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${r}px at ${x}px ${y}px)`] },
        { duration: 700, easing: "cubic-bezier(.65,0,.25,1)", pseudoElement: "::view-transition-new(root)" },
      );
    })
    .catch(() => {});
}

export function ThemeToggle() {
  const [light, setLight] = useState(true);
  useEffect(() => {
    const read = () => setLight(document.documentElement.dataset.theme === "light");
    read();
    const observer = new MutationObserver(read);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => observer.disconnect();
  }, []);
  const label = light ? "Switch to dark theme" : "Switch to light theme";
  return (
    <button type="button" className="theme-btn" data-action="theme" aria-label={label} title={label} onClick={(e) => revealTheme(light ? "ember" : "light", e.currentTarget)}>
      <Icon name={light ? "moon" : "sun"} />
    </button>
  );
}
