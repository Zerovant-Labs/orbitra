/**
 * Policy `minimum` is compared with the quote minimum, which is in destination units: 7-decimal
 * Stellar units for inbound CCTP, 6-decimal message units on every other route.
 */
export function minimumDecimals(routes: readonly string[]): number {
  return routes.includes("cctp-sepolia-stellar-usdc-v1") ? 7 : 6;
}

/** Rescales an integer asset amount (caps, net) into `minimum` units, flooring, so the two compare. */
export function inMinimumUnits(amount: string, assetDecimals: number, routes: readonly string[]): string {
  const shift = minimumDecimals(routes) - assetDecimals;
  return shift >= 0 ? `${amount.trim()}${"0".repeat(shift)}` : amount.trim().slice(0, shift) || "0";
}

/** Form default: 0.99 USDC in the route's `minimum` units. */
export function defaultMinimum(routes: readonly string[]): string {
  return inMinimumUnits("990000", 6, routes);
}
