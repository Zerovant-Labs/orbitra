/** Policy `minimum` is in 6-decimal message units on every route, unlike the other 7-decimal Stellar caps. */
export const MINIMUM_DECIMALS = 6;

/** Rescales an integer `minimum` to the asset's atomic units so it compares with the caps. */
export function minimumInAssetUnits(minimum: string, assetDecimals: number): string {
  return `${minimum.trim()}${"0".repeat(assetDecimals - MINIMUM_DECIMALS)}`;
}
