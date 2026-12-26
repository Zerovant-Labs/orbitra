import type { components } from "@orbitra/generated-types";
import {
  isValidEvmAddress,
  normalizeSepoliaChainId,
  SEPOLIA_NETWORK,
  STELLAR_TESTNET_NETWORK,
  validateStellarAccountStrKey,
  WalletError,
  type NetworkId,
} from "./wallet";
import { SCREEN_STATES } from "./client";

export type Ack = components["schemas"]["Ack"];
export type AccountBinding = components["schemas"]["AccountBinding"];
export type Incident = components["schemas"]["Incident"];
export type AgentProposal = components["schemas"]["AgentProposal"];
export type ApprovalRequest = components["schemas"]["ApprovalRequest"];
export type AuditEvent = components["schemas"]["AuditEvent"];
export type Balance = components["schemas"]["Balance"];
export type Bind = components["schemas"]["Bind"];
export type Capabilities = components["schemas"]["Capabilities"];
export type Challenge = components["schemas"]["Challenge"];
export type Confirm = components["schemas"]["Confirm"];
export type CreateTreasury = components["schemas"]["CreateTreasury"];
export type Decision = components["schemas"]["Decision"];
export type Delegation = components["schemas"]["Delegation"];
export type Identity = components["schemas"]["Identity"];
export type Intent = components["schemas"]["Intent"];
export type LedgerEntry = components["schemas"]["LedgerEntry"];
export type NewDelegation = components["schemas"]["NewDelegation"];
export type NewIntent = components["schemas"]["NewIntent"];
export type NewPolicy = components["schemas"]["NewPolicy"];
export type PlanRequest = components["schemas"]["PlanRequest"];
export type PolicyVersion = components["schemas"]["PolicyVersion"];
export type Prepare = components["schemas"]["Prepare"];
export type Prepared = components["schemas"]["Prepared"];
export type Quote = components["schemas"]["Quote"];
export type QuoteRequest = components["schemas"]["QuoteRequest"];
export type Reason = components["schemas"]["Reason"];
export type Receipt = components["schemas"]["Receipt"];
export type Recovery = components["schemas"]["Recovery"];
export type Report = components["schemas"]["Report"];
export type RouteCapability = components["schemas"]["RouteCapability"];
export type Status = components["schemas"]["Status"];
export type Submit = components["schemas"]["Submit"];
export type Transition = components["schemas"]["Transition"];
export type Treasury = components["schemas"]["Treasury"];
export type User = components["schemas"]["User"];
export type ApiError = components["schemas"]["Error"];

export interface PageResult<T> {
  readonly items: T[];
  readonly next: string;
}

export interface InvitationSummary {
  readonly id: string;
  readonly orgId: string;
  readonly wallet: string;
  readonly role: components["schemas"]["Role"];
  readonly expiresAt: string;
  readonly usedAt: string | null;
  readonly revokedAt: string | null;
  readonly createdAt: string;
}

export interface CreateInvitationRequest {
  readonly wallet: string;
  readonly role: components["schemas"]["Role"];
  readonly expiresAt: string;
}

export interface CreatedInvitation {
  readonly invitation: InvitationSummary;
  readonly token: string;
}

export interface PreparationDetail {
  readonly id: string;
  readonly orgId: string;
  readonly treasuryId: string;
  readonly subjectId: string;
  readonly phase: components["schemas"]["Phase"];
  readonly network: NetworkId;
  readonly signer: string;
  readonly unsigned: string;
  readonly digest: string;
  readonly status: string;
  readonly expiresAt: string;
  readonly txHash: string | null;
  readonly closed: boolean;
}

export interface BroadcastRequest {
  readonly signedTxXdr: string;
  readonly network: NetworkId;
}

export interface BroadcastResponse {
  readonly preparationId: string;
  readonly txHash: string;
  readonly status: string;
  readonly rpcStatus: string | null;
  readonly nextStep: string | null;
}

export interface PrepareFundingRequest {
  readonly network: NetworkId;
  readonly asset: string;
  readonly amount: string;
  readonly signer: string;
  readonly until?: string;
}

export const POLL_FAST_INTERVAL_MS = 5_000;
export const POLL_BACKOFF_AFTER_MS = 120_000;
export const POLL_SLOW_INTERVAL_MS = 30_000;
export const POLL_MAX_DURATION_MS = 1_800_000;

export const SESSION_STORAGE_KEY = "orbitra.session.meta.v1";
export const PENDING_INTENT_STORAGE_KEY = "orbitra.session.pendingIntent.v1";

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export class SessionError extends Error {
  readonly status: number;
  readonly code: components["schemas"]["ErrorCode"];
  readonly nextStep: string;
  readonly retryable: boolean;
  readonly traceId: string;

  constructor(status: number, error: ApiError) {
    super(error.message);
    this.name = "SessionError";
    this.status = status;
    this.code = error.code;
    this.nextStep = error.nextStep;
    this.retryable = error.retryable;
    this.traceId = error.traceId;
  }
}

const ZERO_TRACE = "00000000-0000-4000-8000-000000000000";

function isLoopbackHost(hostname: string): boolean {
  return (
    hostname === "localhost" ||
    hostname === "127.0.0.1" ||
    hostname === "[::1]" ||
    hostname === "::1"
  );
}

