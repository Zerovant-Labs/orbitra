import type { components, operations, paths } from "@orbitra/generated-types";

export type { components, operations, paths };

export type ErrorCode = components["schemas"]["ErrorCode"];
export type ErrorSchema = components["schemas"]["Error"];

export type POnlyOperationId = "webhooks" | "subscribe" | "unsubscribe";
export type HOperationId = Exclude<keyof operations, POnlyOperationId>;

type PathParamsOf<Op extends HOperationId> =
  operations[Op]["parameters"] extends { path: infer P }
    ? [P] extends [never]
      ? never
      : P
    : never;

type QueryParamsOf<Op extends HOperationId> =
  operations[Op]["parameters"] extends { query?: infer Q }
    ? [Q] extends [never]
      ? never
      : Exclude<Q, undefined>
    : never;

type HeaderParamsOf<Op extends HOperationId> =
  operations[Op]["parameters"] extends { header: infer H }
    ? [H] extends [never]
      ? never
      : H
    : never;

type RequestBodyOf<Op extends HOperationId> =
  operations[Op] extends { requestBody: { content: { "application/json": infer B } } }
    ? B
    : never;

type RequestPartPath<Op extends HOperationId> = [PathParamsOf<Op>] extends [never]
  ? Record<never, never>
  : { path: PathParamsOf<Op> };

type RequestPartQuery<Op extends HOperationId> = [QueryParamsOf<Op>] extends [never]
  ? Record<never, never>
  : { query?: QueryParamsOf<Op> };

type RequestPartHeaders<Op extends HOperationId> = [HeaderParamsOf<Op>] extends [never]
  ? Record<never, never>
  : { headers?: Partial<HeaderParamsOf<Op>> };

type RequestPartBody<Op extends HOperationId> = [RequestBodyOf<Op>] extends [never]
  ? Record<never, never>
  : { body: RequestBodyOf<Op> };

export type RequestFor<Op extends HOperationId> = RequestPartPath<Op> &
  RequestPartQuery<Op> &
  RequestPartHeaders<Op> &
  RequestPartBody<Op>;

type SuccessStatusCode = 200 | 201 | 202;

export type ResponseFor<Op extends HOperationId> = Op extends "ready"
  ? components["schemas"]["HealthResponse"]
  : {
      [S in keyof operations[Op]["responses"] & SuccessStatusCode]:
        operations[Op]["responses"][S] extends { content: { "application/json": infer T } }
          ? T
          : never;
    }[keyof operations[Op]["responses"] & SuccessStatusCode];

export interface OrbitraConfig {
  baseUrl?: string;
  fetch?: typeof globalThis.fetch;
  csrf?: components["schemas"]["Hash"];
  timeoutMs?: number;
  origin?: string;
  sleep?: (ms: number) => Promise<void>;
  jitter?: () => number;
}

const DEFAULT_TIMEOUT_MS = 10_000;
const MAX_GET_RETRIES = 2;
const ZERO_TRACE_ID = "00000000-0000-4000-8000-000000000000";
const RESPONSE_STATUS = new WeakMap<object, number>();

export function getResponseStatus(response: object): number | undefined {
  return RESPONSE_STATUS.get(response);
}

export class OrbitraError extends Error {
  readonly status: number;
  readonly code: ErrorCode;
  readonly nextStep: string;
  readonly retryable: boolean;
  readonly traceId: string;
  readonly error: ErrorSchema;
  readonly retryAfterSeconds: number | undefined;

  constructor(status: number, error: ErrorSchema, retryAfterSeconds?: number) {
    super(error.message);
    this.name = "OrbitraError";
    this.status = status;
    this.code = error.code;
    this.nextStep = error.nextStep;
    this.retryable = error.retryable;
    this.traceId = error.traceId;
    this.error = error;
    this.retryAfterSeconds = retryAfterSeconds;
  }
}

export class OrbitraUnavailableError extends OrbitraError {
  override readonly code: "DEPENDENCY_UNAVAILABLE" = "DEPENDENCY_UNAVAILABLE";

