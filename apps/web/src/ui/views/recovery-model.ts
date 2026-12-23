/** Pure rules for /app/recovery. The API flags are the authority; these only narrow them. */

export const RECOVERY_RPC_URL = "https://ethereum-sepolia-rpc.publicnode.com";

const REASONS: Record<string, string> = {
  ELIGIBLE_FOR_RETRY: "Deposit failed. The funded claim can be retried. Reclaim is not open yet.",
  RECLAIM_TIMELOCK_ELAPSED: "The reclaim delay has passed.",
  RECLAIM_TIMELOCK_ACTIVE: "The treasury is paused and the reclaim delay has not passed.",
  SUBMISSION_UNKNOWN: "An earlier retry or reclaim has no confirmed outcome. No new attempt until it resolves.",
  NOT_CLAIM_BENEFICIARY: "The signed-in wallet is not the claim beneficiary.",
  NO_RECOVERABLE_CLAIM: "No funded claim is recoverable.",
};

export function recoveryReason(code: string): string {
  return REASONS[code] ?? code;
}

export function recoveryActions(input: {
  mayRetry: boolean;
  mayReclaim: boolean;
  retryAllowed: boolean;
  reclaimAllowed: boolean;
  /** A retry or reclaim is already being prepared or awaits signature. */
  busy: boolean;
  /** null when chain time is unknown: the API flag and the contract then decide. */
  timelockElapsed: boolean | null;
}): { retry: boolean; reclaim: boolean } {
  return {
    retry: !input.busy && input.retryAllowed && input.mayRetry,
    reclaim: !input.busy && input.reclaimAllowed && input.mayReclaim && input.timelockElapsed !== false,
  };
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
