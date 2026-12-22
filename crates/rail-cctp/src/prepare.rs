use crate::message::{
    base64_encode, decode_stellar_strkey, decode_v2, evm_to_bytes32, hex_encode_prefixed,
    message_to_stellar_units, parse_canonical_amount, parse_evm_address, parse_evm_address_hex,
    sha256, stellar_fee_to_message_units, stellar_forwarder_b32, stellar_testnet_network_hash,
    stellar_to_message_units, validate_inbound_message, validate_outbound_message, C1InboundHook,
    CctpError, CctpV2Message, InboundMessageContext, Orb1Hook, OutboundMessageContext,
    StellarAddressKind, C1_HOOK_LEN, INBOUND_MAX_ATOMIC_SEPOLIA, INBOUND_MIN_ATOMIC_SEPOLIA,
    ORB1_HOOK_LEN, OUTBOUND_MAX_ATOMIC_STELLAR, OUTBOUND_MIN_ATOMIC_STELLAR, SEPOLIA_CHAIN_ID,
    SEPOLIA_DOMAIN, SEPOLIA_MESSENGER, SEPOLIA_USDC_ASSET_ID, SEPOLIA_USDC_ERC20,
    STANDARD_MIN_FINALITY_THRESHOLD, STELLAR_FORWARDER, STELLAR_MESSENGER, STELLAR_TESTNET_DOMAIN,
    STELLAR_USDC_ASSET_ID, STELLAR_USDC_SAC,
};
use crate::CircleRail;
use orbitra_rail_common::{
    Action, BoundIntent, NetworkId, Outcome, Phase, Prepared, ProviderMessage, Quote, RouteId,
};

pub const ERC20_APPROVE_SELECTOR: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];
pub const DEPOSIT_FOR_BURN_WITH_HOOK_SELECTOR: [u8; 4] = [0x77, 0x9b, 0x43, 0x2d];
pub const RECEIVE_CCTP_SELECTOR: [u8; 4] = [0x75, 0x71, 0x82, 0x27];
pub const RECEIVE_MESSAGE_SELECTOR: [u8; 4] = [0x57, 0xec, 0xfd, 0x28];

