use crate::observe::{
    observe_oft, parse_lz_scan_fixture_json, verify_oft_guid_binding, LzDeliveryStatus,
    LzDestinationReceiveEvent, LzObservationContext, LzSourceSendEvent,
};
use crate::packet::{
    ORBLZ_DESTINATION_ASSET_ID, SEPOLIA_EID, STELLAR_NATIVE_ASSET_ID, STELLAR_TESTNET_EID,
};
use orbitra_rail_common::{Metadata, NetworkId, Outcome, RailFact, RouteId};

const GUID: &str = "0x3333333333333333333333333333333333333333333333333333333333333333";
const PAYLOAD_HASH: &str = "0x4444444444444444444444444444444444444444444444444444444444444444";
const RECIPIENT: &str = "0x1212121212121212121212121212121212121212";

fn sample_ctx() -> LzObservationContext {
    LzObservationContext {
        org_id: "00000000-0000-4000-8000-000000000001".into(),
        treasury_id: "00000000-0000-4000-8000-000000000010".into(),
        intent_id: "00000000-0000-4000-8000-000000000020".into(),
        observed_at: "2026-12-17T00:05:00Z".into(),
    }
}

fn sample_send() -> LzSourceSendEvent {
    LzSourceSendEvent {
        guid: GUID.into(),
        src_eid: STELLAR_TESTNET_EID,
        dst_eid: SEPOLIA_EID,
        tx_hash: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        height: "12345".into(),
        block_hash: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
        payload_hash: PAYLOAD_HASH.into(),
        recipient: RECIPIENT.into(),
        amount_sd: 250_000,
        fee: "1822937".into(),
        observed_at: "2026-12-17T00:04:00Z".into(),
    }
}

fn sample_recv() -> LzDestinationReceiveEvent {
    LzDestinationReceiveEvent {
        guid: GUID.into(),
        src_eid: STELLAR_TESTNET_EID,
        dst_eid: SEPOLIA_EID,
        network: NetworkId::Eip15511155111,
        tx_hash: "0xcccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc".into(),
        payload_hash: PAYLOAD_HASH.into(),
        recipient: RECIPIENT.into(),
        amount_received_ld: "250000".into(),
        fee: "0".into(),
        observed_at: "2026-12-17T00:04:50Z".into(),
    }
}

#[test]
fn t016_parses_lz_scan_statuses_and_withholds_credit_while_inflight_or_confirming() {
    for raw_status in ["INFLIGHT", "CONFIRMING"] {
        let json = format!(
            r#"{{"data":[{{"guid":"{GUID}","pathway":{{"srcEid":40600,"dstEid":40161}},"status":{{"name":"{raw_status}"}},"payloadHash":"{PAYLOAD_HASH}","source":{{"tx":{{"txHash":"0xaaa"}}}}}}]}}"#
        );
        let scan = parse_lz_scan_fixture_json(&json).expect("scan fixture must parse");
        let obs = observe_oft(&sample_ctx(), &sample_send(), &scan, None).expect("observe ok");
        assert!(!obs.disputed);
        assert_eq!(obs.facts.len(), 2);
        assert!(matches!(
            &obs.facts[0],
            RailFact::Source(s) if s.network == NetworkId::StellarTestnet && s.fee_asset == STELLAR_NATIVE_ASSET_ID
        ));
        assert!(matches!(
            &obs.facts[1],
            RailFact::Message(m, Metadata::OftV2 { src_eid: 40600, dst_eid: 40161, .. })
                if m.route == RouteId::OftStellarSepoliaOrblzV1 && m.outcome == Outcome::Pending
        ));
    }
}

#[test]
fn t016_delivered_emits_credit_with_oft_v2_metadata() {
    let json = format!(
        r#"{{"guid":"{GUID}","srcEid":40600,"dstEid":40161,"status":"DELIVERED","payloadHash":"{PAYLOAD_HASH}"}}"#
    );
    let scan = parse_lz_scan_fixture_json(&json).expect("delivered fixture");
    assert_eq!(scan.status, LzDeliveryStatus::Delivered);
    let recv = sample_recv();
    assert!(verify_oft_guid_binding(&sample_send(), &scan, Some(&recv)).is_ok());

    let obs = observe_oft(&sample_ctx(), &sample_send(), &scan, Some(&recv)).expect("observe ok");
    assert!(!obs.disputed);
    assert_eq!(obs.facts.len(), 3);
    assert!(matches!(
        &obs.facts[2],
        RailFact::Credit(c) if c.asset == ORBLZ_DESTINATION_ASSET_ID && c.actual == "250000" && c.beneficiary == RECIPIENT
    ));
}

#[test]
fn t016_rejects_delivered_without_receipt_and_disputes_tampered_payload_or_status() {
    let json = format!(
        r#"{{"guid":"{GUID}","srcEid":40600,"dstEid":40161,"status":"DELIVERED","payloadHash":"{PAYLOAD_HASH}"}}"#
    );
    let scan = parse_lz_scan_fixture_json(&json).expect("delivered fixture");
    let no_recv = observe_oft(&sample_ctx(), &sample_send(), &scan, None).expect("observe");
    assert!(no_recv.disputed);
    assert_eq!(no_recv.dispute_code, Some("LZ_MISSING_DESTINATION_RECEIPT"));

    let mut bad_payload = sample_recv();
    bad_payload.payload_hash =
        "0x5555555555555555555555555555555555555555555555555555555555555555".into();
    let payload_dispute =
        observe_oft(&sample_ctx(), &sample_send(), &scan, Some(&bad_payload)).expect("observe");
    assert_eq!(
        payload_dispute.dispute_code,
        Some("LZ_PAYLOAD_HASH_MISMATCH")
    );
    assert!(matches!(&payload_dispute.facts[2], RailFact::Dispute(i) if !i.closed));

    let failed_json =
        format!(r#"{{"guid":"{GUID}","srcEid":40600,"dstEid":40161,"status":"BLOCKED"}}"#);
    let failed_scan = parse_lz_scan_fixture_json(&failed_json).expect("blocked fixture");
    let blocked_dispute =
        observe_oft(&sample_ctx(), &sample_send(), &failed_scan, None).expect("observe");
    assert_eq!(blocked_dispute.dispute_code, Some("LZ_DELIVERY_BLOCKED"));
}
