import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { register } from "node:module";

const RESOLVE_HOOK_SOURCE = `
export async function resolve(specifier, context, nextResolve) {
  if (
    context.parentURL &&
    context.parentURL.includes("/apps/web/src/") &&
    specifier.startsWith("./") &&
    !specifier.endsWith(".ts") &&
    !specifier.endsWith(".tsx") &&
    !specifier.endsWith(".js") &&
    !specifier.endsWith(".json")
  ) {
    try {
      return await nextResolve(specifier + ".ts", context);
    } catch {
      return nextResolve(specifier, context);
    }
  }
  return nextResolve(specifier, context);
}
`;

register(
  `data:text/javascript;charset=utf-8,${encodeURIComponent(RESOLVE_HOOK_SOURCE)}`,
  import.meta.url,
);

const session = await import("../../apps/web/src/session.ts");
const wallet = await import("../../apps/web/src/wallet.ts");

function makeJsonResponse(status: number, body: unknown, headers?: Record<string, string>) {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "content-type": "application/json",
      ...(headers ?? {}),
    },
  });
}

function buildMockSorobanTxXdr(bytesLen = 72): string {
  const buf = new Uint8Array(bytesLen);
  const view = new DataView(buf.buffer);
  view.setUint32(0, 2, false); // ENVELOPE_TYPE_TX
  view.setUint32(36, 100, false); // fee
  view.setUint32(48, 1, false); // seqNum low word
  return Buffer.from(buf).toString("base64");
}

function buildMockBinaryEvmCall(chainId: bigint, toHex: string, calldataHex: string): string {
  const magic = Buffer.from("EVM/CALL/1\0", "utf8");
  const chainBuf = Buffer.alloc(8);
  chainBuf.writeBigUInt64BE(chainId, 0);
  const toBuf = Buffer.from(toHex.replace(/^0x/, ""), "hex");
  const dataBuf = Buffer.from(calldataHex.replace(/^0x/, ""), "hex");
  const lenBuf = Buffer.alloc(4);
  lenBuf.writeUInt32BE(dataBuf.length, 0);
  return Buffer.concat([magic, chainBuf, toBuf, lenBuf, dataBuf]).toString("base64");
}

