import type { components } from "@orbitra/generated-types";

const WALLET_MESSAGES = {
  disconnected: "Connect your wallet to continue.",
  network: "Switch to the displayed test network.",
  rejected: "Signature declined. No confirmation received.",
  forbidden: "Your role cannot perform this action.",
  unknown: "Submission unresolved. Do not send again.",
  error: "We could not load these records. Try again.",
} as const;

export type NetworkId = components["schemas"]["NetworkId"];
export type Phase = components["schemas"]["Phase"];
export type Prepared = components["schemas"]["Prepared"];

export const STELLAR_TESTNET_NETWORK: NetworkId = "stellar:testnet";
export const SEPOLIA_NETWORK: NetworkId = "eip155:11155111";
export const SEPOLIA_CHAIN_ID_HEX = "0xaa36a7";
export const SEPOLIA_CHAIN_ID_DECIMAL = 11155111;

export type WalletErrorCode =
  | "WALLET_UNAVAILABLE"
  | "INVALID_SIGNER"
  | "SEED_OR_MUXED_REJECTED"
  | "NETWORK_MISMATCH"
  | "USER_REJECTED"
  | "PREPARED_EXPIRED"
  | "TAMPERED_PREPARATION"
  | "STATE_DISCARDED"
  | "SUBMISSION_UNKNOWN"
  | "SUBMIT_FAILED";

export class WalletError extends Error {
  readonly code: WalletErrorCode;
  readonly displayMessage: string;
  readonly nextStep: string;
  readonly txHash?: string;

  constructor(
    code: WalletErrorCode,
    displayMessage: string,
    nextStep: string,
    txHash?: string
  ) {
    super(`${code}: ${displayMessage}`);
    this.name = "WalletError";
    this.code = code;
    this.displayMessage = displayMessage;
    this.nextStep = nextStep;
    this.txHash = txHash;
  }
}

const BASE32_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

function decodeBase32(input: string): Uint8Array | null {
  if (!input || input.length % 8 !== 0) {
    return null;
  }
  const bytes: number[] = [];
  let buffer = 0;
  let bits = 0;

  for (let i = 0; i < input.length; i++) {
    const idx = BASE32_ALPHABET.indexOf(input[i]);
    if (idx === -1) {
      return null;
    }
    buffer = (buffer << 5) | idx;
    bits += 5;
    if (bits >= 8) {
      bits -= 8;
      bytes.push((buffer >>> bits) & 0xff);
    }
  }

  return bits > 0 && (buffer & ((1 << bits) - 1)) !== 0
    ? null
    : new Uint8Array(bytes);
}

function crc16Xmodem(data: Uint8Array): number {
  let crc = 0x0000;
  for (let i = 0; i < data.length; i++) {
    crc ^= data[i] << 8;
    for (let bit = 0; bit < 8; bit++) {
      crc =
        (crc & 0x8000) !== 0
          ? ((crc << 1) ^ 0x1021) & 0xffff
          : (crc << 1) & 0xffff;
    }
  }
  return crc;
}

export function isSeedOrSecretInput(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed) {
    return false;
  }
  if (/^S[A-Z2-7]{55}$/.test(trimmed)) {
    return true;
  }
  if (/^(0x)?[0-9a-fA-F]{64}$/.test(trimmed) && !trimmed.startsWith("G")) {
    return true;
  }
  const words = trimmed.split(/\s+/);
  return words.length >= 6;
}

export function validateStellarAccountStrKey(address: string): {
  valid: boolean;
  reason?: string;
} {
  const trimmed = address.trim();
  if (isSeedOrSecretInput(trimmed)) {
    return {
      valid: false,
      reason: "Secret seeds and recovery phrases are forbidden.",
    };
  }
  if (trimmed.startsWith("M")) {
    return {
      valid: false,
      reason: "Muxed M accounts are not supported; connect a single-key G account.",
    };
  }
  if (trimmed.startsWith("C")) {
    return {
      valid: false,
      reason: "Contract C addresses cannot serve as human wallet login signers.",
    };
  }
  if (!/^G[A-Z2-7]{55}$/.test(trimmed)) {
    return {
      valid: false,
      reason: "Address must be a 56-character Stellar G StrKey.",
    };
  }
  const raw = decodeBase32(trimmed);
  if (!raw || raw.length !== 35) {
    return {
      valid: false,
      reason: "Malformed Stellar StrKey encoding.",
    };
  }
  if (raw[0] !== 6 << 3) {
    return {
      valid: false,
      reason: "Invalid StrKey version byte for G account.",
    };
  }
  const payload = raw.subarray(0, 33);
  const expectedCrc = crc16Xmodem(payload);
  const actualCrc = raw[33] | (raw[34] << 8);
  if (expectedCrc !== actualCrc) {
    return {
      valid: false,
      reason: "Stellar StrKey CRC16 checksum mismatch.",
    };
  }
  return { valid: true };
}

