use crate::command::{
    checked_derive_its_salt, decode_stellar_strkey, frozen_sepolia_its, frozen_sepolia_its_impl,
    frozen_stellar_its, interchain_token_id, keccak256, parse_evm_address_hex, parse_hex32_raw,
    sha256, stellar_testnet_network_hash, validate_trusted_chains, AxelarError, StellarAddressKind,
    AXELAR_SEPOLIA_CHAIN, AXELAR_STELLAR_CHAIN, DEPLOYED_STELLAR_ITS_WASM_SHA256,
    NATIVE_MANAGER_TYPE, ORBAX_DECIMALS, ORBAX_INITIAL_SUPPLY, ORBAX_SYMBOL,
    REGISTRY_STELLAR_ITS_WASM_SHA256, ROUTE_CODE_ITS_OUT, SEPOLIA_CHAIN_ID,
    SEPOLIA_ITS_IMPL_CODE_SHA256, STELLAR_ITS_ADDRESS, STELLAR_XLM_SAC_ADDRESS,
};
use orbitra_rail_common::{ErrorCode, B32};

pub const SOROBAN_RAIL_CONFIG_VERSION: u32 = 1;
pub const SOROBAN_RAIL_CONFIG_LEN: usize = 344;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenRegistrationSpec {
    pub epoch: B32,
    pub deployer: String,
    pub salt: B32,
    pub expected_token_id: B32,
    pub enforce_derived_token_id: bool,
    pub approved_stellar_its_wasm_sha256: B32,
    pub require_registry_wasm_match: bool,
    pub expected_sepolia_impl_code_sha256: B32,
}

