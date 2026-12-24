use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

use crate::packet::{
    bytes32_to_evm_address, compute_guid, compute_native_fee_cap, decode_stellar_strkey,
    decode_type3_lz_receive_options, default_orbitra_lz_receive_options, encode_stellar_strkey,
    encode_type3_lz_receive_options, evm_address_to_bytes32, hex_encode_prefixed, keccak256,
    ld_to_sd, parse_evm_address, parse_guid, sd_to_ld, sha256, validate_and_build_packet,
    validate_messaging_fee, validate_orbitra_lz_receive_options, validate_route_amount,
    validate_send_param, verify_packet_peers, DvnConfig, LayerZeroError, OftMessagingFee,
    OftRouteConfig, OftSendParam, StellarAddressKind, DEFAULT_LZRECEIVE_GAS,
    DEFAULT_LZRECEIVE_VALUE, DEFAULT_STELLAR_QUOTE_STROOPS, ORBITRA_LZRECEIVE_OPTIONS_LEN,
    ORBLZ_DESTINATION_ASSET_ID, ORBLZ_SOURCE_ASSET_ID, ROUTE_OFT_OUTBOUND, SEPOLIA_EID,
    SEPOLIA_ENDPOINT, SEPOLIA_EXECUTOR, SEPOLIA_LZ_LABS_DVN, SEPOLIA_RECEIVE_LIBRARY,
    SEPOLIA_SEND_LIBRARY, STELLAR_ENDPOINT, STELLAR_EXECUTOR, STELLAR_LZ_LABS_DVN,
    STELLAR_NATIVE_ASSET_ID, STELLAR_SEND_LIBRARY, STELLAR_TESTNET_EID, STELLAR_TESTNET_PASSPHRASE,
};
use crate::{OftQuoteFixtureParams, OftRail};
use orbitra_rail_common::{
    Action, BoundIntent, ChainTransaction, DomainError, EvidenceLevel, NetworkId, Outcome,
    QuoteRequest, RailV1, RouteId,
};

fn block_on_ready<F: Future>(fut: F) -> F::Output {
    fn clone(_: *const ()) -> RawWaker {
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    fn noop(_: *const ()) {}
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let pinned = pin!(fut);
    match pinned.poll(&mut cx) {
        Poll::Ready(val) => val,
        Poll::Pending => panic!("local rail future unexpectedly returned Pending"),
    }
}

fn sample_stellar_peer() -> String {
    encode_stellar_strkey(StellarAddressKind::Contract, &[0x55u8; 32])
}

fn sample_sepolia_peer() -> &'static str {
    "0x4444444444444444444444444444444444444444"
}

fn sample_beneficiary_str() -> &'static str {
    "0x1212121212121212121212121212121212121212"
}

fn sample_beneficiary_b32() -> [u8; 32] {
    evm_address_to_bytes32(&parse_evm_address(sample_beneficiary_str()).unwrap())
}

fn sample_route_config() -> OftRouteConfig {
    OftRouteConfig::default_frozen_for_peers(&sample_stellar_peer(), sample_sepolia_peer())
}

fn sample_send_param(amount_ld: i128) -> OftSendParam {
    OftSendParam {
        dst_eid: SEPOLIA_EID,
        to: sample_beneficiary_b32(),
        amount_ld,
        min_amount_ld: amount_ld,
        extra_options: default_orbitra_lz_receive_options(),
        compose_msg: Vec::new(),
        oft_cmd: Vec::new(),
    }
}

fn sample_bound_intent(gross: i128, minimum: i128) -> BoundIntent {
    BoundIntent {
        epoch: [0x01u8; 32],
        org: [0x02u8; 16],
        treasury: encode_stellar_strkey(StellarAddressKind::Contract, &[0x42u8; 32]),
        network_hash: sha256(STELLAR_TESTNET_PASSPHRASE.as_bytes()),
        version: 1,
        policy_hash: [0x03u8; 32],
        proposer: encode_stellar_strkey(StellarAddressKind::Account, &[0x11u8; 32]),
        grant_id: [0u8; 32],
        route: ROUTE_OFT_OUTBOUND,
        chain_id: 11_155_111,
        source_asset: ORBLZ_SOURCE_ASSET_ID.to_string(),
        destination_asset: ORBLZ_DESTINATION_ASSET_ID.to_string(),
        gross,
        beneficiary: [0x12u8; 20],
        action: 0,
        handler: [0u8; 20],
        minimum,
        fee_cap: 0,
        native_cap: 2_187_525,
        quote_hash: [0x04u8; 32],
        nonce: [0x05u8; 32],
        deadline: 1_800_000_000,
    }
}

