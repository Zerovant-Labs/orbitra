#!/usr/bin/env node
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const DEFAULT_ROOT = path.resolve(__dirname, "..");

function toPosix(p) {
  return p.split(path.sep).join("/");
}

function readUtf8(filePath) {
  return fs.readFileSync(filePath, "utf8").replace(/\r\n/g, "\n");
}

function existsFile(filePath) {
  try {
    return fs.statSync(filePath).isFile();
  } catch {
    return false;
  }
}

function existsDir(dirPath) {
  try {
    return fs.statSync(dirPath).isDirectory();
  } catch {
    return false;
  }
}

function walkFiles(dirPath, filterFn = null, skipDirs = null) {
  const results = [];
  if (!existsDir(dirPath)) {
    return results;
  }
  const skipped =
    skipDirs ||
    new Set([".git", "node_modules", "target", ".next", ".orbitra", "dist", "out"]);

  function visit(current) {
    const entries = fs.readdirSync(current, { withFileTypes: true });
    entries.sort((a, b) => a.name.localeCompare(b.name));
    for (const entry of entries) {
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) {
        if (!skipped.has(entry.name)) {
          visit(full);
        }
      } else if (entry.isFile()) {
        if (!filterFn || filterFn(full)) {
          results.push(full);
        }
      }
    }
  }

  visit(dirPath);
  return results;
}

function stripTomlComment(line) {
  let inSingle = false;
  let inDouble = false;
  let escaped = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (escaped) {
      escaped = false;
      continue;
    }
    if (inDouble && ch === "\\") {
      escaped = true;
      continue;
    }
    if (!inDouble && ch === "'") {
      inSingle = !inSingle;
      continue;
    }
    if (!inSingle && ch === '"') {
      inDouble = !inDouble;
      continue;
    }
    if (!inSingle && !inDouble && ch === "#") {
      return line.slice(0, i);
    }
  }
  return line;
}

function parseWorkspaceMembers(cargoTomlContent) {
  const lines = cargoTomlContent.split("\n");
  let inWorkspace = false;
  let collectingMembers = false;
  const memberBuf = [];

  for (const rawLine of lines) {
    const line = stripTomlComment(rawLine).trim();
    if (!line) {
      continue;
    }
    const sectionMatch = line.match(/^\[([^\]]+)\]$/);
    if (sectionMatch) {
      inWorkspace = sectionMatch[1].trim() === "workspace";
      collectingMembers = false;
      continue;
    }
    if (!inWorkspace) {
      continue;
    }
    if (!collectingMembers) {
      const m = line.match(/^members\s*=\s*(.*)$/);
      if (m) {
        const rest = m[1];
        memberBuf.push(rest);
        if (!rest.includes("]")) {
          collectingMembers = true;
        }
      }
    } else {
      memberBuf.push(line);
      if (line.includes("]")) {
        collectingMembers = false;
      }
    }
  }

  const combined = memberBuf.join(" ");
  const members = [];
  const strRe = /"([^"]+)"|'([^']+)'/g;
  let match;
  while ((match = strRe.exec(combined)) !== null) {
    members.push(match[1] ?? match[2]);
  }
  return members;
}

function parseCargoPackageName(cargoTomlContent) {
  const lines = cargoTomlContent.split("\n");
  let inPackage = false;
  for (const rawLine of lines) {
    const line = stripTomlComment(rawLine).trim();
    if (!line) {
      continue;
    }
    const sectionMatch = line.match(/^\[([^\]]+)\]$/);
    if (sectionMatch) {
      inPackage = sectionMatch[1].trim() === "package";
      continue;
    }
    if (inPackage) {
      const nameMatch = line.match(/^name\s*=\s*(?:"([^"]+)"|'([^']+)')/);
      if (nameMatch) {
        return nameMatch[1] ?? nameMatch[2];
      }
    }
  }
  return null;
}

