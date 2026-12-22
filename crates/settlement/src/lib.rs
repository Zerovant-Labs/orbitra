pub mod ledger;
pub mod reconcile;
pub mod recovery;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use orbitra_rail_common::{
    Action, Address, AssetId, AttemptState, ChainTransaction, ClaimState, ErrorCode, Hash, Id,
    Incident, LedgerEntry, Machine, Metadata, Outcome, PolicyState, ProviderMessage, RailFact,
    Receipt, ReceiptLeg, ReceiptLegFinality, ReceiptLegState, ReservationState, RouteId, Status,
    Time, Transition,
};

pub use ledger::{
    available_balance, derive_entry_id, derive_posting_key, parse_canonical_amount,
    parse_positive_amount, post, post_adjustment, scale_amount_exact, verify_bridge_pair,
    AdjustmentSpec, AssetTotals, BridgePairCheck, LedgerError, LedgerState, PostOutcome,
    PostingProposal, MAX_CANONICAL_AMOUNT,
};

pub const DELIVERY_DELAY_SECONDS: u64 = 1_800;
pub const RECOVERY_TIMEOUT_SECONDS: u64 = 86_400;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ProposalState {
    #[default]
    None,
    Draft,
    Denied,
    AwaitingApproval,
    Authorized,
    Cancelled,
    Expired,
    Dispatched,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DeliveryState {
    #[default]
    None,
    Pending,
    Delayed,
    Delivered,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ReceiptState {
    #[default]
    None,
    Received,
    Disputed,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ActionState {
    #[default]
    None,
    ActionPending,
    ActionFailed,
    RetryPending,
    Completed,
    Abandoned,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntentSpec {
    pub org_id: Id,
    pub treasury_id: Id,
    pub intent_id: Id,
    pub route: RouteId,
    pub action_kind: Action,
    pub source_asset: AssetId,
    pub destination_asset: AssetId,
    pub source_decimals: u8,
    pub destination_decimals: u8,
    pub gross: u128,
    pub minimum: u128,
    pub fee_cap: u128,
    pub beneficiary: Address,
    pub assisted_funding: bool,
}

#[derive(Clone, Debug)]
pub enum FactKind {
    OpeningBalance {
        amount: u128,
    },
    ProposalDraft,
    ProposalDenied,
    ProposalAwaitingApproval,
    ProposalAuthorized,
    ProposalCancelled,
    ProposalExpired,
    ReservationHeld,
    ReservationReleased,
    SourcePrepared,
    SourceBroadcastLeased,
    /// Finalized source-chain proof that the prepared transaction's deadline passed and it was never
    /// submitted. The only exit for an assisted preparation, which has no contract hold to release.
    SourceLapsed,
    Rail(RailFact),
    DeliveryDelayed,
    ReceiptReconciled {
        actual: u128,
        fee: u128,
    },
    ActionPending,
    ActionFailed {
        attempt: u32,
        code: u16,
        native_fee: Option<(AssetId, u128)>,
    },
    RetryRequested {
        attempt: u32,
    },
    RetryTxReverted {
        attempt: u32,
        native_fee: Option<(AssetId, u128)>,
    },
    ActionCompleted {
        attempt: u32,
        net: u128,
        native_fee: Option<(AssetId, u128)>,
    },
    RecoveryFunded {
        net: u128,
        funded_at: Time,
    },
    RecoveryTimeout,
    RecoveryReclaimed {
        beneficiary: Address,
        net: u128,
        native_fee: Option<(AssetId, u128)>,
    },
}

#[derive(Clone, Debug)]
pub struct ReducerInput {
    pub event_key: Hash,
    pub payload_hash: Hash,
    pub org_id: Id,
    pub treasury_id: Id,
    pub subject_id: Id,
    pub expected_revision: Option<u32>,
    pub evidence_id: Hash,
    pub attempt: u32,
    pub height: u64,
    pub position: u32,
    pub effective_at: Time,
    pub observed_at: Time,
    pub kind: FactKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReduceError {
    InvalidInput(&'static str),
    TenantMismatch,
    SubjectMismatch,
    RevisionConflict { expected: u32, actual: u32 },
    Ledger(LedgerError),
}

impl ReduceError {
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidInput(_) => ErrorCode::InvalidRequest,
            Self::TenantMismatch => ErrorCode::NotFound,
            Self::SubjectMismatch | Self::RevisionConflict { .. } => ErrorCode::StateConflict,
            Self::Ledger(err) => err.code(),
        }
    }
}

impl fmt::Display for ReduceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(field) => write!(f, "invalid reducer input: {field}"),
            Self::TenantMismatch => write!(f, "fact tenant or treasury mismatch"),
            Self::SubjectMismatch => write!(f, "fact subject mismatch"),
            Self::RevisionConflict { expected, actual } => {
                write!(f, "revision conflict: expected {expected}, actual {actual}")
            }
            Self::Ledger(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for ReduceError {}

impl From<LedgerError> for ReduceError {
    fn from(value: LedgerError) -> Self {
        Self::Ledger(value)
    }
}

#[derive(Clone, Debug)]
struct DeferredFact {
    rank: u8,
    input: ReducerInput,
}

#[derive(Clone, Debug)]
pub struct IntentAggregateState {
    pub spec: IntentSpec,
    pub proposal: ProposalState,
    pub reservation: Option<ReservationState>,
    pub source: Option<AttemptState>,
    pub delivery: DeliveryState,
    pub receipt: ReceiptState,
    pub action: ActionState,
    pub recovery: Option<ClaimState>,
    pub revision: u32,
    pub last_attempt: u32,
    pub retry_overlay_attempt: Option<u32>,
    pub source_tx_hash: Option<Hash>,
    pub source_finalized_at: Option<u64>,
    pub message_key: Option<Hash>,
    pub message_payload_hash: Option<Hash>,
    pub receipt_actual: Option<u128>,
    /// Destination receipt event reference (tx id of the observed destination receipt); finality evidence.
    pub receipt_event_ref: Option<String>,
    pub receipt_fee: Option<u128>,
    pub posted_receipt_actual: u128,
    pub funded_at: Option<u64>,
    pub reconciliation_required: bool,
    pub spend_suppressed: bool,
    pub ledger: LedgerState,
    pub transitions: Vec<Transition>,
    pub incidents: Vec<Incident>,
    seen_facts: BTreeMap<Hash, Hash>,
    inbox: Vec<DeferredFact>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReduceOutcome {
    pub status: Status,
    pub revision: u32,
    pub transitions: Vec<Transition>,
    pub ledger_entries: Vec<LedgerEntry>,
    pub incidents: Vec<Incident>,
    pub deduplicated: usize,
    pub deferred: usize,
    pub reconciliation_required: bool,
    pub spend_suppressed: bool,
}

impl IntentAggregateState {
    pub fn new(spec: IntentSpec) -> Result<Self, ReduceError> {
        if !ledger::is_valid_uuid(&spec.org_id) {
            return Err(ReduceError::InvalidInput("spec.org_id"));
        }
        if !ledger::is_valid_uuid(&spec.treasury_id) {
            return Err(ReduceError::InvalidInput("spec.treasury_id"));
        }
        if !ledger::is_valid_uuid(&spec.intent_id) {
            return Err(ReduceError::InvalidInput("spec.intent_id"));
        }
        if spec.gross == 0 || spec.minimum == 0 {
            return Err(ReduceError::InvalidInput("spec.gross_or_minimum"));
        }
        if spec.source_asset.is_empty() || spec.destination_asset.is_empty() {
            return Err(ReduceError::InvalidInput("spec.asset"));
        }
        if spec.beneficiary.is_empty() {
            return Err(ReduceError::InvalidInput("spec.beneficiary"));
        }

        Ok(Self {
            spec,
            proposal: ProposalState::None,
            reservation: None,
            source: None,
            delivery: DeliveryState::None,
            receipt: ReceiptState::None,
            action: ActionState::None,
            recovery: None,
            revision: 0,
            last_attempt: 0,
            retry_overlay_attempt: None,
            source_tx_hash: None,
            source_finalized_at: None,
            message_key: None,
            message_payload_hash: None,
            receipt_actual: None,
            receipt_event_ref: None,
            receipt_fee: None,
            posted_receipt_actual: 0,
            funded_at: None,
            reconciliation_required: false,
            spend_suppressed: false,
            ledger: LedgerState::new(),
            transitions: Vec::new(),
            incidents: Vec::new(),
            seen_facts: BTreeMap::new(),
            inbox: Vec::new(),
        })
    }

    pub fn status(&self) -> Status {
        project_status(self)
    }

    pub fn inbox_len(&self) -> usize {
        self.inbox.len()
    }
}

pub fn project_status(state: &IntentAggregateState) -> Status {
    if state.reconciliation_required || state.receipt == ReceiptState::Disputed {
        return Status::ReconciliationRequired;
    }

    // Tier 1: RECLAIMED or COMPLETED with final proof.
    if state.recovery == Some(ClaimState::Reclaimed) {
        return Status::Reclaimed;
    }
    match state.spec.action_kind {
        Action::ReferenceDeposit => {
            if state.action == ActionState::Completed && state.recovery == Some(ClaimState::Spent) {
                return Status::Completed;
            }
        }
        Action::Transfer => {
            if state.delivery == DeliveryState::Delivered
                && state.receipt == ReceiptState::Received
                && state.receipt_actual.is_some()
            {
                return Status::Completed;
            }
        }
    }

    // Tier 2: RETRY_PENDING, RECOVERABLE, ACTION_FAILED, ACTION_PENDING, RECEIVED, DELIVERED, DELAYED, PENDING.
    if state.action == ActionState::RetryPending || state.retry_overlay_attempt.is_some() {
        return Status::RetryPending;
    }
    if state.recovery == Some(ClaimState::Recoverable) {
        return Status::Recoverable;
    }
    if state.action == ActionState::ActionFailed {
        return Status::ActionFailed;
    }
    if state.action == ActionState::ActionPending {
        return Status::ActionPending;
    }
    if state.receipt == ReceiptState::Received {
        return Status::Received;
    }
    if state.delivery == DeliveryState::Delivered {
        return Status::Delivered;
    }
    if state.delivery == DeliveryState::Delayed {
        return Status::Delayed;
    }
    if state.delivery == DeliveryState::Pending {
        return Status::Pending;
    }

    // Tier 3: FAILED_SOURCE, FINALIZED, SUBMITTED, SUBMISSION_UNKNOWN.
    match state.source {
        Some(AttemptState::FailedSource) => return Status::FailedSource,
        Some(AttemptState::Finalized) => return Status::Finalized,
        Some(AttemptState::Submitted) => return Status::Submitted,
        Some(AttemptState::SubmissionUnknown) => return Status::SubmissionUnknown,
        Some(AttemptState::Prepared) | None => {}
    }

    // Tier 4: CANCELLED, EXPIRED, DENIED, PREPARED, RESERVED (HELD), AUTHORIZED, AWAITING_APPROVAL, DRAFT.
    match state.proposal {
        ProposalState::Cancelled => return Status::Cancelled,
        ProposalState::Expired => return Status::Expired,
        ProposalState::Denied => return Status::Denied,
        ProposalState::None
        | ProposalState::Draft
        | ProposalState::AwaitingApproval
        | ProposalState::Authorized
        | ProposalState::Dispatched => {}
    }
    if state.source == Some(AttemptState::Prepared) {
        return Status::Prepared;
    }
    if state.reservation == Some(ReservationState::Held) {
        return Status::Reserved;
    }
    match state.proposal {
        ProposalState::Authorized => Status::Authorized,
        ProposalState::AwaitingApproval => Status::AwaitingApproval,
        ProposalState::Draft | ProposalState::None => Status::Draft,
        ProposalState::Cancelled => Status::Cancelled,
        ProposalState::Expired => Status::Expired,
        ProposalState::Denied => Status::Denied,
        ProposalState::Dispatched => Status::Finalized,
    }
}

pub fn reduce(
    state: &mut IntentAggregateState,
    inputs: &[ReducerInput],
) -> Result<ReduceOutcome, ReduceError> {
    let mut emitted_transitions = Vec::new();
    let mut emitted_entries = Vec::new();
    let mut emitted_incidents = Vec::new();
    let mut deduplicated = 0usize;
    let mut deferred = 0usize;

    for input in inputs {
        validate_input_envelope(state, input)?;

        if let Some(expected) = input.expected_revision {
            if expected != state.revision {
                return Err(ReduceError::RevisionConflict {
                    expected,
                    actual: state.revision,
                });
            }
        }

        if let Some(existing_payload) = state.seen_facts.get(&input.event_key) {
            if existing_payload == &input.payload_hash {
                deduplicated += 1;
                continue;
            }
            let incident = trigger_reconciliation(
                state,
                "PAYLOAD_CONFLICT",
                input,
                &mut emitted_transitions,
                &mut emitted_incidents,
            )?;
            if incident {
                // Recorded conflict incident and forced reconciliation.
            }
            state
                .seen_facts
                .insert(input.event_key.clone(), input.payload_hash.clone());
            continue;
        }

        match try_apply_one(state, input)? {
            StepResult::Applied {
                transitions,
                postings,
                incidents,
            } => {
                if !postings.is_empty() {
                    let post_res = ledger::post(&mut state.ledger, &postings)?;
                    emitted_entries.extend(post_res.applied);
                    deduplicated += post_res.deduplicated;
                }
                state.transitions.extend(transitions.iter().cloned());
                state.incidents.extend(incidents.iter().cloned());
                emitted_transitions.extend(transitions);
                emitted_incidents.extend(incidents);
                state
                    .seen_facts
                    .insert(input.event_key.clone(), input.payload_hash.clone());

                drain_inbox(
                    state,
                    &mut emitted_transitions,
                    &mut emitted_entries,
                    &mut emitted_incidents,
                    &mut deduplicated,
                )?;
            }
            StepResult::Duplicate => {
                state
                    .seen_facts
                    .insert(input.event_key.clone(), input.payload_hash.clone());
                deduplicated += 1;
            }
            StepResult::Defer => {
                if defer_in_inbox(state, input)? {
                    deferred += 1;
                } else if state.reconciliation_required {
                    if let Some(inc) = state.incidents.last() {
                        if !emitted_incidents.iter().any(|x| x.id == inc.id) {
                            emitted_incidents.push(inc.clone());
                        }
                    }
                } else {
                    deduplicated += 1;
                }
            }
            StepResult::Conflict { code } => {
                trigger_reconciliation(
                    state,
                    code,
                    input,
                    &mut emitted_transitions,
                    &mut emitted_incidents,
                )?;
                state
                    .seen_facts
                    .insert(input.event_key.clone(), input.payload_hash.clone());
            }
            StepResult::ConflictWithLedger { code, postings } => {
                if !postings.is_empty() {
                    let post_res = ledger::post(&mut state.ledger, &postings)?;
                    emitted_entries.extend(post_res.applied);
                    deduplicated += post_res.deduplicated;
                }
                trigger_reconciliation(
                    state,
                    code,
                    input,
                    &mut emitted_transitions,
                    &mut emitted_incidents,
                )?;
                state
                    .seen_facts
                    .insert(input.event_key.clone(), input.payload_hash.clone());
            }
        }
    }

    Ok(ReduceOutcome {
        status: project_status(state),
        revision: state.revision,
        transitions: emitted_transitions,
        ledger_entries: emitted_entries,
        incidents: emitted_incidents,
        deduplicated,
        deferred,
        reconciliation_required: state.reconciliation_required,
        spend_suppressed: state.spend_suppressed,
    })
}

fn drain_inbox(
    state: &mut IntentAggregateState,
    emitted_transitions: &mut Vec<Transition>,
    emitted_entries: &mut Vec<LedgerEntry>,
    emitted_incidents: &mut Vec<Incident>,
    deduplicated: &mut usize,
) -> Result<(), ReduceError> {
    loop {
        if state.inbox.is_empty() {
            break;
        }
        state.inbox.sort_by(|a, b| {
            a.rank
                .cmp(&b.rank)
                .then_with(|| a.input.height.cmp(&b.input.height))
                .then_with(|| a.input.position.cmp(&b.input.position))
                .then_with(|| a.input.observed_at.cmp(&b.input.observed_at))
                .then_with(|| a.input.event_key.cmp(&b.input.event_key))
        });

        let mut progressed = false;
        let pending = std::mem::take(&mut state.inbox);
        let mut remaining = Vec::with_capacity(pending.len());

        for item in pending {
            if state.seen_facts.contains_key(&item.input.event_key) {
                *deduplicated += 1;
                continue;
            }
            match try_apply_one(state, &item.input)? {
                StepResult::Applied {
                    transitions,
                    postings,
                    incidents,
                } => {
                    if !postings.is_empty() {
                        let post_res = ledger::post(&mut state.ledger, &postings)?;
                        emitted_entries.extend(post_res.applied);
                        *deduplicated += post_res.deduplicated;
                    }
                    state.transitions.extend(transitions.iter().cloned());
                    state.incidents.extend(incidents.iter().cloned());
                    emitted_transitions.extend(transitions);
                    emitted_incidents.extend(incidents);
                    state
                        .seen_facts
                        .insert(item.input.event_key, item.input.payload_hash);
                    progressed = true;
                }
                StepResult::Duplicate => {
                    state
                        .seen_facts
                        .insert(item.input.event_key, item.input.payload_hash);
                    *deduplicated += 1;
                }
                StepResult::Defer => {
                    remaining.push(item);
                }
                StepResult::Conflict { code } => {
                    trigger_reconciliation(
                        state,
                        code,
                        &item.input,
                        emitted_transitions,
                        emitted_incidents,
                    )?;
                    state
                        .seen_facts
                        .insert(item.input.event_key, item.input.payload_hash);
                    progressed = true;
                }
                StepResult::ConflictWithLedger { code, postings } => {
                    if !postings.is_empty() {
                        let post_res = ledger::post(&mut state.ledger, &postings)?;
                        emitted_entries.extend(post_res.applied);
                        *deduplicated += post_res.deduplicated;
                    }
                    trigger_reconciliation(
                        state,
                        code,
                        &item.input,
                        emitted_transitions,
                        emitted_incidents,
                    )?;
                    state
                        .seen_facts
                        .insert(item.input.event_key, item.input.payload_hash);
                    progressed = true;
                }
            }
        }

        state.inbox = remaining;
        if !progressed {
            break;
        }
    }
    Ok(())
}

fn defer_in_inbox(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<bool, ReduceError> {
    if let Some(existing) = state
        .inbox
        .iter()
        .find(|item| item.input.event_key == input.event_key)
    {
        if existing.input.payload_hash == input.payload_hash {
            return Ok(false);
        }
        state.reconciliation_required = true;
        state.spend_suppressed = true;
        state.incidents.push(build_incident(
            state,
            "INBOX_PAYLOAD_CONFLICT",
            &input.evidence_id,
            &input.observed_at,
        ));
        return Ok(false);
    }
    state.inbox.push(DeferredFact {
        rank: causal_rank(&input.kind),
        input: input.clone(),
    });
    Ok(true)
}

enum StepResult {
    Applied {
        transitions: Vec<Transition>,
        postings: Vec<PostingProposal>,
        incidents: Vec<Incident>,
    },
    Duplicate,
    Defer,
    Conflict {
        code: &'static str,
    },
    ConflictWithLedger {
        code: &'static str,
        postings: Vec<PostingProposal>,
    },
}

fn try_apply_one(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    if state.reconciliation_required {
        if let FactKind::ReceiptReconciled { actual, fee } = &input.kind {
            return apply_receipt_reconciled(state, input, *actual, *fee);
        }
        if let FactKind::Rail(RailFact::Dispute(inc)) = &input.kind {
            if state
                .incidents
                .iter()
                .any(|x| x.evidence_id == inc.evidence_id)
            {
                return Ok(StepResult::Duplicate);
            }
            return Ok(StepResult::Applied {
                transitions: Vec::new(),
                postings: Vec::new(),
                incidents: vec![inc.clone()],
            });
        }
        return Ok(StepResult::Defer);
    }

    match &input.kind {
        FactKind::OpeningBalance { amount } => {
            if *amount == 0 {
                return Err(ReduceError::Ledger(LedgerError::ZeroAmount));
            }
            let posting = make_posting(
                state,
                &state.spec.source_asset,
                orbitra_rail_common::Bucket::Free,
                orbitra_rail_common::Bucket::Opening,
                *amount,
                "opening",
                input,
            );
            Ok(StepResult::Applied {
                transitions: Vec::new(),
                postings: vec![posting],
                incidents: Vec::new(),
            })
        }
        FactKind::ProposalDraft => apply_proposal_draft(state, input),
        FactKind::ProposalDenied => apply_proposal_denied(state, input),
        FactKind::ProposalAwaitingApproval => apply_proposal_awaiting(state, input),
        FactKind::ProposalAuthorized => apply_proposal_authorized(state, input),
        FactKind::ProposalCancelled => apply_proposal_cancelled(state, input),
        FactKind::ProposalExpired => apply_proposal_expired(state, input),
        FactKind::ReservationHeld => apply_reservation_held(state, input),
        FactKind::ReservationReleased => apply_reservation_released(state, input),
        FactKind::SourcePrepared => apply_source_prepared(state, input),
        FactKind::SourceBroadcastLeased => apply_source_unknown(state, input),
        FactKind::SourceLapsed => apply_source_lapsed(state, input),
        FactKind::DeliveryDelayed => apply_delivery_delayed(state, input),
        FactKind::ReceiptReconciled { actual, fee } => {
            apply_receipt_reconciled(state, input, *actual, *fee)
        }
        FactKind::ActionPending => apply_action_pending(state, input),
        FactKind::ActionFailed {
            attempt,
            code,
            native_fee,
        } => apply_action_failed(state, input, *attempt, *code, native_fee.as_ref()),
        FactKind::RetryRequested { attempt } => apply_retry_requested(state, input, *attempt),
        FactKind::RetryTxReverted {
            attempt,
            native_fee,
        } => apply_retry_reverted(state, input, *attempt, native_fee.as_ref()),
        FactKind::ActionCompleted {
            attempt,
            net,
            native_fee,
        } => apply_action_completed(state, input, *attempt, *net, native_fee.as_ref()),
        FactKind::RecoveryFunded { net, funded_at } => {
            apply_recovery_funded(state, input, *net, funded_at)
        }
        FactKind::RecoveryTimeout => apply_recovery_timeout(state, input),
        FactKind::RecoveryReclaimed {
            beneficiary,
            net,
            native_fee,
        } => apply_recovery_reclaimed(state, input, beneficiary, *net, native_fee.as_ref()),
        FactKind::Rail(rail_fact) => apply_rail_fact(state, input, rail_fact),
    }
}

fn apply_proposal_draft(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    match state.proposal {
        ProposalState::None => {
            state.proposal = ProposalState::Draft;
            let tr = next_transition(
                state,
                Machine::Proposal,
                "NONE",
                "DRAFT",
                "MEMBER",
                "orbitra.proposal.draft.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        ProposalState::Draft => Ok(StepResult::Duplicate),
        _ => Ok(StepResult::Conflict {
            code: "PROPOSAL_STATE_CONFLICT",
        }),
    }
}

fn apply_proposal_denied(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    match state.proposal {
        ProposalState::None => Ok(StepResult::Defer),
        ProposalState::Draft => {
            state.proposal = ProposalState::Denied;
            let tr = next_transition(
                state,
                Machine::Proposal,
                "DRAFT",
                "DENIED",
                "ENGINE",
                "orbitra.proposal.denied.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        ProposalState::Denied => Ok(StepResult::Duplicate),
        _ => Ok(StepResult::Conflict {
            code: "PROPOSAL_DENIAL_CONFLICT",
        }),
    }
}

fn apply_proposal_awaiting(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    match state.proposal {
        ProposalState::None => Ok(StepResult::Defer),
        ProposalState::Draft => {
            state.proposal = ProposalState::AwaitingApproval;
            let tr = next_transition(
                state,
                Machine::Proposal,
                "DRAFT",
                "AWAITING_APPROVAL",
                "ENGINE",
                "orbitra.proposal.awaiting_approval.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        ProposalState::AwaitingApproval => Ok(StepResult::Duplicate),
        _ => Ok(StepResult::Conflict {
            code: "PROPOSAL_EVALUATION_CONFLICT",
        }),
    }
}

fn apply_proposal_authorized(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    match state.proposal {
        ProposalState::None | ProposalState::Draft => Ok(StepResult::Defer),
        ProposalState::AwaitingApproval => {
            state.proposal = ProposalState::Authorized;
            let tr = next_transition(
                state,
                Machine::Proposal,
                "AWAITING_APPROVAL",
                "AUTHORIZED",
                "ADMIN",
                "orbitra.proposal.authorized.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        ProposalState::Authorized => Ok(StepResult::Duplicate),
        _ => Ok(StepResult::Conflict {
            code: "PROPOSAL_AUTH_CONFLICT",
        }),
    }
}

/// A prepared transaction may still be signed and sent. Only the on-chain release of its
/// hold (void/expiry in the contract) proves it cannot execute.
fn may_still_execute(state: &IntentAggregateState) -> bool {
    if state.proposal == ProposalState::Dispatched {
        return true;
    }
    match state.source {
        Some(AttemptState::Prepared) => state.reservation != Some(ReservationState::Released),
        Some(
            AttemptState::SubmissionUnknown | AttemptState::Submitted | AttemptState::Finalized,
        ) => true,
        _ => false,
    }
}

fn apply_proposal_cancelled(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    // Prepared waits for the on-chain release, then the deferred cancel applies.
    if state.source == Some(AttemptState::Prepared) && may_still_execute(state) {
        return Ok(StepResult::Defer);
    }
    if may_still_execute(state) {
        return Ok(StepResult::Conflict {
            code: "CANCEL_AFTER_DISPATCH",
        });
    }
    match state.proposal {
        ProposalState::Draft | ProposalState::AwaitingApproval | ProposalState::Authorized => {
            let prior = proposal_label(state.proposal);
            state.proposal = ProposalState::Cancelled;
            let mut transitions = vec![next_transition(
                state,
                Machine::Proposal,
                prior,
                "CANCELLED",
                "HUMAN",
                "orbitra.proposal.cancelled.v1",
                input,
            )];
            let mut postings = Vec::new();
            if state.reservation == Some(ReservationState::Held) {
                state.reservation = Some(ReservationState::Released);
                transitions.push(next_transition(
                    state,
                    Machine::Reservation,
                    "HELD",
                    "RELEASED",
                    "CONTRACT",
                    "orbitra.reservation.released.v1",
                    input,
                ));
                postings.push(make_posting(
                    state,
                    &state.spec.source_asset,
                    orbitra_rail_common::Bucket::Free,
                    orbitra_rail_common::Bucket::Held,
                    state.spec.gross,
                    "reserve_release",
                    input,
                ));
            }
            Ok(StepResult::Applied {
                transitions,
                postings,
                incidents: Vec::new(),
            })
        }
        // A deferred cancel and expiry can both replay: the first one closes it.
        ProposalState::Cancelled | ProposalState::Expired => Ok(StepResult::Duplicate),
        ProposalState::None => Ok(StepResult::Defer),
        _ => Ok(StepResult::Conflict {
            code: "PROPOSAL_CANCEL_CONFLICT",
        }),
    }
}

fn apply_source_lapsed(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    let conflict = Ok(StepResult::Conflict {
        code: "SOURCE_LAPSE_CONFLICT",
    });
    // A contract hold is released by the contract alone.
    if !state.spec.assisted_funding || state.reservation.is_some() {
        return conflict;
    }
    match state.source {
        Some(AttemptState::Prepared) => {
            state.source = None;
            apply_proposal_expired(state, input)
        }
        None if state.proposal == ProposalState::Expired => Ok(StepResult::Duplicate),
        None => Ok(StepResult::Defer),
        _ => conflict,
    }
}

fn apply_proposal_expired(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    // Unknown takes precedence over wall-clock expiry.
    if may_still_execute(state) {
        return Ok(StepResult::Defer);
    }
    match state.proposal {
        ProposalState::Draft | ProposalState::AwaitingApproval | ProposalState::Authorized => {
            let prior = proposal_label(state.proposal);
            state.proposal = ProposalState::Expired;
            let mut transitions = vec![next_transition(
                state,
                Machine::Proposal,
                prior,
                "EXPIRED",
                "CLOCK",
                "orbitra.proposal.expired.v1",
                input,
            )];
            let mut postings = Vec::new();
            if state.reservation == Some(ReservationState::Held) {
                state.reservation = Some(ReservationState::Released);
                transitions.push(next_transition(
                    state,
                    Machine::Reservation,
                    "HELD",
                    "RELEASED",
                    "CONTRACT",
                    "orbitra.reservation.released.v1",
                    input,
                ));
                postings.push(make_posting(
                    state,
                    &state.spec.source_asset,
                    orbitra_rail_common::Bucket::Free,
                    orbitra_rail_common::Bucket::Held,
                    state.spec.gross,
                    "reserve_release",
                    input,
                ));
            }
            Ok(StepResult::Applied {
                transitions,
                postings,
                incidents: Vec::new(),
            })
        }
        // A deferred cancel and expiry can both replay: the first one closes it.
        ProposalState::Cancelled | ProposalState::Expired => Ok(StepResult::Duplicate),
        ProposalState::None => Ok(StepResult::Defer),
        _ => Ok(StepResult::Conflict {
            code: "PROPOSAL_EXPIRE_CONFLICT",
        }),
    }
}

fn apply_reservation_held(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    if state.spec.assisted_funding {
        return Ok(StepResult::Conflict {
            code: "RESERVATION_ON_ASSISTED_FUNDING",
        });
    }
    match (state.proposal, state.reservation.clone()) {
        (ProposalState::None | ProposalState::Draft | ProposalState::AwaitingApproval, _) => {
            Ok(StepResult::Defer)
        }
        (ProposalState::Authorized, None) => {
            state.reservation = Some(ReservationState::Held);
            let tr = next_transition(
                state,
                Machine::Reservation,
                "NONE",
                "HELD",
                "CONTRACT",
                "orbitra.reservation.held.v1",
                input,
            );
            let posting = make_posting(
                state,
                &state.spec.source_asset,
                orbitra_rail_common::Bucket::Held,
                orbitra_rail_common::Bucket::Free,
                state.spec.gross,
                "reserve_hold",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: vec![posting],
                incidents: Vec::new(),
            })
        }
        (_, Some(ReservationState::Held)) => Ok(StepResult::Duplicate),
        _ => Ok(StepResult::Conflict {
            code: "RESERVATION_CONFLICT",
        }),
    }
}

fn apply_reservation_released(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    match state.reservation {
        None => Ok(StepResult::Defer),
        Some(ReservationState::Held) => {
            if state.source == Some(AttemptState::Finalized)
                || state.proposal == ProposalState::Dispatched
            {
                return Ok(StepResult::Conflict {
                    code: "RELEASE_AFTER_FINALIZED",
                });
            }
            if state.source == Some(AttemptState::SubmissionUnknown)
                || state.source == Some(AttemptState::Submitted)
            {
                return Ok(StepResult::Defer);
            }
            state.reservation = Some(ReservationState::Released);
            let tr = next_transition(
                state,
                Machine::Reservation,
                "HELD",
                "RELEASED",
                "CONTRACT",
                "orbitra.reservation.released.v1",
                input,
            );
            let posting = make_posting(
                state,
                &state.spec.source_asset,
                orbitra_rail_common::Bucket::Free,
                orbitra_rail_common::Bucket::Held,
                state.spec.gross,
                "reserve_release",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: vec![posting],
                incidents: Vec::new(),
            })
        }
        Some(ReservationState::Released) => Ok(StepResult::Duplicate),
        Some(ReservationState::Used) => Ok(StepResult::Conflict {
            code: "RELEASE_AFTER_USE",
        }),
    }
}

fn apply_source_prepared(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    if state.proposal == ProposalState::None
        || state.proposal == ProposalState::Draft
        || state.proposal == ProposalState::AwaitingApproval
    {
        return Ok(StepResult::Defer);
    }
    if state.proposal != ProposalState::Authorized {
        return Ok(StepResult::Conflict {
            code: "PREPARE_INVALID_PROPOSAL_STATE",
        });
    }
    if !state.spec.assisted_funding && state.reservation != Some(ReservationState::Held) {
        return match state.reservation {
            None => Ok(StepResult::Defer),
            _ => Ok(StepResult::Conflict {
                code: "PREPARE_WITHOUT_HOLD",
            }),
        };
    }

    match state.source {
        None => {
            state.source = Some(AttemptState::Prepared);
            let tr = next_transition(
                state,
                Machine::Source,
                "NONE",
                "PREPARED",
                "OPERATOR",
                "orbitra.source.prepared.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        Some(AttemptState::Prepared) => Ok(StepResult::Duplicate),
        _ => Ok(StepResult::Conflict {
            code: "SOURCE_PREPARE_CONFLICT",
        }),
    }
}

fn apply_source_unknown(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    match state.source {
        None => Ok(StepResult::Defer),
        Some(AttemptState::Prepared) => {
            state.source = Some(AttemptState::SubmissionUnknown);
            let tr = next_transition(
                state,
                Machine::Source,
                "PREPARED",
                "SUBMISSION_UNKNOWN",
                "OPERATOR",
                "orbitra.source.submission_unknown.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        Some(AttemptState::SubmissionUnknown) => Ok(StepResult::Duplicate),
        _ => Ok(StepResult::Conflict {
            code: "SOURCE_UNKNOWN_CONFLICT",
        }),
    }
}

fn apply_delivery_delayed(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    match state.delivery {
        DeliveryState::None => Ok(StepResult::Defer),
        DeliveryState::Pending => {
            let finalized_at = match state.source_finalized_at {
                Some(ts) => ts,
                None => return Ok(StepResult::Defer),
            };
            let observed_ts = parse_rfc3339_unix_secs(&input.effective_at)?;
            if observed_ts < finalized_at.saturating_add(DELIVERY_DELAY_SECONDS) {
                return Ok(StepResult::Defer);
            }
            state.delivery = DeliveryState::Delayed;
            let tr = next_transition(
                state,
                Machine::Delivery,
                "PENDING",
                "DELAYED",
                "CLOCK",
                "orbitra.delivery.delayed.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        DeliveryState::Delayed | DeliveryState::Delivered => Ok(StepResult::Duplicate),
    }
}

fn apply_rail_fact(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    rail_fact: &RailFact,
) -> Result<StepResult, ReduceError> {
    match rail_fact {
        RailFact::Source(tx) => apply_rail_source(state, input, tx),
        RailFact::Message(msg, meta) => apply_rail_message(state, input, msg, meta),
        RailFact::Credit(receipt) => apply_rail_credit(state, input, receipt),
        RailFact::Dispute(incident) => {
            if incident.org_id != state.spec.org_id
                || incident.treasury_id != state.spec.treasury_id
            {
                return Err(ReduceError::TenantMismatch);
            }
            if state
                .incidents
                .iter()
                .any(|x| x.evidence_id == incident.evidence_id && x.code == incident.code)
            {
                return Ok(StepResult::Duplicate);
            }
            state.reconciliation_required = true;
            state.spend_suppressed = true;
            let mut transitions = Vec::new();
            if matches!(state.receipt, ReceiptState::None | ReceiptState::Received)
                && (state.delivery == DeliveryState::Delivered
                    || state.receipt == ReceiptState::Received)
            {
                let prior = if state.receipt == ReceiptState::None {
                    "NONE"
                } else {
                    "RECEIVED"
                };
                state.receipt = ReceiptState::Disputed;
                transitions.push(next_transition(
                    state,
                    Machine::Receipt,
                    prior,
                    "DISPUTED",
                    "INDEXER",
                    "orbitra.receipt.disputed.v1",
                    input,
                ));
            }
            Ok(StepResult::Applied {
                transitions,
                postings: Vec::new(),
                incidents: vec![incident.clone()],
            })
        }
    }
}

fn apply_rail_source(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    tx: &ChainTransaction,
) -> Result<StepResult, ReduceError> {
    if tx.org_id != state.spec.org_id {
        return Err(ReduceError::TenantMismatch);
    }
    let tx_fee = parse_canonical_amount(&tx.fee)?;

    match tx.result {
        Outcome::Unknown => apply_source_unknown(state, input),
        Outcome::Pending => match state.source {
            None | Some(AttemptState::Prepared) => Ok(StepResult::Defer),
            Some(AttemptState::SubmissionUnknown) => {
                state.source = Some(AttemptState::Submitted);
                state.source_tx_hash = Some(tx.tx_hash.clone());
                let tr = next_transition(
                    state,
                    Machine::Source,
                    "SUBMISSION_UNKNOWN",
                    "SUBMITTED",
                    "INDEXER",
                    "orbitra.source.submitted.v1",
                    input,
                );
                Ok(StepResult::Applied {
                    transitions: vec![tr],
                    postings: Vec::new(),
                    incidents: Vec::new(),
                })
            }
            Some(AttemptState::Submitted) => {
                if state.source_tx_hash.as_ref() == Some(&tx.tx_hash) {
                    Ok(StepResult::Duplicate)
                } else {
                    Ok(StepResult::Conflict {
                        code: "DUPLICATE_SUBMITTED_TX",
                    })
                }
            }
            Some(AttemptState::Finalized) => {
                if state.source_tx_hash.as_ref() == Some(&tx.tx_hash) {
                    Ok(StepResult::Duplicate)
                } else {
                    Ok(StepResult::Conflict {
                        code: "SOURCE_TX_CONFLICT",
                    })
                }
            }
            Some(AttemptState::FailedSource) => Ok(StepResult::Conflict {
                code: "SOURCE_FINALITY_CONFLICT",
            }),
        },
        Outcome::Failed => match state.source {
            None | Some(AttemptState::Prepared) => Ok(StepResult::Defer),
            Some(AttemptState::SubmissionUnknown) | Some(AttemptState::Submitted) => {
                let prior = if state.source == Some(AttemptState::Submitted) {
                    "SUBMITTED"
                } else {
                    "SUBMISSION_UNKNOWN"
                };
                state.source = Some(AttemptState::FailedSource);
                state.source_tx_hash = Some(tx.tx_hash.clone());
                let tr = next_transition(
                    state,
                    Machine::Source,
                    prior,
                    "FAILED_SOURCE",
                    "INDEXER",
                    "orbitra.source.failed_source.v1",
                    input,
                );
                let mut postings = Vec::new();
                if tx_fee > 0 {
                    postings.push(make_posting(
                        state,
                        &tx.fee_asset,
                        orbitra_rail_common::Bucket::Fees,
                        orbitra_rail_common::Bucket::Free,
                        tx_fee,
                        "source_native_fee",
                        input,
                    ));
                }
                Ok(StepResult::Applied {
                    transitions: vec![tr],
                    postings,
                    incidents: Vec::new(),
                })
            }
            Some(AttemptState::FailedSource) => {
                if state.source_tx_hash.as_ref() == Some(&tx.tx_hash) {
                    Ok(StepResult::Duplicate)
                } else {
                    Ok(StepResult::Conflict {
                        code: "SOURCE_TX_CONFLICT",
                    })
                }
            }
            Some(AttemptState::Finalized) => Ok(StepResult::Conflict {
                code: "SOURCE_FINALITY_CONFLICT",
            }),
        },
        Outcome::Confirmed => {
            if matches!(
                state.proposal,
                ProposalState::Denied | ProposalState::Cancelled | ProposalState::Expired
            ) || state.reservation == Some(ReservationState::Released)
            {
                return Ok(StepResult::Conflict {
                    code: "UNAUTHORIZED_SOURCE_DEBIT",
                });
            }
            if state.proposal != ProposalState::Authorized
                && state.proposal != ProposalState::Dispatched
            {
                return Ok(StepResult::Defer);
            }
            if !state.spec.assisted_funding
                && state.reservation != Some(ReservationState::Held)
                && state.reservation != Some(ReservationState::Used)
            {
                return match state.reservation {
                    None => Ok(StepResult::Defer),
                    Some(ReservationState::Released) => Ok(StepResult::Conflict {
                        code: "DEBIT_AFTER_RELEASE",
                    }),
                    _ => Ok(StepResult::Conflict {
                        code: "DEBIT_RESERVATION_CONFLICT",
                    }),
                };
            }

            match state.source {
                None => Ok(StepResult::Defer),
                Some(AttemptState::Prepared)
                | Some(AttemptState::SubmissionUnknown)
                | Some(AttemptState::Submitted) => {
                    let prior_source = match state.source {
                        Some(AttemptState::Prepared) => "PREPARED",
                        Some(AttemptState::SubmissionUnknown) => "SUBMISSION_UNKNOWN",
                        Some(AttemptState::Submitted) => "SUBMITTED",
                        _ => unreachable!(),
                    };
                    let finalized_secs = parse_rfc3339_unix_secs(&tx.observed_at)?;
                    state.proposal = ProposalState::Dispatched;
                    state.source = Some(AttemptState::Finalized);
                    state.source_tx_hash = Some(tx.tx_hash.clone());
                    state.source_finalized_at = Some(finalized_secs);
                    state.delivery = DeliveryState::Pending;

                    let mut transitions = Vec::new();
                    let mut postings = Vec::new();

                    // Coupled transitions in exact transaction: proposal DISPATCHED, reservation USED, source FINALIZED, delivery PENDING.
                    transitions.push(next_transition(
                        state,
                        Machine::Proposal,
                        "AUTHORIZED",
                        "DISPATCHED",
                        "CHAIN",
                        "orbitra.proposal.dispatched.v1",
                        input,
                    ));

                    let origin_bucket = if state.reservation == Some(ReservationState::Held) {
                        state.reservation = Some(ReservationState::Used);
                        transitions.push(next_transition(
                            state,
                            Machine::Reservation,
                            "HELD",
                            "USED",
                            "CONTRACT",
                            "orbitra.reservation.used.v1",
                            input,
                        ));
                        orbitra_rail_common::Bucket::Held
                    } else {
                        orbitra_rail_common::Bucket::Free
                    };

                    transitions.push(next_transition(
                        state,
                        Machine::Source,
                        prior_source,
                        "FINALIZED",
                        "INDEXER",
                        "orbitra.source.finalized.v1",
                        input,
                    ));
                    transitions.push(next_transition(
                        state,
                        Machine::Delivery,
                        "NONE",
                        "PENDING",
                        "INDEXER",
                        "orbitra.delivery.pending.v1",
                        input,
                    ));

                    postings.push(make_posting(
                        state,
                        &state.spec.source_asset,
                        orbitra_rail_common::Bucket::Transit,
                        origin_bucket,
                        state.spec.gross,
                        "source_transit",
                        input,
                    ));
                    if tx_fee > 0 {
                        postings.push(make_posting(
                            state,
                            &tx.fee_asset,
                            orbitra_rail_common::Bucket::Fees,
                            orbitra_rail_common::Bucket::Free,
                            tx_fee,
                            "source_native_fee",
                            input,
                        ));
                    }

                    Ok(StepResult::Applied {
                        transitions,
                        postings,
                        incidents: Vec::new(),
                    })
                }
                Some(AttemptState::Finalized) => {
                    if state.source_tx_hash.as_ref() == Some(&tx.tx_hash) {
                        Ok(StepResult::Duplicate)
                    } else {
                        Ok(StepResult::Conflict {
                            code: "SOURCE_DOUBLE_FINALIZED",
                        })
                    }
                }
                Some(AttemptState::FailedSource) => Ok(StepResult::Conflict {
                    code: "SOURCE_FINALITY_CONFLICT",
                }),
            }
        }
    }
}

fn apply_rail_message(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    msg: &ProviderMessage,
    meta: &Metadata,
) -> Result<StepResult, ReduceError> {
    if msg.org_id != state.spec.org_id {
        return Err(ReduceError::TenantMismatch);
    }
    if msg.intent_id != state.spec.intent_id {
        return Err(ReduceError::SubjectMismatch);
    }
    if msg.route != state.spec.route || !metadata_matches_route(&state.spec.route, meta) {
        return Ok(StepResult::Conflict {
            code: "ROUTE_METADATA_MISMATCH",
        });
    }
    if matches!(
        state.proposal,
        ProposalState::Denied | ProposalState::Cancelled | ProposalState::Expired
    ) || state.source == Some(AttemptState::FailedSource)
    {
        return Ok(StepResult::Conflict {
            code: "MESSAGE_FOR_NON_DISPATCHED_INTENT",
        });
    }

    if let (Some(prev_key), Some(prev_hash)) = (&state.message_key, &state.message_payload_hash) {
        if prev_key != &msg.message_key || prev_hash != &msg.payload_hash {
            return Ok(StepResult::Conflict {
                code: "PROVIDER_MESSAGE_CONFLICT",
            });
        }
    }

    match msg.outcome {
        Outcome::Pending => match state.delivery {
            DeliveryState::None => Ok(StepResult::Defer),
            DeliveryState::Pending | DeliveryState::Delayed | DeliveryState::Delivered => {
                state.message_key = Some(msg.message_key.clone());
                state.message_payload_hash = Some(msg.payload_hash.clone());
                Ok(StepResult::Duplicate)
            }
        },
        Outcome::Confirmed => match state.delivery {
            DeliveryState::None => Ok(StepResult::Defer),
            DeliveryState::Pending | DeliveryState::Delayed => {
                let prior = if state.delivery == DeliveryState::Pending {
                    "PENDING"
                } else {
                    "DELAYED"
                };
                state.delivery = DeliveryState::Delivered;
                state.message_key = Some(msg.message_key.clone());
                state.message_payload_hash = Some(msg.payload_hash.clone());
                let tr = next_transition(
                    state,
                    Machine::Delivery,
                    prior,
                    "DELIVERED",
                    "INDEXER",
                    "orbitra.delivery.delivered.v1",
                    input,
                );
                Ok(StepResult::Applied {
                    transitions: vec![tr],
                    postings: Vec::new(),
                    incidents: Vec::new(),
                })
            }
            DeliveryState::Delivered => Ok(StepResult::Duplicate),
        },
        Outcome::Failed | Outcome::Unknown => {
            if state.delivery == DeliveryState::Delivered {
                Ok(StepResult::Conflict {
                    code: "DELIVERY_OUTCOME_CONFLICT",
                })
            } else {
                Ok(StepResult::Conflict {
                    code: "PROVIDER_DELIVERY_FAILURE",
                })
            }
        }
    }
}

fn apply_rail_credit(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    receipt: &Receipt,
) -> Result<StepResult, ReduceError> {
    if receipt.org_id != state.spec.org_id {
        return Err(ReduceError::TenantMismatch);
    }
    if receipt.intent_id != state.spec.intent_id {
        return Err(ReduceError::SubjectMismatch);
    }
    if matches!(
        state.proposal,
        ProposalState::Denied | ProposalState::Cancelled | ProposalState::Expired
    ) || state.source == Some(AttemptState::FailedSource)
    {
        return Ok(StepResult::Conflict {
            code: "CREDIT_FOR_NON_DISPATCHED_INTENT",
        });
    }

    if state.delivery != DeliveryState::Delivered || state.source != Some(AttemptState::Finalized) {
        return Ok(StepResult::Defer);
    }

    let actual = parse_positive_amount(&receipt.actual)?;
    let fee = parse_canonical_amount(&receipt.fee)?;

    if state.receipt == ReceiptState::Received {
        if state.receipt_actual == Some(actual)
            && state.receipt_fee == Some(fee)
            && receipt.asset == state.spec.destination_asset
            && receipt.beneficiary == state.spec.beneficiary
        {
            return Ok(StepResult::Duplicate);
        }
        return Ok(StepResult::Conflict {
            code: "CONTRADICTORY_RECEIPT",
        });
    }

    let expected_dest_gross = scale_amount_exact(
        state.spec.gross,
        state.spec.source_decimals,
        state.spec.destination_decimals,
    )?;
    let observed_dest_total = actual
        .checked_add(fee)
        .ok_or(LedgerError::ArithmeticOverflow)?;
    let fee_in_src = scale_amount_exact(
        fee,
        state.spec.destination_decimals,
        state.spec.source_decimals,
    )?;
    let actual_in_src = scale_amount_exact(
        actual,
        state.spec.destination_decimals,
        state.spec.source_decimals,
    )?;

    let valid_asset = receipt.asset == state.spec.destination_asset;
    let valid_beneficiary = receipt.beneficiary == state.spec.beneficiary;
    let valid_amount = observed_dest_total == expected_dest_gross && actual >= state.spec.minimum;
    let valid_fee = fee_in_src <= state.spec.fee_cap;

    if !valid_asset || !valid_beneficiary || !valid_amount || !valid_fee {
        let mut postings = Vec::new();
        if valid_asset && observed_dest_total <= expected_dest_gross {
            if fee_in_src > 0 {
                postings.push(make_posting(
                    state,
                    &state.spec.source_asset,
                    orbitra_rail_common::Bucket::Fees,
                    orbitra_rail_common::Bucket::Transit,
                    fee_in_src,
                    "dest_fee_disputed",
                    input,
                ));
            }
            if actual_in_src > 0 {
                postings.push(make_posting(
                    state,
                    &state.spec.source_asset,
                    orbitra_rail_common::Bucket::Bridge,
                    orbitra_rail_common::Bucket::Transit,
                    actual_in_src,
                    "dest_bridge_disputed",
                    input,
                ));
                let dest_target = match state.spec.action_kind {
                    Action::ReferenceDeposit => orbitra_rail_common::Bucket::Claim,
                    Action::Transfer => orbitra_rail_common::Bucket::Beneficiary,
                };
                postings.push(make_posting(
                    state,
                    &state.spec.destination_asset,
                    dest_target,
                    orbitra_rail_common::Bucket::Bridge,
                    actual,
                    "dest_credit_disputed",
                    input,
                ));
            }
            let accounted = fee_in_src.saturating_add(actual_in_src);
            if state.spec.gross > accounted {
                postings.push(make_posting(
                    state,
                    &state.spec.source_asset,
                    orbitra_rail_common::Bucket::Discrepancy,
                    orbitra_rail_common::Bucket::Transit,
                    state.spec.gross - accounted,
                    "dest_shortfall",
                    input,
                ));
            }
            state.posted_receipt_actual = actual;
        }
        state.receipt_actual = Some(actual);
        state.receipt_event_ref = Some(receipt.tx_id.clone());
        state.receipt_fee = Some(fee);
        return Ok(StepResult::ConflictWithLedger {
            code: "RECEIPT_MISMATCH",
            postings,
        });
    }

    state.receipt = ReceiptState::Received;
    state.receipt_actual = Some(actual);
    state.receipt_event_ref = Some(receipt.tx_id.clone());
    state.receipt_fee = Some(fee);
    state.posted_receipt_actual = actual;

    let mut transitions = vec![next_transition(
        state,
        Machine::Receipt,
        "NONE",
        "RECEIVED",
        "INDEXER",
        "orbitra.receipt.received.v1",
        input,
    )];
    let mut postings = Vec::new();

    if fee_in_src > 0 {
        postings.push(make_posting(
            state,
            &state.spec.source_asset,
            orbitra_rail_common::Bucket::Fees,
            orbitra_rail_common::Bucket::Transit,
            fee_in_src,
            "dest_fee",
            input,
        ));
    }
    postings.push(make_posting(
        state,
        &state.spec.source_asset,
        orbitra_rail_common::Bucket::Bridge,
        orbitra_rail_common::Bucket::Transit,
        actual_in_src,
        "source_bridge",
        input,
    ));

    match state.spec.action_kind {
        Action::ReferenceDeposit => {
            let funded_secs = parse_rfc3339_unix_secs(&receipt.observed_at)?;
            state.recovery = Some(ClaimState::Funded);
            state.funded_at = Some(funded_secs);
            state.action = ActionState::ActionPending;
            transitions.push(next_transition(
                state,
                Machine::Recovery,
                "NONE",
                "FUNDED",
                "VAULT",
                "orbitra.recovery.funded.v1",
                input,
            ));
            transitions.push(next_transition(
                state,
                Machine::Action,
                "NONE",
                "ACTION_PENDING",
                "INDEXER",
                "orbitra.action.action_pending.v1",
                input,
            ));
            postings.push(make_posting(
                state,
                &state.spec.destination_asset,
                orbitra_rail_common::Bucket::Claim,
                orbitra_rail_common::Bucket::Bridge,
                actual,
                "dest_claim",
                input,
            ));
        }
        Action::Transfer => {
            let dest_bucket = if state.spec.assisted_funding {
                orbitra_rail_common::Bucket::Free
            } else {
                orbitra_rail_common::Bucket::Beneficiary
            };
            if state.spec.assisted_funding {
                // The ledger rejects Bridge->Free from an unfunded Bridge; the confirmed receipt is the
                // external-funding evidence, so book it as Opening capital entering this asset first.
                postings.push(make_posting(
                    state,
                    &state.spec.destination_asset,
                    orbitra_rail_common::Bucket::Bridge,
                    orbitra_rail_common::Bucket::Opening,
                    actual,
                    "dest_bridge_funding",
                    input,
                ));
            }
            postings.push(make_posting(
                state,
                &state.spec.destination_asset,
                dest_bucket,
                orbitra_rail_common::Bucket::Bridge,
                actual,
                "dest_transfer",
                input,
            ));
        }
    }

    Ok(StepResult::Applied {
        transitions,
        postings,
        incidents: Vec::new(),
    })
}

fn apply_receipt_reconciled(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    actual: u128,
    fee: u128,
) -> Result<StepResult, ReduceError> {
    if state.receipt != ReceiptState::Disputed {
        return Ok(StepResult::Defer);
    }
    let expected_dest_gross = scale_amount_exact(
        state.spec.gross,
        state.spec.source_decimals,
        state.spec.destination_decimals,
    )?;
    if actual == 0 || actual.saturating_add(fee) != expected_dest_gross {
        return Ok(StepResult::Conflict {
            code: "RECONCILIATION_ADJUSTMENT_INVALID",
        });
    }

    let prev_actual = state.posted_receipt_actual;
    let mut postings = Vec::new();
    if actual > prev_actual {
        let diff_dest = actual - prev_actual;
        let diff_src = scale_amount_exact(
            diff_dest,
            state.spec.destination_decimals,
            state.spec.source_decimals,
        )?;
        if diff_src > 0 {
            if prev_actual > 0 {
                postings.push(make_posting(
                    state,
                    &state.spec.source_asset,
                    orbitra_rail_common::Bucket::Bridge,
                    orbitra_rail_common::Bucket::Discrepancy,
                    diff_src,
                    "reconcile_source_bridge",
                    input,
                ));
            } else {
                let fee_in_src = scale_amount_exact(
                    fee,
                    state.spec.destination_decimals,
                    state.spec.source_decimals,
                )?;
                if fee_in_src > 0 {
                    postings.push(make_posting(
                        state,
                        &state.spec.source_asset,
                        orbitra_rail_common::Bucket::Fees,
                        orbitra_rail_common::Bucket::Transit,
                        fee_in_src,
                        "reconcile_dest_fee",
                        input,
                    ));
                }
                postings.push(make_posting(
                    state,
                    &state.spec.source_asset,
                    orbitra_rail_common::Bucket::Bridge,
                    orbitra_rail_common::Bucket::Transit,
                    diff_src,
                    "reconcile_source_bridge",
                    input,
                ));
            }
        }
        let dest_bucket = match state.spec.action_kind {
            Action::ReferenceDeposit => orbitra_rail_common::Bucket::Claim,
            Action::Transfer => orbitra_rail_common::Bucket::Beneficiary,
        };
        postings.push(make_posting(
            state,
            &state.spec.destination_asset,
            dest_bucket,
            orbitra_rail_common::Bucket::Bridge,
            diff_dest,
            "reconcile_dest_credit",
            input,
        ));
    }

    state.receipt = ReceiptState::Received;
    state.receipt_actual = Some(actual);
    state.receipt_fee = Some(fee);
    state.posted_receipt_actual = actual;
    state.reconciliation_required = false;
    state.spend_suppressed = false;
    for inc in &mut state.incidents {
        inc.closed = true;
    }

    let tr = next_transition(
        state,
        Machine::Receipt,
        "DISPUTED",
        "RECEIVED",
        "REVIEW",
        "orbitra.receipt.received.v1",
        input,
    );
    let mut transitions = vec![tr];
    if state.spec.action_kind == Action::ReferenceDeposit {
        if state.recovery.is_none() {
            state.recovery = Some(ClaimState::Funded);
            state.funded_at = Some(parse_rfc3339_unix_secs(&input.effective_at)?);
            transitions.push(next_transition(
                state,
                Machine::Recovery,
                "NONE",
                "FUNDED",
                "VAULT",
                "orbitra.recovery.funded.v1",
                input,
            ));
        }
        if state.action == ActionState::None {
            state.action = ActionState::ActionPending;
            transitions.push(next_transition(
                state,
                Machine::Action,
                "NONE",
                "ACTION_PENDING",
                "INDEXER",
                "orbitra.action.action_pending.v1",
                input,
            ));
        }
    }
    Ok(StepResult::Applied {
        transitions,
        postings,
        incidents: Vec::new(),
    })
}

fn apply_recovery_funded(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    net: u128,
    funded_at: &Time,
) -> Result<StepResult, ReduceError> {
    if state.spec.action_kind != Action::ReferenceDeposit {
        return Ok(StepResult::Conflict {
            code: "RECOVERY_ON_TRANSFER_ROUTE",
        });
    }
    if state.receipt != ReceiptState::Received {
        return Ok(StepResult::Defer);
    }
    match state.recovery {
        Some(ClaimState::Funded)
        | Some(ClaimState::Recoverable)
        | Some(ClaimState::Spent)
        | Some(ClaimState::Reclaimed) => Ok(StepResult::Duplicate),
        None => {
            if state.receipt_actual != Some(net) {
                return Ok(StepResult::Conflict {
                    code: "VAULT_FUND_AMOUNT_MISMATCH",
                });
            }
            let funded_secs = parse_rfc3339_unix_secs(funded_at)?;
            state.recovery = Some(ClaimState::Funded);
            state.funded_at = Some(funded_secs);
            let tr = next_transition(
                state,
                Machine::Recovery,
                "NONE",
                "FUNDED",
                "VAULT",
                "orbitra.recovery.funded.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
    }
}

fn apply_action_pending(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    if state.spec.action_kind != Action::ReferenceDeposit {
        return Ok(StepResult::Conflict {
            code: "ACTION_ON_TRANSFER_ROUTE",
        });
    }
    if state.receipt != ReceiptState::Received || state.recovery != Some(ClaimState::Funded) {
        return Ok(StepResult::Defer);
    }
    match state.action {
        ActionState::None => {
            state.action = ActionState::ActionPending;
            let tr = next_transition(
                state,
                Machine::Action,
                "NONE",
                "ACTION_PENDING",
                "INDEXER",
                "orbitra.action.action_pending.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        ActionState::ActionPending
        | ActionState::ActionFailed
        | ActionState::RetryPending
        | ActionState::Completed
        | ActionState::Abandoned => Ok(StepResult::Duplicate),
    }
}

fn apply_action_failed(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    attempt: u32,
    code: u16,
    native_fee: Option<&(AssetId, u128)>,
) -> Result<StepResult, ReduceError> {
    if state.spec.action_kind != Action::ReferenceDeposit {
        return Ok(StepResult::Conflict {
            code: "ACTION_ON_TRANSFER_ROUTE",
        });
    }
    if code != 15 {
        return Ok(StepResult::Conflict {
            code: "UNEXPECTED_ACTION_REJECTION_CODE",
        });
    }
    if attempt <= state.last_attempt {
        return Ok(StepResult::Duplicate);
    }
    if attempt != state.last_attempt + 1 {
        return Ok(StepResult::Defer);
    }
    match state.action {
        ActionState::None => Ok(StepResult::Defer),
        ActionState::ActionPending | ActionState::RetryPending => {
            let prior = if state.action == ActionState::ActionPending {
                "ACTION_PENDING"
            } else {
                "RETRY_PENDING"
            };
            state.action = ActionState::ActionFailed;
            state.last_attempt = attempt;
            state.retry_overlay_attempt = None;

            let mut transitions = vec![next_transition(
                state,
                Machine::Action,
                prior,
                "ACTION_FAILED",
                "BENEFICIARY",
                "orbitra.action.action_failed.v1",
                input,
            )];
            if state.recovery == Some(ClaimState::Funded) {
                state.recovery = Some(ClaimState::Recoverable);
                transitions.push(next_transition(
                    state,
                    Machine::Recovery,
                    "FUNDED",
                    "RECOVERABLE",
                    "VAULT",
                    "orbitra.recovery.recoverable.v1",
                    input,
                ));
            }
            let mut postings = Vec::new();
            if let Some((fee_asset, fee_amt)) = native_fee {
                if *fee_amt > 0 {
                    postings.push(make_posting(
                        state,
                        fee_asset,
                        orbitra_rail_common::Bucket::Fees,
                        orbitra_rail_common::Bucket::Free,
                        *fee_amt,
                        "dest_action_native_fee",
                        input,
                    ));
                }
            }
            Ok(StepResult::Applied {
                transitions,
                postings,
                incidents: Vec::new(),
            })
        }
        ActionState::ActionFailed => Ok(StepResult::Duplicate),
        ActionState::Completed | ActionState::Abandoned => Ok(StepResult::Conflict {
            code: "ACTION_TERMINAL_CONFLICT",
        }),
    }
}

fn apply_retry_requested(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    attempt: u32,
) -> Result<StepResult, ReduceError> {
    if state.spec.action_kind != Action::ReferenceDeposit {
        return Ok(StepResult::Conflict {
            code: "ACTION_ON_TRANSFER_ROUTE",
        });
    }
    if attempt <= state.last_attempt {
        return Ok(StepResult::Duplicate);
    }
    if attempt != state.last_attempt + 1 {
        return Ok(StepResult::Defer);
    }
    match state.action {
        ActionState::None | ActionState::ActionPending => Ok(StepResult::Defer),
        ActionState::ActionFailed => {
            if state.recovery != Some(ClaimState::Recoverable) {
                return Ok(StepResult::Conflict {
                    code: "RETRY_WITHOUT_OPEN_CLAIM",
                });
            }
            state.action = ActionState::RetryPending;
            state.retry_overlay_attempt = Some(attempt);
            let tr = next_transition(
                state,
                Machine::Action,
                "ACTION_FAILED",
                "RETRY_PENDING",
                "BENEFICIARY",
                "orbitra.action.retry_pending.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        ActionState::RetryPending => Ok(StepResult::Duplicate),
        ActionState::Completed | ActionState::Abandoned => Ok(StepResult::Conflict {
            code: "RETRY_AFTER_TERMINAL_CLAIM",
        }),
    }
}

fn apply_retry_reverted(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    attempt: u32,
    native_fee: Option<&(AssetId, u128)>,
) -> Result<StepResult, ReduceError> {
    // A reverted retry transaction leaves the underlying claim and last_attempt unchanged
    // and clears any pending retry overlay back to prior chain status.
    if attempt != state.last_attempt + 1 {
        return Ok(StepResult::Duplicate);
    }
    state.retry_overlay_attempt = None;
    if state.action == ActionState::RetryPending {
        // Expose prior chain status (ACTION_FAILED / RECOVERABLE) without consuming attempt.
        state.action = ActionState::ActionFailed;
    }
    let mut postings = Vec::new();
    if let Some((fee_asset, fee_amt)) = native_fee {
        if *fee_amt > 0 {
            postings.push(make_posting(
                state,
                fee_asset,
                orbitra_rail_common::Bucket::Fees,
                orbitra_rail_common::Bucket::Free,
                *fee_amt,
                "dest_retry_revert_native_fee",
                input,
            ));
        }
    }
    Ok(StepResult::Applied {
        transitions: Vec::new(),
        postings,
        incidents: Vec::new(),
    })
}

fn apply_action_completed(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    attempt: u32,
    net: u128,
    native_fee: Option<&(AssetId, u128)>,
) -> Result<StepResult, ReduceError> {
    if state.spec.action_kind != Action::ReferenceDeposit {
        return Ok(StepResult::Conflict {
            code: "ACTION_ON_TRANSFER_ROUTE",
        });
    }
    if state.recovery == Some(ClaimState::Reclaimed) || state.action == ActionState::Abandoned {
        return Ok(StepResult::Conflict {
            code: "CLAIM_ALREADY_RECLAIMED",
        });
    }
    if state.action == ActionState::Completed && state.recovery == Some(ClaimState::Spent) {
        if state.receipt_actual == Some(net) {
            return Ok(StepResult::Duplicate);
        }
        return Ok(StepResult::Conflict {
            code: "COMPLETION_AMOUNT_CONFLICT",
        });
    }
    if state.receipt != ReceiptState::Received
        || !matches!(
            state.recovery,
            Some(ClaimState::Funded) | Some(ClaimState::Recoverable)
        )
    {
        return Ok(StepResult::Defer);
    }
    if attempt != state.last_attempt + 1 {
        return Ok(StepResult::Defer);
    }
    if state.receipt_actual != Some(net) {
        return Ok(StepResult::Conflict {
            code: "DEPOSIT_NET_MISMATCH",
        });
    }

    let mut transitions = Vec::new();
    let action_prior = match state.action {
        ActionState::ActionPending => "ACTION_PENDING",
        ActionState::RetryPending => "RETRY_PENDING",
        ActionState::ActionFailed => {
            // Direct on-chain execute from RECOVERABLE state.
            transitions.push(next_transition(
                state,
                Machine::Action,
                "ACTION_FAILED",
                "RETRY_PENDING",
                "BENEFICIARY",
                "orbitra.action.retry_pending.v1",
                input,
            ));
            "RETRY_PENDING"
        }
        ActionState::None => return Ok(StepResult::Defer),
        ActionState::Completed | ActionState::Abandoned => unreachable!(),
    };

    let recovery_prior = match state.recovery {
        Some(ClaimState::Funded) => "FUNDED",
        Some(ClaimState::Recoverable) => "RECOVERABLE",
        _ => unreachable!(),
    };

    state.action = ActionState::Completed;
    state.recovery = Some(ClaimState::Spent);
    state.last_attempt = attempt;
    state.retry_overlay_attempt = None;

    transitions.push(next_transition(
        state,
        Machine::Action,
        action_prior,
        "COMPLETED",
        "BENEFICIARY",
        "orbitra.action.completed.v1",
        input,
    ));
    transitions.push(next_transition(
        state,
        Machine::Recovery,
        recovery_prior,
        "SPENT",
        "VAULT",
        "orbitra.recovery.spent.v1",
        input,
    ));

    let mut postings = vec![make_posting(
        state,
        &state.spec.destination_asset,
        orbitra_rail_common::Bucket::Deposit,
        orbitra_rail_common::Bucket::Claim,
        net,
        "claim_deposit",
        input,
    )];
    if let Some((fee_asset, fee_amt)) = native_fee {
        if *fee_amt > 0 {
            postings.push(make_posting(
                state,
                fee_asset,
                orbitra_rail_common::Bucket::Fees,
                orbitra_rail_common::Bucket::Free,
                *fee_amt,
                "dest_deposit_native_fee",
                input,
            ));
        }
    }

    Ok(StepResult::Applied {
        transitions,
        postings,
        incidents: Vec::new(),
    })
}

fn apply_recovery_timeout(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
) -> Result<StepResult, ReduceError> {
    if state.spec.action_kind != Action::ReferenceDeposit {
        return Ok(StepResult::Conflict {
            code: "RECOVERY_ON_TRANSFER_ROUTE",
        });
    }
    match state.recovery {
        None => Ok(StepResult::Defer),
        Some(ClaimState::Funded) => {
            let funded_at = match state.funded_at {
                Some(ts) => ts,
                None => return Ok(StepResult::Defer),
            };
            let effective_ts = parse_rfc3339_unix_secs(&input.effective_at)?;
            if !recovery::timelock_elapsed(funded_at, effective_ts) {
                return Ok(StepResult::Defer);
            }
            state.recovery = Some(ClaimState::Recoverable);
            let tr = next_transition(
                state,
                Machine::Recovery,
                "FUNDED",
                "RECOVERABLE",
                "VAULT",
                "orbitra.recovery.recoverable.v1",
                input,
            );
            Ok(StepResult::Applied {
                transitions: vec![tr],
                postings: Vec::new(),
                incidents: Vec::new(),
            })
        }
        Some(ClaimState::Recoverable) => Ok(StepResult::Duplicate),
        Some(ClaimState::Spent) | Some(ClaimState::Reclaimed) => Ok(StepResult::Duplicate),
    }
}

fn apply_recovery_reclaimed(
    state: &mut IntentAggregateState,
    input: &ReducerInput,
    beneficiary: &Address,
    net: u128,
    native_fee: Option<&(AssetId, u128)>,
) -> Result<StepResult, ReduceError> {
    if state.spec.action_kind != Action::ReferenceDeposit {
        return Ok(StepResult::Conflict {
            code: "RECLAIM_ON_TRANSFER_ROUTE",
        });
    }
    if beneficiary != &state.spec.beneficiary {
        return Ok(StepResult::Conflict {
            code: "RECLAIM_BENEFICIARY_MISMATCH",
        });
    }
    if state.recovery == Some(ClaimState::Spent) || state.action == ActionState::Completed {
        return Ok(StepResult::Conflict {
            code: "RECLAIM_AFTER_SPENT",
        });
    }
    if state.recovery == Some(ClaimState::Reclaimed) {
        if state.receipt_actual == Some(net) {
            return Ok(StepResult::Duplicate);
        }
        return Ok(StepResult::Conflict {
            code: "RECLAIM_AMOUNT_CONFLICT",
        });
    }

    if state.receipt != ReceiptState::Received || state.recovery.is_none() {
        return Ok(StepResult::Defer);
    }
    if state.receipt_actual != Some(net) {
        return Ok(StepResult::Conflict {
            code: "RECLAIM_AMOUNT_MISMATCH",
        });
    }

    let mut transitions = Vec::new();
    if state.recovery == Some(ClaimState::Funded) {
        let funded_at = match state.funded_at {
            Some(ts) => ts,
            None => return Ok(StepResult::Defer),
        };
        let effective_ts = parse_rfc3339_unix_secs(&input.effective_at)?;
        if !recovery::timelock_elapsed(funded_at, effective_ts) {
            return Ok(StepResult::Conflict {
                code: "RECLAIM_BEFORE_ELIGIBLE",
            });
        }
        state.recovery = Some(ClaimState::Recoverable);
        transitions.push(next_transition(
            state,
            Machine::Recovery,
            "FUNDED",
            "RECOVERABLE",
            "VAULT",
            "orbitra.recovery.recoverable.v1",
            input,
        ));
    }

    state.recovery = Some(ClaimState::Reclaimed);
    state.retry_overlay_attempt = None;
    transitions.push(next_transition(
        state,
        Machine::Recovery,
        "RECOVERABLE",
        "RECLAIMED",
        "BENEFICIARY",
        "orbitra.recovery.reclaimed.v1",
        input,
    ));

    if matches!(
        state.action,
        ActionState::ActionPending | ActionState::ActionFailed | ActionState::RetryPending
    ) {
        let prior = match state.action {
            ActionState::ActionPending => "ACTION_PENDING",
            ActionState::ActionFailed => "ACTION_FAILED",
            ActionState::RetryPending => "RETRY_PENDING",
            _ => unreachable!(),
        };
        state.action = ActionState::Abandoned;
        transitions.push(next_transition(
            state,
            Machine::Action,
            prior,
            "ABANDONED",
            "BENEFICIARY",
            "orbitra.action.abandoned.v1",
            input,
        ));
    }

    let mut postings = vec![make_posting(
        state,
        &state.spec.destination_asset,
        orbitra_rail_common::Bucket::Beneficiary,
        orbitra_rail_common::Bucket::Claim,
        net,
        "claim_reclaim",
        input,
    )];
    if let Some((fee_asset, fee_amt)) = native_fee {
        if *fee_amt > 0 {
            postings.push(make_posting(
                state,
                fee_asset,
                orbitra_rail_common::Bucket::Fees,
                orbitra_rail_common::Bucket::Free,
                *fee_amt,
                "dest_reclaim_native_fee",
                input,
            ));
        }
    }

    Ok(StepResult::Applied {
        transitions,
        postings,
        incidents: Vec::new(),
    })
}

fn trigger_reconciliation(
    state: &mut IntentAggregateState,
    code: &str,
    input: &ReducerInput,
    emitted_transitions: &mut Vec<Transition>,
    emitted_incidents: &mut Vec<Incident>,
) -> Result<bool, ReduceError> {
    state.reconciliation_required = true;
    state.spend_suppressed = true;
    if matches!(state.receipt, ReceiptState::None | ReceiptState::Received)
        && (state.delivery == DeliveryState::Delivered || state.receipt == ReceiptState::Received)
    {
        let prior = if state.receipt == ReceiptState::None {
            "NONE"
        } else {
            "RECEIVED"
        };
        state.receipt = ReceiptState::Disputed;
        let tr = next_transition(
            state,
            Machine::Receipt,
            prior,
            "DISPUTED",
            "INDEXER",
            "orbitra.receipt.disputed.v1",
            input,
        );
        state.transitions.push(tr.clone());
        emitted_transitions.push(tr);
    }

    let incident = build_incident(state, code, &input.evidence_id, &input.observed_at);
    if !state.incidents.iter().any(|i| i.id == incident.id) {
        state.incidents.push(incident.clone());
        emitted_incidents.push(incident);
        return Ok(true);
    }
    Ok(false)
}

#[derive(Clone, Debug)]
pub enum PolicyFactKind {
    Draft,
    Activate,
    Pause,
    Resume,
    Revoke,
    Expire,
}

#[derive(Clone, Debug)]
pub struct PolicyFactInput {
    pub event_key: Hash,
    pub payload_hash: Hash,
    pub org_id: Id,
    pub policy_id: Id,
    pub expected_revision: Option<u32>,
    pub evidence_id: Hash,
    pub effective_at: Time,
    pub observed_at: Time,
    pub kind: PolicyFactKind,
}

#[derive(Clone, Debug)]
pub struct PolicyAggregateState {
    pub org_id: Id,
    pub treasury_id: Id,
    pub policy_id: Id,
    pub version: u32,
    pub state: Option<PolicyState>,
    pub revision: u32,
    pub transitions: Vec<Transition>,
    seen_facts: BTreeMap<Hash, Hash>,
}

impl PolicyAggregateState {
    pub fn new(
        org_id: Id,
        treasury_id: Id,
        policy_id: Id,
        version: u32,
    ) -> Result<Self, ReduceError> {
        if !ledger::is_valid_uuid(&org_id)
            || !ledger::is_valid_uuid(&treasury_id)
            || !ledger::is_valid_uuid(&policy_id)
            || version == 0
        {
            return Err(ReduceError::InvalidInput("policy_aggregate"));
        }
        Ok(Self {
            org_id,
            treasury_id,
            policy_id,
            version,
            state: None,
            revision: 0,
            transitions: Vec::new(),
            seen_facts: BTreeMap::new(),
        })
    }
}

pub fn reduce_policy(
    policy: &mut PolicyAggregateState,
    inputs: &[PolicyFactInput],
) -> Result<Vec<Transition>, ReduceError> {
    let mut out = Vec::new();
    for input in inputs {
        if input.org_id != policy.org_id {
            return Err(ReduceError::TenantMismatch);
        }
        if input.policy_id != policy.policy_id {
            return Err(ReduceError::SubjectMismatch);
        }
        if !ledger::is_valid_hash(&input.event_key)
            || !ledger::is_valid_hash(&input.payload_hash)
            || !ledger::is_valid_hash(&input.evidence_id)
            || !ledger::is_valid_rfc3339_utc(&input.effective_at)
            || !ledger::is_valid_rfc3339_utc(&input.observed_at)
        {
            return Err(ReduceError::InvalidInput("policy_fact"));
        }
        if let Some(expected) = input.expected_revision {
            if expected != policy.revision {
                return Err(ReduceError::RevisionConflict {
                    expected,
                    actual: policy.revision,
                });
            }
        }
        if let Some(existing) = policy.seen_facts.get(&input.event_key) {
            if existing == &input.payload_hash {
                continue;
            }
            return Err(ReduceError::SubjectMismatch);
        }

        let (prior, next_state, next_label, actor, event_type) = match (&policy.state, &input.kind)
        {
            (None, PolicyFactKind::Draft) => (
                "NONE",
                PolicyState::Draft,
                "DRAFT",
                "ADMIN",
                "orbitra.policy.draft.v1",
            ),
            (Some(PolicyState::Draft), PolicyFactKind::Activate) => (
                "DRAFT",
                PolicyState::Active,
                "ACTIVE",
                "ADMIN",
                "orbitra.policy.active.v1",
            ),
            (Some(PolicyState::Active), PolicyFactKind::Pause) => (
                "ACTIVE",
                PolicyState::Paused,
                "PAUSED",
                "ADMIN",
                "orbitra.policy.paused.v1",
            ),
            (Some(PolicyState::Paused), PolicyFactKind::Resume) => (
                "PAUSED",
                PolicyState::Active,
                "ACTIVE",
                "ADMIN",
                "orbitra.policy.active.v1",
            ),
            (Some(PolicyState::Active), PolicyFactKind::Revoke) => (
                "ACTIVE",
                PolicyState::Revoked,
                "REVOKED",
                "ADMIN",
                "orbitra.policy.revoked.v1",
            ),
            (Some(PolicyState::Paused), PolicyFactKind::Revoke) => (
                "PAUSED",
                PolicyState::Revoked,
                "REVOKED",
                "ADMIN",
                "orbitra.policy.revoked.v1",
            ),
            (Some(PolicyState::Active), PolicyFactKind::Expire) => (
                "ACTIVE",
                PolicyState::Expired,
                "EXPIRED",
                "CLOCK",
                "orbitra.policy.expired.v1",
            ),
            (Some(PolicyState::Paused), PolicyFactKind::Expire) => (
                "PAUSED",
                PolicyState::Expired,
                "EXPIRED",
                "CLOCK",
                "orbitra.policy.expired.v1",
            ),
            _ => return Err(ReduceError::SubjectMismatch),
        };

        policy.revision += 1;
        policy.state = Some(next_state);
        let rev_str = policy.revision.to_string();
        let tr = Transition {
            id: ledger::derive_scoped_uuid(
                b"ORBITRA/TRANSITION/1",
                &[
                    &policy.org_id,
                    &policy.policy_id,
                    "policy",
                    next_label,
                    &rev_str,
                    &input.evidence_id,
                ],
            ),
            org_id: policy.org_id.clone(),
            subject_id: policy.policy_id.clone(),
            machine: Machine::Policy,
            prior: prior.to_owned(),
            next: next_label.to_owned(),
            actor: actor.to_owned(),
            r#type: event_type.to_owned(),
            revision: policy.revision,
            evidence_id: input.evidence_id.clone(),
            attempt: 0,
            effective_at: input.effective_at.clone(),
            observed_at: input.observed_at.clone(),
        };
        policy.transitions.push(tr.clone());
        out.push(tr);
        policy
            .seen_facts
            .insert(input.event_key.clone(), input.payload_hash.clone());
    }
    Ok(out)
}

fn validate_input_envelope(
    state: &IntentAggregateState,
    input: &ReducerInput,
) -> Result<(), ReduceError> {
    if input.org_id != state.spec.org_id || input.treasury_id != state.spec.treasury_id {
        return Err(ReduceError::TenantMismatch);
    }
    if input.subject_id != state.spec.intent_id {
        return Err(ReduceError::SubjectMismatch);
    }
    if !ledger::is_valid_hash(&input.event_key) {
        return Err(ReduceError::InvalidInput("event_key"));
    }
    if !ledger::is_valid_hash(&input.payload_hash) {
        return Err(ReduceError::InvalidInput("payload_hash"));
    }
    if !ledger::is_valid_hash(&input.evidence_id) {
        return Err(ReduceError::InvalidInput("evidence_id"));
    }
    if !ledger::is_valid_rfc3339_utc(&input.effective_at) {
        return Err(ReduceError::InvalidInput("effective_at"));
    }
    if !ledger::is_valid_rfc3339_utc(&input.observed_at) {
        return Err(ReduceError::InvalidInput("observed_at"));
    }
    Ok(())
}

fn next_transition(
    state: &mut IntentAggregateState,
    machine: Machine,
    prior: &str,
    next: &str,
    actor: &str,
    event_type: &str,
    input: &ReducerInput,
) -> Transition {
    state.revision += 1;
    let rev_str = state.revision.to_string();
    let machine_name = machine_label(&machine);
    Transition {
        id: ledger::derive_scoped_uuid(
            b"ORBITRA/TRANSITION/1",
            &[
                &state.spec.org_id,
                &state.spec.intent_id,
                machine_name,
                next,
                &rev_str,
                &input.evidence_id,
            ],
        ),
        org_id: state.spec.org_id.clone(),
        subject_id: state.spec.intent_id.clone(),
        machine,
        prior: prior.to_owned(),
        next: next.to_owned(),
        actor: actor.to_owned(),
        r#type: event_type.to_owned(),
        revision: state.revision,
        evidence_id: input.evidence_id.clone(),
        attempt: input.attempt,
        effective_at: input.effective_at.clone(),
        observed_at: input.observed_at.clone(),
    }
}

fn make_posting(
    state: &IntentAggregateState,
    asset: &AssetId,
    debit: orbitra_rail_common::Bucket,
    credit: orbitra_rail_common::Bucket,
    amount: u128,
    leg: &str,
    input: &ReducerInput,
) -> PostingProposal {
    let posting_key = derive_posting_key(
        &state.spec.org_id,
        &state.spec.intent_id,
        leg,
        &input.evidence_id,
    );
    PostingProposal {
        org_id: state.spec.org_id.clone(),
        treasury_id: state.spec.treasury_id.clone(),
        asset: asset.clone(),
        debit,
        credit,
        amount: amount.to_string(),
        evidence_id: input.evidence_id.clone(),
        posting_key,
        occurred_at: input.effective_at.clone(),
        entry_id: None,
    }
}

fn build_incident(
    state: &IntentAggregateState,
    code: &str,
    evidence_id: &Hash,
    opened_at: &Time,
) -> Incident {
    Incident {
        id: ledger::derive_scoped_uuid(
            b"ORBITRA/INCIDENT/1",
            &[&state.spec.org_id, &state.spec.intent_id, code, evidence_id],
        ),
        org_id: state.spec.org_id.clone(),
        treasury_id: state.spec.treasury_id.clone(),
        code: code.to_owned(),
        evidence_id: evidence_id.clone(),
        opened_at: opened_at.clone(),
        closed: false,
    }
}

const fn metadata_matches_route(route: &RouteId, meta: &Metadata) -> bool {
    matches!(
        (route, meta),
        (
            RouteId::CctpStellarSepoliaUsdcV1 | RouteId::CctpSepoliaStellarUsdcV1,
            Metadata::CircleV2 { .. }
        ) | (RouteId::OftStellarSepoliaOrblzV1, Metadata::OftV2 { .. })
            | (RouteId::ItsStellarSepoliaOrbaxV1, Metadata::ItsV1 { .. })
    )
}

const fn proposal_label(state: ProposalState) -> &'static str {
    match state {
        ProposalState::None => "NONE",
        ProposalState::Draft => "DRAFT",
        ProposalState::Denied => "DENIED",
        ProposalState::AwaitingApproval => "AWAITING_APPROVAL",
        ProposalState::Authorized => "AUTHORIZED",
        ProposalState::Cancelled => "CANCELLED",
        ProposalState::Expired => "EXPIRED",
        ProposalState::Dispatched => "DISPATCHED",
    }
}

const fn machine_label(machine: &Machine) -> &'static str {
    match machine {
        Machine::Action => "action",
        Machine::Delivery => "delivery",
        Machine::Policy => "policy",
        Machine::Proposal => "proposal",
        Machine::Receipt => "receipt",
        Machine::Recovery => "recovery",
        Machine::Reservation => "reservation",
        Machine::Source => "source",
    }
}

const fn causal_rank(kind: &FactKind) -> u8 {
    match kind {
        FactKind::OpeningBalance { .. } => 0,
        FactKind::ProposalDraft => 1,
        FactKind::ProposalDenied
        | FactKind::ProposalAwaitingApproval
        | FactKind::ProposalCancelled
        | FactKind::ProposalExpired => 2,
        FactKind::ProposalAuthorized => 3,
        FactKind::ReservationHeld => 4,
        FactKind::ReservationReleased => 5,
        FactKind::SourcePrepared => 6,
        FactKind::SourceBroadcastLeased | FactKind::SourceLapsed => 7,
        FactKind::Rail(RailFact::Source(tx)) => match tx.result {
            Outcome::Unknown => 7,
            Outcome::Pending => 8,
            Outcome::Failed | Outcome::Confirmed => 9,
        },
        FactKind::DeliveryDelayed => 10,
        FactKind::Rail(RailFact::Message(_, _)) => 11,
        FactKind::Rail(RailFact::Credit(_)) => 12,
        FactKind::RecoveryFunded { .. } => 13,
        FactKind::ActionPending => 14,
        FactKind::ReceiptReconciled { .. } => 15,
        FactKind::ActionFailed { .. } => 16,
        FactKind::RecoveryTimeout => 17,
        FactKind::RetryRequested { .. } => 18,
        FactKind::RetryTxReverted { .. } => 19,
        FactKind::ActionCompleted { .. } | FactKind::RecoveryReclaimed { .. } => 20,
        FactKind::Rail(RailFact::Dispute(_)) => 21,
    }
}

/// EVD-02: every receipt is projected as one or more legs, even for a single leg.
/// A receipt that has not been observed yet has no legs. An observed receipt without
/// its event identity, beneficiary, plan digest or finality evidence is an error, never a partial leg.
pub fn project_receipt_legs(
    state: &IntentAggregateState,
    plan_digest: Option<&[u8; 32]>,
) -> Result<Vec<ReceiptLeg>, ReduceError> {
    let Some(net) = state.receipt_actual else {
        return Ok(Vec::new());
    };
    state
        .message_key
        .as_deref()
        .filter(|k| !k.is_empty())
        .ok_or(ReduceError::InvalidInput("receipt leg event id missing"))?;
    if state.spec.beneficiary.is_empty() {
        return Err(ReduceError::InvalidInput("receipt leg beneficiary missing"));
    }
    // Destination finality comes from the destination receipt event, never from source finality.
    // No event reference => UNKNOWN, so receipt_legs_complete fails.
    let finality = match (
        state.receipt,
        state.receipt_event_ref.as_deref().filter(|r| !r.is_empty()),
    ) {
        (ReceiptState::Received, Some(_)) => ReceiptLegFinality::Final,
        _ => ReceiptLegFinality::Unknown,
    };
    let leg_state = match (state.action, state.recovery.as_ref()) {
        (ActionState::Completed, _) => ReceiptLegState::Applied,
        (_, Some(&ClaimState::Reclaimed)) => ReceiptLegState::Reclaimed,
        (ActionState::ActionFailed, _) | (_, Some(&ClaimState::Recoverable)) => {
            ReceiptLegState::Recoverable
        }
        _ if state.receipt == ReceiptState::Received => ReceiptLegState::Funded,
        _ => ReceiptLegState::Expected,
    };
    // The v2 ordered-legs digest comes from the caller; never substitute one.
    let plan_digest =
        plan_digest.ok_or(ReduceError::InvalidInput("receipt leg plan digest missing"))?;
    let leg_id = ledger::leg_id(plan_digest, 0);
    Ok(vec![ReceiptLeg {
        leg_id,
        beneficiary: state.spec.beneficiary.clone(),
        net: net.to_string(),
        scale: u32::from(state.spec.destination_decimals),
        asset: state.spec.destination_asset.clone(),
        state: leg_state,
        finality,
        attempt: state.last_attempt,
    }])
}

/// Completeness gate: at least one leg, and every leg carries identity, beneficiary and known finality.
pub fn receipt_legs_complete(legs: &[ReceiptLeg]) -> bool {
    !legs.is_empty()
        && legs.iter().all(|l| {
            !l.leg_id.is_empty()
                && !l.beneficiary.is_empty()
                && l.finality != ReceiptLegFinality::Unknown
        })
}

pub fn parse_rfc3339_unix_secs(raw: &str) -> Result<u64, ReduceError> {
    if !ledger::is_valid_rfc3339_utc(raw) {
        return Err(ReduceError::InvalidInput("timestamp"));
    }
    let year: i64 = raw[0..4]
        .parse()
        .map_err(|_| ReduceError::InvalidInput("timestamp.year"))?;
    let month: u32 = raw[5..7]
        .parse()
        .map_err(|_| ReduceError::InvalidInput("timestamp.month"))?;
    let day: u32 = raw[8..10]
        .parse()
        .map_err(|_| ReduceError::InvalidInput("timestamp.day"))?;
    let hour: u64 = raw[11..13]
        .parse()
        .map_err(|_| ReduceError::InvalidInput("timestamp.hour"))?;
    let min: u64 = raw[14..16]
        .parse()
        .map_err(|_| ReduceError::InvalidInput("timestamp.min"))?;
    let sec: u64 = raw[17..19]
        .parse()
        .map_err(|_| ReduceError::InvalidInput("timestamp.sec"))?;

    if !(1..=12).contains(&month) || day == 0 || hour > 23 || min > 59 || sec > 59 {
        return Err(ReduceError::InvalidInput("timestamp.bounds"));
    }
    let max_day = days_in_month(year, month);
    if day > max_day {
        return Err(ReduceError::InvalidInput("timestamp.day"));
    }

    let days = days_from_civil(year, month as i64, day as i64);
    if days < 0 {
        return Err(ReduceError::InvalidInput("timestamp.pre_epoch"));
    }
    Ok((days as u64) * 86_400 + hour * 3_600 + min * 60 + sec)
}

const fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

const fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn transition_dedup_key(tr: &Transition) -> (Id, Id, Machine, String, Hash) {
    (
        tr.org_id.clone(),
        tr.subject_id.clone(),
        tr.machine.clone(),
        tr.next.clone(),
        tr.evidence_id.clone(),
    )
}

pub fn validate_transition_set_monotonic(transitions: &[Transition]) -> bool {
    let mut by_subject: BTreeMap<(Id, Id), u32> = BTreeMap::new();
    let mut unique_dedup: BTreeSet<(Id, Id, String, String, Hash)> = BTreeSet::new();
    for tr in transitions {
        let subj = (tr.org_id.clone(), tr.subject_id.clone());
        let expected = by_subject.get(&subj).copied().unwrap_or(0) + 1;
        if tr.revision != expected {
            return false;
        }
        by_subject.insert(subj, tr.revision);
        let dk = (
            tr.org_id.clone(),
            tr.subject_id.clone(),
            machine_label(&tr.machine).to_owned(),
            tr.next.clone(),
            tr.evidence_id.clone(),
        );
        if !unique_dedup.insert(dk) {
            return false;
        }
    }
    true
}

#[cfg(test)]
#[path = "../../../tests/e02/E02-A.rs"]
mod e02_a_tests;

#[cfg(test)]
#[path = "../../../tests/e02/E02-C.rs"]
mod e02_c_tests;

#[cfg(test)]
#[path = "../../../tests/e02/E02-B.rs"]
mod e02_b_tests;
