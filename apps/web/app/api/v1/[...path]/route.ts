import { proxyOrbitraApi } from "../../../../src/upstream";

export const dynamic = "force-dynamic";

type RouteContext = {
  params: Promise<{ path: string[] }>;
};

async function handle(req: Request, context: RouteContext) {
  const { path } = await context.params;
  if (
    !Array.isArray(path) ||
    path.length === 0 ||
    path.some((seg) => {
      let decoded = seg;
      try {
        decoded = decodeURIComponent(seg);
      } catch {
        return true;
      }
      return (
        seg === "" ||
        seg === "." ||
        seg === ".." ||
        decoded === "." ||
        decoded === ".." ||
        decoded.includes("..") ||
        decoded.includes("/") ||
        decoded.includes("\\") ||
        decoded.includes("\0")
      );
    })
  ) {
    return Response.json(
      {
        code: "INVALID_REQUEST",
        message: "Invalid API path segment.",
        nextStep: "Remove relative path traversal segments.",
        retryable: false,
        traceId: "web-proxy-invalid-path",
      },
      {
        status: 400,
        headers: {
          "cache-control": "private, no-store, max-age=0",
          "x-content-type-options": "nosniff",
        },
      }
    );
  }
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

export async function PUT(req: Request, context: RouteContext) {
  return handle(req, context);
}

export async function DELETE(req: Request, context: RouteContext) {
  return handle(req, context);
}
