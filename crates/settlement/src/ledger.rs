use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use orbitra_rail_common::{Amount, AssetId, Bucket, ErrorCode, Hash, Id, LedgerEntry, Text, Time};

pub const MAX_CANONICAL_AMOUNT: u128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LedgerError {
    InvalidAmount(String),
    InvalidIdentifier(&'static str),
    ZeroAmount,
    SameBucket(Bucket),
    InvalidBucketFlow { debit: Bucket, credit: Bucket },
    PostingConflict { posting_key: Hash },
    AdjustmentInvalid(&'static str),
    OriginalEntryNotFound { posting_key: Hash },
    ConservationViolation { asset: AssetId, reason: String },
    ArithmeticOverflow,
    Overdraw { asset: AssetId, bucket: Bucket },
}

impl LedgerError {
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidAmount(_) | Self::ZeroAmount => ErrorCode::InvalidAmount,
            Self::InvalidIdentifier(_) | Self::AdjustmentInvalid(_) => ErrorCode::InvalidRequest,
            Self::SameBucket(_)
            | Self::InvalidBucketFlow { .. }
            | Self::PostingConflict { .. }
            | Self::OriginalEntryNotFound { .. }
            | Self::ConservationViolation { .. }
            | Self::Overdraw { .. } => ErrorCode::StateConflict,
            Self::ArithmeticOverflow => ErrorCode::Internal,
        }
    }
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAmount(raw) => write!(f, "invalid canonical amount: {raw}"),
            Self::InvalidIdentifier(field) => write!(f, "invalid identifier field: {field}"),
            Self::ZeroAmount => write!(f, "ledger posting amount must be positive"),
            Self::SameBucket(bucket) => {
                write!(
                    f,
                    "debit and credit bucket cannot match: {}",
                    bucket_name(bucket)
                )
            }
            Self::InvalidBucketFlow { debit, credit } => write!(
                f,
                "disallowed bucket movement: credit {} -> debit {}",
                bucket_name(credit),
                bucket_name(debit)
            ),
            Self::PostingConflict { posting_key } => {
                write!(f, "conflicting posting for key {posting_key}")
            }
            Self::AdjustmentInvalid(reason) => write!(f, "invalid adjustment: {reason}"),
            Self::OriginalEntryNotFound { posting_key } => {
                write!(f, "original posting key not found: {posting_key}")
            }
            Self::ConservationViolation { asset, reason } => {
                write!(f, "conservation violation for {asset}: {reason}")
            }
            Self::ArithmeticOverflow => write!(f, "checked ledger arithmetic overflow"),
            Self::Overdraw { asset, bucket } => write!(
                f,
                "posting would overdraw {} bucket for {asset}",
                bucket_name(bucket)
            ),
        }
    }
}

