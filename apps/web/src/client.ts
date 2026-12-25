"use client";

import { reserveSigningHash } from "@orbitra/sdk";
import {
  createContext,
  createElement,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import type { components } from "@orbitra/generated-types";
import {
  rememberQuote,
  storedQuote,
  OrbitraSessionClient,
  SESSION_STORAGE_KEY,
  SessionError,
  clearPendingIntentSnapshot,
  loadPendingIntentSnapshot,
  restoreIntentAfterReload,
  savePendingIntentSnapshot,
} from "./session";
import { rememberSent } from "./intent-amount";
import {
  WalletError,
  connectEvmWallet,
  connectStellarWallet,
  decodeBase64Utf8,
  isLikelySorobanTxXdr,
  isPreparationClosedByBroadcast,
  parsePreparedEnvelope,
  resolveBroadcastOutcome,
  subscribeWalletEvents,
  verifyPrepared,
  type Eip1193Provider,
  type FreighterLikeProvider,
  type SubmitReferenceResult,
} from "./wallet";
import {
  ensureSharedWalletInitialized,
  getSharedWalletController,
  OrbitraWalletController,
} from "./wallet-controller";

export type Role = components["schemas"]["Role"];
export type RouteId = components["schemas"]["RouteId"];
export type RouteCapability = components["schemas"]["RouteCapability"];
export type NetworkId = components["schemas"]["NetworkId"];
export type Action = components["schemas"]["Action"];
export type IntentStatus = components["schemas"]["Status"];
export type Phase = components["schemas"]["Phase"];
export type PolicyState = components["schemas"]["PolicyState"];
export type ClaimState = components["schemas"]["ClaimState"];
export type Treasury = components["schemas"]["Treasury"];
export type AccountBinding = components["schemas"]["AccountBinding"];
export type Balance = components["schemas"]["Balance"];
export type Rules = components["schemas"]["Rules"];
export type PolicyVersion = components["schemas"]["PolicyVersion"];
export type Delegation = components["schemas"]["Delegation"];
export type AgentProposal = components["schemas"]["AgentProposal"];
export type Quote = components["schemas"]["Quote"];
export type Intent = components["schemas"]["Intent"];
export type Transition = components["schemas"]["Transition"];
export type Receipt = components["schemas"]["Receipt"];
export type Recovery = components["schemas"]["Recovery"];
export type RecoveryClaim = components["schemas"]["RecoveryClaim"];
export type LedgerEntry = components["schemas"]["LedgerEntry"];
export type AuditEvent = components["schemas"]["AuditEvent"];
export type Report = components["schemas"]["Report"];
export type Prepared = components["schemas"]["Prepared"];
export type Decision = components["schemas"]["Decision"];
export type User = components["schemas"]["User"];
export type ApiError = components["schemas"]["Error"];

export type ScreenStateKey =
  | "loading"
  | "empty"
  | "error"
  | "stale"
  | "partial"
  | "forbidden"
  | "disconnected"
  | "network"
  | "unknown"
  | "rejected"
  | "expired";

export const SCREEN_STATES: Record<ScreenStateKey, string> = {
  loading: "Loading the latest records\u2026",
  empty: "No records yet.",
  error: "We could not load these records. Try again.",
  stale: "Last observation is stale. Refresh before signing.",
  partial: "Some evidence is still missing.",
  forbidden: "Your role cannot perform this action.",
  disconnected: "Connect your wallet to continue.",
  network: "Switch to the displayed test network.",
  unknown: "Submission unresolved. Do not send again.",
  rejected: "Signature declined. No confirmation received.",
  expired: "Quote expired. Get a new quote.",
};

export const EMPTY_STATE_COPY = {
  approvals: "No requests need your approval.",
  claims: "No eligible claims are available.",
  ledger: "No confirmed movements for this asset.",
  agents: "Grant proposal access to start a manual review.",
  transfers: "No transfers match these filters.",
} as const;

export const TOAST_COPY = {
  copied: "Copied.",
  recorded: "Request recorded. Waiting for chain evidence.",
  disconnected: "Wallet disconnected.",
  downloaded: "Report downloaded.",
  saved: "Preferences saved.",
} as const;

export const TIMELINE_LABELS: Record<string, string> = {
  DRAFT: "Policy drafted",
  DENIED: "Policy denied",
  AWAITING_APPROVAL: "Approval required",
  AUTHORIZED: "Approved",
  RESERVED: "Budget reserved",
  PREPARED: "Ready to sign",
  SUBMISSION_UNKNOWN: "Check submission before retrying",
  SUBMITTED: "Submitted",
  FAILED_SOURCE: "Source failed",
  FINALIZED: "Source confirmed",
  PENDING: "Waiting for delivery",
  DELAYED: "Delivery delayed",
  DELIVERED: "Provider delivered",
  RECEIVED: "Funds received",
  ACTION_PENDING: "Deposit pending",
  ACTION_FAILED: "Deposit failed",
  RECOVERABLE: "Retry or reclaim",
  RETRY_PENDING: "Retry requested",
  COMPLETED: "Deposit confirmed",
  RECLAIMED: "Reclaimed on destination",
  RECONCILIATION_REQUIRED: "Reconciliation required",
  CANCELLED: "Cancelled before dispatch",
  EXPIRED: "Policy expired",
};

export const ERRORS_BY_CODE: Record<string, { http: number; message: string; nextStep: string; retryable: boolean }> = {
  INVALID_REQUEST: { http: 400, message: "Check the highlighted fields.", nextStep: "Edit the request.", retryable: false },
  SESSION_REQUIRED: { http: 401, message: "Your session has ended.", nextStep: "Connect your wallet again.", retryable: false },
  FORBIDDEN: { http: 403, message: "You lack the required permission.", nextStep: "Ask a treasury administrator.", retryable: false },
  NOT_FOUND: { http: 404, message: "This record is unavailable.", nextStep: "Check the treasury and identifier.", retryable: false },
  STATE_CONFLICT: { http: 409, message: "The operation changed.", nextStep: "Refresh the timeline.", retryable: false },
  IDEMPOTENCY_MISMATCH: { http: 409, message: "This key belongs to a different request.", nextStep: "Inspect the earlier request.", retryable: false },
  STALE_QUOTE: { http: 409, message: "The quote expired.", nextStep: "Request a new quote.", retryable: false },
  SUBMISSION_UNKNOWN: { http: 409, message: "Submission remains unresolved.", nextStep: "Inspect the original transaction.", retryable: false },
  TOO_LARGE: { http: 413, message: "Request exceeds the limit.", nextStep: "Reduce the request size.", retryable: false },
  POLICY_DENIED: { http: 422, message: "Policy prevents this transfer.", nextStep: "Review policy limits.", retryable: false },
  UNSUPPORTED_ROUTE: { http: 422, message: "This route is unavailable.", nextStep: "Review supported routes.", retryable: false },
  INVALID_AMOUNT: { http: 422, message: "Amount or precision is invalid.", nextStep: "Check atomic units.", retryable: false },
  INVALID_PROOF: { http: 422, message: "Evidence could not be matched.", nextStep: "Check network and signer.", retryable: false },
  RATE_LIMITED: { http: 429, message: "Too many requests.", nextStep: "Wait for Retry-After.", retryable: true },
  INTERNAL: { http: 500, message: "We could not complete the request.", nextStep: "Check operation history.", retryable: false },
  DEPENDENCY_UNAVAILABLE: { http: 503, message: "A required service is unavailable.", nextStep: "Check status before continuing.", retryable: true },
};

export type OperationId =
  | "challenge"
  | "verify"
  | "logout"
  | "me"
  | "treasuries"
  | "createTreasury"
  | "treasury"
  | "accounts"
  | "linkAccount"
  | "unlink"
  | "balances"
  | "policies"
  | "createPolicy"
  | "policy"
  | "simulate"
  | "activate"
  | "revokePolicy"
  | "delegations"
  | "delegate"
  | "revokeDelegation"
  | "proposals"
  | "propose"
  | "quote"
  | "intents"
  | "createIntent"
  | "intent"
  | "timeline"
  | "evaluate"
  | "approve"
  | "prepare"
  | "submit"
  | "cancel"
  | "receipt"
  | "recovery"
  | "retry"
  | "reclaim"
  | "ledger"
  | "audit"
  | "reports"
  | "pause"
  | "resume"
  | "recordTransaction"
  | "suppliers"
  | "createSupplier"
  | "payees"
  | "revisePayee"
  | "payeeChallenge"
  | "verifyPayee"
  | "uploadAttachment"
  | "invoices"
  | "createInvoice"
  | "importInvoices"
  | "decideInvoice"
  | "reserveAllocation";

export type PermissionGroup =
  | "PUBLIC"
  | "MEMBER"
  | "HUMAN"
  | "PROPOSER"
  | "PLANNER"
  | "SIGNER"
  | "REVIEWER"
  | "BENEFICIARY"
  | "ADMIN";

export const OPERATION_PERMISSION: Record<OperationId, PermissionGroup> = {
  challenge: "PUBLIC",
  verify: "PUBLIC",
  logout: "MEMBER",
  me: "MEMBER",
  treasuries: "MEMBER",
  createTreasury: "ADMIN",
  treasury: "MEMBER",
  accounts: "MEMBER",
  linkAccount: "ADMIN",
  unlink: "ADMIN",
  balances: "MEMBER",
  policies: "MEMBER",
  createPolicy: "ADMIN",
  policy: "MEMBER",
  simulate: "HUMAN",
  activate: "ADMIN",
  revokePolicy: "ADMIN",
  delegations: "MEMBER",
  delegate: "ADMIN",
  revokeDelegation: "ADMIN",
  proposals: "MEMBER",
  propose: "PLANNER",
  quote: "PROPOSER",
  intents: "MEMBER",
  createIntent: "PROPOSER",
  intent: "MEMBER",
  timeline: "MEMBER",
  evaluate: "PROPOSER",
  approve: "ADMIN",
  prepare: "SIGNER",
  submit: "SIGNER",
  cancel: "HUMAN",
  receipt: "MEMBER",
  recovery: "MEMBER",
  retry: "BENEFICIARY",
  reclaim: "BENEFICIARY",
  ledger: "MEMBER",
  audit: "HUMAN",
  reports: "HUMAN",
  pause: "ADMIN",
  resume: "ADMIN",
  recordTransaction: "SIGNER",
  // Server is authoritative for MAKER/OPERATOR/APPROVER; the UI role set has no MAKER, so
  // maker writes map to the human-write group (ADMIN|OPERATOR) and review writes to SIGNER.
  suppliers: "MEMBER",
  createSupplier: "ADMIN",
  payees: "MEMBER",
  revisePayee: "ADMIN",
  payeeChallenge: "REVIEWER",
  verifyPayee: "REVIEWER",
  uploadAttachment: "HUMAN",
  invoices: "MEMBER",
  createInvoice: "HUMAN",
  importInvoices: "HUMAN",
  decideInvoice: "SIGNER",
  reserveAllocation: "HUMAN",
};

export function canRoleSatisfyPermission(
  role: Role,
  permission: PermissionGroup,
  options?: { hasActiveGrant?: boolean; isBeneficiaryWallet?: boolean; isWrite?: boolean }
): boolean {
  if (permission === "PUBLIC") {
    return true;
  }
  if (role === "PUBLIC") {
    return false;
  }
  switch (permission) {
    case "MEMBER":
      return true;
    case "HUMAN":
      if (options?.isWrite) {
        return role === "ADMIN" || role === "OPERATOR";
      }
      return role === "ADMIN" || role === "OPERATOR" || role === "AUDITOR" || role === "DEVELOPER";
    case "PROPOSER":
      return (
        role === "ADMIN" ||
        role === "OPERATOR" ||
        (role === "AGENT" && Boolean(options?.hasActiveGrant ?? true))
      );
    case "PLANNER":
      return role === "OPERATOR" || (role === "AGENT" && Boolean(options?.hasActiveGrant ?? true));
    case "SIGNER":
      return role === "ADMIN" || role === "OPERATOR";
    case "REVIEWER":
      return role === "OPERATOR";
    case "BENEFICIARY":
      return (
        (role === "ADMIN" || role === "OPERATOR") &&
        Boolean(options?.isBeneficiaryWallet ?? true)
      );
    case "ADMIN":
      return role === "ADMIN";
  }
}

export interface ActionGuardInput {
  role: Role;
  walletConnected: boolean;
  sessionAuthenticated: boolean;
  activeNetwork: NetworkId;
  treasuryPaused: boolean;
  simulatedState: "normal" | ScreenStateKey;
}

export interface ActionGuardOptions {
  expectedNetwork?: NetworkId;
  hasActiveGrant?: boolean;
  isBeneficiaryWallet?: boolean;
  isWrite?: boolean;
  bypassPause?: boolean;
  requiresFreshQuote?: boolean;
  quoteExpiresAt?: string;
  hasUnknownSubmission?: boolean;
}

export interface ActionGuardResult {
  allowed: boolean;
  stateKey?: ScreenStateKey;
  errorCode?: string;
  reason: string;
  nextStep: string;
  address?: string;
}

export function evaluateActionGuard(
  ctx: ActionGuardInput,
  operation: OperationId,
  options: ActionGuardOptions = {}
): ActionGuardResult {
  const permission = OPERATION_PERMISSION[operation];

  if (ctx.simulatedState === "loading") {
    return {
      allowed: false,
      stateKey: "loading",
      reason: SCREEN_STATES.loading,
      nextStep: "Wait for records to finish loading before changing state.",
    };
  }

  if (ctx.simulatedState === "error") {
    return {
      allowed: false,
      stateKey: "error",
      errorCode: "DEPENDENCY_UNAVAILABLE",
      reason: SCREEN_STATES.error,
      nextStep: "Refresh the current screen and check Service status before continuing.",
    };
  }

  if (options.hasUnknownSubmission || ctx.simulatedState === "unknown") {
    return {
      allowed: false,
      stateKey: "unknown",
      errorCode: "SUBMISSION_UNKNOWN",
      reason: SCREEN_STATES.unknown,
      nextStep: "Inspect the original transaction hash and account activity. Do not sign a replacement.",
    };
  }

  if (ctx.simulatedState === "expired" || (options.requiresFreshQuote && options.quoteExpiresAt && Date.parse(options.quoteExpiresAt) <= Date.now())) {
    return {
      allowed: false,
      stateKey: "expired",
      errorCode: "STALE_QUOTE",
      reason: SCREEN_STATES.expired,
      nextStep: "Request a fresh quote before evaluating or creating an intent.",
    };
  }

  if (ctx.simulatedState === "stale") {
    return {
      allowed: false,
      stateKey: "stale",
      errorCode: "STATE_CONFLICT",
      reason: SCREEN_STATES.stale,
      nextStep: "Refresh balance and timeline observations before signing.",
    };
  }

  if (permission === "PUBLIC") {
    return { allowed: true, reason: "Permitted.", nextStep: "Proceed." };
  }

  if (!ctx.walletConnected || !ctx.sessionAuthenticated || ctx.simulatedState === "disconnected") {
    return {
      allowed: false,
      stateKey: "disconnected",
      errorCode: "SESSION_REQUIRED",
      reason: SCREEN_STATES.disconnected,
      nextStep: "Open Onboarding to connect your testnet wallet and complete SEP-10 verification.",
    };
  }

  if (ctx.simulatedState === "network" || (options.expectedNetwork && ctx.activeNetwork !== options.expectedNetwork)) {
    return {
      allowed: false,
      stateKey: "network",
      errorCode: "INVALID_PROOF",
      reason: SCREEN_STATES.network,
      nextStep: `Switch wallet network to ${options.expectedNetwork ?? "the displayed test network"} before continuing.`,
    };
  }

  const isWriteOperation =
    options.isWrite ??
    ![
      "me",
      "treasuries",
      "treasury",
      "accounts",
      "balances",
      "policies",
      "policy",
      "delegations",
      "proposals",
      "intents",
      "intent",
      "timeline",
      "receipt",
      "recovery",
      "ledger",
      "audit",
      "reports",
    ].includes(operation);

  if (
    ctx.simulatedState === "forbidden" ||
    !canRoleSatisfyPermission(ctx.role, permission, {
      hasActiveGrant: options.hasActiveGrant,
      isBeneficiaryWallet: options.isBeneficiaryWallet,
      isWrite: isWriteOperation,
    })
  ) {
    const nextStep =
      permission === "BENEFICIARY"
        ? "Switch to the linked destination beneficiary EOA on eip155:11155111."
        : "Ask a treasury administrator or switch to an authorized role.";
    return {
      allowed: false,
      stateKey: "forbidden",
      errorCode: "FORBIDDEN",
      reason: SCREEN_STATES.forbidden,
      nextStep,
    };
  }

  if (
    ctx.treasuryPaused &&
    !options.bypassPause &&
    ["quote", "createIntent", "evaluate", "approve", "prepare", "propose"].includes(operation)
  ) {
    return {
      allowed: false,
      stateKey: "forbidden",
      errorCode: "STATE_CONFLICT",
      reason: "Treasury transfers are paused.",
      nextStep: "Resume transfers in Settings (ADMIN) before preparing new spending. Existing recovery claims remain usable.",
    };
  }

  return { allowed: true, reason: "Permitted.", nextStep: "Proceed." };
}

export function routeRequiresSeventhDigitDustGuard(route: RouteId): boolean {
  return route === "cctp-stellar-sepolia-usdc-v1" || route === "oft-stellar-sepolia-orblz-v1";
}

export function isCanonicalAmount(value: string): boolean {
  return /^(0|[1-9][0-9]{0,37})$/.test(value.trim());
}

export function isPositiveCanonicalAmount(value: string): boolean {
  return /^[1-9][0-9]{0,37}$/.test(value.trim());
}

export function hasSeventhDigitDust(value: string, route?: RouteId): boolean {
  if (route !== undefined && !routeRequiresSeventhDigitDustGuard(route)) {
    return false;
  }
  if (!isCanonicalAmount(value)) {
    return true;
  }
  return BigInt(value) % 10n !== 0n;
}

export function formatAtomicAmount(amount: string, decimals: number): string {
  if (!isCanonicalAmount(amount)) {
    return amount;
  }
  if (decimals <= 0) {
    return amount;
  }
  const padded = amount.padStart(decimals + 1, "0");
  const whole = padded.slice(0, padded.length - decimals);
  const frac = padded.slice(padded.length - decimals);
  return `${whole}.${frac}`;
}

export function isValidAddress(value: string): boolean {
  return /^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-fA-F0-9]{40})$/.test(value.trim());
}

export function isValidHash(value: string): boolean {
  return /^0x[a-f0-9]{64}$/.test(value.trim());
}

export function sanitizeReturnPath(raw: string | null | undefined): string {
  if (!raw) {
    return "/app";
  }
  const trimmed = raw.trim();
  if (!trimmed.startsWith("/app") || trimmed.startsWith("//") || trimmed.includes(":")) {
    return "/app";
  }
  return trimmed;
}

export interface RulesValidationResult {
  valid: boolean;
  errors: string[];
}

export function validateRulesOrder(rules: Rules): RulesValidationResult {
  const errors: string[] = [];
  const startMs = Date.parse(rules.start);
  const endMs = Date.parse(rules.end);
  if (!Number.isFinite(startMs) || !Number.isFinite(endMs) || startMs >= endMs) {
    errors.push("start and end must be valid UTC timestamps with start < end.");
  }
  if (!rules.asset.trim()) {
    errors.push("asset is required.");
  }
  if (rules.routes.length === 0) {
    errors.push("routes must include at least one supported route.");
  }
  if (rules.beneficiaries.length === 0 || !rules.beneficiaries.every(isValidAddress)) {
    errors.push("beneficiaries must include valid Stellar or lowercase EVM addresses.");
  }
  if (rules.actions.length === 0) {
    errors.push("actions must include at least one action.");
  }
  if (!isPositiveCanonicalAmount(rules.perIntent)) {
    errors.push("perIntent must be a positive canonical integer amount.");
  }
  if (!isPositiveCanonicalAmount(rules.daily)) {
    errors.push("daily must be a positive canonical integer amount.");
  }
  if (!isPositiveCanonicalAmount(rules.exposure)) {
    errors.push("exposure must be a positive canonical integer amount.");
  }
  if (
    isPositiveCanonicalAmount(rules.perIntent) &&
    isPositiveCanonicalAmount(rules.daily) &&
    isPositiveCanonicalAmount(rules.exposure)
  ) {
    if (BigInt(rules.perIntent) > BigInt(rules.daily)) {
      errors.push("perIntent must not exceed daily.");
    }
    if (BigInt(rules.daily) > BigInt(rules.exposure)) {
      errors.push("daily must not exceed exposure.");
    }
  }
  if (!isCanonicalAmount(rules.feeCap)) {
    errors.push("feeCap must be a canonical integer amount.");
  }
  if (!isCanonicalAmount(rules.nativeCap)) {
    errors.push("nativeCap must be a canonical integer amount.");
  }
  if (!isPositiveCanonicalAmount(rules.minimum)) {
    errors.push("minimum must be a positive canonical integer amount.");
  }
  if (rules.threshold < 1 || rules.threshold > rules.approvers.length) {
    errors.push("threshold must be between 1 and approvers.length.");
  }
  if (rules.approvers.length === 0 || !rules.approvers.every(isValidAddress)) {
    errors.push("approvers must include valid StrKey addresses.");
  }
  return { valid: errors.length === 0, errors };
}

export const FIXTURE_IDS = {
  orgId: "00000000-0000-4000-8000-000000000001",
  primaryTreasuryId: "00000000-0000-4000-8000-000000000001",
  secondaryTreasuryId: "00000000-0000-4000-8000-000000000009",
  primaryAccountId: "00000000-0000-4000-8000-000000000001",
  sepoliaAccountId: "00000000-0000-4000-8000-000000000010",
  stellarAdmin: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
  stellarOperator: "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H",
  sepoliaBeneficiary: "0x1212121212121212121212121212121212121212",
  usdcStellarAsset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5",
  usdcSepoliaAsset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238",
  orblzAsset: "runtime:ORBLZ:SAC",
  orbaxAsset: "runtime:ORBAX:ITS",
  nativeXlm: "stellar:testnet/native/XLM",
  zeroHash: "0x0000000000000000000000000000000000000000000000000000000000000001",
} as const;

export const ORBAX_STELLAR_ASSET =
  "stellar:testnet/credit/ORBAX:CBDEHONV64PFY7NL3E27WNSLVKDGAZ4L7X6E7LZIH3P4TGOIUZBRUL2U";

export interface RoutePrecisionMeta {
  route: RouteId;
  symbol: "USDC" | "ORBLZ" | "ORBAX";
  sourceDecimals: 6 | 7;
  destDecimals: 6 | 7;
  conversionLabel: "7->6" | "6->7" | "6->6";
  normalizes7To6: boolean;
  sourceNetwork: "stellar:testnet" | "eip155:11155111";
  destNetwork: "stellar:testnet" | "eip155:11155111";
  requiresSepoliaErc20Approve: boolean;
  supportsVaultRecovery: boolean;
  recoveryUnsupportedReason: string | null;
}

export const ROUTE_METADATA: Record<RouteId, RoutePrecisionMeta> = {
  "cctp-stellar-sepolia-usdc-v1": {
    route: "cctp-stellar-sepolia-usdc-v1",
    symbol: "USDC",
    sourceDecimals: 7,
    destDecimals: 6,
    conversionLabel: "7->6",
    normalizes7To6: true,
    sourceNetwork: "stellar:testnet",
    destNetwork: "eip155:11155111",
    requiresSepoliaErc20Approve: false,
    supportsVaultRecovery: true,
    recoveryUnsupportedReason: null,
  },
  "cctp-sepolia-stellar-usdc-v1": {
    route: "cctp-sepolia-stellar-usdc-v1",
    symbol: "USDC",
    sourceDecimals: 6,
    destDecimals: 7,
    conversionLabel: "6->7",
    normalizes7To6: false,
    sourceNetwork: "eip155:11155111",
    destNetwork: "stellar:testnet",
    requiresSepoliaErc20Approve: true,
    supportsVaultRecovery: false,
    recoveryUnsupportedReason:
      "Inbound CCTP (Sepolia -> Stellar) mints directly on Stellar without OrbitraVault escrow. Retry and Reclaim are supported only on cctp-stellar-sepolia-usdc-v1.",
  },
  "oft-stellar-sepolia-orblz-v1": {
    route: "oft-stellar-sepolia-orblz-v1",
    symbol: "ORBLZ",
    sourceDecimals: 7,
    destDecimals: 6,
    conversionLabel: "7->6",
    normalizes7To6: true,
    sourceNetwork: "stellar:testnet",
    destNetwork: "eip155:11155111",
    requiresSepoliaErc20Approve: false,
    supportsVaultRecovery: false,
    recoveryUnsupportedReason:
      "LayerZero OFT (ORBLZ) settles directly on Sepolia without OrbitraVault escrow. Retry and Reclaim are supported only on cctp-stellar-sepolia-usdc-v1.",
  },
  "its-stellar-sepolia-orbax-v1": {
    route: "its-stellar-sepolia-orbax-v1",
    symbol: "ORBAX",
    sourceDecimals: 6,
    destDecimals: 6,
    conversionLabel: "6->6",
    normalizes7To6: false,
    sourceNetwork: "stellar:testnet",
    destNetwork: "eip155:11155111",
    requiresSepoliaErc20Approve: false,
    supportsVaultRecovery: false,
    recoveryUnsupportedReason:
      "Axelar ITS (ORBAX, 6->6 decimals) settles directly on Sepolia without OrbitraVault escrow. Retry and Reclaim are supported only on cctp-stellar-sepolia-usdc-v1.",
  },
};

export function getRouteMeta(route?: RouteId | string | null): RoutePrecisionMeta {
  if (route && route in ROUTE_METADATA) {
    return ROUTE_METADATA[route as RouteId];
  }
  return ROUTE_METADATA["cctp-stellar-sepolia-usdc-v1"];
}

export function supportsVaultRecovery(route?: RouteId | string | null): boolean {
  return Boolean(
    route && route in ROUTE_METADATA && ROUTE_METADATA[route as RouteId].supportsVaultRecovery
  );
}

export function getRouteRecoveryUnsupportedReason(route?: RouteId | string | null): string {
  if (route && route in ROUTE_METADATA) {
    return ROUTE_METADATA[route as RouteId].recoveryUnsupportedReason ?? "";
  }
  return "OrbitraVault Retry and Reclaim are supported only on cctp-stellar-sepolia-usdc-v1.";
}

