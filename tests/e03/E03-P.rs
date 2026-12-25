use crate::message::{
    decode_stellar_strkey, encode_stellar_strkey, encode_v2, evm_to_bytes32, hex_encode_prefixed,
    sepolia_messenger_b32, sepolia_usdc_b32, sha256, stellar_forwarder_b32, stellar_messenger_b32,
    stellar_testnet_network_hash, stellar_usdc_sac_b32, BurnBody, C1InboundHook, CctpError,
    CctpV2Message, Orb1Hook, StellarAddressKind, C1_HOOK_LEN, ORB1_HOOK_LEN, SEPOLIA_CHAIN_ID,
    SEPOLIA_DOMAIN, SEPOLIA_MESSENGER, SEPOLIA_USDC_ASSET_ID, SEPOLIA_USDC_ERC20,
    STANDARD_MIN_FINALITY_THRESHOLD, STELLAR_FORWARDER, STELLAR_MESSENGER, STELLAR_TESTNET_DOMAIN,
    STELLAR_USDC_ASSET_ID, STELLAR_USDC_ISSUER, STELLAR_USDC_SAC,
};
use crate::prepare::{
    decode_deposit_for_burn_with_hook_calldata, decode_erc20_approve_calldata,
    decode_receive_cctp_calldata, encode_rail_cctp_config, funding_digest, intent_digest,
    keccak256, parse_rfc3339_utc_seconds, prepare_burn, prepare_funding, prepare_mint,
    FundingDigestParams, MintTarget, OutboundBurnConfig, PrepareFundingParams, PrepareMintParams,
    RailCctpContractConfig, DEPOSIT_FOR_BURN_WITH_HOOK_SELECTOR, ERC20_APPROVE_SELECTOR,
    RAIL_CCTP_CONFIG_LEN, RECEIVE_CCTP_SELECTOR, RECEIVE_MESSAGE_SELECTOR,
};
use orbitra_rail_common::{
    Action, BoundIntent, NetworkId, Outcome, Phase, ProviderMessage, Quote, RouteId,
};

fn sample_treasury() -> String {
    "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_string()
}

fn sample_operator() -> String {
    "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_string()
}

fn sample_eoa() -> String {
    "0x1212121212121212121212121212121212121212".to_string()
}

fn sample_vault() -> [u8; 20] {
    [0x11u8; 20]
}

fn sample_ref_deposit() -> [u8; 20] {
    [0x22u8; 20]
}

fn sample_inbound_quote() -> Quote {
    Quote {
        capacity: None,
        id: "00000000-0000-4000-8000-000000000001".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        treasury_id: "00000000-0000-4000-8000-000000000001".to_string(),
        account_id: "00000000-0000-4000-8000-000000000001".to_string(),
        route: RouteId::CctpSepoliaStellarUsdcV1,
        asset: SEPOLIA_USDC_ASSET_ID.to_string(),
        gross: "3000000".to_string(),
        beneficiary: sample_treasury(),
        action: Action::Transfer,
        destination_asset: STELLAR_USDC_ASSET_ID.to_string(),
        fee: "5000".to_string(),
        fee_cap: "6000".to_string(),
        native_asset: "eip155:11155111/native/ETH".to_string(),
        native_cap: "1000000000000000".to_string(),
        minimum: "29940000".to_string(),
        expires_at: "2026-12-18T12:02:00Z".to_string(),
        snapshot: "0x0000000000000000000000000000000000000000000000000000000000000001".to_string(),
    }
}

fn sample_funding_params() -> PrepareFundingParams {
    PrepareFundingParams {
        preparation_id: "00000000-0000-4000-8000-000000000010".to_string(),
        allowance_preparation_id: "00000000-0000-4000-8000-000000000011".to_string(),
        epoch: [0x01u8; 32],
        org: [0x02u8; 16],
        source_eoa: sample_eoa(),
        nonce: [0x09u8; 32],
        current_allowance: 0,
        sepolia_messenger: SEPOLIA_MESSENGER.to_string(),
        stellar_forwarder: STELLAR_FORWARDER.to_string(),
        min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
        now_unix: parse_rfc3339_utc_seconds("2026-12-18T12:00:00Z").unwrap(),
        expires_at: "2026-12-18T12:02:00Z".to_string(),
    }
}