#[test]
fn t_014_oft_decimals_scaling_dust_and_shared_u64_max() {
    assert_eq!(ld_to_sd(10_000_000), Ok(1_000_000));
    assert_eq!(sd_to_ld(1_000_000), Ok(10_000_000));
    assert_eq!(ld_to_sd(10), Ok(1));
    assert_eq!(sd_to_ld(1), Ok(10));

    let max_ld = i128::from(u64::MAX) * 10;
    assert_eq!(ld_to_sd(max_ld), Ok(u64::MAX));
    assert_eq!(sd_to_ld(u64::MAX), Ok(max_ld));

    assert_eq!(ld_to_sd(0), Err(LayerZeroError::NonPositiveAmount));
    assert_eq!(ld_to_sd(-10), Err(LayerZeroError::NonPositiveAmount));
    assert_eq!(sd_to_ld(0), Err(LayerZeroError::NonPositiveAmount));

    assert_eq!(
        ld_to_sd(10_000_001),
        Err(LayerZeroError::SeventhDigitDust(10_000_001))
    );
    assert_eq!(ld_to_sd(1), Err(LayerZeroError::SeventhDigitDust(1)));
    assert_eq!(
        ld_to_sd(1_234_567),
        Err(LayerZeroError::SeventhDigitDust(1_234_567))
    );

    let overflow_shared = i128::from(u64::MAX) + 1;
    assert_eq!(
        ld_to_sd(overflow_shared * 10),
        Err(LayerZeroError::SharedAmountOverflow(overflow_shared))
    );

    assert_eq!(validate_route_amount(10_000_000), Ok(1_000_000));
    assert_eq!(
        validate_route_amount(10_000_010),
        Err(LayerZeroError::AmountOutOfRange {
            amount: 10_000_010,
            min: 10,
            max: 10_000_000
        })
    );
}

#[test]
fn t_014_rejects_unknown_peer_dead_or_empty_dvn_and_frozen_mismatch() {
    let valid_cfg = sample_route_config();
    let wiring = valid_cfg.validate().expect("frozen config should validate");
    assert_eq!(wiring.src_eid, STELLAR_TESTNET_EID);
    assert_eq!(wiring.dst_eid, SEPOLIA_EID);
    assert_eq!(
        &wiring.sepolia_peer_b32[0..12],
        &[0u8; 12],
        "EVM peer must be 32-byte left-padded"
    );
    assert_eq!(
        &wiring.sepolia_peer_b32[12..32],
        &wiring.sepolia_peer_20[..]
    );

    let param = sample_send_param(10_000_000);
    let fee = OftMessagingFee {
        native_fee: DEFAULT_STELLAR_QUOTE_STROOPS,
        zro_fee: 0,
    };

    // Unknown/zero/protocol Stellar & Sepolia peers must disable route and produce no packet.
    let mut zero_stellar_peer = valid_cfg.clone();
    zero_stellar_peer.stellar_peer =
        "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_string();
    assert!(matches!(
        zero_stellar_peer.validate(),
        Err(LayerZeroError::UnknownPeer(_))
    ));
    assert!(!OftRail::evaluate_route_capability(&zero_stellar_peer).available);
    assert!(validate_and_build_packet(
        &zero_stellar_peer,
        &param,
        &fee,
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        1,
        true
    )
    .is_err());

    let mut protocol_peer = valid_cfg.clone();
    protocol_peer.stellar_peer = STELLAR_ENDPOINT.to_string();
    assert!(matches!(
        protocol_peer.validate(),
        Err(LayerZeroError::UnknownPeer(_))
    ));

    let mut zero_sepolia_peer = valid_cfg.clone();
    zero_sepolia_peer.sepolia_peer = "0x0000000000000000000000000000000000000000".to_string();
    assert!(matches!(
        zero_sepolia_peer.validate(),
        Err(LayerZeroError::UnknownPeer(_))
    ));
    assert!(validate_and_build_packet(
        &zero_sepolia_peer,
        &param,
        &fee,
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        1,
        true
    )
    .is_err());

    // Dead or empty DVN configurations must fail closed.
    let mut empty_stellar_dvn = valid_cfg.clone();
    empty_stellar_dvn.dvn.stellar_required_dvns.clear();
    assert!(matches!(
        empty_stellar_dvn.validate(),
        Err(LayerZeroError::DeadOrEmptyDvn(_))
    ));
    assert!(!OftRail::evaluate_route_capability(&empty_stellar_dvn).available);
    assert!(validate_and_build_packet(
        &empty_stellar_dvn,
        &param,
        &fee,
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        1,
        true
    )
    .is_err());

    let mut dead_sepolia_dvn = valid_cfg.clone();
    dead_sepolia_dvn.dvn.sepolia_required_dvns =
        vec!["0x000000000000000000000000000000000000dead".to_string()];
    assert!(matches!(
        dead_sepolia_dvn.validate(),
        Err(LayerZeroError::DeadOrEmptyDvn(_))
    ));
    assert!(validate_and_build_packet(
        &dead_sepolia_dvn,
        &param,
        &fee,
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        1,
        true
    )
    .is_err());

    let mut zero_dvn_confirmations = valid_cfg.clone();
    zero_dvn_confirmations.dvn = DvnConfig {
        stellar_send_confirmations: 0,
        ..DvnConfig::default()
    };
    assert_eq!(
        zero_dvn_confirmations.validate(),
        Err(LayerZeroError::DvnConfirmationZero("stellar"))
    );

    // Swapped or invalid EIDs must be rejected.
    let mut swapped_eid = valid_cfg.clone();
    swapped_eid.src_eid = SEPOLIA_EID;
    swapped_eid.dst_eid = STELLAR_TESTNET_EID;
    assert_eq!(
        swapped_eid.validate(),
        Err(LayerZeroError::EidSwap {
            src_eid: SEPOLIA_EID,
            dst_eid: STELLAR_TESTNET_EID
        })
    );

    // Tampered frozen addresses must fail closed.
    let mut bad_endpoint = valid_cfg.clone();
    bad_endpoint.sepolia_endpoint = SEPOLIA_EXECUTOR.to_string();
    assert!(matches!(
        bad_endpoint.validate(),
        Err(LayerZeroError::FrozenAddressMismatch {
            field: "sepolia_endpoint",
            ..
        })
    ));

    let mut bad_lib = valid_cfg;
    bad_lib.stellar_send_library = STELLAR_EXECUTOR.to_string();
    assert!(matches!(
        bad_lib.validate(),
        Err(LayerZeroError::FrozenAddressMismatch {
            field: "stellar_send_library",
            ..
        })
    ));
}