  constructor(
    message = "Orbitra SDK operations are unavailable.",
    nextStep = "Check status before continuing.",
    traceId = ZERO_TRACE_ID,
    status = 503,
    retryAfterSeconds?: number,
  ) {
    super(
      status,
      {
        code: "DEPENDENCY_UNAVAILABLE",
        message,
        nextStep,
        retryable: true,
        traceId,
      },
      retryAfterSeconds,
    );
    this.name = "OrbitraUnavailableError";
  }
}

type HttpMethod = "GET" | "POST" | "DELETE";

interface OperationSpec {
  readonly op: HOperationId;
  readonly method: HttpMethod;
  readonly pathTemplate: string;
  readonly hasBody: boolean;
  readonly requiresCsrf: boolean;
}

interface GenericParams {
  path?: Record<string, string>;
  query?: Record<string, string | number | undefined>;
  headers?: Record<string, string | undefined>;
  body?: unknown;
}

function isLoopbackHost(hostname: string): boolean {
  return (
    hostname === "localhost" ||
    hostname === "127.0.0.1" ||
    hostname === "[::1]" ||
    hostname === "::1"
  );
}

function currentBrowserOrigin(): string | undefined {
  if (typeof globalThis === "undefined") {
    return undefined;
  }
  const loc = (globalThis as { location?: { origin?: string } }).location;
  if (loc && typeof loc.origin === "string" && loc.origin !== "null" && loc.origin.length > 0) {
    return loc.origin;
  }
  return undefined;
}

function validateUrlSecurity(url: URL, expectedOrigin?: string): void {
  if (url.username.length > 0 || url.password.length > 0) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: "SDK baseUrl must not include credentials.",
      nextStep: "Remove username or password from baseUrl.",
      retryable: false,
      traceId: ZERO_TRACE_ID,
    });
  }
  if (url.search.length > 0 || url.hash.length > 0) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: "SDK baseUrl must not include query parameters or fragments.",
      nextStep: "Pass a clean origin or base path in baseUrl.",
      retryable: false,
      traceId: ZERO_TRACE_ID,
    });
  }
  const isHttps = url.protocol === "https:";
  const isLoopbackHttp = url.protocol === "http:" && isLoopbackHost(url.hostname);
  if (!isHttps && !isLoopbackHttp) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: "SDK baseUrl must use HTTPS except on loopback hosts.",
      nextStep: "Use an https:// URL or http://localhost / 127.0.0.1 / [::1].",
      retryable: false,
      traceId: ZERO_TRACE_ID,
    });
  }
  if (expectedOrigin !== undefined && url.origin !== expectedOrigin) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: "SDK baseUrl must be same-origin with the active origin.",
      nextStep: "Configure baseUrl to match the application origin.",
      retryable: false,
      traceId: ZERO_TRACE_ID,
    });
  }
}

function normalizeBaseUrl(rawBaseUrl: string, explicitOrigin?: string): URL {
  const originContext = explicitOrigin ?? currentBrowserOrigin();
  let expectedOrigin: string | undefined;
  if (originContext !== undefined) {
    let originUrl: URL;
    try {
      originUrl = new URL(originContext);
    } catch {
      throw new OrbitraError(400, {
        code: "INVALID_REQUEST",
        message: "Invalid SDK origin configuration.",
        nextStep: "Provide a valid HTTPS or loopback origin.",
        retryable: false,
        traceId: ZERO_TRACE_ID,
      });
    }
    validateUrlSecurity(originUrl);
    expectedOrigin = originUrl.origin;
  }

  let parsed: URL;
  try {
    parsed = expectedOrigin !== undefined ? new URL(rawBaseUrl, expectedOrigin) : new URL(rawBaseUrl);
  } catch {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: "Invalid SDK baseUrl.",
      nextStep: "Provide a valid HTTPS or loopback baseUrl.",
      retryable: false,
      traceId: ZERO_TRACE_ID,
    });
  }

  validateUrlSecurity(parsed, expectedOrigin);
  return parsed;
}

