import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { register } from "node:module";
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import crypto from "node:crypto";

import * as wallet from "../../apps/web/src/wallet.ts";
import {
  parseUpstreamOrigin,
  proxyOrbitraApi,
  resolveUpstreamOrigin,
} from "../../apps/web/src/upstream.ts";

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

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, "../..");
const WEB_DIR = path.join(REPO_ROOT, "apps/web");
const CONFIRM_TSX_PATH = path.join(WEB_DIR, "src/confirm.tsx");

const VALID_STELLAR_G = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const INVALID_CHECKSUM_STELLAR_G =
  "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHG";
const VALID_EVM_ADDR = "0x1111111111111111111111111111111111111111";
const OTHER_EVM_ADDR = "0x2222222222222222222222222222222222222222";
const CONTRACT_ADDR = "0x3333333333333333333333333333333333333333";

interface MemoryStorage {
  readonly length: number;
  clear(): void;
  getItem(key: string): string | null;
  key(index: number): string | null;
  removeItem(key: string): void;
  setItem(key: string, value: string): void;
}

function createMemoryStorage(): MemoryStorage {
  const map = new Map<string, string>();
  return {
    get length() {
      return map.size;
    },
    clear() {
      map.clear();
    },
    getItem(key: string) {
      return map.has(key) ? (map.get(key) ?? null) : null;
    },
    key(index: number) {
      return Array.from(map.keys())[index] ?? null;
    },
    removeItem(key: string) {
      map.delete(key);
    },
    setItem(key: string, value: string) {
      map.set(key, String(value));
    },
  };
}

function sha256Hex0x(input: string): string {
  return `0x${crypto.createHash("sha256").update(input, "utf8").digest("hex")}`;
}

interface PreparedFixtureOptions {
  nowMs?: number;
  expiresInMs?: number;
  encodeBase64Url?: boolean;
  network?: string;
  signer?: string;
  recipient?: string;
  gross?: string;
  minimum?: string;
  feeCap?: string;
  nonce?: string;
  deadline?: number;
  contractTarget?: string;
  method?: string;
  overrideEnvelopeDigest?: string;
  overrideInner?: Record<string, unknown>;
}

function buildPreparedFixture(opts: PreparedFixtureOptions = {}) {
  const nowMs = opts.nowMs ?? 1_700_000_000_000;
  const expiresInMs = opts.expiresInMs ?? 60_000;
  const network = opts.network ?? wallet.SEPOLIA_NETWORK;
  const signer = opts.signer ?? VALID_EVM_ADDR;
  const contractTarget = opts.contractTarget ?? CONTRACT_ADDR;
  const method = opts.method ?? "lockAndBridge";
  const recipient = opts.recipient ?? VALID_STELLAR_G;
  const gross = opts.gross ?? "1000000";
  const minimum = opts.minimum ?? "990000";
  const feeCap = opts.feeCap ?? "10000";
  const nonce = opts.nonce ?? "7";
  const deadline = opts.deadline ?? 1_800_000_000;

  const basePayload = {
    network,
    signer,
    contractTarget,
    method,
    recipient,
    gross,
    minimum,
    feeCap,
    nonce,
    deadline,
  };
  const digest =
    opts.overrideEnvelopeDigest ?? sha256Hex0x(JSON.stringify(basePayload));
  const innerPayload = {
    ...basePayload,
    digest,
    ...(opts.overrideInner ?? {}),
  };
  const jsonText = JSON.stringify(innerPayload);
  const unsigned =
    opts.encodeBase64Url === false
      ? jsonText
      : Buffer.from(jsonText, "utf8").toString("base64url");

  const prepared = {
    id: "00000000-0000-4000-8000-000000000001",
    phase: "TRANSFER",
    network,
    signer,
    unsigned,
    digest,
    expiresAt: new Date(nowMs + expiresInMs).toISOString(),
  };

  const expected = {
    network,
    signer,
    digest,
    contractTarget,
    method,
    recipient,
    gross,
    minimum,
    feeCap,
    nonce,
    deadline,
  };

  return { nowMs, prepared, expected, digest };
}

async function getFreePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      if (!addr || typeof addr === "string") {
        server.close(() => reject(new Error("Failed to resolve free TCP port")));
        return;
      }
      const { port } = addr;
      server.close((err) => {
        if (err) reject(err);
        else resolve(port);
      });
    });
  });
}

function resolveNextBin(): string {
  const localBin = path.join(WEB_DIR, "node_modules/next/dist/bin/next");
  if (fs.existsSync(localBin)) return localBin;
  const rootBin = path.join(REPO_ROOT, "node_modules/next/dist/bin/next");
  if (fs.existsSync(rootBin)) return rootBin;
  throw new Error(
    `Could not locate next binary at ${localBin} or ${rootBin}`,
  );
}

