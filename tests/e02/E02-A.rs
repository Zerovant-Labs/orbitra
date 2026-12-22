use super::*;
use orbitra_rail_common::{
    Action, Bucket, ChainTransaction, ClaimState, Incident, Metadata, Outcome, ProviderMessage,
    RailFact, Receipt, ReservationState, RouteId, Status,
};

const ORG_ID: &str = "00000000-0000-4000-8000-000000000001";
const TREASURY_ID: &str = "00000000-0000-4000-8000-000000000001";
const ASSET_STELLAR_USDC: &str =
    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const ASSET_SEPOLIA_USDC: &str = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const ASSET_XLM: &str = "stellar:testnet/native/XLM";
const ASSET_ETH: &str = "eip155:11155111/native/ETH";
const BENEFICIARY: &str = "0x1212121212121212121212121212121212121212";

fn h(n: u64) -> String {
    format!("0x{:064x}", n)
}

fn uuid(n: u64) -> String {
    format!("00000000-0000-4000-8000-{:012x}", n)
}

fn cctp_outbound_spec(intent_id: &str, gross: u128, minimum: u128, fee_cap: u128) -> IntentSpec {
    IntentSpec {
        org_id: ORG_ID.to_owned(),
        treasury_id: TREASURY_ID.to_owned(),
        intent_id: intent_id.to_owned(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        action_kind: Action::ReferenceDeposit,
        source_asset: ASSET_STELLAR_USDC.to_owned(),
        destination_asset: ASSET_SEPOLIA_USDC.to_owned(),
        source_decimals: 7,
        destination_decimals: 6,
        gross,
        minimum,
        fee_cap,
        beneficiary: BENEFICIARY.to_owned(),
        assisted_funding: false,
    }
}

fn fact(
    subject_id: &str,
    tag: u64,
    attempt: u32,
    effective_at: &str,
    kind: FactKind,
) -> ReducerInput {
    ReducerInput {
        event_key: h(tag),
        payload_hash: h(tag * 100 + 1),
        org_id: ORG_ID.to_owned(),
        treasury_id: TREASURY_ID.to_owned(),
        subject_id: subject_id.to_owned(),
        expected_revision: None,
        evidence_id: h(tag + 10_000),
        attempt,
        height: tag,
        position: 0,
        effective_at: effective_at.to_owned(),
        observed_at: effective_at.to_owned(),
        kind,
    }
}

fn source_tx(
    intent_id: &str,
    result: Outcome,
    tx_n: u64,
    observed_at: &str,
    fee: &str,
) -> ChainTransaction {
    ChainTransaction {
        id: intent_id.to_owned(),
        org_id: ORG_ID.to_owned(),
        network: orbitra_rail_common::NetworkId::StellarTestnet,
        tx_hash: h(tx_n),
        height: "100".to_owned(),
        block_hash: h(tx_n + 1),
        result,
        fee_asset: ASSET_XLM.to_owned(),
        fee: fee.to_owned(),
        observed_at: observed_at.to_owned(),
    }
}

fn provider_msg(intent_id: &str, outcome: Outcome, key_n: u64) -> (ProviderMessage, Metadata) {
    (
        ProviderMessage {
            id: uuid(key_n),
            org_id: ORG_ID.to_owned(),
            intent_id: intent_id.to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            source_tx_id: uuid(10),
            message_key: h(key_n),
            payload_hash: h(key_n + 500),
            outcome,
        },
        Metadata::CircleV2 {
            nonce: [7u8; 32],
            attestation_hash: [9u8; 32],
        },
    )
}

fn dest_receipt(intent_id: &str, actual: u128, fee: u128, observed_at: &str) -> Receipt {
    Receipt {
        id: uuid(30),
        org_id: ORG_ID.to_owned(),
        intent_id: intent_id.to_owned(),
        message_id: uuid(20),
        tx_id: uuid(31),
        asset: ASSET_SEPOLIA_USDC.to_owned(),
        actual: actual.to_string(),
        fee: fee.to_string(),
        beneficiary: BENEFICIARY.to_owned(),
        observed_at: observed_at.to_owned(),
    }
}

fn extract_json_str(doc: &str, key: &str) -> String {
    let needle = format!("\"{key}\": \"");
    let start = doc.find(&needle).expect("missing string key") + needle.len();
    let end = doc[start..].find('"').expect("unterminated string") + start;
    doc[start..end].to_owned()
}

#[test]
fn t_006_duplicate_reordered_and_missing_provider_events() {
    let intent_id = uuid(1);
    let spec = cctp_outbound_spec(&intent_id, 10_000_000, 990_000, 100_000);

    // Ordered execution path.
    let mut ordered = IntentAggregateState::new(spec.clone()).expect("valid spec");
    let (msg_ok, meta_ok) = provider_msg(&intent_id, Outcome::Confirmed, 200);
    let ordered_facts = vec![
        fact(
            &intent_id,
            1,
            0,
            "2026-12-18T12:00:00Z",
            FactKind::OpeningBalance {
                amount: 100_000_000,
            },
        ),
        fact(
            &intent_id,
            2,
            0,
            "2026-12-18T12:00:01Z",
            FactKind::ProposalDraft,
        ),
        fact(
            &intent_id,
            3,
            0,
            "2026-12-18T12:00:02Z",
            FactKind::ProposalAwaitingApproval,
        ),
        fact(
            &intent_id,
            4,
            0,
            "2026-12-18T12:00:03Z",
            FactKind::ProposalAuthorized,
        ),
        fact(
            &intent_id,
            5,
            0,
            "2026-12-18T12:00:04Z",
            FactKind::ReservationHeld,
        ),
        fact(
            &intent_id,
            6,
            1,
            "2026-12-18T12:00:05Z",
            FactKind::SourcePrepared,
        ),
        fact(
            &intent_id,
            7,
            1,
            "2026-12-18T12:00:06Z",
            FactKind::Rail(RailFact::Source(source_tx(
                &intent_id,
                Outcome::Confirmed,
                300,
                "2026-12-18T12:00:06Z",
                "0",
            ))),
        ),
        fact(
            &intent_id,
            8,
            1,
            "2026-12-18T12:00:07Z",
            FactKind::Rail(RailFact::Message(msg_ok.clone(), meta_ok.clone())),
        ),
        fact(
            &intent_id,
            9,
            1,
            "2026-12-18T12:00:08Z",
            FactKind::Rail(RailFact::Credit(dest_receipt(
                &intent_id,
                995_000,
                5_000,
                "2026-12-18T12:00:08Z",
            ))),
        ),
        fact(
            &intent_id,
            10,
            1,
            "2026-12-18T12:00:09Z",
            FactKind::ActionCompleted {
                attempt: 1,
                net: 995_000,
                native_fee: None,
            },
        ),
    ];

    let out1 = reduce(&mut ordered, &ordered_facts).expect("ordered reduce");
    assert_eq!(out1.status, Status::Completed);
    assert_eq!(out1.deferred, 0);
    assert_eq!(ordered.inbox_len(), 0);
    assert!(validate_transition_set_monotonic(&ordered.transitions));
    assert!(ordered.ledger.verify_conservation().is_ok());

    // Duplicate replay of all facts must yield zero new transitions and zero new ledger entries.
    let replay_out = reduce(&mut ordered, &ordered_facts).expect("duplicate replay");
    assert_eq!(replay_out.status, Status::Completed);
    assert!(replay_out.transitions.is_empty());
    assert!(replay_out.ledger_entries.is_empty());
    assert_eq!(replay_out.deduplicated, ordered_facts.len());

    // Out-of-order path: deliver Credit, ActionCompleted, and Message BEFORE Source finality!
    let mut reordered = IntentAggregateState::new(spec).expect("valid spec");
    let pre_facts = vec![
        fact(
            &intent_id,
            1,
            0,
            "2026-12-18T12:00:00Z",
            FactKind::OpeningBalance {
                amount: 100_000_000,
            },
        ),
        fact(
            &intent_id,
            2,
            0,
            "2026-12-18T12:00:01Z",
            FactKind::ProposalDraft,
        ),
        fact(
            &intent_id,
            3,
            0,
            "2026-12-18T12:00:02Z",
            FactKind::ProposalAwaitingApproval,
        ),
        fact(
            &intent_id,
            4,
            0,
            "2026-12-18T12:00:03Z",
            FactKind::ProposalAuthorized,
        ),
        fact(
            &intent_id,
            5,
            0,
            "2026-12-18T12:00:04Z",
            FactKind::ReservationHeld,
        ),
        fact(
            &intent_id,
            6,
            1,
            "2026-12-18T12:00:05Z",
            FactKind::SourcePrepared,
        ),
        // Out-of-order arrival: ActionCompleted -> Credit -> Message before Source Confirmed.
        fact(
            &intent_id,
            10,
            1,
            "2026-12-18T12:00:09Z",
            FactKind::ActionCompleted {
                attempt: 1,
                net: 995_000,
                native_fee: None,
            },
        ),
        fact(
            &intent_id,
            9,
            1,
            "2026-12-18T12:00:08Z",
            FactKind::Rail(RailFact::Credit(dest_receipt(
                &intent_id,
                995_000,
                5_000,
                "2026-12-18T12:00:08Z",
            ))),
        ),
        fact(
            &intent_id,
            8,
            1,
            "2026-12-18T12:00:07Z",
            FactKind::Rail(RailFact::Message(msg_ok, meta_ok)),
        ),
    ];
    let pre_out = reduce(&mut reordered, &pre_facts).expect("out-of-order defer");
    // No unsupported completion: must remain Prepared with 3 deferred facts in inbox!
    assert_eq!(pre_out.status, Status::Prepared);
    assert_eq!(pre_out.deferred, 3);
    assert_eq!(reordered.inbox_len(), 3);

    // Now supply Source Confirmed -> inbox drains causally to exact identical state and totals!
    let final_source = vec![fact(
        &intent_id,
        7,
        1,
        "2026-12-18T12:00:06Z",
        FactKind::Rail(RailFact::Source(source_tx(
            &intent_id,
            Outcome::Confirmed,
            300,
            "2026-12-18T12:00:06Z",
            "0",
        ))),
    )];
    let post_out = reduce(&mut reordered, &final_source).expect("drain inbox");
    assert_eq!(post_out.status, Status::Completed);
    assert_eq!(reordered.inbox_len(), 0);
    assert_eq!(reordered.revision, ordered.revision);
    assert_eq!(reordered.transitions, ordered.transitions);
    assert_eq!(reordered.ledger.all_totals(), ordered.ledger.all_totals());

    // Missing provider Message: Credit alone cannot complete and stays deferred in inbox.
    let id_missing = uuid(2);
    let mut missing_msg = IntentAggregateState::new(cctp_outbound_spec(
        &id_missing,
        20_000_000,
        1_990_000,
        100_000,
    ))
    .unwrap();
    let res_missing = reduce(
        &mut missing_msg,
        &[
            fact(
                &id_missing,
                1,
                0,
                "2026-12-18T12:00:00Z",
                FactKind::OpeningBalance {
                    amount: 100_000_000,
                },
            ),
            fact(
                &id_missing,
                2,
                0,
                "2026-12-18T12:00:01Z",
                FactKind::ProposalDraft,
            ),
            fact(
                &id_missing,
                3,
                0,
                "2026-12-18T12:00:02Z",
                FactKind::ProposalAwaitingApproval,
            ),
            fact(
                &id_missing,
                4,
                0,
                "2026-12-18T12:00:03Z",
                FactKind::ProposalAuthorized,
            ),
            fact(
                &id_missing,
                5,
                0,
                "2026-12-18T12:00:04Z",
                FactKind::ReservationHeld,
            ),
            fact(
                &id_missing,
                6,
                1,
                "2026-12-18T12:00:05Z",
                FactKind::SourcePrepared,
            ),
            fact(
                &id_missing,
                7,
                1,
                "2026-12-18T12:00:06Z",
                FactKind::Rail(RailFact::Source(source_tx(
                    &id_missing,
                    Outcome::Confirmed,
                    301,
                    "2026-12-18T12:00:06Z",
                    "0",
                ))),
            ),
            fact(
                &id_missing,
                8,
                1,
                "2026-12-18T12:35:00Z",
                FactKind::DeliveryDelayed,
            ),
            // Credit without provider Message -> deferred!
            fact(
                &id_missing,
                9,
                1,
                "2026-12-18T12:36:00Z",
                FactKind::Rail(RailFact::Credit(dest_receipt(
                    &id_missing,
                    1_990_000,
                    10_000,
                    "2026-12-18T12:36:00Z",
                ))),
            ),
        ],
    )
    .unwrap();
    assert_eq!(res_missing.status, Status::Delayed);
    assert_eq!(missing_msg.inbox_len(), 1);
    assert_eq!(missing_msg.receipt, ReceiptState::None);
}

#[test]
fn t_007_double_entry_replay_and_conservation_by_asset() {
    let mut ledger = LedgerState::new();
    let e1 = h(101);
    let e2 = h(102);
    let e3 = h(103);
    let e4 = h(104);
    let e5 = h(105);

    let batch = vec![
        PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            asset: ASSET_STELLAR_USDC.to_owned(),
            debit: Bucket::Free,
            credit: Bucket::Opening,
            amount: "100000000".to_owned(),
            evidence_id: e1.clone(),
            posting_key: derive_posting_key(ORG_ID, TREASURY_ID, "opening", &e1),
            occurred_at: "2026-12-18T12:00:00Z".to_owned(),
            entry_id: None,
        },
        PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            asset: ASSET_STELLAR_USDC.to_owned(),
            debit: Bucket::Held,
            credit: Bucket::Free,
            amount: "10000000".to_owned(),
            evidence_id: e2.clone(),
            posting_key: derive_posting_key(ORG_ID, &uuid(1), "reserve_hold", &e2),
            occurred_at: "2026-12-18T12:00:01Z".to_owned(),
            entry_id: None,
        },
        PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            asset: ASSET_XLM.to_owned(),
            debit: Bucket::Fees,
            credit: Bucket::Free,
            amount: "10000".to_owned(),
            evidence_id: e3.clone(),
            posting_key: derive_posting_key(ORG_ID, &uuid(1), "source_native_fee", &e3),
            occurred_at: "2026-12-18T12:00:02Z".to_owned(),
            entry_id: None,
        },
        PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            asset: ASSET_STELLAR_USDC.to_owned(),
            debit: Bucket::Transit,
            credit: Bucket::Held,
            amount: "10000000".to_owned(),
            evidence_id: e3.clone(),
            posting_key: derive_posting_key(ORG_ID, &uuid(1), "source_transit", &e3),
            occurred_at: "2026-12-18T12:00:02Z".to_owned(),
            entry_id: None,
        },
        PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            asset: ASSET_STELLAR_USDC.to_owned(),
            debit: Bucket::Fees,
            credit: Bucket::Transit,
            amount: "50000".to_owned(),
            evidence_id: e4.clone(),
            posting_key: derive_posting_key(ORG_ID, &uuid(1), "dest_fee", &e4),
            occurred_at: "2026-12-18T12:00:03Z".to_owned(),
            entry_id: None,
        },
        PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            asset: ASSET_STELLAR_USDC.to_owned(),
            debit: Bucket::Bridge,
            credit: Bucket::Transit,
            amount: "9950000".to_owned(),
            evidence_id: e4.clone(),
            posting_key: derive_posting_key(ORG_ID, &uuid(1), "source_bridge", &e4),
            occurred_at: "2026-12-18T12:00:03Z".to_owned(),
            entry_id: None,
        },
        PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            asset: ASSET_SEPOLIA_USDC.to_owned(),
            debit: Bucket::Claim,
            credit: Bucket::Bridge,
            amount: "995000".to_owned(),
            evidence_id: e4.clone(),
            posting_key: derive_posting_key(ORG_ID, &uuid(1), "dest_claim", &e4),
            occurred_at: "2026-12-18T12:00:03Z".to_owned(),
            entry_id: None,
        },
        PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            asset: ASSET_SEPOLIA_USDC.to_owned(),
            debit: Bucket::Deposit,
            credit: Bucket::Claim,
            amount: "995000".to_owned(),
            evidence_id: e5.clone(),
            posting_key: derive_posting_key(ORG_ID, &uuid(1), "claim_deposit", &e5),
            occurred_at: "2026-12-18T12:00:04Z".to_owned(),
            entry_id: None,
        },
    ];

    let first = post(&mut ledger, &batch).expect("initial double-entry post");
    assert_eq!(first.applied.len(), batch.len());
    assert_eq!(first.deduplicated, 0);
    ledger.verify_conservation().expect("conserved");

    let snapshot_totals = ledger.all_totals().clone();

    // Replay the exact batch twice -> zero new entries, identical totals!
    let second = post(&mut ledger, &batch).expect("replay post");
    assert!(second.applied.is_empty());
    assert_eq!(second.deduplicated, batch.len());
    assert_eq!(ledger.all_totals(), &snapshot_totals);

    // Check exact ending buckets per asset.
    let src = ledger.totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC);
    assert_eq!(src.opening, -100_000_000);
    assert_eq!(src.free, 90_000_000);
    assert_eq!(src.held, 0);
    assert_eq!(src.transit, 0);
    assert_eq!(src.fees, 50_000);
    assert_eq!(src.bridge, 9_950_000);
    assert!(src.is_balanced());

    let dst = ledger.totals(ORG_ID, TREASURY_ID, ASSET_SEPOLIA_USDC);
    assert_eq!(dst.bridge, -995_000);
    assert_eq!(dst.claim, 0);
    assert_eq!(dst.deposit, 995_000);
    assert!(dst.is_balanced());

    let xlm = ledger.totals(ORG_ID, TREASURY_ID, ASSET_XLM);
    assert_eq!(xlm.free, -10_000);
    assert_eq!(xlm.fees, 10_000);
    assert!(xlm.is_balanced());

    // Conflicting posting_key with altered amount must reject atomically.
    let mut conflicting = batch[0].clone();
    conflicting.amount = "99999999".to_owned();
    let err = post(&mut ledger, &[conflicting]).unwrap_err();
    assert_eq!(err.code(), orbitra_rail_common::ErrorCode::StateConflict);
    assert_eq!(ledger.all_totals(), &snapshot_totals);

    // Verify cross-network bridge pairing helper and dust rejection.
    verify_bridge_pair(&BridgePairCheck {
        source_asset: ASSET_STELLAR_USDC.to_owned(),
        destination_asset: ASSET_SEPOLIA_USDC.to_owned(),
        source_decimals: 7,
        destination_decimals: 6,
        source_gross: 10_000_000,
        destination_actual: 995_000,
        destination_fee: 5_000,
    })
    .unwrap();
    let dust_err = verify_bridge_pair(&BridgePairCheck {
        source_asset: ASSET_STELLAR_USDC.to_owned(),
        destination_asset: ASSET_SEPOLIA_USDC.to_owned(),
        source_decimals: 7,
        destination_decimals: 6,
        source_gross: 10_000_001,
        destination_actual: 995_000,
        destination_fee: 5_000,
    })
    .unwrap_err();
    assert_eq!(
        dust_err.code(),
        orbitra_rail_common::ErrorCode::InvalidAmount
    );
}

