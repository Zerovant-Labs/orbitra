import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const web = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");

test("every static /app page is listed in the sidebar registry", () => {
  const shell = fs.readFileSync(path.join(web, "src/ui/app-shell.tsx"), "utf8");
  const listed = new Set([...shell.matchAll(/href: "(\/app[^"]*)"/g)].map((m) => m[1]));
  const pages = fs.readdirSync(path.join(web, "app/app"), { withFileTypes: true })
    .filter((d) => d.isDirectory() && fs.existsSync(path.join(web, "app/app", d.name, "page.tsx")))
    .map((d) => `/app/${d.name}`);
  assert.deepEqual(pages.filter((p) => !listed.has(p)), []);
});
