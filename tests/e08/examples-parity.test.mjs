import assert from "node:assert/strict";
import { execFile as execFileCb } from "node:child_process";
import http from "node:http";
import path from "node:path";
import test from "node:test";
import { promisify } from "node:util";

const execFile = promisify(execFileCb);
const REPO_ROOT = path.resolve(import.meta.dirname, "../..");
const QUICKSTART_TS = path.join(REPO_ROOT, "examples/typescript/quickstart.ts");

async function runTsExample(args, extraEnv = {}) {
  const { stdout } = await execFile(
    process.execPath,
    ["--experimental-strip-types", QUICKSTART_TS, ...args],
    {
      cwd: REPO_ROOT,
      env: { ...process.env, ...extraEnv },
      encoding: "utf8",
    },
  );
  return JSON.parse(stdout.trim());
}

test("TypeScript example supports offline health, routes, quickstart, and inspect subcommands", async () => {
  const health = await runTsExample(["health"]);
  assert.equal(health.command, "health");
  assert.equal(health.live, false);
  assert.equal(health.mode, "LOCAL");

  const routes = await runTsExample(["routes"]);
  assert.equal(routes.command, "routes");
  assert.equal(routes.count, 1);
  assert.equal(routes.routes[0].route, "cctp-stellar-sepolia-usdc-v1");

  const quick = await runTsExample([]);
  assert.equal(quick.mode, "LOCAL");
  assert.equal(quick.status, "COMPLETED");

  assert.equal(quick.verified, true);

  const proposed = await runTsExample(["proposal"]);
  assert.equal(proposed.verified, true);
  assert.equal(proposed.gross, "10000000");

  // A receipt paid to someone else is a typed failure, not a success.
  await assert.rejects(
    runTsExample([], { ORBITRA_BENEFICIARY: `0x${"34".repeat(20)}` }),
    (err) => err.code === 1 && JSON.parse(err.stderr.split("\n").find((l) => l.startsWith("{"))).code === "STATE_CONFLICT",
  );

  const inspect = await runTsExample(["inspect"]);
  assert.equal(inspect.command, "inspect");
  assert.equal(inspect.status, "COMPLETED");
});

test("TypeScript example talks live HTTP when ORBITRA_API_URL is set", async () => {
  const server = http.createServer((req, res) => {
    res.setHeader("content-type", "application/json");
    if (req.url === "/readyz") {
      res.end(JSON.stringify({ status: "OK", checkedAt: "2026-12-18T12:00:00Z" }));
      return;
    }
    if (req.url === "/api/v1/capabilities") {
      res.end(
        JSON.stringify({
          mode: "TESTNET",
          version: "1.0.0",
          spec: `0x${"11".repeat(32)}`,
          webhooks: false,
        }),
      );
      return;
    }
    if (req.url?.startsWith("/api/v1/routes")) {
      res.end(
        JSON.stringify({
          items: [
            {
              route: "cctp-stellar-sepolia-usdc-v1",
              source: "stellar:testnet",
              destination: "eip155:11155111",
              asset: "stellar:testnet/credit_alphanum4/USDC:GA111111111111111111111111111111111111111111111111111111",
              destinationAsset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238",
              actions: ["REFERENCE_DEPOSIT"],
              evidence: "DOC_VERIFIED",
              available: true,
              reason: "Live loopback enabled",
              checkedAt: "2026-12-18T12:00:00Z",
            },
          ],
          next: "END",
        }),
      );
      return;
    }
    res.statusCode = 404;
    res.end("{}");
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  try {
    const { port } = server.address();
    const baseUrl = `http://127.0.0.1:${port}`;
    const health = await runTsExample(["health"], { ORBITRA_API_URL: baseUrl });
    assert.equal(health.live, true);
    assert.equal(health.mode, "TESTNET");

    const routes = await runTsExample(["routes"], { ORBITRA_API_URL: baseUrl });
    assert.equal(routes.live, true);
    assert.equal(routes.count, 1);

    const quick = await runTsExample(["quickstart"], { ORBITRA_API_URL: baseUrl });
    assert.equal(quick.live, true);
    assert.equal(quick.readOnly, true);
    assert.equal(quick.routesCount, 1);

    // Without a linked beneficiary a live run stays read-only: the API would refuse the sample address.
    const noBeneficiary = await runTsExample(["quickstart"], {
      ORBITRA_API_URL: baseUrl,
      ORBITRA_TREASURY_ID: "t",
      ORBITRA_ACCOUNT_ID: "a",
      ORBITRA_POLICY_ID: "p",
      ORBITRA_SESSION_COOKIE: "c",
      ORBITRA_BENEFICIARY: "",
    });
    assert.equal(noBeneficiary.readOnly, true);
  } finally {
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
  }
});
