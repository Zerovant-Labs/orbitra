import type { components } from "@orbitra/generated-types";
import { OrbitraError, OrbitraUnavailableError } from "./index.ts";

export type R3Role = components["schemas"]["Role"];
export type R3NetworkId = components["schemas"]["NetworkId"];
export type R3Phase = components["schemas"]["Phase"];
export type R3Challenge = components["schemas"]["Challenge"];
export type R3User = components["schemas"]["User"];
export type R3Identity = components["schemas"]["Identity"];
export type R3Prepared = components["schemas"]["Prepared"];
export type R3Error = components["schemas"]["Error"];
export type TreasuryMember = components["schemas"]["TreasuryMember"];
export type TreasuryMemberInput = components["schemas"]["TreasuryMemberInput"];
export type TreasuryMemberChange = components["schemas"]["TreasuryMemberChange"];
export type AllocationCancellation = components["schemas"]["AllocationCancellation"];
export type AllocationRights = components["schemas"]["AllocationRights"];
export type BreakerResetInput = components["schemas"]["BreakerResetInput"];
export type BreakerResetResult = components["schemas"]["BreakerResetResult"];
export type CreatedRecord = components["schemas"]["CreatedRecord"];
export type DepegAckInput = components["schemas"]["DepegAckInput"];
export type DepegAckResult = components["schemas"]["DepegAckResult"];
export type ErpConnectionInput = components["schemas"]["ErpConnectionInput"];
export type ErpEventInput = components["schemas"]["ErpEventInput"];
export type ErpImportInput = components["schemas"]["ErpImportInput"];
export type ErpImportResult = components["schemas"]["ErpImportResult"];
export type ErpObject = components["schemas"]["ErpObject"];
export type EvidenceAcceptance = components["schemas"]["EvidenceAcceptance"];
export type EvidenceAcceptanceInput = components["schemas"]["EvidenceAcceptanceInput"];
export type EvidenceAccepted = components["schemas"]["EvidenceAccepted"];
export type EvidenceAccessPage = components["schemas"]["EvidenceAccessPage"];
export type EvidenceAttestation = components["schemas"]["EvidenceAttestation"];
export type EvidenceAttestationInput = components["schemas"]["EvidenceAttestationInput"];
export type EvidenceDisclosure = components["schemas"]["EvidenceDisclosure"];
export type EvidenceGrant = components["schemas"]["EvidenceGrant"];
export type EvidenceGrantInput = components["schemas"]["EvidenceGrantInput"];
export type EvidenceGrantPage = components["schemas"]["EvidenceGrantPage"];
export type EvidenceGrantRevocation = components["schemas"]["EvidenceGrantRevocation"];
export type EvidenceGrantRevokeInput = components["schemas"]["EvidenceGrantRevokeInput"];
export type EvidenceInput = components["schemas"]["EvidenceInput"];
export type EvidenceKey = components["schemas"]["EvidenceKey"];
export type EvidenceKeyInput = components["schemas"]["EvidenceKeyInput"];
export type EvidenceKeyRevocation = components["schemas"]["EvidenceKeyRevocation"];
export type EvidenceKeyRevokeInput = components["schemas"]["EvidenceKeyRevokeInput"];
export type EvidencePage = components["schemas"]["EvidencePage"];
export type EvidencePayment = components["schemas"]["EvidencePayment"];
export type EvidencePaymentInput = components["schemas"]["EvidencePaymentInput"];
export type EvidenceReview = components["schemas"]["EvidenceReview"];
export type EvidenceReviewInput = components["schemas"]["EvidenceReviewInput"];
export type EvidenceRule = components["schemas"]["EvidenceRule"];
export type EvidenceRuleInput = components["schemas"]["EvidenceRuleInput"];
export type EvidenceSource = components["schemas"]["EvidenceSource"];
export type EvidenceSourceInput = components["schemas"]["EvidenceSourceInput"];
export type EvidenceSourcePage = components["schemas"]["EvidenceSourcePage"];
export type Governance = components["schemas"]["Governance"];
export type GovernanceProposal = components["schemas"]["GovernanceProposal"];
export type GovernanceProposalInput = components["schemas"]["GovernanceProposalInput"];
export type GovernanceProposalPage = components["schemas"]["GovernanceProposalPage"];
export type InvoiceBatchInput = components["schemas"]["InvoiceBatchInput"];
export type InvoiceBatchPreview = components["schemas"]["InvoiceBatchPreview"];
export type InvoiceBatchResult = components["schemas"]["InvoiceBatchResult"];
export type LimitProposalInput = components["schemas"]["LimitProposalInput"];
export type LimitsPreflight = components["schemas"]["LimitsPreflight"];
export type LimitsView = components["schemas"]["LimitsView"];
export type MilestoneSourceInput = components["schemas"]["MilestoneSourceInput"];
export type MilestoneSourceRevocation = components["schemas"]["MilestoneSourceRevocation"];
export type MilestoneVerdict = components["schemas"]["MilestoneVerdict"];
export type MilestoneVerdictInput = components["schemas"]["MilestoneVerdictInput"];
export type Milestones = components["schemas"]["Milestones"];
export type MilestonesInput = components["schemas"]["MilestonesInput"];
export type MilestonesRevision = components["schemas"]["MilestonesRevision"];
export type Order = components["schemas"]["Order"];
export type OrderDecision = components["schemas"]["OrderDecision"];
export type OrderDecisionInput = components["schemas"]["OrderDecisionInput"];
export type OrderDocument = components["schemas"]["OrderDocument"];
export type OrderDocumentInput = components["schemas"]["OrderDocumentInput"];
export type OrderInvoiceInput = components["schemas"]["OrderInvoiceInput"];
export type OrderInvoiceLink = components["schemas"]["OrderInvoiceLink"];
export type OrderRevision = components["schemas"]["OrderRevision"];
export type OrderTermsInput = components["schemas"]["OrderTermsInput"];
export type PaymentDispute = components["schemas"]["PaymentDispute"];
export type PaymentDisputeInput = components["schemas"]["PaymentDisputeInput"];
export type PaymentDisputeResolution = components["schemas"]["PaymentDisputeResolution"];
export type PaymentDisputeResolutionInput = components["schemas"]["PaymentDisputeResolutionInput"];
export type PayrollExport = components["schemas"]["PayrollExport"];
export type PayrollInput = components["schemas"]["PayrollInput"];
export type PayrollRight = components["schemas"]["PayrollRight"];
export type PayrollRun = components["schemas"]["PayrollRun"];
export type PayrollSummary = components["schemas"]["PayrollSummary"];
export type Payslip = components["schemas"]["Payslip"];
export type RecurringInput = components["schemas"]["RecurringInput"];
export type RecurringRun = components["schemas"]["RecurringRun"];
export type RecurringSchedule = components["schemas"]["RecurringSchedule"];
export type RecurringSkip = components["schemas"]["RecurringSkip"];
export type RecurringStop = components["schemas"]["RecurringStop"];
export type RiskLimitsInput = components["schemas"]["RiskLimitsInput"];
export type RiskLimitsResult = components["schemas"]["RiskLimitsResult"];
export type RiskObservationInput = components["schemas"]["RiskObservationInput"];
export type RiskObservationResult = components["schemas"]["RiskObservationResult"];
export type RiskVerdictInput = components["schemas"]["RiskVerdictInput"];
export type RiskVerdictResult = components["schemas"]["RiskVerdictResult"];
export type RiskView = components["schemas"]["RiskView"];
export type AgentToolInput = components["schemas"]["AgentToolInput"];
export type AgentToolProposalList = components["schemas"]["AgentToolProposalList"];
export type AgentToolResult = components["schemas"]["AgentToolResult"];
export type Department = components["schemas"]["Department"];
export type DepartmentCreated = components["schemas"]["DepartmentCreated"];
export type DepartmentHoldInput = components["schemas"]["DepartmentHoldInput"];
export type DepartmentInput = components["schemas"]["DepartmentInput"];
export type Exposure = components["schemas"]["Exposure"];
export type ForecastBacktest = components["schemas"]["ForecastBacktest"];
export type ForecastInput = components["schemas"]["ForecastInput"];
export type ForecastRecorded = components["schemas"]["ForecastRecorded"];
export type FundingEvaluation = components["schemas"]["FundingEvaluation"];
export type FundingMandateCreated = components["schemas"]["FundingMandateCreated"];
export type FundingMandateInput = components["schemas"]["FundingMandateInput"];
export type FundingMandateRevoked = components["schemas"]["FundingMandateRevoked"];
export type FundingPool = components["schemas"]["FundingPool"];
export type FundingPoolInput = components["schemas"]["FundingPoolInput"];
export type InboundObservationList = components["schemas"]["InboundObservationList"];
export type InboundReceiverCreated = components["schemas"]["InboundReceiverCreated"];
export type InboundReceiverInput = components["schemas"]["InboundReceiverInput"];
export type InboundReceiverList = components["schemas"]["InboundReceiverList"];
export type LiquidityStress = components["schemas"]["LiquidityStress"];
export type MachineOrderInput = components["schemas"]["MachineOrderInput"];
export type MachineOrderResult = components["schemas"]["MachineOrderResult"];
export type MandateAllowance = components["schemas"]["MandateAllowance"];
export type MandateCreated = components["schemas"]["MandateCreated"];
export type MandateDecision = components["schemas"]["MandateDecision"];
export type MandateDecisionInput = components["schemas"]["MandateDecisionInput"];
export type MandateDefenseInput = components["schemas"]["MandateDefenseInput"];
export type MandateInput = components["schemas"]["MandateInput"];
export type MandateOrderHeld = components["schemas"]["MandateOrderHeld"];
export type MandateOrderInput = components["schemas"]["MandateOrderInput"];
export type MandateOrderState = components["schemas"]["MandateOrderState"];
export type MandateRevoked = components["schemas"]["MandateRevoked"];
export type ProviderStats = components["schemas"]["ProviderStats"];
export type Qualifications = components["schemas"]["Qualifications"];
export type Replenishment = components["schemas"]["Replenishment"];
export type ReplenishmentInput = components["schemas"]["ReplenishmentInput"];
export type RouteComparisons = components["schemas"]["RouteComparisons"];
export type RouteFrozen = components["schemas"]["RouteFrozen"];
export type SettlementAdapterInput = components["schemas"]["SettlementAdapterInput"];
export type SettlementAmendInput = components["schemas"]["SettlementAmendInput"];
export type SettlementDigestInput = components["schemas"]["SettlementDigestInput"];
export type SettlementLockInput = components["schemas"]["SettlementLockInput"];
export type SettlementPlan = components["schemas"]["SettlementPlan"];
export type SettlementPlanInput = components["schemas"]["SettlementPlanInput"];
export type SettlementResolveInput = components["schemas"]["SettlementResolveInput"];
export type SponsorAllowance = components["schemas"]["SponsorAllowance"];
export type ValuationApproved = components["schemas"]["ValuationApproved"];
export type ValuationInput = components["schemas"]["ValuationInput"];
export type WebhookDeliveryList = components["schemas"]["WebhookDeliveryList"];
export type WebhookDisabled = components["schemas"]["WebhookDisabled"];
export type WebhookEndpoint = components["schemas"]["WebhookEndpoint"];
export type WebhookEndpointInput = components["schemas"]["WebhookEndpointInput"];
export type WebhookVerification = components["schemas"]["WebhookVerification"];
export type WebhookVerifyInput = components["schemas"]["WebhookVerifyInput"];

