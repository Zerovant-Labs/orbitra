import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "../..");
const webDir = path.join(repoRoot, "apps", "web");
const nextBin = path.join(webDir, "node_modules", "next", "dist", "bin", "next");
const buildIdFile = path.join(webDir, ".next", "BUILD_ID");
const pyScript = path.join(__dirname, "playwright-e2e.py");

function assertFileExists(filePath, message) {
  if (!fs.existsSync(filePath)) {
    throw new Error(`${message}: ${filePath}`);
  }
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      const port = typeof addr === "object" && addr ? addr.port : 0;
      server.close((err) => {
        if (err) reject(err);
        else resolve(port);
      });
    });
  });
}

function httpGetStatus(url) {
  return new Promise((resolve, reject) => {
    const req = http.get(url, { timeout: 2000 }, (res) => {
      res.resume();
      resolve(res.statusCode ?? 0);
    });
    req.on("error", reject);
    req.on("timeout", () => {
      req.destroy(new Error("timeout"));
    });
  });
}

async function waitForHealthy(url, proc, timeoutMs = 30000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (proc.exitCode !== null) {
      throw new Error(`Next.js server exited prematurely with code ${proc.exitCode}`);
    }
    try {
      const code = await httpGetStatus(url);
      if (code === 200) return;
    } catch {
      // Server still booting
    }
    await new Promise((r) => setTimeout(r, 300));
  }
  throw new Error(`Timed out waiting for ${url} after ${timeoutMs}ms`);
}

function findPython() {
  const candidates = [];
  if (process.env.ORBITRA_PYTHON) candidates.push(process.env.ORBITRA_PYTHON);
  if (process.platform === "win32") {
    candidates.push("C:\\Python314\\python.exe", "python");
  } else {
    candidates.push("python3", "python");
  }
  for (const bin of candidates) {
    if (path.isAbsolute(bin) && !fs.existsSync(bin)) continue;
    return bin;
  }
  return process.platform === "win32" ? "python" : "python3";
}

function killTree(child) {
  if (!child || child.exitCode !== null) return;
  try {
    if (process.platform === "win32" && child.pid) {
      spawn("taskkill", ["/PID", String(child.pid), "/T", "/F"], {
        stdio: "ignore",
        windowsHide: true,
      });
    } else {
      child.kill("SIGTERM");
    }
  } catch {
    // Best-effort cleanup
  }
}

async function main() {
  assertFileExists(nextBin, "Next.js CLI missing; run pnpm install first");
  assertFileExists(buildIdFile, "Production build missing; run pnpm --filter @orbitra/web build first");
  assertFileExists(pyScript, "Playwright runner script missing");

  const port = await getFreePort();
  const baseUrl = `http://127.0.0.1:${port}`;
  const pythonBin = findPython();

  const server = spawn(process.execPath, [nextBin, "start", "-H", "127.0.0.1", "-p", String(port)], {
    cwd: webDir,
    env: {
      ...process.env,
      NODE_ENV: "production",
      ORBITRA_MODE: "LOCAL",
      ORBITRA_API_UPSTREAM: "",
      ORBITRA_API_URL: "",
    },
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true,
  });

  const serverLogs = [];
  server.stdout.on("data", (chunk) => serverLogs.push(chunk.toString("utf8")));
  server.stderr.on("data", (chunk) => serverLogs.push(chunk.toString("utf8")));

  try {
    await waitForHealthy(`${baseUrl}/`, server, 30000);

    const exitCode = await new Promise((resolve, reject) => {
      const py = spawn(pythonBin, [pyScript, "--base-url", baseUrl], {
        cwd: repoRoot,
        env: { ...process.env, PYTHONUNBUFFERED: "1" },
        stdio: "inherit",
        windowsHide: true,
      });
      const timer = setTimeout(() => {
        killTree(py);
        reject(new Error("Playwright E2E runner exceeded 180s timeout"));
      }, 180000);
      py.on("error", (err) => {
        clearTimeout(timer);
        reject(err);
      });
      py.on("close", (code) => {
        clearTimeout(timer);
        resolve(code ?? 1);
      });
    });

    if (exitCode !== 0) {
      throw new Error(`Playwright E2E checks failed with exit code ${exitCode}`);
    }
  } catch (err) {
    if (serverLogs.length > 0) {
      console.error("--- Next.js server output ---");
      console.error(serverLogs.join(""));
    }
    throw err;
  } finally {
    killTree(server);
  }
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
});
