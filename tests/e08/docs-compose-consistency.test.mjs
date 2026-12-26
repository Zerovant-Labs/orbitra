import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "../..");

const MANAGED_DOCS = [
  { repoPath: "docs/reference/route-capabilities.md", id: "reference/route-capabilities" },
  { repoPath: "docs/reference/contract-addresses.md", id: "reference/contract-addresses" },
  { repoPath: "docs/reference/release-evidence.md", id: "reference/release-evidence" },
  { repoPath: "docs/integrations/cctp.md", id: "integrations/cctp" },
  { repoPath: "docs/integrations/layerzero.md", id: "integrations/layerzero" },
  { repoPath: "docs/integrations/axelar.md", id: "integrations/axelar" },
];

const EXPECTED_ROUTES = [
  "cctp-stellar-sepolia-usdc-v1",
  "cctp-sepolia-stellar-usdc-v1",
  "oft-stellar-sepolia-orblz-v1",
  "its-stellar-sepolia-orbax-v1",
];

const DEPLOYED_FACTS = {
  treasuryPolicy: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ",
  pinWasm: "3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f",
  upgrade: "f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2",
  setRails: "e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2",
  railCctp: "CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T",
  railLayerzero: "CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR",
  orblzSac: "CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO",
  railAxelar: "CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE",
  orbaxIts: "CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4",
  orbaxAssetId: "0x665fee1f4ee6f3ddfe9ac78dd75886d1e4b48b066698602295e10dfbfe5e144c",
  sepoliaVault: "0x1324eE360C5e0B18fc793DE9712F3266447Da7BA",
  sepoliaReferenceDeposit: "0x2A4951dec50691aCe423b828eDeA7bb190838F7d",
  sepoliaOft: "0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342",
  sepoliaOrbax: "0xd1b6312217c8ce503be60a067a3b70a663941d8a",
};

// What the manifest and app are configured with: the CCTP set plus the 2026-12-26 LayerZero and Axelar sets,
// each bound to its own treasury created through the app.
const APP_CONTRACTS = {
  stellar: {
    treasuryPolicy: "CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT",
    railCctp: "CBXZQJMBIZ5XTGURQMESQWF3GAU6J6AB4ESGMVWE45JK4CAEEXDLMYAS",
    railLayerzero: "CAOU3L5KR4BTPABLNMVFGTH74XUTC6LCYXILITFIE3WPW5KBZ2PETA2K",
    railAxelar: "CCFOTSI62SW5PJ47GFWJKV76BEMU766UYTATOFLO2OR4WMLQNEFQG5OX",
    orblzSac: "CBVS44AT2ZSSGX473ZEHP3SOFU6DC7ISWRNP2J7MT3MRY5ZJ7XZXY5KO",
    orbaxIts: "CCQNIZ7CJRSAJV4TC6YTFS3HPUPJI2N6RGLDGA46S22FRDWAQI457OJQ",
  },
  sepolia: {
    orbitraVault: "0x6d2f3Df176f810D52Da3771F5C391616e79e3bCe",
    referenceDeposit: "0xA15a818c7DB36609D94090B682654e8878F786F5",
    orbitraTestOft: "0x50B497Eb474bF1989DF9bd0f0EBA6208B8E2D350",
    orbaxInterchainAsset: "0x11E2d9C7f2f50D03688D3BC0D10A524C7a694300",
  },
};
const APP_AXELAR_TOKEN_ID = "0xf402a7d9efd6a58ba94c43ea40f898d77258071870f27f59b73d59f2c6a927e4";
const APP_TREASURIES = [
  "CBZO4NGZJA5UCWCT54KL5MFQLGJR5PMGH3CVJA3UFOWBUG3OAV2MC7EB",
  "CBSPLLAOLEY2AEYMXYXT7NGZD5GE35HKCG6K5HAQ4QLSKFIZ3UQLE45E",
];

// Deployed 2026-12-25 and tested with the CLI only. Recorded in the docs, configured nowhere.
const ISOLATED_FACTS = [
  "CBUJO53ERDZSNGUIDA6NZ3TCGSEUNE6GMZBKLR3E25HG2DKWVX7MSYCC",
  "CC5KYOMARTCLMO3D52LRDZNXOCXGNU6YAMSVSNNO2QOVCDGXBXWLVZDD",
  "0x1607b2D4711bDf78B1A7566FE62d69B2d181Ad96",
  "CCWKONMYEMDF7N5TDNHWB6CBUMJRDF3HPG43POOMSBF2DKWA47TOMQOX",
  "CD66YZDOIBTGKN3ADUWWTQDH3H3MQ3VENUUJV2F77QEK66QI5T3GMM27",
  "CBDEHONV64PFY7NL3E27WNSLVKDGAZ4L7X6E7LZIH3P4TGOIUZBRUL2U",
  "0x2f8019418101851d400B7dF352040E9d65F81D0b",
];

function readRepoFile(relPath) {
  return fs.readFileSync(path.join(REPO_ROOT, relPath), "utf8");
}

function normalizeMd(text) {
  return text.replace(/\r\n/g, "\n").trim();
}