function parseRouteMatrixIds(yamlContent) {
  const routes = [];
  const lines = yamlContent.split("\n");
  let expectIndentedId = false;

  for (const rawLine of lines) {
    const withoutComment = rawLine.replace(/#.*$/, "");
    const trimmed = withoutComment.trim();
    if (!trimmed) {
      continue;
    }
    const inlineMatch = trimmed.match(/^-\s+(?:route_id|id)\s*:\s*(?:"([^"]+)"|'([^']+)'|([^\s]+))\s*$/);
    if (inlineMatch) {
      routes.push((inlineMatch[1] ?? inlineMatch[2] ?? inlineMatch[3]).trim());
      expectIndentedId = false;
      continue;
    }
    if (trimmed === "-") {
      expectIndentedId = true;
      continue;
    }
    if (expectIndentedId) {
      const idMatch = trimmed.match(/^(?:route_id|id)\s*:\s*(?:"([^"]+)"|'([^']+)'|([^\s]+))\s*$/);
      if (idMatch) {
        routes.push((idMatch[1] ?? idMatch[2] ?? idMatch[3]).trim());
        expectIndentedId = false;
        continue;
      }
    }
  }
  return routes;
}

function stripSqlComments(sql) {
  return sql.replace(/\/\*[\s\S]*?\*\//g, " ").replace(/--[^\n]*/g, " ");
}

function parseSqlMigrations(rootDir) {
  const migDir = path.join(rootDir, "migrations");
  const files = walkFiles(migDir, (f) => f.endsWith(".sql")).map((f) =>
    toPosix(path.relative(rootDir, f))
  );
  const tables = new Set();
  const rlsTables = new Set();
  const views = new Set();
  const duplicateTables = [];

  const createTableRe =
    /\bCREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?(?:[a-zA-Z_][a-zA-Z0-9_]*\.)?"?([a-zA-Z_][a-zA-Z0-9_]*)"?/gi;
  const forceRlsRe =
    /\bALTER\s+TABLE\s+(?:ONLY\s+)?(?:[a-zA-Z_][a-zA-Z0-9_]*\.)?"?([a-zA-Z_][a-zA-Z0-9_]*)"?[^;]*?\bFORCE\s+ROW\s+LEVEL\s+SECURITY\b/gi;
  const createViewRe =
    /\bCREATE\s+(?:OR\s+REPLACE\s+)?(?:MATERIALIZED\s+)?VIEW\s+(?:IF\s+NOT\s+EXISTS\s+)?(?:[a-zA-Z_][a-zA-Z0-9_]*\.)?"?([a-zA-Z_][a-zA-Z0-9_]*)"?/gi;

  for (const relFile of files) {
    const cleaned = stripSqlComments(readUtf8(path.join(rootDir, relFile)));
    let m;
    while ((m = createTableRe.exec(cleaned)) !== null) {
      const tbl = m[1].toLowerCase();
      if (tables.has(tbl)) {
        duplicateTables.push(`${relFile}:${tbl}`);
      }
      tables.add(tbl);
    }
    while ((m = forceRlsRe.exec(cleaned)) !== null) {
      rlsTables.add(m[1].toLowerCase());
    }
    const foreachRe =
      /\bFOREACH\s+([a-zA-Z_][a-zA-Z0-9_]*)\s+IN\s+ARRAY\s+ARRAY\s*\[([\s\S]*?)\]\s*LOOP([\s\S]*?)\bEND\s+LOOP\b/gi;
    while ((m = foreachRe.exec(cleaned)) !== null) {
      const loopVar = m[1].trim();
      const arrayBody = m[2];
      const loopBody = m[3];
      const dynamicForceRe = new RegExp(
        `\\bEXECUTE\\s+format\\s*\\(\\s*'[^']*\\bFORCE\\s+ROW\\s+LEVEL\\s+SECURITY\\b[^']*'\\s*,\\s*${loopVar}\\s*\\)`,
        "i"
      );
      if (dynamicForceRe.test(loopBody)) {
        const strRe = /'([a-zA-Z_][a-zA-Z0-9_]*)'/g;
        let itemMatch;
        while ((itemMatch = strRe.exec(arrayBody)) !== null) {
          rlsTables.add(itemMatch[1].toLowerCase());
        }
      }
    }
    while ((m = createViewRe.exec(cleaned)) !== null) {
      views.add(m[1].toLowerCase());
    }
  }

  return { files, tables, rlsTables, views, duplicateTables };
}

function stripShellComments(content) {
  return content
    .split("\n")
    .map((line) => {
      let inSingle = false;
      let inDouble = false;
      let escaped = false;
      for (let i = 0; i < line.length; i += 1) {
        const ch = line[i];
        if (escaped) {
          escaped = false;
          continue;
        }
        if (ch === "\\" && !inSingle) {
          escaped = true;
          continue;
        }
        if (!inDouble && ch === "'") {
          inSingle = !inSingle;
          continue;
        }
        if (!inSingle && ch === '"') {
          inDouble = !inDouble;
          continue;
        }
        if (!inSingle && !inDouble && ch === "#" && (i === 0 || /\s/.test(line[i - 1]))) {
          return line.slice(0, i);
        }
      }
      return line;
    })
    .join("\n");
}

function extractShellArrayTokens(strippedScript, arrayNamePattern) {
  const tokens = new Set();
  const re = new RegExp(`\\b${arrayNamePattern}=\\(([^)]*)\\)`, "g");
  let m;
  while ((m = re.exec(strippedScript)) !== null) {
    const body = m[1];
    const tokRe = /"([^"]+)"|'([^']+)'|([^\s]+)/g;
    let tm;
    while ((tm = tokRe.exec(body)) !== null) {
      const val = (tm[1] ?? tm[2] ?? tm[3] ?? "").trim();
      if (val && !val.startsWith("$")) {
        tokens.add(val);
      }
    }
  }
  return tokens;
}

function extractCargoPackagesFromScript(scriptContent) {
  const stripped = stripShellComments(scriptContent);
  const pkgs = extractShellArrayTokens(stripped, "[A-Z0-9_]+_CRATES");

  const flagRe = /(?:^|\s)(?:-p|--package)(?:\s+|=)(?:"([^"]+)"|'([^']+)'|([a-zA-Z0-9_-]+))/g;
  let m;
  while ((m = flagRe.exec(stripped)) !== null) {
    const candidate = (m[1] ?? m[2] ?? m[3] ?? "").trim();
    if (candidate && !candidate.startsWith("$") && !candidate.startsWith("-")) {
      const prefix = stripped.slice(Math.max(0, m.index - 80), m.index);
      if (/\bcargo\b/.test(prefix) || candidate.startsWith("orbitra-")) {
        pkgs.add(candidate);
      }
    }
  }
  return pkgs;
}

function extractRouteIdsFromScript(scriptContent) {
  const stripped = stripShellComments(scriptContent);
  const routes = extractShellArrayTokens(stripped, "[A-Z0-9_]+_ROUTES");
  const routeCallRe = /\bverify_route_id\s+(?:"([^"]+)"|'([^']+)'|([a-z0-9-]+))/g;
  let m;
  while ((m = routeCallRe.exec(stripped)) !== null) {
    const val = (m[1] ?? m[2] ?? m[3] ?? "").trim();
    if (val && !val.startsWith("$")) {
      routes.add(val);
    }
  }
  return routes;
}

function extractNodePackagesAndScripts(scriptContent) {
  const stripped = stripShellComments(scriptContent);
  const packages = extractShellArrayTokens(stripped, "[A-Z0-9_]+_NODE_PACKAGES");
  const pkgScripts = [];

  const filterCmdRe =
    /\bpnpm\s+--filter\s+(?:"([^"]+)"|'([^']+)'|(@?[a-zA-Z0-9_./-]+))\s+([a-zA-Z0-9:_-]+)/g;
  let m;
  while ((m = filterCmdRe.exec(stripped)) !== null) {
    const pkg = (m[1] ?? m[2] ?? m[3] ?? "").trim();
    const cmd = m[4].trim();
    if (pkg && !pkg.startsWith("$")) {
      packages.add(pkg);
      if (cmd !== "exec" && cmd !== "run" && cmd !== "install" && cmd !== "add") {
        pkgScripts.push({ pkg, script: cmd });
      }
    }
  }

  const helperRe =
    /\bverify_node_pkg\s+(?:"([^"]+)"|'([^']+)'|(@?[a-zA-Z0-9_./-]+))/g;
  while ((m = helperRe.exec(stripped)) !== null) {
    const pkg = (m[1] ?? m[2] ?? m[3] ?? "").trim();
    if (pkg && !pkg.startsWith("$")) {
      packages.add(pkg);
    }
  }

  return { packages, pkgScripts };
}

