import type { components } from "@orbitra/generated-types";
import { OrbitraError, OrbitraUnavailableError } from "./index.ts";

export type R3Role = components["schemas"]["Role"];
export type R3NetworkId = components["schemas"]["NetworkId"];
export type R3Phase = components["schemas"]["Phase"];
export type R3Challenge = components["schemas"]["Challenge"];
export type R3User = components["schemas"]["User"];
export type R3Identity = components["schemas"]["Identity"];
export type R3Prepared = components["schemas"]["Prepared"];
export type R3Error = components["schemas"]["Error"];
export type TreasuryMember = components["schemas"]["TreasuryMember"];
export type TreasuryMemberInput = components["schemas"]["TreasuryMemberInput"];
export type TreasuryMemberChange = components["schemas"]["TreasuryMemberChange"];

export interface RegisterChallengeRequest {
  readonly wallet: string;
  readonly orgName: string;
  readonly kind?: "SEP10";
}

export interface RegisterVerifyRequest {
  readonly challengeId: string;
  readonly signature: string;
  readonly orgName: string;
}

export interface InviteChallengeRequest {
  readonly orgId: string;
  readonly wallet: string;
  readonly inviteToken: string;
  readonly kind?: "SEP10";
}

export interface InviteAcceptRequest {
  readonly challengeId: string;
  readonly signature: string;
}

export interface SelectOrgRequest {
  readonly orgId: string;
}

export interface CreateInvitationRequest {
  readonly wallet: string;
  readonly role: R3Role;
  readonly expiresAt: string;
}

export interface InvitationSummary {
  readonly id: string;
  readonly orgId: string;
  readonly wallet: string;
  readonly role: R3Role;
  readonly expiresAt: string;
  readonly usedAt: string | null;
  readonly revokedAt: string | null;
  readonly createdAt: string;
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
  readonly phase: R3Phase;
  readonly network: R3NetworkId;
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
  readonly network: R3NetworkId;
}

export interface BroadcastResponse {
  readonly preparationId: string;
  readonly txHash: string;
  readonly status: string;
  readonly rpcStatus: string | null;
  readonly nextStep: string | null;
}

export interface BroadcastOutcome {
  readonly status: 202 | 422 | 502;
  readonly body: BroadcastResponse;
}

export interface PrepareFundingRequest {
  readonly network: R3NetworkId;
  readonly asset: string;
  readonly amount: string;
  readonly signer: string;
  readonly until?: string;
}

export interface R3AuthResult {
  readonly status: number;
  readonly identity: R3Identity;
  readonly csrfToken: string | null;
}

export interface R3MutationOptions {
  readonly csrf?: string;
  readonly idempotencyKey?: string;
  readonly signal?: AbortSignal;
}

export interface R3ClientConfig {
  readonly baseUrl: string;
  readonly fetch?: typeof globalThis.fetch;
  readonly csrf?: string;
  readonly origin?: string;
  readonly timeoutMs?: number;
}

const ZERO_TRACE = "00000000-0000-4000-8000-000000000000";

function isLoopback(hostname: string): boolean {
  return (
    hostname === "localhost" ||
    hostname === "127.0.0.1" ||
    hostname === "[::1]" ||
    hostname === "::1"
  );
}

function assertSafeUrl(rawBaseUrl: string, origin?: string): URL {
  const parsed = origin ? new URL(rawBaseUrl, origin) : new URL(rawBaseUrl);
  if (parsed.username || parsed.password || parsed.search || parsed.hash) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: "SDK baseUrl must be a clean origin or base path.",
      nextStep: "Remove credentials, query parameters, and fragments.",
      retryable: false,
      traceId: ZERO_TRACE,
    });
  }
  const safe = parsed.protocol === "https:" || (parsed.protocol === "http:" && isLoopback(parsed.hostname));
  if (!safe) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: "SDK baseUrl must use HTTPS except on loopback hosts.",
      nextStep: "Use https:// or loopback http://.",
      retryable: false,
      traceId: ZERO_TRACE,
    });
  }
  if (origin) {
    const originUrl = new URL(origin);
    if (parsed.origin !== originUrl.origin) {
      throw new OrbitraError(400, {
        code: "INVALID_REQUEST",
        message: "SDK baseUrl must match the active origin.",
        nextStep: "Use a same-origin baseUrl.",
        retryable: false,
        traceId: ZERO_TRACE,
      });
    }
  }
  return parsed;
}

