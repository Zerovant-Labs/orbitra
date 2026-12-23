import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { pickStellarUsdc } from "../../apps/web/src/ui/views/environment-asset.ts";

const usdc = { id: "stellar:testnet/credit/USDC:GISSUER", network: "stellar:testnet", symbol: "USDC", decimals: 7, testOnly: true };

test("supplier and invoice writes use only a listed environment asset", () => {
  assert.deepEqual(pickStellarUsdc([usdc]), { id: usdc.id, decimals: 7 });
  for (const bad of [undefined, [], [{ ...usdc, testOnly: false }], [{ ...usdc, network: "eip155:11155111" }], [usdc, usdc]]) {
    assert.equal(pickStellarUsdc(bad), null);
  }
});

test("supplier and invoice views carry no fixture identifiers", async () => {
  for (const view of ["suppliers", "invoices"]) {
    assert.doesNotMatch(await readFile(new URL(`../../apps/web/src/ui/views/${view}.tsx`, import.meta.url), "utf8"), /FIXTURE_IDS/);
  }
});
