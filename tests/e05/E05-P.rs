use crate::command::{
    derive_its_salt, interchain_token_id, keccak256, parse_evm_address_hex, parse_hex32_raw,
    sha256, stellar_testnet_network_hash, AxelarError, AXELAR_SEPOLIA_CHAIN, AXELAR_STELLAR_CHAIN,
    DEPLOYED_STELLAR_ITS_WASM_SHA256, ORBAX_DECIMALS, ORBAX_INITIAL_SUPPLY, ORBAX_RUNTIME_ASSET_ID,
    ORBAX_SYMBOL, SEPOLIA_ITS_ADDRESS, SEPOLIA_ITS_IMPL_ADDRESS, SEPOLIA_ITS_IMPL_CODE_SHA256,
    STELLAR_ITS_ADDRESS, STELLAR_XLM_SAC_ADDRESS,
};
use crate::registration::{
    abi_selector, build_soroban_rail_config, decode_abi_address, decode_abi_bool, decode_abi_u8,
    encode_decimals_call, encode_implementation_type_call, encode_interchain_token_address_call,
    encode_is_minter_call, encode_token_manager_address_call, encode_trusted_address_call,
    encode_valid_token_manager_address_call, verify_manager, verify_remote_registration,
    SepoliaItsRegistrationReadback, StellarItsRegistrationReadback, TokenRegistrationSpec,
    SOROBAN_RAIL_CONFIG_LEN,
};
use orbitra_rail_common::ErrorCode;

const DEPLOYER_ACCOUNT: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const STELLAR_ORBAX_TOKEN: &str = "CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ";
const STELLAR_ORBAX_MANAGER: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";
const UNEXPECTED_STELLAR_MINTER: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";
const OTHER_CONTRACT: &str = "CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY";
const SEPOLIA_ORBAX_TOKEN: &str = "0x1111111111111111111111111111111111111111";
const SEPOLIA_ORBAX_MANAGER: &str = "0x2222222222222222222222222222222222222222";
const UNEXPECTED_SEPOLIA_MINTER: &str = "0x3333333333333333333333333333333333333333";

fn valid_spec() -> TokenRegistrationSpec {
    TokenRegistrationSpec::for_local_fixture([0x42u8; 32], DEPLOYER_ACCOUNT).unwrap()
}

fn valid_stellar_readback(spec: &TokenRegistrationSpec) -> StellarItsRegistrationReadback {
    StellarItsRegistrationReadback {
        its_contract: STELLAR_ITS_ADDRESS.to_string(),
        its_wasm_sha256: parse_hex32_raw(DEPLOYED_STELLAR_ITS_WASM_SHA256).unwrap(),
        trusted_destination_chain: AXELAR_SEPOLIA_CHAIN.to_string(),
        is_trusted_chain: true,
        token_id: spec.expected_token_id,
        registered_token_address: STELLAR_ORBAX_TOKEN.to_string(),
        token_manager_address: STELLAR_ORBAX_MANAGER.to_string(),
        manager_type: 0,
        decimals: ORBAX_DECIMALS,
        initial_supply: ORBAX_INITIAL_SUPPLY,
        symbol: ORBAX_SYMBOL.to_string(),
        optional_minter: None,
        token_minters: vec![STELLAR_ORBAX_MANAGER.to_string()],
    }
}

fn valid_sepolia_readback(spec: &TokenRegistrationSpec) -> SepoliaItsRegistrationReadback {
    SepoliaItsRegistrationReadback {
        its_contract: SEPOLIA_ITS_ADDRESS.to_string(),
        its_implementation: SEPOLIA_ITS_IMPL_ADDRESS.to_string(),
        its_impl_code_sha256: parse_hex32_raw(SEPOLIA_ITS_IMPL_CODE_SHA256).unwrap(),
        trusted_source_chain: AXELAR_STELLAR_CHAIN.to_string(),
        trusted_address_value: "hub".to_string(),
        token_id: spec.expected_token_id,
        interchain_token_address: SEPOLIA_ORBAX_TOKEN.to_string(),
        token_manager_address: SEPOLIA_ORBAX_MANAGER.to_string(),
        manager_implementation_type: 0,
        decimals: ORBAX_DECIMALS as u8,
        symbol: ORBAX_SYMBOL.to_string(),
        extra_minters: Vec::new(),
        has_runtime_code: true,
    }
}

