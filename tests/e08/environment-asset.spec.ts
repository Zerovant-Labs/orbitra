import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { pickAsset, pickStellarUsdc } from "../../apps/web/src/ui/views/environment-asset.ts";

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

test("other assets resolve only when the environment lists exactly one", () => {
  const orblz = { id: "runtime:ORBLZ:SAC", network: "stellar:testnet", symbol: "ORBLZ", decimals: 7, testOnly: true };
  assert.deepEqual(pickAsset([usdc, orblz], "stellar:testnet", "ORBLZ"), { id: orblz.id, decimals: 7 });
  assert.equal(pickAsset([usdc], "stellar:testnet", "ORBLZ"), null);
  assert.equal(pickAsset([orblz, orblz], "stellar:testnet", "ORBLZ"), null);
});

test("write views send no fixture asset identifiers", async () => {
  for (const view of ["ui/views/agents", "ui/views/new-policy", "ui/views/transfer-form", "components/r3-funding-wizard"]) {
    const src = await readFile(new URL(`../../apps/web/src/${view}.tsx`, import.meta.url), "utf8");
    assert.doesNotMatch(src, /FIXTURE_IDS\.(usdc\w+|orblz\w+|orbax\w+)|ORBAX_STELLAR_ASSET/);
    assert.match(src, /useAssetIds\(\)/);
  }
});
