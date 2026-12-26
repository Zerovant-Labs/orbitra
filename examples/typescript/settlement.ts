// Read-only consumer of GET /api/v1/public/settlements/{sourceHash}. No wallet, no session.
// It parses the API response. It does not read any chain, so it trusts the server's verdict.
import { readFileSync, readdirSync } from "node:fs";
import type { components } from "../../packages/generated-types/src/index.ts";

export type Settlement = components["schemas"]["PublicSettlement"];

const RECORDED = new URL("../../spec/fixtures/public-settlement/", import.meta.url);

/** Offline mode: the recorded receipt for exactly this hash, never a substitute. */
export function recorded(hash: string): Settlement {
  for (const file of readdirSync(RECORDED).filter((f) => f.endsWith(".json"))) {
    const receipt = JSON.parse(readFileSync(new URL(file, RECORDED), "utf8")) as Settlement;
    if (receipt.source.txHash === hash) return receipt;
  }
  throw new Error(`no recorded case for ${hash}`);
}

async function live(base: string, hash: string): Promise<Settlement> {
  const res = await fetch(new URL(`/api/v1/public/settlements/${hash}`, base), { redirect: "error", signal: AbortSignal.timeout(30_000) });
  if (!res.ok) throw new Error(`HTTP ${res.status}: evidence unavailable. This is not a reason to pay again.`);
  return (await res.json()) as Settlement;
}

const amount = (units: string | null, decimals: number | null) => {
  if (units === null || decimals === null) return "unknown amount";
  const s = units.padStart(decimals + 1, "0");
  return `${s.slice(0, s.length - decimals)}.${s.slice(s.length - decimals)}`;
};

export function summarize(r: Settlement): string {
  if (r.version !== 1) throw new Error(`unsupported receipt version ${r.version}`);
  const { evidence, delivery, application, disposition, amounts } = r;
  const complete = evidence.completeness === "COMPLETE";
  // Incomplete evidence never yields a retry or resend suggestion, whatever the body says.
  const next = complete ? r.nextAction : evidence.completeness === "PENDING" ? "WAIT" : "REVIEW_EVIDENCE";
  const codes = application.attempts.flatMap((a) => (a.reasonCode === null ? [] : [a.reasonCode]));
  const money = (units: string | null) => `${amount(units, amounts.decimals)} ${amounts.asset ?? ""}`.trim();
  const failed = complete && r.source.status === "FAILED";
  return [
    `source    ${r.source.txHash} (${evidence.mode}, observed ${evidence.observedAt})`,
    `evidence  ${evidence.completeness}${evidence.missing.length ? `, missing: ${evidence.missing.join(", ")}` : ""}`,
    `arrived   ${failed ? "no, the burn failed" : delivery.state === "FUNDED" ? `yes, ${money(amounts.net)} funded on the destination` : delivery.state}`,
    `action    ${application.result}, ${application.attempts.length} attempt(s)${codes.length ? `, code ${codes.join(", ")}` : ""}; deposited ${money(amounts.deposited)}`,
    failed
      ? `control   no USDC left the source in this transaction`
      : `control   ${disposition.holder} ${disposition.address ?? "unknown"} on chain ${disposition.chainId ?? "unknown"}: ${amount(disposition.amount, amounts.decimals)}`,
    `next      ${next}`,
    `checked   response fields only; no chain reads`,
  ].join("\n");
}

if (import.meta.main ?? process.argv[1]?.endsWith("settlement.ts")) {
  const [hash = "", flag] = process.argv.slice(2);
  if (!/^[0-9a-f]{64}$/.test(hash)) {
    console.error("usage: settlement.ts <64 lowercase hex Stellar hash> [--offline]");
    process.exit(1);
  }
  try {
    const receipt = flag === "--offline" ? recorded(hash) : await live(process.env.ORBITRA_API_URL ?? "http://127.0.0.1:8080", hash);
    console.log(summarize(receipt));
    process.exitCode = receipt.evidence.completeness === "COMPLETE" ? 0 : 2;
  } catch (e) {
    console.error(e instanceof Error ? e.message : e);
    process.exitCode = 1;
  }
}
