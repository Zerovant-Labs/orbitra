#![allow(unused_imports)]

use crate::reconcile::{reconcile, ChainObservation, MismatchKind};
use crate::recovery::{eligible, resolve_competing_recovery_attempt, validate_recovery_request};
use crate::{
    parse_rfc3339_unix_secs, project_status, ActionState, DeliveryState, IntentAggregateState,
    IntentSpec, ProposalState, ReceiptState, ReduceError, RECOVERY_TIMEOUT_SECONDS,
};
use orbitra_rail_common::{Action, ClaimState, RouteId};

const VALID_UUID_PREFIX: &str = "00000000-0000-4000-8000-00000000000";

fn uuid_for(idx: u64) -> String {
    format!("00000000-0000-4000-8000-{idx:012x}")
}

fn make_reference_deposit_spec(intent_num: u64) -> IntentSpec {
    IntentSpec {
        org_id: format!("{VALID_UUID_PREFIX}1"),
        treasury_id: format!("{VALID_UUID_PREFIX}2"),
        intent_id: uuid_for(intent_num),
        route: RouteId::CctpSepoliaStellarUsdcV1,
        action_kind: Action::ReferenceDeposit,
        source_asset: "USDC".to_string(),
        destination_asset: "USDC".to_string(),
        source_decimals: 6,
        destination_decimals: 6,
        gross: 1_000_000,
        minimum: 990_000,
        fee_cap: 10_000,
        beneficiary: "GBENEFICIARY_TEST_ADDRESS".to_string(),
        assisted_funding: false,
    }
}

fn make_funded_claim_state(intent_num: u64, t0: u64, net_amount: u128) -> IntentAggregateState {
    let mut state = IntentAggregateState::new(make_reference_deposit_spec(intent_num))
        .expect("valid reference deposit intent spec");
    state.proposal = ProposalState::Dispatched;
    state.delivery = DeliveryState::Delivered;
    state.receipt = ReceiptState::Received;
    state.action = ActionState::ActionFailed;
    state.recovery = Some(ClaimState::Funded);
    state.last_attempt = 1;
    state.receipt_actual = Some(net_amount);
    state.receipt_fee = Some(0);
    state.posted_receipt_actual = net_amount;
    state.funded_at = Some(t0);
    state
}

#[test]
fn t009_recovery_claim_timelock_retry_and_mutual_exclusion() {
    let t0 = parse_rfc3339_unix_secs("2026-01-01T00:00:00Z").expect("valid timestamp");

    // 1. Before receipt arrives, neither retry nor reclaim is eligible.
    let mut unfunded =
        IntentAggregateState::new(make_reference_deposit_spec(100)).expect("valid spec");
    unfunded.proposal = ProposalState::Dispatched;
    unfunded.delivery = DeliveryState::Pending;
    unfunded.receipt = ReceiptState::None;
    let pre_receipt = eligible(&unfunded, t0).expect("eligibility computed");
    assert_eq!(pre_receipt.status, project_status(&unfunded));
    assert!(!pre_receipt.retry_eligible);
    assert!(!pre_receipt.reclaim_eligible);
    assert_eq!(pre_receipt.reason, "DELIVERY_PENDING");
    assert!(matches!(
        validate_recovery_request(&unfunded, true, t0),
        Err(ReduceError::InvalidInput(_))
    ));

    // 2. Destination revert after CCTP mint funds the recovery claim at t0.
    let mut state = make_funded_claim_state(101, t0, 995_000);

    // At t0 + 86_399 (1 second before 24h timelock): retry allowed, reclaim blocked.
    let before_unlock = t0 + RECOVERY_TIMEOUT_SECONDS - 1;
    let elig_before = eligible(&state, before_unlock).expect("eligibility before unlock");
    assert_eq!(elig_before.status, project_status(&state));
    assert!(elig_before.retry_eligible);
    assert!(!elig_before.reclaim_eligible);
    assert_eq!(
        elig_before.timelock_unlocks_at,
        Some(t0 + RECOVERY_TIMEOUT_SECONDS)
    );
    assert_eq!(elig_before.seconds_remaining, 1);
    assert!(validate_recovery_request(&state, false, before_unlock).is_ok());
    assert!(matches!(
        validate_recovery_request(&state, true, before_unlock),
        Err(ReduceError::InvalidInput(_))
    ));

    // At exactly t0 + 86_400: 24h timelock has elapsed, reclaim becomes eligible.
    let at_unlock = t0 + RECOVERY_TIMEOUT_SECONDS;
    let elig_at_unlock = eligible(&state, at_unlock).expect("eligibility at unlock");
    assert!(elig_at_unlock.reclaim_eligible);
    assert!(elig_at_unlock.retry_eligible);
    assert_eq!(elig_at_unlock.seconds_remaining, 0);
    assert!(validate_recovery_request(&state, true, at_unlock).is_ok());

    // 3. Beneficiary starts a retry before reclaim: unclosed retry blocks competing reclaim.
    state.action = ActionState::RetryPending;
    state.last_attempt = 2;
    state.retry_overlay_attempt = Some(2);
    let elig_in_flight = eligible(&state, at_unlock).expect("eligibility while retry in flight");
    assert!(!elig_in_flight.retry_eligible);
    assert!(!elig_in_flight.reclaim_eligible);
    assert_eq!(elig_in_flight.reason, "RETRY_IN_FLIGHT");
    assert!(matches!(
        resolve_competing_recovery_attempt(&state, true),
        Err(ReduceError::InvalidInput(_))
    ));
    // Resolving the active retry itself is permitted while reclaim is blocked.
    assert!(resolve_competing_recovery_attempt(&state, false).is_ok());

    // 4. Retry succeeds: claim becomes Spent and ActionState becomes Completed; reclaim stays blocked.
    state.action = ActionState::Completed;
    state.recovery = Some(ClaimState::Spent);
    state.retry_overlay_attempt = None;
    let elig_completed = eligible(&state, at_unlock).expect("eligibility after completion");
    assert!(!elig_completed.retry_eligible);
    assert!(!elig_completed.reclaim_eligible);
    assert_eq!(elig_completed.reason, "ACTION_ALREADY_COMPLETED");
    assert!(matches!(
        resolve_competing_recovery_attempt(&state, true),
        Err(ReduceError::InvalidInput(_))
    ));
    assert!(matches!(
        resolve_competing_recovery_attempt(&state, false),
        Err(ReduceError::InvalidInput(_))
    ));

    // 5. Reclaim path voids the claim and blocks any late retry attempt/confirmation.
    let mut reclaimed = make_funded_claim_state(102, t0, 995_000);
    assert!(validate_recovery_request(&reclaimed, true, at_unlock).is_ok());
    reclaimed.recovery = Some(ClaimState::Reclaimed);
    reclaimed.action = ActionState::Abandoned;
    let elig_reclaimed = eligible(&reclaimed, at_unlock).expect("eligibility after reclaim");
    assert!(!elig_reclaimed.retry_eligible);
    assert!(!elig_reclaimed.reclaim_eligible);
    assert_eq!(elig_reclaimed.reason, "CLAIM_ALREADY_RECLAIMED");
    assert!(matches!(
        resolve_competing_recovery_attempt(&reclaimed, false),
        Err(ReduceError::InvalidInput(_))
    ));

    // 6. Reconciliation-required flag halts both retry and reclaim.
    let mut flagged = make_funded_claim_state(103, t0, 995_000);
    flagged.reconciliation_required = true;
    let elig_flagged = eligible(&flagged, at_unlock).expect("eligibility when flagged");
    assert!(!elig_flagged.retry_eligible);
    assert!(!elig_flagged.reclaim_eligible);
    assert_eq!(elig_flagged.reason, "RECONCILIATION_REQUIRED");
}

