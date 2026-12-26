import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createRequire, register } from "node:module";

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
  import.meta.url
);

const ctrl = await import("../../apps/web/src/wallet-controller.ts");

function makeFakeWindow(legacyEthereum?: unknown) {
  const target = new EventTarget();
  let activeListeners = 0;
  return {
    ethereum: legacyEthereum,
    listenerCount: () => activeListeners,
    addEventListener(type: string, listener: EventListener) {
      activeListeners += 1;
      target.addEventListener(type, listener);
    },
    removeEventListener(type: string, listener: EventListener) {
      activeListeners = Math.max(0, activeListeners - 1);
      target.removeEventListener(type, listener);
    },
    dispatchEvent(ev: Event) {
      return target.dispatchEvent(ev);
    },
  };
}

function makeFakeEvmProvider(opts: {
  address: string;
  chainIdHex: string;
  onSend?: () => void;
}) {
  const listeners = new Map<string, Set<(...args: unknown[]) => void>>();
  let chain = opts.chainIdHex;
  let addr = opts.address;
  return {
    setChain: (c: string) => { chain = c; },
    setAddress: (a: string) => { addr = a; },
    emit: (event: string, ...args: unknown[]) => {
      for (const fn of listeners.get(event) ?? []) fn(...args);
    },
    listenerCount: () => {
      let n = 0;
      for (const s of listeners.values()) n += s.size;
      return n;
    },
    async request(args: { method: string; params?: unknown }) {
      if (args.method === "eth_requestAccounts" || args.method === "eth_accounts") {
        return [addr];
      }
      if (args.method === "eth_chainId") {
        return chain;
      }
      if (args.method === "eth_sendTransaction") {
        opts.onSend?.();
        return "0x" + "aa".repeat(32);
      }
      throw new Error(`unexpected method ${args.method}`);
    },
    on(event: string, fn: (...args: unknown[]) => void) {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event)!.add(fn);
    },
    removeListener(event: string, fn: (...args: unknown[]) => void) {
      listeners.get(event)?.delete(fn);
    },
  };
}

function makeFakeStellar(opts: {
  address: string;
  networkPassphrase: string;
  onSign?: () => void;
}) {
  let initCalls = 0;
  let unsubCalls = 0;
  let subCb: ((ev: { address?: string; networkPassphrase?: string; disconnected?: boolean }) => void) | null = null;
  let net = opts.networkPassphrase;
  return {
    initCalls: () => initCalls,
    unsubCalls: () => unsubCalls,
    setNetwork: (n: string) => { net = n; },
    emitChange: (ev: { address?: string; networkPassphrase?: string; disconnected?: boolean }) => {
      subCb?.(ev);
    },
    async initOnce() { initCalls += 1; },
    async listSupported() {
      return [
        { id: "varial", name: "Varial", isAvailable: true },
        { id: "xbull", name: "xBull", isAvailable: true },
        { id: "hana", name: "Hana", isAvailable: false },
        { id: "albedo", name: "Albedo", isAvailable: true },
        { id: "wallet-connect", name: "WalletConnect", isAvailable: true },
      ];
    },
    async connect() { return { address: opts.address, networkPassphrase: net }; },
    async getLiveState() { return { address: opts.address, networkPassphrase: net }; },
    async signTransaction() {
      opts.onSign?.();
      return { signedTxXdr: "AAAA_SIGNED", signerAddress: opts.address };
    },
    async signMessage() {
      opts.onSign?.();
      return { signedMessage: "SIG", signerAddress: opts.address };
    },
    subscribe(cb: (ev: { address?: string; networkPassphrase?: string; disconnected?: boolean }) => void) {
      subCb = cb;
      return () => {
        subCb = null;
        unsubCalls += 1;
      };
    },
    async disconnect() {},
  };
}

const VALID_G = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const VALID_EVM = "0x1212121212121212121212121212121212121212";

