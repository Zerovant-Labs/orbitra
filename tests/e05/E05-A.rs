use crate::command::{
    compute_native_cap_ceiling, decode_its_hub_transfer_payload, decode_stellar_strkey, dedup_key,
    derive_its_salt, encode_its_hub_transfer_payload, encode_stellar_strkey,
    evm_interchain_token_id, frozen_sepolia_gas_service, frozen_sepolia_gateway,
    frozen_sepolia_its, frozen_stellar_gas_service, frozen_stellar_gateway, frozen_stellar_its,
    frozen_stellar_xlm_sac, hex_encode_prefixed, interchain_token_id, keccak256,
    parse_canonical_amount, parse_command, parse_evm_address_hex, sha256,
    stellar_testnet_network_hash, validate_its_fee_and_quote_window, validate_trusted_chains,
    AxelarError, ItsCommand, ItsCommandExpectation, ItsFeeQuoteCheck, StellarAddressKind,
    AXELAR_SEPOLIA_CHAIN, AXELAR_STELLAR_CHAIN, HOST_A_SNAPSHOT_XLM_FEE_STROOPS, ORBAX_MAX_ATOMIC,
    ORBAX_MIN_ATOMIC, ORBAX_RUNTIME_ASSET_ID, STELLAR_GAS_SERVICE_ADDRESS, STELLAR_GATEWAY_ADDRESS,
    STELLAR_ITS_ADDRESS, STELLAR_NATIVE_ASSET_ID, STELLAR_XLM_SAC_ADDRESS,
};
use crate::{ItsPrepareFixtureParams, ItsQuoteFixtureParams, ItsRail};
use orbitra_rail_common::{
    Action, BoundIntent, ChainTransaction, DomainError, ErrorCode, EvidenceLevel, NetworkId,
    Outcome, QuoteRequest, RailV1, RouteId,
};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

const SAMPLE_TREASURY: &str = "CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ";
const ZERO_CONTRACT_TREASURY: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
const SAMPLE_PROPOSER: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const SAMPLE_BENEFICIARY: &str = "0x1212121212121212121212121212121212121212";
const OTHER_CONTRACT: &str = "CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY";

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
        Poll::Ready(out) => out,
        Poll::Pending => panic!("local stub future unexpectedly returned Pending"),
    }
}

fn sample_epoch() -> [u8; 32] {
    [0x42u8; 32]
}

fn sample_token_id() -> [u8; 32] {
    let salt = derive_its_salt(&sample_epoch());
    interchain_token_id(AXELAR_STELLAR_CHAIN, SAMPLE_TREASURY, &salt).unwrap()
}

fn sample_expectation() -> ItsCommandExpectation {
    let sender =
        decode_stellar_strkey(SAMPLE_TREASURY, Some(StellarAddressKind::Contract)).unwrap();
    let recipient = parse_evm_address_hex(SAMPLE_BENEFICIARY).unwrap();
    ItsCommandExpectation {
        token_id: sample_token_id(),
        sender: Some(sender),
        recipient: Some(recipient),
        amount: Some(1_000_000),
        native_cap: Some(980_427),
    }
}

fn sample_canonical_command() -> ItsCommand {
    let sender =
        decode_stellar_strkey(SAMPLE_TREASURY, Some(StellarAddressKind::Contract)).unwrap();
    let recipient = parse_evm_address_hex(SAMPLE_BENEFICIARY).unwrap();
    ItsCommand::new_canonical(
        [0x77u8; 32],
        "msg-stellar-sepolia-0001",
        sample_token_id(),
        sender,
        recipient,
        1_000_000,
        HOST_A_SNAPSHOT_XLM_FEE_STROOPS,
    )
    .unwrap()
}

