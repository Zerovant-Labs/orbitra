import {
  isSeedOrSecretInput,
  isValidEvmAddress,
  isValidStellarGAddress,
  SEPOLIA_CHAIN_ID_HEX,
  SEPOLIA_NETWORK,
  STELLAR_TESTNET_NETWORK,
  type Eip1193Provider,
  type NetworkId,
} from "./wallet";

export const STELLAR_TESTNET_PASSPHRASE = "Test SDF Network ; September 2015";
export const CONNECT_TIMEOUT_MS = 30_000;
const CONNECT_TIMEOUT_MESSAGE =
  "Wallet connection timed out. Check the extension popup and try again.";

class ConnectTimeoutError extends Error {
  readonly code: WalletControllerErrorCode = "PROVIDER_UNAVAILABLE";
  constructor() {
    super(CONNECT_TIMEOUT_MESSAGE);
    this.name = "ConnectTimeoutError";
  }
}

async function withTimeout<T>(
  promise: Promise<T>,
  ms: number,
  onTimeout: () => Error
): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      promise,
      new Promise<T>((_, reject) => {
        timer = setTimeout(() => reject(onTimeout()), ms);
      }),
    ]);
  } finally {
    if (timer !== undefined) {
      clearTimeout(timer);
    }
  }
}

export type WalletEcosystem = "stellar" | "evm";
export type StellarWalletId =
  | "varial"
  | "lobstr"
  | "xbull"
  | "hana"
  | "albedo"
  | "wallet_connect";
export type EvmAllowlistedRdns = "io.metamask" | "io.rabby" | "com.coinbase.wallet";
export type EvmWalletId = EvmAllowlistedRdns | "legacy-injected";
export type WalletCandidateId = StellarWalletId | EvmWalletId;

export function walletConnectProjectId(): string | null {
  const id = process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID?.trim();
  return id && /^[0-9a-f]{32}$/i.test(id) ? id : null;
}

const STELLAR_WC_WALLET_IDS = [
  "997a355c8f682468706a76cff1b004a7115f505fb962dac54b6e9b442dd1c380",
  "76a3d548a08cf402f5c7d021f24fd2881d767084b387a5325df88bc3d4b6f21b",
  "9c78aee7d8a771255942334d06d2cbab89e2178ee49fee4ea3b6c78032fcac76",
];

export interface WalletChoiceUiMeta {
  readonly name: string;
  readonly tagline: string;
  readonly installUrl: string;
  readonly iconUrl: string;
  readonly phoneApps?: readonly { readonly name: string; readonly icon: string }[];
}

export const STELLAR_WALLET_CHOICE_META: Readonly<Record<StellarWalletId, WalletChoiceUiMeta>> = {
  varial: {
    name: "Varial",
    tagline: "Browser extension (formerly Freighter)",
    installUrl: "https://varial.app/",
    iconUrl: "https://stellar.creit.tech/wallet-icons/varial.png",
  },
  lobstr: {
    name: "LOBSTR",
    tagline: "Browser extension signer",
    installUrl: "https://lobstr.co/",
    iconUrl: "https://stellar.creit.tech/wallet-icons/lobstr.png",
  },
  xbull: {
    name: "xBull",
    tagline: "Extension & web wallet on Stellar Testnet",
    installUrl: "https://xbull.app/",
    iconUrl: "https://stellar.creit.tech/wallet-icons/xbull.png",
  },
  hana: {
    name: "Hana Wallet",
    tagline: "Browser extension on Stellar Testnet",
    installUrl: "https://hanawallet.io/",
    iconUrl: "https://stellar.creit.tech/wallet-icons/hana.png",
  },
  albedo: {
    name: "Albedo",
    tagline: "Web wallet in a popup (no extension required)",
    installUrl: "https://albedo.link/",
    iconUrl: "https://stellar.creit.tech/wallet-icons/albedo.png",
  },
  wallet_connect: {
    name: "Phone wallet (QR)",
    tagline: "Varial, LOBSTR or Scopuly mobile app via WalletConnect / Reown",
    installUrl: "https://walletconnect.network/",
    iconUrl: "https://stellar.creit.tech/wallet-icons/walletconnect.png",
    phoneApps: [
      { name: "Varial", icon: "https://stellar.creit.tech/wallet-icons/varial.png" },
      { name: "LOBSTR", icon: "https://stellar.creit.tech/wallet-icons/lobstr.png" },
      { name: "Scopuly", icon: "https://scopuly.com/img/logo/icon.png" },
    ],
  },
};

export type WalletControllerStatus =
  | "IDLE"
  | "CONNECTING"
  | "READY"
  | "WRONG_NETWORK"
  | "SIGNING";

export type WalletControllerErrorCode =
  | "SSR_UNAVAILABLE"
  | "PROVIDER_UNAVAILABLE"
  | "USER_REJECTED"
  | "NETWORK_MISMATCH"
  | "INVALID_ADDRESS"
  | "SECRET_INPUT_REJECTED"
  | "SCOPE_CHANGED_MID_FLIGHT"
  | "NO_PREPARATION"
  | "SIGNING_FAILED";

export interface WalletControllerError {
  readonly code: WalletControllerErrorCode;
  readonly message: string;
}

export interface SanitizedWalletCandidate {
  readonly id: WalletCandidateId;
  readonly ecosystem: WalletEcosystem;
  readonly label: string;
  readonly iconDataUri: string | null;
  readonly rdns?: EvmAllowlistedRdns;
  readonly installed: boolean;
  readonly transport: "extension" | "web-popup" | "walletconnect";
}

export interface EIP6963ProviderInfo {
  readonly uuid: string;
  readonly name: string;
  readonly icon: string;
  readonly rdns: string;
}

export interface EIP6963ProviderDetail {
  readonly info: EIP6963ProviderInfo;
  readonly provider: Eip1193Provider;
}

export interface WalletScope {
  readonly ecosystem: WalletEcosystem;
  readonly candidateId: WalletCandidateId;
  readonly address: string;
  readonly networkId: NetworkId;
  readonly expectedNetworkId: NetworkId;
  readonly networkMatched: boolean;
  readonly scopeEpoch: number;
}

export interface ControllerPreparation {
  readonly preparationId: string;
  readonly scopeEpoch: number;
  readonly ecosystem: WalletEcosystem;
  readonly networkId: NetworkId;
  readonly address: string;
  readonly payloadDigest: string;
  readonly payload:
    | { readonly kind: "stellar-xdr"; readonly unsignedXdr: string; readonly networkPassphrase: string }
    | { readonly kind: "evm-tx"; readonly to: string; readonly data: string; readonly valueHex: string };
}

