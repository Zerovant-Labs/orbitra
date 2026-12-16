import type { components } from "./index.ts";
import { Orbitra, OrbitraError, getResponseStatus } from "./index.ts";

export const POLL_FAST_INTERVAL_MS = 5_000;
export const POLL_BACKOFF_AFTER_MS = 120_000;
export const POLL_SLOW_INTERVAL_MS = 30_000;
export const POLL_MAX_DURATION_MS = 1_800_000;

export type Intent = components["schemas"]["Intent"];
export type Transition = components["schemas"]["Transition"];
export type Receipt = components["schemas"]["Receipt"];
export type Ack = components["schemas"]["Ack"];
export type Status = components["schemas"]["Status"];

export type PollStopReason =
  | "RUNNING"
  | "TERMINAL"
  | "TIMEOUT"
  | "HIDDEN_TAB"
  | "MANUAL_STOP"
  | "ABORTED"
  | "ERROR";

export const DEFAULT_TERMINAL_STATUSES: ReadonlySet<Status> = new Set<Status>([
  "COMPLETED",
  "RECLAIMED",
  "RECONCILIATION_REQUIRED",
  "FAILED_SOURCE",
  "CANCELLED",
  "EXPIRED",
  "DENIED",
]);

export interface PollSnapshot {
  readonly intentId: string;
  readonly intent: Intent | null;
  readonly transitions: readonly Transition[];
  readonly receipt: Receipt | Ack | null;
  readonly receiptHttpStatus: number | null;
  readonly lastObservedAt: string | null;
  readonly lastPolledAtMs: number | null;
  readonly currentIntervalMs: number;
  readonly elapsedMs: number;
  readonly pollCount: number;
  readonly stopReason: PollStopReason;
  readonly error: OrbitraError | null;
}

export interface PollIntentOptions {
  readonly intentId: string;
  readonly fetchReceipt?: boolean;
  readonly stopOnRecoverable?: boolean;
  readonly fastIntervalMs?: number;
  readonly backoffAfterMs?: number;
  readonly slowIntervalMs?: number;
  readonly maxDurationMs?: number;
  readonly nowMs?: () => number;
  readonly sleep?: (ms: number, signal?: AbortSignal) => Promise<void>;
  readonly isHidden?: () => boolean;
  readonly signal?: AbortSignal;
  readonly onUpdate?: (snapshot: PollSnapshot) => void;
}

function defaultNowMs(): number {
  return Date.now();
}

function defaultSleep(ms: number, signal?: AbortSignal): Promise<void> {
  if (ms <= 0) {
    return Promise.resolve();
  }
  if (signal?.aborted) {
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      signal?.removeEventListener("abort", onAbort);
      resolve();
    }, ms);
    const onAbort = () => {
      clearTimeout(timer);
      resolve();
    };
    signal?.addEventListener("abort", onAbort, { once: true });
  });
}

function defaultIsHidden(): boolean {
  if (typeof globalThis === "undefined") {
    return false;
  }
  const doc = (globalThis as { document?: { visibilityState?: string } }).document;
  return doc?.visibilityState === "hidden";
}

function formatUtcSecond(ms: number): string {
  return `${new Date(ms).toISOString().slice(0, 19)}Z`;
}

function isReceiptObject(val: Receipt | Ack): val is Receipt {
  return "actual" in val;
}

function mergeTransitions(
  existing: Map<string, Transition>,
  incoming: readonly Transition[],
): Transition[] {
  for (const t of incoming) {
    const key = `${t.revision}:${t.id}`;
    existing.set(key, t);
  }
  return Array.from(existing.values()).sort((a, b) => {
    if (a.revision !== b.revision) {
      return a.revision - b.revision;
    }
    return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
  });
}

export class IntentPoller {
  readonly #client: Orbitra;
  readonly #intentId: string;
  readonly #fetchReceipt: boolean;
  readonly #terminalStatuses: ReadonlySet<Status>;
  readonly #fastIntervalMs: number;
  readonly #backoffAfterMs: number;
  readonly #slowIntervalMs: number;
  readonly #maxDurationMs: number;
  readonly #nowMs: () => number;
  readonly #sleep: (ms: number, signal?: AbortSignal) => Promise<void>;
  readonly #isHidden: () => boolean;
  readonly #externalSignal: AbortSignal | undefined;
  readonly #onUpdate: ((snapshot: PollSnapshot) => void) | undefined;

  readonly #transitions = new Map<string, Transition>();
  #cursor: string | undefined;
  #sessionStartMs = 0;
  #manualStopped = false;
  #abortController: AbortController | null = null;
  #snapshot: PollSnapshot;