#[test]
fn t_017_rejects_stale_wrong_case_chain_mismatched_token_spoofed_manager_and_untrusted_route() {
    let expected = sample_expectation();
    let base = sample_canonical_command();

    let encoded_ok = base.encode().unwrap();
    let parsed_ok = parse_command(&encoded_ok, &expected).unwrap();
    assert_eq!(parsed_ok, base);

    // Wrong-case destination chain "Ethereum-Sepolia" must reject without fallback
    let mut wrong_case_dst = base.clone();
    wrong_case_dst.destination_chain = "Ethereum-Sepolia".to_string();
    let err = parse_command(&wrong_case_dst.encode().unwrap(), &expected).unwrap_err();
    assert_eq!(err.error_code(), ErrorCode::UnsupportedRoute);
    assert!(matches!(err, AxelarError::UnsupportedChain(_)));

    // Unsupported destination chain "avalanche" / "arbitrum-sepolia"
    let mut other_dst = base.clone();
    other_dst.destination_chain = "avalanche".to_string();
    let err = parse_command(&other_dst.encode().unwrap(), &expected).unwrap_err();
    assert_eq!(err.error_code(), ErrorCode::UnsupportedRoute);

    // Stale source chain from prior Stellar testnet epoch
    let mut stale_src = base.clone();
    stale_src.source_chain = "stellar-2025-q4".to_string();
    let err = parse_command(&stale_src.encode().unwrap(), &expected).unwrap_err();
    assert_eq!(err.error_code(), ErrorCode::UnsupportedRoute);
    assert!(matches!(err, AxelarError::StaleChain(_)));

    // Wrong-case source chain
    let mut wrong_case_src = base.clone();
    wrong_case_src.source_chain = "Stellar-2026-q1-2".to_string();
    let err = parse_command(&wrong_case_src.encode().unwrap(), &expected).unwrap_err();
    assert_eq!(err.error_code(), ErrorCode::UnsupportedRoute);

    // Mismatched token ID
    let mut wrong_token = base.clone();
    wrong_token.token_id = [0x99u8; 32];
    let err = parse_command(&wrong_token.encode().unwrap(), &expected).unwrap_err();
    assert_eq!(err, AxelarError::TokenIdMismatch);
    assert_eq!(err.error_code(), ErrorCode::InvalidProof);

    // Zero token ID
    let mut zero_token = base.clone();
    zero_token.token_id = [0u8; 32];
    assert_eq!(
        parse_command(&zero_token.encode().unwrap(), &expected),
        Err(AxelarError::TokenIdMismatch)
    );

    // Spoofed manager type (1=MintBurnFrom, 2=LockUnlock, 4=MintBurn instead of 0=NativeInterchainToken)
    for bad_mgr in [1u8, 2, 3, 4] {
        let mut spoofed = base.clone();
        spoofed.manager_type = bad_mgr;
        let err = parse_command(&spoofed.encode().unwrap(), &expected).unwrap_err();
        assert_eq!(err.error_code(), ErrorCode::InvalidProof);
        assert!(matches!(err, AxelarError::SpoofedManager(_)));
    }

    // Untrusted Stellar ITS / Gateway / GasService / GasToken addresses
    let other_b32 =
        decode_stellar_strkey(OTHER_CONTRACT, Some(StellarAddressKind::Contract)).unwrap();
    let mut bad_its = base.clone();
    bad_its.source_its = other_b32;
    assert_eq!(
        parse_command(&bad_its.encode().unwrap(), &expected)
            .unwrap_err()
            .error_code(),
        ErrorCode::UnsupportedRoute
    );

    let mut bad_gw = base.clone();
    bad_gw.source_gateway = other_b32;
    assert_eq!(
        parse_command(&bad_gw.encode().unwrap(), &expected)
            .unwrap_err()
            .error_code(),
        ErrorCode::UnsupportedRoute
    );

    let mut bad_gas = base.clone();
    bad_gas.source_gas_service = other_b32;
    assert_eq!(
        parse_command(&bad_gas.encode().unwrap(), &expected)
            .unwrap_err()
            .error_code(),
        ErrorCode::UnsupportedRoute
    );

    let mut bad_gas_token = base.clone();
    bad_gas_token.gas_token = other_b32;
    assert_eq!(
        parse_command(&bad_gas_token.encode().unwrap(), &expected)
            .unwrap_err()
            .error_code(),
        ErrorCode::UnsupportedRoute
    );

    // Untrusted Sepolia ITS / Gateway / GasService addresses
    let mut bad_dst_its = base.clone();
    bad_dst_its.destination_its = [0xaa; 20];
    assert_eq!(
        parse_command(&bad_dst_its.encode().unwrap(), &expected)
            .unwrap_err()
            .error_code(),
        ErrorCode::UnsupportedRoute
    );

    let mut bad_dst_gw = base.clone();
    bad_dst_gw.destination_gateway = [0xbb; 20];
    assert_eq!(
        parse_command(&bad_dst_gw.encode().unwrap(), &expected)
            .unwrap_err()
            .error_code(),
        ErrorCode::UnsupportedRoute
    );

    let mut bad_dst_gas = base.clone();
    bad_dst_gas.destination_gas_service = [0xcc; 20];
    assert_eq!(
        parse_command(&bad_dst_gas.encode().unwrap(), &expected)
            .unwrap_err()
            .error_code(),
        ErrorCode::UnsupportedRoute
    );

    // Precision mismatch (must be 6 decimals on both sides)
    let mut bad_dec = base.clone();
    bad_dec.source_decimals = 7;
    assert_eq!(
        parse_command(&bad_dec.encode().unwrap(), &expected),
        Err(AxelarError::PrecisionMismatch)
    );

    let mut bad_dst_dec = base.clone();
    bad_dst_dec.destination_decimals = 18;
    assert_eq!(
        parse_command(&bad_dst_dec.encode().unwrap(), &expected),
        Err(AxelarError::PrecisionMismatch)
    );

    // Arbitrary calldata rejected (no general GMP execute in H)
    let mut with_data = base.clone();
    with_data.data = vec![0xde, 0xad, 0xbe, 0xef];
    let err = parse_command(&with_data.encode().unwrap(), &expected).unwrap_err();
    assert_eq!(err, AxelarError::ArbitraryDataForbidden);
    assert_eq!(err.error_code(), ErrorCode::PolicyDenied);

    // Out-of-range amounts rejected (min 1, max 1_000_000)
    let mut zero_amt = base.clone();
    zero_amt.amount = 0;
    assert!(matches!(
        parse_command(&zero_amt.encode().unwrap(), &expected),
        Err(AxelarError::AmountOutOfRange {
            amount: 0,
            min: ORBAX_MIN_ATOMIC,
            max: ORBAX_MAX_ATOMIC,
        })
    ));

    let mut over_amt = base.clone();
    over_amt.amount = 1_000_001;
    assert!(matches!(
        parse_command(&over_amt.encode().unwrap(), &expected),
        Err(AxelarError::AmountOutOfRange {
            amount: 1_000_001,
            min: ORBAX_MIN_ATOMIC,
            max: ORBAX_MAX_ATOMIC,
        })
    ));

    // Trailing bytes rejected
    let mut trailing = encoded_ok.clone();
    trailing.push(0x00);
    assert!(matches!(
        parse_command(&trailing, &expected),
        Err(AxelarError::MalformedCommand(_))
    ));

    // All-zero contract sender rejected
    let zero_sender =
        decode_stellar_strkey(ZERO_CONTRACT_TREASURY, Some(StellarAddressKind::Contract)).unwrap();
    let mut zero_sender_cmd = base.clone();
    zero_sender_cmd.sender = zero_sender;
    assert!(matches!(
        parse_command(&zero_sender_cmd.encode().unwrap(), &expected),
        Err(AxelarError::InvalidAddress(_))
    ));
}