pub const RAIL_CCTP_CONFIG_LEN: usize = 196;
pub const RAIL_CCTP_CONFIG_VERSION: u32 = 1;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RailCctpContractConfig {
    pub route_code: u32,
    pub source_domain: u32,
    pub destination_domain: u32,
    pub destination_chain_id: u64,
    pub min_finality_threshold: u32,
    pub vault: [u8; 20],
    pub reference_deposit: [u8; 20],
    pub epoch: [u8; 32],
    pub network_hash: [u8; 32],
    pub source_asset_hash: [u8; 32],
    pub destination_asset_hash: [u8; 32],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FundingDigestParams {
    pub epoch: [u8; 32],
    pub org: [u8; 16],
    pub source_eoa: [u8; 20],
    pub nonce: [u8; 32],
    pub treasury: String,
    pub amount: i128,
    pub fee_cap: i128,
    pub quote_hash: [u8; 32],
    pub deadline: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrepareFundingParams {
    pub preparation_id: String,
    pub allowance_preparation_id: String,
    pub epoch: [u8; 32],
    pub org: [u8; 16],
    pub source_eoa: String,
    pub nonce: [u8; 32],
    pub current_allowance: u64,
    pub sepolia_messenger: String,
    pub stellar_forwarder: String,
    pub min_finality_threshold: u32,
    pub now_unix: u64,
    pub expires_at: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedFundingBundle {
    pub funding_digest: [u8; 32],
    pub c1_hook: [u8; C1_HOOK_LEN],
    pub mint_recipient_b32: [u8; 32],
    pub destination_caller_b32: [u8; 32],
    pub gross_sepolia: u64,
    pub max_fee_sepolia: u64,
    pub minimum_stellar: i128,
    pub allowance_calldata: Option<Vec<u8>>,
    pub allowance_prepared: Option<Prepared>,
    pub deposit_calldata: Vec<u8>,
    pub deposit_prepared: Prepared,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutboundBurnConfig {
    pub preparation_id: String,
    pub treasury: String,
    pub operator: String,
    pub stellar_messenger: String,
    pub stellar_usdc_sac: String,
    pub source_domain: u32,
    pub destination_domain: u32,
    pub min_finality_threshold: u32,
    pub vault: [u8; 20],
    pub reference_deposit: [u8; 20],
    pub expires_at: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedBurn {
    pub digest: [u8; 32],
    pub orb1_hook: [u8; ORB1_HOOK_LEN],
    pub contract_config: [u8; RAIL_CCTP_CONFIG_LEN],
    pub vault_b32: [u8; 32],
    pub gross_local: i128,
    pub gross_message: u64,
    pub fee_cap_local: i128,
    pub fee_cap_message: u64,
    pub min_finality_threshold: u32,
    pub prepared: Prepared,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MintTarget {
    OutboundSepoliaVault {
        vault: [u8; 20],
        expected_treasury: [u8; 32],
        expected_reference_deposit: Option<[u8; 20]>,
    },
    InboundStellarForwarder {
        forwarder: String,
        expected_treasury: String,
        expected_source_eoa: Option<[u8; 20]>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrepareMintParams {
    pub preparation_id: String,
    pub relayer: String,
    pub raw_message: Vec<u8>,
    pub attestation: Vec<u8>,
    pub target: MintTarget,
    pub expires_at: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedMint {
    pub decoded: CctpV2Message,
    pub calldata_or_payload: Vec<u8>,
    pub target_contract: String,
    pub prepared: Prepared,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedErc20Approve {
    pub spender: [u8; 20],
    pub amount: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedDepositForBurnWithHook {
    pub amount: u64,
    pub destination_domain: u32,
    pub mint_recipient: [u8; 32],
    pub burn_token: [u8; 20],
    pub destination_caller: [u8; 32],
    pub max_fee: u64,
    pub min_finality_threshold: u32,
    pub hook_data: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedReceiveCctp {
    pub message: Vec<u8>,
    pub attestation: Vec<u8>,
}

pub fn encode_rail_cctp_config(
    cfg: &RailCctpContractConfig,
) -> Result<[u8; RAIL_CCTP_CONFIG_LEN], CctpError> {
    if cfg.route_code != 1 {
        return Err(CctpError::UnsupportedRoute);
    }
    if cfg.source_domain != STELLAR_TESTNET_DOMAIN || cfg.destination_domain != SEPOLIA_DOMAIN {
        return Err(CctpError::InvalidDomain {
            source: cfg.source_domain,
            destination: cfg.destination_domain,
        });
    }
    if cfg.destination_chain_id != SEPOLIA_CHAIN_ID {
        return Err(CctpError::WrongChainId(cfg.destination_chain_id));
    }
    if cfg.min_finality_threshold < STANDARD_MIN_FINALITY_THRESHOLD {
        return Err(CctpError::InsufficientFinality {
            threshold: cfg.min_finality_threshold,
            minimum: STANDARD_MIN_FINALITY_THRESHOLD,
        });
    }
    if cfg.vault == [0u8; 20] {
        return Err(CctpError::InvalidAddress("vault must not be zero"));
    }
    if cfg.reference_deposit == [0u8; 20] {
        return Err(CctpError::InvalidAddress(
            "reference_deposit must not be zero",
        ));
    }
    if cfg.epoch == [0u8; 32]
        || cfg.network_hash == [0u8; 32]
        || cfg.source_asset_hash == [0u8; 32]
        || cfg.destination_asset_hash == [0u8; 32]
    {
        return Err(CctpError::ZeroHookField("config_hash"));
    }

    let mut out = [0u8; RAIL_CCTP_CONFIG_LEN];
    out[0..4].copy_from_slice(&RAIL_CCTP_CONFIG_VERSION.to_be_bytes());
    out[4..8].copy_from_slice(&cfg.route_code.to_be_bytes());
    out[8..12].copy_from_slice(&cfg.source_domain.to_be_bytes());
    out[12..16].copy_from_slice(&cfg.destination_domain.to_be_bytes());
    out[16..24].copy_from_slice(&cfg.destination_chain_id.to_be_bytes());
    out[24..28].copy_from_slice(&cfg.min_finality_threshold.to_be_bytes());
    out[28..48].copy_from_slice(&cfg.vault);
    out[48..68].copy_from_slice(&cfg.reference_deposit);
    out[68..100].copy_from_slice(&cfg.epoch);
    out[100..132].copy_from_slice(&cfg.network_hash);
    out[132..164].copy_from_slice(&cfg.source_asset_hash);
    out[164..196].copy_from_slice(&cfg.destination_asset_hash);
    Ok(out)
}

pub fn intent_digest(intent: &BoundIntent) -> Result<[u8; 32], CctpError> {
    let _ = decode_stellar_strkey(&intent.treasury, Some(StellarAddressKind::Contract))?;
    let _ = decode_stellar_strkey(&intent.proposer, None)?;
    if intent.gross <= 0 || intent.minimum <= 0 {
        return Err(CctpError::NonPositiveAmount);
    }
    if intent.fee_cap < 0 || intent.native_cap < 0 {
        return Err(CctpError::InvalidAmountFormat);
    }

    let mut preimage = Vec::with_capacity(512);
    preimage.extend_from_slice(b"ORBITRA/INTENT/1\0");
    preimage.extend_from_slice(&intent.epoch);
    preimage.extend_from_slice(&intent.org);
    push_len_bytes(&mut preimage, intent.treasury.as_bytes());
    preimage.extend_from_slice(&intent.network_hash);
    preimage.extend_from_slice(&intent.version.to_be_bytes());
    preimage.extend_from_slice(&intent.policy_hash);
    push_len_bytes(&mut preimage, intent.proposer.as_bytes());
    preimage.extend_from_slice(&intent.grant_id);
    preimage.extend_from_slice(&intent.route.to_be_bytes());
    preimage.extend_from_slice(&intent.chain_id.to_be_bytes());
    push_len_bytes(&mut preimage, intent.source_asset.as_bytes());
    push_len_bytes(&mut preimage, intent.destination_asset.as_bytes());
    preimage.extend_from_slice(&intent.gross.to_be_bytes());
    preimage.extend_from_slice(&intent.beneficiary);
    preimage.extend_from_slice(&intent.action.to_be_bytes());
    preimage.extend_from_slice(&intent.handler);
    preimage.extend_from_slice(&intent.minimum.to_be_bytes());
    preimage.extend_from_slice(&intent.fee_cap.to_be_bytes());
    preimage.extend_from_slice(&intent.native_cap.to_be_bytes());
    preimage.extend_from_slice(&intent.quote_hash);
    preimage.extend_from_slice(&intent.nonce);
    preimage.extend_from_slice(&intent.deadline.to_be_bytes());
    Ok(sha256(&preimage))
}

pub fn funding_digest(params: &FundingDigestParams) -> Result<[u8; 32], CctpError> {
    let _ = decode_stellar_strkey(&params.treasury, Some(StellarAddressKind::Contract))?;
    if params.source_eoa == [0u8; 20] {
        return Err(CctpError::InvalidAddress("source_eoa must not be zero"));
    }
    if params.amount <= 0 || params.fee_cap < 0 || params.fee_cap >= params.amount {
        return Err(CctpError::InvalidAmountFormat);
    }
    let mut preimage = Vec::with_capacity(256);
    preimage.extend_from_slice(b"ORBITRA/FUND/1\0");
    preimage.extend_from_slice(&params.epoch);
    preimage.extend_from_slice(&params.org);
    preimage.extend_from_slice(&params.source_eoa);
    preimage.extend_from_slice(&params.nonce);
    push_len_bytes(&mut preimage, params.treasury.as_bytes());
    preimage.extend_from_slice(&params.amount.to_be_bytes());
    preimage.extend_from_slice(&params.fee_cap.to_be_bytes());
    preimage.extend_from_slice(&params.quote_hash);
    preimage.extend_from_slice(&params.deadline.to_be_bytes());
    Ok(sha256(&preimage))
}

pub fn prepare_funding(
    quote: &Quote,
    params: &PrepareFundingParams,
) -> Result<PreparedFundingBundle, CctpError> {
    CircleRail::require_cctp_route(&quote.route)?;
    if quote.route != RouteId::CctpSepoliaStellarUsdcV1 {
        return Err(CctpError::UnsupportedRoute);
    }
    if quote.asset != SEPOLIA_USDC_ASSET_ID || quote.destination_asset != STELLAR_USDC_ASSET_ID {
        return Err(CctpError::UnsupportedAsset);
    }
    if quote.action != Action::Transfer {
        return Err(CctpError::UnsupportedAction);
    }

    let quote_exp_unix = parse_rfc3339_utc_seconds(&quote.expires_at)?;
    if params.now_unix >= quote_exp_unix {
        return Err(CctpError::StaleQuote);
    }

    let expected_messenger = parse_evm_address_hex(SEPOLIA_MESSENGER)?;
    let supplied_messenger = parse_evm_address_hex(&params.sepolia_messenger)?;
    if supplied_messenger != expected_messenger {
        return Err(CctpError::WrongMessenger {
            expected: evm_to_bytes32(expected_messenger),
            actual: evm_to_bytes32(supplied_messenger),
        });
    }

    let expected_forwarder_b32 = stellar_forwarder_b32()?;
    let supplied_forwarder_b32 = decode_stellar_strkey(
        &params.stellar_forwarder,
        Some(StellarAddressKind::Contract),
    )?;
    if supplied_forwarder_b32 != expected_forwarder_b32
        || params.stellar_forwarder != STELLAR_FORWARDER
    {
        return Err(CctpError::WrongDestinationCaller {
            expected: expected_forwarder_b32,
            actual: supplied_forwarder_b32,
        });
    }

    if params.min_finality_threshold < STANDARD_MIN_FINALITY_THRESHOLD {
        return Err(CctpError::InsufficientFinality {
            threshold: params.min_finality_threshold,
            minimum: STANDARD_MIN_FINALITY_THRESHOLD,
        });
    }

    let source_eoa = parse_evm_address(&params.source_eoa)?;
    if source_eoa == [0u8; 20] {
        return Err(CctpError::InvalidAddress("source_eoa must not be zero"));
    }
    if params.epoch == [0u8; 32] {
        return Err(CctpError::ZeroHookField("epoch"));
    }
    if params.nonce == [0u8; 32] {
        return Err(CctpError::ZeroHookField("nonce"));
    }

    let gross = parse_canonical_amount(&quote.gross)?;
    if !(INBOUND_MIN_ATOMIC_SEPOLIA..=INBOUND_MAX_ATOMIC_SEPOLIA).contains(&gross) {
        return Err(CctpError::AmountOutOfRange {
            amount: gross,
            min: INBOUND_MIN_ATOMIC_SEPOLIA,
            max: INBOUND_MAX_ATOMIC_SEPOLIA,
        });
    }
    let gross_u64 = u64::try_from(gross).map_err(|_| CctpError::AmountOverflow)?;
    let fee = parse_canonical_amount(&quote.fee)?;
    let fee_u64 = u64::try_from(fee).map_err(|_| CctpError::AmountOverflow)?;
    let fee_cap = parse_canonical_amount(&quote.fee_cap)?;
    let fee_cap_u64 = u64::try_from(fee_cap).map_err(|_| CctpError::AmountOverflow)?;
    if fee_u64 >= gross_u64 {
        return Err(CctpError::FeeExceedsGross {
            fee: fee_u64,
            gross: gross_u64,
        });
    }
    if fee_cap_u64 >= gross_u64 {
        return Err(CctpError::FeeExceedsGross {
            fee: fee_cap_u64,
            gross: gross_u64,
        });
    }
    if fee_cap_u64 < fee_u64 {
        return Err(CctpError::FeeBelowRequired {
            provided: fee_cap_u64,
            required: fee_u64,
        });
    }

    let minimum_stellar = parse_canonical_amount(&quote.minimum)?;
    if minimum_stellar <= 0 {
        return Err(CctpError::NonPositiveAmount);
    }
    if minimum_stellar % 10 != 0 {
        return Err(CctpError::SeventhDigitDust(minimum_stellar));
    }
    let guaranteed_stellar = message_to_stellar_units(gross_u64 - fee_cap_u64)?;
    if guaranteed_stellar < minimum_stellar {
        return Err(CctpError::NetBelowMinimum {
            net: guaranteed_stellar as u128,
            minimum: minimum_stellar as u128,
        });
    }

    let c1 = C1InboundHook::new(&quote.beneficiary)?;
    let c1_hook = c1.encode()?;

    let quote_hash = decode_hash32_hex(&quote.snapshot)?;
    let f_digest = funding_digest(&FundingDigestParams {
        epoch: params.epoch,
        org: params.org,
        source_eoa,
        nonce: params.nonce,
        treasury: quote.beneficiary.clone(),
        amount: gross,
        fee_cap,
        quote_hash,
        deadline: quote_exp_unix,
    })?;
    let f_digest_hex = hex_encode_prefixed(&f_digest);

    let (allowance_calldata, allowance_prepared) = if params.current_allowance < gross_u64 {
        let calldata = encode_erc20_approve(expected_messenger, gross_u64);
        let unsigned = encode_evm_envelope(SEPOLIA_CHAIN_ID, SEPOLIA_USDC_ERC20, &calldata);
        let prepared = Prepared {
            id: params.allowance_preparation_id.clone(),
            phase: Phase::Dispatch,
            network: NetworkId::Eip15511155111,
            signer: params.source_eoa.clone(),
            unsigned: base64_encode(&unsigned),
            digest: f_digest_hex.clone(),
            expires_at: params.expires_at.clone(),
        };
        (Some(calldata), Some(prepared))
    } else {
        (None, None)
    };

    let sepolia_usdc = parse_evm_address_hex(SEPOLIA_USDC_ERC20)?;
    let deposit_calldata = encode_deposit_for_burn_with_hook(
        gross_u64,
        STELLAR_TESTNET_DOMAIN,
        expected_forwarder_b32,
        sepolia_usdc,
        expected_forwarder_b32,
        fee_cap_u64,
        params.min_finality_threshold,
        &c1_hook,
    );
    let deposit_unsigned =
        encode_evm_envelope(SEPOLIA_CHAIN_ID, SEPOLIA_MESSENGER, &deposit_calldata);
    let deposit_prepared = Prepared {
        id: params.preparation_id.clone(),
        phase: Phase::Dispatch,
        network: NetworkId::Eip15511155111,
        signer: params.source_eoa.clone(),
        unsigned: base64_encode(&deposit_unsigned),
        digest: f_digest_hex,
        expires_at: params.expires_at.clone(),
    };

    Ok(PreparedFundingBundle {
        funding_digest: f_digest,
        c1_hook,
        mint_recipient_b32: expected_forwarder_b32,
        destination_caller_b32: expected_forwarder_b32,
        gross_sepolia: gross_u64,
        max_fee_sepolia: fee_cap_u64,
        minimum_stellar,
        allowance_calldata,
        allowance_prepared,
        deposit_calldata,
        deposit_prepared,
    })
}

/// Public entry point: always goes through the once-guard. Callers that persist burn attempts
/// (the API) should call `prepare_burn_once` with their recorded burns; with none recorded
/// this is equivalent to a first prepare.
pub fn prepare_burn(
    intent: &BoundIntent,
    cfg: &OutboundBurnConfig,
    now_unix: u64,
) -> Result<PreparedBurn, CctpError> {
    prepare_burn_once(intent, cfg, now_unix, &[])
}

fn build_burn(
    intent: &BoundIntent,
    cfg: &OutboundBurnConfig,
    now_unix: u64,
) -> Result<PreparedBurn, CctpError> {
    CircleRail::require_cctp_route(&RouteId::CctpStellarSepoliaUsdcV1)?;
    let expected_messenger =
        decode_stellar_strkey(STELLAR_MESSENGER, Some(StellarAddressKind::Contract))?;
    let supplied_messenger =
        decode_stellar_strkey(&cfg.stellar_messenger, Some(StellarAddressKind::Contract))?;
    if supplied_messenger != expected_messenger || cfg.stellar_messenger != STELLAR_MESSENGER {
        return Err(CctpError::WrongMessenger {
            expected: expected_messenger,
            actual: supplied_messenger,
        });
    }

    let expected_sac = decode_stellar_strkey(STELLAR_USDC_SAC, Some(StellarAddressKind::Contract))?;
    let supplied_sac =
        decode_stellar_strkey(&cfg.stellar_usdc_sac, Some(StellarAddressKind::Contract))?;
    if supplied_sac != expected_sac || cfg.stellar_usdc_sac != STELLAR_USDC_SAC {
        return Err(CctpError::WrongBurnToken {
            expected: expected_sac,
            actual: supplied_sac,
        });
    }

    if cfg.source_domain == SEPOLIA_DOMAIN && cfg.destination_domain == STELLAR_TESTNET_DOMAIN {
        return Err(CctpError::DomainSwap {
            source: cfg.source_domain,
            destination: cfg.destination_domain,
        });
    }
    if cfg.source_domain != STELLAR_TESTNET_DOMAIN || cfg.destination_domain != SEPOLIA_DOMAIN {
        return Err(CctpError::InvalidDomain {
            source: cfg.source_domain,
            destination: cfg.destination_domain,
        });
    }
    if cfg.min_finality_threshold < STANDARD_MIN_FINALITY_THRESHOLD {
        return Err(CctpError::InsufficientFinality {
            threshold: cfg.min_finality_threshold,
            minimum: STANDARD_MIN_FINALITY_THRESHOLD,
        });
    }

    let _ = decode_stellar_strkey(&cfg.treasury, Some(StellarAddressKind::Contract))?;
    let _ = decode_stellar_strkey(&cfg.operator, Some(StellarAddressKind::Account))?;
    if intent.treasury != cfg.treasury {
        return Err(CctpError::InvalidAddress("intent treasury mismatch"));
    }
    if intent.route != 1 {
        return Err(CctpError::UnsupportedRoute);
    }
    if intent.chain_id != SEPOLIA_CHAIN_ID {
        return Err(CctpError::WrongChainId(intent.chain_id));
    }
    if intent.action != 1 {
        return Err(CctpError::UnsupportedAction);
    }
    if intent.source_asset != STELLAR_USDC_ASSET_ID
        || intent.destination_asset != SEPOLIA_USDC_ASSET_ID
    {
        return Err(CctpError::UnsupportedAsset);
    }
    if intent.network_hash != stellar_testnet_network_hash() {
        return Err(CctpError::InvalidProof("network passphrase hash mismatch"));
    }
    if intent.epoch == [0u8; 32]
        || intent.policy_hash == [0u8; 32]
        || intent.quote_hash == [0u8; 32]
        || intent.nonce == [0u8; 32]
    {
        return Err(CctpError::ZeroHookField("intent_hash_field"));
    }
    if intent.beneficiary == [0u8; 20] {
        return Err(CctpError::ZeroHookField("beneficiary"));
    }
    if cfg.vault == [0u8; 20] || cfg.reference_deposit == [0u8; 20] {
        return Err(CctpError::ZeroHookField("vault_or_reference"));
    }
    if intent.handler != cfg.reference_deposit {
        return Err(CctpError::InvalidAddress(
            "intent handler does not match pinned ReferenceDeposit",
        ));
    }
    if now_unix >= intent.deadline {
        return Err(CctpError::StaleQuote);
    }

    let gross_msg = stellar_to_message_units(intent.gross)?;
    if !(OUTBOUND_MIN_ATOMIC_STELLAR..=OUTBOUND_MAX_ATOMIC_STELLAR).contains(&intent.gross) {
        return Err(CctpError::AmountOutOfRange {
            amount: intent.gross,
            min: OUTBOUND_MIN_ATOMIC_STELLAR,
            max: OUTBOUND_MAX_ATOMIC_STELLAR,
        });
    }
    let fee_cap_msg = stellar_fee_to_message_units(intent.fee_cap)?;
    if fee_cap_msg >= gross_msg {
        return Err(CctpError::FeeExceedsGross {
            fee: fee_cap_msg,
            gross: gross_msg,
        });
    }
    if intent.minimum <= 0 {
        return Err(CctpError::NonPositiveAmount);
    }
    let guaranteed_net = u128::from(gross_msg - fee_cap_msg);
    if guaranteed_net < intent.minimum as u128 {
        return Err(CctpError::NetBelowMinimum {
            net: guaranteed_net,
            minimum: intent.minimum as u128,
        });
    }

    let digest = intent_digest(intent)?;
    let hook = Orb1Hook {
        digest,
        beneficiary: intent.beneficiary,
        reference_deposit: cfg.reference_deposit,
        minimum: intent.minimum as u128,
    };
    let orb1_hook = hook.encode()?;

    let contract_config = encode_rail_cctp_config(&RailCctpContractConfig {
        route_code: 1,
        source_domain: cfg.source_domain,
        destination_domain: cfg.destination_domain,
        destination_chain_id: SEPOLIA_CHAIN_ID,
        min_finality_threshold: cfg.min_finality_threshold,
        vault: cfg.vault,
        reference_deposit: cfg.reference_deposit,
        epoch: intent.epoch,
        network_hash: intent.network_hash,
        source_asset_hash: sha256(STELLAR_USDC_ASSET_ID.as_bytes()),
        destination_asset_hash: sha256(SEPOLIA_USDC_ASSET_ID.as_bytes()),
    })?;

    let vault_b32 = evm_to_bytes32(cfg.vault);
    let mut payload = Vec::with_capacity(256);
    payload.extend_from_slice(b"SOROBAN/CCTP/BURN/1\0");
    payload.extend_from_slice(&digest);
    payload.extend_from_slice(&intent.gross.to_be_bytes());
    payload.extend_from_slice(&cfg.destination_domain.to_be_bytes());
    payload.extend_from_slice(&vault_b32);
    payload.extend_from_slice(&intent.fee_cap.to_be_bytes());
    payload.extend_from_slice(&cfg.min_finality_threshold.to_be_bytes());
    payload.extend_from_slice(&orb1_hook);

    let prepared = Prepared {
        id: cfg.preparation_id.clone(),
        phase: Phase::Dispatch,
        network: NetworkId::StellarTestnet,
        signer: cfg.operator.clone(),
        unsigned: base64_encode(&payload),
        digest: hex_encode_prefixed(&digest),
        expires_at: cfg.expires_at.clone(),
    };

    Ok(PreparedBurn {
        digest,
        orb1_hook,
        contract_config,
        vault_b32,
        gross_local: intent.gross,
        gross_message: gross_msg,
        fee_cap_local: intent.fee_cap,
        fee_cap_message: fee_cap_msg,
        min_finality_threshold: cfg.min_finality_threshold,
        prepared,
    })
}

/// Fee components in message units (6-decimal atoms), kept apart so each is reconciled once.
/// Gas is paid in the native asset and never appears here, so it cannot reduce principal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FeeComponents {
    pub provider: u64,
    pub sponsor: u64,
}

/// Checked total of the components. Fails above the signed cap, at or above gross, or on overflow.
pub fn reconcile_fee_components(
    gross: u64,
    components: FeeComponents,
    signed_cap: u64,
) -> Result<u64, CctpError> {
    let total = components
        .provider
        .checked_add(components.sponsor)
        .ok_or(CctpError::AmountOverflow)?;
    if total > signed_cap {
        return Err(CctpError::FeeBelowRequired {
            provided: signed_cap,
            required: total,
        });
    }
    if total >= gross {
        return Err(CctpError::FeeExceedsGross { fee: total, gross });
    }
    Ok(total)
}

/// Quote is usable only strictly before its expiry.
pub fn require_fresh_quote(now_unix: u64, expires_at_unix: u64) -> Result<(), CctpError> {
    if now_unix >= expires_at_unix {
        return Err(CctpError::StaleQuote);
    }
    Ok(())
}

/// After the burn no approval to the messenger may remain.
pub fn require_allowance_cleared(residual: u64) -> Result<(), CctpError> {
    if residual != 0 {
        return Err(CctpError::InvalidProof("residual approval after burn"));
    }
    Ok(())
}

/// Actual burn delta: the observed balance drop must equal gross exactly. No drop means no burn.
pub fn require_burn_delta(before: u64, after: u64, gross: u64) -> Result<(), CctpError> {
    if before.checked_sub(after) != Some(gross) {
        return Err(CctpError::InvalidProof("burn balance delta mismatch"));
    }
    Ok(())
}

/// One recorded burn attempt. `tx_hash: None` means the submit response was lost and the result is unknown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordedBurn {
    pub digest: [u8; 32],
    pub tx_hash: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BurnLookup {
    NotSubmitted,
    Original { tx_hash: String },
    Unknown,
}

/// Lost-response lookup: the intent digest is the identity, so a retry finds the original burn.
pub fn lookup_burn(digest: &[u8; 32], recorded: &[RecordedBurn]) -> BurnLookup {
    match recorded.iter().find(|r| &r.digest == digest) {
        None => BurnLookup::NotSubmitted,
        Some(RecordedBurn {
            tx_hash: Some(h), ..
        }) => BurnLookup::Original { tx_hash: h.clone() },
        Some(_) => BurnLookup::Unknown,
    }
}

/// Prepare a burn only when none is recorded for the intent, never a second one.
pub fn prepare_burn_once(
    intent: &BoundIntent,
    cfg: &OutboundBurnConfig,
    now_unix: u64,
    recorded: &[RecordedBurn],
) -> Result<PreparedBurn, CctpError> {
    let burn = build_burn(intent, cfg, now_unix)?;
    match lookup_burn(&burn.digest, recorded) {
        BurnLookup::NotSubmitted => Ok(burn),
        _ => Err(CctpError::SecondBurn),
    }
}

pub fn prepare_mint(
    message: &ProviderMessage,
    params: &PrepareMintParams,
) -> Result<PreparedMint, CctpError> {
    if message.outcome != Outcome::Confirmed {
        return Err(CctpError::InvalidProof(
            "provider message outcome must be CONFIRMED",
        ));
    }
    if params.attestation.len() < 65 {
        return Err(CctpError::InvalidProof(
            "CCTP attestation must be at least 65 bytes",
        ));
    }
    let decoded = decode_v2(&params.raw_message)?;
    let expected_msg_key = hex_encode_prefixed(&decoded.nonce);
    if message.message_key != expected_msg_key {
        return Err(CctpError::InvalidProof(
            "ProviderMessage messageKey mismatch",
        ));
    }
    let expected_payload_hash = hex_encode_prefixed(&sha256(&params.raw_message));
    if message.payload_hash != expected_payload_hash {
        return Err(CctpError::InvalidProof(
            "ProviderMessage payloadHash mismatch",
        ));
    }

    match &params.target {
        MintTarget::OutboundSepoliaVault {
            vault,
            expected_treasury,
            expected_reference_deposit,
        } => {
            if message.route != RouteId::CctpStellarSepoliaUsdcV1 {
                return Err(CctpError::UnsupportedRoute);
            }
            let _ = parse_evm_address(&params.relayer)?;
            let hook = validate_outbound_message(
                &decoded,
                &OutboundMessageContext {
                    expected_treasury: *expected_treasury,
                    expected_vault: *vault,
                    expected_reference_deposit: *expected_reference_deposit,
                    require_attested: true,
                },
            )?;
            let calldata = encode_receive_cctp(&params.raw_message, &params.attestation);
            let vault_addr = hex_encode_prefixed(vault);
            let unsigned = encode_evm_envelope(SEPOLIA_CHAIN_ID, &vault_addr, &calldata);
            let prepared = Prepared {
                id: params.preparation_id.clone(),
                phase: Phase::Mint,
                network: NetworkId::Eip15511155111,
                signer: params.relayer.clone(),
                unsigned: base64_encode(&unsigned),
                digest: hex_encode_prefixed(&hook.digest),
                expires_at: params.expires_at.clone(),
            };
            Ok(PreparedMint {
                decoded,
                calldata_or_payload: calldata,
                target_contract: vault_addr,
                prepared,
            })
        }
        MintTarget::InboundStellarForwarder {
            forwarder,
            expected_treasury,
            expected_source_eoa,
        } => {
            if message.route != RouteId::CctpSepoliaStellarUsdcV1 {
                return Err(CctpError::UnsupportedRoute);
            }
            let _ = decode_stellar_strkey(&params.relayer, Some(StellarAddressKind::Account))?;
            let supplied_fwd =
                decode_stellar_strkey(forwarder, Some(StellarAddressKind::Contract))?;
            let expected_fwd = stellar_forwarder_b32()?;
            if supplied_fwd != expected_fwd || forwarder != STELLAR_FORWARDER {
                return Err(CctpError::WrongDestinationCaller {
                    expected: expected_fwd,
                    actual: supplied_fwd,
                });
            }
            let _c1 = validate_inbound_message(
                &decoded,
                &InboundMessageContext {
                    expected_treasury: expected_treasury.clone(),
                    expected_source_eoa: *expected_source_eoa,
                    require_attested: true,
                },
            )?;
            let mut payload =
                Vec::with_capacity(32 + params.raw_message.len() + params.attestation.len());
            payload.extend_from_slice(b"SOROBAN/CCTP/MINT_AND_FORWARD/1\0");
            push_len_bytes(&mut payload, forwarder.as_bytes());
            push_len_bytes(&mut payload, &params.raw_message);
            push_len_bytes(&mut payload, &params.attestation);
            let digest = sha256(&payload);
            let prepared = Prepared {
                id: params.preparation_id.clone(),
                phase: Phase::Mint,
                network: NetworkId::StellarTestnet,
                signer: params.relayer.clone(),
                unsigned: base64_encode(&payload),
                digest: hex_encode_prefixed(&digest),
                expires_at: params.expires_at.clone(),
            };
            Ok(PreparedMint {
                decoded,
                calldata_or_payload: payload,
                target_contract: forwarder.clone(),
                prepared,
            })
        }
    }
}

pub fn encode_erc20_approve(spender: [u8; 20], amount: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + 64);
    out.extend_from_slice(&ERC20_APPROVE_SELECTOR);
    out.extend_from_slice(&evm_to_bytes32(spender));
    out.extend_from_slice(&crate::message::u64_to_u256_be(amount));
    out
}

pub fn decode_erc20_approve_calldata(calldata: &[u8]) -> Result<DecodedErc20Approve, CctpError> {
    if calldata.len() != 68 {
        return Err(CctpError::InvalidProof("approve calldata must be 68 bytes"));
    }
    if calldata[0..4] != ERC20_APPROVE_SELECTOR {
        return Err(CctpError::InvalidProof("unexpected approve selector"));
    }
    let spender_word = read_word32(calldata, 4)?;
    let spender = crate::message::bytes32_to_evm(&spender_word)?;
    let amount_word = read_word32(calldata, 36)?;
    let amount = crate::message::u256_be_to_u64(&amount_word)?;
    Ok(DecodedErc20Approve { spender, amount })
}

#[allow(clippy::too_many_arguments)]
pub fn encode_deposit_for_burn_with_hook(
    amount: u64,
    destination_domain: u32,
    mint_recipient: [u8; 32],
    burn_token: [u8; 20],
    destination_caller: [u8; 32],
    max_fee: u64,
    min_finality_threshold: u32,
    hook_data: &[u8],
) -> Vec<u8> {
    let padded_hook_len = hook_data.len().div_ceil(32) * 32;
    let mut out = Vec::with_capacity(4 + 8 * 32 + 32 + padded_hook_len);
    out.extend_from_slice(&DEPOSIT_FOR_BURN_WITH_HOOK_SELECTOR);
    out.extend_from_slice(&crate::message::u64_to_u256_be(amount));
    out.extend_from_slice(&u32_to_word32(destination_domain));
    out.extend_from_slice(&mint_recipient);
    out.extend_from_slice(&evm_to_bytes32(burn_token));
    out.extend_from_slice(&destination_caller);
    out.extend_from_slice(&crate::message::u64_to_u256_be(max_fee));
    out.extend_from_slice(&u32_to_word32(min_finality_threshold));
    // ABI dynamic bytes offset = 8 * 32 = 256
    out.extend_from_slice(&u32_to_word32(256));
    out.extend_from_slice(&u32_to_word32(hook_data.len() as u32));
    out.extend_from_slice(hook_data);
    out.resize(4 + 8 * 32 + 32 + padded_hook_len, 0);
    out
}

pub fn decode_deposit_for_burn_with_hook_calldata(
    calldata: &[u8],
) -> Result<DecodedDepositForBurnWithHook, CctpError> {
    if calldata.len() < 4 + 9 * 32 {
        return Err(CctpError::InvalidProof(
            "depositForBurnWithHook calldata truncated",
        ));
    }
    if calldata[0..4] != DEPOSIT_FOR_BURN_WITH_HOOK_SELECTOR {
        return Err(CctpError::InvalidProof(
            "unexpected depositForBurnWithHook selector",
        ));
    }
    let args = &calldata[4..];
    let amount = crate::message::u256_be_to_u64(&read_word32(args, 0)?)?;
    let destination_domain = word32_to_u32(&read_word32(args, 32)?)?;
    let mint_recipient = read_word32(args, 64)?;
    let burn_token = crate::message::bytes32_to_evm(&read_word32(args, 96)?)?;
    let destination_caller = read_word32(args, 128)?;
    let max_fee = crate::message::u256_be_to_u64(&read_word32(args, 160)?)?;
    let min_finality_threshold = word32_to_u32(&read_word32(args, 192)?)?;
    let offset = word32_to_u32(&read_word32(args, 224)?)? as usize;
    if offset != 256 {
        return Err(CctpError::InvalidProof("unexpected ABI dynamic offset"));
    }
    let hook_data = decode_abi_bytes(args, offset)?;
    Ok(DecodedDepositForBurnWithHook {
        amount,
        destination_domain,
        mint_recipient,
        burn_token,
        destination_caller,
        max_fee,
        min_finality_threshold,
        hook_data,
    })
}

pub fn encode_receive_cctp(message: &[u8], attestation: &[u8]) -> Vec<u8> {
    let msg_pad = message.len().div_ceil(32) * 32;
    let att_pad = attestation.len().div_ceil(32) * 32;
    let msg_offset = 64u32;
    let att_offset = 64u32 + 32u32 + msg_pad as u32;
    let mut out = Vec::with_capacity(4 + 64 + 32 + msg_pad + 32 + att_pad);
    out.extend_from_slice(&RECEIVE_CCTP_SELECTOR);
    out.extend_from_slice(&u32_to_word32(msg_offset));
    out.extend_from_slice(&u32_to_word32(att_offset));
    out.extend_from_slice(&u32_to_word32(message.len() as u32));
    out.extend_from_slice(message);
    out.resize(4 + 64 + 32 + msg_pad, 0);
    out.extend_from_slice(&u32_to_word32(attestation.len() as u32));
    out.extend_from_slice(attestation);
    out.resize(4 + 64 + 32 + msg_pad + 32 + att_pad, 0);
    out
}

pub fn decode_receive_cctp_calldata(calldata: &[u8]) -> Result<DecodedReceiveCctp, CctpError> {
    if calldata.len() < 4 + 4 * 32 {
        return Err(CctpError::InvalidProof("receiveCctp calldata truncated"));
    }
    if calldata[0..4] != RECEIVE_CCTP_SELECTOR {
        return Err(CctpError::InvalidProof("unexpected receiveCctp selector"));
    }
    let args = &calldata[4..];
    let msg_offset = word32_to_u32(&read_word32(args, 0)?)? as usize;
    let att_offset = word32_to_u32(&read_word32(args, 32)?)? as usize;
    let message = decode_abi_bytes(args, msg_offset)?;
    let attestation = decode_abi_bytes(args, att_offset)?;
    Ok(DecodedReceiveCctp {
        message,
        attestation,
    })
}

pub fn parse_rfc3339_utc_seconds(ts: &str) -> Result<u64, CctpError> {
    let b = ts.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return Err(CctpError::InvalidProof("invalid RFC3339 UTC timestamp"));
    }
    let year: u64 = ts[0..4]
        .parse()
        .map_err(|_| CctpError::InvalidProof("invalid year"))?;
    let month: u64 = ts[5..7]
        .parse()
        .map_err(|_| CctpError::InvalidProof("invalid month"))?;
    let day: u64 = ts[8..10]
        .parse()
        .map_err(|_| CctpError::InvalidProof("invalid day"))?;
    let hour: u64 = ts[11..13]
        .parse()
        .map_err(|_| CctpError::InvalidProof("invalid hour"))?;
    let minute: u64 = ts[14..16]
        .parse()
        .map_err(|_| CctpError::InvalidProof("invalid minute"))?;
    let second: u64 = ts[17..19]
        .parse()
        .map_err(|_| CctpError::InvalidProof("invalid second"))?;
    if year < 1970 || !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
        return Err(CctpError::InvalidProof("RFC3339 field out of range"));
    }
    let max_day = days_in_month(year, month);
    if day < 1 || day > max_day {
        return Err(CctpError::InvalidProof("RFC3339 day out of range"));
    }

    let mut days = 0u64;
    for y in 1970..year {
        days += if is_leap_year(y) { 366 } else { 365 };
    }
    for m in 1..month {
        days += days_in_month(year, m);
    }
    days += day - 1;
    Ok(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

pub fn keccak256(data: &[u8]) -> [u8; 32] {
    const RC: [u64; 24] = [
        0x0000000000000001,
        0x0000000000008082,
        0x800000000000808a,
        0x8000000080008000,
        0x000000000000808b,
        0x0000000080000001,
        0x8000000080008081,
        0x8000000000008009,
        0x000000000000008a,
        0x0000000000000088,
        0x0000000080008009,
        0x000000008000000a,
        0x000000008000808b,
        0x800000000000008b,
        0x8000000000008089,
        0x8000000000008003,
        0x8000000000008002,
        0x8000000000000080,
        0x000000000000800a,
        0x800000008000000a,
        0x8000000080008081,
        0x8000000000008080,
        0x0000000080000001,
        0x8000000080008008,
    ];
    const RHO: [u32; 25] = [
        0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56,
        14,
    ];
    const PI: [usize; 25] = [
        0, 10, 20, 5, 15, 16, 1, 11, 21, 6, 7, 17, 2, 12, 22, 23, 8, 18, 3, 13, 14, 24, 9, 19, 4,
    ];

    let rate = 136usize;
    let mut padded = data.to_vec();
    padded.push(0x01);
    while !padded.len().is_multiple_of(rate) {
        padded.push(0);
    }
    let last = padded.len() - 1;
    padded[last] |= 0x80;

    let mut state = [0u64; 25];
    for block in padded.chunks_exact(rate) {
        for (i, word) in block.as_chunks::<8>().0.iter().enumerate() {
            state[i] ^= u64::from_le_bytes(*word);
        }
        for &rc in &RC {
            let mut c = [0u64; 5];
            for x in 0..5 {
                c[x] = state[x] ^ state[x + 5] ^ state[x + 10] ^ state[x + 15] ^ state[x + 20];
            }
            let mut d = [0u64; 5];
            for x in 0..5 {
                d[x] = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
            }
            for x in 0..5 {
                for y in 0..5 {
                    state[x + 5 * y] ^= d[x];
                }
            }
            let mut b = [0u64; 25];
            for (i, &pi_idx) in PI.iter().enumerate() {
                b[pi_idx] = state[i].rotate_left(RHO[i]);
            }
            for y in 0..5 {
                let off = 5 * y;
                for x in 0..5 {
                    state[off + x] = b[off + x] ^ ((!b[off + (x + 1) % 5]) & b[off + (x + 2) % 5]);
                }
            }
            state[0] ^= rc;
        }
    }

    let mut out = [0u8; 32];
    for i in 0..4 {
        out[i * 8..(i + 1) * 8].copy_from_slice(&state[i].to_le_bytes());
    }
    out
}

fn push_len_bytes(dst: &mut Vec<u8>, bytes: &[u8]) {
    dst.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    dst.extend_from_slice(bytes);
}

fn decode_hash32_hex(s: &str) -> Result<[u8; 32], CctpError> {
    let raw = crate::message::hex_decode_prefixed(s)?;
    if raw.len() != 32 {
        return Err(CctpError::InvalidHex);
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&raw);
    Ok(out)
}

fn encode_evm_envelope(chain_id: u64, to: &str, calldata: &[u8]) -> Vec<u8> {
    let to_bytes = parse_evm_address_hex(to).unwrap_or([0u8; 20]);
    let mut out = Vec::with_capacity(16 + 8 + 20 + 4 + calldata.len());
    out.extend_from_slice(b"EVM/CALL/1\0");
    out.extend_from_slice(&chain_id.to_be_bytes());
    out.extend_from_slice(&to_bytes);
    push_len_bytes(&mut out, calldata);
    out
}

fn u32_to_word32(v: u32) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[28..32].copy_from_slice(&v.to_be_bytes());
    out
}

fn read_word32(buf: &[u8], offset: usize) -> Result<[u8; 32], CctpError> {
    if offset + 32 > buf.len() {
        return Err(CctpError::InvalidProof("ABI word out of bounds"));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&buf[offset..offset + 32]);
    Ok(out)
}

fn word32_to_u32(word: &[u8; 32]) -> Result<u32, CctpError> {
    if word[..28] != [0u8; 28] {
        return Err(CctpError::AmountOverflow);
    }
    Ok(u32::from_be_bytes([word[28], word[29], word[30], word[31]]))
}

fn decode_abi_bytes(args: &[u8], offset: usize) -> Result<Vec<u8>, CctpError> {
    let len_word = read_word32(args, offset)?;
    let len = word32_to_u32(&len_word)? as usize;
    let start = offset + 32;
    let end = start.checked_add(len).ok_or(CctpError::AmountOverflow)?;
    if end > args.len() {
        return Err(CctpError::InvalidProof("ABI bytes length out of bounds"));
    }
    Ok(args[start..end].to_vec())
}

fn is_leap_year(y: u64) -> bool {
    (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400)
}

fn days_in_month(y: u64, m: u64) -> u64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}