export function resolveAssetDisplay(
  asset?: string | null,
  route?: RouteId | string | null
): { symbol: string; decimals: number; destDecimals: number } {
  const normalizedAsset = (asset ?? "").trim();
  const upperAsset = normalizedAsset.toUpperCase();
  if (normalizedAsset === ORBAX_STELLAR_ASSET || normalizedAsset === FIXTURE_IDS.orbaxAsset || upperAsset.includes("ORBAX")) {
    return { symbol: "ORBAX", decimals: 6, destDecimals: 6 };
  }
  if (normalizedAsset === FIXTURE_IDS.orblzAsset || upperAsset.includes("ORBLZ")) {
    const isEvm = normalizedAsset.startsWith("eip155:");
    return { symbol: "ORBLZ", decimals: isEvm ? 6 : 7, destDecimals: 6 };
  }
  if (normalizedAsset === FIXTURE_IDS.usdcSepoliaAsset) {
    return { symbol: "USDC", decimals: 6, destDecimals: 7 };
  }
  if (normalizedAsset === FIXTURE_IDS.usdcStellarAsset) {
    return { symbol: "USDC", decimals: 7, destDecimals: 6 };
  }
  if (route && route in ROUTE_METADATA) {
    const meta = ROUTE_METADATA[route as RouteId];
    return {
      symbol: meta.symbol,
      decimals: meta.sourceDecimals,
      destDecimals: meta.destDecimals,
    };
  }
  if (normalizedAsset.startsWith("eip155:")) {
    return { symbol: "USDC", decimals: 6, destDecimals: 7 };
  }
  return { symbol: "USDC", decimals: 7, destDecimals: 6 };
}

export const ORBITRA_VAULT_RECLAIM_TIMELOCK_SECONDS = 86_400;
export const ORBITRA_VAULT_RECLAIM_TIMELOCK_MS = ORBITRA_VAULT_RECLAIM_TIMELOCK_SECONDS * 1000;

export interface VaultTimelockStatus {
  hasDepositTimestamp: boolean;
  depositTimestampMs: number | null;
  unlockTimestampMs: number | null;
  remainingMs: number | null;
  isReclaimEligible: boolean;
  depositUtc: string | null;
  depositLocal: string | null;
  unlockUtc: string | null;
  unlockLocal: string | null;
  countdownLabel: string;
}

export function parseTimestampMs(raw: unknown): number | null {
  if (typeof raw === "number") {
    if (!Number.isFinite(raw) || raw <= 0) return null;
    return raw < 1e12 ? Math.trunc(raw * 1000) : Math.trunc(raw);
  }
  if (typeof raw === "string") {
    const trimmed = raw.trim();
    if (!trimmed) return null;
    if (/^\d+$/.test(trimmed)) {
      const n = Number(trimmed);
      if (!Number.isFinite(n) || n <= 0) return null;
      return n < 1e12 ? Math.trunc(n * 1000) : Math.trunc(n);
    }
    const parsed = Date.parse(trimmed);
    return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
  }
  return null;
}

export function formatUtcTimestamp(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())} ${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}:${pad(d.getUTCSeconds())} UTC`;
}

export function formatLocalTimestamp(ms: number): string {
  const d = new Date(ms);
  const timeZone =
    typeof Intl !== "undefined" ? Intl.DateTimeFormat().resolvedOptions().timeZone || "Local" : "Local";
  const formatted = new Intl.DateTimeFormat(undefined, {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
    timeZoneName: "short",
  }).format(d);
  return `${formatted} (${timeZone})`;
}

export function formatCountdown(remainingMs: number): string {
  if (remainingMs <= 0) return "00h 00m 00s (Eligible now)";
  const totalSeconds = Math.ceil(remainingMs / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(hours)}h ${pad(minutes)}m ${pad(seconds)}s (${totalSeconds.toLocaleString("en-US")}s remaining)`;
}

export function computeVaultReclaimTimelock(
  depositTimestampMs: number | null,
  nowMs: number,
  explicitUnlockMs?: number | null
): VaultTimelockStatus {
  if (depositTimestampMs === null) {
    return {
      hasDepositTimestamp: false,
      depositTimestampMs: null,
      unlockTimestampMs: null,
      remainingMs: null,
      isReclaimEligible: false,
      depositUtc: null,
      depositLocal: null,
      unlockUtc: null,
      unlockLocal: null,
      countdownLabel: "Locked - awaiting confirmed destination deposit timestamp (86,400s / 24h timelock)",
    };
  }
  const minUnlockMs = depositTimestampMs + ORBITRA_VAULT_RECLAIM_TIMELOCK_MS;
  const unlockTimestampMs =
    explicitUnlockMs !== undefined && explicitUnlockMs !== null
      ? Math.max(explicitUnlockMs, minUnlockMs)
      : minUnlockMs;
  const remainingMs = Math.max(0, unlockTimestampMs - nowMs);
  const isReclaimEligible = nowMs >= unlockTimestampMs;
  return {
    hasDepositTimestamp: true,
    depositTimestampMs,
    unlockTimestampMs,
    remainingMs,
    isReclaimEligible,
    depositUtc: formatUtcTimestamp(depositTimestampMs),
    depositLocal: formatLocalTimestamp(depositTimestampMs),
    unlockUtc: formatUtcTimestamp(unlockTimestampMs),
    unlockLocal: formatLocalTimestamp(unlockTimestampMs),
    countdownLabel: isReclaimEligible
      ? "Eligible now (86,400s / 24h timelock elapsed)"
      : formatCountdown(remainingMs),
  };
}

export const LAST_ORG_STORAGE_KEY = "orbitra.r3.lastOrgId.v1";
// Each app page mounts its own provider, so the chosen treasury must outlive it.
const LAST_TREASURY_STORAGE_KEY = "orbitra.r3.lastTreasuryId.v1";

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function readLastOrgId(): string | null {
  if (typeof window === "undefined") {
    return null;
  }
  try {
    const raw = window.sessionStorage.getItem(LAST_ORG_STORAGE_KEY)?.trim() ?? "";
    return UUID_RE.test(raw) ? raw : null;
  } catch {
    return null;
  }
}

export function saveLastOrgId(orgId: string): void {
  if (typeof window === "undefined") {
    return;
  }
  const trimmed = orgId.trim();
  if (!UUID_RE.test(trimmed)) {
    return;
  }
  try {
    window.sessionStorage.setItem(LAST_ORG_STORAGE_KEY, trimmed);
  } catch {
    // Ignore storage quota or private-mode restrictions.
  }
}

export interface IntentBundle {
  intent: Intent;
  route: RouteId;
  asset: string;
  destinationAsset: string;
  sourceGross: string;
  quoteExpiresAt?: string;
  actualFee: string;
  actualCredit: string;
  claimRemaining: string;
  beneficiary: string;
  action: Action;
  summary: string;
  timeline: Transition[];
  receipt: Receipt | null;
  recovery: Recovery;
}

export interface WorkspaceState {
  mode: "LOCAL" | "TESTNET";
  backendReachable: boolean;
  role: Role;
  walletConnected: boolean;
  sessionAuthenticated: boolean;
  activeNetwork: NetworkId;
  activeAddress: string;
  simulatedState: "normal" | ScreenStateKey;
  theme: "ember" | "light";
  activeTreasuryId: string;
  treasuries: Treasury[];
  accounts: AccountBinding[];
  balances: Balance[];
  policies: PolicyVersion[];
  delegations: Delegation[];
  proposals: AgentProposal[];
  quotes: Quote[];
  intents: IntentBundle[];
  ledger: LedgerEntry[];
  audit: AuditEvent[];
  routesCatalog?: RouteCapability[];
  lastSimulationDecision?: Decision | null;
  lastQuote?: Quote | null;
  lastCreatedIntentId?: string | null;
  activePreparation: Prepared | null;
  pendingGovernanceContext: { kind: string; targetId?: string } | null;
  unknownTxHashes: Record<string, string>;
  discardedPreparationReason: string | null;
  toast: string | null;
  prepareError?: { intentId: string; message: string } | null;
  lastError: ApiError | null;
  lastObservedAt: string;
  /** Result of the last API read. A failed or forbidden section must not look like an empty one. */
  load: { status: "loading" | "ready" | "error"; failed: string[]; forbidden: string[] };
}

function browserStorage(): Storage | null {
  return typeof window === "undefined" ? null : window.localStorage;
}

export const NOT_REPORTED = "Not reported by the service";

/** The API status, except that completion is never shown before its receipt has been read. */
export function shownStatus(bundle: Pick<IntentBundle, "intent" | "receipt">): string {
  return bundle.intent.status === "COMPLETED" && !bundle.receipt ? "RECEIPT_PENDING" : bundle.intent.status;
}

/** Everything that belongs to a server session. Applied whenever that session ends. */
const SIGNED_OUT = {
  role: "PUBLIC" as Role,
  sessionAuthenticated: false,
  activeTreasuryId: "",
  treasuries: [],
  accounts: [],
  balances: [],
  policies: [],
  delegations: [],
  proposals: [],
  quotes: [],
  intents: [],
  ledger: [],
  audit: [],
  lastSimulationDecision: null,
  lastQuote: null,
  lastCreatedIntentId: null,
  activePreparation: null,
  pendingGovernanceContext: null,
  lastObservedAt: "",
};

/** True when the wallet that had to sign a pending preparation has been swapped for another one. */
export function signerReplaced(prepared: Pick<Prepared, "signer"> | null, previousAddress: string, nextAddress: string): boolean {
  return prepared !== null && previousAddress === prepared.signer && nextAddress !== previousAddress;
}

function makeTransition(
  subjectId: string,
  machine: Transition["machine"],
  prior: string,
  next: string,
  actor: string,
  type: string,
  revision: number,
  effectiveAt = "2026-12-18T12:00:00Z"
): Transition {
  return {
    id: `00000000-0000-4000-8000-${String(revision).padStart(12, "0")}`,
    orgId: FIXTURE_IDS.orgId,
    subjectId,
    machine,
    prior,
    next,
    actor,
    type,
    revision,
    evidenceId: FIXTURE_IDS.zeroHash,
    attempt: 1,
    effectiveAt,
    observedAt: effectiveAt,
  };
}

export function createInitialWorkspaceState(): WorkspaceState {
  const activePolicyRules: Rules = {
    start: "2026-12-18T12:00:00Z",
    end: "2026-12-29T12:00:00Z",
    asset: FIXTURE_IDS.usdcStellarAsset,
    routes: ["cctp-stellar-sepolia-usdc-v1"],
    beneficiaries: [FIXTURE_IDS.sepoliaBeneficiary],
    actions: ["TRANSFER", "REFERENCE_DEPOSIT"],
    perIntent: "30000000",
    daily: "40000000",
    exposure: "60000000",
    feeCap: "100000",
    nativeCap: "5000000",
    minimum: "990000",
    threshold: 1,
    approvers: [FIXTURE_IDS.stellarAdmin],
  };

  const draftPolicyRules: Rules = {
    ...activePolicyRules,
    actions: ["REFERENCE_DEPOSIT"],
    end: "2026-12-19T12:00:00Z",
  };

  const intentSuccessId = "00000000-0000-4000-8000-000000000001";
  const intentDenialId = "00000000-0000-4000-8000-000000000002";
  const intentPendingId = "00000000-0000-4000-8000-000000000003";
  const intentRecoverableId = "00000000-0000-4000-8000-000000000004";
  const intentReclaimedId = "00000000-0000-4000-8000-000000000005";
  const intentUnknownId = "00000000-0000-4000-8000-000000000006";
  const intentAwaitingId = "00000000-0000-4000-8000-000000000007";

  const intents: IntentBundle[] = [
    {
      intent: {
        id: intentSuccessId,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        quoteId: "00000000-0000-4000-8000-000000000001",
        policyId: "00000000-0000-4000-8000-000000000002",
        proposerId: FIXTURE_IDS.orgId,
        nonce: FIXTURE_IDS.zeroHash,
        digest: "0x0000000000000000000000000000000000000000000000000000000000000001",
        deadline: "2026-12-18T12:02:00Z",
        status: "COMPLETED",
        revision: 9,
      },
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: FIXTURE_IDS.usdcStellarAsset,
      destinationAsset: FIXTURE_IDS.usdcSepoliaAsset,
      sourceGross: "10000000",
      actualFee: "5000",
      actualCredit: "995000",
      claimRemaining: "0",
      beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
      action: "REFERENCE_DEPOSIT",
      summary: "Fixture success: 1.0000000 USDC burned on Stellar, 0.995000 deposited on Sepolia.",
      timeline: [
        makeTransition(intentSuccessId, "proposal", "NONE", "DRAFT", "MEMBER", "orbitra.proposal.draft.v1", 1),
        makeTransition(intentSuccessId, "proposal", "DRAFT", "AWAITING_APPROVAL", "ENGINE", "orbitra.proposal.evaluated.v1", 2),
        makeTransition(intentSuccessId, "proposal", "AWAITING_APPROVAL", "AUTHORIZED", "ADMIN", "orbitra.proposal.approved.v1", 3),
        makeTransition(intentSuccessId, "reservation", "NONE", "HELD", "CONTRACT", "orbitra.reservation.held.v1", 4),
        makeTransition(intentSuccessId, "source", "SUBMITTED", "FINALIZED", "INDEXER", "orbitra.source.finalized.v1", 5),
        makeTransition(intentSuccessId, "delivery", "NONE", "PENDING", "INDEXER", "orbitra.delivery.pending.v1", 6),
        makeTransition(intentSuccessId, "receipt", "NONE", "RECEIVED", "INDEXER", "orbitra.receipt.received.v1", 7),
        makeTransition(intentSuccessId, "action", "NONE", "ACTION_PENDING", "INDEXER", "orbitra.action.pending.v1", 8),
        makeTransition(intentSuccessId, "action", "ACTION_PENDING", "COMPLETED", "BENEFICIARY", "orbitra.action.completed.v1", 9),
      ],
      receipt: {
        id: "00000000-0000-4000-8000-000000000001",
        orgId: FIXTURE_IDS.orgId,
        intentId: intentSuccessId,
        messageId: "00000000-0000-4000-8000-000000000001",
        txId: "00000000-0000-4000-8000-000000000001",
        asset: FIXTURE_IDS.usdcSepoliaAsset,
        actual: "995000",
        fee: "5000",
        beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
        observedAt: "2026-12-18T12:00:00Z",
      },
      recovery: {
        claims: [],
        mayRetry: false,
        mayReclaim: false,
        reason: "Reference deposit confirmed; zero claim remaining.",
      },
    },
    {
      intent: {
        id: intentRecoverableId,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        quoteId: "00000000-0000-4000-8000-000000000001",
        policyId: "00000000-0000-4000-8000-000000000002",
        proposerId: FIXTURE_IDS.orgId,
        nonce: FIXTURE_IDS.zeroHash,
        digest: "0x0000000000000000000000000000000000000000000000000000000000000004",
        deadline: "2026-12-18T12:02:00Z",
        status: "RECOVERABLE",
        revision: 9,
      },
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: FIXTURE_IDS.usdcStellarAsset,
      destinationAsset: FIXTURE_IDS.usdcSepoliaAsset,
      sourceGross: "20000000",
      actualFee: "10000",
      actualCredit: "1990000",
      claimRemaining: "1990000",
      beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
      action: "REFERENCE_DEPOSIT",
      summary: "Fixture recoverable: 2.0000000 USDC exceeded 1.500000 deposit cap; 1.990000 USDC held in OrbitraVault.",
      timeline: [
        makeTransition(intentRecoverableId, "proposal", "NONE", "DRAFT", "MEMBER", "orbitra.proposal.draft.v1", 1),
        makeTransition(intentRecoverableId, "proposal", "DRAFT", "AWAITING_APPROVAL", "ENGINE", "orbitra.proposal.evaluated.v1", 2),
        makeTransition(intentRecoverableId, "proposal", "AWAITING_APPROVAL", "AUTHORIZED", "ADMIN", "orbitra.proposal.approved.v1", 3),
        makeTransition(intentRecoverableId, "reservation", "NONE", "HELD", "CONTRACT", "orbitra.reservation.held.v1", 4),
        makeTransition(intentRecoverableId, "source", "SUBMITTED", "FINALIZED", "INDEXER", "orbitra.source.finalized.v1", 5),
        makeTransition(intentRecoverableId, "receipt", "NONE", "RECEIVED", "INDEXER", "orbitra.receipt.received.v1", 6),
        makeTransition(intentRecoverableId, "action", "NONE", "ACTION_PENDING", "INDEXER", "orbitra.action.pending.v1", 7),
        makeTransition(intentRecoverableId, "action", "ACTION_PENDING", "ACTION_FAILED", "BENEFICIARY", "orbitra.action.failed.v1", 8),
        makeTransition(intentRecoverableId, "recovery", "FUNDED", "RECOVERABLE", "VAULT", "orbitra.recovery.recoverable.v1", 9),
      ],
      receipt: {
        id: "00000000-0000-4000-8000-000000000004",
        orgId: FIXTURE_IDS.orgId,
        intentId: intentRecoverableId,
        messageId: "00000000-0000-4000-8000-000000000004",
        txId: "00000000-0000-4000-8000-000000000004",
        asset: FIXTURE_IDS.usdcSepoliaAsset,
        actual: "1990000",
        fee: "10000",
        beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
        observedAt: "2026-12-18T12:00:00Z",
      },
      recovery: {
        claims: [
          {
            id: "00000000-0000-4000-8000-000000000004",
            orgId: FIXTURE_IDS.orgId,
            receiptId: "00000000-0000-4000-8000-000000000004",
            beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
            asset: FIXTURE_IDS.usdcSepoliaAsset,
            funded: "1990000",
            remaining: "1990000",
            state: "RECOVERABLE",
          },
        ],
        mayRetry: true,
        mayReclaim: true,
        reason: "The reference application rejected this deposit. Full net claim 1990000 remains in OrbitraVault.",
      },
    },
    {
      intent: {
        id: intentAwaitingId,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        quoteId: "00000000-0000-4000-8000-000000000001",
        policyId: "00000000-0000-4000-8000-000000000002",
        proposerId: FIXTURE_IDS.orgId,
        nonce: FIXTURE_IDS.zeroHash,
        digest: "0x0000000000000000000000000000000000000000000000000000000000000007",
        deadline: "2026-12-18T12:02:00Z",
        status: "AWAITING_APPROVAL",
        revision: 2,
      },
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: FIXTURE_IDS.usdcStellarAsset,
      destinationAsset: FIXTURE_IDS.usdcSepoliaAsset,
      sourceGross: "10000000",
      actualFee: "0",
      actualCredit: "0",
      claimRemaining: "0",
      beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
      action: "REFERENCE_DEPOSIT",
      summary: "Pending admin approval: 1.0000000 USDC outbound via CCTP V2.",
      timeline: [
        makeTransition(intentAwaitingId, "proposal", "NONE", "DRAFT", "MEMBER", "orbitra.proposal.draft.v1", 1),
        makeTransition(intentAwaitingId, "proposal", "DRAFT", "AWAITING_APPROVAL", "ENGINE", "orbitra.proposal.evaluated.v1", 2),
      ],
      receipt: null,
      recovery: {
        claims: [],
        mayRetry: false,
        mayReclaim: false,
        reason: "Intent has not reached destination vault funding.",
      },
    },
    {
      intent: {
        id: intentUnknownId,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        quoteId: "00000000-0000-4000-8000-000000000001",
        policyId: "00000000-0000-4000-8000-000000000002",
        proposerId: FIXTURE_IDS.orgId,
        nonce: FIXTURE_IDS.zeroHash,
        digest: "0x0000000000000000000000000000000000000000000000000000000000000006",
        deadline: "2026-12-18T12:02:00Z",
        status: "SUBMISSION_UNKNOWN",
        revision: 6,
      },
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: FIXTURE_IDS.usdcStellarAsset,
      destinationAsset: FIXTURE_IDS.usdcSepoliaAsset,
      sourceGross: "10000000",
      actualFee: "0",
      actualCredit: "0",
      claimRemaining: "0",
      beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
      action: "REFERENCE_DEPOSIT",
      summary: "Fixture unknown: broadcast lease recorded without confirmed response. Do not resend.",
      timeline: [
        makeTransition(intentUnknownId, "proposal", "NONE", "DRAFT", "MEMBER", "orbitra.proposal.draft.v1", 1),
        makeTransition(intentUnknownId, "proposal", "DRAFT", "AWAITING_APPROVAL", "ENGINE", "orbitra.proposal.evaluated.v1", 2),
        makeTransition(intentUnknownId, "proposal", "AWAITING_APPROVAL", "AUTHORIZED", "ADMIN", "orbitra.proposal.approved.v1", 3),
        makeTransition(intentUnknownId, "reservation", "NONE", "HELD", "CONTRACT", "orbitra.reservation.held.v1", 4),
        makeTransition(intentUnknownId, "source", "NONE", "PREPARED", "OPERATOR", "orbitra.source.prepared.v1", 5),
        makeTransition(intentUnknownId, "source", "PREPARED", "SUBMISSION_UNKNOWN", "OPERATOR", "orbitra.source.unknown.v1", 6),
      ],
      receipt: null,
      recovery: {
        claims: [],
        mayRetry: false,
        mayReclaim: false,
        reason: "Source submission remains unresolved.",
      },
    },
    {
      intent: {
        id: intentPendingId,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        quoteId: "00000000-0000-4000-8000-000000000001",
        policyId: "00000000-0000-4000-8000-000000000002",
        proposerId: FIXTURE_IDS.orgId,
        nonce: FIXTURE_IDS.zeroHash,
        digest: "0x0000000000000000000000000000000000000000000000000000000000000003",
        deadline: "2026-12-18T12:02:00Z",
        status: "DELAYED",
        revision: 6,
      },
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: FIXTURE_IDS.usdcStellarAsset,
      destinationAsset: FIXTURE_IDS.usdcSepoliaAsset,
      sourceGross: "20000000",
      actualFee: "0",
      actualCredit: "0",
      claimRemaining: "0",
      beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
      action: "REFERENCE_DEPOSIT",
      summary: "Fixture delayed: source confirmed; awaiting destination attestation past 30m.",
      timeline: [
        makeTransition(intentPendingId, "proposal", "NONE", "DRAFT", "MEMBER", "orbitra.proposal.draft.v1", 1),
        makeTransition(intentPendingId, "proposal", "DRAFT", "AWAITING_APPROVAL", "ENGINE", "orbitra.proposal.evaluated.v1", 2),
        makeTransition(intentPendingId, "proposal", "AWAITING_APPROVAL", "AUTHORIZED", "ADMIN", "orbitra.proposal.approved.v1", 3),
        makeTransition(intentPendingId, "reservation", "NONE", "HELD", "CONTRACT", "orbitra.reservation.held.v1", 4),
        makeTransition(intentPendingId, "source", "SUBMITTED", "FINALIZED", "INDEXER", "orbitra.source.finalized.v1", 5),
        makeTransition(intentPendingId, "delivery", "PENDING", "DELAYED", "CLOCK", "orbitra.delivery.delayed.v1", 6),
      ],
      receipt: null,
      recovery: {
        claims: [],
        mayRetry: false,
        mayReclaim: false,
        reason: "Delivery delayed; destination vault has not been funded.",
      },
    },
    {
      intent: {
        id: intentReclaimedId,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        quoteId: "00000000-0000-4000-8000-000000000001",
        policyId: "00000000-0000-4000-8000-000000000002",
        proposerId: FIXTURE_IDS.orgId,
        nonce: FIXTURE_IDS.zeroHash,
        digest: "0x0000000000000000000000000000000000000000000000000000000000000005",
        deadline: "2026-12-18T12:02:00Z",
        status: "RECLAIMED",
        revision: 9,
      },
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: FIXTURE_IDS.usdcStellarAsset,
      destinationAsset: FIXTURE_IDS.usdcSepoliaAsset,
      sourceGross: "20000000",
      actualFee: "10000",
      actualCredit: "1990000",
      claimRemaining: "0",
      beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
      action: "REFERENCE_DEPOSIT",
      summary: "Fixture reclaimed: 1.990000 USDC paid directly to beneficiary after deposit rejection.",
      timeline: [
        makeTransition(intentReclaimedId, "proposal", "NONE", "DRAFT", "MEMBER", "orbitra.proposal.draft.v1", 1),
        makeTransition(intentReclaimedId, "proposal", "DRAFT", "AWAITING_APPROVAL", "ENGINE", "orbitra.proposal.evaluated.v1", 2),
        makeTransition(intentReclaimedId, "proposal", "AWAITING_APPROVAL", "AUTHORIZED", "ADMIN", "orbitra.proposal.approved.v1", 3),
        makeTransition(intentReclaimedId, "reservation", "NONE", "HELD", "CONTRACT", "orbitra.reservation.held.v1", 4),
        makeTransition(intentReclaimedId, "source", "SUBMITTED", "FINALIZED", "INDEXER", "orbitra.source.finalized.v1", 5),
        makeTransition(intentReclaimedId, "receipt", "NONE", "RECEIVED", "INDEXER", "orbitra.receipt.received.v1", 6),
        makeTransition(intentReclaimedId, "action", "ACTION_PENDING", "ACTION_FAILED", "BENEFICIARY", "orbitra.action.failed.v1", 7),
        makeTransition(intentReclaimedId, "recovery", "FUNDED", "RECOVERABLE", "VAULT", "orbitra.recovery.recoverable.v1", 8),
        makeTransition(intentReclaimedId, "recovery", "RECOVERABLE", "RECLAIMED", "BENEFICIARY", "orbitra.recovery.reclaimed.v1", 9),
      ],
      receipt: {
        id: "00000000-0000-4000-8000-000000000005",
        orgId: FIXTURE_IDS.orgId,
        intentId: intentReclaimedId,
        messageId: "00000000-0000-4000-8000-000000000005",
        txId: "00000000-0000-4000-8000-000000000005",
        asset: FIXTURE_IDS.usdcSepoliaAsset,
        actual: "1990000",
        fee: "10000",
        beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
        observedAt: "2026-12-18T12:00:00Z",
      },
      recovery: {
        claims: [
          {
            id: "00000000-0000-4000-8000-000000000005",
            orgId: FIXTURE_IDS.orgId,
            receiptId: "00000000-0000-4000-8000-000000000005",
            beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
            asset: FIXTURE_IDS.usdcSepoliaAsset,
            funded: "1990000",
            remaining: "0",
            state: "RECLAIMED",
          },
        ],
        mayRetry: false,
        mayReclaim: false,
        reason: "Reclaimed on destination.",
      },
    },
    {
      intent: {
        id: intentDenialId,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        quoteId: "00000000-0000-4000-8000-000000000001",
        policyId: "00000000-0000-4000-8000-000000000002",
        proposerId: FIXTURE_IDS.orgId,
        nonce: FIXTURE_IDS.zeroHash,
        digest: "0x0000000000000000000000000000000000000000000000000000000000000002",
        deadline: "2026-12-18T12:02:00Z",
        status: "DENIED",
        revision: 2,
      },
      route: "cctp-stellar-sepolia-usdc-v1",
      asset: FIXTURE_IDS.usdcStellarAsset,
      destinationAsset: FIXTURE_IDS.usdcSepoliaAsset,
      sourceGross: "40000000",
      actualFee: "0",
      actualCredit: "0",
      claimRemaining: "0",
      beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
      action: "REFERENCE_DEPOSIT",
      summary: "Fixture denial: 4.0000000 USDC exceeded 3.0000000 per-intent policy limit.",
      timeline: [
        makeTransition(intentDenialId, "proposal", "NONE", "DRAFT", "MEMBER", "orbitra.proposal.draft.v1", 1),
        makeTransition(intentDenialId, "proposal", "DRAFT", "DENIED", "ENGINE", "orbitra.proposal.denied.v1", 2),
      ],
      receipt: null,
      recovery: {
        claims: [],
        mayRetry: false,
        mayReclaim: false,
        reason: "Denied before debit.",
      },
    },
  ];

  const isTestnetEnv = process.env.NEXT_PUBLIC_ORBITRA_MODE === "TESTNET";
  return {
    mode: isTestnetEnv ? "TESTNET" : "LOCAL",
    backendReachable: false,
    role: isTestnetEnv ? "PUBLIC" : "ADMIN",
    walletConnected: !isTestnetEnv,
    sessionAuthenticated: !isTestnetEnv,
    activeNetwork: "stellar:testnet",
    activeAddress: isTestnetEnv ? "" : FIXTURE_IDS.stellarAdmin,
    simulatedState: "normal",
    theme: "ember",
    activeTreasuryId: isTestnetEnv ? "" : FIXTURE_IDS.primaryTreasuryId,
    treasuries: isTestnetEnv ? [] : [
      {
        id: FIXTURE_IDS.primaryTreasuryId,
        orgId: FIXTURE_IDS.orgId,
        name: "Fixture USDC Treasury",
        contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4",
        epoch: FIXTURE_IDS.zeroHash,
        paused: false,
        createdAt: "2026-12-18T12:00:00Z",
      },
      {
        id: FIXTURE_IDS.secondaryTreasuryId,
        orgId: FIXTURE_IDS.orgId,
        name: "Fixture ORBLZ Treasury",
        contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM",
        epoch: FIXTURE_IDS.zeroHash,
        paused: true,
        createdAt: "2026-12-18T12:00:00Z",
      },
    ],
    accounts: isTestnetEnv ? [] : [
      {
        id: FIXTURE_IDS.primaryAccountId,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        network: "stellar:testnet",
        address: FIXTURE_IDS.stellarAdmin,
        verifiedAt: "2026-12-18T12:00:00Z",
        enabled: true,
      },
      {
        id: FIXTURE_IDS.sepoliaAccountId,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        network: "eip155:11155111",
        address: FIXTURE_IDS.sepoliaBeneficiary,
        verifiedAt: "2026-12-18T12:00:00Z",
        enabled: true,
      },
    ],
    balances: isTestnetEnv ? [] : [
      {
        observation: {
          id: "00000000-0000-4000-8000-000000000001",
          orgId: FIXTURE_IDS.orgId,
          treasuryId: FIXTURE_IDS.primaryTreasuryId,
          accountId: FIXTURE_IDS.primaryAccountId,
          asset: FIXTURE_IDS.usdcStellarAsset,
          height: "10000000",
          blockHash: FIXTURE_IDS.zeroHash,
          observed: "100000000",
          observedAt: "2026-12-18T12:00:00Z",
        },
        available: "60000000",
        held: "10000000",
        inFlight: "20000000",
        received: "995000",
        stale: false,
      },
      {
        observation: {
          id: "00000000-0000-4000-8000-000000000002",
          orgId: FIXTURE_IDS.orgId,
          treasuryId: FIXTURE_IDS.secondaryTreasuryId,
          accountId: FIXTURE_IDS.primaryAccountId,
          asset: FIXTURE_IDS.orblzAsset,
          height: "10000001",
          blockHash: FIXTURE_IDS.zeroHash,
          observed: "1000000000",
          observedAt: "2026-12-18T12:00:00Z",
        },
        available: "1000000000",
        held: "0",
        inFlight: "0",
        received: "0",
        stale: false,
      },
    ],
    policies: isTestnetEnv ? [] : [
      {
        id: "00000000-0000-4000-8000-000000000002",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        version: 2,
        rules: activePolicyRules,
        digest: "0x0000000000000000000000000000000000000000000000000000000000000002",
        state: "ACTIVE",
      },
      {
        id: "00000000-0000-4000-8000-000000000001",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        version: 1,
        rules: draftPolicyRules,
        digest: FIXTURE_IDS.zeroHash,
        state: "DRAFT",
      },
    ],
    delegations: isTestnetEnv ? [] : [
      {
        id: "00000000-0000-4000-8000-000000000001",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        userId: "00000000-0000-4000-8000-000000000005",
        route: "cctp-stellar-sepolia-usdc-v1",
        asset: FIXTURE_IDS.usdcStellarAsset,
        cap: "10000000",
        expiresAt: "2026-12-28T12:00:00Z",
        revoked: false,
      },
    ],
    proposals: isTestnetEnv ? [] : [
      {
        id: "00000000-0000-4000-8000-000000000001",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        delegationId: "00000000-0000-4000-8000-000000000001",
        quoteId: "00000000-0000-4000-8000-000000000001",
        reason: "Observed 0, target 10000000, deficit 10000000 USDC, fee ceiling 60000, human approval required.",
        snapshot: FIXTURE_IDS.zeroHash,
        target: "10000000",
        createdAt: "2026-12-18T12:00:00Z",
      },
    ],
    quotes: isTestnetEnv ? [] : [
      {
        id: "00000000-0000-4000-8000-000000000001",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        accountId: FIXTURE_IDS.primaryAccountId,
        route: "cctp-stellar-sepolia-usdc-v1",
        asset: FIXTURE_IDS.usdcStellarAsset,
        gross: "10000000",
        beneficiary: FIXTURE_IDS.sepoliaBeneficiary,
        action: "REFERENCE_DEPOSIT",
        destinationAsset: FIXTURE_IDS.usdcSepoliaAsset,
        fee: "50000",
        feeCap: "60000",
        nativeAsset: FIXTURE_IDS.nativeXlm,
        nativeCap: "5000000",
        minimum: "994000",
        expiresAt: "2026-12-18T12:02:00Z",
        snapshot: FIXTURE_IDS.zeroHash,
      },
    ],
    intents: isTestnetEnv ? [] : intents,
    ledger: isTestnetEnv ? [] : [
      {
        id: "00000000-0000-4000-8000-000000000001",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        asset: FIXTURE_IDS.usdcStellarAsset,
        debit: "free",
        credit: "opening",
        amount: "100000000",
        evidenceId: FIXTURE_IDS.zeroHash,
        postingKey: "0x0000000000000000000000000000000000000000000000000000000000000001",
        occurredAt: "2026-12-18T12:00:00Z",
      },
      {
        id: "00000000-0000-4000-8000-000000000002",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        asset: FIXTURE_IDS.usdcSepoliaAsset,
        debit: "deposit",
        credit: "claim",
        amount: "995000",
        evidenceId: FIXTURE_IDS.zeroHash,
        postingKey: "0x0000000000000000000000000000000000000000000000000000000000000002",
        occurredAt: "2026-12-18T12:00:00Z",
      },
      {
        id: "00000000-0000-4000-8000-000000000003",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        asset: FIXTURE_IDS.usdcSepoliaAsset,
        debit: "fees",
        credit: "bridge",
        amount: "5000",
        evidenceId: FIXTURE_IDS.zeroHash,
        postingKey: "0x0000000000000000000000000000000000000000000000000000000000000003",
        occurredAt: "2026-12-18T12:00:00Z",
      },
    ],
    audit: isTestnetEnv ? [] : [
      {
        id: "00000000-0000-4000-8000-000000000001",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        actor: "ADMIN",
        kind: "POLICY_ACTIVATED",
        evidenceId: FIXTURE_IDS.zeroHash,
        previous: FIXTURE_IDS.zeroHash,
        digest: "0x0000000000000000000000000000000000000000000000000000000000000002",
        traceId: "00000000-0000-4000-8000-000000000001",
        occurredAt: "2026-12-18T12:00:00Z",
      },
      {
        id: "00000000-0000-4000-8000-000000000002",
        orgId: FIXTURE_IDS.orgId,
        treasuryId: FIXTURE_IDS.primaryTreasuryId,
        actor: "BENEFICIARY",
        kind: "RECLAIM_EXECUTED",
        evidenceId: FIXTURE_IDS.zeroHash,
        previous: "0x0000000000000000000000000000000000000000000000000000000000000002",
        digest: "0x0000000000000000000000000000000000000000000000000000000000000005",
        traceId: "00000000-0000-4000-8000-000000000002",
        occurredAt: "2026-12-18T12:00:00Z",
      },
    ],
    activePreparation: null,
    pendingGovernanceContext: null,
    unknownTxHashes: {},
    discardedPreparationReason: null,
    toast: null,
    lastError: null,
    lastObservedAt: isTestnetEnv ? "" : "2026-12-18T12:00:00Z",
    load: { status: isTestnetEnv ? "loading" : "ready", failed: [], forbidden: [] },
  };
}