#[test]
fn t_014_native_fee_options_and_zro_rejection() {
    let opts = default_orbitra_lz_receive_options();
    assert_eq!(opts.len(), ORBITRA_LZRECEIVE_OPTIONS_LEN);
    assert_eq!(
        hex_encode_prefixed(&opts),
        "0x000301001101000000000000000000000000000c3500"
    );
    let parsed_opts = validate_orbitra_lz_receive_options(&opts).unwrap();
    assert_eq!(parsed_opts.gas, DEFAULT_LZRECEIVE_GAS);
    assert_eq!(parsed_opts.value, DEFAULT_LZRECEIVE_VALUE);

    let wrong_gas = encode_type3_lz_receive_options(100_000, 0).unwrap();
    assert!(validate_orbitra_lz_receive_options(&wrong_gas).is_err());

    let nonzero_val = encode_type3_lz_receive_options(200_000, 1).unwrap();
    assert!(validate_orbitra_lz_receive_options(&nonzero_val).is_err());

    let mut trailing = opts.clone();
    trailing.push(0xaa);
    assert!(validate_orbitra_lz_receive_options(&trailing).is_err());

    let decoded_nonzero = decode_type3_lz_receive_options(&nonzero_val).unwrap();
    assert_eq!(decoded_nonzero.gas, 200_000);
    assert_eq!(decoded_nonzero.value, 1);

    // Native fee 120% ceiling calculation (ceil(1_822_937 * 120 / 100) = 2_187_525).
    assert_eq!(
        compute_native_fee_cap(DEFAULT_STELLAR_QUOTE_STROOPS, 5_000_000),
        Ok(2_187_525)
    );
    assert_eq!(
        compute_native_fee_cap(DEFAULT_STELLAR_QUOTE_STROOPS, 2_000_000),
        Ok(2_000_000)
    );
    assert!(compute_native_fee_cap(DEFAULT_STELLAR_QUOTE_STROOPS, 1_000_000).is_err());

    let cfg = sample_route_config();
    let param = sample_send_param(10_000_000);

    // zro_fee > 0 must be rejected with no packet.
    let zro_fee = OftMessagingFee {
        native_fee: DEFAULT_STELLAR_QUOTE_STROOPS,
        zro_fee: 1,
    };
    assert_eq!(
        validate_messaging_fee(&zro_fee, DEFAULT_STELLAR_QUOTE_STROOPS, 2_187_525),
        Err(LayerZeroError::NonZeroZroFee(1))
    );
    assert!(validate_and_build_packet(
        &cfg,
        &param,
        &zro_fee,
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        1,
        true
    )
    .is_err());

    // native_fee > native_cap or native_fee < quoted or native_fee == 0 must be rejected.
    let over_cap = OftMessagingFee {
        native_fee: 2_187_526,
        zro_fee: 0,
    };
    assert_eq!(
        validate_messaging_fee(&over_cap, DEFAULT_STELLAR_QUOTE_STROOPS, 2_187_525),
        Err(LayerZeroError::NativeFeeExceedsCap {
            native_fee: 2_187_526,
            native_cap: 2_187_525
        })
    );
    assert!(validate_and_build_packet(
        &cfg,
        &param,
        &over_cap,
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        1,
        true
    )
    .is_err());

    let below_quoted = OftMessagingFee {
        native_fee: DEFAULT_STELLAR_QUOTE_STROOPS - 1,
        zro_fee: 0,
    };
    assert!(validate_and_build_packet(
        &cfg,
        &param,
        &below_quoted,
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        1,
        true
    )
    .is_err());

    let zero_native = OftMessagingFee {
        native_fee: 0,
        zro_fee: 0,
    };
    assert!(validate_and_build_packet(
        &cfg,
        &param,
        &zero_native,
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        1,
        true
    )
    .is_err());

    // Dust, > u64::MAX shared, non-empty compose/oft_cmd, min_amount_ld != amount_ld -> no packet.
    let mut dust_param = sample_send_param(10_000_005);
    assert_eq!(
        validate_send_param(&dust_param, false),
        Err(LayerZeroError::SeventhDigitDust(10_000_005))
    );
    dust_param.min_amount_ld = 10_000_005;
    assert!(validate_and_build_packet(
        &cfg,
        &dust_param,
        &OftMessagingFee {
            native_fee: DEFAULT_STELLAR_QUOTE_STROOPS,
            zro_fee: 0,
        },
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        1,
        false
    )
    .is_err());

    let too_large_ld = (i128::from(u64::MAX) + 1) * 10;
    let large_param = sample_send_param(too_large_ld);
    assert_eq!(
        validate_send_param(&large_param, false),
        Err(LayerZeroError::SharedAmountOverflow(
            i128::from(u64::MAX) + 1
        ))
    );

    let mut bad_min = param.clone();
    bad_min.min_amount_ld = 9_999_990;
    assert!(validate_send_param(&bad_min, true).is_err());

    let mut non_empty_compose = param.clone();
    non_empty_compose.compose_msg = vec![0x01];
    assert_eq!(
        validate_send_param(&non_empty_compose, true),
        Err(LayerZeroError::NonEmptyComposeMsg(1))
    );

    let mut non_empty_cmd = param;
    non_empty_cmd.oft_cmd = vec![0x02];
    assert_eq!(
        validate_send_param(&non_empty_cmd, true),
        Err(LayerZeroError::NonEmptyOftCmd(1))
    );
}

