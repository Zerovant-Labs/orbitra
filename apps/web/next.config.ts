import path from "node:path";
import { fileURLToPath } from "node:url";
import type { NextConfig } from "next";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

const config: NextConfig = {
  allowedDevOrigins: ["127.0.0.1", "localhost", "0.0.0.0", "*.local", "192.168.*.*", "10.*.*.*"],
  distDir: process.env.NEXT_DIST_DIR || ".next",
  images: { unoptimized: true },
  outputFileTracingRoot: repoRoot,
};

export default config;