#[test]
fn t010_reconcile_healthy_and_mismatch_scenarios() {
    let t0 = parse_rfc3339_unix_secs("2026-01-01T00:00:00Z").expect("valid timestamp");

    let deposit_id = uuid_for(201);
    let reclaim_id = uuid_for(202);
    let pending_id = uuid_for(203);

    // 1. Healthy matched state: one completed ReferenceDeposit, one reclaimed, one unclaimed claim.
    let mut settled_deposit = make_funded_claim_state(201, t0, 995_000);
    settled_deposit.action = ActionState::Completed;
    settled_deposit.recovery = Some(ClaimState::Spent);

    let mut settled_reclaim = make_funded_claim_state(202, t0, 500_000);
    settled_reclaim.recovery = Some(ClaimState::Reclaimed);
    settled_reclaim.action = ActionState::Abandoned;

    let pending_claim = make_funded_claim_state(203, t0, 250_000);

    let healthy_report = reconcile(
        &[settled_deposit.clone(), settled_reclaim, pending_claim],
        &[
            ChainObservation {
                intent_id: deposit_id.clone(),
                attempt: 1,
                asset: "USDC".to_string(),
                net_amount: 995_000,
                tx_hash: "0xdeposit_1".to_string(),
                settled: true,
                is_reclaim: false,
                observed_at: "2026-01-01T00:05:00Z".to_string(),
            },
            ChainObservation {
                intent_id: reclaim_id,
                attempt: 1,
                asset: "USDC".to_string(),
                net_amount: 500_000,
                tx_hash: "0xreclaim_1".to_string(),
                settled: true,
                is_reclaim: true,
                observed_at: "2026-01-02T00:05:00Z".to_string(),
            },
            ChainObservation {
                intent_id: pending_id.clone(),
                attempt: 1,
                asset: "USDC".to_string(),
                net_amount: 250_000,
                tx_hash: "0xreverted_1".to_string(),
                settled: false,
                is_reclaim: false,
                observed_at: "2026-01-01T00:02:00Z".to_string(),
            },
        ],
    )
    .expect("healthy reconcile succeeds");

    assert!(healthy_report.healthy);
    assert_eq!(healthy_report.matched_total, 1_495_000);
    assert_eq!(healthy_report.unclaimed_receipts, vec![pending_id]);
    assert!(healthy_report.orphan_actions.is_empty());
    assert!(healthy_report.mismatches.is_empty());

    // 2. Missing external proof (completed internally with no external observation).
    let missing_proof =
        reconcile(&[settled_deposit.clone()], &[]).expect("reconcile missing proof");
    assert!(!missing_proof.healthy);
    assert_eq!(missing_proof.matched_total, 0);
    assert!(missing_proof
        .mismatches
        .iter()
        .any(|m| m.kind == MismatchKind::MissingExternalProof));

    // 3. Orphan external observation (external settlement for unknown intent).
    let orphan_report = reconcile(
        &[],
        &[ChainObservation {
            intent_id: uuid_for(999),
            attempt: 1,
            asset: "USDC".to_string(),
            net_amount: 100_000,
            tx_hash: "0xorphan_tx".to_string(),
            settled: true,
            is_reclaim: false,
            observed_at: "2026-01-01T01:00:00Z".to_string(),
        }],
    )
    .expect("reconcile orphan");
    assert!(!orphan_report.healthy);
    assert_eq!(
        orphan_report.orphan_actions,
        vec!["0xorphan_tx".to_string()]
    );
    assert!(orphan_report
        .mismatches
        .iter()
        .any(|m| m.kind == MismatchKind::OrphanObservation));

    // 4. Amount mismatch between internal posted receipt and external observation.
    let amount_mismatch = reconcile(
        &[settled_deposit.clone()],
        &[ChainObservation {
            intent_id: deposit_id.clone(),
            attempt: 1,
            asset: "USDC".to_string(),
            net_amount: 990_000,
            tx_hash: "0xshort_deposit".to_string(),
            settled: true,
            is_reclaim: false,
            observed_at: "2026-01-01T00:05:00Z".to_string(),
        }],
    )
    .expect("reconcile amount mismatch");
    assert!(!amount_mismatch.healthy);
    assert_eq!(amount_mismatch.matched_total, 0);
    assert!(amount_mismatch
        .mismatches
        .iter()
        .any(|m| m.kind == MismatchKind::AmountMismatch));

    // 5. Duplicate deposit credit (two settled deposits for the same intent).
    let dup_credit = reconcile(
        &[settled_deposit.clone()],
        &[
            ChainObservation {
                intent_id: deposit_id.clone(),
                attempt: 1,
                asset: "USDC".to_string(),
                net_amount: 995_000,
                tx_hash: "0xdeposit_a".to_string(),
                settled: true,
                is_reclaim: false,
                observed_at: "2026-01-01T00:05:00Z".to_string(),
            },
            ChainObservation {
                intent_id: deposit_id.clone(),
                attempt: 2,
                asset: "USDC".to_string(),
                net_amount: 995_000,
                tx_hash: "0xdeposit_b".to_string(),
                settled: true,
                is_reclaim: false,
                observed_at: "2026-01-01T00:06:00Z".to_string(),
            },
        ],
    )
    .expect("reconcile duplicate credit");
    assert!(!dup_credit.healthy);
    assert!(dup_credit
        .mismatches
        .iter()
        .any(|m| m.kind == MismatchKind::DuplicateCredit));

    // 6. Dual-settlement conflict (both deposit/retry and reclaim settled for same intent).
    let dual_settlement = reconcile(
        &[settled_deposit],
        &[
            ChainObservation {
                intent_id: deposit_id.clone(),
                attempt: 2,
                asset: "USDC".to_string(),
                net_amount: 995_000,
                tx_hash: "0xretry_ok".to_string(),
                settled: true,
                is_reclaim: false,
                observed_at: "2026-01-02T00:00:00Z".to_string(),
            },
            ChainObservation {
                intent_id: deposit_id,
                attempt: 1,
                asset: "USDC".to_string(),
                net_amount: 995_000,
                tx_hash: "0xcompeting_reclaim".to_string(),
                settled: true,
                is_reclaim: true,
                observed_at: "2026-01-02T00:01:00Z".to_string(),
            },
        ],
    )
    .expect("reconcile dual settlement");
    assert!(!dual_settlement.healthy);
    assert!(dual_settlement
        .mismatches
        .iter()
        .any(|m| m.kind == MismatchKind::DualSettlement));
}

const SET07_ASSET: &str =
    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";

fn set07_hash(n: u64) -> String {
    format!("0x{n:064x}")
}

fn set07_posting(
    org: &str,
    treasury: &str,
    debit: orbitra_rail_common::Bucket,
    credit: orbitra_rail_common::Bucket,
    amount: &str,
    n: u64,
) -> crate::ledger::PostingProposal {
    let evidence = set07_hash(n);
    crate::ledger::PostingProposal {
        org_id: org.to_owned(),
        treasury_id: treasury.to_owned(),
        asset: SET07_ASSET.to_owned(),
        debit,
        credit,
        amount: amount.to_owned(),
        posting_key: crate::ledger::derive_posting_key(org, treasury, "set07", &evidence),
        evidence_id: evidence,
        occurred_at: "2026-12-21T00:00:00Z".to_owned(),
        entry_id: None,
    }
}

fn set07_funded_pair() -> (crate::ledger::LedgerState, [String; 4]) {
    use orbitra_rail_common::Bucket;
    let ids = [uuid_for(0xa), uuid_for(0xa1), uuid_for(0xb), uuid_for(0xb1)];
    let mut ledger = crate::ledger::LedgerState::new();
    crate::ledger::post(
        &mut ledger,
        &[
            set07_posting(&ids[0], &ids[1], Bucket::Free, Bucket::Opening, "100", 1),
            set07_posting(&ids[2], &ids[3], Bucket::Free, Bucket::Opening, "40", 2),
        ],
    )
    .expect("fund both tenants");
    (ledger, ids)
}