export function isValidStellarGAddress(address: string): boolean {
  return validateStellarAccountStrKey(address).valid;
}

export function isValidEvmAddress(address: string): boolean {
  return /^0x[0-9a-fA-F]{40}$/.test(address.trim());
}

export function normalizeSepoliaChainId(chainId: string | number): NetworkId {
  if (typeof chainId === "number") {
    if (chainId === SEPOLIA_CHAIN_ID_DECIMAL) {
      return SEPOLIA_NETWORK;
    }
    throw new WalletError(
      "NETWORK_MISMATCH",
      WALLET_MESSAGES.network,
      "Switch EVM wallet to Sepolia (chain 0xaa36a7 / 11155111)."
    );
  }
  const normalized = chainId.trim().toLowerCase();
  if (
    normalized === SEPOLIA_CHAIN_ID_HEX ||
    normalized === String(SEPOLIA_CHAIN_ID_DECIMAL) ||
    normalized === SEPOLIA_NETWORK
  ) {
    return SEPOLIA_NETWORK;
  }
  throw new WalletError(
    "NETWORK_MISMATCH",
    WALLET_MESSAGES.network,
    `Unexpected chain ${chainId}. Switch to Sepolia (0xaa36a7).`
  );
}

export interface FreighterLikeProvider {
  isConnected?: () => Promise<boolean | { isConnected: boolean }>;
  requestAccess?: () => Promise<{ address?: string; error?: string }>;
  getAddress?: () => Promise<{ address?: string; error?: string }>;
  getPublicKey?: () => Promise<string>;
  getNetworkDetails?: () => Promise<{ network?: string; networkPassphrase?: string }>;
  signTransaction?: (
    xdr: string,
    opts?: { network?: string; networkPassphrase?: string; address?: string }
  ) => Promise<string | { signedTxXdr?: string; signerAddress?: string; error?: string }>;
}

export interface Eip1193Provider {
  request: (args: { method: string; params?: unknown[] }) => Promise<unknown>;
  on?: (event: string, listener: (...args: unknown[]) => void) => void;
  removeListener?: (event: string, listener: (...args: unknown[]) => void) => void;
}

export interface ConnectedWallet {
  readonly kind: "SEP10" | "SIWE";
  readonly network: NetworkId;
  readonly address: string;
}

function isUserRejectedError(err: unknown): boolean {
  if (!err || typeof err !== "object") {
    return false;
  }
  const record = err as { code?: unknown; message?: unknown };
  if (record.code === 4001) {
    return true;
  }
  if (typeof record.message === "string") {
    return /reject|declin|denied|cancel/i.test(record.message);
  }
  return false;
}

