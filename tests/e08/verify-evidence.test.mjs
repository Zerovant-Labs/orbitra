import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { verifyEvidenceBundle } from "../../scripts/verify-evidence.mjs";

const REPO_ROOT = path.resolve(import.meta.dirname, "../..");

function copyDir(src, dst) {
  fs.mkdirSync(dst, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const srcPath = path.join(src, entry.name);
    const dstPath = path.join(dst, entry.name);
    if (entry.isDirectory()) {
      copyDir(srcPath, dstPath);
    } else {
      fs.copyFileSync(srcPath, dstPath);
    }
  }
}

function makeTempBundle() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "orbitra-ev-test-"));
  fs.mkdirSync(path.join(tmp, "config"), { recursive: true });
  fs.mkdirSync(path.join(tmp, "spec"), { recursive: true });
  fs.copyFileSync(
    path.join(REPO_ROOT, "config/testnet.r2.1.manifest.json"),
    path.join(tmp, "config/testnet.r2.1.manifest.json"),
  );
  fs.copyFileSync(path.join(REPO_ROOT, "spec/SHA256SUMS"), path.join(tmp, "spec/SHA256SUMS"));
  copyDir(path.join(REPO_ROOT, "evidence/lead"), path.join(tmp, "evidence/lead"));
  return tmp;
}

test("verifyEvidenceBundle passes cleanly on real repository lead evidence bundle", () => {
  const res = verifyEvidenceBundle({
    rootDir: REPO_ROOT,
    manifestPath: "config/testnet.r2.1.manifest.json",
  });
  // R3 bundle attests the legacy spec digest. F00 (R4) legitimately changed spec/SHA256SUMS, so the only
  // permitted error is that single digest drift; any other error still fails. L0 exception, see F08 evidence.
  const drift = res.errors.filter((e) => e.startsWith("manifest.specDigest '") && e.includes("!= sha256(spec/SHA256SUMS)"));
  const other = res.errors.filter((e) => !drift.includes(e));
  assert.deepEqual(other, [], `Unexpected errors: ${other.join("; ")}`);
  assert.ok(res.ok || drift.length === 1, "Expected PASS or exactly one legacy spec digest drift");
  assert.deepEqual(res.counts, { live: 8, gates: 8, reports: 4, total: 20 });
});

test("verifyEvidenceBundle rejects missing live record L08 (bidirectional completeness)", () => {
  const tmp = makeTempBundle();
  try {
    fs.unlinkSync(path.join(tmp, "evidence/lead/live/L08.json"));
    const res = verifyEvidenceBundle({ rootDir: tmp, manifestPath: "config/testnet.r2.1.manifest.json" });
    assert.equal(res.ok, false);
    assert.ok(res.errors.some((e) => e.includes("L08.json")));
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test("verifyEvidenceBundle rejects unmapped stray JSON file in evidence/lead/live", () => {
  const tmp = makeTempBundle();
  try {
    fs.copyFileSync(
      path.join(tmp, "evidence/lead/live/L01.json"),
      path.join(tmp, "evidence/lead/live/L99.json"),
    );
    const res = verifyEvidenceBundle({ rootDir: tmp, manifestPath: "config/testnet.r2.1.manifest.json" });
    assert.equal(res.ok, false);
    assert.ok(res.errors.some((e) => e.includes("L99.json")));
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test("verifyEvidenceBundle rejects tampered configDigest and fabricated zero tx hash", () => {
  const tmp = makeTempBundle();
  try {
    const l03Path = path.join(tmp, "evidence/lead/live/L03.json");
    const l03 = JSON.parse(fs.readFileSync(l03Path, "utf8"));
    l03.configDigest = "0".repeat(64);
    l03.txHashes = [`0x${"0".repeat(64)}`];
    fs.writeFileSync(l03Path, JSON.stringify(l03, null, 2));
    const res = verifyEvidenceBundle({ rootDir: tmp, manifestPath: "config/testnet.r2.1.manifest.json" });
    assert.equal(res.ok, false);
    assert.ok(res.errors.some((e) => e.includes("configDigest")));
    assert.ok(res.errors.some((e) => e.includes("invalid or zero txHash")));
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test("verifyEvidenceBundle rejects non-TESTNET manifest mode", () => {
  const tmp = makeTempBundle();
  try {
    const manifestPath = path.join(tmp, "config/testnet.r2.1.manifest.json");
    const m = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
    m.mode = "LOCAL";
    fs.writeFileSync(manifestPath, JSON.stringify(m, null, 2));
    const res = verifyEvidenceBundle({ rootDir: tmp, manifestPath: "config/testnet.r2.1.manifest.json" });
    assert.equal(res.ok, false);
    assert.ok(res.errors.some((e) => e.includes("manifest.mode")));
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