describe("E08-E: SessionClient full REST coverage + XDR & EIP-1193 calldata helpers", () => {
  it("dispatches all authenticated /api/v1 endpoints with CSRF & Idempotency-Key", async () => {
    const calls: Array<{
      method: string;
      path: string;
      csrf: string | null;
      idem: string | null;
      body: unknown;
    }> = [];

    const orgId = "00000000-0000-4000-8000-000000000001";
    const treasuryId = "00000000-0000-4000-8000-000000000010";
    const accountId = "00000000-0000-4000-8000-000000000020";
    const policyId = "00000000-0000-4000-8000-000000000030";
    const delegationId = "00000000-0000-4000-8000-000000000040";
    const intentId = "00000000-0000-4000-8000-000000000050";
    const prepId = "00000000-0000-4000-8000-000000000060";
    const digest = "0x" + "ab".repeat(32);
    const walletG = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
    const evmAddr = "0x1212121212121212121212121212121212121212";
    const csrfToken = "0x" + "cc".repeat(32);

    const mockFetch: typeof globalThis.fetch = async (input, init) => {
      const url = new URL(typeof input === "string" ? input : input.toString());
      const hdrs = new Headers(init?.headers);
      const method = (init?.method ?? "GET").toUpperCase();
      const body = init?.body ? JSON.parse(String(init.body)) : null;
      calls.push({
        method,
        path: url.pathname + url.search,
        csrf: hdrs.get("x-orbitra-csrf"),
        idem: hdrs.get("idempotency-key"),
        body,
      });

      if (url.pathname === "/api/v1/auth/verify") {
        return makeJsonResponse(
          200,
          {
            user: { id: orgId, orgId, wallet: walletG, role: "ADMIN", enabled: true },
            expiresAt: "2027-01-01T00:00:00Z",
          },
          { "x-orbitra-csrf": csrfToken }
        );
      }
      if (url.pathname === "/api/v1/capabilities") {
        return makeJsonResponse(200, {
          mode: "TESTNET",
          version: "1.0.0",
          spec: digest,
          webhooks: false,
        });
      }
      if (url.pathname.endsWith("/simulate") || url.pathname.endsWith("/evaluate")) {
        return makeJsonResponse(200, { allowed: true, reasons: [], snapshot: digest });
      }
      if (url.pathname.endsWith("/recovery")) {
        return makeJsonResponse(200, { claims: [], mayRetry: true, mayReclaim: false, reason: "ok" });
      }
      if (url.pathname.endsWith("/reports")) {
        return makeJsonResponse(200, { asOf: "2026-12-18T12:00:00Z", ledger: [], audit: [], next: "END" });
      }
      if (
        url.pathname === "/api/v1/treasuries" && method === "GET" ||
        url.pathname.endsWith("/routes") ||
        url.pathname.endsWith("/accounts") && method === "GET" ||
        url.pathname.endsWith("/balances") ||
        url.pathname.endsWith("/policies") && method === "GET" ||
        url.pathname.endsWith("/delegations") && method === "GET" ||
        url.pathname.endsWith("/intents") && method === "GET" ||
        url.pathname.endsWith("/ledger") ||
        url.pathname.endsWith("/audit-events") ||
        url.pathname.endsWith("/agent-proposals") && method === "GET"
      ) {
        return makeJsonResponse(200, { items: [], next: "END" });
      }
      if (url.pathname.endsWith("/submit") || url.pathname.endsWith("/transactions") || url.pathname.endsWith("/cancel") || method === "DELETE") {
        return makeJsonResponse(202, { id: prepId, accepted: true });
      }
      return makeJsonResponse(200, {
        id: prepId,
        phase: "DISPATCH",
        network: "stellar:testnet",
        signer: walletG,
        unsigned: "Zml4dHVyZQ==",
        digest,
        expiresAt: "2026-12-20T00:00:00Z",
      });
    };

    const client = new session.OrbitraSessionClient({
      baseUrl: "https://orbitra.example.test",
      fetchFn: mockFetch,
    });
    await client.verifySep10Session({
      challengeId: orgId,
      signature: "sig",
      csrfToken,
    });

    await client.listCapabilities();
    await client.listRoutes(undefined, 25);
    await client.listTreasuries();
    await client.createTreasury({ name: "Live Vault", admins: [walletG], operators: [walletG] });
    await client.listAccounts(treasuryId);
    await client.linkAccount(treasuryId, {
      address: evmAddr,
      network: "eip155:11155111",
      proof: { challengeId: orgId, signature: "0xsig" },
    });
    await client.unlinkAccount(treasuryId, accountId);
    await client.listBalances(treasuryId);
    await client.listPolicies(treasuryId);
    await client.createPolicy(treasuryId, {
      rules: {
        start: "2026-12-18T11:00:00Z",
        end: "2026-12-25T12:00:00Z",
        asset: "stellar:testnet/native/XLM",
        routes: ["cctp-stellar-sepolia-usdc-v1"],
        beneficiaries: [evmAddr],
        actions: ["REFERENCE_DEPOSIT"],
        perIntent: "20000000",
        daily: "40000000",
        exposure: "100000000",
        feeCap: "500000",
        nativeCap: "500000",
        minimum: "990000",
        threshold: 1,
        approvers: [walletG],
      },
    });
    await client.simulatePolicy(treasuryId, policyId, {
      treasuryId,
      accountId,
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: "stellar:testnet/native/XLM",
      gross: "10000000",
      beneficiary: evmAddr,
      action: "REFERENCE_DEPOSIT",
    });
    await client.activatePolicy(treasuryId, policyId, { digest });
    await client.revokePolicy(treasuryId, policyId, { digest });
    await client.listDelegations(treasuryId);
    await client.createDelegation(treasuryId, {
      userId: orgId,
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: "stellar:testnet/native/XLM",
      cap: "20000000",
      expiresAt: "2026-12-25T12:00:00Z",
    });
    await client.revokeDelegation(treasuryId, delegationId);
    await client.requestQuote({
      treasuryId,
      accountId,
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: "stellar:testnet/native/XLM",
      gross: "10000000",
      beneficiary: evmAddr,
      action: "REFERENCE_DEPOSIT",
    });
    await client.listIntents(treasuryId);
    await client.createIntent(treasuryId, {
      quoteId: orgId,
      policyId,
      nonce: digest,
    });
    await client.evaluateIntent(intentId, { digest });
    await client.approveIntent(intentId, { digest, approve: true });
    await client.prepareIntent(intentId, { phase: "DISPATCH", digest });
    await client.submitPreparationTransaction({
      preparationId: prepId,
      network: "stellar:testnet",
      txHash: digest,
    });
    await client.cancelIntent(intentId, { reason: "operator cancel" });
    await client.getRecovery(intentId);
    await client.retryIntent(intentId, { digest });
    await client.reclaimIntent(intentId, { digest });
    await client.listLedger(treasuryId);
    await client.listAuditEvents(treasuryId);
    await client.listReports(treasuryId);
    await client.listAgentProposals(treasuryId);
    await client.proposePlan(treasuryId, {
      delegationId,
      accountId,
      beneficiary: evmAddr,
      target: "10000000",
    });
    await client.pauseTreasury(treasuryId, { digest });
    await client.resumeTreasury(treasuryId, { digest });

    const mutCalls = calls.filter(
      (c) => (c.method === "POST" || c.method === "DELETE") && !c.path.startsWith("/api/v1/auth/")
    );
    assert.ok(mutCalls.length >= 16);
    for (const call of mutCalls) {
      assert.equal(call.csrf, csrfToken, `missing CSRF on ${call.method} ${call.path}`);
      assert.ok(call.idem && call.idem.length > 0, `missing Idempotency-Key on ${call.method} ${call.path}`);
    }
    assert.ok(calls.some((c) => c.method === "DELETE" && c.path === `/api/v1/treasuries/${treasuryId}/accounts/${accountId}`));
    assert.ok(calls.some((c) => c.method === "POST" && c.path === `/api/v1/intents/${intentId}/retry`));
    assert.ok(calls.some((c) => c.method === "POST" && c.path === `/api/v1/intents/${intentId}/reclaim`));
    assert.ok(calls.some((c) => c.method === "GET" && c.path.includes("/routes?limit=25")));
  });

  it("parses JSON EIP-1193 calldata, binary EVM/CALL/1, and Soroban XDR envelopes safely", () => {
    const jsonEnvB64 = Buffer.from(
      JSON.stringify({
        network: "eip155:11155111",
        signer: "0x1212121212121212121212121212121212121212",
        contractTarget: "0x1324ee360c5e0b18fc793de9712f3266447da7ba",
        to: "0x1324ee360c5e0b18fc793de9712f3266447da7ba",
        data: "0x12345678" + "aa".repeat(32),
        value: "0x0",
        chainId: "0xaa36a7",
        method: "reclaim",
        digest: "0x" + "11".repeat(32),
      }),
      "utf8"
    ).toString("base64");
    const parsedJson = wallet.parsePreparedEnvelope(jsonEnvB64);
    assert.equal(parsedJson.format, "JSON");
    assert.equal(parsedJson.to, "0x1324ee360c5e0b18fc793de9712f3266447da7ba");
    assert.equal(parsedJson.chainId, "0xaa36a7");
    assert.equal(parsedJson.value, "0x0");
    assert.ok(parsedJson.data?.startsWith("0x12345678"));

    const binaryEvmB64 = buildMockBinaryEvmCall(
      11155111n,
      "0x8fe6b999dc680ccfdd5bf7eb0974218be2542daa",
      "0xdeadbeef" + "00".repeat(32)
    );
    const parsedBin = wallet.parsePreparedEnvelope(binaryEvmB64);
    assert.equal(parsedBin.format, "JSON");
    assert.equal(parsedBin.to, "0x8fe6b999dc680ccfdd5bf7eb0974218be2542daa");
    assert.equal(parsedBin.chainId, "0xaa36a7");
    assert.equal(parsedBin.data, "0xdeadbeef" + "00".repeat(32));

    const validXdrB64 = buildMockSorobanTxXdr();
    assert.equal(wallet.isLikelySorobanTxXdr(validXdrB64), true);
    const parsedXdr = wallet.parsePreparedEnvelope(validXdrB64);
    assert.equal(parsedXdr.format, "XDR");
    assert.equal(parsedXdr.txXdr, validXdrB64);

    for (const nonXdr of [
      Buffer.from("TX:RESERVE:mock:0x01:1", "utf8").toString("base64"),
      Buffer.from("SOROBAN/CCTP/BURN/1\0" + "A".repeat(64), "utf8").toString("base64"),
      "Zml4dHVyZQ==",
    ]) {
      assert.equal(wallet.isLikelySorobanTxXdr(nonXdr), false);
    }
  });

  it("dispatches all 8 R3 routes, rotates CSRF on selectOrganization, and preserves SUBMISSION_UNKNOWN 502", async () => {
    const orgA = "00000000-0000-4000-8000-000000000001";
    const orgB = "00000000-0000-4000-8000-000000000002";
    const treasuryId = "00000000-0000-4000-8000-000000000010";
    const inviteId = "00000000-0000-4000-8000-000000000020";
    const prepId = "00000000-0000-4000-8000-000000000030";
    const walletG = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
    const digest = "0x" + "11".repeat(32);
    const csrf1 = "0x" + "aa".repeat(32);
    const csrf2 = "0x" + "bb".repeat(32);
    const seen: Array<{ method: string; path: string; csrf: string | null; idem: string | null }> = [];

    const mockFetch: typeof globalThis.fetch = async (input, init) => {
      const url = new URL(typeof input === "string" ? input : input.toString());
      const hdrs = new Headers(init?.headers);
      const method = (init?.method ?? "GET").toUpperCase();
      seen.push({
        method,
        path: url.pathname,
        csrf: hdrs.get("x-orbitra-csrf"),
        idem: hdrs.get("idempotency-key"),
      });

      if (url.pathname === "/api/v1/auth/select-organization") {
        return makeJsonResponse(
          200,
          {
            user: { id: orgB, orgId: orgB, wallet: walletG, role: "OPERATOR", enabled: true },
            expiresAt: "2027-01-01T00:00:00Z",
          },
          { "x-orbitra-csrf": csrf2 }
        );
      }
      if (url.pathname.endsWith("/members")) {
        return makeJsonResponse(200, { items: [] });
      }
      if (url.pathname.endsWith("/invitations") && method === "GET") {
        return makeJsonResponse(200, { items: [] });
      }
      if (url.pathname.endsWith("/invitations") && method === "POST") {
        return makeJsonResponse(201, {
          invitation: {
            id: inviteId,
            orgId: orgB,
            wallet: walletG,
            role: "OPERATOR",
            expiresAt: "2026-12-20T00:00:00Z",
            usedAt: null,
            revokedAt: null,
            createdAt: "2026-12-19T00:00:00Z",
          },
          token: "0x" + "99".repeat(32),
        });
      }
      if (url.pathname.endsWith(`/invitations/${inviteId}`) && method === "DELETE") {
        return makeJsonResponse(200, {
          id: inviteId,
          orgId: orgB,
          wallet: walletG,
          role: "OPERATOR",
          expiresAt: "2026-12-20T00:00:00Z",
          usedAt: null,
          revokedAt: "2026-12-19T01:00:00Z",
          createdAt: "2026-12-19T00:00:00Z",
        });
      }
      if (url.pathname === `/api/v1/preparations/${prepId}` && method === "GET") {
        return makeJsonResponse(200, {
          id: prepId,
          orgId: orgB,
          treasuryId,
          subjectId: treasuryId,
          phase: "APPROVE",
          network: "stellar:testnet",
          signer: walletG,
          unsigned: buildMockSorobanTxXdr(),
          digest,
          status: "PREPARED",
          expiresAt: "2026-12-19T02:00:00Z",
          txHash: null,
          closed: false,
        });
      }
      if (url.pathname === `/api/v1/preparations/${prepId}/broadcast`) {
        return makeJsonResponse(502, {
          preparationId: prepId,
          txHash: digest,
          status: "SUBMISSION_UNKNOWN",
          rpcStatus: null,
          nextStep: "Do not send again. Checking the original transaction.",
        });
      }
      if (url.pathname === `/api/v1/treasuries/${treasuryId}/funding/prepare`) {
        return makeJsonResponse(200, {
          id: prepId,
          phase: "APPROVE",
          network: "stellar:testnet",
          signer: walletG,
          unsigned: buildMockSorobanTxXdr(),
          digest,
          expiresAt: "2026-12-19T02:00:00Z",
        });
      }
      throw new Error(`Unexpected R3 request ${method} ${url.pathname}`);
    };

    const client = new session.OrbitraSessionClient({
      baseUrl: "https://orbitra.example.test",
      fetchFn: mockFetch,
      storage: null,
      csrf: csrf1,
    });

    const switched = await client.selectOrganization(orgB);
    assert.equal(switched.user.orgId, orgB);
    assert.equal(client.getCsrfToken(), csrf2);
    await client.listOrgMembers(orgB);
    await client.listOrgInvitations(orgB);
    const created = await client.createOrgInvitation(orgB, {
      wallet: walletG,
      role: "OPERATOR",
      expiresAt: "2026-12-20T00:00:00Z",
    });
    assert.equal(created.invitation.id, inviteId);
    const revoked = await client.revokeOrgInvitation(orgB, inviteId);
    assert.ok(revoked.revokedAt);
    const detail = await client.getPreparation(prepId);
    assert.equal(detail.id, prepId);
    const bcast = await client.broadcastPreparation(prepId, {
      signedTxXdr: buildMockSorobanTxXdr(),
      network: "stellar:testnet",
    });
    assert.equal(bcast.httpStatus, 502);
    assert.equal(bcast.result.status, "SUBMISSION_UNKNOWN");
    assert.ok(bcast.result.nextStep?.includes("Do not send again."));
    const prep = await client.prepareFunding(treasuryId, {
      network: "stellar:testnet",
      asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5",
      amount: "10000000",
      signer: walletG,
    });
    assert.equal(prep.id, prepId);

    assert.equal(seen[0].csrf, csrf1);
    assert.equal(seen.length, 8);
    assert.equal(seen[3].csrf, csrf2);
    assert.ok(seen[3].idem && seen[4].idem && seen[6].idem && seen[7].idem);
  });

  it("dispatches R3 self-service register and invite-accept auth routes and captures CSRF", async () => {
    const orgId = "00000000-0000-4000-8000-000000000099";
    const walletG = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
    const chId = "00000000-0000-4000-8000-000000000088";
    const csrfReg = "0x" + "dd".repeat(32);
    const csrfInv = "0x" + "ee".repeat(32);
    const paths: string[] = [];

    const mockFetch: typeof globalThis.fetch = async (input) => {
      const url = new URL(typeof input === "string" ? input : input.toString());
      paths.push(url.pathname);
      if (url.pathname === "/api/v1/auth/register/challenge" || url.pathname === "/api/v1/auth/invitations/challenge") {
        return makeJsonResponse(200, { id: chId, payload: "AAAA", expiresAt: "2027-01-01T00:00:00Z" });
      }
      if (url.pathname === "/api/v1/auth/register/verify") {
        return makeJsonResponse(
          201,
          { user: { id: orgId, orgId, wallet: walletG, role: "ADMIN", enabled: true }, expiresAt: "2027-01-01T00:00:00Z" },
          { "x-orbitra-csrf": csrfReg }
        );
      }
      if (url.pathname === "/api/v1/auth/invitations/accept") {
        return makeJsonResponse(
          200,
          { user: { id: orgId, orgId, wallet: walletG, role: "OPERATOR", enabled: true }, expiresAt: "2027-01-01T00:00:00Z" },
          { "x-orbitra-csrf": csrfInv }
        );
      }
      throw new Error(`Unexpected auth route ${url.pathname}`);
    };

    const client = new session.OrbitraSessionClient({
      baseUrl: "https://orbitra.example.test",
      fetchFn: mockFetch,
      storage: null,
    });
    await client.registerChallenge({ wallet: walletG, orgName: "New Org" });
    const reg = await client.registerVerify({ challengeId: chId, signature: "SIG", orgName: "New Org" });
    assert.equal(reg.user.role, "ADMIN");
    assert.equal(client.getCsrfToken(), csrfReg);

    await client.inviteChallenge({ orgId, wallet: walletG, inviteToken: "0x" + "12".repeat(32) });
    const acc = await client.inviteAccept({ challengeId: chId, signature: "SIG" });
    assert.equal(acc.user.role, "OPERATOR");
    assert.equal(client.getCsrfToken(), csrfInv);
    assert.deepEqual(paths, [
      "/api/v1/auth/register/challenge",
      "/api/v1/auth/register/verify",
      "/api/v1/auth/invitations/challenge",
      "/api/v1/auth/invitations/accept",
    ]);
  });

  it("polls HTTP 202 SUBMITTED preparations until FINALIZED without triggering SUBMISSION_UNKNOWN", async () => {
    const prepId = "00000000-0000-4000-8000-000000000077";
    const txHash = `0x${"ab".repeat(32)}`;
    let pollCalls = 0;
    const progressMessages: string[] = [];

    const finalized = await wallet.resolveBroadcastOutcome(
      {
        getPreparation: async () => {
          pollCalls += 1;
          return { status: pollCalls >= 2 ? "FINALIZED" : "SUBMITTED" };
        },
      },
      prepId,
      {
        httpStatus: 202,
        result: { txHash, status: "SUBMITTED", rpcStatus: "PENDING", nextStep: null },
      },
      {
        maxPolls: 4,
        pollIntervalMs: 0,
        onProgress: (msg: string) => progressMessages.push(msg),
      }
    );
    assert.equal(finalized.outcome, "CONFIRMED");
    assert.equal(finalized.txHash, txHash);
    assert.equal(pollCalls, 2);
    assert.equal(progressMessages.length, 1);

    const stillSubmitted = await wallet.resolveBroadcastOutcome(
      { getPreparation: async () => ({ status: "SUBMITTED" }) },
      prepId,
      {
        httpStatus: 202,
        result: { txHash, status: "SUBMITTED", rpcStatus: "PENDING", nextStep: null },
      },
      { maxPolls: 2, pollIntervalMs: 0 }
    );
    assert.equal(stillSubmitted.outcome, "CONFIRMED");

    await assert.rejects(
      () =>
        wallet.resolveBroadcastOutcome(
          { getPreparation: async () => ({ status: "SUBMISSION_UNKNOWN" }) },
          prepId,
          {
            httpStatus: 202,
            result: { txHash, status: "SUBMITTED", rpcStatus: "PENDING", nextStep: null },
          },
          { maxPolls: 2, pollIntervalMs: 0 }
        ),
      (err: { code?: string }) => err.code === "SUBMISSION_UNKNOWN"
    );

    assert.equal(wallet.isPreparationClosedByBroadcast("TESTNET", "stellar:testnet"), true);
    assert.equal(wallet.isPreparationClosedByBroadcast("TESTNET", "eip155:11155111"), false);
    assert.equal(wallet.isPreparationClosedByBroadcast("LOCAL", "stellar:testnet"), false);
  });
});