describe("W5-B OrbitraWalletController (SWK allowlist + EIP-6963 + SE-R3-01)", () => {
  it("gates allowlist and drops legacy window.ethereum once an allowlisted EIP-6963 provider announces", async () => {
    const legacy = makeFakeEvmProvider({ address: VALID_EVM, chainIdHex: "0xaa36a7" });
    const win = makeFakeWindow(legacy);
    const stellar = makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const c = new ctrl.OrbitraWalletController({ window: win, stellar });

    const list1 = await c.init();
    assert.ok(list1.some((w) => w.id === "legacy-injected" && w.label === "Injected EVM Wallet"));
    assert.equal(list1.some((w) => w.label.toLowerCase().includes("walletconnect")), false);
    assert.equal(list1.filter((w) => w.ecosystem === "stellar").length, 5);
    assert.ok(list1.some((w) => w.id === "varial" && w.label === "Varial"));
    assert.ok(list1.some((w) => w.id === "lobstr" && w.label === "LOBSTR"));

    // Non-allowlisted RDNS is ignored
    win.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: {
        info: { uuid: "1", name: "Fake", icon: "", rdns: "com.evil.wallet" },
        provider: legacy,
      },
    }));
    assert.ok(c.getSnapshot().candidates.some((w) => w.id === "legacy-injected"));

    // Allowlisted io.rabby replaces legacy fallback immediately
    win.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: {
        info: { uuid: "2", name: "Rabby", icon: "", rdns: "io.rabby" },
        provider: legacy,
      },
    }));
    const list2 = c.getSnapshot().candidates;
    assert.equal(list2.some((w) => w.id === "legacy-injected"), false);
    assert.ok(list2.some((w) => w.id === "io.rabby"));
    c.dispose();
  });

  it("names a locked wallet that returns no account", async () => {
    const win = makeFakeWindow(makeFakeEvmProvider({ address: "", chainIdHex: "0xaa36a7" }));
    const stellar = makeFakeStellar({ address: "", networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const c = new ctrl.OrbitraWalletController({ window: win, stellar });
    await c.init();
    win.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: { info: { uuid: "1", name: "Rabby", icon: "", rdns: "io.rabby" }, provider: makeFakeEvmProvider({ address: "", chainIdHex: "0xaa36a7" }) },
    }));
    for (const [eco, id] of [["evm", "io.rabby"], ["stellar", "varial"]] as const) {
      await assert.rejects(c.connect(eco, id), { code: "PROVIDER_UNAVAILABLE", message: /Unlock/ });
      assert.equal(c.getSnapshot().activeScope, null);
    }
    c.dispose();
  });

  it("sanitizes untrusted EIP-6963 name and strips SVG/remote icons", async () => {
    const win = makeFakeWindow();
    const stellar = makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const c = new ctrl.OrbitraWalletController({ window: win, stellar });
    await c.init();

    win.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: {
        info: {
          uuid: "mm-1",
          name: "<script>alert(1)</script> MetaMask Super Long Brand Name Over 48 Characters",
          icon: "data:image/svg+xml;base64,PHN2Zz4=",
          rdns: "io.metamask",
        },
        provider: makeFakeEvmProvider({ address: VALID_EVM, chainIdHex: "0xaa36a7" }),
      },
    }));
    const mm = c.getSnapshot().candidates.find((w) => w.id === "io.metamask");
    assert.ok(mm);
    assert.ok(mm.label.length <= 48);
    assert.equal(mm.label.includes("<"), false);
    assert.equal(mm.iconDataUri, null);
    assert.equal(ctrl.sanitizeWalletIconDataUri("https://evil.test/x.png"), null);
    c.dispose();
  });

  it("fails closed on NETWORK_MISMATCH before prompting either wallet", async () => {
    let evmSends = 0;
    let stellarSigns = 0;
    const evm = makeFakeEvmProvider({ address: VALID_EVM, chainIdHex: "0xaa36a7", onSend: () => { evmSends += 1; } });
    const win = makeFakeWindow();
    const stellar = makeFakeStellar({
      address: VALID_G,
      networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE,
      onSign: () => { stellarSigns += 1; },
    });
    const c = new ctrl.OrbitraWalletController({ window: win, stellar });
    await c.init();
    win.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: { info: { uuid: "1", name: "MetaMask", icon: "", rdns: "io.metamask" }, provider: evm },
    }));

    await c.connect("evm", "io.metamask");
    c.setUnsignedPreparation({
      preparationId: "p-evm",
      ecosystem: "evm",
      networkId: "eip155:11155111",
      address: VALID_EVM,
      payloadDigest: "0x" + "11".repeat(32),
      payload: { kind: "evm-tx", to: VALID_EVM, data: "0x", valueHex: "0x0" },
    });
    evm.setChain("0x1");
    await assert.rejects(() => c.signPrepared("p-evm"), /Switch wallet to Ethereum Sepolia/);
    assert.equal(evmSends, 0);

    await c.connect("stellar", "varial");
    c.setUnsignedPreparation({
      preparationId: "p-xlm",
      ecosystem: "stellar",
      networkId: "stellar:testnet",
      address: VALID_G,
      payloadDigest: "0x" + "22".repeat(32),
      payload: { kind: "stellar-xdr", unsignedXdr: "AAAA", networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE },
    });
    stellar.setNetwork("Public Global Stellar Network ; September 2015");
    await assert.rejects(() => c.signPrepared("p-xlm"), /Switch wallet to Stellar Testnet/);
    assert.equal(stellarSigns, 0);
    c.dispose();
  });

  it("increments scopeEpoch and clears unsignedPreparation while preserving SUBMISSION_UNKNOWN evidence", async () => {
    const evm = makeFakeEvmProvider({ address: VALID_EVM, chainIdHex: "0xaa36a7" });
    const win = makeFakeWindow();
    const stellar = makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const c = new ctrl.OrbitraWalletController({ window: win, stellar });
    await c.init();
    win.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: { info: { uuid: "1", name: "MetaMask", icon: "", rdns: "io.metamask" }, provider: evm },
    }));
    await c.connect("evm", "io.metamask");
    const epochBefore = c.getSnapshot().scopeEpoch;
    c.setUnsignedPreparation({
      preparationId: "p-1",
      ecosystem: "evm",
      networkId: "eip155:11155111",
      address: VALID_EVM,
      payloadDigest: "0x" + "11".repeat(32),
      payload: { kind: "evm-tx", to: VALID_EVM, data: "0x", valueHex: "0x0" },
    });
    c.recordSubmissionUnknown({
      intentId: "int-1",
      ecosystem: "evm",
      originAddress: VALID_EVM,
      originNetworkId: "eip155:11155111",
      txHashOrDigest: "0x" + "33".repeat(32),
      recordedAtIso: "2026-12-19T00:00:00Z",
      reason: "timeout",
    });

    evm.emit("accountsChanged", ["0x2222222222222222222222222222222222222222"]);
    const after = c.getSnapshot();
    assert.ok(after.scopeEpoch > epochBefore);
    assert.equal(after.activeScope, null);
    assert.equal(after.unsignedPreparation, null);
    assert.equal(after.inFlightEvidence.length, 1);
    assert.equal(after.inFlightEvidence[0].intentId, "int-1");
    assert.equal(after.inFlightEvidence[0].originMismatch, true);
    c.dispose();
  });

  it("cleans up listeners on dispose and rejects secret seed inputs without echoing them", async () => {
    const win = makeFakeWindow();
    const stellar = makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const c = new ctrl.OrbitraWalletController({ window: win, stellar });
    await c.init();
    assert.equal(win.listenerCount(), 1);
    c.dispose();
    assert.equal(win.listenerCount(), 0);
    assert.equal(stellar.unsubCalls(), 1);

    const syntheticSeed = "S" + "A".repeat(55);
    assert.throws(
      () => ctrl.rejectSecretSeedInput(syntheticSeed),
      (err: Error) => !err.message.includes(syntheticSeed)
    );
    const syntheticHex = "0x" + "ab".repeat(32);
    assert.throws(
      () => ctrl.rejectSecretSeedInput(syntheticHex),
      (err: Error) => !err.message.includes(syntheticHex)
    );
  });

  it("guards signStellarXdr and signEvmPersonalMessage against network mismatch, rejection, mid-flight switch, and thrown pre-checks", async () => {
    let evmSignCalls = 0;
    let stellarSignCalls = 0;
    let failGetLiveState = false;
    let rejectNext = false;
    const evm = makeFakeEvmProvider({ address: VALID_EVM, chainIdHex: "0xaa36a7" });
    const origReq = evm.request.bind(evm);
    evm.request = async (args: { method: string; params?: unknown }) => {
      if (args.method === "personal_sign") {
        evmSignCalls += 1;
        if (rejectNext) throw { code: 4001, message: "User rejected" };
        return "0x" + "cc".repeat(65);
      }
      return origReq(args);
    };

    const stellar = makeFakeStellar({
      address: VALID_G,
      networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE,
    });
    const origGetLive = stellar.getLiveState.bind(stellar);
    stellar.getLiveState = async () => {
      if (failGetLiveState) throw new Error("extension locked");
      return origGetLive();
    };
    const origSignTx = stellar.signTransaction.bind(stellar);
    stellar.signTransaction = async () => {
      stellarSignCalls += 1;
      if (rejectNext) throw { code: 4001, message: "User declined" };
      return origSignTx();
    };

    const win = makeFakeWindow();
    const c = new ctrl.OrbitraWalletController({ window: win, stellar });
    await c.init();
    win.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: { info: { uuid: "mm-2", name: "MetaMask", icon: "", rdns: "io.metamask" }, provider: evm },
    }));

    // EVM happy path, user rejection, and wrong network
    await c.connect("evm", "io.metamask");
    const signedMsg = await c.signEvmPersonalMessage("Tallyrail R3 challenge");
    assert.equal(signedMsg.signature, "0x" + "cc".repeat(65));
    assert.equal(c.getSnapshot().status, "READY");

    rejectNext = true;
    await assert.rejects(() => c.signEvmPersonalMessage("Tallyrail R3 reject"), (e: { code?: string }) => e.code === "USER_REJECTED");
    assert.equal(c.getSnapshot().status, "READY");
    rejectNext = false;

    evm.setChain("0x1");
    await assert.rejects(() => c.signEvmPersonalMessage("Tallyrail R3 wrong net"), (e: { code?: string }) => e.code === "NETWORK_MISMATCH");
    assert.equal(c.getSnapshot().status, "WRONG_NETWORK");
    assert.equal(evmSignCalls, 2);

    // Stellar happy path, locked-extension throw recovery, rejection, and wrong network
    await c.connect("stellar", "varial");
    const xdrRes = await c.signStellarXdr("AAAA_UNSIGNED");
    assert.equal(xdrRes.signedTxXdr, "AAAA_SIGNED");
    assert.equal(c.getSnapshot().status, "READY");

    failGetLiveState = true;
    await assert.rejects(() => c.signStellarXdr("AAAA_LOCKED"), (e: { code?: string }) => e.code === "SIGNING_FAILED");
    assert.equal(c.getSnapshot().status, "READY");
    failGetLiveState = false;

    rejectNext = true;
    await assert.rejects(() => c.signStellarXdr("AAAA_REJECT"), (e: { code?: string }) => e.code === "USER_REJECTED");
    assert.equal(c.getSnapshot().status, "READY");
    rejectNext = false;

    stellar.setNetwork("Public Global Stellar Network ; September 2015");
    await assert.rejects(() => c.signStellarXdr("AAAA_WRONG_NET"), (e: { code?: string }) => e.code === "NETWORK_MISMATCH");
    assert.equal(c.getSnapshot().status, "WRONG_NETWORK");
    assert.equal(stellarSignCalls, 2);

    // Mid-flight account switch invalidates signing result cleanly
    stellar.setNetwork(ctrl.STELLAR_TESTNET_PASSPHRASE);
    await c.connect("stellar", "varial");
    stellar.signTransaction = async () => {
      stellar.emitChange({ address: "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5" });
      return { signedTxXdr: "AAAA_STALE", signerAddress: VALID_G };
    };
    await assert.rejects(() => c.signStellarXdr("AAAA_MIDFLIGHT"), (e: { code?: string }) => e.code === "SCOPE_CHANGED_MID_FLIGHT");
    assert.equal(c.getSnapshot().activeScope, null);
    c.dispose();
  });

  it("maps legacy freighter alias to varial id", async () => {
    const seenIds: string[] = [];
    const base = makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const stellar = {
      ...base,
      async connect(id: string) {
        seenIds.push(id);
        return base.connect();
      },
    };
    const c = new ctrl.OrbitraWalletController({ window: makeFakeWindow(), stellar });
    await c.init();
    const scope = await c.connect("stellar", "freighter" as "varial");
    assert.equal(scope.candidateId, "varial");
    assert.deepEqual(seenIds, ["varial"]);
    c.dispose();
  });

  it("cancels a hanging connect attempt and discards late resolution or rejection", async () => {
    let resolveLate!: (v: { address: string; networkPassphrase: string }) => void;
    let rejectLate!: (e: Error) => void;
    let attempt = 0;
    const base = makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const stellar = {
      ...base,
      connect() {
        attempt += 1;
        if (attempt === 1) {
          return new Promise<{ address: string; networkPassphrase: string }>((resolve) => {
            resolveLate = resolve;
          });
        }
        return new Promise<{ address: string; networkPassphrase: string }>((_, reject) => {
          rejectLate = reject;
        });
      },
    };
    const c = new ctrl.OrbitraWalletController({ window: makeFakeWindow(), stellar, connectTimeoutMs: 500 });
    await c.init();

    const p1 = c.connect("stellar", "varial");
    assert.equal(c.getSnapshot().status, "CONNECTING");
    const epoch1 = c.getSnapshot().scopeEpoch;
    c.cancelConnect();
    assert.equal(c.getSnapshot().status, "IDLE");
    assert.ok(c.getSnapshot().scopeEpoch > epoch1);
    assert.equal(c.getSnapshot().lastError?.code, "USER_REJECTED");

    resolveLate({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    await assert.rejects(() => p1, (e: { code?: string }) => e.code === "SCOPE_CHANGED_MID_FLIGHT");
    assert.equal(c.getSnapshot().activeScope, null);
    assert.equal(c.getSnapshot().status, "IDLE");

    const p2 = c.connect("stellar", "varial");
    c.cancelConnect();
    rejectLate(new Error("late extension failure"));
    await assert.rejects(() => p2, (e: { code?: string }) => e.code === "SCOPE_CHANGED_MID_FLIGHT");
    assert.equal(c.getSnapshot().lastError?.message, "Connection cancelled.");
    c.dispose();
  });

  it("times out a hanging stellar or EVM connect attempt and restores IDLE cleanly", async () => {
    const neverStellar = {
      ...makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE }),
      connect() {
        return new Promise<{ address: string; networkPassphrase: string }>(() => {});
      },
    };
    const neverEvm = makeFakeEvmProvider({ address: VALID_EVM, chainIdHex: "0xaa36a7" });
    neverEvm.request = async (args: { method: string }) => {
      if (args.method === "eth_requestAccounts") {
        return new Promise(() => {});
      }
      return "0xaa36a7";
    };
    const win = makeFakeWindow();
    const c = new ctrl.OrbitraWalletController({
      window: win,
      stellar: neverStellar,
      connectTimeoutMs: 25,
    });
    await c.init();
    win.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: { info: { uuid: "mm-t", name: "MetaMask", icon: "", rdns: "io.metamask" }, provider: neverEvm },
    }));

    await assert.rejects(
      () => c.connect("stellar", "varial"),
      /timed out/i
    );
    assert.equal(c.getSnapshot().status, "IDLE");
    assert.equal(c.getSnapshot().lastError?.code, "PROVIDER_UNAVAILABLE");

    await assert.rejects(
      () => c.connect("evm", "io.metamask"),
      /timed out/i
    );
    assert.equal(c.getSnapshot().status, "IDLE");
    assert.equal(c.getSnapshot().lastError?.code, "PROVIDER_UNAVAILABLE");
    c.dispose();
  });

  it("gates mobile WalletConnect on 32-hex NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID and routes sendEvmTransaction through EIP-6963", async () => {
    const prevEnv = process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID;
    try {
      process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID = "not-a-valid-project-id";
      assert.equal(ctrl.walletConnectProjectId(), null);

      process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID = "0123456789abcdef0123456789abcdef";
      assert.equal(ctrl.walletConnectProjectId(), "0123456789abcdef0123456789abcdef");

      let evmSends = 0;
      const evm = makeFakeEvmProvider({
        address: VALID_EVM,
        chainIdHex: "0xaa36a7",
        onSend: () => {
          evmSends += 1;
        },
      });
      const win = makeFakeWindow();
      const stellar = makeFakeStellar({
        address: VALID_G,
        networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE,
      });
      const c = new ctrl.OrbitraWalletController({ window: win, stellar });
      const candidates = await c.init();
      const wc = candidates.find((w) => w.id === "wallet_connect");
      assert.ok(wc);
      assert.equal(wc.transport, "walletconnect");
      assert.equal(candidates.filter((w) => w.ecosystem === "stellar").length, 6);

      const wcScope = await c.connect("stellar", "wallet_connect");
      assert.equal(wcScope.candidateId, "wallet_connect");

      win.dispatchEvent(
        new CustomEvent("eip6963:announceProvider", {
          detail: { info: { uuid: "1", name: "Rabby", icon: "", rdns: "io.rabby" }, provider: evm },
        })
      );
      await c.connect("evm", "io.rabby");
      const sent = await c.sendEvmTransaction({
        to: VALID_EVM,
        data: "0x095ea7b3",
        valueHex: "0x0",
        chainIdHex: "0xaa36a7",
      });
      assert.equal(sent.txHash, "0x" + "aa".repeat(32));
      assert.equal(evmSends, 1);
      c.dispose();
    } finally {
      if (prevEnv === undefined) {
        delete process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID;
      } else {
        process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID = prevEnv;
      }
    }
  });

  it("persists public wallet choice cleanly across reloads using silent EVM eth_accounts and Stellar restore", async () => {
    const storeMap = new Map<string, string>();
    const storage = {
      getItem: (k: string) => storeMap.get(k) ?? null,
      setItem: (k: string, v: string) => { storeMap.set(k, v); },
      removeItem: (k: string) => { storeMap.delete(k); },
    };

    let ethRequestAccountsCalls = 0;
    let ethAccountsCalls = 0;
    const evm = makeFakeEvmProvider({ address: VALID_EVM, chainIdHex: "0xaa36a7" });
    const baseReq = evm.request.bind(evm);
    evm.request = async (args: { method: string; params?: unknown }) => {
      if (args.method === "eth_requestAccounts") ethRequestAccountsCalls += 1;
      if (args.method === "eth_accounts") ethAccountsCalls += 1;
      return baseReq(args);
    };

    // Session 1: user connects MetaMask
    const win1 = makeFakeWindow();
    const stellar1 = makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const c1 = new ctrl.OrbitraWalletController({ window: win1, storage, stellar: stellar1 });
    await c1.init();
    win1.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: { info: { uuid: "mm-r", name: "MetaMask", icon: "", rdns: "io.metamask" }, provider: evm },
    }));
    await c1.connect("evm", "io.metamask");
    assert.equal(ethRequestAccountsCalls, 1);
    const savedRaw = storeMap.get(ctrl.WALLET_CHOICE_STORAGE_NAME);
    assert.ok(savedRaw);
    assert.equal(savedRaw.includes(VALID_EVM.toLowerCase()), true);
    c1.dispose();

    // Session 2 (reload): silent restore uses eth_accounts ONLY even if EIP-6963 announces after init()
    ethRequestAccountsCalls = 0;
    ethAccountsCalls = 0;
    const win2 = makeFakeWindow();
    const stellar2 = makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const c2 = new ctrl.OrbitraWalletController({ window: win2, storage, stellar: stellar2 });
    await c2.init();
    assert.equal(c2.getSnapshot().activeScope, null);
    win2.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: { info: { uuid: "mm-r2", name: "MetaMask", icon: "", rdns: "io.metamask" }, provider: evm },
    }));
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(ethRequestAccountsCalls, 0);
    assert.equal(ethAccountsCalls, 1);
    assert.equal(c2.getSnapshot().status, "READY");
    assert.equal(c2.getSnapshot().activeScope?.address, VALID_EVM.toLowerCase());
    await c2.disconnect();
    assert.equal(storeMap.has(ctrl.WALLET_CHOICE_STORAGE_NAME), false);
    c2.dispose();

    // Session 3 (Stellar Varial restore + secret rejection in saved storage)
    let restoredId: string | null = null;
    const stellar3 = {
      ...makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE }),
      async restore(id: string, addr: string) {
        restoredId = id;
        return addr === VALID_G
          ? { address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE }
          : null;
      },
    };
    const c3 = new ctrl.OrbitraWalletController({ window: makeFakeWindow(), storage, stellar: stellar3 });
    await c3.init();
    await c3.connect("stellar", "varial");
    c3.dispose();

    const c4 = new ctrl.OrbitraWalletController({ window: makeFakeWindow(), storage, stellar: stellar3 });
    await c4.init();
    assert.equal(restoredId, "varial");
    assert.equal(c4.getSnapshot().status, "READY");
    assert.equal(c4.getSnapshot().activeScope?.address, VALID_G);
    c4.dispose();

    // Corrupt/secret saved payload must never restore or leak
    storeMap.set(
      ctrl.WALLET_CHOICE_STORAGE_NAME,
      JSON.stringify({ ecosystem: "stellar", candidateId: "varial", address: "S" + "A".repeat(55) })
    );
    assert.equal(ctrl.readSavedWalletChoice(storage), null);
  });

  it("shares one singleton controller across callers and cryptographically verifies signed Stellar XDR", async () => {
    const sharedA = ctrl.getSharedWalletController();
    const sharedB = ctrl.getSharedWalletController();
    assert.equal(sharedA, sharedB);
    assert.equal(ctrl.peekSharedWalletController(), sharedA);
    ctrl.__resetSharedWalletControllerForTests();
    assert.equal(ctrl.peekSharedWalletController(), null);

    const requireFromWeb = createRequire(new URL("../../apps/web/package.json", import.meta.url));
    const { Account, Keypair, Memo, Networks, Operation, TransactionBuilder } = requireFromWeb(
      "@stellar/stellar-sdk"
    ) as typeof import("@stellar/stellar-sdk");
    const kp = Keypair.random();
    const wrongKp = Keypair.random();

    const buildUnsigned = (networkPassphrase: string, memoText: string) =>
      new TransactionBuilder(new Account(kp.publicKey(), "1"), {
        fee: "100",
        networkPassphrase,
      })
        .addOperation(Operation.manageData({ name: "orbitra_auth", value: "1" }))
        .addMemo(Memo.text(memoText))
        .setTimeout(60)
        .build();

    const tx = buildUnsigned(Networks.TESTNET, "valid");
    const unsignedXdr = tx.toXDR();

    const signedValidTx = TransactionBuilder.fromXDR(unsignedXdr, Networks.TESTNET);
    signedValidTx.sign(kp);
    const validSignedXdr = signedValidTx.toXDR();

    const signedWrongKeyTx = TransactionBuilder.fromXDR(unsignedXdr, Networks.TESTNET);
    signedWrongKeyTx.sign(wrongKp);
    const wrongKeyXdr = signedWrongKeyTx.toXDR();

    const tamperedTx = buildUnsigned(Networks.TESTNET, "tampered");
    tamperedTx.sign(kp);
    const tamperedXdr = tamperedTx.toXDR();

    const publicNetTx = buildUnsigned(Networks.PUBLIC, "valid");
    publicNetTx.sign(kp);
    const wrongNetworkSigXdr = publicNetTx.toXDR();

    let nextSignedXdr = validSignedXdr;
    const baseStellar = makeFakeStellar({
      address: kp.publicKey(),
      networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE,
    });
    const stellar = {
      ...baseStellar,
      async signTransaction() {
        return { signedTxXdr: nextSignedXdr, signerAddress: kp.publicKey() };
      },
    };
    const c = new ctrl.OrbitraWalletController({ window: makeFakeWindow(), stellar });
    await c.init();
    await c.connect("stellar", "varial");

    const okRes = await c.signStellarXdr(unsignedXdr, ctrl.STELLAR_TESTNET_PASSPHRASE);
    assert.equal(okRes.signedTxXdr, validSignedXdr);
    assert.equal(c.getSnapshot().status, "READY");

    nextSignedXdr = "";
    await assert.rejects(
      () => c.signStellarXdr(unsignedXdr, ctrl.STELLAR_TESTNET_PASSPHRASE),
      (e: { code?: string }) => e.code === "SIGNING_FAILED"
    );

    nextSignedXdr = wrongKeyXdr;
    await assert.rejects(
      () => c.signStellarXdr(unsignedXdr, ctrl.STELLAR_TESTNET_PASSPHRASE),
      (e: { code?: string }) => e.code === "SIGNING_FAILED"
    );

    nextSignedXdr = tamperedXdr;
    await assert.rejects(
      () => c.signStellarXdr(unsignedXdr, ctrl.STELLAR_TESTNET_PASSPHRASE),
      (e: { code?: string }) => e.code === "SIGNING_FAILED"
    );

    nextSignedXdr = wrongNetworkSigXdr;
    await assert.rejects(
      () => c.signStellarXdr(unsignedXdr, ctrl.STELLAR_TESTNET_PASSPHRASE),
      (e: { code?: string }) => e.code === "SIGNING_FAILED"
    );
    assert.equal(c.getSnapshot().status, "READY");
    c.dispose();
  });

  it("clears stale saved choice on account/wallet error paths and enforces WRONG_NETWORK on silent EVM reload", async () => {
    const storeMap = new Map<string, string>();
    const storage = {
      getItem: (k: string) => storeMap.get(k) ?? null,
      setItem: (k: string, v: string) => { storeMap.set(k, v); },
      removeItem: (k: string) => { storeMap.delete(k); },
    };

    // 1) Popup-only wallets (albedo / xbull) must never persist to storage
    const sBase = makeFakeStellar({ address: VALID_G, networkPassphrase: ctrl.STELLAR_TESTNET_PASSPHRASE });
    const cPopup = new ctrl.OrbitraWalletController({ window: makeFakeWindow(), storage, stellar: sBase });
    await cPopup.init();
    await cPopup.connect("stellar", "albedo");
    assert.equal(storeMap.has(ctrl.WALLET_CHOICE_STORAGE_NAME), false);

    // 2) Connecting Varial persists choice; Stellar account switch event clears stale saved address
    await cPopup.connect("stellar", "varial");
    assert.equal(storeMap.has(ctrl.WALLET_CHOICE_STORAGE_NAME), true);
    sBase.emitChange({ address: "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5" });
    assert.equal(cPopup.getSnapshot().activeScope, null);
    assert.equal(storeMap.has(ctrl.WALLET_CHOICE_STORAGE_NAME), false);
    cPopup.dispose();

    // 3) EVM silent reload on wrong network (0x1 Mainnet) keeps WRONG_NETWORK and blocks sendEvmTransaction
    let ethReqCalls = 0;
    let ethSendCalls = 0;
    const evmWrongNet = makeFakeEvmProvider({
      address: VALID_EVM,
      chainIdHex: "0x1",
      onSend: () => { ethSendCalls += 1; },
    });
    const origReq = evmWrongNet.request.bind(evmWrongNet);
    evmWrongNet.request = async (args: { method: string; params?: unknown }) => {
      if (args.method === "eth_requestAccounts") ethReqCalls += 1;
      return origReq(args);
    };
    storeMap.set(
      ctrl.WALLET_CHOICE_STORAGE_NAME,
      JSON.stringify({ ecosystem: "evm", candidateId: "io.metamask", address: VALID_EVM.toLowerCase() })
    );
    const winWrong = makeFakeWindow();
    const cWrong = new ctrl.OrbitraWalletController({ window: winWrong, storage, stellar: sBase });
    await cWrong.init();
    winWrong.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: { info: { uuid: "mm-w", name: "MetaMask", icon: "", rdns: "io.metamask" }, provider: evmWrongNet },
    }));
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(ethReqCalls, 0);
    assert.equal(cWrong.getSnapshot().status, "WRONG_NETWORK");
    assert.equal(cWrong.getSnapshot().activeScope?.networkMatched, false);
    await assert.rejects(
      () => cWrong.sendEvmTransaction({ to: VALID_EVM, data: "0x" }),
      (e: { code?: string }) => e.code === "NETWORK_MISMATCH"
    );
    assert.equal(ethSendCalls, 0);

    // 4) EVM account switch to a different address clears stale saved choice immediately
    evmWrongNet.emit("accountsChanged", ["0x2222222222222222222222222222222222222222"]);
    assert.equal(cWrong.getSnapshot().activeScope, null);
    assert.equal(storeMap.has(ctrl.WALLET_CHOICE_STORAGE_NAME), false);
    cWrong.dispose();

    // 5) Reload when MetaMask returns a different eth_accounts[0] clears stale saved choice without activating
    storeMap.set(
      ctrl.WALLET_CHOICE_STORAGE_NAME,
      JSON.stringify({ ecosystem: "evm", candidateId: "io.metamask", address: VALID_EVM.toLowerCase() })
    );
    evmWrongNet.setAddress("0x3333333333333333333333333333333333333333");
    const winMismatch = makeFakeWindow();
    const cMismatch = new ctrl.OrbitraWalletController({ window: winMismatch, storage, stellar: sBase });
    await cMismatch.init();
    winMismatch.dispatchEvent(new CustomEvent("eip6963:announceProvider", {
      detail: { info: { uuid: "mm-m", name: "MetaMask", icon: "", rdns: "io.metamask" }, provider: evmWrongNet },
    }));
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(cMismatch.getSnapshot().activeScope, null);
    assert.equal(storeMap.has(ctrl.WALLET_CHOICE_STORAGE_NAME), false);
    cMismatch.dispose();
  });
});
