import { Orbitra, OrbitraError, getResponseStatus, pollIntent } from "../../packages/sdk/src/index.ts";

const UUID_ORG = "00000000-0000-4000-8000-000000000001";
const UUID_TREASURY = "00000000-0000-4000-8000-000000000001";
const UUID_ACCOUNT = "00000000-0000-4000-8000-000000000001";
const UUID_POLICY = "00000000-0000-4000-8000-000000000001";
const UUID_DELEGATION = "00000000-0000-4000-8000-000000000001";
const UUID_AGENT = "00000000-0000-4000-8000-000000000010";
const UUID_QUOTE = "00000000-0000-4000-8000-000000000001";
const UUID_INTENT = "00000000-0000-4000-8000-000000000777";
const HASH_SPEC = `0x${"11".repeat(32)}`;
const HASH_DIGEST = `0x${"ab".repeat(32)}`;
const HASH_NONCE = `0x${"cd".repeat(32)}`;
const CSRF_TOKEN = `0x${"ef".repeat(32)}`;

const STELLAR_USDC = "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const SEPOLIA_USDC = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const SEPOLIA_BEN = "0x1212121212121212121212121212121212121212";

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function createLocalClient(initialPollStep: number, targetIntentId: string): Orbitra {
  let pollStep = initialPollStep;

  const fixtureFetch: typeof globalThis.fetch = async (input, init) => {
    const url = new URL(typeof input === "string" ? input : input.toString());
    const method = (init?.method ?? "GET").toUpperCase();

    if (method === "GET" && url.pathname === "/readyz") {
      return jsonResponse(200, { status: "OK", checkedAt: "2026-12-18T12:00:00Z" });
    }
    if (method === "GET" && url.pathname === "/api/v1/capabilities") {
      return jsonResponse(200, {
        mode: "LOCAL",
        version: "1.0.0",
        spec: HASH_SPEC,
        webhooks: false,
      });
    }
    if (method === "GET" && url.pathname === "/api/v1/routes") {
      return jsonResponse(200, {
        items: [
          {
            route: "cctp-stellar-sepolia-usdc-v1",
            source: "stellar:testnet",
            destination: "eip155:11155111",
            asset: STELLAR_USDC,
            destinationAsset: SEPOLIA_USDC,
            actions: ["REFERENCE_DEPOSIT"],
            evidence: "DOC_VERIFIED",
            available: true,
            reason: "Fixture CCTP route enabled",
            checkedAt: "2026-12-18T12:00:00Z",
          },
        ],
        next: "END",
      });
    }
    if (method === "POST" && url.pathname === "/api/v1/quotes") {
      return jsonResponse(201, {
        id: UUID_QUOTE,
        orgId: UUID_ORG,
        treasuryId: UUID_TREASURY,
        accountId: UUID_ACCOUNT,
        route: "cctp-stellar-sepolia-usdc-v1",
        asset: STELLAR_USDC,
        gross: "10000000",
        beneficiary: SEPOLIA_BEN,
        action: "REFERENCE_DEPOSIT",
        destinationAsset: SEPOLIA_USDC,
        fee: "5000",
        feeCap: "10000",
        nativeAsset: "stellar:testnet/native",
        nativeCap: "100000",
        minimum: "990000",
        expiresAt: "2026-12-18T12:15:00Z",
        snapshot: "fixture-snapshot-r21",
      });
    }
    if (method === "POST" && url.pathname === `/api/v1/treasuries/${UUID_TREASURY}/agent-proposals`) {
      return jsonResponse(201, {
        id: UUID_QUOTE,
        orgId: UUID_ORG,
        treasuryId: UUID_TREASURY,
        delegationId: UUID_DELEGATION,
        quoteId: UUID_QUOTE,
        reason: "Fixture deficit",
        snapshot: HASH_SPEC,
        target: "10000000",
        createdAt: "2026-12-18T12:00:00Z",
      });
    }
    if (method === "POST" && url.pathname === `/api/v1/treasuries/${UUID_TREASURY}/intents`) {
      return jsonResponse(201, {
        id: targetIntentId,
        orgId: UUID_ORG,
        treasuryId: UUID_TREASURY,
        quoteId: UUID_QUOTE,
        policyId: UUID_POLICY,
        proposerId: UUID_AGENT,
        nonce: HASH_NONCE,
        digest: HASH_DIGEST,
        deadline: "2026-12-18T12:15:00Z",
        status: "DRAFT",
        revision: 1,
      });
    }
    if (method === "GET" && url.pathname === `/api/v1/intents/${targetIntentId}`) {
      pollStep += 1;
      const status = pollStep === 1 ? "ACTION_PENDING" : "COMPLETED";
      const revision = pollStep === 1 ? 2 : 3;
      return jsonResponse(200, {
        id: targetIntentId,
        orgId: UUID_ORG,
        treasuryId: UUID_TREASURY,
        quoteId: UUID_QUOTE,
        policyId: UUID_POLICY,
        proposerId: UUID_AGENT,
        nonce: HASH_NONCE,
        digest: HASH_DIGEST,
        deadline: "2026-12-18T12:15:00Z",
        status,
        revision,
      });
    }
    if (method === "GET" && url.pathname === `/api/v1/intents/${targetIntentId}/timeline`) {
      return jsonResponse(200, {
        items: [
          {
            id: targetIntentId,
            orgId: UUID_ORG,
            subjectId: targetIntentId,
            machine: "action",
            prior: "ACTION_PENDING",
            next: "COMPLETED",
            actor: "INDEXER",
            type: "orbitra.action.completed.v1",
            revision: 3,
            evidenceId: HASH_SPEC,
            attempt: 1,
            effectiveAt: "2026-12-18T12:00:40Z",
            observedAt: "2026-12-18T12:00:40Z",
          },
        ],
        next: "END",
      });
    }
    if (method === "GET" && url.pathname === `/api/v1/intents/${targetIntentId}/receipt`) {
      return jsonResponse(200, {
        id: targetIntentId,
        orgId: UUID_ORG,
        intentId: targetIntentId,
        messageId: HASH_DIGEST,
        txId: HASH_SPEC,
        asset: SEPOLIA_USDC,
        actual: "995000",
        fee: "5000",
        beneficiary: SEPOLIA_BEN,
        observedAt: "2026-12-18T12:00:40Z",
      });
    }
    if (method === "GET" && url.pathname === `/api/v1/intents/${targetIntentId}/recovery`) {
      return jsonResponse(200, {
        claims: [],
        mayRetry: false,
        mayReclaim: false,
        reason: "Terminal action completed on Sepolia receiver",
      });
    }
    return jsonResponse(404, {
      code: "NOT_FOUND",
      message: `Unhandled route ${method} ${url.pathname}`,
      nextStep: "Verify fixture path.",
      retryable: false,
      traceId: UUID_ORG,
    });
  };

  return new Orbitra({
    baseUrl: "http://127.0.0.1:8080",
    csrf: CSRF_TOKEN,
    fetch: fixtureFetch,
  });
}