#[test]
fn set_07_two_tenants_sharing_an_asset_have_isolated_balances() {
    use orbitra_rail_common::Bucket;
    let (ledger, [org_a, tre_a, org_b, tre_b]) = set07_funded_pair();
    assert_eq!(
        ledger
            .totals(&org_a, &tre_a, SET07_ASSET)
            .bucket(&Bucket::Free),
        100
    );
    assert_eq!(
        ledger
            .totals(&org_b, &tre_b, SET07_ASSET)
            .bucket(&Bucket::Free),
        40
    );
    // Tenant A's key space never reads tenant B's balance, in either direction or crossed.
    assert_eq!(
        ledger
            .totals(&org_a, &tre_b, SET07_ASSET)
            .bucket(&Bucket::Free),
        0
    );
    assert_eq!(
        ledger
            .totals(&org_b, &tre_a, SET07_ASSET)
            .bucket(&Bucket::Free),
        0
    );
    ledger.verify_conservation().expect("conserved per asset");
}

/// The overdraw guard rejects the debit at post time, so the ledger stays conserved and unchanged.
#[test]
fn set_07_overdebit_never_reaches_the_conservation_check() {
    use orbitra_rail_common::Bucket;
    let (mut ledger, [org_a, tre_a, org_b, tre_b]) = set07_funded_pair();
    let over = crate::ledger::post(
        &mut ledger,
        &[set07_posting(
            &org_b,
            &tre_b,
            Bucket::Held,
            Bucket::Free,
            "50",
            3,
        )],
    );
    assert!(matches!(
        over,
        Err(crate::ledger::LedgerError::Overdraw {
            bucket: Bucket::Free,
            ..
        })
    ));
    ledger
        .verify_conservation()
        .expect("rejected posting leaves the ledger conserved");
    assert_eq!(
        ledger
            .totals(&org_a, &tre_a, SET07_ASSET)
            .bucket(&Bucket::Free),
        100
    );
}

#[test]
fn set_07_post_rejects_debit_above_isolated_balance() {
    use orbitra_rail_common::Bucket;
    let (mut ledger, [org_a, tre_a, org_b, tre_b]) = set07_funded_pair();
    let before = ledger.entries().len();
    let over = crate::ledger::post(
        &mut ledger,
        &[set07_posting(
            &org_b,
            &tre_b,
            Bucket::Held,
            Bucket::Free,
            "50",
            3,
        )],
    );
    assert!(
        over.is_err(),
        "A's 100 must not cover B's 50 over a 40 balance"
    );
    assert_eq!(ledger.entries().len(), before);
    assert_eq!(
        ledger
            .totals(&org_a, &tre_a, SET07_ASSET)
            .bucket(&Bucket::Free),
        100
    );
    assert_eq!(
        ledger
            .totals(&org_b, &tre_b, SET07_ASSET)
            .bucket(&Bucket::Free),
        40
    );
    // A batch whose second posting overdraws commits nothing, including the valid first posting.
    let batch = crate::ledger::post(
        &mut ledger,
        &[
            set07_posting(&org_b, &tre_b, Bucket::Held, Bucket::Free, "10", 4),
            set07_posting(&org_b, &tre_b, Bucket::Held, Bucket::Free, "40", 5),
        ],
    );
    assert!(batch.is_err());
    assert_eq!(ledger.entries().len(), before);
    assert_eq!(
        ledger
            .totals(&org_b, &tre_b, SET07_ASSET)
            .bucket(&Bucket::Free),
        40
    );
}

#[test]
fn set_07_duplicate_event_is_inert_and_conflicting_repeat_is_atomic() {
    use orbitra_rail_common::Bucket;
    let (mut ledger, [_, _, org_b, tre_b]) = set07_funded_pair();
    let spend = set07_posting(&org_b, &tre_b, Bucket::Held, Bucket::Free, "10", 6);
    crate::ledger::post(&mut ledger, std::slice::from_ref(&spend)).expect("first spend");
    let after_first = ledger.entries().len();
    // One balance delta: the identical event again changes nothing.
    let again = crate::ledger::post(&mut ledger, std::slice::from_ref(&spend)).expect("replay");
    assert_eq!(again.deduplicated, 1);
    assert_eq!(ledger.entries().len(), after_first);
    assert_eq!(
        ledger
            .totals(&org_b, &tre_b, SET07_ASSET)
            .bucket(&Bucket::Free),
        30
    );
    // Same posting key, different amount, next to a valid posting: nothing is applied.
    let mut conflicting = spend.clone();
    conflicting.amount = "20".to_owned();
    let fresh = set07_posting(&org_b, &tre_b, Bucket::Held, Bucket::Free, "5", 7);
    assert!(crate::ledger::post(&mut ledger, &[fresh, conflicting]).is_err());
    assert_eq!(ledger.entries().len(), after_first);
    assert_eq!(
        ledger
            .totals(&org_b, &tre_b, SET07_ASSET)
            .bucket(&Bucket::Free),
        30
    );
    ledger.verify_conservation().expect("conserved");
}

/// A revert with an untyped code is never treated as the recoverable `Orbitra(15)` rejection.
#[test]
fn generic_action_revert_forces_reconciliation_not_recovery() {
    use crate::{reduce, FactKind, ReducerInput};
    let t0 = 1_700_000_000;
    let mut state = make_funded_claim_state(11, t0, 995_000);
    state.action = ActionState::ActionPending;
    state.last_attempt = 0;
    let spend_input = ReducerInput {
        event_key: set07_hash(0x91),
        payload_hash: set07_hash(0x92),
        org_id: state.spec.org_id.clone(),
        treasury_id: state.spec.treasury_id.clone(),
        subject_id: state.spec.intent_id.clone(),
        expected_revision: None,
        evidence_id: set07_hash(0x93),
        attempt: 1,
        height: 10,
        position: 0,
        effective_at: "2026-12-21T00:00:00Z".to_owned(),
        observed_at: "2026-12-21T00:00:01Z".to_owned(),
        kind: FactKind::ActionFailed {
            attempt: 1,
            code: 9999,
            native_fee: None,
        },
    };
    let out = reduce(&mut state, &[spend_input]).expect("generic revert reduces");
    assert!(out.reconciliation_required);
    assert_eq!(state.action, ActionState::ActionPending);
    assert_eq!(state.recovery, Some(ClaimState::Funded));
    assert_eq!(state.last_attempt, 0);
    // Not even the elapsed timelock opens an app action on unreconciled evidence.
    let elig = eligible(&state, t0 + RECOVERY_TIMEOUT_SECONDS).unwrap();
    assert!(!elig.retry_eligible && !elig.reclaim_eligible);
}

#[test]
fn capacity_rejection_15_is_reclaimable_without_waiting() {
    use crate::{reduce, FactKind, ReducerInput};
    let t0 = 1_700_000_000;
    let mut state = make_funded_claim_state(12, t0, 995_000);
    state.action = ActionState::ActionPending;
    state.last_attempt = 0;
    let rejected = ReducerInput {
        event_key: set07_hash(0x94),
        payload_hash: set07_hash(0x95),
        org_id: state.spec.org_id.clone(),
        treasury_id: state.spec.treasury_id.clone(),
        subject_id: state.spec.intent_id.clone(),
        expected_revision: None,
        evidence_id: set07_hash(0x96),
        attempt: 1,
        height: 10,
        position: 0,
        effective_at: "2026-12-21T00:00:00Z".to_owned(),
        observed_at: "2026-12-21T00:00:01Z".to_owned(),
        kind: FactKind::ActionFailed {
            attempt: 1,
            code: 15,
            native_fee: None,
        },
    };
    reduce(&mut state, std::slice::from_ref(&rejected)).expect("rejection reduces");
    let elig = eligible(&state, t0 + 1).unwrap();
    assert!(elig.retry_eligible && elig.reclaim_eligible, "{elig:?}");
    // A repeated callback changes nothing.
    let ledger = state.ledger.entries().len();
    reduce(&mut state, &[rejected]).expect("repeat is inert");
    assert_eq!(state.ledger.entries().len(), ledger);
    assert!(!state.reconciliation_required);
}

