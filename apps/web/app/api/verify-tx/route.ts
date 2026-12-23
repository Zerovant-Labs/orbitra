import path from "node:path";
import { NextResponse } from "next/server";
import { findRepoRoot } from "../../../src/docs";
import { checkTx, parseTxHash } from "../../../src/verify-tx";

export const dynamic = "force-dynamic";

export async function GET(request: Request) {
  const parsed = parseTxHash(new URL(request.url).searchParams.get("hash") ?? "");
  if (!parsed) return NextResponse.json({ error: "Enter a 64-character transaction hash." }, { status: 400 });
  return NextResponse.json(await checkTx(parsed, path.join(findRepoRoot(), "evidence")));
}