export async function connectStellarWallet(options?: {
  provider?: FreighterLikeProvider | null;
  expectedPassphrase?: string;
}): Promise<ConnectedWallet> {
  const provider =
    options?.provider !== undefined
      ? options.provider
      : typeof window !== "undefined"
      ? ((window as unknown as { freighterApi?: FreighterLikeProvider }).freighterApi ?? null)
      : null;

  if (!provider) {
    throw new WalletError(
      "WALLET_UNAVAILABLE",
      WALLET_MESSAGES.disconnected,
      "Install or unlock the Stellar Varial / Freighter extension and connect a single-key G account."
    );
  }

  let address = "";
  try {
    if (provider.requestAccess) {
      const access = await provider.requestAccess();
      if (access.error) {
        if (/reject|declin|denied|cancel/i.test(access.error)) {
          throw new WalletError(
            "USER_REJECTED",
            WALLET_MESSAGES.rejected,
            "Authorize access in your Stellar wallet to connect."
          );
        }
        throw new WalletError("WALLET_UNAVAILABLE", WALLET_MESSAGES.disconnected, access.error);
      }
      address = access.address ?? "";
    } else if (provider.getAddress) {
      const res = await provider.getAddress();
      if (res.error) {
        throw new WalletError("WALLET_UNAVAILABLE", WALLET_MESSAGES.disconnected, res.error);
      }
      address = res.address ?? "";
    } else if (provider.getPublicKey) {
      address = await provider.getPublicKey();
    }
  } catch (err) {
    if (err instanceof WalletError) {
      throw err;
    }
    if (isUserRejectedError(err)) {
      throw new WalletError(
        "USER_REJECTED",
        WALLET_MESSAGES.rejected,
        "Authorize access in your Stellar wallet to continue."
      );
    }
    throw new WalletError(
      "WALLET_UNAVAILABLE",
      WALLET_MESSAGES.disconnected,
      "Unlock your Stellar wallet extension and try again."
    );
  }

  const check = validateStellarAccountStrKey(address);
  if (!check.valid) {
    throw new WalletError(
      address.trim().startsWith("M") || isSeedOrSecretInput(address)
        ? "SEED_OR_MUXED_REJECTED"
        : "INVALID_SIGNER",
      WALLET_MESSAGES.forbidden,
      check.reason ?? "Connect a single-key Stellar G account."
    );
  }

  if (provider.getNetworkDetails) {
    let details: { network?: string; networkPassphrase?: string };
    try {
      details = await provider.getNetworkDetails();
    } catch (err) {
      throw new WalletError(
        "WALLET_UNAVAILABLE",
        WALLET_MESSAGES.disconnected,
        err instanceof Error ? err.message : "Could not read network details from Stellar wallet."
      );
    }
    const expectedPass = options?.expectedPassphrase ?? "Test SDF Network ; September 2015";
    const netLabel = (details.network ?? "").toUpperCase();
    if (details.networkPassphrase && details.networkPassphrase !== expectedPass) {
      throw new WalletError(
        "NETWORK_MISMATCH",
        WALLET_MESSAGES.network,
        "Switch your Stellar wallet network to TESTNET."
      );
    }
    if (!details.networkPassphrase && netLabel && netLabel !== "TESTNET") {
      throw new WalletError(
        "NETWORK_MISMATCH",
        WALLET_MESSAGES.network,
        "Switch your Stellar wallet network to TESTNET."
      );
    }
  }

  return {
    kind: "SEP10",
    network: STELLAR_TESTNET_NETWORK,
    address: address.trim(),
  };
}

export async function connectEvmWallet(options?: {
  provider?: Eip1193Provider | null;
}): Promise<ConnectedWallet> {
  const provider =
    options?.provider !== undefined
      ? options.provider
      : typeof window !== "undefined"
      ? ((window as unknown as { ethereum?: Eip1193Provider }).ethereum ?? null)
      : null;

  if (!provider) {
    throw new WalletError(
      "WALLET_UNAVAILABLE",
      WALLET_MESSAGES.disconnected,
      "No injected EIP-1193 wallet found. Unlock your EVM browser wallet on Sepolia."
    );
  }

  let accountsRaw: unknown;
  let chainRaw: unknown;
  try {
    accountsRaw = await provider.request({ method: "eth_requestAccounts" });
    chainRaw = await provider.request({ method: "eth_chainId" });
  } catch (err) {
    if (isUserRejectedError(err)) {
      throw new WalletError(
        "USER_REJECTED",
        WALLET_MESSAGES.rejected,
        "Connection rejected in EVM wallet. No address linked."
      );
    }
    throw new WalletError(
      "WALLET_UNAVAILABLE",
      WALLET_MESSAGES.disconnected,
      "Unlock your EVM wallet and retry."
    );
  }

  const network = normalizeSepoliaChainId(typeof chainRaw === "string" || typeof chainRaw === "number" ? chainRaw : "");
  const accounts = Array.isArray(accountsRaw) ? accountsRaw.filter((a): a is string => typeof a === "string") : [];
  const address = accounts[0]?.trim() ?? "";

  if (!isValidEvmAddress(address)) {
    throw new WalletError(
      "INVALID_SIGNER",
      WALLET_MESSAGES.disconnected,
      "Wallet returned no valid EIP-1193 EOA address."
    );
  }

  return {
    kind: "SIWE",
    network,
    address: address.toLowerCase(),
  };
}

export async function connect(
  kind: "SEP10" | "SIWE",
  options?: {
    stellarProvider?: FreighterLikeProvider | null;
    evmProvider?: Eip1193Provider | null;
  }
): Promise<ConnectedWallet> {
  if (kind === "SEP10") {
    return connectStellarWallet({ provider: options?.stellarProvider });
  }
  return connectEvmWallet({ provider: options?.evmProvider });
}