function extractForgeMatchPaths(scriptContent) {
  const stripped = stripShellComments(scriptContent);
  const patterns = new Set();
  const re = /--match-path(?:\s+|=)(?:"([^"]+)"|'([^']+)'|([^\s]+))/g;
  let m;
  while ((m = re.exec(stripped)) !== null) {
    const val = (m[1] ?? m[2] ?? m[3] ?? "").trim();
    if (val && !val.startsWith("$")) {
      patterns.add(val);
    }
  }
  const helperRe = /\brun_forge_suite\s+(?:"([^"]+)"|'([^']+)'|([^\s]+))/g;
  while ((m = helperRe.exec(stripped)) !== null) {
    const val = (m[1] ?? m[2] ?? m[3] ?? "").trim();
    if (val && !val.startsWith("$")) {
      patterns.add(val);
    }
  }
  return patterns;
}

function globToRegex(glob) {
  const escaped = glob.replace(/[.+^${}()|[\]\\]/g, "\\$&");
  const pattern = escaped
    .replace(/\*\*/g, "__DOUBLE_STAR__")
    .replace(/\*/g, "[^/]*")
    .replace(/\?/g, "[^/]")
    .replace(/__DOUBLE_STAR__/g, ".*");
  return new RegExp(`^${pattern}$`);
}

function discoverNodePackages(rootDir) {
  const pkgs = new Map();
  for (const base of ["packages", "apps"]) {
    const dir = path.join(rootDir, base);
    if (!existsDir(dir)) {
      continue;
    }
    const entries = fs.readdirSync(dir, { withFileTypes: true });
    entries.sort((a, b) => a.name.localeCompare(b.name));
    for (const entry of entries) {
      if (!entry.isDirectory()) {
        continue;
      }
      const pkgJsonPath = path.join(dir, entry.name, "package.json");
      if (!existsFile(pkgJsonPath)) {
        continue;
      }
      const parsed = JSON.parse(readUtf8(pkgJsonPath));
      if (parsed.name) {
        pkgs.set(parsed.name, {
          dir: toPosix(path.relative(rootDir, path.join(dir, entry.name))),
          scripts: parsed.scripts || {},
        });
      }
    }
  }
  return pkgs;
}

function discoverWebRoutes(rootDir) {
  const appDir = path.join(rootDir, "apps", "web", "app");
  const pageFiles = walkFiles(appDir, (f) => /\/page\.(?:tsx|ts|jsx|js)$/.test(toPosix(f)));
  const routes = [];
  for (const file of pageFiles) {
    const rel = toPosix(path.relative(appDir, file));
    const withoutPage = rel.replace(/(?:^|\/)page\.(?:tsx|ts|jsx|js)$/, "");
    const segments = withoutPage
      .split("/")
      .filter((seg) => seg.length > 0 && !(seg.startsWith("(") && seg.endsWith(")")));
    const route = segments.length === 0 ? "/" : `/${segments.join("/")}`;
    routes.push({
      route,
      file: toPosix(path.relative(rootDir, file)),
    });
  }
  routes.sort((a, b) => a.route.localeCompare(b.route));
  return routes;
}

function escapeRegExp(s) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function buildWebRouteMatcher(route, allStaticRoutes) {
  if (route === "/") {
    return new RegExp(`(["'\`])\\/(?:\\?[^"'\`]*|#[^"'\`]*)?\\1`);
  }

  const exactLiteral = new RegExp(
    `(["'\`])${escapeRegExp(route)}(?:\\/|\\?[^"'\`]*|#[^"'\`]*)?\\1`
  );

  if (!route.includes("[")) {
    return exactLiteral;
  }

  const segments = route.split("/").filter(Boolean);
  const parts = [];
  for (let i = 0; i < segments.length; i += 1) {
    const seg = segments[i];
    if (/^\[\[\.\.\.[^\]]+\]\]$/.test(seg)) {
      parts.push("(?:\\/[a-zA-Z0-9._~/-]+)?");
    } else if (/^\[\.\.\.[^\]]+\]$/.test(seg)) {
      parts.push("\\/[a-zA-Z0-9._~/-]+");
    } else if (/^\[[^\]]+\]$/.test(seg)) {
      const prefix = `/${segments.slice(0, i).join("/")}/`;
      const siblingStatics = [...allStaticRoutes]
        .filter((r) => r.startsWith(prefix))
        .map((r) => r.slice(prefix.length).split("/")[0])
        .filter((s) => s && !s.includes("["));
      if (siblingStatics.length > 0) {
        const negLookahead = siblingStatics.map(escapeRegExp).join("|");
        parts.push(`\\/(?!(?:${negLookahead})(?:\\/|["'\`?#]))[a-zA-Z0-9._~:-]+`);
      } else {
        parts.push("\\/[a-zA-Z0-9._~:-]+");
      }
    } else {
      parts.push(`\\/${escapeRegExp(seg)}`);
    }
  }

  const dynamicConcrete = new RegExp(
    `(["'\`])${parts.join("")}(?:\\/|\\?[^"'\`]*|#[^"'\`]*)?\\1`
  );
  return {
    test(text) {
      return exactLiteral.test(text) || dynamicConcrete.test(text);
    },
  };
}