#[test]
fn derive_its_salt_and_interchain_token_id_match_pinned_specs() {
    let epoch = sample_epoch();
    let salt = derive_its_salt(&epoch);

    let mut expected_preimage = Vec::from(b"ORBITRA/ITS/1".as_slice());
    expected_preimage.extend_from_slice(&epoch);
    assert_eq!(expected_preimage.len(), 45);
    assert_eq!(salt, sha256(&expected_preimage));

    let id1 = interchain_token_id(AXELAR_STELLAR_CHAIN, SAMPLE_TREASURY, &salt).unwrap();
    let id2 = interchain_token_id(AXELAR_STELLAR_CHAIN, SAMPLE_PROPOSER, &salt).unwrap();
    assert_ne!(id1, id2);
    assert_ne!(id1, [0u8; 32]);

    // Reject wrong case / stale chain / invalid StrKey / zero salt
    assert!(matches!(
        interchain_token_id("stellar-2025-q4", SAMPLE_TREASURY, &salt),
        Err(AxelarError::StaleChain(_))
    ));
    assert!(matches!(
        interchain_token_id("Stellar-2026-q1-2", SAMPLE_TREASURY, &salt),
        Err(AxelarError::StaleChain(_))
    ));
    assert!(matches!(
        interchain_token_id(AXELAR_SEPOLIA_CHAIN, SAMPLE_TREASURY, &salt),
        Err(AxelarError::UnsupportedChain(_))
    ));
    assert!(matches!(
        interchain_token_id(AXELAR_STELLAR_CHAIN, "BADKEY", &salt),
        Err(AxelarError::InvalidStrKey(_))
    ));
    assert!(matches!(
        interchain_token_id(AXELAR_STELLAR_CHAIN, SAMPLE_TREASURY, &[0u8; 32]),
        Err(AxelarError::InvalidProof(_))
    ));

    // EVM interchainTokenId(address, bytes32) matches Solidity abi.encode(PREFIX, sender, salt)
    let evm_sender = parse_evm_address_hex(SAMPLE_BENEFICIARY).unwrap();
    let evm_id = evm_interchain_token_id(evm_sender, &salt).unwrap();
    let prefix = keccak256(b"its-interchain-token-id");
    let mut abi = [0u8; 96];
    abi[0..32].copy_from_slice(&prefix);
    abi[44..64].copy_from_slice(&evm_sender);
    abi[64..96].copy_from_slice(&salt);
    assert_eq!(evm_id, keccak256(&abi));

    assert!(validate_trusted_chains(AXELAR_STELLAR_CHAIN, AXELAR_SEPOLIA_CHAIN).is_ok());
    assert!(validate_trusted_chains(AXELAR_STELLAR_CHAIN, "Ethereum-Sepolia").is_err());
}