impl std::error::Error for LedgerError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PostingProposal {
    pub org_id: Id,
    pub treasury_id: Id,
    pub asset: AssetId,
    pub debit: Bucket,
    pub credit: Bucket,
    pub amount: Amount,
    pub evidence_id: Hash,
    pub posting_key: Hash,
    pub occurred_at: Time,
    pub entry_id: Option<Id>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdjustmentSpec {
    pub org_id: Id,
    pub treasury_id: Id,
    pub original_posting_key: Hash,
    pub reversal_posting_key: Hash,
    pub replacement: PostingProposal,
    pub reason: Text,
    pub trace_id: Id,
    pub first_reviewer_id: Id,
    pub second_reviewer_id: Id,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssetTotals {
    pub debit_total: u128,
    pub credit_total: u128,
    pub opening: i128,
    pub free: i128,
    pub held: i128,
    pub transit: i128,
    pub bridge: i128,
    pub fees: i128,
    pub claim: i128,
    pub deposit: i128,
    pub beneficiary: i128,
    pub discrepancy: i128,
}

impl AssetTotals {
    pub fn bucket(&self, bucket: &Bucket) -> i128 {
        match bucket {
            Bucket::Opening => self.opening,
            Bucket::Free => self.free,
            Bucket::Held => self.held,
            Bucket::Transit => self.transit,
            Bucket::Bridge => self.bridge,
            Bucket::Fees => self.fees,
            Bucket::Claim => self.claim,
            Bucket::Deposit => self.deposit,
            Bucket::Beneficiary => self.beneficiary,
            Bucket::Discrepancy => self.discrepancy,
        }
    }

    pub fn net_sum(&self) -> Option<i128> {
        let mut acc = 0i128;
        for val in [
            self.opening,
            self.free,
            self.held,
            self.transit,
            self.bridge,
            self.fees,
            self.claim,
            self.deposit,
            self.beneficiary,
            self.discrepancy,
        ] {
            acc = acc.checked_add(val)?;
        }
        Some(acc)
    }

    /// Free < 0 is an overdraw, except on a pure gas-payer asset (only Free/Fees active: native fees paid
    /// externally, never treasury-funded).
    pub fn free_overdrawn(&self) -> bool {
        let gas_only = [
            self.opening,
            self.held,
            self.transit,
            self.bridge,
            self.claim,
            self.deposit,
            self.beneficiary,
            self.discrepancy,
        ]
        .iter()
        .all(|v| *v == 0);
        // Fees must exactly offset the Free deficit: any other Free<0 shape is an overdraw.
        self.free < 0 && !(gas_only && self.fees.checked_add(self.free) == Some(0))
    }

    pub fn is_balanced(&self) -> bool {
        self.debit_total == self.credit_total && self.net_sum() == Some(0)
    }

    fn apply(&mut self, debit: &Bucket, credit: &Bucket, amount: u128) -> Result<(), LedgerError> {
        let signed = i128::try_from(amount).map_err(|_| LedgerError::ArithmeticOverflow)?;
        self.debit_total = self
            .debit_total
            .checked_add(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.credit_total = self
            .credit_total
            .checked_add(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        *self.bucket_mut(debit) = self
            .bucket_mut(debit)
            .checked_add(signed)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        *self.bucket_mut(credit) = self
            .bucket_mut(credit)
            .checked_sub(signed)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        Ok(())
    }

    fn bucket_mut(&mut self, bucket: &Bucket) -> &mut i128 {
        match bucket {
            Bucket::Opening => &mut self.opening,
            Bucket::Free => &mut self.free,
            Bucket::Held => &mut self.held,
            Bucket::Transit => &mut self.transit,
            Bucket::Bridge => &mut self.bridge,
            Bucket::Fees => &mut self.fees,
            Bucket::Claim => &mut self.claim,
            Bucket::Deposit => &mut self.deposit,
            Bucket::Beneficiary => &mut self.beneficiary,
            Bucket::Discrepancy => &mut self.discrepancy,
        }
    }
}

/// RISK-01 exposure partition for one (org, treasury, asset). Each unit sits in exactly one field.
/// `observed` = balance still on the account (free + held); in-flight funds were already debited, so
/// they are NOT deducted again: `uncommitted = observed - reserved`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ExposurePartition {
    pub observed: u128,
    pub reserved: u128,
    pub in_flight: u128,
    pub unresolved: u128,
    pub settled: u128,
    /// Funds parked in recovery custody (claim bucket); not yet paid out.
    pub recovered: u128,
    pub uncommitted: u128,
}

impl AssetTotals {
    pub fn exposure(&self, asset: &str) -> Result<ExposurePartition, LedgerError> {
        let bad = |reason: &str| LedgerError::ConservationViolation {
            asset: asset.to_owned(),
            reason: reason.to_owned(),
        };
        let pos = |v: i128, name: &str| {
            u128::try_from(v).map_err(|_| bad(&format!("negative {name} bucket balance ({v})")))
        };
        let free = pos(self.free, "free")?;
        let reserved = pos(self.held, "held")?;
        let observed = free
            .checked_add(reserved)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let settled = pos(self.deposit, "deposit")?
            .checked_add(pos(self.beneficiary, "beneficiary")?)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        Ok(ExposurePartition {
            observed,
            reserved,
            in_flight: pos(self.transit, "transit")?,
            unresolved: pos(self.discrepancy, "discrepancy")?,
            settled,
            recovered: pos(self.claim, "claim")?,
            uncommitted: observed
                .checked_sub(reserved)
                .ok_or(LedgerError::ArithmeticOverflow)?,
        })
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LedgerState {
    entries: Vec<LedgerEntry>,
    by_posting_key: BTreeMap<(Id, Hash), usize>,
    totals: BTreeMap<(Id, Id, AssetId), AssetTotals>,
    adjusted_originals: BTreeSet<(Id, Hash)>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PostOutcome {
    pub applied: Vec<LedgerEntry>,
    pub deduplicated: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BridgePairCheck {
    pub source_asset: AssetId,
    pub destination_asset: AssetId,
    pub source_decimals: u8,
    pub destination_decimals: u8,
    pub source_gross: u128,
    pub destination_actual: u128,
    pub destination_fee: u128,
}

impl LedgerState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &[LedgerEntry] {
        &self.entries
    }

    pub fn totals(&self, org_id: &str, treasury_id: &str, asset: &str) -> AssetTotals {
        self.totals
            .get(&(org_id.to_owned(), treasury_id.to_owned(), asset.to_owned()))
            .cloned()
            .unwrap_or_default()
    }

    /// Exposure for one tenant key only; another treasury sharing the asset never contributes.
    pub fn exposure(
        &self,
        org_id: &str,
        treasury_id: &str,
        asset: &str,
    ) -> Result<ExposurePartition, LedgerError> {
        self.totals(org_id, treasury_id, asset).exposure(asset)
    }

    pub fn all_totals(&self) -> &BTreeMap<(Id, Id, AssetId), AssetTotals> {
        &self.totals
    }

    pub fn get_by_posting_key(&self, org_id: &str, posting_key: &str) -> Option<&LedgerEntry> {
        let idx = self
            .by_posting_key
            .get(&(org_id.to_owned(), posting_key.to_owned()))?;
        self.entries.get(*idx)
    }

    pub fn verify_conservation(&self) -> Result<(), LedgerError> {
        for ((_, _, asset), totals) in &self.totals {
            if !totals.is_balanced() {
                return Err(LedgerError::ConservationViolation {
                    asset: asset.clone(),
                    reason: format!(
                        "unbalanced debits ({}) vs credits ({}) or non-zero bucket sum",
                        totals.debit_total, totals.credit_total
                    ),
                });
            }
            for (name, val) in [
                ("held", totals.held),
                ("transit", totals.transit),
                ("fees", totals.fees),
                ("claim", totals.claim),
                ("deposit", totals.deposit),
                ("beneficiary", totals.beneficiary),
                ("discrepancy", totals.discrepancy),
            ] {
                if val < 0 {
                    return Err(LedgerError::ConservationViolation {
                        asset: asset.clone(),
                        reason: format!("negative {name} bucket balance ({val})"),
                    });
                }
            }
            if totals.free_overdrawn() {
                return Err(LedgerError::ConservationViolation {
                    asset: asset.clone(),
                    reason: format!("free balance overdrawn ({})", totals.free),
                });
            }
        }
        Ok(())
    }
}

pub fn post(
    state: &mut LedgerState,
    proposals: &[PostingProposal],
) -> Result<PostOutcome, LedgerError> {
    post_internal(state, proposals, false)
}

pub fn post_adjustment(
    state: &mut LedgerState,
    spec: AdjustmentSpec,
) -> Result<PostOutcome, LedgerError> {
    if !is_valid_uuid(&spec.org_id) {
        return Err(LedgerError::InvalidIdentifier("org_id"));
    }
    if !is_valid_uuid(&spec.treasury_id) {
        return Err(LedgerError::InvalidIdentifier("treasury_id"));
    }
    if !is_valid_uuid(&spec.trace_id) {
        return Err(LedgerError::InvalidIdentifier("trace_id"));
    }
    if !is_valid_uuid(&spec.first_reviewer_id) {
        return Err(LedgerError::InvalidIdentifier("first_reviewer_id"));
    }
    if !is_valid_uuid(&spec.second_reviewer_id) {
        return Err(LedgerError::InvalidIdentifier("second_reviewer_id"));
    }
    if spec.first_reviewer_id == spec.second_reviewer_id {
        return Err(LedgerError::AdjustmentInvalid(
            "two distinct reviewers are required",
        ));
    }
    if spec.reason.trim().is_empty() || spec.reason.len() > 256 {
        return Err(LedgerError::AdjustmentInvalid(
            "reason must be 1..=256 chars",
        ));
    }
    if !is_valid_hash(&spec.original_posting_key) {
        return Err(LedgerError::InvalidIdentifier("original_posting_key"));
    }
    if !is_valid_hash(&spec.reversal_posting_key) {
        return Err(LedgerError::InvalidIdentifier("reversal_posting_key"));
    }
    if spec.original_posting_key == spec.reversal_posting_key
        || spec.original_posting_key == spec.replacement.posting_key
        || spec.reversal_posting_key == spec.replacement.posting_key
    {
        return Err(LedgerError::AdjustmentInvalid(
            "original, reversal, and replacement posting keys must be distinct",
        ));
    }

    let orig = state
        .get_by_posting_key(&spec.org_id, &spec.original_posting_key)
        .cloned()
        .ok_or_else(|| LedgerError::OriginalEntryNotFound {
            posting_key: spec.original_posting_key.clone(),
        })?;

    if orig.treasury_id != spec.treasury_id {
        return Err(LedgerError::AdjustmentInvalid(
            "original entry belongs to a different treasury",
        ));
    }
    if spec.replacement.org_id != spec.org_id || spec.replacement.treasury_id != spec.treasury_id {
        return Err(LedgerError::AdjustmentInvalid(
            "replacement entry org/treasury mismatch",
        ));
    }

    let adj_key = (spec.org_id.clone(), spec.original_posting_key.clone());
    if state.adjusted_originals.contains(&adj_key) {
        // Idempotent replay only if reversal and replacement both already exist identically.
        let reversal_expected = PostingProposal {
            org_id: orig.org_id.clone(),
            treasury_id: orig.treasury_id.clone(),
            asset: orig.asset.clone(),
            debit: orig.credit.clone(),
            credit: orig.debit.clone(),
            amount: orig.amount.clone(),
            evidence_id: spec.replacement.evidence_id.clone(),
            posting_key: spec.reversal_posting_key.clone(),
            occurred_at: spec.replacement.occurred_at.clone(),
            entry_id: None,
        };
        return post_internal(state, &[reversal_expected, spec.replacement], true);
    }

    let reversal = PostingProposal {
        org_id: orig.org_id,
        treasury_id: orig.treasury_id,
        asset: orig.asset,
        debit: orig.credit,
        credit: orig.debit,
        amount: orig.amount,
        evidence_id: spec.replacement.evidence_id.clone(),
        posting_key: spec.reversal_posting_key,
        occurred_at: spec.replacement.occurred_at.clone(),
        entry_id: None,
    };

    let outcome = post_internal(state, &[reversal, spec.replacement], true)?;
    state.adjusted_originals.insert(adj_key);
    Ok(outcome)
}

fn post_internal(
    state: &mut LedgerState,
    proposals: &[PostingProposal],
    allow_reversal_flow: bool,
) -> Result<PostOutcome, LedgerError> {
    let mut staged_entries: Vec<LedgerEntry> = Vec::new();
    let mut staged_keys: BTreeMap<(Id, Hash), LedgerEntry> = BTreeMap::new();
    let mut staged_totals = state.totals.clone();
    let mut deduplicated = 0usize;
    let mut bridge_returns: BTreeSet<(Id, Id, AssetId)> = BTreeSet::new();

    for proposal in proposals {
        validate_proposal_fields(proposal, allow_reversal_flow)?;
        let amount_val = parse_positive_amount(&proposal.amount)?;

        let entry_id = match &proposal.entry_id {
            Some(id) => {
                if !is_valid_uuid(id) {
                    return Err(LedgerError::InvalidIdentifier("entry_id"));
                }
                id.clone()
            }
            None => derive_entry_id(&proposal.org_id, &proposal.posting_key),
        };

        let candidate = LedgerEntry {
            id: entry_id,
            org_id: proposal.org_id.clone(),
            treasury_id: proposal.treasury_id.clone(),
            asset: proposal.asset.clone(),
            debit: proposal.debit.clone(),
            credit: proposal.credit.clone(),
            amount: proposal.amount.clone(),
            evidence_id: proposal.evidence_id.clone(),
            posting_key: proposal.posting_key.clone(),
            occurred_at: proposal.occurred_at.clone(),
        };

        let dedup_key = (proposal.org_id.clone(), proposal.posting_key.clone());
        if let Some(&existing_idx) = state.by_posting_key.get(&dedup_key) {
            let existing = &state.entries[existing_idx];
            if entries_semantically_equal(existing, &candidate) {
                deduplicated += 1;
                continue;
            }
            return Err(LedgerError::PostingConflict {
                posting_key: proposal.posting_key.clone(),
            });
        }
        if let Some(existing) = staged_keys.get(&dedup_key) {
            if entries_semantically_equal(existing, &candidate) {
                deduplicated += 1;
                continue;
            }
            return Err(LedgerError::PostingConflict {
                posting_key: proposal.posting_key.clone(),
            });
        }

        let totals_key = (
            proposal.org_id.clone(),
            proposal.treasury_id.clone(),
            proposal.asset.clone(),
        );
        if !allow_reversal_flow
            && proposal.debit == Bucket::Free
            && proposal.credit == Bucket::Bridge
        {
            bridge_returns.insert(totals_key.clone());
        }
        let asset_totals = staged_totals.entry(totals_key).or_default();
        asset_totals.apply(&proposal.debit, &proposal.credit, amount_val)?;
        if !asset_totals.is_balanced() {
            return Err(LedgerError::ConservationViolation {
                asset: proposal.asset.clone(),
                reason: "double-entry debits and credits must match".to_owned(),
            });
        }

        staged_keys.insert(dedup_key, candidate.clone());
        staged_entries.push(candidate);
    }

    // SET-07: same predicate as verify_conservation, judged on the whole batch so a reversal may be repaid
    // by its replacement. Bridge may go negative as destination funding source, but a Bridge->Free return
    // may never be paid from an unfunded Bridge. Free must never go negative, except on a pure gas-payer
    // asset (only Free/Fees active: externally paid native fees, never treasury-funded).
    for (key @ (_, _, asset), totals) in &staged_totals {
        if totals.free_overdrawn() {
            return Err(LedgerError::Overdraw {
                asset: asset.clone(),
                bucket: Bucket::Free,
            });
        }
        if totals.bridge < 0 && bridge_returns.contains(key) {
            return Err(LedgerError::Overdraw {
                asset: asset.clone(),
                bucket: Bucket::Bridge,
            });
        }
        for (bucket, value) in [
            (Bucket::Held, totals.held),
            (Bucket::Transit, totals.transit),
            (Bucket::Fees, totals.fees),
            (Bucket::Claim, totals.claim),
            (Bucket::Deposit, totals.deposit),
            (Bucket::Beneficiary, totals.beneficiary),
            (Bucket::Discrepancy, totals.discrepancy),
        ] {
            if value < 0 {
                return Err(LedgerError::Overdraw {
                    asset: asset.clone(),
                    bucket,
                });
            }
        }
    }

    // Commit staged state atomically after all validations succeed.
    for entry in &staged_entries {
        let idx = state.entries.len();
        state.entries.push(entry.clone());
        state
            .by_posting_key
            .insert((entry.org_id.clone(), entry.posting_key.clone()), idx);
    }
    state.totals = staged_totals;

    Ok(PostOutcome {
        applied: staged_entries,
        deduplicated,
    })
}

fn validate_proposal_fields(
    proposal: &PostingProposal,
    allow_reversal_flow: bool,
) -> Result<(), LedgerError> {
    if !is_valid_uuid(&proposal.org_id) {
        return Err(LedgerError::InvalidIdentifier("org_id"));
    }
    if !is_valid_uuid(&proposal.treasury_id) {
        return Err(LedgerError::InvalidIdentifier("treasury_id"));
    }
    if proposal.asset.is_empty() || proposal.asset.len() > 150 {
        return Err(LedgerError::InvalidIdentifier("asset"));
    }
    if !is_valid_hash(&proposal.evidence_id) {
        return Err(LedgerError::InvalidIdentifier("evidence_id"));
    }
    if !is_valid_hash(&proposal.posting_key) {
        return Err(LedgerError::InvalidIdentifier("posting_key"));
    }
    if !is_valid_rfc3339_utc(&proposal.occurred_at) {
        return Err(LedgerError::InvalidIdentifier("occurred_at"));
    }
    if proposal.debit == proposal.credit {
        return Err(LedgerError::SameBucket(proposal.debit.clone()));
    }
    if !allow_reversal_flow && !is_allowed_bucket_flow(&proposal.debit, &proposal.credit) {
        return Err(LedgerError::InvalidBucketFlow {
            debit: proposal.debit.clone(),
            credit: proposal.credit.clone(),
        });
    }
    Ok(())
}

fn entries_semantically_equal(a: &LedgerEntry, b: &LedgerEntry) -> bool {
    a.org_id == b.org_id
        && a.treasury_id == b.treasury_id
        && a.asset == b.asset
        && a.debit == b.debit
        && a.credit == b.credit
        && a.amount == b.amount
        && a.evidence_id == b.evidence_id
        && a.posting_key == b.posting_key
}

pub const fn is_allowed_bucket_flow(debit: &Bucket, credit: &Bucket) -> bool {
    matches!(
        (credit, debit),
        (Bucket::Opening, Bucket::Free)
            | (Bucket::Opening, Bucket::Bridge)
            | (Bucket::Opening, Bucket::Discrepancy)
            | (Bucket::Free, Bucket::Held)
            | (Bucket::Free, Bucket::Transit)
            | (Bucket::Free, Bucket::Fees)
            | (Bucket::Free, Bucket::Discrepancy)
            | (Bucket::Held, Bucket::Free)
            | (Bucket::Held, Bucket::Transit)
            | (Bucket::Transit, Bucket::Fees)
            | (Bucket::Transit, Bucket::Bridge)
            | (Bucket::Transit, Bucket::Discrepancy)
            | (Bucket::Bridge, Bucket::Claim)
            | (Bucket::Bridge, Bucket::Beneficiary)
            | (Bucket::Bridge, Bucket::Free)
            | (Bucket::Bridge, Bucket::Discrepancy)
            | (Bucket::Claim, Bucket::Deposit)
            | (Bucket::Claim, Bucket::Beneficiary)
            | (Bucket::Discrepancy, Bucket::Free)
            | (Bucket::Discrepancy, Bucket::Bridge)
    )
}

pub fn verify_bridge_pair(pair: &BridgePairCheck) -> Result<(), LedgerError> {
    if pair.source_gross == 0 || pair.destination_actual == 0 {
        return Err(LedgerError::ZeroAmount);
    }
    let expected_dest_gross = scale_amount_exact(
        pair.source_gross,
        pair.source_decimals,
        pair.destination_decimals,
    )?;
    let observed_dest_total = pair
        .destination_actual
        .checked_add(pair.destination_fee)
        .ok_or(LedgerError::ArithmeticOverflow)?;
    if observed_dest_total != expected_dest_gross {
        return Err(LedgerError::ConservationViolation {
            asset: pair.destination_asset.clone(),
            reason: format!(
                "cross-network bridge mismatch: expected {expected_dest_gross}, observed {} (actual {} + fee {})",
                observed_dest_total, pair.destination_actual, pair.destination_fee
            ),
        });
    }
    Ok(())
}

pub fn scale_amount_exact(
    amount: u128,
    from_decimals: u8,
    to_decimals: u8,
) -> Result<u128, LedgerError> {
    if from_decimals == to_decimals {
        return Ok(amount);
    }
    if from_decimals > to_decimals {
        let diff = u32::from(from_decimals - to_decimals);
        let factor = 10u128
            .checked_pow(diff)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        if !amount.is_multiple_of(factor) {
            return Err(LedgerError::InvalidAmount(format!(
                "dust rejected: {amount} not divisible by 10^{diff}"
            )));
        }
        Ok(amount / factor)
    } else {
        let diff = u32::from(to_decimals - from_decimals);
        let factor = 10u128
            .checked_pow(diff)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let scaled = amount
            .checked_mul(factor)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        if scaled > MAX_CANONICAL_AMOUNT {
            return Err(LedgerError::InvalidAmount(scaled.to_string()));
        }
        Ok(scaled)
    }
}

pub fn available_balance(
    latest_finalized_spendable: u128,
    still_held_gross: u128,
    unreflected_finalized_debits: u128,
) -> (u128, bool) {
    let deductions = still_held_gross.saturating_add(unreflected_finalized_debits);
    if latest_finalized_spendable < deductions {
        (0, true)
    } else {
        (latest_finalized_spendable - deductions, false)
    }
}

pub fn parse_canonical_amount(raw: &str) -> Result<u128, LedgerError> {
    if raw.is_empty() || raw.len() > 38 {
        return Err(LedgerError::InvalidAmount(raw.to_owned()));
    }
    let bytes = raw.as_bytes();
    if bytes.len() > 1 && bytes[0] == b'0' {
        return Err(LedgerError::InvalidAmount(raw.to_owned()));
    }
    if !bytes.iter().all(|b| b.is_ascii_digit()) {
        return Err(LedgerError::InvalidAmount(raw.to_owned()));
    }
    let value = raw
        .parse::<u128>()
        .map_err(|_| LedgerError::InvalidAmount(raw.to_owned()))?;
    if value > MAX_CANONICAL_AMOUNT {
        return Err(LedgerError::InvalidAmount(raw.to_owned()));
    }
    Ok(value)
}

pub fn parse_positive_amount(raw: &str) -> Result<u128, LedgerError> {
    let value = parse_canonical_amount(raw)?;
    if value == 0 {
        return Err(LedgerError::ZeroAmount);
    }
    Ok(value)
}

pub fn derive_posting_key(org_id: &str, subject_id: &str, leg: &str, evidence_id: &str) -> Hash {
    let mut preimage =
        Vec::with_capacity(64 + org_id.len() + subject_id.len() + leg.len() + evidence_id.len());
    preimage.extend_from_slice(b"ORBITRA/POST/1\0");
    push_len_prefixed(&mut preimage, org_id.as_bytes());
    push_len_prefixed(&mut preimage, subject_id.as_bytes());
    push_len_prefixed(&mut preimage, leg.as_bytes());
    push_len_prefixed(&mut preimage, evidence_id.as_bytes());
    hex_0x(&sha256(&preimage))
}

pub fn derive_entry_id(org_id: &str, posting_key: &str) -> Id {
    let mut preimage = Vec::with_capacity(32 + org_id.len() + posting_key.len());
    preimage.extend_from_slice(b"ORBITRA/ENTRY/1\0");
    push_len_prefixed(&mut preimage, org_id.as_bytes());
    push_len_prefixed(&mut preimage, posting_key.as_bytes());
    uuid_v4_from_hash(&sha256(&preimage))
}

pub(crate) fn derive_scoped_uuid(domain: &[u8], parts: &[&str]) -> Id {
    let mut preimage = Vec::with_capacity(64);
    preimage.extend_from_slice(domain);
    preimage.push(0);
    for part in parts {
        push_len_prefixed(&mut preimage, part.as_bytes());
    }
    uuid_v4_from_hash(&sha256(&preimage))
}

pub fn derive_scoped_hash(domain: &[u8], parts: &[&str]) -> Hash {
    hex_0x(&scoped_digest(domain, parts))
}

pub(crate) fn scoped_digest(domain: &[u8], parts: &[&str]) -> [u8; 32] {
    let mut preimage = Vec::with_capacity(64);
    preimage.extend_from_slice(domain);
    preimage.push(0);
    for part in parts {
        push_len_prefixed(&mut preimage, part.as_bytes());
    }
    sha256(&preimage)
}

/// EVD-02 leg id: keccak256(ASCII "ORBITRA/LEG/1" || plan digest || u8 position), no delimiter.
pub(crate) fn leg_id(plan_digest: &[u8; 32], position: u8) -> Hash {
    use sha3::{Digest, Keccak256};
    let mut hasher = Keccak256::new();
    hasher.update(b"ORBITRA/LEG/1");
    hasher.update(plan_digest);
    hasher.update([position]);
    hex_0x(&hasher.finalize().into())
}

fn push_len_prefixed(out: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
}

fn uuid_v4_from_hash(digest: &[u8; 32]) -> Id {
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub(crate) fn hex_0x(digest: &[u8; 32]) -> Hash {
    let mut out = String::with_capacity(66);
    out.push_str("0x");
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for byte in digest {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub(crate) fn is_valid_hash(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 66
        && b[0] == b'0'
        && b[1] == b'x'
        && b[2..]
            .iter()
            .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn is_valid_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (idx, &c) in b.iter().enumerate() {
        if matches!(idx, 8 | 13 | 18 | 23) {
            if c != b'-' {
                return false;
            }
        } else if !matches!(c, b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
    }
    true
}

pub(crate) fn is_valid_rfc3339_utc(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 20 {
        return false;
    }
    if b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return false;
    }
    for (idx, &c) in b.iter().enumerate() {
        if matches!(idx, 4 | 7 | 10 | 13 | 16 | 19) {
            continue;
        }
        if !c.is_ascii_digit() {
            return false;
        }
    }
    true
}

pub(crate) const fn bucket_name(bucket: &Bucket) -> &'static str {
    match bucket {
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

pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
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

    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let (chunks, _) = padded.as_chunks::<64>();
    for chunk in chunks {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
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

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

// ---- Liquidity pool mandates and weighted allocation (T-LIQ01..03) ----

/// One contributor's mandate: bound to an exact source account and asset.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Mandate {
    pub contributor: String,
    pub source: String,
    pub asset: String,
    pub weight: u128,
    pub balance: u128,
    pub allowance: u128,
    pub cap: u128,
    pub redistribute_consent: bool,
    pub revoked: bool,
}

impl Mandate {
    pub fn capacity(&self) -> u128 {
        self.balance.min(self.allowance).min(self.cap)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PoolError {
    Revoked(String),
    SourceMismatch(String),
    AssetMismatch(String),
    ZeroWeight(String),
    DuplicateContributor(String),
    EmptyPool,
    Overflow,
    InsufficientLeftoverCapacity { uncovered: u128, available: u128 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PoolPlan {
    pub asset: String,
    /// Sorted by contributor id; only non-zero amounts.
    pub allocations: Vec<(String, u128)>,
    pub uncovered: u128,
}

/// A mandate authorises exactly (source, asset) and only while not revoked.
pub fn authorize_mandate<'a>(
    mandates: &'a [Mandate],
    contributor: &str,
    source: &str,
    asset: &str,
) -> Result<&'a Mandate, PoolError> {
    let m = mandates
        .iter()
        .find(|m| m.contributor == contributor)
        .ok_or_else(|| PoolError::SourceMismatch(contributor.to_string()))?;
    if m.revoked {
        return Err(PoolError::Revoked(contributor.to_string()));
    }
    if m.source != source {
        return Err(PoolError::SourceMismatch(contributor.to_string()));
    }
    if m.asset != asset {
        return Err(PoolError::AssetMismatch(contributor.to_string()));
    }
    Ok(m)
}

/// Weighted largest-remainder split of `amount`, clamped to each capacity.
/// Clamped excess is reported as `uncovered`, never silently moved (see `redistribute_shortfall`).
pub fn allocate_weighted(
    mandates: &[Mandate],
    asset: &str,
    amount: u128,
) -> Result<PoolPlan, PoolError> {
    let mut seen = BTreeSet::new();
    let mut active: Vec<&Mandate> = Vec::new();
    for m in mandates {
        if !seen.insert(m.contributor.as_str()) {
            return Err(PoolError::DuplicateContributor(m.contributor.clone()));
        }
        if m.revoked {
            return Err(PoolError::Revoked(m.contributor.clone()));
        }
        if m.asset != asset {
            return Err(PoolError::AssetMismatch(m.contributor.clone()));
        }
        if m.weight == 0 {
            return Err(PoolError::ZeroWeight(m.contributor.clone()));
        }
        active.push(m);
    }
    if active.is_empty() {
        return Err(PoolError::EmptyPool);
    }
    active.sort_by(|a, b| a.contributor.cmp(&b.contributor));
    let total_w = active
        .iter()
        .try_fold(0u128, |s, m| s.checked_add(m.weight))
        .ok_or(PoolError::Overflow)?;
    let mut rows: Vec<(usize, u128, u128)> = Vec::new(); // (idx, base, remainder)
    let mut given = 0u128;
    for (i, m) in active.iter().enumerate() {
        let num = amount.checked_mul(m.weight).ok_or(PoolError::Overflow)?;
        let base = num / total_w;
        given += base;
        rows.push((i, base, num % total_w));
    }
    let mut left = amount - given;
    let mut order: Vec<usize> = (0..rows.len()).collect();
    // largest remainder first; ties by contributor id (already sorted)
    order.sort_by(|&a, &b| rows[b].2.cmp(&rows[a].2).then(a.cmp(&b)));
    for &i in &order {
        if left == 0 {
            break;
        }
        rows[i].1 += 1;
        left -= 1;
    }
    let mut uncovered = 0u128;
    let mut allocations = Vec::new();
    for (i, base, _) in rows {
        let m = active[i];
        let take = base.min(m.capacity());
        uncovered += base - take;
        if take > 0 {
            allocations.push((m.contributor.clone(), take));
        }
    }
    Ok(PoolPlan {
        asset: asset.to_string(),
        allocations,
        uncovered,
    })
}

/// Move uncovered shortfall onto consenting contributors with leftover capacity.
/// Fails closed (plan unchanged, caller holds) if consent+capacity cannot cover all of it.
pub fn redistribute_shortfall(
    plan: &PoolPlan,
    mandates: &[Mandate],
) -> Result<PoolPlan, PoolError> {
    if plan.uncovered == 0 {
        return Ok(plan.clone());
    }
    let mut amounts: BTreeMap<String, u128> = plan.allocations.iter().cloned().collect();
    let mut room: Vec<(String, u128)> = mandates
        .iter()
        .filter(|m| m.redistribute_consent && !m.revoked && m.asset == plan.asset)
        .map(|m| {
            (
                m.contributor.clone(),
                m.capacity()
                    - amounts
                        .get(&m.contributor)
                        .copied()
                        .unwrap_or(0)
                        .min(m.capacity()),
            )
        })
        .collect();
    room.sort();
    let available: u128 = room.iter().map(|r| r.1).sum();
    if available < plan.uncovered {
        return Err(PoolError::InsufficientLeftoverCapacity {
            uncovered: plan.uncovered,
            available,
        });
    }
    let mut left = plan.uncovered;
    for (c, r) in room {
        let t = r.min(left);
        if t > 0 {
            *amounts.entry(c).or_insert(0) += t;
            left -= t;
        }
    }
    Ok(PoolPlan {
        asset: plan.asset.clone(),
        allocations: amounts.into_iter().collect(),
        uncovered: 0,
    })
}

/// Re-verify a previewed plan against current mandates just before commit.
pub fn recheck_plan(plan: &PoolPlan, mandates: &[Mandate]) -> Result<(), PoolError> {
    for (c, amt) in &plan.allocations {
        let m = mandates
            .iter()
            .find(|m| &m.contributor == c)
            .ok_or_else(|| PoolError::SourceMismatch(c.clone()))?;
        if m.revoked {
            return Err(PoolError::Revoked(c.clone()));
        }
        if m.asset != plan.asset || *amt > m.capacity() {
            return Err(PoolError::AssetMismatch(c.clone()));
        }
    }
    Ok(())
}

// ---- Multi-leg settlement plans (T-SET02..06, 10, 11, 13, 14, T-REL06) ----

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LegAmount {
    Fixed(u128),
    Bps(u32),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Leg {
    pub recipient: String,
    pub network: String,
    pub amount: LegAmount,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementPlan {
    pub asset: String,
    pub legs: Vec<Leg>,
    pub fee_cap: u128,
    pub sponsor_atoms: u128,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlanError {
    LegCount(usize),
    ZeroAmount,
    DuplicateDestination,
    WrongNetwork(String),
    FixedExceedsNet,
    ResidualUnallocated(u128),
    BpsSum(u32),
    BpsRange,
    Overflow,
    ApprovalDigestMismatch,
    SponsorExhausted,
    SponsorAlreadyReserved,
    AdapterNotRegistered,
    AdapterMismatch,
    ClosedLeg,
    LegNotRejected,
    AlreadyResolved,
    AmendAfterDispatch,
    ShortOutput { min: u128, observed: u128 },
    WrongBeneficiary,
    PartialPull,
    ResidualAllowance,
}

/// Digest over the ordered legs and fee/sponsor terms: any edit or reorder changes it.
pub fn plan_digest(p: &SettlementPlan) -> Hash {
    let mut parts: Vec<String> = vec![
        p.asset.clone(),
        p.fee_cap.to_string(),
        p.sponsor_atoms.to_string(),
    ];
    for l in &p.legs {
        parts.push(l.recipient.clone());
        parts.push(l.network.clone());
        parts.push(match l.amount {
            LegAmount::Fixed(a) => format!("f{a}"),
            LegAmount::Bps(b) => format!("b{b}"),
        });
    }
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    derive_scoped_hash(b"orbitra:settlement-plan:v1", &refs)
}

/// An approval is bound to one digest; it carries no signatures over to an edited plan.
pub fn approval_valid(approved_digest: &str, plan: &SettlementPlan) -> Result<(), PlanError> {
    if approved_digest == plan_digest(plan) {
        Ok(())
    } else {
        Err(PlanError::ApprovalDigestMismatch)
    }
}

pub fn plan_leg_id(digest: &str, position: usize) -> Hash {
    derive_scoped_hash(b"orbitra:leg:v1", &[digest, &position.to_string()])
}

pub fn validate_legs(legs: &[Leg], network: &str) -> Result<(), PlanError> {
    if legs.is_empty() || legs.len() > 5 {
        return Err(PlanError::LegCount(legs.len()));
    }
    let mut seen = BTreeSet::new();
    for l in legs {
        if matches!(l.amount, LegAmount::Fixed(0) | LegAmount::Bps(0)) {
            return Err(PlanError::ZeroAmount);
        }
        if l.network != network {
            return Err(PlanError::WrongNetwork(l.network.clone()));
        }
        if !seen.insert((l.network.as_str(), l.recipient.as_str())) {
            return Err(PlanError::DuplicateDestination);
        }
    }
    Ok(())
}

/// Fixed legs first; bps legs split the residual by floor, then one atom each to the largest
/// remainders, ties to the earliest leg (financial.md). Output always sums to exactly `net`; a fully
/// fixed plan that leaves a residual is refused.
pub fn allocate_legs(net: u128, legs: &[Leg]) -> Result<Vec<u128>, PlanError> {
    let mut fixed = 0u128;
    let mut bps_sum = 0u32;
    for l in legs {
        match l.amount {
            LegAmount::Fixed(a) => fixed = fixed.checked_add(a).ok_or(PlanError::Overflow)?,
            LegAmount::Bps(b) => {
                if b > 10_000 {
                    return Err(PlanError::BpsRange);
                }
                bps_sum += b;
            }
        }
    }
    if fixed > net {
        return Err(PlanError::FixedExceedsNet);
    }
    if bps_sum != 0 && bps_sum != 10_000 {
        return Err(PlanError::BpsSum(bps_sum));
    }
    let rest = net - fixed;
    if bps_sum == 0 && rest > 0 {
        return Err(PlanError::ResidualUnallocated(rest));
    }
    let mut out = Vec::with_capacity(legs.len());
    let mut given = 0u128;
    let mut remainders = Vec::new();
    for (i, l) in legs.iter().enumerate() {
        match l.amount {
            LegAmount::Fixed(a) => out.push(a),
            LegAmount::Bps(b) => {
                // floor(rest*b/10000) without overflow at u128::MAX
                let b = u128::from(b);
                let low = (rest % 10_000) * b;
                let v = (rest / 10_000) * b + low / 10_000;
                given += v;
                remainders.push((low % 10_000, i));
                out.push(v);
            }
        }
    }
    remainders.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    // Fewer leftover atoms than bps legs, because each floor drops less than one.
    for (_, i) in remainders.into_iter().take((rest - given) as usize) {
        out[i] += 1;
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LegState {
    Pending,
    Applied,
    Rejected,
    Retried,
    Reclaimed,
}

/// Per-leg recovery: only a Rejected leg may be retried or reclaimed, exactly one of them.
pub fn resolve_leg(state: &mut LegState, retry: bool) -> Result<(), PlanError> {
    match *state {
        LegState::Applied | LegState::Reclaimed | LegState::Retried => Err(PlanError::ClosedLeg),
        LegState::Pending => Err(PlanError::LegNotRejected),
        LegState::Rejected => {
            *state = if retry {
                LegState::Retried
            } else {
                LegState::Reclaimed
            };
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Sponsorship {
    pub allowance: u128,
    pub reserved: u128,
    pub approved_digest: Option<Hash>,
}

impl Sponsorship {
    pub fn reserve(&mut self, plan: &SettlementPlan) -> Result<(), PlanError> {
        if self.reserved != 0 {
            return Err(PlanError::SponsorAlreadyReserved);
        }
        if plan.sponsor_atoms > self.allowance {
            return Err(PlanError::SponsorExhausted);
        }
        self.allowance -= plan.sponsor_atoms;
        self.reserved = plan.sponsor_atoms;
        self.approved_digest = Some(plan_digest(plan));
        Ok(())
    }
    /// Self-pay fallback: drops the approval and releases the unused reservation once.
    pub fn switch_to_self_pay(&mut self) -> u128 {
        let r = std::mem::take(&mut self.reserved);
        self.allowance += r;
        self.approved_digest = None;
        r
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdapterId {
    pub address: String,
    pub code_hash: String,
    pub version: u32,
    pub operation: String,
}

#[derive(Default)]
pub struct AdapterRegistry(BTreeSet<(String, String, u32, String)>);

impl AdapterRegistry {
    fn key(a: &AdapterId) -> (String, String, u32, String) {
        (
            a.address.clone(),
            a.code_hash.clone(),
            a.version,
            a.operation.clone(),
        )
    }
    pub fn register(&mut self, a: &AdapterId) {
        self.0.insert(Self::key(a));
    }
    pub fn unregister(&mut self, a: &AdapterId) {
        self.0.remove(&Self::key(a));
    }
    /// Gate for NEW dispatch only; existing beneficiary claims never consult the registry.
    pub fn can_dispatch(&self, a: &AdapterId) -> Result<(), PlanError> {
        if self.0.contains(&Self::key(a)) {
            Ok(())
        } else if self.0.iter().any(|k| k.0 == a.address) {
            Err(PlanError::AdapterMismatch)
        } else {
            Err(PlanError::AdapterNotRegistered)
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionObservation {
    pub observed_shares: u128,
    pub owner: String,
    pub pulled: u128,
    pub residual_allowance: u128,
}

/// Any failure means the action rolls back and the original claim stays intact.
pub fn check_action_outcome(
    min_shares: u128,
    expected_owner: &str,
    expected_pull: u128,
    o: &ActionObservation,
) -> Result<(), PlanError> {
    if o.owner != expected_owner {
        return Err(PlanError::WrongBeneficiary);
    }
    if o.pulled != expected_pull {
        return Err(PlanError::PartialPull);
    }
    if o.residual_allowance != 0 {
        return Err(PlanError::ResidualAllowance);
    }
    if o.observed_shares < min_shares {
        return Err(PlanError::ShortOutput {
            min: min_shares,
            observed: o.observed_shares,
        });
    }
    Ok(())
}

/// Amend only before dispatch could have occurred; the old digest is dead and approvals reset.
pub fn amend_plan(
    plan: &mut SettlementPlan,
    new_legs: Vec<Leg>,
    dispatch_possible: bool,
) -> Result<(Hash, Vec<String>), PlanError> {
    if dispatch_possible {
        return Err(PlanError::AmendAfterDispatch);
    }
    plan.legs = new_legs;
    Ok((plan_digest(plan), Vec::new()))
}
