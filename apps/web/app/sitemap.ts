import type { MetadataRoute } from "next";
import { getCanonicalOrigin } from "../src/docs";

type ChangeFrequency = NonNullable<
  MetadataRoute.Sitemap[number]["changeFrequency"]
>;

interface PublicRouteConfig {
  readonly path: string;
  readonly priority: number;
  readonly changeFrequency: ChangeFrequency;
}

const PUBLIC_ROUTES: readonly PublicRouteConfig[] = [
  { path: "/", priority: 1.0, changeFrequency: "weekly" },
  { path: "/product", priority: 0.9, changeFrequency: "weekly" },
  { path: "/how-it-works", priority: 0.9, changeFrequency: "weekly" },
  { path: "/integrations", priority: 0.9, changeFrequency: "weekly" },
  { path: "/security", priority: 0.9, changeFrequency: "weekly" },
  { path: "/developers", priority: 0.9, changeFrequency: "weekly" },
  { path: "/demo", priority: 0.9, changeFrequency: "weekly" },
  { path: "/judge", priority: 0.8, changeFrequency: "weekly" },
  { path: "/verify", priority: 0.7, changeFrequency: "monthly" },
  { path: "/docs", priority: 0.9, changeFrequency: "weekly" },
  { path: "/status", priority: 0.6, changeFrequency: "daily" },
  { path: "/about", priority: 0.5, changeFrequency: "monthly" },
  {
    path: "/docs/getting-started/overview",
    priority: 0.7,
    changeFrequency: "weekly",
  },
  {
    path: "/docs/getting-started/quickstart",
    priority: 0.7,
    changeFrequency: "weekly",
  },
  {
    path: "/docs/getting-started/testnet-setup",
    priority: 0.7,
    changeFrequency: "weekly",
  },
  { path: "/docs/concepts/treasury", priority: 0.7, changeFrequency: "monthly" },
  { path: "/docs/concepts/policies", priority: 0.7, changeFrequency: "monthly" },
  {
    path: "/docs/concepts/agents-and-authorization",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/concepts/intent-lifecycle",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/concepts/settlement-and-recovery",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/concepts/money-fees-and-finality",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/integrations/overview",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  { path: "/docs/integrations/cctp", priority: 0.7, changeFrequency: "monthly" },
  {
    path: "/docs/integrations/layerzero",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/integrations/axelar",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/integrations/wallets",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/developers/api-reference",
    priority: 0.7,
    changeFrequency: "weekly",
  },
  { path: "/docs/developers/sdk", priority: 0.7, changeFrequency: "weekly" },
  {
    path: "/docs/developers/events-webhooks",
    priority: 0.7,
    changeFrequency: "weekly",
  },
  { path: "/docs/developers/errors", priority: 0.7, changeFrequency: "weekly" },
  {
    path: "/docs/developers/examples",
    priority: 0.7,
    changeFrequency: "weekly",
  },
  {
    path: "/docs/operators/local-development",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/operators/deployment",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/operators/monitoring-and-recovery",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/security/trust-model",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/security/limitations",
    priority: 0.7,
    changeFrequency: "monthly",
  },
  {
    path: "/docs/reference/contract-addresses",
    priority: 0.7,
    changeFrequency: "weekly",
  },
  {
    path: "/docs/reference/route-capabilities",
    priority: 0.7,
    changeFrequency: "weekly",
  },
  {
    path: "/docs/reference/release-evidence",
    priority: 0.7,
    changeFrequency: "weekly",
  },
  { path: "/docs/faq", priority: 0.6, changeFrequency: "monthly" },
  { path: "/privacy", priority: 0.4, changeFrequency: "yearly" },
  { path: "/terms", priority: 0.4, changeFrequency: "yearly" },
];

function resolveSiteUrl(): string {
  const configured = process.env.NEXT_PUBLIC_SITE_URL?.trim();
  const raw = configured && configured.length > 0 ? configured : getCanonicalOrigin();
  const trimmed = raw.replace(/\/+$/, "");

  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      return getCanonicalOrigin();
    }
    const normalizedPath = parsed.pathname.replace(/\/+$/, "");
    return `${parsed.origin}${normalizedPath}`;
  } catch {
    return getCanonicalOrigin();
  }
}

// Only emit lastModified when the build supplies one; a fabricated date misleads crawlers.
function resolveLastModified(): Date | undefined {
  const raw = (
    process.env.NEXT_PUBLIC_SITEMAP_LAST_MODIFIED ??
    process.env.SITEMAP_LAST_MODIFIED ??
    ""
  ).trim();
  const parsed = new Date(raw);
  return raw && !Number.isNaN(parsed.getTime()) ? parsed : undefined;
}

export default function sitemap(): MetadataRoute.Sitemap {
  const baseUrl = resolveSiteUrl();
  const lastModified = resolveLastModified();

  return PUBLIC_ROUTES.filter(
    (route) =>
      !route.path.startsWith("/app") && !route.path.startsWith("/api"),
  ).map((route) => ({
    url: route.path === "/" ? baseUrl : `${baseUrl}${route.path}`,
    lastModified,
    changeFrequency: route.changeFrequency,
    priority: route.priority,
  }));
}