fn sample_outbound_intent() -> BoundIntent {
    BoundIntent {
        epoch: [0x01u8; 32],
        org: [0x02u8; 16],
        treasury: sample_treasury(),
        network_hash: stellar_testnet_network_hash(),
        version: 1,
        policy_hash: [0x03u8; 32],
        proposer: sample_operator(),
        grant_id: [0u8; 32],
        route: 1,
        chain_id: SEPOLIA_CHAIN_ID,
        source_asset: STELLAR_USDC_ASSET_ID.to_string(),
        destination_asset: SEPOLIA_USDC_ASSET_ID.to_string(),
        gross: 10_000_000,
        beneficiary: [0x12u8; 20],
        action: 1,
        handler: sample_ref_deposit(),
        minimum: 994_000,
        fee_cap: 60_000,
        native_cap: 5_000_000,
        quote_hash: [0x04u8; 32],
        nonce: [0x05u8; 32],
        deadline: 1_800_000_000,
    }
}

fn sample_outbound_cfg() -> OutboundBurnConfig {
    OutboundBurnConfig {
        preparation_id: "00000000-0000-4000-8000-000000000020".to_string(),
        treasury: sample_treasury(),
        operator: sample_operator(),
        stellar_messenger: STELLAR_MESSENGER.to_string(),
        stellar_usdc_sac: STELLAR_USDC_SAC.to_string(),
        source_domain: STELLAR_TESTNET_DOMAIN,
        destination_domain: SEPOLIA_DOMAIN,
        min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
        vault: sample_vault(),
        reference_deposit: sample_ref_deposit(),
        expires_at: "2026-12-18T12:02:00Z".to_string(),
    }
}

#[test]
fn keccak256_and_evm_selectors_match_solidity_abi() {
    assert_eq!(
        hex_encode_prefixed(&keccak256(b"")),
        "0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
    );
    assert_eq!(
        &keccak256(b"approve(address,uint256)")[0..4],
        &ERC20_APPROVE_SELECTOR
    );
    assert_eq!(
        &keccak256(
            b"depositForBurnWithHook(uint256,uint32,bytes32,address,bytes32,uint256,uint32,bytes)"
        )[0..4],
        &DEPOSIT_FOR_BURN_WITH_HOOK_SELECTOR
    );
    assert_eq!(
        &keccak256(b"receiveCctp(bytes,bytes)")[0..4],
        &RECEIVE_CCTP_SELECTOR
    );
    assert_eq!(
        &keccak256(b"receiveMessage(bytes,bytes)")[0..4],
        &RECEIVE_MESSAGE_SELECTOR
    );
}

#[test]
fn t_012_prepare_funding_builds_c1_hook_exact_allowance_and_deposit_calldata() {
    let quote = sample_inbound_quote();
    let params = sample_funding_params();
    let bundle = prepare_funding(&quote, &params).unwrap();

    // Exact 88-byte C1 hook
    assert_eq!(bundle.c1_hook.len(), C1_HOOK_LEN);
    let c1 = C1InboundHook::decode(&bundle.c1_hook).unwrap();
    assert_eq!(c1.treasury, sample_treasury());

    // Exact forwarder bytes32 ID
    let forwarder_b32 = stellar_forwarder_b32().unwrap();
    assert_eq!(bundle.mint_recipient_b32, forwarder_b32);
    assert_eq!(bundle.destination_caller_b32, forwarder_b32);

    // Exact ERC-20 allowance calldata (never unlimited U256::MAX)
    let approve_raw = bundle.allowance_calldata.as_ref().unwrap();
    let decoded_approve = decode_erc20_approve_calldata(approve_raw).unwrap();
    assert_eq!(
        hex_encode_prefixed(&decoded_approve.spender),
        SEPOLIA_MESSENGER
    );
    assert_eq!(decoded_approve.amount, 3_000_000);
    assert!(bundle.allowance_prepared.is_some());

    // Exact depositForBurnWithHook ABI calldata
    let decoded_deposit =
        decode_deposit_for_burn_with_hook_calldata(&bundle.deposit_calldata).unwrap();
    assert_eq!(decoded_deposit.amount, 3_000_000);
    assert_eq!(decoded_deposit.destination_domain, 27);
    assert_eq!(decoded_deposit.mint_recipient, forwarder_b32);
    assert_eq!(
        hex_encode_prefixed(&decoded_deposit.burn_token),
        SEPOLIA_USDC_ERC20
    );
    assert_eq!(decoded_deposit.destination_caller, forwarder_b32);
    assert_eq!(decoded_deposit.max_fee, 6_000);
    assert_eq!(decoded_deposit.min_finality_threshold, 2000);
    assert_eq!(decoded_deposit.hook_data, bundle.c1_hook.to_vec());

    // Verify ORBITRA/FUND/1 digest matches standalone calculation
    let mut expected_quote_hash = [0u8; 32];
    expected_quote_hash[31] = 1;
    let expected_f_digest = funding_digest(&FundingDigestParams {
        epoch: params.epoch,
        org: params.org,
        source_eoa: [0x12u8; 20],
        nonce: params.nonce,
        treasury: sample_treasury(),
        amount: 3_000_000,
        fee_cap: 6_000,
        quote_hash: expected_quote_hash,
        deadline: parse_rfc3339_utc_seconds(&quote.expires_at).unwrap(),
    })
    .unwrap();
    assert_eq!(bundle.funding_digest, expected_f_digest);
    assert_eq!(
        bundle.deposit_prepared.digest,
        hex_encode_prefixed(&bundle.funding_digest)
    );
    assert_eq!(bundle.deposit_prepared.network, NetworkId::Eip15511155111);
    assert_eq!(bundle.deposit_prepared.phase, Phase::Dispatch);

    // When allowance already satisfies gross, no allowance transaction is emitted
    let mut exact_allow = params;
    exact_allow.current_allowance = 3_000_000;
    let no_allow_bundle = prepare_funding(&quote, &exact_allow).unwrap();
    assert!(no_allow_bundle.allowance_calldata.is_none());
    assert!(no_allow_bundle.allowance_prepared.is_none());
}

