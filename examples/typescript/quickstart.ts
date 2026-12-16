import { Orbitra, getResponseStatus } from "../../packages/sdk/src/index.ts";
import { pollIntent } from "../../packages/sdk/src/poll.ts";

const UUID_ORG = "00000000-0000-4000-8000-000000000001";
const UUID_TREASURY = "00000000-0000-4000-8000-000000000001";
const UUID_ACCOUNT = "00000000-0000-4000-8000-000000000001";
const UUID_POLICY = "00000000-0000-4000-8000-000000000001";
const UUID_AGENT = "00000000-0000-4000-8000-000000000010";
const UUID_QUOTE = "00000000-0000-4000-8000-000000000001";
const UUID_INTENT = "00000000-0000-4000-8000-000000000777";
const HASH_SPEC = `0x${"11".repeat(32)}`;
const HASH_DIGEST = `0x${"ab".repeat(32)}`;
const HASH_NONCE = `0x${"cd".repeat(32)}`;
const CSRF_TOKEN = `0x${"ef".repeat(32)}`;

const STELLAR_USDC = "stellar:testnet/credit_alphanum4/USDC:GA111111111111111111111111111111111111111111111111111111";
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

async function runQuickstart(): Promise<void> {
  let fakeNowMs = 1_797_595_200_000;
  const client = createLocalClient(0, UUID_INTENT);

  const ready = await client.ready();
  const caps = await client.capabilities();
  const quote = await client.quote({
    headers: { "Idempotency-Key": "11111111-1111-4111-8111-111111111111" },
    body: {
      treasuryId: UUID_TREASURY,
      accountId: UUID_ACCOUNT,
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: STELLAR_USDC,
      gross: "10000000",
      beneficiary: SEPOLIA_BEN,
      action: "REFERENCE_DEPOSIT",
    },
  });

  const intent = await client.createIntent({
    path: { treasuryId: UUID_TREASURY },
    headers: { "Idempotency-Key": "22222222-2222-4222-8222-222222222222" },
    body: {
      quoteId: quote.id,
      policyId: UUID_POLICY,
      nonce: HASH_NONCE,
    },
  });

  const snapshot = await pollIntent(client, {
    intentId: intent.id,
    fetchReceipt: true,
    nowMs: () => fakeNowMs,
    sleep: async (ms) => {
      fakeNowMs += ms;
    },
  });

  if (!snapshot.intent || snapshot.stopReason !== "TERMINAL") {
    throw new Error(`Expected TERMINAL poll snapshot, got ${snapshot.stopReason}`);
  }
  if (!snapshot.receipt || !("actual" in snapshot.receipt)) {
    throw new Error("Expected finalized Receipt in poll snapshot");
  }

  const summary = {
    mode: caps.mode,
    readyStatus: getResponseStatus(ready) ?? 200,
    intentId: snapshot.intent.id,
    status: snapshot.intent.status,
    asset: snapshot.receipt.asset,
    gross: quote.gross,
    actual: snapshot.receipt.actual,
    fee: snapshot.receipt.fee,
    beneficiary: snapshot.receipt.beneficiary,
  };
  console.log(JSON.stringify(summary));
}

async function runInspect(intentId: string): Promise<void> {
  const client = createLocalClient(2, intentId);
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
if (cliArgs[0] === "inspect" || cliArgs.includes("--inspect")) {
  const targetIntentId = cliArgs[1] && !cliArgs[1].startsWith("-") ? cliArgs[1] : UUID_INTENT;
  await runInspect(targetIntentId);
} else {
  await runQuickstart();
}