function validatePathSegment(name: string, rawValue: unknown): string {
  if (typeof rawValue !== "string" || rawValue.length === 0) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: `Missing required path parameter: ${name}.`,
      nextStep: "Provide a valid path identifier.",
      retryable: false,
      traceId: ZERO_TRACE_ID,
    });
  }
  if (
    rawValue.includes("/") ||
    rawValue.includes("\\") ||
    rawValue.includes("?") ||
    rawValue.includes("#") ||
    rawValue === "." ||
    rawValue === ".." ||
    rawValue.includes("..")
  ) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: `Invalid path parameter: ${name}.`,
      nextStep: "Provide a canonical identifier without path separators.",
      retryable: false,
      traceId: ZERO_TRACE_ID,
    });
  }
  return encodeURIComponent(rawValue);
}

function parseRetryAfterSeconds(headers: Headers): number | undefined {
  const raw = headers.get("retry-after");
  if (!raw) {
    return undefined;
  }
  const trimmed = raw.trim();
  if (/^[0-9]+$/.test(trimmed)) {
    const secs = Number(trimmed);
    return Number.isFinite(secs) && secs >= 0 ? secs : undefined;
  }
  const parsedDate = Date.parse(trimmed);
  if (Number.isFinite(parsedDate)) {
    const deltaMs = parsedDate - Date.now();
    return deltaMs > 0 ? Math.ceil(deltaMs / 1000) : 0;
  }
  return undefined;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isErrorSchema(value: unknown): value is ErrorSchema {
  if (!isRecord(value)) {
    return false;
  }
  return (
    typeof value.code === "string" &&
    typeof value.message === "string" &&
    typeof value.nextStep === "string" &&
    typeof value.retryable === "boolean" &&
    typeof value.traceId === "string"
  );
}

function isHealthResponse(value: unknown): value is components["schemas"]["HealthResponse"] {
  if (!isRecord(value)) {
    return false;
  }
  return (
    (value.status === "OK" || value.status === "DEGRADED" || value.status === "UNKNOWN") &&
    typeof value.checkedAt === "string" &&
    !("code" in value)
  );
}

function fallbackErrorForStatus(status: number, message?: string): ErrorSchema {
  const map: Record<number, { code: ErrorCode; message: string; nextStep: string; retryable: boolean }> = {
    400: {
      code: "INVALID_REQUEST",
      message: "Check the highlighted fields.",
      nextStep: "Edit the request.",
      retryable: false,
    },
    401: {
      code: "SESSION_REQUIRED",
      message: "Your session has ended.",
      nextStep: "Connect your wallet again.",
      retryable: false,
    },
    403: {
      code: "FORBIDDEN",
      message: "You lack the required permission.",
      nextStep: "Ask a treasury administrator.",
      retryable: false,
    },
    404: {
      code: "NOT_FOUND",
      message: "This record is unavailable.",
      nextStep: "Check the treasury and identifier.",
      retryable: false,
    },
    409: {
      code: "STATE_CONFLICT",
      message: "The operation changed.",
      nextStep: "Refresh the timeline.",
      retryable: false,
    },
    413: {
      code: "TOO_LARGE",
      message: "Request exceeds the limit.",
      nextStep: "Reduce the request size.",
      retryable: false,
    },
    422: {
      code: "POLICY_DENIED",
      message: "Policy prevents this transfer.",
      nextStep: "Review policy limits.",
      retryable: false,
    },
    429: {
      code: "RATE_LIMITED",
      message: "Too many requests.",
      nextStep: "Wait for Retry-After.",
      retryable: true,
    },
    503: {
      code: "DEPENDENCY_UNAVAILABLE",
      message: "A required service is unavailable.",
      nextStep: "Check status before continuing.",
      retryable: true,
    },
  };
  const entry = map[status] ?? {
    code: status >= 500 ? ("INTERNAL" as const) : ("INVALID_REQUEST" as const),
    message: "We could not complete the request.",
    nextStep: "Check operation history.",
    retryable: status >= 500,
  };
  return {
    code: entry.code,
    message: message && message.length > 0 ? message : entry.message,
    nextStep: entry.nextStep,
    retryable: entry.retryable,
    traceId: ZERO_TRACE_ID,
  };
}

function defaultSleep(ms: number): Promise<void> {
  if (ms <= 0) {
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    setTimeout(resolve, ms);
  });
}

function defaultJitter(): number {
  return Math.random();
}

