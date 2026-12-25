#!/usr/bin/env node
// Binds build, code, schema, contract, config, manifest and proof digests (REL-16, RISK-10, EVD-01).
// Local, offline, read-only except `generate`. Independent finality fetch is a separate integration step.
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const MATRIX_VERSION = 1;
const SKIP_DIRS = new Set(["node_modules", "target", ".next", "dist", ".git", "out", "cache", "broadcast"]);
const SKIP_FILES = new Set(["next-env.d.ts"]);
const isSkippedFile = (name) => SKIP_FILES.has(name) || name.endsWith(".tsbuildinfo");

// action: what the caller must do on mismatch. REL = stop release before any live action; RISK = quarantine signing.
// scope: "current" must match the tree; "historical" records past evidence and may only be re-bound by regenerate.
export const LAYOUT = [
  { id: "build", action: "RELEASE_STOP", scope: "current", reason: "BUILD_DIGEST_MISMATCH", paths: ["Cargo.toml", "package.json", "pnpm-workspace.yaml", "rust-toolchain.toml", "rust-toolchain"] },
  { id: "code", action: "RELEASE_STOP", scope: "current", reason: "CODE_DIGEST_MISMATCH", paths: ["crates", "apps", "packages", "scripts"] },
  { id: "schema", action: "RELEASE_STOP", scope: "current", reason: "SCHEMA_DIGEST_MISMATCH", paths: ["migrations", "spec"] },
  { id: "contract", action: "RELEASE_STOP", scope: "current", reason: "CONTRACT_DIGEST_MISMATCH", paths: ["contracts"] },
  { id: "manifest", action: "RELEASE_STOP", scope: "current", reason: "MANIFEST_DIGEST_MISMATCH", paths: ["config"] },
  { id: "proof", action: "RELEASE_STOP", scope: "historical", reason: "PROOF_DIGEST_MISMATCH", paths: ["evidence/lead"], topLevelOnly: true },
  { id: "dependencies", action: "QUARANTINE_SIGNING", scope: "current", reason: "DEPENDENCY_DIGEST_MISMATCH", paths: ["Cargo.lock", "pnpm-lock.yaml"] },
  { id: "executable", action: "QUARANTINE_SIGNING", scope: "current", reason: "EXECUTABLE_DIGEST_MISMATCH", wasm: true },
];

const sha = (b) => crypto.createHash("sha256").update(b).digest("hex");

function walk(root, rel, topLevelOnly, out) {
  const abs = path.join(root, rel);
  let st;
  try { st = fs.lstatSync(abs); } catch { return; }
  if (st.isSymbolicLink()) return;
  if (st.isFile()) { out.push(rel.split(path.sep).join("/")); return; }
  if (!st.isDirectory()) return;
  for (const name of fs.readdirSync(abs).sort()) {
    if (SKIP_DIRS.has(name) || isSkippedFile(name)) continue;
    const child = path.join(rel, name);
    if (topLevelOnly && fs.lstatSync(path.join(root, child)).isDirectory()) continue;
    walk(root, child, topLevelOnly, out);
  }
}

// Untracked files that the repo's own .gitignore excludes (test snapshots, caches, a Next-written agent file) are not part
// of a candidate, and hashing them made a matrix fail on a clean clone. Env files stay bound: they change a build.
// Only committed .gitignore files count, never a user's global excludes. Outside git nothing is excluded.
function ignoredFiles(root, paths) {
  try {
    const out = execFileSync("git", ["-C", root, "ls-files", "-z", "--others", "--ignored", "--exclude-per-directory=.gitignore", "--", ...paths],
      { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], maxBuffer: 256 * 1024 * 1024 });
    return new Set(out.split("\0").filter((f) => f && !/(^|\/)\.env(\.|$)/.test(f)));
  } catch { return new Set(); }
}

function wasmFiles(root) {
  const out = [];
  for (const dir of ["artifacts/wasm", "target/wasm32v1-none/release", "target/wasm32-unknown-unknown/release"]) {
    const abs = path.join(root, dir);
    if (!fs.existsSync(abs)) continue;
    for (const n of fs.readdirSync(abs).sort()) if (n.endsWith(".wasm")) out.push(`${dir}/${n}`);
  }
  return out;
}

export function listFiles(root, comp) {
  if (comp.wasm) return wasmFiles(root);
  const out = [];
  for (const p of comp.paths) walk(root, p, !!comp.topLevelOnly, out);
  const ignored = ignoredFiles(root, comp.paths);
  return [...new Set(out)].filter((f) => !ignored.has(f)).sort();
}

function digestFiles(root, files) {
  const entries = files.map((f) => ({ path: f, sha256: sha(fs.readFileSync(path.join(root, f))) }));
  const digest = sha(entries.map((e) => `${e.path}\0${e.sha256}\n`).join(""));
  return { entries, digest };
}

