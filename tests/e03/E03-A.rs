use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

use crate::message::{
    compute_fee_cap_message_units, decode_stellar_strkey, decode_v2, encode_stellar_strkey,
    encode_v2, evm_to_bytes32, hex_encode_prefixed, message_to_stellar_units,
    parse_canonical_amount, parse_evm_address_hex, sepolia_messenger_b32, sepolia_usdc_b32, sha256,
    stellar_forwarder_b32, stellar_messenger_b32, stellar_testnet_network_hash,
    stellar_to_message_units, stellar_usdc_sac_b32, u128_to_u256_be, u64_to_u256_be,
    validate_inbound_message, validate_outbound_message, BurnBody, C1InboundHook, CctpError,
    CctpV2Message, InboundMessageContext, Orb1Hook, OutboundMessageContext, StellarAddressKind,
    C1_HOOK_LEN, ORB1_HOOK_LEN, SEPOLIA_DOMAIN, SEPOLIA_USDC_ASSET_ID,
    STANDARD_MIN_FINALITY_THRESHOLD, STELLAR_FORWARDER, STELLAR_MESSENGER, STELLAR_TESTNET_DOMAIN,
    STELLAR_TRANSMITTER, STELLAR_USDC_ASSET_ID, STELLAR_USDC_ISSUER, STELLAR_USDC_SAC,
};
use crate::{CircleRail, QuoteFixtureParams};
use orbitra_rail_common::{
    Action, BoundIntent, ChainTransaction, DomainError, EvidenceLevel, FundingV1, MintV1,
    NetworkId, Outcome, ProviderMessage, Quote, QuoteRequest, RailV1, RouteId,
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

fn sample_treasury_strkey() -> String {
    encode_stellar_strkey(StellarAddressKind::Contract, &[0x42u8; 32])
}

fn sample_vault_evm() -> [u8; 20] {
    [0x11u8; 20]
}

fn sample_ref_deposit_evm() -> [u8; 20] {
    [0x22u8; 20]
}

fn sample_beneficiary_evm() -> [u8; 20] {
    [0x12u8; 20]
}

fn build_outbound_v2_message(
    amount: u64,
    max_fee: u64,
    fee_executed: u64,
    minimum: u128,
) -> (CctpV2Message, Vec<u8>) {
    let vault = sample_vault_evm();
    let vault_b32 = evm_to_bytes32(vault);
    let treasury_b32 = decode_stellar_strkey(&sample_treasury_strkey(), None).unwrap();
    let hook = Orb1Hook {
        digest: [0x77u8; 32],
        beneficiary: sample_beneficiary_evm(),
        reference_deposit: sample_ref_deposit_evm(),
        minimum,
    };
    let hook_bytes = hook.encode().unwrap().to_vec();
    let body = BurnBody {
        version: 1,
        burn_token: stellar_usdc_sac_b32().unwrap(),
        mint_recipient: vault_b32,
        amount,
        message_sender: treasury_b32,
        max_fee,
        fee_executed,
        expiration_block: 0,
        hook_data: hook_bytes,
    };
    let body_bytes = body.encode().unwrap();
    let msg = CctpV2Message {
        version: 1,
        source_domain: STELLAR_TESTNET_DOMAIN,
        destination_domain: SEPOLIA_DOMAIN,
        nonce: [0xaa; 32],
        sender: stellar_messenger_b32().unwrap(),
        recipient: sepolia_messenger_b32().unwrap(),
        destination_caller: vault_b32,
        min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
        finality_threshold_executed: STANDARD_MIN_FINALITY_THRESHOLD,
        message_body: body_bytes,
        body,
    };
    let raw = encode_v2(&msg).unwrap();
    (msg, raw)
}

fn build_inbound_v2_message(
    amount: u64,
    max_fee: u64,
    fee_executed: u64,
) -> (CctpV2Message, Vec<u8>) {
    let forwarder_b32 = stellar_forwarder_b32().unwrap();
    let treasury = sample_treasury_strkey();
    let c1 = C1InboundHook::new(&treasury).unwrap();
    let hook_bytes = c1.encode().unwrap().to_vec();
    let body = BurnBody {
        version: 1,
        burn_token: sepolia_usdc_b32().unwrap(),
        mint_recipient: forwarder_b32,
        amount,
        message_sender: evm_to_bytes32([0x55u8; 20]),
        max_fee,
        fee_executed,
        expiration_block: 12_345,
        hook_data: hook_bytes,
    };
    let body_bytes = body.encode().unwrap();
    let msg = CctpV2Message {
        version: 1,
        source_domain: SEPOLIA_DOMAIN,
        destination_domain: STELLAR_TESTNET_DOMAIN,
        nonce: [0xbb; 32],
        sender: sepolia_messenger_b32().unwrap(),
        recipient: stellar_messenger_b32().unwrap(),
        destination_caller: forwarder_b32,
        min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
        finality_threshold_executed: STANDARD_MIN_FINALITY_THRESHOLD,
        message_body: body_bytes,
        body,
    };
    let raw = encode_v2(&msg).unwrap();
    (msg, raw)
}

#[test]
fn t_011_exact_7_to_6_conversion_no_rounding_and_dust_rejected() {
    // ORB-REQ-011 / INV-011 / T-011: 1234560 Stellar units -> 123456 message units exact
    assert_eq!(stellar_to_message_units(1_234_560), Ok(123_456));
    assert_eq!(stellar_to_message_units(10_000_000), Ok(1_000_000));
    assert_eq!(message_to_stellar_units(123_456), Ok(1_234_560));

    // Reject 7th-digit dust in any position
    for dust in [1_234_561, 1_234_565, 1_234_569, 10_000_001, 1] {
        assert_eq!(
            stellar_to_message_units(dust),
            Err(CctpError::SeventhDigitDust(dust))
        );
    }
    assert_eq!(
        stellar_to_message_units(0),
        Err(CctpError::NonPositiveAmount)
    );
    assert_eq!(
        stellar_to_message_units(-10),
        Err(CctpError::NonPositiveAmount)
    );

    // Quote fixture for 1234560 Stellar units
    let req = QuoteRequest {
        treasury_id: "00000000-0000-4000-8000-000000000001".to_string(),
        account_id: "00000000-0000-4000-8000-000000000001".to_string(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        asset: STELLAR_USDC_ASSET_ID.to_string(),
        gross: "1234560".to_string(),
        beneficiary: "0x1212121212121212121212121212121212121212".to_string(),
        action: Action::ReferenceDeposit,
    };
    let params = QuoteFixtureParams {
        quote_id: "00000000-0000-4000-8000-000000000001".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        fee_message_units: 5_000,
        policy_fee_cap_source: Some(100_000),
        policy_minimum: Some(110_000),
        native_cap: 5_000_000,
        expires_at: "2026-12-18T12:02:00Z".to_string(),
    };
    let quote = CircleRail.quote_fixture(&req, &params).unwrap();
    assert_eq!(quote.gross, "1234560");
    assert_eq!(quote.fee, "50000");
    assert_eq!(quote.fee_cap, "60000"); // ceil(5000 * 120 / 100) * 10
    assert_eq!(quote.minimum, "117456"); // 123456 - 6000 = 117456 exact 6-decimal units

    // Fractional fee cushion rounds up cleanly in 6-decimal units with zero Stellar dust
    assert_eq!(compute_fee_cap_message_units(1, None), Ok(2));
    assert_eq!(compute_fee_cap_message_units(10, Some(11)), Ok(11));

    // Reject dust on QuoteRequest
    let mut dust_req = req.clone();
    dust_req.gross = "1234561".to_string();
    assert_eq!(
        CircleRail.quote_fixture(&dust_req, &params),
        Err(CctpError::SeventhDigitDust(1_234_561))
    );

    // Reject fee >= gross
    let bad_fee = QuoteFixtureParams {
        fee_message_units: 123_456,
        ..params.clone()
    };
    assert!(matches!(
        CircleRail.quote_fixture(&req, &bad_fee),
        Err(CctpError::FeeExceedsGross { .. })
    ));

    // Reject net < policy minimum
    let high_min = QuoteFixtureParams {
        policy_minimum: Some(117_457),
        ..params
    };
    assert!(matches!(
        CircleRail.quote_fixture(&req, &high_min),
        Err(CctpError::NetBelowMinimum { .. })
    ));
}

#[test]
fn decode_v2_verifies_exact_big_endian_offsets_and_orb1_hook() {
    let (expected, raw) = build_outbound_v2_message(123_456, 6_000, 5_000, 117_456);
    assert_eq!(raw.len(), 148 + 228 + ORB1_HOOK_LEN);

    // Check raw big-endian wire offsets directly per cctp.md
    assert_eq!(u32::from_be_bytes(raw[0..4].try_into().unwrap()), 1);
    assert_eq!(u32::from_be_bytes(raw[4..8].try_into().unwrap()), 27);
    assert_eq!(u32::from_be_bytes(raw[8..12].try_into().unwrap()), 0);
    assert_eq!(&raw[12..44], &[0xaa; 32]);
    assert_eq!(&raw[44..76], &stellar_messenger_b32().unwrap());
    assert_eq!(&raw[76..108], &sepolia_messenger_b32().unwrap());
    assert_eq!(&raw[108..140], &evm_to_bytes32(sample_vault_evm()));
    assert_eq!(u32::from_be_bytes(raw[140..144].try_into().unwrap()), 2000);
    assert_eq!(u32::from_be_bytes(raw[144..148].try_into().unwrap()), 2000);

    let body = &raw[148..];
    assert_eq!(u32::from_be_bytes(body[0..4].try_into().unwrap()), 1);
    assert_eq!(&body[4..36], &stellar_usdc_sac_b32().unwrap());
    assert_eq!(&body[36..68], &evm_to_bytes32(sample_vault_evm()));
    assert_eq!(&body[68..100], &u64_to_u256_be(123_456));
    assert_eq!(&body[132..164], &u64_to_u256_be(6_000));
    assert_eq!(&body[164..196], &u64_to_u256_be(5_000));
    assert_eq!(&body[196..228], &u128_to_u256_be(0));
    assert_eq!(&body[228..232], b"ORB1");
    assert_eq!(body[228..].len(), 92);

    let decoded = decode_v2(&raw).unwrap();
    assert_eq!(decoded, expected);

    let ctx = OutboundMessageContext {
        expected_treasury: decode_stellar_strkey(&sample_treasury_strkey(), None).unwrap(),
        expected_vault: sample_vault_evm(),
        expected_reference_deposit: Some(sample_ref_deposit_evm()),
        require_attested: true,
    };
    let hook = validate_outbound_message(&decoded, &ctx).unwrap();
    assert_eq!(hook.digest, [0x77u8; 32]);
    assert_eq!(hook.beneficiary, sample_beneficiary_evm());
    assert_eq!(hook.reference_deposit, sample_ref_deposit_evm());
    assert_eq!(hook.minimum, 117_456);
}

#[test]
fn decode_v2_verifies_inbound_c1_hook_exact_layout() {
    let (expected, raw) = build_inbound_v2_message(3_000_000, 10_000, 5_000);
    assert_eq!(raw.len(), 148 + 228 + C1_HOOK_LEN);

    let hook_raw = &raw[148 + 228..];
    assert_eq!(&hook_raw[0..24], &[0u8; 24]);
    assert_eq!(u32::from_be_bytes(hook_raw[24..28].try_into().unwrap()), 0);
    assert_eq!(u32::from_be_bytes(hook_raw[28..32].try_into().unwrap()), 56);
    assert_eq!(
        std::str::from_utf8(&hook_raw[32..88]).unwrap(),
        sample_treasury_strkey()
    );

    let decoded = decode_v2(&raw).unwrap();
    assert_eq!(decoded, expected);

    let ctx = InboundMessageContext {
        expected_treasury: sample_treasury_strkey(),
        expected_source_eoa: Some([0x55u8; 20]),
        require_attested: true,
    };
    let c1 = validate_inbound_message(&decoded, &ctx).unwrap();
    assert_eq!(c1.treasury, sample_treasury_strkey());
}

#[test]
fn rejects_domain_swap_wrong_messenger_caller_hook_and_fee_violations() {
    let ctx_out = OutboundMessageContext {
        expected_treasury: decode_stellar_strkey(&sample_treasury_strkey(), None).unwrap(),
        expected_vault: sample_vault_evm(),
        expected_reference_deposit: Some(sample_ref_deposit_evm()),
        require_attested: true,
    };

    // 1. Domain swap (0 -> 27 rejected by outbound validator; identical 27 -> 27 rejected by decode_v2)
    let (_, inbound_raw) = build_inbound_v2_message(1_000_000, 5_000, 0);
    let inbound_msg = decode_v2(&inbound_raw).unwrap();
    assert!(matches!(
        validate_outbound_message(&inbound_msg, &ctx_out),
        Err(CctpError::DomainSwap {
            source: 0,
            destination: 27
        })
    ));

    let (_, mut same_domain_raw) = build_outbound_v2_message(1_000_000, 5_000, 0, 995_000);
    same_domain_raw[8..12].copy_from_slice(&27u32.to_be_bytes());
    assert!(matches!(
        decode_v2(&same_domain_raw),
        Err(CctpError::DomainSwap {
            source: 27,
            destination: 27
        })
    ));

    // 2. Wrong header version / body version / finality < 2000 / u256 overflow
    let (_, mut bad_ver) = build_outbound_v2_message(1_000_000, 5_000, 0, 995_000);
    bad_ver[0..4].copy_from_slice(&0u32.to_be_bytes());
    assert_eq!(
        decode_v2(&bad_ver),
        Err(CctpError::UnsupportedMessageVersion(0))
    );

    let (_, mut bad_body_ver) = build_outbound_v2_message(1_000_000, 5_000, 0, 995_000);
    bad_body_ver[148..152].copy_from_slice(&2u32.to_be_bytes());
    assert_eq!(
        decode_v2(&bad_body_ver),
        Err(CctpError::UnsupportedBodyVersion(2))
    );

    let (_, mut low_finality) = build_outbound_v2_message(1_000_000, 5_000, 0, 995_000);
    low_finality[140..144].copy_from_slice(&1000u32.to_be_bytes());
    assert!(matches!(
        decode_v2(&low_finality),
        Err(CctpError::InsufficientFinality {
            threshold: 1000,
            minimum: 2000
        })
    ));

    let (_, mut overflow_amt) = build_outbound_v2_message(1_000_000, 5_000, 0, 995_000);
    overflow_amt[148 + 68] = 1;
    assert_eq!(decode_v2(&overflow_amt), Err(CctpError::AmountOverflow));

    // 3. Wrong messenger and wrong destination_caller
    let (mut wrong_sender, _) = build_outbound_v2_message(1_000_000, 5_000, 0, 995_000);
    wrong_sender.sender = [0x99u8; 32];
    assert!(matches!(
        validate_outbound_message(&wrong_sender, &ctx_out),
        Err(CctpError::WrongMessenger { .. })
    ));

    let (mut wrong_caller, _) = build_outbound_v2_message(1_000_000, 5_000, 0, 995_000);
    wrong_caller.destination_caller = evm_to_bytes32([0x99u8; 20]);
    assert!(matches!(
        validate_outbound_message(&wrong_caller, &ctx_out),
        Err(CctpError::WrongDestinationCaller { .. })
    ));

    // 4. Wrong ORB1 hook and wrong C1 hook
    let (mut bad_orb1_magic, _) = build_outbound_v2_message(1_000_000, 5_000, 0, 995_000);
    bad_orb1_magic.body.hook_data[0..4].copy_from_slice(b"BAD1");
    assert_eq!(
        validate_outbound_message(&bad_orb1_magic, &ctx_out),
        Err(CctpError::InvalidHookMagic)
    );

    let (mut bad_orb1_len, _) = build_outbound_v2_message(1_000_000, 5_000, 0, 995_000);
    bad_orb1_len.body.hook_data.push(0x00);
    assert_eq!(
        validate_outbound_message(&bad_orb1_len, &ctx_out),
        Err(CctpError::InvalidHookLength {
            expected: 92,
            actual: 93
        })
    );

    let (_, mut bad_c1_pad) = build_inbound_v2_message(1_000_000, 5_000, 0);
    bad_c1_pad[148 + 228] = 1;
    let bad_c1_msg = decode_v2(&bad_c1_pad).unwrap();
    assert_eq!(
        C1InboundHook::decode(&bad_c1_msg.body.hook_data),
        Err(CctpError::InvalidHookPadding)
    );

    // Reject G-address inside C1 hook (must be C... treasury StrKey)
    assert!(matches!(
        C1InboundHook::new(STELLAR_USDC_ISSUER),
        Err(CctpError::InvalidStrKey(_))
    ));

    // 5. Fee >= gross on binary message and net < minimum
    let (_, mut eq_fee_raw) = build_outbound_v2_message(100_000, 5_000, 0, 90_000);
    eq_fee_raw[148 + 132..148 + 164].copy_from_slice(&u64_to_u256_be(100_000));
    assert!(matches!(
        decode_v2(&eq_fee_raw),
        Err(CctpError::FeeExceedsGross {
            fee: 100_000,
            gross: 100_000
        })
    ));

    let (net_too_low, _) = build_outbound_v2_message(100_000, 10_000, 10_000, 95_000);
    assert!(matches!(
        validate_outbound_message(&net_too_low, &ctx_out),
        Err(CctpError::NetBelowMinimum {
            net: 90_000,
            minimum: 95_000
        })
    ));
}

#[test]
fn circle_rail_local_capabilities_and_disabled_stubs() {
    let caps = block_on_ready(CircleRail.capabilities()).unwrap();
    assert_eq!(caps.len(), 2);

    assert_eq!(caps[0].route, RouteId::CctpStellarSepoliaUsdcV1);
    assert_eq!(caps[0].source, NetworkId::StellarTestnet);
    assert_eq!(caps[0].destination, NetworkId::Eip15511155111);
    assert_eq!(caps[0].asset, STELLAR_USDC_ASSET_ID);
    assert_eq!(caps[0].destination_asset, SEPOLIA_USDC_ASSET_ID);
    assert_eq!(caps[0].actions, vec![Action::ReferenceDeposit]);
    assert_eq!(caps[0].evidence, EvidenceLevel::DocVerified);
    assert!(!caps[0].available);

    assert_eq!(caps[1].route, RouteId::CctpSepoliaStellarUsdcV1);
    assert_eq!(caps[1].source, NetworkId::Eip15511155111);
    assert_eq!(caps[1].destination, NetworkId::StellarTestnet);
    assert_eq!(caps[1].asset, SEPOLIA_USDC_ASSET_ID);
    assert_eq!(caps[1].destination_asset, STELLAR_USDC_ASSET_ID);
    assert_eq!(caps[1].actions, vec![Action::Transfer]);
    assert_eq!(caps[1].evidence, EvidenceLevel::DocVerified);
    assert!(!caps[1].available);

    let req = QuoteRequest {
        treasury_id: "00000000-0000-4000-8000-000000000001".to_string(),
        account_id: "00000000-0000-4000-8000-000000000001".to_string(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        asset: STELLAR_USDC_ASSET_ID.to_string(),
        gross: "10000000".to_string(),
        beneficiary: "0x1212121212121212121212121212121212121212".to_string(),
        action: Action::ReferenceDeposit,
    };
    assert_eq!(
        block_on_ready(CircleRail.quote(req)),
        Err(DomainError::Unavailable)
    );

    let dummy_intent = BoundIntent {
        epoch: [1u8; 32],
        org: [1u8; 16],
        treasury: sample_treasury_strkey(),
        network_hash: stellar_testnet_network_hash(),
        version: 1,
        policy_hash: [2u8; 32],
        proposer: STELLAR_USDC_ISSUER.to_string(),
        grant_id: [0u8; 32],
        route: 1,
        chain_id: 11_155_111,
        source_asset: STELLAR_USDC_ASSET_ID.to_string(),
        destination_asset: SEPOLIA_USDC_ASSET_ID.to_string(),
        gross: 10_000_000,
        beneficiary: sample_beneficiary_evm(),
        action: 1,
        handler: sample_ref_deposit_evm(),
        minimum: 994_000,
        fee_cap: 60_000,
        native_cap: 5_000_000,
        quote_hash: [3u8; 32],
        nonce: [4u8; 32],
        deadline: 1_800_000_000,
    };
    assert_eq!(
        block_on_ready(CircleRail.prepare(dummy_intent)),
        Err(DomainError::Unavailable)
    );

    let dummy_tx = ChainTransaction {
        id: "00000000-0000-4000-8000-000000000001".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        network: NetworkId::StellarTestnet,
        tx_hash: "0x0000000000000000000000000000000000000000000000000000000000000001".to_string(),
        height: "1".to_string(),
        block_hash: "0x0000000000000000000000000000000000000000000000000000000000000001"
            .to_string(),
        result: Outcome::Confirmed,
        fee_asset: "stellar:testnet/native/XLM".to_string(),
        fee: "100".to_string(),
        observed_at: "2026-12-18T12:00:00Z".to_string(),
    };
    assert!(matches!(
        block_on_ready(CircleRail.observe(dummy_tx)),
        Err(DomainError::Unavailable)
    ));

    let dummy_quote = Quote {
        capacity: None,
        id: "00000000-0000-4000-8000-000000000001".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        treasury_id: "00000000-0000-4000-8000-000000000001".to_string(),
        account_id: "00000000-0000-4000-8000-000000000001".to_string(),
        route: RouteId::CctpSepoliaStellarUsdcV1,
        asset: SEPOLIA_USDC_ASSET_ID.to_string(),
        gross: "3000000".to_string(),
        beneficiary: sample_treasury_strkey(),
        action: Action::Transfer,
        destination_asset: STELLAR_USDC_ASSET_ID.to_string(),
        fee: "5000".to_string(),
        fee_cap: "6000".to_string(),
        native_asset: "eip155:11155111/native/ETH".to_string(),
        native_cap: "1000000000000000".to_string(),
        minimum: "29940000".to_string(),
        expires_at: "2026-12-18T12:02:00Z".to_string(),
        snapshot: "0x0000000000000000000000000000000000000000000000000000000000000001".to_string(),
    };
    assert_eq!(
        block_on_ready(CircleRail.prepare_funding(dummy_quote)),
        Err(DomainError::Unavailable)
    );

    let dummy_msg = ProviderMessage {
        id: "00000000-0000-4000-8000-000000000001".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        intent_id: "00000000-0000-4000-8000-000000000001".to_string(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        source_tx_id: "00000000-0000-4000-8000-000000000001".to_string(),
        message_key: "0x0000000000000000000000000000000000000000000000000000000000000001"
            .to_string(),
        payload_hash: "0x0000000000000000000000000000000000000000000000000000000000000001"
            .to_string(),
        outcome: Outcome::Confirmed,
    };
    assert_eq!(
        block_on_ready(CircleRail.prepare_mint(dummy_msg)),
        Err(DomainError::Unavailable)
    );
}

#[test]
fn pure_rust_crypto_and_frozen_address_vectors_match() {
    assert_eq!(
        hex_encode_prefixed(&sha256(b"")),
        "0xe3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex_encode_prefixed(&sha256(b"abc")),
        "0xba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    // Frozen route-matrix Stellar StrKey verification & roundtrip
    for addr in [
        STELLAR_MESSENGER,
        STELLAR_TRANSMITTER,
        STELLAR_FORWARDER,
        STELLAR_USDC_SAC,
    ] {
        let raw = decode_stellar_strkey(addr, Some(StellarAddressKind::Contract)).unwrap();
        assert_eq!(
            encode_stellar_strkey(StellarAddressKind::Contract, &raw),
            addr
        );
    }
    let issuer_raw =
        decode_stellar_strkey(STELLAR_USDC_ISSUER, Some(StellarAddressKind::Account)).unwrap();
    assert_eq!(
        encode_stellar_strkey(StellarAddressKind::Account, &issuer_raw),
        STELLAR_USDC_ISSUER
    );
    assert_eq!(
        hex_encode_prefixed(&stellar_messenger_b32().unwrap()),
        "0xda6f9ee0786c812344d82817ef19b648b4af120f8bd10bf658e6b99eacff24b8"
    );
    assert_eq!(parse_canonical_amount("0").unwrap(), 0);
    assert_eq!(
        parse_canonical_amount("01"),
        Err(CctpError::InvalidAmountFormat)
    );
    assert_eq!(
        parse_evm_address_hex("0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA").unwrap(),
        [
            0x8f, 0xe6, 0xb9, 0x99, 0xdc, 0x68, 0x0c, 0xcf, 0xdd, 0x5b, 0xf7, 0xeb, 0x09, 0x74,
            0x21, 0x8b, 0xe2, 0x54, 0x2d, 0xaa
        ]
    );
}

// ---- F03: direction, forwarder/domain identity, attestation binding, no second burn ----

#[test]
fn f03_forwarder_or_domain_change_fails() {
    let ctx = InboundMessageContext {
        expected_treasury: sample_treasury_strkey(),
        expected_source_eoa: None,
        require_attested: true,
    };
    let (ok, _) = build_inbound_v2_message(1_000_000, 5_000, 0);
    assert!(validate_inbound_message(&ok, &ctx).is_ok());

    let mut bad_caller = ok.clone();
    bad_caller.destination_caller = [0x42u8; 32];
    assert!(matches!(
        validate_inbound_message(&bad_caller, &ctx),
        Err(CctpError::WrongDestinationCaller { .. })
    ));

    let mut bad_mint = ok.clone();
    bad_mint.body.mint_recipient = [0x42u8; 32];
    assert!(matches!(
        validate_inbound_message(&bad_mint, &ctx),
        Err(CctpError::WrongMintRecipient { .. })
    ));

    let mut bad_domain = ok.clone();
    bad_domain.destination_domain = 5;
    assert!(matches!(
        validate_inbound_message(&bad_domain, &ctx),
        Err(CctpError::InvalidDomain { .. })
    ));

    let mut swapped = ok.clone();
    swapped.source_domain = STELLAR_TESTNET_DOMAIN;
    swapped.destination_domain = SEPOLIA_DOMAIN;
    assert!(matches!(
        validate_inbound_message(&swapped, &ctx),
        Err(CctpError::DomainSwap { .. })
    ));
}

#[test]
fn f03_route_gate_rejects_reverse_and_non_cctp_routes() {
    use crate::message::validate_message_route;
    let (inbound, _) = build_inbound_v2_message(1_000_000, 5_000, 0);
    let (outbound, _) = build_outbound_v2_message(10_000_000, 60_000, 0, 994_000);
    assert!(validate_message_route(&RouteId::CctpSepoliaStellarUsdcV1, &inbound).is_ok());
    assert!(validate_message_route(&RouteId::CctpStellarSepoliaUsdcV1, &outbound).is_ok());
    assert!(matches!(
        validate_message_route(&RouteId::CctpStellarSepoliaUsdcV1, &inbound),
        Err(CctpError::DomainSwap { .. })
    ));
    assert!(matches!(
        validate_message_route(&RouteId::CctpSepoliaStellarUsdcV1, &outbound),
        Err(CctpError::DomainSwap { .. })
    ));
    for route in [
        RouteId::OftStellarSepoliaOrblzV1,
        RouteId::ItsStellarSepoliaOrbaxV1,
    ] {
        assert_eq!(
            validate_message_route(&route, &outbound),
            Err(CctpError::UnsupportedRoute)
        );
    }
}

#[test]
fn f03_attestation_must_bind_exact_message_bytes() {
    use crate::observe::{bind_attestation_to_message, AttestationReceipt};
    let (msg, raw) = build_inbound_v2_message(1_000_000, 5_000, 0);
    let att = AttestationReceipt {
        status: "complete".into(),
        nonce: msg.nonce,
        attestation_hash: [1u8; 32],
        message_hash: sha256(&raw),
    };
    assert_eq!(
        bind_attestation_to_message(&att, &raw).unwrap().nonce,
        msg.nonce
    );

    let mut tampered = raw.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    assert!(bind_attestation_to_message(&att, &tampered).is_err());

    let mut other_nonce = att.clone();
    other_nonce.nonce = [0xcc; 32];
    assert!(bind_attestation_to_message(&other_nonce, &raw).is_err());

    let mut pending = att.clone();
    pending.status = "pending".into();
    assert!(bind_attestation_to_message(&pending, &raw).is_err());
}

#[test]
fn f03_lost_response_lookup_returns_original_and_blocks_second_burn() {
    use crate::message::{SEPOLIA_CHAIN_ID, STELLAR_MESSENGER, STELLAR_USDC_SAC};
    use crate::prepare::{
        lookup_burn, prepare_burn_once, BurnLookup, OutboundBurnConfig, RecordedBurn,
    };
    let treasury = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_string();
    let operator = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_string();
    let intent = BoundIntent {
        epoch: [0x01; 32],
        org: [0x02; 16],
        treasury: treasury.clone(),
        network_hash: stellar_testnet_network_hash(),
        version: 1,
        policy_hash: [0x03; 32],
        proposer: operator.clone(),
        grant_id: [0u8; 32],
        route: 1,
        chain_id: SEPOLIA_CHAIN_ID,
        source_asset: STELLAR_USDC_ASSET_ID.to_string(),
        destination_asset: SEPOLIA_USDC_ASSET_ID.to_string(),
        gross: 10_000_000,
        beneficiary: [0x12; 20],
        action: 1,
        handler: [0x22; 20],
        minimum: 994_000,
        fee_cap: 60_000,
        native_cap: 5_000_000,
        quote_hash: [0x04; 32],
        nonce: [0x05; 32],
        deadline: 1_800_000_000,
    };
    let cfg = OutboundBurnConfig {
        preparation_id: "00000000-0000-4000-8000-000000000020".to_string(),
        treasury,
        operator,
        stellar_messenger: STELLAR_MESSENGER.to_string(),
        stellar_usdc_sac: STELLAR_USDC_SAC.to_string(),
        source_domain: STELLAR_TESTNET_DOMAIN,
        destination_domain: SEPOLIA_DOMAIN,
        min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
        vault: [0x11; 20],
        reference_deposit: [0x22; 20],
        expires_at: "2026-12-18T12:02:00Z".to_string(),
    };
    let first = prepare_burn_once(&intent, &cfg, 1_700_000_000, &[]).unwrap();
    let digest = first.digest;
    assert_eq!(lookup_burn(&digest, &[]), BurnLookup::NotSubmitted);

    let known = [RecordedBurn {
        digest,
        tx_hash: Some("0xorig".into()),
    }];
    assert_eq!(
        lookup_burn(&digest, &known),
        BurnLookup::Original {
            tx_hash: "0xorig".into()
        }
    );
    assert_eq!(
        prepare_burn_once(&intent, &cfg, 1_700_000_000, &known),
        Err(CctpError::SecondBurn)
    );

    let lost = [RecordedBurn {
        digest,
        tx_hash: None,
    }];
    assert_eq!(lookup_burn(&digest, &lost), BurnLookup::Unknown);
    assert_eq!(
        prepare_burn_once(&intent, &cfg, 1_700_000_000, &lost),
        Err(CctpError::SecondBurn)
    );

    let unrelated = [RecordedBurn {
        digest: [9u8; 32],
        tx_hash: Some("0xother".into()),
    }];
    assert!(prepare_burn_once(&intent, &cfg, 1_700_000_000, &unrelated).is_ok());
}

#[test]
fn f03_stale_or_missing_health_is_unknown_never_healthy() {
    use crate::{CircleRail, RouteHealth, CCTP_HEALTH_MAX_AGE_SECS};
    let now = 1_800_000_000u64;
    assert_eq!(
        CircleRail::route_health(Some((true, now)), now),
        RouteHealth::Healthy
    );
    assert_eq!(
        CircleRail::route_health(Some((false, now)), now),
        RouteHealth::Unhealthy
    );
    let edge = now - CCTP_HEALTH_MAX_AGE_SECS;
    assert_eq!(
        CircleRail::route_health(Some((true, edge)), now),
        RouteHealth::Healthy
    );
    assert_eq!(
        CircleRail::route_health(Some((true, edge - 1)), now),
        RouteHealth::Unknown
    );
    assert_eq!(
        CircleRail::route_health(Some((false, edge - 1)), now),
        RouteHealth::Unknown
    );
    assert_eq!(
        CircleRail::route_health(Some((true, now + 1)), now),
        RouteHealth::Unknown
    );
    assert_eq!(CircleRail::route_health(None, now), RouteHealth::Unknown);
}

#[test]
fn f03_capability_usable_needs_available_and_healthy_and_cctp_route_only() {
    use crate::{CircleRail, RouteHealth};
    let caps = CircleRail::capabilities_fixture();
    assert_eq!(caps.len(), 2);
    assert_ne!(caps[0].source, caps[1].source, "directions are distinct");
    for cap in &caps {
        // fixture routes are disabled until live evidence exists
        assert!(!CircleRail::usable(cap, RouteHealth::Healthy));
        let mut on = cap.clone();
        on.available = true;
        assert!(CircleRail::usable(&on, RouteHealth::Healthy));
        assert!(!CircleRail::usable(&on, RouteHealth::Unknown));
        assert!(!CircleRail::usable(&on, RouteHealth::Unhealthy));
        assert!(CircleRail::require_cctp_route(&cap.route).is_ok());
    }
    for route in [
        RouteId::OftStellarSepoliaOrblzV1,
        RouteId::ItsStellarSepoliaOrbaxV1,
    ] {
        assert_eq!(
            CircleRail::require_cctp_route(&route),
            Err(CctpError::UnsupportedRoute)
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
    let out = row("cctp-stellar-sepolia-usdc-v1");
    let max = crate::message::OUTBOUND_MAX_ATOMIC_STELLAR;
    assert!(out.contains(&format!("maximumAtomic: {max}\n")));
    assert!(out.contains("decimals:\n  - 7\n  - 6\n"));
    let back = row("cctp-sepolia-stellar-usdc-v1");
    let max = crate::message::INBOUND_MAX_ATOMIC_SEPOLIA;
    assert!(back.contains(&format!("maximumAtomic: {max}\n")));
    assert!(back.contains("decimals:\n  - 6\n  - 7\n"));
}