function createResolvedClient(
  initialPollStep: number,
  targetIntentId: string,
): { client: Orbitra; isLive: boolean; baseUrl: string } {
  const apiUrl = process.env.ORBITRA_API_URL?.trim();
  if (apiUrl) {
    const cookie = process.env.ORBITRA_SESSION_COOKIE?.trim();
    const csrf = (process.env.ORBITRA_CSRF_TOKEN?.trim() || CSRF_TOKEN) as `0x${string}`;
    const customFetch: typeof globalThis.fetch = async (input, init) => {
      const headers = new Headers(init?.headers);
      if (cookie && !headers.has("cookie")) {
        headers.set("cookie", cookie);
      }
      return globalThis.fetch(input, { ...init, headers });
    };
    return {
      client: new Orbitra({
        baseUrl: apiUrl,
        csrf,
        fetch: customFetch,
      }),
      isLive: true,
      baseUrl: apiUrl,
    };
  }
  return {
    client: createLocalClient(initialPollStep, targetIntentId),
    isLive: false,
    baseUrl: "http://127.0.0.1:8080",
  };
}

async function runHealth(): Promise<void> {
  const { client, isLive, baseUrl } = createResolvedClient(0, UUID_INTENT);
  const ready = await client.ready();
  const caps = await client.capabilities();
  console.log(
    JSON.stringify({
      command: "health",
      live: isLive,
      baseUrl,
      readyStatus: getResponseStatus(ready) ?? 200,
      mode: caps.mode,
      version: caps.version,
      spec: caps.spec,
    }),
  );
}