#[test]
fn t_018_unexpected_minter_and_wrong_registered_contract_disable_deployment() {
    let spec = valid_spec();
    let stellar = valid_stellar_readback(&spec);
    let sepolia = valid_sepolia_readback(&spec);

    let report = verify_manager(&stellar, &sepolia, &spec).unwrap();
    assert_eq!(report.token_id, spec.expected_token_id);
    let decision = verify_remote_registration(&stellar, &sepolia, &spec);
    assert!(decision.deployment_enabled);
    assert_eq!(decision.error_code, None);

    // 1. Optional minter on Stellar ORBAX -> disable deployment (INVALID_PROOF)
    let mut with_opt_minter = stellar.clone();
    with_opt_minter.optional_minter = Some(UNEXPECTED_STELLAR_MINTER.to_string());
    assert_eq!(
        verify_manager(&with_opt_minter, &sepolia, &spec),
        Err(AxelarError::UnexpectedMinter)
    );
    let d_opt = verify_remote_registration(&with_opt_minter, &sepolia, &spec);
    assert!(!d_opt.deployment_enabled);
    assert_eq!(d_opt.error_code, Some(ErrorCode::InvalidProof));

    // 2. Extra minter in Stellar token_minters list -> disable deployment
    let mut extra_stellar_minter = stellar.clone();
    extra_stellar_minter
        .token_minters
        .push(UNEXPECTED_STELLAR_MINTER.to_string());
    assert_eq!(
        verify_manager(&extra_stellar_minter, &sepolia, &spec),
        Err(AxelarError::UnexpectedMinter)
    );
    assert!(!verify_remote_registration(&extra_stellar_minter, &sepolia, &spec).deployment_enabled);

    // 3. Unexpected minter on Sepolia -> disable deployment
    let mut extra_sepolia_minter = sepolia.clone();
    extra_sepolia_minter
        .extra_minters
        .push(UNEXPECTED_SEPOLIA_MINTER.to_string());
    assert_eq!(
        verify_manager(&stellar, &extra_sepolia_minter, &spec),
        Err(AxelarError::UnexpectedMinter)
    );
    let d_sep_minter = verify_remote_registration(&stellar, &extra_sepolia_minter, &spec);
    assert!(!d_sep_minter.deployment_enabled);
    assert_eq!(d_sep_minter.error_code, Some(ErrorCode::InvalidProof));

    // 4. Wrong registered Stellar ITS contract -> disable deployment
    let mut bad_stellar_its = stellar.clone();
    bad_stellar_its.its_contract = OTHER_CONTRACT.to_string();
    assert!(!verify_remote_registration(&bad_stellar_its, &sepolia, &spec).deployment_enabled);

    // 5. Wrong Sepolia ITS proxy or implementation contract -> disable deployment
    let mut bad_sepolia_its = sepolia.clone();
    bad_sepolia_its.its_contract = UNEXPECTED_SEPOLIA_MINTER.to_string();
    assert!(!verify_remote_registration(&stellar, &bad_sepolia_its, &spec).deployment_enabled);

    let mut bad_sepolia_impl = sepolia.clone();
    bad_sepolia_impl.its_implementation = UNEXPECTED_SEPOLIA_MINTER.to_string();
    assert!(!verify_remote_registration(&stellar, &bad_sepolia_impl, &spec).deployment_enabled);

    // 6. B03 WASM mismatch when registry match is required -> disable deployment (UNSUPPORTED_ROUTE)
    let mut strict_b03 = spec.clone();
    strict_b03.require_registry_wasm_match = true;
    let d_b03 = verify_remote_registration(&stellar, &sepolia, &strict_b03);
    assert!(!d_b03.deployment_enabled);
    assert_eq!(d_b03.error_code, Some(ErrorCode::UnsupportedRoute));

    // 7. Spoofed manager type != 0 on Stellar or Sepolia -> disable deployment
    let mut spoofed_stellar_mgr = stellar.clone();
    spoofed_stellar_mgr.manager_type = 4; // MintBurn instead of 0
    assert!(matches!(
        verify_manager(&spoofed_stellar_mgr, &sepolia, &spec),
        Err(AxelarError::SpoofedManager(_))
    ));
    assert!(!verify_remote_registration(&spoofed_stellar_mgr, &sepolia, &spec).deployment_enabled);

    let mut spoofed_sepolia_mgr = sepolia.clone();
    spoofed_sepolia_mgr.manager_implementation_type = 2; // LockUnlock instead of 0
    assert!(matches!(
        verify_manager(&stellar, &spoofed_sepolia_mgr, &spec),
        Err(AxelarError::SpoofedManager(_))
    ));
    assert!(!verify_remote_registration(&stellar, &spoofed_sepolia_mgr, &spec).deployment_enabled);

    // 8. Mismatched token ID on Sepolia -> disable deployment
    let mut mismatched_tid = sepolia.clone();
    mismatched_tid.token_id = [0x99u8; 32];
    assert_eq!(
        verify_manager(&stellar, &mismatched_tid, &spec),
        Err(AxelarError::TokenIdMismatch)
    );
    assert!(!verify_remote_registration(&stellar, &mismatched_tid, &spec).deployment_enabled);

    // 9. Wrong decimals / wrong initial supply / missing runtime code / untrusted chain -> disable deployment
    let mut bad_supply = stellar.clone();
    bad_supply.initial_supply = 100_000_001;
    assert!(!verify_remote_registration(&bad_supply, &sepolia, &spec).deployment_enabled);

    let mut bad_decimals = sepolia.clone();
    bad_decimals.decimals = 18;
    assert!(!verify_remote_registration(&stellar, &bad_decimals, &spec).deployment_enabled);

    let mut empty_code = sepolia.clone();
    empty_code.has_runtime_code = false;
    assert!(!verify_remote_registration(&stellar, &empty_code, &spec).deployment_enabled);

    let mut untrusted_chain = stellar.clone();
    untrusted_chain.is_trusted_chain = false;
    let d_untrusted = verify_remote_registration(&untrusted_chain, &sepolia, &spec);
    assert!(!d_untrusted.deployment_enabled);
    assert_eq!(d_untrusted.error_code, Some(ErrorCode::UnsupportedRoute));

    let mut wrong_hub = sepolia.clone();
    wrong_hub.trusted_address_value = "0x1234".to_string();
    assert!(!verify_remote_registration(&stellar, &wrong_hub, &spec).deployment_enabled);
}