function safeSegment(name: string, value: string): string {
  if (
    !value ||
    value.includes("/") ||
    value.includes("\\") ||
    value.includes("?") ||
    value.includes("#") ||
    value.includes("..")
  ) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: `Invalid path parameter: ${name}.`,
      nextStep: "Provide a canonical identifier.",
      retryable: false,
      traceId: ZERO_TRACE,
    });
  }
  return encodeURIComponent(value);
}

function isErrorPayload(value: unknown): value is R3Error {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const obj = value as Record<string, unknown>;
  return (
    typeof obj.code === "string" &&
    typeof obj.message === "string" &&
    typeof obj.nextStep === "string" &&
    typeof obj.retryable === "boolean" &&
    typeof obj.traceId === "string"
  );
}

function makeUuid(): string {
  if (typeof globalThis.crypto?.randomUUID === "function") {
    return globalThis.crypto.randomUUID();
  }
  throw new OrbitraError(400, {
    code: "INVALID_REQUEST",
    message: "Missing Idempotency-Key and crypto.randomUUID is unavailable.",
    nextStep: "Provide an explicit UUIDv4 idempotencyKey option.",
    retryable: false,
    traceId: ZERO_TRACE,
  });
}

export class OrbitraR3Client {
  readonly #baseUrl: URL;
  readonly #fetchFn: typeof globalThis.fetch;
  readonly #timeoutMs: number;
  #csrf: string | undefined;

  constructor(config: R3ClientConfig) {
    this.#baseUrl = assertSafeUrl(config.baseUrl, config.origin);
    const fn = config.fetch ?? globalThis.fetch?.bind(globalThis);
    if (typeof fn !== "function") {
      throw new OrbitraUnavailableError("No fetch implementation available.");
    }
    this.#fetchFn = fn;
    this.#csrf = config.csrf;
    this.#timeoutMs = config.timeoutMs ?? 10_000;
  }

  getCsrfToken(): string | undefined {
    return this.#csrf;
  }

  setCsrfToken(token: string | undefined): void {
    this.#csrf = token;
  }

