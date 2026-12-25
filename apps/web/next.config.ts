import path from "node:path";
import { fileURLToPath } from "node:url";
import type { NextConfig } from "next";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

const cpus = Number(process.env.ORBITRA_NEXT_CPUS);

const PRIVATE_HEADERS = [
  { key: "Cache-Control", value: "private, no-store, max-age=0" },
  { key: "Pragma", value: "no-cache" },
  { key: "X-Robots-Tag", value: "noindex, nofollow" },
];

const DEV_EVAL = process.env.NODE_ENV === "development" ? " 'unsafe-eval'" : "";
const WC_CONNECT =
  " wss://relay.walletconnect.org wss://relay.walletconnect.com https://rpc.walletconnect.org https://pulse.walletconnect.org https://api.web3modal.org https://verify.walletconnect.org https://verify.walletconnect.com https://secure.walletconnect.org";
const WALLET_IMG =
  " https://stellar.creit.tech https://scopuly.com https://api.web3modal.org https://explorer-api.walletconnect.com https://registry.walletconnect.com https://cdn.walletconnect.com";
// An operator's own RPC must be https to be allowed; a plain-http value stays blocked by the policy.
const RPC_OVERRIDES = [process.env.NEXT_PUBLIC_ORBITRA_SOROBAN_RPC_URL, process.env.NEXT_PUBLIC_ORBITRA_SEPOLIA_RPC_URL]
  .map((url) => (url?.startsWith("https://") ? ` ${new URL(url).origin}` : ""))
  .join("");
const RPC_CONNECT =
  RPC_OVERRIDES +
  " https://soroban-testnet.stellar.org https://horizon-testnet.stellar.org https://friendbot.stellar.org https://ethereum-sepolia-rpc.publicnode.com https://rpc.sepolia.org https://sepolia.drpc.org https://iris-api-sandbox.circle.com";

const SECURITY_HEADERS = [
  { key: "X-Frame-Options", value: "DENY" },
  { key: "X-Content-Type-Options", value: "nosniff" },
  { key: "Referrer-Policy", value: "no-referrer" },
  { key: "Cross-Origin-Opener-Policy", value: "same-origin-allow-popups" },
  {
    key: "Content-Security-Policy",
    value: [
      "default-src 'self'",
      `script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'${DEV_EVAL}`,
      "worker-src 'self' blob:",
      "style-src 'self' 'unsafe-inline'",
      `img-src 'self' data: blob:${WALLET_IMG}`,
      "font-src 'self' data: https://fonts.reown.com",
      `connect-src 'self'${RPC_CONNECT}${WC_CONNECT}`,
      "frame-src 'self' https://verify.walletconnect.org https://verify.walletconnect.com https://secure.walletconnect.org",
      "object-src 'none'",
      "frame-ancestors 'none'",
      "base-uri 'self'",
      "form-action 'self'",
    ].join("; "),
  },
];

const config: NextConfig = {
  poweredByHeader: false,
  images: { unoptimized: true },
  outputFileTracingRoot: repoRoot,
  ...(Number.isInteger(cpus) && cpus >= 1 ? { experimental: { cpus } } : {}),
  turbopack: {},
  webpack: (webpackConfig, { isServer }) => {
    if (!isServer) {
      webpackConfig.resolve.fallback = {
        ...webpackConfig.resolve.fallback,
        fs: false,
        path: false,
        os: false,
        crypto: false,
        stream: false,
        readline: false,
      };
    }
    return webpackConfig;
  },
  async headers() {
    return [
      { source: "/:path*", headers: SECURITY_HEADERS },
      { source: "/app", headers: PRIVATE_HEADERS },
      { source: "/app/:path*", headers: PRIVATE_HEADERS },
      { source: "/api/:path*", headers: PRIVATE_HEADERS },
    ];
  },
};

export default config;