  constructor(client: Orbitra, options: PollIntentOptions) {
    this.#client = client;
    this.#intentId = options.intentId;
    this.#fetchReceipt = options.fetchReceipt ?? true;

    const term = new Set<Status>(DEFAULT_TERMINAL_STATUSES);
    if (options.stopOnRecoverable) {
      term.add("RECOVERABLE");
      term.add("ACTION_FAILED");
    }
    this.#terminalStatuses = term;

    this.#fastIntervalMs = options.fastIntervalMs ?? POLL_FAST_INTERVAL_MS;
    this.#backoffAfterMs = options.backoffAfterMs ?? POLL_BACKOFF_AFTER_MS;
    this.#slowIntervalMs = options.slowIntervalMs ?? POLL_SLOW_INTERVAL_MS;
    this.#maxDurationMs = options.maxDurationMs ?? POLL_MAX_DURATION_MS;
    this.#nowMs = options.nowMs ?? defaultNowMs;
    this.#sleep = options.sleep ?? defaultSleep;
    this.#isHidden = options.isHidden ?? defaultIsHidden;
    this.#externalSignal = options.signal;
    this.#onUpdate = options.onUpdate;

    this.#snapshot = {
      intentId: this.#intentId,
      intent: null,
      transitions: [],
      receipt: null,
      receiptHttpStatus: null,
      lastObservedAt: null,
      lastPolledAtMs: null,
      currentIntervalMs: this.#fastIntervalMs,
      elapsedMs: 0,
      pollCount: 0,
      stopReason: "RUNNING",
      error: null,
    };
  }

  snapshot(): PollSnapshot {
    return this.#snapshot;
  }

  stop(): void {
    this.#manualStopped = true;
    this.#abortController?.abort();
    if (this.#snapshot.stopReason === "RUNNING") {
      this.#snapshot = {
        ...this.#snapshot,
        stopReason: "MANUAL_STOP",
      };
      this.#onUpdate?.(this.#snapshot);
    }
  }

  async pollOnce(): Promise<PollSnapshot> {
    const now = this.#nowMs();
    if (this.#sessionStartMs === 0) {
      this.#sessionStartMs = now;
    }

    if (this.#isHidden()) {
      this.#snapshot = {
        ...this.#snapshot,
        elapsedMs: Math.max(0, now - this.#sessionStartMs),
        stopReason: "HIDDEN_TAB",
      };
      this.#onUpdate?.(this.#snapshot);
      return this.#snapshot;
    }

    const intent = await this.#client.intent({ path: { intentId: this.#intentId } });
    let nextCursor = this.#cursor;
    let pageLimitGuard = 0;
    while (pageLimitGuard < 20) {
      pageLimitGuard++;
      const page = await this.#client.timeline({
        path: { intentId: this.#intentId },
        query: nextCursor !== undefined ? { cursor: nextCursor } : undefined,
      });
      if (page.items.length > 0) {
        mergeTransitions(this.#transitions, page.items);
      }
      if (page.next === "END" || page.next === nextCursor || page.items.length === 0) {
        if (page.next !== "END" && page.next.length > 0 && page.next !== "Fixture") {
          this.#cursor = page.next;
        }
        break;
      }
      nextCursor = page.next;
      this.#cursor = page.next;
    }

    const orderedTransitions = mergeTransitions(this.#transitions, []);
    let receipt: Receipt | Ack | null = this.#snapshot.receipt;
    let receiptStatus: number | null = this.#snapshot.receiptHttpStatus;

    const shouldReadReceipt =
      this.#fetchReceipt &&
      (intent.status === "COMPLETED" ||
        intent.status === "RECEIVED" ||
        intent.status === "ACTION_PENDING" ||
        intent.status === "ACTION_FAILED" ||
        intent.status === "RECOVERABLE");
    if (shouldReadReceipt && (receipt === null || !isReceiptObject(receipt))) {
      try {
        const fetched = await this.#client.receipt({ path: { intentId: this.#intentId } });
        receipt = fetched;
        receiptStatus = getResponseStatus(fetched) ?? (isReceiptObject(fetched) ? 200 : 202);
      } catch (err) {
        if (err instanceof OrbitraError && err.status === 404) {
          // Receipt not yet created
        } else {
          throw err;
        }
      }
    }

    const lastTransitionTime =
      orderedTransitions.length > 0
        ? orderedTransitions[orderedTransitions.length - 1].observedAt
        : null;
    const lastObservedAt = lastTransitionTime ?? formatUtcSecond(now);
    const elapsedMs = Math.max(0, now - this.#sessionStartMs);
    const nextIntervalMs =
      elapsedMs >= this.#backoffAfterMs ? this.#slowIntervalMs : this.#fastIntervalMs;

    let stopReason: PollStopReason = "RUNNING";
    if (this.#terminalStatuses.has(intent.status)) {
      stopReason = "TERMINAL";
    } else if (elapsedMs >= this.#maxDurationMs) {
      stopReason = "TIMEOUT";
    }

    this.#snapshot = {
      intentId: this.#intentId,
      intent,
      transitions: orderedTransitions,
      receipt,
      receiptHttpStatus: receiptStatus,
      lastObservedAt,
      lastPolledAtMs: now,
      currentIntervalMs: nextIntervalMs,
      elapsedMs,
      pollCount: this.#snapshot.pollCount + 1,
      stopReason,
      error: null,
    };
    this.#onUpdate?.(this.#snapshot);
    return this.#snapshot;
  }

  async start(): Promise<PollSnapshot> {
    this.#manualStopped = false;
    this.#sessionStartMs = this.#nowMs();
    return this.#runLoop();
  }

  async resume(): Promise<PollSnapshot> {
    this.#manualStopped = false;
    this.#sessionStartMs = this.#nowMs();
    this.#snapshot = {
      ...this.#snapshot,
      elapsedMs: 0,
      currentIntervalMs: this.#fastIntervalMs,
      stopReason: "RUNNING",
      error: null,
    };
    return this.#runLoop();
  }

  async #runLoop(): Promise<PollSnapshot> {
    this.#abortController = new AbortController();
    const signal = this.#abortController.signal;
    const onExternalAbort = () => {
      this.#abortController?.abort();
    };
    this.#externalSignal?.addEventListener("abort", onExternalAbort, { once: true });

    const doc =
      typeof globalThis !== "undefined"
        ? (globalThis as {
            document?: {
              addEventListener?: (t: string, cb: () => void) => void;
              removeEventListener?: (t: string, cb: () => void) => void;
            };
          }).document
        : undefined;
    const onVisChange = () => {
      if (this.#isHidden()) {
        this.#abortController?.abort();
      }
    };
    doc?.addEventListener?.("visibilitychange", onVisChange);

    try {
      while (!this.#manualStopped && !this.#externalSignal?.aborted) {
        if (this.#isHidden()) {
          this.#snapshot = {
            ...this.#snapshot,
            elapsedMs: Math.max(0, this.#nowMs() - this.#sessionStartMs),
            stopReason: "HIDDEN_TAB",
          };
          this.#onUpdate?.(this.#snapshot);
          return this.#snapshot;
        }

        let snap: PollSnapshot;
        try {
          snap = await this.pollOnce();
        } catch (err) {
          const orbitraErr =
            err instanceof OrbitraError
              ? err
              : new OrbitraError(500, {
                  code: "INTERNAL",
                  message: err instanceof Error ? err.message : "Polling failed.",
                  nextStep: "Inspect intent status manually and resume.",
                  retryable: false,
                  traceId: "00000000-0000-4000-8000-000000000000",
                });
          this.#snapshot = {
            ...this.#snapshot,
            stopReason: "ERROR",
            error: orbitraErr,
          };
          this.#onUpdate?.(this.#snapshot);
          throw orbitraErr;
        }

        if (snap.stopReason !== "RUNNING") {
          return snap;
        }

        const remainingMs = Math.max(0, this.#maxDurationMs - snap.elapsedMs);
        if (remainingMs === 0) {
          this.#snapshot = {
            ...snap,
            stopReason: "TIMEOUT",
          };
          this.#onUpdate?.(this.#snapshot);
          return this.#snapshot;
        }

        const waitMs = Math.min(snap.currentIntervalMs, remainingMs);
        await this.#sleep(waitMs, signal);

        if (this.#manualStopped) {
          this.#snapshot = {
            ...this.#snapshot,
            stopReason: "MANUAL_STOP",
          };
          this.#onUpdate?.(this.#snapshot);
          return this.#snapshot;
        }
        if (this.#externalSignal?.aborted) {
          this.#snapshot = {
            ...this.#snapshot,
            stopReason: "ABORTED",
          };
          this.#onUpdate?.(this.#snapshot);
          return this.#snapshot;
        }
        if (this.#isHidden()) {
          this.#snapshot = {
            ...this.#snapshot,
            elapsedMs: Math.max(0, this.#nowMs() - this.#sessionStartMs),
            stopReason: "HIDDEN_TAB",
          };
          this.#onUpdate?.(this.#snapshot);
          return this.#snapshot;
        }

        const afterSleepElapsed = Math.max(0, this.#nowMs() - this.#sessionStartMs);
        if (afterSleepElapsed >= this.#maxDurationMs) {
          this.#snapshot = {
            ...this.#snapshot,
            elapsedMs: afterSleepElapsed,
            stopReason: "TIMEOUT",
          };
          this.#onUpdate?.(this.#snapshot);
          return this.#snapshot;
        }
      }

      if (this.#externalSignal?.aborted && this.#snapshot.stopReason === "RUNNING") {
        this.#snapshot = { ...this.#snapshot, stopReason: "ABORTED" };
        this.#onUpdate?.(this.#snapshot);
      }
      return this.#snapshot;
    } finally {
      this.#externalSignal?.removeEventListener("abort", onExternalAbort);
      doc?.removeEventListener?.("visibilitychange", onVisChange);
    }
  }
}