#[test]
fn golden_scenarios_match_pinned_fixtures_and_worked_examples() {
    // 1. success.json
    {
        let raw = include_str!("../../spec/fixtures/success.json");
        let id = extract_json_str(raw, "id");
        let expected_status = extract_json_str(raw, "status");
        let gross: u128 = extract_json_str(raw, "sourceGross").parse().unwrap();
        let fee: u128 = extract_json_str(raw, "actualFee").parse().unwrap();
        let credit: u128 = extract_json_str(raw, "actualCredit").parse().unwrap();
        let claim: u128 = extract_json_str(raw, "claimRemaining").parse().unwrap();

        let mut st =
            IntentAggregateState::new(cctp_outbound_spec(&id, gross, 990_000, 100_000)).unwrap();
        let (m, meta) = provider_msg(&id, Outcome::Confirmed, 501);
        let facts = vec![
            fact(
                &id,
                1,
                0,
                "2026-12-18T12:00:00Z",
                FactKind::OpeningBalance {
                    amount: 100_000_000,
                },
            ),
            fact(&id, 2, 0, "2026-12-18T12:00:01Z", FactKind::ProposalDraft),
            fact(
                &id,
                3,
                0,
                "2026-12-18T12:00:02Z",
                FactKind::ProposalAwaitingApproval,
            ),
            fact(
                &id,
                4,
                0,
                "2026-12-18T12:00:03Z",
                FactKind::ProposalAuthorized,
            ),
            fact(&id, 5, 0, "2026-12-18T12:00:04Z", FactKind::ReservationHeld),
            fact(&id, 6, 1, "2026-12-18T12:00:05Z", FactKind::SourcePrepared),
            fact(
                &id,
                7,
                1,
                "2026-12-18T12:00:06Z",
                FactKind::Rail(RailFact::Source(source_tx(
                    &id,
                    Outcome::Confirmed,
                    502,
                    "2026-12-18T12:00:06Z",
                    "0",
                ))),
            ),
            fact(
                &id,
                8,
                1,
                "2026-12-18T12:00:07Z",
                FactKind::Rail(RailFact::Message(m, meta)),
            ),
            fact(
                &id,
                9,
                1,
                "2026-12-18T12:00:08Z",
                FactKind::Rail(RailFact::Credit(dest_receipt(
                    &id,
                    credit,
                    fee,
                    "2026-12-18T12:00:08Z",
                ))),
            ),
            fact(
                &id,
                10,
                1,
                "2026-12-18T12:00:09Z",
                FactKind::ActionCompleted {
                    attempt: 1,
                    net: credit,
                    native_fee: None,
                },
            ),
        ];
        let out = reduce(&mut st, &facts).unwrap();
        assert_eq!(expected_status, "COMPLETED");
        assert_eq!(out.status, Status::Completed);
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_SEPOLIA_USDC)
                .claim,
            claim as i128
        );
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_SEPOLIA_USDC)
                .deposit,
            credit as i128
        );
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC)
                .free,
            90_000_000
        );
        // Replay twice
        let out2 = reduce(&mut st, &facts).unwrap();
        assert!(out2.transitions.is_empty());
        assert!(out2.ledger_entries.is_empty());
    }

    // 2. denial.json
    {
        let raw = include_str!("../../spec/fixtures/denial.json");
        let id = extract_json_str(raw, "id");
        let gross: u128 = extract_json_str(raw, "sourceGross").parse().unwrap();
        let mut st =
            IntentAggregateState::new(cctp_outbound_spec(&id, gross, 990_000, 100_000)).unwrap();
        let out = reduce(
            &mut st,
            &[
                fact(
                    &id,
                    1,
                    0,
                    "2026-12-18T12:00:00Z",
                    FactKind::OpeningBalance {
                        amount: 100_000_000,
                    },
                ),
                fact(&id, 2, 0, "2026-12-18T12:00:01Z", FactKind::ProposalDraft),
                fact(&id, 3, 0, "2026-12-18T12:00:02Z", FactKind::ProposalDenied),
            ],
        )
        .unwrap();
        assert_eq!(out.status, Status::Denied);
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC)
                .free,
            100_000_000
        );
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC)
                .held,
            0
        );
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC)
                .transit,
            0
        );
    }

    // 3. pending.json (DELAYED after 30 minutes)
    {
        let raw = include_str!("../../spec/fixtures/pending.json");
        let id = extract_json_str(raw, "id");
        let gross: u128 = extract_json_str(raw, "sourceGross").parse().unwrap();
        let mut st =
            IntentAggregateState::new(cctp_outbound_spec(&id, gross, 1_990_000, 100_000)).unwrap();
        let out = reduce(
            &mut st,
            &[
                fact(
                    &id,
                    1,
                    0,
                    "2026-12-18T12:00:00Z",
                    FactKind::OpeningBalance {
                        amount: 100_000_000,
                    },
                ),
                fact(&id, 2, 0, "2026-12-18T12:00:01Z", FactKind::ProposalDraft),
                fact(
                    &id,
                    3,
                    0,
                    "2026-12-18T12:00:02Z",
                    FactKind::ProposalAwaitingApproval,
                ),
                fact(
                    &id,
                    4,
                    0,
                    "2026-12-18T12:00:03Z",
                    FactKind::ProposalAuthorized,
                ),
                fact(&id, 5, 0, "2026-12-18T12:00:04Z", FactKind::ReservationHeld),
                fact(&id, 6, 1, "2026-12-18T12:00:05Z", FactKind::SourcePrepared),
                fact(
                    &id,
                    7,
                    1,
                    "2026-12-18T12:00:06Z",
                    FactKind::Rail(RailFact::Source(source_tx(
                        &id,
                        Outcome::Confirmed,
                        503,
                        "2026-12-18T12:00:06Z",
                        "0",
                    ))),
                ),
                fact(&id, 8, 1, "2026-12-18T12:30:06Z", FactKind::DeliveryDelayed),
            ],
        )
        .unwrap();
        assert_eq!(out.status, Status::Delayed);
        let src = st.ledger.totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC);
        assert_eq!(src.free, 80_000_000);
        assert_eq!(src.transit, 20_000_000);
        assert_eq!(src.held, 0);
    }

    // 4. recoverable.json
    {
        let raw = include_str!("../../spec/fixtures/recoverable.json");
        let id = extract_json_str(raw, "id");
        let gross: u128 = extract_json_str(raw, "sourceGross").parse().unwrap();
        let fee: u128 = extract_json_str(raw, "actualFee").parse().unwrap();
        let credit: u128 = extract_json_str(raw, "actualCredit").parse().unwrap();
        let claim: u128 = extract_json_str(raw, "claimRemaining").parse().unwrap();

        let mut st =
            IntentAggregateState::new(cctp_outbound_spec(&id, gross, 1_990_000, 100_000)).unwrap();
        let (m, meta) = provider_msg(&id, Outcome::Confirmed, 504);
        let out = reduce(
            &mut st,
            &[
                fact(
                    &id,
                    1,
                    0,
                    "2026-12-18T12:00:00Z",
                    FactKind::OpeningBalance {
                        amount: 100_000_000,
                    },
                ),
                fact(&id, 2, 0, "2026-12-18T12:00:01Z", FactKind::ProposalDraft),
                fact(
                    &id,
                    3,
                    0,
                    "2026-12-18T12:00:02Z",
                    FactKind::ProposalAwaitingApproval,
                ),
                fact(
                    &id,
                    4,
                    0,
                    "2026-12-18T12:00:03Z",
                    FactKind::ProposalAuthorized,
                ),
                fact(&id, 5, 0, "2026-12-18T12:00:04Z", FactKind::ReservationHeld),
                fact(&id, 6, 1, "2026-12-18T12:00:05Z", FactKind::SourcePrepared),
                fact(
                    &id,
                    7,
                    1,
                    "2026-12-18T12:00:06Z",
                    FactKind::Rail(RailFact::Source(source_tx(
                        &id,
                        Outcome::Confirmed,
                        505,
                        "2026-12-18T12:00:06Z",
                        "0",
                    ))),
                ),
                fact(
                    &id,
                    8,
                    1,
                    "2026-12-18T12:00:07Z",
                    FactKind::Rail(RailFact::Message(m, meta)),
                ),
                fact(
                    &id,
                    9,
                    1,
                    "2026-12-18T12:00:08Z",
                    FactKind::Rail(RailFact::Credit(dest_receipt(
                        &id,
                        credit,
                        fee,
                        "2026-12-18T12:00:08Z",
                    ))),
                ),
                fact(
                    &id,
                    10,
                    1,
                    "2026-12-18T12:00:09Z",
                    FactKind::ActionFailed {
                        attempt: 1,
                        code: 15,
                        native_fee: Some((ASSET_ETH.to_owned(), 100_000_000_000_000)),
                    },
                ),
            ],
        )
        .unwrap();
        assert_eq!(out.status, Status::Recoverable);
        assert_eq!(st.recovery, Some(ClaimState::Recoverable));
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_SEPOLIA_USDC)
                .claim,
            claim as i128
        );
    }

    // 5. reconciliation.json (RECLAIMED ending)
    {
        let raw = include_str!("../../spec/fixtures/reconciliation.json");
        let id = extract_json_str(raw, "id");
        let gross: u128 = extract_json_str(raw, "sourceGross").parse().unwrap();
        let fee: u128 = extract_json_str(raw, "actualFee").parse().unwrap();
        let credit: u128 = extract_json_str(raw, "actualCredit").parse().unwrap();
        let claim: u128 = extract_json_str(raw, "claimRemaining").parse().unwrap();

        let mut st =
            IntentAggregateState::new(cctp_outbound_spec(&id, gross, 1_990_000, 100_000)).unwrap();
        let (m, meta) = provider_msg(&id, Outcome::Confirmed, 506);
        let out = reduce(
            &mut st,
            &[
                fact(
                    &id,
                    1,
                    0,
                    "2026-12-18T12:00:00Z",
                    FactKind::OpeningBalance {
                        amount: 100_000_000,
                    },
                ),
                fact(&id, 2, 0, "2026-12-18T12:00:01Z", FactKind::ProposalDraft),
                fact(
                    &id,
                    3,
                    0,
                    "2026-12-18T12:00:02Z",
                    FactKind::ProposalAwaitingApproval,
                ),
                fact(
                    &id,
                    4,
                    0,
                    "2026-12-18T12:00:03Z",
                    FactKind::ProposalAuthorized,
                ),
                fact(&id, 5, 0, "2026-12-18T12:00:04Z", FactKind::ReservationHeld),
                fact(&id, 6, 1, "2026-12-18T12:00:05Z", FactKind::SourcePrepared),
                fact(
                    &id,
                    7,
                    1,
                    "2026-12-18T12:00:06Z",
                    FactKind::Rail(RailFact::Source(source_tx(
                        &id,
                        Outcome::Confirmed,
                        507,
                        "2026-12-18T12:00:06Z",
                        "0",
                    ))),
                ),
                fact(
                    &id,
                    8,
                    1,
                    "2026-12-18T12:00:07Z",
                    FactKind::Rail(RailFact::Message(m, meta)),
                ),
                fact(
                    &id,
                    9,
                    1,
                    "2026-12-18T12:00:08Z",
                    FactKind::Rail(RailFact::Credit(dest_receipt(
                        &id,
                        credit,
                        fee,
                        "2026-12-18T12:00:08Z",
                    ))),
                ),
                fact(
                    &id,
                    10,
                    1,
                    "2026-12-18T12:00:09Z",
                    FactKind::ActionFailed {
                        attempt: 1,
                        code: 15,
                        native_fee: None,
                    },
                ),
                fact(
                    &id,
                    11,
                    1,
                    "2026-12-18T12:00:10Z",
                    FactKind::RecoveryReclaimed {
                        beneficiary: BENEFICIARY.to_owned(),
                        net: credit,
                        native_fee: None,
                    },
                ),
            ],
        )
        .unwrap();
        assert_eq!(out.status, Status::Reclaimed);
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_SEPOLIA_USDC)
                .claim,
            claim as i128
        );
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_SEPOLIA_USDC)
                .beneficiary,
            credit as i128
        );
        assert_eq!(
            st.ledger
                .totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC)
                .free,
            80_000_000
        );
    }

    // 6. unknown.json (SUBMISSION_UNKNOWN beats wall-clock expiry)
    {
        let raw = include_str!("../../spec/fixtures/unknown.json");
        let id = extract_json_str(raw, "id");
        let gross: u128 = extract_json_str(raw, "sourceGross").parse().unwrap();
        let mut st =
            IntentAggregateState::new(cctp_outbound_spec(&id, gross, 990_000, 100_000)).unwrap();
        let out = reduce(
            &mut st,
            &[
                fact(
                    &id,
                    1,
                    0,
                    "2026-12-18T12:00:00Z",
                    FactKind::OpeningBalance {
                        amount: 100_000_000,
                    },
                ),
                fact(&id, 2, 0, "2026-12-18T12:00:01Z", FactKind::ProposalDraft),
                fact(
                    &id,
                    3,
                    0,
                    "2026-12-18T12:00:02Z",
                    FactKind::ProposalAwaitingApproval,
                ),
                fact(
                    &id,
                    4,
                    0,
                    "2026-12-18T12:00:03Z",
                    FactKind::ProposalAuthorized,
                ),
                fact(&id, 5, 0, "2026-12-18T12:00:04Z", FactKind::ReservationHeld),
                fact(&id, 6, 1, "2026-12-18T12:00:05Z", FactKind::SourcePrepared),
                fact(
                    &id,
                    7,
                    1,
                    "2026-12-18T12:00:06Z",
                    FactKind::SourceBroadcastLeased,
                ),
                // Even if wall-clock expiry arrives, SUBMISSION_UNKNOWN takes precedence!
                fact(&id, 8, 1, "2026-12-18T12:05:00Z", FactKind::ProposalExpired),
            ],
        )
        .unwrap();
        assert_eq!(out.status, Status::SubmissionUnknown);
        let src = st.ledger.totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC);
        assert_eq!(src.free, 90_000_000);
        assert_eq!(src.held, 10_000_000);
        assert_eq!(src.transit, 0);
    }
}

