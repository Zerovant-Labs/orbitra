import { proxyOrbitraApi } from "../../../../src/upstream";

export const dynamic = "force-dynamic";

type RouteContext = {
  params: Promise<{ path: string[] }>;
};

async function handle(req: Request, context: RouteContext) {
  const { path } = await context.params;
  const reqUrl = new URL(req.url);
  const joined = path.map((seg) => encodeURIComponent(seg)).join("/");
  return proxyOrbitraApi(req, `/api/v1/${joined}${reqUrl.search}`);
}

export async function GET(req: Request, context: RouteContext) {
  return handle(req, context);
}

export async function POST(req: Request, context: RouteContext) {
  return handle(req, context);
}

export async function DELETE(req: Request, context: RouteContext) {
  return handle(req, context);
}
