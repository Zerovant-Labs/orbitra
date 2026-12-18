"use client";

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
  OrbitraSessionClient,
  SessionError,
  clearPendingIntentSnapshot,
  restoreIntentAfterReload,
  savePendingIntentSnapshot,
} from "./session";
import {
  WalletError,
  connectEvmWallet,
  connectStellarWallet,
  parsePreparedEnvelope,
  subscribeWalletEvents,
  type Eip1193Provider,
  type FreighterLikeProvider,
  type SubmitReferenceResult,
} from "./wallet";

export type Role = components["schemas"]["Role"];
export type RouteId = components["schemas"]["RouteId"];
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
  | "recordTransaction";

export type PermissionGroup =
  | "PUBLIC"
  | "MEMBER"
  | "HUMAN"
  | "PROPOSER"
  | "PLANNER"
  | "SIGNER"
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

  if (ctx.simulatedState === "expired" || (options.requiresFreshQuote && options.quoteExpiresAt && Date.parse(options.quoteExpiresAt) < Date.parse("2026-12-18T12:00:00Z"))) {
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

export function isCanonicalAmount(value: string): boolean {
  return /^(0|[1-9][0-9]{0,37})$/.test(value.trim());
}

export function isPositiveCanonicalAmount(value: string): boolean {
  return /^[1-9][0-9]{0,37}$/.test(value.trim());
}

export function hasSeventhDigitDust(value: string): boolean {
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
  return /^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$/.test(value.trim());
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
  nativeXlm: "stellar:testnet/native/XLM",
  zeroHash: "0x0000000000000000000000000000000000000000000000000000000000000001",
} as const;

export interface IntentBundle {
  intent: Intent;
  route: RouteId;
  asset: string;
  destinationAsset: string;
  sourceGross: string;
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
  theme: "ember" | "dark";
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
  activePreparation: Prepared | null;
  pendingGovernanceContext: { kind: string; targetId?: string } | null;
  unknownTxHashes: Record<string, string>;
  discardedPreparationReason: string | null;
  toast: string | null;
  lastError: ApiError | null;
  lastObservedAt: string;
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

  return {
    mode: "LOCAL",
    backendReachable: false,
    role: "ADMIN",
    walletConnected: true,
    sessionAuthenticated: true,
    activeNetwork: "stellar:testnet",
    activeAddress: FIXTURE_IDS.stellarAdmin,
    simulatedState: "normal",
    theme: "ember",
    activeTreasuryId: FIXTURE_IDS.primaryTreasuryId,
    treasuries: [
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
    accounts: [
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
    balances: [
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
    policies: [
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
    delegations: [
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
    proposals: [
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
    quotes: [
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
    intents,
    ledger: [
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
    audit: [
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
    lastObservedAt: "2026-12-18T12:00:00Z",
  };
}

export function buildReportSnapshot(state: WorkspaceState): Report {
  const treasuryLedger = state.ledger.filter((e) => e.treasuryId === state.activeTreasuryId);
  const treasuryAudit = state.audit.filter((e) => e.treasuryId === state.activeTreasuryId);
  return {
    asOf: state.lastObservedAt,
    ledger: treasuryLedger,
    audit: treasuryAudit,
    next: "END",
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
  setTheme: (theme: "ember" | "dark") => void;
  switchTreasury: (treasuryId: string) => void;
  refreshObservations: () => void;
  clearToast: () => void;
  setToast: (message: string) => void;
  verifyChallenge: (walletAddress: string, kind: "SEP10" | "SIWE") => ActionGuardResult;
  createTreasuryDraft: (name: string, admins: string[], operators: string[]) => ActionGuardResult;
  linkAccountAddress: (address: string, network: NetworkId) => ActionGuardResult;
  unlinkAccountAddress: (accountId: string, reason: string) => ActionGuardResult;
  createPolicyDraft: (rules: Rules) => ActionGuardResult;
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
  toggleTreasuryPause: (pause: boolean) => ActionGuardResult;
  signPreparedOperation: () => void;
  rejectPreparedOperation: () => void;
  connectBrowserWallet: (preferredKind?: "SEP10" | "SIWE") => Promise<ActionGuardResult>;
  issueWalletChallenge: (
    walletAddress: string,
    kind: "SEP10" | "SIWE"
  ) => Promise<{ guard: ActionGuardResult; challengeId?: string; payload?: string }>;
  verifyWalletSession: (
    walletAddress: string,
    kind: "SEP10" | "SIWE",
    challengeId?: string,
    challengePayload?: string
  ) => Promise<ActionGuardResult>;
  signAndBroadcastPrepared: (
    prepared: Prepared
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

export function TreasuryProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<WorkspaceState>(() => createInitialWorkspaceState());
  const [hydrated, setHydrated] = useState(false);
  const sessionClientRef = useRef<OrbitraSessionClient | null>(null);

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
            toast: SCREEN_STATES.disconnected,
          }));
        },
      });
    }
    return sessionClientRef.current;
  }, []);

  useEffect(() => {
    try {
      const saved = window.sessionStorage.getItem(STORAGE_KEY);
      if (saved) {
        const parsed = JSON.parse(saved) as Partial<WorkspaceState>;
        if (
          parsed &&
          (parsed.mode === "LOCAL" || parsed.mode === "TESTNET") &&
          Array.isArray(parsed.treasuries)
        ) {
          const normalizedTheme = parsed.theme === "dark" ? "dark" : "ember";
          setState((prev) => ({
            ...prev,
            ...parsed,
            mode: parsed.mode === "TESTNET" ? "TESTNET" : "LOCAL",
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
        if (!apiConfigured) {
          const rtRes = await window
            .fetch("/api/runtime", { credentials: "same-origin" })
            .catch(() => null);
          if (cancelled || !rtRes || !rtRes.ok) {
            return;
          }
          const rt = (await rtRes.json().catch(() => null)) as
            | { mode?: "LOCAL" | "TESTNET"; apiConfigured?: boolean }
            | null;
          if (cancelled || !rt) {
            return;
          }
          apiConfigured = Boolean(rt.apiConfigured);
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
        const caps = await client.requestJson<{ mode: "LOCAL" | "TESTNET" }>(
          "GET",
          "/api/v1/capabilities"
        );
        if (cancelled) {
          return;
        }
        const restored = await restoreIntentAfterReload(client, window.sessionStorage, {
          stopOnRecoverable: true,
        });
        if (cancelled) {
          return;
        }
        setState((prev) => ({
          ...prev,
          mode:
            caps.data.mode === "TESTNET" || runtimeMode === "TESTNET"
              ? "TESTNET"
              : prev.mode,
          backendReachable: true,
          role: restored.identity ? restored.identity.user.role : prev.role,
          activeAddress: restored.identity
            ? restored.identity.user.wallet
            : prev.activeAddress,
          walletConnected: restored.identity ? true : prev.walletConnected,
          sessionAuthenticated: restored.identity ? true : prev.sessionAuthenticated,
          toast: restored.pending ? restored.message : prev.toast,
        }));
      } catch {
        // Preserve offline LOCAL workspace gracefully when API probe is unavailable
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [hydrated, getSessionClient]);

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
    try {
      window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
      // Ignore storage quota issues
    }
  }, [state, hydrated]);

  useEffect(() => {
    if (typeof document === "undefined") {
      return;
    }
    const next = state.theme === "dark" ? "dark" : "ember";
    document.documentElement.setAttribute("data-theme", next);
    try {
      window.localStorage.setItem("orbitra-hero-light", next);
    } catch {
      /* Ignore storage unavailable */
    }
  }, [state.theme]);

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

  const setTheme = useCallback((theme: "ember" | "dark") => {
    setState((prev) => ({ ...prev, theme, toast: TOAST_COPY.saved }));
  }, []);

  const clearToast = useCallback(() => {
    setState((prev) => ({ ...prev, toast: null }));
  }, []);

  const setToast = useCallback((message: string) => {
    setState((prev) => ({ ...prev, toast: message }));
  }, []);

  const switchTreasury = useCallback((treasuryId: string) => {
    setState((prev) => ({
      ...prev,
      activeTreasuryId: treasuryId,
      activePreparation: null,
      pendingGovernanceContext: null,
      lastError: null,
      lastObservedAt: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    }));
  }, []);

  const refreshObservations = useCallback(() => {
    setState((prev) => ({
      ...prev,
      simulatedState: prev.simulatedState === "stale" ? "normal" : prev.simulatedState,
      lastObservedAt: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
      balances: prev.balances.map((b) => ({ ...b, stale: false })),
    }));
  }, []);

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
  }, []);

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
    [guard, state.activeAddress]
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
    [guard, state.accounts.length, state.activeTreasuryId]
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
      setState((prev) => ({
        ...prev,
        accounts: prev.accounts.map((acc) => (acc.id === accountId ? { ...acc, enabled: false } : acc)),
        toast: TOAST_COPY.recorded,
      }));
      return g;
    },
    [guard]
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
    [guard, state.policies, state.activeTreasuryId]
  );

  const simulatePolicyRules = useCallback(
    (policyId: string, gross: string): { guard: ActionGuardResult; decision?: Decision } => {
      const g = guard("simulate", { isWrite: false });
      if (!g.allowed) {
        return { guard: g };
      }
      const policy = state.policies.find((p) => p.id === policyId);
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
      if (!isPositiveCanonicalAmount(gross) || hasSeventhDigitDust(gross)) {
        return {
          guard: g,
          decision: {
            allowed: false,
            reasons: ["INVALID_AMOUNT: Reject seventh-digit dust or non-canonical integer string."],
            snapshot: FIXTURE_IDS.zeroHash,
          },
        };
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
            ? ["Fixture simulation passed against displayed balances and limits."]
            : ["POLICY_DENIED: Requested gross exceeds policy perIntent, daily, or exposure limit."],
          snapshot: FIXTURE_IDS.zeroHash,
        },
      };
    },
    [guard, state.policies]
  );

  const preparePolicyPhase = useCallback(
    (policyId: string, phase: "ACTIVATE" | "REVOKE"): ActionGuardResult => {
      const op: OperationId = phase === "ACTIVATE" ? "activate" : "revokePolicy";
      const g = guard(op, { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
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
    [guard, state.activeAddress]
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
    [guard, state.activeAddress, state.activeTreasuryId, state.delegations.length]
  );

  const revokeDelegation = useCallback(
    (delegationId: string): ActionGuardResult => {
      const g = guard("revokeDelegation", { expectedNetwork: "stellar:testnet" });
      if (!g.allowed) {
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
    [guard, state.activeAddress]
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
      if (BigInt(target) > BigInt(del.cap)) {
        return {
          allowed: false,
          errorCode: "POLICY_DENIED",
          reason: "Target exceeds delegation cap.",
          nextStep: "Lower target amount within the granted proposal ceiling.",
        };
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
    [guard, state.delegations, state.proposals.length, state.activeTreasuryId, state.quotes]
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
      if (!isPositiveCanonicalAmount(gross) || hasSeventhDigitDust(gross) || !isValidAddress(beneficiary)) {
        return {
          guard: {
            allowed: false,
            errorCode: "INVALID_AMOUNT",
            reason: "Amount or precision is invalid.",
            nextStep: "Check atomic units (reject 7th-digit dust) and beneficiary address.",
          },
        };
      }
      const msgUnits = BigInt(gross) / 10n;
      const feeEst = 50000n;
      const feeCap = 60000n;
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
        destinationAsset: FIXTURE_IDS.usdcSepoliaAsset,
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
      const bundle = state.intents.find((i) => i.intent.id === intentId);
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
      const policy = state.policies.find((p) => p.id === bundle.intent.policyId);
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

  const prepareIntentOperation = useCallback(
    (intentId: string, phase: Phase, approveDecision = true): ActionGuardResult => {
      const bundle = state.intents.find((i) => i.intent.id === intentId);
      const op: OperationId =
        phase === "APPROVE"
          ? "approve"
          : phase === "RETRY"
          ? "retry"
          : phase === "RECLAIM"
          ? "reclaim"
          : "prepare";
      const expectedNetwork: NetworkId =
        phase === "RETRY" || phase === "RECLAIM" ? "eip155:11155111" : "stellar:testnet";

      const g = guard(op, {
        expectedNetwork,
        hasUnknownSubmission: bundle?.intent.status === "SUBMISSION_UNKNOWN",
        isBeneficiaryWallet:
          phase === "RETRY" || phase === "RECLAIM"
            ? state.activeAddress.toLowerCase() === (bundle?.beneficiary ?? "").toLowerCase()
            : true,
        bypassPause: phase === "RETRY" || phase === "RECLAIM",
      });
      if (!g.allowed) {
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
      const bundle = state.intents.find((i) => i.intent.id === intentId);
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
    [guard, state.intents, state.role]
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
      void client.logout().catch(() => {});
    }
    setState((prev) => ({
      ...prev,
      walletConnected: false,
      sessionAuthenticated: false,
      activePreparation: null,
      pendingGovernanceContext: null,
      discardedPreparationReason: null,
      toast: TOAST_COPY.disconnected,
    }));
  }, [getSessionClient, state.backendReachable]);

  const connectBrowserWallet = useCallback(
    async (preferredKind?: "SEP10" | "SIWE"): Promise<ActionGuardResult> => {
      const kind: "SEP10" | "SIWE" =
        preferredKind ?? (state.activeNetwork === "eip155:11155111" ? "SIWE" : "SEP10");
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
    [state.activeNetwork, state.mode]
  );

  const issueWalletChallenge = useCallback(
    async (
      walletAddress: string,
      kind: "SEP10" | "SIWE"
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
          const ch = await client.requestChallenge({
            orgId: FIXTURE_IDS.orgId,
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
      return {
        guard: { allowed: true, reason: "", nextStep: "" },
        challengeId: "local-challenge",
        payload: "Orbitra LOCAL SEP-10 challenge",
      };
    },
    [getSessionClient, state.backendReachable]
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
              params: [challengePayload ?? challengeId, walletAddress.trim()],
            });
            signature = String(signed ?? "");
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
            if (freighter?.signMessage) {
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
          setState((prev) => ({
            ...prev,
            walletConnected: true,
            sessionAuthenticated: true,
            role: identity.user.role,
            activeAddress: identity.user.wallet,
            activeNetwork: kind === "SIWE" ? "eip155:11155111" : "stellar:testnet",
            toast: `Authenticated session for ${identity.user.wallet}.`,
          }));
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
    [getSessionClient, state.backendReachable, verifyChallenge]
  );

  const signAndBroadcastPrepared = useCallback(
    async (prepared: Prepared): Promise<{ outcome: "CONFIRMED" | "UNKNOWN"; txHash: string }> => {
      if (prepared.network === "stellar:testnet") {
        const freighter = (window as unknown as { freighterApi?: FreighterLikeProvider }).freighterApi;
        if (freighter?.signTransaction && prepared.unsigned !== "Zml4dHVyZQ==") {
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
          const envelope = parsePreparedEnvelope(prepared.unsigned);
          if (envelope.digest && /^0x[0-9a-f]{64}$/i.test(envelope.digest)) {
            return { outcome: "CONFIRMED", txHash: envelope.digest.toLowerCase() };
          }
          return { outcome: "CONFIRMED", txHash: prepared.digest };
        }
        if (state.mode === "TESTNET") {
          throw new WalletError(
            "WALLET_UNAVAILABLE",
            SCREEN_STATES.disconnected,
            "Connect Freighter on Stellar Testnet to sign and broadcast this transaction."
          );
        }
        return { outcome: "CONFIRMED", txHash: prepared.digest };
      }

      const eth = (window as unknown as { ethereum?: Eip1193Provider }).ethereum;
      if (eth && prepared.unsigned !== "Zml4dHVyZQ==") {
        const envelope = parsePreparedEnvelope(prepared.unsigned);
        const txHashRaw = await eth.request({
          method: "eth_sendTransaction",
          params: [
            {
              from: prepared.signer,
              to: envelope.contractTarget,
            },
          ],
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
    [state.mode]
  );

  const submitPreparedReferenceToApi = useCallback(
    async (payload: { preparationId: string; network: NetworkId; txHash: string }) => {
      if (typeof window !== "undefined" && state.pendingGovernanceContext?.kind === "INTENT" && state.pendingGovernanceContext.targetId) {
        savePendingIntentSnapshot(window.sessionStorage, {
          intentId: state.pendingGovernanceContext.targetId,
          treasuryId: state.activeTreasuryId,
          preparationId: payload.preparationId,
          txHash: payload.txHash,
          submissionUnknown: false,
          savedAt: new Date().toISOString(),
        });
      }
      const client = getSessionClient();
      if (
        state.backendReachable &&
        client &&
        state.pendingGovernanceContext?.kind === "INTENT" &&
        state.pendingGovernanceContext.targetId
      ) {
        await client.submitIntentReference({
          intentId: state.pendingGovernanceContext.targetId,
          preparationId: payload.preparationId,
          network: payload.network,
          txHash: payload.txHash,
        });
        if (typeof window !== "undefined") {
          clearPendingIntentSnapshot(window.sessionStorage);
        }
      }
    },
    [getSessionClient, state.activeTreasuryId, state.backendReachable, state.pendingGovernanceContext]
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
      signPreparedOperation();
    },
    [signPreparedOperation]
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
      linkAccountAddress,
      unlinkAccountAddress,
      createPolicyDraft,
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
      linkAccountAddress,
      unlinkAccountAddress,
      createPolicyDraft,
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
      signOutSession,
      resetFixtures,
    ]
  );

  return createElement(TreasuryContext.Provider, { value }, children);
}
