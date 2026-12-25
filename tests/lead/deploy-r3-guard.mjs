// deploy-r3-treasury.sh must refuse anything but testnet, and a reused predicted treasury, before any write.
import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const TMP = fs.mkdtempSync(path.join(os.tmpdir(), "r3-guard-"));
const LOG = path.join(TMP, "stellar.log");
const REUSED = "CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT";
fs.writeFileSync(path.join(TMP, "stellar"), `#!/bin/sh\necho "$@" >> "${LOG}"\necho ${REUSED}\n`, { mode: 0o755 });

const BASE = [
  "scripts/testnet/deploy-r3-treasury.sh", "--treasury-id", "T1", "--source-account", "nobody",
  "--admins-json", '["G"]', "--operators-json", '["G"]', "--epoch", "22".repeat(32),
  "--allow-empty-rails", "--manifest-out", path.join(TMP, "out.json"),
];

function run(args, env = {}) {
  fs.rmSync(LOG, { force: true });
  // Only PATH and HOME: an operator shell must not leak network settings into the check.
  const r = spawnSync("bash", [...BASE, ...args], {
    cwd: ROOT, encoding: "utf8",
    env: { PATH: `${TMP}:${process.env.PATH}`, HOME: process.env.HOME, ...env },
  });
  return { status: r.status, err: r.stderr, calls: fs.existsSync(LOG) ? fs.readFileSync(LOG, "utf8") : "" };
}

test("testnet dry run passes and calls nothing", () => {
  const r = run([]);
  assert.equal(r.status, 0, r.err);
  assert.equal(r.calls, "");
});

test("a non-testnet passphrase is refused in dry run and execute", () => {
  const mainnet = "Public Global Stellar Network ; September 2015";
  for (const r of [
    run(["--network-passphrase", mainnet]),
    run(["--execute"], { STELLAR_NETWORK_PASSPHRASE: mainnet }),
  ]) {
    assert.notEqual(r.status, 0);
    assert.match(r.err, /network passphrase is not/);
    assert.equal(r.calls, "");
  }
});

test("an RPC host outside the testnet allowlist is refused", () => {
  for (const url of [
    "https://mainnet.sorobanrpc.com",
    "https://soroban-testnet.stellar.org.example.com",
    "https://soroban-testnet.stellar.org@example.com",
    "http://soroban-testnet.stellar.org",
  ]) {
    const r = run(["--execute", "--rpc-url", url]);
    assert.notEqual(r.status, 0, url);
    assert.match(r.err, /testnet allowlist/, url);
    assert.equal(r.calls, "", url);
  }
});

test("a reused predicted treasury stops before any upload or deploy", () => {
  const r = run(["--execute"]);
  assert.notEqual(r.status, 0);
  assert.match(r.err, /Isolation violation: predicted TreasuryPolicy/);
  assert.match(r.calls, /^contract id wasm --salt [0-9a-f]{64} --source-account nobody --rpc-url \S+ --network-passphrase /);
  assert.doesNotMatch(r.calls, /contract (upload|deploy)/);
});