export interface SubmissionUnknownRecord {
  readonly intentId: string;
  readonly status: "SUBMISSION_UNKNOWN";
  readonly ecosystem: WalletEcosystem;
  readonly originAddress: string;
  readonly originNetworkId: NetworkId;
  readonly txHashOrDigest: string;
  readonly recordedAtIso: string;
  readonly reason: string;
}

export interface WalletControllerSnapshot {
  readonly status: WalletControllerStatus;
  readonly scopeEpoch: number;
  readonly candidates: readonly SanitizedWalletCandidate[];
  readonly activeScope: WalletScope | null;
  readonly unsignedPreparation: ControllerPreparation | null;
  readonly inFlightEvidence: readonly (SubmissionUnknownRecord & { readonly originMismatch: boolean })[];
  readonly lastError: WalletControllerError | null;
}

export interface StellarKitAdapter {
  initOnce(): Promise<void>;
  listSupported(): Promise<readonly { id: string; name: string; isAvailable: boolean }[]>;
  connect(candidateId: StellarWalletId): Promise<{ address: string; networkPassphrase: string }>;
  getLiveState(): Promise<{ address: string; networkPassphrase: string }>;
  signTransaction(
    unsignedXdr: string,
    opts: { address: string; networkPassphrase: string }
  ): Promise<{ signedTxXdr: string; signerAddress?: string }>;
  signMessage(
    message: string,
    opts: { address: string; networkPassphrase: string }
  ): Promise<{ signedMessage: string; signerAddress?: string }>;
  subscribe(onChange: (next: { address?: string; networkPassphrase?: string; disconnected?: boolean }) => void): () => void;
  disconnect(): Promise<void>;
}

export interface WindowLike {
  addEventListener(type: string, listener: (ev: Event) => void): void;
  removeEventListener(type: string, listener: (ev: Event) => void): void;
  dispatchEvent(ev: Event): boolean;
  readonly ethereum?: Eip1193Provider;
}

const BASE_ALLOWLISTED_STELLAR: Readonly<
  Record<Exclude<StellarWalletId, "wallet_connect">, { label: string; transport: "extension" | "web-popup" }>
> = {
  varial: { label: "Varial", transport: "extension" },
  lobstr: { label: "LOBSTR", transport: "extension" },
  xbull: { label: "xBull", transport: "extension" },
  hana: { label: "Hana", transport: "extension" },
  albedo: { label: "Albedo", transport: "web-popup" },
};

function allowlistedStellarMap(): Readonly<
  Partial<Record<StellarWalletId, { label: string; transport: "extension" | "web-popup" | "walletconnect" }>>
> {
  if (walletConnectProjectId() !== null) {
    return {
      ...BASE_ALLOWLISTED_STELLAR,
      wallet_connect: { label: "Phone wallet (QR)", transport: "walletconnect" },
    };
  }
  return BASE_ALLOWLISTED_STELLAR;
}

export function defaultStellarCandidates(): SanitizedWalletCandidate[] {
  const allowlist = allowlistedStellarMap();
  return (Object.keys(allowlist) as StellarWalletId[]).map((id) => ({
    id,
    ecosystem: "stellar",
    label: allowlist[id]!.label,
    iconDataUri: null,
    installed: id === "albedo" || id === "wallet_connect",
    transport: allowlist[id]!.transport,
  }));
}

const ALLOWLISTED_EVM_RDNS: Readonly<Record<EvmAllowlistedRdns, string>> = {
  "io.metamask": "MetaMask",
  "io.rabby": "Rabby",
  "com.coinbase.wallet": "Coinbase Wallet",
};

const MAX_LABEL_LEN = 48;
const MAX_ICON_URI_LEN = 32 * 1024;
const ALLOWED_ICON_RE = /^data:image\/(?:png|jpeg|webp);base64,[A-Za-z0-9+/=]+$/;

function isAllowlistedRdns(rdns: string): rdns is EvmAllowlistedRdns {
  return Object.prototype.hasOwnProperty.call(ALLOWLISTED_EVM_RDNS, rdns);
}

function mapStellarId(rawId: string): StellarWalletId | null {
  const lower = rawId.trim().toLowerCase();
  if (lower === "varial" || lower === "freighter") return "varial";
  if (lower === "lobstr") return "lobstr";
  if (lower === "xbull") return "xbull";
  if (lower === "hana") return "hana";
  if (lower === "albedo") return "albedo";
  if (lower === "wallet_connect" || lower === "wallet-connect" || lower === "walletconnect") {
    return walletConnectProjectId() !== null ? "wallet_connect" : null;
  }
  return null;
}

function safeWalletErrorMessage(err: unknown, fallback: string): string {
  const raw =
    err && typeof err === "object" && "message" in err && typeof (err as { message?: unknown }).message === "string"
      ? (err as { message: string }).message
      : typeof err === "string"
      ? err
      : "";
  const cleaned = raw
    .replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  if (!cleaned || isSeedOrSecretInput(cleaned)) {
    return fallback;
  }
  return cleaned.length > 140 ? `${cleaned.slice(0, 140)}...` : cleaned;
}

export function sanitizeWalletLabel(raw: string, fallback: string): string {
  const cleaned = raw
    .replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069<>]/g, "")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, MAX_LABEL_LEN);
  return cleaned.length > 0 ? cleaned : fallback;
}

export function sanitizeWalletIconDataUri(raw: string): string | null {
  const trimmed = raw.trim();
  if (trimmed.length === 0 || trimmed.length > MAX_ICON_URI_LEN) {
    return null;
  }
  const lower = trimmed.toLowerCase();
  if (lower.includes("svg") || lower.startsWith("javascript:") || lower.startsWith("http:") || lower.startsWith("https:")) {
    return null;
  }
  return ALLOWED_ICON_RE.test(trimmed) ? trimmed : null;
}

export function rejectSecretSeedInput(raw: string): void {
  if (isSeedOrSecretInput(raw)) {
    throw makeError(
      "SECRET_INPUT_REJECTED",
      "Secret keys, seeds, and recovery phrases are rejected."
    );
  }
}

function makeError(code: WalletControllerErrorCode, message: string): WalletControllerError & Error {
  const err = new Error(message) as WalletControllerError & Error;
  Object.defineProperty(err, "code", { value: code, enumerable: true });
  return err;
}

function isUserRejected(err: unknown): boolean {
  if (!err || typeof err !== "object") return false;
  const code = (err as { code?: unknown }).code;
  if (code === 4001 || code === -4) return true;
  const msg = String((err as { message?: unknown }).message ?? "").toLowerCase();
  return msg.includes("reject") || msg.includes("denied") || msg.includes("cancel");
}