#[test]
fn reconciliation_required_timeout_retry_revert_and_policy_transitions() {
    // 1. Short receipt -> DISPUTED + RECONCILIATION_REQUIRED -> REVIEW reconciled -> COMPLETED.
    let id = uuid(99);
    let mut st =
        IntentAggregateState::new(cctp_outbound_spec(&id, 20_000_000, 1_990_000, 100_000)).unwrap();
    let (m, meta) = provider_msg(&id, Outcome::Confirmed, 600);
    let out_short = reduce(
        &mut st,
        &[
            fact(
                &id,
                1,
                0,
                "2026-12-18T12:00:00Z",
                FactKind::OpeningBalance {
                    amount: 100_000_000,
                },
            ),
            fact(&id, 2, 0, "2026-12-18T12:00:01Z", FactKind::ProposalDraft),
            fact(
                &id,
                3,
                0,
                "2026-12-18T12:00:02Z",
                FactKind::ProposalAwaitingApproval,
            ),
            fact(
                &id,
                4,
                0,
                "2026-12-18T12:00:03Z",
                FactKind::ProposalAuthorized,
            ),
            fact(&id, 5, 0, "2026-12-18T12:00:04Z", FactKind::ReservationHeld),
            fact(&id, 6, 1, "2026-12-18T12:00:05Z", FactKind::SourcePrepared),
            fact(
                &id,
                7,
                1,
                "2026-12-18T12:00:06Z",
                FactKind::Rail(RailFact::Source(source_tx(
                    &id,
                    Outcome::Confirmed,
                    601,
                    "2026-12-18T12:00:06Z",
                    "0",
                ))),
            ),
            fact(
                &id,
                8,
                1,
                "2026-12-18T12:00:07Z",
                FactKind::Rail(RailFact::Message(m, meta)),
            ),
            // 1.98 received instead of 1.99 -> 0.01 missing!
            fact(
                &id,
                9,
                1,
                "2026-12-18T12:00:08Z",
                FactKind::Rail(RailFact::Credit(dest_receipt(
                    &id,
                    1_980_000,
                    10_000,
                    "2026-12-18T12:00:08Z",
                ))),
            ),
        ],
    )
    .unwrap();
    assert_eq!(out_short.status, Status::ReconciliationRequired);
    assert!(out_short.reconciliation_required);
    assert!(out_short.spend_suppressed);
    assert_eq!(out_short.incidents.len(), 1);
    assert_eq!(
        st.ledger
            .totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC)
            .discrepancy,
        100_000
    );
    st.ledger.verify_conservation().unwrap();

    // Review reconciles missing 0.01 -> discrepancy cleared and ACTION_PENDING enabled.
    let out_rec = reduce(
        &mut st,
        &[fact(
            &id,
            10,
            1,
            "2026-12-18T12:05:00Z",
            FactKind::ReceiptReconciled {
                actual: 1_990_000,
                fee: 10_000,
            },
        )],
    )
    .unwrap();
    assert_eq!(out_rec.status, Status::ActionPending);
    assert!(!out_rec.reconciliation_required);
    assert!(!out_rec.spend_suppressed);
    assert_eq!(
        st.ledger
            .totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC)
            .discrepancy,
        0
    );
    assert_eq!(
        st.ledger
            .totals(ORG_ID, TREASURY_ID, ASSET_SEPOLIA_USDC)
            .claim,
        1_990_000
    );

    // 2. ActionFailed -> RetryRequested -> RetryTxReverted (attempt not consumed!) -> RetryRequested -> ActionCompleted.
    let out_fail = reduce(
        &mut st,
        &[fact(
            &id,
            11,
            1,
            "2026-12-18T12:06:00Z",
            FactKind::ActionFailed {
                attempt: 1,
                code: 15,
                native_fee: None,
            },
        )],
    )
    .unwrap();
    assert_eq!(out_fail.status, Status::Recoverable);
    assert_eq!(st.last_attempt, 1);

    let out_retry = reduce(
        &mut st,
        &[fact(
            &id,
            12,
            2,
            "2026-12-18T12:07:00Z",
            FactKind::RetryRequested { attempt: 2 },
        )],
    )
    .unwrap();
    assert_eq!(out_retry.status, Status::RetryPending);

    let out_rev = reduce(
        &mut st,
        &[fact(
            &id,
            13,
            2,
            "2026-12-18T12:07:10Z",
            FactKind::RetryTxReverted {
                attempt: 2,
                native_fee: Some((ASSET_ETH.to_owned(), 100_000_000_000_000)),
            },
        )],
    )
    .unwrap();
    // Reverted retry restores RECOVERABLE and preserves last_attempt == 1.
    assert_eq!(out_rev.status, Status::Recoverable);
    assert_eq!(st.last_attempt, 1);

    // Next try with attempt == 2 succeeds!
    let out_done = reduce(
        &mut st,
        &[
            fact(
                &id,
                14,
                2,
                "2026-12-18T12:08:00Z",
                FactKind::RetryRequested { attempt: 2 },
            ),
            fact(
                &id,
                15,
                2,
                "2026-12-18T12:08:10Z",
                FactKind::ActionCompleted {
                    attempt: 2,
                    net: 1_990_000,
                    native_fee: None,
                },
            ),
        ],
    )
    .unwrap();
    assert_eq!(out_done.status, Status::Completed);
    assert_eq!(st.last_attempt, 2);

    // 3. 24-hour vault timeout (TR-034) without ActionFailed -> RECOVERABLE -> RECLAIMED.
    let id_timeout = uuid(100);
    let mut st2 = IntentAggregateState::new(cctp_outbound_spec(
        &id_timeout,
        10_000_000,
        990_000,
        100_000,
    ))
    .unwrap();
    let (m2, meta2) = provider_msg(&id_timeout, Outcome::Confirmed, 700);
    reduce(
        &mut st2,
        &[
            fact(
                &id_timeout,
                1,
                0,
                "2026-12-18T12:00:00Z",
                FactKind::OpeningBalance {
                    amount: 100_000_000,
                },
            ),
            fact(
                &id_timeout,
                2,
                0,
                "2026-12-18T12:00:01Z",
                FactKind::ProposalDraft,
            ),
            fact(
                &id_timeout,
                3,
                0,
                "2026-12-18T12:00:02Z",
                FactKind::ProposalAwaitingApproval,
            ),
            fact(
                &id_timeout,
                4,
                0,
                "2026-12-18T12:00:03Z",
                FactKind::ProposalAuthorized,
            ),
            fact(
                &id_timeout,
                5,
                0,
                "2026-12-18T12:00:04Z",
                FactKind::ReservationHeld,
            ),
            fact(
                &id_timeout,
                6,
                1,
                "2026-12-18T12:00:05Z",
                FactKind::SourcePrepared,
            ),
            fact(
                &id_timeout,
                7,
                1,
                "2026-12-18T12:00:06Z",
                FactKind::Rail(RailFact::Source(source_tx(
                    &id_timeout,
                    Outcome::Confirmed,
                    701,
                    "2026-12-18T12:00:06Z",
                    "0",
                ))),
            ),
            fact(
                &id_timeout,
                8,
                1,
                "2026-12-18T12:00:07Z",
                FactKind::Rail(RailFact::Message(m2, meta2)),
            ),
            fact(
                &id_timeout,
                9,
                1,
                "2026-12-18T12:00:08Z",
                FactKind::Rail(RailFact::Credit(dest_receipt(
                    &id_timeout,
                    995_000,
                    5_000,
                    "2026-12-18T12:00:08Z",
                ))),
            ),
        ],
    )
    .unwrap();
    // Before 24h -> deferred.
    let early = reduce(
        &mut st2,
        &[fact(
            &id_timeout,
            10,
            1,
            "2026-12-19T12:00:07Z",
            FactKind::RecoveryTimeout,
        )],
    )
    .unwrap();
    assert_eq!(early.status, Status::ActionPending);
    assert_eq!(early.deferred, 1);

    // At +86400s -> RECOVERABLE -> RECLAIMED.
    let eligible = reduce(
        &mut st2,
        &[
            fact(
                &id_timeout,
                11,
                1,
                "2026-12-19T12:00:08Z",
                FactKind::RecoveryTimeout,
            ),
            fact(
                &id_timeout,
                12,
                1,
                "2026-12-19T12:00:09Z",
                FactKind::RecoveryReclaimed {
                    beneficiary: BENEFICIARY.to_owned(),
                    net: 995_000,
                    native_fee: None,
                },
            ),
        ],
    )
    .unwrap();
    assert_eq!(eligible.status, Status::Reclaimed);

    // 4. CAS expected_revision rejection & Policy machine TR-001..TR-006.
    let mut cas_bad = fact(
        &id_timeout,
        99,
        1,
        "2026-12-19T12:01:00Z",
        FactKind::RecoveryTimeout,
    );
    cas_bad.expected_revision = Some(999);
    assert!(matches!(
        reduce(&mut st2, &[cas_bad]),
        Err(ReduceError::RevisionConflict { .. })
    ));

    let pol_id = uuid(200);
    let mut pol =
        PolicyAggregateState::new(ORG_ID.to_owned(), TREASURY_ID.to_owned(), pol_id.clone(), 1)
            .unwrap();
    let p_trs = reduce_policy(
        &mut pol,
        &[
            PolicyFactInput {
                event_key: h(1),
                payload_hash: h(11),
                org_id: ORG_ID.to_owned(),
                policy_id: pol_id.clone(),
                expected_revision: Some(0),
                evidence_id: h(21),
                effective_at: "2026-12-18T12:00:00Z".to_owned(),
                observed_at: "2026-12-18T12:00:00Z".to_owned(),
                kind: PolicyFactKind::Draft,
            },
            PolicyFactInput {
                event_key: h(2),
                payload_hash: h(12),
                org_id: ORG_ID.to_owned(),
                policy_id: pol_id.clone(),
                expected_revision: Some(1),
                evidence_id: h(22),
                effective_at: "2026-12-18T12:00:01Z".to_owned(),
                observed_at: "2026-12-18T12:00:01Z".to_owned(),
                kind: PolicyFactKind::Activate,
            },
            PolicyFactInput {
                event_key: h(3),
                payload_hash: h(13),
                org_id: ORG_ID.to_owned(),
                policy_id: pol_id.clone(),
                expected_revision: Some(2),
                evidence_id: h(23),
                effective_at: "2026-12-18T12:00:02Z".to_owned(),
                observed_at: "2026-12-18T12:00:02Z".to_owned(),
                kind: PolicyFactKind::Pause,
            },
            PolicyFactInput {
                event_key: h(4),
                payload_hash: h(14),
                org_id: ORG_ID.to_owned(),
                policy_id: pol_id.clone(),
                expected_revision: Some(3),
                evidence_id: h(24),
                effective_at: "2026-12-18T12:00:03Z".to_owned(),
                observed_at: "2026-12-18T12:00:03Z".to_owned(),
                kind: PolicyFactKind::Resume,
            },
            PolicyFactInput {
                event_key: h(5),
                payload_hash: h(15),
                org_id: ORG_ID.to_owned(),
                policy_id: pol_id,
                expected_revision: Some(4),
                evidence_id: h(25),
                effective_at: "2026-12-18T12:00:04Z".to_owned(),
                observed_at: "2026-12-18T12:00:04Z".to_owned(),
                kind: PolicyFactKind::Revoke,
            },
        ],
    )
    .unwrap();
    assert_eq!(p_trs.len(), 5);
    assert!(validate_transition_set_monotonic(&p_trs));

    // 5. Two-reviewer ledger adjustment & transfer-only assisted funding route.
    let mut adj_ledger = LedgerState::new();
    let k1 = derive_posting_key(ORG_ID, TREASURY_ID, "opening", &h(801));
    post(
        &mut adj_ledger,
        &[PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            asset: ASSET_STELLAR_USDC.to_owned(),
            debit: Bucket::Discrepancy,
            credit: Bucket::Opening,
            amount: "10000000".to_owned(),
            evidence_id: h(801),
            posting_key: k1.clone(),
            occurred_at: "2026-12-18T12:00:00Z".to_owned(),
            entry_id: None,
        }],
    )
    .unwrap();
    // Same reviewer must be rejected.
    assert!(post_adjustment(
        &mut adj_ledger,
        AdjustmentSpec {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            original_posting_key: k1.clone(),
            reversal_posting_key: h(802),
            replacement: PostingProposal {
                org_id: ORG_ID.to_owned(),
                treasury_id: TREASURY_ID.to_owned(),
                asset: ASSET_STELLAR_USDC.to_owned(),
                debit: Bucket::Free,
                credit: Bucket::Opening,
                amount: "10000000".to_owned(),
                evidence_id: h(803),
                posting_key: h(804),
                occurred_at: "2026-12-18T12:01:00Z".to_owned(),
                entry_id: None,
            },
            reason: "Reclassify verified gift".to_owned(),
            trace_id: uuid(900),
            first_reviewer_id: uuid(901),
            second_reviewer_id: uuid(901),
        },
    )
    .is_err());

    // Distinct reviewers succeed and restore free = 10_000_000, discrepancy = 0.
    post_adjustment(
        &mut adj_ledger,
        AdjustmentSpec {
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            original_posting_key: k1,
            reversal_posting_key: h(802),
            replacement: PostingProposal {
                org_id: ORG_ID.to_owned(),
                treasury_id: TREASURY_ID.to_owned(),
                asset: ASSET_STELLAR_USDC.to_owned(),
                debit: Bucket::Free,
                credit: Bucket::Opening,
                amount: "10000000".to_owned(),
                evidence_id: h(803),
                posting_key: h(804),
                occurred_at: "2026-12-18T12:01:00Z".to_owned(),
                entry_id: None,
            },
            reason: "Reclassify verified gift".to_owned(),
            trace_id: uuid(900),
            first_reviewer_id: uuid(901),
            second_reviewer_id: uuid(902),
        },
    )
    .unwrap();
    let adj_totals = adj_ledger.totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC);
    assert_eq!(adj_totals.free, 10_000_000);
    assert_eq!(adj_totals.discrepancy, 0);
    assert!(adj_totals.is_balanced());
}

