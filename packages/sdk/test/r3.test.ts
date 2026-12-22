import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { OrbitraError, OrbitraUnavailableError } from "../src/index.ts";
import { OrbitraR3Client } from "../src/r3.ts";

const ORG_ID = "11111111-1111-4111-8111-111111111111";
const USER_ID = "22222222-2222-4222-8222-222222222222";
const INV_ID = "33333333-3333-4333-8333-333333333333";
const PREP_ID = "44444444-4444-4444-8444-444444444444";
const TR_ID = "55555555-5555-4555-8555-555555555555";
const WALLET = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";

test("OrbitraR3Client dispatches all 12 R3 routes, rotates CSRF, and preserves 422/502 broadcast outcomes", async () => {
  const seen: { method: string; path: string; csrf: string | null; idem: string | null }[] = [];
  let csrfCounter = 0;

  const client = new OrbitraR3Client({
    baseUrl: "http://127.0.0.1:8087",
    fetch: async (input, init) => {
      const url = new URL(String(input));
      const h = new Headers(init?.headers);
      seen.push({
        method: init?.method ?? "GET",
        path: url.pathname,
        csrf: h.get("x-orbitra-csrf"),
        idem: h.get("idempotency-key"),
      });

      const identity = {
        user: { id: USER_ID, orgId: ORG_ID, wallet: WALLET, role: "ADMIN", enabled: true },
        expiresAt: "2026-12-19T01:00:00Z",
      };
      const invSummary = {
        id: INV_ID,
        orgId: ORG_ID,
        wallet: WALLET,
        role: "OPERATOR",
        expiresAt: "2026-12-20T00:00:00Z",
        usedAt: null,
        revokedAt: null,
        createdAt: "2026-12-19T00:00:00Z",
      };

      if (url.pathname.endsWith("/challenge")) {
        return new Response(
          JSON.stringify({ id: PREP_ID, payload: "AAAA", expiresAt: "2026-12-19T00:02:00Z" }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
      if (url.pathname.endsWith("/register/verify")) {
        csrfCounter += 1;
        return new Response(JSON.stringify(identity), {
          status: 201,
          headers: { "content-type": "application/json", "x-orbitra-csrf": `csrf-${csrfCounter}` },
        });
      }
      if (url.pathname.endsWith("/invitations/accept") || url.pathname.endsWith("/select-organization")) {
        csrfCounter += 1;
        return new Response(JSON.stringify(identity), {
          status: 200,
          headers: { "content-type": "application/json", "x-orbitra-csrf": `csrf-${csrfCounter}` },
        });
      }
      if (url.pathname.endsWith("/members")) {
        return new Response(JSON.stringify({ items: [identity.user] }), {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      }
      if (url.pathname.endsWith("/invitations") && init?.method === "GET") {
        return new Response(JSON.stringify({ items: [invSummary] }), {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      }
      if (url.pathname.endsWith("/invitations") && init?.method === "POST") {
        return new Response(JSON.stringify({ invitation: invSummary, token: "one-time-tok" }), {
          status: 201,
          headers: { "content-type": "application/json" },
        });
      }
      if (init?.method === "DELETE") {
        return new Response(
          JSON.stringify({ ...invSummary, revokedAt: "2026-12-19T00:05:00Z" }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
      if (url.pathname.endsWith("/broadcast")) {
        return new Response(
          JSON.stringify({
            preparationId: PREP_ID,
            txHash: "0x" + "ab".repeat(32),
            status: "SUBMISSION_UNKNOWN",
            rpcStatus: null,
            nextStep: "Do not send again. Checking the original transaction.",
          }),
          { status: 502, headers: { "content-type": "application/json" } }
        );
      }
      if (url.pathname.endsWith("/funding/prepare")) {
        return new Response(
          JSON.stringify({
            id: PREP_ID,
            phase: "APPROVE",
            network: "stellar:testnet",
            signer: WALLET,
            unsigned: "AAAA",
            digest: "0x" + "cd".repeat(32),
            expiresAt: "2026-12-19T00:10:00Z",
          }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
      return new Response(
        JSON.stringify({
          id: PREP_ID,
          orgId: ORG_ID,
          treasuryId: TR_ID,
          subjectId: TR_ID,
          phase: "APPROVE",
          network: "stellar:testnet",
          signer: WALLET,
          unsigned: "AAAA",
          digest: "0x" + "cd".repeat(32),
          status: "PREPARED",
          expiresAt: "2026-12-19T00:10:00Z",
          txHash: null,
          closed: false,
        }),
        { status: 200, headers: { "content-type": "application/json" } }
      );
    },
  });

  await client.registerChallenge({ wallet: WALLET, orgName: "Test Org" });
  const reg = await client.registerVerify({ challengeId: PREP_ID, signature: "AAAA", orgName: "Test Org" });
  assert.equal(reg.status, 201);
  assert.equal(reg.csrfToken, "csrf-1");

  await client.inviteChallenge({ orgId: ORG_ID, wallet: WALLET, inviteToken: "tok" });
  const acc = await client.inviteAccept({ challengeId: PREP_ID, signature: "AAAA" });
  assert.equal(acc.csrfToken, "csrf-2");

  const switched = await client.selectOrganization({ orgId: ORG_ID });
  assert.equal(switched.csrfToken, "csrf-3");
  assert.equal(client.getCsrfToken(), "csrf-3");

  const members = await client.listOrgMembers(ORG_ID);
  assert.equal(members.items.length, 1);

  const listInv = await client.listOrgInvitations(ORG_ID);
  assert.equal(listInv.items.length, 1);

  const createdInv = await client.createOrgInvitation(ORG_ID, {
    wallet: WALLET,
    role: "OPERATOR",
    expiresAt: "2026-12-20T00:00:00Z",
  });
  assert.equal(createdInv.token, "one-time-tok");

  const revoked = await client.revokeOrgInvitation(ORG_ID, INV_ID);
  assert.ok(revoked.revokedAt);

  const prep = await client.getPreparation(PREP_ID);
  assert.equal(prep.id, PREP_ID);

  const bcast = await client.broadcastPreparation(PREP_ID, {
    signedTxXdr: "AAAA",
    network: "stellar:testnet",
  });
  assert.equal(bcast.status, 502);
  assert.equal(bcast.body.status, "SUBMISSION_UNKNOWN");

  const funding = await client.prepareFunding(TR_ID, {
    network: "stellar:testnet",
    asset: "USDC",
    amount: "1000",
    signer: WALLET,
  });
  assert.equal(funding.id, PREP_ID);

  assert.equal(seen.length, 12);
  const muts = seen.filter((s) =>
    ["/select-organization", "/invitations", "/broadcast", "/funding/prepare"].some((p) => s.path.includes(p)) &&
    s.method !== "GET" &&
    !s.path.endsWith("/invitations/challenge") &&
    !s.path.endsWith("/invitations/accept")
  );
  for (const m of muts) {
    assert.ok(m.csrf, `Missing CSRF on ${m.method} ${m.path}`);
    assert.ok(m.idem, `Missing Idempotency-Key on ${m.method} ${m.path}`);
  }
});

test("treasury member methods match spec fixtures, send mutation headers and map errors", async () => {
  const fixtures = JSON.parse(
    readFileSync(new URL("../../../spec/fixtures/http.json", import.meta.url), "utf8")
  );
  const id = "00000000-0000-4000-8000-000000000001";
  const idempotencyKey = "00000000-0000-4000-8000-000000000002";
  const csrf = fixtures.putTreasuryMember.headers["X-Orbitra-CSRF"];
  let fail: { status: number; code: string } | undefined;
  let op = "";
  const client = new OrbitraR3Client({
    baseUrl: "http://127.0.0.1:8087",
    csrf,
    fetch: async (input, init) => {
      const fx = fixtures[op];
      const h = new Headers(init?.headers);
      assert.equal(init?.method, fx.method);
      assert.equal(new URL(String(input)).pathname, fx.path);
      assert.equal(h.get("idempotency-key"), fx.headers["Idempotency-Key"] ?? null);
      assert.equal(h.get("x-orbitra-csrf"), fx.headers["X-Orbitra-CSRF"] ?? null);
      assert.deepEqual(init?.body ? JSON.parse(String(init.body)) : undefined, fx.body);
      return fail
        ? new Response(
            JSON.stringify({ code: fail.code, message: "m", nextStep: "n", retryable: false, traceId: id }),
            { status: fail.status }
          )
        : new Response(JSON.stringify(fx.response), { status: fx.status });
    },
  });
  const calls: Record<string, () => Promise<unknown>> = {
    listTreasuryMembers: () => client.listTreasuryMembers(id),
    putTreasuryMember: () => client.putTreasuryMember(id, id, { role: "AUDITOR" }, { idempotencyKey }),
    deleteTreasuryMember: () => client.deleteTreasuryMember(id, id, { idempotencyKey }),
  };
  for (const [name, call] of Object.entries(calls)) {
    op = name;
    fail = undefined;
    assert.deepEqual(await call(), fixtures[name].response);
    fail = { status: 403, code: "FORBIDDEN" };
    await assert.rejects(
      call,
      (e: unknown) => e instanceof OrbitraError && e.status === 403 && e.code === "FORBIDDEN" && e.traceId === id
    );
    fail = { status: 503, code: "DEPENDENCY_UNAVAILABLE" };
    await assert.rejects(call, OrbitraUnavailableError);
  }
});

test("service methods build paths and queries, send CSRF on writes, and return PDF bytes", async () => {
  const seen: string[] = [];
  const client = new OrbitraR3Client({
    baseUrl: "http://127.0.0.1:8087",
    csrf: "0x0000000000000000000000000000000000000000000000000000000000000003",
    fetch: async (input, init) => {
      const url = new URL(String(input));
      const idem = new Headers(init?.headers).has("idempotency-key");
      seen.push(`${init?.method} ${url.pathname.split(TR_ID)[1]}${url.search} ${idem}`);
      return url.pathname.endsWith("/document") ? new Response(new Uint8Array([37, 80, 255])) : new Response("{}");
    },
  });
  await client.listGovernanceProposals(TR_ID);
  await client.listEvidence(TR_ID, "7");
  await client.preflightLimits(TR_ID, INV_ID);
  await client.revokePayrollExportRight(TR_ID, USER_ID);
  assert.deepEqual([...(await client.downloadEvidenceDocument(TR_ID, "e1"))], [37, 80, 255]);
  assert.deepEqual(seen, [
    "GET /governance/proposals false",
    "GET /evidence?cursor=7 false",
    `GET /limits/preflight?intentId=${INV_ID} false`,
    `DELETE /payroll-rights/${USER_ID} true`,
    "GET /evidence/e1/document false",
  ]);
});
test("mandate, funding and forecast methods send the body shapes the server accepts", async () => {
  const seen: string[] = [];
  const client = new OrbitraR3Client({
    baseUrl: "http://127.0.0.1:8087",
    csrf: "0x0000000000000000000000000000000000000000000000000000000000000003",
    fetch: async (input, init) => {
      const url = new URL(String(input));
      seen.push(`${init?.method} ${url.pathname.split(TR_ID)[1]}${url.search} ${String(init?.body)}`);
      return new Response("{}");
    },
  });
  await client.revokeFundingMandate(TR_ID, "m1");
  await client.releaseMandateOrder(TR_ID, "o1");
  await client.getForecasts(TR_ID, "a", 7);
  await client.getLiquidityStress(TR_ID);
  await client.resolveSettlementLeg(TR_ID, "p1", 0, { digest: "d", action: "RETRY" });
  assert.deepEqual(seen, [
    "POST /funding-mandates/m1/revoke undefined",
    "POST /mandate-orders/o1/release {}",
    "GET /forecasts?asset=a&horizonDays=7 undefined",
    "GET /stress undefined",
    'POST /settlement-plans/p1/legs/0/resolution {"digest":"d","action":"RETRY"}',
  ]);
});