describe("E08-C (ORB-REQ-031 / INV-031 / T-031) - Wallet, Session, Confirm & Live SSR", () => {
  it("validates Stellar StrKey, EVM addresses, Sepolia chainId, and rejects seeds/secrets", () => {
    assert.equal(wallet.STELLAR_TESTNET_NETWORK, "stellar:testnet");
    assert.equal(wallet.SEPOLIA_NETWORK, "eip155:11155111");
    assert.equal(wallet.SEPOLIA_CHAIN_ID_HEX, "0xaa36a7");
    assert.equal(wallet.SEPOLIA_CHAIN_ID_DECIMAL, 11155111);

    assert.equal(wallet.isSeedOrSecretInput(`S${"A".repeat(55)}`), true);
    assert.equal(wallet.isSeedOrSecretInput(`0x${"a".repeat(64)}`), true);
    assert.equal(wallet.isSeedOrSecretInput("b".repeat(64)), true);
    assert.equal(
      wallet.isSeedOrSecretInput(Array(12).fill("abandon").join(" ")),
      true,
    );
    assert.equal(
      wallet.isSeedOrSecretInput(Array(24).fill("abandon").join(" ")),
      true,
    );
    assert.equal(wallet.isSeedOrSecretInput(VALID_STELLAR_G), false);
    assert.equal(wallet.isSeedOrSecretInput(VALID_EVM_ADDR), false);

    assert.deepEqual(wallet.validateStellarAccountStrKey(VALID_STELLAR_G), {
      valid: true,
    });
    assert.equal(wallet.isValidStellarGAddress(VALID_STELLAR_G), true);
    assert.equal(
      wallet.isValidStellarGAddress(INVALID_CHECKSUM_STELLAR_G),
      false,
    );
    assert.equal(wallet.isValidStellarGAddress(`S${"A".repeat(55)}`), false);
    assert.equal(wallet.isValidStellarGAddress("GABC"), false);

    const muxedCheck = wallet.validateStellarAccountStrKey(
      `M${"A".repeat(68)}`,
    );
    assert.equal(muxedCheck.valid, false);
    assert.match(muxedCheck.reason ?? "", /Muxed M/i);

    const secretCheck = wallet.validateStellarAccountStrKey(
      `S${"A".repeat(55)}`,
    );
    assert.equal(secretCheck.valid, false);

    assert.equal(wallet.isValidEvmAddress(VALID_EVM_ADDR), true);
    assert.equal(wallet.isValidEvmAddress("0x1234"), false);
    assert.equal(wallet.isValidEvmAddress(`0x${"a".repeat(64)}`), false);

    assert.equal(
      wallet.normalizeSepoliaChainId("0xaa36a7"),
      wallet.SEPOLIA_NETWORK,
    );
    assert.equal(
      wallet.normalizeSepoliaChainId(11155111),
      wallet.SEPOLIA_NETWORK,
    );
    assert.throws(
      () => wallet.normalizeSepoliaChainId("0x1"),
      (err: unknown) =>
        typeof err === "object" &&
        err !== null &&
        (err as { code?: string }).code === "NETWORK_MISMATCH",
    );
  });

  it("connects Stellar/EVM wallets with network, signer, and seed guards", async () => {
    await assert.rejects(
      () => wallet.connectStellarWallet({}),
      (err: { code?: string }) => err.code === "WALLET_UNAVAILABLE",
    );

    await assert.rejects(
      () =>
        wallet.connectStellarWallet({
          provider: {
            isConnected: async () => ({ isConnected: true }),
            getAddress: async () => ({ address: VALID_STELLAR_G }),
            getNetworkDetails: async () => ({
              network: "PUBLIC",
              networkPassphrase: "Public Global Stellar Network ; September 2015",
            }),
          },
        }),
      (err: { code?: string }) => err.code === "NETWORK_MISMATCH",
    );

    await assert.rejects(
      () =>
        wallet.connectStellarWallet({
          provider: {
            isConnected: async () => ({ isConnected: true }),
            getAddress: async () => ({ address: `S${"A".repeat(55)}` }),
            getNetworkDetails: async () => ({
              network: "TESTNET",
              networkPassphrase: "Test SDF Network ; September 2015",
            }),
          },
        }),
      (err: { code?: string }) => err.code === "SEED_OR_MUXED_REJECTED",
    );

    const stellarProvider = {
      isConnected: async () => ({ isConnected: true }),
      getAddress: async () => ({ address: VALID_STELLAR_G }),
      getNetworkDetails: async () => ({
        network: "TESTNET",
        networkPassphrase: "Test SDF Network ; September 2015",
      }),
    };

    const stellarConn = await wallet.connect("SEP10", {
      stellarProvider,
    });
    assert.equal(stellarConn.network, wallet.STELLAR_TESTNET_NETWORK);
    assert.equal(stellarConn.address, VALID_STELLAR_G);

    await assert.rejects(
      () => wallet.connectEvmWallet({}),
      (err: { code?: string }) => err.code === "WALLET_UNAVAILABLE",
    );

    await assert.rejects(
      () =>
        wallet.connectEvmWallet({
          provider: {
            request: async ({ method }: { method: string }) => {
              if (method === "eth_chainId") return "0x1";
              if (method === "eth_requestAccounts") return [VALID_EVM_ADDR];
              return null;
            },
          },
        }),
      (err: { code?: string }) => err.code === "NETWORK_MISMATCH",
    );

    const eip1193Provider = {
      request: async ({ method }: { method: string }) => {
        if (method === "eth_chainId") return wallet.SEPOLIA_CHAIN_ID_HEX;
        if (method === "eth_requestAccounts") return [VALID_EVM_ADDR];
        return null;
      },
    };

    const evmConn = await wallet.connect("SIWE", {
      evmProvider: eip1193Provider,
    });
    assert.equal(evmConn.network, wallet.SEPOLIA_NETWORK);
    assert.equal(evmConn.address.toLowerCase(), VALID_EVM_ADDR.toLowerCase());
  });

  it("subscribes to wallet account/chain/disconnect events and discards unsigned state", () => {
    const listeners = new Map<string, Set<(...args: unknown[]) => void>>();
    const mockProvider = {
      request: async () => null,
      on(event: string, fn: (...args: unknown[]) => void) {
        if (!listeners.has(event)) listeners.set(event, new Set());
        listeners.get(event)!.add(fn);
      },
      removeListener(event: string, fn: (...args: unknown[]) => void) {
        listeners.get(event)?.delete(fn);
      },
    };

    const emit = (event: string, ...args: unknown[]) => {
      for (const fn of listeners.get(event) ?? []) {
        fn(...args);
      }
    };

    const discardReasons: string[] = [];

    const unsubscribe = wallet.subscribeWalletEvents(mockProvider, {
      onDiscardUnsigned(reason: string, eventType: string) {
        discardReasons.push(`${eventType}:${reason}`);
      },
    });

    emit("accountsChanged", [OTHER_EVM_ADDR]);
    emit("chainChanged", "0x1");
    emit("disconnect", { code: 4900 });

    assert.equal(discardReasons.length, 3);
    assert.ok(discardReasons[0].startsWith("accountsChanged:"));
    assert.ok(discardReasons[1].startsWith("chainChanged:"));
    assert.ok(discardReasons[2].startsWith("disconnect:"));

    unsubscribe();
    const beforeCount = discardReasons.length;
    emit("accountsChanged", []);
    emit("chainChanged", "0x89");
    emit("disconnect", {});
    assert.equal(discardReasons.length, beforeCount);
  });

  it("parses and verifies prepared envelopes and blocks expired or tampered payloads", () => {
    const base64Fixture = buildPreparedFixture({ encodeBase64Url: true });
    const parsedBase64 = wallet.parsePreparedEnvelope(
      base64Fixture.prepared.unsigned,
    );
    assert.equal(parsedBase64.recipient, VALID_STELLAR_G);
    assert.equal(parsedBase64.gross, "1000000");

    const plainFixture = buildPreparedFixture({ encodeBase64Url: false });
    const parsedPlain = wallet.parsePreparedEnvelope(
      plainFixture.prepared.unsigned,
    );
    assert.equal(parsedPlain.format, "RAW");

    wallet.verifyPrepared(
      base64Fixture.prepared,
      base64Fixture.expected,
      base64Fixture.nowMs,
    );
    wallet.verifyPrepared(
      plainFixture.prepared,
      plainFixture.expected,
      plainFixture.nowMs,
    );

    assert.throws(
      () =>
        wallet.verifyPrepared(
          base64Fixture.prepared,
          base64Fixture.expected,
          base64Fixture.nowMs + 120_000,
        ),
      (err: { code?: string }) => err.code === "PREPARED_EXPIRED",
    );

    const tamperedRecipient = buildPreparedFixture({
      overrideInner: {
        recipient: "GBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
      },
    });
    assert.throws(
      () =>
        wallet.verifyPrepared(
          tamperedRecipient.prepared,
          tamperedRecipient.expected,
          tamperedRecipient.nowMs,
        ),
      (err: { code?: string }) => err.code === "TAMPERED_PREPARATION",
    );

    const tamperedAmount = buildPreparedFixture({
      overrideInner: { gross: "9999999" },
    });
    assert.throws(
      () =>
        wallet.verifyPrepared(
          tamperedAmount.prepared,
          tamperedAmount.expected,
          tamperedAmount.nowMs,
        ),
      (err: { code?: string }) => err.code === "TAMPERED_PREPARATION",
    );

    const tamperedDigest = buildPreparedFixture({
      overrideInner: { digest: `0x${"f".repeat(64)}` },
    });
    assert.throws(
      () =>
        wallet.verifyPrepared(
          tamperedDigest.prepared,
          tamperedDigest.expected,
          tamperedDigest.nowMs,
        ),
      (err: { code?: string }) => err.code === "TAMPERED_PREPARATION",
    );
  });

  it("enforces submitReference single-submit and unknown-submission recovery guards", async () => {
    const fixture = buildPreparedFixture();
    const txHash = `0x${"cd".repeat(32)}`;

    let signCalls = 0;
    let recordCalls = 0;
    const happyResult = await wallet.submitReference({
      prepared: fixture.prepared,
      expected: fixture.expected,
      nowMs: fixture.nowMs,
      signAndBroadcast: async () => {
        signCalls += 1;
        return { txHash };
      },
      recordSubmittedReference: async () => {
        recordCalls += 1;
        return { recorded: true, txHash };
      },
    });
    assert.equal(signCalls, 1);
    assert.equal(recordCalls, 1);
    assert.ok(happyResult !== null && happyResult !== undefined);

    let discardedSignCalls = 0;
    await assert.rejects(
      () =>
        wallet.submitReference({
          prepared: fixture.prepared,
          expected: fixture.expected,
          nowMs: fixture.nowMs,
          discardedReason: "accountsChanged",
          signAndBroadcast: async () => {
            discardedSignCalls += 1;
            return { txHash };
          },
          recordSubmittedReference: async () => ({ recorded: true }),
        }),
      (err: { code?: string }) => err.code === "STATE_DISCARDED",
    );
    assert.equal(discardedSignCalls, 0);

    let unknownResubmitCalls = 0;
    await assert.rejects(
      () =>
        wallet.submitReference({
          prepared: fixture.prepared,
          expected: fixture.expected,
          nowMs: fixture.nowMs,
          existingUnknownTxHash: txHash,
          signAndBroadcast: async () => {
            unknownResubmitCalls += 1;
            return { txHash };
          },
          recordSubmittedReference: async () => ({ recorded: true }),
        }),
      (err: { code?: string }) => err.code === "SUBMISSION_UNKNOWN",
    );
    assert.equal(unknownResubmitCalls, 0);

    const unknownRecorded: unknown[] = [];
    await assert.rejects(
      () =>
        wallet.submitReference({
          prepared: fixture.prepared,
          expected: fixture.expected,
          nowMs: fixture.nowMs,
          signAndBroadcast: async () => ({ txHash }),
          recordSubmittedReference: async () => {
            throw new Error("Network timeout recording reference");
          },
          onUnknownRecorded: (info: unknown) => {
            unknownRecorded.push(info);
          },
        }),
      (err: { code?: string }) => err.code === "SUBMISSION_UNKNOWN",
    );
    assert.equal(unknownRecorded.length, 1);

    let rejectedRecordCalls = 0;
    await assert.rejects(() =>
      wallet.submitReference({
        prepared: fixture.prepared,
        expected: fixture.expected,
        nowMs: fixture.nowMs,
        signAndBroadcast: async () => {
          throw new Error("User rejected signature");
        },
        recordSubmittedReference: async () => {
          rejectedRecordCalls += 1;
          return { recorded: true };
        },
      }),
    );
    assert.equal(rejectedRecordCalls, 0);
  });

  it("validates session URLs, OrbitraSessionClient auth/CSRF, IntentPoller backoff, and reload restore", async () => {
    assert.equal(session.POLL_FAST_INTERVAL_MS, 5_000);
    assert.equal(session.POLL_BACKOFF_AFTER_MS, 120_000);
    assert.equal(session.POLL_SLOW_INTERVAL_MS, 30_000);
    assert.equal(session.POLL_MAX_DURATION_MS, 1_800_000);

    session.validateSessionBaseUrl(
      "http://127.0.0.1:3000",
      "http://127.0.0.1:3000",
    );
    session.validateSessionBaseUrl(
      "http://localhost:3000",
      "http://localhost:3000",
    );
    session.validateSessionBaseUrl(
      "https://orbitra.example",
      "https://orbitra.example",
    );

    assert.throws(() =>
      session.validateSessionBaseUrl("http://orbitra.example"),
    );
    assert.throws(() =>
      session.validateSessionBaseUrl(
        "http://127.0.0.1:4000",
        "http://127.0.0.1:3000",
      ),
    );

    const fetchCalls: Array<{
      url: string;
      method: string;
      credentials: RequestCredentials | undefined;
      headers: Record<string, string>;
    }> = [];
    let expireCallbacks = 0;
    const storage = createMemoryStorage();

    const makeFetch = (mode: "active" | "expired") => {
      return async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString();
        const method = (init?.method ?? "GET").toUpperCase();
        const rawHeaders = new Headers(init?.headers);
        const headers: Record<string, string> = {};
        rawHeaders.forEach((v, k) => {
          headers[k.toLowerCase()] = v;
        });
        fetchCalls.push({
          url,
          method,
          credentials: init?.credentials,
          headers,
        });

        if (url.includes("/challenge")) {
          return new Response(
            JSON.stringify({
              challengeId: "ch-001",
              nonce: "nonce-001",
              message: "Tallyrail Session Auth",
              expiresAt: new Date(Date.now() + 60_000).toISOString(),
            }),
            { status: 200, headers: { "content-type": "application/json" } },
          );
        }
        if (url.includes("/verify")) {
          return new Response(
            JSON.stringify({
              user: {
                id: "u-1",
                orgId: "org-1",
                wallet: VALID_EVM_ADDR,
                role: "OPERATOR",
                enabled: true,
              },
              expiresAt: new Date(Date.now() + 300_000).toISOString(),
            }),
            { status: 200, headers: { "content-type": "application/json" } },
          );
        }
        if (url.includes("/session") || url.includes("/me") || url.includes("/restore")) {
          if (mode === "expired") {
            return new Response(
              JSON.stringify({ code: "SESSION_REQUIRED", message: "Expired" }),
              {
                status: 401,
                headers: { "content-type": "application/json" },
              },
            );
          }
          return new Response(
            JSON.stringify({
              user: {
                id: "u-1",
                orgId: "org-1",
                wallet: VALID_EVM_ADDR,
                role: "OPERATOR",
                enabled: true,
              },
              expiresAt: new Date(Date.now() + 300_000).toISOString(),
            }),
            { status: 200, headers: { "content-type": "application/json" } },
          );
        }
        if (url.includes("/logout")) {
          return new Response(
            JSON.stringify({ id: "sess-1", accepted: true }),
            {
              status: 200,
              headers: { "content-type": "application/json" },
            },
          );
        }
        return new Response(
          JSON.stringify({
            id: "00000000-0000-4000-8000-000000000004",
            status: "COMPLETED",
          }),
          { status: 200, headers: { "content-type": "application/json" } },
        );
      };
    };

    const client = new session.OrbitraSessionClient({
      baseUrl: "http://127.0.0.1:3000",
      origin: "http://127.0.0.1:3000",
      csrf: "csrf-initial",
      storage,
      fetchFn: makeFetch("active"),
      onSessionExpired: () => {
        expireCallbacks += 1;
      },
    });
    assert.equal(typeof client.submitIntentReference, "function");

    const challenge = await client.requestChallenge({
      orgId: "org-1",
      wallet: VALID_EVM_ADDR,
      kind: "SIWE",
    });
    assert.ok(challenge !== null && challenge !== undefined);

    const verified = await client.verifySep10Session({
      challengeId: "ch-001",
      signature: `0x${"12".repeat(65)}`,
      csrfToken: "csrf-initial",
    });
    assert.ok(verified !== null && verified !== undefined);

    const restored = await client.restoreSession();
    assert.ok(restored !== null && restored !== undefined);

    await client.logout();

    for (const call of fetchCalls) {
      assert.equal(call.credentials, "include");
    }

    const expiredClient = new session.OrbitraSessionClient({
      baseUrl: "http://127.0.0.1:3000",
      origin: "http://127.0.0.1:3000",
      storage,
      fetchFn: makeFetch("expired"),
      onSessionExpired: () => {
        expireCallbacks += 1;
      },
    });
    try {
      await expiredClient.restoreSession();
    } catch {
      // Expected if 401 rejects after invoking onSessionExpired
    }
    assert.equal(expireCallbacks, 1);

    // IntentPoller fast -> slow backoff using fake clock + sleepFn
    let fakeNow = 1_000_000;
    const sleepDelays: number[] = [];
    let pollFetchCount = 0;
    const updates: unknown[] = [];

    const pollerClient = new session.OrbitraSessionClient({
      baseUrl: "http://127.0.0.1:3000",
      origin: "http://127.0.0.1:3000",
      nowMs: () => fakeNow,
      fetchFn: async (input: RequestInfo | URL) => {
        const u = typeof input === "string" ? input : input.toString();
        if (u.includes("/timeline")) {
          return new Response(
            JSON.stringify({ items: [], next: "END" }),
            { status: 200, headers: { "content-type": "application/json" } },
          );
        }
        if (u.includes("/receipt")) {
          return new Response(
            JSON.stringify({ code: "NOT_FOUND", message: "No receipt yet" }),
            { status: 404, headers: { "content-type": "application/json" } },
          );
        }
        pollFetchCount += 1;
        const elapsed = fakeNow - 1_000_000;
        const terminal = elapsed >= 180_000;
        const status = terminal ? "COMPLETED" : "SUBMITTED";
        return new Response(
          JSON.stringify({
            id: "00000000-0000-4000-8000-000000000004",
            status,
          }),
          { status: 200, headers: { "content-type": "application/json" } },
        );
      },
    });

    const poller = new session.IntentPoller(pollerClient, {
      intentId: "00000000-0000-4000-8000-000000000004",
      nowMs: () => fakeNow,
      sleep: async (ms: number) => {
        sleepDelays.push(ms);
        fakeNow += ms;
      },
      onUpdate: (update: unknown) => {
        updates.push(update);
      },
    });

    const startWallMs = Date.now();
    await poller.start();
    const wallElapsedMs = Date.now() - startWallMs;
    assert.ok(wallElapsedMs < 500, `Expected fake-clock poll <500ms, got ${wallElapsedMs}ms`);
    assert.ok(pollFetchCount >= 2);
    assert.ok(updates.length >= 1);
    assert.ok(
      sleepDelays.includes(session.POLL_FAST_INTERVAL_MS),
      `Expected fast 5000ms intervals in ${JSON.stringify(sleepDelays)}`,
    );
    assert.ok(
      sleepDelays.includes(session.POLL_SLOW_INTERVAL_MS),
      `Expected slow 30000ms intervals after 120s in ${JSON.stringify(sleepDelays)}`,
    );
    assert.ok(fakeNow - 1_000_000 <= session.POLL_MAX_DURATION_MS + session.POLL_SLOW_INTERVAL_MS);

    // AbortSignal stops polling cleanly
    let abortNow = 2_000_000;
    let abortPolls = 0;
    const ac = new AbortController();
    const abortClient = new session.OrbitraSessionClient({
      baseUrl: "http://127.0.0.1:3000",
      origin: "http://127.0.0.1:3000",
      nowMs: () => abortNow,
      fetchFn: async (input: RequestInfo | URL) => {
        const u = typeof input === "string" ? input : input.toString();
        if (u.includes("/timeline")) {
          return new Response(
            JSON.stringify({ items: [], next: "END" }),
            { status: 200, headers: { "content-type": "application/json" } },
          );
        }
        abortPolls += 1;
        if (abortPolls >= 2) ac.abort();
        return new Response(
          JSON.stringify({
            id: "00000000-0000-4000-8000-000000000004",
            status: "SUBMITTED",
          }),
          { status: 200, headers: { "content-type": "application/json" } },
        );
      },
    });
    const abortPoller = new session.IntentPoller(abortClient, {
      intentId: "00000000-0000-4000-8000-000000000004",
      nowMs: () => abortNow,
      sleep: async (ms: number) => {
        abortNow += ms;
      },
      signal: ac.signal,
    });
    try {
      await abortPoller.start();
    } catch {
      // AbortError or graceful stop are both valid
    }
    assert.equal(abortPolls, 2);

    // Pending intent snapshot + restoreIntentAfterReload
    const snapshotStorage = createMemoryStorage();
    const reloadRestoreClient = new session.OrbitraSessionClient({
      baseUrl: "http://127.0.0.1:3000",
      origin: "http://127.0.0.1:3000",
      fetchFn: makeFetch("active"),
    });
    const emptyRestore = await session.restoreIntentAfterReload(
      reloadRestoreClient,
      snapshotStorage,
      { stopOnRecoverable: true },
    );
    assert.equal(emptyRestore.pending, null);

    session.savePendingIntentSnapshot(snapshotStorage, {
      intentId: "00000000-0000-4000-8000-000000000004",
      treasuryId: "00000000-0000-4000-8000-000000000002",
      txHash: `0x${"ef".repeat(32)}`,
      submissionUnknown: true,
      savedAt: new Date().toISOString(),
    });
    const loadedSnapshot = session.loadPendingIntentSnapshot(snapshotStorage);
    assert.ok(loadedSnapshot !== null);
    assert.equal(
      loadedSnapshot.intentId,
      "00000000-0000-4000-8000-000000000004",
    );

    const terminalClient = new session.OrbitraSessionClient({
      baseUrl: "http://127.0.0.1:3000",
      origin: "http://127.0.0.1:3000",
      fetchFn: async (input: RequestInfo | URL) => {
        const u = typeof input === "string" ? input : input.toString();
        if (u.includes("/timeline")) {
          return new Response(
            JSON.stringify({ items: [], next: "END" }),
            { status: 200, headers: { "content-type": "application/json" } },
          );
        }
        if (u.includes("/receipt")) {
          return new Response(
            JSON.stringify({ code: "NOT_FOUND", message: "No receipt yet" }),
            { status: 404, headers: { "content-type": "application/json" } },
          );
        }
        if (u.includes("/me")) {
          return new Response(
            JSON.stringify({
              user: {
                id: "u-1",
                orgId: "org-1",
                wallet: VALID_EVM_ADDR,
                role: "OPERATOR",
                enabled: true,
              },
              expiresAt: new Date(Date.now() + 300_000).toISOString(),
            }),
            { status: 200, headers: { "content-type": "application/json" } },
          );
        }
        return new Response(
          JSON.stringify({
            id: "00000000-0000-4000-8000-000000000004",
            status: "COMPLETED",
          }),
          { status: 200, headers: { "content-type": "application/json" } },
        );
      },
    });
    const restoredIntent = await session.restoreIntentAfterReload(
      terminalClient,
      snapshotStorage,
      { stopOnRecoverable: true },
    );
    assert.ok(restoredIntent.snapshot !== null);
    assert.equal(restoredIntent.snapshot.stopReason, "TERMINAL");

    session.clearPendingIntentSnapshot(snapshotStorage);
    assert.equal(session.loadPendingIntentSnapshot(snapshotStorage), null);
  });

  it("verifies confirm.tsx static safety invariants and serves HTTP 200 SSR HTML on live next start", async () => {
    assert.ok(
      fs.existsSync(CONFIRM_TSX_PATH),
      `Missing ${CONFIRM_TSX_PATH}`,
    );
    const confirmSource = fs.readFileSync(CONFIRM_TSX_PATH, "utf8");
    assert.match(confirmSource, /WalletConfirmationDialog/);
    assert.match(confirmSource, /\bverifyPrepared\b/);
    assert.match(confirmSource, /\bsubmitReference\b/);
    assert.match(confirmSource, /\bsubscribeWalletEvents\b/);
    assert.match(confirmSource, /SCREEN_STATES\.unknown/);
    assert.match(confirmSource, /\bexistingUnknownTxHash\b/);
    assert.match(confirmSource, /Escape/);

    const buildIdPath = path.join(WEB_DIR, ".next/BUILD_ID");
    assert.ok(
      fs.existsSync(buildIdPath),
      `Missing ${buildIdPath}. Run pnpm --filter @orbitra/web build --webpack first.`,
    );
    const nextBin = resolveNextBin();
    const port = await getFreePort();
    const baseUrl = `http://127.0.0.1:${port}`;

    let logs = "";
    const child = spawn(
      process.execPath,
      [nextBin, "start", "-H", "127.0.0.1", "-p", String(port)],
      {
        cwd: WEB_DIR,
        env: {
          ...process.env,
          NODE_ENV: "production",
          ORBITRA_MODE: "LOCAL",
          ORBITRA_ORIGIN: baseUrl,
          NEXT_PUBLIC_ORBITRA_MODE: "LOCAL",
        },
        stdio: ["ignore", "pipe", "pipe"],
      },
    );

    let exited = false;
    let exitCode: number | null = null;
    child.stdout?.on("data", (chunk: Buffer) => {
      logs += chunk.toString("utf8");
    });
    child.stderr?.on("data", (chunk: Buffer) => {
      logs += chunk.toString("utf8");
    });
    child.on("exit", (code) => {
      exited = true;
      exitCode = code;
    });

    try {
      const deadline = Date.now() + 25_000;
      let ready = false;
      while (Date.now() < deadline) {
        if (exited) {
          throw new Error(
            `next start exited prematurely (code=${exitCode}):\n${logs}`,
          );
        }
        try {
          const probe = await fetch(`${baseUrl}/app/onboarding`, {
            signal: AbortSignal.timeout(1_500),
          });
          if (probe.status === 200) {
            ready = true;
            break;
          }
        } catch {
          // Server still starting
        }
        await new Promise((r) => setTimeout(r, 150));
      }
      assert.ok(ready, `Timed out waiting for next start on ${baseUrl}:\n${logs}`);

      const routes = [
        "/app/onboarding",
        "/app/transfers",
        "/app/approvals",
        "/app/recovery",
        "/app/transfers/00000000-0000-4000-8000-000000000004",
      ];

      for (const route of routes) {
        const res = await fetch(`${baseUrl}${route}`, {
          redirect: "manual",
          signal: AbortSignal.timeout(5_000),
        });
        assert.equal(
          res.status,
          200,
          `Expected HTTP 200 for ${route}, got ${res.status}`,
        );
        const contentType = res.headers.get("content-type") ?? "";
        assert.match(contentType, /text\/html/i);

        const html = await res.text();
        const titleMatch = html.match(/<title[^>]*>([^<]+)<\/title>/i);
        assert.ok(
          titleMatch && titleMatch[1].trim().length > 0,
          `Expected non-empty <title> on ${route}`,
        );
        assert.ok(
          /<meta[^>]+name=["']robots["'][^>]*noindex/i.test(html) ||
            /<meta[^>]+noindex[^>]*name=["']robots["']/i.test(html),
          `Expected robots noindex meta tag on ${route}`,
        );
        assert.equal(
          /BEGIN PRIVATE KEY|SEED_PHRASE|MNEMONIC/i.test(html),
          false,
          `Unexpected secret keyword in HTML on ${route}`,
        );
        assert.equal(
          /\bS[A-Z2-7]{55}\b/.test(html),
          false,
          `Unexpected Stellar secret StrKey in HTML on ${route}`,
        );
        assert.equal(
          /href=["']https?:\/\/[^"']*(etherscan\.io|stellar\.expert|stellarchain\.io|blockscout)/i.test(
            html,
          ),
          false,
          `Forbidden external explorer link in HTML on ${route}`,
        );
      }
      } finally {
        if (!exited) {
          child.kill("SIGTERM");
          await new Promise<void>((resolve) => {
            const timer = setTimeout(() => {
              if (!exited) child.kill("SIGKILL");
              resolve();
            }, 3_000);
            child.once("exit", () => {
              clearTimeout(timer);
              resolve();
            });
          });
        }
      }
    });

  it("wires WorkspaceConfirmationHost, browser wallets, and API session hooks in /app", () => {
    const controlsSource = fs.readFileSync(
      path.join(WEB_DIR, "src/controls.tsx"),
      "utf8",
    );
    const clientSource = fs.readFileSync(
      path.join(WEB_DIR, "src/client.ts"),
      "utf8",
    );
    const layoutSource = fs.readFileSync(
      path.join(WEB_DIR, "app/layout.tsx"),
      "utf8",
    );

    assert.match(controlsSource, /WalletConfirmationDialog/);
    assert.match(controlsSource, /WorkspaceConfirmationHost/);
    const onboardingSource = fs.readFileSync(path.join(WEB_DIR, "src/ui/views/onboarding.tsx"), "utf8");
    assert.match(onboardingSource, /connectBrowserWallet/);
    assert.match(onboardingSource, /verifyWalletSession/);
    assert.match(clientSource, /OrbitraSessionClient/);
    assert.match(clientSource, /connectStellarWallet/);
    assert.match(clientSource, /connectEvmWallet/);
    assert.match(clientSource, /subscribeWalletEvents/);
    assert.match(clientSource, /restoreIntentAfterReload/);
    assert.match(clientSource, /\/api\/runtime/);
    assert.match(clientSource, /data-orbitra-api/);
    assert.match(layoutSource, /data-orbitra-api/);
    assert.match(layoutSource, /ORBITRA_API_UPSTREAM/);
    assert.equal(layoutSource.includes("process.env.ORBITRA_API_UPSTREAM ?? \"http"), false);
  });

  it("refuses a path with an empty treasury id before sending it", () => {
    const check = session.OrbitraSessionClient.assertScopedPath;
    assert.throws(() => check("/api/v1/treasuries//suppliers"), /No treasury is selected/);
    assert.throws(() => check("/api/v1/treasuries/"), /No treasury is selected/);
    check("/api/v1/treasuries/t1/suppliers?cursor=a//b");
    check("/api/v1/treasuries");
  });

  it("allows Compose internal http://api:8080 upstream while rejecting untrusted http hosts", async () => {
    assert.equal(parseUpstreamOrigin(undefined), null);
    assert.equal(parseUpstreamOrigin(""), null);
    assert.equal(parseUpstreamOrigin("ftp://127.0.0.1:8080"), null);
    assert.equal(parseUpstreamOrigin("http://evil.example:8080"), null);
    assert.equal(parseUpstreamOrigin("http://169.254.169.254/latest"), null);
    assert.equal(parseUpstreamOrigin("http://user:pass@localhost:8080"), null);

    assert.equal(parseUpstreamOrigin("http://127.0.0.1:8080")?.origin, "http://127.0.0.1:8080");
    assert.equal(parseUpstreamOrigin("http://localhost:8080")?.origin, "http://localhost:8080");
    assert.equal(parseUpstreamOrigin("http://api:8080")?.origin, "http://api:8080");
    assert.equal(parseUpstreamOrigin("https://api.orbitra.example")?.origin, "https://api.orbitra.example");

    const prevUpstream = process.env.ORBITRA_API_UPSTREAM;
    const prevUrl = process.env.ORBITRA_API_URL;
    try {
      process.env.ORBITRA_API_UPSTREAM = "";
      process.env.ORBITRA_API_URL = "";
      assert.equal(resolveUpstreamOrigin(), null);
      const unconfigured = await proxyOrbitraApi(
        new Request("http://127.0.0.1:3000/healthz"),
        "/healthz",
      );
      assert.equal(unconfigured.status, 503);
      const payload = (await unconfigured.json()) as { traceId: string };
      assert.equal(payload.traceId, "web-proxy-unconfigured");

      process.env.ORBITRA_API_UPSTREAM = "http://api:8080";
      assert.equal(resolveUpstreamOrigin()?.origin, "http://api:8080");

      process.env.ORBITRA_API_UPSTREAM = "";
      process.env.ORBITRA_API_URL = "http://127.0.0.1:18080";
      assert.equal(resolveUpstreamOrigin()?.origin, "http://127.0.0.1:18080");
    } finally {
      if (prevUpstream === undefined) delete process.env.ORBITRA_API_UPSTREAM;
      else process.env.ORBITRA_API_UPSTREAM = prevUpstream;
      if (prevUrl === undefined) delete process.env.ORBITRA_API_URL;
      else process.env.ORBITRA_API_URL = prevUrl;
    }
  });

  it("uses treasury-scoped account link challenge endpoint for SEP-10 and SIWE", async () => {
    const calls: Array<{ url: string; method: string; csrf: string | null; body: unknown }> = [];
    const client = new session.OrbitraSessionClient({
      baseUrl: "http://127.0.0.1:3000",
      origin: "http://127.0.0.1:3000",
      csrf: "csrf-link-test",
      fetchFn: async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString();
        const headers = new Headers(init?.headers);
        const rawBody = typeof init?.body === "string" ? JSON.parse(init.body) : null;
        if (url.endsWith("/auth/verify")) {
          return new Response(
            JSON.stringify({
              user: {
                id: "00000000-0000-4000-8000-000000000010",
                orgId: "00000000-0000-4000-8000-000000000011",
                wallet: VALID_STELLAR_G,
                role: "ADMIN",
                enabled: true,
              },
              expiresAt: new Date(Date.now() + 300_000).toISOString(),
            }),
            {
              status: 200,
              headers: {
                "content-type": "application/json",
                "x-orbitra-csrf": "csrf-link-test",
              },
            },
          );
        }
        calls.push({
          url,
          method: init?.method ?? "GET",
          csrf: headers.get("x-orbitra-csrf"),
          body: rawBody,
        });
        if (url.endsWith("/accounts/challenge")) {
          return new Response(
            JSON.stringify({
              id: "11111111-1111-4111-8111-111111111111",
              payload: Buffer.from("link-challenge").toString("base64"),
              expiresAt: new Date(Date.now() + 120_000).toISOString(),
            }),
            { status: 200, headers: { "content-type": "application/json" } },
          );
        }
        if (url.endsWith("/accounts")) {
          return new Response(
            JSON.stringify({
              id: "22222222-2222-4222-8222-222222222222",
              orgId: "00000000-0000-4000-8000-000000000011",
              treasuryId: "00000000-0000-4000-8000-000000000012",
              network: "eip155:11155111",
              address: VALID_EVM_ADDR.toLowerCase(),
              verifiedAt: new Date().toISOString(),
              enabled: true,
            }),
            { status: 201, headers: { "content-type": "application/json" } },
          );
        }
        throw new Error(`Unexpected URL: ${url}`);
      },
    });

    await client.verifySep10Session({
      challengeId: "00000000-0000-4000-8000-000000000099",
      signature: "AAAA",
      csrfToken: "csrf-link-test",
    });

    const sepCh = await client.requestLinkAccountChallenge(
      "00000000-0000-4000-8000-000000000012",
      {
        orgId: "00000000-0000-4000-8000-000000000011",
        wallet: VALID_STELLAR_G,
        kind: "SEP10",
      },
    );
    assert.equal(sepCh.id, "11111111-1111-4111-8111-111111111111");

    const binding = await client.bindSepoliaAccountWithSiwe({
      treasuryId: "00000000-0000-4000-8000-000000000012",
      orgId: "00000000-0000-4000-8000-000000000011",
      address: VALID_EVM_ADDR,
      chainId: "0xaa36a7",
      signSiweChallenge: async () => `0x${"ab".repeat(65)}`,
    });
    assert.equal(binding.enabled, true);
    assert.equal(calls.length, 3);
    assert.equal(
      calls[0]?.url.endsWith("/api/v1/treasuries/00000000-0000-4000-8000-000000000012/accounts/challenge"),
      true,
    );
    assert.equal(calls[0]?.csrf, "csrf-link-test");
    assert.equal(
      calls[1]?.url.endsWith("/api/v1/treasuries/00000000-0000-4000-8000-000000000012/accounts/challenge"),
      true,
    );
    assert.equal(calls[1]?.csrf, "csrf-link-test");
    assert.equal(
      calls[2]?.url.endsWith("/api/v1/treasuries/00000000-0000-4000-8000-000000000012/accounts"),
      true,
    );

    const siweSample =
      "tallyrail.zerovant-labs.tech wants you to sign in with your Ethereum account:\n0x45dd6fda83940b98a5a368fc9971ef84b5c6467b";
    assert.equal(
      wallet.decodeBase64Utf8(Buffer.from(siweSample, "utf8").toString("base64")),
      siweSample,
    );
    assert.equal(wallet.decodeBase64Utf8(siweSample), null);
  });
});

