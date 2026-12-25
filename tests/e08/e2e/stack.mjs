// Local stack for the browser run: scratch Postgres 17, the real orbitra-api binary, the production web build
// and a TLS front. Everything binds to 127.0.0.1 and every provider URL points at a closed loopback port.
import fs from "node:fs";
import http from "node:http";
import https from "node:https";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { randomBytes } from "node:crypto";
import { execFileSync, spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

export const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
export const webDir = path.join(repoRoot, "apps", "web");
// The API only accepts a public-looking https origin in TESTNET mode; Chromium maps this name to the local front.
export const HOST = "orbitra-e2e.test";
export const ORIGIN = `https://${HOST}`;

// The browser Soroban RPC points at a closed loopback port, which the page policy blocks before any request.
const BUILD_ENV = {
  ORBITRA_MODE: "TESTNET",
  NEXT_PUBLIC_ORBITRA_MODE: "TESTNET",
  NEXT_PUBLIC_ORBITRA_SOROBAN_RPC_URL: "http://127.0.0.1:9",
};

export function freePort() {
  return new Promise((resolve, reject) => {
    const s = net.createServer();
    s.on("error", reject);
    s.listen(0, "127.0.0.1", () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
  });
}

function portIsFree(port) {
  return new Promise((resolve) => {
    const s = net.createServer();
    s.on("error", () => resolve(false));
    s.listen(port, "127.0.0.1", () => s.close(() => resolve(true)));
  });
}

function pgBin() {
  for (const dir of [
    process.env.ORBITRA_PG_BIN,
    "/opt/homebrew/opt/postgresql@17/bin",
    "/usr/local/opt/postgresql@17/bin",
    "/usr/lib/postgresql/17/bin",
  ]) {
    if (dir && fs.existsSync(path.join(dir, "initdb"))) return dir;
  }
  throw new Error("PostgreSQL 17 not found; set ORBITRA_PG_BIN");
}

async function waitFor(url, child, name, timeoutMs = 40_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) throw new Error(`${name} exited with code ${child.exitCode}`);
    const ok = await fetch(url).then((r) => r.status === 200, () => false);
    if (ok) return;
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error(`${name} not ready at ${url}`);
}

function stopChild(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return Promise.resolve();
  return new Promise((resolve) => {
    const force = setTimeout(() => child.kill("SIGKILL"), 5_000);
    child.once("exit", () => {
      clearTimeout(force);
      resolve();
    });
    child.kill("SIGTERM");
  });
}

export function buildAll() {
  const run = (cmd, args, env) =>
    execFileSync(cmd, args, { cwd: repoRoot, stdio: ["ignore", "ignore", "inherit"], env: { ...process.env, ...env } });
  run("cargo", ["build", "--quiet", "--offline", "--locked", "-p", "orbitra-api"], {
    CARGO_PROFILE_DEV_DEBUG: "0",
    CARGO_INCREMENTAL: "0",
  });
  run("pnpm", ["--filter", "@orbitra/web", "build"], BUILD_ENV);
}

export async function startStack() {
  const work = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "orbitra-i02-e2e.")));
  const cleanups = [];
  const logs = { api: "", web: "" };
  let stopping;
  // Shared by the normal exit and the signal handler, so neither can leave before cleanup is finished.
  const stop = () => (stopping ??= (async () => {
    for (const fn of cleanups.reverse()) await Promise.resolve().then(fn).catch((e) => console.error(String(e)));
    fs.rmSync(work, { recursive: true, force: true });
  })());

  try {
    // Postgres
    const bin = pgBin();
    const pgPort = await freePort();
    const data = path.join(work, "pg");
    execFileSync(path.join(bin, "initdb"), ["-U", "postgres", "-A", "trust", "--encoding=UTF8", "--locale=C", "-D", data], { stdio: "ignore" });
    fs.appendFileSync(
      path.join(data, "postgresql.conf"),
      `\nlisten_addresses = '127.0.0.1'\nunix_socket_directories = ''\nport = ${pgPort}\n`,
    );
    execFileSync(path.join(bin, "pg_ctl"), ["-D", data, "-l", path.join(work, "pg.log"), "-w", "start"], { stdio: "ignore" });
    cleanups.push(() => execFileSync(path.join(bin, "pg_ctl"), ["-D", data, "-m", "fast", "-w", "stop"], { stdio: "ignore" }));
    const sql = (text, db = "orbitra_e2e") =>
      execFileSync(path.join(bin, "psql"), ["-XAtq", "-h", "127.0.0.1", "-p", String(pgPort), "-U", "postgres", "-d", db, "-v", "ON_ERROR_STOP=1"], {
        env: { ...process.env, PGOPTIONS: "--client-min-messages=warning" },
        input: text,
        encoding: "utf8",
      }).trim();
    sql("CREATE DATABASE orbitra_e2e;", "postgres");
    const migrations = path.join(repoRoot, "migrations");
    for (const f of fs.readdirSync(migrations).filter((n) => n.endsWith(".sql")).sort()) {
      sql(fs.readFileSync(path.join(migrations, f), "utf8"));
    }

    // API
    const dead = `http://127.0.0.1:${await freePort()}`;
    const manifest = path.join(work, "manifest.json");
    fs.writeFileSync(
      manifest,
      JSON.stringify({
        mode: "TESTNET",
        revision: "R2.1",
        epoch: `0x${"e2".repeat(32)}`,
        specDigest: "02".repeat(32),
        routesEnabled: ["cctp-stellar-sepolia-usdc-v1"],
        runtime: { irisBaseUrl: dead, lzScanBaseUrl: dead, axelarscanBaseUrl: dead },
      }),
    );
    let slot = 8;
    while (slot >= 0 && !(await portIsFree(8080 + slot))) slot -= 1;
    if (slot < 0) throw new Error("no free API port in 8080..8088");
    const apiUrl = `http://127.0.0.1:${8080 + slot}`;
    const apiEnv = {
      PATH: process.env.PATH,
      ORBITRA_MODE: "TESTNET",
      ORBITRA_SLOT: String(slot),
      ORBITRA_ORIGIN: ORIGIN,
      ORBITRA_MANIFEST: manifest,
      ORBITRA_AUTH_SIGNING_KEY: randomBytes(32).toString("hex"),
      // As in compose.yaml: the owner logs in and tenant transactions drop to orbitra_runtime.
      DATABASE_URL: `postgres://postgres@127.0.0.1:${pgPort}/orbitra_e2e`,
      ORBITRA_SOROBAN_RPC_URL: dead,
      ORBITRA_SEPOLIA_RPC_URL: dead,
      ORBITRA_IRIS_URL: dead,
      ORBITRA_LZ_SCAN_URL: dead,
      ORBITRA_AXELARSCAN_URL: dead,
      ORBITRA_LIVE_CAPABILITY_PROBE: "0",
      ORBITRA_VAULT_EVM: `0x${"11".repeat(20)}`,
      ORBITRA_REFERENCE_DEPOSIT_EVM: `0x${"22".repeat(20)}`,
    };
    let api = null;
    const startApi = async () => {
      api = spawn(path.resolve(repoRoot, process.env.CARGO_TARGET_DIR ?? "target", "debug", "orbitra-api"), { cwd: work, env: apiEnv, stdio: ["ignore", "pipe", "pipe"] });
      for (const s of [api.stdout, api.stderr]) s.on("data", (c) => (logs.api += c));
      // Liveness, not /readyz: no indexer runs here, so readiness stays 503 for the seeded organization.
      await waitFor(`${apiUrl}/healthz`, api, "orbitra-api");
    };
    const stopApi = () => stopChild(api);
    cleanups.push(stopApi);

    // Web
    const webPort = await freePort();
    const web = spawn(
      process.execPath,
      [path.join(webDir, "node_modules/next/dist/bin/next"), "start", "-H", "127.0.0.1", "-p", String(webPort)],
      {
        cwd: webDir,
        env: { ...process.env, ...BUILD_ENV, NODE_ENV: "production", ORBITRA_ORIGIN: ORIGIN, ORBITRA_API_UPSTREAM: apiUrl },
        stdio: ["ignore", "pipe", "pipe"],
      },
    );
    for (const s of [web.stdout, web.stderr]) s.on("data", (c) => (logs.web += c));
    cleanups.push(() => stopChild(web));
    await waitFor(`http://127.0.0.1:${webPort}/about`, web, "next start");

    // TLS front, needed for the Secure __Host- session cookie and the https origin check.
    const key = path.join(work, "key.pem");
    const cert = path.join(work, "cert.pem");
    execFileSync(
      "openssl",
      ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", cert, "-days", "2", "-subj", `/CN=${HOST}`],
      { stdio: "ignore" },
    );
    const front = https.createServer({ key: fs.readFileSync(key), cert: fs.readFileSync(cert) }, (req, res) => {
      const up = http.request(
        { host: "127.0.0.1", port: webPort, method: req.method, path: req.url, headers: { ...req.headers, "x-forwarded-proto": "https" } },
        (r) => {
          res.writeHead(r.statusCode, r.headers);
          r.pipe(res);
        },
      );
      up.on("error", () => res.writableEnded || res.writeHead(502).end());
      res.on("close", () => up.destroy());
      req.pipe(up);
    });
    const tlsPort = await freePort();
    await new Promise((resolve) => front.listen(tlsPort, "127.0.0.1", resolve));
    cleanups.push(() => new Promise((resolve) => {
      front.close(resolve);
      front.closeAllConnections();
    }));

    return { sql, startApi, stopApi, stop, tlsPort, logs, versions: { postgres: sql("SHOW server_version;") } };
  } catch (err) {
    await stop();
    throw err;
  }
}