async function runRoutes(): Promise<void> {
  const { client, isLive, baseUrl } = createResolvedClient(0, UUID_INTENT);
  const page = await client.routes({ query: { limit: 20 } });
  console.log(
    JSON.stringify({
      command: "routes",
      live: isLive,
      baseUrl,
      count: page.items.length,
      routes: page.items.map((item) => ({
        route: item.route,
        available: item.available,
        evidence: item.evidence,
      })),
    }),
  );
}

async function runQuickstart(proposed = false): Promise<void> {
  let fakeNowMs = 1_797_595_200_000;
  const { client, isLive, baseUrl } = createResolvedClient(0, UUID_INTENT);

  const ready = await client.ready();
  const caps = await client.capabilities();

  const treasuryId = process.env.ORBITRA_TREASURY_ID?.trim();
  const accountId = process.env.ORBITRA_ACCOUNT_ID?.trim();
  const policyId = process.env.ORBITRA_POLICY_ID?.trim();
  const sessionCookie = process.env.ORBITRA_SESSION_COOKIE?.trim();
  // A live reference deposit pays only a Sepolia wallet your organization linked by signing in with it.
  const beneficiary = process.env.ORBITRA_BENEFICIARY?.trim();
  if (isLive && (!treasuryId || !accountId || !policyId || !sessionCookie || !beneficiary)) {
    const routesPage = await client.routes({ query: { limit: 20 } });
    console.log(
      JSON.stringify({
        command: "quickstart",
        live: true,
        readOnly: true,
        baseUrl,
        mode: caps.mode,
        readyStatus: getResponseStatus(ready) ?? 200,
        routesCount: routesPage.items.length,
        note: "Set ORBITRA_TREASURY_ID, ORBITRA_ACCOUNT_ID, ORBITRA_POLICY_ID, ORBITRA_SESSION_COOKIE, and ORBITRA_BENEFICIARY (a linked Sepolia wallet) to submit live intents",
      }),
    );
    return;
  }

  const targetTreasury = treasuryId || UUID_TREASURY;
  const targetAccount = accountId || UUID_ACCOUNT;
  const targetPolicy = policyId || UUID_POLICY;
  const targetBeneficiary = beneficiary || SEPOLIA_BEN;

  const quoteIdem = isLive ? crypto.randomUUID() : "11111111-1111-4111-8111-111111111111";
  const intentIdem = isLive ? crypto.randomUUID() : "22222222-2222-4222-8222-222222222222";
  const intentNonce = isLive
    ? `0x${Array.from(crypto.getRandomValues(new Uint8Array(32)), (b) => b.toString(16).padStart(2, "0")).join("")}`
    : HASH_NONCE;

  // `proposal`: an agent delegation asks the service for the amount; its quote feeds the intent.
  const delegationId = process.env.ORBITRA_DELEGATION_ID?.trim() || (isLive ? "" : UUID_DELEGATION);
  if (proposed && !delegationId) {
    throw new Error("Set ORBITRA_DELEGATION_ID to run a live proposal");
  }
  const proposal = proposed
    ? await client.propose({
        path: { treasuryId: targetTreasury },
        headers: { "Idempotency-Key": quoteIdem },
        body: {
          delegationId,
          accountId: targetAccount,
          beneficiary: targetBeneficiary,
          target: "10000000",
        },
      })
    : undefined;
  const quote = proposed
    ? undefined
    : await client.quote({
        headers: { "Idempotency-Key": quoteIdem },
        body: {
          treasuryId: targetTreasury,
          accountId: targetAccount,
          route: "cctp-stellar-sepolia-usdc-v1",
          asset: STELLAR_USDC,
          gross: "10000000",
          beneficiary: targetBeneficiary,
          action: "REFERENCE_DEPOSIT",
        },
      });
  const quoteId = proposal?.quoteId ?? quote!.id;

  const intent = await client.createIntent({
    path: { treasuryId: targetTreasury },
    headers: { "Idempotency-Key": intentIdem },
    body: {
      quoteId,
      policyId: targetPolicy,
      nonce: intentNonce,
    },
  });

  if (isLive && intent.status === "AWAITING_APPROVAL") {
    console.log(
      JSON.stringify({
        mode: caps.mode,
        readyStatus: getResponseStatus(ready) ?? 200,
        intentId: intent.id,
        status: intent.status,
        nextStep: "Approve intent and run inspect with ORBITRA_INTENT_ID",
      })
    );
    return;
  }

  const snapshot = await pollIntent(client, {
    intentId: intent.id,
    fetchReceipt: true,
    ...(isLive
      ? {}
      : {
          nowMs: () => fakeNowMs,
          sleep: async (ms: number) => {
            fakeNowMs += ms;
          },
        }),
  });

  if (!snapshot.intent || snapshot.stopReason !== "TERMINAL") {
    throw new Error(`Expected TERMINAL poll snapshot, got ${snapshot.stopReason}`);
  }
  if (!snapshot.receipt || !("actual" in snapshot.receipt)) {
    throw new Error("Expected finalized Receipt in poll snapshot");
  }

  // A receipt counts only if it matches what this caller asked for. A proposal returns no quote,
  // so the fee cap and minimum are checked on the quoted path only.
  const receipt = snapshot.receipt;
  const verified =
    snapshot.intent.status === "COMPLETED" &&
    receipt.intentId === intent.id &&
    receipt.asset === SEPOLIA_USDC &&
    receipt.beneficiary.toLowerCase() === targetBeneficiary.toLowerCase() &&
    (!quote || (BigInt(receipt.actual) >= BigInt(quote.minimum) && BigInt(receipt.fee) <= BigInt(quote.feeCap)));
  if (!verified) {
    throw new OrbitraError(409, {
      code: "STATE_CONFLICT",
      message: `Receipt does not verify; intent is ${snapshot.intent.status}.`,
      nextStep: `Run inspect ${intent.id} before retrying.`,
      retryable: false,
      traceId: UUID_ORG,
    });
  }

  const summary = {
    verified,
    mode: caps.mode,
    readyStatus: getResponseStatus(ready) ?? 200,
    intentId: snapshot.intent.id,
    status: snapshot.intent.status,
    asset: snapshot.receipt.asset,
    gross: quote?.gross ?? proposal!.target,
    actual: snapshot.receipt.actual,
    fee: snapshot.receipt.fee,
    beneficiary: snapshot.receipt.beneficiary,
  };
  console.log(JSON.stringify(summary));
}