export interface WalletChangeHandlers {
  readonly onDiscardUnsigned: (reason: string, eventType: "chainChanged" | "accountsChanged" | "disconnect") => void;
}

export function subscribeWalletEvents(
  provider: Eip1193Provider | null | undefined,
  handlers: WalletChangeHandlers
): () => void {
  if (!provider || typeof provider.on !== "function") {
    return () => {};
  }

  const handleChainChanged = (chainId: unknown) => {
    handlers.onDiscardUnsigned(
      `Wallet network changed (${String(chainId ?? "unknown")}). Unsigned preparation discarded.`,
      "chainChanged"
    );
  };

  const handleAccountsChanged = (accounts: unknown) => {
    const list = Array.isArray(accounts) ? accounts : [];
    const next = list.length > 0 ? String(list[0]) : "none";
    handlers.onDiscardUnsigned(
      `Wallet account changed (${next}). Unsigned preparation discarded.`,
      "accountsChanged"
    );
  };

  const handleDisconnect = () => {
    handlers.onDiscardUnsigned(
      "Wallet disconnected during preparation. Unsigned state discarded.",
      "disconnect"
    );
  };

  provider.on("chainChanged", handleChainChanged);
  provider.on("accountsChanged", handleAccountsChanged);
  provider.on("disconnect", handleDisconnect);

  return () => {
    provider.removeListener?.("chainChanged", handleChainChanged);
    provider.removeListener?.("accountsChanged", handleAccountsChanged);
    provider.removeListener?.("disconnect", handleDisconnect);
  };
}

export interface ParsedPreparedEnvelope {
  readonly format: "FIXTURE" | "JSON" | "XDR" | "RAW";
  readonly network?: NetworkId;
  readonly signer?: string;
  readonly contractTarget?: string;
  readonly to?: string;
  readonly data?: string;
  readonly value?: string;
  readonly chainId?: string;
  readonly txXdr?: string;
  readonly method?: string;
  readonly recipient?: string;
  readonly gross?: string;
  readonly minimum?: string;
  readonly feeCap?: string;
  readonly nonce?: string;
  readonly deadline?: string;
  readonly digest?: string;
}

function decodeBase64Bytes(payload: string): Uint8Array | null {
  try {
    const clean = payload.trim();
    if (!clean || !/^[A-Za-z0-9+/_-]+={0,2}$/.test(clean)) {
      return null;
    }
    let std = clean.replace(/-/g, "+").replace(/_/g, "/");
    while (std.length % 4 !== 0) {
      std += "=";
    }
    if (typeof Buffer !== "undefined") {
      return new Uint8Array(Buffer.from(std, "base64"));
    }
    if (typeof atob === "function") {
      const bin = atob(std);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) {
        bytes[i] = bin.charCodeAt(i);
      }
      return bytes;
    }
  } catch {
    return null;
  }
  return null;
}

export function decodeBase64Utf8(payload: string): string | null {
  const bytes = decodeBase64Bytes(payload);
  if (!bytes) {
    return null;
  }
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return null;
  }
}

function bytesToHexPrefixed(bytes: Uint8Array): string {
  let out = "0x";
  for (let i = 0; i < bytes.length; i++) {
    out += bytes[i].toString(16).padStart(2, "0");
  }
  return out;
}