function scanBan11Violations(rootDir) {
  const webAppDir = path.join(rootDir, "apps", "web", "app");
  const webSrcDir = path.join(rootDir, "apps", "web", "src");

  const appFiles = walkFiles(webAppDir, (f) => f.endsWith(".css") || f.endsWith(".tsx"));
  const srcFiles = walkFiles(webSrcDir, (f) =>
    /\.(?:css|scss|tsx|ts|jsx|js)$/.test(f)
  );
  const targets = [...new Set([...appFiles, ...srcFiles])].sort();

  const violations = [];
  const tailwindStripeRe =
    /\b(?:border-l-(?:[3-9]|\d{2,}|\[(?:[3-9]|\d{2,})(?:\.\d+)?px\]|\[0\.[2-9]\d*rem\])|border-s-(?:[3-9]|\d{2,}|\[(?:[3-9]|\d{2,})(?:\.\d+)?px\]))\b/;
  const cssStripeRe =
    /\bborder-(?:left|inline-start)(?:-width)?\s*:\s*(?:(?:[3-9]|\d{2,})(?:\.\d+)?px|(?:0\.(?:1875|[2-9]\d*)|[1-9]\d*(?:\.\d+)?)rem)\b/i;
  const jsxInlineStripeRe =
    /\b(?:borderLeft|borderInlineStart)\s*:\s*["'`](?:[3-9]|\d{2,})(?:\.\d+)?px\b|\b(?:borderLeftWidth|borderInlineStartWidth)\s*:\s*(?:["'`](?:[3-9]|\d{2,})(?:\.\d+)?px["'`]|[3-9]\b|\d{2,}\b)/;

  for (const absPath of targets) {
    const relPath = toPosix(path.relative(rootDir, absPath));
    const raw = readUtf8(absPath);
    const lines = raw.split("\n");
    const isCss = relPath.endsWith(".css") || relPath.endsWith(".scss");

    let inBlockComment = false;
    for (let i = 0; i < lines.length; i += 1) {
      let line = lines[i];
      if (inBlockComment) {
        const endIdx = line.indexOf("*/");
        if (endIdx === -1) {
          continue;
        }
        line = line.slice(endIdx + 2);
        inBlockComment = false;
      }
      line = line.replace(/\/\*[\s\S]*?\*\//g, " ");
      const startComment = line.indexOf("/*");
      if (startComment !== -1) {
        line = line.slice(0, startComment);
        inBlockComment = true;
      }

      if (isCss) {
        if (cssStripeRe.test(line)) {
          violations.push(
            `${relPath}:${i + 1}: BAN-11 forbidden thick left border stripe (${line.trim()})`
          );
        }
      } else {
        const codeOnly = line.replace(/\/\/.*$/, "");
        if (
          tailwindStripeRe.test(codeOnly) ||
          cssStripeRe.test(codeOnly) ||
          jsxInlineStripeRe.test(codeOnly)
        ) {
          violations.push(
            `${relPath}:${i + 1}: BAN-11 forbidden LEFT_STRIPE_CALLOUT (${codeOnly.trim()})`
          );
        }
      }
    }
  }

  return { scannedCount: targets.length, violations };
}

function scanBannedDocDependencies(rootDir) {
  const rootDocs = ["README.md", "CONTRIBUTING.md", "CHANGELOG.md", "SECURITY.md"]
    .map((f) => path.join(rootDir, f))
    .filter((f) => existsFile(f));
  const scriptFiles = walkFiles(
    path.join(rootDir, "scripts"),
    (f) =>
      (f.endsWith(".sh") || f.endsWith(".py") || f.endsWith(".mjs")) &&
      toPosix(path.relative(rootDir, f)) !== "scripts/audit-coverage.mjs"
  );
  const workflowFiles = walkFiles(
    path.join(rootDir, ".github", "workflows"),
    (f) => f.endsWith(".yml") || f.endsWith(".yaml")
  );
  const webAppFiles = walkFiles(path.join(rootDir, "apps", "web", "app"));
  const webSrcFiles = walkFiles(path.join(rootDir, "apps", "web", "src"));
  const docFiles = walkFiles(path.join(rootDir, "docs"), (f) => f.endsWith(".md"));
  const sourceExts = (f) => /\.(?:rs|sol|ts|tsx|js|mjs|sql|md|json|yaml|yml)$/.test(f);
  const crateFiles = walkFiles(path.join(rootDir, "crates"), sourceExts);
  const contractFiles = walkFiles(path.join(rootDir, "contracts"), sourceExts);
  const packageFiles = walkFiles(path.join(rootDir, "packages"), sourceExts);
  const exampleFiles = walkFiles(path.join(rootDir, "examples"), sourceExts);
  const testFiles = walkFiles(path.join(rootDir, "tests"), sourceExts);
  const targets = [
    ...new Set([
      ...rootDocs,
      ...scriptFiles,
      ...workflowFiles,
      ...webAppFiles,
      ...webSrcFiles,
      ...docFiles,
      ...crateFiles,
      ...contractFiles,
      ...packageFiles,
      ...exampleFiles,
      ...testFiles,
    ]),
  ].sort();

  const bannedRe = /\bAGENTS\.md\b|(?:^|[\s"'`(\[/=])planning\//;
  const violations = [];

  for (const absPath of targets) {
    const relPath = toPosix(path.relative(rootDir, absPath));
    const lines = readUtf8(absPath).split("\n");

    let provenanceGatedDepth = 0;
    for (let i = 0; i < lines.length; i += 1) {
      const line = lines[i];
      const trimmed = line.trim();

      if (relPath === "scripts/provenance.sh") {
        if (
          /\bif\b.*(?:\[|\btest\b).*-[efdr]\b.*(?:AGENTS\.md|planning\/)/.test(trimmed) ||
          /\[\s*-[efdr]\s+[^]]*(?:AGENTS\.md|planning\/)[^]]*\]\s*&&/.test(trimmed)
        ) {
          if (/\bif\b/.test(trimmed) && !/\bfi\b/.test(trimmed)) {
            provenanceGatedDepth += 1;
          }
          continue;
        }
        if (provenanceGatedDepth > 0) {
          if (/^\s*if\b/.test(trimmed) && !/\bfi\b/.test(trimmed)) {
            provenanceGatedDepth += 1;
          }
          if (/\bfi\b/.test(trimmed)) {
            provenanceGatedDepth = Math.max(0, provenanceGatedDepth - 1);
          }
          continue;
        }
      }

      if (!bannedRe.test(line)) {
        continue;
      }

      if (relPath === "scripts/classify.py") {
        const isHardRead = /\b(?:open|read_text|read_bytes|Path\s*\([^)]*(?:AGENTS\.md|planning\/)[^)]*\)\s*\.\s*read)/.test(
          line
        );
        const isPatternMatcher =
          /["'][^"']*(?:AGENTS\.md|planning\/)[^"']*["']/.test(line) && !isHardRead;
        if (isPatternMatcher) {
          continue;
        }
      }

      if (
        relPath === "tests/lead/risk.json" &&
        /^"(?:planning\/README\.md|AGENTS\.md)",?$/.test(trimmed)
      ) {
        continue;
      }

      violations.push(
        `${relPath}:${i + 1}: hard reference to banned doc (${trimmed})`
      );
    }
  }

  return { scannedCount: targets.length, violations };
}

function extractWorkerTargetsFromVerifyScript(scriptContent) {
  const stripped = stripShellComments(scriptContent);
  const targets = new Set();
  const re = /^\s*(E0[1-9]|E[1-9][0-9])\)/gm;
  let m;
  while ((m = re.exec(stripped)) !== null) {
    targets.add(m[1]);
  }
  return targets;
}