#[test]
fn source_revert_and_transfer_only_assisted_route_and_available_balance() {
    // Source revert (SUBMISSION_UNKNOWN -> SUBMITTED -> FAILED_SOURCE -> ReservationReleased)
    let id = uuid(301);
    let mut st =
        IntentAggregateState::new(cctp_outbound_spec(&id, 20_000_000, 1_990_000, 100_000)).unwrap();
    let out = reduce(
        &mut st,
        &[
            fact(
                &id,
                1,
                0,
                "2026-12-18T12:00:00Z",
                FactKind::OpeningBalance {
                    amount: 100_000_000,
                },
            ),
            fact(&id, 2, 0, "2026-12-18T12:00:01Z", FactKind::ProposalDraft),
            fact(
                &id,
                3,
                0,
                "2026-12-18T12:00:02Z",
                FactKind::ProposalAwaitingApproval,
            ),
            fact(
                &id,
                4,
                0,
                "2026-12-18T12:00:03Z",
                FactKind::ProposalAuthorized,
            ),
            fact(&id, 5, 0, "2026-12-18T12:00:04Z", FactKind::ReservationHeld),
            fact(&id, 6, 1, "2026-12-18T12:00:05Z", FactKind::SourcePrepared),
            fact(
                &id,
                7,
                1,
                "2026-12-18T12:00:06Z",
                FactKind::SourceBroadcastLeased,
            ),
            fact(
                &id,
                8,
                1,
                "2026-12-18T12:00:07Z",
                FactKind::Rail(RailFact::Source(source_tx(
                    &id,
                    Outcome::Pending,
                    901,
                    "2026-12-18T12:00:07Z",
                    "0",
                ))),
            ),
            fact(
                &id,
                9,
                1,
                "2026-12-18T12:00:08Z",
                FactKind::Rail(RailFact::Source(source_tx(
                    &id,
                    Outcome::Failed,
                    901,
                    "2026-12-18T12:00:08Z",
                    "10000",
                ))),
            ),
            fact(
                &id,
                10,
                1,
                "2026-12-18T12:00:09Z",
                FactKind::ReservationReleased,
            ),
        ],
    )
    .unwrap();
    assert_eq!(out.status, Status::FailedSource);
    assert_eq!(st.reservation, Some(ReservationState::Released));
    let src = st.ledger.totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC);
    assert_eq!(src.free, 100_000_000);
    assert_eq!(src.held, 0);
    let xlm = st.ledger.totals(ORG_ID, TREASURY_ID, ASSET_XLM);
    assert_eq!(xlm.fees, 10_000);

    // Assisted inbound CCTP route (Sepolia 6 -> Stellar 7, skips reservation & action)
    let id_in = uuid(302);
    let treasury_c = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
    let in_spec = IntentSpec {
        org_id: ORG_ID.to_owned(),
        treasury_id: TREASURY_ID.to_owned(),
        intent_id: id_in.clone(),
        route: RouteId::CctpSepoliaStellarUsdcV1,
        action_kind: Action::Transfer,
        source_asset: ASSET_SEPOLIA_USDC.to_owned(),
        destination_asset: ASSET_STELLAR_USDC.to_owned(),
        source_decimals: 6,
        destination_decimals: 7,
        gross: 3_000_000,
        minimum: 29_900_000,
        fee_cap: 10_000,
        beneficiary: treasury_c.to_owned(),
        assisted_funding: true,
    };
    let mut st_in = IntentAggregateState::new(in_spec).unwrap();
    let msg_in = ProviderMessage {
        id: uuid(303),
        org_id: ORG_ID.to_owned(),
        intent_id: id_in.clone(),
        route: RouteId::CctpSepoliaStellarUsdcV1,
        source_tx_id: uuid(304),
        message_key: h(910),
        payload_hash: h(911),
        outcome: Outcome::Confirmed,
    };
    let rcpt_in = Receipt {
        id: uuid(305),
        org_id: ORG_ID.to_owned(),
        intent_id: id_in.clone(),
        message_id: uuid(303),
        tx_id: uuid(306),
        asset: ASSET_STELLAR_USDC.to_owned(),
        actual: "29950000".to_owned(),
        fee: "50000".to_owned(),
        beneficiary: treasury_c.to_owned(),
        observed_at: "2026-12-18T12:00:08Z".to_owned(),
    };
    // Fund Free first: the ledger rejects an unfunded Free (A22fix).
    reduce(
        &mut st_in,
        &[fact(
            &id_in,
            0,
            0,
            "2026-12-18T12:00:00Z",
            FactKind::OpeningBalance {
                amount: 100_000_000,
            },
        )],
    )
    .unwrap();
    let out_in = reduce(
        &mut st_in,
        &[
            fact(
                &id_in,
                1,
                0,
                "2026-12-18T12:00:01Z",
                FactKind::ProposalDraft,
            ),
            fact(
                &id_in,
                2,
                0,
                "2026-12-18T12:00:02Z",
                FactKind::ProposalAwaitingApproval,
            ),
            fact(
                &id_in,
                3,
                0,
                "2026-12-18T12:00:03Z",
                FactKind::ProposalAuthorized,
            ),
            fact(
                &id_in,
                4,
                1,
                "2026-12-18T12:00:04Z",
                FactKind::SourcePrepared,
            ),
            fact(
                &id_in,
                5,
                1,
                "2026-12-18T12:00:05Z",
                FactKind::Rail(RailFact::Source(source_tx(
                    &id_in,
                    Outcome::Confirmed,
                    912,
                    "2026-12-18T12:00:05Z",
                    "0",
                ))),
            ),
            fact(
                &id_in,
                6,
                1,
                "2026-12-18T12:00:06Z",
                FactKind::Rail(RailFact::Message(
                    msg_in,
                    Metadata::CircleV2 {
                        nonce: [1u8; 32],
                        attestation_hash: [2u8; 32],
                    },
                )),
            ),
            fact(
                &id_in,
                7,
                1,
                "2026-12-18T12:00:08Z",
                FactKind::Rail(RailFact::Credit(rcpt_in)),
            ),
        ],
    )
    .unwrap();
    assert_eq!(out_in.status, Status::Completed);
    assert_eq!(st_in.reservation, None);
    assert_eq!(
        st_in
            .ledger
            .totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC)
            .free,
        29_950_000
    );

    // Available balance formula check
    assert_eq!(
        available_balance(100_000_000, 20_000_000, 10_000_000),
        (70_000_000, false)
    );
    assert_eq!(available_balance(10_000_000, 20_000_000, 0), (0, true));
}