  async #request<T>(
    method: "GET" | "POST" | "PUT" | "DELETE",
    apiPath: string,
    opts?: {
      body?: unknown;
      requiresCsrf?: boolean;
      mutation?: R3MutationOptions;
      acceptStatuses?: readonly number[];
    }
  ): Promise<{ status: number; data: T; headers: Headers }> {
    const basePath = this.#baseUrl.pathname === "/" ? "" : this.#baseUrl.pathname.replace(/\/+$/, "");
    const target = new URL(`${this.#baseUrl.origin}${basePath}${apiPath}`);
    const headers = new Headers({ Accept: "application/json" });
    if (opts?.body !== undefined) {
      headers.set("Content-Type", "application/json");
    }
    if (opts?.requiresCsrf) {
      const csrf = opts.mutation?.csrf ?? this.#csrf;
      if (!csrf) {
        throw new OrbitraError(400, {
          code: "INVALID_REQUEST",
          message: "Missing X-Orbitra-CSRF token.",
          nextStep: "Authenticate and pass the rotated X-Orbitra-CSRF token.",
          retryable: false,
          traceId: ZERO_TRACE,
        });
      }
      headers.set("X-Orbitra-CSRF", csrf);
      headers.set("Idempotency-Key", opts.mutation?.idempotencyKey ?? makeUuid());
    }
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), this.#timeoutMs);
    if (opts?.mutation?.signal) {
      opts.mutation.signal.addEventListener("abort", () => controller.abort(), { once: true });
    }
    let response: Response;
    try {
      response = await this.#fetchFn(target.toString(), {
        method,
        headers,
        body: opts?.body !== undefined ? JSON.stringify(opts.body) : undefined,
        credentials: "include",
        signal: controller.signal,
      });
    } catch (err) {
      clearTimeout(timer);
      throw new OrbitraUnavailableError(
        err instanceof Error ? err.message : "Orbitra R3 request failed."
      );
    }
    clearTimeout(timer);
    const raw = await response.text();
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch {
      throw new OrbitraError(response.status, {
        code: response.status === 503 ? "DEPENDENCY_UNAVAILABLE" : "INTERNAL",
        message: "Invalid JSON response from Orbitra API.",
        nextStep: "Inspect /status before repeating.",
        retryable: response.status >= 500,
        traceId: ZERO_TRACE,
      });
    }
    const accepted =
      (response.status >= 200 && response.status < 300) ||
      (opts?.acceptStatuses?.includes(response.status) ?? false);
    if (!accepted) {
      if (isErrorPayload(parsed)) {
        if (parsed.code === "DEPENDENCY_UNAVAILABLE" || response.status === 503) {
          throw new OrbitraUnavailableError(
            parsed.message,
            parsed.nextStep,
            parsed.traceId,
            response.status
          );
        }
        throw new OrbitraError(response.status, parsed);
      }
      throw new OrbitraError(response.status, {
        code: response.status === 503 ? "DEPENDENCY_UNAVAILABLE" : "INTERNAL",
        message: `HTTP ${response.status} from Orbitra API.`,
        nextStep: "Inspect request state before retrying.",
        retryable: response.status >= 500,
        traceId: ZERO_TRACE,
      });
    }
    return { status: response.status, data: parsed as T, headers: response.headers };
  }

  async registerChallenge(body: RegisterChallengeRequest): Promise<R3Challenge> {
    const { data } = await this.#request<R3Challenge>("POST", "/api/v1/auth/register/challenge", {
      body: { wallet: body.wallet, orgName: body.orgName, kind: body.kind ?? "SEP10" },
    });
    return data;
  }

  async registerVerify(body: RegisterVerifyRequest): Promise<R3AuthResult> {
    const { status, data, headers } = await this.#request<R3Identity>(
      "POST",
      "/api/v1/auth/register/verify",
      { body }
    );
    const csrfToken = headers.get("x-orbitra-csrf")?.trim() || null;
    if (csrfToken) this.#csrf = csrfToken;
    return { status, identity: data, csrfToken };
  }

  async inviteChallenge(body: InviteChallengeRequest): Promise<R3Challenge> {
    const { data } = await this.#request<R3Challenge>("POST", "/api/v1/auth/invitations/challenge", {
      body: {
        orgId: body.orgId,
        wallet: body.wallet,
        inviteToken: body.inviteToken,
        kind: body.kind ?? "SEP10",
      },
    });
    return data;
  }

  async inviteAccept(body: InviteAcceptRequest): Promise<R3AuthResult> {
    const { status, data, headers } = await this.#request<R3Identity>(
      "POST",
      "/api/v1/auth/invitations/accept",
      { body }
    );
    const csrfToken = headers.get("x-orbitra-csrf")?.trim() || null;
    if (csrfToken) this.#csrf = csrfToken;
    return { status, identity: data, csrfToken };
  }

  async selectOrganization(
    body: SelectOrgRequest,
    mutation?: R3MutationOptions
  ): Promise<R3AuthResult> {
    const { status, data, headers } = await this.#request<R3Identity>(
      "POST",
      "/api/v1/auth/select-organization",
      { body, requiresCsrf: true, mutation }
    );
    const csrfToken = headers.get("x-orbitra-csrf")?.trim() || null;
    if (csrfToken) this.#csrf = csrfToken;
    return { status, identity: data, csrfToken };
  }

  async listOrgMembers(orgId: string): Promise<{ items: R3User[] }> {
    const { data } = await this.#request<{ items: R3User[] }>(
      "GET",
      `/api/v1/organizations/${safeSegment("orgId", orgId)}/members`
    );
    return data;
  }

  async listOrgInvitations(orgId: string): Promise<{ items: InvitationSummary[] }> {
    const { data } = await this.#request<{ items: InvitationSummary[] }>(
      "GET",
      `/api/v1/organizations/${safeSegment("orgId", orgId)}/invitations`
    );
    return data;
  }

  async createOrgInvitation(
    orgId: string,
    body: CreateInvitationRequest,
    mutation?: R3MutationOptions
  ): Promise<CreatedInvitation> {
    const { data } = await this.#request<CreatedInvitation>(
      "POST",
      `/api/v1/organizations/${safeSegment("orgId", orgId)}/invitations`,
      { body, requiresCsrf: true, mutation }
    );
    return data;
  }

  async revokeOrgInvitation(
    orgId: string,
    invitationId: string,
    mutation?: R3MutationOptions
  ): Promise<InvitationSummary> {
    const { data } = await this.#request<InvitationSummary>(
      "DELETE",
      `/api/v1/organizations/${safeSegment("orgId", orgId)}/invitations/${safeSegment("invitationId", invitationId)}`,
      { requiresCsrf: true, mutation }
    );
    return data;
  }

  /** Users narrowed to read-only on this treasury; everyone else keeps the organization role. */
  async listTreasuryMembers(treasuryId: string): Promise<{ items: TreasuryMember[] }> {
    const { data } = await this.#request<{ items: TreasuryMember[] }>(
      "GET",
      `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/members`
    );
    return data;
  }

  /** Narrows a user to read-only on this treasury. */
  async putTreasuryMember(
    treasuryId: string,
    userId: string,
    body: TreasuryMemberInput,
    mutation?: R3MutationOptions
  ): Promise<TreasuryMemberChange> {
    const { data } = await this.#request<TreasuryMemberChange>(
      "PUT",
      `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/members/${safeSegment("userId", userId)}`,
      { body, requiresCsrf: true, mutation }
    );
    return data;
  }

  /** Removes the narrowing: the user gets the full organization role back. It does not remove access. */
  async deleteTreasuryMember(
    treasuryId: string,
    userId: string,
    mutation?: R3MutationOptions
  ): Promise<TreasuryMemberChange> {
    const { data } = await this.#request<TreasuryMemberChange>(
      "DELETE",
      `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/members/${safeSegment("userId", userId)}`,
      { requiresCsrf: true, mutation }
    );
    return data;
  }

  async getPreparation(preparationId: string): Promise<PreparationDetail> {
    const { data } = await this.#request<PreparationDetail>(
      "GET",
      `/api/v1/preparations/${safeSegment("preparationId", preparationId)}`
    );
    return data;
  }

  async broadcastPreparation(
    preparationId: string,
    body: BroadcastRequest,
    mutation?: R3MutationOptions
  ): Promise<BroadcastOutcome> {
    const { status, data } = await this.#request<BroadcastResponse>(
      "POST",
      `/api/v1/preparations/${safeSegment("preparationId", preparationId)}/broadcast`,
      { body, requiresCsrf: true, mutation, acceptStatuses: [422, 502] }
    );
    return { status: status as 202 | 422 | 502, body: data };
  }

  async prepareFunding(
    treasuryId: string,
    body: PrepareFundingRequest,
    mutation?: R3MutationOptions
  ): Promise<R3Prepared> {
    const { data } = await this.#request<R3Prepared>(
      "POST",
      `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/funding/prepare`,
      { body, requiresCsrf: true, mutation }
    );
    return data;
  }
}