// Golden: plan digest is legs_digest of spec/fixtures/intent-v2/golden.json case 0 (scripts/validate-spec.py); leg ids are
// keccak256("ORBITRA/LEG/1" || plan digest || position) computed by an independent pure-python Keccak, not by this crate.
const GOLDEN_PLAN_DIGEST: [u8; 32] = [
    0x9e, 0x39, 0x2c, 0x46, 0xc1, 0x3d, 0x86, 0xbe, 0xcb, 0x19, 0x19, 0x49, 0xfd, 0x24, 0xfd, 0xd7,
    0xec, 0x15, 0x8d, 0xcb, 0x08, 0xea, 0x0c, 0x21, 0xb2, 0xd1, 0x40, 0xb4, 0xb4, 0x7a, 0x4a, 0xfa,
];
const GOLDEN_LEG_0: &str = "0xfffffe70f1b5522dd6256261797858e17338d54424a7b083f6f096f1cff72f3c";
const GOLDEN_LEG_1: &str = "0xaacdb33706887de035a308ac409670910c67ce7bac8f99e18c5f77c4f59add2b";

#[test]
fn evd_02_leg_id_matches_independent_keccak_vectors() {
    use crate::project_receipt_legs;
    let mut state = make_funded_claim_state(12, 1_700_000_000, 990_000);
    state.message_key = Some(set07_hash(0x78));
    state.receipt_event_ref = Some("0xdest-receipt-event".to_owned());
    let legs = project_receipt_legs(&state, Some(&GOLDEN_PLAN_DIGEST)).unwrap();
    assert_eq!(legs[0].leg_id, GOLDEN_LEG_0);
    assert_eq!(
        crate::ledger::leg_id(&GOLDEN_PLAN_DIGEST, 1),
        GOLDEN_LEG_1,
        "position is part of the identity"
    );
    // No plan digest: typed error, never a substituted digest.
    assert!(project_receipt_legs(&state, None).is_err());
}

#[test]
fn set_07_post_rejects_negative_non_bridge_buckets_but_bridge_may_go_negative() {
    use crate::ledger::LedgerError;
    use orbitra_rail_common::Bucket;
    // Credit each guarded bucket from every debit bucket the flow table allows; each must be refused as Overdraw.
    let debits = [
        Bucket::Free,
        Bucket::Held,
        Bucket::Transit,
        Bucket::Fees,
        Bucket::Claim,
        Bucket::Deposit,
        Bucket::Beneficiary,
        Bucket::Discrepancy,
        Bucket::Bridge,
    ];
    let mut exercised = std::collections::BTreeSet::new();
    for bucket in [
        Bucket::Held,
        Bucket::Transit,
        Bucket::Fees,
        Bucket::Claim,
        Bucket::Deposit,
        Bucket::Beneficiary,
        Bucket::Discrepancy,
    ] {
        for debit in &debits {
            let (mut ledger, [org_a, tre_a, _, _]) = set07_funded_pair();
            let before = ledger.entries().len();
            let r = crate::ledger::post(
                &mut ledger,
                &[set07_posting(
                    &org_a,
                    &tre_a,
                    debit.clone(),
                    bucket.clone(),
                    "5",
                    7,
                )],
            );
            // Each pair must reach its intended guard: allowed flows hit the Overdraw guard, the rest the flow table.
            if *debit == bucket {
                assert!(
                    matches!(r, Err(LedgerError::SameBucket(_))),
                    "{debit:?}: {r:?}"
                );
                continue;
            }
            if crate::ledger::is_allowed_bucket_flow(debit, &bucket) {
                match r {
                    Err(LedgerError::Overdraw { bucket: b, .. }) => {
                        assert_eq!(b, bucket);
                        exercised.insert(format!("{debit:?}->{bucket:?}"));
                    }
                    other => panic!("expected Overdraw for {debit:?}->{bucket:?}, got {other:?}"),
                }
            } else {
                assert!(
                    matches!(r, Err(LedgerError::InvalidBucketFlow { .. })),
                    "expected InvalidBucketFlow for {debit:?}->{bucket:?}, got {r:?}"
                );
                continue;
            }
            assert_eq!(ledger.entries().len(), before, "atomic: nothing committed");
        }
    }
    let expected: std::collections::BTreeSet<String> = [
        "Free->Held",
        "Transit->Held",
        "Fees->Transit",
        "Discrepancy->Transit",
        "Bridge->Transit",
        "Deposit->Claim",
        "Beneficiary->Claim",
        "Free->Discrepancy",
        "Bridge->Discrepancy",
    ]
    .iter()
    .map(|x| (*x).to_owned())
    .collect();
    assert_eq!(
        exercised, expected,
        "every allowed flow into a guarded bucket reaches Overdraw"
    );
    // A22fix: Bridge->Free from an unfunded Bridge would mint Free; rejected, nothing committed.
    let (mut ledger, [org_a, tre_a, _, _]) = set07_funded_pair();
    let before = ledger.entries().len();
    let r = crate::ledger::post(
        &mut ledger,
        &[set07_posting(
            &org_a,
            &tre_a,
            Bucket::Free,
            Bucket::Bridge,
            "5",
            8,
        )],
    );
    assert!(matches!(
        r,
        Err(LedgerError::Overdraw {
            bucket: Bucket::Bridge,
            ..
        })
    ));
    assert_eq!(ledger.entries().len(), before);
    ledger.verify_conservation().expect("conserved");
}

#[test]
fn t_claim_timelock_boundary_86399_locked_86400_open() {
    use crate::recovery::timelock_elapsed;
    let t0 = 1_700_000_000;
    assert!(!timelock_elapsed(t0, t0 + RECOVERY_TIMEOUT_SECONDS - 1));
    assert!(timelock_elapsed(t0, t0 + RECOVERY_TIMEOUT_SECONDS));
    assert!(!timelock_elapsed(u64::MAX, u64::MAX));
    let state = make_funded_claim_state(7, t0, 990_000);
    let locked = eligible(&state, t0 + 86_399).unwrap();
    let open = eligible(&state, t0 + 86_400).unwrap();
    assert_eq!(locked.timelock_unlocks_at, Some(t0 + 86_400));
    assert!(open.reclaim_eligible);
    assert!(locked.retry_eligible && open.retry_eligible);
}