describe("A85 ledger, audit and public verification", async () => {
  const c = await import("../../apps/web/src/client.ts");
  const H = (n: number) => "0x" + n.toString(16).padStart(64, "0");
  const A = "stellar:testnet/classic/USDC-G";
  const entry = (n: number, debit: string, credit: string, amount: string, evidenceId = H(9), asset = A) =>
    ({ id: "00000000-0000-4000-8000-00000000000" + n, orgId: "o", treasuryId: "t", asset, debit, credit, amount, evidenceId, postingKey: H(n), occurredAt: "2026-12-18T12:00:00Z" }) as never;
  const leg = (o: object = {}) =>
    ({ legId: H(1), beneficiary: "GBENEFICIARY", net: "1000000", scale: 7, asset: A, state: "APPLIED", factId: H(7), finality: "FINAL", attempt: 1, ...o }) as never;
  const rec = (o: object = {}) =>
    ({ version: "1", intentId: "i", digest: H(2), policyDigest: H(3), manifestDigest: H(4), buildDigest: H(5), legs: [leg()], feeAtoms: "0", sponsorAtoms: "0", reconciliation: "MATCHED", ...o }) as never;
  const NOW = Date.parse("2026-12-18T12:05:00Z");
  const ASOF = "2026-12-18T12:00:00Z";
  const v = (receipt: never, ledger: never[] = [entry(1, "deposit", "claim", "1000000", H(7))]) =>
    c.verifyBundle({ receipt, ledger, manifestDigest: H(4), nowMs: NOW, asOf: ASOF });

  it("EVD-02 flags a missing beneficiary, event or finality, and an empty leg list", () => {
    assert.equal(c.receiptCompleteness(rec()).length, 0);
    assert.equal(c.receiptCompleteness({ legs: [] }).length, 1);
    assert.match(c.receiptCompleteness({ legs: [leg({ beneficiary: "" })] } as never)[0], /beneficiary/);
    assert.match(c.receiptCompleteness({ legs: [leg({ factId: undefined })] } as never)[0], /event/);
    assert.match(c.receiptCompleteness({ legs: [leg({ finality: undefined })] } as never)[0], /finality/);
  });

  it("EVD-01 separates complete, incomplete, conflict and stale; no completion without all FINAL", () => {
    assert.deepEqual(v(rec()), { verdict: "COMPLETE", completed: true, reasons: [] });
    assert.equal(v(rec({ legs: [leg({ finality: "PROVISIONAL" })] })).completed, false);
    assert.equal(v(rec(), []).verdict, "INCOMPLETE"); // missing ledger event
    assert.equal(v(rec({ reconciliation: "CONFLICT" })).verdict, "CONFLICT");
    assert.equal(v(rec(), [entry(1, "deposit", "claim", "999", H(7))]).verdict, "CONFLICT");
    const stale = c.verifyBundle({ receipt: rec(), ledger: [entry(1, "deposit", "claim", "1000000", H(7))], manifestDigest: H(8), nowMs: NOW, asOf: ASOF });
    assert.equal(stale.verdict, "STALE");
    assert.equal(stale.completed, false);
    const old = c.verifyBundle({ receipt: rec(), ledger: [entry(1, "deposit", "claim", "1000000", H(7))], manifestDigest: H(4), nowMs: NOW + 3600_000, asOf: ASOF });
    assert.equal(old.verdict, "STALE");
  });

  it("RISK-01 100 observed, 20 held, 10 in flight gives 80 uncommitted, counted once", () => {
    const e = c.exposureBreakdown({ observed: 100n, reserved: 20n, inFlight: 10n, unresolved: 0n, settled: 0n, recovered: 0n });
    assert.equal(e.uncommitted, 80n);
    assert.throws(() => c.exposureBreakdown({ observed: 5n, reserved: 6n, inFlight: 0n, unresolved: 0n, settled: 0n, recovered: 0n }), RangeError);
    const fromLedger = c.exposureFromLedger(
      [entry(1, "opening", "free", "80"), entry(2, "free", "held", "20"), entry(3, "free", "transit", "10"), entry(2, "free", "held", "20")],
      A,
    );
    assert.equal(fromLedger.reserved, 20n); // duplicate posting key counted once
    assert.equal(fromLedger.inFlight, 10n);
  });

  it("B2B-15 journal balances per asset, keeps assets apart, flags duplicates and stale snapshots", () => {
    const other = "eip155:11155111/erc20/0xabc";
    const j = c.buildJournalExport(
      [entry(1, "deposit", "claim", "995000", H(7), other), entry(2, "fees", "bridge", "5000", H(7), other), entry(3, "free", "held", "7"), entry(3, "free", "held", "7")],
      ASOF,
      NOW + 3600_000,
    );
    assert.equal(j.assets.length, 2);
    assert.ok(j.assets.every((a) => a.balanced));
    assert.equal(j.assets.find((a) => a.asset === other)?.fees, "5000");
    assert.deepEqual(j.duplicatePostingKeys, [H(3)]);
    assert.equal(j.stale, true);
    assert.equal(j.verifiedOffline, false);
    assert.equal(c.buildJournalExport([], ASOF, NOW).stale, false);
  });

  it("snapshot digest ignores key order and changes with content; audit chain break found", async () => {
    assert.equal(await c.snapshotDigest({ a: 1, b: [2, { c: 3, d: 4 }] }), await c.snapshotDigest({ b: [2, { d: 4, c: 3 }], a: 1 }));
    assert.notEqual(await c.snapshotDigest({ a: 1 }), await c.snapshotDigest({ a: 2 }));
    const ev = (d: string, p: string) => ({ digest: d, previous: p }) as never;
    assert.equal(c.auditChainBreak([ev(H(1), H(0)), ev(H(2), H(1)), ev(H(3), H(2))]), -1);
    assert.equal(c.auditChainBreak([ev(H(1), H(0)), ev(H(2), H(9))]), 1);
  });

  it("EVD-13 public share drops private fields; revoked, offline and error never read as shown", async () => {
    const red = c.redactSharedProjection({ status: "VERIFIED", scope: "RECEIPT", asset: A, verifiedAt: "t", invoice: "INV-1042", wallet: "G123", link: "https://x" } as never);
    assert.deepEqual(red, { status: "VERIFIED", scope: "RECEIPT", verifiedAt: "t" }); // no amount consent: asset hidden too
    assert.ok(!JSON.stringify(red).includes("INV-1042"));
    const res = (status: number, body: unknown = {}) => (async () => new Response(JSON.stringify(body), { status })) as unknown as typeof fetch;
    assert.equal((await c.verifyPublicShare(res(200, { status: "VERIFIED", scope: "RECEIPT", amount: "5", wallet: "G1" }), "r", "t")).kind, "SHOWN");
    assert.equal((await c.verifyPublicShare(res(403), "r", "t")).kind, "DENIED");
    assert.equal((await c.verifyPublicShare(res(410), "r", "t")).kind, "DENIED");
    assert.equal((await c.verifyPublicShare(res(500), "r", "t")).kind, "ERROR");
    assert.equal((await c.verifyPublicShare((async () => { throw new TypeError("offline"); }) as unknown as typeof fetch, "r", "t")).kind, "OFFLINE");
  });
});