#[test]
fn quote_window_120s_limits_and_native_fee_ceiling_enforced() {
    let req = QuoteRequest {
        treasury_id: "00000000-0000-4000-8000-000000000001".to_string(),
        account_id: "00000000-0000-4000-8000-000000000002".to_string(),
        route: RouteId::ItsStellarSepoliaOrbaxV1,
        asset: ORBAX_RUNTIME_ASSET_ID.to_string(),
        gross: "1000000".to_string(),
        beneficiary: SAMPLE_BENEFICIARY.to_string(),
        action: Action::Transfer,
    };
    let params = ItsQuoteFixtureParams {
        quote_id: "00000000-0000-4000-8000-000000000010".to_string(),
        org_id: "00000000-0000-4000-8000-000000000011".to_string(),
        destination_asset: ORBAX_RUNTIME_ASSET_ID.to_string(),
        quoted_xlm_stroops: HOST_A_SNAPSHOT_XLM_FEE_STROOPS,
        policy_native_cap: Some(2_000_000),
        policy_fee_cap: Some(0),
        policy_minimum: Some(1_000_000),
        quoted_at: "2026-12-18T12:00:00Z".to_string(),
        expires_at: "2026-12-18T12:02:00Z".to_string(),
        now: "2026-12-18T12:01:00Z".to_string(),
    };
    let quote = ItsRail::quote_fixture(&req, &params).unwrap();
    assert_eq!(quote.fee, "0");
    assert_eq!(quote.fee_cap, "0");
    assert_eq!(quote.minimum, "1000000");
    assert_eq!(quote.native_asset, STELLAR_NATIVE_ASSET_ID);
    // ceil(817_022 * 120 / 100) = ceil(98042640 / 100) = 980_427
    assert_eq!(quote.native_cap, "980427");
    assert_eq!(
        compute_native_cap_ceiling(HOST_A_SNAPSHOT_XLM_FEE_STROOPS, None).unwrap(),
        980_427
    );
    assert!(quote.snapshot.starts_with("0x") && quote.snapshot.len() == 66);

    // Reject expired quote (now == expires_at)
    let mut expired = params.clone();
    expired.now = "2026-12-18T12:02:00Z".to_string();
    assert!(matches!(
        ItsRail::quote_fixture(&req, &expired),
        Err(AxelarError::StaleQuote(_))
    ));

    // Reject quote window != 120s
    let mut bad_window = params.clone();
    bad_window.expires_at = "2026-12-18T12:02:01Z".to_string();
    assert_eq!(
        ItsRail::quote_fixture(&req, &bad_window),
        Err(AxelarError::InvalidQuoteWindow(121))
    );

    // Reject out-of-range gross (0 or > 1_000_000) and non-canonical formats
    let mut over_req = req.clone();
    over_req.gross = "1000001".to_string();
    assert!(matches!(
        ItsRail::validate_quote_request(&over_req),
        Err(AxelarError::AmountOutOfRange {
            amount: 1_000_001,
            ..
        })
    ));

    assert_eq!(parse_canonical_amount("0").unwrap(), 0);
    assert_eq!(
        parse_canonical_amount("01"),
        Err(AxelarError::InvalidAmountFormat)
    );
    assert_eq!(
        parse_canonical_amount("1.0"),
        Err(AxelarError::InvalidAmountFormat)
    );

    // Reject native_cap below quoted XLM fee or above 120% ceiling
    assert!(matches!(
        validate_its_fee_and_quote_window(&ItsFeeQuoteCheck {
            gross: 1_000_000,
            token_fee: 0,
            token_fee_cap: 0,
            minimum: 1_000_000,
            quoted_xlm_stroops: HOST_A_SNAPSHOT_XLM_FEE_STROOPS,
            native_cap: 817_021,
            policy_native_cap: Some(2_000_000),
            quoted_at_rfc3339: "2026-12-18T12:00:00Z",
            expires_at_rfc3339: "2026-12-18T12:02:00Z",
            now_rfc3339: "2026-12-18T12:01:00Z",
        }),
        Err(AxelarError::NativeCapTooLow { .. })
    ));
    assert!(matches!(
        validate_its_fee_and_quote_window(&ItsFeeQuoteCheck {
            gross: 1_000_000,
            token_fee: 0,
            token_fee_cap: 0,
            minimum: 1_000_000,
            quoted_xlm_stroops: HOST_A_SNAPSHOT_XLM_FEE_STROOPS,
            native_cap: 980_428,
            policy_native_cap: Some(2_000_000),
            quoted_at_rfc3339: "2026-12-18T12:00:00Z",
            expires_at_rfc3339: "2026-12-18T12:02:00Z",
            now_rfc3339: "2026-12-18T12:01:00Z",
        }),
        Err(AxelarError::NativeCapExceedsCeiling { .. })
    ));

    // Reject wrong route / action
    let mut wrong_route = req.clone();
    wrong_route.route = RouteId::CctpStellarSepoliaUsdcV1;
    assert!(matches!(
        ItsRail::validate_quote_request(&wrong_route),
        Err(AxelarError::UnsupportedRoute(_))
    ));
    let mut wrong_action = req.clone();
    wrong_action.action = Action::ReferenceDeposit;
    assert!(matches!(
        ItsRail::validate_quote_request(&wrong_action),
        Err(AxelarError::UnsupportedRoute(_))
    ));
}

