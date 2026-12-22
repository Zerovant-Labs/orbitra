use crate::{ActionState, IntentAggregateState, ReceiptState, ReduceError};
use orbitra_rail_common::{AssetId, ClaimState, Hash, Id, Time};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MismatchKind {
    MissingExternalProof,
    AmountMismatch,
    DualSettlement,
    DuplicateCredit,
    OrphanObservation,
    UnbalancedLedger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileMismatch {
    pub intent_id: Option<Id>,
    pub kind: MismatchKind,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainObservation {
    pub intent_id: Id,
    pub attempt: u32,
    pub asset: AssetId,
    pub net_amount: u128,
    pub tx_hash: Hash,
    pub settled: bool,
    pub is_reclaim: bool,
    pub observed_at: Time,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileReport {
    pub matched_total: u128,
    pub unclaimed_receipts: Vec<Id>,
    pub orphan_actions: Vec<Hash>,
    pub mismatches: Vec<ReconcileMismatch>,
    pub healthy: bool,
}

pub fn reconcile(
    aggregates: &[IntentAggregateState],
    external_receipts: &[ChainObservation],
) -> Result<ReconcileReport, ReduceError> {
    let mut by_intent: BTreeMap<&str, &IntentAggregateState> = BTreeMap::new();
    for state in aggregates {
        if by_intent
            .insert(state.spec.intent_id.as_str(), state)
            .is_some()
        {
            return Err(ReduceError::InvalidInput(
                "duplicate intent_id in aggregates",
            ));
        }
    }

    let mut obs_by_intent: BTreeMap<&str, Vec<&ChainObservation>> = BTreeMap::new();
    let mut seen_settled_tx: BTreeMap<&str, &str> = BTreeMap::new();
    let mut orphan_actions: Vec<Hash> = Vec::new();
    let mut mismatches: Vec<ReconcileMismatch> = Vec::new();

    for obs in external_receipts {
        if obs.settled && !obs.tx_hash.is_empty() {
            if let Some(&prev_intent) = seen_settled_tx.get(obs.tx_hash.as_str()) {
                if prev_intent != obs.intent_id.as_str() {
                    mismatches.push(ReconcileMismatch {
                        intent_id: Some(obs.intent_id.clone()),
                        kind: MismatchKind::DuplicateCredit,
                        detail: format!(
                            "replayed tx_hash {} across intents {} and {}",
                            obs.tx_hash, prev_intent, obs.intent_id
                        ),
                    });
                }
            } else {
                seen_settled_tx.insert(obs.tx_hash.as_str(), obs.intent_id.as_str());
            }
        }

        if by_intent.contains_key(obs.intent_id.as_str()) {
            obs_by_intent
                .entry(obs.intent_id.as_str())
                .or_default()
                .push(obs);
        } else {
            orphan_actions.push(obs.tx_hash.clone());
            mismatches.push(ReconcileMismatch {
                intent_id: Some(obs.intent_id.clone()),
                kind: MismatchKind::OrphanObservation,
                detail: format!(
                    "orphan external observation {} for unknown intent {}",
                    obs.tx_hash, obs.intent_id
                ),
            });
        }
    }

    let mut matched_total: u128 = 0;
    let mut unclaimed_receipts: Vec<Id> = Vec::new();
    let mut any_reconciliation_required = false;

    for state in aggregates {
        let intent_id = &state.spec.intent_id;
        if state.reconciliation_required {
            any_reconciliation_required = true;
        }

        let obs_list = obs_by_intent
            .get(intent_id.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let mut intent_has_error = false;
        let has_ledger_entries = !state.ledger.entries().is_empty();
        let totals = state.ledger.totals(
            &state.spec.org_id,
            &state.spec.treasury_id,
            &state.spec.destination_asset,
        );

        if state.ledger.verify_conservation().is_err()
            || !totals.is_balanced()
            || totals.discrepancy != 0
        {
            mismatches.push(ReconcileMismatch {
                intent_id: Some(intent_id.clone()),
                kind: MismatchKind::UnbalancedLedger,
                detail: format!("ledger conservation failed for intent {intent_id}"),
            });
            intent_has_error = true;
        }

        let claim_abs = totals.claim.unsigned_abs();
        let deposit_abs = totals.deposit.unsigned_abs();
        let beneficiary_abs = totals.beneficiary.unsigned_abs();
        let bucket_total = claim_abs
            .checked_add(deposit_abs)
            .and_then(|v| v.checked_add(beneficiary_abs))
            .ok_or(ReduceError::InvalidInput(
                "ledger bucket conservation overflow",
            ))?;

        if totals.deposit != 0
            && totals.beneficiary != 0
            && totals.deposit.signum() == totals.beneficiary.signum()
        {
            mismatches.push(ReconcileMismatch {
                intent_id: Some(intent_id.clone()),
                kind: MismatchKind::DualSettlement,
                detail: format!(
                    "both Deposit and Beneficiary buckets populated for intent {intent_id}"
                ),
            });
            intent_has_error = true;
        } else if (totals.claim != 0
            && totals.deposit != 0
            && totals.claim.signum() != totals.deposit.signum())
            || (totals.claim != 0
                && totals.beneficiary != 0
                && totals.claim.signum() != totals.beneficiary.signum())
            || (totals.deposit != 0
                && totals.beneficiary != 0
                && totals.deposit.signum() != totals.beneficiary.signum())
        {
            mismatches.push(ReconcileMismatch {
                intent_id: Some(intent_id.clone()),
                kind: MismatchKind::UnbalancedLedger,
                detail: format!(
                    "opposing bucket signs across Claim/Deposit/Beneficiary for intent {intent_id}"
                ),
            });
            intent_has_error = true;
        }

        let is_funded_receipt = state.receipt == ReceiptState::Received
            || state.posted_receipt_actual > 0
            || state.recovery.is_some();

        if !is_funded_receipt {
            for obs in obs_list {
                if obs.settled {
                    orphan_actions.push(obs.tx_hash.clone());
                    mismatches.push(ReconcileMismatch {
                        intent_id: Some(intent_id.clone()),
                        kind: MismatchKind::OrphanObservation,
                        detail: format!(
                            "external settled tx {} observed without funded internal receipt",
                            obs.tx_hash
                        ),
                    });
                }
            }
            continue;
        }

        let expected_amount = resolve_expected_amount(state, has_ledger_entries, bucket_total);

        if has_ledger_entries && bucket_total > 0 && bucket_total != expected_amount {
            mismatches.push(ReconcileMismatch {
                intent_id: Some(intent_id.clone()),
                kind: MismatchKind::AmountMismatch,
                detail: format!(
                    "ledger bucket conservation total {bucket_total} != expected {expected_amount}"
                ),
            });
            intent_has_error = true;
        }

        if state.receipt == ReceiptState::Disputed {
            mismatches.push(ReconcileMismatch {
                intent_id: Some(intent_id.clone()),
                kind: MismatchKind::AmountMismatch,
                detail: format!("receipt marked Disputed for intent {intent_id}"),
            });
            intent_has_error = true;
        }

        for obs in obs_list {
            if obs.asset != state.spec.destination_asset {
                mismatches.push(ReconcileMismatch {
                    intent_id: Some(intent_id.clone()),
                    kind: MismatchKind::AmountMismatch,
                    detail: format!(
                        "asset mismatch on {}: expected {}, got {}",
                        obs.tx_hash, state.spec.destination_asset, obs.asset
                    ),
                });
                intent_has_error = true;
            }
        }

        let mut settled_actions: Vec<&ChainObservation> = Vec::new();
        let mut settled_reclaims: Vec<&ChainObservation> = Vec::new();
        for obs in obs_list {
            if obs.settled && obs.asset == state.spec.destination_asset {
                if obs.is_reclaim {
                    settled_reclaims.push(obs);
                } else {
                    settled_actions.push(obs);
                }
            }
        }

        let is_completed =
            state.action == ActionState::Completed || state.recovery == Some(ClaimState::Spent);
        let is_reclaimed = state.recovery == Some(ClaimState::Reclaimed);

        if (is_completed && is_reclaimed)
            || (!settled_actions.is_empty() && !settled_reclaims.is_empty())
            || (is_completed && !settled_reclaims.is_empty())
            || (is_reclaimed && !settled_actions.is_empty())
        {
            mismatches.push(ReconcileMismatch {
                intent_id: Some(intent_id.clone()),
                kind: MismatchKind::DualSettlement,
                detail: format!(
                    "retry/action settlement and reclaim conflict for intent {intent_id}"
                ),
            });
            intent_has_error = true;
        }

        if settled_actions.len() > 1 || settled_reclaims.len() > 1 {
            mismatches.push(ReconcileMismatch {
                intent_id: Some(intent_id.clone()),
                kind: MismatchKind::DuplicateCredit,
                detail: format!(
                    "multiple settled credits observed on-chain for intent {intent_id}"
                ),
            });
            intent_has_error = true;
        }

        if is_completed && !is_reclaimed {
            if settled_actions.is_empty() {
                mismatches.push(ReconcileMismatch {
                    intent_id: Some(intent_id.clone()),
                    kind: MismatchKind::MissingExternalProof,
                    detail: format!(
                        "completed action missing external settled proof for intent {intent_id}"
                    ),
                });
            } else if settled_actions.len() == 1 && settled_reclaims.is_empty() {
                let obs = settled_actions[0];
                if obs.net_amount != expected_amount {
                    mismatches.push(ReconcileMismatch {
                        intent_id: Some(intent_id.clone()),
                        kind: MismatchKind::AmountMismatch,
                        detail: format!(
                            "settled action amount {} != expected {}",
                            obs.net_amount, expected_amount
                        ),
                    });
                    intent_has_error = true;
                }
                if has_ledger_entries && claim_abs != 0 {
                    mismatches.push(ReconcileMismatch {
                        intent_id: Some(intent_id.clone()),
                        kind: MismatchKind::UnbalancedLedger,
                        detail: format!(
                            "completed intent {intent_id} still has Claim balance {claim_abs}"
                        ),
                    });
                    intent_has_error = true;
                }
                if !intent_has_error && !state.reconciliation_required {
                    matched_total = matched_total
                        .checked_add(obs.net_amount)
                        .ok_or(ReduceError::InvalidInput("matched_total overflow"))?;
                }
            }
        } else if is_reclaimed && !is_completed {
            if settled_reclaims.is_empty() {
                mismatches.push(ReconcileMismatch {
                    intent_id: Some(intent_id.clone()),
                    kind: MismatchKind::MissingExternalProof,
                    detail: format!(
                        "reclaimed intent missing external reclaim proof for intent {intent_id}"
                    ),
                });
            } else if settled_reclaims.len() == 1 && settled_actions.is_empty() {
                let obs = settled_reclaims[0];
                if obs.net_amount != expected_amount {
                    mismatches.push(ReconcileMismatch {
                        intent_id: Some(intent_id.clone()),
                        kind: MismatchKind::AmountMismatch,
                        detail: format!(
                            "reclaimed amount {} != expected {}",
                            obs.net_amount, expected_amount
                        ),
                    });
                    intent_has_error = true;
                }
                if has_ledger_entries && claim_abs != 0 {
                    mismatches.push(ReconcileMismatch {
                        intent_id: Some(intent_id.clone()),
                        kind: MismatchKind::UnbalancedLedger,
                        detail: format!(
                            "reclaimed intent {intent_id} still has Claim balance {claim_abs}"
                        ),
                    });
                    intent_has_error = true;
                }
                if !intent_has_error && !state.reconciliation_required {
                    matched_total = matched_total
                        .checked_add(obs.net_amount)
                        .ok_or(ReduceError::InvalidInput("matched_total overflow"))?;
                }
            }
        } else if !is_completed && !is_reclaimed {
            if settled_actions.is_empty() && settled_reclaims.is_empty() {
                if has_ledger_entries && (deposit_abs > 0 || beneficiary_abs > 0) {
                    mismatches.push(ReconcileMismatch {
                        intent_id: Some(intent_id.clone()),
                        kind: MismatchKind::UnbalancedLedger,
                        detail: format!(
                            "unsettled intent {intent_id} has non-zero Deposit/Beneficiary balance"
                        ),
                    });
                }
                unclaimed_receipts.push(intent_id.clone());
            } else {
                for obs in settled_actions.iter().chain(settled_reclaims.iter()) {
                    orphan_actions.push(obs.tx_hash.clone());
                    mismatches.push(ReconcileMismatch {
                        intent_id: Some(intent_id.clone()),
                        kind: MismatchKind::OrphanObservation,
                        detail: format!(
                            "external settled tx {} observed while internal claim remains unsettled",
                            obs.tx_hash
                        ),
                    });
                }
            }
        }
    }

    let healthy =
        mismatches.is_empty() && orphan_actions.is_empty() && !any_reconciliation_required;

    Ok(ReconcileReport {
        matched_total,
        unclaimed_receipts,
        orphan_actions,
        mismatches,
        healthy,
    })
}

fn resolve_expected_amount(
    state: &IntentAggregateState,
    has_ledger_entries: bool,
    bucket_total: u128,
) -> u128 {
    if state.posted_receipt_actual > 0 {
        if has_ledger_entries && bucket_total > 0 && bucket_total != state.posted_receipt_actual {
            if let (Some(actual), Some(fee)) = (state.receipt_actual, state.receipt_fee) {
                if actual == state.posted_receipt_actual
                    && actual.saturating_sub(fee) == bucket_total
                {
                    return bucket_total;
                }
            }
        }
        return state.posted_receipt_actual;
    }

    if let Some(actual) = state.receipt_actual {
        return actual.saturating_sub(state.receipt_fee.unwrap_or(0));
    }

    bucket_total
}

/// RISK-01: per-(org, treasury, asset) exposure for every journal key; each amount counted once.
pub fn exposure_report(
    ledger: &crate::ledger::LedgerState,
) -> Result<BTreeMap<(Id, Id, AssetId), crate::ledger::ExposurePartition>, crate::ledger::LedgerError>
{
    ledger
        .all_totals()
        .iter()
        .map(|(k, t)| Ok((k.clone(), t.exposure(&k.2)?)))
        .collect()
}