function normalizeEvmChainIdHex(raw: unknown): string {
  if (typeof raw === "number" && Number.isFinite(raw)) {
    return `0x${Math.trunc(raw).toString(16).toLowerCase()}`;
  }
  if (typeof raw === "string") {
    const trimmed = raw.trim().toLowerCase();
    if (/^0x[0-9a-f]+$/.test(trimmed)) {
      return `0x${BigInt(trimmed).toString(16)}`;
    }
    if (/^\d+$/.test(trimmed)) {
      return `0x${BigInt(trimmed).toString(16)}`;
    }
  }
  return "";
}

type SwkKitType = typeof import("@creit.tech/stellar-wallets-kit/sdk").StellarWalletsKit;
type SwkTypesMod = typeof import("@creit.tech/stellar-wallets-kit/types");

function parseSwkKitState(): {
  initPromise: Promise<void> | null;
  initialized: boolean;
  kit: SwkKitType | null;
  types: SwkTypesMod | null;
} {
  return { initPromise: null, initialized: false, kit: null, types: null };
}

const swkSingleton = parseSwkKitState();

let swkWcMod: {
  isAvailable?: () => Promise<boolean>;
  getSessions?: () => Promise<Array<{ topic?: string; namespaces?: Record<string, { accounts?: string[] }> }>>;
  disconnect?: () => Promise<void>;
  modal?: {
    close?: () => void;
    subscribeState?: (cb: (state: { open?: boolean }) => void) => () => void;
  };
} | null = null;
let swkWcProjectId: string | null = null;

function clearKitStorage(): void {
  if (typeof window === "undefined") return;
  try {
    const keys: string[] = [];
    for (let i = 0; i < window.localStorage.length; i += 1) {
      const k = window.localStorage.key(i);
      if (k && k.startsWith("@StellarWalletsKit/")) keys.push(k);
    }
    for (const k of keys) window.localStorage.removeItem(k);
  } catch {
    /* ignore storage errors */
  }
}

export function createBrowserStellarKitAdapter(): StellarKitAdapter {
  async function ensureKit(): Promise<void> {
    if (typeof window === "undefined") {
      throw makeError("SSR_UNAVAILABLE", "Stellar wallet kit requires a browser window.");
    }
    const desiredWcProjectId = walletConnectProjectId();
    if (swkSingleton.initPromise && swkWcProjectId !== desiredWcProjectId) {
      swkSingleton.initPromise = null;
      swkSingleton.initialized = false;
      swkWcMod = null;
    }
    if (!swkSingleton.initPromise) {
      swkWcProjectId = desiredWcProjectId;
      swkSingleton.initPromise = (async () => {
        // Deep-import ONLY the allowlisted modules; mobile WalletConnect loads strictly when NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID is configured.
        // Freighter was rebranded to Varial (productId="varial"); use VarialModule directly.
        const [
          { StellarWalletsKit },
          typesMod,
          { VarialModule },
          { LobstrModule },
          { xBullModule },
          { HanaModule },
          { AlbedoModule },
        ] = await Promise.all([
          import("@creit.tech/stellar-wallets-kit/sdk"),
          import("@creit.tech/stellar-wallets-kit/types"),
          import("@creit.tech/stellar-wallets-kit/modules/varial"),
          import("@creit.tech/stellar-wallets-kit/modules/lobstr"),
          import("@creit.tech/stellar-wallets-kit/modules/xbull"),
          import("@creit.tech/stellar-wallets-kit/modules/hana"),
          import("@creit.tech/stellar-wallets-kit/modules/albedo"),
        ]);
        const modules = [
          new VarialModule(),
          new LobstrModule(),
          new xBullModule(),
          new HanaModule(),
          new AlbedoModule(),
        ];
        if (desiredWcProjectId) {
          try {
            const wc = await import("@creit.tech/stellar-wallets-kit/modules/wallet-connect");
            const origin = window.location.origin;
            const wcInstance = new wc.WalletConnectModule({
              projectId: desiredWcProjectId,
              metadata: {
                name: "Orbitra",
                description: "Policy-controlled cross-chain treasury infrastructure",
                url: origin,
                icons: [`${origin}/brand/orbitra-mark.svg`],
              },
              allowedChains: [wc.WalletConnectTargetChain.TESTNET],
              signClientOptions: { customStoragePrefix: "orbitra-wc" },
              appKitOptions: { includeWalletIds: STELLAR_WC_WALLET_IDS } as never,
            });
            swkWcMod = wcInstance as unknown as typeof swkWcMod;
            modules.push(wcInstance as never);
          } catch {
            swkWcMod = null;
          }
        }
        if (!swkSingleton.initialized) {
          StellarWalletsKit.init({
            network: typesMod.Networks.TESTNET,
            modules,
          });
          swkSingleton.initialized = true;
        }
        // Cache kit/types on the module singleton so every adapter instance shares them.
        swkSingleton.kit = StellarWalletsKit;
        swkSingleton.types = typesMod;
      })().catch((err) => {
        swkSingleton.initPromise = null;
        throw err;
      });
    }
    await swkSingleton.initPromise;
  }

  return {
    initOnce: ensureKit,
    async listSupported() {
      await ensureKit();
      const kit = swkSingleton.kit;
      if (!kit) return [];
      const list = await kit.refreshSupportedWallets();
      return list.map((w) => ({ id: w.id, name: w.name, isAvailable: w.isAvailable }));
    },
    async connect(candidateId) {
      await ensureKit();
      const kit = swkSingleton.kit;
      if (!kit) {
        throw makeError("PROVIDER_UNAVAILABLE", "Stellar wallet kit is unavailable.");
      }
      if (candidateId === "wallet_connect") {
        if (!swkWcMod) {
          throw makeError(
            "PROVIDER_UNAVAILABLE",
            "Mobile WalletConnect requires NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID."
          );
        }
        let wcReady = !swkWcMod.isAvailable;
        if (swkWcMod.isAvailable) {
          for (let i = 0; i < 20; i += 1) {
            if (await swkWcMod.isAvailable().catch(() => false)) {
              wcReady = true;
              break;
            }
            await new Promise((r) => setTimeout(r, 200));
          }
        }
        if (!wcReady) {
          swkSingleton.initPromise = null;
          swkSingleton.initialized = false;
          swkWcMod = null;
          throw makeError(
            "PROVIDER_UNAVAILABLE",
            "WalletConnect is unavailable right now. Reload the page and retry."
          );
        }
      }
      kit.setWallet(candidateId);
      let unsubModalClose: (() => void) | undefined;
      const modalDismissPromise =
        candidateId === "wallet_connect" && typeof swkWcMod?.modal?.subscribeState === "function"
          ? new Promise<never>((_resolve, reject) => {
              let sawOpen = false;
              unsubModalClose = swkWcMod?.modal?.subscribeState?.((state) => {
                if (state?.open) {
                  sawOpen = true;
                } else if (sawOpen) {
                  reject(makeError("USER_REJECTED", "WalletConnect pairing closed before approval."));
                }
              });
            })
          : null;
      let addr: { address: string };
      try {
        addr = modalDismissPromise
          ? await Promise.race([kit.fetchAddress(), modalDismissPromise])
          : await kit.fetchAddress();
      } finally {
        unsubModalClose?.();
      }
      if (candidateId === "wallet_connect" && swkWcMod?.getSessions) {
        const sessions = await swkWcMod.getSessions().catch(() => []);
        const expectedAccount = `stellar:testnet:${addr.address}`;
        const matching = sessions.find((s) =>
          (s.namespaces?.stellar?.accounts ?? []).includes(expectedAccount)
        );
        if (!matching) {
          await swkWcMod.disconnect?.().catch(() => undefined);
          throw makeError(
            "NETWORK_MISMATCH",
            "Mobile wallet must connect on Stellar Testnet."
          );
        }
        if (matching.topic) {
          try {
            const state = await import("@creit.tech/stellar-wallets-kit/state");
            const existing = state.wcSessionPaths.value;
            if (!existing.some((p) => p.publicKey === addr.address && p.topic === matching.topic)) {
              state.wcSessionPaths.value = [...existing, { publicKey: addr.address, topic: matching.topic }];
            }
          } catch {
            /* best-effort topic registration */
          }
        }
        return { address: addr.address, networkPassphrase: STELLAR_TESTNET_PASSPHRASE };
      }
      const net = await kit.getNetwork().catch(() => ({
        networkPassphrase: STELLAR_TESTNET_PASSPHRASE,
      }));
      return { address: addr.address, networkPassphrase: net.networkPassphrase };
    },
    async getLiveState() {
      await ensureKit();
      const kit = swkSingleton.kit;
      if (!kit) {
        throw makeError("PROVIDER_UNAVAILABLE", "Stellar wallet kit is unavailable.");
      }
      const addr = await kit.getAddress();
      const net = await kit.getNetwork().catch(() => ({
        networkPassphrase: STELLAR_TESTNET_PASSPHRASE,
      }));
      return { address: addr.address, networkPassphrase: net.networkPassphrase };
    },
    async signTransaction(unsignedXdr, opts) {
      await ensureKit();
      const kit = swkSingleton.kit;
      if (!kit) {
        throw makeError("PROVIDER_UNAVAILABLE", "Stellar wallet kit is unavailable.");
      }
      return kit.signTransaction(unsignedXdr, opts);
    },
    async signMessage(message, opts) {
      await ensureKit();
      const kit = swkSingleton.kit;
      if (!kit) {
        throw makeError("PROVIDER_UNAVAILABLE", "Stellar wallet kit is unavailable.");
      }
      return kit.signMessage(message, opts);
    },
    subscribe(onChange) {
      const kit = swkSingleton.kit;
      const typesMod = swkSingleton.types;
      if (!kit || !typesMod) return () => {};
      const offState = kit.on(typesMod.KitEventType.STATE_UPDATED, (ev) => {
        onChange({
          address: ev.payload.address,
          networkPassphrase: ev.payload.networkPassphrase,
        });
      });
      const offDisconnect = kit.on(typesMod.KitEventType.DISCONNECT, () => {
        onChange({ disconnected: true });
      });
      return () => {
        offState();
        offDisconnect();
      };
    },
    async disconnect() {
      swkWcMod?.modal?.close?.();
      if (swkWcMod?.disconnect) {
        await swkWcMod.disconnect().catch(() => undefined);
      }
      try {
        if (swkSingleton.kit) {
          await swkSingleton.kit.disconnect();
        }
      } finally {
        clearKitStorage();
      }
    },
  };
}

