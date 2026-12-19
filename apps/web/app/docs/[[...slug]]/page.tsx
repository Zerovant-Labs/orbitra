import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import type { ReactNode } from "react";
import { DocsSearchClient, DocsToc } from "../../../src/components/widgets";
import { DocsCodePanel } from "../../../src/ui/docs/code-panel";
import { DocsMenuToggle } from "../../../src/ui/docs/docs-menu-toggle";
import { DocsNav } from "../../../src/ui/docs/docs-nav";
import { Icon } from "../../../src/ui/primitives";
import {
  API_VERSION,
  DOC_ENTRIES,
  Docs,
  getCanonicalUrl,
  getDocsSearchIndex,
  getOrbitraMode,
  loadDocBySlug,
  parseMarkdownToAst,
  type DocSpec,
  type InlineNode,
} from "../../../src/docs";

export function generateStaticParams(): { slug: string[] }[] {
  return DOC_ENTRIES.map((entry) => ({ slug: [...entry.slug] }));
}

export async function generateMetadata({
  params,
}: {
  params: Promise<{ slug?: string[] }>;
}): Promise<Metadata> {
  const resolved = await params;
  const loaded = loadDocBySlug(resolved.slug);
  if (!loaded) {
    return {
      title: "Page unavailable | Orbitra",
      description: "Check the address or return to Orbitra.",
      robots: { index: false, follow: false },
    };
  }

  const isIndex = loaded.spec.slug.length === 0;
  return {
    title: isIndex ? "Orbitra documentation | Orbitra" : `${loaded.spec.title} | Orbitra documentation | Orbitra`,
    description: loaded.spec.description,
    alternates: {
      canonical: getCanonicalUrl(loaded.spec.href),
    },
  };
}

/*
 * Information architecture. Groups are contiguous slices of DOC_ENTRIES so the
 * sidebar keeps the canonical page order while presenting product-oriented
 * categories. Every one of the 29 canonical pages appears exactly once.
 */
interface DocGroup {
  id: string;
  title: string;
  blurb: string;
  ids: readonly string[];
}

const DOC_GROUPS: readonly DocGroup[] = [
  {
    id: "getting-started",
    title: "Getting Started",
    blurb: "Quickstart, overview and testnet setup for your first verified settlement.",
    ids: ["index", "getting-started/overview", "getting-started/quickstart", "getting-started/testnet-setup"],
  },
  {
    id: "product",
    title: "Product",
    blurb: "Concepts: treasuries, the policy engine and bounded agent delegation.",
    ids: ["concepts/treasury", "concepts/policies", "concepts/agents-and-authorization"],
  },
  {
    id: "settlement",
    title: "Settlement",
    blurb: "Integrations and lifecycle: directional routes, providers, recovery and money rules.",
    ids: [
      "concepts/intent-lifecycle",
      "concepts/settlement-and-recovery",
      "concepts/money-fees-and-finality",
      "integrations/overview",
      "integrations/cctp",
      "integrations/layerzero",
      "integrations/axelar",
    ],
  },
  {
    id: "developers",
    title: "Developers",
    blurb: "API, SDKs and examples, plus Operators guides for local development and deployment.",
    ids: [
      "integrations/wallets",
      "developers/api-reference",
      "developers/sdk",
      "developers/events-webhooks",
      "developers/errors",
      "developers/examples",
      "operators/local-development",
      "operators/deployment",
      "operators/monitoring-and-recovery",
    ],
  },
  {
    id: "trust",
    title: "Trust & Verification",
    blurb: "Trust model, known limitations and the on-chain evidence behind every claim.",
    ids: [
      "security/trust-model",
      "security/limitations",
      "reference/contract-addresses",
      "reference/route-capabilities",
      "reference/release-evidence",
    ],
  },
  {
    id: "resources",
    title: "Resources",
    blurb: "Frequently asked questions.",
    ids: ["faq"],
  },
];

function entriesFor(group: DocGroup): DocSpec[] {
  return group.ids
    .map((id) => DOC_ENTRIES.find((entry) => entry.id === id))
    .filter((entry): entry is DocSpec => entry !== undefined);
}

function groupOf(entryId: string): DocGroup | undefined {
  return DOC_GROUPS.find((group) => group.ids.includes(entryId));
}

function inlineText(nodes: InlineNode[]): string {
  return nodes
    .map((node) => {
      switch (node.type) {
        case "text":
        case "code":
          return node.value;
        case "strong":
          return inlineText(node.children);
        case "link":
        case "blocked_link":
          return node.label;
      }
    })
    .join("");
}