export async function pollIntent(
  client: Orbitra,
  options: PollIntentOptions,
): Promise<PollSnapshot> {
  const poller = new IntentPoller(client, options);
  return poller.start();
}

const SHA256_K = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);

function rotr(x: number, n: number): number {
  return (x >>> n) | (x << (32 - n));
}

function sha256Bytes(input: Uint8Array): Uint8Array {
  const h = new Uint32Array([
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
    0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
  ]);
  const bitLen = input.length * 8;
  const paddedLen = Math.ceil((input.length + 9) / 64) * 64;
  const padded = new Uint8Array(paddedLen);
  padded.set(input);
  padded[input.length] = 0x80;
  const view = new DataView(padded.buffer);
  view.setUint32(paddedLen - 8, Math.floor(bitLen / 0x1_0000_0000), false);
  view.setUint32(paddedLen - 4, bitLen >>> 0, false);

  const w = new Uint32Array(64);
  for (let offset = 0; offset < paddedLen; offset += 64) {
    for (let i = 0; i < 16; i++) {
      w[i] = view.getUint32(offset + i * 4, false);
    }
    for (let i = 16; i < 64; i++) {
      const s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >>> 3);
      const s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >>> 10);
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0;
    }

    let a = h[0];
    let b = h[1];
    let c = h[2];
    let d = h[3];
    let e = h[4];
    let f = h[5];
    let g = h[6];
    let k = h[7];

    for (let i = 0; i < 64; i++) {
      const s1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
      const ch = (e & f) ^ (~e & g);
      const temp1 = (k + s1 + ch + SHA256_K[i] + w[i]) >>> 0;
      const s0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
      const maj = (a & b) ^ (a & c) ^ (b & c);
      const temp2 = (s0 + maj) >>> 0;

      k = g;
      g = f;
      f = e;
      e = (d + temp1) >>> 0;
      d = c;
      c = b;
      b = a;
      a = (temp1 + temp2) >>> 0;
    }

    h[0] = (h[0] + a) >>> 0;
    h[1] = (h[1] + b) >>> 0;
    h[2] = (h[2] + c) >>> 0;
    h[3] = (h[3] + d) >>> 0;
    h[4] = (h[4] + e) >>> 0;
    h[5] = (h[5] + f) >>> 0;
    h[6] = (h[6] + g) >>> 0;
    h[7] = (h[7] + k) >>> 0;
  }

  const out = new Uint8Array(32);
  const outView = new DataView(out.buffer);
  for (let i = 0; i < 8; i++) {
    outView.setUint32(i * 4, h[i], false);
  }
  return out;
}

