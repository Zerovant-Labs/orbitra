#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";

const ORIGIN = process.env.ORBITRA_ORIGIN || "https://orbitra.79-137-204-191.nip.io";
const BASE = ORIGIN.replace(/\/+$/, "");
const VALID_WALLET = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const BOOTSTRAP_ORG = "00000000-0000-4000-8000-000000000000";
const SAMPLE_ORG = "11111111-1111-4111-8111-111111111111";

async function req(urlPath, opts = {}) {
  const res = await fetch(`${BASE}${urlPath}`, {
    method: opts.method || "GET",
    headers: opts.headers || {},
    body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined,
    redirect: "manual",
  });
  let bodyText = "";
  try {
    bodyText = await res.text();
  } catch {
    bodyText = "";
  }
  let code = null;
  try {
    const parsed = JSON.parse(bodyText);
    code = parsed?.code ?? null;
  } catch {
    code = null;
  }
  return { status: res.status, code, bodyText };
}

async function main() {
  const checks = [];
  const record = (id, expected, res, note) => {
    const ok = expected.includes(res.status);
    checks.push({ id, ok, status: res.status, expected, errorCode: res.code, note });
  };

  // 1. Cross-origin and cross-site Fetch-Metadata attacks rejected fail-closed.
  record(
    "evil_origin_register_challenge",
    [403],
    await req("/api/v1/auth/register/challenge", {
      method: "POST",
      headers: { Origin: "https://evil.example", "Content-Type": "application/json" },
      body: { wallet: VALID_WALLET, orgName: "Smoke" },
    }),
    "POST register/challenge with spoofed Origin must return 403"
  );
  record(
    "cross_site_fetch_metadata_rejected",
    [403],
    await req("/api/v1/auth/register/challenge", {
      method: "POST",
      headers: { "Sec-Fetch-Site": "cross-site", "Content-Type": "application/json" },
      body: { wallet: VALID_WALLET, orgName: "Smoke" },
    }),
    "POST register/challenge with Sec-Fetch-Site: cross-site must return 403"
  );

  // 2. Real SEP-10 challenge issued with valid Origin, then forged ORBITRA-LOCAL-PROOF-V1 rejected.
  const ch = await req("/api/v1/auth/register/challenge", {
    method: "POST",
    headers: { Origin: ORIGIN, "Content-Type": "application/json" },
    body: { wallet: VALID_WALLET, orgName: "AdversarialSmoke" },
  });
  record("sep10_challenge_issued", [200], ch, "Server emits signed SEP-10 XDR challenge");
  let chId = SAMPLE_ORG;
  try {
    const parsed = JSON.parse(ch.bodyText);
    if (parsed?.id) chId = parsed.id;
    const isXdr = typeof parsed?.payload === "string" && parsed.payload.startsWith("AAAA");
    checks.push({ id: "sep10_payload_is_xdr", ok: isXdr, status: ch.status, expected: [200], errorCode: null, note: "Challenge payload starts with XDR TransactionEnvelope header" });
  } catch {
    checks.push({ id: "sep10_payload_is_xdr", ok: false, status: ch.status, expected: [200], errorCode: null, note: "Challenge JSON invalid" });
  }

  record(
    "forged_local_proof_rejected",
    [401, 403, 422],
    await req("/api/v1/auth/register/verify", {
      method: "POST",
      headers: { Origin: ORIGIN, "Content-Type": "application/json" },
      body: {
        challengeId: chId,
        signature: Buffer.from("ORBITRA-LOCAL-PROOF-V1").toString("base64"),
        orgName: "AdversarialSmoke",
      },
    }),
    "Legacy ORBITRA-LOCAL-PROOF-V1 must be rejected in TESTNET"
  );

  // 3. Anti-enumeration uniform 401 on valid-shaped but unknown 0x64-hex invitation token.
  record(
    "invalid_invite_token_uniform_401",
    [401],
    await req("/api/v1/auth/invitations/challenge", {
      method: "POST",
      headers: { Origin: ORIGIN, "Content-Type": "application/json" },
      body: { orgId: SAMPLE_ORG, wallet: VALID_WALLET, inviteToken: `0x${"a".repeat(64)}` },
    }),
    "Valid-shape unknown invite token must return uniform 401"
  );

  // 4. Unauthenticated protected R3 routes rejected.
  record(
    "unauth_preparation_get",
    [401],
    await req(`/api/v1/preparations/${SAMPLE_ORG}`),
    "Unauthenticated GET preparation must return 401"
  );
  record(
    "unauth_select_bootstrap_org",
    [401, 403],
    await req("/api/v1/auth/select-organization", {
      method: "POST",
      headers: { Origin: ORIGIN, "Content-Type": "application/json" },
      body: { orgId: BOOTSTRAP_ORG },
    }),
    "Unauthenticated select-organization for BOOTSTRAP_ORG_ID must fail closed"
  );

  // 5. Dotfile blocked.
  record("dotfile_env_blocked", [404], await req("/.env"), "nginx must return 404 on /.env");

  const skipped = [
    { id: "L-R3-09_real_replay", status: "SKIPPED_NEEDS_WALLET_SESSION", reason: "Requires a real wallet-signed SEP-10 challenge response" },
    { id: "L-R3-10_wrong_signer_xdr_tamper", status: "SKIPPED_NEEDS_WALLET_SESSION", reason: "Requires a persisted preparation and real signed XDR" },
    { id: "L-R3-11_cross_org_two_wallets", status: "SKIPPED_NEEDS_WALLET_SESSION", reason: "Requires two authenticated sessions across distinct orgs" },
    { id: "L-R3-12_submission_unknown_502_409", status: "SKIPPED_NEEDS_WALLET_SESSION", reason: "Requires real broadcast lease trigger" },
    { id: "L-R3-13_stale_scope_epoch", status: "COVERED_UNIT_TEST", reason: "Verified in tests/e08/wallet-controller.spec.ts; browser confirmation pending" },
  ];

  const allOk = checks.every((c) => c.ok);
  const report = {
    schema_version: "r3.adversarial.unauth-smoke.v1",
    target: BASE,
    checked_at_utc: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    all_automated_checks_passed: allOk,
    checks,
    skipped,
  };
  const outPath = process.argv[2];
  if (outPath) {
    fs.mkdirSync(path.dirname(path.resolve(outPath)), { recursive: true });
    fs.writeFileSync(path.resolve(outPath), `${JSON.stringify(report, null, 2)}\n`, "utf8");
  }
  console.log(JSON.stringify(report, null, 2));
  if (!allOk) process.exit(1);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
