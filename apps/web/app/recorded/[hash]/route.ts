import { RECORDED_APPLIED, RECORDED_REJECTION } from "../../../src/settlement-cases";

/** The dated snapshots as JSON, the same objects the pages replay. Each says `mode: RECORDED` and when. */
export async function GET(_request: Request, { params }: { params: Promise<{ hash: string }> }) {
  const { hash } = await params;
  const found = [RECORDED_REJECTION, RECORDED_APPLIED].find((r) => r.source.txHash === hash);
  return found ? Response.json(found) : Response.json({ error: "No recorded case for this hash." }, { status: 404 });
}