const canon = (v) => (Array.isArray(v) ? `[${v.map(canon)}]` : v && typeof v === "object" ? `{${Object.keys(v).sort().map((k) => `${JSON.stringify(k)}:${canon(v[k])}`)}}` : JSON.stringify(v ?? null));

// RISK-10 network identity: mode, epoch, runtime endpoints and deployed contract set, never secrets.
function networkIdentity(root) {
  const p = path.join(root, "config/testnet.manifest.json");
  if (!fs.existsSync(p)) return null;
  const m = JSON.parse(fs.readFileSync(p, "utf8"));
  const pick = { mode: m.mode, epoch: m.epoch, routesEnabled: m.routesEnabled, runtime: m.runtime, contracts: m.contracts };
  return sha(canon(pick));
}

export function computeMatrix(root) {
  const components = {};
  for (const comp of LAYOUT) {
    const files = listFiles(root, comp);
    const { entries, digest } = digestFiles(root, files);
    components[comp.id] = {
      scope: comp.scope,
      action: comp.action,
      reason: comp.reason,
      present: files.length > 0,
      digest: files.length ? digest : null,
      files: entries,
    };
  }
  const network = networkIdentity(root);
  components.network = {
    scope: "current", action: "QUARANTINE_SIGNING", reason: "NETWORK_DIGEST_MISMATCH",
    present: network !== null, digest: network, files: [],
  };
  const bound = Object.keys(components).sort().map((k) => `${k}=${components[k].digest ?? "ABSENT"}`).join("\n");
  return { version: MATRIX_VERSION, components, matrixDigest: sha(bound) };
}

// Returns { ok, failures[], completion }. Failures are separate per component; no failure is downgraded to a warning.
export function verifyMatrix(root, recorded) {
  const failures = [];
  if (!recorded || recorded.version !== MATRIX_VERSION || typeof recorded.components !== "object") {
    return { ok: false, completion: false, failures: [{ component: "matrix", reason: "MATRIX_UNREADABLE", action: "RELEASE_STOP" }] };
  }
  const now = computeMatrix(root);
  for (const [id, cur] of Object.entries(now.components)) {
    const rec = recorded.components[id];
    if (!rec) { failures.push({ component: id, reason: "MISSING_RECORD", action: cur.action }); continue; }
    if (rec.present && !cur.present) { failures.push({ component: id, reason: "MISSING_EVIDENCE", action: cur.action, detail: "component no longer present" }); continue; }
    if (rec.digest !== cur.digest) {
      const recFiles = new Map((rec.files ?? []).map((f) => [f.path, f.sha256]));
      const curFiles = new Map(cur.files.map((f) => [f.path, f.sha256]));
      const changed = [...new Set([...recFiles.keys(), ...curFiles.keys()])].filter((k) => recFiles.get(k) !== curFiles.get(k)).sort();
      failures.push({ component: id, reason: cur.reason, action: cur.action, scope: cur.scope, changed });
    }
  }
  for (const id of Object.keys(recorded.components)) if (!(id in now.components)) failures.push({ component: id, reason: "UNKNOWN_COMPONENT", action: "RELEASE_STOP" });
  if (recorded.matrixDigest !== now.matrixDigest && failures.length === 0) failures.push({ component: "matrix", reason: "MATRIX_DIGEST_MISMATCH", action: "RELEASE_STOP" });
  return { ok: failures.length === 0, completion: failures.length === 0, failures };
}

const MATRIX_PATH = "evidence/proof-matrix.json";

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [cmd, rootArg] = process.argv.slice(2);
  const root = rootArg ? path.resolve(rootArg) : path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  if (cmd === "generate") {
    const m = computeMatrix(root);
    fs.writeFileSync(path.join(root, MATRIX_PATH), JSON.stringify(m, null, 2) + "\n");
    console.log(`proof matrix written: ${m.matrixDigest}`);
  } else if (cmd === "verify") {
    let rec = null;
    try { rec = JSON.parse(fs.readFileSync(path.join(root, MATRIX_PATH), "utf8")); } catch { /* reported below */ }
    const r = verifyMatrix(root, rec);
    if (!r.ok) {
      console.error("proof matrix verification FAILED (release stopped, completion withheld):");
      for (const f of r.failures) console.error(`  - ${f.component}: ${f.reason} -> ${f.action}${f.changed ? ` [${f.changed.slice(0, 5).join(", ")}${f.changed.length > 5 ? ", ..." : ""}]` : ""}`);
      process.exit(1);
    }
    console.log(`proof matrix verified: ${rec.matrixDigest}`);
  } else {
    console.error("usage: proof-matrix.mjs generate|verify [root]");
    process.exit(2);
  }
}