test("all 44 canonical docs load from disk with zero fallbackMarkdown duplication or stale placeholders", async () => {
  const { DOC_ENTRIES, LIVE_TESTNET_PROOFS, loadDocBySlug } = await import("../../apps/web/src/docs.ts");

  for (const doc of MANAGED_DOCS) {
    const entry = DOC_ENTRIES.find((item) => item.id === doc.id);
    assert.ok(entry, `Missing DOC_ENTRIES record for ${doc.id}`);
    assert.equal(entry.sourceFile, doc.repoPath);
  }

  for (const entry of DOC_ENTRIES) {
    assert.equal("fallbackMarkdown" in entry, false, `DOC_ENTRIES record ${entry.id} must not duplicate fallbackMarkdown`);
    const loaded = loadDocBySlug([...entry.slug]);
    assert.ok(loaded && loaded.loadedFromDisk, `Canonical doc ${entry.sourceFile} must load directly from disk`);
    const diskMd = normalizeMd(readRepoFile(entry.sourceFile));
    assert.equal(normalizeMd(loaded.markdown), diskMd, `Loaded markdown drifted from ${entry.sourceFile}`);
    assert.ok(!/[\u2013\u2014]/.test(diskMd), `Disk markdown for ${entry.id} contains em/en dash`);
    assert.ok(!diskMd.includes("No published testnet proof yet"), `Disk markdown for ${entry.id} still has stale proof notice`);
    assert.ok(!/Blocker B0[1-3]/.test(diskMd), `Disk markdown for ${entry.id} still references Blocker B01-B03`);
  }

  const l06 = LIVE_TESTNET_PROOFS.find((p) => p.id === "L06-DISPATCH");
  assert.ok(l06, "Missing L06-DISPATCH proof record");
  assert.ok(l06.label.includes("0.1000000 ORBLZ"), `L06-DISPATCH label must show 0.1000000 ORBLZ, got: ${l06.label}`);
});

test("markdown docs and docs/LIMITATIONS.md preserve ASCII dashes, zero stale blockers, and exact live facts", () => {
  const allDocs = new Map(
    MANAGED_DOCS.map((d) => [d.repoPath, normalizeMd(readRepoFile(d.repoPath))])
  );

  for (const [repoPath, content] of allDocs.entries()) {
    assert.ok(!/[\u2013\u2014]/.test(content), `${repoPath} contains em-dash or en-dash`);
    for (const stale of [
      "No published testnet proof yet",
      "Blocker B01",
      "Blocker B02",
      "Blocker B03",
      "`DOC_VERIFIED`",
      "`UNVERIFIED`",
    ]) {
      assert.ok(!content.includes(stale), `${repoPath} still contains stale text: ${stale}`);
    }
  }

  const addressesDoc = allDocs.get("docs/reference/contract-addresses.md");
  for (const [label, value] of Object.entries(DEPLOYED_FACTS)) {
    assert.ok(addressesDoc.includes(value), `docs/reference/contract-addresses.md missing ${label} (${value})`);
  }

  const evidenceDoc = allDocs.get("docs/reference/release-evidence.md");
  for (const required of [
    DEPLOYED_FACTS.treasuryPolicy,
    DEPLOYED_FACTS.pinWasm,
    DEPLOYED_FACTS.upgrade,
    DEPLOYED_FACTS.setRails,
    "1000000",
    "0.1000000 ORBLZ",
    "100000",
    "DEFAULT_LZ_RECEIVE_GAS=800_000",
    "FAILED",
    "non-endpoint",
    "replay",
    "simulation",
  ]) {
    assert.ok(evidenceDoc.includes(required), `release-evidence.md missing ${required}`);
  }
  assert.ok(!evidenceDoc.includes("1.0000000 ORBLZ"), "release-evidence.md must not claim 1.0000000 ORBLZ");

  const limitationsDoc = normalizeMd(readRepoFile("docs/LIMITATIONS.md"));
  assert.ok(limitationsDoc.includes("0.1000000 ORBLZ"), "docs/LIMITATIONS.md must show 0.1000000 ORBLZ for L06");
  assert.ok(!limitationsDoc.includes("1.0000000 ORBLZ"), "docs/LIMITATIONS.md must not claim 1.0000000 ORBLZ for L06");

  const routesDoc = allDocs.get("docs/reference/route-capabilities.md");
  for (const routeId of EXPECTED_ROUTES) {
    assert.ok(routesDoc.includes(routeId), `route-capabilities.md missing ${routeId}`);
  }
});