export interface RegisterChallengeRequest {
  readonly wallet: string;
  readonly orgName: string;
  readonly kind?: "SEP10";
}

export interface RegisterVerifyRequest {
  readonly challengeId: string;
  readonly signature: string;
  readonly orgName: string;
}

export interface InviteChallengeRequest {
  readonly orgId: string;
  readonly wallet: string;
  readonly inviteToken: string;
  readonly kind?: "SEP10";
}

export interface InviteAcceptRequest {
  readonly challengeId: string;
  readonly signature: string;
}

export interface SelectOrgRequest {
  readonly orgId: string;
}

export interface CreateInvitationRequest {
  readonly wallet: string;
  readonly role: R3Role;
  readonly expiresAt: string;
}

export interface InvitationSummary {
  readonly id: string;
  readonly orgId: string;
  readonly wallet: string;
  readonly role: R3Role;
  readonly expiresAt: string;
  readonly usedAt: string | null;
  readonly revokedAt: string | null;
  readonly createdAt: string;
}

export interface CreatedInvitation {
  readonly invitation: InvitationSummary;
  readonly token: string;
}

export interface PreparationDetail {
  readonly id: string;
  readonly orgId: string;
  readonly treasuryId: string;
  readonly subjectId: string;
  readonly phase: R3Phase;
  readonly network: R3NetworkId;
  readonly signer: string;
  readonly unsigned: string;
  readonly digest: string;
  readonly status: string;
  readonly expiresAt: string;
  readonly txHash: string | null;
  readonly closed: boolean;
}

export interface BroadcastRequest {
  readonly signedTxXdr: string;
  readonly network: R3NetworkId;
}

export interface BroadcastResponse {
  readonly preparationId: string;
  readonly txHash: string;
  readonly status: string;
  readonly rpcStatus: string | null;
  readonly nextStep: string | null;
}

export interface BroadcastOutcome {
  readonly status: 202 | 422 | 502;
  readonly body: BroadcastResponse;
}

export interface PrepareFundingRequest {
  readonly network: R3NetworkId;
  readonly asset: string;
  readonly amount: string;
  readonly signer: string;
  readonly until?: string;
}

export interface R3AuthResult {
  readonly status: number;
  readonly identity: R3Identity;
  readonly csrfToken: string | null;
}

export interface R3MutationOptions {
  readonly csrf?: string;
  readonly idempotencyKey?: string;
  readonly signal?: AbortSignal;
}

export interface R3ClientConfig {
  readonly baseUrl: string;
  readonly fetch?: typeof globalThis.fetch;
  readonly csrf?: string;
  readonly origin?: string;
  readonly timeoutMs?: number;
}

const ZERO_TRACE = "00000000-0000-4000-8000-000000000000";