#[test]
fn evd_02_single_leg_receipt_projects_one_complete_leg() {
    use crate::{project_receipt_legs, receipt_legs_complete};
    use orbitra_rail_common::{ReceiptLegFinality, ReceiptLegState};
    let mut state = make_funded_claim_state(8, 1_700_000_000, 990_000);
    state.message_key = Some(set07_hash(0x77));
    state.receipt_event_ref = Some("0xdest-receipt-event".to_owned());
    let legs = project_receipt_legs(&state, Some(&GOLDEN_PLAN_DIGEST)).unwrap();
    assert_eq!(legs.len(), 1);
    assert_eq!(legs[0].net, "990000");
    assert_eq!(legs[0].beneficiary, state.spec.beneficiary);
    assert_eq!(legs[0].state, ReceiptLegState::Recoverable);
    assert_eq!(legs[0].finality, ReceiptLegFinality::Final);
    assert!(receipt_legs_complete(&legs));

    // Destination finality needs the destination receipt event reference; source finality never substitutes.
    let mut no_ref = state.clone();
    no_ref.receipt_event_ref = None;
    no_ref.source_finalized_at = Some(1_700_000_000);
    let unref = project_receipt_legs(&no_ref, Some(&GOLDEN_PLAN_DIGEST)).unwrap();
    assert_eq!(unref[0].finality, ReceiptLegFinality::Unknown);
    assert!(!receipt_legs_complete(&unref));
    no_ref.receipt_event_ref = Some(String::new());
    let empty = project_receipt_legs(&no_ref, Some(&GOLDEN_PLAN_DIGEST)).unwrap();
    assert!(!receipt_legs_complete(&empty));

    // Removing the event id, the beneficiary or the finality reference fails completeness.
    let mut no_event = state.clone();
    no_event.message_key = None;
    assert!(project_receipt_legs(&no_event, Some(&GOLDEN_PLAN_DIGEST)).is_err());
    let mut no_beneficiary = state.clone();
    no_beneficiary.spec.beneficiary = String::new();
    assert!(project_receipt_legs(&no_beneficiary, Some(&GOLDEN_PLAN_DIGEST)).is_err());
    let mut stripped = legs.clone();
    stripped[0].beneficiary.clear();
    assert!(!receipt_legs_complete(&stripped));
    let mut unknown = legs.clone();
    unknown[0].finality = ReceiptLegFinality::Unknown;
    assert!(!receipt_legs_complete(&unknown));
    assert!(!receipt_legs_complete(&[]));
    // No receipt yet: no legs, not an error.
    let fresh = IntentAggregateState::new(make_reference_deposit_spec(9)).unwrap();
    assert!(project_receipt_legs(&fresh, None).unwrap().is_empty());
}

// ---- REL-04: positive + mutated-negative case per legacy invariant -------------------------
// In-crate rows execute against orbitra-settlement. Rows enforced by another lane's code are listed
// with their enforcement file (existence checked) and are NOT executed here: run that lane's suite.
// Print the machine-readable table: cargo test -p orbitra-settlement rel_04 -- --nocapture

mod rel04 {
    use super::*;
    use crate::ledger::{self, LedgerError, LedgerState, PostingProposal};
    use crate::{reduce, FactKind, ReducerInput};
    use orbitra_rail_common::{Bucket, ErrorCode};

    const A: &str =
        "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
    const D: &str = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";

    fn post(
        l: &mut LedgerState,
        d: Bucket,
        c: Bucket,
        amt: &str,
        n: u64,
    ) -> Result<ledger::PostOutcome, LedgerError> {
        let ev = format!("0x{n:064x}");
        ledger::post(
            l,
            &[PostingProposal {
                org_id: uuid_for(1),
                treasury_id: uuid_for(2),
                asset: A.to_owned(),
                debit: d,
                credit: c,
                amount: amt.to_owned(),
                posting_key: ledger::derive_posting_key(&uuid_for(1), &uuid_for(2), "rel04", &ev),
                evidence_id: ev,
                occurred_at: "2026-12-21T00:00:00Z".to_owned(),
                entry_id: None,
            }],
        )
    }

    fn opening_fact(id: &str, payload: u64) -> ReducerInput {
        ReducerInput {
            event_key: format!("0x{:064x}", 1),
            payload_hash: format!("0x{payload:064x}"),
            org_id: uuid_for(1),
            treasury_id: uuid_for(2),
            subject_id: id.to_owned(),
            expected_revision: None,
            evidence_id: format!("0x{:064x}", 77),
            attempt: 0,
            height: 1,
            position: 0,
            effective_at: "2026-12-21T00:00:00Z".to_owned(),
            observed_at: "2026-12-21T00:00:00Z".to_owned(),
            kind: FactKind::OpeningBalance { amount: 100 },
        }
    }

    /// (invariant, stable error code observed on the mutated negative, visible consequence)
    fn exercise(inv: &str) -> Option<(String, String)> {
        let ec = |c: ErrorCode| format!("{c:?}");
        match inv {
            "INV-001" => {
                assert_eq!(ledger::parse_canonical_amount("10000001"), Ok(10_000_001));
                let e = ledger::parse_canonical_amount("1.0000001").unwrap_err();
                Some((
                    ec(e.code()),
                    "amount rejected before any posting; ledger untouched".into(),
                ))
            }
            "INV-006" => {
                let spec = make_reference_deposit_spec(5);
                let mut st = IntentAggregateState::new(spec.clone()).unwrap();
                let id = spec.intent_id.clone();
                let first = reduce(&mut st, &[opening_fact(&id, 2)]).unwrap();
                let dup = reduce(&mut st, &[opening_fact(&id, 2)]).unwrap();
                assert_eq!((first.deduplicated, dup.deduplicated), (0, 1));
                assert!(dup.transitions.is_empty() && dup.ledger_entries.is_empty());
                let n = st.ledger.entries().len();
                let conflict = reduce(&mut st, &[opening_fact(&id, 3)]).unwrap();
                assert!(conflict.reconciliation_required && st.ledger.entries().len() == n);
                assert_ne!(conflict.status, orbitra_rail_common::Status::Completed);
                Some((ec(ErrorCode::StateConflict), "conflicting payload opens an incident, spend suppressed, no extra ledger entry, status not Completed".into()))
            }
            "INV-007" => {
                let mut l = LedgerState::new();
                post(&mut l, Bucket::Free, Bucket::Opening, "100", 1).unwrap();
                post(&mut l, Bucket::Held, Bucket::Free, "30", 2).unwrap();
                l.verify_conservation().unwrap();
                assert_eq!(
                    post(&mut l, Bucket::Held, Bucket::Free, "30", 2)
                        .unwrap()
                        .deduplicated,
                    1
                );
                let before = l.entries().len();
                let e = post(&mut l, Bucket::Transit, Bucket::Held, "31", 3).unwrap_err();
                assert!(matches!(e, LedgerError::Overdraw { .. }) && l.entries().len() == before);
                Some((
                    ec(e.code()),
                    "overdraw rejected atomically; journal unchanged, uncommitted stays 70".into(),
                ))
            }
            "INV-008" => {
                // settlement side only: no funded claim -> reclaim refused; Solidity vault is E02-B forge suite
                let t0 = crate::parse_rfc3339_unix_secs("2026-01-01T00:00:00Z").unwrap();
                let mut st = IntentAggregateState::new(make_reference_deposit_spec(8)).unwrap();
                st.receipt = crate::ReceiptState::Received;
                st.action = crate::ActionState::ActionFailed;
                let e = validate_recovery_request(&st, true, t0 + 10 * RECOVERY_TIMEOUT_SECONDS)
                    .unwrap_err();
                st.funded_at = Some(t0);
                assert!(
                    validate_recovery_request(&st, true, t0 + RECOVERY_TIMEOUT_SECONDS).is_ok()
                );
                Some((
                    ec(e.code()),
                    "reclaim refused while claim unfunded; no claim movement".into(),
                ))
            }
            "INV-009" | "INV-010" => {
                let t0 = crate::parse_rfc3339_unix_secs("2026-01-01T00:00:00Z").unwrap();
                let mut st = make_funded_claim_state(9, t0, 995_000);
                assert!(validate_recovery_request(&st, false, t0).is_ok());
                if inv == "INV-009" {
                    st.action = ActionState::Completed;
                    st.recovery = Some(orbitra_rail_common::ClaimState::Spent);
                    let e = validate_recovery_request(&st, false, t0).unwrap_err();
                    Some((
                        ec(e.code()),
                        "completed action: retry refused, claim Spent, one credit".into(),
                    ))
                } else {
                    st.recovery = Some(orbitra_rail_common::ClaimState::Reclaimed);
                    st.action = ActionState::Abandoned;
                    let e = validate_recovery_request(&st, true, t0 + RECOVERY_TIMEOUT_SECONDS)
                        .unwrap_err();
                    assert!(resolve_competing_recovery_attempt(&st, false).is_err());
                    Some((
                        ec(e.code()),
                        "second payout refused after reclaim; claim stays Reclaimed".into(),
                    ))
                }
            }
            "INV-011" | "INV-013" => {
                assert_eq!(ledger::scale_amount_exact(1_234_560, 7, 6), Ok(123_456));
                let mut p = ledger::BridgePairCheck {
                    source_asset: A.into(),
                    destination_asset: D.into(),
                    source_decimals: 7,
                    destination_decimals: 6,
                    source_gross: 1_234_560,
                    destination_actual: 123_000,
                    destination_fee: 456,
                };
                if inv == "INV-011" {
                    let e = ledger::scale_amount_exact(1_234_561, 7, 6).unwrap_err();
                    Some((
                        ec(e.code()),
                        "dust rejected, nothing dispatched or rounded".into(),
                    ))
                } else {
                    ledger::verify_bridge_pair(&p).unwrap();
                    p.destination_fee += 1;
                    let e = ledger::verify_bridge_pair(&p).unwrap_err();
                    Some((
                        ec(e.code()),
                        "delta mismatch refused; settlement not posted, reconcile needed".into(),
                    ))
                }
            }
            _ => None,
        }
    }

