/** Pure rules for /app/recovery. The API flags are the authority; these only narrow them. */

import { SEPOLIA_RPC_URL } from "../../submit-xdr.ts";

export const RECOVERY_RPC_URL = SEPOLIA_RPC_URL;

const REASONS: Record<string, string> = {
  ELIGIBLE_FOR_RETRY: "Deposit failed. The funded claim can be retried. Reclaim is not open yet.",
  RECLAIM_TIMELOCK_ELAPSED: "The reclaim delay has passed.",
  RECLAIM_TIMELOCK_ACTIVE: "The treasury is paused and the reclaim delay has not passed.",
  SUBMISSION_UNKNOWN: "An earlier retry or reclaim has no confirmed outcome. No new attempt until it resolves.",
  CLAIM_RECOVERABLE: "The claim is funded. Only its beneficiary can act on it.",
  NOT_CLAIM_BENEFICIARY: "Only the claim beneficiary, or the member who linked that address, can act.",
  NO_RECOVERABLE_CLAIM: "No funded claim is recoverable.",
};

export function recoveryReason(code: string): string {
  return REASONS[code] ?? code;
}

// The deposit contract's capacity is immutable, so a rejected amount is rejected on every retry.
export const CAPACITY_REJECTED_REASON =
  "A deposit attempt left this claim unspent. That points to the deposit contract's fixed capacity (inferred from vault state; no reason code was read), so a retry is not offered. Reclaim the funds to the beneficiary.";

/** The capacity note never replaces the reason a caller cannot act, or a disabled Reclaim looks unexplained. */
export function claimReasons(capacityRejected: boolean | undefined, code: string): string[] {
  if (!capacityRejected) return [recoveryReason(code)];
  return code === "CLAIM_RECOVERABLE" ? [CAPACITY_REJECTED_REASON] : [CAPACITY_REJECTED_REASON, recoveryReason(code)];
}

export function recoveryActions(input: {
  mayRetry: boolean;
  mayReclaim: boolean;
  retryAllowed: boolean;
  reclaimAllowed: boolean;
  /** A retry or reclaim is already being prepared or awaits signature. */
  busy: boolean;
  /** null when the vault claim or chain time is unread: nothing is offered. */
  timelockElapsed: boolean | null;
  /** The vault recorded a capacity rejection for this claim. */
  capacityRejected?: boolean;
}): { retry: boolean; reclaim: boolean } {
  return {
    retry: !input.busy && input.timelockElapsed !== null && !input.capacityRejected && input.retryAllowed && input.mayRetry,
    reclaim: !input.busy && input.reclaimAllowed && input.mayReclaim && input.timelockElapsed === true,
  };
}

/** A claim the vault marks recoverable is open at once; only a still-funded claim waits out the timelock. */
export function timelockElapsed(
  vault: { recoverable: boolean } | null,
  chainNowMs: number | null,
  eligibleByTime: boolean
): boolean | null {
  if (vault?.recoverable) return true;
  return vault === null || chainNowMs === null ? null : eligibleByTime;
}

/** Latest block timestamp in ms. Never falls back to the browser clock. */
export async function fetchChainTimeMs(
  fetcher: typeof fetch = fetch,
  url: string = RECOVERY_RPC_URL
): Promise<number | null> {
  try {
    const res = await fetcher(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "eth_getBlockByNumber", params: ["latest", false] }),
      signal: AbortSignal.timeout(10_000),
    });
    if (!res.ok) return null;
    const body = (await res.json()) as { result?: { timestamp?: string } };
    const seconds = Number(body.result?.timestamp);
    return Number.isSafeInteger(seconds) && seconds > 0 ? seconds * 1000 : null;
  } catch {
    return null;
  }
}

/** R2.1 manifest vault: where claims of a treasury without its own CCTP rail vault live. */
export const ORBITRA_VAULT_ADDRESS = process.env.NEXT_PUBLIC_ORBITRA_VAULT_ADDRESS || "0x6d2f3Df176f810D52Da3771F5C391616e79e3bCe";

/** A claim amount from the API that is a whole number above zero. */
export const hasRemaining = (amount: string | undefined): boolean => /^[0-9]*[1-9][0-9]*$/.test(amount ?? "");

/**
 * The vaults that can hold this treasury's claims. The shared vault only when the treasury is known to
 * have none of its own; an unread treasury on testnet means no vault, so the claim stays unknown.
 */
export async function claimVaults(
  mode: "LOCAL" | "TESTNET",
  treasury: string | undefined,
  readOwn: (treasury: string) => Promise<string | null>
): Promise<string[]> {
  if (mode === "LOCAL") return [ORBITRA_VAULT_ADDRESS];
  if (!treasury) return [];
  try {
    return [(await readOwn(treasury)) ?? ORBITRA_VAULT_ADDRESS];
  } catch {
    return [];
  }
}

type VaultClaim = { fundedAtMs: number; recoverable: boolean; capacityRejected: boolean };

/**
 * Read-only `claims(bytes32)`. Pass the treasury's own vault first: a claim exists in one vault only.
 * null = unknown: failed read, no claim, spent, or another beneficiary.
 */
export async function fetchVaultClaim(
  digest: string,
  beneficiary: string,
  fetcher: typeof fetch = fetch,
  url: string = RECOVERY_RPC_URL,
  vaults: readonly string[] = [ORBITRA_VAULT_ADDRESS]
): Promise<VaultClaim | null> {
  for (const vault of vaults) {
    const claim = await claimIn(vault, digest, beneficiary, fetcher, url);
    if (claim) return claim;
  }
  return null;
}

async function claimIn(vault: string, digest: string, beneficiary: string, fetcher: typeof fetch, url: string): Promise<VaultClaim | null> {
  const hex = digest.replace(/^0x/, "");
  if (!/^[0-9a-f]{64}$/i.test(hex)) return null;
  try {
    const res = await fetcher(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        jsonrpc: "2.0",
        id: 1,
        method: "eth_call",
        params: [{ to: vault, data: `0xeff0f592${hex}` }, "latest"],
      }),
      signal: AbortSignal.timeout(10_000),
    });
    if (!res.ok) return null;
    const { result } = (await res.json()) as { result?: string };
    // (beneficiary, token, net, fundedAt, lastAttempt, state), one 32-byte word each.
    if (typeof result !== "string" || !/^0x[0-9a-f]{384}$/i.test(result)) return null;
    const word = (i: number) => result.slice(2 + i * 64, 66 + i * 64);
    const seconds = Number(`0x${word(3)}`);
    const state = Number(`0x${word(5)}`);
    if (`0x${word(0).slice(24)}`.toLowerCase() !== beneficiary.toLowerCase()) return null;
    if (!Number.isSafeInteger(seconds) || seconds <= 0 || (state !== 1 && state !== 2)) return null;
    // An attempt that left the claim unspent can only be a capacity rejection; a timed-out claim has none.
    return { fundedAtMs: seconds * 1000, recoverable: state === 2, capacityRejected: state === 2 && Number(`0x${word(4)}`) > 0 };
  } catch {
    return null;
  }
}
