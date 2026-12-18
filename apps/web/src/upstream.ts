const ALLOWED_UPSTREAM_PROTOCOLS = new Set(["http:", "https:"]);
const ALLOWED_HTTP_UPSTREAM_HOSTS = new Set([
  "127.0.0.1",
  "localhost",
  "::1",
  "[::1]",
  "api",
]);

export function parseUpstreamOrigin(rawValue: string | undefined | null): URL | null {
  const raw = rawValue?.trim();
  if (!raw) {
    return null;
  }
  try {
    const parsed = new URL(raw);
    if (!ALLOWED_UPSTREAM_PROTOCOLS.has(parsed.protocol)) {
      return null;
    }
    if (parsed.username !== "" || parsed.password !== "") {
      return null;
    }
    if (
      parsed.protocol === "http:" &&
      !ALLOWED_HTTP_UPSTREAM_HOSTS.has(parsed.hostname.toLowerCase())
    ) {
      return null;
    }
    return parsed;
  } catch {
    return null;
  }
}

export function resolveUpstreamOrigin(): URL | null {
  const raw =
    process.env.ORBITRA_API_UPSTREAM?.trim() ||
    process.env.ORBITRA_API_URL?.trim();
  return parseUpstreamOrigin(raw);
}

const FORWARD_REQUEST_HEADERS = [
  "accept",
  "content-type",
  "cookie",
  "origin",
  "x-orbitra-csrf",
  "idempotency-key",
] as const;

const FORWARD_RESPONSE_HEADERS = [
  "content-type",
  "x-orbitra-csrf",
  "retry-after",
] as const;

function failClosedUnavailable(traceSuffix: string): Response {
  return Response.json(
    {
      code: "DEPENDENCY_UNAVAILABLE",
      message: "Backend API upstream is unavailable in standalone local web mode.",
      nextStep: "Start orbitra-api and configure ORBITRA_API_UPSTREAM.",
      retryable: true,
      traceId: `web-proxy-${traceSuffix}`,
    },
    {
      status: 503,
      headers: {
        "cache-control": "private, no-store, max-age=0",
        "x-content-type-options": "nosniff",
        "x-robots-tag": "noindex, nofollow",
      },
    }
  );
}

export async function proxyOrbitraApi(req: Request, pathAndQuery: string): Promise<Response> {
  const upstreamOrigin = resolveUpstreamOrigin();
  if (!upstreamOrigin) {
    return failClosedUnavailable("unconfigured");
  }

  const target = new URL(pathAndQuery, upstreamOrigin);
  const headers = new Headers();
  for (const name of FORWARD_REQUEST_HEADERS) {
    const val = req.headers.get(name);
    if (val) {
      headers.set(name, val);
    }
  }

  const method = req.method.toUpperCase();
  const hasBody = method !== "GET" && method !== "HEAD" && method !== "OPTIONS";
  const body = hasBody ? await req.arrayBuffer() : undefined;

  try {
    const upstreamResp = await fetch(target, {
      method,
      headers,
      body: hasBody && body && body.byteLength > 0 ? body : undefined,
      redirect: "manual",
      signal: AbortSignal.timeout(5000),
    });

    const respHeaders = new Headers();
    for (const name of FORWARD_RESPONSE_HEADERS) {
      const val = upstreamResp.headers.get(name);
      if (val) {
        respHeaders.set(name, val);
      }
    }
    const headersWithSetCookie = upstreamResp.headers as Headers & {
      getSetCookie?: () => string[];
    };
    const cookies =
      typeof headersWithSetCookie.getSetCookie === "function"
        ? headersWithSetCookie.getSetCookie()
        : [];
    for (const cookie of cookies) {
      respHeaders.append("set-cookie", cookie);
    }
    if (cookies.length === 0) {
      const singleCookie = upstreamResp.headers.get("set-cookie");
      if (singleCookie) {
        respHeaders.set("set-cookie", singleCookie);
      }
    }

    respHeaders.set("cache-control", "private, no-store, max-age=0");
    respHeaders.set("x-content-type-options", "nosniff");
    respHeaders.set("x-robots-tag", "noindex, nofollow");

    const buf = await upstreamResp.arrayBuffer();
    return new Response(buf, {
      status: upstreamResp.status,
      headers: respHeaders,
    });
  } catch {
    return failClosedUnavailable("unreachable");
  }
}
