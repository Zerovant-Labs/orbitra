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
    message = "Tallyrail SDK operations are unavailable.",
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
          nextStep: "Configure csrf on Tallyrail or pass X-Orbitra-CSRF in headers.",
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
        const reason = err instanceof Error && err.message.length > 0 ? err.message : "Tallyrail transport failed.";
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
        throw new OrbitraUnavailableError("Failed to read Tallyrail response body.");
      }

      let parsed: unknown;
      try {
        parsed = JSON.parse(rawText);
      } catch {
        if (status === 503) {
          throw new OrbitraUnavailableError(
            "Tallyrail returned malformed 503 response.",
            undefined,
            ZERO_TRACE_ID,
            503,
            retryAfterSeconds,
          );
        }
        throw new OrbitraError(
          status,
          fallbackErrorForStatus(status, "Invalid JSON payload received from Tallyrail API."),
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

  proposerAuthorization(params: RequestFor<"proposerAuthorization">): Promise<ResponseFor<"proposerAuthorization">> {
    return this.#execute<"proposerAuthorization">(
      {
        op: "proposerAuthorization",
        method: "POST",
        pathTemplate: "/api/v1/intents/{intentId}/proposer-authorization",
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

  /** Specified, but not served by this release: the API answers 404. */
  incidents(params: RequestFor<"incidents">): Promise<ResponseFor<"incidents">> {
    return this.#execute<"incidents">(
      {
        op: "incidents",
        method: "GET",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/incidents",
        hasBody: false,
        requiresCsrf: false,
      },
      params as GenericParams,
    );
  }

  /** Specified, but not served by this release: the API answers 404. */
  assignIncident(params: RequestFor<"assignIncident">): Promise<ResponseFor<"assignIncident">> {
    return this.#execute<"assignIncident">(
      {
        op: "assignIncident",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/incidents",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  /** Specified, but not served by this release: the API answers 404. */
  resolveIncident(params: RequestFor<"resolveIncident">): Promise<ResponseFor<"resolveIncident">> {
    return this.#execute<"resolveIncident">(
      {
        op: "resolveIncident",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/incidents/{incidentId}/resolve",
        hasBody: true,
        requiresCsrf: true,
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

  createPlan(params: RequestFor<"createPlan">): Promise<ResponseFor<"createPlan">> {
    return this.#execute<"createPlan">(
      {
        op: "createPlan",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/plans",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  bindPlan(params: RequestFor<"bindPlan">): Promise<ResponseFor<"bindPlan">> {
    return this.#execute<"bindPlan">(
      {
        op: "bindPlan",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/plans/{planId}/intents",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  reserveAllocation(params: RequestFor<"reserveAllocation">): Promise<ResponseFor<"reserveAllocation">> {
    return this.#execute<"reserveAllocation">(
      {
        op: "reserveAllocation",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/allocations",
        hasBody: true,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }

  checkAllocationDispatchable(params: RequestFor<"checkAllocationDispatchable">): Promise<ResponseFor<"checkAllocationDispatchable">> {
    return this.#execute<"checkAllocationDispatchable">(
      {
        op: "checkAllocationDispatchable",
        method: "POST",
        pathTemplate: "/api/v1/treasuries/{treasuryId}/allocations/{allocationId}/dispatch-check",
        hasBody: false,
        requiresCsrf: true,
      },
      params as GenericParams,
    );
  }
}

export const POLL_FAST_INTERVAL_MS = 5_000;
export const POLL_BACKOFF_AFTER_MS = 120_000;
export const POLL_SLOW_INTERVAL_MS = 30_000;
export const POLL_MAX_DURATION_MS = 1_800_000;

export type Intent = components["schemas"]["Intent"];
export type Transition = components["schemas"]["Transition"];
export type Receipt = components["schemas"]["Receipt"];
export type ReceiptLeg = components["schemas"]["ReceiptLeg"];
export type Leg = components["schemas"]["Leg"];
export type Plan = components["schemas"]["Plan"];
export type Allocation = components["schemas"]["Allocation"];

/** Mirrors crates/rail-common `receipt_legs_complete`; a receipt without `legs` (v1) is never complete. */
export function receiptLegsComplete(legs: readonly ReceiptLeg[] | undefined): boolean {
  return (
    legs !== undefined &&
    legs.length >= 1 &&
    legs.length <= 5 &&
    legs.every((l) => l.legId !== "" && l.beneficiary !== "" && l.finality !== "UNKNOWN")
  );
}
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

function defaultPollSleep(ms: number, signal?: AbortSignal): Promise<void> {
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
    this.#sleep = options.sleep ?? defaultPollSleep;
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

function canonicalizeJsonValue(value: unknown): unknown {
  if (value === null || typeof value !== "object") {
    return value;
  }
  if (Array.isArray(value)) {
    return value.map(canonicalizeJsonValue);
  }
  const obj = value as Record<string, unknown>;
  const sorted: Record<string, unknown> = {};
  for (const key of Object.keys(obj).sort()) {
    const entry = obj[key];
    if (entry !== undefined) {
      sorted[key] = canonicalizeJsonValue(entry);
    }
  }
  return sorted;
}

function hashBodyCanonical(body: unknown): string {
  const canonical = JSON.stringify(canonicalizeJsonValue(body ?? {}));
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

export const VERDICT_SCHEMA = 1;

/** Exact rule hold; null fields mean the measurement is unknown, never a default. */
export interface Hold {
  rule: string;
  observed: string | null;
  threshold: string | null;
  observedAt: string | null;
  evidenceAgeSecs: number | null;
  nextStep: string;
}

export interface Verdict {
  schema: typeof VERDICT_SCHEMA;
  outcome: "ALLOW" | "HOLD";
  configDigest: string;
  evaluatedAt: string;
  holds: Hold[];
  /** Original verdict kept unmodified when a changed config produced this one. */
  supersedes: Verdict | null;
}

const isObj = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);
const strOrNull = (v: unknown, f: string): string | null => {
  if (v === null) return null;
  if (typeof v !== "string") throw new TypeError(`Expected string or null for ${f}.`);
  return v;
};

export function parseVerdict(raw: unknown): Verdict {
  if (!isObj(raw)) throw new TypeError("Expected verdict object.");
  if (raw.schema !== VERDICT_SCHEMA) {
    throw new TypeError(`Unsupported verdict schema ${String(raw.schema)}.`);
  }
  if (raw.outcome !== "ALLOW" && raw.outcome !== "HOLD") {
    throw new TypeError("Unknown verdict outcome.");
  }
  if (typeof raw.configDigest !== "string" || typeof raw.evaluatedAt !== "string") {
    throw new TypeError("Verdict requires configDigest and evaluatedAt.");
  }
  if (!Array.isArray(raw.holds)) throw new TypeError("Verdict requires holds.");
  const holds = raw.holds.map((h: unknown): Hold => {
    if (!isObj(h) || typeof h.rule !== "string" || typeof h.nextStep !== "string") {
      throw new TypeError("Invalid hold.");
    }
    const age = h.evidenceAgeSecs;
    if (age !== null && !(typeof age === "number" && Number.isInteger(age) && age >= 0)) {
      throw new TypeError("Invalid evidenceAgeSecs.");
    }
    return {
      rule: h.rule,
      observed: strOrNull(h.observed, "observed"),
      threshold: strOrNull(h.threshold, "threshold"),
      observedAt: strOrNull(h.observedAt, "observedAt"),
      evidenceAgeSecs: age as number | null,
      nextStep: h.nextStep,
    };
  });
  if ((raw.outcome === "ALLOW") !== (holds.length === 0)) {
    throw new TypeError("Verdict outcome contradicts its holds.");
  }
  return {
    schema: VERDICT_SCHEMA,
    outcome: raw.outcome,
    configDigest: raw.configDigest,
    evaluatedAt: raw.evaluatedAt,
    holds,
    supersedes: raw.supersedes === null ? null : parseVerdict(raw.supersedes),
  };
}

// ---- Receipt bundle verification (mirrors crates/sdk `verify`) ----------------------------
// verifyReceipt is offline: integrity only, never current finality.
// recheckReceipt asks independent endpoints fresh; failures are UNKNOWN, never failure.

export interface BundleLeg {
  position: number;
  beneficiary: string;
  payeeVersionId: string;
  minimum: string;
}

export interface BundleCommitment {
  obligationId: string;
  revision: number;
  quoteId: string;
  deadline: string;
  policyDigest: string;
  feeCeiling: string;
  legs: BundleLeg[];
}

export interface ReceiptBundle {
  version: 1;
  receipt: Receipt;
  commitment: BundleCommitment;
  commitmentDigest: string;
  finality?: "UNKNOWN" | "PROVISIONAL" | "FINAL";
  ledgerActual: string;
  events: string[];
  manifestExpiresAt: string;
  bundleDigest: string;
}

export interface VerifyFinding {
  code: string;
  detail: string;
}

export interface OfflineReport {
  integrityOk: boolean;
  findings: VerifyFinding[];
  currentFinality: "NOT_ESTABLISHED";
}

export type RecheckOutcome = "CONFIRMED" | "PENDING" | "CONFLICT" | "UNKNOWN";

export interface RecheckReport {
  outcome: RecheckOutcome;
  endpoints: { endpoint: string; outcome: RecheckOutcome; code: string }[];
}

export const REQUIRED_BUNDLE_EVENTS = ["SOURCE_TX", "DESTINATION_RECEIPT", "LEDGER_POST"] as const;

function sha256Hex(domain: string, fields: readonly string[]): string {
  const bytes = sha256Bytes(new TextEncoder().encode([domain, ...fields].join("\0")));
  return `0x${Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("")}`;
}

export function commitmentDigest(c: BundleCommitment): string {
  const f = [c.obligationId, String(c.revision), c.quoteId, c.deadline, c.policyDigest, c.feeCeiling, String(c.legs.length)];
  for (const l of c.legs) {
    f.push(String(l.position), l.beneficiary, l.payeeVersionId, l.minimum);
  }
  return sha256Hex("ORBITRA/ACTION_COMMITMENT/1", f);
}

export function bundleDigest(b: ReceiptBundle): string {
  const r = b.receipt;
  return sha256Hex("ORBITRA/RECEIPT_BUNDLE/1", [
    r.id, r.orgId, r.intentId, r.messageId, r.txId, r.asset, r.actual, r.fee, r.beneficiary, r.observedAt,
    b.commitmentDigest, b.finality ?? "", b.ledgerActual, b.events.join(","), b.manifestExpiresAt,
  ]);
}

function bundleError(message: string): OrbitraError {
  return new OrbitraError(400, {
    code: "INVALID_REQUEST",
    message: `Bundle: ${message}`,
    nextStep: "Edit the request.",
    retryable: false,
    traceId: ZERO_TRACE_ID,
  });
}

function onlyKeys(o: unknown, keys: readonly string[], what: string): Record<string, unknown> {
  if (o === null || typeof o !== "object" || Array.isArray(o)) throw bundleError(`${what} must be an object`);
  const rec = o as Record<string, unknown>;
  for (const k of Object.keys(rec)) if (!keys.includes(k)) throw bundleError(`unknown field ${what}.${k}`);
  return rec;
}

function str(v: unknown, what: string): string {
  if (typeof v !== "string" || v.includes("\0")) throw bundleError(`${what} must be a string`);
  return v;
}

function uint(v: unknown, what: string): number {
  if (typeof v !== "number" || !Number.isInteger(v) || v < 0 || v > 0xffff_ffff) throw bundleError(`${what} out of range`);
  return v;
}

/** Strict parse: unknown or missing fields and wrong versions throw. Missing `finality` is allowed. */
export function parseReceiptBundle(input: string | unknown): ReceiptBundle {
  const raw = typeof input === "string" ? (JSON.parse(input) as unknown) : input;
  const o = onlyKeys(raw, ["version", "receipt", "commitment", "commitmentDigest", "finality", "ledgerActual", "events", "manifestExpiresAt", "bundleDigest"], "bundle");
  if (o.version !== 1) throw bundleError("unsupported version");
  const rk = ["id", "orgId", "intentId", "messageId", "txId", "asset", "actual", "fee", "beneficiary", "observedAt"] as const;
  const rr = onlyKeys(o.receipt, rk, "receipt");
  const receipt = Object.fromEntries(rk.map((k) => [k, str(rr[k], k)])) as unknown as Receipt;
  const ck = ["obligationId", "revision", "quoteId", "deadline", "policyDigest", "feeCeiling", "legs"] as const;
  const cr = onlyKeys(o.commitment, ck, "commitment");
  if (!Array.isArray(cr.legs)) throw bundleError("legs must be an array");
  const legs = cr.legs.map((lv): BundleLeg => {
    const l = onlyKeys(lv, ["position", "beneficiary", "payeeVersionId", "minimum"], "leg");
    return {
      position: uint(l.position, "position"),
      beneficiary: str(l.beneficiary, "beneficiary"),
      payeeVersionId: str(l.payeeVersionId, "payeeVersionId"),
      minimum: str(l.minimum, "minimum"),
    };
  });
  let finality: ReceiptBundle["finality"];
  if (o.finality !== undefined && o.finality !== null) {
    if (o.finality !== "UNKNOWN" && o.finality !== "PROVISIONAL" && o.finality !== "FINAL") throw bundleError("unknown finality");
    finality = o.finality;
  }
  if (!Array.isArray(o.events)) throw bundleError("events must be an array");
  const bundle: ReceiptBundle = {
    version: 1,
    receipt,
    commitment: {
      obligationId: str(cr.obligationId, "obligationId"),
      revision: uint(cr.revision, "revision"),
      quoteId: str(cr.quoteId, "quoteId"),
      deadline: str(cr.deadline, "deadline"),
      policyDigest: str(cr.policyDigest, "policyDigest"),
      feeCeiling: str(cr.feeCeiling, "feeCeiling"),
      legs,
    },
    commitmentDigest: str(o.commitmentDigest, "commitmentDigest"),
    ledgerActual: str(o.ledgerActual, "ledgerActual"),
    events: o.events.map((e) => str(e, "events")),
    manifestExpiresAt: str(o.manifestExpiresAt, "manifestExpiresAt"),
    bundleDigest: str(o.bundleDigest, "bundleDigest"),
  };
  if (finality !== undefined) bundle.finality = finality;
  return bundle;
}

function amountOf(v: string): bigint | null {
  return /^[0-9]+$/.test(v) ? BigInt(v) : null;
}

/** Offline integrity check; `now` is an RFC 3339 UTC string in the bundle's `...Z` format. Never uses the network. */
export function verifyReceipt(b: ReceiptBundle, now: string): OfflineReport {
  const findings: VerifyFinding[] = [];
  const add = (code: string, detail: string) => findings.push({ code, detail });
  if (commitmentDigest(b.commitment) !== b.commitmentDigest) add("COMMITMENT_MISMATCH", "commitment fields do not hash to commitmentDigest");
  if (bundleDigest(b) !== b.bundleDigest) add("BUNDLE_DIGEST_MISMATCH", "bundle fields do not hash to bundleDigest");
  b.commitment.legs.forEach((l, i) => {
    if (l.position !== i) add("LEG_ORDER_INVALID", `leg ${i} has position ${l.position}`);
  });
  for (const want of REQUIRED_BUNDLE_EVENTS) if (!b.events.includes(want)) add("EVENT_MISSING", want);
  const actual = amountOf(b.receipt.actual);
  const ledger = amountOf(b.ledgerActual);
  if (actual === null || ledger === null) add("AMOUNT_INVALID", "receipt.actual or ledgerActual is not a decimal integer");
  else if (actual !== ledger) add("LEDGER_CONFLICT", "ledgerActual differs from receipt.actual");
  const leg = b.commitment.legs.find((l) => l.beneficiary === b.receipt.beneficiary);
  if (!leg) add("RECIPIENT_NOT_COMMITTED", "receipt.beneficiary is not a committed leg");
  else {
    const min = amountOf(leg.minimum);
    if (actual !== null && min !== null && actual < min) add("AMOUNT_BELOW_MINIMUM", "receipt.actual is below the committed minimum");
  }
  if (b.manifestExpiresAt <= now) add("MANIFEST_STALE", "manifestExpiresAt is not after now");
  if (b.finality === undefined) add("FINALITY_MISSING", "bundle records no finality");
  else if (b.finality !== "FINAL") add("FINALITY_NOT_FINAL", "recorded finality is not FINAL");
  return { integrityOk: findings.length === 0, findings, currentFinality: "NOT_ESTABLISHED" };
}

export interface RecheckOptions {
  fetch?: typeof globalThis.fetch;
  timeoutMs?: number;
}

/** Fresh verification. Only an equal finalized receipt from every endpoint confirms; errors and timeouts are UNKNOWN. */
export async function recheckReceipt(b: ReceiptBundle, endpoints: readonly string[], opts: RecheckOptions = {}): Promise<RecheckReport> {
  const doFetch = opts.fetch ?? globalThis.fetch;
  const timeoutMs = opts.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  const keys = ["id", "orgId", "intentId", "messageId", "txId", "asset", "actual", "fee", "beneficiary"] as const;
  const results: RecheckReport["endpoints"] = [];
  for (const endpoint of endpoints) {
    let outcome: RecheckOutcome = "UNKNOWN";
    let code = "RPC_UNAVAILABLE";
    try {
      const url = new URL(`/api/v1/intents/${encodeURIComponent(b.receipt.intentId)}/receipt`, endpoint);
      const res = await doFetch(url, { method: "GET", signal: AbortSignal.timeout(timeoutMs), headers: { accept: "application/json" } });
      if (res.status === 202) {
        outcome = "PENDING";
        code = "RECEIPT_PENDING";
      } else if (res.status === 200) {
        const fresh = (await res.json()) as Record<string, unknown>;
        const equal = keys.every((k) => fresh[k] === b.receipt[k]);
        outcome = equal ? "CONFIRMED" : "CONFLICT";
        code = equal ? "RECEIPT_CONFIRMED" : "RECEIPT_CONFLICT";
      }
    } catch {
      // timeout, DNS, TLS or bad JSON: stays UNKNOWN
    }
    results.push({ endpoint, outcome, code });
  }
  const has = (o: RecheckOutcome) => results.some((r) => r.outcome === o);
  let outcome: RecheckOutcome;
  if (has("CONFLICT")) outcome = "CONFLICT";
  else if (results.length === 0 || b.finality !== "FINAL") outcome = "UNKNOWN";
  else if (results.every((r) => r.outcome === "CONFIRMED")) outcome = "CONFIRMED";
  else if (has("UNKNOWN")) outcome = "UNKNOWN";
  else outcome = "PENDING";
  return { outcome, endpoints: results };
}

/** Pre-submit allowance guard (AGT-02). Mirrors orbitra_agent::allowance::enforce; atomic-unit strings. */
export function remainingAllowance(cap: string, consumed: string): string {
  const c = BigInt(cap);
  const u = BigInt(consumed);
  return (u >= c ? 0n : c - u).toString();
}

export function assertWithinAllowance(remaining: string, amount: string): void {
  const a = BigInt(amount);
  if (a <= 0n || a > BigInt(remaining)) {
    throw new Error(`Agent allowance exceeded: requested ${amount}, remaining ${remaining}.`);
  }
}

/** Public SDK method-set version (R4); mirrors SDK_API_VERSION in orbitra-sdk. */
export const SDK_API_VERSION = "1.4.0";

export type FailureKind = "stale" | "denied" | "incomplete" | "unavailable" | "other";

/** Typed failure classification; mirrors OrbitraError::kind() in the Rust SDK. */
export function failureKind(code: string): FailureKind {
  switch (code) {
    case "STALE_QUOTE":
    case "PAYEE_STALE":
      return "stale";
    case "POLICY_DENIED":
    case "FORBIDDEN":
    case "UNSUPPORTED_ROUTE":
    case "DUTY_CONFLICT":
      return "denied";
    case "EVIDENCE_INCOMPLETE":
    case "ACCEPTANCE_PENDING":
    case "SUBMISSION_UNKNOWN":
      return "incomplete";
    case "DEPENDENCY_UNAVAILABLE":
    case "RATE_LIMITED":
      return "unavailable";
    default:
      return "other";
  }
}

/** Treasury policy contract error codes and the API error code each one means; mirrors contract_error() in the Rust SDK. */
export const CONTRACT_ERRORS: Readonly<Record<number, { readonly name: string; readonly code: ErrorCode } | undefined>> = {
  1: { name: "Auth", code: "FORBIDDEN" },
  2: { name: "Version", code: "STATE_CONFLICT" },
  3: { name: "Paused", code: "STATE_CONFLICT" },
  4: { name: "Expired", code: "STATE_CONFLICT" },
  5: { name: "Route", code: "UNSUPPORTED_ROUTE" },
  6: { name: "Amount", code: "INVALID_AMOUNT" },
  7: { name: "Budget", code: "POLICY_DENIED" },
  8: { name: "Approval", code: "FORBIDDEN" },
  9: { name: "Replay", code: "STATE_CONFLICT" },
  10: { name: "Recipient", code: "POLICY_DENIED" },
  11: { name: "Fee", code: "POLICY_DENIED" },
  12: { name: "Evidence", code: "INVALID_PROOF" },
  13: { name: "State", code: "STATE_CONFLICT" },
  14: { name: "Provider", code: "DEPENDENCY_UNAVAILABLE" },
  15: { name: "Capacity", code: "POLICY_DENIED" },
  16: { name: "Resource", code: "DEPENDENCY_UNAVAILABLE" },
  17: { name: "Leg", code: "INVALID_REQUEST" },
  18: { name: "Quote", code: "STALE_QUOTE" },
};

/** Sandbox URL guard (REL-19): only sandbox:// is reachable; signing, wallet, RPC and credentialed requests are refused. */
export function assertSandboxRequest(url: string, headers: Record<string, string> = {}): void {
  if (!url.startsWith("sandbox://")) throw new Error("Sandbox refuses non-sandbox URLs.");
  if (/sign|wallet|rpc/i.test(url.slice("sandbox://".length))) throw new Error("Sandbox has no signing, wallet or RPC access.");
  if (Object.keys(headers).some((k) => k.toLowerCase() === "authorization")) throw new Error("Sandbox refuses real credentials.");
}

export { reserveSigningHash } from "./reserve.ts";
export * from "./settlement.ts";