export class Orbitra {
  readonly #baseUrl: URL | null;
  readonly #fetchFn: typeof globalThis.fetch | null;
  readonly #csrf: string | undefined;
  readonly #timeoutMs: number;
  readonly #sleep: (ms: number) => Promise<void>;
  readonly #jitter: () => number;

  constructor(config?: OrbitraConfig) {
    const timeoutMs = config?.timeoutMs ?? DEFAULT_TIMEOUT_MS;
    if (!Number.isFinite(timeoutMs) || timeoutMs <= 0) {
      throw new OrbitraError(400, {
        code: "INVALID_REQUEST",
        message: "timeoutMs must be a positive finite number.",
        nextStep: "Provide a positive timeoutMs in milliseconds.",
        retryable: false,
        traceId: ZERO_TRACE_ID,
      });
    }
    this.#timeoutMs = timeoutMs;
    this.#csrf = config?.csrf;
    this.#sleep = config?.sleep ?? defaultSleep;
    this.#jitter = config?.jitter ?? defaultJitter;

    if (!config || config.baseUrl === undefined) {
      this.#baseUrl = null;
      this.#fetchFn = null;
      return;
    }

    this.#baseUrl = normalizeBaseUrl(config.baseUrl, config.origin);
    const resolvedFetch = config.fetch ?? (typeof globalThis.fetch === "function" ? globalThis.fetch.bind(globalThis) : null);
    this.#fetchFn = resolvedFetch;
  }

  #buildUrl(pathTemplate: string, params?: GenericParams): string {
    const base = this.#baseUrl;
    if (!base) {
      throw new OrbitraUnavailableError();
    }
    const pathValues = params?.path ?? {};
    const resolvedPath = pathTemplate.replace(/\{(\w+)\}/g, (_match, key: string) =>
      validatePathSegment(key, pathValues[key]),
    );

    const basePath = base.pathname === "/" ? "" : base.pathname.replace(/\/+$/, "");
    const target = new URL(`${base.origin}${basePath}${resolvedPath}`);

    if (target.origin !== base.origin) {
      throw new OrbitraError(400, {
        code: "INVALID_REQUEST",
        message: "Resolved URL breached same-origin constraint.",
        nextStep: "Check path parameters.",
        retryable: false,
        traceId: ZERO_TRACE_ID,
      });
    }