function checkScriptMigrationCoverage(rootDir, relScriptPath, canonicalMigrations, errors) {
  const absPath = path.join(rootDir, relScriptPath);
  if (!existsFile(absPath)) {
    errors.push(`missing required verification script: ${relScriptPath}`);
    return;
  }
  const content = stripShellComments(readUtf8(absPath));
  const explicitRefs = new Set();
  const migRefRe = /migrations\/([0-9A-Za-z_.-]+\.sql)\b/g;
  let m;
  while ((m = migRefRe.exec(content)) !== null) {
    explicitRefs.add(`migrations/${m[1]}`);
  }

  const canonicalSet = new Set(canonicalMigrations);
  for (const ref of explicitRefs) {
    if (!canonicalSet.has(ref)) {
      errors.push(`${relScriptPath} references non-existent migration: ${ref}`);
    }
  }

  const hasDynamicGlob =
    /migrations\/\*\.sql/.test(content) ||
    /\bfind\b[^\n]*migrations/.test(content) ||
    /readdir[^\n]*migrations/.test(content) ||
    /for\s+\w+\s+in\s+[^\n]*migrations/.test(content);

  if (!hasDynamicGlob) {
    for (const mig of canonicalMigrations) {
      if (!explicitRefs.has(mig)) {
        errors.push(`${relScriptPath} does not apply or reference canonical migration: ${mig}`);
      }
    }
  }
}

