// Pure helpers for the B01/B02/B03/B07 screens. Nothing here invents data: a failure stays a failure.

export type R4Failure = {
  kind: "forbidden" | "notfound" | "refused" | "unknown";
  code: string;
  message: string;
  nextStep: string;
};

export function r4Failure(e: unknown): R4Failure {
  const x = (e ?? {}) as { status?: number; code?: string; message?: string; nextStep?: string };
  const s = x.status ?? 0;
  const kind =
    s === 401 || s === 403 ? "forbidden" : s === 404 ? "notfound" : s >= 400 && s < 500 ? "refused" : "unknown";
  return { kind, code: x.code ?? "UNAVAILABLE", message: x.message ?? "Request failed.", nextStep: x.nextStep ?? "" };
}

/** One idempotency key per request body, kept while its outcome is unknown so a resend cannot act twice. */
export function idempotencyKeys(uuid: () => string = () => crypto.randomUUID()) {
  const held = new Map<string, string>();
  return {
    for(body: string): string {
      let key = held.get(body);
      if (!key) held.set(body, (key = uuid()));
      return key;
    },
    settle(body: string, failure?: R4Failure): void {
      if (failure?.kind !== "unknown") held.delete(body);
    },
  };
}

export type R4Field = {
  name: string;
  label: string;
  type?: "text" | "int" | "list" | "json" | "bool";
  options?: readonly string[];
  optional?: boolean;
  help?: string;
};

export function buildBody(fields: readonly R4Field[], values: Record<string, string>): Record<string, unknown> {
  const body: Record<string, unknown> = {};
  for (const f of fields) {
    const raw = (values[f.name] ?? "").trim();
    if (!raw) {
      if (f.optional) {
        if (f.type === "list") body[f.name] = [];
        continue;
      }
      throw new Error(`${f.label} is required.`);
    }
    if (f.type === "int") {
      if (!/^\d+$/.test(raw) || !Number.isSafeInteger(Number(raw))) throw new Error(`${f.label} must be a whole number.`);
      body[f.name] = Number(raw);
    } else if (f.type === "list") {
      body[f.name] = raw.split(/[\s,]+/).filter(Boolean);
    } else if (f.type === "bool") {
      body[f.name] = raw === "true";
    } else if (f.type === "json") {
      try {
        body[f.name] = JSON.parse(raw);
      } catch {
        throw new Error(`${f.label} is not valid JSON.`);
      }
    } else {
      body[f.name] = raw;
    }
  }
  return body;
}

export function show(v: unknown): string {
  if (v === null || v === undefined) return "none";
  if (Array.isArray(v)) return v.length ? v.map(show).join(", ") : "none";
  if (typeof v !== "object") return String(v);
  return Object.entries(v).map(([k, x]) => `${k} ${x !== null && typeof x === "object" && !Array.isArray(x) ? `(${show(x)})` : show(x)}`).join("; ");
}

export function factView(f: {
  status: "OBSERVED" | "UNKNOWN";
  value: unknown;
  ledger: string | null;
  observedAt: string | null;
  reason: string | null;
  lastObserved: unknown;
}): { known: boolean; text: string; detail: string } {
  if (f.status === "OBSERVED") {
    return { known: true, text: show(f.value), detail: `ledger ${f.ledger ?? "not recorded"}, observed ${f.observedAt ?? "time not recorded"}` };
  }
  const last = f.lastObserved === null || f.lastObserved === undefined ? "" : `; last observed (not current) ${show(f.lastObserved)}`;
  return { known: false, text: "Unknown", detail: `${f.reason ?? "no reason given"}${last}` };
}