    if (params?.query) {
      for (const [key, value] of Object.entries(params.query)) {
        if (value !== undefined) {
          target.searchParams.set(key, String(value));
        }
      }
    }
    return target.toString();
  }

  #computeRetryDelayMs(attempt: number, retryAfterSeconds?: number): number | null {
    const rawJitter = this.#jitter();
    const unitJitter = Number.isFinite(rawJitter) ? Math.min(1, Math.max(0, rawJitter)) : 0.5;
    if (retryAfterSeconds !== undefined) {
      const baseMs = retryAfterSeconds * 1000;
      if (baseMs > this.#timeoutMs) {
        return null;
      }
      const jitterMs = Math.floor(unitJitter * 50);
      return Math.min(this.#timeoutMs, baseMs + jitterMs);
    }
    const baseBackoff = 100 * 2 ** attempt;
    return Math.min(this.#timeoutMs, Math.floor(baseBackoff * (0.5 + 0.5 * unitJitter)));
  }

  async #execute<Op extends HOperationId>(spec: OperationSpec, params?: GenericParams): Promise<ResponseFor<Op>> {
    if (!this.#baseUrl || !this.#fetchFn) {
      throw new OrbitraUnavailableError();
    }

    const url = this.#buildUrl(spec.pathTemplate, params);
    const headers = new Headers();
    headers.set("Accept", "application/json");

    let serializedBody: string | undefined;
    if (spec.hasBody) {
      if (params?.body === undefined || params.body === null) {
        throw new OrbitraError(400, {
          code: "INVALID_REQUEST",
          message: `Operation ${spec.op} requires a JSON request body.`,
          nextStep: "Supply the required body object.",
          retryable: false,
          traceId: ZERO_TRACE_ID,
        });
      }
      headers.set("Content-Type", "application/json");
      serializedBody = JSON.stringify(params.body);
    }

    if (spec.requiresCsrf) {
      const csrf = params?.headers?.["X-Orbitra-CSRF"] ?? this.#csrf;
      if (!csrf || csrf.length === 0) {
        throw new OrbitraError(400, {
          code: "INVALID_REQUEST",
          message: `Operation ${spec.op} requires X-Orbitra-CSRF.`,
          nextStep: "Configure csrf on Orbitra or pass X-Orbitra-CSRF in headers.",
          retryable: false,
          traceId: ZERO_TRACE_ID,
        });
      }
      const idempotencyKey =
        params?.headers?.["Idempotency-Key"] ??
        (typeof globalThis.crypto?.randomUUID === "function" ? globalThis.crypto.randomUUID() : undefined);
      if (!idempotencyKey || idempotencyKey.length === 0) {
        throw new OrbitraError(400, {
          code: "INVALID_REQUEST",
          message: `Operation ${spec.op} requires Idempotency-Key.`,
          nextStep: "Provide a UUIDv4 Idempotency-Key header.",
          retryable: false,
          traceId: ZERO_TRACE_ID,
        });
      }
      headers.set("Idempotency-Key", idempotencyKey);
      headers.set("X-Orbitra-CSRF", csrf);
    }

    const maxRetries = spec.method === "GET" ? MAX_GET_RETRIES : 0;

    for (let attempt = 0; attempt <= maxRetries; attempt++) {
      const controller = new AbortController();
      const timer = setTimeout(() => {
        controller.abort();
      }, this.#timeoutMs);

      let response: Response;
      try {
        response = await this.#fetchFn(url, {
          method: spec.method,
          headers,
          body: serializedBody,
          signal: controller.signal,
        });
      } catch (err) {
        clearTimeout(timer);
        if (spec.method === "GET" && attempt < maxRetries) {
          const delay = this.#computeRetryDelayMs(attempt);
          if (delay !== null) {
            await this.#sleep(delay);
            continue;
          }
        }
        const reason = err instanceof Error && err.message.length > 0 ? err.message : "Orbitra transport failed.";
        throw new OrbitraUnavailableError(reason);
      }
      clearTimeout(timer);

      const status = response.status;
      const retryAfterSeconds = parseRetryAfterSeconds(response.headers);
      let rawText = "";
      try {
        rawText = await response.text();
      } catch {
        if (spec.method === "GET" && attempt < maxRetries) {
          const delay = this.#computeRetryDelayMs(attempt, retryAfterSeconds);
          if (delay !== null) {
            await this.#sleep(delay);
            continue;
          }
        }
        throw new OrbitraUnavailableError("Failed to read Orbitra response body.");
      }

      let parsed: unknown;
      try {
        parsed = JSON.parse(rawText);
      } catch {
        if (status === 503) {
          throw new OrbitraUnavailableError(
            "Orbitra returned malformed 503 response.",
            undefined,
            ZERO_TRACE_ID,
            503,
            retryAfterSeconds,
          );
        }
        throw new OrbitraError(
          status,
          fallbackErrorForStatus(status, "Invalid JSON payload received from Orbitra API."),
          retryAfterSeconds,
        );
      }

      const isReadyDegraded = spec.op === "ready" && status === 503 && isHealthResponse(parsed);
      const isReceiptSuccess = spec.op === "receipt" && (status === 200 || status === 202);
      const isGenericSuccess = status >= 200 && status < 300;

      if (isReadyDegraded || isReceiptSuccess || isGenericSuccess) {
        if (isRecord(parsed)) {
          RESPONSE_STATUS.set(parsed, status);
        }
        return parsed as ResponseFor<Op>;
      }

      const errorPayload = isErrorSchema(parsed) ? parsed : fallbackErrorForStatus(status);
      const isTransientStatus = status === 429 || status === 502 || status === 503 || status === 504;
      const shouldRetry =
        spec.method === "GET" && attempt < maxRetries && (isTransientStatus || errorPayload.retryable);

      if (shouldRetry) {
        const delay = this.#computeRetryDelayMs(attempt, retryAfterSeconds);
        if (delay !== null) {
          await this.#sleep(delay);
          continue;
        }
      }

      if (errorPayload.code === "DEPENDENCY_UNAVAILABLE" || status === 503) {
        throw new OrbitraUnavailableError(
          errorPayload.message,
          errorPayload.nextStep,
          errorPayload.traceId,
          status,
          retryAfterSeconds,
        );
      }

      throw new OrbitraError(status, errorPayload, retryAfterSeconds);
    }

    throw new OrbitraUnavailableError();
  }

  health(params?: RequestFor<"health">): Promise<ResponseFor<"health">> {
    return this.#execute<"health">(
      { op: "health", method: "GET", pathTemplate: "/healthz", hasBody: false, requiresCsrf: false },
      params as GenericParams | undefined,
    );
  }

  ready(params?: RequestFor<"ready">): Promise<ResponseFor<"ready">> {
    return this.#execute<"ready">(
      { op: "ready", method: "GET", pathTemplate: "/readyz", hasBody: false, requiresCsrf: false },
      params as GenericParams | undefined,
    );
  }

  capabilities(params?: RequestFor<"capabilities">): Promise<ResponseFor<"capabilities">> {
    return this.#execute<"capabilities">(
      { op: "capabilities", method: "GET", pathTemplate: "/api/v1/capabilities", hasBody: false, requiresCsrf: false },
      params as GenericParams | undefined,
    );
  }

  networks(params?: RequestFor<"networks">): Promise<ResponseFor<"networks">> {
    return this.#execute<"networks">(
      { op: "networks", method: "GET", pathTemplate: "/api/v1/networks", hasBody: false, requiresCsrf: false },
      params as GenericParams | undefined,
    );
  }

  assets(params?: RequestFor<"assets">): Promise<ResponseFor<"assets">> {
    return this.#execute<"assets">(
      { op: "assets", method: "GET", pathTemplate: "/api/v1/assets", hasBody: false, requiresCsrf: false },
      params as GenericParams | undefined,
    );
  }

  routes(params?: RequestFor<"routes">): Promise<ResponseFor<"routes">> {
    return this.#execute<"routes">(
      { op: "routes", method: "GET", pathTemplate: "/api/v1/routes", hasBody: false, requiresCsrf: false },
      params as GenericParams | undefined,
    );
  }

  challenge(params: RequestFor<"challenge">): Promise<ResponseFor<"challenge">> {
    return this.#execute<"challenge">(
      { op: "challenge", method: "POST", pathTemplate: "/api/v1/auth/challenge", hasBody: true, requiresCsrf: false },
      params as GenericParams,
    );
  }

  verify(params: RequestFor<"verify">): Promise<ResponseFor<"verify">> {
    return this.#execute<"verify">(
      { op: "verify", method: "POST", pathTemplate: "/api/v1/auth/verify", hasBody: true, requiresCsrf: false },
      params as GenericParams,
    );
  }

  logout(params?: RequestFor<"logout">): Promise<ResponseFor<"logout">> {
    return this.#execute<"logout">(
      { op: "logout", method: "POST", pathTemplate: "/api/v1/auth/logout", hasBody: false, requiresCsrf: true },
      params as GenericParams | undefined,
    );
  }

  me(params?: RequestFor<"me">): Promise<ResponseFor<"me">> {
    return this.#execute<"me">(
      { op: "me", method: "GET", pathTemplate: "/api/v1/me", hasBody: false, requiresCsrf: false },
      params as GenericParams | undefined,
    );
  }

  treasuries(params?: RequestFor<"treasuries">): Promise<ResponseFor<"treasuries">> {
    return this.#execute<"treasuries">(
      { op: "treasuries", method: "GET", pathTemplate: "/api/v1/treasuries", hasBody: false, requiresCsrf: false },
      params as GenericParams | undefined,
    );
  }

  createTreasury(params: RequestFor<"createTreasury">): Promise<ResponseFor<"createTreasury">> {
    return this.#execute<"createTreasury">(
      { op: "createTreasury", method: "POST", pathTemplate: "/api/v1/treasuries", hasBody: true, requiresCsrf: true },
      params as GenericParams,
    );
  }

  treasury(params: RequestFor<"treasury">): Promise<ResponseFor<"treasury">> {
    return this.#execute<"treasury">(
      { op: "treasury", method: "GET", pathTemplate: "/api/v1/treasuries/{treasuryId}", hasBody: false, requiresCsrf: false },
      params as GenericParams,
    );
  }

  accounts(params: RequestFor<"accounts">): Promise<ResponseFor<"accounts">> {
    return this.#execute<"accounts">(
      {
        op: "accounts",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/accounts",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  linkAccount(params: RequestFor<"linkAccount">): Promise<ResponseFor<"linkAccount">> {
    return this.#execute<"linkAccount">(
      {
        op: "linkAccount",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/accounts",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  balances(params: RequestFor<"balances">): Promise<ResponseFor<"balances">> {
    return this.#execute<"balances">(
      {
        op: "balances",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/balances",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  policies(params: RequestFor<"policies">): Promise<ResponseFor<"policies">> {
    return this.#execute<"policies">(
      {
        op: "policies",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/policies",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  createPolicy(params: RequestFor<"createPolicy">): Promise<ResponseFor<"createPolicy">> {
    return this.#execute<"createPolicy">(
      {
        op: "createPolicy",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/policies",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  policy(params: RequestFor<"policy">): Promise<ResponseFor<"policy">> {
    return this.#execute<"policy">(
      {
        op: "policy",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/policies/{policyId}",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  simulate(params: RequestFor<"simulate">): Promise<ResponseFor<"simulate">> {
    return this.#execute<"simulate">(
      {
        op: "simulate",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/policies/{policyId}/simulate",
        hasBody: true,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  activate(params: RequestFor<"activate">): Promise<ResponseFor<"activate">> {
    return this.#execute<"activate">(
      {
        op: "activate",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/policies/{policyId}/activate",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  revokePolicy(params: RequestFor<"revokePolicy">): Promise<ResponseFor<"revokePolicy">> {
    return this.#execute<"revokePolicy">(
      {
        op: "revokePolicy",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/policies/{policyId}/revoke",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  delegations(params: RequestFor<"delegations">): Promise<ResponseFor<"delegations">> {
    return this.#execute<"delegations">(
      {
        op: "delegations",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/delegations",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  delegate(params: RequestFor<"delegate">): Promise<ResponseFor<"delegate">> {
    return this.#execute<"delegate">(
      {
        op: "delegate",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/delegations",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  revokeDelegation(params: RequestFor<"revokeDelegation">): Promise<ResponseFor<"revokeDelegation">> {
    return this.#execute<"revokeDelegation">(
      {
        op: "revokeDelegation",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/delegations/{delegationId}/revoke",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  quote(params: RequestFor<"quote">): Promise<ResponseFor<"quote">> {
    return this.#execute<"quote">(
      { op: "quote", method: "POST", pathTemplate: "/api/v1/quotes", hasBody: true, requiresCsrf: true },
      params as GenericParams,
    );
  }

  intents(params: RequestFor<"intents">): Promise<ResponseFor<"intents">> {
    return this.#execute<"intents">(
      {
        op: "intents",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/intents",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  createIntent(params: RequestFor<"createIntent">): Promise<ResponseFor<"createIntent">> {
    return this.#execute<"createIntent">(
      {
        op: "createIntent",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/intents",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  intent(params: RequestFor<"intent">): Promise<ResponseFor<"intent">> {
    return this.#execute<"intent">(
      { op: "intent", method: "GET", pathTemplate: "/api/v1/intents/{intentId}", hasBody: false, requiresCsrf: false },
      params as GenericParams,
    );
  }

  timeline(params: RequestFor<"timeline">): Promise<ResponseFor<"timeline">> {
    return this.#execute<"timeline">(
      {
        op: "timeline",
        method: "GET",
        pathTemplate: "/api/v1/intents/{intentId}/timeline",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  evaluate(params: RequestFor<"evaluate">): Promise<ResponseFor<"evaluate">> {
    return this.#execute<"evaluate">(
      {
        op: "evaluate",
        method: "POST",
        pathTemplate: "/api/v1/intents/{intentId}/evaluate",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  approve(params: RequestFor<"approve">): Promise<ResponseFor<"approve">> {
    return this.#execute<"approve">(
      {
        op: "approve",
        method: "POST",
        pathTemplate: "/api/v1/intents/{intentId}/approvals",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  prepare(params: RequestFor<"prepare">): Promise<ResponseFor<"prepare">> {
    return this.#execute<"prepare">(
      {
        op: "prepare",
        method: "POST",
        pathTemplate: "/api/v1/intents/{intentId}/prepare",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  submit(params: RequestFor<"submit">): Promise<ResponseFor<"submit">> {
    return this.#execute<"submit">(
      {
        op: "submit",
        method: "POST",
        pathTemplate: "/api/v1/intents/{intentId}/submit",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  cancel(params: RequestFor<"cancel">): Promise<ResponseFor<"cancel">> {
    return this.#execute<"cancel">(
      {
        op: "cancel",
        method: "POST",
        pathTemplate: "/api/v1/intents/{intentId}/cancel",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  receipt(params: RequestFor<"receipt">): Promise<ResponseFor<"receipt">> {
    return this.#execute<"receipt">(
      {
        op: "receipt",
        method: "GET",
        pathTemplate: "/api/v1/intents/{intentId}/receipt",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  recovery(params: RequestFor<"recovery">): Promise<ResponseFor<"recovery">> {
    return this.#execute<"recovery">(
      {
        op: "recovery",
        method: "GET",
        pathTemplate: "/api/v1/intents/{intentId}/recovery",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  retry(params: RequestFor<"retry">): Promise<ResponseFor<"retry">> {
    return this.#execute<"retry">(
      {
        op: "retry",
        method: "POST",
        pathTemplate: "/api/v1/intents/{intentId}/retry",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  reclaim(params: RequestFor<"reclaim">): Promise<ResponseFor<"reclaim">> {
    return this.#execute<"reclaim">(
      {
        op: "reclaim",
        method: "POST",
        pathTemplate: "/api/v1/intents/{intentId}/reclaim",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  ledger(params: RequestFor<"ledger">): Promise<ResponseFor<"ledger">> {
    return this.#execute<"ledger">(
      {
        op: "ledger",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/ledger",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  audit(params: RequestFor<"audit">): Promise<ResponseFor<"audit">> {
    return this.#execute<"audit">(
      {
        op: "audit",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/audit-events",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  reports(params: RequestFor<"reports">): Promise<ResponseFor<"reports">> {
    return this.#execute<"reports">(
      {
        op: "reports",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/reports",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  proposals(params: RequestFor<"proposals">): Promise<ResponseFor<"proposals">> {
    return this.#execute<"proposals">(
      {
        op: "proposals",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/agent-proposals",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  propose(params: RequestFor<"propose">): Promise<ResponseFor<"propose">> {
    return this.#execute<"propose">(
      {
        op: "propose",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/agent-proposals",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  pause(params: RequestFor<"pause">): Promise<ResponseFor<"pause">> {
    return this.#execute<"pause">(
      {
        op: "pause",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/pause",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  resume(params: RequestFor<"resume">): Promise<ResponseFor<"resume">> {
    return this.#execute<"resume">(
      {
        op: "resume",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/resume",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  unlink(params: RequestFor<"unlink">): Promise<ResponseFor<"unlink">> {
    return this.#execute<"unlink">(
      {
        op: "unlink",
        method: "DELETE",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/accounts/{accountId}",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  recordTransaction(params: RequestFor<"recordTransaction">): Promise<ResponseFor<"recordTransaction">> {
    return this.#execute<"recordTransaction">(
      {
        op: "recordTransaction",
        method: "POST",
        pathTemplate: "/api/v1/preparations/{preparationId}/transactions",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }
}

export {
  POLL_FAST_INTERVAL_MS,
  POLL_BACKOFF_AFTER_MS,
  POLL_SLOW_INTERVAL_MS,
  POLL_MAX_DURATION_MS,
  DEFAULT_TERMINAL_STATUSES,
  IntentPoller,
  pollIntent,
  deriveIdempotencyKey,
  IdempotencyGuard,
} from "./poll.ts";

export type {
  PollStopReason,
  PollSnapshot,
  PollIntentOptions,
} from "./poll.ts";
