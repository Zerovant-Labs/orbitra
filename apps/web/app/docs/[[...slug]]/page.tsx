import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { CodeBlockPanel, DocsSearchClient } from "../../../src/components/widgets";
import {
  API_VERSION,
  DOC_ENTRIES,
  DOC_SECTIONS,
  Docs,
  getCanonicalUrl,
  getDocsSearchIndex,
  getOrbitraMode,
  loadDocBySlug,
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

  return (
    <div className="orb-container">
      <div className="orb-grid">
        <div className="orb-rail-nav">
          <aside className="orb-docs-sidebar" aria-label="Documentation navigation">
            <div className="orb-stack-8">
              <span className="orb-chip orb-chip-accent">Mode: {mode}</span>
              <span className="orb-chip orb-chip-unknown">API {API_VERSION}</span>
            </div>
            {DOC_SECTIONS.map((section) => {
              const items = DOC_ENTRIES.filter((entry) => entry.section === section);
              return (
                <div key={section}>
                  <h2 className="orb-docs-section-title">{section}</h2>
                  <ul className="orb-docs-nav-list">
                    {items.map((item) => (
                      <li key={item.id}>
                        <Link
                          href={item.href}
                          className="orb-docs-nav-link"
                          aria-current={item.id === loaded.spec.id ? "page" : undefined}
                        >
                          {item.title}
                        </Link>
                      </li>
                    ))}
                  </ul>
                </div>
              );
            })}
          </aside>
        </div>

        <div className="orb-docs-main">
          <nav aria-label="Breadcrumb">
            <ol className="orb-breadcrumbs">
              <li><Link href="/docs">Docs</Link></li>
              {!isRoot ? (
                <>
                  <li aria-hidden="true">/</li>
                  <li><span>{loaded.spec.section}</span></li>
                  <li aria-hidden="true">/</li>
                  <li aria-current="page"><span>{loaded.spec.title}</span></li>
                </>
              ) : null}
            </ol>
          </nav>

          <header className="orb-hero-panel">
            <div className="orb-row-wrap">
              <span className="orb-chip orb-chip-accent">{loaded.spec.section}</span>
              <span className={mode === "TESTNET" ? "orb-chip orb-chip-success" : "orb-chip orb-chip-unknown"}>
                {mode === "TESTNET" ? "Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS" : "No published testnet proof yet."}
              </span>
              <span className="orb-chip orb-chip-warning">
                {loaded.loadedFromDisk ? `Source: ${loaded.spec.sourceFile}` : `Unavailable on disk (${loaded.spec.sourceFile})`}
              </span>
            </div>
            <h1>{loaded.spec.title}</h1>
            <p className="orb-lead">{loaded.spec.description}</p>
            {isRoot ? (
              <div className="orb-row-wrap">
                <Link href="/docs/getting-started/quickstart" className="orb-btn orb-btn-primary">
                  Start building
                </Link>
                <Link href="/developers" className="orb-btn orb-btn-secondary">
                  Developer overview
                </Link>
              </div>
            ) : null}
          </header>

          <DocsSearchClient entries={searchIndex} />

          {isRoot ? (
            <div className="orb-stack-24">
              <section className="orb-panel" aria-labelledby="docs-dir-quickstart">
                <h2 id="docs-dir-quickstart">Quickstart</h2>
                <p>Verify the workspace, review architecture, and prepare testnet configuration.</p>
                <div className="orb-row-wrap">
                  <Link href="/docs/getting-started/overview" className="orb-btn orb-btn-secondary">Overview</Link>
                  <Link href="/docs/getting-started/quickstart" className="orb-btn orb-btn-secondary">Quickstart</Link>
                  <Link href="/docs/getting-started/testnet-setup" className="orb-btn orb-btn-secondary">Testnet setup</Link>
                </div>
              </section>

              <section className="orb-panel" aria-labelledby="docs-dir-concepts">
                <h2 id="docs-dir-concepts">Concepts</h2>
                <p>Understand treasury isolation, immutable policies, bounded agents, lifecycle state machines, and recovery.</p>
                <div className="orb-row-wrap">
                  <Link href="/docs/concepts/treasury" className="orb-btn orb-btn-secondary">Treasury</Link>
                  <Link href="/docs/concepts/policies" className="orb-btn orb-btn-secondary">Policies</Link>
                  <Link href="/docs/concepts/agents-and-authorization" className="orb-btn orb-btn-secondary">Agents</Link>
                  <Link href="/docs/concepts/intent-lifecycle" className="orb-btn orb-btn-secondary">Lifecycle</Link>
                  <Link href="/docs/concepts/settlement-and-recovery" className="orb-btn orb-btn-secondary">Settlement &amp; Recovery</Link>
                </div>
              </section>

              <section className="orb-panel" aria-labelledby="docs-dir-integrations">
                <h2 id="docs-dir-integrations">Integrations</h2>
                <p>Inspect directed route specifications for Circle CCTP V2, LayerZero OFT V2, Axelar ITS, and wallet signing.</p>
                <div className="orb-row-wrap">
                  <Link href="/docs/integrations/overview" className="orb-btn orb-btn-secondary">Routes overview</Link>
                  <Link href="/docs/integrations/cctp" className="orb-btn orb-btn-secondary">Circle CCTP V2</Link>
                  <Link href="/docs/integrations/layerzero" className="orb-btn orb-btn-secondary">LayerZero OFT V2</Link>
                  <Link href="/docs/integrations/axelar" className="orb-btn orb-btn-secondary">Axelar ITS</Link>
                  <Link href="/docs/integrations/wallets" className="orb-btn orb-btn-secondary">Wallets</Link>
                </div>
              </section>

              <section className="orb-panel" aria-labelledby="docs-dir-operators">
                <h2 id="docs-dir-operators">Operators</h2>
                <p>Run local slot checks, verify manifest checksums, and handle discrepancy holds.</p>
                <div className="orb-row-wrap">
                  <Link href="/docs/operators/local-development" className="orb-btn orb-btn-secondary">Local development</Link>
                  <Link href="/docs/operators/deployment" className="orb-btn orb-btn-secondary">Deployment</Link>
                  <Link href="/docs/operators/monitoring-and-recovery" className="orb-btn orb-btn-secondary">Monitoring &amp; Recovery</Link>
                  <Link href="/docs/reference/release-evidence" className="orb-btn orb-btn-secondary">Release evidence</Link>
                </div>
              </section>
            </div>
          ) : null}

          <article className="orb-panel" aria-label={loaded.spec.title}>
            <Docs
              doc={loaded}
              renderCodeBlock={(code, language, key) => (
                <CodeBlockPanel key={key} code={code} language={language} />
              )}
            />
          </article>

          <nav className="orb-pager" aria-label="Documentation pagination">
            <div>
              {loaded.prev ? (
                <Link href={loaded.prev.href} className="orb-btn orb-btn-secondary">
                  Previous: {loaded.prev.title}
                </Link>
              ) : null}
            </div>
            <div>
              {loaded.next ? (
                <Link href={loaded.next.href} className="orb-btn orb-btn-secondary">
                  Next: {loaded.next.title}
                </Link>
              ) : null}
            </div>
          </nav>
        </div>
      </div>
    </div>
  );
}