#[test]
fn t_014_packet_encode_and_parse_guid_roundtrip_and_tamper_checks() {
    let cfg = sample_route_config();
    let wiring = cfg.validate().unwrap();
    let param = sample_send_param(10_000_000);
    let fee = OftMessagingFee {
        native_fee: DEFAULT_STELLAR_QUOTE_STROOPS,
        zro_fee: 0,
    };

    let packet = validate_and_build_packet(
        &cfg,
        &param,
        &fee,
        DEFAULT_STELLAR_QUOTE_STROOPS,
        2_187_525,
        7,
        true,
    )
    .expect("valid LayerZero OFT V2 packet should build");
    assert_eq!(packet.len(), 153);

    let proof = parse_guid(&packet).expect("canonical LayerZero OFT packet should parse");
    assert_eq!(proof.version, 1);
    assert_eq!(proof.nonce, 7);
    assert_eq!(proof.src_eid, STELLAR_TESTNET_EID);
    assert_eq!(proof.dst_eid, SEPOLIA_EID);
    assert_eq!(proof.sender, wiring.stellar_peer_raw);
    assert_eq!(proof.receiver, wiring.sepolia_peer_b32);
    assert_eq!(
        proof.guid,
        compute_guid(
            7,
            STELLAR_TESTNET_EID,
            &wiring.stellar_peer_raw,
            SEPOLIA_EID,
            &wiring.sepolia_peer_b32
        )
    );
    assert_eq!(proof.amount_sd, 1_000_000);
    assert_eq!(proof.amount_ld, 10_000_000);
    assert_eq!(proof.beneficiary, [0x12u8; 20]);
    assert_eq!(verify_packet_peers(&proof, &wiring), Ok(()));

    // Wrong peer check fails.
    let other_cfg = OftRouteConfig::default_frozen_for_peers(
        &encode_stellar_strkey(StellarAddressKind::Contract, &[0x66u8; 32]),
        sample_sepolia_peer(),
    );
    let other_wiring = other_cfg.validate().unwrap();
    assert!(matches!(
        verify_packet_peers(&proof, &other_wiring),
        Err(LayerZeroError::WrongPeer {
            side: "stellar",
            ..
        })
    ));

    // Packet tampering cases must all reject cleanly.
    assert!(matches!(
        parse_guid(&packet[..152]),
        Err(LayerZeroError::PacketTooShort { .. })
    ));
    let mut with_compose = packet.clone();
    with_compose.push(0x01);
    assert_eq!(
        parse_guid(&with_compose),
        Err(LayerZeroError::NonEmptyComposeMsg(1))
    );

    let mut bad_ver = packet.clone();
    bad_ver[0] = 2;
    assert_eq!(
        parse_guid(&bad_ver),
        Err(LayerZeroError::UnsupportedPacketVersion(2))
    );

    let mut swapped_eids = packet.clone();
    swapped_eids[9..13].copy_from_slice(&SEPOLIA_EID.to_be_bytes());
    swapped_eids[45..49].copy_from_slice(&STELLAR_TESTNET_EID.to_be_bytes());
    assert_eq!(
        parse_guid(&swapped_eids),
        Err(LayerZeroError::EidSwap {
            src_eid: SEPOLIA_EID,
            dst_eid: STELLAR_TESTNET_EID
        })
    );

    let mut bad_guid = packet.clone();
    bad_guid[81] ^= 0x01;
    assert!(matches!(
        parse_guid(&bad_guid),
        Err(LayerZeroError::InvalidGuid { .. })
    ));

    let mut bad_receiver_pad = packet;
    bad_receiver_pad[49] = 0x01;
    assert!(matches!(
        parse_guid(&bad_receiver_pad),
        Err(LayerZeroError::InvalidAddress(_))
    ));
}