describe("B08/C04 screen services", async () => {
  const c = await import("../../apps/web/src/client.ts");

  it("times and line inputs are strict", () => {
    assert.equal(c.epochSeconds("2026-12-31T00:00:00Z"), 1798675200);
    assert.throws(() => c.epochSeconds("2026-12-31T00:00:00+05:30"));
    assert.deepEqual(c.parseLines("a,1\n\nb,2,3\n", ["id", "amount", "threshold"], 1), [{ id: "a", amount: "1" }, { id: "b", amount: "2", threshold: "3" }]);
    for (const bad of ["", "a", "a,,1", "a,1,2,3"]) assert.throws(() => c.parseLines(bad, ["id", "amount", "threshold"], 1));
  });

  it("an unknown outcome reuses its key; a refusal does not; no reply is invented", async () => {
    const keys: (string | null)[] = [];
    let status = 503;
    const client = new session.OrbitraSessionClient({
      baseUrl: "https://app.example",
      origin: "https://app.example",
      csrf: "x",
      storage: null,
      fetchFn: (async (_u: string, init: RequestInit) => {
        keys.push(new Headers(init.headers).get("Idempotency-Key"));
        return makeJsonResponse(status, status < 300 ? { id: "d1" } : { code: "STATE_CONFLICT", message: "m" });
      }) as unknown as typeof fetch,
    });
    const call = () => c.tradeService.dispute(client, "t1", "a1", "why");
    await assert.rejects(call(), (e) => c.isOutcomeUnknown(e));
    await assert.rejects(call());
    status = 409;
    await assert.rejects(call(), (e) => !c.isOutcomeUnknown(e));
    status = 201;
    assert.equal((await call()).id, "d1");
    assert.equal(keys[0], keys[1]);
    assert.equal(keys[1], keys[2]);
    assert.notEqual(keys[2], keys[3]);
  });
});

