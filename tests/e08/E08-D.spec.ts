import assert from "node:assert/strict";
import fs from "node:fs";
import { register } from "node:module";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const SPEC_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(SPEC_DIR, "../..");
const WEB_DIR = path.join(REPO_ROOT, "apps/web");
const DOCS_DIR = path.join(REPO_ROOT, "docs");

const LOADER_SOURCE = `
export async function resolve(specifier, context, nextResolve) {
  if (
    context.parentURL &&
    context.parentURL.includes("/apps/web/") &&
    specifier.startsWith(".") &&
    !specifier.endsWith(".ts") &&
    !specifier.endsWith(".tsx") &&
    !specifier.endsWith(".js") &&
    !specifier.endsWith(".mjs")
  ) {
    return nextResolve(specifier + ".ts", context);
  }
  return nextResolve(specifier, context);
}
`;

register(`data:text/javascript;base64,${Buffer.from(LOADER_SOURCE).toString("base64")}`);

type RobotsFn = () => {
  rules:
    | {
        userAgent?: string | string[];
        allow?: string | string[];
        disallow?: string | string[];
      }
    | Array<{
        userAgent?: string | string[];
        allow?: string | string[];
        disallow?: string | string[];
      }>;
  sitemap?: string | string[];
};

type SitemapEntry = {
  url: string;
  lastModified?: string | Date;
  changeFrequency?: string;
  priority?: number;
};

type SitemapFn = () => SitemapEntry[];

const robotsMod = (await import("../../apps/web/app/robots.ts")) as {
  default: RobotsFn;
};
const sitemapMod = (await import("../../apps/web/app/sitemap.ts")) as {
  default: SitemapFn;
};

test("robots.ts disallows /app and /api, allows public root, and avoids double slashes", () => {
  const prevSiteUrl = process.env.NEXT_PUBLIC_SITE_URL;
  try {
    delete process.env.NEXT_PUBLIC_SITE_URL;
    const defaultRobots = robotsMod.default();
    assert.ok(!Array.isArray(defaultRobots.rules));
    assert.equal(defaultRobots.rules.allow, "/");
    assert.ok(Array.isArray(defaultRobots.rules.disallow));
    assert.ok(defaultRobots.rules.disallow.includes("/app"));
    assert.ok(defaultRobots.rules.disallow.includes("/app/"));
    assert.ok(defaultRobots.rules.disallow.includes("/api/"));
    assert.equal(typeof defaultRobots.sitemap, "string");
    assert.ok(String(defaultRobots.sitemap).endsWith("/sitemap.xml"));
    assert.equal(String(defaultRobots.sitemap).includes("//sitemap.xml"), false);

    process.env.NEXT_PUBLIC_SITE_URL = "https://tallyrail.zerovant-labs.tech/";
    const configuredRobots = robotsMod.default();
    assert.equal(
      configuredRobots.sitemap,
      "https://tallyrail.zerovant-labs.tech/sitemap.xml",
    );
  } finally {
    if (prevSiteUrl === undefined) {
      delete process.env.NEXT_PUBLIC_SITE_URL;
    } else {
      process.env.NEXT_PUBLIC_SITE_URL = prevSiteUrl;
    }
  }
});

test("sitemap.ts includes public and docs routes, uses deterministic lastModified, and excludes /app and /api", () => {
  const prevSiteUrl = process.env.NEXT_PUBLIC_SITE_URL;
  const prevLastMod = process.env.NEXT_PUBLIC_SITEMAP_LAST_MODIFIED;
  try {
    process.env.NEXT_PUBLIC_SITE_URL = "https://tallyrail.zerovant-labs.tech/";
    delete process.env.NEXT_PUBLIC_SITEMAP_LAST_MODIFIED;

    const entries = sitemapMod.default();
    assert.ok(entries.length >= 30);

    const urls = new Set(entries.map((entry) => entry.url));
    const expectedCoreRoutes = [
      "",
      "/product",
      "/how-it-works",
      "/integrations",
      "/security",
      "/developers",
      "/demo",
      "/docs",
      "/status",
      "/about",
      "/privacy",
      "/terms",
    ];
    for (const suffix of expectedCoreRoutes) {
      assert.ok(
        urls.has(`https://tallyrail.zerovant-labs.tech${suffix}`),
        `missing sitemap core route ${suffix || "/"}`,
      );
    }

    for (const entry of entries) {
      assert.equal(entry.lastModified, undefined);
      const pathname = new URL(entry.url).pathname;
      assert.equal(pathname.startsWith("/app"), false);
      assert.equal(pathname.startsWith("/api"), false);
    }
  } finally {
    if (prevSiteUrl === undefined) {
      delete process.env.NEXT_PUBLIC_SITE_URL;
    } else {
      process.env.NEXT_PUBLIC_SITE_URL = prevSiteUrl;
    }
    if (prevLastMod === undefined) {
      delete process.env.NEXT_PUBLIC_SITEMAP_LAST_MODIFIED;
    } else {
      process.env.NEXT_PUBLIC_SITEMAP_LAST_MODIFIED = prevLastMod;
    }
  }
});

