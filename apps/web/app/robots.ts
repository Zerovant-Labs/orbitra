import type { MetadataRoute } from "next";
import { getCanonicalOrigin } from "../src/docs";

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

export default function robots(): MetadataRoute.Robots {
  const baseUrl = resolveSiteUrl();

  return {
    rules: {
      userAgent: "*",
      allow: "/",
      disallow: ["/app", "/app/", "/api/"],
    },
    sitemap: `${baseUrl}/sitemap.xml`,
  };
}