function randomBytes32Hex(): string {
  if (typeof globalThis.crypto?.getRandomValues === "function") {
    const buf = new Uint8Array(32);
    globalThis.crypto.getRandomValues(buf);
    let hex = "0x";
    for (let i = 0; i < buf.length; i++) {
      hex += buf[i].toString(16).padStart(2, "0");
    }
    return hex;
  }
  return "0x" + Date.now().toString(16).padStart(64, "0");
}

function defaultTreasuryRoute(asset: string): RouteId {
  if (asset.startsWith("eip155:11155111/")) {
    return "cctp-sepolia-stellar-usdc-v1";
  }
  if (asset.includes("ORBLZ")) {
    return "oft-stellar-sepolia-orblz-v1";
  }
  if (asset.includes("ORBAX")) {
    return "its-stellar-sepolia-orbax-v1";
  }
  return "cctp-stellar-sepolia-usdc-v1";
}

function destAssetForRoute(route: RouteId): string {
  if (route === "cctp-sepolia-stellar-usdc-v1") {
    return FIXTURE_IDS.usdcStellarAsset;
  }
  if (route === "oft-stellar-sepolia-orblz-v1") {
    return "eip155:11155111/erc20/0x1607b2D4711bDf78B1A7566FE62d69B2d181Ad96";
  }
  if (route === "its-stellar-sepolia-orbax-v1") {
    return "eip155:11155111/erc20/0x2f8019418101851d400B7dF352040E9d65F81D0b";
  }
  return FIXTURE_IDS.usdcSepoliaAsset;
}

// Follows `next` to END so report exports are never silently one page.
export async function allPages<T>(
  fetchPage: (cursor?: string) => Promise<{ items: T[]; next: string }>
): Promise<{ items: T[] }> {
  const items: T[] = [];
  let cursor: string | undefined;
  for (;;) {
    const page = await fetchPage(cursor);
    items.push(...page.items);
    if (!page.next || page.next === "END") return { items };
    if (page.next === cursor) throw new Error("Pagination cursor did not advance.");
    cursor = page.next;
  }
}

export function buildReportSnapshot(state: WorkspaceState): Report {
  const treasuryLedger = state.ledger.filter((e) => e.treasuryId === state.activeTreasuryId);
  const treasuryAudit = state.audit.filter((e) => e.treasuryId === state.activeTreasuryId);
  return {
    asOf: state.lastObservedAt,
    ledger: treasuryLedger,
    audit: treasuryAudit,
    next: [...(state.load?.failed ?? []), ...(state.load?.forbidden ?? [])].some(
      (s) => s === "ledger" || s === "audit events"
    )
      ? "INCOMPLETE"
      : "END",
  };
}

export interface TreasuryContextValue {
  state: WorkspaceState;
  activeTreasury: Treasury | null;
  guard: (operation: OperationId, options?: ActionGuardOptions) => ActionGuardResult;
  setRole: (role: Role) => void;
  setWalletConnected: (connected: boolean) => void;
  setActiveNetwork: (network: NetworkId) => void;
  setSimulatedState: (sim: "normal" | ScreenStateKey) => void;
  setTheme: (theme: "ember" | "light") => void;
  switchTreasury: (treasuryId: string) => void;
  refreshObservations: () => void;
  clearToast: () => void;
  setToast: (message: string) => void;
  verifyChallenge: (walletAddress: string, kind: "SEP10" | "SIWE") => ActionGuardResult;
  createTreasuryDraft: (name: string, admins: string[], operators: string[]) => ActionGuardResult;
  createTreasuryDraftAsync: (name: string, admins: string[], operators: string[]) => Promise<ActionGuardResult>;
  linkAccountAddress: (address: string, network: NetworkId) => ActionGuardResult;
  linkAccountAddressAsync: (address: string, network: NetworkId) => Promise<ActionGuardResult>;
  unlinkAccountAddress: (accountId: string, reason: string) => ActionGuardResult;
  createPolicyDraft: (rules: Rules) => ActionGuardResult;
  createPolicyDraftAsync: (rules: Rules) => Promise<ActionGuardResult>;
  simulatePolicyRules: (policyId: string, gross: string) => { guard: ActionGuardResult; decision?: Decision };
  preparePolicyPhase: (policyId: string, phase: "ACTIVATE" | "REVOKE") => ActionGuardResult;
  grantDelegation: (userId: string, route: RouteId, asset: string, cap: string, expiresAt: string) => ActionGuardResult;
  revokeDelegation: (delegationId: string) => ActionGuardResult;
  generateAgentProposal: (delegationId: string, accountId: string, beneficiary: string, target: string) => ActionGuardResult;
  requestQuote: (route: RouteId, accountId: string, asset: string, gross: string, beneficiary: string, action: Action) => { guard: ActionGuardResult; quote?: Quote };
  createTransferIntent: (quoteId: string, policyId: string) => { guard: ActionGuardResult; intentId?: string };
  evaluateTransferIntent: (intentId: string) => { guard: ActionGuardResult; decision?: Decision };
  prepareIntentOperation: (intentId: string, phase: Phase, approveDecision?: boolean) => ActionGuardResult;
  cancelTransferIntent: (intentId: string, reason: string) => ActionGuardResult;
  /** D-079(c): sign `reserve` as the proposer. Resolves to the message to show. */
  authorizeReserve: (intentId: string) => Promise<string>;
  toggleTreasuryPause: (pause: boolean) => ActionGuardResult;
  signPreparedOperation: () => void;
  rejectPreparedOperation: () => void;
  connectBrowserWallet: (preferredKind?: "SEP10" | "SIWE") => Promise<ActionGuardResult>;
  issueWalletChallenge: (
    walletAddress: string,
    kind: "SEP10" | "SIWE",
    orgId?: string
  ) => Promise<{ guard: ActionGuardResult; challengeId?: string; payload?: string }>;
  verifyWalletSession: (
    walletAddress: string,
    kind: "SEP10" | "SIWE",
    challengeId?: string,
    challengePayload?: string
  ) => Promise<ActionGuardResult>;
  signAndBroadcastPrepared: (
    prepared: Prepared,
    helpers?: { onProgress?: (statusText: string) => void }
  ) => Promise<{ outcome: "CONFIRMED" | "UNKNOWN"; txHash: string }>;
  submitPreparedReferenceToApi: (payload: {
    preparationId: string;
    network: NetworkId;
    txHash: string;
  }) => Promise<void>;
  recordUnknownSubmission: (info: {
    preparationId: string;
    txHash: string;
    message: string;
  }) => void;
  confirmPreparedWithWallet: (result: SubmitReferenceResult) => void;
  getSessionClient: () => OrbitraSessionClient | null;
  refreshWorkspace: (treasuryId?: string) => Promise<void>;
  /** Re-read the workspace only when the server's copy of this intent has moved. */
  refreshIfIntentChanged: (intentId: string, status: IntentStatus, revision: number) => Promise<void>;
  walletController: OrbitraWalletController | null;
  walletPickerOpen: boolean;
  openWalletPicker: () => void;
  closeWalletPicker: () => void;
  signOutSession: () => void;
  resetFixtures: () => void;
}

const TreasuryContext = createContext<TreasuryContextValue | null>(null);

export function useTreasury(): TreasuryContextValue {
  const ctx = useContext(TreasuryContext);
  if (!ctx) {
    throw new Error("useTreasury must be used inside TreasuryProvider.");
  }
  return ctx;
}

const STORAGE_KEY = "orbitra.local.workspace.v1";

const API_UNREACHABLE: ActionGuardResult = {
  allowed: false,
  stateKey: "error",
  errorCode: "DEPENDENCY_UNAVAILABLE",
  reason: "The Orbitra service could not be reached. You are not signed in.",
  nextStep: "Check Service status, then reload this page and try again.",
};

