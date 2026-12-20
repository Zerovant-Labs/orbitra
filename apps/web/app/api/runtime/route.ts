import { cookies } from "next/headers";
import { NextResponse } from "next/server";
import { getOrbitraMode } from "../../../src/docs";
import { resolveUpstreamOrigin } from "../../../src/upstream";

export const dynamic = "force-dynamic";

export async function GET() {
  const apiConfigured = resolveUpstreamOrigin() !== null;
  const cookieStore = await cookies();
  const hasSessionCookie = Boolean(cookieStore.get("__Host-orbitra")?.value);
  return NextResponse.json(
    {
      mode: getOrbitraMode(),
      apiConfigured,
      hasSessionCookie,
    },
    {
      status: 200,
      headers: {
        "cache-control": "private, no-store, max-age=0",
      },
    },
  );
}