function isLoopback(hostname: string): boolean {
  return (
    hostname === "localhost" ||
    hostname === "127.0.0.1" ||
    hostname === "[::1]" ||
    hostname === "::1"
  );
}

function assertSafeUrl(rawBaseUrl: string, origin?: string): URL {
  const parsed = origin ? new URL(rawBaseUrl, origin) : new URL(rawBaseUrl);
  if (parsed.username || parsed.password || parsed.search || parsed.hash) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: "SDK baseUrl must be a clean origin or base path.",
      nextStep: "Remove credentials, query parameters, and fragments.",
      retryable: false,
      traceId: ZERO_TRACE,
    });
  }
  const safe = parsed.protocol === "https:" || (parsed.protocol === "http:" && isLoopback(parsed.hostname));
  if (!safe) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: "SDK baseUrl must use HTTPS except on loopback hosts.",
      nextStep: "Use https:// or loopback http://.",
      retryable: false,
      traceId: ZERO_TRACE,
    });
  }
  if (origin) {
    const originUrl = new URL(origin);
    if (parsed.origin !== originUrl.origin) {
      throw new OrbitraError(400, {
        code: "INVALID_REQUEST",
        message: "SDK baseUrl must match the active origin.",
        nextStep: "Use a same-origin baseUrl.",
        retryable: false,
        traceId: ZERO_TRACE,
      });
    }
  }
  return parsed;
}

function safeSegment(name: string, value: string): string {
  if (
    !value ||
    value.includes("/") ||
    value.includes("\\") ||
    value.includes("?") ||
    value.includes("#") ||
    value.includes("..")
  ) {
    throw new OrbitraError(400, {
      code: "INVALID_REQUEST",
      message: `Invalid path parameter: ${name}.`,
      nextStep: "Provide a canonical identifier.",
      retryable: false,
      traceId: ZERO_TRACE,
    });
  }
  return encodeURIComponent(value);
}

function isErrorPayload(value: unknown): value is R3Error {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const obj = value as Record<string, unknown>;
  return (
    typeof obj.code === "string" &&
    typeof obj.message === "string" &&
    typeof obj.nextStep === "string" &&
    typeof obj.retryable === "boolean" &&
    typeof obj.traceId === "string"
  );
}

function makeUuid(): string {
  if (typeof globalThis.crypto?.randomUUID === "function") {
    return globalThis.crypto.randomUUID();
  }
  throw new OrbitraError(400, {
    code: "INVALID_REQUEST",
    message: "Missing Idempotency-Key and crypto.randomUUID is unavailable.",
    nextStep: "Provide an explicit UUIDv4 idempotencyKey option.",
    retryable: false,
    traceId: ZERO_TRACE,
  });
}

export class OrbitraR3Client {
  readonly #baseUrl: URL;
  readonly #fetchFn: typeof globalThis.fetch;
  readonly #timeoutMs: number;
  #csrf: string | undefined;

  constructor(config: R3ClientConfig) {
    this.#baseUrl = assertSafeUrl(config.baseUrl, config.origin);
    const fn = config.fetch ?? globalThis.fetch?.bind(globalThis);
    if (typeof fn !== "function") {
      throw new OrbitraUnavailableError("No fetch implementation available.");
    }
    this.#fetchFn = fn;
    this.#csrf = config.csrf;
    this.#timeoutMs = config.timeoutMs ?? 10_000;
  }

  getCsrfToken(): string | undefined {
    return this.#csrf;
  }

  setCsrfToken(token: string | undefined): void {
    this.#csrf = token;
  }

