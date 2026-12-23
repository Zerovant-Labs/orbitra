use core::fmt;
use orbitra_rail_common::{
    Action, AssetId, AttemptState, AuditEvent, Bucket, ClaimState, Evidence, Hash, Id, Incident,
    IndexerCheckpoint, LedgerEntry, Machine, Metadata, NetworkId, OutboxJob, Outcome, RailFact,
    ReservationState, RouteId, Status, Text, Time, Transition,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

pub const ZERO_HASH: &str = "0x0000000000000000000000000000000000000000000000000000000000000000";
pub const EPOCH_RFC3339: &str = "1970-01-01T00:00:00Z";
pub const DELIVERY_DELAY_SECS: u64 = 1_800;
pub const RECOVERY_TIMEOUT_SECS: u64 = 86_400;
pub const MAX_CANONICAL_AMOUNT: u128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IndexerError {
    InvalidInput(&'static str),
    TenantMismatch,
    SubjectMismatch,
    Conflict(&'static str),
    Io(String),
    Pg(String),
}

impl fmt::Display for IndexerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(msg) => write!(f, "invalid indexer input: {msg}"),
            Self::TenantMismatch => write!(f, "tenant mismatch"),
            Self::SubjectMismatch => write!(f, "subject mismatch"),
            Self::Conflict(msg) => write!(f, "indexer conflict: {msg}"),
            Self::Io(msg) => write!(f, "io error: {msg}"),
            Self::Pg(msg) => write!(f, "postgres error: {msg}"),
        }
    }
}

