use crate::message::{
    SEPOLIA_DOMAIN, SEPOLIA_NATIVE_ASSET_ID, SEPOLIA_USDC_ASSET_ID,
    STANDARD_MIN_FINALITY_THRESHOLD, STELLAR_NATIVE_ASSET_ID, STELLAR_TESTNET_DOMAIN,
    STELLAR_USDC_ASSET_ID,
};
use crate::observe::{
    attribute_inbound_mint, corridor_gate, extract_attestation_metadata, observe_circle,
    parse_attestation_fixture_json, reconcile_fee_and_credit, AttestationReceipt,
    CircleObservationContext, CorridorEvidence, InboundAttribution, InboundRegistration,
    ReceiveMessageLog,
};
use crate::prepare::{
    reconcile_fee_components, require_allowance_cleared, require_burn_delta, require_fresh_quote,
    FeeComponents,
};
use orbitra_rail_common::{Metadata, NetworkId, Outcome, RailFact, RouteId};

fn sample_ctx(
    route: RouteId,
    beneficiary: &str,
    burned: &str,
    max_fee: &str,
) -> CircleObservationContext {
    CircleObservationContext {
        org_id: "00000000-0000-4000-8000-000000000001".into(),
        treasury_id: "00000000-0000-4000-8000-000000000010".into(),
        intent_id: "00000000-0000-4000-8000-000000000020".into(),
        route,
        source_tx_id: "tx-src-01".into(),
        source_tx_hash: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        source_height: "9001".into(),
        source_block_hash: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
            .into(),
        source_fee: "1000".into(),
        message_id: "msg-01".into(),
        receipt_id: "rcpt-01".into(),
        incident_id: "inc-01".into(),
        expected_beneficiary: beneficiary.into(),
        expected_burned_amount: burned.into(),
        expected_forwarder: "0xfwd".into(),
        max_fee: max_fee.into(),
        observed_at: "2026-12-17T00:00:00Z".into(),
        burn_balance: None,
        residual_allowance: None,
    }
}

fn complete_iris_attestation() -> AttestationReceipt {
    let fixture = r#"{
      "messages": [{
        "attestation": "0x11223344556677889900aabbccddeeff",
        "message": "0x000000010000001b00000000cafebabe",
        "eventNonce": "0x000000000000000000000000000000000000000000000000000000000000002a",
        "cctpVersion": 2,
        "status": "complete"
      }]
    }"#;
    parse_attestation_fixture_json(fixture).expect("IRIS complete fixture must parse")
}

#[test]
fn t013_reconciles_outbound_27_to_0_with_metadata_and_fee_deduction() {
    let att = complete_iris_attestation();
    let meta = extract_attestation_metadata(&att);
    assert!(matches!(
        meta,
        Metadata::CircleV2 { nonce, attestation_hash }
            if nonce == att.nonce && attestation_hash == att.attestation_hash
    ));

    let ctx = sample_ctx(
        RouteId::CctpStellarSepoliaUsdcV1,
        "0x1212121212121212121212121212121212121212",
        "2500000",
        "12000",
    );
    let recv = ReceiveMessageLog {
        tx_id: "tx-dst-01".into(),
        tx_hash: "0xcccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc".into(),
        source_domain: STELLAR_TESTNET_DOMAIN,
        destination_domain: SEPOLIA_DOMAIN,
        nonce: att.nonce,
        beneficiary: "0x1212121212121212121212121212121212121212".into(),
        burned_amount: "2500000".into(),
        amount_received: "2490000".into(),
        fee_executed: "10000".into(),
        finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
        forwarder: "0xfwd".into(),
        outcome: Outcome::Confirmed,
    };

    let out = observe_circle(&ctx, &att, &recv);
    assert_eq!(out.facts.len(), 3);
    assert!(matches!(
        &out.facts[0],
        RailFact::Source(s) if s.network == NetworkId::StellarTestnet && s.fee_asset == STELLAR_NATIVE_ASSET_ID
    ));
    assert!(matches!(
        &out.facts[1],
        RailFact::Message(m, Metadata::CircleV2 { nonce, attestation_hash })
            if m.outcome == Outcome::Confirmed && *nonce == att.nonce && *attestation_hash == att.attestation_hash
    ));
    assert!(matches!(
        &out.facts[2],
        RailFact::Credit(c) if c.asset == SEPOLIA_USDC_ASSET_ID && c.actual == "2490000" && c.fee == "10000"
    ));
}

