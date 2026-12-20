import type { Metadata } from "next";
import type { ReactNode } from "react";
import { FOOTER_GROUPS, PUBLIC_NAV_ITEMS, getCanonicalOrigin, getOrbitraMode } from "../src/docs";
import { MotionLoader } from "../src/motion/motion-loader";
import { DOC_ENTRIES } from "../src/docs";
import { PublicShell } from "../src/ui/public-shell";
import { ThemeScript } from "../src/ui/theme-script";
import { parseUpstreamOrigin } from "../src/upstream";
import "./theme.css";
import "./orbitra-ui.css";
import { Preloader } from "../src/ui/preloader";

export const metadata: Metadata = {
  metadataBase: new URL(getCanonicalOrigin()),
  title: {
    default: "Orbitra",
    template: "%s",
  },
  description: "Set your spending limits once. Orbitra moves funds between Stellar and Ethereum Sepolia, then confirms what happened on the other side.",
  openGraph: {
    title: "Orbitra | One treasury. Multiple chains.",
    description: "One treasury. Multiple chains. Verify every outcome.",
    type: "website",
    siteName: "Orbitra",
    images: [
      {
        url: "/brand/orbitra-og.png",
        width: 1200,
        height: 630,
        alt: "Orbitra cross-chain treasury settlement lockup",
      },
    ],
  },
  twitter: {
    card: "summary_large_image",
    title: "Orbitra | One treasury. Multiple chains.",
    description: "One treasury. Multiple chains. Verify every outcome.",
    images: ["/brand/orbitra-og.png"],
  },
  robots: {
    index: true,
    follow: true,
  },
};

export default function RootLayout({ children }: { children: ReactNode }) {
  const mode = getOrbitraMode();
  const rawUpstream =
    process.env.ORBITRA_API_UPSTREAM?.trim() ||
    process.env.ORBITRA_API_URL?.trim();
  const apiConfigured = parseUpstreamOrigin(rawUpstream) !== null;

  return (
    <html
      lang="en"
      data-theme="ember"
      data-orbitra-mode={mode}
      data-orbitra-api={apiConfigured ? "configured" : "none"}
      suppressHydrationWarning
    >
      <head>
        <ThemeScript />
      </head>
      {/* browser extensions add attributes to <body> before React loads */}
      <body suppressHydrationWarning>
        <Preloader />
        <a href="#main-content" className="skip">
          Skip to content
        </a>
        <div id="root">
          <PublicShell mode={mode} navItems={PUBLIC_NAV_ITEMS} footerGroups={FOOTER_GROUPS} docLinks={DOC_ENTRIES.map((d) => ({ label: d.title, href: d.href }))}>
            {children}
          </PublicShell>
        </div>
        <MotionLoader />
      </body>
    </html>
  );
}