    const MATRIX: [(&str, &str); 34] = [
        ("INV-001", "crates/domain/src/lib.rs"),
        ("INV-002", "contracts/stellar/treasury-policy/src/lib.rs"),
        ("INV-003", "contracts/stellar/treasury-policy/src/lib.rs"),
        (
            "INV-004",
            "contracts/stellar/treasury-policy/src/dispatch.rs",
        ),
        (
            "INV-005",
            "contracts/stellar/treasury-policy/src/dispatch.rs",
        ),
        ("INV-006", "crates/settlement/src/lib.rs"),
        ("INV-007", "crates/settlement/src/lib.rs"),
        ("INV-008", "contracts/external/settlement/OrbitraVault.sol"),
        ("INV-009", "crates/settlement/src/recovery.rs"),
        ("INV-010", "crates/settlement/src/recovery.rs"),
        ("INV-011", "crates/rail-cctp/src/lib.rs"),
        ("INV-012", "contracts/stellar/rail-cctp/src/lib.rs"),
        ("INV-013", "crates/rail-cctp/src/observe.rs"),
        ("INV-014", "crates/rail-layerzero/src/lib.rs"),
        ("INV-015", "contracts/stellar/rail-layerzero/src/lib.rs"),
        ("INV-016", "crates/rail-layerzero/src/observe.rs"),
        ("INV-017", "crates/rail-axelar/src/lib.rs"),
        ("INV-018", "contracts/stellar/rail-axelar/src/lib.rs"),
        ("INV-019", "crates/rail-axelar/src/observe.rs"),
        ("INV-020", "migrations/0001_foundation.sql"),
        ("INV-021", "migrations/0001_foundation.sql"),
        ("INV-022", "crates/indexer/src/main.rs"),
        ("INV-023", "crates/indexer/src/main.rs"),
        ("INV-024", "crates/api/src/reports.rs"),
        ("INV-025", "crates/api/src/reports.rs"),
        ("INV-026", "packages/sdk/src/index.ts"),
        ("INV-027", "crates/agent/src/grants.rs"),
        ("INV-028", "examples/typescript/quickstart.ts"),
        ("INV-029", "apps/web/app/layout.tsx"),
        ("INV-030", "apps/web/src/client.ts"),
        ("INV-031", "apps/web/src/wallet.ts"),
        ("INV-032", "apps/web/app/robots.ts"),
        ("INV-033", "contracts/stellar/treasury-policy/src/lib.rs"),
        ("INV-034", "crates/api/src/reports.rs"),
    ];

    #[test]
    fn rel_04_every_legacy_invariant_is_accounted_for() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (mut run, mut delegated) = (0, Vec::new());
        for (inv, file) in MATRIX {
            match exercise(inv) {
                Some((code, consequence)) => {
                    run += 1;
                    eprintln!("REL04 {inv} EXERCISED positive=ok negative_code={code} consequence={consequence}");
                }
                None => {
                    // enforcing file must still exist, otherwise the delegation pointer is stale
                    assert!(
                        root.join(file).exists(),
                        "{inv}: enforcement path {file} missing"
                    );
                    eprintln!("REL04 {inv} DELEGATED enforcement={file}");
                    delegated.push(inv);
                }
            }
        }
        assert_eq!(run + delegated.len(), 34);
        assert_eq!(
            run, 8,
            "in-crate rows changed; update evidence/r4/cases/REL-04.json"
        );
    }
}

#[test]
fn a22fix_negative_discrepancy_and_gas_exemption_guards() {
    use crate::ledger::{AssetTotals, LedgerError};
    // Negative discrepancy never reads as zero unresolved.
    let neg = AssetTotals {
        discrepancy: -5,
        free: 5,
        ..Default::default()
    };
    assert!(matches!(
        neg.exposure("A"),
        Err(LedgerError::ConservationViolation { .. })
    ));
    // Gas exemption only when Fees exactly offsets the Free deficit.
    let gas = AssetTotals {
        free: -5,
        fees: 5,
        ..Default::default()
    };
    assert!(!gas.free_overdrawn());
    let off = AssetTotals {
        free: -5,
        fees: 3,
        ..Default::default()
    };
    assert!(off.free_overdrawn());
    // Discrepancy -> Free from an empty Discrepancy would mint spendable Free: refused and verify_conservation agrees.
    use orbitra_rail_common::Bucket;
    let (mut ledger, [org_a, tre_a, _, _]) = set07_funded_pair();
    let before = ledger.entries().len();
    let r = crate::ledger::post(
        &mut ledger,
        &[set07_posting(
            &org_a,
            &tre_a,
            Bucket::Free,
            Bucket::Discrepancy,
            "5",
            9,
        )],
    );
    assert!(matches!(
        r,
        Err(LedgerError::Overdraw {
            bucket: Bucket::Discrepancy,
            ..
        })
    ));
    assert_eq!(ledger.entries().len(), before);
    ledger.verify_conservation().expect("conserved");
}

// ---- Liquidity pool (T-LIQ01..05) ----
mod liq {
    use crate::ledger::{
        allocate_weighted, authorize_mandate, recheck_plan, redistribute_shortfall, Mandate,
        PoolError,
    };
    use crate::recovery::{
        evaluate_funding, refund_unused, CommitmentState, FundingDecision, RefundError, RefundKind,
    };
    use std::collections::{BTreeMap, BTreeSet};

    fn m(c: &str, w: u128, cap: u128, consent: bool) -> Mandate {
        Mandate {
            contributor: c.into(),
            source: format!("src-{c}"),
            asset: "USDC".into(),
            weight: w,
            balance: 1_000,
            allowance: 1_000,
            cap,
            redistribute_consent: consent,
            revoked: false,
        }
    }

    #[test]
    fn liq01_mandate_binds_source_asset_and_revocation_rechecked() {
        let mut ms = vec![m("a", 1, 100, false), m("b", 2, 100, false)];
        assert!(authorize_mandate(&ms, "a", "src-a", "USDC").is_ok());
        assert_eq!(
            authorize_mandate(&ms, "a", "src-b", "USDC"),
            Err(PoolError::SourceMismatch("a".into()))
        );
        assert_eq!(
            authorize_mandate(&ms, "a", "src-a", "EURC"),
            Err(PoolError::AssetMismatch("a".into()))
        );
        let plan = allocate_weighted(&ms, "USDC", 10).unwrap(); // preview succeeds
        ms[1].revoked = true; // revoked after preview
        assert_eq!(
            recheck_plan(&plan, &ms),
            Err(PoolError::Revoked("b".into()))
        );
        assert_eq!(
            allocate_weighted(&ms, "USDC", 10),
            Err(PoolError::Revoked("b".into()))
        );
    }