#[test]
fn t_012_rejects_wrong_forwarder_caller_stale_quote_fee_or_dust_before_burn() {
    let quote = sample_inbound_quote();
    let params = sample_funding_params();

    // 1. Wrong forwarder caller on inbound prepare_funding
    let mut wrong_fwd = params.clone();
    wrong_fwd.stellar_forwarder = sample_treasury();
    assert!(matches!(
        prepare_funding(&quote, &wrong_fwd),
        Err(CctpError::WrongDestinationCaller { .. })
    ));

    // 2. Wrong Sepolia messenger on inbound prepare_funding
    let mut wrong_msg = params.clone();
    wrong_msg.sepolia_messenger = "0x1111111111111111111111111111111111111111".to_string();
    assert!(matches!(
        prepare_funding(&quote, &wrong_msg),
        Err(CctpError::WrongMessenger { .. })
    ));

    // 3. Stale quote (now_unix >= quote.expires_at)
    let mut stale = params.clone();
    stale.now_unix = parse_rfc3339_utc_seconds(&quote.expires_at).unwrap();
    assert_eq!(prepare_funding(&quote, &stale), Err(CctpError::StaleQuote));

    // 4. Stale / insufficient fee cap or fee >= gross
    let mut bad_fee_cap = quote.clone();
    bad_fee_cap.fee_cap = "4000".to_string();
    assert!(matches!(
        prepare_funding(&bad_fee_cap, &params),
        Err(CctpError::FeeBelowRequired {
            provided: 4000,
            required: 5000
        })
    ));

    // 5. 7th-digit dust in inbound destination minimum
    let mut dust_min = quote.clone();
    dust_min.minimum = "29940001".to_string();
    assert_eq!(
        prepare_funding(&dust_min, &params),
        Err(CctpError::SeventhDigitDust(29_940_001))
    );

    // 6. G-address instead of C-address in inbound quote beneficiary
    let mut g_beneficiary = quote;
    g_beneficiary.beneficiary = STELLAR_USDC_ISSUER.to_string();
    assert!(matches!(
        prepare_funding(&g_beneficiary, &params),
        Err(CctpError::InvalidStrKey(_))
    ));

    // 7. Outbound prepare_burn rejections: dust, stale deadline, wrong messenger, domain swap
    let intent = sample_outbound_intent();
    let cfg = sample_outbound_cfg();
    let now = 1_700_000_000u64;

    let mut dust_intent = intent.clone();
    dust_intent.gross = 1_234_561;
    assert_eq!(
        prepare_burn(&dust_intent, &cfg, now),
        Err(CctpError::SeventhDigitDust(1_234_561))
    );

    assert_eq!(
        prepare_burn(&intent, &cfg, intent.deadline),
        Err(CctpError::StaleQuote)
    );

    let mut swapped_cfg = cfg.clone();
    swapped_cfg.source_domain = SEPOLIA_DOMAIN;
    swapped_cfg.destination_domain = STELLAR_TESTNET_DOMAIN;
    assert!(matches!(
        prepare_burn(&intent, &swapped_cfg, now),
        Err(CctpError::DomainSwap {
            source: 0,
            destination: 27
        })
    ));

    let mut wrong_messenger_cfg = cfg.clone();
    wrong_messenger_cfg.stellar_messenger = STELLAR_FORWARDER.to_string();
    assert!(matches!(
        prepare_burn(&intent, &wrong_messenger_cfg, now),
        Err(CctpError::WrongMessenger { .. })
    ));

    let mut wrong_handler = intent.clone();
    wrong_handler.handler = [0x99u8; 20];
    assert!(matches!(
        prepare_burn(&wrong_handler, &cfg, now),
        Err(CctpError::InvalidAddress(_))
    ));
}