export function runAudit(rootDir = DEFAULT_ROOT) {
  const errors = [];
  const verifyWorkerPath = path.join(rootDir, "scripts", "verify-worker.sh");
  const ciSuitePath = path.join(rootDir, "scripts", "ci-suite.sh");
  const testDbRel = "scripts/test-db.sh";
  const restoreCheckRel = "scripts/restore-check.sh";

  if (!existsFile(verifyWorkerPath)) {
    errors.push("missing required verification script: scripts/verify-worker.sh");
  }
  const verifyWorkerContent = existsFile(verifyWorkerPath) ? readUtf8(verifyWorkerPath) : "";
  const ciSuiteContent = existsFile(ciSuitePath) ? readUtf8(ciSuitePath) : "";
  const verifyWorkerStripped = stripShellComments(verifyWorkerContent);

  // 1. Cargo workspace crates (bidirectional)
  const rootCargoPath = path.join(rootDir, "Cargo.toml");
  const canonicalCrates = new Map();
  if (!existsFile(rootCargoPath)) {
    errors.push("missing root Cargo.toml");
  } else {
    const members = parseWorkspaceMembers(readUtf8(rootCargoPath));
    if (members.length === 0) {
      errors.push("Cargo.toml workspace members list is empty");
    }
    for (const member of members) {
      const memberCargo = path.join(rootDir, member, "Cargo.toml");
      if (!existsFile(memberCargo)) {
        errors.push(`workspace member missing Cargo.toml: ${member}`);
        continue;
      }
      const crateName = parseCargoPackageName(readUtf8(memberCargo));
      if (!crateName) {
        errors.push(`workspace member missing [package] name: ${member}/Cargo.toml`);
        continue;
      }
      if (canonicalCrates.has(crateName)) {
        errors.push(`duplicate workspace crate name: ${crateName}`);
      }
      canonicalCrates.set(crateName, member);
    }
  }

  const workerCrates = extractCargoPackagesFromScript(verifyWorkerContent);
  const ciCrates = ciSuiteContent ? extractCargoPackagesFromScript(ciSuiteContent) : new Set();

  let coveredCrates = 0;
  for (const [crateName, memberPath] of canonicalCrates.entries()) {
    if (workerCrates.has(crateName)) {
      coveredCrates += 1;
    } else {
      errors.push(
        `unmapped Cargo workspace crate: ${crateName} (${memberPath}) not covered in scripts/verify-worker.sh`
      );
    }
  }

  let phantomCrates = 0;
  for (const crateName of workerCrates) {
    if (!canonicalCrates.has(crateName)) {
      phantomCrates += 1;
      errors.push(
        `scripts/verify-worker.sh references non-existent Cargo crate: ${crateName}`
      );
    }
  }
  for (const crateName of ciCrates) {
    if (!canonicalCrates.has(crateName)) {
      phantomCrates += 1;
      errors.push(`scripts/ci-suite.sh references non-existent Cargo crate: ${crateName}`);
    }
  }

  // 2. Route matrix IDs (bidirectional)
  const routeMatrixPath = path.join(rootDir, "spec", "route-matrix.yaml");
  const canonicalRoutes = [];
  const canonicalRouteSet = new Set();
  if (!existsFile(routeMatrixPath)) {
    errors.push("missing spec/route-matrix.yaml");
  } else {
    const parsedRoutes = parseRouteMatrixIds(readUtf8(routeMatrixPath));
    if (parsedRoutes.length === 0) {
      errors.push("spec/route-matrix.yaml contains 0 route IDs");
    }
    for (const r of parsedRoutes) {
      if (canonicalRouteSet.has(r)) {
        errors.push(`duplicate route ID in spec/route-matrix.yaml: ${r}`);
      }
      canonicalRouteSet.add(r);
      canonicalRoutes.push(r);
    }
  }

  const workerRoutes = extractRouteIdsFromScript(verifyWorkerContent);
  const ciRoutes = ciSuiteContent ? extractRouteIdsFromScript(ciSuiteContent) : new Set();

  let coveredRoutes = 0;
  for (const routeId of canonicalRoutes) {
    if (workerRoutes.has(routeId)) {
      coveredRoutes += 1;
    } else {
      errors.push(
        `unmapped route ID: ${routeId} (from spec/route-matrix.yaml) not covered in scripts/verify-worker.sh`
      );
    }
  }

  let phantomRoutes = 0;
  for (const routeId of workerRoutes) {
    if (!canonicalRouteSet.has(routeId)) {
      phantomRoutes += 1;
      errors.push(
        `scripts/verify-worker.sh references non-existent route ID: ${routeId}`
      );
    }
  }
  for (const routeId of ciRoutes) {
    if (!canonicalRouteSet.has(routeId)) {
      phantomRoutes += 1;
      errors.push(`scripts/ci-suite.sh references non-existent route ID: ${routeId}`);
    }
  }

  // 3. SQL migrations, FORCE ROW LEVEL SECURITY, views, DB scripts
  const sqlInfo = parseSqlMigrations(rootDir);
  if (sqlInfo.files.length === 0) {
    errors.push("no SQL migration files found under migrations/");
  }
  if (sqlInfo.tables.size === 0) {
    errors.push("no CREATE TABLE statements found across migrations/*.sql");
  }
  if (sqlInfo.views.size === 0) {
    errors.push("no CREATE VIEW statements found across migrations/*.sql");
  }
  for (const dup of sqlInfo.duplicateTables) {
    errors.push(`duplicate CREATE TABLE detected: ${dup}`);
  }

  let tablesWithRls = 0;
  let missingRls = 0;
  for (const tbl of sqlInfo.tables) {
    if (sqlInfo.rlsTables.has(tbl)) {
      tablesWithRls += 1;
    } else {
      missingRls += 1;
      errors.push(`SQL table missing FORCE ROW LEVEL SECURITY: ${tbl}`);
    }
  }
  let orphanRls = 0;
  for (const tbl of sqlInfo.rlsTables) {
    if (!sqlInfo.tables.has(tbl)) {
      orphanRls += 1;
      errors.push(`FORCE ROW LEVEL SECURITY references non-existent table: ${tbl}`);
    }
  }

  checkScriptMigrationCoverage(rootDir, testDbRel, sqlInfo.files, errors);
  checkScriptMigrationCoverage(rootDir, restoreCheckRel, sqlInfo.files, errors);

  if (!verifyWorkerStripped.includes("scripts/test-db.sh")) {
    errors.push("scripts/verify-worker.sh does not invoke scripts/test-db.sh");
  }
  if (!verifyWorkerStripped.includes("scripts/restore-check.sh")) {
    errors.push("scripts/verify-worker.sh does not invoke scripts/restore-check.sh");
  }

  // 4. Node packages (bidirectional)
  const canonicalNodePkgs = discoverNodePackages(rootDir);
  if (canonicalNodePkgs.size === 0) {
    errors.push("no Node packages found under packages/* or apps/*");
  }
  const workerNode = extractNodePackagesAndScripts(verifyWorkerContent);
  const ciNode = ciSuiteContent
    ? extractNodePackagesAndScripts(ciSuiteContent)
    : { packages: new Set(), pkgScripts: [] };

  let coveredNodePkgs = 0;
  for (const [pkgName, info] of canonicalNodePkgs.entries()) {
    if (workerNode.packages.has(pkgName)) {
      coveredNodePkgs += 1;
    } else {
      errors.push(
        `unmapped Node package: ${pkgName} (${info.dir}) not covered in scripts/verify-worker.sh`
      );
    }
  }

  let phantomNodePkgs = 0;
  for (const pkgName of workerNode.packages) {
    if (!canonicalNodePkgs.has(pkgName)) {
      phantomNodePkgs += 1;
      errors.push(`scripts/verify-worker.sh references non-existent Node package: ${pkgName}`);
    }
  }
  for (const pkgName of ciNode.packages) {
    if (!canonicalNodePkgs.has(pkgName)) {
      phantomNodePkgs += 1;
      errors.push(`scripts/ci-suite.sh references non-existent Node package: ${pkgName}`);
    }
  }

  for (const { pkg, script } of [...workerNode.pkgScripts, ...ciNode.pkgScripts]) {
    const meta = canonicalNodePkgs.get(pkg);
    if (meta && !Object.prototype.hasOwnProperty.call(meta.scripts, script)) {
      errors.push(`verification script invokes missing npm script "${script}" on ${pkg}`);
    }
  }

  const webMeta = canonicalNodePkgs.get("@orbitra/web");
  if (!webMeta) {
    errors.push("missing @orbitra/web package in apps/web/package.json");
  } else {
    for (const reqScript of ["typecheck", "test", "build"]) {
      if (!Object.prototype.hasOwnProperty.call(webMeta.scripts, reqScript)) {
        errors.push(`apps/web/package.json missing required script: ${reqScript}`);
      }
    }
  }

  // 5. Web App Router pages + BAN-11 scan
  const webRoutes = discoverWebRoutes(rootDir);
  if (webRoutes.length === 0) {
    errors.push("no Next.js App Router pages found under apps/web/app/**/page.tsx");
  }
  const allStaticWebRoutes = new Set(
    webRoutes.map((r) => r.route).filter((r) => !r.includes("["))
  );

  const e08Files = walkFiles(path.join(rootDir, "tests", "e08"));
  const webCoverageFiles = walkFiles(path.join(rootDir, "apps", "web"), (abs) => {
    const rel = toPosix(path.relative(rootDir, abs));
    if (rel.startsWith("apps/web/app/")) {
      return /\.(?:test|spec)\.(?:ts|tsx|js|jsx|mjs)$/.test(rel);
    }
    return /\.(?:ts|tsx|js|jsx|mjs|cjs|json)$/.test(rel);
  });

  if (e08Files.length === 0) {
    errors.push("tests/e08/ contains no verification files");
  }

  const routeCorpus = [...e08Files, ...webCoverageFiles]
    .map((f) => readUtf8(f))
    .join("\n");

  let coveredWebPages = 0;
  for (const { route, file } of webRoutes) {
    const matcher = buildWebRouteMatcher(route, allStaticWebRoutes);
    if (matcher.test(routeCorpus)) {
      coveredWebPages += 1;
    } else {
      errors.push(
        `unmapped web page route: ${route} (${file}) not covered in tests/e08/ or apps/web`
      );
    }
  }

  const ban11 = scanBan11Violations(rootDir);
  for (const v of ban11.violations) {
    errors.push(v);
  }

  // 6. Solidity suites + test directories (bidirectional)
  const soliditySuites = walkFiles(path.join(rootDir, "tests"), (f) => f.endsWith(".t.sol")).map(
    (f) => toPosix(path.relative(rootDir, f))
  );
  if (soliditySuites.length === 0) {
    errors.push("no Solidity test suites (*.t.sol) found under tests/");
  }

  const workerForgeGlobs = extractForgeMatchPaths(verifyWorkerContent);
  const ciForgeGlobs = ciSuiteContent ? extractForgeMatchPaths(ciSuiteContent) : new Set();

  let coveredSolidity = 0;
  for (const suite of soliditySuites) {
    const matched = [...workerForgeGlobs].some((g) => globToRegex(g).test(suite));
    if (matched) {
      coveredSolidity += 1;
    } else {
      errors.push(
        `unmapped Solidity test suite: ${suite} not matched by forge --match-path in scripts/verify-worker.sh`
      );
    }
  }

  let unmatchedForgeGlobs = 0;
  for (const glob of workerForgeGlobs) {
    const re = globToRegex(glob);
    if (!soliditySuites.some((s) => re.test(s))) {
      unmatchedForgeGlobs += 1;
      errors.push(
        `scripts/verify-worker.sh forge --match-path matches 0 Solidity suites: ${glob}`
      );
    }
  }
  for (const glob of ciForgeGlobs) {
    const re = globToRegex(glob);
    if (!soliditySuites.some((s) => re.test(s))) {
      unmatchedForgeGlobs += 1;
      errors.push(`scripts/ci-suite.sh forge --match-path matches 0 Solidity suites: ${glob}`);
    }
  }

  const testsRoot = path.join(rootDir, "tests");
  const testDirs = existsDir(testsRoot)
    ? fs
        .readdirSync(testsRoot, { withFileTypes: true })
        .filter((d) => d.isDirectory() && /^e\d{2}$/.test(d.name))
        .map((d) => d.name)
        .sort()
    : [];
  if (testDirs.length === 0) {
    errors.push("no epic test directories tests/e01..e08 found");
  }

  const workerTargets = extractWorkerTargetsFromVerifyScript(verifyWorkerContent);
  let coveredTestDirs = 0;
  for (const dirName of testDirs) {
    const targetName = dirName.toUpperCase();
    if (workerTargets.has(targetName)) {
      coveredTestDirs += 1;
    } else {
      errors.push(
        `unmapped test directory: tests/${dirName} has no ${targetName} target in scripts/verify-worker.sh`
      );
    }
  }
  for (const targetName of workerTargets) {
    const dirName = targetName.toLowerCase();
    if (!testDirs.includes(dirName)) {
      errors.push(
        `scripts/verify-worker.sh defines target ${targetName} with no tests/${dirName} directory`
      );
    }
  }

  // 7. Banned agent docs dependency scan
  const bannedDocs = scanBannedDocDependencies(rootDir);
  for (const v of bannedDocs.violations) {
    errors.push(v);
  }

  const counters = {
    cargo_crates: `${coveredCrates}/${canonicalCrates.size} (phantom=${phantomCrates})`,
    routes: `${coveredRoutes}/${canonicalRoutes.length} (phantom=${phantomRoutes})`,
    migrations: `${sqlInfo.files.length}/${sqlInfo.files.length}`,
    sql_tables_rls: `${tablesWithRls}/${sqlInfo.tables.size} (missing_rls=${missingRls}, orphan_rls=${orphanRls})`,
    sql_views: `${sqlInfo.views.size}/${sqlInfo.views.size}`,
    node_packages: `${coveredNodePkgs}/${canonicalNodePkgs.size} (phantom=${phantomNodePkgs})`,
    web_pages: `${coveredWebPages}/${webRoutes.length}`,
    ban11_violations: `${ban11.violations.length} (files_scanned=${ban11.scannedCount})`,
    solidity_suites: `${coveredSolidity}/${soliditySuites.length} (unmatched_globs=${unmatchedForgeGlobs})`,
    test_dirs: `${coveredTestDirs}/${testDirs.length}`,
    banned_doc_deps: `${bannedDocs.violations.length} (files_scanned=${bannedDocs.scannedCount})`,
  };

  return {
    ok: errors.length === 0,
    counters,
    errors,
  };
}

