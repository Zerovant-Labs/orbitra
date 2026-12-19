import path from "node:path";
import { fileURLToPath } from "node:url";
import type { NextConfig } from "next";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

const cpus = Number(process.env.ORBITRA_NEXT_CPUS);

const config: NextConfig = {
  images: { unoptimized: true },
  outputFileTracingRoot: repoRoot,
  ...(Number.isInteger(cpus) && cpus >= 1 ? { experimental: { cpus } } : {}),
};

export default config;