impl std::error::Error for IndexerError {}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ProposalStage {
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
pub enum DeliveryStage {
    #[default]
    None,
    Pending,
    Delayed,
    Delivered,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ReceiptStage {
    #[default]
    None,
    Received,
    Disputed,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ActionStage {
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
    pub beneficiary: String,
    pub assisted_funding: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntentProjection {
    pub spec: IntentSpec,
    pub proposal: ProposalStage,
    pub reservation: Option<ReservationState>,
    pub source: Option<AttemptState>,
    pub delivery: DeliveryStage,
    pub receipt: ReceiptStage,
    pub action: ActionStage,
    pub recovery: Option<ClaimState>,
    pub revision: u32,
    pub last_attempt: u32,
    pub retry_overlay_attempt: Option<u32>,
    pub source_tx_hash: Option<Hash>,
    pub source_finalized_at: Option<u64>,
    pub message_key: Option<Hash>,
    pub message_payload_hash: Option<Hash>,
    pub receipt_actual: Option<u128>,
    pub receipt_fee: Option<u128>,
    pub funded_at: Option<u64>,
    pub reconciliation_required: bool,
    pub spend_suppressed: bool,
}

impl IntentProjection {
    /// A prepared transaction may still be signed and sent. Only the on-chain release of its
    /// hold (void/expiry in the contract) proves it cannot execute.
    fn may_still_execute(&self) -> bool {
        if self.proposal == ProposalStage::Dispatched {
            return true;
        }
        match self.source {
            Some(AttemptState::Prepared) => self.reservation != Some(ReservationState::Released),
            Some(
                AttemptState::SubmissionUnknown | AttemptState::Submitted | AttemptState::Finalized,
            ) => true,
            _ => false,
        }
    }

    pub fn new(spec: IntentSpec) -> Self {
        Self {
            spec,
            proposal: ProposalStage::None,
            reservation: None,
            source: None,
            delivery: DeliveryStage::None,
            receipt: ReceiptStage::None,
            action: ActionStage::None,
            recovery: None,
            revision: 0,
            last_attempt: 0,
            retry_overlay_attempt: None,
            source_tx_hash: None,
            source_finalized_at: None,
            message_key: None,
            message_payload_hash: None,
            receipt_actual: None,
            receipt_fee: None,
            funded_at: None,
            reconciliation_required: false,
            spend_suppressed: false,
        }
    }

    pub fn status(&self) -> Status {
        if self.reconciliation_required || self.receipt == ReceiptStage::Disputed {
            return Status::ReconciliationRequired;
        }
        if self.recovery == Some(ClaimState::Reclaimed) {
            return Status::Reclaimed;
        }
        match self.spec.action_kind {
            Action::ReferenceDeposit => {
                if self.action == ActionStage::Completed && self.recovery == Some(ClaimState::Spent)
                {
                    return Status::Completed;
                }
            }
            Action::Transfer => {
                if self.delivery == DeliveryStage::Delivered
                    && self.receipt == ReceiptStage::Received
                    && self.receipt_actual.is_some()
                {
                    return Status::Completed;
                }
            }
        }
        if self.action == ActionStage::RetryPending || self.retry_overlay_attempt.is_some() {
            return Status::RetryPending;
        }
        if self.recovery == Some(ClaimState::Recoverable) {
            return Status::Recoverable;
        }
        if self.action == ActionStage::ActionFailed {
            return Status::ActionFailed;
        }
        if self.action == ActionStage::ActionPending {
            return Status::ActionPending;
        }
        if self.receipt == ReceiptStage::Received {
            return Status::Received;
        }
        if self.delivery == DeliveryStage::Delivered {
            return Status::Delivered;
        }
        if self.delivery == DeliveryStage::Delayed {
            return Status::Delayed;
        }
        if self.delivery == DeliveryStage::Pending {
            return Status::Pending;
        }
        match self.source {
            Some(AttemptState::FailedSource) => return Status::FailedSource,
            Some(AttemptState::Finalized) => return Status::Finalized,
            Some(AttemptState::Submitted) => return Status::Submitted,
            Some(AttemptState::SubmissionUnknown) => return Status::SubmissionUnknown,
            Some(AttemptState::Prepared) | None => {}
        }
        match self.proposal {
            ProposalStage::Cancelled => return Status::Cancelled,
            ProposalStage::Expired => return Status::Expired,
            ProposalStage::Denied => return Status::Denied,
            _ => {}
        }
        if self.source == Some(AttemptState::Prepared) {
            return Status::Prepared;
        }
        if self.reservation == Some(ReservationState::Held) {
            return Status::Reserved;
        }
        match self.proposal {
            ProposalStage::Authorized => Status::Authorized,
            ProposalStage::AwaitingApproval => Status::AwaitingApproval,
            ProposalStage::Draft | ProposalStage::None => Status::Draft,
            ProposalStage::Cancelled => Status::Cancelled,
            ProposalStage::Expired => Status::Expired,
            ProposalStage::Denied => Status::Denied,
            ProposalStage::Dispatched => Status::Finalized,
        }
    }
}

#[derive(Clone, Debug)]
pub enum ObserveFact {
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
    /// Finalized source-chain proof that the prepared transaction's deadline passed unsubmitted.
    SourceLapsed,
    DeliveryDelayed,
    ReceiptReconciled {
        actual: u128,
        fee: u128,
    },
    ActionPending,
    ActionFailed {
        attempt: u32,
        code: u16,
    },
    RetryRequested {
        attempt: u32,
    },
    ActionCompleted {
        attempt: u32,
        net: u128,
    },
    RecoveryFunded {
        net: u128,
        funded_at: Time,
    },
    RecoveryTimeout,
    RecoveryReclaimed {
        beneficiary: String,
        net: u128,
    },
    Rail(RailFact),
}

#[derive(Clone, Debug)]
pub struct ObserveEvent {
    pub org_id: Id,
    pub treasury_id: Id,
    pub subject_id: Id,
    pub network: NetworkId,
    pub stream: Text,
    pub event_key: Hash,
    pub payload_hash: Hash,
    pub evidence_id: Hash,
    pub evidence_location: Text,
    pub height: u64,
    pub block_hash: Hash,
    pub position: u32,
    pub cursor: Text,
    pub attempt: u32,
    pub effective_at: Time,
    pub observed_at: Time,
    pub outbox_topic: Option<Text>,
    pub fact: ObserveFact,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InboxEntry {
    pub id: Id,
    pub org_id: Id,
    pub network: NetworkId,
    pub event_key: Hash,
    pub payload_hash: Hash,
    pub height: u64,
    pub position: u32,
    pub observed_at: Time,
    /// Evidence digest, block hash and subject of the observation: a rewind needs them to find every effect.
    pub evidence_id: Hash,
    pub block_hash: Hash,
    pub subject_id: Id,
    pub treasury_id: Id,
    /// Stream the observation arrived on: a rewind of one stream must not touch another.
    pub stream: Text,
    /// Rewind that removed this observation. A tombstoned entry is not live: a later identical
    /// re-observation is applied again (next `generation`) instead of being deduplicated away.
    pub rewound_by: Option<Id>,
    /// 0 for the first observation, +1 for each re-observation after a rewind. Postings of generation
    /// n>0 carry the generation in their key, so they never collide with the reversed originals.
    pub generation: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FactLink {
    pub org_id: Id,
    pub subject_id: Id,
    pub evidence_id: Id,
    pub kind: Text,
}

#[derive(Clone, Debug)]
pub struct DeferredEvent {
    pub rank: u8,
    pub event: ObserveEvent,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeadLetterAlert {
    pub org_id: Id,
    pub treasury_id: Id,
    pub job_id: Id,
    pub subject_id: Id,
    pub reason: Text,
    pub evidence_id: Hash,
    pub occurred_at: Time,
}

#[derive(Clone, Debug, Default)]
pub struct IndexerStore {
    pub checkpoints: BTreeMap<(Id, String, String), IndexerCheckpoint>,
    pub inbox: BTreeMap<(Id, String, Hash), InboxEntry>,
    pub evidence: BTreeMap<(Id, Hash), Evidence>,
    pub fact_links: BTreeSet<(Id, Id, Id, String)>,
    pub intents: BTreeMap<Id, IntentProjection>,
    pub deferred: Vec<DeferredEvent>,
    pub transitions: Vec<Transition>,
    pub transition_dedup: BTreeSet<(Id, Id, String, String, Hash)>,
    pub ledger: Vec<LedgerEntry>,
    pub ledger_keys: BTreeMap<(Id, Hash), LedgerEntry>,
    pub audit: Vec<AuditEvent>,
    pub audit_heads: BTreeMap<(Id, Id), Hash>,
    pub outbox_jobs: Vec<OutboxJob>,
    pub outbox_dedup: BTreeSet<(Id, Hash)>,
    pub incidents: Vec<Incident>,
    pub alerts: Vec<DeadLetterAlert>,
}

impl IndexerStore {
    pub fn register_intent(&mut self, spec: IntentSpec) -> Result<(), IndexerError> {
        if !is_valid_uuid(&spec.org_id)
            || !is_valid_uuid(&spec.treasury_id)
            || !is_valid_uuid(&spec.intent_id)
        {
            return Err(IndexerError::InvalidInput("intent spec uuid"));
        }
        if spec.gross == 0 || spec.minimum == 0 || spec.beneficiary.is_empty() {
            return Err(IndexerError::InvalidInput("intent spec bounds"));
        }
        self.intents
            .entry(spec.intent_id.clone())
            .or_insert_with(|| IntentProjection::new(spec));
        Ok(())
    }

    pub fn checkpoint(
        &self,
        org_id: &str,
        network: &NetworkId,
        stream: &str,
    ) -> Option<&IndexerCheckpoint> {
        self.checkpoints.get(&(
            org_id.to_owned(),
            network_name(network).to_owned(),
            stream.to_owned(),
        ))
    }

    pub fn intent_status(&self, intent_id: &str) -> Option<Status> {
        self.intents.get(intent_id).map(IntentProjection::status)
    }

    pub fn verify_ledger_balanced(&self, org_id: &str, treasury_id: &str) -> bool {
        let mut by_asset_bucket: BTreeMap<(&str, String), i128> = BTreeMap::new();
        let mut seen_posting_keys: BTreeSet<&str> = BTreeSet::new();
        for entry in &self.ledger {
            if entry.org_id == org_id && entry.treasury_id == treasury_id {
                let Ok(amt_u128) = parse_canonical_amount(&entry.amount) else {
                    return false;
                };
                if amt_u128 == 0 {
                    return false;
                }
                let Ok(amt) = i128::try_from(amt_u128) else {
                    return false;
                };
                let debit_name = format!("{:?}", entry.debit);
                let credit_name = format!("{:?}", entry.credit);
                if debit_name == credit_name {
                    return false;
                }
                if !seen_posting_keys.insert(entry.posting_key.as_str()) {
                    return false;
                }
                let d = by_asset_bucket
                    .entry((&entry.asset, debit_name))
                    .or_insert(0);
                let Some(next_d) = d.checked_add(amt) else {
                    return false;
                };
                *d = next_d;
                let c = by_asset_bucket
                    .entry((&entry.asset, credit_name))
                    .or_insert(0);
                let Some(next_c) = c.checked_sub(amt) else {
                    return false;
                };
                *c = next_c;
            }
        }
        let mut by_asset_net: BTreeMap<&str, i128> = BTreeMap::new();
        for ((asset, _bucket), delta) in by_asset_bucket {
            let total = by_asset_net.entry(asset).or_insert(0);
            let Some(next) = total.checked_add(delta) else {
                return false;
            };
            *total = next;
        }
        by_asset_net.values().all(|net| *net == 0)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct IngestOutcome {
    pub applied_events: usize,
    pub deduplicated: usize,
    pub deferred: usize,
    pub replayed: usize,
    pub incidents_opened: usize,
    pub transitions_written: usize,
    pub ledger_entries_written: usize,
    pub outbox_jobs_enqueued: usize,
    pub checkpoint: Option<IndexerCheckpoint>,
}

pub fn ingest(
    store: &mut IndexerStore,
    batch: &[ObserveEvent],
    now_rfc3339: &str,
) -> Result<IngestOutcome, IndexerError> {
    if !is_valid_rfc3339_utc(now_rfc3339) {
        return Err(IndexerError::InvalidInput("now_rfc3339"));
    }
    let mut staged = store.clone();
    let mut out = IngestOutcome::default();

    for ev in batch {
        validate_observe_event(ev)?;
        let intent = staged
            .intents
            .get(&ev.subject_id)
            .ok_or(IndexerError::SubjectMismatch)?;
        if intent.spec.org_id != ev.org_id || intent.spec.treasury_id != ev.treasury_id {
            return Err(IndexerError::TenantMismatch);
        }

        let net_str = network_name(&ev.network).to_owned();
        let ev_obj_id = ensure_evidence(&mut staged, ev)?;
        let link_key = (
            ev.org_id.clone(),
            ev.subject_id.clone(),
            ev_obj_id.clone(),
            "observation".to_owned(),
        );
        staged.fact_links.insert(link_key);

        let inbox_key = (ev.org_id.clone(), net_str.clone(), ev.event_key.clone());
        if let Some(existing) = staged.inbox.get(&inbox_key).cloned() {
            if existing.rewound_by.is_some() && existing.payload_hash == ev.payload_hash {
                // Re-observed after a reorg removed it: live again, applied as a new generation.
                let e = staged.inbox.get_mut(&inbox_key).expect("present");
                e.rewound_by = None;
                e.generation += 1;
                e.height = ev.height;
                e.position = ev.position;
                e.block_hash = ev.block_hash.clone();
                e.observed_at = ev.observed_at.clone();
            } else if existing.payload_hash == ev.payload_hash {
                out.deduplicated += 1;
                let cp = update_checkpoint(&mut staged, ev, now_rfc3339);
                out.checkpoint = Some(cp);
                continue;
            } else {
                open_payload_conflict(&mut staged, ev, &mut out)?;
                let cp = update_checkpoint(&mut staged, ev, now_rfc3339);
                out.checkpoint = Some(cp);
                continue;
            }
        } else {
            let inbox_id =
                derive_scoped_uuid(b"ORBITRA/INBOX/1", &[&ev.org_id, &net_str, &ev.event_key]);
            staged.inbox.insert(
                inbox_key,
                InboxEntry {
                    id: inbox_id,
                    org_id: ev.org_id.clone(),
                    network: ev.network.clone(),
                    event_key: ev.event_key.clone(),
                    payload_hash: ev.payload_hash.clone(),
                    height: ev.height,
                    position: ev.position,
                    observed_at: ev.observed_at.clone(),
                    evidence_id: ev.evidence_id.clone(),
                    block_hash: ev.block_hash.clone(),
                    subject_id: ev.subject_id.clone(),
                    treasury_id: ev.treasury_id.clone(),
                    stream: ev.stream.clone(),
                    rewound_by: None,
                    generation: 0,
                },
            );
        }

        let res = try_apply_event(&mut staged, ev, now_rfc3339)?;
        match res {
            ApplyStep::Applied => {
                out.applied_events += 1;
                replay_deferred(&mut staged, &ev.org_id, now_rfc3339, &mut out)?;
            }
            ApplyStep::Duplicate => {
                out.deduplicated += 1;
            }
            ApplyStep::Defer => {
                staged.deferred.push(DeferredEvent {
                    rank: causal_rank(&ev.fact),
                    event: ev.clone(),
                });
                out.deferred += 1;
            }
            ApplyStep::Conflict(code) => {
                record_conflict_incident(&mut staged, ev, code, &mut out)?;
            }
        }

        let cp = update_checkpoint(&mut staged, ev, now_rfc3339);
        out.checkpoint = Some(cp);
    }

    out.transitions_written = staged
        .transitions
        .len()
        .saturating_sub(store.transitions.len());
    out.ledger_entries_written = staged.ledger.len().saturating_sub(store.ledger.len());
    out.outbox_jobs_enqueued = staged
        .outbox_jobs
        .len()
        .saturating_sub(store.outbox_jobs.len());
    out.incidents_opened = staged.incidents.len().saturating_sub(store.incidents.len());

    *store = staged;
    Ok(out)
}

/// Inputs of one rewind to a common ancestor (reorg or provider regression). Evidence-bound: the
/// `evidence_id` digest names the observation that proved the ancestor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RewindRequest {
    pub org_id: Id,
    pub network: NetworkId,
    pub stream: Text,
    pub ancestor_height: u64,
    pub ancestor_hash: Hash,
    pub cursor: Text,
    pub evidence_id: Hash,
    pub evidence_location: Text,
    pub observed_at: Time,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RewindOutcome {
    pub replayed: bool,
    pub removed_events: usize,
    pub reversal_postings: usize,
    pub incidents_opened: usize,
}

pub fn rewind_id(req: &RewindRequest) -> Id {
    derive_scoped_uuid(
        b"ORBITRA/REWIND/1",
        &[
            &req.org_id,
            network_name(&req.network),
            &req.stream,
            &req.ancestor_height.to_string(),
            &req.ancestor_hash,
            &req.evidence_id,
        ],
    )
}

/// Random, so an exported id cannot be derived from org and intent ids (AUD-07).
/// Idempotency is carried by the posting key alone.
pub fn random_entry_id() -> Id {
    let mut raw = [0u8; 16];
    getrandom::getrandom(&mut raw).expect("OS CSPRNG unavailable");
    let nonce = format!("{:032x}", u128::from_be_bytes(raw));
    derive_scoped_uuid(b"ORBITRA/ENTRY/1", &[&nonce])
}

/// Append-only inverse of one posting, bound to the rewind evidence.
pub fn reversal_entry(
    orig: &LedgerEntry,
    subject_id: &str,
    rewind_evidence: &str,
    at: &str,
) -> LedgerEntry {
    let leg = format!("rewind:{}", orig.posting_key);
    // One reversal per original posting, ever: a second rewind over the same observation is a no-op.
    let posting_key = derive_posting_key(&orig.org_id, subject_id, &leg, &orig.evidence_id);
    LedgerEntry {
        id: random_entry_id(),
        org_id: orig.org_id.clone(),
        treasury_id: orig.treasury_id.clone(),
        asset: orig.asset.clone(),
        debit: orig.credit.clone(),
        credit: orig.debit.clone(),
        amount: orig.amount.clone(),
        evidence_id: rewind_evidence.to_owned(),
        posting_key,
        occurred_at: at.to_owned(),
    }
}

/// Rewind to the common ancestor: remove observations above it, append inverse postings (never edit
/// or delete), open one incident per affected treasury, flag touched intents for reconciliation and
/// move the checkpoint back. Replaying the same rewind changes nothing.
pub fn rewind(
    store: &mut IndexerStore,
    req: &RewindRequest,
) -> Result<RewindOutcome, IndexerError> {
    if !is_valid_uuid(&req.org_id)
        || !is_valid_hash(&req.ancestor_hash)
        || !is_valid_hash(&req.evidence_id)
        || !is_valid_rfc3339_utc(&req.observed_at)
        || req.stream.is_empty()
        || req.stream.len() > 256
        || req.cursor.is_empty()
        || req.cursor.len() > 256
        || req.evidence_location.is_empty()
        || req.evidence_location.len() > 256
    {
        return Err(IndexerError::InvalidInput("rewind request"));
    }
    let rid = rewind_id(req);
    let net = network_name(&req.network).to_owned();
    let cp_key = (req.org_id.clone(), net.clone(), req.stream.clone());
    let cp = store
        .checkpoints
        .get(&cp_key)
        .cloned()
        .ok_or(IndexerError::InvalidInput("rewind without checkpoint"))?;
    let prior_height: u64 = cp
        .height
        .parse()
        .map_err(|_| IndexerError::InvalidInput("checkpoint height"))?;
    if req.ancestor_height == prior_height && req.ancestor_hash == cp.block_hash {
        return Ok(RewindOutcome {
            replayed: true,
            ..RewindOutcome::default()
        });
    }
    if req.ancestor_height >= prior_height {
        return Err(IndexerError::InvalidInput(
            "rewind ancestor not behind checkpoint",
        ));
    }

    let mut staged = store.clone();
    let ev_key = (req.org_id.clone(), req.evidence_id.clone());
    match staged.evidence.get(&ev_key) {
        Some(e) if e.network != req.network || e.location != req.evidence_location => {
            return Err(IndexerError::Conflict("evidence digest mismatch"));
        }
        Some(_) => {}
        None => {
            staged.evidence.insert(
                ev_key,
                Evidence {
                    id: derive_scoped_uuid(b"ORBITRA/EVIDENCE/1", &[&req.org_id, &req.evidence_id]),
                    org_id: req.org_id.clone(),
                    network: req.network.clone(),
                    digest: req.evidence_id.clone(),
                    location: req.evidence_location.clone(),
                    captured_at: req.observed_at.clone(),
                },
            );
        }
    }

    let mut removed: Vec<InboxEntry> = staged
        .inbox
        .values()
        .filter(|e| {
            e.org_id == req.org_id
                && e.network == req.network
                && e.stream == req.stream
                && e.rewound_by.is_none()
                && e.height > req.ancestor_height
        })
        .cloned()
        .collect();
    removed.sort_by(|a, b| {
        (a.height, a.position, &a.event_key).cmp(&(b.height, b.position, &b.event_key))
    });

    let mut out = RewindOutcome {
        removed_events: removed.len(),
        ..RewindOutcome::default()
    };
    let mut treasuries: BTreeSet<Id> = BTreeSet::new();
    for entry in &removed {
        treasuries.insert(entry.treasury_id.clone());
        let originals: Vec<LedgerEntry> = staged
            .ledger
            .iter()
            .filter(|l| l.org_id == entry.org_id && l.evidence_id == entry.evidence_id)
            .cloned()
            .collect();
        for orig in originals {
            let rev = reversal_entry(&orig, &entry.subject_id, &req.evidence_id, &req.observed_at);
            let key = (rev.org_id.clone(), rev.posting_key.clone());
            if staged.ledger_keys.contains_key(&key) {
                continue;
            }
            treasuries.insert(orig.treasury_id.clone());
            staged.ledger_keys.insert(key, rev.clone());
            staged.ledger.push(rev);
            out.reversal_postings += 1;
        }
        if let Some(p) = staged.intents.get_mut(&entry.subject_id) {
            p.reconciliation_required = true;
            p.spend_suppressed = true;
        }
        if let Some(e) = staged.inbox.get_mut(&(
            entry.org_id.clone(),
            network_name(&entry.network).to_owned(),
            entry.event_key.clone(),
        )) {
            e.rewound_by = Some(rid.clone());
        }
    }
    for treasury_id in &treasuries {
        let inc_id =
            derive_scoped_uuid(b"ORBITRA/INCIDENT/1", &[&rid, treasury_id, "REORG_REWIND"]);
        if !staged.incidents.iter().any(|i| i.id == inc_id) {
            staged.incidents.push(Incident {
                id: inc_id,
                org_id: req.org_id.clone(),
                treasury_id: treasury_id.clone(),
                code: "REORG_REWIND".to_owned(),
                evidence_id: req.evidence_id.clone(),
                opened_at: req.observed_at.clone(),
                closed: false,
            });
            out.incidents_opened += 1;
        }
        append_audit_event(
            &mut staged,
            AuditSpec {
                org_id: &req.org_id,
                treasury_id,
                actor: "INDEXER",
                kind: "ledger.rewind",
                evidence_id: &req.evidence_id,
                trace_id: &rid,
                occurred_at: &req.observed_at,
            },
        )?;
    }
    staged.checkpoints.insert(
        cp_key,
        IndexerCheckpoint {
            id: cp.id,
            org_id: req.org_id.clone(),
            network: req.network.clone(),
            stream: req.stream.clone(),
            height: req.ancestor_height.to_string(),
            block_hash: req.ancestor_hash.clone(),
            cursor: req.cursor.clone(),
            updated_at: req.observed_at.clone(),
        },
    );
    *store = staged;
    Ok(out)
}

/// A Stellar-style ledger stream must be contiguous. Returns the inclusive ledger range to rescan when
/// the next observed ledger skips past `checkpoint + 1`; `None` when contiguous or no checkpoint yet.
pub fn detect_cursor_gap(
    store: &IndexerStore,
    org_id: &str,
    network: &NetworkId,
    stream: &str,
    next_height: u64,
) -> Option<(u64, u64)> {
    let cp = store.checkpoint(org_id, network, stream)?;
    let have: u64 = cp.height.parse().ok()?;
    (next_height > have.saturating_add(1)).then(|| (have + 1, next_height - 1))
}

fn validate_observe_event(ev: &ObserveEvent) -> Result<(), IndexerError> {
    if !is_valid_uuid(&ev.org_id)
        || !is_valid_uuid(&ev.treasury_id)
        || !is_valid_uuid(&ev.subject_id)
    {
        return Err(IndexerError::InvalidInput("event uuid"));
    }
    if ev.stream.is_empty()
        || ev.stream.len() > 256
        || ev.cursor.is_empty()
        || ev.cursor.len() > 256
        || ev.evidence_location.is_empty()
        || ev.evidence_location.len() > 256
    {
        return Err(IndexerError::InvalidInput("stream/cursor/location length"));
    }
    if !is_valid_hash(&ev.event_key)
        || !is_valid_hash(&ev.payload_hash)
        || !is_valid_hash(&ev.evidence_id)
        || !is_valid_hash(&ev.block_hash)
    {
        return Err(IndexerError::InvalidInput("event hex32 hash"));
    }
    if !is_valid_rfc3339_utc(&ev.effective_at) || !is_valid_rfc3339_utc(&ev.observed_at) {
        return Err(IndexerError::InvalidInput("event timestamp"));
    }
    if let Some(ref topic) = ev.outbox_topic {
        if !is_allowed_outbox_topic(topic) {
            return Err(IndexerError::InvalidInput(
                "forbidden outbox topic (never broadcast from outbox)",
            ));
        }
    }
    Ok(())
}

pub fn is_allowed_outbox_topic(topic: &str) -> bool {
    if topic.is_empty() || topic.len() > 256 {
        return false;
    }
    let lowered = topic.to_ascii_lowercase();
    if lowered.starts_with("broadcast")
        || lowered.starts_with("submit")
        || lowered.starts_with("sign")
        || lowered.starts_with("dispatch")
    {
        return false;
    }
    lowered.starts_with("observe.")
        || lowered.starts_with("export.")
        || lowered.starts_with("alert.")
}

fn ensure_evidence(store: &mut IndexerStore, ev: &ObserveEvent) -> Result<Id, IndexerError> {
    let key = (ev.org_id.clone(), ev.evidence_id.clone());
    if let Some(existing) = store.evidence.get(&key) {
        if existing.network != ev.network || existing.location != ev.evidence_location {
            return Err(IndexerError::Conflict("evidence digest mismatch"));
        }
        return Ok(existing.id.clone());
    }
    let id = derive_scoped_uuid(b"ORBITRA/EVIDENCE/1", &[&ev.org_id, &ev.evidence_id]);
    store.evidence.insert(
        key,
        Evidence {
            id: id.clone(),
            org_id: ev.org_id.clone(),
            network: ev.network.clone(),
            digest: ev.evidence_id.clone(),
            location: ev.evidence_location.clone(),
            captured_at: ev.observed_at.clone(),
        },
    );
    Ok(id)
}

fn update_checkpoint(
    store: &mut IndexerStore,
    ev: &ObserveEvent,
    now_rfc3339: &str,
) -> IndexerCheckpoint {
    let net_str = network_name(&ev.network).to_owned();
    let cp_key = (ev.org_id.clone(), net_str.clone(), ev.stream.clone());
    let id = store
        .checkpoints
        .get(&cp_key)
        .map(|c| c.id.clone())
        .unwrap_or_else(|| {
            derive_scoped_uuid(b"ORBITRA/CHECKPOINT/1", &[&ev.org_id, &net_str, &ev.stream])
        });
    let cp = IndexerCheckpoint {
        id,
        org_id: ev.org_id.clone(),
        network: ev.network.clone(),
        stream: ev.stream.clone(),
        height: ev.height.to_string(),
        block_hash: ev.block_hash.clone(),
        cursor: ev.cursor.clone(),
        updated_at: now_rfc3339.to_owned(),
    };
    store.checkpoints.insert(cp_key, cp.clone());
    cp
}

fn open_payload_conflict(
    store: &mut IndexerStore,
    ev: &ObserveEvent,
    _out: &mut IngestOutcome,
) -> Result<(), IndexerError> {
    record_conflict_incident(store, ev, "PAYLOAD_CONFLICT", _out)
}

fn record_conflict_incident(
    store: &mut IndexerStore,
    ev: &ObserveEvent,
    code: &str,
    _out: &mut IngestOutcome,
) -> Result<(), IndexerError> {
    if let Some(proj) = store.intents.get_mut(&ev.subject_id) {
        proj.reconciliation_required = true;
        proj.spend_suppressed = true;
        if matches!(proj.receipt, ReceiptStage::None | ReceiptStage::Received)
            && (proj.delivery == DeliveryStage::Delivered || proj.receipt == ReceiptStage::Received)
        {
            let prior = if proj.receipt == ReceiptStage::None {
                "NONE"
            } else {
                "RECEIVED"
            };
            proj.receipt = ReceiptStage::Disputed;
            push_transition(
                store,
                ev,
                Machine::Receipt,
                prior,
                "DISPUTED",
                "INDEXER",
                "orbitra.receipt.disputed.v1",
            )?;
        }
    }
    let inc_id = derive_scoped_uuid(
        b"ORBITRA/INCIDENT/1",
        &[&ev.org_id, &ev.subject_id, code, &ev.evidence_id],
    );
    if !store.incidents.iter().any(|i| i.id == inc_id) {
        store.incidents.push(Incident {
            id: inc_id,
            org_id: ev.org_id.clone(),
            treasury_id: ev.treasury_id.clone(),
            code: code.to_owned(),
            evidence_id: ev.evidence_id.clone(),
            opened_at: ev.observed_at.clone(),
            closed: false,
        });
        append_audit_event(
            store,
            AuditSpec {
                org_id: &ev.org_id,
                treasury_id: &ev.treasury_id,
                actor: "INDEXER",
                kind: code,
                evidence_id: &ev.evidence_id,
                trace_id: &ev.subject_id,
                occurred_at: &ev.observed_at,
            },
        )?;
    }
    Ok(())
}

enum ApplyStep {
    Applied,
    Duplicate,
    Defer,
    Conflict(&'static str),
}

fn try_apply_event(
    store: &mut IndexerStore,
    ev: &ObserveEvent,
    now_rfc3339: &str,
) -> Result<ApplyStep, IndexerError> {
    let proj = store
        .intents
        .get(&ev.subject_id)
        .cloned()
        .ok_or(IndexerError::SubjectMismatch)?;

    if proj.reconciliation_required {
        if let ObserveFact::ReceiptReconciled { .. } = &ev.fact {
            // Fall through to reconciliation adjustment handler.
        } else if let ObserveFact::Rail(RailFact::Dispute(inc)) = &ev.fact {
            if !store.incidents.iter().any(|x| x.id == inc.id) {
                store.incidents.push(inc.clone());
            }
            return Ok(ApplyStep::Applied);
        } else {
            return Ok(ApplyStep::Defer);
        }
    }

    match &ev.fact {
        ObserveFact::OpeningBalance { amount } => {
            if *amount == 0 {
                return Err(IndexerError::InvalidInput("opening balance cannot be zero"));
            }
            let asset = proj.spec.source_asset.clone();
            post_pair(
                store,
                ev,
                &asset,
                Bucket::Free,
                Bucket::Opening,
                *amount,
                "opening",
            )?;
            append_audit_event(
                store,
                AuditSpec {
                    org_id: &ev.org_id,
                    treasury_id: &ev.treasury_id,
                    actor: "INDEXER",
                    kind: "balance.opening",
                    evidence_id: &ev.evidence_id,
                    trace_id: &ev.subject_id,
                    occurred_at: &ev.observed_at,
                },
            )?;
            maybe_enqueue_outbox(store, ev, now_rfc3339)?;
            Ok(ApplyStep::Applied)
        }
        ObserveFact::ProposalDraft => {
            if proj.proposal == ProposalStage::Draft {
                return Ok(ApplyStep::Duplicate);
            }
            if proj.proposal != ProposalStage::None {
                return Ok(ApplyStep::Conflict("PROPOSAL_STATE_CONFLICT"));
            }
            store
                .intents
                .get_mut(&ev.subject_id)
                .expect("checked")
                .proposal = ProposalStage::Draft;
            push_transition(
                store,
                ev,
                Machine::Proposal,
                "NONE",
                "DRAFT",
                "MEMBER",
                "orbitra.proposal.draft.v1",
            )?;
            maybe_enqueue_outbox(store, ev, now_rfc3339)?;
            Ok(ApplyStep::Applied)
        }
        ObserveFact::ProposalDenied => match proj.proposal {
            ProposalStage::None => Ok(ApplyStep::Defer),
            ProposalStage::Draft => {
                store
                    .intents
                    .get_mut(&ev.subject_id)
                    .expect("checked")
                    .proposal = ProposalStage::Denied;
                push_transition(
                    store,
                    ev,
                    Machine::Proposal,
                    "DRAFT",
                    "DENIED",
                    "ENGINE",
                    "orbitra.proposal.denied.v1",
                )?;
                Ok(ApplyStep::Applied)
            }
            ProposalStage::Denied => Ok(ApplyStep::Duplicate),
            _ => Ok(ApplyStep::Conflict("PROPOSAL_DENY_CONFLICT")),
        },
        ObserveFact::ProposalAwaitingApproval => match proj.proposal {
            ProposalStage::None => Ok(ApplyStep::Defer),
            ProposalStage::Draft => {
                store
                    .intents
                    .get_mut(&ev.subject_id)
                    .expect("checked")
                    .proposal = ProposalStage::AwaitingApproval;
                push_transition(
                    store,
                    ev,
                    Machine::Proposal,
                    "DRAFT",
                    "AWAITING_APPROVAL",
                    "ENGINE",
                    "orbitra.proposal.awaiting_approval.v1",
                )?;
                Ok(ApplyStep::Applied)
            }
            ProposalStage::AwaitingApproval => Ok(ApplyStep::Duplicate),
            _ => Ok(ApplyStep::Conflict("PROPOSAL_EVAL_CONFLICT")),
        },
        ObserveFact::ProposalAuthorized => match proj.proposal {
            ProposalStage::None | ProposalStage::Draft => Ok(ApplyStep::Defer),
            ProposalStage::AwaitingApproval => {
                store
                    .intents
                    .get_mut(&ev.subject_id)
                    .expect("checked")
                    .proposal = ProposalStage::Authorized;
                push_transition(
                    store,
                    ev,
                    Machine::Proposal,
                    "AWAITING_APPROVAL",
                    "AUTHORIZED",
                    "ADMIN",
                    "orbitra.proposal.authorized.v1",
                )?;
                Ok(ApplyStep::Applied)
            }
            ProposalStage::Authorized => Ok(ApplyStep::Duplicate),
            _ => Ok(ApplyStep::Conflict("PROPOSAL_AUTH_CONFLICT")),
        },
        ObserveFact::ProposalCancelled => {
            // Prepared waits for the on-chain release, then the deferred cancel applies.
            if proj.source == Some(AttemptState::Prepared) && proj.may_still_execute() {
                return Ok(ApplyStep::Defer);
            }
            if proj.may_still_execute() {
                return Ok(ApplyStep::Conflict("CANCEL_AFTER_DISPATCH"));
            }
            match proj.proposal {
                ProposalStage::None => Ok(ApplyStep::Defer),
                ProposalStage::Cancelled | ProposalStage::Expired => Ok(ApplyStep::Duplicate),
                ProposalStage::Draft
                | ProposalStage::AwaitingApproval
                | ProposalStage::Authorized => {
                    let prior = proposal_label(proj.proposal);
                    let need_release = proj.reservation == Some(ReservationState::Held);
                    {
                        let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                        p.proposal = ProposalStage::Cancelled;
                        if need_release {
                            p.reservation = Some(ReservationState::Released);
                        }
                    }
                    push_transition(
                        store,
                        ev,
                        Machine::Proposal,
                        prior,
                        "CANCELLED",
                        "HUMAN",
                        "orbitra.proposal.cancelled.v1",
                    )?;
                    if need_release {
                        push_transition(
                            store,
                            ev,
                            Machine::Reservation,
                            "HELD",
                            "RELEASED",
                            "CONTRACT",
                            "orbitra.reservation.released.v1",
                        )?;
                        post_pair(
                            store,
                            ev,
                            &proj.spec.source_asset,
                            Bucket::Free,
                            Bucket::Held,
                            proj.spec.gross,
                            "reserve_release",
                        )?;
                    }
                    Ok(ApplyStep::Applied)
                }
                _ => Ok(ApplyStep::Conflict("PROPOSAL_CANCEL_CONFLICT")),
            }
        }
        ObserveFact::ProposalExpired | ObserveFact::SourceLapsed => {
            if matches!(ev.fact, ObserveFact::SourceLapsed) {
                // Assisted only: a contract hold is released by the contract alone.
                if !proj.spec.assisted_funding || proj.reservation.is_some() {
                    return Ok(ApplyStep::Conflict("SOURCE_LAPSE_CONFLICT"));
                }
                match proj.source {
                    Some(AttemptState::Prepared) => {
                        store
                            .intents
                            .get_mut(&ev.subject_id)
                            .expect("checked")
                            .source = None;
                    }
                    None if proj.proposal == ProposalStage::Expired => {
                        return Ok(ApplyStep::Duplicate)
                    }
                    None => return Ok(ApplyStep::Defer),
                    _ => return Ok(ApplyStep::Conflict("SOURCE_LAPSE_CONFLICT")),
                }
            } else if proj.may_still_execute() {
                return Ok(ApplyStep::Defer);
            }
            match proj.proposal {
                ProposalStage::None => Ok(ApplyStep::Defer),
                ProposalStage::Cancelled | ProposalStage::Expired => Ok(ApplyStep::Duplicate),
                ProposalStage::Draft
                | ProposalStage::AwaitingApproval
                | ProposalStage::Authorized => {
                    let prior = proposal_label(proj.proposal);
                    let need_release = proj.reservation == Some(ReservationState::Held);
                    {
                        let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                        p.proposal = ProposalStage::Expired;
                        if need_release {
                            p.reservation = Some(ReservationState::Released);
                        }
                    }
                    push_transition(
                        store,
                        ev,
                        Machine::Proposal,
                        prior,
                        "EXPIRED",
                        "CLOCK",
                        "orbitra.proposal.expired.v1",
                    )?;
                    if need_release {
                        push_transition(
                            store,
                            ev,
                            Machine::Reservation,
                            "HELD",
                            "RELEASED",
                            "CONTRACT",
                            "orbitra.reservation.released.v1",
                        )?;
                        post_pair(
                            store,
                            ev,
                            &proj.spec.source_asset,
                            Bucket::Free,
                            Bucket::Held,
                            proj.spec.gross,
                            "reserve_release",
                        )?;
                    }
                    Ok(ApplyStep::Applied)
                }
                _ => Ok(ApplyStep::Conflict("PROPOSAL_EXPIRE_CONFLICT")),
            }
        }
        ObserveFact::ReservationHeld => {
            if proj.spec.assisted_funding {
                return Ok(ApplyStep::Conflict("RESERVATION_ON_ASSISTED_FUNDING"));
            }
            match (proj.proposal, proj.reservation.clone()) {
                (
                    ProposalStage::None | ProposalStage::Draft | ProposalStage::AwaitingApproval,
                    _,
                ) => Ok(ApplyStep::Defer),
                (ProposalStage::Authorized, None) => {
                    store
                        .intents
                        .get_mut(&ev.subject_id)
                        .expect("checked")
                        .reservation = Some(ReservationState::Held);
                    push_transition(
                        store,
                        ev,
                        Machine::Reservation,
                        "NONE",
                        "HELD",
                        "CONTRACT",
                        "orbitra.reservation.held.v1",
                    )?;
                    post_pair(
                        store,
                        ev,
                        &proj.spec.source_asset,
                        Bucket::Held,
                        Bucket::Free,
                        proj.spec.gross,
                        "reserve_hold",
                    )?;
                    Ok(ApplyStep::Applied)
                }
                (_, Some(ReservationState::Held)) => Ok(ApplyStep::Duplicate),
                _ => Ok(ApplyStep::Conflict("RESERVATION_CONFLICT")),
            }
        }
        ObserveFact::ReservationReleased => match proj.reservation {
            None => Ok(ApplyStep::Defer),
            Some(ReservationState::Held) => {
                if proj.source == Some(AttemptState::Finalized)
                    || proj.proposal == ProposalStage::Dispatched
                {
                    return Ok(ApplyStep::Conflict("RELEASE_AFTER_FINALIZED"));
                }
                if matches!(
                    proj.source,
                    Some(AttemptState::SubmissionUnknown | AttemptState::Submitted)
                ) {
                    return Ok(ApplyStep::Defer);
                }
                store
                    .intents
                    .get_mut(&ev.subject_id)
                    .expect("checked")
                    .reservation = Some(ReservationState::Released);
                push_transition(
                    store,
                    ev,
                    Machine::Reservation,
                    "HELD",
                    "RELEASED",
                    "CONTRACT",
                    "orbitra.reservation.released.v1",
                )?;
                post_pair(
                    store,
                    ev,
                    &proj.spec.source_asset,
                    Bucket::Free,
                    Bucket::Held,
                    proj.spec.gross,
                    "reserve_release",
                )?;
                Ok(ApplyStep::Applied)
            }
            Some(ReservationState::Released) => Ok(ApplyStep::Duplicate),
            Some(ReservationState::Used) => Ok(ApplyStep::Conflict("RELEASE_AFTER_USE")),
        },
        ObserveFact::SourcePrepared => {
            if matches!(
                proj.proposal,
                ProposalStage::None | ProposalStage::Draft | ProposalStage::AwaitingApproval
            ) {
                return Ok(ApplyStep::Defer);
            }
            if proj.proposal != ProposalStage::Authorized {
                return Ok(ApplyStep::Conflict("PREPARE_INVALID_PROPOSAL_STATE"));
            }
            if !proj.spec.assisted_funding && proj.reservation != Some(ReservationState::Held) {
                return match proj.reservation {
                    None => Ok(ApplyStep::Defer),
                    _ => Ok(ApplyStep::Conflict("PREPARE_WITHOUT_HOLD")),
                };
            }
            match proj.source {
                None => {
                    store
                        .intents
                        .get_mut(&ev.subject_id)
                        .expect("checked")
                        .source = Some(AttemptState::Prepared);
                    push_transition(
                        store,
                        ev,
                        Machine::Source,
                        "NONE",
                        "PREPARED",
                        "OPERATOR",
                        "orbitra.source.prepared.v1",
                    )?;
                    Ok(ApplyStep::Applied)
                }
                Some(AttemptState::Prepared) => Ok(ApplyStep::Duplicate),
                _ => Ok(ApplyStep::Conflict("SOURCE_PREPARE_CONFLICT")),
            }
        }
        ObserveFact::SourceBroadcastLeased => match proj.source {
            None => Ok(ApplyStep::Defer),
            Some(AttemptState::Prepared) => {
                store
                    .intents
                    .get_mut(&ev.subject_id)
                    .expect("checked")
                    .source = Some(AttemptState::SubmissionUnknown);
                push_transition(
                    store,
                    ev,
                    Machine::Source,
                    "PREPARED",
                    "SUBMISSION_UNKNOWN",
                    "OPERATOR",
                    "orbitra.source.submission_unknown.v1",
                )?;
                maybe_enqueue_outbox(store, ev, now_rfc3339)?;
                Ok(ApplyStep::Applied)
            }
            Some(AttemptState::SubmissionUnknown) => Ok(ApplyStep::Duplicate),
            _ => Ok(ApplyStep::Conflict("SOURCE_UNKNOWN_CONFLICT")),
        },
        ObserveFact::DeliveryDelayed => match proj.delivery {
            DeliveryStage::None => Ok(ApplyStep::Defer),
            DeliveryStage::Pending => {
                let Some(finalized_at) = proj.source_finalized_at else {
                    return Ok(ApplyStep::Defer);
                };
                let eff_ts = parse_rfc3339_utc_seconds(&ev.effective_at)?;
                if eff_ts < finalized_at.saturating_add(DELIVERY_DELAY_SECS) {
                    return Ok(ApplyStep::Defer);
                }
                store
                    .intents
                    .get_mut(&ev.subject_id)
                    .expect("checked")
                    .delivery = DeliveryStage::Delayed;
                push_transition(
                    store,
                    ev,
                    Machine::Delivery,
                    "PENDING",
                    "DELAYED",
                    "CLOCK",
                    "orbitra.delivery.delayed.v1",
                )?;
                Ok(ApplyStep::Applied)
            }
            DeliveryStage::Delayed | DeliveryStage::Delivered => Ok(ApplyStep::Duplicate),
        },
        ObserveFact::ReceiptReconciled { actual, fee } => {
            if proj.receipt != ReceiptStage::Disputed {
                return Ok(ApplyStep::Defer);
            }
            let expected_dest_gross = scale_amount_exact(
                proj.spec.gross,
                proj.spec.source_decimals,
                proj.spec.destination_decimals,
            )?;
            if *actual == 0 || actual.saturating_add(*fee) != expected_dest_gross {
                return Ok(ApplyStep::Conflict("RECONCILIATION_ADJUSTMENT_INVALID"));
            }
            let prev_actual = proj.receipt_actual.unwrap_or(0);
            if *actual > prev_actual {
                let diff_dest = *actual - prev_actual;
                let dest_target = match proj.spec.action_kind {
                    Action::ReferenceDeposit => Bucket::Claim,
                    Action::Transfer => Bucket::Beneficiary,
                };
                post_pair(
                    store,
                    ev,
                    &proj.spec.destination_asset,
                    dest_target,
                    Bucket::Bridge,
                    diff_dest,
                    "reconcile_dest_credit",
                )?;
            }
            {
                let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                p.receipt = ReceiptStage::Received;
                p.receipt_actual = Some(*actual);
                p.receipt_fee = Some(*fee);
                p.reconciliation_required = false;
                p.spend_suppressed = false;
            }
            push_transition(
                store,
                ev,
                Machine::Receipt,
                "DISPUTED",
                "RECEIVED",
                "REVIEW",
                "orbitra.receipt.received.v1",
            )?;
            Ok(ApplyStep::Applied)
        }
        ObserveFact::ActionPending => {
            if proj.spec.action_kind != Action::ReferenceDeposit {
                return Ok(ApplyStep::Conflict("ACTION_ON_TRANSFER_ROUTE"));
            }
            if proj.receipt != ReceiptStage::Received || proj.recovery != Some(ClaimState::Funded) {
                return Ok(ApplyStep::Defer);
            }
            match proj.action {
                ActionStage::None => {
                    store
                        .intents
                        .get_mut(&ev.subject_id)
                        .expect("checked")
                        .action = ActionStage::ActionPending;
                    push_transition(
                        store,
                        ev,
                        Machine::Action,
                        "NONE",
                        "ACTION_PENDING",
                        "INDEXER",
                        "orbitra.action.action_pending.v1",
                    )?;
                    Ok(ApplyStep::Applied)
                }
                _ => Ok(ApplyStep::Duplicate),
            }
        }
        ObserveFact::ActionFailed { attempt, code } => {
            if proj.spec.action_kind != Action::ReferenceDeposit {
                return Ok(ApplyStep::Conflict("ACTION_ON_TRANSFER_ROUTE"));
            }
            if *code != 15 {
                return Ok(ApplyStep::Conflict("UNEXPECTED_ACTION_REJECTION_CODE"));
            }
            if *attempt <= proj.last_attempt {
                return Ok(ApplyStep::Duplicate);
            }
            if *attempt != proj.last_attempt + 1 {
                return Ok(ApplyStep::Defer);
            }
            match proj.action {
                ActionStage::None => Ok(ApplyStep::Defer),
                ActionStage::ActionPending | ActionStage::RetryPending => {
                    let prior = if proj.action == ActionStage::ActionPending {
                        "ACTION_PENDING"
                    } else {
                        "RETRY_PENDING"
                    };
                    let was_funded = proj.recovery == Some(ClaimState::Funded);
                    {
                        let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                        p.action = ActionStage::ActionFailed;
                        p.last_attempt = *attempt;
                        p.retry_overlay_attempt = None;
                        if was_funded {
                            p.recovery = Some(ClaimState::Recoverable);
                        }
                    }
                    push_transition(
                        store,
                        ev,
                        Machine::Action,
                        prior,
                        "ACTION_FAILED",
                        "BENEFICIARY",
                        "orbitra.action.action_failed.v1",
                    )?;
                    if was_funded {
                        push_transition(
                            store,
                            ev,
                            Machine::Recovery,
                            "FUNDED",
                            "RECOVERABLE",
                            "VAULT",
                            "orbitra.recovery.recoverable.v1",
                        )?;
                    }
                    maybe_enqueue_outbox(store, ev, now_rfc3339)?;
                    Ok(ApplyStep::Applied)
                }
                ActionStage::ActionFailed => Ok(ApplyStep::Duplicate),
                ActionStage::Completed | ActionStage::Abandoned => {
                    Ok(ApplyStep::Conflict("ACTION_TERMINAL_CONFLICT"))
                }
            }
        }
        ObserveFact::RetryRequested { attempt } => {
            if proj.spec.action_kind != Action::ReferenceDeposit {
                return Ok(ApplyStep::Conflict("ACTION_ON_TRANSFER_ROUTE"));
            }
            if *attempt <= proj.last_attempt {
                return Ok(ApplyStep::Duplicate);
            }
            if *attempt != proj.last_attempt + 1 {
                return Ok(ApplyStep::Defer);
            }
            match proj.action {
                ActionStage::None | ActionStage::ActionPending => Ok(ApplyStep::Defer),
                ActionStage::ActionFailed => {
                    if proj.recovery != Some(ClaimState::Recoverable) {
                        return Ok(ApplyStep::Conflict("RETRY_WITHOUT_OPEN_CLAIM"));
                    }
                    {
                        let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                        p.action = ActionStage::RetryPending;
                        p.retry_overlay_attempt = Some(*attempt);
                    }
                    push_transition(
                        store,
                        ev,
                        Machine::Action,
                        "ACTION_FAILED",
                        "RETRY_PENDING",
                        "BENEFICIARY",
                        "orbitra.action.retry_pending.v1",
                    )?;
                    Ok(ApplyStep::Applied)
                }
                ActionStage::RetryPending => Ok(ApplyStep::Duplicate),
                ActionStage::Completed | ActionStage::Abandoned => {
                    Ok(ApplyStep::Conflict("RETRY_AFTER_TERMINAL_CLAIM"))
                }
            }
        }
        ObserveFact::ActionCompleted { attempt, net } => {
            if proj.spec.action_kind != Action::ReferenceDeposit {
                return Ok(ApplyStep::Conflict("ACTION_ON_TRANSFER_ROUTE"));
            }
            if proj.recovery == Some(ClaimState::Reclaimed) || proj.action == ActionStage::Abandoned
            {
                return Ok(ApplyStep::Conflict("CLAIM_ALREADY_RECLAIMED"));
            }
            if proj.action == ActionStage::Completed && proj.recovery == Some(ClaimState::Spent) {
                if proj.receipt_actual == Some(*net) {
                    return Ok(ApplyStep::Duplicate);
                }
                return Ok(ApplyStep::Conflict("COMPLETION_AMOUNT_CONFLICT"));
            }
            if proj.receipt != ReceiptStage::Received
                || !matches!(
                    proj.recovery,
                    Some(ClaimState::Funded | ClaimState::Recoverable)
                )
            {
                return Ok(ApplyStep::Defer);
            }
            if *attempt != proj.last_attempt + 1 {
                return Ok(ApplyStep::Defer);
            }
            if proj.receipt_actual != Some(*net) {
                return Ok(ApplyStep::Conflict("DEPOSIT_NET_MISMATCH"));
            }
            let action_prior = match proj.action {
                ActionStage::ActionPending => "ACTION_PENDING",
                ActionStage::RetryPending => "RETRY_PENDING",
                ActionStage::ActionFailed => {
                    push_transition(
                        store,
                        ev,
                        Machine::Action,
                        "ACTION_FAILED",
                        "RETRY_PENDING",
                        "BENEFICIARY",
                        "orbitra.action.retry_pending.v1",
                    )?;
                    "RETRY_PENDING"
                }
                ActionStage::None => return Ok(ApplyStep::Defer),
                ActionStage::Completed | ActionStage::Abandoned => unreachable!(),
            };
            let rec_prior = if proj.recovery == Some(ClaimState::Funded) {
                "FUNDED"
            } else {
                "RECOVERABLE"
            };
            {
                let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                p.action = ActionStage::Completed;
                p.recovery = Some(ClaimState::Spent);
                p.last_attempt = *attempt;
                p.retry_overlay_attempt = None;
            }
            push_transition(
                store,
                ev,
                Machine::Action,
                action_prior,
                "COMPLETED",
                "BENEFICIARY",
                "orbitra.action.completed.v1",
            )?;
            push_transition(
                store,
                ev,
                Machine::Recovery,
                rec_prior,
                "SPENT",
                "VAULT",
                "orbitra.recovery.spent.v1",
            )?;
            post_pair(
                store,
                ev,
                &proj.spec.destination_asset,
                Bucket::Deposit,
                Bucket::Claim,
                *net,
                "claim_deposit",
            )?;
            maybe_enqueue_outbox(store, ev, now_rfc3339)?;
            Ok(ApplyStep::Applied)
        }
        ObserveFact::RecoveryFunded { net, funded_at } => {
            if proj.spec.action_kind != Action::ReferenceDeposit {
                return Ok(ApplyStep::Conflict("RECOVERY_ON_TRANSFER_ROUTE"));
            }
            if proj.receipt != ReceiptStage::Received {
                return Ok(ApplyStep::Defer);
            }
            if proj.recovery.is_some() {
                return Ok(ApplyStep::Duplicate);
            }
            if proj.receipt_actual != Some(*net) {
                return Ok(ApplyStep::Conflict("VAULT_FUND_AMOUNT_MISMATCH"));
            }
            let funded_secs = parse_rfc3339_utc_seconds(funded_at)?;
            {
                let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                p.recovery = Some(ClaimState::Funded);
                p.funded_at = Some(funded_secs);
            }
            push_transition(
                store,
                ev,
                Machine::Recovery,
                "NONE",
                "FUNDED",
                "VAULT",
                "orbitra.recovery.funded.v1",
            )?;
            Ok(ApplyStep::Applied)
        }
        ObserveFact::RecoveryTimeout => {
            if proj.spec.action_kind != Action::ReferenceDeposit {
                return Ok(ApplyStep::Conflict("RECOVERY_ON_TRANSFER_ROUTE"));
            }
            match proj.recovery {
                None => Ok(ApplyStep::Defer),
                Some(ClaimState::Funded) => {
                    let Some(funded_at) = proj.funded_at else {
                        return Ok(ApplyStep::Defer);
                    };
                    let eff_ts = parse_rfc3339_utc_seconds(&ev.effective_at)?;
                    if eff_ts < funded_at.saturating_add(RECOVERY_TIMEOUT_SECS) {
                        return Ok(ApplyStep::Defer);
                    }
                    store
                        .intents
                        .get_mut(&ev.subject_id)
                        .expect("checked")
                        .recovery = Some(ClaimState::Recoverable);
                    push_transition(
                        store,
                        ev,
                        Machine::Recovery,
                        "FUNDED",
                        "RECOVERABLE",
                        "VAULT",
                        "orbitra.recovery.recoverable.v1",
                    )?;
                    Ok(ApplyStep::Applied)
                }
                _ => Ok(ApplyStep::Duplicate),
            }
        }
        ObserveFact::RecoveryReclaimed { beneficiary, net } => {
            if proj.spec.action_kind != Action::ReferenceDeposit {
                return Ok(ApplyStep::Conflict("RECLAIM_ON_TRANSFER_ROUTE"));
            }
            if beneficiary != &proj.spec.beneficiary {
                return Ok(ApplyStep::Conflict("RECLAIM_BENEFICIARY_MISMATCH"));
            }
            if proj.recovery == Some(ClaimState::Spent) || proj.action == ActionStage::Completed {
                return Ok(ApplyStep::Conflict("RECLAIM_AFTER_SPENT"));
            }
            if proj.recovery == Some(ClaimState::Reclaimed) {
                return Ok(ApplyStep::Duplicate);
            }
            if proj.receipt != ReceiptStage::Received || proj.recovery.is_none() {
                return Ok(ApplyStep::Defer);
            }
            if proj.receipt_actual != Some(*net) {
                return Ok(ApplyStep::Conflict("RECLAIM_AMOUNT_MISMATCH"));
            }
            if proj.recovery == Some(ClaimState::Funded) {
                let Some(funded_at) = proj.funded_at else {
                    return Ok(ApplyStep::Defer);
                };
                let eff_ts = parse_rfc3339_utc_seconds(&ev.effective_at)?;
                if eff_ts < funded_at.saturating_add(RECOVERY_TIMEOUT_SECS) {
                    return Ok(ApplyStep::Conflict("RECLAIM_BEFORE_ELIGIBLE"));
                }
                store
                    .intents
                    .get_mut(&ev.subject_id)
                    .expect("checked")
                    .recovery = Some(ClaimState::Recoverable);
                push_transition(
                    store,
                    ev,
                    Machine::Recovery,
                    "FUNDED",
                    "RECOVERABLE",
                    "VAULT",
                    "orbitra.recovery.recoverable.v1",
                )?;
            }
            let abandon_prior = match proj.action {
                ActionStage::ActionPending => Some("ACTION_PENDING"),
                ActionStage::ActionFailed => Some("ACTION_FAILED"),
                ActionStage::RetryPending => Some("RETRY_PENDING"),
                _ => None,
            };
            {
                let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                p.recovery = Some(ClaimState::Reclaimed);
                p.retry_overlay_attempt = None;
                if abandon_prior.is_some() {
                    p.action = ActionStage::Abandoned;
                }
            }
            push_transition(
                store,
                ev,
                Machine::Recovery,
                "RECOVERABLE",
                "RECLAIMED",
                "BENEFICIARY",
                "orbitra.recovery.reclaimed.v1",
            )?;
            if let Some(prior) = abandon_prior {
                push_transition(
                    store,
                    ev,
                    Machine::Action,
                    prior,
                    "ABANDONED",
                    "BENEFICIARY",
                    "orbitra.action.abandoned.v1",
                )?;
            }
            post_pair(
                store,
                ev,
                &proj.spec.destination_asset,
                Bucket::Beneficiary,
                Bucket::Claim,
                *net,
                "claim_reclaim",
            )?;
            maybe_enqueue_outbox(store, ev, now_rfc3339)?;
            Ok(ApplyStep::Applied)
        }
        ObserveFact::Rail(rail_fact) => apply_rail_fact(store, ev, &proj, rail_fact, now_rfc3339),
    }
}

fn apply_rail_fact(
    store: &mut IndexerStore,
    ev: &ObserveEvent,
    proj: &IntentProjection,
    rail_fact: &RailFact,
    now_rfc3339: &str,
) -> Result<ApplyStep, IndexerError> {
    match rail_fact {
        RailFact::Source(tx) => {
            if tx.org_id != proj.spec.org_id {
                return Err(IndexerError::TenantMismatch);
            }
            let tx_fee = parse_canonical_amount(&tx.fee)?;
            match tx.result {
                Outcome::Unknown => match proj.source {
                    None => Ok(ApplyStep::Defer),
                    Some(AttemptState::Prepared) => {
                        store
                            .intents
                            .get_mut(&ev.subject_id)
                            .expect("checked")
                            .source = Some(AttemptState::SubmissionUnknown);
                        push_transition(
                            store,
                            ev,
                            Machine::Source,
                            "PREPARED",
                            "SUBMISSION_UNKNOWN",
                            "OPERATOR",
                            "orbitra.source.submission_unknown.v1",
                        )?;
                        maybe_enqueue_outbox(store, ev, now_rfc3339)?;
                        Ok(ApplyStep::Applied)
                    }
                    Some(AttemptState::SubmissionUnknown) => Ok(ApplyStep::Duplicate),
                    _ => Ok(ApplyStep::Conflict("SOURCE_UNKNOWN_CONFLICT")),
                },
                Outcome::Pending => match proj.source {
                    None | Some(AttemptState::Prepared) => Ok(ApplyStep::Defer),
                    Some(AttemptState::SubmissionUnknown) => {
                        {
                            let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                            p.source = Some(AttemptState::Submitted);
                            p.source_tx_hash = Some(tx.tx_hash.clone());
                        }
                        push_transition(
                            store,
                            ev,
                            Machine::Source,
                            "SUBMISSION_UNKNOWN",
                            "SUBMITTED",
                            "INDEXER",
                            "orbitra.source.submitted.v1",
                        )?;
                        maybe_enqueue_outbox(store, ev, now_rfc3339)?;
                        Ok(ApplyStep::Applied)
                    }
                    Some(AttemptState::Submitted | AttemptState::Finalized) => {
                        if proj.source_tx_hash.as_ref() == Some(&tx.tx_hash) {
                            Ok(ApplyStep::Duplicate)
                        } else {
                            Ok(ApplyStep::Conflict("SOURCE_TX_CONFLICT"))
                        }
                    }
                    Some(AttemptState::FailedSource) => {
                        Ok(ApplyStep::Conflict("SOURCE_FINALITY_CONFLICT"))
                    }
                },
                Outcome::Failed => match proj.source {
                    None | Some(AttemptState::Prepared) => Ok(ApplyStep::Defer),
                    Some(AttemptState::SubmissionUnknown | AttemptState::Submitted) => {
                        let prior = if proj.source == Some(AttemptState::Submitted) {
                            "SUBMITTED"
                        } else {
                            "SUBMISSION_UNKNOWN"
                        };
                        {
                            let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                            p.source = Some(AttemptState::FailedSource);
                            p.source_tx_hash = Some(tx.tx_hash.clone());
                        }
                        push_transition(
                            store,
                            ev,
                            Machine::Source,
                            prior,
                            "FAILED_SOURCE",
                            "INDEXER",
                            "orbitra.source.failed_source.v1",
                        )?;
                        if tx_fee > 0 {
                            post_pair(
                                store,
                                ev,
                                &tx.fee_asset,
                                Bucket::Fees,
                                Bucket::Free,
                                tx_fee,
                                "source_native_fee",
                            )?;
                        }
                        Ok(ApplyStep::Applied)
                    }
                    Some(AttemptState::FailedSource) => Ok(ApplyStep::Duplicate),
                    Some(AttemptState::Finalized) => {
                        Ok(ApplyStep::Conflict("SOURCE_FINALITY_CONFLICT"))
                    }
                },
                Outcome::Confirmed => {
                    if matches!(
                        proj.proposal,
                        ProposalStage::Denied | ProposalStage::Cancelled | ProposalStage::Expired
                    ) || proj.reservation == Some(ReservationState::Released)
                    {
                        return Ok(ApplyStep::Conflict("UNAUTHORIZED_SOURCE_DEBIT"));
                    }
                    if proj.proposal != ProposalStage::Authorized
                        && proj.proposal != ProposalStage::Dispatched
                    {
                        return Ok(ApplyStep::Defer);
                    }
                    if !proj.spec.assisted_funding
                        && proj.reservation != Some(ReservationState::Held)
                        && proj.reservation != Some(ReservationState::Used)
                    {
                        return match proj.reservation {
                            None => Ok(ApplyStep::Defer),
                            _ => Ok(ApplyStep::Conflict("DEBIT_RESERVATION_CONFLICT")),
                        };
                    }
                    match proj.source {
                        None => Ok(ApplyStep::Defer),
                        Some(
                            AttemptState::Prepared
                            | AttemptState::SubmissionUnknown
                            | AttemptState::Submitted,
                        ) => {
                            let prior_source = match proj.source {
                                Some(AttemptState::Prepared) => "PREPARED",
                                Some(AttemptState::SubmissionUnknown) => "SUBMISSION_UNKNOWN",
                                Some(AttemptState::Submitted) => "SUBMITTED",
                                _ => unreachable!(),
                            };
                            let finalized_secs = parse_rfc3339_utc_seconds(&tx.observed_at)?;
                            let had_hold = proj.reservation == Some(ReservationState::Held);
                            {
                                let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                                p.proposal = ProposalStage::Dispatched;
                                p.source = Some(AttemptState::Finalized);
                                p.source_tx_hash = Some(tx.tx_hash.clone());
                                p.source_finalized_at = Some(finalized_secs);
                                p.delivery = DeliveryStage::Pending;
                                if had_hold {
                                    p.reservation = Some(ReservationState::Used);
                                }
                            }
                            push_transition(
                                store,
                                ev,
                                Machine::Proposal,
                                "AUTHORIZED",
                                "DISPATCHED",
                                "CHAIN",
                                "orbitra.proposal.dispatched.v1",
                            )?;
                            let origin_bucket = if had_hold {
                                push_transition(
                                    store,
                                    ev,
                                    Machine::Reservation,
                                    "HELD",
                                    "USED",
                                    "CONTRACT",
                                    "orbitra.reservation.used.v1",
                                )?;
                                Bucket::Held
                            } else {
                                Bucket::Free
                            };
                            push_transition(
                                store,
                                ev,
                                Machine::Source,
                                prior_source,
                                "FINALIZED",
                                "INDEXER",
                                "orbitra.source.finalized.v1",
                            )?;
                            push_transition(
                                store,
                                ev,
                                Machine::Delivery,
                                "NONE",
                                "PENDING",
                                "INDEXER",
                                "orbitra.delivery.pending.v1",
                            )?;
                            post_pair(
                                store,
                                ev,
                                &proj.spec.source_asset,
                                Bucket::Transit,
                                origin_bucket,
                                proj.spec.gross,
                                "source_transit",
                            )?;
                            if tx_fee > 0 {
                                post_pair(
                                    store,
                                    ev,
                                    &tx.fee_asset,
                                    Bucket::Fees,
                                    Bucket::Free,
                                    tx_fee,
                                    "source_native_fee",
                                )?;
                            }
                            append_audit_event(
                                store,
                                AuditSpec {
                                    org_id: &ev.org_id,
                                    treasury_id: &ev.treasury_id,
                                    actor: "INDEXER",
                                    kind: "source.finalized",
                                    evidence_id: &ev.evidence_id,
                                    trace_id: &ev.subject_id,
                                    occurred_at: &ev.observed_at,
                                },
                            )?;
                            maybe_enqueue_outbox(store, ev, now_rfc3339)?;
                            Ok(ApplyStep::Applied)
                        }
                        Some(AttemptState::Finalized) => {
                            if proj.source_tx_hash.as_ref() == Some(&tx.tx_hash) {
                                Ok(ApplyStep::Duplicate)
                            } else {
                                Ok(ApplyStep::Conflict("SOURCE_DOUBLE_FINALIZED"))
                            }
                        }
                        Some(AttemptState::FailedSource) => {
                            Ok(ApplyStep::Conflict("SOURCE_FINALITY_CONFLICT"))
                        }
                    }
                }
            }
        }
        RailFact::Message(msg, meta) => {
            if msg.org_id != proj.spec.org_id {
                return Err(IndexerError::TenantMismatch);
            }
            if msg.intent_id != proj.spec.intent_id {
                return Err(IndexerError::SubjectMismatch);
            }
            if msg.route != proj.spec.route || !metadata_matches_route(&proj.spec.route, meta) {
                return Ok(ApplyStep::Conflict("ROUTE_METADATA_MISMATCH"));
            }
            if let (Some(pk), Some(ph)) = (&proj.message_key, &proj.message_payload_hash) {
                if pk != &msg.message_key || ph != &msg.payload_hash {
                    return Ok(ApplyStep::Conflict("PROVIDER_MESSAGE_CONFLICT"));
                }
            }
            match msg.outcome {
                Outcome::Pending => match proj.delivery {
                    DeliveryStage::None => Ok(ApplyStep::Defer),
                    _ => {
                        let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                        p.message_key = Some(msg.message_key.clone());
                        p.message_payload_hash = Some(msg.payload_hash.clone());
                        Ok(ApplyStep::Duplicate)
                    }
                },
                Outcome::Confirmed => match proj.delivery {
                    DeliveryStage::None => Ok(ApplyStep::Defer),
                    DeliveryStage::Pending | DeliveryStage::Delayed => {
                        let prior = if proj.delivery == DeliveryStage::Pending {
                            "PENDING"
                        } else {
                            "DELAYED"
                        };
                        {
                            let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                            p.delivery = DeliveryStage::Delivered;
                            p.message_key = Some(msg.message_key.clone());
                            p.message_payload_hash = Some(msg.payload_hash.clone());
                        }
                        push_transition(
                            store,
                            ev,
                            Machine::Delivery,
                            prior,
                            "DELIVERED",
                            "INDEXER",
                            "orbitra.delivery.delivered.v1",
                        )?;
                        maybe_enqueue_outbox(store, ev, now_rfc3339)?;
                        Ok(ApplyStep::Applied)
                    }
                    DeliveryStage::Delivered => Ok(ApplyStep::Duplicate),
                },
                Outcome::Failed | Outcome::Unknown => {
                    Ok(ApplyStep::Conflict("PROVIDER_DELIVERY_FAILURE"))
                }
            }
        }
        RailFact::Credit(receipt) => {
            if receipt.org_id != proj.spec.org_id {
                return Err(IndexerError::TenantMismatch);
            }
            if receipt.intent_id != proj.spec.intent_id {
                return Err(IndexerError::SubjectMismatch);
            }
            if proj.delivery != DeliveryStage::Delivered
                || proj.source != Some(AttemptState::Finalized)
            {
                return Ok(ApplyStep::Defer);
            }
            let actual = parse_canonical_amount(&receipt.actual)?;
            let fee = parse_canonical_amount(&receipt.fee)?;
            if actual == 0 {
                return Err(IndexerError::InvalidInput("receipt actual cannot be zero"));
            }
            if proj.receipt == ReceiptStage::Received {
                if proj.receipt_actual == Some(actual) && proj.receipt_fee == Some(fee) {
                    return Ok(ApplyStep::Duplicate);
                }
                return Ok(ApplyStep::Conflict("CONTRADICTORY_RECEIPT"));
            }
            let expected_dest_gross = scale_amount_exact(
                proj.spec.gross,
                proj.spec.source_decimals,
                proj.spec.destination_decimals,
            )?;
            let observed_dest_total = actual
                .checked_add(fee)
                .ok_or(IndexerError::Conflict("overflow"))?;
            let fee_in_src = scale_amount_exact(
                fee,
                proj.spec.destination_decimals,
                proj.spec.source_decimals,
            )?;
            let actual_in_src = scale_amount_exact(
                actual,
                proj.spec.destination_decimals,
                proj.spec.source_decimals,
            )?;
            if receipt.asset != proj.spec.destination_asset
                || receipt.beneficiary != proj.spec.beneficiary
                || observed_dest_total != expected_dest_gross
                || actual < proj.spec.minimum
                || fee_in_src > proj.spec.fee_cap
            {
                return Ok(ApplyStep::Conflict("RECEIPT_MISMATCH"));
            }
            {
                let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                p.receipt = ReceiptStage::Received;
                p.receipt_actual = Some(actual);
                p.receipt_fee = Some(fee);
            }
            push_transition(
                store,
                ev,
                Machine::Receipt,
                "NONE",
                "RECEIVED",
                "INDEXER",
                "orbitra.receipt.received.v1",
            )?;
            if fee_in_src > 0 {
                post_pair(
                    store,
                    ev,
                    &proj.spec.source_asset,
                    Bucket::Fees,
                    Bucket::Transit,
                    fee_in_src,
                    "dest_fee",
                )?;
            }
            post_pair(
                store,
                ev,
                &proj.spec.source_asset,
                Bucket::Bridge,
                Bucket::Transit,
                actual_in_src,
                "source_bridge",
            )?;
            match proj.spec.action_kind {
                Action::ReferenceDeposit => {
                    let funded_secs = parse_rfc3339_utc_seconds(&receipt.observed_at)?;
                    {
                        let p = store.intents.get_mut(&ev.subject_id).expect("checked");
                        p.recovery = Some(ClaimState::Funded);
                        p.funded_at = Some(funded_secs);
                        p.action = ActionStage::ActionPending;
                    }
                    push_transition(
                        store,
                        ev,
                        Machine::Recovery,
                        "NONE",
                        "FUNDED",
                        "VAULT",
                        "orbitra.recovery.funded.v1",
                    )?;
                    push_transition(
                        store,
                        ev,
                        Machine::Action,
                        "NONE",
                        "ACTION_PENDING",
                        "INDEXER",
                        "orbitra.action.action_pending.v1",
                    )?;
                    post_pair(
                        store,
                        ev,
                        &proj.spec.destination_asset,
                        Bucket::Claim,
                        Bucket::Bridge,
                        actual,
                        "dest_claim",
                    )?;
                }
                Action::Transfer => {
                    let target = if proj.spec.assisted_funding {
                        Bucket::Free
                    } else {
                        Bucket::Beneficiary
                    };
                    post_pair(
                        store,
                        ev,
                        &proj.spec.destination_asset,
                        target,
                        Bucket::Bridge,
                        actual,
                        "dest_transfer",
                    )?;
                }
            }
            append_audit_event(
                store,
                AuditSpec {
                    org_id: &ev.org_id,
                    treasury_id: &ev.treasury_id,
                    actor: "INDEXER",
                    kind: "receipt.received",
                    evidence_id: &ev.evidence_id,
                    trace_id: &ev.subject_id,
                    occurred_at: &ev.observed_at,
                },
            )?;
            maybe_enqueue_outbox(store, ev, now_rfc3339)?;
            Ok(ApplyStep::Applied)
        }
        RailFact::Dispute(inc) => {
            if inc.org_id != proj.spec.org_id || inc.treasury_id != proj.spec.treasury_id {
                return Err(IndexerError::TenantMismatch);
            }
            record_conflict_incident(store, ev, &inc.code, &mut IngestOutcome::default())?;
            Ok(ApplyStep::Applied)
        }
    }
}

fn replay_deferred(
    store: &mut IndexerStore,
    org_id: &str,
    now_rfc3339: &str,
    out: &mut IngestOutcome,
) -> Result<(), IndexerError> {
    loop {
        if store.deferred.is_empty() {
            break;
        }
        store.deferred.sort_by(|a, b| {
            a.rank
                .cmp(&b.rank)
                .then_with(|| a.event.height.cmp(&b.event.height))
                .then_with(|| a.event.position.cmp(&b.event.position))
                .then_with(|| a.event.observed_at.cmp(&b.event.observed_at))
                .then_with(|| a.event.event_key.cmp(&b.event.event_key))
        });

        let pending = std::mem::take(&mut store.deferred);
        let mut remaining = Vec::with_capacity(pending.len());
        let mut progressed = false;

        for item in pending {
            if item.event.org_id != org_id {
                remaining.push(item);
                continue;
            }
            match try_apply_event(store, &item.event, now_rfc3339)? {
                ApplyStep::Applied => {
                    progressed = true;
                    out.replayed += 1;
                }
                ApplyStep::Duplicate => {
                    out.deduplicated += 1;
                }
                ApplyStep::Defer => {
                    remaining.push(item);
                }
                ApplyStep::Conflict(code) => {
                    record_conflict_incident(store, &item.event, code, out)?;
                    progressed = true;
                }
            }
        }
        store.deferred = remaining;
        if !progressed {
            break;
        }
    }
    Ok(())
}

fn push_transition(
    store: &mut IndexerStore,
    ev: &ObserveEvent,
    machine: Machine,
    prior: &str,
    next: &str,
    actor: &str,
    event_type: &str,
) -> Result<(), IndexerError> {
    let machine_str = machine_label(&machine).to_owned();
    let dk = (
        ev.org_id.clone(),
        ev.subject_id.clone(),
        machine_str.clone(),
        next.to_owned(),
        ev.evidence_id.clone(),
    );
    if store.transition_dedup.contains(&dk) {
        return Ok(());
    }
    let proj = store
        .intents
        .get_mut(&ev.subject_id)
        .ok_or(IndexerError::SubjectMismatch)?;
    proj.revision += 1;
    let rev = proj.revision;
    let rev_s = rev.to_string();
    let tr = Transition {
        id: derive_scoped_uuid(
            b"ORBITRA/TRANSITION/1",
            &[
                &ev.org_id,
                &ev.subject_id,
                &machine_str,
                next,
                &rev_s,
                &ev.evidence_id,
            ],
        ),
        org_id: ev.org_id.clone(),
        subject_id: ev.subject_id.clone(),
        machine,
        prior: prior.to_owned(),
        next: next.to_owned(),
        actor: actor.to_owned(),
        r#type: event_type.to_owned(),
        revision: rev,
        evidence_id: ev.evidence_id.clone(),
        attempt: ev.attempt,
        effective_at: ev.effective_at.clone(),
        observed_at: ev.observed_at.clone(),
    };
    store.transition_dedup.insert(dk);
    store.transitions.push(tr);
    Ok(())
}

fn post_pair(
    store: &mut IndexerStore,
    ev: &ObserveEvent,
    asset: &str,
    debit: Bucket,
    credit: Bucket,
    amount: u128,
    leg: &str,
) -> Result<(), IndexerError> {
    if amount == 0 || debit == credit {
        return Err(IndexerError::InvalidInput("invalid posting pair"));
    }
    let generation = store
        .inbox
        .get(&(
            ev.org_id.clone(),
            network_name(&ev.network).to_owned(),
            ev.event_key.clone(),
        ))
        .map_or(0, |e| e.generation);
    let leg = &if generation == 0 {
        leg.to_owned()
    } else {
        format!("{leg}#g{generation}")
    };
    let posting_key = derive_posting_key(&ev.org_id, &ev.subject_id, leg, &ev.evidence_id);
    let key = (ev.org_id.clone(), posting_key.clone());
    if let Some(existing) = store.ledger_keys.get(&key) {
        if existing.treasury_id == ev.treasury_id
            && existing.asset == asset
            && existing.debit == debit
            && existing.credit == credit
            && existing.amount == amount.to_string()
        {
            return Ok(());
        }
        return Err(IndexerError::Conflict("posting key conflict"));
    }
    let entry = LedgerEntry {
        id: random_entry_id(),
        org_id: ev.org_id.clone(),
        treasury_id: ev.treasury_id.clone(),
        asset: asset.to_owned(),
        debit,
        credit,
        amount: amount.to_string(),
        evidence_id: ev.evidence_id.clone(),
        posting_key,
        occurred_at: ev.effective_at.clone(),
    };
    store.ledger_keys.insert(key, entry.clone());
    store.ledger.push(entry);
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub struct AuditSpec<'a> {
    pub org_id: &'a str,
    pub treasury_id: &'a str,
    pub actor: &'a str,
    pub kind: &'a str,
    pub evidence_id: &'a str,
    pub trace_id: &'a str,
    pub occurred_at: &'a str,
}

pub fn append_audit_event(
    store: &mut IndexerStore,
    spec: AuditSpec<'_>,
) -> Result<AuditEvent, IndexerError> {
    let head_key = (spec.org_id.to_owned(), spec.treasury_id.to_owned());
    let previous = store
        .audit_heads
        .get(&head_key)
        .cloned()
        .unwrap_or_else(|| ZERO_HASH.to_owned());
    let id = derive_scoped_uuid(
        b"ORBITRA/AUDIT_ID/1",
        &[
            spec.org_id,
            spec.treasury_id,
            &previous,
            spec.kind,
            spec.evidence_id,
        ],
    );
    let digest = derive_audit_digest(
        &id,
        spec.org_id,
        spec.treasury_id,
        spec.actor,
        spec.kind,
        spec.evidence_id,
        &previous,
        spec.trace_id,
        spec.occurred_at,
    )?;
    let ev = AuditEvent {
        id,
        org_id: spec.org_id.to_owned(),
        treasury_id: spec.treasury_id.to_owned(),
        actor: spec.actor.to_owned(),
        kind: spec.kind.to_owned(),
        evidence_id: spec.evidence_id.to_owned(),
        previous,
        digest: digest.clone(),
        trace_id: spec.trace_id.to_owned(),
        occurred_at: spec.occurred_at.to_owned(),
    };
    store.audit_heads.insert(head_key, digest);
    store.audit.push(ev.clone());
    Ok(ev)
}

fn maybe_enqueue_outbox(
    store: &mut IndexerStore,
    ev: &ObserveEvent,
    now_rfc3339: &str,
) -> Result<(), IndexerError> {
    let Some(ref topic) = ev.outbox_topic else {
        return Ok(());
    };
    enqueue_outbox_job(
        store,
        &ev.org_id,
        topic,
        &ev.subject_id,
        &ev.evidence_id,
        now_rfc3339,
    )
}

pub fn enqueue_outbox_job(
    store: &mut IndexerStore,
    org_id: &str,
    topic: &str,
    subject_id: &str,
    evidence_id: &str,
    due_at: &str,
) -> Result<(), IndexerError> {
    if !is_allowed_outbox_topic(topic) {
        return Err(IndexerError::InvalidInput("broadcast outbox job forbidden"));
    }
    let dedup = derive_scoped_hash(
        b"ORBITRA/OUTBOX/1",
        &[org_id, topic, subject_id, evidence_id],
    );
    let dk = (org_id.to_owned(), dedup.clone());
    if store.outbox_dedup.contains(&dk) {
        return Ok(());
    }
    let id = derive_scoped_uuid(b"ORBITRA/OUTBOX_ID/1", &[org_id, &dedup]);
    store.outbox_dedup.insert(dk);
    store.outbox_jobs.push(OutboxJob {
        id,
        org_id: org_id.to_owned(),
        topic: topic.to_owned(),
        dedup,
        subject_id: subject_id.to_owned(),
        due_at: due_at.to_owned(),
        lease_until: EPOCH_RFC3339.to_owned(),
        attempts: 0,
        outcome: Outcome::Pending,
    });
    Ok(())
}

// ---- Durable WAL staging & PG17 SQL transaction execution ----

pub fn stage_wal_records(wal_path: &Path, lines: &[String]) -> Result<(), IndexerError> {
    if let Some(parent) = wal_path.parent() {
        fs::create_dir_all(parent).map_err(|e| IndexerError::Io(e.to_string()))?;
    }
    let tmp = wal_path.with_extension("wal.tmp");
    let mut f = fs::File::create(&tmp).map_err(|e| IndexerError::Io(e.to_string()))?;
    for line in lines {
        writeln!(f, "{line}").map_err(|e| IndexerError::Io(e.to_string()))?;
    }
    f.sync_all().map_err(|e| IndexerError::Io(e.to_string()))?;
    fs::rename(&tmp, wal_path).map_err(|e| IndexerError::Io(e.to_string()))?;
    Ok(())
}

pub fn load_wal_records(wal_path: &Path) -> Result<Vec<String>, IndexerError> {
    if !wal_path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(wal_path).map_err(|e| IndexerError::Io(e.to_string()))?;
    Ok(raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

pub fn clear_wal(wal_path: &Path) -> Result<(), IndexerError> {
    if wal_path.exists() {
        fs::remove_file(wal_path).map_err(|e| IndexerError::Io(e.to_string()))?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct PgExec {
    pub container_id: String,
    pub database: String,
}

impl PgExec {
    pub fn new(container_id: impl Into<String>, database: impl Into<String>) -> Self {
        Self {
            container_id: container_id.into(),
            database: database.into(),
        }
    }

    pub fn exec_sql(&self, sql: &str) -> Result<String, IndexerError> {
        let mut child = Command::new("docker")
            .args([
                "exec",
                "-i",
                &self.container_id,
                "psql",
                "-U",
                "postgres",
                "-d",
                &self.database,
                "-v",
                "ON_ERROR_STOP=1",
                "-t",
                "-A",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| IndexerError::Pg(format!("spawn docker exec failed: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(sql.as_bytes())
                .map_err(|e| IndexerError::Pg(format!("write stdin failed: {e}")))?;
        }
        let output = child
            .wait_with_output()
            .map_err(|e| IndexerError::Pg(format!("wait docker exec failed: {e}")))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        } else {
            Err(IndexerError::Pg(
                String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            ))
        }
    }

    pub fn exec_tenant_tx(&self, org_id: &str, body_sql: &str) -> Result<String, IndexerError> {
        if !is_valid_uuid(org_id) {
            return Err(IndexerError::InvalidInput("tenant uuid"));
        }
        let sql = format!(
            "BEGIN;\nSET LOCAL ROLE orbitra_runtime;\nSELECT set_config('orbitra.org', '{org_id}', true);\n{body_sql}\nCOMMIT;\n"
        );
        self.exec_sql(&sql)
    }
}

pub fn ingest_pg(
    pg: &PgExec,
    store: &mut IndexerStore,
    batch: &[ObserveEvent],
    now_rfc3339: &str,
) -> Result<IngestOutcome, IndexerError> {
    if batch.is_empty() {
        return Ok(IngestOutcome::default());
    }
    let org_id = batch[0].org_id.clone();
    if batch.iter().any(|e| e.org_id != org_id) {
        return Err(IndexerError::TenantMismatch);
    }

    let prev_tr_len = store.transitions.len();
    let prev_le_len = store.ledger.len();
    let prev_au_len = store.audit.len();
    let prev_ob_len = store.outbox_jobs.len();
    let prev_inc_len = store.incidents.len();
    let mut staged = store.clone();
    let outcome = ingest(&mut staged, batch, now_rfc3339)?;

    let sql = render_ingest_sql(
        batch,
        &staged,
        [
            prev_tr_len,
            prev_le_len,
            prev_au_len,
            prev_ob_len,
            prev_inc_len,
        ],
        now_rfc3339,
    );
    pg.exec_tenant_tx(&org_id, &sql)?;
    *store = staged;
    Ok(outcome)
}

/// Same SQL for the container path and the sqlx path. Every statement is idempotent (ON CONFLICT
/// DO NOTHING; the checkpoint only moves forward), so replaying a persisted batch is a no-op.
pub(crate) fn render_ingest_sql(
    batch: &[ObserveEvent],
    staged: &IndexerStore,
    prev: [usize; 5],
    now_rfc3339: &str,
) -> String {
    let org_id = &batch[0].org_id;
    let [prev_tr_len, prev_le_len, prev_au_len, prev_ob_len, prev_inc_len] = prev;
    let mut sql = String::new();
    for ev in batch {
        let net_str = network_name(&ev.network);
        let ev_obj_id = derive_scoped_uuid(b"ORBITRA/EVIDENCE/1", &[&ev.org_id, &ev.evidence_id]);
        let inbox_id =
            derive_scoped_uuid(b"ORBITRA/INBOX/1", &[&ev.org_id, net_str, &ev.event_key]);
        let loc_esc = sql_escape(&ev.evidence_location);
        let stream_esc = sql_escape(&ev.stream);
        let cursor_esc = sql_escape(&ev.cursor);
        let cp_id = derive_scoped_uuid(b"ORBITRA/CHECKPOINT/1", &[&ev.org_id, net_str, &ev.stream]);

        sql.push_str(&format!(
            "INSERT INTO orb_evidence (id, org_id, network, digest, location, captured_at) VALUES \
             ('{ev_obj_id}', '{org_id}', '{net_str}', '{}', '{loc_esc}', '{}') \
             ON CONFLICT (org_id, digest) DO NOTHING;\n",
            ev.evidence_id, ev.observed_at
        ));
        sql.push_str(&format!(
            "INSERT INTO orb_fact_link (org_id, subject_id, evidence_id, kind) VALUES \
             ('{org_id}', '{}', '{ev_obj_id}', 'observation') \
             ON CONFLICT DO NOTHING;\n",
            ev.subject_id
        ));
        sql.push_str(&format!(
            "INSERT INTO orb_inbox (id, org_id, network, event_key, payload_hash, height, position, observed_at, evidence_digest, block_hash, subject_id, treasury_id, stream) VALUES \
             ('{inbox_id}', '{org_id}', '{net_str}', '{}', '{}', {}, {}, '{}', '{}', '{}', '{}', '{}', '{stream_esc}') \
             ON CONFLICT (org_id, network, event_key) DO UPDATE SET rewound_by = NULL, generation = orb_inbox.generation + 1, \
             height = EXCLUDED.height, position = EXCLUDED.position, block_hash = EXCLUDED.block_hash, observed_at = EXCLUDED.observed_at \
             WHERE orb_inbox.rewound_by IS NOT NULL AND orb_inbox.payload_hash = EXCLUDED.payload_hash;\n",
            ev.event_key, ev.payload_hash, ev.height, ev.position, ev.observed_at, ev.evidence_id, ev.block_hash, ev.subject_id, ev.treasury_id
        ));
        sql.push_str(&format!(
            "INSERT INTO orb_indexer_checkpoint (id, org_id, network, stream, height, block_hash, cursor, updated_at) VALUES \
             ('{cp_id}', '{org_id}', '{net_str}', '{stream_esc}', {}, '{}', '{cursor_esc}', '{now_rfc3339}') \
             ON CONFLICT (org_id, network, stream) DO UPDATE SET \
             height = EXCLUDED.height, block_hash = EXCLUDED.block_hash, cursor = EXCLUDED.cursor, updated_at = EXCLUDED.updated_at \
             WHERE orb_indexer_checkpoint.height <= EXCLUDED.height;\n",
            ev.height, ev.block_hash
        ));
    }

    for tr in &staged.transitions[prev_tr_len..] {
        let m_str = machine_label(&tr.machine);
        sql.push_str(&format!(
            "INSERT INTO orb_transition (id, org_id, subject_id, machine, prior, next, actor, type, revision, evidence_id, attempt, effective_at, observed_at) VALUES \
             ('{}', '{}', '{}', '{m_str}', '{}', '{}', '{}', '{}', {}, '{}', {}, '{}', '{}') \
             ON CONFLICT (org_id, subject_id, machine, next, evidence_id) DO NOTHING;\n",
            tr.id,
            tr.org_id,
            tr.subject_id,
            sql_escape(&tr.prior),
            sql_escape(&tr.next),
            sql_escape(&tr.actor),
            sql_escape(&tr.r#type),
            tr.revision,
            tr.evidence_id,
            tr.attempt,
            tr.effective_at,
            tr.observed_at
        ));
    }

    for le in &staged.ledger[prev_le_len..] {
        sql.push_str(&format!(
            "INSERT INTO orb_ledger_entry (id, org_id, treasury_id, asset, debit, credit, amount, evidence_id, posting_key, occurred_at) VALUES \
             ('{}', '{}', '{}', '{}', '{}', '{}', {}, '{}', '{}', '{}') \
             ON CONFLICT (org_id, posting_key) DO NOTHING;\n",
            le.id,
            le.org_id,
            le.treasury_id,
            sql_escape(&le.asset),
            bucket_name(&le.debit),
            bucket_name(&le.credit),
            le.amount,
            le.evidence_id,
            le.posting_key,
            le.occurred_at
        ));
    }

    for ae in &staged.audit[prev_au_len..] {
        sql.push_str(&format!(
            "INSERT INTO orb_audit_event (id, org_id, treasury_id, actor, kind, evidence_id, previous, digest, trace_id, occurred_at) VALUES \
             ('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}') \
             ON CONFLICT (org_id, digest) DO NOTHING;\n",
            ae.id,
            ae.org_id,
            ae.treasury_id,
            sql_escape(&ae.actor),
            sql_escape(&ae.kind),
            ae.evidence_id,
            ae.previous,
            ae.digest,
            ae.trace_id,
            ae.occurred_at
        ));
    }

    for ob in &staged.outbox_jobs[prev_ob_len..] {
        sql.push_str(&format!(
            "INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) VALUES \
             ('{}', '{}', '{}', '{}', '{}', '{}', '{}', {}, '{}') \
             ON CONFLICT (org_id, dedup) DO NOTHING;\n",
            ob.id,
            ob.org_id,
            sql_escape(&ob.topic),
            ob.dedup,
            ob.subject_id,
            ob.due_at,
            ob.lease_until,
            ob.attempts,
            outcome_name(&ob.outcome)
        ));
    }

    for inc in &staged.incidents[prev_inc_len..] {
        sql.push_str(&format!(
            "INSERT INTO orb_incident (id, org_id, treasury_id, code, evidence_id, opened_at, closed) VALUES \
             ('{}', '{}', '{}', '{}', '{}', '{}', {}) ON CONFLICT DO NOTHING;\n",
            inc.id,
            inc.org_id,
            inc.treasury_id,
            sql_escape(&inc.code),
            inc.evidence_id,
            inc.opened_at,
            inc.closed
        ));
    }

    sql
}

// ---- Deterministic cryptography & canonical helpers ----

pub fn sql_escape(raw: &str) -> String {
    raw.replace('\'', "''")
}

pub fn provider_message_key(raw_bytes: &[u8]) -> Hash {
    if raw_bytes.len() == 32 {
        let mut arr = [0u8; 32];
        arr.copy_from_slice(raw_bytes);
        hex_0x(&arr)
    } else {
        hex_0x(&sha256(raw_bytes))
    }
}

pub fn derive_posting_key(org_id: &str, subject_id: &str, leg: &str, evidence_id: &str) -> Hash {
    derive_scoped_hash(b"ORBITRA/POST/1", &[org_id, subject_id, leg, evidence_id])
}

#[allow(clippy::too_many_arguments)]
pub fn derive_audit_digest(
    id: &str,
    org_id: &str,
    treasury_id: &str,
    actor: &str,
    kind: &str,
    evidence_id: &str,
    previous: &str,
    trace_id: &str,
    occurred_at: &str,
) -> Result<Hash, IndexerError> {
    if !is_valid_uuid(id)
        || !is_valid_uuid(org_id)
        || !is_valid_uuid(treasury_id)
        || !is_valid_uuid(trace_id)
        || !is_valid_hash(evidence_id)
        || !is_valid_hash(previous)
        || !is_valid_rfc3339_utc(occurred_at)
    {
        return Err(IndexerError::InvalidInput("audit event envelope"));
    }
    Ok(derive_scoped_hash(
        b"ORBITRA/AUDIT/1",
        &[
            id,
            org_id,
            treasury_id,
            actor,
            kind,
            evidence_id,
            previous,
            trace_id,
            occurred_at,
        ],
    ))
}

pub fn derive_scoped_uuid(domain: &[u8], parts: &[&str]) -> Id {
    let mut pre = Vec::with_capacity(64);
    pre.extend_from_slice(domain);
    pre.push(0);
    for p in parts {
        let len = u32::try_from(p.len()).unwrap_or(u32::MAX);
        pre.extend_from_slice(&len.to_be_bytes());
        pre.extend_from_slice(p.as_bytes());
    }
    let h = sha256(&pre);
    let mut b = [0u8; 16];
    b.copy_from_slice(&h[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub fn derive_scoped_hash(domain: &[u8], parts: &[&str]) -> Hash {
    let mut pre = Vec::with_capacity(64);
    pre.extend_from_slice(domain);
    pre.push(0);
    for p in parts {
        let len = u32::try_from(p.len()).unwrap_or(u32::MAX);
        pre.extend_from_slice(&len.to_be_bytes());
        pre.extend_from_slice(p.as_bytes());
    }
    hex_0x(&sha256(&pre))
}

pub fn hex_0x(digest: &[u8; 32]) -> Hash {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(66);
    out.push_str("0x");
    for &b in digest {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub const fn network_name(n: &NetworkId) -> &'static str {
    match n {
        NetworkId::StellarTestnet => "stellar:testnet",
        NetworkId::Eip15511155111 => "eip155:11155111",
    }
}

pub const fn outcome_name(o: &Outcome) -> &'static str {
    match o {
        Outcome::Pending => "PENDING",
        Outcome::Confirmed => "CONFIRMED",
        Outcome::Failed => "FAILED",
        Outcome::Unknown => "UNKNOWN",
    }
}

pub const fn bucket_name(b: &Bucket) -> &'static str {
    match b {
        Bucket::Opening => "opening",
        Bucket::Free => "free",
        Bucket::Held => "held",
        Bucket::Transit => "transit",
        Bucket::Bridge => "bridge",
        Bucket::Fees => "fees",
        Bucket::Claim => "claim",
        Bucket::Deposit => "deposit",
        Bucket::Beneficiary => "beneficiary",
        Bucket::Discrepancy => "discrepancy",
    }
}

pub const fn machine_label(m: &Machine) -> &'static str {
    match m {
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

const fn proposal_label(s: ProposalStage) -> &'static str {
    match s {
        ProposalStage::None => "NONE",
        ProposalStage::Draft => "DRAFT",
        ProposalStage::Denied => "DENIED",
        ProposalStage::AwaitingApproval => "AWAITING_APPROVAL",
        ProposalStage::Authorized => "AUTHORIZED",
        ProposalStage::Cancelled => "CANCELLED",
        ProposalStage::Expired => "EXPIRED",
        ProposalStage::Dispatched => "DISPATCHED",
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

const fn causal_rank(fact: &ObserveFact) -> u8 {
    match fact {
        ObserveFact::OpeningBalance { .. } => 0,
        ObserveFact::ProposalDraft => 1,
        ObserveFact::ProposalDenied
        | ObserveFact::ProposalAwaitingApproval
        | ObserveFact::ProposalCancelled
        | ObserveFact::ProposalExpired => 2,
        ObserveFact::ProposalAuthorized => 3,
        ObserveFact::ReservationHeld => 4,
        ObserveFact::ReservationReleased => 5,
        ObserveFact::SourcePrepared => 6,
        ObserveFact::SourceBroadcastLeased | ObserveFact::SourceLapsed => 7,
        ObserveFact::Rail(RailFact::Source(tx)) => match tx.result {
            Outcome::Unknown => 7,
            Outcome::Pending => 8,
            Outcome::Failed | Outcome::Confirmed => 9,
        },
        ObserveFact::DeliveryDelayed => 10,
        ObserveFact::Rail(RailFact::Message(_, _)) => 11,
        ObserveFact::Rail(RailFact::Credit(_)) => 12,
        ObserveFact::RecoveryFunded { .. } => 13,
        ObserveFact::ActionPending => 14,
        ObserveFact::ReceiptReconciled { .. } => 15,
        ObserveFact::ActionFailed { .. } => 16,
        ObserveFact::RecoveryTimeout => 17,
        ObserveFact::RetryRequested { .. } => 18,
        ObserveFact::ActionCompleted { .. } | ObserveFact::RecoveryReclaimed { .. } => 20,
        ObserveFact::Rail(RailFact::Dispute(_)) => 21,
    }
}

pub fn scale_amount_exact(amount: u128, from_dec: u8, to_dec: u8) -> Result<u128, IndexerError> {
    if from_dec == to_dec {
        return Ok(amount);
    }
    if from_dec > to_dec {
        let factor = 10u128
            .checked_pow(u32::from(from_dec - to_dec))
            .ok_or(IndexerError::Conflict("scale overflow"))?;
        if !amount.is_multiple_of(factor) {
            return Err(IndexerError::InvalidInput("seventh-digit dust rejected"));
        }
        Ok(amount / factor)
    } else {
        let factor = 10u128
            .checked_pow(u32::from(to_dec - from_dec))
            .ok_or(IndexerError::Conflict("scale overflow"))?;
        let scaled = amount
            .checked_mul(factor)
            .ok_or(IndexerError::Conflict("scale overflow"))?;
        if scaled > MAX_CANONICAL_AMOUNT {
            return Err(IndexerError::InvalidInput(
                "scaled amount exceeds 10^38 - 1",
            ));
        }
        Ok(scaled)
    }
}

pub fn parse_canonical_amount(raw: &str) -> Result<u128, IndexerError> {
    if raw.is_empty() || raw.len() > 38 {
        return Err(IndexerError::InvalidInput("amount length"));
    }
    let b = raw.as_bytes();
    if b.len() > 1 && b[0] == b'0' {
        return Err(IndexerError::InvalidInput("leading zero amount"));
    }
    if !b.iter().all(u8::is_ascii_digit) {
        return Err(IndexerError::InvalidInput("non-digit amount"));
    }
    let val = raw
        .parse::<u128>()
        .map_err(|_| IndexerError::InvalidInput("amount overflow"))?;
    if val > MAX_CANONICAL_AMOUNT {
        return Err(IndexerError::InvalidInput("amount exceeds 10^38 - 1"));
    }
    Ok(val)
}

pub fn is_valid_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, &c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                matches!(c, b'0'..=b'9' | b'a'..=b'f')
            }
        })
}

pub fn is_valid_hash(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 66
        && b[0] == b'0'
        && b[1] == b'x'
        && b[2..]
            .iter()
            .all(|&c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_valid_rfc3339_utc(s: &str) -> bool {
    parse_rfc3339_utc_seconds(s).is_ok()
}

pub fn parse_rfc3339_utc_seconds(s: &str) -> Result<u64, IndexerError> {
    let b = s.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return Err(IndexerError::InvalidInput("timestamp syntax"));
    }
    let year: i64 = s[0..4]
        .parse()
        .map_err(|_| IndexerError::InvalidInput("timestamp year"))?;
    let month: u32 = s[5..7]
        .parse()
        .map_err(|_| IndexerError::InvalidInput("timestamp month"))?;
    let day: u32 = s[8..10]
        .parse()
        .map_err(|_| IndexerError::InvalidInput("timestamp day"))?;
    let hour: u64 = s[11..13]
        .parse()
        .map_err(|_| IndexerError::InvalidInput("timestamp hour"))?;
    let minute: u64 = s[14..16]
        .parse()
        .map_err(|_| IndexerError::InvalidInput("timestamp min"))?;
    let second: u64 = s[17..19]
        .parse()
        .map_err(|_| IndexerError::InvalidInput("timestamp sec"))?;

    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        _ => return Err(IndexerError::InvalidInput("timestamp month")),
    };
    if year < 1970 || day == 0 || day > max_day || hour > 23 || minute > 59 || second > 59 {
        return Err(IndexerError::InvalidInput("timestamp range"));
    }
    let days = days_from_civil(year, month as i64, day as i64);
    if days < 0 {
        return Err(IndexerError::InvalidInput("pre-epoch timestamp"));
    }
    Ok((days as u64) * 86_400 + hour * 3_600 + minute * 60 + second)
}

pub fn format_utc_rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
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

const fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let vals = [a, b, c, d, e, f, g, hh];
        for (idx, val) in vals.iter().enumerate() {
            h[idx] = h[idx].wrapping_add(*val);
        }
    }
    let mut out = [0u8; 32];
    for (i, w) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
    }
    out
}

#[cfg(test)]
pub(crate) mod rewind_tests {
    use super::*;
    use orbitra_rail_common::RouteId;

    pub(crate) const ORG: &str = "00000000-0000-4000-8000-0000000061a1";
    pub(crate) const TREASURY: &str = "00000000-0000-4000-8000-0000000061a2";
    pub(crate) const INTENT: &str = "00000000-0000-4000-8000-0000000061a3";
    pub(crate) const STREAM: &str = "evm:logs";

    pub(crate) fn spec() -> IntentSpec {
        IntentSpec {
            org_id: ORG.to_owned(),
            treasury_id: TREASURY.to_owned(),
            intent_id: INTENT.to_owned(),
            route: RouteId::CctpSepoliaStellarUsdcV1,
            action_kind: Action::Transfer,
            source_asset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238".to_owned(),
            destination_asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            source_decimals: 6,
            destination_decimals: 7,
            gross: 5_000_000,
            minimum: 4_900_000,
            fee_cap: 100_000,
            beneficiary: "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            assisted_funding: false,
        }
    }

    /// EVM opening-balance observation at `height` on block `tag`.
    pub(crate) fn evm_event(height: u64, tag: &str, amount: u128) -> ObserveEvent {
        let h = height.to_string();
        ObserveEvent {
            org_id: ORG.to_owned(),
            treasury_id: TREASURY.to_owned(),
            subject_id: INTENT.to_owned(),
            network: NetworkId::Eip15511155111,
            stream: STREAM.to_owned(),
            event_key: derive_scoped_hash(b"T/KEY", &[&h, tag]),
            payload_hash: derive_scoped_hash(b"T/PAY", &[&h, tag]),
            evidence_id: derive_scoped_hash(b"T/EVID", &[&h, tag]),
            evidence_location: format!("eip155:11155111/tx/{h}/{tag}"),
            height,
            block_hash: derive_scoped_hash(b"T/BLOCK", &[&h, tag]),
            position: 0,
            cursor: format!("{h}-0"),
            attempt: 0,
            effective_at: "2026-12-22T10:00:00Z".to_owned(),
            observed_at: "2026-12-22T10:00:01Z".to_owned(),
            outbox_topic: None,
            fact: ObserveFact::OpeningBalance { amount },
        }
    }

    pub(crate) fn request(anc: &ObserveEvent, tag: &str) -> RewindRequest {
        RewindRequest {
            org_id: ORG.to_owned(),
            network: NetworkId::Eip15511155111,
            stream: STREAM.to_owned(),
            ancestor_height: anc.height,
            ancestor_hash: anc.block_hash.clone(),
            cursor: format!("{}-0", anc.height),
            evidence_id: derive_scoped_hash(b"T/REWIND", &[tag]),
            evidence_location: format!("eip155:11155111/reorg/{tag}"),
            observed_at: "2026-12-22T10:05:00Z".to_owned(),
        }
    }

    const NOW: &str = "2026-12-22T10:00:02Z";

    /// A prepared transaction can still be signed: only the on-chain void frees its hold.
    #[test]
    fn redfix_cancel_and_expiry_after_prepare_keep_the_hold() {
        let ev = |height, tag: &str, fact| ObserveEvent {
            fact,
            ..evm_event(height, tag, 0)
        };
        for (i, end) in [ObserveFact::ProposalCancelled, ObserveFact::ProposalExpired]
            .into_iter()
            .enumerate()
        {
            let mut store = IndexerStore::default();
            store.register_intent(spec()).unwrap();
            let mut events = vec![evm_event(100, "a", 9_000_000)];
            for (n, fact) in [
                ObserveFact::ProposalDraft,
                ObserveFact::ProposalAwaitingApproval,
                ObserveFact::ProposalAuthorized,
                ObserveFact::ReservationHeld,
                ObserveFact::SourcePrepared,
                end.clone(),
            ]
            .into_iter()
            .enumerate()
            {
                events.push(ev(101 + n as u64, "s", fact));
            }
            ingest(&mut store, &events, NOW).unwrap();
            assert_eq!(
                store.intents[INTENT].reservation,
                Some(ReservationState::Held),
                "case {i}"
            );
            assert_eq!(store.intents[INTENT].proposal, ProposalStage::Authorized);

            ingest(
                &mut store,
                &[
                    ev(110, "void", ObserveFact::ReservationReleased),
                    ev(111, "end", end),
                ],
                NOW,
            )
            .unwrap();
            assert_eq!(
                store.intents[INTENT].reservation,
                Some(ReservationState::Released)
            );
            assert_ne!(store.intents[INTENT].proposal, ProposalStage::Authorized);
            assert!(store.verify_ledger_balanced(ORG, TREASURY));
        }
    }

    #[test]
    fn assisted_prepared_expires_on_source_lapse_proof() {
        let mut store = IndexerStore::default();
        let mut assisted = spec();
        assisted.assisted_funding = true;
        store.register_intent(assisted).unwrap();
        let mut events = vec![evm_event(100, "a", 9_000_000)];
        for (n, fact) in [
            ObserveFact::ProposalDraft,
            ObserveFact::ProposalAwaitingApproval,
            ObserveFact::ProposalAuthorized,
            ObserveFact::SourcePrepared,
            ObserveFact::ProposalExpired,
        ]
        .into_iter()
        .enumerate()
        {
            events.push(ObserveEvent {
                fact,
                ..evm_event(101 + n as u64, "s", 0)
            });
        }
        ingest(&mut store, &events, NOW).unwrap();
        assert_eq!(store.intents[INTENT].proposal, ProposalStage::Authorized);
        let lapsed = ObserveEvent {
            fact: ObserveFact::SourceLapsed,
            ..evm_event(110, "lapse", 0)
        };
        ingest(&mut store, &[lapsed], NOW).unwrap();
        assert_eq!(store.intents[INTENT].proposal, ProposalStage::Expired);
        assert_eq!(store.intents[INTENT].source, None);
        assert!(store.verify_ledger_balanced(ORG, TREASURY));
    }

    #[test]
    fn rel11_rewind_appends_inverse_postings_and_keeps_history() {
        let mut store = IndexerStore::default();
        store.register_intent(spec()).unwrap();
        let (a, b) = (
            evm_event(100, "a", 3_000_000),
            evm_event(101, "b", 2_000_000),
        );
        ingest(&mut store, &[a.clone(), b.clone()], NOW).unwrap();
        assert_eq!(
            store
                .checkpoint(ORG, &NetworkId::Eip15511155111, STREAM)
                .unwrap()
                .height,
            "101"
        );
        let before: Vec<LedgerEntry> = store.ledger.clone();
        let audit_before = store.audit.len();

        let req = request(&a, "r1");
        let out = rewind(&mut store, &req).unwrap();
        assert_eq!(
            (
                out.replayed,
                out.removed_events,
                out.reversal_postings,
                out.incidents_opened
            ),
            (false, 1, 1, 1)
        );
        // append-only: every prior posting is byte-identical, one inverse appended, still balanced
        assert_eq!(&store.ledger[..before.len()], &before[..]);
        let inv = &store.ledger[before.len()];
        let orig = before
            .iter()
            .find(|l| l.evidence_id == b.evidence_id)
            .unwrap();
        assert_eq!(
            (&inv.debit, &inv.credit, &inv.amount),
            (&orig.credit, &orig.debit, &orig.amount)
        );
        assert_eq!(inv.evidence_id, req.evidence_id);
        assert!(store.verify_ledger_balanced(ORG, TREASURY));
        // inbox rows stay, audit chain extended and linked, checkpoint at ancestor, intent flagged
        assert!(store.inbox.values().any(|e| e.event_key == b.event_key));
        assert_eq!(store.audit.len(), audit_before + 1);
        assert_eq!(
            store.audit.last().unwrap().previous,
            store.audit[audit_before - 1].digest
        );
        let cp = store
            .checkpoint(ORG, &NetworkId::Eip15511155111, STREAM)
            .unwrap();
        assert_eq!(
            (cp.height.as_str(), cp.block_hash.as_str()),
            ("100", a.block_hash.as_str())
        );
        assert!(
            store.intents[INTENT].reconciliation_required && store.intents[INTENT].spend_suppressed
        );
        assert_eq!(store.incidents.last().unwrap().code, "REORG_REWIND");

        // replay and a second rewind with other evidence over the same ancestor change nothing
        let (ledger_n, audit_n) = (store.ledger.len(), store.audit.len());
        assert!(rewind(&mut store, &req).unwrap().replayed);
        assert!(rewind(&mut store, &request(&a, "r2")).unwrap().replayed);
        assert_eq!((store.ledger.len(), store.audit.len()), (ledger_n, audit_n));
    }

    #[test]
    fn rel11_rewind_refuses_bad_ancestor_and_never_double_reverses() {
        let mut store = IndexerStore::default();
        store.register_intent(spec()).unwrap();
        let (a, b, c) = (
            evm_event(100, "a", 1_000_000),
            evm_event(101, "b", 1_000_000),
            evm_event(102, "c", 1_000_000),
        );
        ingest(&mut store, &[a.clone(), b.clone(), c], NOW).unwrap();
        assert!(rewind(&mut store, &request(&evm_event(200, "x", 1), "bad")).is_err());
        assert!(rewind(
            &mut store,
            &RewindRequest {
                stream: "none".into(),
                ..request(&a, "ns")
            }
        )
        .is_err());
        rewind(&mut store, &request(&b, "r1")).unwrap(); // removes 102
        let n = store.ledger.len();
        let out = rewind(&mut store, &request(&a, "r2")).unwrap(); // removes 101; 102 is already tombstoned
        assert_eq!((out.removed_events, out.reversal_postings), (1, 1));
        assert_eq!(store.ledger.len(), n + 1);
        assert!(store.verify_ledger_balanced(ORG, TREASURY));
    }

    fn net_for(store: &IndexerStore, evidence: &str) -> i128 {
        // Free-bucket balance contributed by postings of one evidence digest or its reversals.
        store
            .ledger
            .iter()
            .filter(|l| l.evidence_id == evidence)
            .map(|l| l.amount.parse::<i128>().unwrap())
            .sum()
    }

    #[test]
    fn idxfix_reobserved_event_after_rewind_is_posted_again() {
        let mut store = IndexerStore::default();
        store.register_intent(spec()).unwrap();
        let (a, b) = (
            evm_event(100, "a", 1_000_000),
            evm_event(101, "b", 2_000_000),
        );
        ingest(&mut store, &[a.clone(), b.clone()], NOW).unwrap();
        rewind(&mut store, &request(&a, "r1")).unwrap();
        let tomb = store
            .inbox
            .values()
            .find(|e| e.event_key == b.event_key)
            .unwrap();
        assert!(tomb.rewound_by.is_some());
        // reconciliation done: the same event (same event_key) is included again in the new chain
        store
            .intents
            .get_mut(INTENT)
            .unwrap()
            .reconciliation_required = false;
        let out = ingest(&mut store, std::slice::from_ref(&b), NOW).unwrap();
        assert_eq!((out.applied_events, out.deduplicated), (1, 0));
        let live = store
            .inbox
            .values()
            .find(|e| e.event_key == b.event_key)
            .unwrap();
        assert_eq!((live.rewound_by.is_none(), live.generation), (true, 1));
        let postings = store
            .ledger
            .iter()
            .filter(|l| l.evidence_id == b.evidence_id)
            .count();
        assert_eq!(postings, 2, "original + generation-1 posting");
        assert!(store.verify_ledger_balanced(ORG, TREASURY));
        // a second rewind reverses the new posting exactly once, never the old one again
        let n = store.ledger.len();
        let out = rewind(&mut store, &request(&a, "r2")).unwrap();
        assert_eq!((out.removed_events, out.reversal_postings), (1, 1));
        assert_eq!(store.ledger.len(), n + 1);
        assert!(store.verify_ledger_balanced(ORG, TREASURY));
        // replaying identical delivery while tombstoned-then-live is still deduplicated when live
        store
            .intents
            .get_mut(INTENT)
            .unwrap()
            .reconciliation_required = false;
        ingest(&mut store, std::slice::from_ref(&b), NOW).unwrap();
        let again = ingest(&mut store, std::slice::from_ref(&b), NOW).unwrap();
        assert_eq!(again.deduplicated, 1);
        let _ = net_for(&store, &b.evidence_id);
    }

    #[test]
    fn idxfix_rewind_only_touches_its_own_stream() {
        let mut store = IndexerStore::default();
        store.register_intent(spec()).unwrap();
        let a = evm_event(100, "a", 1_000_000);
        let mut other = evm_event(101, "o", 1_000_000);
        other.stream = "evm:other".to_owned();
        let b = evm_event(102, "b", 1_000_000);
        ingest(&mut store, &[a.clone(), other.clone(), b], NOW).unwrap();
        let out = rewind(&mut store, &request(&a, "r1")).unwrap();
        assert_eq!(
            out.removed_events, 1,
            "only the evm:logs observation at 102"
        );
        let o = store
            .inbox
            .values()
            .find(|e| e.event_key == other.event_key)
            .unwrap();
        assert!(o.rewound_by.is_none());
        assert!(
            store
                .ledger
                .iter()
                .filter(|l| l.evidence_id == other.evidence_id)
                .count()
                == 1
        );
    }

    #[test]
    fn rel11_stellar_gap_returns_rescan_range() {
        let mut store = IndexerStore::default();
        store.register_intent(spec()).unwrap();
        let mut ev = evm_event(50, "s", 1_000_000);
        ev.network = NetworkId::StellarTestnet;
        ev.stream = "soroban:events".to_owned();
        ingest(&mut store, &[ev], NOW).unwrap();
        let n = &NetworkId::StellarTestnet;
        assert_eq!(
            detect_cursor_gap(&store, ORG, n, "soroban:events", 51),
            None
        );
        assert_eq!(
            detect_cursor_gap(&store, ORG, n, "soroban:events", 55),
            Some((51, 54))
        );
        assert_eq!(detect_cursor_gap(&store, ORG, n, "unknown", 55), None);
    }
}

#[cfg(test)]
mod ledger_id_tests {
    use super::*;

    #[test]
    fn entry_ids_are_unpredictable_while_posting_key_stays_stable() {
        let hash = format!("0x{}", "1".repeat(64));
        let orig = LedgerEntry {
            id: random_entry_id(),
            org_id: "o".to_owned(),
            treasury_id: "t".to_owned(),
            asset: "a".to_owned(),
            debit: Bucket::Free,
            credit: Bucket::Held,
            amount: "1".to_owned(),
            evidence_id: hash.clone(),
            posting_key: hash.clone(),
            occurred_at: "now".to_owned(),
        };
        let a = reversal_entry(&orig, "s", &hash, "now");
        let b = reversal_entry(&orig, "s", &hash, "now");
        assert_eq!(a.posting_key, b.posting_key);
        assert_ne!(a.id, b.id);
    }
}
