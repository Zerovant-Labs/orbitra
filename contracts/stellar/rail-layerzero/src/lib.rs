#![no_std]
#![allow(clippy::too_many_arguments)]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error,
    token::TokenClient, Address, Bytes, BytesN, Env, String,
};

pub const ROUTE_OFT_OUTBOUND: u32 = 3;
pub const STELLAR_TESTNET_EID: u32 = 40_600;
pub const SEPOLIA_EID: u32 = 40_161;
pub const SEPOLIA_CHAIN_ID: u64 = 11_155_111;
pub const STELLAR_DECIMALS: u32 = 7;
pub const SHARED_DECIMALS: u32 = 6;
pub const DECIMAL_CONVERSION_RATE: i128 = 10;
pub const OUTBOUND_MIN_ATOMIC_STELLAR: i128 = 10;
pub const OUTBOUND_MAX_ATOMIC_STELLAR: i128 = 10_000_000;
pub const ACTION_TRANSFER: u32 = 0;
pub const DEFAULT_LZ_RECEIVE_GAS: u128 = 800_000;

pub const STELLAR_TESTNET_PASSPHRASE: &[u8] = b"Test SDF Network ; September 2015";
pub const SOURCE_ASSET_ORBLZ: &[u8] = b"runtime:ORBLZ:SAC";
pub const DEST_ASSET_ORBLZ: &[u8] = b"runtime:ORBLZ:OFT";

pub const STELLAR_ENDPOINT: &str = "CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV";
pub const STELLAR_EXECUTOR: &str = "CCAVZ7ESAV3PDJ6PISRCXVZCXFFH4NGI7K7MVMZZDR33LC5AD3UPZATT";
pub const STELLAR_LZ_LABS_DVN: &str = "CB7EWGPRGD3R3CD2DIYIVXMOEFDINVBGBFFQLFMEMXFWJFJIMHA7ZLSA";
pub const STELLAR_XLM_SAC: &str = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidEndpoint = 3,
    InvalidPeer = 4,
    InvalidBeneficiary = 5,
    DustAmount = 6,
    AmountOutOfBounds = 7,
    SlippageMismatch = 8,
    NonEmptyComposeMsg = 9,
    NonEmptyOftCmd = 10,
    InvalidNativeFee = 11,
    BackingOverflow = 12,
    ProviderFailed = 13,
    Unavailable = 14,
    ReplayDetected = 15,
}

pub struct Foundation;

impl Foundation {
    pub fn foundation_status() -> Result<(), Error> {
        Err(Error::Unavailable)
    }
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Config,
    LockedBacking,
    XlmSac,
    EpochBytes,
    LastNonce,
    UsedDigest(BytesN<32>),
}

const INSTANCE_TTL_THRESHOLD: u32 = 17_280;
const INSTANCE_TTL_EXTEND: u32 = 518_400;
/// The treasury ends every deadline by the next UTC midnight, far inside the replay key's TTL.
const MAX_DEADLINE_WINDOW_SECS: u64 = 86_400;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoundIntent {
    pub epoch: BytesN<32>,
    pub org: BytesN<16>,
    pub treasury: Address,
    pub network_hash: BytesN<32>,
    pub version: u32,
    pub policy_hash: BytesN<32>,
    pub proposer: Address,
    pub grant_id: BytesN<32>,
    pub route: u32,
    pub chain_id: u64,
    pub source_asset: Bytes,
    pub destination_asset: Bytes,
    pub gross: i128,
    pub beneficiary: BytesN<20>,
    pub action: u32,
    pub handler: BytesN<20>,
    pub minimum: i128,
    pub fee_cap: i128,
    pub native_cap: i128,
    pub quote_hash: BytesN<32>,
    pub nonce: BytesN<32>,
    pub deadline: u64,
}

#[contractevent(topics = ["orb1", "OftDispatched"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftDispatched {
    pub digest: BytesN<32>,
    pub guid: BytesN<32>,
    pub lz_nonce: u64,
    pub gross: i128,
    pub amount_sd_6: u64,
    pub native_fee_xlm: i128,
}

#[allow(dead_code, clippy::too_many_arguments)]
mod lz_endpoint_client {
    use soroban_sdk::{contractclient, contracttype, Address, Bytes, BytesN, Env};

    #[contracttype]
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct MessagingParams {
        pub dst_eid: u32,
        pub message: Bytes,
        pub options: Bytes,
        pub pay_in_zro: bool,
        pub receiver: BytesN<32>,
    }

    #[contracttype]
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct MessagingFee {
        pub native_fee: i128,
        pub zro_fee: i128,
    }

    #[contracttype]
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct MessagingReceipt {
        pub fee: MessagingFee,
        pub guid: BytesN<32>,
        pub nonce: u64,
    }

    #[contractclient(name = "EndpointV2Client")]
    pub trait EndpointV2 {
        fn quote(env: Env, sender: Address, params: MessagingParams) -> MessagingFee;
        fn send(
            env: Env,
            sender: Address,
            params: MessagingParams,
            refund_address: Address,
        ) -> MessagingReceipt;
    }
}

use lz_endpoint_client::{EndpointV2Client, MessagingFee, MessagingParams, MessagingReceipt};

pub trait BoundOftEndpoint {
    fn quote(&mut self, env: &Env, params: &MessagingParams) -> Result<MessagingFee, Error>;
    fn transfer_and_send(
        &mut self,
        env: &Env,
        config: &OftConfig,
        xlm_sac: &Address,
        treasury: &Address,
        operator: &Address,
        gross: i128,
        native_fee: i128,
        params: &MessagingParams,
    ) -> Result<MessagingReceipt, Error>;
    fn emit_bound_events(&mut self, env: &Env, locked: OftLocked, dispatched: OftDispatched) {
        locked.publish(env);
        dispatched.publish(env);
    }
}

struct SorobanBoundOftEndpoint {
    self_addr: Address,
    endpoint: Address,
}

impl BoundOftEndpoint for SorobanBoundOftEndpoint {
    fn quote(&mut self, env: &Env, params: &MessagingParams) -> Result<MessagingFee, Error> {
        Ok(EndpointV2Client::new(env, &self.endpoint).quote(&self.self_addr, params))
    }

    fn transfer_and_send(
        &mut self,
        env: &Env,
        config: &OftConfig,
        xlm_sac: &Address,
        treasury: &Address,
        operator: &Address,
        gross: i128,
        native_fee: i128,
        params: &MessagingParams,
    ) -> Result<MessagingReceipt, Error> {
        TokenClient::new(env, &config.sac_token).transfer(treasury, &self.self_addr, &gross);
        TokenClient::new(env, xlm_sac).transfer(operator, &config.endpoint, &native_fee);
        Ok(EndpointV2Client::new(env, &self.endpoint).send(&self.self_addr, params, operator))
    }
}