const svc = await import("../../apps/web/src/client.ts");

describe("E08-C A82 (B2B-04 / B2B-05) - supplier, invoice, verification and approval contracts", () => {
  const H1 = `0x${"1".repeat(64)}`;
  const H2 = `0x${"2".repeat(64)}`;
  const S1 = "00000000-0000-4000-8000-0000000000a1";
  const base = {
    supplierId: S1,
    invoiceNumber: "INV-1042",
    asset: "stellar:testnet/credit/USDC:G",
    scale: 7,
    amount: "100",
    dueAt: "2026-12-31T00:00:00Z",
    attachmentId: "00000000-0000-4000-8000-0000000000f1",
    attachmentDigest: H1,
  };
  const file = { id: base.attachmentId, digest: H1 };
  const inv = (over: Record<string, unknown> = {}) => ({
    id: "i1", supplierId: S1, invoiceNumber: "INV-1042", asset: base.asset, scale: 7, amount: "100",
    dueAt: base.dueAt, outstanding: "100", state: "FINANCE_ACCEPTANCE_PENDING", revision: 1, ...over,
  }) as never;
  const payee = (over: Record<string, unknown> = {}) => ({
    id: "p1", supplierId: S1, version: 1, network: "stellar:testnet", asset: base.asset, address: "GA", state: "VERIFIED", ...over,
  }) as never;
  const supplier = { id: S1, treasuryId: "t", name: "S", ownerId: "owner", status: "VERIFIED", revision: 1 } as never;

  it("B2B-04 creates a payable only with matching attachment and digest", () => {
    assert.equal(svc.validateInvoiceInput(base, file).allowed, true);
    assert.equal(svc.validateInvoiceInput({ ...base, attachmentId: "", attachmentDigest: "" }, null).code, "ATTACHMENT_REQUIRED");
    assert.equal(svc.validateInvoiceInput({ ...base, attachmentDigest: H2 }, file).code, "DIGEST_MISMATCH");
    assert.equal(svc.validateInvoiceInput({ ...base, amount: "01" }, file).code, "INVALID_AMOUNT");
  });

  it("B2B-05 UI, CSV and API submissions of normalized INV-1042 collapse to one row", () => {
    const files = new Map([[file.id, file]]);
    const rows = [base, { ...base, invoiceNumber: " inv-1042 " }, { ...base, invoiceNumber: "INV-1042" }];
    assert.deepEqual(svc.planImportRows(rows, [], files).map((p) => p.reason), ["OK", "DUPLICATE_INVOICE", "DUPLICATE_INVOICE"]);
    assert.equal(svc.planImportRows([base], [inv()], files)[0].reason, "DUPLICATE_INVOICE");
  });

  it("B2B-05 accepts 60 of 100 and allows at most 40", () => {
    assert.deepEqual(svc.remainingAfterAcceptance("100", "60"), { ok: true, remaining: "40" });
    const over = svc.remainingAfterAcceptance("40", "41");
    assert.equal(over.ok, false);
    assert.equal(svc.remainingAfterAcceptance("40", "40").ok, true);
    assert.equal(svc.remainingAfterAcceptance("40", "0").ok, false);
  });

  it("requires independent review and a current verified payee", () => {
    const args = { invoice: inv(), decision: "ACCEPT" as const, amount: "60", actorId: "reviewer", supplier, payee: payee(), payees: [payee()] };
    assert.equal(svc.evaluateInvoiceDecision(args).allowed, true);
    assert.equal(svc.evaluateInvoiceDecision({ ...args, actorId: "owner" }).code, "DUTY_CONFLICT");
    assert.equal(svc.evaluateInvoiceDecision({ ...args, payee: payee({ state: "PROPOSED" }) }).code, "PAYEE_STALE");
    const v2 = payee({ id: "p2", version: 2, state: "PROPOSED" });
    assert.equal(svc.evaluateInvoiceDecision({ ...args, payees: [payee(), v2] }).code, "PAYEE_STALE");
    assert.equal(svc.evaluateInvoiceDecision({ ...args, amount: "101" }).code, "INVALID_AMOUNT");
    assert.equal(svc.evaluateInvoiceDecision({ ...args, invoice: inv({ state: "PAID" }) }).code, "STATE_CONFLICT");
  });

  it("flags stale payee beneficiary and overdue invoices", () => {
    const p1 = payee();
    const p2 = payee({ id: "p2", version: 2, state: "PROPOSED" });
    const found = svc.findPayeeForBeneficiary([p1, p2], "ga");
    assert.equal(found.version, 2);
    assert.equal(svc.payeeUsability(found, [p1, p2]).allowed, false);
    assert.equal(svc.isInvoiceOverdue(inv(), Date.parse("2027-01-01T00:00:00Z")), true);
    assert.equal(svc.isInvoiceOverdue(inv({ state: "PAID" }), Date.parse("2027-01-01T00:00:00Z")), false);
  });

  it("payee verification: duty conflict, expired challenge, wallet refusal sends nothing", async () => {
    const p = payee({ state: "PROPOSED" });
    const now = Date.parse("2026-12-20T00:00:00Z");
    assert.equal(svc.evaluatePayeeVerification({ payee: p, supplier, actorId: "owner", nowMs: now }).code, "DUTY_CONFLICT");
    const expired = { nonce: H1, challenge: "c", expiresAt: "2026-12-19T00:00:00Z" };
    assert.equal(svc.evaluatePayeeVerification({ payee: p, supplier, actorId: "r", proof: expired, nowMs: now }).code, "INVALID_PROOF");

    const calls: string[] = [];
    const fakeClient = {
      requestJson: async (_m: string, path: string) => {
        calls.push(path);
        return { status: 200, data: { nonce: H1, challenge: "c", expiresAt: "2026-12-21T00:00:00Z" }, headers: new Headers() };
      },
    } as never;
    const out = await svc.verifyPayeeWithSignature({
      client: fakeClient, treasuryId: "t", payee: p, supplier, actorId: "r", nowMs: now,
      sign: async () => { throw new Error("user rejected"); },
    });
    assert.equal(out.result.code, "WALLET_REFUSED");
    assert.equal(calls.length, 1);
    assert.match(calls[0], /\/challenge$/);

    // The API revision is the supplier's, which moves independently of the payee version.
    const bodies: unknown[] = [];
    await svc.verifyPayeeWithSignature({
      client: { requestJson: async (_m: string, _p: string, o: { body: unknown }) => { bodies.push(o.body); return { status: 200, data: { nonce: H1, challenge: "c", expiresAt: "2026-12-21T00:00:00Z" }, headers: new Headers() }; }, getCsrfToken: () => "x" } as never,
      treasuryId: "t", payee: p, supplier: { ...(supplier as object), revision: 7 } as never, actorId: "r", nowMs: now, sign: async () => "sig",
    });
    assert.deepEqual(bodies, [{ revision: 7 }, { revision: 7, nonce: H1, signature: "sig" }]);

    // A challenge the payee already signed is reused, not replaced by a new one.
    calls.length = 0;
    await svc.verifyPayeeWithSignature({
      client: fakeClient, treasuryId: "t", payee: p, supplier, actorId: "r", nowMs: now,
      proof: { nonce: H1, challenge: "shown", expiresAt: "2026-12-21T00:00:00Z" },
      sign: async (c) => { assert.equal(c, "shown"); return ""; },
    });
    assert.equal(calls.length, 0);
  });

  it("registers operation permissions and keeps reads open to members", () => {
    for (const op of ["suppliers", "payees", "invoices"] as const) assert.equal(svc.OPERATION_PERMISSION[op], "MEMBER");
    assert.equal(svc.OPERATION_PERMISSION.decideInvoice, "SIGNER");
  });
});

