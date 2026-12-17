import { proxyOrbitraApi } from "../../src/upstream";

export const dynamic = "force-dynamic";

export async function GET(req: Request) {
  return proxyOrbitraApi(req, "/healthz");
}
