use crate::command::{
    encode_its_hub_transfer_payload, hex_encode_prefixed, AXELAR_SEPOLIA_CHAIN,
    AXELAR_STELLAR_CHAIN, ORBAX_RUNTIME_ASSET_ID, STELLAR_NATIVE_ASSET_ID,
};
use crate::observe::{
    compute_command_id, observe_its, parse_axelar_gmp_fixture_json, AxelarGmpStatus,
    ItsDestinationReceivedEvent, ItsObservationContext, ItsSourceEvent,
};
use orbitra_rail_common::{Metadata, NetworkId, Outcome, RailFact, RouteId};

const TOKEN_BYTES: [u8; 32] = [0x88; 32];
const TOKEN_ID: &str = "0x8888888888888888888888888888888888888888888888888888888888888888";
const PAYLOAD_HASH: &str = "0x6666666666666666666666666666666666666666666666666666666666666666";
const RECIPIENT: &str = "0x1212121212121212121212121212121212121212";
const MSG_ID: &str = "stx-991-0";

fn command_id_hex() -> String {
    hex_encode_prefixed(&compute_command_id(AXELAR_STELLAR_CHAIN, MSG_ID))
}

fn sample_ctx() -> ItsObservationContext {
    ItsObservationContext {
        org_id: "00000000-0000-4000-8000-000000000001".into(),
        treasury_id: "00000000-0000-4000-8000-000000000010".into(),
        intent_id: "00000000-0000-4000-8000-000000000020".into(),
        observed_at: "2026-12-17T00:15:00Z".into(),
    }
}

fn sample_source() -> ItsSourceEvent {
    let hub = encode_its_hub_transfer_payload(
        &TOKEN_BYTES,
        b"GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
        &[0x12; 20],
        450_000,
        &[],
    )
    .expect("valid hub payload");

    ItsSourceEvent {
        source_chain: AXELAR_STELLAR_CHAIN.into(),
        destination_chain: AXELAR_SEPOLIA_CHAIN.into(),
        message_id: MSG_ID.into(),
        command_id: command_id_hex(),
        token_id: TOKEN_ID.into(),
        tx_hash: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        height: "7001".into(),
        block_hash: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
        payload_hash: PAYLOAD_HASH.into(),
        recipient: RECIPIENT.into(),
        amount: "450000".into(),
        fee: "817022".into(),
        observed_at: "2026-12-17T00:14:00Z".into(),
        hub_payload: Some(hub),
    }
}

fn sample_recv() -> ItsDestinationReceivedEvent {
    ItsDestinationReceivedEvent {
        command_id: command_id_hex(),
        token_id: TOKEN_ID.into(),
        network: NetworkId::Eip15511155111,
        tx_hash: "0xcccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc".into(),
        payload_hash: PAYLOAD_HASH.into(),
        recipient: RECIPIENT.into(),
        amount_received: "450000".into(),
        fee: "0".into(),
        observed_at: "2026-12-17T00:14:50Z".into(),
    }
}

#[test]
fn t019_distinguishes_approved_from_executed_and_verifies_its_v1_credit() {
    let approved_json = format!(
        r#"{{"sourceChain":"{AXELAR_STELLAR_CHAIN}","destinationChain":"{AXELAR_SEPOLIA_CHAIN}","messageId":"{MSG_ID}","commandId":"{}","payloadHash":"{PAYLOAD_HASH}","status":"approved"}}"#,
        command_id_hex()
    );
    let approved_gmp = parse_axelar_gmp_fixture_json(&approved_json).expect("approved fixture");
    assert_eq!(approved_gmp.status, AxelarGmpStatus::Approved);

    let pending = observe_its(&sample_ctx(), &sample_source(), &approved_gmp, None)
        .expect("observe approved");
    assert!(!pending.disputed);
    assert_eq!(pending.facts.len(), 2);
    assert!(matches!(
        &pending.facts[0],
        RailFact::Source(s) if s.network == NetworkId::StellarTestnet && s.fee_asset == STELLAR_NATIVE_ASSET_ID
    ));
    assert!(matches!(
        &pending.facts[1],
        RailFact::Message(m, Metadata::ItsV1 { command_id, token_id })
            if m.route == RouteId::ItsStellarSepoliaOrbaxV1
                && m.outcome == Outcome::Pending
                && *command_id == compute_command_id(AXELAR_STELLAR_CHAIN, MSG_ID)
                && *token_id == TOKEN_BYTES
    ));

    let executed_json = format!(
        r#"{{"sourceChain":"{AXELAR_STELLAR_CHAIN}","destinationChain":"{AXELAR_SEPOLIA_CHAIN}","messageId":"{MSG_ID}","commandId":"{}","payloadHash":"{PAYLOAD_HASH}","status":"express_executed"}}"#,
        command_id_hex()
    );
    let executed_gmp = parse_axelar_gmp_fixture_json(&executed_json).expect("executed fixture");
    let settled = observe_its(
        &sample_ctx(),
        &sample_source(),
        &executed_gmp,
        Some(&sample_recv()),
    )
    .expect("observe executed");
    assert!(!settled.disputed);
    assert_eq!(settled.facts.len(), 3);
    assert!(matches!(
        &settled.facts[2],
        RailFact::Credit(c) if c.asset == ORBAX_RUNTIME_ASSET_ID && c.actual == "450000" && c.beneficiary == RECIPIENT
    ));
}

#[test]
fn t019_disputes_mismatched_recipient_command_id_and_gmp_errors() {
    let executed_json = format!(
        r#"{{"sourceChain":"{AXELAR_STELLAR_CHAIN}","destinationChain":"{AXELAR_SEPOLIA_CHAIN}","messageId":"{MSG_ID}","commandId":"{}","payloadHash":"{PAYLOAD_HASH}","status":"executed"}}"#,
        command_id_hex()
    );
    let executed_gmp = parse_axelar_gmp_fixture_json(&executed_json).expect("executed fixture");

    let mut wrong_recipient = sample_recv();
    wrong_recipient.recipient = "0x000000000000000000000000000000000000dead".into();
    let rec_dispute = observe_its(
        &sample_ctx(),
        &sample_source(),
        &executed_gmp,
        Some(&wrong_recipient),
    )
    .expect("observe");
    assert_eq!(rec_dispute.dispute_code, Some("AXELAR_RECIPIENT_MISMATCH"));
    assert!(matches!(&rec_dispute.facts[2], RailFact::Dispute(i) if !i.closed));

    let mut wrong_cmd = sample_source();
    wrong_cmd.command_id = PAYLOAD_HASH.into();
    let cmd_dispute = observe_its(
        &sample_ctx(),
        &wrong_cmd,
        &executed_gmp,
        Some(&sample_recv()),
    )
    .expect("observe");
    assert_eq!(cmd_dispute.dispute_code, Some("AXELAR_COMMAND_ID_MISMATCH"));

    let err_json = format!(
        r#"{{"sourceChain":"{AXELAR_STELLAR_CHAIN}","destinationChain":"{AXELAR_SEPOLIA_CHAIN}","messageId":"{MSG_ID}","status":"error"}}"#
    );
    let err_gmp = parse_axelar_gmp_fixture_json(&err_json).expect("error fixture");
    let err_dispute =
        observe_its(&sample_ctx(), &sample_source(), &err_gmp, None).expect("observe");
    assert_eq!(err_dispute.dispute_code, Some("AXELAR_GMP_ERROR"));
}