#[allow(clippy::too_many_arguments)]
pub fn execute_bound_oft_with<P: BoundOftEndpoint>(
    env: &Env,
    config: &OftConfig,
    xlm_sac: &Address,
    epoch_bytes: &BytesN<32>,
    locked_backing_7: &mut i128,
    treasury: &Address,
    intent: &BoundIntent,
    operator: &Address,
    now_timestamp: u64,
    endpoint: &mut P,
) -> Result<(BytesN<32>, u64), Error> {
    validate_config(env, config)?;

    if treasury != &config.treasury || intent.treasury != config.treasury {
        return Err(Error::InvalidEndpoint);
    }
    if operator == &config.treasury
        || operator == &config.endpoint
        || operator == &config.sac_token
        || operator == xlm_sac
        || operator.to_string().len() != 56
    {
        return Err(Error::InvalidEndpoint);
    }
    if &intent.epoch != epoch_bytes {
        return Err(Error::ProviderFailed);
    }
    let expected_network_hash: BytesN<32> = env
        .crypto()
        .sha256(&Bytes::from_slice(env, STELLAR_TESTNET_PASSPHRASE))
        .into();
    if intent.network_hash != expected_network_hash {
        return Err(Error::ProviderFailed);
    }
    if intent.route != ROUTE_OFT_OUTBOUND || intent.chain_id != SEPOLIA_CHAIN_ID {
        return Err(Error::ProviderFailed);
    }
    if intent.source_asset != Bytes::from_slice(env, SOURCE_ASSET_ORBLZ)
        || intent.destination_asset != Bytes::from_slice(env, DEST_ASSET_ORBLZ)
    {
        return Err(Error::ProviderFailed);
    }
    if intent.action != ACTION_TRANSFER || intent.handler != BytesN::from_array(env, &[0u8; 20]) {
        return Err(Error::InvalidBeneficiary);
    }
    if is_zero_20(&intent.beneficiary) {
        return Err(Error::InvalidBeneficiary);
    }
    if is_all_zero(&intent.nonce) || now_timestamp >= intent.deadline {
        return Err(Error::ProviderFailed);
    }
    if intent.deadline - now_timestamp > MAX_DEADLINE_WINDOW_SECS {
        return Err(Error::ProviderFailed);
    }
    if intent.fee_cap != 0 {
        return Err(Error::SlippageMismatch);
    }
    if intent.native_cap <= 0 {
        return Err(Error::InvalidNativeFee);
    }
    if intent.gross <= 0 {
        return Err(Error::AmountOutOfBounds);
    }
    if intent.gross % DECIMAL_CONVERSION_RATE != 0 {
        return Err(Error::DustAmount);
    }
    if !(OUTBOUND_MIN_ATOMIC_STELLAR..=OUTBOUND_MAX_ATOMIC_STELLAR).contains(&intent.gross) {
        return Err(Error::AmountOutOfBounds);
    }

    let shared = intent.gross / DECIMAL_CONVERSION_RATE;
    if intent.minimum <= 0 || intent.minimum > shared {
        return Err(Error::SlippageMismatch);
    }
    let amount_sd_6 = u64::try_from(shared).map_err(|_| Error::AmountOutOfBounds)?;

    let new_locked_backing_7 = locked_backing_7
        .checked_add(intent.gross)
        .ok_or(Error::BackingOverflow)?;

    let digest = compute_intent_digest(env, intent)?;
    let to_evm_b32 = evm_20_to_b32(env, &intent.beneficiary);
    let params = build_messaging_params(env, &config.remote_peer_b32, &to_evm_b32, amount_sd_6);

    let quoted = endpoint.quote(env, &params)?;
    if quoted.zro_fee != 0 || quoted.native_fee <= 0 || quoted.native_fee > intent.native_cap {
        return Err(Error::InvalidNativeFee);
    }

    let receipt = endpoint.transfer_and_send(
        env,
        config,
        xlm_sac,
        treasury,
        operator,
        intent.gross,
        quoted.native_fee,
        &params,
    )?;

    *locked_backing_7 = new_locked_backing_7;
    endpoint.emit_bound_events(
        env,
        OftLocked {
            caller: treasury.clone(),
            epoch: config.epoch,
            nonce: receipt.nonce,
            amount_ld_7: intent.gross,
            amount_sd_6,
            locked_backing_7: new_locked_backing_7,
            to_evm_b32,
            remote_peer_b32: config.remote_peer_b32.clone(),
            native_fee_xlm: receipt.fee.native_fee,
        },
        OftDispatched {
            digest,
            guid: receipt.guid.clone(),
            lz_nonce: receipt.nonce,
            gross: intent.gross,
            amount_sd_6,
            native_fee_xlm: receipt.fee.native_fee,
        },
    );

    Ok((receipt.guid, receipt.nonce))
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftConfig {
    pub treasury: Address,
    pub endpoint: Address,
    pub sac_token: Address,
    pub remote_peer_b32: BytesN<32>,
    pub epoch: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftSendReceipt {
    pub nonce: u64,
    pub amount_ld_7: i128,
    pub amount_sd_6: u64,
    pub locked_backing_7: i128,
    pub epoch: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftLocked {
    #[topic]
    pub caller: Address,
    #[topic]
    pub epoch: u64,
    pub nonce: u64,
    pub amount_ld_7: i128,
    pub amount_sd_6: u64,
    pub locked_backing_7: i128,
    pub to_evm_b32: BytesN<32>,
    pub remote_peer_b32: BytesN<32>,
    pub native_fee_xlm: i128,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftSendRequest {
    pub caller: Address,
    pub nonce: u64,
    pub amount_ld_7: i128,
    pub min_amount_ld_7: i128,
    pub to_evm_b32: BytesN<32>,
    pub native_fee_xlm: i128,
    pub compose_msg: Bytes,
    pub oft_cmd: Bytes,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftDispatch {
    pub caller: Address,
    pub nonce: u64,
    pub amount_ld_7: i128,
    pub amount_sd_6: u64,
    pub to_evm_b32: BytesN<32>,
    pub native_fee_xlm: i128,
}

pub trait OftEndpointProvider {
    fn send(&mut self, env: &Env, config: &OftConfig, dispatch: &OftDispatch) -> Result<(), Error>;

    fn emit_locked(&mut self, env: &Env, event: OftLocked) {
        event.publish(env);
    }
}

pub struct SorobanEndpointProvider;

impl OftEndpointProvider for SorobanEndpointProvider {
    fn send(&mut self, env: &Env, config: &OftConfig, dispatch: &OftDispatch) -> Result<(), Error> {
        let self_addr = env.current_contract_address();
        let sac_client = TokenClient::new(env, &config.sac_token);
        sac_client.transfer(&dispatch.caller, &self_addr, &dispatch.amount_ld_7);

        let xlm_sac = env
            .storage()
            .instance()
            .get(&DataKey::XlmSac)
            .unwrap_or_else(|| Address::from_string(&String::from_str(env, STELLAR_XLM_SAC)));
        let params = build_messaging_params(
            env,
            &config.remote_peer_b32,
            &dispatch.to_evm_b32,
            dispatch.amount_sd_6,
        );
        let endpoint = EndpointV2Client::new(env, &config.endpoint);
        let quoted = endpoint.quote(&self_addr, &params);
        if quoted.zro_fee != 0
            || quoted.native_fee <= 0
            || quoted.native_fee > dispatch.native_fee_xlm
        {
            return Err(Error::InvalidNativeFee);
        }
        TokenClient::new(env, &xlm_sac).transfer(
            &dispatch.caller,
            &config.endpoint,
            &quoted.native_fee,
        );
        let _ = endpoint.send(&self_addr, &params, &dispatch.caller);
        Ok(())
    }
}

fn is_all_zero(bytes: &BytesN<32>) -> bool {
    bytes.to_array().iter().all(|&b| b == 0)
}

fn is_zero_20(bytes: &BytesN<20>) -> bool {
    bytes.to_array() == [0u8; 20]
}

fn evm_20_to_b32(env: &Env, addr: &BytesN<20>) -> BytesN<32> {
    let mut out = [0u8; 32];
    out[12..32].copy_from_slice(&addr.to_array());
    BytesN::from_array(env, &out)
}

fn encode_oft_message(env: &Env, to_evm_b32: &BytesN<32>, amount_sd_6: u64) -> Bytes {
    let mut raw = [0u8; 40];
    raw[0..32].copy_from_slice(&to_evm_b32.to_array());
    raw[32..40].copy_from_slice(&amount_sd_6.to_be_bytes());
    Bytes::from_slice(env, &raw)
}

fn encode_type3_lz_receive_options(env: &Env, gas: u128) -> Bytes {
    let mut raw = [0u8; 22];
    raw[0..2].copy_from_slice(&3u16.to_be_bytes());
    raw[2] = 1u8;
    raw[3..5].copy_from_slice(&17u16.to_be_bytes());
    raw[5] = 1u8;
    raw[6..22].copy_from_slice(&gas.to_be_bytes());
    Bytes::from_slice(env, &raw)
}

fn build_messaging_params(
    env: &Env,
    remote_peer_b32: &BytesN<32>,
    to_evm_b32: &BytesN<32>,
    amount_sd_6: u64,
) -> MessagingParams {
    MessagingParams {
        dst_eid: SEPOLIA_EID,
        message: encode_oft_message(env, to_evm_b32, amount_sd_6),
        options: encode_type3_lz_receive_options(env, DEFAULT_LZ_RECEIVE_GAS),
        pay_in_zro: false,
        receiver: remote_peer_b32.clone(),
    }
}

fn append_address_strkey(env: &Env, dst: &mut Bytes, addr: &Address) -> Result<(), Error> {
    let s = addr.to_string();
    if s.len() != 56 {
        return Err(Error::InvalidEndpoint);
    }
    let mut buf = [0u8; 56];
    s.copy_into_slice(&mut buf);
    dst.extend_from_slice(&56u32.to_be_bytes());
    dst.append(&Bytes::from_slice(env, &buf));
    Ok(())
}

fn append_len_bytes(dst: &mut Bytes, data: &Bytes) {
    dst.extend_from_slice(&data.len().to_be_bytes());
    dst.append(data);
}

fn compute_intent_digest(env: &Env, intent: &BoundIntent) -> Result<BytesN<32>, Error> {
    let mut preimage = Bytes::new(env);
    preimage.extend_from_slice(b"ORBITRA/INTENT/1\0");
    preimage.append(&Bytes::from_slice(env, &intent.epoch.to_array()));
    preimage.append(&Bytes::from_slice(env, &intent.org.to_array()));
    append_address_strkey(env, &mut preimage, &intent.treasury)?;
    preimage.append(&Bytes::from_slice(env, &intent.network_hash.to_array()));
    preimage.extend_from_slice(&intent.version.to_be_bytes());
    preimage.append(&Bytes::from_slice(env, &intent.policy_hash.to_array()));
    append_address_strkey(env, &mut preimage, &intent.proposer)?;
    preimage.append(&Bytes::from_slice(env, &intent.grant_id.to_array()));
    preimage.extend_from_slice(&intent.route.to_be_bytes());
    preimage.extend_from_slice(&intent.chain_id.to_be_bytes());
    append_len_bytes(&mut preimage, &intent.source_asset);
    append_len_bytes(&mut preimage, &intent.destination_asset);
    preimage.extend_from_slice(&intent.gross.to_be_bytes());
    preimage.append(&Bytes::from_slice(env, &intent.beneficiary.to_array()));
    preimage.extend_from_slice(&intent.action.to_be_bytes());
    preimage.append(&Bytes::from_slice(env, &intent.handler.to_array()));
    preimage.extend_from_slice(&intent.minimum.to_be_bytes());
    preimage.extend_from_slice(&intent.fee_cap.to_be_bytes());
    preimage.extend_from_slice(&intent.native_cap.to_be_bytes());
    preimage.append(&Bytes::from_slice(env, &intent.quote_hash.to_array()));
    preimage.append(&Bytes::from_slice(env, &intent.nonce.to_array()));
    preimage.extend_from_slice(&intent.deadline.to_be_bytes());
    Ok(env.crypto().sha256(&preimage).into())
}

fn is_valid_evm_beneficiary(bytes: &BytesN<32>) -> bool {
    let raw = bytes.to_array();
    let prefix_zero = raw[..12].iter().all(|&b| b == 0);
    let addr_nonzero = raw[12..].iter().any(|&b| b != 0);
    prefix_zero && addr_nonzero
}

pub fn validate_config(env: &Env, config: &OftConfig) -> Result<(), Error> {
    let pinned_endpoint = Address::from_string(&String::from_str(env, STELLAR_ENDPOINT));
    if config.endpoint != pinned_endpoint {
        return Err(Error::InvalidEndpoint);
    }
    if is_all_zero(&config.remote_peer_b32) {
        return Err(Error::InvalidPeer);
    }
    Ok(())
}

pub fn execute_oft_with<P: OftEndpointProvider>(
    env: &Env,
    config: &OftConfig,
    locked_backing_7: &mut i128,
    request: &OftSendRequest,
    provider: &mut P,
) -> Result<OftSendReceipt, Error> {
    validate_config(env, config)?;

    if request.amount_ld_7 <= 0 {
        return Err(Error::AmountOutOfBounds);
    }

    // Strict dust rejection BEFORE any OFT decimal rounding or provider call.
    if request.amount_ld_7 % DECIMAL_CONVERSION_RATE != 0 {
        return Err(Error::DustAmount);
    }

    if !(OUTBOUND_MIN_ATOMIC_STELLAR..=OUTBOUND_MAX_ATOMIC_STELLAR).contains(&request.amount_ld_7) {
        return Err(Error::AmountOutOfBounds);
    }

    if request.min_amount_ld_7 != request.amount_ld_7 {
        return Err(Error::SlippageMismatch);
    }

    if !request.compose_msg.is_empty() {
        return Err(Error::NonEmptyComposeMsg);
    }

    if !request.oft_cmd.is_empty() {
        return Err(Error::NonEmptyOftCmd);
    }

    if request.native_fee_xlm <= 0 {
        return Err(Error::InvalidNativeFee);
    }

    if !is_valid_evm_beneficiary(&request.to_evm_b32) {
        return Err(Error::InvalidBeneficiary);
    }

    let amount_sd_6 = u64::try_from(request.amount_ld_7 / DECIMAL_CONVERSION_RATE)
        .map_err(|_| Error::AmountOutOfBounds)?;

    let new_locked_backing_7 = locked_backing_7
        .checked_add(request.amount_ld_7)
        .ok_or(Error::BackingOverflow)?;

    let dispatch = OftDispatch {
        caller: request.caller.clone(),
        nonce: request.nonce,
        amount_ld_7: request.amount_ld_7,
        amount_sd_6,
        to_evm_b32: request.to_evm_b32.clone(),
        native_fee_xlm: request.native_fee_xlm,
    };

    provider.send(env, config, &dispatch)?;

    *locked_backing_7 = new_locked_backing_7;

    let event = OftLocked {
        caller: request.caller.clone(),
        epoch: config.epoch,
        nonce: request.nonce,
        amount_ld_7: request.amount_ld_7,
        amount_sd_6,
        locked_backing_7: new_locked_backing_7,
        to_evm_b32: request.to_evm_b32.clone(),
        remote_peer_b32: config.remote_peer_b32.clone(),
        native_fee_xlm: request.native_fee_xlm,
    };
    provider.emit_locked(env, event);

    Ok(OftSendReceipt {
        nonce: request.nonce,
        amount_ld_7: request.amount_ld_7,
        amount_sd_6,
        locked_backing_7: new_locked_backing_7,
        epoch: config.epoch,
    })
}

#[contract]
pub struct OftRailContract;

#[contractimpl]
impl OftRailContract {
    pub fn __constructor(
        env: Env,
        treasury: Address,
        endpoint: Address,
        xlm_sac: Address,
        sac_token: Address,
        remote_peer_b32: BytesN<32>,
        epoch: BytesN<32>,
    ) {
        if treasury == endpoint
            || treasury == sac_token
            || endpoint == sac_token
            || xlm_sac == sac_token
            || xlm_sac == endpoint
        {
            panic_with_error!(&env, Error::InvalidEndpoint);
        }
        if treasury.to_string().len() != 56
            || endpoint.to_string().len() != 56
            || xlm_sac.to_string().len() != 56
            || sac_token.to_string().len() != 56
        {
            panic_with_error!(&env, Error::InvalidEndpoint);
        }
        if is_all_zero(&epoch) {
            panic_with_error!(&env, Error::ProviderFailed);
        }
        let config = OftConfig {
            treasury,
            endpoint,
            sac_token,
            remote_peer_b32,
            epoch: 1,
        };
        if let Err(err) = validate_config(&env, &config) {
            panic_with_error!(&env, err);
        }

        let store = env.storage().instance();
        store.set(&DataKey::Config, &config);
        store.set(&DataKey::XlmSac, &xlm_sac);
        store.set(&DataKey::EpochBytes, &epoch);
        env.storage()
            .persistent()
            .set(&DataKey::LockedBacking, &0i128);
        env.storage().persistent().set(&DataKey::LastNonce, &0u64);
    }

    pub fn quote_send(env: Env, beneficiary: BytesN<20>, gross: i128) -> Result<i128, Error> {
        let config: OftConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(Error::NotInitialized)?;
        validate_config(&env, &config)?;

        if is_zero_20(&beneficiary) {
            return Err(Error::InvalidBeneficiary);
        }
        if gross <= 0 {
            return Err(Error::AmountOutOfBounds);
        }
        if gross % DECIMAL_CONVERSION_RATE != 0 {
            return Err(Error::DustAmount);
        }
        if !(OUTBOUND_MIN_ATOMIC_STELLAR..=OUTBOUND_MAX_ATOMIC_STELLAR).contains(&gross) {
            return Err(Error::AmountOutOfBounds);
        }

        let amount_sd_6 =
            u64::try_from(gross / DECIMAL_CONVERSION_RATE).map_err(|_| Error::AmountOutOfBounds)?;
        let to_evm_b32 = evm_20_to_b32(&env, &beneficiary);
        let params =
            build_messaging_params(&env, &config.remote_peer_b32, &to_evm_b32, amount_sd_6);
        let fee = EndpointV2Client::new(&env, &config.endpoint)
            .quote(&env.current_contract_address(), &params);
        if fee.zro_fee != 0 || fee.native_fee <= 0 {
            return Err(Error::InvalidNativeFee);
        }
        Ok(fee.native_fee)
    }

    pub fn send_oft(
        env: Env,
        treasury: Address,
        intent: BoundIntent,
        operator: Address,
    ) -> Result<BytesN<32>, Error> {
        treasury.require_auth();
        operator.require_auth();

        let store = env.storage().instance();
        let config: OftConfig = store.get(&DataKey::Config).ok_or(Error::NotInitialized)?;
        let xlm_sac: Address = store.get(&DataKey::XlmSac).ok_or(Error::NotInitialized)?;
        let epoch_bytes: BytesN<32> = store
            .get(&DataKey::EpochBytes)
            .ok_or(Error::NotInitialized)?;
        let mut locked_backing_7: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::LockedBacking)
            .unwrap_or(0);

        let mut endpoint = SorobanBoundOftEndpoint {
            self_addr: env.current_contract_address(),
            endpoint: config.endpoint.clone(),
        };
        // Keyed on the intent: the endpoint gives every send a new guid.
        let digest_key = DataKey::UsedDigest(compute_intent_digest(&env, &intent)?);
        if env.storage().persistent().has(&digest_key) {
            return Err(Error::ReplayDetected);
        }

        let (guid, nonce) = execute_bound_oft_with(
            &env,
            &config,
            &xlm_sac,
            &epoch_bytes,
            &mut locked_backing_7,
            &treasury,
            &intent,
            &operator,
            env.ledger().timestamp(),
            &mut endpoint,
        )?;

        env.storage().persistent().set(&digest_key, &true);
        env.storage().persistent().extend_ttl(
            &digest_key,
            INSTANCE_TTL_EXTEND,
            INSTANCE_TTL_EXTEND,
        );
        env.storage()
            .persistent()
            .set(&DataKey::LockedBacking, &locked_backing_7);
        env.storage().persistent().extend_ttl(
            &DataKey::LockedBacking,
            INSTANCE_TTL_THRESHOLD,
            INSTANCE_TTL_EXTEND,
        );
        env.storage().persistent().set(&DataKey::LastNonce, &nonce);
        env.storage().persistent().extend_ttl(
            &DataKey::LastNonce,
            INSTANCE_TTL_THRESHOLD,
            INSTANCE_TTL_EXTEND,
        );
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_TTL_THRESHOLD, INSTANCE_TTL_EXTEND);

        Ok(guid)
    }

    pub fn treasury(env: Env) -> Result<Address, Error> {
        let cfg: OftConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(Error::NotInitialized)?;
        Ok(cfg.treasury)
    }

    pub fn provider(env: Env) -> Result<Address, Error> {
        let cfg: OftConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(Error::NotInitialized)?;
        Ok(cfg.endpoint)
    }

    pub fn token(env: Env) -> Result<Address, Error> {
        let cfg: OftConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(Error::NotInitialized)?;
        Ok(cfg.sac_token)
    }

    pub fn xlm_token(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::XlmSac)
            .ok_or(Error::NotInitialized)
    }

    pub fn peer(env: Env) -> Result<BytesN<32>, Error> {
        let cfg: OftConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(Error::NotInitialized)?;
        Ok(cfg.remote_peer_b32)
    }

    pub fn epoch(env: Env) -> Result<BytesN<32>, Error> {
        env.storage()
            .instance()
            .get(&DataKey::EpochBytes)
            .ok_or(Error::NotInitialized)
    }

    pub fn last_nonce(env: Env) -> u64 {
        env.storage()
            .persistent()
            .get(&DataKey::LastNonce)
            .unwrap_or(0)
    }

    pub fn get_config(env: Env) -> Result<OftConfig, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(Error::NotInitialized)
    }

    pub fn get_locked_backing(env: Env) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::LockedBacking)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STELLAR_TREASURY: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
    const STELLAR_SAC_TOKEN: &str = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";

    #[derive(Default)]
    struct MockEndpointProvider {
        send_calls: u32,
        emitted_count: u32,
        last_dispatch: Option<OftDispatch>,
        last_event: Option<OftLocked>,
        fail_with: Option<Error>,
    }

    impl OftEndpointProvider for MockEndpointProvider {
        fn send(
            &mut self,
            _env: &Env,
            _config: &OftConfig,
            dispatch: &OftDispatch,
        ) -> Result<(), Error> {
            self.send_calls += 1;
            if let Some(err) = self.fail_with {
                return Err(err);
            }
            self.last_dispatch = Some(dispatch.clone());
            Ok(())
        }

        fn emit_locked(&mut self, _env: &Env, event: OftLocked) {
            self.emitted_count += 1;
            self.last_event = Some(event);
        }
    }

    fn left_padded_evm_b32(env: &Env, fill: u8) -> BytesN<32> {
        let mut raw = [0u8; 32];
        for byte in &mut raw[12..] {
            *byte = fill;
        }
        BytesN::from_array(env, &raw)
    }

    fn valid_config(env: &Env) -> OftConfig {
        OftConfig {
            treasury: Address::from_string(&String::from_str(env, STELLAR_TREASURY)),
            endpoint: Address::from_string(&String::from_str(env, STELLAR_ENDPOINT)),
            sac_token: Address::from_string(&String::from_str(env, STELLAR_SAC_TOKEN)),
            remote_peer_b32: left_padded_evm_b32(env, 0xAB),
            epoch: 7,
        }
    }

    fn valid_request(env: &Env, nonce: u64, amount_ld_7: i128) -> OftSendRequest {
        OftSendRequest {
            caller: Address::from_string(&String::from_str(env, STELLAR_TREASURY)),
            nonce,
            amount_ld_7,
            min_amount_ld_7: amount_ld_7,
            to_evm_b32: left_padded_evm_b32(env, 0x42),
            native_fee_xlm: 500_000,
            compose_msg: Bytes::new(env),
            oft_cmd: Bytes::new(env),
        }
    }

    #[test]
    fn rejects_foundation_invocation() {
        assert_eq!(Foundation::foundation_status(), Err(Error::Unavailable));
    }

    #[test]
    fn rejects_dust_before_provider_call() {
        let env = Env::default();
        let config = valid_config(&env);
        let request = valid_request(&env, 1, 1_000_005);
        let mut locked_backing_7 = 0i128;
        let mut mock = MockEndpointProvider::default();

        let result = execute_oft_with(&env, &config, &mut locked_backing_7, &request, &mut mock);

        assert_eq!(result, Err(Error::DustAmount));
        assert_eq!(mock.send_calls, 0);
        assert_eq!(mock.emitted_count, 0);
        assert_eq!(locked_backing_7, 0);
    }

    #[test]
    fn rejects_invalid_endpoint_peer_and_payload_guards() {
        let env = Env::default();
        let mut locked_backing_7 = 0i128;
        let mut mock = MockEndpointProvider::default();

        // Wrong (non-pinned) Stellar LayerZero endpoint.
        let mut bad_endpoint_cfg = valid_config(&env);
        bad_endpoint_cfg.endpoint = Address::from_string(&String::from_str(&env, STELLAR_EXECUTOR));
        let req = valid_request(&env, 1, 1_000_000);
        assert_eq!(
            execute_oft_with(
                &env,
                &bad_endpoint_cfg,
                &mut locked_backing_7,
                &req,
                &mut mock
            ),
            Err(Error::InvalidEndpoint)
        );

        // Zero remote peer.
        let mut zero_peer_cfg = valid_config(&env);
        zero_peer_cfg.remote_peer_b32 = BytesN::from_array(&env, &[0u8; 32]);
        assert_eq!(
            execute_oft_with(&env, &zero_peer_cfg, &mut locked_backing_7, &req, &mut mock),
            Err(Error::InvalidPeer)
        );

        let good_cfg = valid_config(&env);

        // Non-left-padded beneficiary (dirty upper 12 bytes).
        let mut bad_beneficiary_req = valid_request(&env, 2, 1_000_000);
        bad_beneficiary_req.to_evm_b32 = BytesN::from_array(&env, &[0x11u8; 32]);
        assert_eq!(
            execute_oft_with(
                &env,
                &good_cfg,
                &mut locked_backing_7,
                &bad_beneficiary_req,
                &mut mock
            ),
            Err(Error::InvalidBeneficiary)
        );

        // All-zero beneficiary.
        bad_beneficiary_req.to_evm_b32 = BytesN::from_array(&env, &[0u8; 32]);
        assert_eq!(
            execute_oft_with(
                &env,
                &good_cfg,
                &mut locked_backing_7,
                &bad_beneficiary_req,
                &mut mock
            ),
            Err(Error::InvalidBeneficiary)
        );

        // Non-empty compose_msg.
        let mut compose_req = valid_request(&env, 3, 1_000_000);
        compose_req.compose_msg = Bytes::from_slice(&env, &[0xDE, 0xAD]);
        assert_eq!(
            execute_oft_with(
                &env,
                &good_cfg,
                &mut locked_backing_7,
                &compose_req,
                &mut mock
            ),
            Err(Error::NonEmptyComposeMsg)
        );

        // Non-empty oft_cmd.
        let mut cmd_req = valid_request(&env, 4, 1_000_000);
        cmd_req.oft_cmd = Bytes::from_slice(&env, &[0x01]);
        assert_eq!(
            execute_oft_with(&env, &good_cfg, &mut locked_backing_7, &cmd_req, &mut mock),
            Err(Error::NonEmptyOftCmd)
        );

        // Slippage mismatch (min_amount_ld_7 != amount_ld_7).
        let mut slippage_req = valid_request(&env, 5, 1_000_000);
        slippage_req.min_amount_ld_7 = 999_990;
        assert_eq!(
            execute_oft_with(
                &env,
                &good_cfg,
                &mut locked_backing_7,
                &slippage_req,
                &mut mock
            ),
            Err(Error::SlippageMismatch)
        );

        // Above OUTBOUND_MAX_ATOMIC_STELLAR bound.
        let over_max_req = valid_request(&env, 6, OUTBOUND_MAX_ATOMIC_STELLAR + 10);
        assert_eq!(
            execute_oft_with(
                &env,
                &good_cfg,
                &mut locked_backing_7,
                &over_max_req,
                &mut mock
            ),
            Err(Error::AmountOutOfBounds)
        );

        assert_eq!(mock.send_calls, 0);
        assert_eq!(mock.emitted_count, 0);
        assert_eq!(locked_backing_7, 0);
    }

    #[test]
    fn valid_lock_updates_backing_and_emits_oft_locked() {
        let env = Env::default();
        let config = valid_config(&env);
        let mut locked_backing_7 = 0i128;
        let mut mock = MockEndpointProvider::default();

        let req1 = valid_request(&env, 1, 1_000_000);
        let receipt1 = execute_oft_with(&env, &config, &mut locked_backing_7, &req1, &mut mock)
            .expect("valid lock 1 must succeed");

        assert_eq!(
            receipt1,
            OftSendReceipt {
                nonce: 1,
                amount_ld_7: 1_000_000,
                amount_sd_6: 100_000,
                locked_backing_7: 1_000_000,
                epoch: 7,
            }
        );
        assert_eq!(locked_backing_7, 1_000_000);
        assert_eq!(mock.send_calls, 1);
        assert_eq!(mock.emitted_count, 1);
        assert_eq!(
            mock.last_dispatch,
            Some(OftDispatch {
                caller: req1.caller.clone(),
                nonce: 1,
                amount_ld_7: 1_000_000,
                amount_sd_6: 100_000,
                to_evm_b32: req1.to_evm_b32.clone(),
                native_fee_xlm: 500_000,
            })
        );
        assert_eq!(
            mock.last_event,
            Some(OftLocked {
                caller: req1.caller.clone(),
                epoch: 7,
                nonce: 1,
                amount_ld_7: 1_000_000,
                amount_sd_6: 100_000,
                locked_backing_7: 1_000_000,
                to_evm_b32: req1.to_evm_b32.clone(),
                remote_peer_b32: config.remote_peer_b32.clone(),
                native_fee_xlm: 500_000,
            })
        );

        let req2 = valid_request(&env, 2, 250_000);
        let receipt2 = execute_oft_with(&env, &config, &mut locked_backing_7, &req2, &mut mock)
            .expect("valid lock 2 must succeed");

        assert_eq!(receipt2.amount_sd_6, 25_000);
        assert_eq!(receipt2.locked_backing_7, 1_250_000);
        assert_eq!(locked_backing_7, 1_250_000);
        assert_eq!(mock.send_calls, 2);
        assert_eq!(mock.emitted_count, 2);
    }

    #[test]
    fn provider_failure_does_not_mutate_backing_or_emit_event() {
        let env = Env::default();
        let config = valid_config(&env);
        let req = valid_request(&env, 1, 500_000);
        let mut locked_backing_7 = 100_000i128;
        let mut mock = MockEndpointProvider {
            fail_with: Some(Error::ProviderFailed),
            ..MockEndpointProvider::default()
        };

        let result = execute_oft_with(&env, &config, &mut locked_backing_7, &req, &mut mock);

        assert_eq!(result, Err(Error::ProviderFailed));
        assert_eq!(mock.send_calls, 1);
        assert_eq!(mock.emitted_count, 0);
        assert_eq!(locked_backing_7, 100_000);
    }

    struct MockBoundEndpoint {
        quoted_native_fee: i128,
        zro_fee: i128,
        next_nonce: u64,
        last_params: Option<MessagingParams>,
        transferred_gross: i128,
        transferred_xlm: i128,
        emitted_dispatched: Option<OftDispatched>,
    }

    impl Default for MockBoundEndpoint {
        fn default() -> Self {
            Self {
                quoted_native_fee: 1_822_937,
                zro_fee: 0,
                next_nonce: 0,
                last_params: None,
                transferred_gross: 0,
                transferred_xlm: 0,
                emitted_dispatched: None,
            }
        }
    }

    impl BoundOftEndpoint for MockBoundEndpoint {
        fn quote(&mut self, _env: &Env, _params: &MessagingParams) -> Result<MessagingFee, Error> {
            Ok(MessagingFee {
                native_fee: self.quoted_native_fee,
                zro_fee: self.zro_fee,
            })
        }

        fn transfer_and_send(
            &mut self,
            env: &Env,
            _config: &OftConfig,
            _xlm_sac: &Address,
            _treasury: &Address,
            _operator: &Address,
            gross: i128,
            native_fee: i128,
            params: &MessagingParams,
        ) -> Result<MessagingReceipt, Error> {
            self.next_nonce += 1;
            self.transferred_gross += gross;
            self.transferred_xlm += native_fee;
            self.last_params = Some(params.clone());
            Ok(MessagingReceipt {
                fee: MessagingFee {
                    native_fee,
                    zro_fee: 0,
                },
                guid: BytesN::from_array(env, &[0x99u8; 32]),
                nonce: self.next_nonce,
            })
        }

        fn emit_bound_events(&mut self, _env: &Env, _locked: OftLocked, dispatched: OftDispatched) {
            self.emitted_dispatched = Some(dispatched);
        }
    }

    #[test]
    fn bound_intent_send_oft_quotes_transfers_and_emits_dispatched() {
        let env = Env::default();
        let mut config = valid_config(&env);
        let sac_addr = Address::from_string(&String::from_str(
            &env,
            "CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T",
        ));
        let xlm_sac = Address::from_string(&String::from_str(&env, STELLAR_XLM_SAC));
        let operator = Address::from_string(&String::from_str(
            &env,
            "GB7TAYRUZGE6TVT7NHP5SMIZRNQA6PLM423EYISAOAP3MKYIQMVYP2JO",
        ));
        config.sac_token = sac_addr;
        let epoch_bytes = BytesN::from_array(&env, &[0x11u8; 32]);
        let network_hash: BytesN<32> = env
            .crypto()
            .sha256(&Bytes::from_slice(&env, STELLAR_TESTNET_PASSPHRASE))
            .into();
        let beneficiary = BytesN::from_array(&env, &[0x22u8; 20]);
        let intent = BoundIntent {
            epoch: epoch_bytes.clone(),
            org: BytesN::from_array(&env, &[0x02u8; 16]),
            treasury: config.treasury.clone(),
            network_hash,
            version: 2,
            policy_hash: BytesN::from_array(&env, &[0x03u8; 32]),
            proposer: operator.clone(),
            grant_id: BytesN::from_array(&env, &[0u8; 32]),
            route: ROUTE_OFT_OUTBOUND,
            chain_id: SEPOLIA_CHAIN_ID,
            source_asset: Bytes::from_slice(&env, SOURCE_ASSET_ORBLZ),
            destination_asset: Bytes::from_slice(&env, DEST_ASSET_ORBLZ),
            gross: 1_000_000,
            beneficiary: beneficiary.clone(),
            action: ACTION_TRANSFER,
            handler: BytesN::from_array(&env, &[0u8; 20]),
            minimum: 100_000,
            fee_cap: 0,
            native_cap: 2_000_000,
            quote_hash: BytesN::from_array(&env, &[0x04u8; 32]),
            nonce: BytesN::from_array(&env, &[0x05u8; 32]),
            deadline: 1_700_003_600,
        };

        let mut locked_backing_7 = 0i128;
        let mut mock = MockBoundEndpoint::default();

        // Reject when quoted native fee exceeds intent.native_cap
        let mut low_cap = intent.clone();
        low_cap.native_cap = 500_000;
        assert_eq!(
            execute_bound_oft_with(
                &env,
                &config,
                &xlm_sac,
                &epoch_bytes,
                &mut locked_backing_7,
                &config.treasury,
                &low_cap,
                &operator,
                1_700_000_000,
                &mut mock,
            ),
            Err(Error::InvalidNativeFee)
        );
        assert_eq!(locked_backing_7, 0);

        let (guid, nonce) = execute_bound_oft_with(
            &env,
            &config,
            &xlm_sac,
            &epoch_bytes,
            &mut locked_backing_7,
            &config.treasury,
            &intent,
            &operator,
            1_700_000_000,
            &mut mock,
        )
        .expect("bound OFT dispatch must succeed");

        assert_eq!(guid, BytesN::from_array(&env, &[0x99u8; 32]));
        assert_eq!(nonce, 1);
        assert_eq!(locked_backing_7, 1_000_000);
        assert_eq!(mock.transferred_gross, 1_000_000);
        assert_eq!(mock.transferred_xlm, 1_822_937);

        let params = mock.last_params.unwrap();
        assert_eq!(params.dst_eid, SEPOLIA_EID);
        assert_eq!(params.receiver, config.remote_peer_b32);
        assert!(!params.pay_in_zro);
        assert_eq!(params.message.len(), 40);
        assert_eq!(params.options.len(), 22);
        assert_eq!(
            params.message,
            encode_oft_message(&env, &evm_20_to_b32(&env, &beneficiary), 100_000)
        );
        assert_eq!(
            params.options,
            encode_type3_lz_receive_options(&env, DEFAULT_LZ_RECEIVE_GAS)
        );

        let disp = mock.emitted_dispatched.unwrap();
        assert_eq!(disp.gross, 1_000_000);
        assert_eq!(disp.amount_sd_6, 100_000);
        assert_eq!(disp.native_fee_xlm, 1_822_937);
        assert_eq!(disp.digest, compute_intent_digest(&env, &intent).unwrap());
    }

    #[contract]
    struct EchoEndpoint;

    #[contractimpl]
    impl EchoEndpoint {
        pub fn quote(_env: Env, _sender: Address, _params: MessagingParams) -> MessagingFee {
            MessagingFee {
                native_fee: 500_000,
                zro_fee: 0,
            }
        }

        /// Like the real endpoint, every send gets a new guid.
        pub fn send(
            env: Env,
            _sender: Address,
            _params: MessagingParams,
            _refund_address: Address,
        ) -> MessagingReceipt {
            if env.storage().instance().has(&1u32) {
                panic!("endpoint trap");
            }
            let nonce: u64 = env.storage().instance().get(&0u32).unwrap_or(0) + 1;
            env.storage().instance().set(&0u32, &nonce);
            MessagingReceipt {
                fee: MessagingFee {
                    native_fee: 500_000,
                    zro_fee: 0,
                },
                guid: BytesN::from_array(&env, &[nonce as u8; 32]),
                nonce,
            }
        }
    }

    struct Sent {
        env: Env,
        rail: Address,
        endpoint: Address,
        token: Address,
        treasury: Address,
        operator: Address,
        intent: BoundIntent,
    }

    fn sent_setup() -> Sent {
        use soroban_sdk::testutils::{Address as _, EnvTestConfig};
        use soroban_sdk::token::StellarAssetClient;

        let env = Env::new_with_config(EnvTestConfig {
            capture_snapshot_at_drop: false,
        });
        env.mock_all_auths_allowing_non_root_auth();
        let endpoint = Address::from_string(&String::from_str(&env, STELLAR_ENDPOINT));
        env.register_at(&endpoint, EchoEndpoint, ());
        let (admin, treasury, operator) = (
            Address::generate(&env),
            Address::generate(&env),
            Address::generate(&env),
        );
        let token = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();
        let xlm = env.register_stellar_asset_contract_v2(admin).address();
        StellarAssetClient::new(&env, &token).mint(&treasury, &2_000_000);
        StellarAssetClient::new(&env, &xlm).mint(&operator, &2_000_000);
        let epoch = BytesN::from_array(&env, &[0x11u8; 32]);
        let rail = env.register(
            OftRailContract,
            (
                treasury.clone(),
                endpoint.clone(),
                xlm,
                token.clone(),
                left_padded_evm_b32(&env, 0xAB),
                epoch.clone(),
            ),
        );
        let intent = BoundIntent {
            epoch,
            org: BytesN::from_array(&env, &[0x02u8; 16]),
            treasury: treasury.clone(),
            network_hash: env
                .crypto()
                .sha256(&Bytes::from_slice(&env, STELLAR_TESTNET_PASSPHRASE))
                .into(),
            version: 2,
            policy_hash: BytesN::from_array(&env, &[0x03u8; 32]),
            proposer: operator.clone(),
            grant_id: BytesN::from_array(&env, &[0u8; 32]),
            route: ROUTE_OFT_OUTBOUND,
            chain_id: SEPOLIA_CHAIN_ID,
            source_asset: Bytes::from_slice(&env, SOURCE_ASSET_ORBLZ),
            destination_asset: Bytes::from_slice(&env, DEST_ASSET_ORBLZ),
            gross: 1_000_000,
            beneficiary: BytesN::from_array(&env, &[0x22u8; 20]),
            action: ACTION_TRANSFER,
            handler: BytesN::from_array(&env, &[0u8; 20]),
            minimum: 100_000,
            fee_cap: 0,
            native_cap: 1_000_000,
            quote_hash: BytesN::from_array(&env, &[0x04u8; 32]),
            nonce: BytesN::from_array(&env, &[0x05u8; 32]),
            deadline: 3_600,
        };
        Sent {
            env,
            rail,
            endpoint,
            token,
            treasury,
            operator,
            intent,
        }
    }

    fn digest_stored(t: &Sent) -> bool {
        let key = DataKey::UsedDigest(compute_intent_digest(&t.env, &t.intent).unwrap());
        t.env
            .as_contract(&t.rail, || t.env.storage().persistent().has(&key))
    }

    #[test]
    fn send_oft_refuses_the_same_intent_twice() {
        use soroban_sdk::testutils::{storage::Persistent as _, Ledger as _};

        let t = sent_setup();
        // Testnet's minimum persistent TTL is above INSTANCE_TTL_THRESHOLD.
        t.env
            .ledger()
            .with_mut(|l| l.min_persistent_entry_ttl = 120_960);
        let client = OftRailContractClient::new(&t.env, &t.rail);
        client.send_oft(&t.treasury, &t.intent, &t.operator);
        assert_eq!(
            client.try_send_oft(&t.treasury, &t.intent, &t.operator),
            Err(Ok(Error::ReplayDetected))
        );
        assert_eq!(
            TokenClient::new(&t.env, &t.token).balance(&t.treasury),
            1_000_000
        );
        let key = DataKey::UsedDigest(compute_intent_digest(&t.env, &t.intent).unwrap());
        let ttl = t
            .env
            .as_contract(&t.rail, || t.env.storage().persistent().get_ttl(&key));
        assert!(ttl >= INSTANCE_TTL_EXTEND, "digest ttl {ttl}");
    }

    #[test]
    fn send_oft_bounds_the_deadline() {
        let t = sent_setup();
        let client = OftRailContractClient::new(&t.env, &t.rail);
        let mut far = t.intent.clone();
        far.deadline = MAX_DEADLINE_WINDOW_SECS + 1;
        assert_eq!(
            client.try_send_oft(&t.treasury, &far, &t.operator),
            Err(Ok(Error::ProviderFailed))
        );
        far.deadline = MAX_DEADLINE_WINDOW_SECS;
        client.send_oft(&t.treasury, &far, &t.operator);
    }

    #[test]
    fn trapped_send_leaves_the_digest_unset() {
        let t = sent_setup();
        let client = OftRailContractClient::new(&t.env, &t.rail);
        t.env
            .as_contract(&t.endpoint, || t.env.storage().instance().set(&1u32, &true));
        assert!(client
            .try_send_oft(&t.treasury, &t.intent, &t.operator)
            .is_err());
        assert!(!digest_stored(&t));
        t.env
            .as_contract(&t.endpoint, || t.env.storage().instance().remove(&1u32));
        client.send_oft(&t.treasury, &t.intent, &t.operator);
        assert!(digest_stored(&t));
        assert_eq!(
            TokenClient::new(&t.env, &t.token).balance(&t.treasury),
            1_000_000
        );
    }

    /// The expected hex is `orbitra_domain::digest_common_intent` of the same fields.
    #[test]
    fn intent_digest_matches_the_domain_golden_vector() {
        let env = Env::default();
        let address = |s: &str| Address::from_string(&String::from_str(&env, s));
        let intent = BoundIntent {
            epoch: BytesN::from_array(&env, &[0x11u8; 32]),
            org: BytesN::from_array(&env, &[0x02u8; 16]),
            treasury: address("CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT"),
            network_hash: env
                .crypto()
                .sha256(&Bytes::from_slice(&env, STELLAR_TESTNET_PASSPHRASE))
                .into(),
            version: 2,
            policy_hash: BytesN::from_array(&env, &[0x03u8; 32]),
            proposer: address("GBRCAVGDBVUWYWS6GWMZP62XZ5UNXB575VYRRJUTY6JYMSSKST6KRA6H"),
            grant_id: BytesN::from_array(&env, &[0u8; 32]),
            route: ROUTE_OFT_OUTBOUND,
            chain_id: SEPOLIA_CHAIN_ID,
            source_asset: Bytes::from_slice(&env, SOURCE_ASSET_ORBLZ),
            destination_asset: Bytes::from_slice(&env, DEST_ASSET_ORBLZ),
            gross: 1_000_000,
            beneficiary: BytesN::from_array(&env, &[0x22u8; 20]),
            action: ACTION_TRANSFER,
            handler: BytesN::from_array(&env, &[0u8; 20]),
            minimum: 100_000,
            fee_cap: 0,
            native_cap: 1_000_000,
            quote_hash: BytesN::from_array(&env, &[0x04u8; 32]),
            nonce: BytesN::from_array(&env, &[0x05u8; 32]),
            deadline: 1_800_000_000,
        };
        let got: [u8; 32] = compute_intent_digest(&env, &intent).unwrap().to_array();
        let mut hex = [0u8; 64];
        for (i, b) in got.iter().enumerate() {
            hex[2 * i] = b"0123456789abcdef"[usize::from(b >> 4)];
            hex[2 * i + 1] = b"0123456789abcdef"[usize::from(b & 15)];
        }
        assert_eq!(
            core::str::from_utf8(&hex).unwrap(),
            "ed6e2bbf4c1cbdb0cbb5e00febeb08a9d7a3cf16af8a9c2b0f0136a6233de1e6"
        );
    }
}