test("infra/web/headers.conf enforces security headers and no-store/noindex on /app and /api", () => {
  const headersPath = path.join(REPO_ROOT, "infra/web/headers.conf");
  const raw = fs.readFileSync(headersPath, "utf8");
  const active = raw
    .split(/\r?\n/)
    .filter((line) => !line.trimStart().startsWith("#"))
    .join("\n");

  assert.match(active, /X-Frame-Options\s+"DENY"/);
  assert.match(active, /X-Content-Type-Options\s+"nosniff"/);
  assert.match(active, /Strict-Transport-Security\s+"max-age=\d+/);
  assert.match(active, /Content-Security-Policy\s+"[^"]+"/);
  assert.equal(active.includes("unsafe-eval"), false);

  const cspMatches = active.match(/Content-Security-Policy\s+"([^"]+)"/g) ?? [];
  assert.ok(cspMatches.length >= 1);
  for (const directiveLine of cspMatches) {
    assert.equal(directiveLine.includes("*"), false);
  }

  assert.match(active, /location\s+~\s+\^\/\(app\|api\)\(\/\|\$\)/);
  const privateBlockStart = active.indexOf("location ~ ^/(app|api)(/|$)");
  assert.ok(privateBlockStart >= 0);
  const privateBlock = active.slice(
    privateBlockStart,
    active.indexOf("}", privateBlockStart),
  );
  assert.match(privateBlock, /Cache-Control\s+"private, no-store, max-age=0"/);
  assert.match(privateBlock, /X-Robots-Tag\s+"noindex, nofollow"/);
});

test("every /docs/* route in sitemap.ts maps to a clean Markdown file without AI placeholders or em-dashes", () => {
  const indexDoc = path.join(DOCS_DIR, "index.md");
  assert.equal(fs.existsSync(indexDoc), true, "docs/index.md must exist");

  const docPaths = [indexDoc];
  const entries = sitemapMod.default();
  const docEntries = entries
    .map((entry) => new URL(entry.url).pathname)
    .filter((pathname) => pathname.startsWith("/docs/"));

  assert.ok(docEntries.length >= 22);
  for (const pathname of docEntries) {
    const rel = pathname.slice("/docs/".length);
    const mdPath = path.join(DOCS_DIR, `${rel}.md`);
    assert.equal(fs.existsSync(mdPath), true, `missing docs markdown: ${mdPath}`);
    docPaths.push(mdPath);
  }

  for (const mdPath of docPaths) {
    const content = fs.readFileSync(mdPath, "utf8");
    assert.ok(content.trim().length > 80, `doc too short: ${mdPath}`);
    assert.equal(content.includes("\u2014"), false, `em-dash in ${mdPath}`);
    assert.equal(content.includes("\u2013"), false, `en-dash in ${mdPath}`);
    assert.equal(/\b(TBD|TODO)\b/.test(content), false, `placeholder in ${mdPath}`);
  }

  const nextConfigPath = path.join(WEB_DIR, "next.config.ts");
  assert.equal(fs.existsSync(nextConfigPath), true);
});

test("A84: status has no static timestamp, incidents page is honest, fonts carry OFL notice, proof matrix covers every route", () => {
  const read = (...p: string[]) => fs.readFileSync(path.join(REPO_ROOT, ...p), "utf8");
  const iso = /20\d\d-\d\d-\d\dT\d\d:\d\d/;
  assert.doesNotMatch(read("apps/web/app/status/page.tsx"), iso);
  assert.doesNotMatch(read("apps/web/src/ui/marketing/status-console.tsx"), iso);

  const incidents = read("apps/web/app/app/incidents/page.tsx");
  assert.match(read("apps/web/src/ui/views/incidents.tsx"), /not evidence that there are none/);
  assert.match(incidents, /robots: \{ index: false/);

  const notice = read("apps/web/public/fonts/NOTICE.txt");
  for (const f of fs.readdirSync(path.join(WEB_DIR, "public/fonts")).filter((n) => n.endsWith(".ttf"))) {
    assert.ok(notice.includes(f), `NOTICE.txt must name ${f}`);
  }
  assert.match(notice, /SIL Open Font License, Version 1\.1/);

  const proof = read("docs/demo/proof-index.md");
  const matrix = proof.slice(proof.indexOf("## Revision-Specific Proof Matrix"), proof.indexOf("## Fresh R3"));
  for (const r of ["cctp-stellar-sepolia-usdc-v1", "cctp-sepolia-stellar-usdc-v1", "oft-stellar-sepolia-orblz-v1", "its-stellar-sepolia-orbax-v1"]) {
    assert.ok(matrix.includes(`\`${r}\``), `proof matrix must cover ${r}`);
  }

  const verifyPage = read("apps/web/app/verify/[receiptId]/page.tsx");
  assert.match(verifyPage, /robots:\s*\{\s*index:\s*false,\s*follow:\s*false\s*\}/);
  assert.match(verifyPage, /referrer:\s*"no-referrer"/);
  assert.doesNotMatch(read("apps/web/app/developers/page.tsx"), /nip\.io/);
});