export function TreasuryProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<WorkspaceState>(() => createInitialWorkspaceState());
  const [hydrated, setHydrated] = useState(false);
  const [walletController, setWalletController] = useState<OrbitraWalletController | null>(null);
  const [walletPickerOpen, setWalletPickerOpen] = useState(false);
  const openWalletPicker = useCallback(() => setWalletPickerOpen(true), []);
  const closeWalletPicker = useCallback(() => setWalletPickerOpen(false), []);
  const sessionClientRef = useRef<OrbitraSessionClient | null>(null);

  useEffect(() => {
    const ctrl = getSharedWalletController();
    setWalletController(ctrl);
    let hadScope = Boolean(ctrl.getSnapshot().activeScope);
    const syncScope = (
      scope: ReturnType<OrbitraWalletController["getSnapshot"]>["activeScope"],
      lastErrMsg?: string
    ) => {
      if (scope) {
        hadScope = true;
        setState((prev) => {
          if (
            prev.walletConnected === scope.networkMatched &&
            prev.activeNetwork === scope.networkId &&
            prev.activeAddress === scope.address
          ) {
            return prev;
          }
          return {
            ...prev,
            walletConnected: scope.networkMatched,
            activeNetwork: scope.networkId,
            activeAddress: scope.address,
            ...(signerReplaced(prev.activePreparation, prev.activeAddress, scope.address)
              ? { activePreparation: null, pendingGovernanceContext: null }
              : {}),
            toast: lastErrMsg ?? prev.toast,
          };
        });
      } else if (hadScope) {
        hadScope = false;
        setState((prev) => ({
          ...prev,
          walletConnected: false,
          activePreparation: null,
          toast: lastErrMsg ?? prev.toast,
        }));
      }
    };
    const initialSnap = ctrl.getSnapshot();
    if (initialSnap.activeScope) {
      syncScope(initialSnap.activeScope, initialSnap.lastError?.message);
    }
    const unsub = ctrl.subscribe((snap) => {
      syncScope(snap.activeScope, snap.lastError?.message);
    });
    void ensureSharedWalletInitialized();
    return () => {
      unsub();
    };
  }, []);

  const getSessionClient = useCallback((): OrbitraSessionClient | null => {
    if (typeof window === "undefined") {
      return null;
    }
    if (!sessionClientRef.current) {
      sessionClientRef.current = new OrbitraSessionClient({
        baseUrl: window.location.origin,
        origin: window.location.origin,
        storage: window.sessionStorage,
        onSessionExpired: () => {
          setState((prev) => ({
            ...prev,
            sessionAuthenticated: false,
            activePreparation: null,
            ...(prev.mode === "TESTNET" ? SIGNED_OUT : {}),
            toast: SCREEN_STATES.disconnected,
          }));
        },
      });
    }
    return sessionClientRef.current;
  }, []);

  useEffect(() => {
    try {
      if (process.env.NEXT_PUBLIC_ORBITRA_MODE === "TESTNET") {
        window.sessionStorage.removeItem(STORAGE_KEY);
        return;
      }
      const saved = window.sessionStorage.getItem(STORAGE_KEY);
      if (saved) {
        const parsed = JSON.parse(saved) as Partial<WorkspaceState>;
        if (
          parsed &&
          parsed.mode === "LOCAL" &&
          Array.isArray(parsed.treasuries)
        ) {
          const normalizedTheme = parsed.theme === "light" ? "light" : "ember";
          setState((prev) => ({
            ...prev,
            ...parsed,
            mode: "LOCAL",
            backendReachable: Boolean(parsed.backendReachable),
            unknownTxHashes: parsed.unknownTxHashes ?? {},
            discardedPreparationReason: parsed.discardedPreparationReason ?? null,
            theme: normalizedTheme,
          }));
        }
      }
    } catch {
      // Ignore invalid local storage state and keep deterministic fixtures
    } finally {
      setHydrated(true);
    }
  }, []);

  const hydrateRun = useRef(0);
  const hydrateWorkspaceFromApi = useCallback(
    async (client: OrbitraSessionClient, treasuryHint?: string) => {
      const run = ++hydrateRun.current;
      const failed: string[] = [];
      const forbidden: string[] = [];
      /** Items, or null when the read failed; the section is then named on screen. */
      const read = async <T,>(section: string, page: Promise<{ items: T[] }>): Promise<T[] | null> => {
        try {
          return (await page).items;
        } catch (err) {
          (err instanceof SessionError && err.status === 403 ? forbidden : failed).push(section);
          return null;
        }
      };
      try {
        const [routes, liveTreasuries] = await Promise.all([
          read("routes", client.listRoutes(undefined, 100)),
          read("treasuries", client.listTreasuries(undefined, 100)),
        ]);
        if (run !== hydrateRun.current) return;
        if (!liveTreasuries) {
          setState((prev) => ({
            ...prev,
            load: { status: prev.treasuries.length > 0 ? "ready" : "error", failed, forbidden },
          }));
          return;
        }
        let selectedTreasuryId = "";
        const hint = treasuryHint || window.sessionStorage.getItem(LAST_TREASURY_STORAGE_KEY);
        if (hint && liveTreasuries.some((t) => t.id === hint)) {
          selectedTreasuryId = hint;
        } else if (liveTreasuries.length > 0) {
          selectedTreasuryId = liveTreasuries[0].id;
        }

        if (!selectedTreasuryId) {
          setState((prev) => ({
            ...prev,
            routesCatalog: routes?.length ? routes : prev.routesCatalog,
            treasuries: liveTreasuries,
            lastObservedAt: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
            load: { status: "ready", failed, forbidden },
          }));
          return;
        }

        const [accounts, balances, policies, delegations, proposals, intents, ledger, audit] = await Promise.all([
          read("accounts", client.listAccounts(selectedTreasuryId, undefined, 100)),
          read("balances", client.listBalances(selectedTreasuryId, undefined, 100)),
          read("policies", client.listPolicies(selectedTreasuryId, undefined, 100)),
          read("delegations", client.listDelegations(selectedTreasuryId, undefined, 100)),
          read("agent proposals", client.listAgentProposals(selectedTreasuryId, undefined, 100)),
          read("transfers", client.listIntents(selectedTreasuryId, undefined, 25)),
          read("ledger", allPages((cursor) => client.listLedger(selectedTreasuryId, cursor, 100))),
          read("audit events", allPages((cursor) => client.listAuditEvents(selectedTreasuryId, cursor, 100))),
        ]);

        const defaultPolicy =
          policies?.find((p) => p.state === "ACTIVE") ?? policies?.[0] ?? null;

        const bundles: IntentBundle[] = await Promise.all(
          (intents ?? []).map(async (intent) => {
            const [tlRes, rcptRes, recRes] = await Promise.all([
              client.fetchTimeline(intent.id).catch(() => ({ items: [] as Transition[], next: "END" })),
              client.fetchReceipt(intent.id).catch(() => {
                if (!failed.includes("receipts")) failed.push("receipts");
                return null;
              }),
              client.getRecovery(intent.id).catch(() => ({
                claims: [],
                mayRetry: false,
                mayReclaim: false,
                reason: "Recovery unavailable.",
              })),
            ]);
            const pol = policies?.find((p) => p.id === intent.policyId) ?? defaultPolicy;
            const receipt =
              rcptRes && rcptRes.status === 200 && "actual" in rcptRes.body
                ? rcptRes.body
                : null;
            const route = pol?.rules.routes[0] ?? defaultTreasuryRoute(pol?.rules.asset ?? "");
            const asset = pol?.rules.asset ?? FIXTURE_IDS.usdcStellarAsset;
            // The Intent record carries no amount or beneficiary. Only a receipt or an unambiguous policy can supply one.
            // A recovery claim names who it pays, so it wins over receipt and policy.
            const beneficiary =
              recRes.claims[0]?.beneficiary ?? receipt?.beneficiary ?? (pol?.rules.beneficiaries.length === 1 ? pol.rules.beneficiaries[0] : "");
            const action = pol?.rules.actions[0] ?? "REFERENCE_DEPOSIT";
            const totalRemaining = recRes.claims
              .reduce((acc, c) => acc + BigInt(c.remaining || "0"), BigInt(0))
              .toString();
            return {
              intent,
              route,
              asset,
              destinationAsset: destAssetForRoute(route),
              sourceGross: "",
              actualFee: receipt?.fee ?? "0",
              actualCredit: receipt?.actual ?? "0",
              claimRemaining: totalRemaining,
              beneficiary,
              action,
              summary: `Live intent ${intent.status} (${intent.digest.slice(0, 12)}...).`,
              timeline: tlRes.items,
              receipt,
              recovery: recRes,
            };
          })
        );

        if (run !== hydrateRun.current) return;
        setState((prev) => {
          // A failed section keeps its last known records, but never another treasury's.
          const same = prev.activeTreasuryId === selectedTreasuryId;
          return {
            ...prev,
            routesCatalog: routes?.length ? routes : prev.routesCatalog,
            activeTreasuryId: selectedTreasuryId,
            treasuries: liveTreasuries,
            accounts: accounts ?? (same ? prev.accounts : []),
            balances: balances ?? (same ? prev.balances : []),
            policies: policies ?? (same ? prev.policies : []),
            delegations: delegations ?? (same ? prev.delegations : []),
            proposals: proposals ?? (same ? prev.proposals : []),
            intents: intents
              ? bundles.map((b) => {
                  const quote = prev.quotes.find((q) => q.id === b.intent.quoteId) ?? storedQuote(browserStorage(), b.intent.quoteId);
                  return quote && quote.treasuryId === b.intent.treasuryId
                    ? { ...b, quoteExpiresAt: quote.expiresAt, route: quote.route, asset: quote.asset, destinationAsset: quote.destinationAsset, sourceGross: quote.gross, beneficiary: quote.beneficiary, action: quote.action }
                    : b;
                })
              : same ? prev.intents : [],
            ledger: ledger ?? (same ? prev.ledger : []),
            audit: audit ?? (same ? prev.audit : []),
            lastObservedAt: failed.length ? prev.lastObservedAt : new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
            load: { status: "ready", failed, forbidden },
          };
        });
      } catch {
        if (run === hydrateRun.current) {
          setState((prev) => ({ ...prev, load: { status: "error", failed, forbidden } }));
        }
      }
    },
    []
  );

  useEffect(() => {
    if (!hydrated || typeof window === "undefined" || typeof document === "undefined") {
      return;
    }
    let cancelled = false;
    void (async () => {
      try {
        let apiConfigured =
          document.documentElement.getAttribute("data-orbitra-api") === "configured";
        let runtimeMode = document.documentElement.getAttribute("data-orbitra-mode");
        const hasLocalMeta = Boolean(window.sessionStorage.getItem(SESSION_STORAGE_KEY));
        let hasSessionCookie: boolean | undefined;
        if (!apiConfigured || !hasLocalMeta) {
          const rtRes = await window
            .fetch("/api/runtime", { credentials: "same-origin", cache: "no-store" })
            .catch(() => null);
          if (cancelled || !rtRes || !rtRes.ok) {
            return;
          }
          const rt = (await rtRes.json().catch(() => null)) as
            | { mode?: "LOCAL" | "TESTNET"; apiConfigured?: boolean; hasSessionCookie?: boolean }
            | null;
          if (cancelled || !rt) {
            return;
          }
          apiConfigured = Boolean(rt.apiConfigured);
          hasSessionCookie = rt.hasSessionCookie;
          if (rt.mode) {
            runtimeMode = rt.mode;
          }
        }
        if (!apiConfigured) {
          return;
        }
        const client = getSessionClient();
        if (!client) {
          return;
        }
        const caps = await client.listCapabilities();
        if (cancelled) {
          return;
        }
        const shouldProbeMe = hasLocalMeta || hasSessionCookie !== false;
        const restored = shouldProbeMe
          ? await restoreIntentAfterReload(client, window.sessionStorage, {
              stopOnRecoverable: true,
            })
          : {
              identity: null,
              pending: loadPendingIntentSnapshot(window.sessionStorage),
              snapshot: null,
              message: SCREEN_STATES.disconnected,
            };
        if (cancelled) {
          return;
        }
        const isLiveTestnet = caps.mode === "TESTNET" || runtimeMode === "TESTNET";
        const liveWalletScope = getSharedWalletController().getSnapshot().activeScope;
        setState((prev) => ({
          ...prev,
          mode: isLiveTestnet ? "TESTNET" : prev.mode,
          backendReachable: true,
          role: restored.identity
            ? restored.identity.user.role
            : isLiveTestnet
              ? "PUBLIC"
              : prev.role,
          activeAddress: liveWalletScope?.address
            ? liveWalletScope.address
            : restored.identity
              ? restored.identity.user.wallet
              : isLiveTestnet
                ? ""
                : prev.activeAddress,
          activeNetwork: liveWalletScope?.networkId
            ? liveWalletScope.networkId
            : prev.activeNetwork,
          walletConnected: liveWalletScope
            ? liveWalletScope.networkMatched
            : restored.identity
              ? true
              : isLiveTestnet
                ? false
                : prev.walletConnected,
          sessionAuthenticated: restored.identity
            ? true
            : isLiveTestnet
              ? false
              : prev.sessionAuthenticated,
          treasuries: isLiveTestnet && !restored.identity ? [] : prev.treasuries,
          accounts: isLiveTestnet && !restored.identity ? [] : prev.accounts,
          balances: isLiveTestnet && !restored.identity ? [] : prev.balances,
          policies: isLiveTestnet && !restored.identity ? [] : prev.policies,
          delegations: isLiveTestnet && !restored.identity ? [] : prev.delegations,
          proposals: isLiveTestnet && !restored.identity ? [] : prev.proposals,
          quotes: isLiveTestnet && !restored.identity ? [] : prev.quotes,
          intents: isLiveTestnet && !restored.identity ? [] : prev.intents,
          ledger: isLiveTestnet && !restored.identity ? [] : prev.ledger,
          audit: isLiveTestnet && !restored.identity ? [] : prev.audit,
          toast: restored.pending ? restored.message : prev.toast,
          load: restored.identity ? prev.load : { status: "ready", failed: [], forbidden: [] },
        }));
        if (restored.identity) {
          await hydrateWorkspaceFromApi(client, restored.pending?.treasuryId);
        }
      } catch {
        // Preserve offline LOCAL workspace gracefully when API probe is unavailable
      } finally {
        // Still loading here means the API never answered or is not configured.
        if (!cancelled) {
          setState((prev) => (prev.load.status === "loading" ? { ...prev, load: { ...prev.load, status: "error" } } : prev));
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [hydrated, getSessionClient, hydrateWorkspaceFromApi]);

  useEffect(() => {
    if (typeof window === "undefined") {
      return;
    }
    const evmProvider = (window as unknown as { ethereum?: Eip1193Provider }).ethereum;
    return subscribeWalletEvents(evmProvider, {
      onDiscardUnsigned: (reason) => {
        setState((prev) => ({
          ...prev,
          activePreparation: null,
          pendingGovernanceContext: null,
          discardedPreparationReason: reason,
          toast: reason,
        }));
      },
    });
  }, []);

  useEffect(() => {
    if (!hydrated || typeof window === "undefined") {
      return;
    }
    if (state.mode === "TESTNET" || process.env.NEXT_PUBLIC_ORBITRA_MODE === "TESTNET") {
      try {
        window.sessionStorage.removeItem(STORAGE_KEY);
      } catch {
        // Ignore storage cleanup errors
      }
      return;
    }
    try {
      window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
      // Ignore storage quota issues
    }
  }, [state, hydrated]);

  useEffect(() => {
    if (typeof window === "undefined") {
      return;
    }
    try {
      const saved = window.localStorage.getItem("orbitra-hero-light");
      const next = saved === "light" ? "light" : "ember";
      setState((prev) => (prev.theme === next ? prev : { ...prev, theme: next }));
      document.documentElement.setAttribute("data-theme", next);
    } catch {
      /* Ignore storage unavailable */
    }
    const onThemeChange = (event: Event) => {
      const detail = (event as CustomEvent<string>).detail;
      const next = detail === "light" ? "light" : "ember";
      setState((prev) => (prev.theme === next ? prev : { ...prev, theme: next }));
    };
    window.addEventListener("orbitra-theme-change", onThemeChange);
    return () => window.removeEventListener("orbitra-theme-change", onThemeChange);
  }, []);

  useEffect(() => {
    if (typeof document === "undefined" || !hydrated) {
      return;
    }
    const next = state.theme === "light" ? "light" : "ember";
    document.documentElement.setAttribute("data-theme", next);
  }, [state.theme, hydrated]);

  const activeTreasury = useMemo(
    () => state.treasuries.find((t) => t.id === state.activeTreasuryId) ?? null,
    [state.treasuries, state.activeTreasuryId]
  );

  const guard = useCallback(
    (operation: OperationId, options?: ActionGuardOptions): ActionGuardResult => {
      return evaluateActionGuard(
        {
          role: state.role,
          walletConnected: state.walletConnected,
          sessionAuthenticated: state.sessionAuthenticated,
          activeNetwork: state.activeNetwork,
          treasuryPaused: activeTreasury?.paused ?? false,
          simulatedState: state.simulatedState,
        },
        operation,
        options
      );
    },
    [state.role, state.walletConnected, state.sessionAuthenticated, state.activeNetwork, activeTreasury, state.simulatedState]
  );

  const setRole = useCallback((role: Role) => {
    setState((prev) => ({
      ...prev,
      role,
      sessionAuthenticated: role !== "PUBLIC" && prev.walletConnected,
      activePreparation: null,
      lastError: null,
    }));
  }, []);

  const setWalletConnected = useCallback(
    (connected: boolean) => {
      if (!connected) {
        setState((prev) => ({
          ...prev,
          walletConnected: false,
          sessionAuthenticated: false,
          activePreparation: null,
          toast: TOAST_COPY.disconnected,
        }));
        return;
      }
      if (typeof window !== "undefined") {
        const w = window as unknown as {
          freighterApi?: FreighterLikeProvider;
          ethereum?: Eip1193Provider;
        };
        if (state.mode === "TESTNET" || Boolean(w.freighterApi || w.ethereum)) {
          void (async () => {
            const kind: "SEP10" | "SIWE" =
              state.activeNetwork === "eip155:11155111" ? "SIWE" : "SEP10";
            try {
              const res =
                kind === "SEP10"
                  ? await connectStellarWallet()
                  : await connectEvmWallet();
              setState((prev) => ({
                ...prev,
                walletConnected: true,
                sessionAuthenticated: prev.role !== "PUBLIC",
                activeNetwork: res.network,
                activeAddress: res.address,
                activePreparation: null,
                discardedPreparationReason: null,
                toast: `Connected ${res.address} via browser wallet.`,
              }));
            } catch (err) {
              if (err instanceof WalletError && err.code === "WALLET_UNAVAILABLE" && state.mode === "LOCAL") {
                setState((prev) => ({
                  ...prev,
                  walletConnected: true,
                  sessionAuthenticated: prev.role !== "PUBLIC",
                  activePreparation: null,
                  toast: "Local fixture wallet connected.",
                }));
                return;
              }
              const msg =
                err instanceof WalletError ? err.displayMessage : SCREEN_STATES.disconnected;
              setState((prev) => ({
                ...prev,
                walletConnected: false,
                sessionAuthenticated: false,
                toast: msg,
              }));
            }
          })();
          return;
        }
      }
      setState((prev) => ({
        ...prev,
        walletConnected: true,
        sessionAuthenticated: prev.role !== "PUBLIC",
        activePreparation: null,
        toast: prev.toast,
      }));
    },
    [state.activeNetwork, state.mode]
  );

  const setActiveNetwork = useCallback((network: NetworkId) => {
    setState((prev) => ({
      ...prev,
      activeNetwork: network,
      activeAddress:
        network === "eip155:11155111" ? FIXTURE_IDS.sepoliaBeneficiary : FIXTURE_IDS.stellarAdmin,
      // Discard unsigned state on chain change (INV-031 preparation hygiene)
      activePreparation: null,
      pendingGovernanceContext: null,
    }));
  }, []);

  const setSimulatedState = useCallback((simulatedState: "normal" | ScreenStateKey) => {
    setState((prev) => ({
      ...prev,
      simulatedState,
      activePreparation: null,
    }));
  }, []);

  const setTheme = useCallback((theme: "ember" | "light") => {
    const next = theme === "light" ? "light" : "ember";
    if (typeof document !== "undefined") {
      document.documentElement.setAttribute("data-theme", next);
    }
    if (typeof window !== "undefined") {
      try {
        window.localStorage.setItem("orbitra-hero-light", next);
      } catch {
        /* Ignore storage unavailable */
      }
      window.dispatchEvent(new CustomEvent("orbitra-theme-change", { detail: next }));
    }
    setState((prev) => ({ ...prev, theme: next, toast: TOAST_COPY.saved }));
  }, []);

  const clearToast = useCallback(() => {
    setState((prev) => ({ ...prev, toast: null }));
  }, []);

  const setToast = useCallback((message: string) => {
    setState((prev) => ({ ...prev, toast: message }));
  }, []);

  const switchTreasury = useCallback((treasuryId: string) => {
    window.sessionStorage.setItem(LAST_TREASURY_STORAGE_KEY, treasuryId);
    setState((prev) => ({
      ...prev,
      activeTreasuryId: treasuryId,
      activePreparation: null,
      pendingGovernanceContext: null,
      lastError: null,
      lastObservedAt: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    }));
    const client = getSessionClient();
    if (state.backendReachable && state.sessionAuthenticated && client) {
      setState((prev) => ({ ...prev, load: { status: "loading", failed: [], forbidden: [] } }));
      void hydrateWorkspaceFromApi(client, treasuryId);
    }
  }, [getSessionClient, hydrateWorkspaceFromApi, state.backendReachable, state.sessionAuthenticated]);

  const refreshIfIntentChanged = useCallback(
    async (intentId: string, status: IntentStatus, revision: number) => {
      const client = getSessionClient();
      if (!client) return;
      const latest = await client.fetchIntent(intentId).catch(() => null);
      if (latest && (latest.status !== status || latest.revision !== revision)) {
        await hydrateWorkspaceFromApi(client, latest.treasuryId);
      }
    },
    [getSessionClient, hydrateWorkspaceFromApi]
  );

  const refreshObservations = useCallback(() => {
    const client = getSessionClient();
    if (state.backendReachable && state.sessionAuthenticated && client) {
      void hydrateWorkspaceFromApi(client, state.activeTreasuryId);
      return;
    }
    setState((prev) => ({
      ...prev,
      simulatedState: prev.simulatedState === "stale" ? "normal" : prev.simulatedState,
      lastObservedAt: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
      balances: prev.balances.map((b) => ({ ...b, stale: false })),
    }));
  }, [
    getSessionClient,
    hydrateWorkspaceFromApi,
    state.activeTreasuryId,
    state.backendReachable,
    state.sessionAuthenticated,
  ]);

  const verifyChallenge = useCallback((walletAddress: string, kind: "SEP10" | "SIWE"): ActionGuardResult => {
    if (!isValidAddress(walletAddress)) {
      return {
        allowed: false,
        stateKey: "error",
        errorCode: "INVALID_REQUEST",
        reason: "Check the highlighted fields.",
        nextStep: "Enter a valid Stellar StrKey or lowercase EVM address.",
      };
    }
    // Fixture sign-in. On testnet only the API can establish a session.
    if (state.mode === "TESTNET") {
      return API_UNREACHABLE;
    }
    setState((prev) => ({
      ...prev,
      walletConnected: true,
      sessionAuthenticated: true,
      role: prev.role === "PUBLIC" ? "ADMIN" : prev.role,
      activeAddress: walletAddress.trim(),
      activeNetwork: kind === "SIWE" ? "eip155:11155111" : "stellar:testnet",
      simulatedState: prev.simulatedState === "disconnected" ? "normal" : prev.simulatedState,
      toast: TOAST_COPY.recorded,
    }));
    return { allowed: true, reason: "Verified.", nextStep: "Proceed." };
  }, [state.mode]);

  const createTreasuryDraft = useCallback(
    (name: string, admins: string[], operators: string[]): ActionGuardResult => {
      const g = guard("createTreasury", { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
        return g;
      }
      if (!name.trim() || admins.length === 0 || operators.length === 0 || !admins.every(isValidAddress) || !operators.every(isValidAddress)) {
        return {
          allowed: false,
          errorCode: "INVALID_REQUEST",
          reason: "Check the highlighted fields.",
          nextStep: "Provide treasury name and disjoint valid admin/operator addresses.",
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        void (async () => {
          try {
            const prep = await client.createTreasury({
              name: name.trim(),
              admins,
              operators,
            });
            setState((prev) => ({
              ...prev,
              activePreparation: prep,
              pendingGovernanceContext: { kind: "CREATE_TREASURY", targetId: name.trim() },
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Failed to create treasury preparation.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return g;
      }
      const prep: Prepared = {
        id: `00000000-0000-4000-8000-${String(Date.now()).slice(-12).padStart(12, "0")}`,
        phase: "CREATE",
        network: "stellar:testnet",
        signer: state.activeAddress,
        unsigned: "Zml4dHVyZQ==",
        digest: FIXTURE_IDS.zeroHash,
        expiresAt: "2026-12-18T12:02:00Z",
      };
      setState((prev) => ({
        ...prev,
        activePreparation: prep,
        pendingGovernanceContext: { kind: "CREATE_TREASURY", targetId: name.trim() },
      }));
      return g;
    },
    [getSessionClient, guard, state.activeAddress, state.backendReachable, state.sessionAuthenticated]
  );

  const createTreasuryDraftAsync = useCallback(
    async (name: string, admins: string[], operators: string[]): Promise<ActionGuardResult> => {
      const g = guard("createTreasury", { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
        return g;
      }
      if (
        !name.trim() ||
        admins.length === 0 ||
        operators.length === 0 ||
        !admins.every(isValidAddress) ||
        !operators.every(isValidAddress)
      ) {
        return {
          allowed: false,
          errorCode: "INVALID_REQUEST",
          reason: "Check the highlighted fields.",
          nextStep: "Provide treasury name and disjoint valid admin/operator addresses.",
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        try {
          const prep = await client.createTreasury({
            name: name.trim(),
            admins,
            operators,
          });
          setState((prev) => ({
            ...prev,
            activePreparation: prep,
            pendingGovernanceContext: { kind: "CREATE_TREASURY", targetId: name.trim() },
          }));
          return g;
        } catch (err) {
          const msg = err instanceof SessionError ? err.message : "Failed to create treasury preparation.";
          const next = err instanceof SessionError ? err.nextStep : "Review admin/operator addresses and retry.";
          setState((prev) => ({ ...prev, toast: msg }));
          return {
            allowed: false,
            errorCode: "INVALID_REQUEST",
            reason: msg,
            nextStep: next,
          };
        }
      }
      return createTreasuryDraft(name, admins, operators);
    },
    [createTreasuryDraft, getSessionClient, guard, state.backendReachable, state.sessionAuthenticated]
  );

  const linkAccountAddressAsync = useCallback(
    async (address: string, network: NetworkId): Promise<ActionGuardResult> => {
      const g = guard("linkAccount", { expectedNetwork: network });
      if (!g.allowed) {
        return g;
      }
      if (!isValidAddress(address)) {
        return {
          allowed: false,
          errorCode: "INVALID_REQUEST",
          reason: "Check the highlighted fields.",
          nextStep: "Enter a valid Stellar G/C address or lowercase 0x EVM address.",
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const treasuryId = state.activeTreasuryId;
        const orgId = client.getCurrentIdentity()?.user.orgId ?? FIXTURE_IDS.orgId;
        try {
          let binding: AccountBinding;
          if (network === "eip155:11155111") {
            const eth = (window as unknown as { ethereum?: Eip1193Provider }).ethereum;
            if (!eth) {
              throw new WalletError(
                "WALLET_UNAVAILABLE",
                SCREEN_STATES.disconnected,
                "Connect an EIP-1193 wallet on Sepolia to prove account ownership."
              );
            }
            binding = await client.bindSepoliaAccountWithSiwe({
              treasuryId,
              orgId,
              address: address.trim(),
              chainId: "0xaa36a7",
              signSiweChallenge: async (payload) => {
                const messageUtf8 = decodeBase64Utf8(payload) ?? payload;
                const scope = walletController?.getSnapshot().activeScope;
                if (walletController && scope?.ecosystem === "evm" && scope.networkMatched) {
                  const res = await walletController.signEvmPersonalMessage(messageUtf8);
                  return res.signature;
                }
                const sig = await eth.request({
                  method: "personal_sign",
                  params: [messageUtf8, address.trim()],
                });
                return String(sig ?? "");
              },
            });
          } else {
            const ch = await client.requestLinkAccountChallenge(treasuryId, {
              orgId,
              wallet: address.trim(),
              kind: "SEP10",
            });
            const freighter = (
              window as unknown as {
                freighterApi?: FreighterLikeProvider & {
                  signMessage?: (
                    msg: string,
                    opts?: { address?: string; networkPassphrase?: string }
                  ) => Promise<{ signedMessage?: string; error?: string } | string>;
                };
              }
            ).freighterApi;
            let sig = "";
            // Right after a page load the saved wallet is still being restored; wait, or there is nothing to sign with.
            await ensureSharedWalletInitialized();
            const ctrlScope = walletController?.getSnapshot().activeScope;
            if (walletController && ctrlScope?.ecosystem === "stellar" && ctrlScope.networkMatched) {
              const res = await walletController.signStellarXdr(
                ch.payload,
                "Test SDF Network ; September 2015"
              );
              sig = res.signedTxXdr;
            } else if (freighter?.signMessage) {
              const res = await freighter.signMessage(ch.payload, {
                address: address.trim(),
                networkPassphrase: "Test SDF Network ; September 2015",
              });
              sig = typeof res === "string" ? res : res.signedMessage ?? "";
            } else if (freighter?.signTransaction) {
              const res = await freighter.signTransaction(ch.payload, {
                address: address.trim(),
                networkPassphrase: "Test SDF Network ; September 2015",
              });
              sig = typeof res === "string" ? res : res.signedTxXdr ?? "";
            }
            if (!sig) {
              throw new WalletError(
                "USER_REJECTED",
                SCREEN_STATES.rejected,
                "Authorize SEP-10 signature in Varial (formerly Freighter) to link this account."
              );
            }
            binding = await client.linkAccount(treasuryId, {
              address: address.trim(),
              network,
              proof: { challengeId: ch.id, signature: sig },
            });
          }
          setState((prev) => ({
            ...prev,
            accounts: [binding, ...prev.accounts.filter((a) => a.id !== binding.id)],
            toast: TOAST_COPY.recorded,
          }));
          return g;
        } catch (err) {
          const msg =
            err instanceof SessionError
              ? err.message
              : err instanceof WalletError
              ? err.displayMessage
              : "Failed to link account.";
          const errorCode =
            err instanceof SessionError
              ? err.code
              : err instanceof WalletError
              ? err.code
              : "INVALID_PROOF";
          const nextStep =
            err instanceof SessionError
              ? err.nextStep
              : err instanceof WalletError
              ? err.nextStep
              : "Check network and signer.";
          setState((prev) => ({ ...prev, toast: msg }));
          return {
            allowed: false,
            errorCode,
            reason: msg,
            nextStep,
          };
        }
      }
      const newBinding: AccountBinding = {
        id: `00000000-0000-4000-8000-${String(state.accounts.length + 20).padStart(12, "0")}`,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: state.activeTreasuryId,
        network,
        address: address.trim(),
        verifiedAt: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
        enabled: true,
      };
      setState((prev) => ({
        ...prev,
        accounts: [...prev.accounts, newBinding],
        toast: TOAST_COPY.recorded,
      }));
      return g;
    },
    [
      getSessionClient,
      guard,
      state.accounts.length,
      state.activeTreasuryId,
      state.backendReachable,
      state.sessionAuthenticated,
      walletController,
    ]
  );

  const linkAccountAddress = useCallback(
    (address: string, network: NetworkId): ActionGuardResult => {
      const g = guard("linkAccount", { expectedNetwork: network });
      if (!g.allowed) {
        return g;
      }
      if (!isValidAddress(address)) {
        return {
          allowed: false,
          errorCode: "INVALID_REQUEST",
          reason: "Check the highlighted fields.",
          nextStep: "Enter a valid Stellar G/C address or lowercase 0x EVM address.",
        };
      }
      void linkAccountAddressAsync(address, network);
      return g;
    },
    [guard, linkAccountAddressAsync]
  );

  const unlinkAccountAddress = useCallback(
    (accountId: string, reason: string): ActionGuardResult => {
      const g = guard("unlink", { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
        return g;
      }
      if (!reason.trim()) {
        return {
          allowed: false,
          errorCode: "INVALID_REQUEST",
          reason: "Check the highlighted fields.",
          nextStep: "Enter an audit reason before unlinking.",
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const treasuryId = state.activeTreasuryId;
        void (async () => {
          try {
            await client.unlinkAccount(treasuryId, accountId);
            setState((prev) => ({
              ...prev,
              accounts: prev.accounts.map((acc) =>
                acc.id === accountId ? { ...acc, enabled: false } : acc
              ),
              toast: TOAST_COPY.recorded,
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Failed to unlink account.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return g;
      }
      setState((prev) => ({
        ...prev,
        accounts: prev.accounts.map((acc) => (acc.id === accountId ? { ...acc, enabled: false } : acc)),
        toast: TOAST_COPY.recorded,
      }));
      return g;
    },
    [getSessionClient, guard, state.activeTreasuryId, state.backendReachable, state.sessionAuthenticated]
  );

  const createPolicyDraft = useCallback(
    (rules: Rules): ActionGuardResult => {
      const g = guard("createPolicy", { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
        return g;
      }
      const validation = validateRulesOrder(rules);
      if (!validation.valid) {
        return {
          allowed: false,
          errorCode: "INVALID_REQUEST",
          reason: validation.errors.join(" "),
          nextStep: "Edit the highlighted policy rules in native atomic units.",
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const treasuryId = state.activeTreasuryId;
        void (async () => {
          try {
            const created = await client.createPolicy(treasuryId, { rules });
            setState((prev) => ({
              ...prev,
              policies: [created, ...prev.policies.filter((p) => p.id !== created.id)],
              toast: TOAST_COPY.recorded,
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Failed to create policy draft.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return g;
      }
      const nextVersion = Math.max(0, ...state.policies.map((p) => p.version)) + 1;
      const created: PolicyVersion = {
        id: `00000000-0000-4000-8000-${String(nextVersion + 100).padStart(12, "0")}`,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: state.activeTreasuryId,
        version: nextVersion,
        rules,
        digest: FIXTURE_IDS.zeroHash,
        state: "DRAFT",
      };
      setState((prev) => ({
        ...prev,
        policies: [created, ...prev.policies],
        toast: TOAST_COPY.recorded,
      }));
      return g;
    },
    [
      getSessionClient,
      guard,
      state.policies,
      state.activeTreasuryId,
      state.backendReachable,
      state.sessionAuthenticated,
    ]
  );

  const createPolicyDraftAsync = useCallback(
    async (rules: Rules): Promise<ActionGuardResult> => {
      const g = guard("createPolicy", { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
        return g;
      }
      const validation = validateRulesOrder(rules);
      if (!validation.valid) {
        return {
          allowed: false,
          errorCode: "INVALID_REQUEST",
          reason: validation.errors.join(" "),
          nextStep: "Edit the highlighted policy rules in native atomic units.",
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        try {
          const created = await client.createPolicy(state.activeTreasuryId, { rules });
          setState((prev) => ({
            ...prev,
            policies: [created, ...prev.policies.filter((p) => p.id !== created.id)],
            toast: TOAST_COPY.recorded,
          }));
          return {
            allowed: true,
            reason: `Persisted draft policy v${created.version}.`,
            nextStep: "Activate the draft from Spending policies.",
          };
        } catch (err) {
          const msg = err instanceof SessionError ? err.message : "Failed to create policy draft.";
          return {
            allowed: false,
            errorCode: "INVALID_REQUEST",
            reason: msg,
            nextStep: "Review policy limits, approvers, and UTC window, then retry.",
          };
        }
      }
      return createPolicyDraft(rules);
    },
    [createPolicyDraft, getSessionClient, guard, state.activeTreasuryId, state.backendReachable, state.sessionAuthenticated]
  );

  const simulatePolicyRules = useCallback(
    (policyId: string, gross: string): { guard: ActionGuardResult; decision?: Decision } => {
      const g = guard("simulate", { isWrite: false });
      if (!g.allowed) {
        return { guard: g };
      }
      const policy = state.policies.find(
        (p) => p.id === policyId && p.treasuryId === state.activeTreasuryId
      );
      if (!policy) {
        return {
          guard: {
            allowed: false,
            errorCode: "NOT_FOUND",
            reason: "This record is unavailable.",
            nextStep: "Select an existing policy version.",
          },
        };
      }
      const primaryRoute = policy.rules.routes[0];
      if (
        !isPositiveCanonicalAmount(gross) ||
        (primaryRoute ? hasSeventhDigitDust(gross, primaryRoute) : hasSeventhDigitDust(gross))
      ) {
        return {
          guard: g,
          decision: {
            allowed: false,
            reasons: ["INVALID_AMOUNT: Reject seventh-digit dust or non-canonical integer string."],
            snapshot: FIXTURE_IDS.zeroHash,
          },
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const account = state.accounts.find(
          (a) => a.treasuryId === state.activeTreasuryId && a.enabled
        );
        if (account) {
          void (async () => {
            try {
              const decision = await client.simulatePolicy(state.activeTreasuryId, policyId, {
                treasuryId: state.activeTreasuryId,
                accountId: account.id,
                route: policy.rules.routes[0] ?? "cctp-stellar-sepolia-usdc-v1",
                asset: policy.rules.asset,
                gross,
                beneficiary: policy.rules.beneficiaries[0] ?? FIXTURE_IDS.sepoliaBeneficiary,
                action: policy.rules.actions[0] ?? "REFERENCE_DEPOSIT",
              });
              setState((prev) => ({ ...prev, lastSimulationDecision: decision }));
            } catch (err) {
              const msg = err instanceof SessionError ? err.message : "Policy simulation failed.";
              setState((prev) => ({ ...prev, toast: msg }));
            }
          })();
        }
      }
      const grossNum = BigInt(gross);
      const allowed =
        grossNum <= BigInt(policy.rules.perIntent) &&
        grossNum <= BigInt(policy.rules.daily) &&
        grossNum <= BigInt(policy.rules.exposure);
      return {
        guard: g,
        decision: {
          allowed,
          reasons: allowed
            ? ["Simulation preview passed against displayed balances and limits."]
            : ["POLICY_DENIED: Requested gross exceeds policy perIntent, daily, or exposure limit."],
          snapshot: FIXTURE_IDS.zeroHash,
        },
      };
    },
    [
      getSessionClient,
      guard,
      state.accounts,
      state.activeTreasuryId,
      state.backendReachable,
      state.policies,
      state.sessionAuthenticated,
    ]
  );

  const preparePolicyPhase = useCallback(
    (policyId: string, phase: "ACTIVATE" | "REVOKE"): ActionGuardResult => {
      const op: OperationId = phase === "ACTIVATE" ? "activate" : "revokePolicy";
      const g = guard(op, { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
        return g;
      }
      const pol = state.policies.find(
        (p) => p.id === policyId && p.treasuryId === state.activeTreasuryId
      );
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client && pol) {
        void (async () => {
          try {
            const prep =
              phase === "ACTIVATE"
                ? await client.activatePolicy(state.activeTreasuryId, policyId, {
                    digest: pol.digest,
                  })
                : await client.revokePolicy(state.activeTreasuryId, policyId, {
                    digest: pol.digest,
                  });
            setState((prev) => ({
              ...prev,
              activePreparation: prep,
              pendingGovernanceContext: { kind: phase, targetId: policyId },
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Failed to prepare policy phase.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return g;
      }
      const prep: Prepared = {
        id: `00000000-0000-4000-8000-${String(Date.now()).slice(-12).padStart(12, "0")}`,
        phase,
        network: "stellar:testnet",
        signer: state.activeAddress,
        unsigned: "Zml4dHVyZQ==",
        digest: FIXTURE_IDS.zeroHash,
        expiresAt: "2026-12-18T12:02:00Z",
      };
      setState((prev) => ({
        ...prev,
        activePreparation: prep,
        pendingGovernanceContext: { kind: phase, targetId: policyId },
      }));
      return g;
    },
    [
      getSessionClient,
      guard,
      state.activeAddress,
      state.activeTreasuryId,
      state.backendReachable,
      state.policies,
      state.sessionAuthenticated,
    ]
  );

  const grantDelegation = useCallback(
    (userId: string, route: RouteId, asset: string, cap: string, expiresAt: string): ActionGuardResult => {
      const g = guard("delegate", { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
        return g;
      }
      if (!userId.trim() || !isPositiveCanonicalAmount(cap) || !expiresAt.trim()) {
        return {
          allowed: false,
          errorCode: "INVALID_REQUEST",
          reason: "Check the highlighted fields.",
          nextStep: "Specify agent UUID, route, asset, positive atomic cap, and expiry.",
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const treasuryId = state.activeTreasuryId;
        void (async () => {
          try {
            const prep = await client.createDelegation(treasuryId, {
              userId: userId.trim(),
              route,
              asset,
              cap,
              expiresAt,
            });
            setState((prev) => ({
              ...prev,
              activePreparation: prep,
              pendingGovernanceContext: { kind: "DELEGATE", targetId: prep.id },
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Failed to prepare delegation.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return g;
      }
      const prep: Prepared = {
        id: `00000000-0000-4000-8000-${String(Date.now()).slice(-12).padStart(12, "0")}`,
        phase: "DELEGATE",
        network: "stellar:testnet",
        signer: state.activeAddress,
        unsigned: "Zml4dHVyZQ==",
        digest: FIXTURE_IDS.zeroHash,
        expiresAt: "2026-12-18T12:02:00Z",
      };
      const newDel: Delegation = {
        id: `00000000-0000-4000-8000-${String(state.delegations.length + 50).padStart(12, "0")}`,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: state.activeTreasuryId,
        userId: userId.trim(),
        route,
        asset,
        cap,
        expiresAt,
        revoked: false,
      };
      setState((prev) => ({
        ...prev,
        delegations: [newDel, ...prev.delegations],
        activePreparation: prep,
        pendingGovernanceContext: { kind: "DELEGATE", targetId: newDel.id },
      }));
      return g;
    },
    [
      getSessionClient,
      guard,
      state.activeAddress,
      state.activeTreasuryId,
      state.backendReachable,
      state.delegations.length,
      state.sessionAuthenticated,
    ]
  );

  const revokeDelegation = useCallback(
    (delegationId: string): ActionGuardResult => {
      const g = guard("revokeDelegation", { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
        return g;
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const treasuryId = state.activeTreasuryId;
        void (async () => {
          try {
            const prep = await client.revokeDelegation(treasuryId, delegationId);
            setState((prev) => ({
              ...prev,
              activePreparation: prep,
              pendingGovernanceContext: { kind: "REMOVE", targetId: delegationId },
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Failed to prepare revocation.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return g;
      }
      const prep: Prepared = {
        id: `00000000-0000-4000-8000-${String(Date.now()).slice(-12).padStart(12, "0")}`,
        phase: "REMOVE",
        network: "stellar:testnet",
        signer: state.activeAddress,
        unsigned: "Zml4dHVyZQ==",
        digest: FIXTURE_IDS.zeroHash,
        expiresAt: "2026-12-18T12:02:00Z",
      };
      setState((prev) => ({
        ...prev,
        activePreparation: prep,
        pendingGovernanceContext: { kind: "REMOVE", targetId: delegationId },
      }));
      return g;
    },
    [
      getSessionClient,
      guard,
      state.activeAddress,
      state.activeTreasuryId,
      state.backendReachable,
      state.sessionAuthenticated,
    ]
  );

  const generateAgentProposal = useCallback(
    (delegationId: string, accountId: string, beneficiary: string, target: string): ActionGuardResult => {
      const del = state.delegations.find((d) => d.id === delegationId);
      const g = guard("propose", { hasActiveGrant: Boolean(del && !del.revoked) });
      if (!g.allowed) {
        return g;
      }
      if (!del || del.revoked || !isValidAddress(beneficiary) || !isPositiveCanonicalAmount(target)) {
        return {
          allowed: false,
          errorCode: "POLICY_DENIED",
          reason: "Policy prevents this transfer.",
          nextStep: "Ensure active non-revoked delegation, valid beneficiary, and positive target.",
        };
      }
      // No cap check here: `target` is a destination balance, the cap bounds the source amount (server-side).
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const treasuryId = state.activeTreasuryId;
        void (async () => {
          try {
            const prop = await client.proposePlan(treasuryId, {
              delegationId,
              accountId,
              beneficiary,
              target,
            });
            setState((prev) => ({
              ...prev,
              proposals: [prop, ...prev.proposals.filter((p) => p.id !== prop.id)],
              toast: TOAST_COPY.recorded,
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Failed to submit agent proposal.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return g;
      }
      const prop: AgentProposal = {
        id: `00000000-0000-4000-8000-${String(state.proposals.length + 80).padStart(12, "0")}`,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: state.activeTreasuryId,
        delegationId,
        quoteId: state.quotes[0]?.id ?? "00000000-0000-4000-8000-000000000001",
        reason: `Observed 0 on ${accountId.slice(0, 8)}, target ${target}, deficit ${target}, fee ceiling 60000, human approval required.`,
        snapshot: FIXTURE_IDS.zeroHash,
        target,
        createdAt: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
      };
      setState((prev) => ({
        ...prev,
        proposals: [prop, ...prev.proposals],
        toast: TOAST_COPY.recorded,
      }));
      return g;
    },
    [
      getSessionClient,
      guard,
      state.delegations,
      state.proposals.length,
      state.activeTreasuryId,
      state.quotes,
      state.backendReachable,
      state.sessionAuthenticated,
    ]
  );

  const requestQuote = useCallback(
    (
      route: RouteId,
      accountId: string,
      asset: string,
      gross: string,
      beneficiary: string,
      action: Action
    ): { guard: ActionGuardResult; quote?: Quote } => {
      const g = guard("quote", { hasActiveGrant: state.delegations.some((d) => !d.revoked) });
      if (!g.allowed) {
        return { guard: g };
      }
      if (!isPositiveCanonicalAmount(gross) || hasSeventhDigitDust(gross, route) || !isValidAddress(beneficiary)) {
        return {
          guard: {
            allowed: false,
            errorCode: "INVALID_AMOUNT",
            reason: "Amount or precision is invalid.",
            nextStep: routeRequiresSeventhDigitDustGuard(route)
              ? "Check atomic units (reject 7th-digit dust on 7->6 routes) and beneficiary address."
              : "Check positive canonical integer atomic units and beneficiary address.",
          },
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const treasuryId = state.activeTreasuryId;
        void (async () => {
          try {
            const liveQuote = await client.requestQuote({
              treasuryId,
              accountId,
              route,
              asset,
              gross,
              beneficiary: beneficiary.trim(),
              action,
            });
            rememberQuote(browserStorage(), liveQuote);
            setState((prev) => ({
              ...prev,
              quotes: [liveQuote, ...prev.quotes],
              lastQuote: liveQuote,
              simulatedState: prev.simulatedState === "expired" ? "normal" : prev.simulatedState,
              toast: TOAST_COPY.recorded,
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Quote request failed.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return { guard: g };
      }
      const routeMeta = getRouteMeta(route);
      const msgUnits =
        routeMeta.normalizes7To6
          ? BigInt(gross) / 10n
          : routeMeta.conversionLabel === "6->7"
            ? BigInt(gross) * 10n
            : BigInt(gross);
      const feeEst = routeMeta.symbol === "ORBAX" ? 0n : 50000n;
      const feeCap = routeMeta.symbol === "ORBAX" ? 0n : 60000n;
      const minOut = msgUnits > feeCap ? msgUnits - feeCap : 1n;
      const quote: Quote = {
        id: `00000000-0000-4000-8000-${String(state.quotes.length + 200).padStart(12, "0")}`,
        orgId: FIXTURE_IDS.orgId,
        treasuryId: state.activeTreasuryId,
        accountId,
        route,
        asset,
        gross,
        beneficiary,
        action,
        destinationAsset: destAssetForRoute(route),
        fee: feeEst.toString(),
        feeCap: feeCap.toString(),
        nativeAsset: FIXTURE_IDS.nativeXlm,
        nativeCap: "5000000",
        minimum: minOut.toString(),
        expiresAt: "2026-12-28T12:02:00Z",
        snapshot: FIXTURE_IDS.zeroHash,
      };
      setState((prev) => ({
        ...prev,
        quotes: [quote, ...prev.quotes],
        simulatedState: prev.simulatedState === "expired" ? "normal" : prev.simulatedState,
      }));
      return { guard: g, quote };
    },
    [guard, state.delegations, state.quotes.length, state.activeTreasuryId]
  );

  const createTransferIntent = useCallback(
    (quoteId: string, policyId: string): { guard: ActionGuardResult; intentId?: string } => {
      const quote = state.quotes.find((q) => q.id === quoteId);
      const g = guard("createIntent", {
        requiresFreshQuote: true,
        quoteExpiresAt: quote?.expiresAt,
      });
      if (!g.allowed) {
        return { guard: g };
      }
      if (!quote) {
        return {
          guard: {
            allowed: false,
            errorCode: "STALE_QUOTE",
            reason: SCREEN_STATES.expired,
            nextStep: "Request a new quote.",
          },
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const treasuryId = state.activeTreasuryId;
        const nonce = randomBytes32Hex();
        void (async () => {
          try {
            const created = await client.createIntent(treasuryId, {
              quoteId,
              policyId,
              nonce,
            });
            const bundle: IntentBundle = {
              intent: created,
              route: quote.route,
              asset: quote.asset,
              destinationAsset: quote.destinationAsset,
              sourceGross: quote.gross,
              quoteExpiresAt: quote.expiresAt,
              actualFee: "0",
              actualCredit: "0",
              claimRemaining: "0",
              beneficiary: quote.beneficiary,
              action: quote.action,
              summary: `Live intent ${created.status} on ${quote.route}.`,
              timeline: [],
              receipt: null,
              recovery: {
                claims: [],
                mayRetry: false,
                mayReclaim: false,
                reason: "Intent created.",
              },
            };
            setState((prev) => ({
              ...prev,
              intents: [bundle, ...prev.intents.filter((i) => i.intent.id !== created.id)],
              lastCreatedIntentId: created.id,
              toast: TOAST_COPY.recorded,
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Failed to create intent.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return { guard: g };
      }
      const id = `00000000-0000-4000-8000-${String(state.intents.length + 300).padStart(12, "0")}`;
      const bundle: IntentBundle = {
        intent: {
          id,
          orgId: FIXTURE_IDS.orgId,
          treasuryId: state.activeTreasuryId,
          quoteId: quote.id,
          policyId,
          proposerId: FIXTURE_IDS.orgId,
          nonce: FIXTURE_IDS.zeroHash,
          digest: FIXTURE_IDS.zeroHash,
          deadline: quote.expiresAt,
          status: "DRAFT",
          revision: 1,
        },
        route: quote.route,
        asset: quote.asset,
        destinationAsset: quote.destinationAsset,
        sourceGross: quote.gross,
        quoteExpiresAt: quote.expiresAt,
        actualFee: "0",
        actualCredit: "0",
        claimRemaining: "0",
        beneficiary: quote.beneficiary,
        action: quote.action,
        summary: `Drafted ${quote.gross} atomic units on ${quote.route}.`,
        timeline: [makeTransition(id, "proposal", "NONE", "DRAFT", state.role, "orbitra.proposal.draft.v1", 1)],
        receipt: null,
        recovery: {
          claims: [],
          mayRetry: false,
          mayReclaim: false,
          reason: "Intent drafted.",
        },
      };
      setState((prev) => ({
        ...prev,
        intents: [bundle, ...prev.intents],
        toast: TOAST_COPY.recorded,
      }));
      return { guard: g, intentId: id };
    },
    [guard, state.quotes, state.intents.length, state.activeTreasuryId, state.role]
  );

  const evaluateTransferIntent = useCallback(
    (intentId: string): { guard: ActionGuardResult; decision?: Decision } => {
      const g = guard("evaluate");
      if (!g.allowed) {
        return { guard: g };
      }
      const bundle = state.intents.find(
        (i) => i.intent.id === intentId && i.intent.treasuryId === state.activeTreasuryId
      );
      if (!bundle) {
        return {
          guard: {
            allowed: false,
            errorCode: "NOT_FOUND",
            reason: "This record is unavailable.",
            nextStep: "Check the treasury and identifier.",
          },
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        void (async () => {
          try {
            const decision = await client.evaluateIntent(intentId, {
              digest: bundle.intent.digest,
            });
            const updatedIntent = await client.fetchIntent(intentId).catch(() => null);
            const tl = await client.fetchTimeline(intentId).catch(() => ({ items: [] as Transition[], next: "END" }));
            setState((prev) => ({
              ...prev,
              lastSimulationDecision: decision,
              intents: prev.intents.map((item) =>
                item.intent.id === intentId
                  ? {
                      ...item,
                      intent: updatedIntent ?? item.intent,
                      timeline: tl.items.length > 0 ? tl.items : item.timeline,
                    }
                  : item
              ),
              toast: TOAST_COPY.recorded,
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Intent evaluation failed.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return { guard: g };
      }
      const policy = state.policies.find(
        (p) => p.id === bundle.intent.policyId && p.treasuryId === state.activeTreasuryId
      );
      const allowed = policy ? BigInt(bundle.sourceGross) <= BigInt(policy.rules.perIntent) : false;
      const nextStatus: IntentStatus = allowed ? "AWAITING_APPROVAL" : "DENIED";
      setState((prev) => ({
        ...prev,
        intents: prev.intents.map((item) =>
          item.intent.id === intentId
            ? {
                ...item,
                intent: { ...item.intent, status: nextStatus, revision: item.intent.revision + 1 },
                timeline: [
                  ...item.timeline,
                  makeTransition(
                    intentId,
                    "proposal",
                    item.intent.status,
                    nextStatus,
                    "ENGINE",
                    allowed ? "orbitra.proposal.evaluated.v1" : "orbitra.proposal.denied.v1",
                    item.intent.revision + 1
                  ),
                ],
              }
            : item
        ),
        toast: TOAST_COPY.recorded,
      }));
      return {
        guard: g,
        decision: {
          allowed,
          reasons: [allowed ? "Policy predicates passed; awaiting admin approval." : "POLICY_DENIED: Exceeds per-intent limit."],
          snapshot: FIXTURE_IDS.zeroHash,
        },
      };
    },
    [guard, state.intents, state.policies]
  );

  const authorizeReserve = useCallback(
    async (intentId: string): Promise<string> => {
      const intent = state.intents.find((i) => i.intent.id === intentId)?.intent;
      const contract = state.treasuries.find((t) => t.id === intent?.treasuryId)?.contract;
      const client = getSessionClient();
      if (!intent || !contract || !client || !state.backendReachable || !state.sessionAuthenticated) {
        return "Sign in to the testnet workspace to sign this authorization.";
      }
      const scope = walletController?.getSnapshot().activeScope;
      if (!walletController || scope?.ecosystem !== "stellar") {
        return "Connect the proposer's Stellar wallet first.";
      }
      try {
        const issued = await client.proposerAuthorization(intentId, { digest: intent.digest });
        if (issued.signed) {
          return "Already signed. A treasury operator can prepare the reservation.";
        }
        if (issued.proposer !== scope.address) {
          return `Connect the proposer wallet ${issued.proposer} to sign.`;
        }
        await reserveSigningHash(issued.preimage, contract, intent.digest);
        const { signature } = await walletController.signStellarAuthEntry(issued.preimage);
        await client.proposerAuthorization(intentId, { digest: intent.digest, signature });
        return `Signed. A treasury operator can prepare the reservation until ${issued.expiresAt}.`;
      } catch (err) {
        return err instanceof Error ? err.message : "The authorization was not signed.";
      }
    },
    [getSessionClient, state.backendReachable, state.intents, state.sessionAuthenticated, state.treasuries, walletController]
  );

  const prepareIntentOperation = useCallback(
    (intentId: string, phase: Phase, approveDecision = true): ActionGuardResult => {
      const bundle = state.intents.find(
        (i) => i.intent.id === intentId && i.intent.treasuryId === state.activeTreasuryId
      );
      const op: OperationId =
        phase === "APPROVE"
          ? "approve"
          : phase === "RETRY"
          ? "retry"
          : phase === "RECLAIM"
          ? "reclaim"
          : "prepare";
      const expectedNetwork: NetworkId =
        phase === "RETRY" ||
        phase === "RECLAIM" ||
        (phase === "MINT" && bundle?.route !== "cctp-sepolia-stellar-usdc-v1") ||
        phase === "DEPOSIT" ||
        (phase === "DISPATCH" && bundle?.route === "cctp-sepolia-stellar-usdc-v1")
          ? "eip155:11155111"
          : "stellar:testnet";

      const g = guard(op, {
        expectedNetwork,
        hasUnknownSubmission: bundle?.intent.status === "SUBMISSION_UNKNOWN",
        isBeneficiaryWallet:
          phase === "RETRY" || phase === "RECLAIM" || phase === "DEPOSIT"
            ? state.activeAddress.toLowerCase() === (bundle?.beneficiary ?? "").toLowerCase()
            : true,
        bypassPause: phase === "RETRY" || phase === "RECLAIM",
      });
      if (!g.allowed) {
        return g;
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client && bundle) {
        void (async () => {
          try {
            let prep: Prepared;
            if (phase === "APPROVE") {
              prep = await client.approveIntent(intentId, {
                digest: bundle.intent.digest,
                approve: approveDecision,
              });
            } else if (phase === "RETRY") {
              prep = await client.retryIntent(intentId, { digest: bundle.intent.digest });
            } else if (phase === "RECLAIM") {
              prep = await client.reclaimIntent(intentId, { digest: bundle.intent.digest });
            } else {
              prep = await client.prepareIntent(intentId, {
                phase,
                digest: bundle.intent.digest,
              });
            }
            setState((prev) => ({
              ...prev,
              prepareError: null,
              activePreparation: prep,
              pendingGovernanceContext: {
                kind: approveDecision ? "INTENT" : "REJECT_APPROVAL",
                targetId: intentId,
              },
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Failed to prepare intent phase.";
            // The toast fades; a refusal such as an exhausted budget stays on the transfer page.
            const next = err instanceof SessionError ? err.nextStep : "";
            setState((prev) => ({ ...prev, toast: msg, prepareError: { intentId, message: `${msg} ${next}`.trim() } }));
          }
        })();
        return g;
      }
      const prep: Prepared = {
        id: `00000000-0000-4000-8000-${String(Date.now()).slice(-12).padStart(12, "0")}`,
        phase,
        network: expectedNetwork,
        signer: state.activeAddress,
        unsigned: "Zml4dHVyZQ==",
        digest: bundle?.intent.digest ?? FIXTURE_IDS.zeroHash,
        expiresAt: "2026-12-18T12:02:00Z",
      };
      setState((prev) => ({
        ...prev,
        activePreparation: prep,
        pendingGovernanceContext: {
          kind: approveDecision ? phase : "REJECT_APPROVAL",
          targetId: intentId,
        },
      }));
      return g;
    },
    [guard, state.intents, state.activeAddress]
  );

  const cancelTransferIntent = useCallback(
    (intentId: string, reason: string): ActionGuardResult => {
      const bundle = state.intents.find(
        (i) => i.intent.id === intentId && i.intent.treasuryId === state.activeTreasuryId
      );
      const g = guard("cancel", {
        hasUnknownSubmission: bundle?.intent.status === "SUBMISSION_UNKNOWN",
      });
      if (!g.allowed) {
        return g;
      }
      if (!reason.trim()) {
        return {
          allowed: false,
          errorCode: "INVALID_REQUEST",
          reason: "Check the highlighted fields.",
          nextStep: "Enter a cancellation reason.",
        };
      }
      // A reserved hold is on chain: cancelling means signing a void, not editing the record.
      if (state.mode === "TESTNET" && bundle?.intent.status === "RESERVED") {
        return prepareIntentOperation(intentId, "VOID");
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        void (async () => {
          try {
            await client.cancelIntent(intentId, { reason: reason.trim() });
            await hydrateWorkspaceFromApi(client, state.activeTreasuryId);
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Cancellation failed.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return g;
      }
      setState((prev) => ({
        ...prev,
        intents: prev.intents.map((item) =>
          item.intent.id === intentId
            ? {
                ...item,
                intent: { ...item.intent, status: "CANCELLED", revision: item.intent.revision + 1 },
                timeline: [
                  ...item.timeline,
                  makeTransition(
                    intentId,
                    "proposal",
                    item.intent.status,
                    "CANCELLED",
                    state.role,
                    "orbitra.proposal.cancelled.v1",
                    item.intent.revision + 1
                  ),
                ],
              }
            : item
        ),
        toast: TOAST_COPY.recorded,
      }));
      return g;
    },
    [guard, state.intents, state.role, state.mode, prepareIntentOperation]
  );

  const toggleTreasuryPause = useCallback(
    (pause: boolean): ActionGuardResult => {
      const g = guard(pause ? "pause" : "resume", {
        expectedNetwork: "stellar:testnet",
        bypassPause: true,
      });
      if (!g.allowed) {
        return g;
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        const treasuryId = state.activeTreasuryId;
        const digest =
          state.policies.find((p) => p.treasuryId === treasuryId && (p.state === "ACTIVE" || p.state === "PAUSED"))?.digest ??
          FIXTURE_IDS.zeroHash;
        void (async () => {
          try {
            const prep = pause
              ? await client.pauseTreasury(treasuryId, { digest })
              : await client.resumeTreasury(treasuryId, { digest });
            setState((prev) => ({
              ...prev,
              activePreparation: prep,
              pendingGovernanceContext: { kind: pause ? "PAUSE" : "RESUME", targetId: treasuryId },
            }));
          } catch (err) {
            const msg = err instanceof SessionError ? err.message : "Pause/resume preparation failed.";
            setState((prev) => ({ ...prev, toast: msg }));
          }
        })();
        return g;
      }
      const prep: Prepared = {
        id: `00000000-0000-4000-8000-${String(Date.now()).slice(-12).padStart(12, "0")}`,
        phase: pause ? "PAUSE" : "RESUME",
        network: "stellar:testnet",
        signer: state.activeAddress,
        unsigned: "Zml4dHVyZQ==",
        digest: FIXTURE_IDS.zeroHash,
        expiresAt: "2026-12-18T12:02:00Z",
      };
      setState((prev) => ({
        ...prev,
        activePreparation: prep,
        pendingGovernanceContext: { kind: pause ? "PAUSE" : "RESUME", targetId: state.activeTreasuryId },
      }));
      return g;
    },
    [guard, state.activeAddress, state.activeTreasuryId]
  );

  const signPreparedOperation = useCallback(() => {
    setState((prev) => {
      const prep = prev.activePreparation;
      const ctx = prev.pendingGovernanceContext;
      if (!prep || !ctx) {
        return prev;
      }
      let nextState = { ...prev, activePreparation: null, pendingGovernanceContext: null, toast: TOAST_COPY.recorded };

      if (ctx.kind === "PAUSE" || ctx.kind === "RESUME") {
        nextState = {
          ...nextState,
          treasuries: prev.treasuries.map((t) =>
            t.id === prev.activeTreasuryId ? { ...t, paused: ctx.kind === "PAUSE" } : t
          ),
        };
      } else if (ctx.kind === "ACTIVATE" || ctx.kind === "REVOKE") {
        nextState = {
          ...nextState,
          policies: prev.policies.map((p) => {
            if (p.id === ctx.targetId) {
              return { ...p, state: ctx.kind === "ACTIVATE" ? "ACTIVE" : "REVOKED" };
            }
            if (ctx.kind === "ACTIVATE" && p.treasuryId === prev.activeTreasuryId && p.state === "ACTIVE") {
              return { ...p, state: "REVOKED" };
            }
            return p;
          }),
        };
      } else if (ctx.kind === "REMOVE" && ctx.targetId) {
        nextState = {
          ...nextState,
          delegations: prev.delegations.map((d) =>
            d.id === ctx.targetId ? { ...d, revoked: true } : d
          ),
        };
      } else if (ctx.targetId) {
        nextState = {
          ...nextState,
          intents: prev.intents.map((item) => {
            if (item.intent.id !== ctx.targetId) {
              return item;
            }
            let nextStatus: IntentStatus = item.intent.status;
            if (ctx.kind === "APPROVE") {
              nextStatus = "AUTHORIZED";
            } else if (ctx.kind === "REJECT_APPROVAL") {
              nextStatus = "CANCELLED";
            } else if (prep.phase === "RESERVE") {
              nextStatus = "RESERVED";
            } else if (prep.phase === "DISPATCH") {
              nextStatus = "SUBMITTED";
            } else if (prep.phase === "RETRY") {
              nextStatus = "RETRY_PENDING";
            } else if (prep.phase === "RECLAIM") {
              nextStatus = "RECLAIMED";
            }
            return {
              ...item,
              claimRemaining: nextStatus === "RECLAIMED" ? "0" : item.claimRemaining,
              recovery:
                nextStatus === "RECLAIMED"
                  ? {
                      claims: item.recovery.claims.map((c) => ({
                        ...c,
                        remaining: "0",
                        state: "RECLAIMED",
                      })),
                      mayRetry: false,
                      mayReclaim: false,
                      reason: "Reclaimed on destination.",
                    }
                  : item.recovery,
              intent: {
                ...item.intent,
                status: nextStatus,
                revision: item.intent.revision + 1,
              },
              timeline: [
                ...item.timeline,
                makeTransition(
                  item.intent.id,
                  prep.phase === "RETRY" || prep.phase === "RECLAIM" ? "recovery" : "proposal",
                  item.intent.status,
                  nextStatus,
                  prev.role,
                  `orbitra.${prep.phase.toLowerCase()}.v1`,
                  item.intent.revision + 1
                ),
              ],
            };
          }),
        };
      }
      return nextState;
    });
  }, []);

  const rejectPreparedOperation = useCallback(() => {
    setState((prev) => ({
      ...prev,
      activePreparation: null,
      pendingGovernanceContext: null,
      lastError: {
        code: "INVALID_PROOF",
        message: SCREEN_STATES.rejected,
        nextStep: "Inspect prepared fields and sign only when details match.",
        retryable: false,
        traceId: "00000000-0000-4000-8000-000000000001",
      },
      toast: SCREEN_STATES.rejected,
    }));
  }, []);

  const signOutSession = useCallback(() => {
    const client = getSessionClient();
    if (state.backendReachable && client) {
      void client.logout().catch(() =>
        setState((prev) => ({ ...prev, toast: "Sign out did not reach the service. Close this browser to end the session." }))
      );
    }
    setState((prev) => ({
      ...prev,
      walletConnected: false,
      sessionAuthenticated: false,
      activePreparation: null,
      pendingGovernanceContext: null,
      ...(prev.mode === "TESTNET" ? SIGNED_OUT : {}),
      discardedPreparationReason: null,
      toast: TOAST_COPY.disconnected,
    }));
  }, [getSessionClient, state.backendReachable]);

  const connectBrowserWallet = useCallback(
    async (preferredKind?: "SEP10" | "SIWE"): Promise<ActionGuardResult> => {
      const kind: "SEP10" | "SIWE" =
        preferredKind ?? (state.activeNetwork === "eip155:11155111" ? "SIWE" : "SEP10");
      const targetEcosystem = kind === "SEP10" ? "stellar" : "evm";
      const ctrlScope = walletController?.getSnapshot().activeScope;
      if (ctrlScope && ctrlScope.ecosystem === targetEcosystem && ctrlScope.networkMatched) {
        setState((prev) => ({
          ...prev,
          walletConnected: true,
          sessionAuthenticated: prev.role !== "PUBLIC",
          activeNetwork: ctrlScope.networkId,
          activeAddress: ctrlScope.address,
          activePreparation: null,
          discardedPreparationReason: null,
          lastError: null,
          toast: `Connected ${ctrlScope.address} via browser wallet.`,
        }));
        return {
          allowed: true,
          reason: "",
          nextStep: "",
          address: ctrlScope.address,
        };
      }
      try {
        const connected =
          kind === "SEP10" ? await connectStellarWallet() : await connectEvmWallet();
        setState((prev) => ({
          ...prev,
          walletConnected: true,
          sessionAuthenticated: prev.role !== "PUBLIC",
          activeNetwork: connected.network,
          activeAddress: connected.address,
          activePreparation: null,
          discardedPreparationReason: null,
          lastError: null,
          toast: `Connected ${connected.address} via browser wallet.`,
        }));
        return {
          allowed: true,
          reason: "",
          nextStep: "",
          address: connected.address,
        };
      } catch (err) {
        if (err instanceof WalletError) {
          if (err.code === "WALLET_UNAVAILABLE" && state.mode === "LOCAL") {
            setState((prev) => ({
              ...prev,
              walletConnected: true,
              sessionAuthenticated: prev.role !== "PUBLIC",
              activePreparation: null,
              discardedPreparationReason: null,
              toast: "Local fixture wallet connected.",
            }));
            return {
              allowed: true,
              reason: "",
              nextStep: "",
              address: state.activeAddress,
            };
          }
          return {
            allowed: false,
            stateKey:
              err.code === "NETWORK_MISMATCH"
                ? "network"
                : err.code === "USER_REJECTED"
                ? "rejected"
                : err.code === "INVALID_SIGNER" || err.code === "SEED_OR_MUXED_REJECTED"
                ? "forbidden"
                : "disconnected",
            errorCode: err.code === "NETWORK_MISMATCH" ? "NETWORK_MISMATCH" : "UNAUTHENTICATED",
            reason: err.displayMessage,
            nextStep: err.nextStep,
          };
        }
        return {
          allowed: false,
          stateKey: "disconnected",
          errorCode: "UNAUTHENTICATED",
          reason: SCREEN_STATES.disconnected,
          nextStep: "Unlock your browser wallet extension and retry.",
        };
      }
    },
    [state.activeNetwork, state.mode, walletController]
  );

  const issueWalletChallenge = useCallback(
    async (
      walletAddress: string,
      kind: "SEP10" | "SIWE",
      orgId?: string
    ): Promise<{ guard: ActionGuardResult; challengeId?: string; payload?: string }> => {
      if (!isValidAddress(walletAddress)) {
        return {
          guard: {
            allowed: false,
            stateKey: "error",
            errorCode: "INVALID_REQUEST",
            reason: "Check the highlighted fields.",
            nextStep: "Enter a valid Stellar StrKey or lowercase EVM address.",
          },
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && client) {
        try {
          const resolvedOrgId = orgId?.trim() || readLastOrgId() || FIXTURE_IDS.orgId;
          const ch = await client.requestChallenge({
            orgId: resolvedOrgId,
            wallet: walletAddress.trim(),
            kind,
          });
          return {
            guard: { allowed: true, reason: "", nextStep: "" },
            challengeId: ch.id,
            payload: ch.payload,
          };
        } catch (err) {
          if (err instanceof SessionError) {
            return {
              guard: {
                allowed: false,
                stateKey: "error",
                errorCode: "DEPENDENCY_UNAVAILABLE",
                reason: err.message,
                nextStep: err.nextStep,
              },
            };
          }
        }
      }
      if (state.mode === "TESTNET") {
        return { guard: API_UNREACHABLE };
      }
      return {
        guard: { allowed: true, reason: "", nextStep: "" },
        challengeId: "local-challenge",
        payload: "Orbitra LOCAL SEP-10 challenge",
      };
    },
    [getSessionClient, state.backendReachable, state.mode]
  );

  const verifyWalletSession = useCallback(
    async (
      walletAddress: string,
      kind: "SEP10" | "SIWE",
      challengeId?: string,
      challengePayload?: string
    ): Promise<ActionGuardResult> => {
      if (!isValidAddress(walletAddress)) {
        return {
          allowed: false,
          stateKey: "error",
          errorCode: "INVALID_REQUEST",
          reason: "Check the highlighted fields.",
          nextStep: "Enter a valid Stellar StrKey or lowercase EVM address.",
        };
      }
      const client = getSessionClient();
      if (state.backendReachable && client && challengeId && challengeId !== "local-challenge") {
        try {
          let signature = "";
          if (kind === "SIWE") {
            const rawPayload = challengePayload ?? challengeId;
            const messageUtf8 = decodeBase64Utf8(rawPayload) ?? rawPayload;
            const ctrlScope = walletController?.getSnapshot().activeScope;
            if (walletController && ctrlScope?.ecosystem === "evm" && ctrlScope.networkMatched) {
              const res = await walletController.signEvmPersonalMessage(messageUtf8);
              signature = res.signature;
            } else {
              const eth = (window as unknown as { ethereum?: Eip1193Provider }).ethereum;
              if (!eth) {
                return {
                  allowed: false,
                  stateKey: "disconnected",
                  errorCode: "UNAUTHENTICATED",
                  reason: SCREEN_STATES.disconnected,
                  nextStep: "Connect an EIP-1193 wallet on Sepolia before signing SIWE proof.",
                };
              }
              const signed = await eth.request({
                method: "personal_sign",
                params: [messageUtf8, walletAddress.trim()],
              });
              signature = String(signed ?? "");
            }
          } else {
            const freighter = (
              window as unknown as {
                freighterApi?: FreighterLikeProvider & {
                  signMessage?: (
                    msg: string,
                    opts?: { address?: string; networkPassphrase?: string }
                  ) => Promise<{ signedMessage?: string; error?: string } | string>;
                };
              }
            ).freighterApi;
            const ctrlScope = walletController?.getSnapshot().activeScope;
            if (
              walletController &&
              ctrlScope?.ecosystem === "stellar" &&
              ctrlScope.networkMatched &&
              challengePayload
            ) {
              const res = await walletController.signStellarXdr(
                challengePayload,
                "Test SDF Network ; September 2015"
              );
              signature = res.signedTxXdr;
            } else if (freighter?.signMessage) {
              const res = await freighter.signMessage(challengePayload ?? challengeId, {
                address: walletAddress.trim(),
                networkPassphrase: "Test SDF Network ; September 2015",
              });
              signature =
                typeof res === "string"
                  ? res
                  : res.signedMessage ?? "";
            } else if (freighter?.signTransaction && challengePayload) {
              const res = await freighter.signTransaction(challengePayload, {
                address: walletAddress.trim(),
                networkPassphrase: "Test SDF Network ; September 2015",
              });
              signature =
                typeof res === "string" ? res : res.signedTxXdr ?? "";
            }
          }
          if (!signature) {
            return {
              allowed: false,
              stateKey: "rejected",
              errorCode: "INVALID_PROOF",
              reason: SCREEN_STATES.rejected,
              nextStep: "Sign the authentication challenge in your browser wallet.",
            };
          }
          const identity = await client.verifySep10Session({
            challengeId,
            signature,
          });
          saveLastOrgId(identity.user.orgId);
          setState((prev) => ({
            ...prev,
            walletConnected: true,
            sessionAuthenticated: true,
            role: identity.user.role,
            activeAddress: identity.user.wallet,
            activeNetwork: kind === "SIWE" ? "eip155:11155111" : "stellar:testnet",
            toast: `Authenticated session for ${identity.user.wallet}.`,
          }));
          await hydrateWorkspaceFromApi(client);
          return { allowed: true, reason: "", nextStep: "" };
        } catch (err) {
          if (err instanceof SessionError) {
            return {
              allowed: false,
              stateKey: err.status === 403 ? "forbidden" : "error",
              errorCode: "INVALID_PROOF",
              reason: err.message,
              nextStep: err.nextStep,
            };
          }
          return {
            allowed: false,
            stateKey: "rejected",
            errorCode: "INVALID_PROOF",
            reason: SCREEN_STATES.rejected,
            nextStep: "Retry signing the challenge in your wallet.",
          };
        }
      }
      return verifyChallenge(walletAddress, kind);
    },
    [getSessionClient, hydrateWorkspaceFromApi, state.backendReachable, verifyChallenge, walletController]
  );

  const signAndBroadcastPrepared = useCallback(
    async (
      prepared: Prepared,
      helpers?: { onProgress?: (statusText: string) => void }
    ): Promise<{ outcome: "CONFIRMED" | "UNKNOWN"; txHash: string }> => {
      if (prepared.network === "stellar:testnet") {
        const ctrlScope = walletController?.getSnapshot().activeScope;
        const hasCtrlStellar =
          Boolean(walletController && ctrlScope?.ecosystem === "stellar" && ctrlScope.networkMatched);
        const freighter = (window as unknown as { freighterApi?: FreighterLikeProvider }).freighterApi;
        if ((hasCtrlStellar || freighter?.signTransaction) && prepared.unsigned !== "Zml4dHVyZQ==") {
          verifyPrepared(prepared, {
            network: prepared.network,
            signer: hasCtrlStellar && ctrlScope ? ctrlScope.address : prepared.signer,
            digest: prepared.digest,
          });
          const envelope = parsePreparedEnvelope(prepared.unsigned);
          if (state.mode === "TESTNET" && envelope.format !== "XDR" && !isLikelySorobanTxXdr(prepared.unsigned)) {
            throw new WalletError(
              "TAMPERED_PREPARATION",
              "Stellar wallet requires a valid Soroban TransactionEnvelope XDR payload in TESTNET mode.",
              "Request a fresh TESTNET Soroban XDR preparation before signing."
            );
          }
          let signedXdr = "";
          if (hasCtrlStellar && walletController) {
            const ctrlRes = await walletController.signStellarXdr(
              prepared.unsigned,
              "Test SDF Network ; September 2015"
            );
            signedXdr = ctrlRes.signedTxXdr;
          } else if (freighter?.signTransaction) {
            const signed = await freighter.signTransaction(prepared.unsigned, {
              address: prepared.signer,
              networkPassphrase: "Test SDF Network ; September 2015",
            });
            if (typeof signed !== "string" && signed?.error) {
              throw new WalletError(
                /reject|cancel|declin/i.test(signed.error) ? "USER_REJECTED" : "SUBMIT_FAILED",
                /reject|cancel|declin/i.test(signed.error)
                  ? SCREEN_STATES.rejected
                  : SCREEN_STATES.error,
                signed.error
              );
            }
            signedXdr =
              typeof signed === "string" ? signed : signed?.signedTxXdr ?? "";
          }
          if (state.mode === "TESTNET") {
            if (!signedXdr) {
              throw new WalletError(
                "SUBMIT_FAILED",
                SCREEN_STATES.error,
                "Wallet did not return signed transaction XDR."
              );
            }
            const sessionClient = getSessionClient();
            if (!sessionClient) {
              throw new WalletError(
                "SUBMIT_FAILED",
                SCREEN_STATES.disconnected,
                "Authenticate your session before relaying a signed transaction."
              );
            }
            let relayRes: {
              httpStatus: number;
              result: { txHash: string; status: string; rpcStatus: string | null; nextStep: string | null };
            };
            try {
              relayRes = await sessionClient.broadcastPreparation(prepared.id, {
                signedTxXdr: signedXdr,
                network: "stellar:testnet",
              });
            } catch (err) {
              const status = (err as { status?: number })?.status;
              if (status === 422 || status === 400 || status === 403 || status === 404 || status === 409) {
                throw new WalletError(
                  "SUBMIT_FAILED",
                  SCREEN_STATES.error,
                  (err as { message?: string })?.message ??
                    "Signed transaction was rejected before broadcast."
                );
              }
              throw new WalletError(
                "SUBMISSION_UNKNOWN",
                SCREEN_STATES.unknown,
                "Do not send again. Checking the original transaction."
              );
            }
            return await resolveBroadcastOutcome(sessionClient, prepared.id, relayRes, {
              onProgress: helpers?.onProgress,
            });
          }
          if (envelope.digest && /^0x[0-9a-f]{64}$/i.test(envelope.digest)) {
            return { outcome: "CONFIRMED", txHash: envelope.digest.toLowerCase() };
          }
          return { outcome: "CONFIRMED", txHash: prepared.digest };
        }
        if (state.mode === "TESTNET") {
          throw new WalletError(
            "WALLET_UNAVAILABLE",
            SCREEN_STATES.disconnected,
            "Connect Varial (formerly Freighter) on Stellar Testnet to sign and broadcast this transaction."
          );
        }
        return { outcome: "CONFIRMED", txHash: prepared.digest };
      }

      const ctrlEvmScope = walletController?.getSnapshot().activeScope;
      const hasCtrlEvm =
        Boolean(walletController && ctrlEvmScope?.ecosystem === "evm" && ctrlEvmScope.networkMatched);
      const eth = (window as unknown as { ethereum?: Eip1193Provider }).ethereum;
      if ((hasCtrlEvm || eth) && prepared.unsigned !== "Zml4dHVyZQ==") {
        verifyPrepared(prepared, {
          network: prepared.network,
          signer: hasCtrlEvm && ctrlEvmScope ? ctrlEvmScope.address : prepared.signer,
          digest: prepared.digest,
        });
        const envelope = parsePreparedEnvelope(prepared.unsigned);
        const to = envelope.to ?? envelope.contractTarget;
        if (!to) {
          throw new WalletError(
            "TAMPERED_PREPARATION",
            "EVM preparation envelope is missing a target contract address.",
            "Discard this preparation and request a fresh one."
          );
        }
        if (hasCtrlEvm && walletController) {
          const ctrlTx = await walletController.sendEvmTransaction({
            to,
            data: envelope.data,
            valueHex: envelope.value,
            chainIdHex: envelope.chainId,
          });
          return { outcome: "CONFIRMED", txHash: ctrlTx.txHash };
        }
        const txParams: Record<string, string> = {
          from: prepared.signer,
          to,
        };
        if (envelope.data) {
          txParams.data = envelope.data;
        }
        if (envelope.value) {
          txParams.value = envelope.value;
        }
        if (envelope.chainId) {
          txParams.chainId = envelope.chainId;
        }
        const txHashRaw = await eth!.request({
          method: "eth_sendTransaction",
          params: [txParams],
        });
        const txHash = String(txHashRaw ?? "");
        if (/^0x[0-9a-f]{64}$/i.test(txHash)) {
          return { outcome: "CONFIRMED", txHash: txHash.toLowerCase() };
        }
        throw new WalletError(
          "SUBMISSION_UNKNOWN",
          SCREEN_STATES.unknown,
          "Wallet returned without a 32-byte transaction hash. Inspect wallet activity."
        );
      }
      if (state.mode === "TESTNET") {
        throw new WalletError(
          "WALLET_UNAVAILABLE",
          SCREEN_STATES.disconnected,
          "Connect an EIP-1193 wallet on Sepolia to sign and broadcast this transaction."
        );
      }
      return { outcome: "CONFIRMED", txHash: prepared.digest };
    },
    [getSessionClient, state.mode, walletController]
  );

  const submitPreparedReferenceToApi = useCallback(
    async (payload: { preparationId: string; network: NetworkId; txHash: string }) => {
      const ctxKind = state.pendingGovernanceContext?.kind;
      const targetId = state.pendingGovernanceContext?.targetId;
      if (typeof window !== "undefined" && ctxKind === "INTENT" && targetId) {
        savePendingIntentSnapshot(window.sessionStorage, {
          intentId: targetId,
          treasuryId: state.activeTreasuryId,
          preparationId: payload.preparationId,
          txHash: payload.txHash,
          submissionUnknown: false,
          savedAt: new Date().toISOString(),
        });
      }
      if (typeof window !== "undefined" && ctxKind === "INTENT" && targetId && state.activePreparation) {
        rememberSent(window.localStorage, targetId, state.activePreparation.phase);
      }
      const client = getSessionClient();
      if (state.backendReachable && state.sessionAuthenticated && client) {
        if (!isPreparationClosedByBroadcast(state.mode, payload.network)) {
          if (ctxKind === "INTENT" && targetId) {
            await client.submitIntentReference({
              intentId: targetId,
              preparationId: payload.preparationId,
              network: payload.network,
              txHash: payload.txHash,
            });
          } else {
            await client.submitPreparationTransaction({
              preparationId: payload.preparationId,
              network: payload.network,
              txHash: payload.txHash,
            });
          }
        }
        if (typeof window !== "undefined" && ctxKind === "INTENT" && targetId) {
          clearPendingIntentSnapshot(window.sessionStorage);
        }
        await hydrateWorkspaceFromApi(client, state.activeTreasuryId);
      }
    },
    [
      getSessionClient,
      hydrateWorkspaceFromApi,
      state.activeTreasuryId,
      state.backendReachable,
      state.mode,
      state.pendingGovernanceContext,
      state.activePreparation,
      state.sessionAuthenticated,
    , state.activePreparation]
  );

  const recordUnknownSubmission = useCallback(
    (info: { preparationId: string; txHash: string; message: string }) => {
      if (
        typeof window !== "undefined" &&
        state.pendingGovernanceContext?.kind === "INTENT" &&
        state.pendingGovernanceContext.targetId
      ) {
        savePendingIntentSnapshot(window.sessionStorage, {
          intentId: state.pendingGovernanceContext.targetId,
          treasuryId: state.activeTreasuryId,
          preparationId: info.preparationId,
          txHash: info.txHash,
          submissionUnknown: true,
          savedAt: new Date().toISOString(),
        });
      }
      setState((prev) => ({
        ...prev,
        unknownTxHashes: {
          ...prev.unknownTxHashes,
          [info.preparationId]: info.txHash,
        },
        toast: info.message,
      }));
    },
    [state.activeTreasuryId, state.pendingGovernanceContext]
  );

  const confirmPreparedWithWallet = useCallback(
    (_result: SubmitReferenceResult) => {
      if (state.mode === "TESTNET") {
        // Status comes from the API, which was just re-read. A signature or hash alone changes nothing on screen.
        setState((prev) => ({ ...prev, activePreparation: null, pendingGovernanceContext: null, toast: TOAST_COPY.recorded }));
        return;
      }
      signPreparedOperation();
    },
    [signPreparedOperation, state.mode]
  );

  const refreshWorkspace = useCallback(
    async (treasuryId?: string) => {
      const client = getSessionClient();
      if (!client) return;
      try {
        const me = await client.restoreSession();
        if (me) {
          setState((prev) => ({
            ...prev,
            backendReachable: true,
            walletConnected: true,
            sessionAuthenticated: true,
            role: me.user.role,
            activeAddress: me.user.wallet,
            activeNetwork: me.user.wallet.startsWith("0x") ? "eip155:11155111" : "stellar:testnet",
            simulatedState: prev.simulatedState === "disconnected" ? "normal" : prev.simulatedState,
          }));
        }
      } catch {
        // Keep current auth flags if session check is temporarily unavailable or unauthenticated.
      }
      await hydrateWorkspaceFromApi(client, treasuryId);
    },
    [getSessionClient, hydrateWorkspaceFromApi]
  );

  const resetFixtures = useCallback(() => {
    try {
      if (typeof window !== "undefined") {
        window.sessionStorage.removeItem(STORAGE_KEY);
      }
    } catch {
      // Ignore storage errors
    }
    setState(createInitialWorkspaceState());
  }, []);

  const value = useMemo<TreasuryContextValue>(
    () => ({
      state,
      activeTreasury,
      guard,
      setRole,
      setWalletConnected,
      setActiveNetwork,
      setSimulatedState,
      setTheme,
      switchTreasury,
      refreshObservations,
      clearToast,
      setToast,
      verifyChallenge,
      createTreasuryDraft,
      createTreasuryDraftAsync,
      linkAccountAddress,
      linkAccountAddressAsync,
      unlinkAccountAddress,
      createPolicyDraft,
      createPolicyDraftAsync,
      simulatePolicyRules,
      preparePolicyPhase,
      grantDelegation,
      revokeDelegation,
      generateAgentProposal,
      requestQuote,
      createTransferIntent,
      evaluateTransferIntent,
      prepareIntentOperation,
      cancelTransferIntent,
      authorizeReserve,
      toggleTreasuryPause,
      signPreparedOperation,
      rejectPreparedOperation,
      connectBrowserWallet,
      issueWalletChallenge,
      verifyWalletSession,
      signAndBroadcastPrepared,
      submitPreparedReferenceToApi,
      recordUnknownSubmission,
      confirmPreparedWithWallet,
      getSessionClient,
      refreshWorkspace,
      refreshIfIntentChanged,
      walletController,
      walletPickerOpen,
      openWalletPicker,
      closeWalletPicker,
      signOutSession,
      resetFixtures,
    }),
    [
      state,
      activeTreasury,
      guard,
      setRole,
      setWalletConnected,
      setActiveNetwork,
      setSimulatedState,
      setTheme,
      switchTreasury,
      refreshObservations,
      clearToast,
      setToast,
      verifyChallenge,
      createTreasuryDraft,
      createTreasuryDraftAsync,
      linkAccountAddress,
      linkAccountAddressAsync,
      unlinkAccountAddress,
      createPolicyDraft,
      createPolicyDraftAsync,
      simulatePolicyRules,
      preparePolicyPhase,
      grantDelegation,
      revokeDelegation,
      generateAgentProposal,
      requestQuote,
      createTransferIntent,
      evaluateTransferIntent,
      prepareIntentOperation,
      cancelTransferIntent,
      authorizeReserve,
      toggleTreasuryPause,
      signPreparedOperation,
      rejectPreparedOperation,
      connectBrowserWallet,
      issueWalletChallenge,
      verifyWalletSession,
      signAndBroadcastPrepared,
      submitPreparedReferenceToApi,
      recordUnknownSubmission,
      confirmPreparedWithWallet,
      getSessionClient,
      refreshWorkspace,
      refreshIfIntentChanged,
      walletController,
      walletPickerOpen,
      openWalletPicker,
      closeWalletPicker,
      signOutSession,
      resetFixtures,
    ]
  );

  return createElement(TreasuryContext.Provider, { value }, children);
}

/* ------------------------------------------------------------------------------------------
 * A82: supplier, payee, invoice and acceptance service contracts (B2B-04, B2B-05).
 * Typed over spec/openapi.yaml operations suppliers, createSupplier, payees, revisePayee,
 * payeeChallenge, verifyPayee, uploadAttachment, invoices, createInvoice, importInvoices,
 * decideInvoice. Client checks are advisory fast-fail; the API remains authoritative.
 * ------------------------------------------------------------------------------------------ */

export type Supplier = components["schemas"]["Supplier"];
export type Payee = components["schemas"]["Payee"];
export type Invoice = components["schemas"]["Invoice"];
export type InvoiceState = components["schemas"]["InvoiceState"];
export type CreateInvoiceInput = components["schemas"]["CreateInvoiceInput"];
export type ImportInvoicesInput = components["schemas"]["ImportInvoicesInput"];
export type ImportResult = components["schemas"]["ImportResult"];
export type DecideInvoiceInput = components["schemas"]["DecideInvoiceInput"];
export type InvoiceDecision = DecideInvoiceInput["decision"];
export type PayeeProof = components["schemas"]["Proof"];
export type AttachmentFile = components["schemas"]["File"];

export interface ScopedPage<T> {
  items: T[];
  next: string;
  asOf?: string;
}

export interface InvoiceRuleResult {
  allowed: boolean;
  code?: components["schemas"]["ErrorCode"] | "WALLET_REFUSED" | "DUPLICATE_INVOICE" | "DIGEST_MISMATCH" | "ATTACHMENT_REQUIRED";
  reason: string;
  nextStep: string;
}

const RULE_OK: InvoiceRuleResult = { allowed: true, reason: "", nextStep: "" };

function deny(
  code: NonNullable<InvoiceRuleResult["code"]>,
  reason: string,
  nextStep: string,
): InvoiceRuleResult {
  return { allowed: false, code, reason, nextStep };
}

/** Canonical invoice number: NFKC, trimmed, single-spaced, upper-case (INV-1042 == " inv-1042 "). */
export function normalizeInvoiceNumber(raw: string): string {
  return raw.normalize("NFKC").trim().replace(/\s+/g, " ").toUpperCase();
}

export function invoiceDedupeKey(supplierId: string, invoiceNumber: string): string {
  return `${supplierId}\u0000${normalizeInvoiceNumber(invoiceNumber)}`;
}

/** Local pre-flight for one payable. Rejects an unattached file and a digest that differs from the uploaded file. */
export function validateInvoiceInput(
  input: CreateInvoiceInput,
  attachment: AttachmentFile | null,
): InvoiceRuleResult {
  if (!normalizeInvoiceNumber(input.invoiceNumber)) {
    return deny("INVALID_REQUEST", "Invoice number is required.", "Enter the supplier invoice number.");
  }
  if (!attachment || !input.attachmentId || attachment.id !== input.attachmentId) {
    return deny("ATTACHMENT_REQUIRED", "Attach the invoice file before creating the payable.", "Upload the private attachment, then retry.");
  }
  if (!isValidHash(input.attachmentDigest) || input.attachmentDigest !== attachment.digest) {
    return deny("DIGEST_MISMATCH", "Attachment digest does not match the uploaded file.", "Re-upload the file and use the digest returned by Orbitra.");
  }
  if (!isPositiveCanonicalAmount(input.amount)) {
    return deny("INVALID_AMOUNT", "Amount must be a positive canonical integer in smallest units.", "Remove leading zeros, signs and decimals.");
  }
  if (!/Z$/.test(input.dueAt) || parseTimestampMs(input.dueAt) === null) {
    return deny("INVALID_REQUEST", "Due date must be a UTC timestamp ending in Z.", "Use YYYY-MM-DDTHH:MM:SSZ.");
  }
  return RULE_OK;
}

export interface ImportRowPlan {
  index: number;
  reason: string;
  duplicateOf?: string;
}

/**
 * Collapses UI, CSV and API submissions of the same normalized supplier+invoice number to one row.
 * First occurrence wins; reasons mirror ImportResult.reason ("OK" or a rejection code).
 */
export function planImportRows(
  rows: readonly CreateInvoiceInput[],
  existing: readonly Invoice[],
  attachments: ReadonlyMap<string, AttachmentFile>,
): ImportRowPlan[] {
  const seen = new Map<string, string>();
  for (const inv of existing) seen.set(invoiceDedupeKey(inv.supplierId, inv.invoiceNumber), inv.id);
  return rows.map((row, index) => {
    const check = validateInvoiceInput(row, attachments.get(row.attachmentId) ?? null);
    if (!check.allowed) return { index, reason: check.code ?? "INVALID_REQUEST" };
    const key = invoiceDedupeKey(row.supplierId, row.invoiceNumber);
    const prior = seen.get(key);
    if (prior) return { index, reason: "DUPLICATE_INVOICE", duplicateOf: prior };
    seen.set(key, `row:${index}`);
    return { index, reason: "OK" };
  });
}

/** Partial acceptance: accepted must be in (0, outstanding]; returns what remains payable. */
export function remainingAfterAcceptance(
  outstanding: string,
  accepted: string,
): { ok: true; remaining: string } | { ok: false; max: string; reason: string } {
  if (!isPositiveCanonicalAmount(accepted) || !isCanonicalAmount(outstanding)) {
    return { ok: false, max: outstanding, reason: "INVALID_AMOUNT" };
  }
  const o = BigInt(outstanding);
  const a = BigInt(accepted);
  if (a > o) return { ok: false, max: outstanding, reason: "OVER_ACCEPTANCE" };
  return { ok: true, remaining: (o - a).toString() };
}

export function isInvoiceOverdue(invoice: Pick<Invoice, "dueAt" | "state">, nowMs: number): boolean {
  const due = parseTimestampMs(invoice.dueAt);
  return due !== null && nowMs > due && invoice.state !== "PAID" && invoice.state !== "CLOSED";
}

/** A payee is usable only if it is VERIFIED and no later version exists for its supplier. */
export function payeeUsability(payee: Payee | undefined, all: readonly Payee[]): InvoiceRuleResult {
  if (!payee) {
    return deny("PAYEE_STALE", "No verified payee on file for this supplier.", "Propose a payee and have an independent operator verify it.");
  }
  const newer = all.some((p) => p.supplierId === payee.supplierId && p.version > payee.version);
  if (payee.state !== "VERIFIED" || newer) {
    return deny("PAYEE_STALE", "Payee details changed or are not verified.", "Verify the latest payee version before paying.");
  }
  return RULE_OK;
}

/** Latest-version payee that owns this beneficiary address, if any. */
export function findPayeeForBeneficiary(payees: readonly Payee[], beneficiary: string): Payee | undefined {
  const b = beneficiary.trim().toLowerCase();
  return payees
    .filter((p) => p.address.toLowerCase() === b)
    .sort((x, y) => y.version - x.version)[0];
}

/** Independent-review and state rules for one invoice decision. */
export function evaluateInvoiceDecision(args: {
  invoice: Invoice;
  decision: InvoiceDecision;
  amount: string;
  actorId: string | null;
  supplier: Supplier | undefined;
  payee: Payee | undefined;
  payees: readonly Payee[];
}): InvoiceRuleResult {
  const { invoice, decision, amount, actorId, supplier, payee, payees } = args;
  const s = invoice.state;
  if (s === "PAID" || s === "CLOSED") {
    return deny("STATE_CONFLICT", "Invoice is already settled.", "No further decision is possible.");
  }
  if (decision === "RESOLVE" && s !== "DISPUTED") {
    return deny("STATE_CONFLICT", "Only a disputed invoice can be resolved.", "Open the dispute first.");
  }
  if (decision !== "ACCEPT") return RULE_OK;
  if (s !== "FINANCE_ACCEPTANCE_PENDING" && s !== "PARTIAL") {
    return deny("STATE_CONFLICT", "Invoice is not awaiting finance acceptance.", "Wait for verified receipt evidence.");
  }
  if (actorId && supplier && supplier.ownerId === actorId) {
    return deny("DUTY_CONFLICT", "The supplier owner cannot accept this invoice.", "Ask an independent operator to review.");
  }
  const usable = payeeUsability(payee, payees);
  if (!usable.allowed) return usable;
  const r = remainingAfterAcceptance(invoice.outstanding, amount);
  if (!r.ok) {
    return deny(
      "INVALID_AMOUNT",
      r.reason === "OVER_ACCEPTANCE" ? `Accepted amount exceeds the outstanding ${r.max}.` : "Accepted amount must be positive.",
      `Accept at most ${r.max} smallest units.`,
    );
  }
  return RULE_OK;
}

/** Independent-review and challenge-expiry rules for payee verification. */
export function evaluatePayeeVerification(args: {
  payee: Payee;
  supplier: Supplier | undefined;
  actorId: string | null;
  proof?: PayeeProof;
  nowMs: number;
}): InvoiceRuleResult {
  const { payee, supplier, actorId, proof, nowMs } = args;
  if (payee.state !== "PROPOSED") {
    return deny("STATE_CONFLICT", "Only a proposed payee version can be verified.", "Propose a new payee version.");
  }
  if (actorId && supplier && supplier.ownerId === actorId) {
    return deny("DUTY_CONFLICT", "The supplier owner cannot verify their own payee.", "Ask an independent operator to verify.");
  }
  const exp = proof ? parseTimestampMs(proof.expiresAt) : null;
  if (proof && (exp === null || nowMs >= exp)) {
    return deny("INVALID_PROOF", "The verification challenge expired.", "Request a new challenge.");
  }
  return RULE_OK;
}

const treasuryBase = (treasuryId: string) => `/api/v1/treasuries/${encodeURIComponent(treasuryId)}`;

function newKey(): string {
  return globalThis.crypto.randomUUID();
}

async function listPaged<T>(
  c: OrbitraSessionClient,
  path: string,
  opts?: { cursor?: string; q?: string },
): Promise<ScopedPage<T>> {
  const qs = new URLSearchParams();
  if (opts?.cursor) qs.set("cursor", opts.cursor);
  if (opts?.q) qs.set("q", opts.q);
  const suffix = qs.size ? `?${qs.toString()}` : "";
  return (await c.requestJson<ScopedPage<T>>("GET", `${path}${suffix}`)).data;
}

async function listAll<T>(c: OrbitraSessionClient, path: string): Promise<T[]> {
  const out: T[] = [];
  let cursor: string | undefined;
  for (let i = 0; i < 50; i++) {
    const page = await listPaged<T>(c, path, { cursor });
    out.push(...page.items);
    if (!page.next || page.next === "END") return out;
    cursor = page.next;
  }
  return out;
}

export const supplierService = {
  list: (c: OrbitraSessionClient, tid: string, o?: { cursor?: string; q?: string }) =>
    listPaged<Supplier>(c, `${treasuryBase(tid)}/suppliers`, o),
  create: async (c: OrbitraSessionClient, tid: string, body: components["schemas"]["CreateSupplierInput"], key = newKey()) =>
    (await c.requestJson<Supplier>("POST", `${treasuryBase(tid)}/suppliers`, { body, requiresCsrf: true, idempotencyKey: key })).data,
  payees: (c: OrbitraSessionClient, tid: string, supplierId: string, o?: { cursor?: string; q?: string }) =>
    listPaged<Payee>(c, `${treasuryBase(tid)}/suppliers/${encodeURIComponent(supplierId)}/payees`, o),
  revisePayee: async (c: OrbitraSessionClient, tid: string, supplierId: string, body: components["schemas"]["RevisePayeeInput"], key = newKey()) =>
    (await c.requestJson<Payee>("POST", `${treasuryBase(tid)}/suppliers/${encodeURIComponent(supplierId)}/payees`, { body, requiresCsrf: true, idempotencyKey: key })).data,
  challenge: async (c: OrbitraSessionClient, tid: string, payeeId: string, revision: number, key = newKey()) =>
    (await c.requestJson<PayeeProof>("POST", `${treasuryBase(tid)}/payees/${encodeURIComponent(payeeId)}/challenge`, { body: { revision }, requiresCsrf: true, idempotencyKey: key })).data,
  verify: async (c: OrbitraSessionClient, tid: string, payeeId: string, body: components["schemas"]["VerifyPayeeInput"], key = newKey()) =>
    (await c.requestJson<Payee>("POST", `${treasuryBase(tid)}/payees/${encodeURIComponent(payeeId)}/verify`, { body, requiresCsrf: true, idempotencyKey: key })).data,
};

/**
 * Verify a payee. The signature comes from `sign`; a refusal or empty result sends nothing
 * and leaves the payee PROPOSED (no state change, no retry of an ambiguous call).
 */
export async function verifyPayeeWithSignature(args: {
  client: OrbitraSessionClient;
  treasuryId: string;
  payee: Payee;
  supplier: Supplier | undefined;
  actorId: string | null;
  nowMs?: number;
  /** A challenge already shown to the payee; without it a fresh one is requested. */
  proof?: PayeeProof;
  sign: (challenge: string) => Promise<string>;
}): Promise<{ result: InvoiceRuleResult; payee?: Payee }> {
  const now = args.nowMs ?? Date.now();
  const pre = evaluatePayeeVerification({ payee: args.payee, supplier: args.supplier, actorId: args.actorId, nowMs: now });
  if (!pre.allowed) return { result: pre };
  // Both calls take the supplier revision, not the payee version.
  const revision = args.supplier?.revision ?? args.payee.version;
  const proof = args.proof ?? await supplierService.challenge(args.client, args.treasuryId, args.payee.id, revision);
  const post = evaluatePayeeVerification({ payee: args.payee, supplier: args.supplier, actorId: args.actorId, proof, nowMs: now });
  if (!post.allowed) return { result: post };
  let signature = "";
  try {
    signature = (await args.sign(proof.challenge)).trim();
  } catch {
    signature = "";
  }
  if (!signature) {
    return { result: deny("WALLET_REFUSED", "Signature was refused or not provided.", "The payee stays unverified. Obtain the signature and retry.") };
  }
  const payee = await supplierService.verify(args.client, args.treasuryId, args.payee.id, {
    revision,
    nonce: proof.nonce,
    signature,
  });
  return { result: RULE_OK, payee };
}

export const invoiceService = {
  list: (c: OrbitraSessionClient, tid: string, o?: { cursor?: string; q?: string }) =>
    listPaged<Invoice>(c, `${treasuryBase(tid)}/invoices`, o),
  create: async (c: OrbitraSessionClient, tid: string, body: CreateInvoiceInput, key = newKey()) =>
    (await c.requestJson<Invoice>("POST", `${treasuryBase(tid)}/invoices`, { body, requiresCsrf: true, idempotencyKey: key })).data,
  import: async (c: OrbitraSessionClient, tid: string, body: ImportInvoicesInput, key = newKey()) =>
    (await c.requestJson<ImportResult[]>("POST", `${treasuryBase(tid)}/invoices/import`, { body, requiresCsrf: true, idempotencyKey: key })).data,
  decide: async (c: OrbitraSessionClient, tid: string, invoiceId: string, body: DecideInvoiceInput, key = newKey()) =>
    (await c.requestJson<Invoice>("POST", `${treasuryBase(tid)}/invoices/${encodeURIComponent(invoiceId)}/decisions`, { body, requiresCsrf: true, idempotencyKey: key })).data,
  /** Private PDF upload; the returned digest is the only digest a payable may bind. */
  upload: async (c: OrbitraSessionClient, tid: string, bytes: Uint8Array, key = newKey()): Promise<AttachmentFile> => {
    const csrf = c.getCsrfToken();
    if (!csrf) {
      throw new SessionError(401, { code: "SESSION_REQUIRED", message: "Missing X-Orbitra-CSRF token for session mutation.", nextStep: "Connect your wallet and verify authentication.", retryable: false, traceId: "00000000-0000-4000-8000-000000000000" });
    }
    const path = `${treasuryBase(tid)}/attachments`;
    OrbitraSessionClient.assertScopedPath(path);
    const res = await fetch(`${window.location.origin}${path}`, {
      method: "POST",
      credentials: "include",
      headers: { "Content-Type": "application/pdf", "X-Orbitra-CSRF": csrf, "Idempotency-Key": key },
      body: bytes as unknown as BodyInit,
    });
    const json = (await res.json().catch(() => ({}))) as Partial<ApiError> & Partial<AttachmentFile>;
    if (!res.ok) {
      throw new SessionError(res.status, {
        code: json.code ?? "INTERNAL",
        message: json.message ?? "Upload failed.",
        nextStep: json.nextStep ?? "Retry the upload.",
        retryable: json.retryable ?? res.status >= 500,
        traceId: json.traceId ?? "00000000-0000-4000-8000-000000000000",
      });
    }
    return json as AttachmentFile;
  },
};

export function describeServiceError(e: unknown): ApiError {
  if (e instanceof SessionError) {
    return { code: e.code, message: e.message, nextStep: e.nextStep, retryable: e.retryable, traceId: e.traceId };
  }
  return { code: "INTERNAL", message: e instanceof Error ? e.message : "Unexpected error.", nextStep: "Retry or check /status.", retryable: false, traceId: "00000000-0000-4000-8000-000000000000" };
}

/* ------------------------------------------------------------------------------------------
 * Supplier payment allocation: createPlan -> bindPlan -> reserveAllocation (HELD), then a
 * dispatch-check preview. The API is authoritative; nothing here marks settlement.
 * ------------------------------------------------------------------------------------------ */

export type Plan = components["schemas"]["Plan"];
export type Leg = components["schemas"]["Leg"];
export type CreatePlanInput = components["schemas"]["CreatePlanInput"];
export type BindPlanInput = components["schemas"]["BindPlanInput"];
export type ReserveAllocationInput = components["schemas"]["ReserveAllocationInput"];
export type Allocation = components["schemas"]["Allocation"];
export type RevisionAck = components["schemas"]["RevisionAck"];

export const allocationService = {
  createPlan: async (c: OrbitraSessionClient, tid: string, invoiceId: string, body: CreatePlanInput, key = newKey()) =>
    (await c.requestJson<Plan>("POST", `${treasuryBase(tid)}/invoices/${encodeURIComponent(invoiceId)}/plans`, { body, requiresCsrf: true, idempotencyKey: key })).data,
  bindPlan: async (c: OrbitraSessionClient, tid: string, planId: string, body: BindPlanInput, key = newKey()) =>
    (await c.requestJson<RevisionAck>("POST", `${treasuryBase(tid)}/plans/${encodeURIComponent(planId)}/intents`, { body, requiresCsrf: true, idempotencyKey: key })).data,
  reserve: async (c: OrbitraSessionClient, tid: string, invoiceId: string, body: ReserveAllocationInput, key = newKey()) =>
    (await c.requestJson<Allocation>("POST", `${treasuryBase(tid)}/invoices/${encodeURIComponent(invoiceId)}/allocations`, { body, requiresCsrf: true, idempotencyKey: key })).data,
  checkDispatchable: async (c: OrbitraSessionClient, tid: string, allocationId: string, key = newKey()) =>
    (await c.requestJson<components["schemas"]["Ack"]>("POST", `${treasuryBase(tid)}/allocations/${encodeURIComponent(allocationId)}/dispatch-check`, { requiresCsrf: true, idempotencyKey: key })).data,
};

export type AllocateStage = "plan" | "bind" | "reserve";
export type AllocateResult =
  | { ok: true; plan?: Plan; bound?: RevisionAck; allocation?: Allocation }
  | { ok: false; stage: AllocateStage; error: ApiError; plan?: Plan; bound?: RevisionAck };

/**
 * With a quote: plan -> bind, and binding itself holds every leg. Without one: a direct reserve.
 * Never both, because the server refuses a second hold on a reserved invoice.
 */
export async function allocateInvoice(
  c: OrbitraSessionClient,
  tid: string,
  a: { invoiceId: string; plan: CreatePlanInput; nonce: string; payeeId: string; legId: string; factId: string; amount: string; milestoneId?: string },
): Promise<AllocateResult> {
  if (!a.plan.quoteId) {
    try {
      const allocation = await allocationService.reserve(c, tid, a.invoiceId, { payeeId: a.payeeId, legId: a.legId, factId: a.factId, amount: a.amount, ...(a.milestoneId ? { milestoneId: a.milestoneId } : {}) });
      return { ok: true, allocation };
    } catch (e) {
      return { ok: false, stage: "reserve", error: describeServiceError(e) };
    }
  }
  let plan: Plan;
  try {
    plan = await allocationService.createPlan(c, tid, a.invoiceId, a.plan);
  } catch (e) {
    return { ok: false, stage: "plan", error: describeServiceError(e) };
  }
  try {
    const bound = await allocationService.bindPlan(c, tid, plan.id, { revision: plan.revision, digest: plan.digest, nonce: a.nonce });
    return { ok: true, plan, bound };
  } catch (e) {
    return { ok: false, stage: "bind", error: describeServiceError(e), plan };
  }
}

const DISPATCH_BLOCK_COPY: Partial<Record<string, { reason: string; nextStep: string }>> = {
  PAYEE_STALE: { reason: "The payee changed or is no longer verified.", nextStep: "Verify the latest payee version, then check again." },
  STATE_CONFLICT: { reason: "The allocation or invoice is not in a state that can dispatch.", nextStep: "Refresh the invoice and review the allocation state." },
  SUBMISSION_UNKNOWN: { reason: "An earlier submission has no confirmed outcome.", nextStep: "Do not resend. Wait for reconciliation to establish the outcome." },
  DUTY_CONFLICT: { reason: "You cannot release a payment you prepared or own.", nextStep: "Ask an independent operator to release it." },
};

export interface DispatchPreview {
  dispatchable: boolean;
  code?: string;
  reason: string;
  nextStep: string;
}

/** Preview only: an accepted check is permission to attempt dispatch, never evidence of payment. */
export async function previewDispatch(c: OrbitraSessionClient, tid: string, allocationId: string): Promise<DispatchPreview> {
  try {
    const ack = await allocationService.checkDispatchable(c, tid, allocationId);
    if (ack.accepted === true) {
      return { dispatchable: true, reason: "Checks passed. Nothing has been sent yet.", nextStep: "Dispatch to submit; settlement is shown only after evidence arrives." };
    }
    return { dispatchable: false, reason: "The dispatch check did not accept this allocation.", nextStep: "Review the allocation before trying again." };
  } catch (e) {
    const err = describeServiceError(e);
    const copy = DISPATCH_BLOCK_COPY[err.code];
    return { dispatchable: false, code: err.code, reason: copy?.reason ?? err.message, nextStep: copy?.nextStep ?? err.nextStep };
  }
}

export interface ReceiptLegRow {
  legId: string;
  beneficiary: string;
  net: string;
  state: ReceiptLeg["state"];
  finality: ReceiptLeg["finality"];
  /** Event reference, or null when none is recorded. */
  eventRef: string | null;
  evidenced: boolean;
}

/** Per-leg rows from Receipt.legs. Absent or empty legs yield no rows and `evidenced: false`; never "completed". */
export function receiptLegsView(receipt: Pick<Receipt, "legs"> | null | undefined): { rows: ReceiptLegRow[]; evidenced: boolean; label: string } {
  const legs = receipt?.legs ?? [];
  if (legs.length === 0) return { rows: [], evidenced: false, label: "Not yet evidenced" };
  const rows = legs.map((l) => ({
    legId: l.legId,
    beneficiary: l.beneficiary,
    net: l.net,
    state: l.state,
    finality: l.finality,
    eventRef: l.factId ?? null,
    evidenced: l.state === "APPLIED" && l.finality === "FINAL" && !!l.factId,
  }));
  const all = rows.every((r) => r.evidenced);
  return { rows, evidenced: all, label: all ? "Every leg applied with final evidence" : "Not yet evidenced for every leg" };
}

export interface SupplierDirectory {
  suppliers: Supplier[];
  payees: Payee[];
  invoices: Invoice[];
}

/** Loads suppliers, payees and invoices for the active treasury through the typed services. */
export function useSupplierDirectory() {
  const { state, getSessionClient } = useTreasury();
  const treasuryId = state.activeTreasuryId;
  const [dir, setDir] = useState<SupplierDirectory>({ suppliers: [], payees: [], invoices: [] });
  const [status, setStatus] = useState<"idle" | "loading" | "ready" | "error">("idle");
  const [error, setError] = useState<ApiError | null>(null);
  const reload = useCallback(async () => {
    const c = getSessionClient();
    if (!c || !treasuryId || !state.sessionAuthenticated) {
      setStatus("idle");
      return;
    }
    setStatus("loading");
    try {
      const suppliers = await listAll<Supplier>(c, `${treasuryBase(treasuryId)}/suppliers`);
      const [invoices, payeeLists] = await Promise.all([
        listAll<Invoice>(c, `${treasuryBase(treasuryId)}/invoices`),
        Promise.all(suppliers.map((s) => listAll<Payee>(c, `${treasuryBase(treasuryId)}/suppliers/${encodeURIComponent(s.id)}/payees`))),
      ]);
      setDir({ suppliers, invoices, payees: payeeLists.flat() });
      setError(null);
      setStatus("ready");
    } catch (e) {
      setError(describeServiceError(e));
      setStatus("error");
    }
  }, [getSessionClient, treasuryId, state.sessionAuthenticated]);
  useEffect(() => {
    void reload();
  }, [reload]);
  return { ...dir, status, error, reload, treasuryId };
}

/* ---- A83 · SET-16 directional capability, SET-07 isolated claims ---- */

/** Capability evidence older than this reads as UNKNOWN health, never OK. */
export const CAPABILITY_MAX_AGE_MS = 15 * 60 * 1000;

export interface DirectionalCapability {
  route: RouteId;
  direction: "OUTBOUND" | "INBOUND";
  actions: Action[];
  recovery: boolean;
  evidenceAgeMs: number | null;
  health: "OK" | "UNKNOWN";
  usable: boolean;
  reason: string;
}

/** Per-route view of what the UI may offer. Missing, unavailable, unverified or stale evidence is not usable. */
export function directionalCapability(
  route: RouteId,
  cap: RouteCapability | undefined,
  nowMs: number,
): DirectionalCapability {
  const meta = ROUTE_METADATA[route];
  const outbound = meta.sourceNetwork === "stellar:testnet";
  const checked = cap ? parseTimestampMs(cap.checkedAt) : null;
  const age = checked === null ? null : nowMs - checked;
  const fresh = age !== null && age >= 0 && age <= CAPABILITY_MAX_AGE_MS;
  const verified = cap?.evidence === "LIVE_VERIFIED" || cap?.evidence === "DOC_VERIFIED";
  // Inbound legs carry the transfer only: no destination action and no vault claim exists on them.
  const actions = !cap ? [] : outbound ? [...cap.actions] : cap.actions.filter((a) => a === "TRANSFER");
  const usable = Boolean(cap?.available) && verified && fresh;
  return {
    route,
    direction: outbound ? "OUTBOUND" : "INBOUND",
    actions,
    recovery: outbound && meta.supportsVaultRecovery,
    evidenceAgeMs: age,
    health: fresh ? "OK" : "UNKNOWN",
    usable,
    reason: !cap
      ? "No capability evidence for this route."
      : !fresh
        ? "Capability evidence is stale; health is unknown."
        : !verified
          ? "Route is not verified."
          : !cap.available
            ? cap.reason
            : "Available.",
  };
}

/** Same rejection the API applies: inbound action, ORBAX reverse, ORBLZ with USDC, stale or unverified route. */
export function checkRouteRequest(input: {
  route: string;
  asset: string;
  action: Action;
  cap: RouteCapability | undefined;
  nowMs: number;
}): InvoiceRuleResult {
  if (!(input.route in ROUTE_METADATA)) {
    return deny("UNSUPPORTED_ROUTE", "Route is not supported.", "Pick a route from the capability list.");
  }
  const route = input.route as RouteId;
  const meta = ROUTE_METADATA[route];
  if (meta.symbol !== "USDC" && meta.sourceNetwork !== "stellar:testnet") {
    return deny("UNSUPPORTED_ROUTE", `${meta.symbol} has no reverse direction.`, "Send it from Stellar only.");
  }
  if (!input.asset.toUpperCase().includes(meta.symbol)) {
    return deny("UNSUPPORTED_ROUTE", `${meta.symbol} route cannot carry this asset.`, "Choose the route for this asset.");
  }
  const dc = directionalCapability(route, input.cap, input.nowMs);
  if (!dc.actions.includes(input.action)) {
    return deny("ROUTE_OPERATION_UNSUPPORTED", `${input.action} is not supported ${dc.direction.toLowerCase()} on this route.`, "Use a supported operation.");
  }
  return dc.usable ? RULE_OK : deny("DEPENDENCY_UNAVAILABLE", dc.reason, "Refresh route health and retry later.");
}

/** Message delivery alone is not transfer proof: a received amount and a destination transaction are both required. */
export function isTransferProof(r: Pick<Receipt, "txId" | "messageId" | "actual"> | null): boolean {
  return Boolean(r && r.txId && r.messageId && isPositiveCanonicalAmount(r.actual));
}

/** Sum of claim balances the caller's tenant may act on; other tenants and unfunded states never count. */
export function effectiveClaim(claims: readonly RecoveryClaim[], orgId: string): bigint {
  return claims
    .filter((c) => c.orgId === orgId && c.state === "RECOVERABLE" && isCanonicalAmount(c.remaining))
    .reduce((sum, c) => sum + BigInt(c.remaining), 0n);
}

/** A claim debit must be the tenant's own and never exceed the isolated remaining balance. */
export function checkClaimDebit(claim: RecoveryClaim, orgId: string, amount: string): InvoiceRuleResult {
  if (claim.orgId !== orgId) return deny("NOT_FOUND", "Claim not found.", "Load a claim of the active organization.");
  if (!isPositiveCanonicalAmount(amount)) return deny("INVALID_AMOUNT", "Amount must be a positive integer.", "Enter the claim amount.");
  if (BigInt(amount) > BigInt(claim.remaining)) {
    return deny("INVALID_AMOUNT", "Amount exceeds the funded claim balance.", "Use the exact remaining claim.");
  }
  return RULE_OK;
}

/* ---- A85 · ledger, scoped audit and public verification from immutable snapshots ---- */

export type VerifiedReceipt = components["schemas"]["VerifiedReceipt"];
export type ReceiptLeg = components["schemas"]["ReceiptLeg"];
export type ShareProjection = components["schemas"]["Projection"];

/** A report older than this reads as stale; the export says so instead of passing as current. */
export const SNAPSHOT_MAX_AGE_MS = 15 * 60 * 1000;

const ZERO_HASH_RE = /^0x0{64}$/;

/** EVD-02: one or more legs, each with beneficiary, event reference and finality. Returns every gap. */
export function receiptCompleteness(r: Pick<VerifiedReceipt, "legs">): string[] {
  if (!Array.isArray(r.legs) || r.legs.length === 0) return ["Receipt has no leg records."];
  const gaps: string[] = [];
  r.legs.forEach((leg, i) => {
    const n = i + 1;
    if (!leg.beneficiary) gaps.push(`Leg ${n}: beneficiary missing.`);
    if (!leg.factId || ZERO_HASH_RE.test(leg.factId)) gaps.push(`Leg ${n}: event reference missing.`);
    if (!leg.finality) gaps.push(`Leg ${n}: finality missing.`);
    if (!isPositiveCanonicalAmount(String(leg.net))) gaps.push(`Leg ${n}: net amount invalid.`);
  });
  return gaps;
}

export type BundleVerdict = "COMPLETE" | "INCOMPLETE" | "CONFLICT" | "STALE";

export interface BundleVerification {
  verdict: BundleVerdict;
  /** Completion is claimed only for COMPLETE with every leg FINAL. */
  completed: boolean;
  reasons: string[];
}

/**
 * EVD-01: missing evidence, a conflicting ledger and a stale manifest are separate results.
 * Precedence is CONFLICT > INCOMPLETE > STALE so a contradiction is never reported as mere age.
 */
export function verifyBundle(args: {
  receipt: VerifiedReceipt;
  ledger: readonly LedgerEntry[];
  manifestDigest: string;
  nowMs: number;
  asOf: string;
}): BundleVerification {
  const { receipt, ledger, manifestDigest, nowMs, asOf } = args;
  const reasons: string[] = [];
  let verdict: BundleVerdict = "COMPLETE";
  const rank: Record<BundleVerdict, number> = { COMPLETE: 0, STALE: 1, INCOMPLETE: 2, CONFLICT: 3 };
  const raise = (v: BundleVerdict, why: string) => {
    reasons.push(why);
    if (rank[v] > rank[verdict]) verdict = v;
  };

  if (receipt.reconciliation === "CONFLICT") raise("CONFLICT", "Receipt reconciliation reports a conflict.");
  if (receipt.reconciliation === "UNKNOWN") raise("INCOMPLETE", "Receipt reconciliation is unknown.");
  for (const gap of receiptCompleteness(receipt)) raise("INCOMPLETE", gap);

  const netSum = (receipt.legs ?? []).reduce((s, l) => (isCanonicalAmount(String(l.net)) ? s + BigInt(l.net) : s), 0n);
  const ledgerFacts = new Set(ledger.map((e) => e.evidenceId));
  for (const leg of receipt.legs ?? []) {
    if (leg.factId && !ZERO_HASH_RE.test(leg.factId) && !ledgerFacts.has(leg.factId)) {
      raise("INCOMPLETE", `Ledger has no posting for event ${leg.factId}.`);
    }
  }
  if (ledger.length > 0 && ledgerFacts.size > 0) {
    const credited = ledger
      .filter((e) => (receipt.legs ?? []).some((l) => l.factId === e.evidenceId && l.asset === e.asset) && e.debit === "deposit")
      .reduce((s, e) => s + BigInt(e.amount), 0n);
    if (credited > 0n && credited !== netSum) {
      raise("CONFLICT", `Ledger deposits ${credited} differ from receipt legs ${netSum}.`);
    }
  }

  if (receipt.manifestDigest !== manifestDigest) raise("STALE", "Receipt manifest digest does not match the current manifest.");
  const asOfMs = parseTimestampMs(asOf);
  if (asOfMs === null || nowMs - asOfMs > SNAPSHOT_MAX_AGE_MS) raise("STALE", "Snapshot is older than the freshness limit.");

  const allFinal = (receipt.legs ?? []).length > 0 && (receipt.legs ?? []).every((l) => l.finality === "FINAL");
  return { verdict, completed: verdict === "COMPLETE" && allFinal, reasons };
}

export interface ExposureBreakdown {
  observed: bigint;
  reserved: bigint;
  inFlight: bigint;
  unresolved: bigint;
  settled: bigint;
  recovered: bigint;
  uncommitted: bigint;
}

/** RISK-01: in-flight is already debited from observed, so it is shown but never deducted again. */
export function exposureBreakdown(i: {
  observed: bigint;
  reserved: bigint;
  inFlight: bigint;
  unresolved: bigint;
  settled: bigint;
  recovered: bigint;
}): ExposureBreakdown {
  if (i.reserved > i.observed) throw new RangeError("Reserved exceeds observed balance.");
  return { ...i, uncommitted: i.observed - i.reserved };
}

/** Net balance per asset and bucket from postings: credit adds, debit subtracts. Duplicate posting keys count once. */
export function bucketBalances(entries: readonly LedgerEntry[]): Map<string, Map<string, bigint>> {
  const out = new Map<string, Map<string, bigint>>();
  const seen = new Set<string>();
  for (const e of entries) {
    if (seen.has(e.postingKey) || !isCanonicalAmount(e.amount)) continue;
    seen.add(e.postingKey);
    const m = out.get(e.asset) ?? new Map<string, bigint>();
    const amt = BigInt(e.amount);
    m.set(e.credit, (m.get(e.credit) ?? 0n) + amt);
    m.set(e.debit, (m.get(e.debit) ?? 0n) - amt);
    out.set(e.asset, m);
  }
  return out;
}

/** Ledger buckets to the RISK-01 view. Mapping is a UI convention: free=uncommitted, held=reserved, transit+bridge=in flight, claim=unresolved, deposit=settled, beneficiary=recovered. */
export function exposureFromLedger(entries: readonly LedgerEntry[], asset: string): ExposureBreakdown {
  const b = bucketBalances(entries).get(asset) ?? new Map<string, bigint>();
  const pos = (k: string) => {
    const v = b.get(k) ?? 0n;
    return v > 0n ? v : 0n;
  };
  const free = pos("free") + pos("opening");
  const held = pos("held");
  return exposureBreakdown({
    observed: free + held,
    reserved: held,
    inFlight: pos("transit") + pos("bridge"),
    unresolved: pos("claim"),
    settled: pos("deposit"),
    recovered: pos("beneficiary"),
  });
}

export interface JournalExport {
  asOf: string;
  stale: boolean;
  /** An exported file proves nothing by itself; verification needs the API or the detached bundle. */
  verifiedOffline: false;
  assets: { asset: string; debits: string; credits: string; balanced: boolean; fees: string; postings: number }[];
  duplicatePostingKeys: string[];
  entries: LedgerEntry[];
}

/** B2B-15: per-asset debit and credit totals, with duplicate postings flagged rather than summed. */
export function buildJournalExport(entries: readonly LedgerEntry[], asOf: string, nowMs: number): JournalExport {
  const seen = new Set<string>();
  const dupes: string[] = [];
  const kept: LedgerEntry[] = [];
  for (const e of entries) {
    if (seen.has(e.postingKey)) {
      dupes.push(e.postingKey);
      continue;
    }
    seen.add(e.postingKey);
    kept.push(e);
  }
  const by = new Map<string, { d: bigint; c: bigint; fees: bigint; n: number }>();
  for (const e of kept) {
    const row = by.get(e.asset) ?? { d: 0n, c: 0n, fees: 0n, n: 0 };
    const amt = isCanonicalAmount(e.amount) ? BigInt(e.amount) : 0n;
    row.d += amt;
    row.c += amt;
    if (e.debit === "fees") row.fees += amt;
    row.n += 1;
    by.set(e.asset, row);
  }
  const asOfMs = parseTimestampMs(asOf);
  return {
    asOf,
    stale: asOfMs === null || nowMs - asOfMs > SNAPSHOT_MAX_AGE_MS,
    verifiedOffline: false,
    assets: [...by.entries()].map(([asset, r]) => ({
      asset,
      debits: r.d.toString(),
      credits: r.c.toString(),
      balanced: r.d === r.c && kept.filter((e) => e.asset === asset && !isCanonicalAmount(e.amount)).length === 0,
      fees: r.fees.toString(),
      postings: r.n,
    })),
    duplicatePostingKeys: dupes,
    entries: kept,
  };
}

/** Hex SHA-256 over a stable JSON rendering (sorted keys), so a snapshot can be compared later. */
export async function snapshotDigest(payload: unknown): Promise<string> {
  const canon = (v: unknown): unknown =>
    Array.isArray(v)
      ? v.map(canon)
      : v && typeof v === "object"
        ? Object.fromEntries(Object.entries(v as Record<string, unknown>).sort(([a], [b]) => (a < b ? -1 : 1)).map(([k, x]) => [k, canon(x)]))
        : typeof v === "bigint"
          ? v.toString()
          : v;
  const bytes = new TextEncoder().encode(JSON.stringify(canon(payload)));
  const hash = new Uint8Array(await globalThis.crypto.subtle.digest("SHA-256", bytes));
  return "0x" + Array.from(hash, (b) => b.toString(16).padStart(2, "0")).join("");
}

/** Audit hash chain: each event's `previous` must equal the prior event's digest. Returns the first break index or -1. */
export function auditChainBreak(events: readonly AuditEvent[]): number {
  for (let i = 1; i < events.length; i++) {
    if (events[i].previous !== events[i - 1].digest) return i;
  }
  return -1;
}

/** EVD-13: public view of a shared projection keeps only status, scope and, when consented, asset and amount. */
export function redactSharedProjection(p: ShareProjection): Pick<ShareProjection, "status" | "scope" | "asset" | "amount" | "scale" | "verifiedAt"> {
  const out: Pick<ShareProjection, "status" | "scope" | "asset" | "amount" | "scale" | "verifiedAt"> = { status: p.status, scope: p.scope };
  if (p.amount !== undefined) {
    out.amount = p.amount;
    if (p.asset !== undefined) out.asset = p.asset;
    if (p.scale !== undefined) out.scale = p.scale;
  }
  if (p.verifiedAt !== undefined) out.verifiedAt = p.verifiedAt;
  return out;
}

export type PublicVerifyOutcome =
  | { kind: "SHOWN"; projection: ReturnType<typeof redactSharedProjection> }
  | { kind: "DENIED"; status: number }
  | { kind: "OFFLINE" }
  | { kind: "ERROR"; status: number };

/** Unauthenticated read. A revoked, expired or unknown share reads as DENIED; a network failure never reads as verified. */
export async function verifyPublicShare(
  fetchFn: typeof fetch,
  receiptId: string,
  token: string,
): Promise<PublicVerifyOutcome> {
  let res: Response;
  try {
    res = await fetchFn(`/api/v1/public/receipts/${encodeURIComponent(receiptId)}/verify`, {
      method: "POST",
      headers: { Accept: "application/json", "Content-Type": "application/json" },
      body: JSON.stringify({ token }),
      credentials: "omit",
      cache: "no-store",
    });
  } catch {
    return { kind: "OFFLINE" };
  }
  if (res.status === 401 || res.status === 403 || res.status === 404 || res.status === 410) return { kind: "DENIED", status: res.status };
  if (!res.ok) return { kind: "ERROR", status: res.status };
  try {
    return { kind: "SHOWN", projection: redactSharedProjection((await res.json()) as ShareProjection) };
  } catch {
    return { kind: "ERROR", status: res.status };
  }
}

export const shareService = {
  create: async (c: OrbitraSessionClient, tid: string, intentId: string, body: components["schemas"]["CreateShareInput"], key = newKey()) =>
    (await c.requestJson<components["schemas"]["Share"]>("POST", `${treasuryBase(tid)}/intents/${encodeURIComponent(intentId)}/shares`, { body, requiresCsrf: true, idempotencyKey: key })).data,
  revoke: async (c: OrbitraSessionClient, tid: string, receiptId: string, key = newKey()) =>
    (await c.requestJson<components["schemas"]["RevisionAck"]>("DELETE", `${treasuryBase(tid)}/shares/${encodeURIComponent(receiptId)}`, { requiresCsrf: true, idempotencyKey: key })).data,
};

/* ---- B08 invoice controls and C04 enterprise imports. Only server replies are shown. ---- */

type Schema = components["schemas"];

/** A write is "definitely refused" only on a 4xx; anything else may have been applied. */
export function isOutcomeUnknown(e: unknown): boolean {
  return !(e instanceof SessionError && e.status >= 400 && e.status < 500);
}

const unresolvedKeys = new Map<string, string>();

/** Same request after an unknown outcome reuses its idempotency key, so a resubmit cannot apply twice. */
async function tradeCall<T>(c: OrbitraSessionClient, method: "GET" | "POST" | "PUT" | "DELETE", tid: string, path: string, body?: unknown): Promise<T> {
  const url = `${treasuryBase(tid)}${path}`;
  if (method === "GET") return (await c.requestJson<T>(method, url)).data;
  const id = `${method} ${url} ${JSON.stringify(body ?? null)}`;
  const key = unresolvedKeys.get(id) ?? newKey();
  unresolvedKeys.set(id, key);
  try {
    const r = await c.requestJson<T>(method, url, { body, requiresCsrf: true, idempotencyKey: key });
    unresolvedKeys.delete(id);
    return r.data;
  } catch (e) {
    if (!isOutcomeUnknown(e)) unresolvedKeys.delete(id);
    throw e;
  }
}

/** UTC time ending in Z to epoch seconds. */
export function epochSeconds(iso: string): number {
  const ms = parseTimestampMs(iso.trim());
  if (ms === null || !/Z$/.test(iso.trim())) throw new Error(`Time must be UTC ending in Z, for example 2026-12-31T00:00:00Z. Got "${iso}".`);
  return Math.floor(ms / 1000);
}

/** One record per non-empty line, comma separated. Trailing optional cells may be absent. */
export function parseLines(text: string, keys: readonly string[], optional = 0): Record<string, string>[] {
  const lines = text.split(/\r?\n/).filter((l) => l.trim());
  if (!lines.length) throw new Error(`Enter at least one line: ${keys.join(",")}`);
  return lines.map((line, i) => {
    const cells = line.split(",").map((x) => x.trim());
    if (cells.length > keys.length || cells.length < keys.length - optional || cells.some((x) => !x)) {
      throw new Error(`Line ${i + 1} must be: ${keys.join(",")}`);
    }
    return Object.fromEntries(cells.map((v, k) => [keys[k], v]));
  });
}

const seg = encodeURIComponent;

export const tradeService = {
  createOrder: (c: OrbitraSessionClient, t: string, b: Schema["OrderTermsInput"]) => tradeCall<Schema["OrderRevision"]>(c, "POST", t, "/orders", b),
  order: (c: OrbitraSessionClient, t: string, id: string) => tradeCall<Schema["Order"]>(c, "GET", t, `/orders/${seg(id)}`),
  reviseOrder: (c: OrbitraSessionClient, t: string, id: string, b: Schema["OrderTermsInput"]) => tradeCall<Schema["OrderRevision"]>(c, "POST", t, `/orders/${seg(id)}/revisions`, b),
  decideOrder: (c: OrbitraSessionClient, t: string, id: string, b: Schema["OrderDecisionInput"]) => tradeCall<Schema["OrderDecision"]>(c, "POST", t, `/orders/${seg(id)}/decision`, b),
  linkInvoice: (c: OrbitraSessionClient, t: string, id: string, b: Schema["OrderInvoiceInput"]) => tradeCall<Schema["OrderInvoiceLink"]>(c, "POST", t, `/orders/${seg(id)}/invoice`, b),
  addDocument: (c: OrbitraSessionClient, t: string, id: string, b: Schema["OrderDocumentInput"]) => tradeCall<Schema["OrderDocument"]>(c, "POST", t, `/orders/${seg(id)}/documents`, b),
  milestones: (c: OrbitraSessionClient, t: string, inv: string) => tradeCall<Schema["Milestones"]>(c, "GET", t, `/invoices/${seg(inv)}/milestones`),
  setMilestones: (c: OrbitraSessionClient, t: string, inv: string, b: Schema["MilestonesInput"]) => tradeCall<Schema["MilestonesRevision"]>(c, "POST", t, `/invoices/${seg(inv)}/milestones`, b),
  addVerdict: (c: OrbitraSessionClient, t: string, inv: string, m: string, b: Schema["MilestoneVerdictInput"]) => tradeCall<Schema["MilestoneVerdict"]>(c, "POST", t, `/invoices/${seg(inv)}/milestones/${seg(m)}/verdicts`, b),
  addSource: (c: OrbitraSessionClient, t: string, b: Schema["MilestoneSourceInput"]) => tradeCall<Schema["CreatedRecord"]>(c, "POST", t, "/milestone-sources", b),
  revokeSource: (c: OrbitraSessionClient, t: string, id: string) => tradeCall<Schema["MilestoneSourceRevocation"]>(c, "POST", t, `/milestone-sources/${seg(id)}/revoke`),
  checkBatch: (c: OrbitraSessionClient, t: string, csv: string) => tradeCall<Schema["InvoiceBatchPreview"]>(c, "POST", t, "/invoice-batches/dry-run", { csv }),
  importBatch: (c: OrbitraSessionClient, t: string, csv: string, digest: string) => tradeCall<Schema["InvoiceBatchResult"]>(c, "POST", t, "/invoice-batches", { csv, digest }),
  rights: (c: OrbitraSessionClient, t: string, a: string) => tradeCall<Schema["AllocationRights"]>(c, "GET", t, `/allocations/${seg(a)}/rights`),
  cancelAllocation: (c: OrbitraSessionClient, t: string, a: string) => tradeCall<Schema["AllocationCancellation"]>(c, "POST", t, `/allocations/${seg(a)}/cancel`),
  dispute: (c: OrbitraSessionClient, t: string, a: string, reason: string) => tradeCall<Schema["PaymentDispute"]>(c, "POST", t, `/allocations/${seg(a)}/disputes`, { reason }),
  resolveDispute: (c: OrbitraSessionClient, t: string, d: string, resolution: string) => tradeCall<Schema["PaymentDisputeResolution"]>(c, "POST", t, `/disputes/${seg(d)}/resolve`, { resolution }),
  createRecurring: (c: OrbitraSessionClient, t: string, b: Schema["RecurringInput"]) => tradeCall<Schema["CreatedRecord"]>(c, "POST", t, "/recurring", b),
  recurring: (c: OrbitraSessionClient, t: string, id: string) => tradeCall<Schema["RecurringSchedule"]>(c, "GET", t, `/recurring/${seg(id)}`),
  runRecurring: (c: OrbitraSessionClient, t: string, id: string) => tradeCall<Schema["RecurringRun"]>(c, "POST", t, `/recurring/${seg(id)}/run`),
  skipRecurring: (c: OrbitraSessionClient, t: string, id: string) => tradeCall<Schema["RecurringSkip"]>(c, "POST", t, `/recurring/${seg(id)}/skip`),
  stopRecurring: (c: OrbitraSessionClient, t: string, id: string) => tradeCall<Schema["RecurringStop"]>(c, "POST", t, `/recurring/${seg(id)}/stop`),
  createPayroll: (c: OrbitraSessionClient, t: string, b: { period: string; asset: string; rows: Schema["PayrollExport"]["rows"] }) => tradeCall<Schema["PayrollRun"]>(c, "POST", t, "/payroll-runs", b),
  payrollSummary: (c: OrbitraSessionClient, t: string, r: string) => tradeCall<Schema["PayrollSummary"]>(c, "GET", t, `/payroll-runs/${seg(r)}/summary`),
  payrollExport: (c: OrbitraSessionClient, t: string, r: string) => tradeCall<Schema["PayrollExport"]>(c, "GET", t, `/payroll-runs/${seg(r)}/export`),
  payslip: (c: OrbitraSessionClient, t: string, r: string, e: string) => tradeCall<Schema["Payslip"]>(c, "GET", t, `/payroll-runs/${seg(r)}/payslips/${seg(e)}`),
  setExportRight: (c: OrbitraSessionClient, t: string, user: string, allow: boolean) => tradeCall<Schema["PayrollRight"]>(c, allow ? "PUT" : "DELETE", t, `/payroll-rights/${seg(user)}`),
  createErp: (c: OrbitraSessionClient, t: string, publicKey: string) => tradeCall<Schema["CreatedRecord"]>(c, "POST", t, "/erp-connections", { publicKey }),
  erpImport: (c: OrbitraSessionClient, t: string, con: string, b: Schema["ErpImportInput"]) => tradeCall<Schema["ErpImportResult"]>(c, "POST", t, `/erp-connections/${seg(con)}/imports`, b),
  erpEvent: (c: OrbitraSessionClient, t: string, con: string, b: Schema["ErpEventInput"]) => tradeCall<Schema["ErpObject"]>(c, "POST", t, `/erp-connections/${seg(con)}/events`, b),
  erpObject: (c: OrbitraSessionClient, t: string, con: string, ext: string) => tradeCall<Schema["ErpObject"]>(c, "GET", t, `/erp-connections/${seg(con)}/objects/${seg(ext)}`),
  registerWebhook: (c: OrbitraSessionClient, t: string, url: string) => tradeCall<Schema["WebhookEndpoint"]>(c, "POST", t, "/webhook-endpoints", { url }),
  verifyWebhook: (c: OrbitraSessionClient, t: string, id: string, b: Schema["WebhookVerifyInput"]) => tradeCall<Schema["WebhookVerification"]>(c, "POST", t, `/webhook-endpoints/${seg(id)}/verify`, b),
  disableWebhook: (c: OrbitraSessionClient, t: string, id: string) => tradeCall<Schema["WebhookDisabled"]>(c, "DELETE", t, `/webhook-endpoints/${seg(id)}`),
  webhookDeliveries: (c: OrbitraSessionClient, t: string, id: string) => tradeCall<Schema["WebhookDeliveryList"]>(c, "GET", t, `/webhook-endpoints/${seg(id)}/deliveries`),
};