function slugify(text: string): string {
  return (
    text
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "") || "section"
  );
}

/* ---- Dependency-free, server-side syntax highlighting (zero client JS) ---- */

const KEYWORDS: Record<string, string> = {
  ts: "const let var function return import export from as type interface class extends implements new async await if else for while of in try catch throw typeof true false null undefined default enum readonly",
  rust: "fn let mut pub struct enum impl trait use mod crate self Self match if else for while loop return const static type where async await move ref true false as in",
  sol: "pragma contract function external public private internal view returns address uint256 uint32 bytes32 mapping event error revert emit require if else for return import interface immutable constant",
  bash: "if then else fi for do done while case esac function export set echo cd source",
  sql: "select from where insert into update delete create table alter add primary key not null references index unique check default and or on as order by group limit",
  yaml: "true false null",
  json: "true false null",
};

const LANG_ALIAS: Record<string, string> = {
  typescript: "ts", tsx: "ts", javascript: "ts", js: "ts", jsx: "ts", mjs: "ts",
  rs: "rust", solidity: "sol", sh: "bash", shell: "bash", zsh: "bash", console: "bash",
  yml: "yaml", toml: "yaml", postgresql: "sql", pgsql: "sql",
};

function highlight(code: string, rawLanguage: string): ReactNode {
  const lang = LANG_ALIAS[rawLanguage.toLowerCase()] ?? rawLanguage.toLowerCase();
  const words = KEYWORDS[lang];
  if (!words || code.length > 20000) {
    return code;
  }
  const keywordSet = new Set(words.split(" "));
  const hashComments = lang === "bash" || lang === "yaml";
  const slashComments = lang === "ts" || lang === "rust" || lang === "sol";
  const parts = [
    slashComments ? String.raw`(?<c>\/\/[^\n]*|\/\*[\s\S]*?\*\/)` : hashComments ? String.raw`(?<c>#[^\n]*)` : lang === "sql" ? String.raw`(?<c>--[^\n]*)` : String.raw`(?<c>(?!))`,
    String.raw`(?<s>"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|` + "`(?:[^`\\\\]|\\\\.)*`)",
    String.raw`(?<n>\b0x[0-9a-fA-F]+\b|\b\d[\d_]*(?:\.\d+)?\b)`,
    String.raw`(?<w>[A-Za-z_][A-Za-z0-9_]*)`,
  ];
  const re = new RegExp(parts.join("|"), "g");
  const out: ReactNode[] = [];
  let last = 0;
  let k = 0;
  for (const match of code.matchAll(re)) {
    const index = match.index ?? 0;
    if (index > last) {
      out.push(code.slice(last, index));
    }
    const g = match.groups ?? {};
    const text = match[0];
    let cls: string | null = null;
    if (g.c !== undefined) cls = "orb-tok-c";
    else if (g.s !== undefined) cls = "orb-tok-s";
    else if (g.n !== undefined) cls = "orb-tok-n";
    else if (g.w !== undefined && (keywordSet.has(text) || (lang === "sql" && keywordSet.has(text.toLowerCase())))) cls = "orb-tok-k";
    out.push(cls ? <span key={k++} className={cls}>{text}</span> : text);
    last = index + text.length;
  }
  if (last < code.length) {
    out.push(code.slice(last));
  }
  return out;
}

