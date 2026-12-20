import assert from "node:assert/strict";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import { createRequire } from "node:module";
import path from "node:path";
import { after, before, describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";
import {
  CANONICAL_ROUTES,
  DOC_ENTRIES,
  Docs,
  FOOTER_GROUPS,
  PUBLIC_NAV_ITEMS,
  getDocsSearchIndex,
  loadDocBySlug,
  resolveDocSpec,
  sanitizeDocHref,
  searchDocs,
} from "../../apps/web/src/docs.ts";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, "../..");
const WEB_DIR = path.join(REPO_ROOT, "apps/web");

const requireFromWeb = createRequire(path.join(WEB_DIR, "package.json"));
const ReactDOMServer = requireFromWeb("react-dom/server") as {
  renderToStaticMarkup: (element: unknown) => string;
};

interface PublicRouteSpec {
  id: string;
  route: string;
  title: string;
  description: string;
  h1: string;
  lead: string;
  orderedRegions: readonly string[];
  requiredControls: readonly { label: string; href?: string }[];
  expectedStatus: number;
}

const PUBLIC_ROUTE_SPECS: readonly PublicRouteSpec[] = [
  {
    id: "UI-01",
    route: "/",
    title: "One treasury. Multiple chains. Verify every outcome. | Orbitra",
    description: "Set your spending limits once. Orbitra moves funds between Stellar and Ethereum Sepolia, then confirms what happened on the other side.",
    h1: "One treasury. Multiple chains. Verify every outcome.",
    lead: "Set your spending limits once. Orbitra moves funds between Stellar and Ethereum Sepolia, then confirms what happened on the other side.",
    orderedRegions: [
      "A transfer can arrive before the job is done.",
      "From intent to verified outcome.",
      "Human-defined policy. Agents propose. Authorized people decide.",
      "Three routes, different assets.",
      "When a deposit fails.",
      "For finance teams, fintechs and developers.",
      "Inspect the evidence.",
      "Build with Orbitra.",
    ],
    requiredControls: [
      { label: "Launch testnet app", href: "/app" },
      { label: "Explore the docs", href: "/docs" },
    ],
    expectedStatus: 200,
  },
  {
    id: "UI-02",
    route: "/product",
    title: "One treasury. Multiple chains. | Orbitra",
    description: "See balances, approve proposals and reconcile each outcome.",
    h1: "One treasury. Multiple chains.",
    lead: "See balances, approve proposals and reconcile each outcome.",
    orderedRegions: ["Treasury", "Limits", "Fees", "Execution", "Claims"],
    requiredControls: [{ label: "See the workflow", href: "/how-it-works" }],
    expectedStatus: 200,
  },
  {
    id: "UI-03",
    route: "/how-it-works",
    title: "Follow a transfer | Orbitra",
    description: "A signature starts a process. Final records show where it ended.",
    h1: "Follow a transfer",
    lead: "A signature starts a process. Final records show where it ended.",
    orderedRegions: ["Authorize", "Send", "Receive", "Deposit", "Resolve"],
    requiredControls: [{ label: "View testnet evidence", href: "/demo" }],
    expectedStatus: 200,
  },
  {
    id: "UI-04",
    route: "/integrations",
    title: "Supported routes | Orbitra",
    description: "Check the asset, direction and evidence before you send.",
    h1: "Supported routes",
    lead: "Check the asset, direction and evidence before you send.",
    orderedRegions: ["Network filter", "Route matrix", "Provider trust", "References"],
    requiredControls: [
      { label: "Filter network" },
      { label: "Inspect proof", href: "/demo" },
    ],
    expectedStatus: 200,
  },
  {
    id: "UI-05",
    route: "/security",
    title: "Who can move funds? | Orbitra",
    description: "Wallet owners sign. Contracts check treasury permissions. Recovery depends on the route.",
    h1: "Who can move funds?",
    lead: "Wallet owners sign. Contracts check treasury permissions. Recovery depends on the route.",
    orderedRegions: ["Authority", "Vault risks", "Provider risk", "No audit", "Report privately"],
    requiredControls: [{ label: "Read the trust model", href: "/docs/security/trust-model" }],
    expectedStatus: 200,
  },
  {
    id: "UI-06",
    route: "/developers",
    title: "Build with Orbitra | Orbitra",
    description: "Request a quote, prepare a transfer and inspect its receipt with the SDK.",
    h1: "Build with Orbitra",
    lead: "Request a quote, prepare a transfer and inspect its receipt with the SDK.",
    orderedRegions: ["Quickstart", "API", "Events", "Examples", "Source"],
    requiredControls: [{ label: "Open API reference", href: "/docs/developers/api-reference" }],
    expectedStatus: 200,
  },
  {
    id: "UI-07",
    route: "/demo",
    title: "Inspect a testnet settlement | Orbitra",
    description: "Follow a recorded transaction from approval through final receipt.",
    h1: "Inspect a testnet settlement",
    lead: "Follow a recorded transaction from approval through final receipt.",
    orderedRegions: ["Environment", "Verified hashes", "Action", "Reclaim", "Replay guide"],
    requiredControls: [{ label: "View release evidence", href: "/docs/reference/release-evidence" }],
    expectedStatus: 200,
  },
  {
    id: "UI-08",
    route: "/status",
    title: "Service status | Orbitra",
    description: "Each result includes its last observation. Unknown means we lack recent evidence.",
    h1: "Service status",
    lead: "Each result includes its last observation. Unknown means we lack recent evidence.",
    orderedRegions: ["API", "Indexing", "Route availability", "Incident notes"],
    requiredControls: [{ label: "Refresh" }],
    expectedStatus: 200,
  },
  {
    id: "UI-09",
    route: "/docs",
    title: "Orbitra documentation | Orbitra",
    description: "Learn how authorization, delivery and recovery work on testnet.",
    h1: "Orbitra documentation",
    lead: "Learn how authorization, delivery and recovery work on testnet.",
    orderedRegions: ["Search", "Quickstart", "Concepts", "Integrations", "Operators"],
    requiredControls: [{ label: "Start building", href: "/docs/getting-started/quickstart" }],
    expectedStatus: 200,
  },
  {
    id: "UI-10",
    route: "/about",
    title: "About Orbitra | Orbitra",
    description: "Zerovant Labs built Orbitra for Stellar Hacks Full Orbit. The project is independent.",
    h1: "About Orbitra",
    lead: "Zerovant Labs built Orbitra for Stellar Hacks Full Orbit. The project is independent.",
    orderedRegions: ["Purpose", "Contributors", "Attribution"],
    requiredControls: [{ label: "Explore the product", href: "/product" }],
    expectedStatus: 200,
  },
  {
    id: "UI-11",
    route: "/privacy",
    title: "Prototype privacy | Orbitra",
    description: "We process wallet addresses and transaction references to reconcile testnet activity.",
    h1: "Prototype privacy",
    lead: "We process wallet addresses and transaction references to reconcile testnet activity.",
    orderedRegions: ["Data", "Retention", "Public chains", "Contact"],
    requiredControls: [{ label: "Review security", href: "/security" }],
    expectedStatus: 200,
  },
  {
    id: "UI-12",
    route: "/terms",
    title: "Testnet terms | Orbitra",
    description: "Use test tokens only. Transfers may be irreversible. This prototype has no independent audit.",
    h1: "Testnet terms",
    lead: "Use test tokens only. Transfers may be irreversible. This prototype has no independent audit.",
    orderedRegions: ["Eligibility", "Risks", "Third parties", "Contact"],
    requiredControls: [{ label: "Read limitations", href: "/docs/security/limitations" }],
    expectedStatus: 200,
  },
  {
    id: "UI-13",
    route: "/nonexistent-orbitra-page",
    title: "Page unavailable | Orbitra",
    description: "Check the address or return to Orbitra.",
    h1: "Page unavailable",
    lead: "Check the address or return to Orbitra.",
    orderedRegions: ["Navigation", "Help"],
    requiredControls: [{ label: "Return home", href: "/" }],
    expectedStatus: 404,
  },
];