    #[test]
    fn liq02_weighted_remainder_and_cap() {
        let ms = vec![m("a", 1, 100, false), m("b", 2, 100, false)];
        let p = allocate_weighted(&ms, "USDC", 10).unwrap();
        assert_eq!(p.allocations, vec![("a".into(), 3), ("b".into(), 7)]);
        assert_eq!(p.uncovered, 0);
        let ms = vec![m("a", 1, 100, false), m("b", 2, 6, false)];
        let p = allocate_weighted(&ms, "USDC", 10).unwrap();
        assert_eq!(p.allocations, vec![("a".into(), 3), ("b".into(), 6)]);
        assert_eq!(p.uncovered, 1); // raised, not silently redistributed
                                    // sum conserved over many amounts
        for amt in 0..200u128 {
            let ms = vec![
                m("a", 3, 1000, false),
                m("b", 5, 1000, false),
                m("c", 7, 1000, false),
            ];
            let p = allocate_weighted(&ms, "USDC", amt).unwrap();
            assert_eq!(p.allocations.iter().map(|a| a.1).sum::<u128>(), amt);
        }
    }

    #[test]
    fn liq03_redistribution_needs_consent_and_capacity() {
        let ms = vec![m("a", 1, 100, false), m("b", 2, 6, false)];
        let p = allocate_weighted(&ms, "USDC", 10).unwrap();
        assert_eq!(
            redistribute_shortfall(&p, &ms),
            Err(PoolError::InsufficientLeftoverCapacity {
                uncovered: 1,
                available: 0
            })
        );
        let ms = vec![m("a", 1, 3, true), m("b", 2, 6, true)]; // consent but no room
        let p = allocate_weighted(&ms, "USDC", 10).unwrap();
        assert!(redistribute_shortfall(&p, &ms).is_err());
        let ms = vec![m("a", 1, 100, true), m("b", 2, 6, false)];
        let p = allocate_weighted(&ms, "USDC", 10).unwrap();
        let r = redistribute_shortfall(&p, &ms).unwrap();
        assert_eq!(r.allocations, vec![("a".into(), 4), ("b".into(), 6)]);
        assert_eq!(r.uncovered, 0);
    }

    #[test]
    fn liq04_refund_once_source_only() {
        let ms = vec![m("a", 1, 100, false), m("b", 2, 100, false)];
        let p = allocate_weighted(&ms, "USDC", 10).unwrap(); // a3 b7
        let used = BTreeMap::from([("a".to_string(), 3u128), ("b".to_string(), 4u128)]);
        let mut done = BTreeSet::new();
        assert_eq!(
            refund_unused(&p, &used, RefundKind::DestinationReclaim, &mut done),
            Err(RefundError::DestinationReclaimIsNotSourceRefund)
        );
        let ev = refund_unused(&p, &used, RefundKind::Source, &mut done).unwrap();
        assert_eq!(ev.len(), 1);
        assert_eq!(
            (
                ev[0].contributor.as_str(),
                ev[0].amount,
                ev[0].asset.as_str()
            ),
            ("b", 3, "USDC")
        );
        assert_eq!(
            refund_unused(&p, &used, RefundKind::Source, &mut done),
            Err(RefundError::AlreadyRefunded("a".into()))
        );
        let over = BTreeMap::from([("a".to_string(), 4u128)]);
        assert_eq!(
            refund_unused(&p, &over, RefundKind::Source, &mut BTreeSet::new()),
            Err(RefundError::UsedExceedsAllocated("a".into()))
        );
    }

    #[test]
    fn liq05_threshold_unwind_once_unknown_held() {
        use CommitmentState::*;
        let mut cs = vec![
            ("a".to_string(), 60u128, Committed),
            ("b".to_string(), 30, Committed),
            ("c".to_string(), 9, SubmissionUnknown),
        ];
        assert_eq!(
            evaluate_funding("USDC", &mut cs, 100, 50, 49).0,
            FundingDecision::Pending
        );
        let (d, ev) = evaluate_funding("USDC", &mut cs, 100, 50, 50);
        assert_eq!(d, FundingDecision::Blocked);
        assert_eq!(ev.iter().map(|e| e.amount).sum::<u128>(), 90);
        assert_eq!(cs[2].2, SubmissionUnknown);
        let (d2, ev2) = evaluate_funding("USDC", &mut cs, 100, 50, 51);
        assert_eq!((d2, ev2.len()), (FundingDecision::Blocked, 0));
        let mut ok = vec![("a".to_string(), 100u128, Committed)];
        assert_eq!(
            evaluate_funding("USDC", &mut ok, 100, 50, 60).0,
            FundingDecision::Dispatch
        );
        assert_eq!(ok[0].2, Committed);
        // 60 confirmed + 40 unknown is not funded, before or after the deadline, and nothing unwinds.
        let mut maybe = vec![
            ("a".to_string(), 60u128, Committed),
            ("b".to_string(), 40, SubmissionUnknown),
        ];
        for now in [49, 50] {
            let (d, ev) = evaluate_funding("USDC", &mut maybe, 100, 50, now);
            assert_eq!((d, ev.len()), (FundingDecision::Pending, 0));
        }
    }
}

// ---- Multi-leg plans (T-SET02..06,10,11,13,14, T-REL06) ----
mod plans {
    use crate::ledger::*;

    fn leg(r: &str, a: LegAmount) -> Leg {
        Leg {
            recipient: r.into(),
            network: "stellar-testnet".into(),
            amount: a,
        }
    }
    fn plan(legs: Vec<Leg>, sponsor: u128) -> SettlementPlan {
        SettlementPlan {
            asset: "USDC".into(),
            legs,
            fee_cap: 10,
            sponsor_atoms: sponsor,
        }
    }
    fn two() -> Vec<Leg> {
        vec![
            leg("a", LegAmount::Bps(6000)),
            leg("b", LegAmount::Bps(4000)),
        ]
    }

    #[test]
    fn set02_edit_or_reorder_voids_approval() {
        let p = plan(two(), 5);
        let d = plan_digest(&p);
        assert!(approval_valid(&d, &p).is_ok());
        let mut swapped = p.clone();
        swapped.legs.swap(0, 1);
        assert_eq!(
            approval_valid(&d, &swapped),
            Err(PlanError::ApprovalDigestMismatch)
        );
        let mut sp = p.clone();
        sp.sponsor_atoms += 1;
        assert_eq!(
            approval_valid(&d, &sp),
            Err(PlanError::ApprovalDigestMismatch)
        );
        assert_ne!(plan_digest(&sp), d);
    }

    #[test]
    fn set03_leg_count_duplicates_network() {
        let n = "stellar-testnet";
        assert!(validate_legs(&[leg("a", LegAmount::Fixed(1))], n).is_ok());
        let five: Vec<Leg> = (0..5)
            .map(|i| leg(&format!("r{i}"), LegAmount::Fixed(1)))
            .collect();
        assert!(validate_legs(&five, n).is_ok());
        assert_eq!(validate_legs(&[], n), Err(PlanError::LegCount(0)));
        let six: Vec<Leg> = (0..6)
            .map(|i| leg(&format!("r{i}"), LegAmount::Fixed(1)))
            .collect();
        assert_eq!(validate_legs(&six, n), Err(PlanError::LegCount(6)));
        assert_eq!(
            validate_legs(&[leg("a", LegAmount::Fixed(0))], n),
            Err(PlanError::ZeroAmount)
        );
        let dup = [leg("a", LegAmount::Fixed(1)), leg("a", LegAmount::Fixed(2))];
        assert_eq!(validate_legs(&dup, n), Err(PlanError::DuplicateDestination));
        assert_eq!(
            validate_legs(&[leg("a", LegAmount::Fixed(1))], "other"),
            Err(PlanError::WrongNetwork("stellar-testnet".into()))
        );
    }