export function validateSessionBaseUrl(baseUrl: string, expectedOrigin?: string): URL {
  let parsed: URL;
  try {
    parsed = expectedOrigin ? new URL(baseUrl, expectedOrigin) : new URL(baseUrl);
  } catch {
    throw new SessionError(400, {
      code: "INVALID_REQUEST",
      message: "Invalid Tallyrail service base URL.",
      nextStep: "Configure an HTTPS or loopback URL matching the web origin.",
      retryable: false,
      traceId: ZERO_TRACE,
    });
  }

  if (parsed.username || parsed.password || parsed.search || parsed.hash) {
    throw new SessionError(400, {
      code: "INVALID_REQUEST",
      message: "Service URL must not include credentials, query strings, or fragments.",
      nextStep: "Pass a clean origin path.",
      retryable: false,
      traceId: ZERO_TRACE,
    });
  }

  const okProto =
    parsed.protocol === "https:" ||
    (parsed.protocol === "http:" && isLoopbackHost(parsed.hostname));
  if (!okProto) {
    throw new SessionError(400, {
      code: "INVALID_REQUEST",
      message: "Service URL must use HTTPS outside loopback development.",
      nextStep: "Use https:// in hosted environments.",
      retryable: false,
      traceId: ZERO_TRACE,
    });
  }

  if (expectedOrigin) {
    const exp = new URL(expectedOrigin);
    if (parsed.origin !== exp.origin) {
      throw new SessionError(400, {
        code: "INVALID_REQUEST",
        message: "Cross-origin session API URL rejected.",
        nextStep: "Configure the API origin to match the web origin.",
        retryable: false,
        traceId: ZERO_TRACE,
      });
    }
  }

  return parsed;
}

export interface PersistedSessionMeta {
  readonly user: User;
  readonly csrf: string;
  readonly expiresAt: string;
}

export interface PendingIntentSnapshot {
  readonly intentId: string;
  readonly treasuryId: string;
  readonly preparationId?: string;
  readonly txHash?: string;
  readonly submissionUnknown: boolean;
  readonly savedAt: string;
}

export interface SessionClientConfig {
  readonly baseUrl: string;
  readonly origin?: string;
  readonly csrf?: string;
  readonly fetchFn?: typeof globalThis.fetch;
  readonly storage?: StorageLike | null;
  readonly nowMs?: () => number;
  readonly onSessionExpired?: () => void;
}

function defaultStorage(): StorageLike | null {
  if (typeof window !== "undefined" && window.sessionStorage) {
    return window.sessionStorage;
  }
  return null;
}

function nextIdempotencyKey(): string {
  if (typeof globalThis.crypto?.randomUUID === "function") {
    return globalThis.crypto.randomUUID();
  }
  return "00000000-0000-4000-8000-000000000099";
}

export function savePendingIntentSnapshot(
  storage: StorageLike | null | undefined,
  snapshot: PendingIntentSnapshot
): void {
  if (!storage) {
    return;
  }
  storage.setItem(PENDING_INTENT_STORAGE_KEY, JSON.stringify(snapshot));
}

export function loadPendingIntentSnapshot(
  storage: StorageLike | null | undefined
): PendingIntentSnapshot | null {
  if (!storage) {
    return null;
  }
  const raw = storage.getItem(PENDING_INTENT_STORAGE_KEY);
  if (!raw) {
    return null;
  }
  try {
    const parsed = JSON.parse(raw) as Partial<PendingIntentSnapshot>;
    if (
      parsed &&
      typeof parsed.intentId === "string" &&
      typeof parsed.treasuryId === "string" &&
      typeof parsed.submissionUnknown === "boolean" &&
      typeof parsed.savedAt === "string"
    ) {
      return {
        intentId: parsed.intentId,
        treasuryId: parsed.treasuryId,
        preparationId: typeof parsed.preparationId === "string" ? parsed.preparationId : undefined,
        txHash: typeof parsed.txHash === "string" ? parsed.txHash : undefined,
        submissionUnknown: parsed.submissionUnknown,
        savedAt: parsed.savedAt,
      };
    }
  } catch {
    return null;
  }
  return null;
}

export function clearPendingIntentSnapshot(
  storage: StorageLike | null | undefined
): void {
  storage?.removeItem(PENDING_INTENT_STORAGE_KEY);
}

/** The API accepts only lowercase EVM addresses; wallets and explorers show the checksummed form. */
export function lowercaseEvmAddress(_key: string, value: unknown): unknown {
  return typeof value === "string" && /^0x[0-9a-fA-F]{40}$/.test(value) ? value.toLowerCase() : value;
}

export class OrbitraSessionClient {
  readonly #baseUrl: URL;
  readonly #fetchFn: typeof globalThis.fetch;
  readonly #storage: StorageLike | null;
  readonly #nowMs: () => number;
  readonly #onSessionExpired?: () => void;
  #csrf: string | undefined;
  #identity: Identity | null = null;

  constructor(config: SessionClientConfig) {
    this.#baseUrl = validateSessionBaseUrl(config.baseUrl, config.origin);
    const fn =
      config.fetchFn ??
      (typeof globalThis.fetch === "function" ? globalThis.fetch.bind(globalThis) : null);
    if (!fn) {
      throw new SessionError(503, {
        code: "DEPENDENCY_UNAVAILABLE",
        message: "Fetch implementation unavailable.",
        nextStep: "Run inside a browser or provide fetchFn.",
        retryable: true,
        traceId: ZERO_TRACE,
      });
    }
    this.#fetchFn = fn;
    this.#storage = config.storage === undefined ? defaultStorage() : config.storage;
    this.#nowMs = config.nowMs ?? (() => Date.now());
    this.#onSessionExpired = config.onSessionExpired;
    this.#csrf = config.csrf;
  }

  setCsrfToken(token: string | undefined): void {
    this.#csrf = token;
  }

  getCsrfToken(): string | undefined {
    return this.#csrf;
  }

  getCurrentIdentity(): Identity | null {
    return this.#identity;
  }