#[test]
fn t013_reconciles_inbound_0_to_27_with_6_to_7_decimal_scaling() {
    let att = complete_iris_attestation();
    let treasury = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM";
    let ctx = sample_ctx(
        RouteId::CctpSepoliaStellarUsdcV1,
        treasury,
        "1000000",
        "5000",
    );
    let recv = ReceiveMessageLog {
        tx_id: "tx-dst-02".into(),
        tx_hash: "0xdddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd".into(),
        source_domain: SEPOLIA_DOMAIN,
        destination_domain: STELLAR_TESTNET_DOMAIN,
        nonce: att.nonce,
        beneficiary: treasury.into(),
        burned_amount: "1000000".into(),
        amount_received: "996000".into(),
        fee_executed: "4000".into(),
        finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
        forwarder: "0xfwd".into(),
        outcome: Outcome::Confirmed,
    };

    let out = observe_circle(&ctx, &att, &recv);
    assert_eq!(out.facts.len(), 3);
    assert!(matches!(
        &out.facts[0],
        RailFact::Source(s) if s.network == NetworkId::Eip15511155111 && s.fee_asset == SEPOLIA_NATIVE_ASSET_ID
    ));
    assert!(matches!(
        &out.facts[2],
        RailFact::Credit(c) if c.asset == STELLAR_USDC_ASSET_ID && c.actual == "9960000" && c.fee == "40000"
    ));
}

#[test]
fn t013_rejects_incomplete_attestation_and_fee_overflow_and_disputes_tampering() {
    let pending_fixture = r#"{"status":"pending_confirmations","attestation":"PENDING","message":"0x01","eventNonce":"0x0000000000000000000000000000000000000000000000000000000000000001"}"#;
    assert!(parse_attestation_fixture_json(pending_fixture).is_err());

    assert!(reconcile_fee_and_credit(
        RouteId::CctpStellarSepoliaUsdcV1,
        "1000000",
        "980000",
        "20000",
        "10000",
    )
    .is_err());
    assert!(reconcile_fee_and_credit(
        RouteId::CctpStellarSepoliaUsdcV1,
        "1000000",
        "989999",
        "10000",
        "10000",
    )
    .is_err());

    let att = complete_iris_attestation();
    let ctx = sample_ctx(
        RouteId::CctpStellarSepoliaUsdcV1,
        "0x1212121212121212121212121212121212121212",
        "2500000",
        "12000",
    );

    let mut bad_nonce = att.clone();
    bad_nonce.nonce[31] ^= 0xff;
    let recv_ok = ReceiveMessageLog {
        tx_id: "tx-dst-03".into(),
        tx_hash: "0xeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee".into(),
        source_domain: STELLAR_TESTNET_DOMAIN,
        destination_domain: SEPOLIA_DOMAIN,
        nonce: att.nonce,
        beneficiary: "0x1212121212121212121212121212121212121212".into(),
        burned_amount: "2500000".into(),
        amount_received: "2490000".into(),
        fee_executed: "10000".into(),
        finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
        forwarder: "0xfwd".into(),
        outcome: Outcome::Confirmed,
    };
    let nonce_dispute = observe_circle(&ctx, &bad_nonce, &recv_ok);
    assert!(
        matches!(&nonce_dispute.facts[2], RailFact::Dispute(i) if i.code == "CCTP_NONCE_MISMATCH")
    );

    let mut low_finality = recv_ok.clone();
    low_finality.finality_threshold = 500;
    let finality_dispute = observe_circle(&ctx, &att, &low_finality);
    assert!(
        matches!(&finality_dispute.facts[2], RailFact::Dispute(i) if i.code == "CCTP_FINALITY_TOO_LOW")
    );

    let mut wrong_forwarder = recv_ok.clone();
    wrong_forwarder.forwarder = "0xother".into();
    let forwarder_dispute = observe_circle(&ctx, &att, &wrong_forwarder);
    assert!(
        matches!(&forwarder_dispute.facts[2], RailFact::Dispute(i) if i.code == "CCTP_FORWARDER_MISMATCH")
    );

    let mut failed_recv = recv_ok;
    failed_recv.outcome = Outcome::Failed;
    let failed_dispute = observe_circle(&ctx, &att, &failed_recv);
    assert!(
        matches!(&failed_dispute.facts[2], RailFact::Dispute(i) if i.code == "CCTP_RECEIVE_FAILED")
    );
}