export class OrbitraWalletController {
  #win: WindowLike | null;
  #stellar: StellarKitAdapter;
  #connectTimeoutMs: number;
  #status: WalletControllerStatus = "IDLE";
  #scopeEpoch = 0;
  #activeScope: WalletScope | null = null;
  #unsignedPreparation: ControllerPreparation | null = null;
  #lastError: WalletControllerError | null = null;
  #evidence = new Map<string, SubmissionUnknownRecord>();
  #evmProviders = new Map<string, { candidate: SanitizedWalletCandidate; provider: Eip1193Provider }>();
  #stellarCandidates: SanitizedWalletCandidate[] = defaultStellarCandidates();
  #listeners = new Set<(snap: WalletControllerSnapshot) => void>();
  #announceListener: ((ev: Event) => void) | null = null;
  #detachActiveEvm: (() => void) | null = null;
  #detachStellar: (() => void) | null = null;
  #disposed = false;

  constructor(options?: {
    window?: WindowLike | null;
    stellar?: StellarKitAdapter;
    connectTimeoutMs?: number;
  }) {
    this.#win =
      options?.window !== undefined
        ? options.window
        : typeof window !== "undefined"
        ? (window as unknown as WindowLike)
        : null;
    this.#stellar = options?.stellar ?? createBrowserStellarKitAdapter();
    this.#connectTimeoutMs =
      options?.connectTimeoutMs !== undefined && options.connectTimeoutMs > 0
        ? options.connectTimeoutMs
        : CONNECT_TIMEOUT_MS;
  }

