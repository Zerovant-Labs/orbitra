import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

test("closed mobile drawer is out of the tab order", () => {
  const css = readFileSync(new URL("../app/orbitra-ui.css", import.meta.url), "utf8");
  assert.match(css, /\.app-sidebar\{position:fixed;[^}]*visibility:hidden/);
  assert.match(css, /\.app-sidebar\.open\{[^}]*visibility:visible/);
});