function copyIfExists(src, dst) {
  if (!fs.existsSync(src)) {
    return;
  }
  const st = fs.statSync(src);
  if (st.isFile()) {
    fs.mkdirSync(path.dirname(dst), { recursive: true });
    fs.copyFileSync(src, dst);
    return;
  }
  if (st.isDirectory()) {
    const skipped = new Set([".git", "node_modules", "target", ".next", ".orbitra", "dist", "out"]);
    fs.mkdirSync(dst, { recursive: true });
    for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
      if (skipped.has(entry.name)) {
        continue;
      }
      copyIfExists(path.join(src, entry.name), path.join(dst, entry.name));
    }
  }
}

function buildAuditMirror(repoRoot, destDir) {
  copyIfExists(path.join(repoRoot, "Cargo.toml"), path.join(destDir, "Cargo.toml"));
  if (existsFile(path.join(repoRoot, "Cargo.toml"))) {
    const members = parseWorkspaceMembers(readUtf8(path.join(repoRoot, "Cargo.toml")));
    for (const member of members) {
      copyIfExists(
        path.join(repoRoot, member, "Cargo.toml"),
        path.join(destDir, member, "Cargo.toml")
      );
    }
  }
  copyIfExists(
    path.join(repoRoot, "spec", "route-matrix.yaml"),
    path.join(destDir, "spec", "route-matrix.yaml")
  );
  for (const rootDoc of ["README.md", "CONTRIBUTING.md", "CHANGELOG.md", "SECURITY.md"]) {
    copyIfExists(path.join(repoRoot, rootDoc), path.join(destDir, rootDoc));
  }
  copyIfExists(path.join(repoRoot, "docs"), path.join(destDir, "docs"));
  copyIfExists(path.join(repoRoot, "crates"), path.join(destDir, "crates"));
  copyIfExists(path.join(repoRoot, "contracts"), path.join(destDir, "contracts"));
  copyIfExists(path.join(repoRoot, "packages"), path.join(destDir, "packages"));
  copyIfExists(path.join(repoRoot, "examples"), path.join(destDir, "examples"));
  copyIfExists(path.join(repoRoot, "migrations"), path.join(destDir, "migrations"));
  copyIfExists(path.join(repoRoot, "scripts"), path.join(destDir, "scripts"));
  copyIfExists(path.join(repoRoot, ".github", "workflows"), path.join(destDir, ".github", "workflows"));
  copyIfExists(path.join(repoRoot, "tests"), path.join(destDir, "tests"));

  copyIfExists(
    path.join(repoRoot, "apps", "web", "package.json"),
    path.join(destDir, "apps", "web", "package.json")
  );
  copyIfExists(
    path.join(repoRoot, "apps", "web", "app"),
    path.join(destDir, "apps", "web", "app")
  );
  copyIfExists(
    path.join(repoRoot, "apps", "web", "src"),
    path.join(destDir, "apps", "web", "src")
  );
  for (const sub of ["tests", "e2e", "__tests__"]) {
    copyIfExists(
      path.join(repoRoot, "apps", "web", sub),
      path.join(destDir, "apps", "web", sub)
    );
  }
}