test("compose.yaml matches Caddyfile topology, exposes all 4 routes + LZ/Axelar env vars, and contains no secrets", () => {
  const composeRaw = readRepoFile("compose.yaml");
  const caddyRaw = readRepoFile("infra/release/Caddyfile");

  for (const requiredService of ["db", "api", "indexer", "web", "caddy"]) {
    assert.match(composeRaw, new RegExp(`^  ${requiredService}:\\s*$`, "m"), `compose.yaml missing ${requiredService}`);
  }

  assert.ok(composeRaw.includes("infra/release/Caddyfile:/etc/caddy/Caddyfile"), "caddy service must mount infra/release/Caddyfile");
  assert.ok(composeRaw.includes("infra/release/indexer.Dockerfile"), "indexer service must reference infra/release/indexer.Dockerfile");
  assert.ok(fs.existsSync(path.join(REPO_ROOT, "infra/release/indexer.Dockerfile")), "infra/release/indexer.Dockerfile must exist");

  for (const match of caddyRaw.matchAll(/reverse_proxy\s+([a-zA-Z0-9_-]+):(\d+)/g)) {
    const [, upstreamService, upstreamPort] = match;
    assert.match(composeRaw, new RegExp(`^  ${upstreamService}:\\s*$`, "m"), `Caddyfile upstream ${upstreamService} missing`);
    assert.ok(composeRaw.includes(`:${upstreamPort}`), `compose.yaml missing upstream port :${upstreamPort} for ${upstreamService}`);
  }

  assert.ok(composeRaw.includes("ORBITRA_LIVE_VERIFIED_ROUTES"));
  for (const routeId of EXPECTED_ROUTES) {
    assert.ok(composeRaw.includes(routeId), `compose.yaml missing route ${routeId}`);
  }

  for (const requiredVar of [
    "ORBITRA_LZ_OFT_CONTRACT",
    "ORBITRA_LZ_ENDPOINT",
    "ORBITRA_LZ_SEPOLIA_OFT",
    "ORBITRA_AXELAR_ITS_CONTRACT",
    "ORBITRA_AXELAR_TOKEN_ID",
    APP_CONTRACTS.stellar.railLayerzero,
    APP_CONTRACTS.sepolia.orbitraTestOft,
    APP_AXELAR_TOKEN_ID,
  ]) {
    assert.ok(composeRaw.includes(requiredVar), `compose.yaml missing ${requiredVar}`);
  }

  assert.ok(!/(^|[^A-Z2-7])S[A-Z2-7]{55}([^A-Z2-7]|$)/.test(composeRaw), "compose.yaml must not contain Stellar secret seeds");
  assert.ok(!/-----BEGIN ([A-Z ]+ )?PRIVATE KEY-----/.test(composeRaw), "compose.yaml must not contain private keys");
});

test("manifest, app defaults and docs agree on what is configured and what is only deployed", () => {
  const manifest = JSON.parse(readRepoFile("config/testnet.manifest.json"));
  assert.deepEqual(manifest.contracts, APP_CONTRACTS);

  const compose = readRepoFile("compose.yaml");
  for (const value of [APP_CONTRACTS.stellar.railLayerzero, APP_CONTRACTS.sepolia.orbitraTestOft, APP_AXELAR_TOKEN_ID]) {
    assert.ok(compose.includes(value), `compose.yaml default missing ${value}`);
  }
  const client = readRepoFile("apps/web/src/client.ts");
  for (const value of [APP_CONTRACTS.stellar.orbaxIts, APP_CONTRACTS.sepolia.orbitraTestOft, APP_CONTRACTS.sepolia.orbaxInterchainAsset]) {
    assert.ok(client.includes(value), `client.ts missing ${value}`);
  }
  const setup = readRepoFile("apps/web/src/treasury-setup.ts");
  assert.ok(setup.includes(APP_CONTRACTS.stellar.railCctp), "treasury-setup.ts must default to the current CCTP rail");

  const addresses = readRepoFile("docs/reference/contract-addresses.md");
  const readme = readRepoFile("README.md");
  const app = [...Object.values(APP_CONTRACTS.stellar), ...Object.values(APP_CONTRACTS.sepolia), ...APP_TREASURIES];
  for (const value of [...app, ...ISOLATED_FACTS]) {
    assert.ok(addresses.includes(value), `contract-addresses.md missing ${value}`);
    assert.ok(readme.includes(value), `README.md missing ${value}`);
  }
  assert.ok(addresses.includes("not configured in the app"));
  assert.ok(readme.includes("not configured in the app"));

  const configured = [JSON.stringify(manifest), compose, client, setup].join("\n");
  for (const value of ISOLATED_FACTS) {
    assert.ok(!configured.includes(value), `${value} is not wired to the app treasury and must not be a default`);
  }
});

test("CI hygiene scripts use repo-local scratch dir and .cargo/bin PATH fallback", () => {
  const checkSchema = readRepoFile("scripts/check-schema.sh");
  assert.ok(!/mktemp[^\n]*\/tmp/.test(checkSchema), "scripts/check-schema.sh must not use /tmp");
  assert.ok(checkSchema.includes(".tmp-check-schema"), "scripts/check-schema.sh must use repo-local scratch dir");

  const scanSecrets = readRepoFile("scripts/scan-secrets.sh");
  assert.ok(scanSecrets.includes(".cargo/bin") && scanSecrets.includes("USERPROFILE"), "scripts/scan-secrets.sh missing .cargo/bin fallback");
  assert.ok(scanSecrets.includes(".tmp-gitleaks"), "scripts/scan-secrets.sh must use repo-local scratch dir");
});