    #[test]
    fn set04_fixed_then_bps() {
        let mut legs = vec![leg("f", LegAmount::Fixed(11))];
        legs.extend(two());
        assert_eq!(allocate_legs(101, &legs).unwrap(), vec![11, 54, 36]);
        assert_eq!(allocate_legs(10, &legs), Err(PlanError::FixedExceedsNet));
        // Leftover atoms go to the largest remainder, ties to the earliest leg.
        let half = [
            leg("a", LegAmount::Bps(5000)),
            leg("b", LegAmount::Bps(5000)),
        ];
        assert_eq!(allocate_legs(11, &half).unwrap(), vec![6, 5]);
        let skew = [
            leg("a", LegAmount::Bps(1000)),
            leg("b", LegAmount::Bps(9000)),
        ];
        assert_eq!(allocate_legs(19, &skew).unwrap(), vec![2, 17]);
        // A fully fixed plan must use the net exactly.
        let fixed = [leg("a", LegAmount::Fixed(60))];
        assert_eq!(allocate_legs(60, &fixed).unwrap(), vec![60]);
        assert_eq!(
            allocate_legs(100, &fixed),
            Err(PlanError::ResidualUnallocated(40))
        );
        let bad = vec![
            leg("a", LegAmount::Bps(6000)),
            leg("b", LegAmount::Bps(3999)),
        ];
        assert_eq!(allocate_legs(100, &bad), Err(PlanError::BpsSum(9999)));
    }

    #[test]
    fn set05_leg_ids_stable_and_order_bound() {
        let p = plan(two(), 0);
        let d = plan_digest(&p);
        assert_ne!(plan_leg_id(&d, 0), plan_leg_id(&d, 1));
        assert_eq!(plan_leg_id(&d, 0), plan_leg_id(&d, 0));
        let mut r = p.clone();
        r.legs.swap(0, 1);
        let d2 = plan_digest(&r);
        assert_ne!(plan_leg_id(&d, 0), plan_leg_id(&d2, 0));
        assert_ne!(plan_leg_id(&d, 1), plan_leg_id(&d2, 1));
    }

    #[test]
    fn set06_independent_legs_single_resolution() {
        let (mut a, mut b, mut c) = (LegState::Applied, LegState::Applied, LegState::Rejected);
        assert_eq!(resolve_leg(&mut a, true), Err(PlanError::ClosedLeg));
        assert_eq!(resolve_leg(&mut b, false), Err(PlanError::ClosedLeg));
        assert!(resolve_leg(&mut c, true).is_ok()); // retry wins
        assert_eq!(resolve_leg(&mut c, false), Err(PlanError::ClosedLeg)); // reclaim loses
        assert_eq!(
            (a, b, c),
            (LegState::Applied, LegState::Applied, LegState::Retried)
        );
        let mut pending = LegState::Pending;
        assert_eq!(
            resolve_leg(&mut pending, true),
            Err(PlanError::LegNotRejected)
        );
    }

    #[test]
    fn set10_sponsor_reserve_exhaust_self_pay() {
        let p = plan(two(), 7);
        let mut s = Sponsorship {
            allowance: 10,
            ..Default::default()
        };
        s.reserve(&p).unwrap();
        assert_eq!((s.allowance, s.reserved), (3, 7));
        assert_eq!(s.reserve(&p), Err(PlanError::SponsorAlreadyReserved));
        let mut ex = Sponsorship {
            allowance: 6,
            ..Default::default()
        };
        assert_eq!(ex.reserve(&p), Err(PlanError::SponsorExhausted));
        assert_eq!(s.switch_to_self_pay(), 7);
        assert_eq!(
            (s.allowance, s.reserved, s.approved_digest.is_none()),
            (10, 0, true)
        );
        assert_eq!(s.switch_to_self_pay(), 0); // released once
    }

    #[test]
    fn set11_adapter_registry() {
        let a = AdapterId {
            address: "0xA".into(),
            code_hash: "h1".into(),
            version: 1,
            operation: "deposit".into(),
        };
        let mut r = AdapterRegistry::default();
        assert_eq!(r.can_dispatch(&a), Err(PlanError::AdapterNotRegistered));
        r.register(&a);
        assert!(r.can_dispatch(&a).is_ok());
        let mut changed = a.clone();
        changed.code_hash = "h2".into();
        assert_eq!(r.can_dispatch(&changed), Err(PlanError::AdapterMismatch));
        r.unregister(&a);
        assert_eq!(r.can_dispatch(&a), Err(PlanError::AdapterNotRegistered));
    }

    #[test]
    fn set13_action_outcome_checks() {
        let ok = ActionObservation {
            observed_shares: 100,
            owner: "ben".into(),
            pulled: 50,
            residual_allowance: 0,
        };
        assert!(check_action_outcome(100, "ben", 50, &ok).is_ok());
        let mut o = ok.clone();
        o.observed_shares = 99;
        assert_eq!(
            check_action_outcome(100, "ben", 50, &o),
            Err(PlanError::ShortOutput {
                min: 100,
                observed: 99
            })
        );
        let mut o = ok.clone();
        o.owner = "eve".into();
        assert_eq!(
            check_action_outcome(100, "ben", 50, &o),
            Err(PlanError::WrongBeneficiary)
        );
        let mut o = ok.clone();
        o.pulled = 49;
        assert_eq!(
            check_action_outcome(100, "ben", 50, &o),
            Err(PlanError::PartialPull)
        );
        let mut o = ok;
        o.residual_allowance = 1;
        assert_eq!(
            check_action_outcome(100, "ben", 50, &o),
            Err(PlanError::ResidualAllowance)
        );
    }

    #[test]
    fn set14_amend_only_before_dispatch() {
        let mut p = plan(two(), 0);
        let old = plan_digest(&p);
        let (nd, approvals) =
            amend_plan(&mut p, vec![leg("c", LegAmount::Fixed(5))], false).unwrap();
        assert_ne!(nd, old);
        assert!(approvals.is_empty());
        assert_eq!(
            approval_valid(&old, &p),
            Err(PlanError::ApprovalDigestMismatch)
        );
        assert_eq!(
            amend_plan(&mut p, two(), true),
            Err(PlanError::AmendAfterDispatch)
        );
    }

    #[test]
    fn rel06_exhaustive_conservation_and_bounds() {
        // 1-5 legs, bps splits in 2500 steps, nets 0..=40 plus u128::MAX
        let splits: [&[u32]; 5] = [
            &[10000],
            &[2500, 7500],
            &[2500, 2500, 5000],
            &[2500; 4],
            &[2500, 2500, 2500, 1000, 1500],
        ];
        for s in splits {
            let legs: Vec<Leg> = s
                .iter()
                .enumerate()
                .map(|(i, b)| leg(&format!("r{i}"), LegAmount::Bps(*b)))
                .collect();
            for net in (0..=40u128).chain([u128::MAX, u128::MAX - 1, 10_000, 9_999]) {
                let out = allocate_legs(net, &legs).unwrap();
                assert_eq!(out.len(), s.len());
                assert_eq!(
                    out.iter()
                        .fold(0u128, |a, v| a.checked_add(*v).expect("no overflow")),
                    net
                );
            }
        }
        // mixed fixed + bps conserves too
        for fixed in 0..=20u128 {
            for net in fixed..=40 {
                let mut legs = vec![leg("f", LegAmount::Fixed(fixed))];
                legs.extend(two());
                assert_eq!(allocate_legs(net, &legs).unwrap().iter().sum::<u128>(), net);
            }
        }
        assert_eq!(
            allocate_legs(
                u128::MAX,
                &[
                    leg("f", LegAmount::Fixed(u128::MAX)),
                    leg("g", LegAmount::Fixed(1))
                ]
            ),
            Err(PlanError::Overflow)
        );
    }
}
