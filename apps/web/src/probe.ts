export type ProbeStatus = "OK" | "DEGRADED" | "UNKNOWN";

export interface ProbeResult {
  status: ProbeStatus;
  reason: string;
  checkedAt: string;
}

/** One health endpoint, one observation. Never throws, so probes stay independent. */
export async function probe(path: string, fetcher: typeof fetch = fetch): Promise<ProbeResult> {
  const now = new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
  const result = (status: ProbeStatus, reason: string, checkedAt = now) => ({ status, reason, checkedAt });
  let res: Response;
  try {
    res = await fetcher(path, { cache: "no-store", signal: AbortSignal.timeout(4000) });
  } catch (err) {
    return result("UNKNOWN", (err as Error)?.name === "TimeoutError" ? "timed out after 4s" : "request failed (network or DNS)");
  }
  let body: { status?: string; checkedAt?: string; code?: string };
  try {
    body = (await res.json()) ?? {};
  } catch {
    return result("UNKNOWN", `HTTP ${res.status} with a body that is not JSON`);
  }
  if (body.status === "OK") {
    return result(res.ok ? "OK" : "DEGRADED", `HTTP ${res.status} reports OK`, body.checkedAt);
  }
  if (body.status === "DEGRADED") return result("DEGRADED", `HTTP ${res.status} reports DEGRADED`, body.checkedAt);
  return result("UNKNOWN", `HTTP ${res.status} ${body.code ?? body.status ?? "without a status field"}`, body.checkedAt);
}

const NOT_PUBLISHED = "Not published by this API";

/** Per-route status fields. The public API sends no per-route lag, incident, transfer time or proof revision. */
export function routeFields(observedReason: string | null, readiness: ProbeStatus): [string, string][] {
  return [
    ["Route report", observedReason ?? "Unknown: no fresh route observation"],
    ["Service readiness (all routes)", readiness],
    ["Finality lag", NOT_PUBLISHED],
    ["Incident", NOT_PUBLISHED],
    ["Last successful transfer", NOT_PUBLISHED],
    ["Proof revision", NOT_PUBLISHED],
  ];
}