  getSnapshot(): WalletControllerSnapshot {
    const candidates = this.#buildCandidates();
    const active = this.#activeScope;
    const inFlightEvidence = Array.from(this.#evidence.values()).map((item) => ({
      ...item,
      originMismatch:
        active === null ||
        active.address !== item.originAddress ||
        active.networkId !== item.originNetworkId,
    }));
    return {
      status: this.#status,
      scopeEpoch: this.#scopeEpoch,
      candidates,
      activeScope: active,
      unsignedPreparation: this.#unsignedPreparation,
      inFlightEvidence,
      lastError: this.#lastError,
    };
  }

  subscribe(listener: (snap: WalletControllerSnapshot) => void): () => void {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  }

  #emit(): void {
    if (this.#disposed) return;
    const snap = this.getSnapshot();
    for (const listener of this.#listeners) {
      listener(snap);
    }
  }

  #buildCandidates(): SanitizedWalletCandidate[] {
    const out: SanitizedWalletCandidate[] = [...this.#stellarCandidates];
    if (this.#evmProviders.size > 0) {
      const seenRdns = new Set<string>();
      for (const entry of this.#evmProviders.values()) {
        if (entry.candidate.rdns && seenRdns.has(entry.candidate.rdns)) continue;
        if (entry.candidate.rdns) seenRdns.add(entry.candidate.rdns);
        out.push(entry.candidate);
      }
    } else if (this.#win?.ethereum) {
      // Unlabeled legacy fallback strictly when zero allowlisted EIP-6963 providers announce.
      out.push({
        id: "legacy-injected",
        ecosystem: "evm",
        label: "Injected EVM Wallet",
        iconDataUri: null,
        installed: true,
        transport: "extension",
      });
    }
    return out;
  }

  #invalidateScope(nextStatus: WalletControllerStatus = "IDLE", err: WalletControllerError | null = null): void {
    this.#scopeEpoch += 1;
    this.#activeScope = null;
    this.#unsignedPreparation = null;
    this.#status = nextStatus;
    this.#lastError = err;
    this.#detachActiveEvm?.();
    this.#detachActiveEvm = null;
    // Submission-unknown evidence in this.#evidence is intentionally preserved.
    this.#emit();
  }

  async init(): Promise<readonly SanitizedWalletCandidate[]> {
    if (!this.#win) {
      this.#lastError = { code: "SSR_UNAVAILABLE", message: "Browser window unavailable." };
      return [];
    }
    this.#disposed = false;
    if (!this.#announceListener) {
      this.#announceListener = (ev: Event) => {
        const detail = (ev as CustomEvent<EIP6963ProviderDetail>).detail;
        if (!detail?.info || !detail.provider) return;
        if (!isAllowlistedRdns(detail.info.rdns)) return;
        const rdns = detail.info.rdns;
        const key = `${rdns}:${detail.info.uuid}`;
        if (this.#evmProviders.has(key)) return;
        this.#evmProviders.set(key, {
          provider: detail.provider,
          candidate: {
            id: rdns,
            ecosystem: "evm",
            label: sanitizeWalletLabel(detail.info.name, ALLOWLISTED_EVM_RDNS[rdns]),
            iconDataUri: sanitizeWalletIconDataUri(detail.info.icon),
            rdns,
            installed: true,
            transport: "extension",
          },
        });
        this.#emit();
      };
      // Bind announce listener BEFORE dispatching requestProvider.
      this.#win.addEventListener("eip6963:announceProvider", this.#announceListener);
    }
    this.#win.dispatchEvent(new Event("eip6963:requestProvider"));

    try {
      await this.#stellar.initOnce();
      const supported = await this.#stellar.listSupported();
      const allowlist = allowlistedStellarMap();
      const byId = new Map<StellarWalletId, SanitizedWalletCandidate>();
      for (const item of supported) {
        const mapped = mapStellarId(item.id);
        if (!mapped) continue;
        const meta = allowlist[mapped];
        if (!meta) continue;
        byId.set(mapped, {
          id: mapped,
          ecosystem: "stellar",
          label: sanitizeWalletLabel(item.name, meta.label),
          iconDataUri: null,
          installed: item.isAvailable,
          transport: meta.transport,
        });
      }
      const order = Object.keys(allowlist) as StellarWalletId[];
      this.#stellarCandidates = order.map(
        (id) =>
          byId.get(id) ?? {
            id,
            ecosystem: "stellar",
            label: allowlist[id]!.label,
            iconDataUri: null,
            installed: id === "albedo" || id === "wallet_connect",
            transport: allowlist[id]!.transport,
          }
      );
      if (!this.#detachStellar) {
        this.#detachStellar = this.#stellar.subscribe((ev) => {
          if (this.#activeScope?.ecosystem !== "stellar") return;
          if (
            ev.disconnected ||
            (ev.address && ev.address !== this.#activeScope.address) ||
            (ev.networkPassphrase && ev.networkPassphrase !== STELLAR_TESTNET_PASSPHRASE)
          ) {
            this.#invalidateScope("IDLE");
          }
        });
      }
    } catch {
      this.#stellarCandidates = defaultStellarCandidates();
    }
    this.#emit();
    return this.#buildCandidates();
  }

  #resolveEvmProvider(candidateId: EvmWalletId): Eip1193Provider | null {
    if (candidateId === "legacy-injected") {
      return this.#evmProviders.size === 0 ? (this.#win?.ethereum ?? null) : null;
    }
    for (const entry of this.#evmProviders.values()) {
      if (entry.candidate.rdns === candidateId) {
        return entry.provider;
      }
    }
    return null;
  }

  cancelConnect(): void {
    if (this.#status !== "CONNECTING") {
      return;
    }
    swkWcMod?.modal?.close?.();
    this.#invalidateScope("IDLE", {
      code: "USER_REJECTED",
      message: "Connection cancelled.",
    });
  }

  async connect(ecosystem: WalletEcosystem, candidateId: WalletCandidateId): Promise<WalletScope> {
    if (!this.#win) {
      throw makeError("SSR_UNAVAILABLE", "Browser window unavailable.");
    }
    this.#invalidateScope("CONNECTING", null);
    const reqEpoch = this.#scopeEpoch;
    const timeoutErr = () => new ConnectTimeoutError();

    if (ecosystem === "stellar") {
      const stellarId = mapStellarId(candidateId);
      if (!stellarId) {
        this.#invalidateScope("IDLE", { code: "PROVIDER_UNAVAILABLE", message: "Unsupported Stellar wallet." });
        throw makeError("PROVIDER_UNAVAILABLE", "Unsupported Stellar wallet.");
      }
      let res: { address: string; networkPassphrase: string };
      try {
        res = await withTimeout(
          this.#stellar.connect(stellarId),
          this.#connectTimeoutMs,
          timeoutErr
        );
      } catch (err) {
        if (reqEpoch !== this.#scopeEpoch) {
          throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during connection.");
        }
        if (err instanceof ConnectTimeoutError) {
          this.#invalidateScope("IDLE", { code: err.code, message: err.message });
          throw makeError(err.code, err.message);
        }
        const code = isUserRejected(err) ? "USER_REJECTED" : "PROVIDER_UNAVAILABLE";
        const msg = safeWalletErrorMessage(err, "Stellar wallet connection failed.");
        this.#invalidateScope("IDLE", { code, message: msg });
        throw makeError(code, msg);
      }
      if (reqEpoch !== this.#scopeEpoch) {
        throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during connection.");
      }
      rejectSecretSeedInput(res.address);
      if (!isValidStellarGAddress(res.address)) {
        this.#invalidateScope("IDLE", { code: "INVALID_ADDRESS", message: "Expected a Stellar G... public key." });
        throw makeError("INVALID_ADDRESS", "Expected a Stellar G... public key.");
      }
      const matched = res.networkPassphrase === STELLAR_TESTNET_PASSPHRASE;
      const scope: WalletScope = {
        ecosystem: "stellar",
        candidateId: stellarId,
        address: res.address,
        networkId: STELLAR_TESTNET_NETWORK,
        expectedNetworkId: STELLAR_TESTNET_NETWORK,
        networkMatched: matched,
        scopeEpoch: reqEpoch,
      };
      this.#activeScope = scope;
      this.#status = matched ? "READY" : "WRONG_NETWORK";
      this.#lastError = matched
        ? null
        : { code: "NETWORK_MISMATCH", message: "Switch wallet to Stellar Testnet." };
      this.#emit();
      return scope;
    }

    const evmId = candidateId as EvmWalletId;
    const provider = this.#resolveEvmProvider(evmId);
    if (!provider) {
      this.#invalidateScope("IDLE", { code: "PROVIDER_UNAVAILABLE", message: "EVM wallet unavailable." });
      throw makeError("PROVIDER_UNAVAILABLE", "EVM wallet unavailable.");
    }
    let accountsRaw: unknown;
    let chainRaw: unknown;
    try {
      accountsRaw = await withTimeout(
        provider.request({ method: "eth_requestAccounts" }),
        this.#connectTimeoutMs,
        timeoutErr
      );
      if (reqEpoch !== this.#scopeEpoch) {
        throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during connection.");
      }
      chainRaw = await withTimeout(
        provider.request({ method: "eth_chainId" }),
        this.#connectTimeoutMs,
        timeoutErr
      );
    } catch (err) {
      if (reqEpoch !== this.#scopeEpoch) {
        throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during connection.");
      }
      if (err instanceof ConnectTimeoutError) {
        this.#invalidateScope("IDLE", { code: err.code, message: err.message });
        throw makeError(err.code, err.message);
      }
      const code = isUserRejected(err) ? "USER_REJECTED" : "PROVIDER_UNAVAILABLE";
      const msg = safeWalletErrorMessage(err, "EVM wallet connection failed.");
      this.#invalidateScope("IDLE", { code, message: msg });
      throw makeError(code, msg);
    }
    if (reqEpoch !== this.#scopeEpoch) {
      throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during connection.");
    }
    const addr = Array.isArray(accountsRaw) && typeof accountsRaw[0] === "string" ? accountsRaw[0].trim() : "";
    rejectSecretSeedInput(addr);
    if (!isValidEvmAddress(addr)) {
      this.#invalidateScope("IDLE", { code: "INVALID_ADDRESS", message: "Expected an EVM 0x address." });
      throw makeError("INVALID_ADDRESS", "Expected an EVM 0x address.");
    }
    const matched = normalizeEvmChainIdHex(chainRaw) === SEPOLIA_CHAIN_ID_HEX;
    const scope: WalletScope = {
      ecosystem: "evm",
      candidateId: evmId,
      address: addr.toLowerCase(),
      networkId: SEPOLIA_NETWORK,
      expectedNetworkId: SEPOLIA_NETWORK,
      networkMatched: matched,
      scopeEpoch: reqEpoch,
    };
    this.#activeScope = scope;
    this.#status = matched ? "READY" : "WRONG_NETWORK";
    this.#lastError = matched
      ? null
      : { code: "NETWORK_MISMATCH", message: "Switch wallet to Ethereum Sepolia." };
    if (typeof provider.on === "function") {
      const onAccounts = () => this.#invalidateScope("IDLE");
      const onChain = () => this.#invalidateScope("IDLE");
      const onDisconnect = () => this.#invalidateScope("IDLE");
      provider.on("accountsChanged", onAccounts);
      provider.on("chainChanged", onChain);
      provider.on("disconnect", onDisconnect);
      this.#detachActiveEvm = () => {
        provider.removeListener?.("accountsChanged", onAccounts);
        provider.removeListener?.("chainChanged", onChain);
        provider.removeListener?.("disconnect", onDisconnect);
      };
    }
    this.#emit();
    return scope;
  }

  setUnsignedPreparation(prep: Omit<ControllerPreparation, "scopeEpoch">): ControllerPreparation {
    if (!this.#activeScope) {
      throw makeError("NO_PREPARATION", "Connect a wallet before preparing a transaction.");
    }
    const bound: ControllerPreparation = {
      ...prep,
      scopeEpoch: this.#scopeEpoch,
    };
    this.#unsignedPreparation = bound;
    this.#emit();
    return bound;
  }

  async signPrepared(expectedPreparationId: string): Promise<{ signedArtifact: string }> {
    const scope = this.#activeScope;
    const prep = this.#unsignedPreparation;
    if (!scope || !prep || prep.preparationId !== expectedPreparationId || prep.scopeEpoch !== this.#scopeEpoch) {
      throw makeError("NO_PREPARATION", "No matching active preparation to sign.");
    }
    const startEpoch = this.#scopeEpoch;
    this.#status = "SIGNING";
    this.#emit();

    if (scope.ecosystem === "stellar" && prep.payload.kind === "stellar-xdr") {
      let live: { address: string; networkPassphrase: string };
      try {
        live = await this.#stellar.getLiveState();
      } catch {
        this.#status = "READY";
        this.#lastError = { code: "SIGNING_FAILED", message: "Signing did not complete." };
        this.#emit();
        throw makeError("SIGNING_FAILED", "Signing did not complete.");
      }
      if (live.networkPassphrase !== STELLAR_TESTNET_PASSPHRASE) {
        this.#status = "WRONG_NETWORK";
        this.#lastError = { code: "NETWORK_MISMATCH", message: "Switch wallet to Stellar Testnet." };
        this.#emit();
        throw makeError("NETWORK_MISMATCH", "Switch wallet to Stellar Testnet.");
      }
      if (live.address !== scope.address || this.#scopeEpoch !== startEpoch) {
        this.#invalidateScope("IDLE", { code: "SCOPE_CHANGED_MID_FLIGHT", message: "Wallet account changed." });
        throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet account changed.");
      }
      try {
        const res = await this.#stellar.signTransaction(prep.payload.unsignedXdr, {
          address: scope.address,
          networkPassphrase: prep.payload.networkPassphrase,
        });
        if (this.#scopeEpoch !== startEpoch) {
          throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during signing.");
        }
        if (res.signerAddress && res.signerAddress !== scope.address) {
          throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Signer address mismatch.");
        }
        this.#unsignedPreparation = null;
        this.#status = "READY";
        this.#emit();
        return { signedArtifact: res.signedTxXdr };
      } catch (err) {
        if ((err as WalletControllerError).code === "SCOPE_CHANGED_MID_FLIGHT") {
          throw err;
        }
        const code = isUserRejected(err) ? "USER_REJECTED" : "SIGNING_FAILED";
        this.#status = "READY";
        this.#lastError = { code, message: "Signing did not complete." };
        this.#emit();
        throw makeError(code, "Signing did not complete.");
      }
    }

    if (scope.ecosystem === "evm" && prep.payload.kind === "evm-tx") {
      const provider = this.#resolveEvmProvider(scope.candidateId as EvmWalletId);
      if (!provider) {
        this.#invalidateScope("IDLE", { code: "PROVIDER_UNAVAILABLE", message: "EVM wallet unavailable." });
        throw makeError("PROVIDER_UNAVAILABLE", "EVM wallet unavailable.");
      }
      const chainRaw = await provider.request({ method: "eth_chainId" });
      if (normalizeEvmChainIdHex(chainRaw) !== SEPOLIA_CHAIN_ID_HEX) {
        this.#status = "WRONG_NETWORK";
        this.#lastError = { code: "NETWORK_MISMATCH", message: "Switch wallet to Ethereum Sepolia." };
        this.#emit();
        throw makeError("NETWORK_MISMATCH", "Switch wallet to Ethereum Sepolia.");
      }
      const accsRaw = await provider.request({ method: "eth_accounts" });
      const liveAddr = Array.isArray(accsRaw) && typeof accsRaw[0] === "string" ? accsRaw[0].toLowerCase() : "";
      if (liveAddr !== scope.address || this.#scopeEpoch !== startEpoch) {
        this.#invalidateScope("IDLE", { code: "SCOPE_CHANGED_MID_FLIGHT", message: "Wallet account changed." });
        throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet account changed.");
      }
      try {
        const txHash = await provider.request({
          method: "eth_sendTransaction",
          params: [
            {
              from: scope.address,
              to: prep.payload.to,
              data: prep.payload.data,
              value: prep.payload.valueHex,
            },
          ],
        });
        if (this.#scopeEpoch !== startEpoch) {
          throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during signing.");
        }
        this.#unsignedPreparation = null;
        this.#status = "READY";
        this.#emit();
        return { signedArtifact: String(txHash) };
      } catch (err) {
        if ((err as WalletControllerError).code === "SCOPE_CHANGED_MID_FLIGHT") {
          throw err;
        }
        const code = isUserRejected(err) ? "USER_REJECTED" : "SIGNING_FAILED";
        this.#status = "READY";
        this.#lastError = { code, message: "Signing did not complete." };
        this.#emit();
        throw makeError(code, "Signing did not complete.");
      }
    }

    this.#status = "READY";
    throw makeError("NO_PREPARATION", "Preparation does not match active wallet ecosystem.");
  }

  async signStellarXdr(
    unsignedXdr: string,
    networkPassphrase: string = STELLAR_TESTNET_PASSPHRASE
  ): Promise<{ signedTxXdr: string }> {
    const scope = this.#activeScope;
    if (!scope || scope.ecosystem !== "stellar") {
      throw makeError("PROVIDER_UNAVAILABLE", "Connect a Stellar wallet before signing.");
    }
    if (!unsignedXdr || typeof unsignedXdr !== "string") {
      throw makeError("NO_PREPARATION", "Missing unsigned Stellar XDR payload.");
    }
    const startEpoch = this.#scopeEpoch;
    this.#status = "SIGNING";
    this.#emit();

    let live: { address: string; networkPassphrase: string };
    try {
      live = await this.#stellar.getLiveState();
    } catch {
      this.#status = "READY";
      this.#lastError = { code: "SIGNING_FAILED", message: "Signing did not complete." };
      this.#emit();
      throw makeError("SIGNING_FAILED", "Signing did not complete.");
    }
    if (live.networkPassphrase !== STELLAR_TESTNET_PASSPHRASE) {
      this.#status = "WRONG_NETWORK";
      this.#lastError = { code: "NETWORK_MISMATCH", message: "Switch wallet to Stellar Testnet." };
      this.#emit();
      throw makeError("NETWORK_MISMATCH", "Switch wallet to Stellar Testnet.");
    }
    if (live.address !== scope.address || this.#scopeEpoch !== startEpoch) {
      this.#invalidateScope("IDLE", { code: "SCOPE_CHANGED_MID_FLIGHT", message: "Wallet account changed." });
      throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet account changed.");
    }
    try {
      const res = await this.#stellar.signTransaction(unsignedXdr, {
        address: scope.address,
        networkPassphrase,
      });
      if (this.#scopeEpoch !== startEpoch) {
        throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during signing.");
      }
      if (res.signerAddress && res.signerAddress !== scope.address) {
        throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Signer address mismatch.");
      }
      this.#status = "READY";
      this.#emit();
      return { signedTxXdr: res.signedTxXdr };
    } catch (err) {
      if ((err as WalletControllerError).code === "SCOPE_CHANGED_MID_FLIGHT") {
        throw err;
      }
      const code = isUserRejected(err) ? "USER_REJECTED" : "SIGNING_FAILED";
      this.#status = "READY";
      this.#lastError = { code, message: "Signing did not complete." };
      this.#emit();
      throw makeError(code, "Signing did not complete.");
    }
  }

  async signEvmPersonalMessage(messageUtf8: string): Promise<{ signature: string }> {
    const scope = this.#activeScope;
    if (!scope || scope.ecosystem !== "evm") {
      throw makeError("PROVIDER_UNAVAILABLE", "Connect an EVM wallet before signing.");
    }
    if (!messageUtf8) {
      throw makeError("NO_PREPARATION", "Missing message to sign.");
    }
    const provider = this.#resolveEvmProvider(scope.candidateId as EvmWalletId);
    if (!provider) {
      this.#invalidateScope("IDLE", { code: "PROVIDER_UNAVAILABLE", message: "EVM wallet unavailable." });
      throw makeError("PROVIDER_UNAVAILABLE", "EVM wallet unavailable.");
    }
    const startEpoch = this.#scopeEpoch;
    this.#status = "SIGNING";
    this.#emit();

    let chainRaw: unknown;
    let accsRaw: unknown;
    try {
      chainRaw = await provider.request({ method: "eth_chainId" });
      if (normalizeEvmChainIdHex(chainRaw) !== SEPOLIA_CHAIN_ID_HEX) {
        this.#status = "WRONG_NETWORK";
        this.#lastError = { code: "NETWORK_MISMATCH", message: "Switch wallet to Ethereum Sepolia." };
        this.#emit();
        throw makeError("NETWORK_MISMATCH", "Switch wallet to Ethereum Sepolia.");
      }
      accsRaw = await provider.request({ method: "eth_accounts" });
    } catch (err) {
      if ((err as WalletControllerError).code === "NETWORK_MISMATCH") {
        throw err;
      }
      this.#status = "READY";
      this.#lastError = { code: "SIGNING_FAILED", message: "Signing did not complete." };
      this.#emit();
      throw makeError("SIGNING_FAILED", "Signing did not complete.");
    }
    const liveAddr = Array.isArray(accsRaw) && typeof accsRaw[0] === "string" ? accsRaw[0].toLowerCase() : "";
    if (liveAddr !== scope.address || this.#scopeEpoch !== startEpoch) {
      this.#invalidateScope("IDLE", { code: "SCOPE_CHANGED_MID_FLIGHT", message: "Wallet account changed." });
      throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet account changed.");
    }
    try {
      const sig = await provider.request({
        method: "personal_sign",
        params: [messageUtf8, scope.address],
      });
      if (this.#scopeEpoch !== startEpoch) {
        throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during signing.");
      }
      if (typeof sig !== "string" || sig.length === 0) {
        throw new Error("Empty signature");
      }
      this.#status = "READY";
      this.#emit();
      return { signature: sig };
    } catch (err) {
      if ((err as WalletControllerError).code === "SCOPE_CHANGED_MID_FLIGHT") {
        throw err;
      }
      const code = isUserRejected(err) ? "USER_REJECTED" : "SIGNING_FAILED";
      this.#status = "READY";
      this.#lastError = { code, message: "Signing did not complete." };
      this.#emit();
      throw makeError(code, "Signing did not complete.");
    }
  }

  async sendEvmTransaction(tx: {
    to: string;
    data?: string;
    valueHex?: string;
    chainIdHex?: string;
  }): Promise<{ txHash: string }> {
    const scope = this.#activeScope;
    if (!scope || scope.ecosystem !== "evm") {
      throw makeError("PROVIDER_UNAVAILABLE", "Connect an EVM wallet before signing.");
    }
    const provider = this.#resolveEvmProvider(scope.candidateId as EvmWalletId);
    if (!provider) {
      this.#invalidateScope("IDLE", { code: "PROVIDER_UNAVAILABLE", message: "EVM wallet unavailable." });
      throw makeError("PROVIDER_UNAVAILABLE", "EVM wallet unavailable.");
    }
    const startEpoch = this.#scopeEpoch;
    this.#status = "SIGNING";
    this.#emit();

    let chainRaw: unknown;
    let accsRaw: unknown;
    try {
      chainRaw = await provider.request({ method: "eth_chainId" });
      if (normalizeEvmChainIdHex(chainRaw) !== SEPOLIA_CHAIN_ID_HEX) {
        this.#status = "WRONG_NETWORK";
        this.#lastError = { code: "NETWORK_MISMATCH", message: "Switch wallet to Ethereum Sepolia." };
        this.#emit();
        throw makeError("NETWORK_MISMATCH", "Switch wallet to Ethereum Sepolia.");
      }
      accsRaw = await provider.request({ method: "eth_accounts" });
    } catch (err) {
      if ((err as WalletControllerError).code === "NETWORK_MISMATCH") {
        throw err;
      }
      this.#status = "READY";
      this.#lastError = { code: "SIGNING_FAILED", message: "Signing did not complete." };
      this.#emit();
      throw makeError("SIGNING_FAILED", "Signing did not complete.");
    }
    const liveAddr = Array.isArray(accsRaw) && typeof accsRaw[0] === "string" ? accsRaw[0].toLowerCase() : "";
    if (liveAddr !== scope.address || this.#scopeEpoch !== startEpoch) {
      this.#invalidateScope("IDLE", { code: "SCOPE_CHANGED_MID_FLIGHT", message: "Wallet account changed." });
      throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet account changed.");
    }
    try {
      const params: Record<string, string> = {
        from: scope.address,
        to: tx.to,
      };
      if (tx.data) params.data = tx.data;
      if (tx.valueHex) params.value = tx.valueHex;
      if (tx.chainIdHex) params.chainId = tx.chainIdHex;
      const hashRaw = await provider.request({
        method: "eth_sendTransaction",
        params: [params],
      });
      if (this.#scopeEpoch !== startEpoch) {
        throw makeError("SCOPE_CHANGED_MID_FLIGHT", "Wallet scope changed during signing.");
      }
      const txHash = typeof hashRaw === "string" ? hashRaw.trim() : "";
      if (!/^0x[0-9a-f]{64}$/i.test(txHash)) {
        throw new Error("Empty transaction hash");
      }
      this.#status = "READY";
      this.#emit();
      return { txHash: txHash.toLowerCase() };
    } catch (err) {
      if ((err as WalletControllerError).code === "SCOPE_CHANGED_MID_FLIGHT") {
        throw err;
      }
      const code = isUserRejected(err) ? "USER_REJECTED" : "SIGNING_FAILED";
      this.#status = "READY";
      this.#lastError = { code, message: "Signing did not complete." };
      this.#emit();
      throw makeError(code, "Signing did not complete.");
    }
  }

  recordSubmissionUnknown(entry: Omit<SubmissionUnknownRecord, "status">): void {
    this.#evidence.set(entry.intentId, {
      ...entry,
      status: "SUBMISSION_UNKNOWN",
    });
    this.#unsignedPreparation = null;
    if (this.#status === "SIGNING") {
      this.#status = "READY";
    }
    this.#emit();
  }

  resolveSubmissionUnknown(intentId: string): void {
    if (this.#evidence.delete(intentId)) {
      this.#emit();
    }
  }

  async disconnect(): Promise<void> {
    this.#invalidateScope("IDLE", null);
    try {
      await this.#stellar.disconnect();
    } catch {
      // Ignore disconnect errors when extension is already closed.
    }
  }

  dispose(): void {
    this.#disposed = true;
    this.#detachActiveEvm?.();
    this.#detachActiveEvm = null;
    this.#detachStellar?.();
    this.#detachStellar = null;
    if (this.#win && this.#announceListener) {
      this.#win.removeEventListener("eip6963:announceProvider", this.#announceListener);
    }
    this.#announceListener = null;
    this.#listeners.clear();
  }
}