#[test]
fn t_014_oft_rail_local_capabilities_quote_and_unavailable_stubs() {
    let rail = OftRail;
    let caps = block_on_ready(rail.capabilities()).expect("capabilities should return");
    assert_eq!(caps.len(), 1);
    let cap = &caps[0];
    assert_eq!(cap.route, RouteId::OftStellarSepoliaOrblzV1);
    assert_eq!(cap.source, NetworkId::StellarTestnet);
    assert_eq!(cap.destination, NetworkId::Eip15511155111);
    assert_eq!(cap.asset, ORBLZ_SOURCE_ASSET_ID);
    assert_eq!(cap.destination_asset, ORBLZ_DESTINATION_ASSET_ID);
    assert_eq!(cap.actions, vec![Action::Transfer]);
    assert_eq!(cap.evidence, EvidenceLevel::Unverified);
    assert!(!cap.available);

    let req = QuoteRequest {
        treasury_id: "00000000-0000-4000-8000-000000000001".to_string(),
        account_id: "00000000-0000-4000-8000-000000000002".to_string(),
        route: RouteId::OftStellarSepoliaOrblzV1,
        asset: ORBLZ_SOURCE_ASSET_ID.to_string(),
        gross: "10000000".to_string(),
        beneficiary: sample_beneficiary_str().to_string(),
        action: Action::Transfer,
    };
    let intent = sample_bound_intent(10_000_000, 1_000_000);
    let tx = ChainTransaction {
        id: "00000000-0000-4000-8000-000000000003".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        network: NetworkId::StellarTestnet,
        tx_hash: "0x1111111111111111111111111111111111111111111111111111111111111111".to_string(),
        height: "6267502".to_string(),
        block_hash: "0x2222222222222222222222222222222222222222222222222222222222222222"
            .to_string(),
        result: Outcome::Confirmed,
        fee_asset: STELLAR_NATIVE_ASSET_ID.to_string(),
        fee: "10000".to_string(),
        observed_at: "2026-12-16T00:00:00Z".to_string(),
    };

    assert_eq!(
        block_on_ready(rail.quote(req.clone())),
        Err(DomainError::Unavailable)
    );
    assert_eq!(
        block_on_ready(rail.prepare(intent.clone())),
        Err(DomainError::Unavailable)
    );
    assert!(matches!(
        block_on_ready(rail.observe(tx)),
        Err(DomainError::Unavailable)
    ));

    let quote = OftRail::build_quote_fixture(
        &req,
        &OftQuoteFixtureParams {
            quote_id: "00000000-0000-4000-8000-000000000010".to_string(),
            org_id: "00000000-0000-4000-8000-000000000001".to_string(),
            quoted_native_fee: DEFAULT_STELLAR_QUOTE_STROOPS,
            policy_native_cap: 5_000_000,
            policy_minimum: Some(1_000_000),
            expires_at: "2026-12-16T00:02:00Z".to_string(),
        },
    )
    .expect("quote fixture should build");
    assert_eq!(quote.fee, "0");
    assert_eq!(quote.fee_cap, "0");
    assert_eq!(quote.minimum, "1000000");
    assert_eq!(quote.native_cap, "2187525");
    assert_eq!(quote.native_asset, STELLAR_NATIVE_ASSET_ID);
    assert!(quote.snapshot.starts_with("0x"));
    assert_ne!(
        quote.snapshot,
        "0x0000000000000000000000000000000000000000000000000000000000000000"
    );

    let send_param = OftRail::build_send_param_from_intent(&intent, 1_700_000_000)
        .expect("bound intent should produce SendParam");
    assert_eq!(send_param.dst_eid, SEPOLIA_EID);
    assert_eq!(send_param.amount_ld, 10_000_000);
    assert_eq!(send_param.min_amount_ld, 10_000_000);
    assert!(send_param.compose_msg.is_empty());
    assert!(send_param.oft_cmd.is_empty());

    // Tampered intent with non-zero token fee or minimum mismatch must reject.
    let mut bad_fee_intent = intent.clone();
    bad_fee_intent.fee_cap = 10;
    assert_eq!(
        OftRail::validate_bound_intent(&bad_fee_intent, 1_700_000_000),
        Err(LayerZeroError::NonZeroTokenFee(10))
    );

    let mut bad_min_intent = intent;
    bad_min_intent.minimum = 999_999;
    assert!(OftRail::validate_bound_intent(&bad_min_intent, 1_700_000_000).is_err());
}

