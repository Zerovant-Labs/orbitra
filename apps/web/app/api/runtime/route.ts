import { NextResponse } from "next/server";
import { getOrbitraMode } from "../../../src/docs";
import { resolveUpstreamOrigin } from "../../../src/upstream";

export const dynamic = "force-dynamic";

export async function GET() {
  const apiConfigured = resolveUpstreamOrigin() !== null;
  return NextResponse.json(
    {
      mode: getOrbitraMode(),
      apiConfigured,
    },
    { status: 200 },
  );
}