describe("E08-C A83 (SET-16 / SET-07) - directions, isolated claims, interrupted signing", () => {
  const NOW = Date.parse("2026-12-22T12:00:00Z");
  const cap = (route: string, over: Record<string, unknown> = {}) => ({
    route, source: "stellar:testnet", destination: "eip155:11155111", asset: "a", destinationAsset: "b",
    actions: ["TRANSFER", "REFERENCE_DEPOSIT"], evidence: "LIVE_VERIFIED", available: true, reason: "ok",
    checkedAt: "2026-12-22T11:55:00Z", ...over,
  }) as never;
  const OUT = "cctp-stellar-sepolia-usdc-v1";
  const IN = "cctp-sepolia-stellar-usdc-v1";
  const USDC = "stellar:testnet/credit/USDC:G";

  it("SET-16 outbound is usable with action and recovery; inbound drops the action and recovery", () => {
    const o = svc.directionalCapability(OUT, cap(OUT), NOW);
    assert.equal(o.usable, true);
    assert.equal(o.recovery, true);
    assert.deepEqual(o.actions, ["TRANSFER", "REFERENCE_DEPOSIT"]);
    const i = svc.directionalCapability(IN, cap(IN), NOW);
    assert.deepEqual(i.actions, ["TRANSFER"]);
    assert.equal(i.recovery, false);
    assert.equal(svc.checkRouteRequest({ route: IN, asset: USDC, action: "REFERENCE_DEPOSIT", cap: cap(IN), nowMs: NOW }).code, "ROUTE_OPERATION_UNSUPPORTED");
  });

  it("SET-16 rejects ORBLZ with USDC, unknown routes, and treats stale or unverified evidence as unusable", () => {
    const L = "oft-stellar-sepolia-orblz-v1";
    assert.equal(svc.checkRouteRequest({ route: L, asset: USDC, action: "TRANSFER", cap: cap(L), nowMs: NOW }).code, "UNSUPPORTED_ROUTE");
    assert.equal(svc.checkRouteRequest({ route: "nope", asset: USDC, action: "TRANSFER", cap: undefined, nowMs: NOW }).code, "UNSUPPORTED_ROUTE");
    const stale = svc.directionalCapability(OUT, cap(OUT, { checkedAt: "2026-12-22T11:00:00Z" }), NOW);
    assert.equal(stale.health, "UNKNOWN");
    assert.equal(stale.usable, false);
    assert.equal(svc.directionalCapability(OUT, cap(OUT, { evidence: "UNVERIFIED" }), NOW).usable, false);
    assert.equal(svc.checkRouteRequest({ route: OUT, asset: USDC, action: "TRANSFER", cap: cap(OUT, { checkedAt: "bad" }), nowMs: NOW }).code, "DEPENDENCY_UNAVAILABLE");
    assert.equal(svc.checkRouteRequest({ route: OUT, asset: USDC, action: "TRANSFER", cap: cap(OUT), nowMs: NOW }).allowed, true);
  });

  it("SET-16 message-only delivery is not transfer proof", () => {
    assert.equal(svc.isTransferProof({ txId: "t", messageId: "m", actual: "5" }), true);
    assert.equal(svc.isTransferProof({ txId: "", messageId: "m", actual: "5" }), false);
    assert.equal(svc.isTransferProof({ txId: "t", messageId: "m", actual: "0" }), false);
    assert.equal(svc.isTransferProof(null), false);
  });

  it("SET-07 two tenants on one asset keep separate claims; debit above balance is rejected", () => {
    const claim = (orgId: string, remaining: string, state = "RECOVERABLE") =>
      ({ id: orgId + remaining, orgId, receiptId: "r", beneficiary: "0x", asset: USDC, funded: "100", remaining, state }) as never;
    const claims = [claim("A", "40"), claim("B", "70"), claim("A", "5", "SPENT")];
    assert.equal(svc.effectiveClaim(claims, "A"), 40n);
    assert.equal(svc.effectiveClaim(claims, "B"), 70n);
    assert.equal(svc.checkClaimDebit(claim("B", "70"), "A", "1").code, "NOT_FOUND");
    assert.equal(svc.checkClaimDebit(claim("A", "40"), "A", "41").code, "INVALID_AMOUNT");
    assert.equal(svc.checkClaimDebit(claim("A", "40"), "A", "40").allowed, true);
  });

  it("interrupted signing resumes from server state without a queued duplicate", () => {
    const base = { activeWallet: "GA", expectedWallet: "GA", approvalExpiresAt: "2026-12-22T13:00:00Z", nowMs: NOW };
    const unknown = session.planSigningResume({ ...base, status: "SUBMISSION_UNKNOWN", activeWallet: "GZ" });
    assert.equal(unknown.action, "POLL");
    assert.equal((unknown as { queueSubmit: boolean }).queueSubmit, false);
    assert.equal(session.planSigningResume({ ...base, status: "COMPLETED" }).action, "NONE");
    assert.equal(session.planSigningResume({ ...base, status: "PREPARED" }).action, "SIGN");
  });

  it("blocks the wrong wallet and stale authorization before a new signature", () => {
    const base = { status: "PREPARED" as const, activeWallet: "GA", expectedWallet: "GA", approvalExpiresAt: "2026-12-22T13:00:00Z", nowMs: NOW };
    const wrong = session.planSigningResume({ ...base, activeWallet: "GB" });
    assert.equal(wrong.action === "BLOCK" && wrong.code, "FORBIDDEN");
    const stale = session.planSigningResume({ ...base, approvalExpiresAt: "2026-12-22T11:00:00Z" });
    assert.equal(stale.action === "BLOCK" && stale.code, "STATE_CONFLICT");
    assert.equal(session.planSigningResume({ ...base, approvalExpiresAt: null }).action, "BLOCK");
  });
});