#[test]
fn pure_rust_crypto_and_frozen_strkey_vectors() {
    assert_eq!(
        hex_encode_prefixed(&sha256(b"")),
        "0xe3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex_encode_prefixed(&sha256(STELLAR_TESTNET_PASSPHRASE.as_bytes())),
        "0xcee0302d59844d32bdca915c8203dd44b33fbb7edc19051ea37abedf28ecd472"
    );
    assert_eq!(
        hex_encode_prefixed(&keccak256(b"")),
        "0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
    );
    assert_eq!(
        hex_encode_prefixed(&keccak256(
            b"OFTReceived(bytes32,uint32,address,uint256,uint256)"
        )),
        "0x1cd9dd6537afd6277296834f5c9343d8f25c7c09b38fd3017637e4b45ec6b2dc"
    );

    for frozen in [
        STELLAR_ENDPOINT,
        STELLAR_SEND_LIBRARY,
        STELLAR_EXECUTOR,
        STELLAR_LZ_LABS_DVN,
    ] {
        let raw = decode_stellar_strkey(frozen, Some(StellarAddressKind::Contract)).unwrap();
        assert_eq!(
            encode_stellar_strkey(StellarAddressKind::Contract, &raw),
            frozen
        );
    }

    let mut corrupted = STELLAR_ENDPOINT.as_bytes().to_vec();
    corrupted[10] = if corrupted[10] == b'A' { b'B' } else { b'A' };
    let corrupted_str = std::str::from_utf8(&corrupted).unwrap();
    assert!(decode_stellar_strkey(corrupted_str, Some(StellarAddressKind::Contract)).is_err());

    let evm = parse_evm_address(SEPOLIA_ENDPOINT).unwrap();
    let padded = evm_address_to_bytes32(&evm);
    assert_eq!(bytes32_to_evm_address(&padded), Ok(evm));
    assert!(parse_evm_address(SEPOLIA_SEND_LIBRARY).is_ok());
    assert!(parse_evm_address(SEPOLIA_RECEIVE_LIBRARY).is_ok());
    assert!(parse_evm_address(SEPOLIA_EXECUTOR).is_ok());
    assert!(parse_evm_address(SEPOLIA_LZ_LABS_DVN).is_ok());
}

mod f04_final_credit_tests {
    use super::*;
    use crate::observe::{
        observe_oft_strict, parse_lz_scan_fixture_json, verify_oft_final_credit,
        LzDestinationReceiveEvent, LzFinalEvidence, LzObservationContext, LzScanFixture,
        LzSourceSendEvent,
    };
    use crate::packet::{validate_orblz_request, ValidatedOftWiring};
    use orbitra_rail_common::RailFact;

    const ASSET: &str = ORBLZ_DESTINATION_ASSET_ID;
    const AMOUNT_SD: u64 = 500_000;

    struct Case {
        packet: Vec<u8>,
        wiring: ValidatedOftWiring,
        send: LzSourceSendEvent,
        scan: LzScanFixture,
        recv: LzDestinationReceiveEvent,
    }