  isSessionExpired(nowMs: number = this.#nowMs()): boolean {
    if (!this.#identity) {
      return true;
    }
    const exp = Date.parse(this.#identity.expiresAt);
    return !Number.isFinite(exp) || nowMs >= exp;
  }

  /** An empty id would turn `/treasuries/{id}/x` into `//x`, which the service cannot route. */
  static assertScopedPath(apiPath: string): void {
    const path = apiPath.split("?")[0]!;
    if (path.includes("//") || path.endsWith("/")) {
      throw new SessionError(400, {
        code: "INVALID_REQUEST",
        message: "No treasury is selected.",
        nextStep: "Create or select a treasury first.",
        retryable: false,
        traceId: ZERO_TRACE,
      });
    }
  }

  async requestJson<T>(
    method: "GET" | "POST" | "PUT" | "DELETE",
    apiPath: string,
    options?: {
      body?: unknown;
      requiresCsrf?: boolean;
      idempotencyKey?: string;
      acceptStatuses?: readonly number[];
    }
  ): Promise<{ status: number; data: T; headers: Headers }> {
    OrbitraSessionClient.assertScopedPath(apiPath);
    const basePath =
      this.#baseUrl.pathname === "/" ? "" : this.#baseUrl.pathname.replace(/\/+$/, "");
    const target = new URL(`${this.#baseUrl.origin}${basePath}${apiPath}`);
    if (target.origin !== this.#baseUrl.origin) {
      throw new SessionError(400, {
        code: "INVALID_REQUEST",
        message: "Resolved URL left allowed origin.",
        nextStep: "Use relative API paths.",
        retryable: false,
        traceId: ZERO_TRACE,
      });
    }

    const headers = new Headers();
    headers.set("Accept", "application/json");
    if (options?.body !== undefined) {
      headers.set("Content-Type", "application/json");
    }
    if (options?.requiresCsrf) {
      if (!this.#csrf) {
        throw new SessionError(401, {
          code: "SESSION_REQUIRED",
          message: "Missing X-Orbitra-CSRF token for session mutation.",
          nextStep: "Connect your wallet and verify SEP-10 authentication.",
          retryable: false,
          traceId: ZERO_TRACE,
        });
      }
      headers.set("X-Orbitra-CSRF", this.#csrf);
      headers.set("Idempotency-Key", options.idempotencyKey ?? nextIdempotencyKey());
    }

    let response: Response;
    try {
      response = await this.#fetchFn(target.toString(), {
        method,
        headers,
        body: options?.body !== undefined ? JSON.stringify(options.body, lowercaseEvmAddress) : undefined,
        credentials: "include",
      });
    } catch {
      throw new SessionError(503, {
        code: "DEPENDENCY_UNAVAILABLE",
        message: "Tallyrail service unreachable.",
        nextStep: "Check /status or preserve unresolved reference before retrying.",
        retryable: true,
        traceId: ZERO_TRACE,
      });
    }

    const rawText = await response.text();
    let parsed: unknown;
    try {
      parsed = JSON.parse(rawText);
    } catch {
      throw new SessionError(response.status, {
        code: response.status === 503 ? "DEPENDENCY_UNAVAILABLE" : "INTERNAL",
        message: "Invalid JSON payload received from Tallyrail.",
        nextStep: "Inspect /status before repeating.",
        retryable: response.status >= 500,
        traceId: ZERO_TRACE,
      });
    }

    if (
      (response.status >= 200 && response.status < 300) ||
      (options?.acceptStatuses?.includes(response.status) ?? false)
    ) {
      return { status: response.status, data: parsed as T, headers: response.headers };
    }

    const err = parsed as Partial<ApiError>;
    const normalized: ApiError = {
      code: err.code ?? (response.status === 401 ? "SESSION_REQUIRED" : "INTERNAL"),
      message: err.message ?? "Session request failed.",
      nextStep: err.nextStep ?? "Authenticate again before continuing.",
      retryable: typeof err.retryable === "boolean" ? err.retryable : response.status >= 500,
      traceId: err.traceId ?? ZERO_TRACE,
    };

    if (response.status === 401 || normalized.code === "SESSION_REQUIRED") {
      this.#identity = null;
      this.#csrf = undefined;
      this.#storage?.removeItem(SESSION_STORAGE_KEY);
      this.#onSessionExpired?.();
    }

    throw new SessionError(response.status, normalized);
  }

  async requestChallenge(params: {
    orgId: string;
    wallet: string;
    kind: "SEP10" | "SIWE";
    chainId?: string | number;
  }): Promise<Challenge> {
    if (params.kind === "SEP10") {
      const check = validateStellarAccountStrKey(params.wallet);
      if (!check.valid) {
        throw new WalletError(
          "INVALID_SIGNER",
          SCREEN_STATES.forbidden,
          check.reason ?? "SEP-10 primary login requires a single-key G address."
        );
      }
    } else {
      if (!isValidEvmAddress(params.wallet)) {
        throw new WalletError(
          "INVALID_SIGNER",
          SCREEN_STATES.forbidden,
          "SIWE account linking requires a valid EVM EOA address."
        );
      }
      if (params.chainId !== undefined) {
        normalizeSepoliaChainId(params.chainId);
      }
    }

    const { data } = await this.requestJson<Challenge>("POST", "/api/v1/auth/challenge", {
      body: {
        orgId: params.orgId,
        wallet: params.kind === "SIWE" ? params.wallet.toLowerCase() : params.wallet.trim(),
        kind: params.kind,
      },
      requiresCsrf: false,
    });
    return data;
  }

