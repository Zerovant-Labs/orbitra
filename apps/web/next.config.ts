import type { NextConfig } from "next";

const config: NextConfig = {
  images: { unoptimized: true },
  outputFileTracingRoot: new URL("../..", import.meta.url).pathname,
};

export default config;