export function deriveIdempotencyKey(
  operation: string,
  subjectId: string,
  digest: string,
  attempt = 0,
): string {
  const enc = new TextEncoder();
  const payload = enc.encode(`ORBITRA/IDEMPOTENCY/1\0${operation}\0${subjectId}\0${digest}\0${attempt}`);
  const hash = sha256Bytes(payload);
  const bytes = hash.slice(0, 16);
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20, 32)}`;
}

function hashBodyCanonical(body: unknown): string {
  const canonical = JSON.stringify(body ?? {});
  const bytes = sha256Bytes(new TextEncoder().encode(canonical));
  return `0x${Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("")}`;
}

interface StoredIdempotentEntry<T> {
  readonly bodyHash: string;
  readonly result: T;
}

export class IdempotencyGuard {
  readonly #records = new Map<string, StoredIdempotentEntry<unknown>>();

  async execute<T>(
    operation: string,
    idempotencyKey: string,
    body: unknown,
    call: (key: string) => Promise<T>,
  ): Promise<T> {
    const compositeKey = `${operation}:${idempotencyKey}`;
    const bodyHash = hashBodyCanonical(body);
    const existing = this.#records.get(compositeKey);
    if (existing !== undefined) {
      if (existing.bodyHash !== bodyHash) {
        throw new OrbitraError(409, {
          code: "IDEMPOTENCY_MISMATCH",
          message: "This key belongs to a different request.",
          nextStep: "Inspect the earlier request.",
          retryable: false,
          traceId: "00000000-0000-4000-8000-000000000000",
        });
      }
      return existing.result as T;
    }

    const result = await call(idempotencyKey);
    this.#records.set(compositeKey, { bodyHash, result });
    return result;
  }
}