function decodeHtmlText(html: string): string {
  return html
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<[^>]+>/g, " ")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#x27;|&#39;/g, "'")
    .replace(/\s+/g, " ")
    .trim();
}

function getFreePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      if (!address || typeof address === "string") {
        server.close();
        reject(new Error("Failed to acquire free port"));
        return;
      }
      const port = address.port;
      server.close(() => resolve(port));
    });
  });
}

async function stopChildProcess(proc: ChildProcess | null): Promise<void> {
  if (!proc || proc.killed || proc.exitCode !== null) {
    return;
  }
  const exited = new Promise<void>((resolve) => {
    proc.once("exit", () => resolve());
    proc.once("close", () => resolve());
  });
  proc.kill("SIGTERM");
  const timeout = new Promise<void>((resolve) => setTimeout(resolve, 2500));
  await Promise.race([exited, timeout]);
  if (proc.exitCode === null) {
    proc.kill("SIGKILL");
    await Promise.race([exited, new Promise<void>((resolve) => setTimeout(resolve, 1500))]);
  }
}

describe("E08-A design tokens, safety, and shell", () => {
  test("design-system.md ember/light tokens, grid, tabular-nums, and reduced-motion rules exist in theme.css", () => {
    const css = fs.readFileSync(path.join(WEB_DIR, "app/theme.css"), "utf8");
    const requiredTokens = [
      // Ember (default warm dark)
      "#0d0708",
      "#161012",
      "#F5F0EB",
      "#C2B8B3",
      "#7A6E70",
      "#FF8A4C",
      "#EAE4DD",
      "#FFD183",
      "#FFADB8",
      "#C9BFBA",
      // Light (warm cream redesign)
      "#f6f4ef",
      "#ffffff",
      "#f1eee8",
      "#131518",
      "#555a61",
      "#767b82",
      "#b54a16",
      "#13734d",
      "#8a5300",
      "#b3313b",
      "tabular-nums",
      "ui-monospace",
      "system-ui",
      "1248px",
      "140ms",
      "prefers-reduced-motion",
      "640px",
      "1024px",
      "repeat(4, minmax(0, 1fr))",
      "repeat(8, minmax(0, 1fr))",
      "repeat(12, minmax(0, 1fr))",
    ];
    for (const token of requiredTokens) {
      assert.ok(css.includes(token), `Missing required design token/rule in theme.css: ${token}`);
    }
  });

  test("original Orbitra SVG logo, skip link, header order, and footer groups match specification", () => {
    const layoutSrc = fs.readFileSync(path.join(WEB_DIR, "app/layout.tsx"), "utf8");
    const shellSrc = fs.readFileSync(path.join(WEB_DIR, "src/ui/public-shell.tsx"), "utf8");
    const brandSrc = fs.readFileSync(path.join(WEB_DIR, "src/brand.ts"), "utf8");
    assert.match(shellSrc, /className="brand"/);
    assert.match(shellSrc, /footer-wordmark/);
    assert.match(brandSrc, /export const MARK_PATHS/);
    assert.match(brandSrc, /export const WORDMARK_PATHS/);
    assert.match(layoutSrc, /href="#main-content"/);

    const expectedHeaderLabels = [
      "Product",
      "How it works",
      "Integrations",
      "Developers",
      "Docs",
      "Security",
      "Launch testnet app",
    ];
    assert.deepEqual(
      PUBLIC_NAV_ITEMS.map((item) => item.label),
      expectedHeaderLabels
    );
    assert.deepEqual(
      FOOTER_GROUPS.map((g) => g.title),
      ["Product", "Developers", "Transparency", "Zerovant Labs"]
    );
  });

  test("no eval, Function, or dangerouslySetInnerHTML in E08-A web source", () => {
    const filesToScan = [
      "apps/web/src/docs.ts",
      "apps/web/app/layout.tsx",
      "apps/web/app/error.tsx",
      "apps/web/app/page.tsx",
      "apps/web/app/product/page.tsx",
      "apps/web/app/how-it-works/page.tsx",
      "apps/web/app/integrations/page.tsx",
      "apps/web/app/security/page.tsx",
      "apps/web/app/developers/page.tsx",
      "apps/web/app/demo/page.tsx",
      "apps/web/app/status/page.tsx",
      "apps/web/app/docs/[[...slug]]/page.tsx",
      "apps/web/app/about/page.tsx",
      "apps/web/app/privacy/page.tsx",
      "apps/web/app/terms/page.tsx",
      "apps/web/app/not-found.tsx",
    ];
    for (const rel of filesToScan) {
      const content = fs.readFileSync(path.join(REPO_ROOT, rel), "utf8");
      assert.equal(content.includes("dangerouslySetInnerHTML"), false, `Forbidden dangerouslySetInnerHTML in ${rel}`);
      assert.equal(/\beval\s*\(/.test(content), false, `Forbidden eval() in ${rel}`);
      assert.equal(/\bnew\s+Function\s*\(/.test(content), false, `Forbidden new Function() in ${rel}`);
    }
  });
});

describe("E08-A documentation registry, disk fallback, search, and XSS sanitization", () => {
  test("maps all 44 canonical documentation slugs in order and matches docs/ on disk", () => {
    const corePaths = [
      "docs/index.md",
      "docs/getting-started/overview.md",
      "docs/getting-started/quickstart.md",
      "docs/getting-started/testnet-setup.md",
      "docs/concepts/treasury.md",
      "docs/concepts/policies.md",
      "docs/concepts/agents-and-authorization.md",
      "docs/concepts/intent-lifecycle.md",
      "docs/concepts/settlement-and-recovery.md",
      "docs/concepts/money-fees-and-finality.md",
      "docs/integrations/overview.md",
      "docs/integrations/cctp.md",
      "docs/integrations/layerzero.md",
      "docs/integrations/axelar.md",
      "docs/integrations/wallets.md",
      "docs/developers/api-reference.md",
      "docs/developers/sdk.md",
      "docs/developers/events-webhooks.md",
      "docs/developers/errors.md",
      "docs/developers/examples.md",
      "docs/operators/local-development.md",
      "docs/operators/deployment.md",
      "docs/operators/monitoring-and-recovery.md",
      "docs/security/trust-model.md",
      "docs/security/limitations.md",
      "docs/reference/contract-addresses.md",
      "docs/reference/route-capabilities.md",
      "docs/reference/release-evidence.md",
      "docs/faq.md",
    ];
    const r3DocPaths = [
      "docs/architecture/README.md",
      "docs/architecture/system.md",
      "docs/architecture/contract-interfaces.md",
      "docs/architecture/data-model.md",
      "docs/architecture/settlement-sequences.md",
      "docs/architecture/trust-boundaries.md",
      "docs/architecture/decisions.md",
      "docs/hackathon/README.md",
      "docs/hackathon/demo-script.md",
      "docs/hackathon/judging-map.md",
      "docs/hackathon/presentation-outline.md",
      "docs/hackathon/proof-index.md",
      "docs/hackathon/release-checklist.md",
      "docs/hackathon/submission.md",
      "docs/hackathon/team-and-contributions.md",
    ];
    const expectedPaths = [...corePaths, ...r3DocPaths];
    assert.equal(corePaths.length, 29);
    assert.equal(expectedPaths.length, 44);
    assert.equal(DOC_ENTRIES.length, 44);
    assert.deepEqual(
      DOC_ENTRIES.map((d) => d.sourceFile),
      expectedPaths
    );
    for (const rel of expectedPaths) {
      assert.equal(fs.existsSync(path.join(REPO_ROOT, rel)), true, `Missing canonical doc ${rel}`);
    }

    for (const entry of DOC_ENTRIES) {
      const loaded = loadDocBySlug([...entry.slug]);
      assert.ok(loaded, `Failed to load canonical doc ${entry.href}`);
      assert.equal(loaded.spec.id, entry.id);
      if (corePaths.includes(entry.sourceFile)) {
        assert.ok(loaded.markdown.includes("## Prerequisites"), `Missing Prerequisites in ${entry.href}`);
        assert.ok(loaded.markdown.includes("## Worked example"), `Missing Worked example in ${entry.href}`);
        assert.ok(loaded.markdown.includes("## Expected result"), `Missing Expected result in ${entry.href}`);
        assert.ok(loaded.markdown.includes("## Failure path"), `Missing Failure path in ${entry.href}`);
        assert.ok(loaded.markdown.includes("## Related evidence"), `Missing Related evidence in ${entry.href}`);
      } else {
        const bannedPlanRef = ["plan", "ning/"].join("");
        assert.ok(!loaded.markdown.includes(bannedPlanRef), `Internal doc link leaked in ${entry.href}`);
      }
    }

    const indexDoc = loadDocBySlug([]);
    assert.ok(indexDoc);
    assert.equal(indexDoc.loadedFromDisk, true, "docs/index.md exists on disk and must load from disk");
    const policyDoc = loadDocBySlug(["concepts", "policies"]);
    assert.ok(policyDoc);
    assert.equal(policyDoc.loadedFromDisk, true, "E08-D docs/concepts/policies.md loads from disk");
    const fallbackDoc = loadDocBySlug(["concepts", "policies"], {
      docsRootOverride: path.join(REPO_ROOT, ".missing-docs-fallback"),
    });
    assert.ok(fallbackDoc);
    assert.equal(fallbackDoc.loadedFromDisk, false, "missing docs/* must fail closed without stale duplicate text");
    assert.ok(fallbackDoc.markdown.includes("unavailable on disk"));
    assert.equal(resolveDocSpec(["..", "README.md"]), null);
    assert.equal(resolveDocSpec(["unknown", "slug"]), null);
  });

  test("searchDocs searches titles and markdown bodies accurately", () => {
    const titleHits = searchDocs("Quickstart");
    assert.ok(titleHits.some((r) => r.href === "/docs/getting-started/quickstart"));

    const bodyHits = searchDocs("deposit_for_burn_with_hook");
    assert.ok(bodyHits.some((r) => r.href === "/docs/integrations/cctp"));

    const searchIndex = getDocsSearchIndex();
    assert.equal(searchIndex.length, 44);
    assert.ok(
      searchIndex.some((item) => item.searchText?.includes("OrbitraVault")),
      "Search index must include body text for client search"
    );
  });

  test("sanitizeDocHref and Docs AST renderer neutralize XSS and omit unverified external proof links", () => {
    const blockedLinks = [
      "javascript:alert(1)",
      "JaVaScRiPt:alert(1)",
      "java&#x09;script:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "vbscript:msgbox(1)",
      "//evil.example.com/phish",
      "../../README.md",
      "%2e%2e/%2e%2e/README.md",
      "https://sepolia.etherscan.io/tx/0x01",
      "https://stellar.expert/explorer/testnet/tx/abc",
    ];
    for (const candidate of blockedLinks) {
      const check = sanitizeDocHref(candidate, "docs/index.md");
      assert.equal(check.safe, false, `Expected link to be rejected: ${candidate}`);
      assert.equal(check.href, null);
    }

    assert.deepEqual(sanitizeDocHref("/docs/concepts/policies", "docs/index.md"), {
      safe: true,
      href: "/docs/concepts/policies",
    });
    assert.deepEqual(sanitizeDocHref("../concepts/policies.md", "docs/getting-started/overview.md"), {
      safe: true,
      href: "/docs/concepts/policies",
    });

    const hostileMd = `# Hostile Check

Read [XSS](javascript:alert(1)) and [Proof](https://sepolia.etherscan.io/tx/0x1234).

<script>alert(1)</script>
<img src="x" onerror="alert(1)" />
<iframe src="https://evil.example"></iframe>

See [Policies](/docs/concepts/policies).`;

    const rendered = ReactDOMServer.renderToStaticMarkup(
      Docs({
        doc: {
          spec: DOC_ENTRIES[0],
          markdown: hostileMd,
          loadedFromDisk: false,
          prev: null,
          next: DOC_ENTRIES[1],
        },
      })
    );

    assert.equal(rendered.includes("javascript:"), false, "javascript: href must never appear in HTML");
    assert.equal(rendered.includes("<script>"), false, "Raw <script> tag must be stripped");
    assert.equal(rendered.includes("<img"), false, "Raw <img> tag must be stripped");
    assert.equal(rendered.includes("<iframe"), false, "Raw <iframe> tag must be stripped");
    assert.equal(rendered.includes('href="https://sepolia.etherscan.io'), false, "Unverified explorer href must be omitted");
    assert.ok(rendered.includes('data-blocked-link="true"'), "Blocked links must render inert spans");
    assert.ok(rendered.includes('href="/docs/concepts/policies"'), "Safe internal doc link must render");
  });
});

describe("T-029 and BROWSER-UI-01..BROWSER-UI-13 rendered Next.js verification", () => {
  let serverProc: ChildProcess | null = null;
  let baseUrl = "";
  const serverLogs: string[] = [];

  before(async () => {
    const buildIdPath = path.join(WEB_DIR, ".next/BUILD_ID");
    assert.ok(
      fs.existsSync(buildIdPath),
      "Next.js production build (.next/BUILD_ID) must exist before running E08-A.spec.ts"
    );

    const port = await getFreePort();
    baseUrl = `http://127.0.0.1:${port}`;
    const nextBin = path.join(WEB_DIR, "node_modules/next/dist/bin/next");

    serverProc = spawn(
      process.execPath,
      [nextBin, "start", "-H", "127.0.0.1", "-p", String(port)],
      {
        cwd: WEB_DIR,
        env: {
          ...process.env,
          ORBITRA_MODE: "LOCAL",
          ORBITRA_ORIGIN: baseUrl,
          NEXT_PUBLIC_ORBITRA_MODE: "LOCAL",
        },
        stdio: ["ignore", "pipe", "pipe"],
      }
    );

    serverProc.stdout?.on("data", (chunk: Buffer) => {
      serverLogs.push(chunk.toString("utf8"));
    });
    serverProc.stderr?.on("data", (chunk: Buffer) => {
      serverLogs.push(chunk.toString("utf8"));
    });

    const deadline = Date.now() + 20000;
    let ready = false;
    while (Date.now() < deadline) {
      if (serverProc.exitCode !== null) {
        throw new Error(`Next.js server exited early (${serverProc.exitCode}): ${serverLogs.join("")}`);
      }
      try {
        const res = await fetch(`${baseUrl}/`, { signal: AbortSignal.timeout(1500) });
        if (res.status === 200) {
          ready = true;
          break;
        }
      } catch {
        await new Promise((r) => setTimeout(r, 250));
      }
    }
    assert.ok(ready, `Timed out waiting for Next.js server at ${baseUrl}: ${serverLogs.join("")}`);
  });

  after(async () => {
    await stopChildProcess(serverProc);
  });

  test("all 13 public routes satisfy T-029 (unavailable notice, omitted proof links) and BROWSER-UI-01..13 contracts", async () => {
    const forbiddenExplorerHosts = [
      "stellar.expert",
      "etherscan.io",
      "layerzeroscan.com",
      "axelarscan.io",
    ];

    for (const spec of PUBLIC_ROUTE_SPECS) {
      const response = await fetch(`${baseUrl}${spec.route}`, {
        signal: AbortSignal.timeout(5000),
      });
      assert.equal(
        response.status,
        spec.expectedStatus,
        `${spec.id} (${spec.route}) expected HTTP ${spec.expectedStatus}, got ${response.status}`
      );
      const html = await response.text();
      const plain = decodeHtmlText(html);

      // Exact title and description from sitemap.yaml
      assert.ok(
        html.includes(`<title>${spec.title}</title>`) ||
          decodeHtmlText(html.match(/<title>(.*?)<\/title>/i)?.[1] ?? "") === spec.title,
        `${spec.id} missing exact title "${spec.title}"`
      );
      assert.ok(
        html.includes(`content="${spec.description}"`),
        `${spec.id} missing exact meta description "${spec.description}"`
      );

      // Strictly one h1 matching copy-deck.md
      const h1Matches = html.match(/<h1\b[^>]*>[\s\S]*?<\/h1>/gi) ?? [];
      assert.equal(h1Matches.length, 1, `${spec.id} must have exactly one <h1>, found ${h1Matches.length}`);
      assert.equal(decodeHtmlText(h1Matches[0]), spec.h1, `${spec.id} h1 mismatch`);
      assert.ok(plain.includes(spec.lead), `${spec.id} missing lead "${spec.lead}"`);

      // Landmarks and skip link
      assert.ok(html.includes('href="#main-content"'), `${spec.id} missing skip link`);
      assert.ok(html.includes("<header"), `${spec.id} missing header landmark`);
      assert.ok(html.includes("<main"), `${spec.id} missing main landmark`);
      assert.ok(html.includes("<footer"), `${spec.id} missing footer landmark`);

      // Ordered regions appear in order
      let prevIdx = -1;
      for (const region of spec.orderedRegions) {
        const idx = plain.indexOf(region, prevIdx + 1);
        assert.ok(idx > prevIdx, `${spec.id} region "${region}" out of order or missing after index ${prevIdx}`);
        prevIdx = idx;
      }

      // Controls present
      for (const control of spec.requiredControls) {
        assert.ok(plain.includes(control.label), `${spec.id} missing control "${control.label}"`);
        if (control.href) {
          assert.ok(
            html.includes(`href="${control.href}"`),
            `${spec.id} missing control link href="${control.href}"`
          );
        }
      }

      // Canonical / robots rules
      if (spec.expectedStatus === 200) {
        const configuredOrigin = (process.env.ORBITRA_ORIGIN?.trim() || "http://localhost:3000").replace(/\/$/, "");
        const expectedCanonical = spec.route === "/" ? configuredOrigin : `${configuredOrigin}${spec.route}`;
        assert.ok(
          html.includes(`rel="canonical"`) &&
            (html.includes(`href="${expectedCanonical}"`) || html.includes(`href="${expectedCanonical}/"`)),
          `${spec.id} missing canonical URL (${expectedCanonical})`
        );
      } else {
        assert.ok(
          html.includes("noindex"),
          `${spec.id} error/404 page must include noindex`
        );
      }

      // T-029 / INV-029: Show unavailable and omit external proof links
      assert.ok(
        plain.includes("No published testnet proof yet."),
        `${spec.id} must state "No published testnet proof yet."`
      );
      for (const host of forbiddenExplorerHosts) {
        assert.equal(
          html.includes(`href="https://${host}`) || html.includes(`href="http://${host}`),
          false,
          `${spec.id} must omit unverified external proof links (${host})`
        );
      }
    }

    // Foundation test contract preserved on homepage
    const homeHtml = await (await fetch(`${baseUrl}/`)).text();
    assert.ok(decodeHtmlText(homeHtml).includes("Treasury operations are unavailable"));

    // All 4 canonical routes and filter select appear on /integrations
    const integrationsHtml = await (await fetch(`${baseUrl}/integrations`)).text();
    const integrationsPlain = decodeHtmlText(integrationsHtml);
    assert.ok(integrationsHtml.includes("<select"), "/integrations missing network filter select");
    assert.ok(integrationsHtml.includes('value="stellar:testnet"'), "/integrations missing stellar:testnet option");
    assert.ok(integrationsHtml.includes('value="eip155:11155111"'), "/integrations missing eip155:11155111 option");
    for (const r of CANONICAL_ROUTES) {
      assert.ok(integrationsPlain.includes(r.capability.route), `/integrations missing route ${r.capability.route}`);
    }

    // /status exposes Refresh control and truthful Unknown/Unavailable observations
    const statusHtml = await (await fetch(`${baseUrl}/status`)).text();
    const statusPlain = decodeHtmlText(statusHtml);
    assert.ok(statusHtml.includes(">Refresh</button>"), "/status missing Refresh button");
    assert.ok(statusPlain.includes("Unknown means we lack recent evidence."), "/status missing unknown explanation");
    assert.ok(statusPlain.includes("UNKNOWN"), "/status missing UNKNOWN chip");

    // /developers exposes code copy button and @orbitra/sdk quickstart
    const devHtml = await (await fetch(`${baseUrl}/developers`)).text();
    assert.ok(devHtml.includes('aria-label="Copy snippet"'), "/developers missing code copy button");
    assert.ok(decodeHtmlText(devHtml).includes("@orbitra/sdk") && decodeHtmlText(devHtml).includes("capabilities"), "/developers missing SDK quickstart");

    // /docs renders search input and all 29 sidebar items in order
    const docsIndexHtml = await (await fetch(`${baseUrl}/docs`)).text();
    assert.ok(docsIndexHtml.includes('type="search"'), "/docs missing search input");
    let prevDocLinkIdx = -1;
    for (const doc of DOC_ENTRIES) {
      const token = `href="${doc.href}"`;
      const idx = docsIndexHtml.indexOf(token, prevDocLinkIdx + 1);
      assert.ok(idx > prevDocLinkIdx, `/docs sidebar link ${doc.href} missing or out of order`);
      prevDocLinkIdx = idx;
    }

    // /docs/concepts/policies renders breadcrumbs and previous/next pagination
    const policyHtml = await (await fetch(`${baseUrl}/docs/concepts/policies`)).text();
    const policyPlain = decodeHtmlText(policyHtml);
    assert.ok(policyHtml.includes('aria-label="Breadcrumb"'), "Doc subpage missing Breadcrumb nav");
    assert.ok(policyPlain.includes("Previous: Treasury model"), "Doc subpage missing Previous link");
    assert.ok(policyPlain.includes("Next: Agents and authorization"), "Doc subpage missing Next link");
  });

  test("all 44 canonical /docs routes render HTTP 200 with sidebar and pagination, and unknown docs return 404", async () => {
    for (const entry of DOC_ENTRIES) {
      const res = await fetch(`${baseUrl}${entry.href}`, { signal: AbortSignal.timeout(5000) });
      assert.equal(res.status, 200, `Doc route ${entry.href} failed with status ${res.status}`);
      const html = await res.text();
      const plain = decodeHtmlText(html);
      assert.ok(plain.includes(entry.title), `Doc ${entry.href} missing title`);
      assert.ok(plain.includes("No published testnet proof yet."), `Doc ${entry.href} missing unavailable proof notice`);
      assert.equal((html.match(/<h1\b/gi) ?? []).length, 1, `Doc ${entry.href} must have single <h1>`);
    }

    const unknownDocRes = await fetch(`${baseUrl}/docs/nonexistent/route`, {
      signal: AbortSignal.timeout(5000),
    });
    assert.equal(unknownDocRes.status, 404);
  });

  test("public initial compressed client JS footprint stays within 200 KiB budget", () => {
    const indexHtml = fs.readFileSync(path.join(WEB_DIR, ".next/server/app/index.html"), "utf8");
    const scriptSrcs = Array.from(
      indexHtml.matchAll(/<script\s+src="(\/_next\/static\/chunks\/[^"]+\.js)"/g),
      (m) => m[1]
    ).filter((src) => !src.includes("polyfills-"));
    assert.ok(scriptSrcs.length > 0, "Expected built client script tags on /");
    const uniqueSrcs = Array.from(new Set(scriptSrcs));
    const totalGzipBytes = uniqueSrcs.reduce((sum, src) => {
      const filePath = path.join(WEB_DIR, ".next", src.replace(/^\/_next\//, ""));
      return sum + zlib.gzipSync(fs.readFileSync(filePath)).length;
    }, 0);
    assert.ok(
      totalGzipBytes <= 200 * 1024,
      `Public initial client JS gzipped (${totalGzipBytes} bytes) exceeded 200 KiB`
    );
  });
});