function runSelfTest(repoRoot) {
  const tmpBase = fs.mkdtempSync(path.join(os.tmpdir(), "orbitra-audit-selftest-"));
  try {
    const mirror = path.join(tmpBase, "baseline");
    buildAuditMirror(repoRoot, mirror);

    const baseline = runAudit(mirror);
    console.log("== audit-coverage baseline ==");
    printCounters(baseline.counters);
    if (!baseline.ok) {
      console.error("FAIL: baseline mirror failed audit before mutations:");
      for (const err of baseline.errors) {
        console.error(`  - ${err}`);
      }
      return false;
    }

    const mutations = [
      {
        name: "unmapped-workspace-crate",
        expectedSubstring: "orbitra-unmapped-audit-test",
        mutate(dir) {
          const cargoPath = path.join(dir, "Cargo.toml");
          const content = readUtf8(cargoPath).replace(
            /members\s*=\s*\[/,
            'members = [\n  "crates/unmapped-audit-test",'
          );
          fs.writeFileSync(cargoPath, content, "utf8");
          const crateDir = path.join(dir, "crates", "unmapped-audit-test");
          fs.mkdirSync(crateDir, { recursive: true });
          fs.writeFileSync(
            path.join(crateDir, "Cargo.toml"),
            '[package]\nname = "orbitra-unmapped-audit-test"\nversion = "0.1.0"\n',
            "utf8"
          );
        },
      },
      {
        name: "phantom-crate-in-verify-worker",
        expectedSubstring: "orbitra-phantom-crate",
        mutate(dir) {
          const workerPath = path.join(dir, "scripts", "verify-worker.sh");
          const content = `${readUtf8(workerPath)}\ncargo test -p orbitra-phantom-crate\n`;
          fs.writeFileSync(workerPath, content, "utf8");
        },
      },
      {
        name: "unmapped-route-id",
        expectedSubstring: "unmapped-route-v99",
        mutate(dir) {
          const matrixPath = path.join(dir, "spec", "route-matrix.yaml");
          const content = `${readUtf8(matrixPath)}\n- route_id: unmapped-route-v99\n`;
          fs.writeFileSync(matrixPath, content, "utf8");
        },
      },
      {
        name: "removed-e04-solidity-check",
        expectedSubstring: "tests/e04/E04-P.t.sol",
        mutate(dir) {
          const workerPath = path.join(dir, "scripts", "verify-worker.sh");
          const content = readUtf8(workerPath).replace(/tests\/e04\/\*\.t\.sol/g, "tests/e02/*.t.sol");
          fs.writeFileSync(workerPath, content, "utf8");
        },
      },
      {
        name: "unmapped-web-page",
        expectedSubstring: "/unmapped",
        mutate(dir) {
          const pageDir = path.join(dir, "apps", "web", "app", "unmapped");
          fs.mkdirSync(pageDir, { recursive: true });
          fs.writeFileSync(
            path.join(pageDir, "page.tsx"),
            "export default function UnmappedPage() { return <main>unmapped</main>; }\n",
            "utf8"
          );
        },
      },
      {
        name: "sql-table-missing-force-rls",
        expectedSubstring: "orb_unprotected_audit_test",
        mutate(dir) {
          const migPath = path.join(dir, "migrations", "0002_projection.sql");
          const content = `${readUtf8(migPath)}\nCREATE TABLE orb_unprotected_audit_test (id text primary key);\n`;
          fs.writeFileSync(migPath, content, "utf8");
        },
      },
      {
        name: "ban11-left-stripe-callout",
        expectedSubstring: "BAN-11",
        mutate(dir) {
          const cssPath = path.join(dir, "apps", "web", "app", "ban11-mutation.css");
          fs.writeFileSync(
            cssPath,
            ".callout-mut { border-radius: 8px; border-left: 4px solid #f59e0b; }\n",
            "utf8"
          );
        },
      },
      {
        name: "banned-agent-doc-dependency",
        expectedSubstring: "AGENTS.md",
        mutate(dir) {
          const workerPath = path.join(dir, "scripts", "verify-worker.sh");
          const content = `${readUtf8(workerPath)}\ncat AGENTS.md\n`;
          fs.writeFileSync(workerPath, content, "utf8");
        },
      },
    ];

    let rejectedCount = 0;
    console.log("== audit-coverage self-test mutations ==");
    for (const mut of mutations) {
      const mutDir = path.join(tmpBase, mut.name);
      copyIfExists(mirror, mutDir);
      mut.mutate(mutDir);
      const res = runAudit(mutDir);
      const matchedExpected =
        !res.ok && res.errors.some((err) => err.includes(mut.expectedSubstring));
      if (matchedExpected) {
        rejectedCount += 1;
        console.log(`  PASS [rejected] ${mut.name}`);
      } else {
        console.error(
          `  FAIL [not rejected as expected] ${mut.name} (expected error containing "${mut.expectedSubstring}")`
        );
        for (const err of res.errors) {
          console.error(`    observed: ${err}`);
        }
      }
    }

    console.log(`self_test_mutations: ${rejectedCount}/${mutations.length} rejected`);
    return rejectedCount === mutations.length;
  } finally {
    fs.rmSync(tmpBase, { recursive: true, force: true });
  }
}

function printCounters(counters) {
  for (const [k, v] of Object.entries(counters)) {
    console.log(`  ${k}: ${v}`);
  }
}

function main() {
  const args = process.argv.slice(2);
  let rootDir = DEFAULT_ROOT;
  let selfTest = false;

  for (let i = 0; i < args.length; i += 1) {
    if (args[i] === "--self-test") {
      selfTest = true;
    } else if (args[i] === "--root" && i + 1 < args.length) {
      rootDir = path.resolve(args[i + 1]);
      i += 1;
    } else {
      console.error(`Unknown argument: ${args[i]}`);
      console.error("Usage: node scripts/audit-coverage.mjs [--self-test] [--root <dir>]");
      process.exit(2);
    }
  }

  if (selfTest) {
    const ok = runSelfTest(rootDir);
    process.exit(ok ? 0 : 1);
  }

  const result = runAudit(rootDir);
  console.log("== audit-coverage summary ==");
  printCounters(result.counters);

  if (!result.ok) {
    console.error(`FAIL: ${result.errors.length} coverage audit violation(s):`);
    for (const err of result.errors) {
      console.error(`  - ${err}`);
    }
    process.exit(1);
  }

  console.log("PASS: bidirectional coverage audit succeeded");
}

main();
