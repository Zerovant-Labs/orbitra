#![no_std]
#![allow(clippy::too_many_arguments)]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, symbol_short,
    token::TokenClient, Address, Bytes, BytesN, Env, IntoVal, String, Val, Vec,
};

pub const ROUTE_OFT_OUTBOUND: u32 = 3;
pub const STELLAR_TESTNET_EID: u32 = 40_600;
pub const SEPOLIA_EID: u32 = 40_161;
pub const STELLAR_DECIMALS: u32 = 7;
pub const SHARED_DECIMALS: u32 = 6;
pub const DECIMAL_CONVERSION_RATE: i128 = 10;
pub const OUTBOUND_MIN_ATOMIC_STELLAR: i128 = 10;
pub const OUTBOUND_MAX_ATOMIC_STELLAR: i128 = 10_000_000;

pub const STELLAR_ENDPOINT: &str = "CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV";
pub const STELLAR_EXECUTOR: &str = "CCAVZ7ESAV3PDJ6PISRCXVZCXFFH4NGI7K7MVMZZDR33LC5AD3UPZATT";
pub const STELLAR_LZ_LABS_DVN: &str = "CB7EWGPRGD3R3CD2DIYIVXMOEFDINVBGBFFQLFMEMXFWJFJIMHA7ZLSA";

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
        let sac_client = TokenClient::new(env, &config.sac_token);
        sac_client.transfer(
            &dispatch.caller,
            env.current_contract_address(),
            &dispatch.amount_ld_7,
        );

        let args: Vec<Val> = Vec::from_array(
            env,
            [
                dispatch.caller.clone().into_val(env),
                config.remote_peer_b32.clone().into_val(env),
                dispatch.to_evm_b32.clone().into_val(env),
                dispatch.nonce.into_val(env),
                dispatch.amount_sd_6.into_val(env),
                dispatch.native_fee_xlm.into_val(env),
            ],
        );
        let _: Val = env.invoke_contract(&config.endpoint, &symbol_short!("send"), args);
        Ok(())
    }
}

fn is_all_zero(bytes: &BytesN<32>) -> bool {
    bytes.to_array().iter().all(|&b| b == 0)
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
    pub fn init(
        env: Env,
        treasury: Address,
        endpoint: Address,
        sac_token: Address,
        remote_peer_b32: BytesN<32>,
        epoch: u64,
    ) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Config) {
            return Err(Error::AlreadyInitialized);
        }

        let config = OftConfig {
            treasury,
            endpoint,
            sac_token,
            remote_peer_b32,
            epoch,
        };
        validate_config(&env, &config)?;

        env.storage().instance().set(&DataKey::Config, &config);
        env.storage()
            .persistent()
            .set(&DataKey::LockedBacking, &0i128);
        Ok(())
    }

    pub fn send_oft(
        env: Env,
        caller: Address,
        nonce: u64,
        amount_ld_7: i128,
        min_amount_ld_7: i128,
        to_evm_b32: BytesN<32>,
        native_fee_xlm: i128,
        compose_msg: Bytes,
        oft_cmd: Bytes,
    ) -> Result<OftSendReceipt, Error> {
        let config: OftConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(Error::NotInitialized)?;

        caller.require_auth();

        let mut locked_backing_7: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::LockedBacking)
            .unwrap_or(0);

        let request = OftSendRequest {
            caller,
            nonce,
            amount_ld_7,
            min_amount_ld_7,
            to_evm_b32,
            native_fee_xlm,
            compose_msg,
            oft_cmd,
        };

        let mut provider = SorobanEndpointProvider;
        let receipt = execute_oft_with(
            &env,
            &config,
            &mut locked_backing_7,
            &request,
            &mut provider,
        )?;

        env.storage()
            .persistent()
            .set(&DataKey::LockedBacking, &locked_backing_7);

        Ok(receipt)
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
}