#[test]
fn soroban_rail_config_builder_and_abi_readback_selectors() {
    let epoch = [0x42u8; 32];
    let salt = derive_its_salt(&epoch);
    let token_id = interchain_token_id(AXELAR_STELLAR_CHAIN, DEPLOYER_ACCOUNT, &salt).unwrap();

    let config = build_soroban_rail_config(
        epoch,
        token_id,
        ORBAX_RUNTIME_ASSET_ID,
        ORBAX_RUNTIME_ASSET_ID,
    )
    .unwrap();
    assert_eq!(config.len(), SOROBAN_RAIL_CONFIG_LEN);
    assert_eq!(&config[0..4], &1u32.to_be_bytes());
    assert_eq!(&config[4..8], &4u32.to_be_bytes());
    assert_eq!(&config[8..16], &11_155_111u64.to_be_bytes());
    assert_eq!(&config[16..20], &0u32.to_be_bytes());
    assert_eq!(&config[20..24], &6u32.to_be_bytes());
    assert_eq!(&config[24..56], &token_id);
    assert_eq!(&config[56..88], &salt);
    assert_eq!(&config[88..120], &epoch);
    assert_eq!(&config[120..152], &stellar_testnet_network_hash());
    assert_eq!(
        &config[152..184],
        &sha256(ORBAX_RUNTIME_ASSET_ID.as_bytes())
    );
    assert_eq!(
        &config[184..216],
        &sha256(ORBAX_RUNTIME_ASSET_ID.as_bytes())
    );
    assert_eq!(&config[216..272], STELLAR_XLM_SAC_ADDRESS.as_bytes());
    assert_eq!(&config[272..288], AXELAR_SEPOLIA_CHAIN.as_bytes());
    assert_eq!(&config[288..344], STELLAR_ITS_ADDRESS.as_bytes());

    // EVM ABI selector & calldata verification
    let sel_tok = abi_selector("interchainTokenAddress(bytes32)");
    assert_eq!(sel_tok, keccak256(b"interchainTokenAddress(bytes32)")[0..4]);
    let call_tok = encode_interchain_token_address_call(&token_id);
    assert_eq!(call_tok.len(), 36);
    assert_eq!(&call_tok[0..4], &sel_tok);
    assert_eq!(&call_tok[4..36], &token_id);

    let call_mgr = encode_token_manager_address_call(&token_id);
    assert_eq!(
        &call_mgr[0..4],
        &keccak256(b"tokenManagerAddress(bytes32)")[0..4]
    );

    let call_valid_mgr = encode_valid_token_manager_address_call(&token_id);
    assert_eq!(
        &call_valid_mgr[0..4],
        &keccak256(b"validTokenManagerAddress(bytes32)")[0..4]
    );

    assert_eq!(
        encode_implementation_type_call(),
        keccak256(b"implementationType()")[0..4]
    );
    assert_eq!(encode_decimals_call(), keccak256(b"decimals()")[0..4]);

    let minter_addr = parse_evm_address_hex(SEPOLIA_ORBAX_MANAGER).unwrap();
    let is_minter_call = encode_is_minter_call(&minter_addr);
    assert_eq!(
        &is_minter_call[0..4],
        &keccak256(b"isMinter(address)")[0..4]
    );
    assert_eq!(&is_minter_call[16..36], &minter_addr);

    let trusted_call = encode_trusted_address_call(AXELAR_STELLAR_CHAIN);
    assert_eq!(
        &trusted_call[0..4],
        &keccak256(b"trustedAddress(string)")[0..4]
    );
    assert_eq!(
        &trusted_call[4 + 64..4 + 64 + AXELAR_STELLAR_CHAIN.len()],
        AXELAR_STELLAR_CHAIN.as_bytes()
    );

    // ABI word decoders
    let mut addr_word = [0u8; 32];
    addr_word[12..32].copy_from_slice(&minter_addr);
    assert_eq!(decode_abi_address(&addr_word).unwrap(), minter_addr);
    addr_word[0] = 1;
    assert!(decode_abi_address(&addr_word).is_err());

    let mut dec_word = [0u8; 32];
    dec_word[31] = 6;
    assert_eq!(decode_abi_u8(&dec_word).unwrap(), 6);

    let mut bool_word = [0u8; 32];
    bool_word[31] = 1;
    assert!(decode_abi_bool(&bool_word).unwrap());
    bool_word[31] = 2;
    assert!(decode_abi_bool(&bool_word).is_err());

    // Negative config builder checks
    assert!(matches!(
        build_soroban_rail_config(
            [0u8; 32],
            token_id,
            ORBAX_RUNTIME_ASSET_ID,
            ORBAX_RUNTIME_ASSET_ID
        ),
        Err(AxelarError::InvalidProof(_))
    ));
    assert!(matches!(
        build_soroban_rail_config(
            epoch,
            [0u8; 32],
            ORBAX_RUNTIME_ASSET_ID,
            ORBAX_RUNTIME_ASSET_ID
        ),
        Err(AxelarError::TokenIdMismatch)
    ));
    assert!(matches!(
        build_soroban_rail_config(epoch, token_id, "", ORBAX_RUNTIME_ASSET_ID),
        Err(AxelarError::UnsupportedRoute(_))
    ));
}
