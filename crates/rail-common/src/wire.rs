// Generated from spec/domain-types.yaml by scripts/generate.sh.
use serde::{Deserialize, Serialize};

pub type Id = String;

pub type Time = String;

pub type Hash = String;

pub type Amount = String;

pub type Text = String;

pub type Count = u32;

pub type Flag = bool;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Role {
    #[serde(rename = "ADMIN")]
    Admin,
    #[serde(rename = "OPERATOR")]
    Operator,
    #[serde(rename = "AUDITOR")]
    Auditor,
    #[serde(rename = "DEVELOPER")]
    Developer,
    #[serde(rename = "AGENT")]
    Agent,
    #[serde(rename = "PUBLIC")]
    Public,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RouteId {
    #[serde(rename = "cctp-stellar-sepolia-usdc-v1")]
    CctpStellarSepoliaUsdcV1,
    #[serde(rename = "cctp-sepolia-stellar-usdc-v1")]
    CctpSepoliaStellarUsdcV1,
    #[serde(rename = "oft-stellar-sepolia-orblz-v1")]
    OftStellarSepoliaOrblzV1,
    #[serde(rename = "its-stellar-sepolia-orbax-v1")]
    ItsStellarSepoliaOrbaxV1,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum NetworkId {
    #[serde(rename = "stellar:testnet")]
    StellarTestnet,
    #[serde(rename = "eip155:11155111")]
    Eip15511155111,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Action {
    #[serde(rename = "TRANSFER")]
    Transfer,
    #[serde(rename = "REFERENCE_DEPOSIT")]
    ReferenceDeposit,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Status {
    #[serde(rename = "DRAFT")]
    Draft,
    #[serde(rename = "DENIED")]
    Denied,
    #[serde(rename = "AWAITING_APPROVAL")]
    AwaitingApproval,
    #[serde(rename = "AUTHORIZED")]
    Authorized,
    #[serde(rename = "RESERVED")]
    Reserved,
    #[serde(rename = "PREPARED")]
    Prepared,
    #[serde(rename = "SUBMISSION_UNKNOWN")]
    SubmissionUnknown,
    #[serde(rename = "SUBMITTED")]
    Submitted,
    #[serde(rename = "FAILED_SOURCE")]
    FailedSource,
    #[serde(rename = "FINALIZED")]
    Finalized,
    #[serde(rename = "PENDING")]
    Pending,
    #[serde(rename = "DELAYED")]
    Delayed,
    #[serde(rename = "DELIVERED")]
    Delivered,
    #[serde(rename = "RECEIVED")]
    Received,
    #[serde(rename = "ACTION_PENDING")]
    ActionPending,
    #[serde(rename = "ACTION_FAILED")]
    ActionFailed,
    #[serde(rename = "RECOVERABLE")]
    Recoverable,
    #[serde(rename = "RETRY_PENDING")]
    RetryPending,
    #[serde(rename = "COMPLETED")]
    Completed,
    #[serde(rename = "RECLAIMED")]
    Reclaimed,
    #[serde(rename = "RECONCILIATION_REQUIRED")]
    ReconciliationRequired,
    #[serde(rename = "CANCELLED")]
    Cancelled,
    #[serde(rename = "EXPIRED")]
    Expired,
}

pub type Address = String;

pub type Payload = String;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum EvidenceLevel {
    #[serde(rename = "UNVERIFIED")]
    Unverified,
    #[serde(rename = "DOC_VERIFIED")]
    DocVerified,
    #[serde(rename = "LIVE_VERIFIED")]
    LiveVerified,
    #[serde(rename = "UNSUPPORTED")]
    Unsupported,
}

pub type AssetId = String;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Phase {
    #[serde(rename = "ACTIVATE")]
    Activate,
    #[serde(rename = "REVOKE")]
    Revoke,
    #[serde(rename = "PAUSE")]
    Pause,
    #[serde(rename = "RESUME")]
    Resume,
    #[serde(rename = "DELEGATE")]
    Delegate,
    #[serde(rename = "REMOVE")]
    Remove,
    #[serde(rename = "APPROVE")]
    Approve,
    #[serde(rename = "RESERVE")]
    Reserve,
    #[serde(rename = "DISPATCH")]
    Dispatch,
    #[serde(rename = "MINT")]
    Mint,
    #[serde(rename = "DEPOSIT")]
    Deposit,
    #[serde(rename = "RETRY")]
    Retry,
    #[serde(rename = "RECLAIM")]
    Reclaim,
    #[serde(rename = "VOID")]
    Void,
    #[serde(rename = "CREATE")]
    Create,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ProofKind {
    #[serde(rename = "SEP10")]
    Sep10,
    #[serde(rename = "SIWE")]
    Siwe,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Mode {
    #[serde(rename = "LOCAL")]
    Local,
    #[serde(rename = "TESTNET")]
    Testnet,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SubscriptionState {
    #[serde(rename = "DISABLED")]
    Disabled,
    #[serde(rename = "ACTIVE")]
    Active,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PolicyState {
    #[serde(rename = "DRAFT")]
    Draft,
    #[serde(rename = "ACTIVE")]
    Active,
    #[serde(rename = "PAUSED")]
    Paused,
    #[serde(rename = "REVOKED")]
    Revoked,
    #[serde(rename = "EXPIRED")]
    Expired,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ReservationState {
    #[serde(rename = "HELD")]
    Held,
    #[serde(rename = "USED")]
    Used,
    #[serde(rename = "RELEASED")]
    Released,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ClaimState {
    #[serde(rename = "FUNDED")]
    Funded,
    #[serde(rename = "RECOVERABLE")]
    Recoverable,
    #[serde(rename = "SPENT")]
    Spent,
    #[serde(rename = "RECLAIMED")]
    Reclaimed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum AttemptState {
    #[serde(rename = "PREPARED")]
    Prepared,
    #[serde(rename = "SUBMISSION_UNKNOWN")]
    SubmissionUnknown,
    #[serde(rename = "SUBMITTED")]
    Submitted,
    #[serde(rename = "FINALIZED")]
    Finalized,
    #[serde(rename = "FAILED_SOURCE")]
    FailedSource,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Outcome {
    #[serde(rename = "PENDING")]
    Pending,
    #[serde(rename = "CONFIRMED")]
    Confirmed,
    #[serde(rename = "FAILED")]
    Failed,
    #[serde(rename = "UNKNOWN")]
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Bucket {
    #[serde(rename = "opening")]
    Opening,
    #[serde(rename = "free")]
    Free,
    #[serde(rename = "held")]
    Held,
    #[serde(rename = "transit")]
    Transit,
    #[serde(rename = "bridge")]
    Bridge,
    #[serde(rename = "fees")]
    Fees,
    #[serde(rename = "claim")]
    Claim,
    #[serde(rename = "deposit")]
    Deposit,
    #[serde(rename = "beneficiary")]
    Beneficiary,
    #[serde(rename = "discrepancy")]
    Discrepancy,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ApprovalState {
    #[serde(rename = "REQUESTED")]
    Requested,
    #[serde(rename = "APPROVED")]
    Approved,
    #[serde(rename = "REJECTED")]
    Rejected,
    #[serde(rename = "CONSUMED")]
    Consumed,
    #[serde(rename = "VOID")]
    Void,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Health {
    #[serde(rename = "OK")]
    Ok,
    #[serde(rename = "DEGRADED")]
    Degraded,
    #[serde(rename = "UNKNOWN")]
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Machine {
    #[serde(rename = "action")]
    Action,
    #[serde(rename = "delivery")]
    Delivery,
    #[serde(rename = "policy")]
    Policy,
    #[serde(rename = "proposal")]
    Proposal,
    #[serde(rename = "receipt")]
    Receipt,
    #[serde(rename = "recovery")]
    Recovery,
    #[serde(rename = "reservation")]
    Reservation,
    #[serde(rename = "source")]
    Source,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ErrorCode {
    #[serde(rename = "INVALID_REQUEST")]
    InvalidRequest,
    #[serde(rename = "SESSION_REQUIRED")]
    SessionRequired,
    #[serde(rename = "FORBIDDEN")]
    Forbidden,
    #[serde(rename = "NOT_FOUND")]
    NotFound,
    #[serde(rename = "STATE_CONFLICT")]
    StateConflict,
    #[serde(rename = "IDEMPOTENCY_MISMATCH")]
    IdempotencyMismatch,
    #[serde(rename = "STALE_QUOTE")]
    StaleQuote,
    #[serde(rename = "SUBMISSION_UNKNOWN")]
    SubmissionUnknown,
    #[serde(rename = "TOO_LARGE")]
    TooLarge,
    #[serde(rename = "POLICY_DENIED")]
    PolicyDenied,
    #[serde(rename = "UNSUPPORTED_ROUTE")]
    UnsupportedRoute,
    #[serde(rename = "INVALID_AMOUNT")]
    InvalidAmount,
    #[serde(rename = "INVALID_PROOF")]
    InvalidProof,
    #[serde(rename = "RATE_LIMITED")]
    RateLimited,
    #[serde(rename = "INTERNAL")]
    Internal,
    #[serde(rename = "DEPENDENCY_UNAVAILABLE")]
    DependencyUnavailable,
    #[serde(rename = "PAYEE_STALE")]
    PayeeStale,
    #[serde(rename = "ACCEPTANCE_PENDING")]
    AcceptancePending,
    #[serde(rename = "DUTY_CONFLICT")]
    DutyConflict,
    #[serde(rename = "EVIDENCE_INCOMPLETE")]
    EvidenceIncomplete,
    #[serde(rename = "LEDGER_IDEMPOTENCY_CONFLICT")]
    LedgerIdempotencyConflict,
    #[serde(rename = "ROUTE_OPERATION_UNSUPPORTED")]
    RouteOperationUnsupported,
    #[serde(rename = "BENEFICIARY_FORMAT_INVALID")]
    BeneficiaryFormatInvalid,
    #[serde(rename = "AMOUNT_UNREPRESENTABLE")]
    AmountUnrepresentable,
    #[serde(rename = "IDEMPOTENCY_CONFLICT")]
    IdempotencyConflict,
    #[serde(rename = "SIMULATION_UNAVAILABLE")]
    SimulationUnavailable,
    #[serde(rename = "DEPOSIT_OVER_CAPACITY")]
    DepositOverCapacity,
    #[serde(rename = "DEPOSIT_CAPACITY_UNKNOWN")]
    DepositCapacityUnknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CapacityStatus {
    #[serde(rename = "FITS")]
    Fits,
    #[serde(rename = "EXCEEDS")]
    Exceeds,
    #[serde(rename = "UNCERTAIN")]
    Uncertain,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SupplierStatus {
    #[serde(rename = "PROPOSED")]
    Proposed,
    #[serde(rename = "VERIFIED")]
    Verified,
    #[serde(rename = "SUSPENDED")]
    Suspended,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PayeeState {
    #[serde(rename = "PROPOSED")]
    Proposed,
    #[serde(rename = "VERIFIED")]
    Verified,
    #[serde(rename = "SUSPENDED")]
    Suspended,
    #[serde(rename = "SUPERSEDED")]
    Superseded,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum InvoiceState {
    #[serde(rename = "OPEN")]
    Open,
    #[serde(rename = "RESERVED")]
    Reserved,
    #[serde(rename = "IN_FLIGHT")]
    InFlight,
    #[serde(rename = "FINANCE_ACCEPTANCE_PENDING")]
    FinanceAcceptancePending,
    #[serde(rename = "PARTIAL")]
    Partial,
    #[serde(rename = "DISPUTED")]
    Disputed,
    #[serde(rename = "PAID")]
    Paid,
    #[serde(rename = "CLOSED")]
    Closed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PlanState {
    #[serde(rename = "DRAFT")]
    Draft,
    #[serde(rename = "APPROVING")]
    Approving,
    #[serde(rename = "AUTHORIZED")]
    Authorized,
    #[serde(rename = "LOCKED")]
    Locked,
    #[serde(rename = "SUPERSEDED")]
    Superseded,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ReceiptLegState {
    #[serde(rename = "EXPECTED")]
    Expected,
    #[serde(rename = "FUNDED")]
    Funded,
    #[serde(rename = "RECOVERABLE")]
    Recoverable,
    #[serde(rename = "APPLIED")]
    Applied,
    #[serde(rename = "RECLAIMED")]
    Reclaimed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ReceiptLegFinality {
    #[serde(rename = "UNKNOWN")]
    Unknown,
    #[serde(rename = "PROVISIONAL")]
    Provisional,
    #[serde(rename = "FINAL")]
    Final,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CaseState {
    #[serde(rename = "OPEN")]
    Open,
    #[serde(rename = "INVESTIGATING")]
    Investigating,
    #[serde(rename = "RESOLVED")]
    Resolved,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DecideInvoiceInputDecision {
    #[serde(rename = "ACCEPT")]
    Accept,
    #[serde(rename = "DISPUTE")]
    Dispute,
    #[serde(rename = "RESOLVE")]
    Resolve,
    #[serde(rename = "CLOSE")]
    Close,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ControlDecisionState {
    #[serde(rename = "ALLOW")]
    Allow,
    #[serde(rename = "HOLD")]
    Hold,
    #[serde(rename = "BLOCK")]
    Block,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum VerifiedReceiptReconciliation {
    #[serde(rename = "UNKNOWN")]
    Unknown,
    #[serde(rename = "MATCHED")]
    Matched,
    #[serde(rename = "CONFLICT")]
    Conflict,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TreasuryGrantRole {
    #[serde(rename = "AUDITOR")]
    Auditor,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TreasuryMemberState {
    #[serde(rename = "AUDITOR")]
    Auditor,
    #[serde(rename = "NONE")]
    None,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Organization {
    pub id: Id,
    pub name: Text,
    #[serde(rename = "createdAt")]
    pub created_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct User {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub wallet: Address,
    pub role: Role,
    pub enabled: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Treasury {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub name: Text,
    pub contract: Address,
    pub epoch: Hash,
    pub paused: Flag,
    #[serde(rename = "createdAt")]
    pub created_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AccountBinding {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    pub network: NetworkId,
    pub address: Address,
    #[serde(rename = "verifiedAt")]
    pub verified_at: Time,
    pub enabled: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyVersion {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    pub version: Count,
    pub rules: Rules,
    pub digest: Hash,
    pub state: PolicyState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Delegation {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    #[serde(rename = "userId")]
    pub user_id: Id,
    pub route: RouteId,
    pub asset: AssetId,
    pub cap: Amount,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    pub revoked: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Quote {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    #[serde(rename = "accountId")]
    pub account_id: Id,
    pub route: RouteId,
    pub asset: AssetId,
    pub gross: Amount,
    pub beneficiary: Address,
    pub action: Action,
    #[serde(rename = "destinationAsset")]
    pub destination_asset: AssetId,
    pub fee: Amount,
    #[serde(rename = "feeCap")]
    pub fee_cap: Amount,
    #[serde(rename = "nativeAsset")]
    pub native_asset: AssetId,
    #[serde(rename = "nativeCap")]
    pub native_cap: Amount,
    pub minimum: Amount,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    pub snapshot: Hash,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity: Option<DepositCapacity>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DepositCapacity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap: Option<Amount>,
    #[serde(rename = "netMin")]
    pub net_min: Amount,
    #[serde(rename = "netMax")]
    pub net_max: Amount,
    pub status: CapacityStatus,
    #[serde(rename = "observedAt")]
    pub observed_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    #[serde(rename = "quoteId")]
    pub quote_id: Id,
    #[serde(rename = "policyId")]
    pub policy_id: Id,
    #[serde(rename = "proposerId")]
    pub proposer_id: Id,
    pub nonce: Hash,
    pub digest: Hash,
    pub deadline: Time,
    pub status: Status,
    pub revision: Count,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "intentId")]
    pub intent_id: Id,
    #[serde(rename = "userId")]
    pub user_id: Id,
    pub digest: Hash,
    pub expiry: Time,
    pub state: ApprovalState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reservation {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "intentId")]
    pub intent_id: Id,
    pub gross: Amount,
    pub asset: AssetId,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    pub state: ReservationState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionAttempt {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "intentId")]
    pub intent_id: Id,
    pub phase: Phase,
    pub sequence: Count,
    pub signer: Address,
    pub network: NetworkId,
    #[serde(rename = "unsignedHash")]
    pub unsigned_hash: Hash,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    pub state: AttemptState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChainTransaction {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub network: NetworkId,
    #[serde(rename = "txHash")]
    pub tx_hash: Hash,
    pub height: Amount,
    #[serde(rename = "blockHash")]
    pub block_hash: Hash,
    pub result: Outcome,
    #[serde(rename = "feeAsset")]
    pub fee_asset: AssetId,
    pub fee: Amount,
    #[serde(rename = "observedAt")]
    pub observed_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderMessage {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "intentId")]
    pub intent_id: Id,
    pub route: RouteId,
    #[serde(rename = "sourceTxId")]
    pub source_tx_id: Id,
    #[serde(rename = "messageKey")]
    pub message_key: Hash,
    #[serde(rename = "payloadHash")]
    pub payload_hash: Hash,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "intentId")]
    pub intent_id: Id,
    #[serde(rename = "messageId")]
    pub message_id: Id,
    #[serde(rename = "txId")]
    pub tx_id: Id,
    pub asset: AssetId,
    pub actual: Amount,
    pub fee: Amount,
    pub beneficiary: Address,
    #[serde(rename = "observedAt")]
    pub observed_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DestinationAction {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "receiptId")]
    pub receipt_id: Id,
    pub sequence: Count,
    pub action: Action,
    pub result: Outcome,
    #[serde(rename = "txId")]
    pub tx_id: Id,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryClaim {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "receiptId")]
    pub receipt_id: Id,
    pub beneficiary: Address,
    pub asset: AssetId,
    pub funded: Amount,
    pub remaining: Amount,
    pub state: ClaimState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LedgerEntry {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    pub asset: AssetId,
    pub debit: Bucket,
    pub credit: Bucket,
    pub amount: Amount,
    #[serde(rename = "evidenceId")]
    pub evidence_id: Hash,
    #[serde(rename = "postingKey")]
    pub posting_key: Hash,
    #[serde(rename = "occurredAt")]
    pub occurred_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BalanceObservation {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    #[serde(rename = "accountId")]
    pub account_id: Id,
    pub asset: AssetId,
    pub height: Amount,
    #[serde(rename = "blockHash")]
    pub block_hash: Hash,
    pub observed: Amount,
    #[serde(rename = "observedAt")]
    pub observed_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AuditEvent {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    pub actor: Text,
    pub kind: Text,
    #[serde(rename = "evidenceId")]
    pub evidence_id: Hash,
    pub previous: Hash,
    pub digest: Hash,
    #[serde(rename = "traceId")]
    pub trace_id: Id,
    #[serde(rename = "occurredAt")]
    pub occurred_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IndexerCheckpoint {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub network: NetworkId,
    pub stream: Text,
    pub height: Amount,
    #[serde(rename = "blockHash")]
    pub block_hash: Hash,
    pub cursor: Text,
    #[serde(rename = "updatedAt")]
    pub updated_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OutboxJob {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub topic: Text,
    pub dedup: Hash,
    #[serde(rename = "subjectId")]
    pub subject_id: Id,
    #[serde(rename = "dueAt")]
    pub due_at: Time,
    #[serde(rename = "leaseUntil")]
    pub lease_until: Time,
    pub attempts: Count,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WebhookSubscription {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    pub url: Text,
    pub state: SubscriptionState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryAttempt {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "subscriptionId")]
    pub subscription_id: Id,
    #[serde(rename = "evidenceId")]
    pub evidence_id: Hash,
    pub sequence: Count,
    pub result: Outcome,
    #[serde(rename = "occurredAt")]
    pub occurred_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Incident {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    pub code: Text,
    #[serde(rename = "evidenceId")]
    pub evidence_id: Hash,
    #[serde(rename = "openedAt")]
    pub opened_at: Time,
    pub closed: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgentProposal {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    #[serde(rename = "delegationId")]
    pub delegation_id: Id,
    #[serde(rename = "quoteId")]
    pub quote_id: Id,
    pub reason: Text,
    pub snapshot: Hash,
    pub target: Amount,
    #[serde(rename = "createdAt")]
    pub created_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "subjectId")]
    pub subject_id: Id,
    pub machine: Machine,
    pub prior: Text,
    pub next: Text,
    pub actor: Text,
    #[serde(rename = "type")]
    pub r#type: Text,
    pub revision: Count,
    #[serde(rename = "evidenceId")]
    pub evidence_id: Hash,
    pub attempt: Count,
    #[serde(rename = "effectiveAt")]
    pub effective_at: Time,
    #[serde(rename = "observedAt")]
    pub observed_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "userId")]
    pub user_id: Id,
    #[serde(rename = "tokenHash")]
    pub token_hash: Hash,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    pub revoked: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Idempotency {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "userId")]
    pub user_id: Id,
    pub operation: Text,
    pub key: Id,
    #[serde(rename = "bodyHash")]
    pub body_hash: Hash,
    #[serde(rename = "resultId")]
    pub result_id: Id,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Inbox {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub network: NetworkId,
    #[serde(rename = "eventKey")]
    pub event_key: Hash,
    #[serde(rename = "payloadHash")]
    pub payload_hash: Hash,
    pub height: Amount,
    pub position: Count,
    #[serde(rename = "observedAt")]
    pub observed_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub network: NetworkId,
    pub digest: Hash,
    pub location: Text,
    #[serde(rename = "capturedAt")]
    pub captured_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Adjustment {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "originalId")]
    pub original_id: Id,
    #[serde(rename = "replacementId")]
    pub replacement_id: Id,
    pub reason: Text,
    #[serde(rename = "firstId")]
    pub first_id: Id,
    #[serde(rename = "secondId")]
    pub second_id: Id,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub start: Time,
    pub end: Time,
    pub asset: AssetId,
    pub routes: Vec<RouteId>,
    pub beneficiaries: Vec<Address>,
    pub actions: Vec<Action>,
    #[serde(rename = "perIntent")]
    pub per_intent: Amount,
    pub daily: Amount,
    pub exposure: Amount,
    #[serde(rename = "feeCap")]
    pub fee_cap: Amount,
    #[serde(rename = "nativeCap")]
    pub native_cap: Amount,
    pub minimum: Amount,
    pub threshold: Count,
    pub approvers: Vec<Address>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub id: AssetId,
    pub network: NetworkId,
    pub decimals: Count,
    pub symbol: Text,
    #[serde(rename = "testOnly")]
    pub test_only: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RouteCapability {
    pub route: RouteId,
    pub source: NetworkId,
    pub destination: NetworkId,
    pub asset: AssetId,
    #[serde(rename = "destinationAsset")]
    pub destination_asset: AssetId,
    pub actions: Vec<Action>,
    pub evidence: EvidenceLevel,
    pub available: Flag,
    pub reason: Text,
    #[serde(rename = "checkedAt")]
    pub checked_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub id: NetworkId,
    #[serde(rename = "providerIds")]
    pub provider_ids: Vec<Text>,
    pub finality: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HealthResponse {
    pub status: Health,
    #[serde(rename = "checkedAt")]
    pub checked_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    pub mode: Mode,
    pub version: Text,
    pub spec: Hash,
    pub webhooks: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChallengeRequest {
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub wallet: Address,
    pub kind: ProofKind,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Challenge {
    pub id: Id,
    pub payload: Payload,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Verify {
    #[serde(rename = "challengeId")]
    pub challenge_id: Id,
    pub signature: Payload,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub user: User,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Ack {
    pub id: Id,
    pub accepted: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreateTreasury {
    pub name: Text,
    pub admins: Vec<Address>,
    pub operators: Vec<Address>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bind {
    pub address: Address,
    pub network: NetworkId,
    pub proof: Verify,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Balance {
    pub observation: BalanceObservation,
    pub available: Amount,
    pub held: Amount,
    #[serde(rename = "inFlight")]
    pub in_flight: Amount,
    pub received: Amount,
    pub stale: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NewPolicy {
    pub rules: Rules,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QuoteRequest {
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    #[serde(rename = "accountId")]
    pub account_id: Id,
    pub route: RouteId,
    pub asset: AssetId,
    pub gross: Amount,
    pub beneficiary: Address,
    pub action: Action,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub allowed: Flag,
    pub reasons: Vec<Text>,
    pub snapshot: Hash,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NewDelegation {
    #[serde(rename = "userId")]
    pub user_id: Id,
    pub route: RouteId,
    pub asset: AssetId,
    pub cap: Amount,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NewIntent {
    #[serde(rename = "quoteId")]
    pub quote_id: Id,
    #[serde(rename = "policyId")]
    pub policy_id: Id,
    pub nonce: Hash,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalRequest {
    pub digest: Hash,
    pub approve: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Prepare {
    pub phase: Phase,
    pub digest: Hash,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Prepared {
    pub id: Id,
    pub phase: Phase,
    pub network: NetworkId,
    pub signer: Address,
    pub unsigned: Payload,
    pub digest: Hash,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Submit {
    #[serde(rename = "preparationId")]
    pub preparation_id: Id,
    pub network: NetworkId,
    #[serde(rename = "txHash")]
    pub tx_hash: Hash,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Recovery {
    pub claims: Vec<RecoveryClaim>,
    #[serde(rename = "mayRetry")]
    pub may_retry: Flag,
    #[serde(rename = "mayReclaim")]
    pub may_reclaim: Flag,
    pub reason: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    #[serde(rename = "asOf")]
    pub as_of: Time,
    pub ledger: Vec<LedgerEntry>,
    pub audit: Vec<AuditEvent>,
    pub next: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlanRequest {
    #[serde(rename = "delegationId")]
    pub delegation_id: Id,
    #[serde(rename = "accountId")]
    pub account_id: Id,
    pub beneficiary: Address,
    pub target: Amount,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Confirm {
    pub digest: Hash,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reason {
    pub reason: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NewHook {
    pub url: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Error {
    pub code: ErrorCode,
    pub message: Text,
    #[serde(rename = "nextStep")]
    pub next_step: Text,
    pub retryable: Flag,
    #[serde(rename = "traceId")]
    pub trace_id: Id,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Supplier {
    pub id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    pub name: Text,
    #[serde(rename = "ownerId")]
    pub owner_id: Id,
    pub status: SupplierStatus,
    pub revision: Count,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Payee {
    pub id: Id,
    #[serde(rename = "supplierId")]
    pub supplier_id: Id,
    pub version: Count,
    pub network: NetworkId,
    pub asset: AssetId,
    pub address: Address,
    pub state: PayeeState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Invoice {
    pub id: Id,
    #[serde(rename = "supplierId")]
    pub supplier_id: Id,
    #[serde(rename = "invoiceNumber")]
    pub invoice_number: Text,
    pub asset: AssetId,
    pub scale: Count,
    pub amount: Amount,
    #[serde(rename = "dueAt")]
    pub due_at: Time,
    pub outstanding: Amount,
    pub state: InvoiceState,
    pub revision: Count,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Leg {
    pub position: Count,
    pub beneficiary: Address,
    #[serde(rename = "payeeVersionId")]
    pub payee_version_id: Id,
    pub minimum: Amount,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<Amount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bps: Option<Count>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub id: Id,
    #[serde(rename = "obligationId")]
    pub obligation_id: Id,
    pub revision: Count,
    pub legs: Vec<Leg>,
    pub digest: Hash,
    #[serde(rename = "quoteId")]
    pub quote_id: Id,
    pub deadline: Time,
    pub state: PlanState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptLeg {
    #[serde(rename = "legId")]
    pub leg_id: Hash,
    pub beneficiary: Address,
    pub net: Amount,
    pub scale: Count,
    pub asset: AssetId,
    pub state: ReceiptLegState,
    pub finality: ReceiptLegFinality,
    pub attempt: Count,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: Id,
    pub rule: Text,
    pub state: CaseState,
    #[serde(rename = "ownerId")]
    pub owner_id: Id,
    #[serde(rename = "observedAt")]
    pub observed_at: Time,
    pub revision: Count,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub nonce: Hash,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    pub challenge: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Share {
    #[serde(rename = "receiptId")]
    pub receipt_id: Id,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    pub token: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    pub status: Text,
    pub scope: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImportResult {
    pub index: Count,
    pub reason: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub id: Id,
    pub digest: Hash,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreateSupplierInput {
    pub name: Text,
    #[serde(rename = "ownerId")]
    pub owner_id: Id,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RevisePayeeInput {
    pub revision: Count,
    pub network: NetworkId,
    pub asset: AssetId,
    pub address: Address,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PayeeChallengeInput {
    pub revision: Count,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VerifyPayeeInput {
    pub revision: Count,
    pub nonce: Hash,
    pub signature: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInvoiceInput {
    #[serde(rename = "supplierId")]
    pub supplier_id: Id,
    #[serde(rename = "invoiceNumber")]
    pub invoice_number: Text,
    pub asset: AssetId,
    pub scale: Count,
    pub amount: Amount,
    #[serde(rename = "dueAt")]
    pub due_at: Time,
    #[serde(rename = "attachmentId")]
    pub attachment_id: Id,
    #[serde(rename = "attachmentDigest")]
    pub attachment_digest: Hash,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImportInvoicesInput {
    #[serde(rename = "dryRun")]
    pub dry_run: Flag,
    pub rows: Vec<CreateInvoiceInput>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePlanInput {
    pub revision: Count,
    #[serde(rename = "quoteId")]
    pub quote_id: Id,
    pub legs: Vec<Leg>,
    #[serde(rename = "policyId")]
    pub policy_id: Id,
    pub deadline: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DecideInvoiceInput {
    pub revision: Count,
    pub decision: DecideInvoiceInputDecision,
    #[serde(rename = "factId")]
    pub fact_id: Hash,
    #[serde(rename = "legId")]
    pub leg_id: Hash,
    pub amount: Amount,
    pub reason: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluatePlanInput {
    pub revision: Count,
    pub digest: Hash,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BindPlanInput {
    pub revision: Count,
    pub digest: Hash,
    pub nonce: Hash,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RejectIntentInput {
    pub digest: Hash,
    pub reason: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreateShareInput {
    pub digest: Hash,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    #[serde(rename = "showAmount")]
    pub show_amount: Flag,
    #[serde(rename = "consentId")]
    pub consent_id: Id,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VerifyShareInput {
    pub token: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AssignIncidentInput {
    pub rule: Text,
    #[serde(rename = "subjectId")]
    pub subject_id: Id,
    #[serde(rename = "ownerId")]
    pub owner_id: Id,
    pub reason: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveIncidentInput {
    pub revision: Count,
    #[serde(rename = "factId")]
    pub fact_id: Hash,
    pub reason: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PauseRouteInput {
    pub reason: Text,
    pub revision: Count,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResumeRouteInput {
    pub reason: Text,
    pub revision: Count,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionAck {
    pub id: Id,
    pub revision: Count,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ControlDecision {
    pub id: Id,
    pub rule: Text,
    pub observed: Text,
    pub threshold: Text,
    #[serde(rename = "asOf")]
    pub as_of: Time,
    #[serde(rename = "nextStep")]
    pub next_step: Text,
    pub state: ControlDecisionState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VerifiedReceipt {
    pub version: Text,
    #[serde(rename = "intentId")]
    pub intent_id: Id,
    pub digest: Hash,
    #[serde(rename = "policyDigest")]
    pub policy_digest: Hash,
    #[serde(rename = "manifestDigest")]
    pub manifest_digest: Hash,
    #[serde(rename = "buildDigest")]
    pub build_digest: Hash,
    pub legs: Vec<ReceiptLeg>,
    #[serde(rename = "feeAtoms")]
    pub fee_atoms: Amount,
    #[serde(rename = "sponsorAtoms")]
    pub sponsor_atoms: Amount,
    pub reconciliation: VerifiedReceiptReconciliation,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterChallengeRequest {
    pub wallet: Address,
    #[serde(rename = "orgName")]
    pub org_name: Text,
    pub kind: ProofKind,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterVerifyRequest {
    #[serde(rename = "challengeId")]
    pub challenge_id: Id,
    pub signature: Payload,
    #[serde(rename = "orgName")]
    pub org_name: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InviteChallengeRequest {
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub wallet: Address,
    #[serde(rename = "inviteToken")]
    pub invite_token: Text,
    pub kind: ProofKind,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InviteAcceptRequest {
    #[serde(rename = "challengeId")]
    pub challenge_id: Id,
    pub signature: Payload,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SelectOrgRequest {
    #[serde(rename = "orgId")]
    pub org_id: Id,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInvitationRequest {
    pub wallet: Address,
    pub role: Role,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreatedInvitation {
    pub invitation: InvitationSummary,
    pub token: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InvitationSummary {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub wallet: Address,
    pub role: Role,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    #[serde(rename = "createdAt")]
    pub created_at: Time,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareFundingRequest {
    pub network: NetworkId,
    pub asset: AssetId,
    pub amount: Amount,
    pub signer: Address,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PreparationDetail {
    pub id: Id,
    #[serde(rename = "orgId")]
    pub org_id: Id,
    #[serde(rename = "treasuryId")]
    pub treasury_id: Id,
    #[serde(rename = "subjectId")]
    pub subject_id: Id,
    pub phase: Phase,
    pub network: NetworkId,
    pub signer: Address,
    pub unsigned: Payload,
    pub digest: Hash,
    pub status: Text,
    #[serde(rename = "expiresAt")]
    pub expires_at: Time,
    pub closed: Flag,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BroadcastRequest {
    #[serde(rename = "signedTxXdr")]
    pub signed_tx_xdr: Payload,
    pub network: NetworkId,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BroadcastResponse {
    #[serde(rename = "preparationId")]
    pub preparation_id: Id,
    #[serde(rename = "txHash")]
    pub tx_hash: Hash,
    pub status: Text,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LinkAccountChallengeRequest {
    #[serde(rename = "orgId")]
    pub org_id: Id,
    pub wallet: Address,
    pub kind: ProofKind,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TreasuryMember {
    #[serde(rename = "userId")]
    pub user_id: Id,
    pub role: TreasuryGrantRole,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TreasuryMemberInput {
    pub role: TreasuryGrantRole,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TreasuryMemberChange {
    #[serde(rename = "userId")]
    pub user_id: Id,
    pub role: TreasuryMemberState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<Flag>,
}