export function isLikelySorobanTxXdr(unsignedPayload: string): boolean {
  const bytes = decodeBase64Bytes(unsignedPayload);
  if (!bytes || bytes.length < 48) {
    return false;
  }
  const asciiPrefix = new TextDecoder().decode(bytes.subarray(0, Math.min(bytes.length, 16)));
  if (
    asciiPrefix.startsWith("SOROBAN/") ||
    asciiPrefix.startsWith("TX:") ||
    asciiPrefix.startsWith("XDR:") ||
    asciiPrefix.startsWith("oft:") ||
    asciiPrefix.startsWith("axl") ||
    asciiPrefix.startsWith("EVM/") ||
    asciiPrefix.startsWith("{") ||
    asciiPrefix.startsWith("0x") ||
    asciiPrefix === "fixture"
  ) {
    return false;
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const envType = view.getUint32(0, false);
  return envType === 2 || envType === 5;
}

export function parsePreparedEnvelope(unsignedPayload: string): ParsedPreparedEnvelope {
  const trimmed = unsignedPayload.trim();
  if (!trimmed) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Prepared payload is empty.",
      "Request a fresh preparation before signing."
    );
  }
  const rawBytes = decodeBase64Bytes(trimmed);
  if (rawBytes && rawBytes.length >= 43) {
    const magic = new TextDecoder().decode(rawBytes.subarray(0, 11));
    if (magic === "EVM/CALL/1\0") {
      const view = new DataView(rawBytes.buffer, rawBytes.byteOffset, rawBytes.byteLength);
      const chainIdHi = view.getUint32(11, false);
      const chainIdLo = view.getUint32(15, false);
      const chainIdBig = (BigInt(chainIdHi) << BigInt(32)) | BigInt(chainIdLo);
      const toAddr = bytesToHexPrefixed(rawBytes.subarray(19, 39));
      const dataLen = view.getUint32(39, false);
      if (43 + dataLen <= rawBytes.length) {
        const calldata = bytesToHexPrefixed(rawBytes.subarray(43, 43 + dataLen));
        return {
          format: "JSON",
          network: SEPOLIA_NETWORK,
          contractTarget: toAddr,
          to: toAddr,
          data: calldata,
          value: "0x0",
          chainId: `0x${chainIdBig.toString(16)}`,
        };
      }
    }
  }
  if (isLikelySorobanTxXdr(trimmed)) {
    return { format: "XDR", txXdr: trimmed };
  }
  const decoded = decodeBase64Utf8(trimmed);
  if (decoded === null) {
    return { format: "RAW" };
  }
  if (decoded === "fixture") {
    return { format: "FIXTURE" };
  }
  if (decoded.startsWith("{")) {
    let parsed: unknown;
    try {
      parsed = JSON.parse(decoded);
    } catch {
      throw new WalletError(
        "TAMPERED_PREPARATION",
        "Prepared unsigned envelope contains malformed JSON.",
        "Discard this preparation and request a new one."
      );
    }
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      throw new WalletError(
        "TAMPERED_PREPARATION",
        "Prepared unsigned envelope JSON must be an object.",
        "Discard this preparation and request a new one."
      );
    }
    const obj = parsed as Record<string, unknown>;
    const to = typeof obj.to === "string" ? obj.to : typeof obj.contractTarget === "string" ? obj.contractTarget : undefined;
    const contractTarget = typeof obj.contractTarget === "string" ? obj.contractTarget : to;
    return {
      format: "JSON",
      network: typeof obj.network === "string" ? (obj.network as NetworkId) : undefined,
      signer: typeof obj.signer === "string" ? obj.signer : undefined,
      contractTarget,
      to,
      data: typeof obj.data === "string" ? obj.data : undefined,
      value: typeof obj.value === "string" ? obj.value : undefined,
      chainId: typeof obj.chainId === "string" ? obj.chainId : undefined,
      method: typeof obj.method === "string" ? obj.method : undefined,
      recipient: typeof obj.recipient === "string" ? obj.recipient : undefined,
      gross: typeof obj.gross === "string" ? obj.gross : undefined,
      minimum: typeof obj.minimum === "string" ? obj.minimum : undefined,
      feeCap: typeof obj.feeCap === "string" ? obj.feeCap : undefined,
      nonce: typeof obj.nonce === "string" ? obj.nonce : undefined,
      deadline: typeof obj.deadline === "string" ? obj.deadline : undefined,
      digest: typeof obj.digest === "string" ? obj.digest : undefined,
    };
  }
  return { format: "RAW" };
}

export interface ExpectedPreparedParams {
  readonly network: NetworkId;
  readonly signer: string;
  readonly digest?: string;
  readonly contractTarget?: string;
  readonly method?: string;
  readonly recipient?: string;
  readonly gross?: string;
  readonly minimum?: string;
  readonly feeCap?: string;
  readonly nonce?: string;
  readonly deadline?: string;
}

export interface VerifiedPreparedResult {
  readonly prepared: Prepared;
  readonly envelope: ParsedPreparedEnvelope;
}

function sameAddress(a: string, b: string, network: NetworkId): boolean {
  if (network === SEPOLIA_NETWORK) {
    return a.trim().toLowerCase() === b.trim().toLowerCase();
  }
  return a.trim() === b.trim();
}