impl TokenRegistrationSpec {
    pub fn for_local_fixture(epoch: B32, deployer: impl Into<String>) -> Result<Self, AxelarError> {
        let deployer = deployer.into();
        let salt = checked_derive_its_salt(&epoch)?;
        let expected_token_id = interchain_token_id(AXELAR_STELLAR_CHAIN, &deployer, &salt)?;
        Ok(Self {
            epoch,
            deployer,
            salt,
            expected_token_id,
            enforce_derived_token_id: true,
            approved_stellar_its_wasm_sha256: parse_hex32_raw(DEPLOYED_STELLAR_ITS_WASM_SHA256)?,
            require_registry_wasm_match: false,
            expected_sepolia_impl_code_sha256: parse_hex32_raw(SEPOLIA_ITS_IMPL_CODE_SHA256)?,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StellarItsRegistrationReadback {
    pub its_contract: String,
    pub its_wasm_sha256: B32,
    pub trusted_destination_chain: String,
    pub is_trusted_chain: bool,
    pub token_id: B32,
    pub registered_token_address: String,
    pub token_manager_address: String,
    pub manager_type: u8,
    pub decimals: u32,
    pub initial_supply: i128,
    pub symbol: String,
    pub optional_minter: Option<String>,
    pub token_minters: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SepoliaItsRegistrationReadback {
    pub its_contract: String,
    pub its_implementation: String,
    pub its_impl_code_sha256: B32,
    pub trusted_source_chain: String,
    pub trusted_address_value: String,
    pub token_id: B32,
    pub interchain_token_address: String,
    pub token_manager_address: String,
    pub manager_implementation_type: u8,
    pub decimals: u8,
    pub symbol: String,
    pub extra_minters: Vec<String>,
    pub has_runtime_code: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManagerVerificationReport {
    pub token_id: B32,
    pub salt: B32,
    pub stellar_token: B32,
    pub stellar_manager: B32,
    pub sepolia_token: [u8; 20],
    pub sepolia_manager: [u8; 20],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteRegistrationDecision {
    pub deployment_enabled: bool,
    pub error_code: Option<ErrorCode>,
    pub reason: String,
    pub report: Option<ManagerVerificationReport>,
}

pub fn verify_manager(
    stellar: &StellarItsRegistrationReadback,
    sepolia: &SepoliaItsRegistrationReadback,
    spec: &TokenRegistrationSpec,
) -> Result<ManagerVerificationReport, AxelarError> {
    let expected_salt = checked_derive_its_salt(&spec.epoch)?;
    if spec.salt != expected_salt {
        return Err(AxelarError::InvalidProof(
            "registration salt does not match SHA-256('ORBITRA/ITS/1' || epoch)",
        ));
    }
    let _ = decode_stellar_strkey(&spec.deployer, None)?;

    if spec.expected_token_id == [0u8; 32] {
        return Err(AxelarError::TokenIdMismatch);
    }
    if spec.enforce_derived_token_id {
        let derived = interchain_token_id(AXELAR_STELLAR_CHAIN, &spec.deployer, &spec.salt)?;
        if derived != spec.expected_token_id {
            return Err(AxelarError::TokenIdMismatch);
        }
    }

    // Validate Stellar ITS contract address and WASM provenance
    let stellar_its =
        decode_stellar_strkey(&stellar.its_contract, Some(StellarAddressKind::Contract))?;
    if stellar_its != frozen_stellar_its()? {
        return Err(AxelarError::InvalidProof(
            "Stellar ITS contract does not match frozen CC7LAC4... address",
        ));
    }
    if stellar.its_wasm_sha256 != spec.approved_stellar_its_wasm_sha256 {
        return Err(AxelarError::DeploymentDisabled(
            "Stellar ITS WASM hash mismatch; deployment disabled pending review",
        ));
    }
    if spec.require_registry_wasm_match {
        let registry_hash = parse_hex32_raw(REGISTRY_STELLAR_ITS_WASM_SHA256)?;
        if stellar.its_wasm_sha256 != registry_hash {
            return Err(AxelarError::DeploymentDisabled(
                "B03 deployed Stellar ITS WASM differs from registry manifest 1.4.1",
            ));
        }
    }

    // Validate exact case-sensitive trusted chain configuration on both sides
    validate_trusted_chains(
        &sepolia.trusted_source_chain,
        &stellar.trusted_destination_chain,
    )?;
    if !stellar.is_trusted_chain {
        return Err(AxelarError::UnsupportedChain(
            "Stellar ITS is_trusted_chain returned false for ethereum-sepolia",
        ));
    }
    if sepolia.trusted_address_value != "hub" {
        return Err(AxelarError::UntrustedRoute(
            "Sepolia ITS trustedAddress(stellar-2026-q1-2) must equal hub",
        ));
    }

    // Validate Sepolia ITS proxy, implementation, and bytecode SHA-256
    let sepolia_its = parse_evm_address_hex(&sepolia.its_contract)?;
    if sepolia_its != frozen_sepolia_its()? {
        return Err(AxelarError::InvalidProof(
            "Sepolia ITS proxy address does not match frozen 0xB5FB4...",
        ));
    }
    let sepolia_impl = parse_evm_address_hex(&sepolia.its_implementation)?;
    if sepolia_impl != frozen_sepolia_its_impl()? {
        return Err(AxelarError::InvalidProof(
            "Sepolia ITS EIP-1967 implementation does not match frozen 0x1b13a9...",
        ));
    }
    if sepolia.its_impl_code_sha256 != spec.expected_sepolia_impl_code_sha256 {
        return Err(AxelarError::DeploymentDisabled(
            "Sepolia ITS implementation runtime bytecode hash mismatch",
        ));
    }

    // Token IDs must match across spec, Stellar, and Sepolia
    if stellar.token_id != spec.expected_token_id || sepolia.token_id != spec.expected_token_id {
        return Err(AxelarError::TokenIdMismatch);
    }

    // Validate Stellar token and NativeInterchainToken manager
    let stellar_token = decode_stellar_strkey(
        &stellar.registered_token_address,
        Some(StellarAddressKind::Contract),
    )?;
    let stellar_manager = decode_stellar_strkey(
        &stellar.token_manager_address,
        Some(StellarAddressKind::Contract),
    )?;
    if stellar_token == [0u8; 32]
        || stellar_manager == [0u8; 32]
        || stellar_token == stellar_its
        || stellar_token == stellar_manager
    {
        return Err(AxelarError::InvalidProof(
            "invalid Stellar registered token or manager address",
        ));
    }
    if stellar.manager_type != NATIVE_MANAGER_TYPE {
        return Err(AxelarError::SpoofedManager(
            "Stellar token manager type must be NativeInterchainToken (0)",
        ));
    }
    if stellar.decimals != ORBAX_DECIMALS {
        return Err(AxelarError::PrecisionMismatch);
    }
    if stellar.initial_supply != ORBAX_INITIAL_SUPPLY {
        return Err(AxelarError::InvalidProof(
            "ORBAX initial supply on Stellar must equal 100000000 subunits",
        ));
    }
    if stellar.symbol != ORBAX_SYMBOL {
        return Err(AxelarError::InvalidProof(
            "Stellar token symbol must be ORBAX",
        ));
    }
    if stellar.optional_minter.is_some() {
        return Err(AxelarError::UnexpectedMinter);
    }
    for minter in &stellar.token_minters {
        let minter_b32 = decode_stellar_strkey(minter, None)?;
        if minter_b32 != stellar_manager {
            return Err(AxelarError::UnexpectedMinter);
        }
    }

    // Validate Sepolia interchainTokenAddress(tokenId), manager, decimals, code, and minter roles
    if !sepolia.has_runtime_code {
        return Err(AxelarError::DeploymentDisabled(
            "Sepolia interchainTokenAddress has empty runtime bytecode",
        ));
    }
    let sepolia_token = parse_evm_address_hex(&sepolia.interchain_token_address)?;
    let sepolia_manager = parse_evm_address_hex(&sepolia.token_manager_address)?;
    if sepolia_token == [0u8; 20]
        || sepolia_manager == [0u8; 20]
        || sepolia_token == sepolia_its
        || sepolia_token == sepolia_manager
    {
        return Err(AxelarError::InvalidProof(
            "invalid Sepolia interchainTokenAddress or tokenManagerAddress",
        ));
    }
    if sepolia.manager_implementation_type != NATIVE_MANAGER_TYPE {
        return Err(AxelarError::SpoofedManager(
            "Sepolia token manager implementationType must be NativeInterchainToken (0)",
        ));
    }
    if u32::from(sepolia.decimals) != ORBAX_DECIMALS {
        return Err(AxelarError::PrecisionMismatch);
    }
    if sepolia.symbol != ORBAX_SYMBOL {
        return Err(AxelarError::InvalidProof(
            "Sepolia token symbol must be ORBAX",
        ));
    }
    if !sepolia.extra_minters.is_empty() {
        return Err(AxelarError::UnexpectedMinter);
    }

    Ok(ManagerVerificationReport {
        token_id: spec.expected_token_id,
        salt: spec.salt,
        stellar_token,
        stellar_manager,
        sepolia_token,
        sepolia_manager,
    })
}

/// Evaluates remote registration readiness; disables deployment on any mismatch (`T-018` / `INV-018`).
pub fn verify_remote_registration(
    stellar: &StellarItsRegistrationReadback,
    sepolia: &SepoliaItsRegistrationReadback,
    spec: &TokenRegistrationSpec,
) -> RemoteRegistrationDecision {
    match verify_manager(stellar, sepolia, spec) {
        Ok(report) => RemoteRegistrationDecision {
            deployment_enabled: true,
            error_code: None,
            reason: "Stellar and Sepolia ITS registrations verified with zero unexpected minters"
                .to_string(),
            report: Some(report),
        },
        Err(err) => {
            let mapped = match err.error_code() {
                ErrorCode::UnsupportedRoute => ErrorCode::UnsupportedRoute,
                _ => ErrorCode::InvalidProof,
            };
            RemoteRegistrationDecision {
                deployment_enabled: false,
                error_code: Some(mapped),
                reason: err.to_string(),
                report: None,
            }
        }
    }
}

/// Builds the immutable 344-byte config payload consumed by `RailAxelar::__constructor`.
pub fn build_soroban_rail_config(
    epoch: B32,
    token_id: B32,
    source_asset: &str,
    destination_asset: &str,
) -> Result<Vec<u8>, AxelarError> {
    let salt = checked_derive_its_salt(&epoch)?;
    if token_id == [0u8; 32] {
        return Err(AxelarError::TokenIdMismatch);
    }
    if source_asset.is_empty() || destination_asset.is_empty() {
        return Err(AxelarError::UnsupportedRoute("asset IDs must be non-empty"));
    }
    let network_hash = stellar_testnet_network_hash();
    let src_asset_hash = sha256(source_asset.as_bytes());
    let dst_asset_hash = sha256(destination_asset.as_bytes());

    let mut buf = vec![0u8; SOROBAN_RAIL_CONFIG_LEN];
    buf[0..4].copy_from_slice(&SOROBAN_RAIL_CONFIG_VERSION.to_be_bytes());
    buf[4..8].copy_from_slice(&ROUTE_CODE_ITS_OUT.to_be_bytes());
    buf[8..16].copy_from_slice(&SEPOLIA_CHAIN_ID.to_be_bytes());
    buf[16..20].copy_from_slice(&(NATIVE_MANAGER_TYPE as u32).to_be_bytes());
    buf[20..24].copy_from_slice(&ORBAX_DECIMALS.to_be_bytes());
    buf[24..56].copy_from_slice(&token_id);
    buf[56..88].copy_from_slice(&salt);
    buf[88..120].copy_from_slice(&epoch);
    buf[120..152].copy_from_slice(&network_hash);
    buf[152..184].copy_from_slice(&src_asset_hash);
    buf[184..216].copy_from_slice(&dst_asset_hash);
    buf[216..272].copy_from_slice(STELLAR_XLM_SAC_ADDRESS.as_bytes());
    buf[272..288].copy_from_slice(AXELAR_SEPOLIA_CHAIN.as_bytes());
    buf[288..344].copy_from_slice(STELLAR_ITS_ADDRESS.as_bytes());
    Ok(buf)
}

pub fn abi_selector(signature: &str) -> [u8; 4] {
    let hash = keccak256(signature.as_bytes());
    [hash[0], hash[1], hash[2], hash[3]]
}

pub fn encode_interchain_token_address_call(token_id: &B32) -> Vec<u8> {
    let mut out = Vec::with_capacity(36);
    out.extend_from_slice(&abi_selector("interchainTokenAddress(bytes32)"));
    out.extend_from_slice(token_id);
    out
}

pub fn encode_token_manager_address_call(token_id: &B32) -> Vec<u8> {
    let mut out = Vec::with_capacity(36);
    out.extend_from_slice(&abi_selector("tokenManagerAddress(bytes32)"));
    out.extend_from_slice(token_id);
    out
}

pub fn encode_valid_token_manager_address_call(token_id: &B32) -> Vec<u8> {
    let mut out = Vec::with_capacity(36);
    out.extend_from_slice(&abi_selector("validTokenManagerAddress(bytes32)"));
    out.extend_from_slice(token_id);
    out
}

pub fn encode_implementation_type_call() -> [u8; 4] {
    abi_selector("implementationType()")
}

pub fn encode_decimals_call() -> [u8; 4] {
    abi_selector("decimals()")
}

pub fn encode_is_minter_call(account: &[u8; 20]) -> [u8; 36] {
    let mut out = [0u8; 36];
    out[0..4].copy_from_slice(&abi_selector("isMinter(address)"));
    out[16..36].copy_from_slice(account);
    out
}

pub fn encode_trusted_address_call(chain_name: &str) -> Vec<u8> {
    let bytes = chain_name.as_bytes();
    let padded = if bytes.is_empty() {
        0
    } else {
        bytes.len().div_ceil(32) * 32
    };
    let mut out = vec![0u8; 4 + 32 + 32 + padded];
    out[0..4].copy_from_slice(&abi_selector("trustedAddress(string)"));
    out[4 + 31] = 32;
    out[4 + 32 + 24..4 + 64].copy_from_slice(&(bytes.len() as u64).to_be_bytes());
    out[4 + 64..4 + 64 + bytes.len()].copy_from_slice(bytes);
    out
}

pub fn decode_abi_address(word: &[u8]) -> Result<[u8; 20], AxelarError> {
    if word.len() != 32 || word[..12] != [0u8; 12] {
        return Err(AxelarError::InvalidAddress(
            "ABI address word must be 32 bytes with zero top 12 bytes",
        ));
    }
    let mut out = [0u8; 20];
    out.copy_from_slice(&word[12..32]);
    Ok(out)
}

pub fn decode_abi_u8(word: &[u8]) -> Result<u8, AxelarError> {
    if word.len() != 32 || word[..31] != [0u8; 31] {
        return Err(AxelarError::AmountOverflow);
    }
    Ok(word[31])
}

pub fn decode_abi_bool(word: &[u8]) -> Result<bool, AxelarError> {
    if word.len() != 32 || word[..31] != [0u8; 31] || word[31] > 1 {
        return Err(AxelarError::InvalidProof("invalid ABI bool word"));
    }
    Ok(word[31] == 1)
}
