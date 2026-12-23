import type { components } from "@orbitra/generated-types";

type Incident = components["schemas"]["Incident"];

export type IncidentsLoad =
  | { kind: "ready"; items: Incident[]; more: boolean }
  | { kind: "empty" }
  | { kind: "forbidden" }
  | { kind: "unserved" }
  | { kind: "error"; message: string };

export interface IncidentsSource {
  listIncidents(
    treasuryId: string,
    cursor?: string,
    limit?: number
  ): Promise<{ items: Incident[]; next: string }>;
}

// Never invents rows: any failure is surfaced, an empty page is "empty" (not "none open").
export async function loadIncidents(
  client: IncidentsSource,
  treasuryId: string
): Promise<IncidentsLoad> {
  try {
    const page = await client.listIncidents(treasuryId, undefined, 100);
    if (page.items.length === 0) return { kind: "empty" };
    return { kind: "ready", items: page.items, more: page.next !== "END" };
  } catch (e) {
    const status = (e as { status?: number } | null)?.status;
    if (status === 401 || status === 403) return { kind: "forbidden" };
    // The API registers no incident handler yet (spec x-served: false).
    if (status === 404) return { kind: "unserved" };
    return {
      kind: "error",
      message: e instanceof Error ? e.message : "Incident feed unavailable.",
    };
  }
}