export function verifyPrepared(
  prepared: Prepared,
  expected: ExpectedPreparedParams,
  nowMs: number = Date.now()
): VerifiedPreparedResult {
  if (!prepared || typeof prepared !== "object") {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Missing prepared transaction.",
      "Prepare the operation again."
    );
  }

  if (prepared.network !== expected.network) {
    throw new WalletError(
      "NETWORK_MISMATCH",
      WALLET_MESSAGES.network,
      `Prepared network ${prepared.network} does not match expected ${expected.network}.`
    );
  }

  if (prepared.network === STELLAR_TESTNET_NETWORK) {
    const signerCheck = validateStellarAccountStrKey(prepared.signer);
    if (!signerCheck.valid) {
      throw new WalletError(
        "INVALID_SIGNER",
        WALLET_MESSAGES.forbidden,
        signerCheck.reason ?? "Prepared Stellar signer must be a valid single-key G StrKey."
      );
    }
  } else if (prepared.network === SEPOLIA_NETWORK) {
    if (!isValidEvmAddress(prepared.signer)) {
      throw new WalletError(
        "INVALID_SIGNER",
        WALLET_MESSAGES.forbidden,
        "Prepared Sepolia signer must be a valid 20-byte EVM address."
      );
    }
  }

  if (!sameAddress(prepared.signer, expected.signer, prepared.network)) {
    throw new WalletError(
      "INVALID_SIGNER",
      "Connected signer does not match prepared authority.",
      `Switch to ${expected.signer} before signing.`
    );
  }

  if (!/^0x[0-9a-f]{64}$/.test(prepared.digest)) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Prepared digest is malformed.",
      "Discard and request a new preparation."
    );
  }

  if (expected.digest && prepared.digest !== expected.digest) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Prepared digest mismatch detected.",
      "Reload intent details and prepare a new operation."
    );
  }

  const expiresMs = Date.parse(prepared.expiresAt);
  if (!Number.isFinite(expiresMs) || nowMs >= expiresMs) {
    throw new WalletError(
      "PREPARED_EXPIRED",
      "Prepared transaction window expired.",
      "Prepare the transaction again before signing."
    );
  }

  const envelope = parsePreparedEnvelope(prepared.unsigned);

  if (envelope.network && envelope.network !== expected.network) {
    throw new WalletError(
      "NETWORK_MISMATCH",
      WALLET_MESSAGES.network,
      "Unsigned payload network disagrees with expected network."
    );
  }
  if (envelope.signer && !sameAddress(envelope.signer, expected.signer, expected.network)) {
    throw new WalletError(
      "INVALID_SIGNER",
      "Unsigned payload signer disagrees with expected signer.",
      "Discard this transaction and request a new preparation."
    );
  }
  if (envelope.digest && envelope.digest !== prepared.digest) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Unsigned payload digest disagrees with preparation record.",
      "Discard this transaction and reload."
    );
  }
  if (expected.contractTarget && envelope.contractTarget && !sameAddress(envelope.contractTarget, expected.contractTarget, expected.network)) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Prepared contract target disagrees with pinned route contract.",
      "Verify route contract address before signing."
    );
  }
  if (expected.method && envelope.method && envelope.method !== expected.method) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      `Prepared method ${envelope.method} disagrees with expected ${expected.method}.`,
      "Discard this transaction."
    );
  }
  if (expected.recipient && envelope.recipient && envelope.recipient.toLowerCase() !== expected.recipient.toLowerCase()) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Unsigned recipient does not match approved beneficiary.",
      "Do not sign. Re-inspect intent beneficiary."
    );
  }
  if (expected.gross && envelope.gross && envelope.gross !== expected.gross) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Unsigned gross amount differs from approved intent amount.",
      "Do not sign. Request a fresh quote and preparation."
    );
  }
  if (expected.minimum && envelope.minimum && BigInt(envelope.minimum) < BigInt(expected.minimum)) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Unsigned minimum receipt is below approved floor.",
      "Do not sign. Refresh quote and limits."
    );
  }
  if (expected.feeCap && envelope.feeCap && BigInt(envelope.feeCap) > BigInt(expected.feeCap)) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Unsigned fee ceiling exceeds approved policy feeCap.",
      "Do not sign. Check fee ceiling."
    );
  }
  if (expected.nonce && envelope.nonce && envelope.nonce !== expected.nonce) {
    throw new WalletError(
      "TAMPERED_PREPARATION",
      "Unsigned nonce mismatch.",
      "Discard this preparation and reload intent."
    );
  }
  if (envelope.deadline) {
    const deadlineMs = Date.parse(envelope.deadline);
    if (!Number.isFinite(deadlineMs) || nowMs >= deadlineMs) {
      throw new WalletError(
        "PREPARED_EXPIRED",
        "Transaction intent deadline has elapsed.",
        "Request a new quote and intent."
      );
    }
    if (expected.deadline && envelope.deadline !== expected.deadline) {
      throw new WalletError(
        "TAMPERED_PREPARATION",
        "Unsigned intent deadline disagrees with intent record.",
        "Discard this preparation and reload."
      );
    }
  }

  return { prepared, envelope };
}