#[test]
fn its_rail_local_capabilities_and_fail_closed_stubs() {
    let caps = block_on_ready(ItsRail.capabilities()).unwrap();
    assert_eq!(caps.len(), 1);
    let cap = &caps[0];
    assert_eq!(cap.route, RouteId::ItsStellarSepoliaOrbaxV1);
    assert_eq!(cap.source, NetworkId::StellarTestnet);
    assert_eq!(cap.destination, NetworkId::Eip15511155111);
    assert_eq!(cap.asset, ORBAX_RUNTIME_ASSET_ID);
    assert_eq!(cap.destination_asset, ORBAX_RUNTIME_ASSET_ID);
    assert_eq!(cap.actions, vec![Action::Transfer]);
    assert_eq!(cap.evidence, EvidenceLevel::Unverified);
    assert!(!cap.available);

    let req = QuoteRequest {
        treasury_id: "00000000-0000-4000-8000-000000000001".to_string(),
        account_id: "00000000-0000-4000-8000-000000000002".to_string(),
        route: RouteId::ItsStellarSepoliaOrbaxV1,
        asset: ORBAX_RUNTIME_ASSET_ID.to_string(),
        gross: "1000000".to_string(),
        beneficiary: SAMPLE_BENEFICIARY.to_string(),
        action: Action::Transfer,
    };
    assert_eq!(
        block_on_ready(ItsRail.quote(req)),
        Err(DomainError::Unavailable)
    );

    let intent = BoundIntent {
        epoch: sample_epoch(),
        org: [0x01u8; 16],
        treasury: SAMPLE_TREASURY.to_string(),
        network_hash: stellar_testnet_network_hash(),
        version: 1,
        policy_hash: [0x02u8; 32],
        proposer: SAMPLE_PROPOSER.to_string(),
        grant_id: [0u8; 32],
        route: 4,
        chain_id: 11_155_111,
        source_asset: ORBAX_RUNTIME_ASSET_ID.to_string(),
        destination_asset: ORBAX_RUNTIME_ASSET_ID.to_string(),
        gross: 1_000_000,
        beneficiary: parse_evm_address_hex(SAMPLE_BENEFICIARY).unwrap(),
        action: 0,
        handler: [0u8; 20],
        minimum: 1_000_000,
        fee_cap: 0,
        native_cap: 980_427,
        quote_hash: [0x03u8; 32],
        nonce: [0x04u8; 32],
        deadline: 1_800_000_000,
    };
    let prepared_fixture = ItsRail::prepare_fixture(
        &intent,
        &ItsPrepareFixtureParams {
            token_id: sample_token_id(),
            command_id: [0x77u8; 32],
            message_id: "msg-01".to_string(),
            expected_epoch: sample_epoch(),
            expected_source_asset: ORBAX_RUNTIME_ASSET_ID.to_string(),
            expected_destination_asset: ORBAX_RUNTIME_ASSET_ID.to_string(),
            quoted_xlm_stroops: HOST_A_SNAPSHOT_XLM_FEE_STROOPS,
            policy_native_cap: Some(2_000_000),
            now_unix: 1_700_000_000,
        },
    )
    .unwrap();
    assert_ne!(prepared_fixture.digest, [0u8; 32]);
    assert!(!prepared_fixture.encoded_command.is_empty());
    assert!(!prepared_fixture.hub_payload.is_empty());

    assert_eq!(
        block_on_ready(ItsRail.prepare(intent)),
        Err(DomainError::Unavailable)
    );

    let dummy_tx = ChainTransaction {
        id: "00000000-0000-4000-8000-000000000001".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        network: NetworkId::StellarTestnet,
        tx_hash: "0x0000000000000000000000000000000000000000000000000000000000000001".to_string(),
        height: "6267333".to_string(),
        block_hash: "0x0000000000000000000000000000000000000000000000000000000000000002"
            .to_string(),
        result: Outcome::Confirmed,
        fee_asset: STELLAR_NATIVE_ASSET_ID.to_string(),
        fee: "817022".to_string(),
        observed_at: "2026-12-18T12:00:00Z".to_string(),
    };
    assert!(matches!(
        block_on_ready(ItsRail.observe(dummy_tx)),
        Err(DomainError::Unavailable)
    ));
}

