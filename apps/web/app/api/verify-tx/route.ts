import path from "node:path";
import { NextResponse } from "next/server";
import { findRepoRoot } from "../../../src/docs";
import { checkTx, parseTxHash } from "../../../src/verify-tx";

export const dynamic = "force-dynamic";

// shortcut: one in-memory window per server instance, shared by all callers; use an edge or per-IP limit if this is ever more than a demo.
const LIMIT = 30;
let windowStart = 0;
let used = 0;

export async function GET(request: Request) {
  const parsed = parseTxHash(new URL(request.url).searchParams.get("hash") ?? "");
  if (!parsed) return NextResponse.json({ error: "Enter a 64-character transaction hash." }, { status: 400 });
  const now = Date.now();
  if (now - windowStart >= 60_000) [windowStart, used] = [now, 0];
  if (++used > LIMIT) {
    return NextResponse.json({ error: "Too many checks. Try again in a minute." }, { status: 429, headers: { "retry-after": "60" } });
  }
  return NextResponse.json(await checkTx(parsed, path.join(findRepoRoot(), "evidence")));
}