#[test]
fn set09_separates_provider_and_sponsor_fees_against_signed_cap() {
    // 10000 gross, provider 8 + sponsor 2 = 10, cap 50: reconciled once.
    let c = FeeComponents {
        provider: 8,
        sponsor: 2,
    };
    assert_eq!(reconcile_fee_components(10_000, c, 50), Ok(10));
    // At the cap passes; one atom above fails.
    let at = FeeComponents {
        provider: 30,
        sponsor: 20,
    };
    assert_eq!(reconcile_fee_components(10_000, at, 50), Ok(50));
    let over = FeeComponents {
        provider: 30,
        sponsor: 21,
    };
    assert!(reconcile_fee_components(10_000, over, 50).is_err());
    // Overflow and fee >= gross fail closed.
    let big = FeeComponents {
        provider: u64::MAX,
        sponsor: 1,
    };
    assert!(reconcile_fee_components(10_000, big, u64::MAX).is_err());
    assert!(reconcile_fee_components(
        10,
        FeeComponents {
            provider: 5,
            sponsor: 5
        },
        50
    )
    .is_err());
}

#[test]
fn set09_rejects_stale_quote_residual_approval_and_missing_burn() {
    assert!(require_fresh_quote(99, 100).is_ok());
    assert!(require_fresh_quote(100, 100).is_err());
    assert!(require_allowance_cleared(0).is_ok());
    assert!(require_allowance_cleared(1).is_err());
    assert!(require_burn_delta(10_000, 0, 10_000).is_ok());
    assert!(require_burn_delta(10_000, 10_000, 10_000).is_err());
    assert!(require_burn_delta(10_000, 1, 10_000).is_err());
    assert!(require_burn_delta(5, 10, 5).is_err());
}

fn confirmed_recv(
    a: &AttestationReceipt,
    burned: &str,
    received: &str,
    fee: &str,
) -> ReceiveMessageLog {
    ReceiveMessageLog {
        tx_id: "tx-dst-01".into(),
        tx_hash: "0xcc".into(),
        source_domain: STELLAR_TESTNET_DOMAIN,
        destination_domain: SEPOLIA_DOMAIN,
        nonce: a.nonce,
        beneficiary: "dest".into(),
        burned_amount: burned.into(),
        amount_received: received.into(),
        fee_executed: fee.into(),
        finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
        forwarder: "0xfwd".into(),
        outcome: Outcome::Confirmed,
    }
}

fn dispute_code(out: &crate::observe::CircleObservationOutcome) -> Option<String> {
    out.facts.iter().find_map(|f| match f {
        RailFact::Dispute(i) => Some(i.code.clone()),
        _ => None,
    })
}

/// observe_circle must call the guards: removing any call makes one of these fail.
#[test]
fn fix_observe_enforces_fee_components_burn_delta_allowance_and_forwarder() {
    let a = complete_iris_attestation();
    let base = sample_ctx(
        RouteId::CctpStellarSepoliaUsdcV1,
        "dest",
        "10000000",
        "10000000",
    );
    // fee == gross with max_fee == gross: only reconcile_fee_components rejects it.
    let out = observe_circle(&base, &a, &confirmed_recv(&a, "10000000", "0", "10000000"));
    assert_eq!(dispute_code(&out).as_deref(), Some("CCTP_AMOUNT_MISMATCH"));
    assert!(!out.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
    // control: a sane fee still credits.
    let ok = observe_circle(
        &base,
        &a,
        &confirmed_recv(&a, "10000000", "9990000", "10000"),
    );
    assert!(ok.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));

    let good = confirmed_recv(&a, "10000000", "9990000", "10000");
    let mut ctx = base.clone();
    ctx.burn_balance = Some((200_000_000, 100_000_000));
    ctx.residual_allowance = Some(0);
    assert!(dispute_code(&observe_circle(&ctx, &a, &good)).is_none());
    ctx.burn_balance = Some((200_000_000, 100_000_001));
    assert_eq!(
        dispute_code(&observe_circle(&ctx, &a, &good)).as_deref(),
        Some("CCTP_BURN_DELTA_MISMATCH")
    );
    ctx.burn_balance = None;
    ctx.residual_allowance = Some(1);
    assert_eq!(
        dispute_code(&observe_circle(&ctx, &a, &good)).as_deref(),
        Some("CCTP_RESIDUAL_ALLOWANCE")
    );

    let mut empty_fwd = good.clone();
    empty_fwd.forwarder = String::new();
    let mut ctx_empty = base.clone();
    ctx_empty.expected_forwarder = String::new();
    assert_eq!(
        dispute_code(&observe_circle(&ctx_empty, &a, &empty_fwd)).as_deref(),
        Some("CCTP_FORWARDER_MISMATCH")
    );
}