async function runInspect(intentId: string): Promise<void> {
  const { client } = createResolvedClient(2, intentId);
  const intent = await client.intent({ path: { intentId } });
  const timeline = await client.timeline({ path: { intentId }, query: { limit: 20 } });
  const receipt = await client.receipt({ path: { intentId } });
  const recovery = await client.recovery({ path: { intentId } });

  const actual = "actual" in receipt ? receipt.actual : "pending";
  const fee = "fee" in receipt ? receipt.fee : "0";

  console.log(
    JSON.stringify({
      command: "inspect",
      intentId: intent.id,
      status: intent.status,
      revision: intent.revision,
      timelineCount: timeline.items.length,
      actual,
      fee,
      mayRetry: recovery.mayRetry,
      mayReclaim: recovery.mayReclaim,
      reason: recovery.reason,
    }),
  );
}

const cliArgs = process.argv.slice(2);
try {
  if (cliArgs[0] === "health" || cliArgs.includes("--health")) {
    await runHealth();
  } else if (cliArgs[0] === "routes" || cliArgs.includes("--routes")) {
    await runRoutes();
  } else if (cliArgs[0] === "inspect" || cliArgs.includes("--inspect")) {
    const targetIntentId = cliArgs[1] && !cliArgs[1].startsWith("-") ? cliArgs[1] : UUID_INTENT;
    await runInspect(targetIntentId);
  } else if (cliArgs[0] === "proposal") {
    await runQuickstart(true);
  } else {
    await runQuickstart();
  }
} catch (error) {
  // Typed failure: branch on `code` and `retryable`, never on the message text.
  if (!(error instanceof OrbitraError)) throw error;
  const { code, message, retryable, nextStep } = error;
  console.error(JSON.stringify({ code, message, retryable, nextStep }));
  process.exitCode = 1;
}