#[test]
fn t_012_outbound_prepare_burn_and_mint_match_frozen_addresses_and_reject_bad_caller() {
    let intent = sample_outbound_intent();
    let cfg = sample_outbound_cfg();
    let now = 1_700_000_000u64;

    let burned = prepare_burn(&intent, &cfg, now).unwrap();
    assert_eq!(burned.gross_local, 10_000_000);
    assert_eq!(burned.gross_message, 1_000_000);
    assert_eq!(burned.fee_cap_local, 60_000);
    assert_eq!(burned.fee_cap_message, 6_000);
    assert_eq!(burned.min_finality_threshold, 2000);
    assert_eq!(burned.orb1_hook.len(), ORB1_HOOK_LEN);
    assert_eq!(burned.contract_config.len(), RAIL_CCTP_CONFIG_LEN);
    assert_eq!(burned.vault_b32, evm_to_bytes32(sample_vault()));

    let expected_digest = intent_digest(&intent).unwrap();
    assert_eq!(
        hex_encode_prefixed(&expected_digest),
        "0x1b9e417393670306ea788ca68daa47f636332764b25119764fd56a3cdc525b46"
    );
    assert_eq!(burned.digest, expected_digest);
    let hook = Orb1Hook::decode(&burned.orb1_hook).unwrap();
    assert_eq!(hook.digest, expected_digest);
    assert_eq!(hook.beneficiary, intent.beneficiary);
    assert_eq!(hook.reference_deposit, sample_ref_deposit());
    assert_eq!(hook.minimum, 994_000);

    // Config bytes match frozen contract layout
    let rebuilt_cfg = encode_rail_cctp_config(&RailCctpContractConfig {
        route_code: 1,
        source_domain: 27,
        destination_domain: 0,
        destination_chain_id: SEPOLIA_CHAIN_ID,
        min_finality_threshold: 2000,
        vault: sample_vault(),
        reference_deposit: sample_ref_deposit(),
        epoch: intent.epoch,
        network_hash: intent.network_hash,
        source_asset_hash: sha256(STELLAR_USDC_ASSET_ID.as_bytes()),
        destination_asset_hash: sha256(SEPOLIA_USDC_ASSET_ID.as_bytes()),
    })
    .unwrap();
    assert_eq!(burned.contract_config, rebuilt_cfg);

    // Build outbound attested V2 message and prepare OrbitraVault.receiveCctp calldata
    let treasury_b32 =
        decode_stellar_strkey(&sample_treasury(), Some(StellarAddressKind::Contract)).unwrap();
    let nonce = [0xabu8; 32];
    let body = BurnBody {
        version: 1,
        burn_token: stellar_usdc_sac_b32().unwrap(),
        mint_recipient: burned.vault_b32,
        amount: 1_000_000,
        message_sender: treasury_b32,
        max_fee: 6_000,
        fee_executed: 5_000,
        expiration_block: 0,
        hook_data: burned.orb1_hook.to_vec(),
    };
    let msg = CctpV2Message {
        version: 1,
        source_domain: STELLAR_TESTNET_DOMAIN,
        destination_domain: SEPOLIA_DOMAIN,
        nonce,
        sender: stellar_messenger_b32().unwrap(),
        recipient: sepolia_messenger_b32().unwrap(),
        destination_caller: burned.vault_b32,
        min_finality_threshold: 2000,
        finality_threshold_executed: 2000,
        message_body: body.encode().unwrap(),
        body,
    };
    let raw_msg = encode_v2(&msg).unwrap();
    let attestation = vec![0xcd; 65];
    let provider_msg = ProviderMessage {
        id: "00000000-0000-4000-8000-000000000030".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        intent_id: "00000000-0000-4000-8000-000000000001".to_string(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        source_tx_id: "00000000-0000-4000-8000-000000000031".to_string(),
        message_key: hex_encode_prefixed(&nonce),
        payload_hash: hex_encode_prefixed(&sha256(&raw_msg)),
        outcome: Outcome::Confirmed,
    };

    let mint = prepare_mint(
        &provider_msg,
        &PrepareMintParams {
            preparation_id: "00000000-0000-4000-8000-000000000032".to_string(),
            relayer: sample_eoa(),
            raw_message: raw_msg.clone(),
            attestation: attestation.clone(),
            target: MintTarget::OutboundSepoliaVault {
                vault: sample_vault(),
                expected_treasury: treasury_b32,
                expected_reference_deposit: Some(sample_ref_deposit()),
            },
            expires_at: "2026-12-18T12:02:00Z".to_string(),
        },
    )
    .unwrap();
    assert_eq!(mint.prepared.phase, Phase::Mint);
    assert_eq!(mint.prepared.network, NetworkId::Eip15511155111);
    let decoded_receive = decode_receive_cctp_calldata(&mint.calldata_or_payload).unwrap();
    assert_eq!(decoded_receive.message, raw_msg);
    assert_eq!(decoded_receive.attestation, attestation);

    // Reject wrong vault/caller in prepare_mint
    assert!(matches!(
        prepare_mint(
            &provider_msg,
            &PrepareMintParams {
                preparation_id: "00000000-0000-4000-8000-000000000033".to_string(),
                relayer: sample_eoa(),
                raw_message: raw_msg,
                attestation: attestation.clone(),
                target: MintTarget::OutboundSepoliaVault {
                    vault: [0x99u8; 20],
                    expected_treasury: treasury_b32,
                    expected_reference_deposit: Some(sample_ref_deposit()),
                },
                expires_at: "2026-12-18T12:02:00Z".to_string(),
            },
        ),
        Err(CctpError::WrongDestinationCaller { .. })
    ));

    // Verify inbound mint_and_forward payload & forwarder caller validation
    let forwarder_b32 = stellar_forwarder_b32().unwrap();
    let c1 = C1InboundHook::new(&sample_treasury()).unwrap();
    let in_body = BurnBody {
        version: 1,
        burn_token: sepolia_usdc_b32().unwrap(),
        mint_recipient: forwarder_b32,
        amount: 3_000_000,
        message_sender: evm_to_bytes32([0x12u8; 20]),
        max_fee: 6_000,
        fee_executed: 5_000,
        expiration_block: 100,
        hook_data: c1.encode().unwrap().to_vec(),
    };
    let in_nonce = [0xefu8; 32];
    let in_msg = CctpV2Message {
        version: 1,
        source_domain: SEPOLIA_DOMAIN,
        destination_domain: STELLAR_TESTNET_DOMAIN,
        nonce: in_nonce,
        sender: sepolia_messenger_b32().unwrap(),
        recipient: stellar_messenger_b32().unwrap(),
        destination_caller: forwarder_b32,
        min_finality_threshold: 2000,
        finality_threshold_executed: 2000,
        message_body: in_body.encode().unwrap(),
        body: in_body,
    };
    let in_raw = encode_v2(&in_msg).unwrap();
    let in_provider_msg = ProviderMessage {
        id: "00000000-0000-4000-8000-000000000040".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        intent_id: "00000000-0000-4000-8000-000000000001".to_string(),
        route: RouteId::CctpSepoliaStellarUsdcV1,
        source_tx_id: "00000000-0000-4000-8000-000000000041".to_string(),
        message_key: hex_encode_prefixed(&in_nonce),
        payload_hash: hex_encode_prefixed(&sha256(&in_raw)),
        outcome: Outcome::Confirmed,
    };

    let in_mint = prepare_mint(
        &in_provider_msg,
        &PrepareMintParams {
            preparation_id: "00000000-0000-4000-8000-000000000042".to_string(),
            relayer: sample_operator(),
            raw_message: in_raw.clone(),
            attestation: attestation.clone(),
            target: MintTarget::InboundStellarForwarder {
                forwarder: STELLAR_FORWARDER.to_string(),
                expected_treasury: sample_treasury(),
                expected_source_eoa: Some([0x12u8; 20]),
            },
            expires_at: "2026-12-18T12:02:00Z".to_string(),
        },
    )
    .unwrap();
    assert_eq!(in_mint.target_contract, STELLAR_FORWARDER);
    assert_eq!(in_mint.prepared.network, NetworkId::StellarTestnet);

    // Reject wrong forwarder on inbound prepare_mint
    let wrong_fwd_addr = encode_stellar_strkey(StellarAddressKind::Contract, &[0x55u8; 32]);
    assert!(matches!(
        prepare_mint(
            &in_provider_msg,
            &PrepareMintParams {
                preparation_id: "00000000-0000-4000-8000-000000000043".to_string(),
                relayer: sample_operator(),
                raw_message: in_raw,
                attestation,
                target: MintTarget::InboundStellarForwarder {
                    forwarder: wrong_fwd_addr,
                    expected_treasury: sample_treasury(),
                    expected_source_eoa: Some([0x12u8; 20]),
                },
                expires_at: "2026-12-18T12:02:00Z".to_string(),
            },
        ),
        Err(CctpError::WrongDestinationCaller { .. })
    ));
}

fn rail_with_dead_endpoints() -> crate::rpc::LiveCircleRail {
    // Unreachable local ports: a refetch can only report the route unavailable.
    crate::rpc::LiveCircleRail::new(crate::rpc::CctpRpcConfig {
        iris_base_url: "http://127.0.0.1:1".into(),
        soroban_rpc_url: "http://127.0.0.1:1".into(),
        retry_delays: vec![],
        vault_address: sample_vault(),
        reference_deposit_address: sample_ref_deposit(),
        ..crate::rpc::CctpRpcConfig::default()
    })
    .unwrap()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// Rail prepare must pass the health gate and the burn-once guard.
#[tokio::test]
async fn fix_rail_prepare_enforces_health_gate_and_burn_once() {
    use orbitra_rail_common::{DomainError, RailV1};
    let mut intent = sample_outbound_intent();
    intent.deadline = now_secs() + 3600;
    let rail = rail_with_dead_endpoints();

    // No probe, endpoints dead: refetch yields unavailable.
    assert!(matches!(
        rail.prepare(intent.clone()).await,
        Err(DomainError::Unavailable)
    ));
    // Unhealthy probe.
    rail.seed_probe(false, now_secs());
    assert!(matches!(
        rail.prepare(intent.clone()).await,
        Err(DomainError::Unavailable)
    ));
    // Healthy and fresh probe: prepares.
    rail.seed_probe(true, now_secs());
    assert!(rail.prepare(intent.clone()).await.is_ok());
    // Stale probe is refetched against dead endpoints: unavailable.
    rail.seed_probe(true, now_secs() - 10_000);
    assert!(matches!(
        rail.prepare(intent.clone()).await,
        Err(DomainError::Unavailable)
    ));
    // A recorded burn for the digest (even with lost response) blocks a second prepare.
    rail.seed_probe(true, now_secs());
    let digest = intent_digest(&intent).unwrap();
    rail.record_burn(digest, None);
    assert!(matches!(
        rail.prepare(intent.clone()).await,
        Err(DomainError::Unavailable)
    ));
    // Public prepare_burn_once agrees on the reason.
    let rec = [crate::prepare::RecordedBurn {
        digest,
        tx_hash: None,
    }];
    assert_eq!(
        crate::prepare::prepare_burn_once(
            &intent,
            &sample_outbound_cfg_at(&intent),
            now_secs(),
            &rec
        )
        .unwrap_err(),
        CctpError::SecondBurn
    );
}

fn sample_outbound_cfg_at(_i: &BoundIntent) -> OutboundBurnConfig {
    sample_outbound_cfg()
}

#[tokio::test]
async fn fix_rail_quote_rejects_non_cctp_route_without_network() {
    let rail = rail_with_dead_endpoints();
    let req = orbitra_rail_common::QuoteRequest {
        treasury_id: "t".into(),
        account_id: "a".into(),
        route: RouteId::OftStellarSepoliaOrblzV1,
        asset: STELLAR_USDC_ASSET_ID.into(),
        gross: "10000000".into(),
        beneficiary: "0x1212121212121212121212121212121212121212".into(),
        action: Action::ReferenceDeposit,
    };
    assert!(rail.quote_live(&req).await.is_err());
}