  async #request<T>(
    method: "GET" | "POST" | "PUT" | "DELETE",
    apiPath: string,
    opts?: {
      body?: unknown;
      requiresCsrf?: boolean;
      mutation?: R3MutationOptions;
      acceptStatuses?: readonly number[];
      binary?: boolean;
    }
  ): Promise<{ status: number; data: T; headers: Headers }> {
    const basePath = this.#baseUrl.pathname === "/" ? "" : this.#baseUrl.pathname.replace(/\/+$/, "");
    const target = new URL(`${this.#baseUrl.origin}${basePath}${apiPath}`);
    const headers = new Headers({ Accept: "application/json" });
    if (opts?.body !== undefined) {
      headers.set("Content-Type", "application/json");
    }
    if (opts?.requiresCsrf) {
      const csrf = opts.mutation?.csrf ?? this.#csrf;
      if (!csrf) {
        throw new OrbitraError(400, {
          code: "INVALID_REQUEST",
          message: "Missing X-Orbitra-CSRF token.",
          nextStep: "Authenticate and pass the rotated X-Orbitra-CSRF token.",
          retryable: false,
          traceId: ZERO_TRACE,
        });
      }
      headers.set("X-Orbitra-CSRF", csrf);
      headers.set("Idempotency-Key", opts.mutation?.idempotencyKey ?? makeUuid());
    }
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), this.#timeoutMs);
    if (opts?.mutation?.signal) {
      opts.mutation.signal.addEventListener("abort", () => controller.abort(), { once: true });
    }
    let response: Response;
    try {
      response = await this.#fetchFn(target.toString(), {
        method,
        headers,
        body: opts?.body !== undefined ? JSON.stringify(opts.body) : undefined,
        credentials: "include",
        signal: controller.signal,
      });
    } catch (err) {
      clearTimeout(timer);
      throw new OrbitraUnavailableError(
        err instanceof Error ? err.message : "Tallyrail R3 request failed."
      );
    }
    clearTimeout(timer);
    if (opts?.binary && response.ok) {
      const bytes = new Uint8Array(await response.arrayBuffer());
      return { status: response.status, data: bytes as T, headers: response.headers };
    }
    const raw = await response.text();
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch {
      throw new OrbitraError(response.status, {
        code: response.status === 503 ? "DEPENDENCY_UNAVAILABLE" : "INTERNAL",
        message: "Invalid JSON response from Tallyrail API.",
        nextStep: "Inspect /status before repeating.",
        retryable: response.status >= 500,
        traceId: ZERO_TRACE,
      });
    }
    const accepted =
      (response.status >= 200 && response.status < 300) ||
      (opts?.acceptStatuses?.includes(response.status) ?? false);
    if (!accepted) {
      if (isErrorPayload(parsed)) {
        if (parsed.code === "DEPENDENCY_UNAVAILABLE" || response.status === 503) {
          throw new OrbitraUnavailableError(
            parsed.message,
            parsed.nextStep,
            parsed.traceId,
            response.status
          );
        }
        throw new OrbitraError(response.status, parsed);
      }
      throw new OrbitraError(response.status, {
        code: response.status === 503 ? "DEPENDENCY_UNAVAILABLE" : "INTERNAL",
        message: `HTTP ${response.status} from Tallyrail API.`,
        nextStep: "Inspect request state before retrying.",
        retryable: response.status >= 500,
        traceId: ZERO_TRACE,
      });
    }
    return { status: response.status, data: parsed as T, headers: response.headers };
  }

  async registerChallenge(body: RegisterChallengeRequest): Promise<R3Challenge> {
    const { data } = await this.#request<R3Challenge>("POST", "/api/v1/auth/register/challenge", {
      body: { wallet: body.wallet, orgName: body.orgName, kind: body.kind ?? "SEP10" },
    });
    return data;
  }

  async registerVerify(body: RegisterVerifyRequest): Promise<R3AuthResult> {
    const { status, data, headers } = await this.#request<R3Identity>(
      "POST",
      "/api/v1/auth/register/verify",
      { body }
    );
    const csrfToken = headers.get("x-orbitra-csrf")?.trim() || null;
    if (csrfToken) this.#csrf = csrfToken;
    return { status, identity: data, csrfToken };
  }

  async inviteChallenge(body: InviteChallengeRequest): Promise<R3Challenge> {
    const { data } = await this.#request<R3Challenge>("POST", "/api/v1/auth/invitations/challenge", {
      body: {
        orgId: body.orgId,
        wallet: body.wallet,
        inviteToken: body.inviteToken,
        kind: body.kind ?? "SEP10",
      },
    });
    return data;
  }

  async inviteAccept(body: InviteAcceptRequest): Promise<R3AuthResult> {
    const { status, data, headers } = await this.#request<R3Identity>(
      "POST",
      "/api/v1/auth/invitations/accept",
      { body }
    );
    const csrfToken = headers.get("x-orbitra-csrf")?.trim() || null;
    if (csrfToken) this.#csrf = csrfToken;
    return { status, identity: data, csrfToken };
  }

  async selectOrganization(
    body: SelectOrgRequest,
    mutation?: R3MutationOptions
  ): Promise<R3AuthResult> {
    const { status, data, headers } = await this.#request<R3Identity>(
      "POST",
      "/api/v1/auth/select-organization",
      { body, requiresCsrf: true, mutation }
    );
    const csrfToken = headers.get("x-orbitra-csrf")?.trim() || null;
    if (csrfToken) this.#csrf = csrfToken;
    return { status, identity: data, csrfToken };
  }

  async listOrgMembers(orgId: string): Promise<{ items: R3User[] }> {
    const { data } = await this.#request<{ items: R3User[] }>(
      "GET",
      `/api/v1/organizations/${safeSegment("orgId", orgId)}/members`
    );
    return data;
  }

  async listOrgInvitations(orgId: string): Promise<{ items: InvitationSummary[] }> {
    const { data } = await this.#request<{ items: InvitationSummary[] }>(
      "GET",
      `/api/v1/organizations/${safeSegment("orgId", orgId)}/invitations`
    );
    return data;
  }

  async createOrgInvitation(
    orgId: string,
    body: CreateInvitationRequest,
    mutation?: R3MutationOptions
  ): Promise<CreatedInvitation> {
    const { data } = await this.#request<CreatedInvitation>(
      "POST",
      `/api/v1/organizations/${safeSegment("orgId", orgId)}/invitations`,
      { body, requiresCsrf: true, mutation }
    );
    return data;
  }

  async revokeOrgInvitation(
    orgId: string,
    invitationId: string,
    mutation?: R3MutationOptions
  ): Promise<InvitationSummary> {
    const { data } = await this.#request<InvitationSummary>(
      "DELETE",
      `/api/v1/organizations/${safeSegment("orgId", orgId)}/invitations/${safeSegment("invitationId", invitationId)}`,
      { requiresCsrf: true, mutation }
    );
    return data;
  }

  /** Users narrowed to read-only on this treasury; everyone else keeps the organization role. */
  async listTreasuryMembers(treasuryId: string): Promise<{ items: TreasuryMember[] }> {
    const { data } = await this.#request<{ items: TreasuryMember[] }>(
      "GET",
      `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/members`
    );
    return data;
  }

  /** Narrows a user to read-only on this treasury. */
  async putTreasuryMember(
    treasuryId: string,
    userId: string,
    body: TreasuryMemberInput,
    mutation?: R3MutationOptions
  ): Promise<TreasuryMemberChange> {
    const { data } = await this.#request<TreasuryMemberChange>(
      "PUT",
      `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/members/${safeSegment("userId", userId)}`,
      { body, requiresCsrf: true, mutation }
    );
    return data;
  }

  /** Removes the narrowing: the user gets the full organization role back. It does not remove access. */
  async deleteTreasuryMember(
    treasuryId: string,
    userId: string,
    mutation?: R3MutationOptions
  ): Promise<TreasuryMemberChange> {
    const { data } = await this.#request<TreasuryMemberChange>(
      "DELETE",
      `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/members/${safeSegment("userId", userId)}`,
      { requiresCsrf: true, mutation }
    );
    return data;
  }

  /** Observed contract governance. A fact that is not OBSERVED is UNKNOWN; lastObserved is not current. */
  async getGovernance(treasuryId: string): Promise<Governance> {
    const { data } = await this.#request<Governance>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/governance`);
    return data;
  }

  /** Newest first, at most 100. Includes limit proposals. */
  async listGovernanceProposals(treasuryId: string, before?: string): Promise<GovernanceProposalPage> {
    const { data } = await this.#request<GovernanceProposalPage>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/governance/proposals${before === undefined ? "" : `?before=${encodeURIComponent(before)}`}`);
    return data;
  }

  async getGovernanceProposal(treasuryId: string, proposalId: string): Promise<GovernanceProposal> {
    const { data } = await this.#request<GovernanceProposal>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/governance/proposals/${safeSegment("proposalId", proposalId)}`);
    return data;
  }

  /** Prepares an unsigned transaction. The server never signs; a stored proposal grants nothing. */
  async createGovernanceProposal(treasuryId: string, body: GovernanceProposalInput, mutation?: R3MutationOptions): Promise<GovernanceProposal> {
    const { data } = await this.#request<GovernanceProposal>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/governance/proposals`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async getLimits(treasuryId: string): Promise<LimitsView> {
    const { data } = await this.#request<LimitsView>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/limits`);
    return data;
  }

  /** Forecast only; never reports allowed. 409 when the intent is no longer pre-submission. */
  async preflightLimits(treasuryId: string, intentId: string): Promise<LimitsPreflight> {
    const { data } = await this.#request<LimitsPreflight>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/limits/preflight?intentId=${encodeURIComponent(intentId)}`);
    return data;
  }

  /** Prepares an unsigned limits transaction. */
  async createLimitProposal(treasuryId: string, body: LimitProposalInput, mutation?: R3MutationOptions): Promise<GovernanceProposal> {
    const { data } = await this.#request<GovernanceProposal>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/limits/proposals`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async getRisk(treasuryId: string): Promise<RiskView> {
    const { data } = await this.#request<RiskView>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/risk`);
    return data;
  }

  /** Replaces the complete limit set. */
  async setRiskLimits(treasuryId: string, body: RiskLimitsInput, mutation?: R3MutationOptions): Promise<RiskLimitsResult> {
    const { data } = await this.#request<RiskLimitsResult>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/risk/limits`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async submitRiskObservation(treasuryId: string, body: RiskObservationInput, mutation?: R3MutationOptions): Promise<RiskObservationResult> {
    const { data } = await this.#request<RiskObservationResult>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/risk/observations`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async submitRiskVerdict(treasuryId: string, body: RiskVerdictInput, mutation?: R3MutationOptions): Promise<RiskVerdictResult> {
    const { data } = await this.#request<RiskVerdictResult>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/risk/verdicts`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async resetRiskBreaker(treasuryId: string, body: BreakerResetInput, mutation?: R3MutationOptions): Promise<BreakerResetResult> {
    const { data } = await this.#request<BreakerResetResult>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/risk/breakers/reset`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async acknowledgeDepeg(treasuryId: string, body: DepegAckInput, mutation?: R3MutationOptions): Promise<DepegAckResult> {
    const { data } = await this.#request<DepegAckResult>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/risk/depegs/ack`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async listEvidenceSources(treasuryId: string, cursor?: string): Promise<EvidenceSourcePage> {
    const { data } = await this.#request<EvidenceSourcePage>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/sources${cursor === undefined ? "" : `?cursor=${encodeURIComponent(cursor)}`}`);
    return data;
  }

  async createEvidenceSource(treasuryId: string, body: EvidenceSourceInput, mutation?: R3MutationOptions): Promise<EvidenceSource> {
    const { data } = await this.#request<EvidenceSource>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/sources`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async createEvidenceKey(treasuryId: string, sourceId: string, body: EvidenceKeyInput, mutation?: R3MutationOptions): Promise<EvidenceKey> {
    const { data } = await this.#request<EvidenceKey>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/sources/${safeSegment("sourceId", sourceId)}/keys`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async revokeEvidenceKey(treasuryId: string, sourceId: string, keyId: string, body: EvidenceKeyRevokeInput, mutation?: R3MutationOptions): Promise<EvidenceKeyRevocation> {
    const { data } = await this.#request<EvidenceKeyRevocation>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/sources/${safeSegment("sourceId", sourceId)}/keys/${safeSegment("keyId", keyId)}/revoke`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async publishEvidenceRule(treasuryId: string, body: EvidenceRuleInput, mutation?: R3MutationOptions): Promise<EvidenceRule> {
    const { data } = await this.#request<EvidenceRule>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/rules`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Status only, no field names or values. */
  async listEvidence(treasuryId: string, cursor?: string): Promise<EvidencePage> {
    const { data } = await this.#request<EvidencePage>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence${cursor === undefined ? "" : `?cursor=${encodeURIComponent(cursor)}`}`);
    return data;
  }

  async submitEvidence(treasuryId: string, body: EvidenceInput, mutation?: R3MutationOptions): Promise<EvidenceAccepted> {
    const { data } = await this.#request<EvidenceAccepted>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async attestEvidence(treasuryId: string, evidenceId: string, body: EvidenceAttestationInput, mutation?: R3MutationOptions): Promise<EvidenceAttestation> {
    const { data } = await this.#request<EvidenceAttestation>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/${safeSegment("evidenceId", evidenceId)}/attestations`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async reviewEvidence(treasuryId: string, evidenceId: string, body: EvidenceReviewInput, mutation?: R3MutationOptions): Promise<EvidenceReview> {
    const { data } = await this.#request<EvidenceReview>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/${safeSegment("evidenceId", evidenceId)}/reviews`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async consumeEvidencePayment(treasuryId: string, evidenceId: string, body: EvidencePaymentInput, mutation?: R3MutationOptions): Promise<EvidencePayment> {
    const { data } = await this.#request<EvidencePayment>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/${safeSegment("evidenceId", evidenceId)}/payment`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** fields is a comma-separated list. Auditors and narrowed members need a grant. Every call is logged. */
  async discloseEvidence(treasuryId: string, evidenceId: string, fields?: string): Promise<EvidenceDisclosure> {
    const { data } = await this.#request<EvidenceDisclosure>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/${safeSegment("evidenceId", evidenceId)}/disclosure${fields === undefined ? "" : `?fields=${encodeURIComponent(fields)}`}`);
    return data;
  }

  /** PDF bytes with an x-orbitra-notice header. Grant rules match disclosure. */
  async downloadEvidenceDocument(treasuryId: string, evidenceId: string): Promise<Uint8Array> {
    const { data } = await this.#request<Uint8Array>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/${safeSegment("evidenceId", evidenceId)}/document`, { binary: true });
    return data;
  }

  async acceptInvoiceEvidence(treasuryId: string, invoiceId: string, body: EvidenceAcceptanceInput, mutation?: R3MutationOptions): Promise<EvidenceAcceptance> {
    const { data } = await this.#request<EvidenceAcceptance>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/invoices/${safeSegment("invoiceId", invoiceId)}/evidence-acceptance`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async listEvidenceGrants(treasuryId: string, cursor?: string): Promise<EvidenceGrantPage> {
    const { data } = await this.#request<EvidenceGrantPage>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/grants${cursor === undefined ? "" : `?cursor=${encodeURIComponent(cursor)}`}`);
    return data;
  }

  /** Replaces the member's earlier grant. */
  async createEvidenceGrant(treasuryId: string, body: EvidenceGrantInput, mutation?: R3MutationOptions): Promise<EvidenceGrant> {
    const { data } = await this.#request<EvidenceGrant>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/grants`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async revokeEvidenceGrant(treasuryId: string, grantId: string, body: EvidenceGrantRevokeInput, mutation?: R3MutationOptions): Promise<EvidenceGrantRevocation> {
    const { data } = await this.#request<EvidenceGrantRevocation>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/grants/${safeSegment("grantId", grantId)}/revoke`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async listEvidenceAccess(treasuryId: string, cursor?: string): Promise<EvidenceAccessPage> {
    const { data } = await this.#request<EvidenceAccessPage>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/evidence/access-log${cursor === undefined ? "" : `?cursor=${encodeURIComponent(cursor)}`}`);
    return data;
  }

  async createOrder(treasuryId: string, body: OrderTermsInput, mutation?: R3MutationOptions): Promise<OrderRevision> {
    const { data } = await this.#request<OrderRevision>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/orders`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async getOrder(treasuryId: string, orderId: string): Promise<Order> {
    const { data } = await this.#request<Order>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/orders/${safeSegment("orderId", orderId)}`);
    return data;
  }

  async reviseOrder(treasuryId: string, orderId: string, body: OrderTermsInput, mutation?: R3MutationOptions): Promise<OrderRevision> {
    const { data } = await this.#request<OrderRevision>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/orders/${safeSegment("orderId", orderId)}/revisions`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** signature is by the payee key. */
  async decideOrder(treasuryId: string, orderId: string, body: OrderDecisionInput, mutation?: R3MutationOptions): Promise<OrderDecision> {
    const { data } = await this.#request<OrderDecision>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/orders/${safeSegment("orderId", orderId)}/decision`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async linkOrderInvoice(treasuryId: string, orderId: string, body: OrderInvoiceInput, mutation?: R3MutationOptions): Promise<OrderInvoiceLink> {
    const { data } = await this.#request<OrderInvoiceLink>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/orders/${safeSegment("orderId", orderId)}/invoice`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async addOrderDocument(treasuryId: string, orderId: string, body: OrderDocumentInput, mutation?: R3MutationOptions): Promise<OrderDocument> {
    const { data } = await this.#request<OrderDocument>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/orders/${safeSegment("orderId", orderId)}/documents`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** expectedRevision 0 creates. */
  async putMilestones(treasuryId: string, invoiceId: string, body: MilestonesInput, mutation?: R3MutationOptions): Promise<MilestonesRevision> {
    const { data } = await this.#request<MilestonesRevision>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/invoices/${safeSegment("invoiceId", invoiceId)}/milestones`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async getMilestones(treasuryId: string, invoiceId: string): Promise<Milestones> {
    const { data } = await this.#request<Milestones>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/invoices/${safeSegment("invoiceId", invoiceId)}/milestones`);
    return data;
  }

  async addMilestoneVerdict(treasuryId: string, invoiceId: string, milestoneId: string, body: MilestoneVerdictInput, mutation?: R3MutationOptions): Promise<MilestoneVerdict> {
    const { data } = await this.#request<MilestoneVerdict>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/invoices/${safeSegment("invoiceId", invoiceId)}/milestones/${safeSegment("milestoneId", milestoneId)}/verdicts`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async createMilestoneSource(treasuryId: string, body: MilestoneSourceInput, mutation?: R3MutationOptions): Promise<CreatedRecord> {
    const { data } = await this.#request<CreatedRecord>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/milestone-sources`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async revokeMilestoneSource(treasuryId: string, sourceId: string, mutation?: R3MutationOptions): Promise<MilestoneSourceRevocation> {
    const { data } = await this.#request<MilestoneSourceRevocation>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/milestone-sources/${safeSegment("sourceId", sourceId)}/revoke`, { requiresCsrf: true, mutation });
    return data;
  }

  async dryRunInvoiceBatch(treasuryId: string, body: InvoiceBatchInput, mutation?: R3MutationOptions): Promise<InvoiceBatchPreview> {
    const { data } = await this.#request<InvoiceBatchPreview>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/invoice-batches/dry-run`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** 200 is a replay of an already imported batch. */
  async commitInvoiceBatch(treasuryId: string, body: InvoiceBatchInput, mutation?: R3MutationOptions): Promise<InvoiceBatchResult> {
    const { data } = await this.#request<InvoiceBatchResult>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/invoice-batches`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async getAllocationRights(treasuryId: string, allocationId: string): Promise<AllocationRights> {
    const { data } = await this.#request<AllocationRights>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/allocations/${safeSegment("allocationId", allocationId)}/rights`);
    return data;
  }

  async cancelAllocation(treasuryId: string, allocationId: string, mutation?: R3MutationOptions): Promise<AllocationCancellation> {
    const { data } = await this.#request<AllocationCancellation>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/allocations/${safeSegment("allocationId", allocationId)}/cancel`, { requiresCsrf: true, mutation });
    return data;
  }

  async openPaymentDispute(treasuryId: string, allocationId: string, body: PaymentDisputeInput, mutation?: R3MutationOptions): Promise<PaymentDispute> {
    const { data } = await this.#request<PaymentDispute>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/allocations/${safeSegment("allocationId", allocationId)}/disputes`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** The opener cannot resolve. */
  async resolvePaymentDispute(treasuryId: string, disputeId: string, body: PaymentDisputeResolutionInput, mutation?: R3MutationOptions): Promise<PaymentDisputeResolution> {
    const { data } = await this.#request<PaymentDisputeResolution>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/disputes/${safeSegment("disputeId", disputeId)}/resolve`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async createRecurringSchedule(treasuryId: string, body: RecurringInput, mutation?: R3MutationOptions): Promise<CreatedRecord> {
    const { data } = await this.#request<CreatedRecord>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/recurring`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async getRecurringSchedule(treasuryId: string, scheduleId: string): Promise<RecurringSchedule> {
    const { data } = await this.#request<RecurringSchedule>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/recurring/${safeSegment("scheduleId", scheduleId)}`);
    return data;
  }

  /** The only trigger: there is no scheduler. A proposal is a record, not a payment. */
  async runRecurringSchedule(treasuryId: string, scheduleId: string, mutation?: R3MutationOptions): Promise<RecurringRun> {
    const { data } = await this.#request<RecurringRun>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/recurring/${safeSegment("scheduleId", scheduleId)}/run`, { requiresCsrf: true, mutation });
    return data;
  }

  async skipRecurringSchedule(treasuryId: string, scheduleId: string, mutation?: R3MutationOptions): Promise<RecurringSkip> {
    const { data } = await this.#request<RecurringSkip>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/recurring/${safeSegment("scheduleId", scheduleId)}/skip`, { requiresCsrf: true, mutation });
    return data;
  }

  async stopRecurringSchedule(treasuryId: string, scheduleId: string, mutation?: R3MutationOptions): Promise<RecurringStop> {
    const { data } = await this.#request<RecurringStop>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/recurring/${safeSegment("scheduleId", scheduleId)}/stop`, { requiresCsrf: true, mutation });
    return data;
  }

  /** 200 is an identical replay. */
  async createPayrollRun(treasuryId: string, body: PayrollInput, mutation?: R3MutationOptions): Promise<PayrollRun> {
    const { data } = await this.#request<PayrollRun>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/payroll-runs`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async getPayrollSummary(treasuryId: string, runId: string): Promise<PayrollSummary> {
    const { data } = await this.#request<PayrollSummary>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/payroll-runs/${safeSegment("runId", runId)}/summary`);
    return data;
  }

  /** Also needs the export right. */
  async exportPayrollRun(treasuryId: string, runId: string): Promise<PayrollExport> {
    const { data } = await this.#request<PayrollExport>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/payroll-runs/${safeSegment("runId", runId)}/export`);
    return data;
  }

  /** The employee only. */
  async getPayslip(treasuryId: string, runId: string, employeeId: string): Promise<Payslip> {
    const { data } = await this.#request<Payslip>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/payroll-runs/${safeSegment("runId", runId)}/payslips/${safeSegment("employeeId", employeeId)}`);
    return data;
  }

  /** An admin cannot grant it to themselves. */
  async grantPayrollExportRight(treasuryId: string, userId: string, mutation?: R3MutationOptions): Promise<PayrollRight> {
    const { data } = await this.#request<PayrollRight>("PUT", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/payroll-rights/${safeSegment("userId", userId)}`, { requiresCsrf: true, mutation });
    return data;
  }

  async revokePayrollExportRight(treasuryId: string, userId: string, mutation?: R3MutationOptions): Promise<PayrollRight> {
    const { data } = await this.#request<PayrollRight>("DELETE", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/payroll-rights/${safeSegment("userId", userId)}`, { requiresCsrf: true, mutation });
    return data;
  }

  async createErpConnection(treasuryId: string, body: ErpConnectionInput, mutation?: R3MutationOptions): Promise<CreatedRecord> {
    const { data } = await this.#request<CreatedRecord>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/erp-connections`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async importErpInvoice(treasuryId: string, connectionId: string, body: ErpImportInput, mutation?: R3MutationOptions): Promise<ErpImportResult> {
    const { data } = await this.#request<ErpImportResult>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/erp-connections/${safeSegment("connectionId", connectionId)}/imports`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async recordErpEvent(treasuryId: string, connectionId: string, body: ErpEventInput, mutation?: R3MutationOptions): Promise<ErpObject> {
    const { data } = await this.#request<ErpObject>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/erp-connections/${safeSegment("connectionId", connectionId)}/events`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async getErpObject(treasuryId: string, connectionId: string, externalId: string): Promise<ErpObject> {
    const { data } = await this.#request<ErpObject>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/erp-connections/${safeSegment("connectionId", connectionId)}/objects/${safeSegment("externalId", externalId)}`);
    return data;
  }

  /** secret appears in the first reply only. */
  async createWebhookEndpoint(treasuryId: string, body: WebhookEndpointInput, mutation?: R3MutationOptions): Promise<WebhookEndpoint> {
    const { data } = await this.#request<WebhookEndpoint>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/webhook-endpoints`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async verifyWebhookEndpoint(treasuryId: string, webhookId: string, body: WebhookVerifyInput, mutation?: R3MutationOptions): Promise<WebhookVerification> {
    const { data } = await this.#request<WebhookVerification>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/webhook-endpoints/${safeSegment("webhookId", webhookId)}/verify`, { body, requiresCsrf: true, mutation });
    return data;
  }

  async disableWebhookEndpoint(treasuryId: string, webhookId: string, mutation?: R3MutationOptions): Promise<WebhookDisabled> {
    const { data } = await this.#request<WebhookDisabled>("DELETE", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/webhook-endpoints/${safeSegment("webhookId", webhookId)}`, { requiresCsrf: true, mutation });
    return data;
  }

  /** Sending is disabled. */
  async listWebhookDeliveries(treasuryId: string, webhookId: string): Promise<WebhookDeliveryList> {
    const { data } = await this.#request<WebhookDeliveryList>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/webhook-endpoints/${safeSegment("webhookId", webhookId)}/deliveries`);
    return data;
  }

  /** A mandate only narrows what an agent may dispatch; nothing here grants spending authority. */
  async createDepartment(treasuryId: string, body: DepartmentInput, mutation?: R3MutationOptions): Promise<DepartmentCreated> {
    const { data } = await this.#request<DepartmentCreated>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/departments`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Lifetime budget pool. */
  async getDepartment(treasuryId: string, departmentId: string): Promise<Department> {
    const { data } = await this.#request<Department>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/departments/${safeSegment("departmentId", departmentId)}`);
    return data;
  }

  /** A human hold on the department budget. reference can be used once. */
  async holdDepartmentBudget(treasuryId: string, departmentId: string, body: DepartmentHoldInput, mutation?: R3MutationOptions): Promise<MandateOrderState> {
    const { data } = await this.#request<MandateOrderState>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/departments/${safeSegment("departmentId", departmentId)}/holds`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Issued to an agent user. A mandate only narrows what an agent may dispatch; nothing here grants spending authority. */
  async createMandate(treasuryId: string, body: MandateInput, mutation?: R3MutationOptions): Promise<MandateCreated> {
    const { data } = await this.#request<MandateCreated>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/mandates`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Stops new orders and dispatch. Existing holds stay. */
  async revokeMandate(treasuryId: string, mandateId: string, mutation?: R3MutationOptions): Promise<MandateRevoked> {
    const { data } = await this.#request<MandateRevoked>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/mandates/${safeSegment("mandateId", mandateId)}/revoke`, { body: {}, requiresCsrf: true, mutation });
    return data;
  }

  /** Rolling window view. An agent reads only its own mandate. */
  async getMandateAllowance(treasuryId: string, mandateId: string): Promise<MandateAllowance> {
    const { data } = await this.#request<MandateAllowance>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/mandates/${safeSegment("mandateId", mandateId)}/allowance`);
    return data;
  }

  /** Binds one intent to the mandate and holds its total debit. */
  async placeMandateOrder(treasuryId: string, mandateId: string, body: MandateOrderInput, mutation?: R3MutationOptions): Promise<MandateOrderHeld> {
    const { data } = await this.#request<MandateOrderHeld>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/mandates/${safeSegment("mandateId", mandateId)}/orders`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Signed epoch and next sequence. 200 returns the order an exact duplicate already created. */
  async placeMachineOrder(treasuryId: string, mandateId: string, body: MachineOrderInput, mutation?: R3MutationOptions): Promise<MachineOrderResult> {
    const { data } = await this.#request<MachineOrderResult>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/mandates/${safeSegment("mandateId", mandateId)}/machine-orders`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Only a preauthorized FREEZE_ROUTE succeeds; every other action is refused. */
  async runMandateDefense(treasuryId: string, mandateId: string, body: MandateDefenseInput, mutation?: R3MutationOptions): Promise<RouteFrozen> {
    const { data } = await this.#request<RouteFrozen>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/mandates/${safeSegment("mandateId", mandateId)}/defense`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Signed decision bound to actor, mandate revision and intent. BLOCK releases the hold. */
  async decideMandateOrder(treasuryId: string, orderId: string, body: MandateDecisionInput, mutation?: R3MutationOptions): Promise<MandateDecision> {
    const { data } = await this.#request<MandateDecision>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/mandate-orders/${safeSegment("orderId", orderId)}/decision`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Refused once dispatch was prepared. */
  async releaseMandateOrder(treasuryId: string, orderId: string, mutation?: R3MutationOptions): Promise<MandateOrderState> {
    const { data } = await this.#request<MandateOrderState>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/mandate-orders/${safeSegment("orderId", orderId)}/release`, { body: {}, requiresCsrf: true, mutation });
    return data;
  }

  /** Newest first, at most 100. */
  async listInboundReceivers(treasuryId: string): Promise<InboundReceiverList> {
    const { data } = await this.#request<InboundReceiverList>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/inbound/receivers`);
    return data;
  }

  /** Grants no spending authority. An exact repeat returns the same id. */
  async registerInboundReceiver(treasuryId: string, body: InboundReceiverInput, mutation?: R3MutationOptions): Promise<InboundReceiverCreated> {
    const { data } = await this.#request<InboundReceiverCreated>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/inbound/receivers`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Newest first, at most 100. */
  async listInboundObservations(treasuryId: string): Promise<InboundObservationList> {
    const { data } = await this.#request<InboundObservationList>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/inbound/observations`);
    return data;
  }

  /** Prepares and signs nothing; a stored plan grants nothing. */
  async createSettlementPlan(treasuryId: string, body: SettlementPlanInput, mutation?: R3MutationOptions): Promise<SettlementPlan> {
    const { data } = await this.#request<SettlementPlan>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/settlement-plans`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Prepares and signs nothing; a stored plan grants nothing. */
  async getSettlementPlan(treasuryId: string, planId: string): Promise<SettlementPlan> {
    const { data } = await this.#request<SettlementPlan>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/settlement-plans/${safeSegment("planId", planId)}`);
    return data;
  }

  /** A second admin approves the current digest. */
  async approveSettlementPlan(treasuryId: string, planId: string, body: SettlementDigestInput, mutation?: R3MutationOptions): Promise<SettlementPlan> {
    const { data } = await this.#request<SettlementPlan>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/settlement-plans/${safeSegment("planId", planId)}/approvals`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Before dispatch lock only. asset, network, net and feeCap cannot change. Clears approvals. */
  async amendSettlementPlan(treasuryId: string, planId: string, body: SettlementAmendInput, mutation?: R3MutationOptions): Promise<SettlementPlan> {
    const { data } = await this.#request<SettlementPlan>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/settlement-plans/${safeSegment("planId", planId)}/amend`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Drops sponsorship before dispatch lock. Clears approvals. */
  async selfPaySettlementPlan(treasuryId: string, planId: string, body: SettlementDigestInput, mutation?: R3MutationOptions): Promise<SettlementPlan> {
    const { data } = await this.#request<SettlementPlan>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/settlement-plans/${safeSegment("planId", planId)}/self-pay`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** One-way. Needs an approval and a registered adapter. */
  async lockSettlementDispatch(treasuryId: string, planId: string, body: SettlementLockInput, mutation?: R3MutationOptions): Promise<SettlementPlan> {
    const { data } = await this.#request<SettlementPlan>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/settlement-plans/${safeSegment("planId", planId)}/dispatch-lock`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Retry or reclaim a rejected leg. */
  async resolveSettlementLeg(treasuryId: string, planId: string, position: number, body: SettlementResolveInput, mutation?: R3MutationOptions): Promise<SettlementPlan> {
    const { data } = await this.#request<SettlementPlan>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/settlement-plans/${safeSegment("planId", planId)}/legs/${safeSegment("position", String(position))}/resolution`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Sponsorship ceiling shared by the treasury's plans. */
  async setSponsorAllowance(treasuryId: string, body: SponsorAllowance, mutation?: R3MutationOptions): Promise<SponsorAllowance> {
    const { data } = await this.#request<SponsorAllowance>("PUT", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/sponsor-allowance`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Register or unregister an adapter. Unregistering blocks new locks only. */
  async setSettlementAdapter(treasuryId: string, body: SettlementAdapterInput, mutation?: R3MutationOptions): Promise<SettlementAdapterInput> {
    const { data } = await this.#request<SettlementAdapterInput>("PUT", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/settlement-adapters`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Unexpired quotes only. Delivery time is not measured (timeSecs is null). Informational. */
  async compareRoutes(treasuryId: string): Promise<RouteComparisons> {
    const { data } = await this.#request<RouteComparisons>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/routing/comparisons`);
    return data;
  }

  /** Counts from the treasury's own intents. Informational. */
  async getProviderStats(treasuryId: string): Promise<ProviderStats> {
    const { data } = await this.#request<ProviderStats>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/routing/provider-stats`);
    return data;
  }

  /** Both gates fail closed today. */
  async getQualifications(treasuryId: string): Promise<Qualifications> {
    const { data } = await this.#request<Qualifications>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/qualifications`);
    return data;
  }

  /** An admin's write is the approval. Append-only; used by reports only. */
  async approveValuation(treasuryId: string, body: ValuationInput, mutation?: R3MutationOptions): Promise<ValuationApproved> {
    const { data } = await this.#request<ValuationApproved>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/valuations`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Report only. 409 when a balance observation is stale. */
  async getExposure(treasuryId: string): Promise<Exposure> {
    const { data } = await this.#request<Exposure>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/exposure`);
    return data;
  }

  /** gasAsset and gasDue go together. 409 when a balance is stale or the report cannot be computed. */
  async getLiquidityStress(treasuryId: string, gas?: { gasAsset: string; gasDue: string }): Promise<LiquidityStress> {
    const { data } = await this.#request<LiquidityStress>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/stress${gas ? `?${new URLSearchParams(gas)}` : ""}`);
    return data;
  }

  /** Exact tool list and argument names. A proposal is a note for a human; it creates no intent, hold or approval. */
  async callAgentTool(treasuryId: string, tool: string, body: AgentToolInput, mutation?: R3MutationOptions): Promise<AgentToolResult> {
    const { data } = await this.#request<AgentToolResult>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/agent-tools/${safeSegment("tool", tool)}`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Newest 100. */
  async listAgentToolProposals(treasuryId: string): Promise<AgentToolProposalList> {
    const { data } = await this.#request<AgentToolProposalList>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/agent-tool-proposals`);
    return data;
  }

  /** Records a funding plan input. Moves no money. */
  async createFundingMandate(treasuryId: string, body: FundingMandateInput, mutation?: R3MutationOptions): Promise<FundingMandateCreated> {
    const { data } = await this.#request<FundingMandateCreated>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/funding-mandates`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Send no body. */
  async revokeFundingMandate(treasuryId: string, id: string, mutation?: R3MutationOptions): Promise<FundingMandateRevoked> {
    const { data } = await this.#request<FundingMandateRevoked>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/funding-mandates/${safeSegment("id", id)}/revoke`, { requiresCsrf: true, mutation });
    return data;
  }

  /** Plans a pool. Moves and authorizes no money. */
  async createFundingPool(treasuryId: string, body: FundingPoolInput, mutation?: R3MutationOptions): Promise<FundingPool> {
    const { data } = await this.#request<FundingPool>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/funding-pools`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Decides on observed commitments. Send no body. */
  async evaluateFundingPool(treasuryId: string, id: string, mutation?: R3MutationOptions): Promise<FundingEvaluation> {
    const { data } = await this.#request<FundingEvaluation>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/funding-pools/${safeSegment("id", id)}/evaluate`, { requiresCsrf: true, mutation });
    return data;
  }

  /** 201 with a proposal when below the floor, otherwise 200 with proposal null. */
  async proposeReplenishment(treasuryId: string, body: ReplenishmentInput, mutation?: R3MutationOptions): Promise<Replenishment> {
    const { data } = await this.#request<Replenishment>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/replenishments`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Advisory. One per asset, horizon and day. */
  async createForecast(treasuryId: string, body: ForecastInput, mutation?: R3MutationOptions): Promise<ForecastRecorded> {
    const { data } = await this.#request<ForecastRecorded>("POST", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/forecasts`, { body, requiresCsrf: true, mutation });
    return data;
  }

  /** Advisory backtest; predicted is null when the evidence is weak. */
  async getForecasts(treasuryId: string, asset: string, horizonDays: number): Promise<ForecastBacktest> {
    const { data } = await this.#request<ForecastBacktest>("GET", `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/forecasts?${new URLSearchParams({ asset, horizonDays: String(horizonDays) })}`);
    return data;
  }

  async getPreparation(preparationId: string): Promise<PreparationDetail> {
    const { data } = await this.#request<PreparationDetail>(
      "GET",
      `/api/v1/preparations/${safeSegment("preparationId", preparationId)}`
    );
    return data;
  }

  async broadcastPreparation(
    preparationId: string,
    body: BroadcastRequest,
    mutation?: R3MutationOptions
  ): Promise<BroadcastOutcome> {
    const { status, data } = await this.#request<BroadcastResponse>(
      "POST",
      `/api/v1/preparations/${safeSegment("preparationId", preparationId)}/broadcast`,
      { body, requiresCsrf: true, mutation, acceptStatuses: [422, 502] }
    );
    return { status: status as 202 | 422 | 502, body: data };
  }

  async prepareFunding(
    treasuryId: string,
    body: PrepareFundingRequest,
    mutation?: R3MutationOptions
  ): Promise<R3Prepared> {
    const { data } = await this.#request<R3Prepared>(
      "POST",
      `/api/v1/treasuries/${safeSegment("treasuryId", treasuryId)}/funding/prepare`,
      { body, requiresCsrf: true, mutation }
    );
    return data;
  }
}