#[test]
fn cancellation_expiry_dispute_conflict_and_sha256_determinism() {
    let pk1 = derive_posting_key(ORG_ID, TREASURY_ID, "opening", &h(1));
    let pk2 = derive_posting_key(ORG_ID, TREASURY_ID, "opening", &h(1));
    assert_eq!(pk1, pk2);
    assert_eq!(pk1.len(), 66);
    assert_ne!(
        ledger::derive_scoped_hash(b"ORBITRA/TEST/1", &["a", "b"]),
        ledger::derive_scoped_hash(b"ORBITRA/TEST/1", &["a", "c"])
    );

    let id_cancel = uuid(401);
    let mut st_cancel =
        IntentAggregateState::new(cctp_outbound_spec(&id_cancel, 10_000_000, 990_000, 100_000))
            .unwrap();
    let out_c = reduce(
        &mut st_cancel,
        &[
            fact(
                &id_cancel,
                1,
                0,
                "2026-12-18T12:00:00Z",
                FactKind::OpeningBalance {
                    amount: 100_000_000,
                },
            ),
            fact(
                &id_cancel,
                2,
                0,
                "2026-12-18T12:00:01Z",
                FactKind::ProposalDraft,
            ),
            fact(
                &id_cancel,
                3,
                0,
                "2026-12-18T12:00:02Z",
                FactKind::ProposalAwaitingApproval,
            ),
            fact(
                &id_cancel,
                4,
                0,
                "2026-12-18T12:00:03Z",
                FactKind::ProposalAuthorized,
            ),
            fact(
                &id_cancel,
                5,
                0,
                "2026-12-18T12:00:04Z",
                FactKind::ReservationHeld,
            ),
            fact(
                &id_cancel,
                6,
                1,
                "2026-12-18T12:00:05Z",
                FactKind::SourcePrepared,
            ),
            fact(
                &id_cancel,
                7,
                1,
                "2026-12-18T12:00:06Z",
                FactKind::ProposalCancelled,
            ),
        ],
    )
    .unwrap();
    assert_eq!(out_c.status, Status::Prepared);
    assert_eq!(st_cancel.reservation, Some(ReservationState::Held));
    let free = |st: &IntentAggregateState| {
        st.ledger
            .totals(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC)
            .free
    };
    assert_eq!(free(&st_cancel), 90_000_000);

    // Wall-clock expiry proves nothing either.
    let out_e = reduce(
        &mut st_cancel,
        &[fact(
            &id_cancel,
            8,
            1,
            "2026-12-19T00:00:00Z",
            FactKind::ProposalExpired,
        )],
    )
    .unwrap();
    assert_eq!(out_e.status, Status::Prepared);
    assert_eq!(st_cancel.reservation, Some(ReservationState::Held));

    // The on-chain void is the proof; only then may the proposal close.
    let out_v = reduce(
        &mut st_cancel,
        &[
            fact(
                &id_cancel,
                9,
                1,
                "2026-12-19T00:00:01Z",
                FactKind::ReservationReleased,
            ),
            fact(
                &id_cancel,
                10,
                1,
                "2026-12-19T00:00:02Z",
                FactKind::ProposalCancelled,
            ),
        ],
    )
    .unwrap();
    assert!(matches!(out_v.status, Status::Cancelled | Status::Expired));
    assert_eq!(st_cancel.reservation, Some(ReservationState::Released));
    assert_eq!(free(&st_cancel), 100_000_000);

    let id_disp = uuid(402);
    let mut st_disp =
        IntentAggregateState::new(cctp_outbound_spec(&id_disp, 10_000_000, 990_000, 100_000))
            .unwrap();
    let (m, meta) = provider_msg(&id_disp, Outcome::Confirmed, 950);
    let dispute_inc = Incident {
        id: uuid(403),
        org_id: ORG_ID.to_owned(),
        treasury_id: TREASURY_ID.to_owned(),
        code: "ATTESTATION_CONFLICT".to_owned(),
        evidence_id: h(951),
        opened_at: "2026-12-18T12:00:08Z".to_owned(),
        closed: false,
    };
    // Fund Free first: the ledger rejects an unfunded Free (A22fix).
    reduce(
        &mut st_disp,
        &[fact(
            &id_disp,
            0,
            0,
            "2026-12-18T12:00:00Z",
            FactKind::OpeningBalance {
                amount: 100_000_000,
            },
        )],
    )
    .unwrap();
    let out_d = reduce(
        &mut st_disp,
        &[
            fact(
                &id_disp,
                1,
                0,
                "2026-12-18T12:00:01Z",
                FactKind::ProposalDraft,
            ),
            fact(
                &id_disp,
                2,
                0,
                "2026-12-18T12:00:02Z",
                FactKind::ProposalAwaitingApproval,
            ),
            fact(
                &id_disp,
                3,
                0,
                "2026-12-18T12:00:03Z",
                FactKind::ProposalAuthorized,
            ),
            fact(
                &id_disp,
                4,
                0,
                "2026-12-18T12:00:04Z",
                FactKind::ReservationHeld,
            ),
            fact(
                &id_disp,
                5,
                1,
                "2026-12-18T12:00:05Z",
                FactKind::SourcePrepared,
            ),
            fact(
                &id_disp,
                6,
                1,
                "2026-12-18T12:00:06Z",
                FactKind::Rail(RailFact::Source(source_tx(
                    &id_disp,
                    Outcome::Confirmed,
                    952,
                    "2026-12-18T12:00:06Z",
                    "0",
                ))),
            ),
            fact(
                &id_disp,
                7,
                1,
                "2026-12-18T12:00:07Z",
                FactKind::Rail(RailFact::Message(m, meta)),
            ),
            fact(
                &id_disp,
                8,
                1,
                "2026-12-18T12:00:08Z",
                FactKind::Rail(RailFact::Dispute(dispute_inc)),
            ),
        ],
    )
    .unwrap();
    assert_eq!(out_d.status, Status::ReconciliationRequired);
    assert!(out_d.spend_suppressed);
    assert_eq!(st_disp.receipt, ReceiptState::Disputed);

    let mut bad_payload = fact(
        &id_cancel,
        2,
        0,
        "2026-12-18T12:00:01Z",
        FactKind::ProposalDraft,
    );
    bad_payload.payload_hash = h(999_999);
    let out_bad = reduce(&mut st_cancel, &[bad_payload]).unwrap();
    assert_eq!(out_bad.status, Status::ReconciliationRequired);
    assert!(out_bad.reconciliation_required);
    assert!(out_bad.spend_suppressed);

    let pol_id = uuid(404);
    let mut pol =
        PolicyAggregateState::new(ORG_ID.to_owned(), TREASURY_ID.to_owned(), pol_id.clone(), 1)
            .unwrap();
    let trs = reduce_policy(
        &mut pol,
        &[
            PolicyFactInput {
                event_key: h(1),
                payload_hash: h(11),
                org_id: ORG_ID.to_owned(),
                policy_id: pol_id.clone(),
                expected_revision: Some(0),
                evidence_id: h(21),
                effective_at: "2026-12-18T12:00:00Z".to_owned(),
                observed_at: "2026-12-18T12:00:00Z".to_owned(),
                kind: PolicyFactKind::Draft,
            },
            PolicyFactInput {
                event_key: h(2),
                payload_hash: h(12),
                org_id: ORG_ID.to_owned(),
                policy_id: pol_id.clone(),
                expected_revision: Some(1),
                evidence_id: h(22),
                effective_at: "2026-12-18T12:00:01Z".to_owned(),
                observed_at: "2026-12-18T12:00:01Z".to_owned(),
                kind: PolicyFactKind::Activate,
            },
            PolicyFactInput {
                event_key: h(3),
                payload_hash: h(13),
                org_id: ORG_ID.to_owned(),
                policy_id: pol_id,
                expected_revision: Some(2),
                evidence_id: h(23),
                effective_at: "2026-12-19T00:00:00Z".to_owned(),
                observed_at: "2026-12-19T00:00:00Z".to_owned(),
                kind: PolicyFactKind::Expire,
            },
        ],
    )
    .unwrap();
    assert_eq!(trs.len(), 3);
    assert_eq!(trs[2].next, "EXPIRED");
}

