import { parseReceiptBundle, verifyReceipt, type OfflineReport, type ReceiptBundle } from "@orbitra/sdk";

export const MAX_BUNDLE_BYTES = 256 * 1024;

export type BundleCheck =
  | { kind: "INVALID"; reason: string }
  | { kind: "CHECKED"; bundle: ReceiptBundle; report: OfflineReport };

/** Offline only: the SDK integrity check, no network. */
export function checkBundle(text: string, now = new Date()): BundleCheck {
  try {
    const bundle = parseReceiptBundle(text);
    return { kind: "CHECKED", bundle, report: verifyReceipt(bundle, now.toISOString().replace(/\.\d{3}Z$/, "Z")) };
  } catch (e) {
    return { kind: "INVALID", reason: e instanceof Error ? e.message : "unreadable bundle" };
  }
}
