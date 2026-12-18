use crate::packet::*;

const PINNED_STELLAR_ADAPTER_HEX: &str =
    "0xaa00000000000000000000000000000000000000000000000000000000000001";
const PINNED_SEPOLIA_OFT_ADDR: &str = "0x3333333333333333333333333333333333333333";
const RECIPIENT_ADDR: &str = "0x4444444444444444444444444444444444444444";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct BackingSnapshot {
    locked_stellar_7: i128,
    remote_supply_6: u64,
    in_flight_6: u64,
}

fn verify_locked_backing_invariant(snap: BackingSnapshot) -> Result<(), LayerZeroError> {
    let expected_sd_6 = snap
        .remote_supply_6
        .checked_add(snap.in_flight_6)
        .ok_or(LayerZeroError::AmountOverflow)?;
    let expected_ld_7 = if expected_sd_6 == 0 {
        0
    } else {
        sd_to_ld(expected_sd_6)?
    };
    if snap.locked_stellar_7 != expected_ld_7 {
        return Err(LayerZeroError::MinAmountMismatch {
            amount_ld: snap.locked_stellar_7,
            min_amount_ld: expected_ld_7,
        });
    }
    Ok(())
}

#[test]
fn t_015_peer_symmetry_between_stellar_32_byte_adapter_and_left_padded_evm_oft() {
    let stellar_contract_bytes = parse_hex32(PINNED_STELLAR_ADAPTER_HEX).unwrap();
    let stellar_strkey =
        encode_stellar_strkey(StellarAddressKind::Contract, &stellar_contract_bytes);
    let decoded_stellar =
        decode_stellar_strkey(&stellar_strkey, Some(StellarAddressKind::Contract)).unwrap();
    assert_eq!(decoded_stellar, stellar_contract_bytes);

    let sepolia_oft = parse_evm_address(PINNED_SEPOLIA_OFT_ADDR).unwrap();
    let sepolia_peer_b32 = evm_address_to_bytes32(&sepolia_oft);
    assert_eq!(&sepolia_peer_b32[..12], &[0u8; 12]);
    assert_eq!(
        bytes32_to_evm_address(&sepolia_peer_b32).unwrap(),
        sepolia_oft
    );

    let cfg = OftRouteConfig::default_frozen_for_peers(&stellar_strkey, PINNED_SEPOLIA_OFT_ADDR);
    let wiring = cfg.validate().unwrap();

    let recipient = parse_evm_address(RECIPIENT_ADDR).unwrap();
    let amount_sd = validate_route_amount(1_250_000).unwrap();
    assert_eq!(amount_sd, 125_000);

    let param = OftSendParam {
        dst_eid: SEPOLIA_EID,
        to: evm_address_to_bytes32(&recipient),
        amount_ld: 1_250_000,
        min_amount_ld: 1_250_000,
        extra_options: default_orbitra_lz_receive_options(),
        compose_msg: Vec::new(),
        oft_cmd: Vec::new(),
    };
    let fee = OftMessagingFee {
        native_fee: 1_822_937,
        zro_fee: 0,
    };
    let packet =
        validate_and_build_packet(&cfg, &param, &fee, 1_822_937, 2_500_000, 1, true).unwrap();
    let proof = parse_guid(&packet).unwrap();
    verify_packet_peers(&proof, &wiring).unwrap();
    assert_eq!(proof.amount_sd, 125_000);

    let wrong_cfg = OftRouteConfig::default_frozen_for_peers(
        &stellar_strkey,
        "0x5555555555555555555555555555555555555555",
    );
    let wrong_wiring = wrong_cfg.validate().unwrap();
    assert!(verify_packet_peers(&proof, &wrong_wiring).is_err());
}

#[test]
fn t_015_rejects_unbacked_arbitrary_mint_and_tracks_exact_locked_backing() {
    verify_locked_backing_invariant(BackingSnapshot {
        locked_stellar_7: 0,
        remote_supply_6: 0,
        in_flight_6: 0,
    })
    .unwrap();

    verify_locked_backing_invariant(BackingSnapshot {
        locked_stellar_7: 1_250_000,
        remote_supply_6: 0,
        in_flight_6: 125_000,
    })
    .unwrap();

    verify_locked_backing_invariant(BackingSnapshot {
        locked_stellar_7: 1_250_000,
        remote_supply_6: 125_000,
        in_flight_6: 0,
    })
    .unwrap();

    assert!(verify_locked_backing_invariant(BackingSnapshot {
        locked_stellar_7: 1_250_000,
        remote_supply_6: 125_001,
        in_flight_6: 0,
    })
    .is_err());

    assert!(verify_locked_backing_invariant(BackingSnapshot {
        locked_stellar_7: 0,
        remote_supply_6: 1,
        in_flight_6: 0,
    })
    .is_err());
}

#[test]
fn t_015_rejects_dust_before_oft_conversion_or_packet_emission() {
    let err = validate_route_amount(1_000_005).unwrap_err();
    assert!(matches!(err, LayerZeroError::SeventhDigitDust(1_000_005)));

    let stellar_contract_bytes = parse_hex32(PINNED_STELLAR_ADAPTER_HEX).unwrap();
    let stellar_strkey =
        encode_stellar_strkey(StellarAddressKind::Contract, &stellar_contract_bytes);
    let cfg = OftRouteConfig::default_frozen_for_peers(&stellar_strkey, PINNED_SEPOLIA_OFT_ADDR);
    let recipient = parse_evm_address(RECIPIENT_ADDR).unwrap();
    let param = OftSendParam {
        dst_eid: SEPOLIA_EID,
        to: evm_address_to_bytes32(&recipient),
        amount_ld: 1_000_005,
        min_amount_ld: 1_000_000,
        extra_options: default_orbitra_lz_receive_options(),
        compose_msg: Vec::new(),
        oft_cmd: Vec::new(),
    };
    let fee = OftMessagingFee {
        native_fee: 1_822_937,
        zro_fee: 0,
    };
    assert!(validate_and_build_packet(&cfg, &param, &fee, 1_822_937, 2_500_000, 2, true).is_err());
}