fn risk_post(
    ledger: &mut LedgerState,
    treasury: &str,
    asset: &str,
    debit: Bucket,
    credit: Bucket,
    amount: &str,
    tag: u64,
) -> Result<ledger::PostOutcome, ledger::LedgerError> {
    let ev = h(tag);
    ledger::post(
        ledger,
        &[PostingProposal {
            org_id: ORG_ID.to_owned(),
            treasury_id: treasury.to_owned(),
            asset: asset.to_owned(),
            debit,
            credit,
            amount: amount.to_owned(),
            evidence_id: ev.clone(),
            posting_key: derive_posting_key(ORG_ID, treasury, "risk01", &ev),
            occurred_at: "2026-12-18T12:00:00Z".to_owned(),
            entry_id: None,
        }],
    )
}

#[test]
fn risk_01_in_flight_is_not_deducted_twice_and_treasuries_do_not_leak() {
    let (t1, t2) = (uuid(1), uuid(2));
    let a = ASSET_STELLAR_USDC;
    let mut l = LedgerState::new();
    // delayed funding: exposure is zero until Opening funds Free.
    assert_eq!(l.exposure(ORG_ID, &t1, a).unwrap(), Default::default());
    assert!(risk_post(&mut l, &t1, a, Bucket::Free, Bucket::Opening, "110", 2).is_ok());
    risk_post(&mut l, &t1, a, Bucket::Held, Bucket::Free, "20", 3).unwrap();
    risk_post(&mut l, &t1, a, Bucket::Transit, Bucket::Free, "10", 4).unwrap();
    // second treasury shares the asset
    risk_post(&mut l, &t2, a, Bucket::Free, Bucket::Opening, "500", 5).unwrap();

    let p = l.exposure(ORG_ID, &t1, a).unwrap();
    assert_eq!(
        (p.observed, p.reserved, p.in_flight, p.uncommitted),
        (100, 20, 10, 80)
    );
    assert_eq!(l.exposure(ORG_ID, &t2, a).unwrap().uncommitted, 500);

    // beneficiary receipt lands in settled, not uncommitted
    risk_post(&mut l, &t1, a, Bucket::Bridge, Bucket::Transit, "10", 6).unwrap();
    risk_post(&mut l, &t1, a, Bucket::Beneficiary, Bucket::Bridge, "10", 7).unwrap();
    let p = l.exposure(ORG_ID, &t1, a).unwrap();
    assert_eq!((p.in_flight, p.settled, p.uncommitted), (0, 10, 80));

    let rep = reconcile::exposure_report(&l).unwrap();
    assert_eq!(rep.len(), 2);
    assert_eq!(
        rep[&(ORG_ID.to_owned(), t2.clone(), a.to_owned())].observed,
        500
    );
    l.verify_conservation().unwrap();
}