export interface SubmitReferenceOptions {
  readonly prepared: Prepared;
  readonly expected: ExpectedPreparedParams;
  readonly nowMs?: number;
  readonly discardedReason?: string | null;
  readonly existingUnknownTxHash?: string | null;
  readonly signAndBroadcast: (
    prepared: Prepared,
    helpers?: { onProgress?: (statusText: string) => void }
  ) => Promise<{
    outcome: "CONFIRMED" | "UNKNOWN";
    txHash: string;
  }>;
  readonly onProgress?: (statusText: string) => void;
  readonly recordSubmittedReference: (payload: {
    preparationId: string;
    network: NetworkId;
    txHash: string;
  }) => Promise<void>;
  readonly onUnknownRecorded?: (info: { preparationId: string; txHash: string; message: string }) => void;
}

export interface SubmitReferenceResult {
  readonly status: "SUBMITTED";
  readonly preparationId: string;
  readonly network: NetworkId;
  readonly txHash: string;
}

export function isValidTxHash(hash: string): boolean {
  return /^0x[0-9a-fA-F]{64}$/.test(hash.trim()) || /^[0-9a-fA-F]{64}$/.test(hash.trim());
}

export function normalizeTxHash(hash: string): string {
  const trimmed = hash.trim().toLowerCase();
  return trimmed.startsWith("0x") ? trimmed : `0x${trimmed}`;
}

export async function submitReference(
  options: SubmitReferenceOptions
): Promise<SubmitReferenceResult> {
  if (options.existingUnknownTxHash) {
    throw new WalletError(
      "SUBMISSION_UNKNOWN",
      WALLET_MESSAGES.unknown,
      "Inspect the original transaction hash and account activity. Do not sign a replacement.",
      options.existingUnknownTxHash
    );
  }

  if (options.discardedReason) {
    throw new WalletError(
      "STATE_DISCARDED",
      options.discardedReason,
      "Re-verify wallet network and account, then prepare a fresh transaction."
    );
  }

  verifyPrepared(options.prepared, options.expected, options.nowMs ?? Date.now());

  let broadcastResult: { outcome: "CONFIRMED" | "UNKNOWN"; txHash: string };
  try {
    broadcastResult = await options.signAndBroadcast(
      options.prepared,
      options.onProgress ? { onProgress: options.onProgress } : undefined
    );
  } catch (err) {
    if (err instanceof WalletError) {
      throw err;
    }
    if (isUserRejectedError(err)) {
      throw new WalletError(
        "USER_REJECTED",
        WALLET_MESSAGES.rejected,
        "No transaction was signed or sent. Prior treasury state is unchanged."
      );
    }
    throw new WalletError(
      "SUBMIT_FAILED",
      WALLET_MESSAGES.error,
      err instanceof Error ? err.message : "Wallet broadcast did not complete."
    );
  }

  if (!isValidTxHash(broadcastResult.txHash)) {
    throw new WalletError(
      "SUBMISSION_UNKNOWN",
      WALLET_MESSAGES.unknown,
      "Wallet broadcast returned without a confirmed transaction hash. Inspect wallet activity before retrying."
    );
  }

  const normalizedHash = normalizeTxHash(broadcastResult.txHash);

  if (broadcastResult.outcome === "UNKNOWN") {
    options.onUnknownRecorded?.({
      preparationId: options.prepared.id,
      txHash: normalizedHash,
      message: WALLET_MESSAGES.unknown,
    });
    throw new WalletError(
      "SUBMISSION_UNKNOWN",
      WALLET_MESSAGES.unknown,
      "Inspect the original transaction hash and account activity. Do not sign a replacement.",
      normalizedHash
    );
  }

  options.onProgress?.(`Transaction accepted (${normalizedHash.slice(0, 10)}...). Updating workspace...`);

  try {
    await options.recordSubmittedReference({
      preparationId: options.prepared.id,
      network: options.prepared.network,
      txHash: normalizedHash,
    });
  } catch {
    options.onUnknownRecorded?.({
      preparationId: options.prepared.id,
      txHash: normalizedHash,
      message: WALLET_MESSAGES.unknown,
    });
    throw new WalletError(
      "SUBMISSION_UNKNOWN",
      WALLET_MESSAGES.unknown,
      "Transaction was signed on chain, but reference recording could not confirm persistence. Do not send again; refresh timeline.",
      normalizedHash
    );
  }

  return {
    status: "SUBMITTED",
    preparationId: options.prepared.id,
    network: options.prepared.network,
    txHash: normalizedHash,
  };
}

