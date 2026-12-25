import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { computeMatrix, verifyMatrix } from "../../scripts/proof-matrix.mjs";

const FILES = {
  "Cargo.toml": "[workspace]\n",
  "package.json": "{}\n",
  "Cargo.lock": "lock-a\n",
  "pnpm-lock.yaml": "lock-b\n",
  "crates/a/src/lib.rs": "pub fn a() {}\n",
  "migrations/0001.sql": "create table t(a int);\n",
  "spec/openapi.yaml": "openapi: 3\n",
  "contracts/c/src/lib.rs": "fn c() {}\n",
  "config/testnet.manifest.json": JSON.stringify({ mode: "TESTNET", epoch: "0x1", routesEnabled: ["r"], runtime: { sorobanRpcUrl: "u" }, contracts: {} }),
  "evidence/lead/G0.json": "{\"result\":\"PASSED\"}\n",
  "artifacts/wasm/c.wasm": "\0asm-fixture",
};

function fixture() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "orb-proof-"));
  for (const [p, c] of Object.entries(FILES)) {
    fs.mkdirSync(path.dirname(path.join(root, p)), { recursive: true });
    fs.writeFileSync(path.join(root, p), c);
  }
  return root;
}

// REL-16 / RISK-10: one substituted byte fails exactly its own component with the right action.
const CASES = [
  ["Cargo.toml", "build", "RELEASE_STOP"],
  ["crates/a/src/lib.rs", "code", "RELEASE_STOP"],
  ["migrations/0001.sql", "schema", "RELEASE_STOP"],
  ["contracts/c/src/lib.rs", "contract", "RELEASE_STOP"],
  ["evidence/lead/G0.json", "proof", "RELEASE_STOP"],
  ["Cargo.lock", "dependencies", "QUARANTINE_SIGNING"],
  ["artifacts/wasm/c.wasm", "executable", "QUARANTINE_SIGNING"],
];

test("unchanged tree verifies", () => {
  const root = fixture();
  const r = verifyMatrix(root, computeMatrix(root));
  assert.equal(r.ok, true);
  assert.equal(r.completion, true);
});

for (const [file, component, action] of CASES) {
  test(`one byte in ${file} fails only ${component}`, () => {
    const root = fixture();
    const rec = computeMatrix(root);
    fs.appendFileSync(path.join(root, file), "x");
    const r = verifyMatrix(root, rec);
    assert.equal(r.ok, false);
    assert.equal(r.completion, false);
    assert.deepEqual(r.failures.map((f) => f.component), [component]);
    assert.equal(r.failures[0].action, action);
    assert.deepEqual(r.failures[0].changed, [file]);
  });
}

test("manifest byte change fails manifest and network separately", () => {
  const root = fixture();
  const rec = computeMatrix(root);
  const p = path.join(root, "config/testnet.manifest.json");
  fs.writeFileSync(p, fs.readFileSync(p, "utf8").replace("0x1", "0x2"));
  const r = verifyMatrix(root, rec);
  assert.deepEqual(r.failures.map((f) => `${f.component}:${f.action}`).sort(), ["manifest:RELEASE_STOP", "network:QUARANTINE_SIGNING"]);
});

// EVD-01: missing evidence is its own result, never completion.
test("deleted proof file is flagged and withholds completion", () => {
  const root = fixture();
  const rec = computeMatrix(root);
  fs.rmSync(path.join(root, "evidence/lead/G0.json"));
  const r = verifyMatrix(root, rec);
  assert.equal(r.completion, false);
  assert.equal(r.failures[0].component, "proof");
  assert.equal(r.failures[0].reason, "MISSING_EVIDENCE");
});

test("unreadable or wrong-version matrix fails closed", () => {
  const root = fixture();
  assert.equal(verifyMatrix(root, null).failures[0].reason, "MATRIX_UNREADABLE");
  assert.equal(verifyMatrix(root, { version: 99, components: {} }).ok, false);
});

test("tampered recorded digest is detected", () => {
  const root = fixture();
  const rec = computeMatrix(root);
  rec.components.code.digest = "0".repeat(64);
  assert.equal(verifyMatrix(root, rec).failures[0].component, "code");
});

test("git-ignored generated files are not bound; tracked and env files still are", () => {
  const root = fixture();
  const write = (p, c) => { fs.mkdirSync(path.dirname(path.join(root, p)), { recursive: true }); fs.writeFileSync(path.join(root, p), c); };
  write(".gitignore", "test_snapshots/\n.env.*\n");
  write("contracts/c/test_snapshots/tracked.json", "{}\n");
  execFileSync("git", ["-C", root, "init", "-q"]);
  execFileSync("git", ["-C", root, "add", "-f", "contracts/c/test_snapshots/tracked.json"]);
  const rec = computeMatrix(root);
  write("contracts/c/test_snapshots/generated.json", "{}\n");
  assert.equal(verifyMatrix(root, rec).ok, true);
  write("contracts/c/test_snapshots/tracked.json", "{\"x\":1}\n");
  write("crates/a/.env.local", "A=1\n");
  assert.deepEqual(verifyMatrix(root, rec).failures.map((f) => f.component), ["code", "contract"]);
});