    fn case() -> Case {
        let cfg = sample_route_config();
        let wiring = cfg.validate().unwrap();
        let fee = OftMessagingFee {
            native_fee: DEFAULT_STELLAR_QUOTE_STROOPS,
            zro_fee: 0,
        };
        let packet = validate_and_build_packet(
            &cfg,
            &sample_send_param(5_000_000),
            &fee,
            DEFAULT_STELLAR_QUOTE_STROOPS,
            2_187_525,
            7,
            true,
        )
        .unwrap();
        let guid = hex_encode_prefixed(&parse_guid(&packet).unwrap().guid);
        let phash = format!("0x{}", "22".repeat(32));
        let to = sample_beneficiary_str().to_owned();
        let scan = parse_lz_scan_fixture_json(&format!(
            r#"{{"guid":"{guid}","pathway":{{"srcEid":40600,"dstEid":40161}},"status":{{"name":"DELIVERED"}},"source":{{"tx":{{"txHash":"0xsrc"}}}},"destination":{{"tx":{{"txHash":"0xdst"}}}}}}"#
        ))
        .unwrap();
        Case {
            packet,
            wiring,
            send: LzSourceSendEvent {
                guid: guid.clone(),
                src_eid: STELLAR_TESTNET_EID,
                dst_eid: SEPOLIA_EID,
                tx_hash: "0xsrc".into(),
                height: "42".into(),
                block_hash: "0xblk".into(),
                payload_hash: phash.clone(),
                recipient: to.clone(),
                amount_sd: AMOUNT_SD,
                fee: "100".into(),
                observed_at: "2026-12-17T00:00:00Z".into(),
            },
            scan,
            recv: LzDestinationReceiveEvent {
                guid,
                src_eid: STELLAR_TESTNET_EID,
                dst_eid: SEPOLIA_EID,
                network: NetworkId::Eip15511155111,
                tx_hash: "0xdst".into(),
                payload_hash: phash,
                recipient: to,
                amount_received_ld: AMOUNT_SD.to_string(),
                fee: "0".into(),
                observed_at: "2026-12-17T00:00:05Z".into(),
            },
        }
    }