fn inbound_reg(n: u8, receiver: &str) -> InboundRegistration {
    InboundRegistration {
        plan_digest: [0xaa; 32],
        receiver: receiver.into(),
        forwarder: "fwd".into(),
        source_domain: 0,
        nonce: [n; 32],
        min_net: 90,
        max_net: 100,
        used: false,
    }
}

fn inbound_log(n: u8, receiver: &str) -> ReceiveMessageLog {
    ReceiveMessageLog {
        tx_id: "t".into(),
        tx_hash: "0xh".into(),
        source_domain: 0,
        destination_domain: 27,
        nonce: [n; 32],
        beneficiary: receiver.into(),
        burned_amount: "100".into(),
        amount_received: "95".into(),
        fee_executed: "5".into(),
        finality_threshold: 2000,
        forwarder: "fwd".into(),
        outcome: Outcome::Confirmed,
    }
}

#[test]
fn set01_single_match_credits_replay_zero_unsolicited_and_double_quarantine() {
    let regs = [inbound_reg(1, "A"), inbound_reg(2, "B")];
    assert_eq!(
        attribute_inbound_mint(&regs, &inbound_log(2, "B"), [0xaa; 32], 95),
        InboundAttribution::Credit { index: 1, net: 95 }
    );
    let mut used = regs.clone();
    used[1].used = true;
    assert_eq!(
        attribute_inbound_mint(&used, &inbound_log(2, "B"), [0xaa; 32], 95),
        InboundAttribution::Replay
    );
    assert_eq!(
        attribute_inbound_mint(&regs, &inbound_log(9, "B"), [0xaa; 32], 95),
        InboundAttribution::Quarantine("INBOUND_UNSOLICITED")
    );
    let dup = [inbound_reg(1, "A"), inbound_reg(1, "B")];
    assert_eq!(
        attribute_inbound_mint(&dup, &inbound_log(1, "A"), [0xaa; 32], 95),
        InboundAttribution::Quarantine("INBOUND_AMBIGUOUS")
    );
}

#[test]
fn set01_mismatch_amount_and_nonfinal_quarantine() {
    let regs = [inbound_reg(1, "A")];
    assert_eq!(
        attribute_inbound_mint(&regs, &inbound_log(1, "Z"), [0xaa; 32], 95),
        InboundAttribution::Quarantine("INBOUND_MISMATCH")
    );
    assert_eq!(
        attribute_inbound_mint(&regs, &inbound_log(1, "A"), [0xbb; 32], 95),
        InboundAttribution::Quarantine("INBOUND_MISMATCH")
    );
    assert_eq!(
        attribute_inbound_mint(&regs, &inbound_log(1, "A"), [0xaa; 32], 94),
        InboundAttribution::Quarantine("INBOUND_AMOUNT")
    );
    let mut l = inbound_log(1, "A");
    l.outcome = Outcome::Pending;
    assert_eq!(
        attribute_inbound_mint(&regs, &l, [0xaa; 32], 95),
        InboundAttribution::Quarantine("INBOUND_NOT_FINAL")
    );
}

#[test]
fn set17_gate_fails_on_any_missing_or_false_result() {
    assert_eq!(
        corridor_gate(&CorridorEvidence::default()),
        Err("CORRIDOR_OFFICIAL_SUPPORT")
    );
    let all = CorridorEvidence {
        official_support: Some(true),
        deployment_verified: Some(true),
        asset_verified: Some(true),
        fees_reconciled: Some(true),
        fresh_mint_receipt: Some(true),
        delay_drill: Some(true),
        beneficiary_recovery_drill: Some(true),
    };
    assert_eq!(corridor_gate(&all), Ok(()));
    let mut m = all.clone();
    m.delay_drill = None;
    assert_eq!(corridor_gate(&m), Err("CORRIDOR_DELAY_DRILL"));
    m = all.clone();
    m.beneficiary_recovery_drill = Some(false);
    assert_eq!(corridor_gate(&m), Err("CORRIDOR_RECOVERY_DRILL"));
}