it("stored quotes survive a reload, reject bad entries and report time left", () => {
  const data = new Map<string, string>();
  const storage = { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
  const quote = { id: "q1", gross: "10000000", expiresAt: "2026-12-22T12:02:00Z" } as never;
  session.rememberQuote(storage, quote);
  assert.deepEqual(session.storedQuote(storage, "q1"), quote);
  data.set("orbitra.quotes", JSON.stringify([{ id: "q2", gross: "1e9", expiresAt: "x" }]));
  assert.equal(session.storedQuote(storage, "q2"), undefined);
  data.set("orbitra.quotes", "{");
  assert.equal(session.storedQuote(storage, "q1"), undefined);
  assert.equal(session.quoteSecondsLeft("2026-12-22T12:02:00Z", Date.parse("2026-12-22T12:00:00Z")), 120);
  assert.equal(session.quoteSecondsLeft("2026-12-22T12:02:00Z", Date.parse("2026-12-22T13:00:00Z")), 0);
  assert.equal(session.quoteSecondsLeft(undefined, 0), null);
  // The page's one-shot expiry timer waits `left` seconds; that must land on an expired quote.
  const now = Date.parse("2026-12-22T12:00:00.400Z");
  const left = session.quoteSecondsLeft("2026-12-22T12:02:00Z", now)!;
  assert.equal(session.quoteSecondsLeft("2026-12-22T12:02:00Z", now + left * 1000), 0);
});