    fn ev<'a>(c: &'a Case, asset: &'a str, transfer_amount: &'a String) -> LzFinalEvidence<'a> {
        LzFinalEvidence {
            packet: &c.packet,
            wiring: &c.wiring,
            asset,
            transfer_amount,
        }
    }

    fn verdict(c: &Case, asset: &str, transferred: &str) -> Result<[u8; 32], &'static str> {
        verify_oft_final_credit(
            &c.send,
            &c.scan,
            &c.recv,
            &ev(c, asset, &transferred.to_owned()),
        )
    }

    #[test]
    fn f04_matching_guid_peer_amount_and_transfer_credits() {
        let c = case();
        assert!(verdict(&c, ASSET, "500000").is_ok());
        let ctx = LzObservationContext {
            org_id: "o".into(),
            treasury_id: "t".into(),
            intent_id: "i".into(),
            observed_at: "2026-12-17T00:00:10Z".into(),
        };
        let amount = "500000".to_owned();
        let res = observe_oft_strict(
            &ctx,
            &c.send,
            &c.scan,
            Some(&c.recv),
            Some(&ev(&c, ASSET, &amount)),
        )
        .unwrap();
        assert!(!res.disputed && res.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
    }

    #[test]
    fn f04_rejects_peer_compose_reverse_usdc_transfer_dust_and_missing_evidence() {
        let c = case();
        // wrong peer: wiring for a different Sepolia peer
        let other = OftRouteConfig::default_frozen_for_peers(
            &sample_stellar_peer(),
            "0x5555555555555555555555555555555555555555",
        )
        .validate()
        .unwrap();
        let mut bad_peer = case();
        bad_peer.wiring = other;
        assert_eq!(verdict(&bad_peer, ASSET, "500000"), Err("LZ_PEER_MISMATCH"));
        // compose payload appended to the packet
        let mut compose = case();
        compose.packet.push(0xAA);
        assert_eq!(
            verdict(&compose, ASSET, "500000"),
            Err("LZ_COMPOSE_UNSUPPORTED")
        );
        // reverse direction: eids swapped in the packet
        let mut rev = case();
        rev.packet[9..13].copy_from_slice(&SEPOLIA_EID.to_be_bytes());
        rev.packet[45..49].copy_from_slice(&STELLAR_TESTNET_EID.to_be_bytes());
        assert_eq!(verdict(&rev, ASSET, "500000"), Err("LZ_REVERSE_DIRECTION"));
        // USDC or any non-ORBLZ destination token
        assert_eq!(
            verdict(&c, "runtime:USDC:OFT", "500000"),
            Err("LZ_ASSET_UNSUPPORTED")
        );
        // token transfer must equal the packet amount: short, none, over
        for transferred in ["499999", "0", "500001"] {
            assert_eq!(verdict(&c, ASSET, transferred), Err("LZ_TRANSFER_MISMATCH"));
        }
        // GUID in the packet differs from the sent GUID
        let mut guid = case();
        guid.send.guid = format!("0x{}", "33".repeat(32));
        guid.scan.guid = guid.send.guid.clone();
        guid.recv.guid = guid.send.guid.clone();
        assert_eq!(verdict(&guid, ASSET, "500000"), Err("LZ_GUID_MISMATCH"));
        // packet amount differs from the sent and credited amount
        let mut amt = case();
        amt.send.amount_sd = AMOUNT_SD - 1;
        amt.recv.amount_received_ld = (AMOUNT_SD - 1).to_string();
        assert_eq!(verdict(&amt, ASSET, "499999"), Err("LZ_AMOUNT_MISMATCH"));
        // packet beneficiary differs from the credited recipient
        let mut who = case();
        who.send.recipient = "0x000000000000000000000000000000000000dead".into();
        who.recv.recipient = who.send.recipient.clone();
        assert_eq!(verdict(&who, ASSET, "500000"), Err("LZ_AMOUNT_MISMATCH"));
        // zero amount is dust-like: rejected
        let mut dust = case();
        dust.send.amount_sd = 0;
        assert_eq!(verdict(&dust, ASSET, "0"), Err("LZ_AMOUNT_MISMATCH"));
        // delivered with no final evidence never credits
        let ctx = LzObservationContext {
            org_id: "o".into(),
            treasury_id: "t".into(),
            intent_id: "i".into(),
            observed_at: "2026-12-17T00:00:10Z".into(),
        };
        let res = observe_oft_strict(&ctx, &c.send, &c.scan, Some(&c.recv), None).unwrap();
        assert_eq!(res.dispute_code, Some("LZ_MISSING_FINAL_EVIDENCE"));
        assert!(!res.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
        // a failed strict check produces a dispute and no credit
        let amount = "1".to_owned();
        let res = observe_oft_strict(
            &ctx,
            &c.send,
            &c.scan,
            Some(&c.recv),
            Some(&ev(&c, ASSET, &amount)),
        )
        .unwrap();
        assert_eq!(res.dispute_code, Some("LZ_TRANSFER_MISMATCH"));
        assert!(!res.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
    }

    #[test]
    fn f04_orblz_request_is_directed_transfer_of_orblz_only() {
        let ok = validate_orblz_request(
            STELLAR_TESTNET_EID,
            SEPOLIA_EID,
            ORBLZ_SOURCE_ASSET_ID,
            "TRANSFER",
        );
        assert_eq!(ok, Ok(()));
        assert!(matches!(
            validate_orblz_request(
                SEPOLIA_EID,
                STELLAR_TESTNET_EID,
                ORBLZ_SOURCE_ASSET_ID,
                "TRANSFER"
            ),
            Err(LayerZeroError::EidSwap { .. })
        ));
        assert_eq!(
            validate_orblz_request(
                STELLAR_TESTNET_EID,
                SEPOLIA_EID,
                "runtime:USDC:SAC",
                "TRANSFER"
            ),
            Err(LayerZeroError::UnsupportedAsset)
        );
        assert_eq!(
            validate_orblz_request(
                STELLAR_TESTNET_EID,
                SEPOLIA_EID,
                "runtime:ORBAX:ITS",
                "TRANSFER"
            ),
            Err(LayerZeroError::UnsupportedAsset)
        );
        assert_eq!(
            validate_orblz_request(
                STELLAR_TESTNET_EID,
                SEPOLIA_EID,
                ORBLZ_SOURCE_ASSET_ID,
                "TRANSFER_AND_ACTION"
            ),
            Err(LayerZeroError::UnsupportedAction)
        );
    }
}

// The public route table: this rail's limits must equal spec/route-matrix.yaml.
#[test]
fn route_matrix_matches_rail_limits() {
    let matrix = include_str!("../../spec/route-matrix.yaml");
    let row = |route: &str| {
        matrix
            .split("- route_id: ")
            .find(|r| r.starts_with(route))
            .unwrap_or_else(|| panic!("{route} missing"))
    };
    let oft = row("oft-stellar-sepolia-orblz-v1");
    let max = crate::packet::OUTBOUND_MAX_ATOMIC_STELLAR;
    assert!(oft.contains(&format!("maximumAtomic: {max}\n")));
    assert!(oft.contains("decimals:\n  - 7\n  - 6\n"));
}
