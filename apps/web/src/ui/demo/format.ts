/** Atomic units to a fixed-decimal string (no floating point). */
export function fmt(atomic: string, decimals: number): string {
  const padded = atomic.padStart(decimals + 1, "0");
  return `${padded.slice(0, padded.length - decimals)}.${padded.slice(padded.length - decimals)}`;
}

export function truncHash(s: string, n = 8): string {
  return s.length > n * 2 + 3 ? `${s.slice(0, n)}…${s.slice(-n)}` : s;
}