#[test]
fn frozen_addresses_hub_payload_and_dedup_key_match_vectors() {
    for strkey in [
        STELLAR_ITS_ADDRESS,
        STELLAR_GATEWAY_ADDRESS,
        STELLAR_GAS_SERVICE_ADDRESS,
        STELLAR_XLM_SAC_ADDRESS,
    ] {
        let raw = decode_stellar_strkey(strkey, Some(StellarAddressKind::Contract)).unwrap();
        let reencoded = encode_stellar_strkey(StellarAddressKind::Contract, &raw);
        assert_eq!(reencoded, strkey);
    }
    assert_ne!(frozen_stellar_its().unwrap(), [0u8; 32]);
    assert_ne!(frozen_stellar_gateway().unwrap(), [0u8; 32]);
    assert_ne!(frozen_stellar_gas_service().unwrap(), [0u8; 32]);
    assert_ne!(frozen_stellar_xlm_sac().unwrap(), [0u8; 32]);
    assert_eq!(
        hex_encode_prefixed(&frozen_sepolia_its().unwrap()),
        "0xb5fb4be02232b1bba4dc8f81dc24c26980de9e3c"
    );
    assert_eq!(
        hex_encode_prefixed(&frozen_sepolia_gateway().unwrap()),
        "0xe432150cce91c13a887f7d836923d5597add8e31"
    );
    assert_eq!(
        hex_encode_prefixed(&frozen_sepolia_gas_service().unwrap()),
        "0xbe406f0189a0b4cf3a05c286473d23791dd44cc6"
    );

    // Keccak-256 empty vector check (official Keccak-256("", not SHA3-256))
    assert_eq!(
        hex_encode_prefixed(&keccak256(b"")),
        "0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
    );
    assert_eq!(
        hex_encode_prefixed(&sha256(b"abc")),
        "0xba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let sender =
        decode_stellar_strkey(SAMPLE_TREASURY, Some(StellarAddressKind::Contract)).unwrap();
    let recipient = parse_evm_address_hex(SAMPLE_BENEFICIARY).unwrap();
    let token_id = sample_token_id();
    let abi_payload =
        encode_its_hub_transfer_payload(&token_id, &sender, &recipient, 1_000_000, &[]).unwrap();
    let decoded = decode_its_hub_transfer_payload(&abi_payload).unwrap();
    assert_eq!(decoded.message_type, 0);
    assert_eq!(decoded.token_id, token_id);
    assert_eq!(decoded.source_address, sender);
    assert_eq!(decoded.destination_address, recipient);
    assert_eq!(decoded.amount, 1_000_000);
    assert!(decoded.data.is_empty());

    // Reject non-zero messageType in Hub payload
    let mut bad_type = abi_payload.clone();
    bad_type[31] = 1;
    assert!(matches!(
        decode_its_hub_transfer_payload(&bad_type),
        Err(AxelarError::UnsupportedRoute(_))
    ));

    // Dedup key depends on source_chain + message_id + command_id
    let k1 = dedup_key(AXELAR_STELLAR_CHAIN, "msg-1", &[0x11u8; 32]).unwrap();
    let k2 = dedup_key(AXELAR_STELLAR_CHAIN, "msg-2", &[0x11u8; 32]).unwrap();
    let k3 = dedup_key(AXELAR_STELLAR_CHAIN, "msg-1", &[0x22u8; 32]).unwrap();
    assert_ne!(k1, k2);
    assert_ne!(k1, k3);
}

// F05: bound ITS observation (registered ORBAX token, epoch, ITS payload, minted token).
mod f05_bound_observation {
    use super::*;
    use crate::observe::{
        observe_its_bound, parse_axelar_gmp_fixture_json, AxelarGmpFixture, ItsBinding,
        ItsDestinationReceivedEvent, ItsObservationContext, ItsObservationResult, ItsSourceEvent,
    };
    use crate::registration::ManagerVerificationReport;
    use orbitra_rail_common::RailFact;

    const MSG_ID: &str = "txhash-7-0";
    const SEPOLIA_TOKEN: [u8; 20] = [0x5au8; 20];

    fn hex32(b: &[u8; 32]) -> String {
        hex_encode_prefixed(b)
    }

    fn report() -> ManagerVerificationReport {
        ManagerVerificationReport {
            token_id: sample_token_id(),
            salt: derive_its_salt(&sample_epoch()),
            stellar_token: [1u8; 32],
            stellar_manager: [2u8; 32],
            sepolia_token: SEPOLIA_TOKEN,
            sepolia_manager: [3u8; 20],
        }
    }

    fn ctx() -> ItsObservationContext {
        ItsObservationContext {
            org_id: "org-1".into(),
            treasury_id: "trs-1".into(),
            intent_id: "int-1".into(),
            observed_at: "2026-12-17T00:10:00Z".into(),
        }
    }

    fn src_for(token: [u8; 32], with_payload: bool) -> ItsSourceEvent {
        let cmd = crate::observe::compute_command_id(AXELAR_STELLAR_CHAIN, MSG_ID);
        let recipient = parse_evm_address_hex(SAMPLE_BENEFICIARY).unwrap();
        let hub =
            encode_its_hub_transfer_payload(&token, &[7u8; 32], &recipient, 100_000, &[]).unwrap();
        ItsSourceEvent {
            source_chain: AXELAR_STELLAR_CHAIN.into(),
            destination_chain: AXELAR_SEPOLIA_CHAIN.into(),
            message_id: MSG_ID.into(),
            command_id: hex32(&cmd),
            token_id: hex32(&token),
            tx_hash: "0xsrc".into(),
            height: "55".into(),
            block_hash: "0xblk".into(),
            payload_hash: hex32(&[0x77u8; 32]),
            recipient: SAMPLE_BENEFICIARY.into(),
            amount: "100000".into(),
            fee: "817022".into(),
            observed_at: "2026-12-17T00:09:00Z".into(),
            hub_payload: with_payload.then_some(hub),
        }
    }

    fn recv_for(token: [u8; 32]) -> ItsDestinationReceivedEvent {
        let cmd = crate::observe::compute_command_id(AXELAR_STELLAR_CHAIN, MSG_ID);
        ItsDestinationReceivedEvent {
            command_id: hex32(&cmd),
            token_id: hex32(&token),
            network: NetworkId::Eip15511155111,
            tx_hash: "0xdst".into(),
            payload_hash: hex32(&[0x77u8; 32]),
            recipient: SAMPLE_BENEFICIARY.into(),
            amount_received: "100000".into(),
            fee: "0".into(),
            observed_at: "2026-12-17T00:09:40Z".into(),
        }
    }

    fn gmp(src: &str, dst: &str, status: &str) -> AxelarGmpFixture {
        let cmd = hex32(&crate::observe::compute_command_id(src, MSG_ID));
        let json = format!(
            r#"{{"sourceChain":"{src}","destinationChain":"{dst}","messageId":"{MSG_ID}","commandId":"{cmd}","payloadHash":"{}","status":"{status}"}}"#,
            hex32(&[0x77u8; 32])
        );
        parse_axelar_gmp_fixture_json(&json).unwrap()
    }

    fn run(
        src: &ItsSourceEvent,
        g: &AxelarGmpFixture,
        recv: Option<&ItsDestinationReceivedEvent>,
        recv_token: Option<[u8; 20]>,
        epoch: [u8; 32],
    ) -> ItsObservationResult {
        let rep = report();
        observe_its_bound(
            &ctx(),
            src,
            g,
            recv,
            recv_token,
            &ItsBinding {
                report: &rep,
                epoch,
            },
        )
        .unwrap()
    }

    fn assert_rejected(res: &ItsObservationResult, code: &str) {
        assert_eq!(res.dispute_code, Some(code), "{code}");
        assert!(res.disputed);
        assert!(!res.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
    }

    fn ok_gmp(status: &str) -> AxelarGmpFixture {
        gmp(AXELAR_STELLAR_CHAIN, AXELAR_SEPOLIA_CHAIN, status)
    }

    #[test]
    fn f05_registered_token_manager_epoch_and_mint_are_accepted() {
        let t = sample_token_id();
        let res = run(
            &src_for(t, true),
            &ok_gmp("executed"),
            Some(&recv_for(t)),
            Some(SEPOLIA_TOKEN),
            sample_epoch(),
        );
        assert!(!res.disputed);
        assert!(res.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
    }

    #[test]
    fn f05_usdc_or_any_unregistered_token_id_is_rejected() {
        let usdc_like = [0x99u8; 32];
        let res = run(
            &src_for(usdc_like, true),
            &ok_gmp("executed"),
            Some(&recv_for(usdc_like)),
            Some(SEPOLIA_TOKEN),
            sample_epoch(),
        );
        assert_rejected(&res, "AXELAR_TOKEN_ID_MISMATCH");
    }

    #[test]
    fn f05_stale_or_zero_epoch_is_rejected() {
        let t = sample_token_id();
        for epoch in [[0x43u8; 32], [0u8; 32]] {
            let res = run(
                &src_for(t, true),
                &ok_gmp("executed"),
                Some(&recv_for(t)),
                Some(SEPOLIA_TOKEN),
                epoch,
            );
            assert_rejected(&res, "AXELAR_STALE_EPOCH");
        }
    }

    #[test]
    fn f05_gmp_status_alone_is_not_an_its_transfer() {
        let t = sample_token_id();
        for status in ["approved", "executed"] {
            let res = run(
                &src_for(t, false),
                &ok_gmp(status),
                Some(&recv_for(t)),
                Some(SEPOLIA_TOKEN),
                sample_epoch(),
            );
            assert_rejected(&res, "AXELAR_MESSAGE_ONLY_PROOF");
        }
    }

    #[test]
    fn f05_wrong_or_missing_minted_token_is_rejected() {
        let t = sample_token_id();
        for tok in [Some([0x01u8; 20]), None] {
            let res = run(
                &src_for(t, true),
                &ok_gmp("executed"),
                Some(&recv_for(t)),
                tok,
                sample_epoch(),
            );
            assert_rejected(&res, "AXELAR_MINT_MISMATCH");
        }
    }

    #[test]
    fn f05_reverse_direction_is_rejected() {
        let t = sample_token_id();
        let mut src = src_for(t, true);
        src.source_chain = AXELAR_SEPOLIA_CHAIN.into();
        src.destination_chain = AXELAR_STELLAR_CHAIN.into();
        let g = gmp(AXELAR_SEPOLIA_CHAIN, AXELAR_STELLAR_CHAIN, "executed");
        let res = run(
            &src,
            &g,
            Some(&recv_for(t)),
            Some(SEPOLIA_TOKEN),
            sample_epoch(),
        );
        assert_rejected(&res, "AXELAR_CHAIN_MISMATCH");
    }

    #[test]
    fn f05_gmp_error_never_credits_or_opens_recovery() {
        let t = sample_token_id();
        let res = run(
            &src_for(t, true),
            &ok_gmp("error"),
            None,
            None,
            sample_epoch(),
        );
        assert_rejected(&res, "AXELAR_GMP_ERROR");
        assert!(res.facts.iter().all(|f| matches!(
            f,
            RailFact::Source(_) | RailFact::Message(..) | RailFact::Dispute(_)
        )));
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
    let its = row("its-stellar-sepolia-orbax-v1");
    let max = crate::ORBAX_MAX_ATOMIC;
    assert!(its.contains(&format!("maximumAtomic: {max}\n")));
    let d = crate::ORBAX_DECIMALS;
    assert!(its.contains(&format!("decimals:\n  - {d}\n  - {d}\n")));
}