  async requestLinkAccountChallenge(
    treasuryId: string,
    params: {
      orgId?: string;
      wallet: string;
      kind: "SEP10" | "SIWE";
      chainId?: string | number;
    }
  ): Promise<Challenge> {
    if (params.kind === "SEP10") {
      const check = validateStellarAccountStrKey(params.wallet);
      if (!check.valid) {
        throw new WalletError(
          "INVALID_SIGNER",
          SCREEN_STATES.forbidden,
          check.reason ?? "SEP-10 account linking requires a single-key G address."
        );
      }
    } else {
      if (!isValidEvmAddress(params.wallet)) {
        throw new WalletError(
          "INVALID_SIGNER",
          SCREEN_STATES.forbidden,
          "SIWE account linking requires a valid EVM EOA address."
        );
      }
      if (params.chainId !== undefined) {
        normalizeSepoliaChainId(params.chainId);
      }
    }

    const { data } = await this.requestJson<Challenge>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/accounts/challenge`,
      {
        body: {
          ...(params.orgId ? { orgId: params.orgId } : {}),
          wallet: params.kind === "SIWE" ? params.wallet.toLowerCase() : params.wallet.trim(),
          kind: params.kind,
        },
        requiresCsrf: true,
      }
    );
    return data;
  }

  async verifySep10Session(params: {
    challengeId: string;
    signature: string;
    csrfToken?: string;
  }): Promise<Identity> {
    const { data, headers } = await this.requestJson<Identity>("POST", "/api/v1/auth/verify", {
      body: {
        challengeId: params.challengeId,
        signature: params.signature,
      },
      requiresCsrf: false,
    });
    this.#identity = data;
    const responseCsrf = headers?.get("x-orbitra-csrf")?.trim();
    if (responseCsrf) {
      this.#csrf = responseCsrf;
    } else if (params.csrfToken) {
      this.#csrf = params.csrfToken;
    }
    if (this.#storage && this.#csrf) {
      const meta: PersistedSessionMeta = {
        user: data.user,
        csrf: this.#csrf,
        expiresAt: data.expiresAt,
      };
      this.#storage.setItem(SESSION_STORAGE_KEY, JSON.stringify(meta));
    }
    return data;
  }

  async bindSepoliaAccountWithSiwe(params: {
    treasuryId: string;
    orgId: string;
    address: string;
    chainId: string | number;
    signSiweChallenge: (challengePayload: string) => Promise<string>;
  }): Promise<AccountBinding> {
    if (!this.#identity || this.isSessionExpired()) {
      throw new SessionError(401, {
        code: "SESSION_REQUIRED",
        message: "Active SEP-10 session is required before linking a Sepolia EOA.",
        nextStep: "Sign in with your Stellar account first.",
        retryable: false,
        traceId: ZERO_TRACE,
      });
    }

    const network: NetworkId = normalizeSepoliaChainId(params.chainId);
    const challenge = await this.requestLinkAccountChallenge(params.treasuryId, {
      orgId: params.orgId,
      wallet: params.address,
      kind: "SIWE",
      chainId: params.chainId,
    });
    const signature = await params.signSiweChallenge(challenge.payload);
    const { data } = await this.requestJson<AccountBinding>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(params.treasuryId)}/accounts`,
      {
        body: {
          address: params.address.toLowerCase(),
          network,
          proof: {
            challengeId: challenge.id,
            signature,
          },
        },
        requiresCsrf: true,
      }
    );
    return data;
  }

  async restoreSession(): Promise<Identity | null> {
    if (this.#storage && !this.#csrf) {
      const raw = this.#storage.getItem(SESSION_STORAGE_KEY);
      if (raw) {
        try {
          const saved = JSON.parse(raw) as Partial<PersistedSessionMeta>;
          if (typeof saved.csrf === "string") {
            this.#csrf = saved.csrf;
          }
        } catch {
          this.#storage.removeItem(SESSION_STORAGE_KEY);
        }
      }
    }

    try {
      const { data } = await this.requestJson<Identity>("GET", "/api/v1/me");
      const exp = Date.parse(data.expiresAt);
      if (!Number.isFinite(exp) || this.#nowMs() >= exp) {
        this.#identity = null;
        this.#csrf = undefined;
        this.#storage?.removeItem(SESSION_STORAGE_KEY);
        this.#onSessionExpired?.();
        return null;
      }
      this.#identity = data;
      return data;
    } catch (err) {
      if (err instanceof SessionError && err.status === 401) {
        return null;
      }
      throw err;
    }
  }

  async logout(): Promise<Ack | null> {
    try {
      if (this.#csrf) {
        const { data } = await this.requestJson<Ack>("POST", "/api/v1/auth/logout", {
          body: {},
          requiresCsrf: true,
        });
        return data;
      }
      return null;
    } finally {
      this.#identity = null;
      this.#csrf = undefined;
      this.#storage?.removeItem(SESSION_STORAGE_KEY);
      clearPendingIntentSnapshot(this.#storage);
    }
  }

  async fetchIntent(intentId: string): Promise<Intent> {
    const { data } = await this.requestJson<Intent>(
      "GET",
      `/api/v1/intents/${encodeURIComponent(intentId)}`
    );
    return data;
  }

  async fetchTimeline(
    intentId: string,
    cursor?: string
  ): Promise<{ items: Transition[]; next: string }> {
    const qs = cursor ? `?cursor=${encodeURIComponent(cursor)}` : "";
    const { data } = await this.requestJson<{ items: Transition[]; next: string }>(
      "GET",
      `/api/v1/intents/${encodeURIComponent(intentId)}/timeline${qs}`
    );
    return data;
  }

  async fetchReceipt(
    intentId: string
  ): Promise<{ status: number; body: Receipt | Ack } | null> {
    try {
      const { status, data } = await this.requestJson<Receipt | Ack>(
        "GET",
        `/api/v1/intents/${encodeURIComponent(intentId)}/receipt`
      );
      return { status, body: data };
    } catch (err) {
      if (err instanceof SessionError && err.status === 404) {
        return null;
      }
      throw err;
    }
  }

  async submitIntentReference(params: {
    intentId: string;
    preparationId: string;
    network: NetworkId;
    txHash: string;
    idempotencyKey?: string;
  }): Promise<Ack> {
    const { data } = await this.requestJson<Ack>(
      "POST",
      `/api/v1/intents/${encodeURIComponent(params.intentId)}/submit`,
      {
        body: {
          preparationId: params.preparationId,
          network: params.network,
          txHash: params.txHash,
        },
        requiresCsrf: true,
        idempotencyKey: params.idempotencyKey,
      }
    );
    return data;
  }

  private pageQuery(cursor?: string, limit?: number): string {
    const params = new URLSearchParams();
    if (cursor) {
      params.set("cursor", cursor);
    }
    if (limit !== undefined) {
      params.set("limit", String(limit));
    }
    const qs = params.toString();
    return qs ? `?${qs}` : "";
  }

  async listCapabilities(): Promise<Capabilities> {
    const { data } = await this.requestJson<Capabilities>("GET", "/api/v1/capabilities");
    return data;
  }

  async listRoutes(cursor?: string, limit?: number): Promise<PageResult<RouteCapability>> {
    const { data } = await this.requestJson<PageResult<RouteCapability>>(
      "GET",
      `/api/v1/routes${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async listTreasuries(cursor?: string, limit?: number): Promise<PageResult<Treasury>> {
    const { data } = await this.requestJson<PageResult<Treasury>>(
      "GET",
      `/api/v1/treasuries${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async createTreasury(body: CreateTreasury, idempotencyKey?: string): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>("POST", "/api/v1/treasuries", {
      body,
      requiresCsrf: true,
      idempotencyKey,
    });
    return data;
  }

  async listAccounts(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<PageResult<AccountBinding>> {
    const { data } = await this.requestJson<PageResult<AccountBinding>>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/accounts${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async linkAccount(
    treasuryId: string,
    body: Bind,
    idempotencyKey?: string
  ): Promise<AccountBinding> {
    const { data } = await this.requestJson<AccountBinding>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/accounts`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async unlinkAccount(
    treasuryId: string,
    accountId: string,
    idempotencyKey?: string,
    reason = "Unlinked from Tallyrail workspace"
  ): Promise<Ack> {
    const { data } = await this.requestJson<Ack>(
      "DELETE",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/accounts/${encodeURIComponent(accountId)}`,
      {
        body: { reason },
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async listBalances(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<PageResult<Balance>> {
    const { data } = await this.requestJson<PageResult<Balance>>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/balances${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async listPolicies(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<PageResult<PolicyVersion>> {
    const { data } = await this.requestJson<PageResult<PolicyVersion>>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/policies${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async createPolicy(
    treasuryId: string,
    body: NewPolicy,
    idempotencyKey?: string
  ): Promise<PolicyVersion> {
    const { data } = await this.requestJson<PolicyVersion>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/policies`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async simulatePolicy(
    treasuryId: string,
    policyId: string,
    body: QuoteRequest
  ): Promise<Decision> {
    const { data } = await this.requestJson<Decision>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/policies/${encodeURIComponent(policyId)}/simulate`,
      {
        body,
        requiresCsrf: true,
      }
    );
    return data;
  }

  async activatePolicy(
    treasuryId: string,
    policyId: string,
    body: Confirm,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/policies/${encodeURIComponent(policyId)}/activate`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async revokePolicy(
    treasuryId: string,
    policyId: string,
    body: Confirm,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/policies/${encodeURIComponent(policyId)}/revoke`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async listDelegations(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<PageResult<Delegation>> {
    const { data } = await this.requestJson<PageResult<Delegation>>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/delegations${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async createDelegation(
    treasuryId: string,
    body: NewDelegation,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/delegations`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async revokeDelegation(
    treasuryId: string,
    delegationId: string,
    idempotencyKey?: string,
    digest = "0x0000000000000000000000000000000000000000000000000000000000000000"
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/delegations/${encodeURIComponent(delegationId)}/revoke`,
      {
        body: { digest },
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async requestQuote(body: QuoteRequest, idempotencyKey?: string): Promise<Quote> {
    const { data } = await this.requestJson<Quote>("POST", "/api/v1/quotes", {
      body,
      requiresCsrf: true,
      idempotencyKey,
    });
    return data;
  }

  async listIntents(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<PageResult<Intent>> {
    const { data } = await this.requestJson<PageResult<Intent>>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/intents${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async createIntent(
    treasuryId: string,
    body: NewIntent,
    idempotencyKey?: string
  ): Promise<Intent> {
    const { data } = await this.requestJson<Intent>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/intents`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async evaluateIntent(
    intentId: string,
    body: Confirm,
    idempotencyKey?: string
  ): Promise<Decision> {
    const { data } = await this.requestJson<Decision>(
      "POST",
      `/api/v1/intents/${encodeURIComponent(intentId)}/evaluate`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async approveIntent(
    intentId: string,
    body: ApprovalRequest,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/intents/${encodeURIComponent(intentId)}/approvals`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async prepareIntent(
    intentId: string,
    body: Prepare,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/intents/${encodeURIComponent(intentId)}/prepare`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async proposerAuthorization(
    intentId: string,
    body: components["schemas"]["ProposerAuthorizationRequest"],
    idempotencyKey?: string
  ): Promise<components["schemas"]["ProposerAuthorization"]> {
    const { data } = await this.requestJson<components["schemas"]["ProposerAuthorization"]>(
      "POST",
      `/api/v1/intents/${encodeURIComponent(intentId)}/proposer-authorization`,
      { body, requiresCsrf: true, idempotencyKey }
    );
    return data;
  }

  async submitPreparationTransaction(
    params: Submit & { idempotencyKey?: string }
  ): Promise<Ack> {
    const { data } = await this.requestJson<Ack>(
      "POST",
      `/api/v1/preparations/${encodeURIComponent(params.preparationId)}/transactions`,
      {
        body: {
          preparationId: params.preparationId,
          network: params.network,
          txHash: params.txHash,
        },
        requiresCsrf: true,
        idempotencyKey: params.idempotencyKey,
      }
    );
    return data;
  }

  async cancelIntent(
    intentId: string,
    body: Reason,
    idempotencyKey?: string
  ): Promise<Ack> {
    const { data } = await this.requestJson<Ack>(
      "POST",
      `/api/v1/intents/${encodeURIComponent(intentId)}/cancel`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async getRecovery(intentId: string): Promise<Recovery> {
    const { data } = await this.requestJson<Recovery>(
      "GET",
      `/api/v1/intents/${encodeURIComponent(intentId)}/recovery`
    );
    return data;
  }

  async retryIntent(
    intentId: string,
    body: Confirm,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/intents/${encodeURIComponent(intentId)}/retry`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async reclaimIntent(
    intentId: string,
    body: Confirm,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/intents/${encodeURIComponent(intentId)}/reclaim`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async listLedger(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<PageResult<LedgerEntry>> {
    const { data } = await this.requestJson<PageResult<LedgerEntry>>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/ledger${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async listAuditEvents(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<PageResult<AuditEvent>> {
    const { data } = await this.requestJson<PageResult<AuditEvent>>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/audit-events${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async listIncidents(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<PageResult<Incident>> {
    const { data } = await this.requestJson<PageResult<Incident>>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/incidents${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async listReports(treasuryId: string, cursor?: string, limit?: number): Promise<Report> {
    const { data } = await this.requestJson<Report>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/reports${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async listAgentProposals(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<PageResult<AgentProposal>> {
    const { data } = await this.requestJson<PageResult<AgentProposal>>(
      "GET",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/agent-proposals${this.pageQuery(cursor, limit)}`
    );
    return data;
  }

  async proposePlan(
    treasuryId: string,
    body: PlanRequest,
    idempotencyKey?: string
  ): Promise<AgentProposal> {
    const { data } = await this.requestJson<AgentProposal>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/agent-proposals`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async pauseTreasury(
    treasuryId: string,
    body: Confirm,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/pause`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async resumeTreasury(
    treasuryId: string,
    body: Confirm,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/resume`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async selectOrganization(orgId: string, idempotencyKey?: string): Promise<Identity> {
    const { data, headers } = await this.requestJson<Identity>(
      "POST",
      "/api/v1/auth/select-organization",
      {
        body: { orgId },
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    this.#identity = data;
    const rotatedCsrf = headers?.get("x-orbitra-csrf")?.trim();
    if (rotatedCsrf) {
      this.#csrf = rotatedCsrf;
    }
    if (this.#storage && this.#csrf) {
      const meta: PersistedSessionMeta = {
        user: data.user,
        csrf: this.#csrf,
        expiresAt: data.expiresAt,
      };
      this.#storage.setItem(SESSION_STORAGE_KEY, JSON.stringify(meta));
    }
    return data;
  }

  async listOrgMembers(orgId: string): Promise<{ items: User[] }> {
    const { data } = await this.requestJson<{ items: User[] }>(
      "GET",
      `/api/v1/organizations/${encodeURIComponent(orgId)}/members`
    );
    return data;
  }

  async listOrgInvitations(orgId: string): Promise<{ items: InvitationSummary[] }> {
    const { data } = await this.requestJson<{ items: InvitationSummary[] }>(
      "GET",
      `/api/v1/organizations/${encodeURIComponent(orgId)}/invitations`
    );
    return data;
  }

  async createOrgInvitation(
    orgId: string,
    body: CreateInvitationRequest,
    idempotencyKey?: string
  ): Promise<CreatedInvitation> {
    const { data } = await this.requestJson<CreatedInvitation>(
      "POST",
      `/api/v1/organizations/${encodeURIComponent(orgId)}/invitations`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async revokeOrgInvitation(
    orgId: string,
    invitationId: string,
    idempotencyKey?: string
  ): Promise<InvitationSummary> {
    const { data } = await this.requestJson<InvitationSummary>(
      "DELETE",
      `/api/v1/organizations/${encodeURIComponent(orgId)}/invitations/${encodeURIComponent(invitationId)}`,
      {
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async getPreparation(preparationId: string): Promise<PreparationDetail> {
    const { data } = await this.requestJson<PreparationDetail>(
      "GET",
      `/api/v1/preparations/${encodeURIComponent(preparationId)}`
    );
    return data;
  }

  async broadcastPreparation(
    preparationId: string,
    body: BroadcastRequest,
    idempotencyKey?: string
  ): Promise<{ httpStatus: number; result: BroadcastResponse }> {
    const { status, data } = await this.requestJson<BroadcastResponse>(
      "POST",
      `/api/v1/preparations/${encodeURIComponent(preparationId)}/broadcast`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
        acceptStatuses: [502],
      }
    );
    if (status === 502 && data.status !== "SUBMISSION_UNKNOWN") {
      throw new SessionError(502, {
        code: "DEPENDENCY_UNAVAILABLE",
        message: "Broadcast outcome unresolved.",
        nextStep: "Do not send again. Checking the original transaction.",
        retryable: false,
        traceId: ZERO_TRACE,
      });
    }
    return { httpStatus: status, result: data };
  }

  async prepareFunding(
    treasuryId: string,
    body: PrepareFundingRequest,
    idempotencyKey?: string
  ): Promise<Prepared> {
    const { data } = await this.requestJson<Prepared>(
      "POST",
      `/api/v1/treasuries/${encodeURIComponent(treasuryId)}/funding/prepare`,
      {
        body,
        requiresCsrf: true,
        idempotencyKey,
      }
    );
    return data;
  }

  async registerChallenge(params: {
    wallet: string;
    orgName: string;
    kind?: "SEP10";
  }): Promise<Challenge> {
    const { data } = await this.requestJson<Challenge>(
      "POST",
      "/api/v1/auth/register/challenge",
      {
        body: {
          wallet: params.wallet,
          orgName: params.orgName,
          kind: params.kind ?? "SEP10",
        },
        requiresCsrf: false,
      }
    );
    return data;
  }

  async registerVerify(params: {
    challengeId: string;
    signature: string;
    orgName: string;
  }): Promise<Identity> {
    const { data, headers } = await this.requestJson<Identity>(
      "POST",
      "/api/v1/auth/register/verify",
      {
        body: {
          challengeId: params.challengeId,
          signature: params.signature,
          orgName: params.orgName,
        },
        requiresCsrf: false,
      }
    );
    this.#identity = data;
    const responseCsrf = headers?.get("x-orbitra-csrf")?.trim();
    if (responseCsrf) {
      this.#csrf = responseCsrf;
    }
    if (this.#storage && this.#csrf) {
      const meta: PersistedSessionMeta = {
        user: data.user,
        csrf: this.#csrf,
        expiresAt: data.expiresAt,
      };
      this.#storage.setItem(SESSION_STORAGE_KEY, JSON.stringify(meta));
    }
    return data;
  }

  async inviteChallenge(params: {
    orgId: string;
    wallet: string;
    inviteToken: string;
    kind?: "SEP10";
  }): Promise<Challenge> {
    const { data } = await this.requestJson<Challenge>(
      "POST",
      "/api/v1/auth/invitations/challenge",
      {
        body: {
          orgId: params.orgId,
          wallet: params.wallet,
          inviteToken: params.inviteToken,
          kind: params.kind ?? "SEP10",
        },
        requiresCsrf: false,
      }
    );
    return data;
  }

  async inviteAccept(params: {
    challengeId: string;
    signature: string;
  }): Promise<Identity> {
    const { data, headers } = await this.requestJson<Identity>(
      "POST",
      "/api/v1/auth/invitations/accept",
      {
        body: {
          challengeId: params.challengeId,
          signature: params.signature,
        },
        requiresCsrf: false,
      }
    );
    this.#identity = data;
    const responseCsrf = headers?.get("x-orbitra-csrf")?.trim();
    if (responseCsrf) {
      this.#csrf = responseCsrf;
    }
    if (this.#storage && this.#csrf) {
      const meta: PersistedSessionMeta = {
        user: data.user,
        csrf: this.#csrf,
        expiresAt: data.expiresAt,
      };
      this.#storage.setItem(SESSION_STORAGE_KEY, JSON.stringify(meta));
    }
    return data;
  }
}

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
  readonly error: SessionError | null;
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

function defaultSleep(ms: number, signal?: AbortSignal): Promise<void> {
  if (ms <= 0 || signal?.aborted) {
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
  if (typeof document !== "undefined") {
    return document.visibilityState === "hidden";
  }
  return false;
}

function isReceiptBody(val: Receipt | Ack | null): val is Receipt {
  return val !== null && "actual" in val;
}

function mergeTransitions(
  existing: Map<string, Transition>,
  incoming: readonly Transition[]
): Transition[] {
  for (const t of incoming) {
    existing.set(`${t.revision}:${t.id}`, t);
  }
  return Array.from(existing.values()).sort((a, b) => {
    if (a.revision !== b.revision) {
      return a.revision - b.revision;
    }
    return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
  });
}

export class IntentPoller {
  readonly #client: OrbitraSessionClient;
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

  constructor(client: OrbitraSessionClient, options: PollIntentOptions) {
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
    this.#nowMs = options.nowMs ?? (() => Date.now());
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
      this.#snapshot = { ...this.#snapshot, stopReason: "MANUAL_STOP" };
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

    const intent = await this.#client.fetchIntent(this.#intentId);
    let nextCursor = this.#cursor;
    for (let pageCount = 0; pageCount < 20; pageCount++) {
      const page = await this.#client.fetchTimeline(this.#intentId, nextCursor);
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

    const ordered = mergeTransitions(this.#transitions, []);
    let receipt = this.#snapshot.receipt;
    let receiptStatus = this.#snapshot.receiptHttpStatus;

    const shouldReadReceipt =
      this.#fetchReceipt &&
      (intent.status === "COMPLETED" ||
        intent.status === "RECEIVED" ||
        intent.status === "ACTION_PENDING" ||
        intent.status === "ACTION_FAILED" ||
        intent.status === "RECOVERABLE");
    if (shouldReadReceipt && !isReceiptBody(receipt)) {
      const fetched = await this.#client.fetchReceipt(this.#intentId);
      if (fetched) {
        receipt = fetched.body;
        receiptStatus = fetched.status;
      }
    }

    const lastObservedAt =
      ordered.length > 0
        ? ordered[ordered.length - 1].observedAt
        : `${new Date(now).toISOString().slice(0, 19)}Z`;
    const elapsedMs = Math.max(0, now - this.#sessionStartMs);
    const currentIntervalMs =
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
      transitions: ordered,
      receipt,
      receiptHttpStatus: receiptStatus,
      lastObservedAt,
      lastPolledAtMs: now,
      currentIntervalMs,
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
    this.#abortController = new AbortController();
    const signal = this.#abortController.signal;

    const onExternalAbort = () => this.#abortController?.abort();
    this.#externalSignal?.addEventListener("abort", onExternalAbort, { once: true });

    try {
      while (!this.#manualStopped && !this.#externalSignal?.aborted) {
        const snap = await this.pollOnce();
        if (snap.stopReason !== "RUNNING") {
          return snap;
        }
        const remainingMs = Math.max(0, this.#maxDurationMs - snap.elapsedMs);
        if (remainingMs === 0) {
          this.#snapshot = { ...snap, stopReason: "TIMEOUT" };
          return this.#snapshot;
        }
        await this.#sleep(Math.min(snap.currentIntervalMs, remainingMs), signal);
      }
      if (this.#externalSignal?.aborted && this.#snapshot.stopReason === "RUNNING") {
        this.#snapshot = { ...this.#snapshot, stopReason: "ABORTED" };
      }
      return this.#snapshot;
    } finally {
      this.#externalSignal?.removeEventListener("abort", onExternalAbort);
    }
  }
}

export async function pollIntent(
  client: OrbitraSessionClient,
  options: PollIntentOptions
): Promise<PollSnapshot> {
  return new IntentPoller(client, options).start();
}

export interface ReloadRecoveryResult {
  readonly identity: Identity | null;
  readonly pending: PendingIntentSnapshot | null;
  readonly snapshot: PollSnapshot | null;
  readonly message: string;
}

export async function restoreIntentAfterReload(
  client: OrbitraSessionClient,
  storage: StorageLike | null | undefined,
  options?: { stopOnRecoverable?: boolean }
): Promise<ReloadRecoveryResult> {
  const identity = await client.restoreSession();
  const pending = loadPendingIntentSnapshot(storage);
  if (!identity) {
    return {
      identity: null,
      pending,
      snapshot: null,
      message: SCREEN_STATES.disconnected,
    };
  }
  if (!pending) {
    return {
      identity,
      pending: null,
      snapshot: null,
      message: "Session restored with no pending reload transaction.",
    };
  }

  const poller = new IntentPoller(client, {
    intentId: pending.intentId,
    stopOnRecoverable: options?.stopOnRecoverable ?? true,
  });
  const snapshot = await poller.pollOnce();
  if (
    snapshot.intent &&
    DEFAULT_TERMINAL_STATUSES.has(snapshot.intent.status)
  ) {
    clearPendingIntentSnapshot(storage);
  }
  return {
    identity,
    pending,
    snapshot,
    message:
      snapshot.intent?.status === "SUBMISSION_UNKNOWN"
        ? SCREEN_STATES.unknown
        : `Observed intent outcome: ${snapshot.intent?.status ?? "UNKNOWN"}.`,
  };
}

export const SESSION_DEFAULT_NETWORKS = {
  stellar: STELLAR_TESTNET_NETWORK,
  evm: SEPOLIA_NETWORK,
} as const;

export type SigningResumePlan =
  | { readonly action: "NONE"; readonly reason: string }
  | { readonly action: "POLL"; readonly reason: string; readonly queueSubmit: false }
  | { readonly action: "SIGN"; readonly reason: string; readonly queueSubmit: false }
  | { readonly action: "BLOCK"; readonly code: "FORBIDDEN" | "STATE_CONFLICT"; readonly reason: string };

/**
 * Decides how to continue an interrupted signing, on this or another device, from server state only.
 * A submitted or unknown attempt is polled by its original reference; it is never prepared or submitted again.
 * A fresh signature needs the expected wallet and an unexpired approval.
 */
export function planSigningResume(input: {
  readonly status: Status;
  readonly activeWallet: string;
  readonly expectedWallet: string;
  readonly approvalExpiresAt: string | null;
  readonly nowMs: number;
}): SigningResumePlan {
  const { status } = input;
  if (DEFAULT_TERMINAL_STATUSES.has(status)) {
    return { action: "NONE", reason: "Intent is final; nothing to resume." };
  }
  if (["SUBMISSION_UNKNOWN", "SUBMITTED", "FINALIZED", "PENDING", "DELAYED"].includes(status)) {
    return { action: "POLL", queueSubmit: false, reason: "Source attempt exists. Observe the original transaction; do not sign again." };
  }
  if (status !== "PREPARED" && status !== "AUTHORIZED" && status !== "RESERVED") {
    return { action: "NONE", reason: "No signing step is pending for this status." };
  }
  const expiry = input.approvalExpiresAt === null ? Number.NaN : Date.parse(input.approvalExpiresAt);
  if (!Number.isFinite(expiry) || expiry <= input.nowMs) {
    return { action: "BLOCK", code: "STATE_CONFLICT", reason: "Authorization is stale or expired. Request a new approval before signing." };
  }
  if (!input.expectedWallet || input.activeWallet.toLowerCase() !== input.expectedWallet.toLowerCase()) {
    return { action: "BLOCK", code: "FORBIDDEN", reason: "Connected wallet is not the authorized signer for this intent." };
  }
  return { action: "SIGN", queueSubmit: false, reason: "Authorized signer connected; sign once." };
}

const QUOTE_STORAGE_KEY = "orbitra.quotes";
type QuoteStore = Pick<Storage, "getItem" | "setItem">;

function readQuotes(storage: QuoteStore | null): Quote[] {
  try {
    const list: unknown = JSON.parse(storage?.getItem(QUOTE_STORAGE_KEY) ?? "[]");
    return Array.isArray(list)
      ? (list as Quote[]).filter((q) => typeof q?.id === "string" && /^\d+$/.test(q.gross) && typeof q.expiresAt === "string")
      : [];
  } catch {
    return [];
  }
}

/** The API has no quote read and the Intent record has no amount, so this browser keeps the quotes it created. */
export function rememberQuote(storage: QuoteStore | null, quote: Quote): void {
  try {
    storage?.setItem(QUOTE_STORAGE_KEY, JSON.stringify([quote, ...readQuotes(storage).filter((q) => q.id !== quote.id)].slice(0, 50)));
  } catch {
    // Storage full or blocked: the amount is only shown until reload.
  }
}

export function storedQuote(storage: QuoteStore | null, id: string): Quote | undefined {
  return readQuotes(storage).find((q) => q.id === id);
}

/** Null when the quote is unknown to this browser. */
export function quoteSecondsLeft(expiresAt: string | undefined, nowMs: number): number | null {
  const at = expiresAt ? Date.parse(expiresAt) : Number.NaN;
  return Number.isFinite(at) ? Math.max(0, Math.ceil((at - nowMs) / 1000)) : null;
}