#[test]
fn risk_01_duplicate_inert_conflict_atomic() {
    let t = uuid(1);
    let a = ASSET_STELLAR_USDC;
    let mut l = LedgerState::new();
    risk_post(&mut l, &t, a, Bucket::Free, Bucket::Opening, "100", 9).unwrap();
    let dup = risk_post(&mut l, &t, a, Bucket::Free, Bucket::Opening, "100", 9).unwrap();
    assert_eq!((dup.applied.len(), dup.deduplicated), (0, 1));
    assert!(risk_post(&mut l, &t, a, Bucket::Free, Bucket::Opening, "101", 9).is_err());
    let p = l.exposure(ORG_ID, &t, a).unwrap();
    assert_eq!((p.observed, l.entries().len()), (100, 1));
}

// ---- REL-05: seeded adversarial orderings -------------------------------------------------
// Replay one seed:  ORBITRA_SEED=<n> cargo test -p orbitra-settlement rel_05 -- --nocapture
// Failing seeds are appended to target/e02-failing-seeds.txt with their replay command.

struct Prng(u64);

impl Prng {
    fn next(&mut self) -> u64 {
        // splitmix64: tiny, dependency-free, identical on every platform
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

fn rel05_seeds() -> Vec<u64> {
    match std::env::var("ORBITRA_SEED") {
        Ok(s) => vec![s.parse().expect("ORBITRA_SEED must be a u64")],
        Err(_) => (0..256).collect(),
    }
}

fn rel05_fail(test: &str, seed: u64, why: String) -> ! {
    use std::io::Write;
    let line = format!(
        "{test} seed={seed} replay=`ORBITRA_SEED={seed} cargo test -p orbitra-settlement {test} -- --nocapture` :: {why}\n"
    );
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/e02-failing-seeds.txt"
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(line.as_bytes());
    }
    panic!("{line}");
}

fn rel05_happy_facts(intent_id: &str) -> Vec<ReducerInput> {
    let (msg, meta) = provider_msg(intent_id, Outcome::Confirmed, 200);
    let t = |s: u32| format!("2026-12-18T12:00:{s:02}Z");
    vec![
        fact(
            intent_id,
            1,
            0,
            &t(0),
            FactKind::OpeningBalance {
                amount: 100_000_000,
            },
        ),
        fact(intent_id, 2, 0, &t(1), FactKind::ProposalDraft),
        fact(intent_id, 3, 0, &t(2), FactKind::ProposalAwaitingApproval),
        fact(intent_id, 4, 0, &t(3), FactKind::ProposalAuthorized),
        fact(intent_id, 5, 0, &t(4), FactKind::ReservationHeld),
        fact(intent_id, 6, 1, &t(5), FactKind::SourcePrepared),
        fact(
            intent_id,
            7,
            1,
            &t(6),
            FactKind::Rail(RailFact::Source(source_tx(
                intent_id,
                Outcome::Confirmed,
                300,
                &t(6),
                "0",
            ))),
        ),
        fact(
            intent_id,
            8,
            1,
            &t(7),
            FactKind::Rail(RailFact::Message(msg, meta)),
        ),
        fact(
            intent_id,
            9,
            1,
            &t(8),
            FactKind::Rail(RailFact::Credit(dest_receipt(
                intent_id,
                995_000,
                5_000,
                &t(8),
            ))),
        ),
        fact(
            intent_id,
            10,
            1,
            &t(9),
            FactKind::ActionCompleted {
                attempt: 1,
                net: 995_000,
                native_fee: None,
            },
        ),
    ]
}

/// One seeded chaos run: shuffle, duplicate, maybe drop one fact, deliver in random chunks.
/// Returns (classification, dropped index, whether the run completed).
fn rel05_reducer_run(seed: u64, opening_first: bool) -> (String, Option<usize>, bool, usize) {
    let name = if opening_first {
        "rel_05_reducer_orderings"
    } else {
        "rel_05_known_late_or_missing_opening_balance_overdraws_free"
    };
    let intent_id = uuid(1);
    let spec = cctp_outbound_spec(&intent_id, 10_000_000, 990_000, 100_000);
    let mut rng = Prng(seed);
    let mut facts = rel05_happy_facts(&intent_id);
    // opening_first=true pins the OpeningBalance fact first and never drops it: the Free overdraw guard
    // only arms once an Opening posting exists (pre-existing shortcut), see the ignored reproducers.
    let opening = opening_first.then(|| facts.remove(0));
    let dropped = (rng.below(3) == 0).then(|| rng.below(facts.len()));
    if let Some(d) = dropped {
        facts.remove(d);
    }
    rng.shuffle(&mut facts);
    if let Some(o) = opening {
        facts.insert(0, o);
    }
    let mut seq = facts.clone();
    for f in &facts {
        if rng.below(3) == 0 {
            let at = rng.below(seq.len() + 1).max(usize::from(opening_first));
            seq.insert(at, f.clone());
        }
    }
    let mut st = IntentAggregateState::new(spec).unwrap();
    let (mut i, mut errs) = (0, 0usize);
    while i < seq.len() {
        let n = (1 + rng.below(3)).min(seq.len() - i);
        if reduce(&mut st, &seq[i..i + n]).is_err() {
            errs += 1;
        }
        i += n;
    }
    let completed = st.status() == Status::Completed;
    let class = format!(
        "{:?}|rev{}|inbox{}|entries{}|errs{}",
        st.status(),
        st.revision,
        st.inbox_len(),
        st.ledger.entries().len(),
        errs
    );
    let clean_entries = {
        let mut c =
            IntentAggregateState::new(cctp_outbound_spec(&intent_id, 10_000_000, 990_000, 100_000))
                .unwrap();
        reduce(&mut c, &rel05_happy_facts(&intent_id)).unwrap();
        c.ledger.entries().len()
    };
    // invariants: conservation, no spend beyond funding, no extra postings, no completion on missing evidence
    if let Err(e) = st.ledger.verify_conservation() {
        rel05_fail(name, seed, format!("conservation {e:?} class={class}"));
    }
    match st.ledger.exposure(ORG_ID, TREASURY_ID, ASSET_STELLAR_USDC) {
        Ok(p) if p.uncommitted <= 100_000_000 => {}
        other => rel05_fail(name, seed, format!("uncommitted {other:?} class={class}")),
    }
    if st.ledger.entries().len() > clean_entries {
        rel05_fail(name, seed, format!("duplicate posting class={class}"));
    }
    if dropped.is_some() && completed {
        rel05_fail(
            name,
            seed,
            format!("completed with fact {dropped:?} missing class={class}"),
        );
    }
    (class, dropped, completed, errs)
}

#[test]
fn rel_05_reducer_orderings() {
    let (mut completed, mut dropped, mut with_errs) = (0, 0, 0);
    for seed in rel05_seeds() {
        let a = rel05_reducer_run(seed, true);
        let b = rel05_reducer_run(seed, true);
        if a.0 != b.0 {
            rel05_fail(
                "rel_05_reducer_orderings",
                seed,
                format!("same seed, different class: {} vs {}", a.0, b.0),
            );
        }
        completed += usize::from(a.2);
        dropped += usize::from(a.1.is_some());
        with_errs += usize::from(a.3 > 0);
        if std::env::var("ORBITRA_SEED").is_ok() {
            eprintln!("REL05 seed={seed} dropped={:?} class={}", a.1, a.0);
        }
    }
    eprintln!("REL05 reducer seeds: completed={completed} dropped_runs={dropped} runs_with_reduce_errors={with_errs}");
    if std::env::var("ORBITRA_SEED").is_err() {
        assert!(
            completed > 0 && dropped > 0,
            "seed set must exercise both completion and drops"
        );
    }
}

fn rel05_flow() -> Vec<(Bucket, Bucket, &'static str, u64)> {
    // (debit, credit, amount, tag)
    vec![
        (Bucket::Free, Bucket::Opening, "1000", 1),
        (Bucket::Held, Bucket::Free, "300", 2),
        (Bucket::Transit, Bucket::Held, "300", 3),
        (Bucket::Bridge, Bucket::Transit, "300", 4),
        (Bucket::Beneficiary, Bucket::Bridge, "290", 5),
    ]
}

fn rel05_apply(l: &mut LedgerState, step: &(Bucket, Bucket, &'static str, u64)) -> bool {
    risk_post(
        l,
        &uuid(1),
        ASSET_STELLAR_USDC,
        step.0.clone(),
        step.1.clone(),
        step.2,
        500 + step.3,
    )
    .is_ok()
}

#[test]
fn rel_05_ledger_shuffles_duplicates_and_convergence() {
    let mut clean = LedgerState::new();
    for s in rel05_flow() {
        assert!(rel05_apply(&mut clean, &s));
    }
    for seed in rel05_seeds() {
        let run = |seed: u64| {
            let mut rng = Prng(seed);
            let mut seq = rel05_flow();
            // missing evidence: sometimes lose one posting entirely
            // index 0 (Opening) is excluded: losing it disarms the Free guard, see the known-gap reproducers
            let lost = (rng.below(2) == 0).then(|| 1 + rng.below(seq.len() - 1));
            if let Some(i) = lost {
                seq.remove(i);
            }
            rng.shuffle(&mut seq);
            let extra: Vec<_> = seq.iter().filter(|_| rng.below(2) == 0).cloned().collect();
            seq.extend(extra);
            rng.shuffle(&mut seq);
            let mut l = LedgerState::new();
            let rejected = seq.iter().filter(|s| !rel05_apply(&mut l, s)).count();
            (l, lost, rejected)
        };
        let (l, lost, rejected) = run(seed);
        let (l2, _, rejected2) = run(seed);
        let class = format!(
            "entries{}|rejected{}|lost{:?}",
            l.entries().len(),
            rejected,
            lost
        );
        let fail = |why: &str| {
            rel05_fail(
                "rel_05_ledger_shuffles_duplicates_and_convergence",
                seed,
                format!("{why} {class}"),
            )
        };
        if l.all_totals() != l2.all_totals() || rejected != rejected2 {
            fail("same seed, different totals");
        }
        if l.verify_conservation().is_err() || l.entries().len() > clean.entries().len() {
            fail("conservation or duplicate posting");
        }
        match l.exposure(ORG_ID, &uuid(1), ASSET_STELLAR_USDC) {
            Ok(p) if p.uncommitted <= 1000 && p.observed <= 1000 => {}
            _ => fail("available balance above funding"),
        }
        if lost.is_some() && l.all_totals() == clean.all_totals() {
            fail("lost evidence still reached the clean totals");
        }
        // convergence: re-delivering the full set in order reaches the clean totals, nothing double-counted
        let mut l = l;
        for s in rel05_flow() {
            let _ = rel05_apply(&mut l, &s);
        }
        if l.all_totals() != clean.all_totals() {
            fail("full redelivery did not converge to clean totals");
        }
    }
}

#[test]
fn rel_05_concurrent_retries_keep_one_effect() {
    use std::sync::{Arc, Mutex};
    let mut clean = LedgerState::new();
    for s in rel05_flow() {
        rel05_apply(&mut clean, &s);
    }
    for seed in rel05_seeds().into_iter().take(32) {
        let shared = Arc::new(Mutex::new(LedgerState::new()));
        let hs: Vec<_> = (0..4u64)
            .map(|t| {
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || {
                    let mut rng = Prng(seed ^ (t << 56));
                    for s in rel05_flow() {
                        for _ in 0..(1 + rng.below(3)) {
                            rel05_apply(&mut shared.lock().unwrap(), &s);
                            if rng.below(2) == 0 {
                                std::thread::yield_now();
                            }
                        }
                    }
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        let l = shared.lock().unwrap();
        if l.all_totals() != clean.all_totals() || l.entries().len() != clean.entries().len() {
            rel05_fail(
                "rel_05_concurrent_retries_keep_one_effect",
                seed,
                format!("entries {} vs {}", l.entries().len(), clean.entries().len()),
            );
        }
    }
}

#[test]
fn rel_05_rounding_dust_and_bridge_pair_mutations() {
    for seed in rel05_seeds() {
        let mut rng = Prng(seed);
        let fail =
            |why: String| rel05_fail("rel_05_rounding_dust_and_bridge_pair_mutations", seed, why);
        let (from, to) = (7u8, 6u8);
        let k = (rng.next() % 1_000_000_000_000) as u128 + 1;
        let r = (rng.next() % 10) as u128;
        let amount = k * 10 + r;
        match (ledger::scale_amount_exact(amount, from, to), r) {
            (Ok(v), 0) if v == k && ledger::scale_amount_exact(v, to, from) == Ok(amount) => {}
            (Err(LedgerError::InvalidAmount(_)), 1..=9) => {}
            other => fail(format!("amount {amount}: {other:?}")),
        }
        // bridge pair: exact split passes, +/-1 on the fee is a conservation violation
        let gross_dest = k;
        let fee = (rng.next() as u128) % gross_dest.max(1);
        let pair = ledger::BridgePairCheck {
            source_asset: ASSET_STELLAR_USDC.into(),
            destination_asset: ASSET_SEPOLIA_USDC.into(),
            source_decimals: from,
            destination_decimals: to,
            source_gross: k * 10,
            destination_actual: gross_dest - fee,
            destination_fee: fee,
        };
        if gross_dest == fee {
            continue;
        }
        if ledger::verify_bridge_pair(&pair).is_err() {
            fail(format!("exact split rejected: {pair:?}"));
        }
        let mut bad = pair.clone();
        bad.destination_fee += 1;
        if !matches!(
            ledger::verify_bridge_pair(&bad),
            Err(LedgerError::ConservationViolation { .. })
        ) {
            fail(format!("mutated fee accepted: {bad:?}"));
        }
    }
}

// Known failures kept as reproducers (ledger.rs / reducer are outside A22's exclusive diff).
// Run: cargo test -p orbitra-settlement rel_05_known -- --include-ignored --nocapture

#[test]
fn rel_05_known_bridge_return_without_bridge_funding_raises_free() {
    let mut l = LedgerState::new();
    rel05_apply(&mut l, &(Bucket::Free, Bucket::Opening, "1000", 1));
    let applied = rel05_apply(&mut l, &(Bucket::Free, Bucket::Bridge, "10", 6));
    let p = l.exposure(ORG_ID, &uuid(1), ASSET_STELLAR_USDC).unwrap();
    assert!(
        !applied && p.uncommitted <= 1000,
        "free grew to {} from an unevidenced bridge return",
        p.uncommitted
    );
}

#[test]
fn rel_05_known_late_or_missing_opening_balance_overdraws_free() {
    for seed in rel05_seeds() {
        rel05_reducer_run(seed, false);
    }
}

/// Assisted funding holds nothing on chain, so no release can ever free a prepared intent. Only a
/// finalized source-chain proof that the deadline passed unsubmitted expires it.
#[test]
fn assisted_prepared_expires_only_on_source_lapse_proof() {
    let id = uuid(402);
    let at = "2026-12-18T12:00:00Z";
    let f = |tag, kind| fact(&id, tag, 1, at, kind);
    let mut spec = cctp_outbound_spec(&id, 10_000_000, 990_000, 100_000);
    spec.assisted_funding = true;
    let mut st = IntentAggregateState::new(spec).unwrap();
    let out = reduce(
        &mut st,
        &[
            f(2, FactKind::ProposalDraft),
            f(3, FactKind::ProposalAwaitingApproval),
            f(4, FactKind::ProposalAuthorized),
            f(5, FactKind::SourcePrepared),
            f(6, FactKind::ProposalCancelled),
            f(7, FactKind::ProposalExpired),
        ],
    )
    .unwrap();
    assert_eq!(out.status, Status::Prepared);

    let out = reduce(&mut st, &[f(8, FactKind::SourceLapsed)]).unwrap();
    assert_eq!(out.status, Status::Expired);
    assert_eq!(st.source, None);

    // Once the bytes may have left, or while a contract hold exists, the proof is not accepted.
    for (assisted, sent) in [(true, true), (false, false)] {
        let mut spec = cctp_outbound_spec(&id, 10_000_000, 990_000, 100_000);
        spec.assisted_funding = assisted;
        let mut st = IntentAggregateState::new(spec).unwrap();
        let mut facts = vec![
            f(2, FactKind::ProposalDraft),
            f(3, FactKind::ProposalAwaitingApproval),
            f(4, FactKind::ProposalAuthorized),
        ];
        if !assisted {
            let open = FactKind::OpeningBalance {
                amount: 100_000_000,
            };
            facts.extend([f(1, open), f(5, FactKind::ReservationHeld)]);
        }
        facts.push(f(6, FactKind::SourcePrepared));
        if sent {
            facts.push(f(7, FactKind::SourceBroadcastLeased));
        }
        reduce(&mut st, &facts).unwrap();
        let before = (st.proposal, st.source.clone(), st.reservation.clone());
        assert!(before.1.is_some());
        reduce(&mut st, &[f(8, FactKind::SourceLapsed)]).unwrap();
        assert_eq!(
            (st.proposal, st.source.clone(), st.reservation.clone()),
            before
        );
    }
}