export default async function DocsPage({
  params,
}: {
  params: Promise<{ slug?: string[] }>;
}) {
  const resolved = await params;
  const loaded = loadDocBySlug(resolved.slug);
  if (!loaded) {
    notFound();
  }

  const mode = getOrbitraMode();
  const searchIndex = getDocsSearchIndex();
  const isRoot = loaded.spec.slug.length === 0;
  const group = groupOf(loaded.spec.id);

  // Page-level table of contents, derived from the same AST the renderer uses.
  const tocItems: { id: string; text: string; depth: 2 | 3 }[] = [];
  const seen = new Map<string, number>();
  let skippedTop = false;
  for (const block of parseMarkdownToAst(loaded.markdown, loaded.spec.sourceFile)) {
    if (block.type !== "heading") continue;
    if (block.depth === 1 && !skippedTop) {
      skippedTop = true;
      continue;
    }
    if (block.depth === 4) continue;
    const text = inlineText(block.children);
    const base = slugify(text);
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    tocItems.push({ id: count === 0 ? base : `${base}-${count + 1}`, text, depth: block.depth === 3 ? 3 : 2 });
  }

  const navGroups = DOC_GROUPS.map((g) => ({ id: g.id, title: g.title, entries: entriesFor(g) }));
  const proofChip =
    mode === "TESTNET" ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet.";
  const pager = (
    <div className="doc-pagination" aria-label="Documentation pagination" role="navigation">
      {loaded.prev ? (
        <Link href={loaded.prev.href}>
          <small>&larr; Previous:</small>
          <b>{loaded.prev.title}</b>
        </Link>
      ) : (
        <div />
      )}
      {loaded.next ? (
        <Link href={loaded.next.href}>
          <small>Next:</small>
          <b>{loaded.next.title}</b>
        </Link>
      ) : null}
    </div>
  );

  return (
    <div className="docs-layout">
      <aside className="docs-nav" id="docs-nav" aria-label="Documentation sidebar">
        <div className="between">
          <span className="pill brand"><i className="dot" aria-hidden="true" />API {API_VERSION}</span>
          <span className="pill info"><i className="dot" aria-hidden="true" />{mode}</span>
        </div>
        <DocsNav groups={navGroups} currentId={loaded.spec.id} label="Documentation navigation" />
      </aside>

      <div className="docs-main">
        <div className="between">
          <nav aria-label="Breadcrumb">
            <ol className="breadcrumb" style={{ listStyle: "none", padding: 0 }}>
              <li><Link href="/docs">Documentation</Link></li>
              {!isRoot ? (
                <>
                  <li aria-hidden="true">/</li>
                  <li>{group?.title ?? loaded.spec.section}</li>
                  <li aria-hidden="true">/</li>
                  <li aria-current="page">{loaded.spec.title}</li>
                </>
              ) : null}
            </ol>
          </nav>
          <DocsMenuToggle />
        </div>

        <DocsSearchClient entries={searchIndex} />

        <div className="eyebrow">{group?.title ?? loaded.spec.section}</div>
          <h1>{loaded.spec.title}</h1>
          <p className="lead">{loaded.spec.description}</p>
          <div className="flex wraprow" style={{ marginBottom: 24 }}>
            <span className="pill brand"><i className="dot" aria-hidden="true" />Repository documentation</span>
            <span className={mode === "TESTNET" ? "pill success" : "pill info"}>
              <i className="dot" aria-hidden="true" />
              {proofChip}
            </span>
            <a
              className="small textlink"
              target="_blank"
              rel="noopener noreferrer"
              href={`https://github.com/Zerovant-Labs/orbitra/blob/main/${loaded.spec.sourceFile}`}
            >
              View source <Icon name="external" size={13} />
            </a>
          </div>
          {isRoot ? (
            <div className="hero-buttons flex wraprow" style={{ marginBottom: 24 }}>
              <Link href="/docs/getting-started/quickstart" className="btn primary">
                Start building
              </Link>
              <Link href="/developers" className="btn">
                Developer overview
              </Link>
            </div>
          ) : null}

        {isRoot ? (
          <div className="docs-index-grid" aria-label="Documentation categories">
            {navGroups.map((g) => (
              <section key={g.id} className="card">
                <h3>{g.title}</h3>
                <p className="small">{DOC_GROUPS.find((x) => x.id === g.id)?.blurb}</p>
                {g.entries.map((item) => (
                  <Link key={item.id} href={item.href}>
                    {item.title} <Icon name="arrow" size={12} />
                  </Link>
                ))}
              </section>
            ))}
          </div>
        ) : null}

        <article className="article" aria-label={loaded.spec.title}>
          <Docs
            doc={loaded}
            renderCodeBlock={(code, language, key) => (
              <DocsCodePanel key={key} code={code} language={language}>
                {highlight(code, language)}
              </DocsCodePanel>
            )}
          />
        </article>

        <p className="small" style={{ marginTop: 20 }}>
          {loaded.loadedFromDisk ? `Source: ${loaded.spec.sourceFile}` : `Planning fallback (${loaded.spec.sourceFile})`}
        </p>

        {pager}
      </div>

      <aside className="docs-toc" aria-label="Page contents">
        <div className="uppercase muted">On this page</div>
        {tocItems.length > 0 ? <DocsToc items={tocItems} label="On this page" /> : null}
        <hr />
        <Link href="/app" className="textlink">
          Open workspace <Icon name="arrow" />
        </Link>
      </aside>
    </div>
  );
}
