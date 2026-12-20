import type { ReactNode } from "react";

export const ICON_PATHS: Record<string, string> = {
  arrow: "M5 12h14m-6-6 6 6-6 6",
  external: "M13 5h6v6m0-6-9 9m7 0v5H5V7h5",
  shield: "m12 3 8 3v6c0 4-3 7-8 9-5-2-8-5-8-9V6zm-3 9 2 2 4-4",
  transfer: "M3 7h16l-4-4m4 4-4 4M21 17H5l4-4m-4 4 4 4",
  checkcircle: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zm-5-10 3 3 6-6",
  recovery: "M3 12a9 9 0 1 1 9 9M3 5v7h7m2-5v5l3 2",
  audit: "M7 3h10v4H7zm-2 2H3v16h18V5h-2M7 12h10m-10 4h7",
  moon: "M20 15a8 8 0 0 1-11-11 9 9 0 1 0 11 11z",
  sun: "M12 3v2m0 14v2M3 12h2m14 0h2M5.6 5.6l1.5 1.5m9.8 9.8 1.5 1.5M5.6 18.4l1.5-1.5m9.8-9.8 1.5-1.5M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8z",
  menu: "M4 6h16M4 12h16M4 18h16",
  close: "m6 6 12 12M18 6 6 18",
  lock: "M6 11h12v10H6zm2 0V7a4 4 0 0 1 8 0v4",
  clock: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zm0-15v5l4 2",
  refresh: "M21 12a9 9 0 0 1-16 6m-2-6A9 9 0 0 1 19 6m-1-4v5h-5M6 22v-5h5",
  book: "M4 4h7a3 3 0 0 1 1 2 3 3 0 0 1 1-2h7v15h-7l-1 2-1-2H4zM12 6v15",
  play: "m7 4 13 8-13 8z",
  search: "M10.5 17.5a7 7 0 1 0 0-14 7 7 0 0 0 0 14zm5-2 5 5",
  spark: "m12 2 2.7 7.3L22 12l-7.3 2.7L12 22l-2.7-7.3L2 12l7.3-2.7z",
};

export function Icon({ name, size = 17 }: { name: string; size?: number }) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={ICON_PATHS[name] ?? ICON_PATHS.spark} />
    </svg>
  );
}

const COIN_LABEL: Record<string, string> = {
  USDC: "$",
  ORBLZ: "LZ",
  ORBAX: "AX",
  STELLAR: "\u2733",
  SEPOLIA: "\u25C7",
};

export function Coin({ symbol }: { symbol: string }) {
  const key = symbol.toUpperCase();
  return (
    <span className={`coin ${symbol.toLowerCase()}`}>{COIN_LABEL[key] ?? symbol.slice(0, 2)}</span>
  );
}

export function Pill({ tone = "", children }: { tone?: string; children: ReactNode }) {
  return (
    <span className={`pill ${tone}`.trim()}>
      <i className="dot" aria-hidden="true" />
      {children}
    </span>
  );
}

export function ChainBadge({ name }: { name: string }) {
  return (
    <span className="routebadge">
      <Coin symbol={name} />
      {name}
    </span>
  );
}