/**
 * Returns true when broadcastPreparation already recorded the tx hash and closed
 * the preparation on backend (stellar:testnet in TESTNET mode), so a second
 * /transactions or /intents/{id}/submit call would fail with 409 STATE_CONFLICT.
 */
export function isPreparationClosedByBroadcast(
  mode: "LOCAL" | "TESTNET",
  network: NetworkId
): boolean {
  return mode === "TESTNET" && network === "stellar:testnet";
}

/**
 * Resolves a broadcastPreparation HTTP response, polling getPreparation while
 * Soroban RPC reports PENDING until ledger finality or terminal state.
 */
export async function resolveBroadcastOutcome(
  client: {
    getPreparation: (preparationId: string) => Promise<{ status: string }>;
  },
  preparationId: string,
  relayRes: {
    httpStatus: number;
    result: {
      txHash: string;
      status: string;
      rpcStatus: string | null;
      nextStep: string | null;
    };
  },
  options?: {
    maxPolls?: number;
    pollIntervalMs?: number;
    onProgress?: (statusText: string) => void;
  }
): Promise<{ outcome: "CONFIRMED" | "UNKNOWN"; txHash: string }> {
  const rawHash = relayRes.result.txHash.trim().toLowerCase();
  const normalizedHash = rawHash.startsWith("0x") ? rawHash : `0x${rawHash}`;

  if (relayRes.httpStatus === 502 || relayRes.result.status === "SUBMISSION_UNKNOWN") {
    throw new WalletError(
      "SUBMISSION_UNKNOWN",
      WALLET_MESSAGES.unknown,
      relayRes.result.nextStep ?? "Do not send again. Checking the original transaction.",
      normalizedHash
    );
  }
  if (relayRes.httpStatus === 422 || relayRes.result.status === "FAILED_SOURCE") {
    throw new WalletError(
      "SUBMIT_FAILED",
      WALLET_MESSAGES.error,
      relayRes.result.nextStep ?? "Transaction failed at source RPC."
    );
  }
  if (
    relayRes.result.status === "FINALIZED" ||
    (relayRes.result.status === "SUBMITTED" && relayRes.result.rpcStatus === "SUCCESS")
  ) {
    return { outcome: "CONFIRMED", txHash: normalizedHash };
  }
  if (relayRes.result.status === "SUBMITTED") {
    options?.onProgress?.(
      `Submitted (${normalizedHash.slice(0, 10)}...). Waiting for Stellar ledger finality...`
    );
    const maxPolls = options?.maxPolls ?? 12;
    const pollIntervalMs = options?.pollIntervalMs ?? 1200;
    for (let attempt = 0; attempt < maxPolls; attempt += 1) {
      if (pollIntervalMs > 0) {
        await new Promise((resolve) => setTimeout(resolve, pollIntervalMs));
      }
      try {
        const detail = await client.getPreparation(preparationId);
        if (detail.status === "FINALIZED") {
          return { outcome: "CONFIRMED", txHash: normalizedHash };
        }
        if (detail.status === "FAILED_SOURCE") {
          throw new WalletError(
            "SUBMIT_FAILED",
            WALLET_MESSAGES.error,
            "Transaction failed on-chain after broadcast. Inspect source transaction and prepare a new request."
          );
        }
        if (detail.status === "SUBMISSION_UNKNOWN") {
          throw new WalletError(
            "SUBMISSION_UNKNOWN",
            WALLET_MESSAGES.unknown,
            "Do not send again. Checking the original transaction.",
            normalizedHash
          );
        }
      } catch (err) {
        if (err instanceof WalletError) {
          throw err;
        }
      }
    }
    return { outcome: "CONFIRMED", txHash: normalizedHash };
  }
  return { outcome: "UNKNOWN", txHash: normalizedHash };
}