describe("B01/B02/B03/B07 screen helpers", async () => {
  const { buildBody, factView, idempotencyKeys, r4Failure } = await import("../../apps/web/src/r4.ts");

  it("never shows an unobserved fact as a value", () => {
    const v = factView({ status: "UNKNOWN", value: null, ledger: null, observedAt: null, reason: "NO_OBSERVER", lastObserved: { atLeast: "5" } });
    assert.equal(v.text, "Unknown");
    assert.match(v.detail, /NO_OBSERVER; last observed \(not current\)/);
    assert.equal(factView({ ...v, status: "OBSERVED", value: ["GA", "GB"], ledger: "9", observedAt: "t", reason: null, lastObserved: null }).text, "GA, GB");
    assert.doesNotMatch(v.detail, /[{}"]/);
  });

  it("treats lost and 5xx responses as unknown, not refused", () => {
    assert.equal(r4Failure(new Error("network")).kind, "unknown");
    assert.equal(r4Failure({ status: 503 }).kind, "unknown");
    assert.equal(r4Failure({ status: 409 }).kind, "refused");
    assert.equal(r4Failure({ status: 404 }).kind, "notfound");
    assert.equal(r4Failure({ status: 403 }).kind, "forbidden");
  });

  it("reuses the idempotency key only while the outcome is unknown", () => {
    let n = 0;
    const keys = idempotencyKeys(() => `k${++n}`);
    assert.equal(keys.for("a"), "k1");
    keys.settle("a", r4Failure({ status: 503 }));
    assert.equal(keys.for("a"), "k1");
    assert.equal(keys.for("b"), "k2");
    keys.settle("a");
    assert.equal(keys.for("a"), "k3");
  });

  it("builds typed bodies and rejects bad input", () => {
    const fields = [
      { name: "t", label: "T", type: "int" as const },
      { name: "l", label: "L", type: "list" as const },
      { name: "o", label: "O", optional: true },
    ];
    assert.deepEqual(buildBody(fields, { t: "2", l: "a, b\nc" }), { t: 2, l: ["a", "b", "c"] });
    assert.throws(() => buildBody(fields, { t: "1.5", l: "a" }), /whole number/);
    assert.throws(() => buildBody(fields, { t: "1" }), /required/);
    assert.throws(() => buildBody([{ name: "j", label: "J", type: "json" }], { j: "{" }), /valid JSON/);
  });
});
