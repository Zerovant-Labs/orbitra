#![no_std]

use soroban_sdk::{
    auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation},
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error,
    symbol_short,
    token::TokenClient,
    Address, Bytes, BytesN, Env, IntoVal, String, Vec,
};

const CONFIG_VERSION: u32 = 1;
const CONFIG_LEN: u32 = 344;
const ROUTE_ITS_OUT: u32 = 4;
const SEPOLIA_CHAIN_ID: u64 = 11_155_111;
const MANAGER_TYPE_NATIVE_INTERCHAIN_TOKEN: u32 = 0;
const ORBAX_DECIMALS: u32 = 6;
const ORBAX_MIN_ATOMIC: i128 = 1;
const ORBAX_MAX_ATOMIC: i128 = 1_000_000;
const ACTION_TRANSFER: u32 = 0;

const ITS_SALT_DOMAIN: &[u8] = b"ORBITRA/ITS/1";
const TRUSTED_DEST_CHAIN: &str = "ethereum-sepolia";
const STELLAR_ITS_ADDRESS: &str = "CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP";
const STELLAR_XLM_SAC_ADDRESS: &str = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";

#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    Auth = 1,
    Version = 2,
    Paused = 3,
    Expired = 4,
    Route = 5,
    Amount = 6,
    Budget = 7,
    Approval = 8,
    Replay = 9,
    Recipient = 10,
    Fee = 11,
    Evidence = 12,
    State = 13,
    Provider = 14,
    Capacity = 15,
    Resource = 16,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Treasury,
    Provider,
    Token,
    XlmToken,
    Config,
    RawConfig,
    UsedDigest(BytesN<32>),
}

const INSTANCE_TTL_THRESHOLD: u32 = 17_280;
const INSTANCE_TTL_EXTEND: u32 = 518_400;
/// The treasury ends every deadline by the next UTC midnight, far inside the replay key's TTL.
const MAX_DEADLINE_WINDOW_SECS: u64 = 86_400;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token {
    pub address: Address,
    pub amount: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedConfig {
    pub route_code: u32,
    pub destination_chain_id: u64,
    pub manager_type: u32,
    pub decimals: u32,
    pub token_id: BytesN<32>,
    pub salt: BytesN<32>,
    pub epoch: BytesN<32>,
    pub network_hash: BytesN<32>,
    pub source_asset_hash: BytesN<32>,
    pub destination_asset_hash: BytesN<32>,
    pub dest_chain: String,
}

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

#[contractevent(topics = ["orb1", "ItsRequested"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItsRequested {
    pub digest: BytesN<32>,
    pub gross: i128,
}

#[allow(dead_code, clippy::too_many_arguments)]
mod its_client {
    use super::Token;
    use soroban_sdk::{contractclient, Address, Bytes, BytesN, Env, String};

    #[contractclient(name = "InterchainTokenServiceClient")]
    pub trait InterchainTokenService {
        fn gas_service(env: Env) -> Address;
        fn its_hub_chain_name(env: Env) -> String;
        fn its_hub_address(env: Env) -> String;
        fn interchain_transfer(
            env: Env,
            caller: Address,
            token_id: BytesN<32>,
            destination_chain: String,
            destination_address: Bytes,
            amount: i128,
            data: Option<Bytes>,
            gas_token: Option<Token>,
        );
    }
}

use its_client::InterchainTokenServiceClient;

trait ItsInvoker {
    #[allow(clippy::too_many_arguments)]
    fn interchain_transfer(
        &mut self,
        env: &Env,
        caller: &Address,
        token_id: &BytesN<32>,
        destination_chain: &String,
        destination_address: &Bytes,
        amount: i128,
        data: Option<Bytes>,
        gas_token: Option<Token>,
    );
}

struct LiveIts<'a> {
    provider: &'a Address,
    token: &'a Address,
    operator: &'a Address,
}

impl ItsInvoker for LiveIts<'_> {
    fn interchain_transfer(
        &mut self,
        env: &Env,
        caller: &Address,
        token_id: &BytesN<32>,
        destination_chain: &String,
        destination_address: &Bytes,
        amount: i128,
        data: Option<Bytes>,
        gas_token: Option<Token>,
    ) {
        let self_addr = env.current_contract_address();
        let Some(ref gas) = gas_token else {
            panic_with_error!(env, Error::Fee);
        };

        TokenClient::new(env, self.token).transfer(caller, &self_addr, &amount);
        TokenClient::new(env, &gas.address).transfer(self.operator, &self_addr, &gas.amount);

        let client = InterchainTokenServiceClient::new(env, self.provider);
        let gas_service = client.gas_service();
        let hub_chain = client.its_hub_chain_name();
        let hub_address = client.its_hub_address();

        let payload = match encode_send_to_hub_interchain_transfer(
            env,
            token_id,
            &self_addr,
            destination_chain,
            destination_address,
            amount,
            &data,
        ) {
            Ok(p) => p,
            Err(err) => panic_with_error!(env, err),
        };

        let empty_bytes = Bytes::new(env);
        let burn_auth = InvokerContractAuthEntry::Contract(SubContractInvocation {
            context: ContractContext {
                contract: self.token.clone(),
                fn_name: symbol_short!("burn"),
                args: Vec::from_array(env, [self_addr.clone().into_val(env), amount.into_val(env)]),
            },
            sub_invocations: Vec::new(env),
        });
        let xlm_transfer_sub = InvokerContractAuthEntry::Contract(SubContractInvocation {
            context: ContractContext {
                contract: gas.address.clone(),
                fn_name: symbol_short!("transfer"),
                args: Vec::from_array(
                    env,
                    [
                        self_addr.clone().into_val(env),
                        gas_service.clone().into_val(env),
                        gas.amount.into_val(env),
                    ],
                ),
            },
            sub_invocations: Vec::new(env),
        });
        let pay_gas_auth = InvokerContractAuthEntry::Contract(SubContractInvocation {
            context: ContractContext {
                contract: gas_service,
                fn_name: soroban_sdk::Symbol::new(env, "pay_gas"),
                args: Vec::from_array(
                    env,
                    [
                        self.provider.clone().into_val(env),
                        hub_chain.into_val(env),
                        hub_address.into_val(env),
                        payload.into_val(env),
                        self_addr.clone().into_val(env),
                        gas.clone().into_val(env),
                        empty_bytes.into_val(env),
                    ],
                ),
            },
            sub_invocations: Vec::from_array(env, [xlm_transfer_sub]),
        });
        env.authorize_as_current_contract(Vec::from_array(env, [burn_auth, pay_gas_auth]));

        client.interchain_transfer(
            &self_addr,
            token_id,
            destination_chain,
            destination_address,
            &amount,
            &data,
            &gas_token,
        );
    }
}

fn push_u256_u32(dst: &mut Bytes, v: u32) {
    let mut word = [0u8; 32];
    word[28..32].copy_from_slice(&v.to_be_bytes());
    dst.extend_from_slice(&word);
}

fn push_u256_u128(dst: &mut Bytes, v: u128) {
    let mut word = [0u8; 32];
    word[16..32].copy_from_slice(&v.to_be_bytes());
    dst.extend_from_slice(&word);
}

fn push_abi_bytes(dst: &mut Bytes, data: &Bytes) {
    let len = data.len();
    push_u256_u32(dst, len);
    if len > 0 {
        dst.append(data);
        let rem = len % 32;
        if rem != 0 {
            let pad = 32 - rem;
            let zeros = [0u8; 32];
            dst.extend_from_slice(&zeros[..pad as usize]);
        }
    }
}

fn abi_encoded_bytes_len(len: u32) -> u32 {
    32 + len.div_ceil(32) * 32
}

fn encode_send_to_hub_interchain_transfer(
    env: &Env,
    token_id: &BytesN<32>,
    caller: &Address,
    destination_chain: &String,
    destination_address: &Bytes,
    amount: i128,
    data: &Option<Bytes>,
) -> Result<Bytes, Error> {
    if amount <= 0 {
        return Err(Error::Amount);
    }
    let amount_u128 = u128::try_from(amount).map_err(|_| Error::Amount)?;

    let caller_str = caller.to_string();
    let caller_len = caller_str.len();
    if caller_len != 56 {
        return Err(Error::Auth);
    }
    let mut caller_buf = [0u8; 56];
    caller_str.copy_into_slice(&mut caller_buf);
    let source_addr_bytes = Bytes::from_slice(env, &caller_buf);

    let chain_len = destination_chain.len();
    if chain_len == 0 || chain_len > 64 {
        return Err(Error::Route);
    }
    let mut chain_buf = [0u8; 64];
    destination_chain.copy_into_slice(&mut chain_buf[..chain_len as usize]);
    let chain_bytes = Bytes::from_slice(env, &chain_buf[..chain_len as usize]);

    let extra_data = match data {
        Some(d) => d.clone(),
        None => Bytes::new(env),
    };

    // InterchainTransfer.abi_encode_params(): (uint256=0, bytes32, bytes, bytes, uint256, bytes)
    let src_off: u32 = 6 * 32;
    let dst_off: u32 = src_off + abi_encoded_bytes_len(source_addr_bytes.len());
    let data_off: u32 = dst_off + abi_encoded_bytes_len(destination_address.len());

    let mut inner = Bytes::new(env);
    push_u256_u32(&mut inner, 0);
    inner.append(&Bytes::from_slice(env, &token_id.to_array()));
    push_u256_u32(&mut inner, src_off);
    push_u256_u32(&mut inner, dst_off);
    push_u256_u128(&mut inner, amount_u128);
    push_u256_u32(&mut inner, data_off);
    push_abi_bytes(&mut inner, &source_addr_bytes);
    push_abi_bytes(&mut inner, destination_address);
    push_abi_bytes(&mut inner, &extra_data);

    // SendToHub.abi_encode_params(): (uint256=3, string, bytes)
    let chain_off: u32 = 3 * 32;
    let msg_off: u32 = chain_off + abi_encoded_bytes_len(chain_bytes.len());
    let mut outer = Bytes::new(env);
    push_u256_u32(&mut outer, 3);
    push_u256_u32(&mut outer, chain_off);
    push_u256_u32(&mut outer, msg_off);
    push_abi_bytes(&mut outer, &chain_bytes);
    push_abi_bytes(&mut outer, &inner);
    Ok(outer)
}

#[contract]
pub struct RailAxelar;

#[contractimpl]
impl RailAxelar {
    pub fn __constructor(
        env: Env,
        treasury: Address,
        provider: Address,
        token: Address,
        config: Bytes,
    ) {
        let parsed =
            match validate_init_and_parse_config(&env, &treasury, &provider, &token, &config) {
                Ok(cfg) => cfg,
                Err(err) => panic_with_error!(&env, err),
            };
        let xlm_token = Address::from_string(&String::from_str(&env, STELLAR_XLM_SAC_ADDRESS));
        let store = env.storage().instance();
        store.set(&DataKey::Treasury, &treasury);
        store.set(&DataKey::Provider, &provider);
        store.set(&DataKey::Token, &token);
        store.set(&DataKey::XlmToken, &xlm_token);
        store.set(&DataKey::Config, &parsed);
        store.set(&DataKey::RawConfig, &config);
    }

    pub fn send_its(
        env: Env,
        treasury: Address,
        intent: BoundIntent,
        operator: Address,
    ) -> Result<(), Error> {
        treasury.require_auth();
        operator.require_auth();

        let store = env.storage().instance();
        let stored_treasury: Address = store.get(&DataKey::Treasury).ok_or(Error::State)?;
        let stored_provider: Address = store.get(&DataKey::Provider).ok_or(Error::State)?;
        let stored_token: Address = store.get(&DataKey::Token).ok_or(Error::State)?;
        let xlm_token: Address = store.get(&DataKey::XlmToken).ok_or(Error::State)?;
        let cfg: ParsedConfig = store.get(&DataKey::Config).ok_or(Error::State)?;

        let mut live = LiveIts {
            provider: &stored_provider,
            token: &stored_token,
            operator: &operator,
        };
        let event = execute_its_with(
            &env,
            &stored_treasury,
            &stored_provider,
            &stored_token,
            &xlm_token,
            &cfg,
            &treasury,
            &intent,
            &operator,
            env.ledger().timestamp(),
            &mut live,
        )?;
        let digest_key = DataKey::UsedDigest(event.digest.clone());
        if env.storage().persistent().has(&digest_key) {
            return Err(Error::Replay);
        }
        env.storage().persistent().set(&digest_key, &true);
        env.storage().persistent().extend_ttl(
            &digest_key,
            INSTANCE_TTL_EXTEND,
            INSTANCE_TTL_EXTEND,
        );
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_TTL_THRESHOLD, INSTANCE_TTL_EXTEND);
        event.publish(&env);
        Ok(())
    }

    pub fn treasury(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Treasury)
            .ok_or(Error::State)
    }

    pub fn provider(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Provider)
            .ok_or(Error::State)
    }

    pub fn token(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::State)
    }

    pub fn xlm_token(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::XlmToken)
            .ok_or(Error::State)
    }

    pub fn config(env: Env) -> Result<ParsedConfig, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(Error::State)
    }

    pub fn raw_config(env: Env) -> Result<Bytes, Error> {
        env.storage()
            .instance()
            .get(&DataKey::RawConfig)
            .ok_or(Error::State)
    }

    pub fn expected_intent_digest(env: Env, intent: BoundIntent) -> Result<BytesN<32>, Error> {
        compute_intent_digest(&env, &intent)
    }
}

fn validate_init_and_parse_config(
    env: &Env,
    treasury: &Address,
    provider: &Address,
    token: &Address,
    config: &Bytes,
) -> Result<ParsedConfig, Error> {
    if treasury == provider || treasury == token || provider == token {
        return Err(Error::Auth);
    }
    if treasury.to_string().len() != 56
        || provider.to_string().len() != 56
        || token.to_string().len() != 56
    {
        return Err(Error::Auth);
    }
    if provider.to_string() != String::from_str(env, STELLAR_ITS_ADDRESS) {
        return Err(Error::Provider);
    }
    parse_config(env, config)
}

#[allow(clippy::too_many_arguments)]
fn execute_its_with<I: ItsInvoker>(
    env: &Env,
    stored_treasury: &Address,
    stored_provider: &Address,
    stored_token: &Address,
    xlm_token: &Address,
    cfg: &ParsedConfig,
    treasury: &Address,
    intent: &BoundIntent,
    operator: &Address,
    now_timestamp: u64,
    its: &mut I,
) -> Result<ItsRequested, Error> {
    if treasury != stored_treasury || &intent.treasury != stored_treasury {
        return Err(Error::Auth);
    }
    if operator == stored_treasury || operator == stored_provider || operator == stored_token {
        return Err(Error::Auth);
    }
    if operator.to_string().len() != 56 {
        return Err(Error::Auth);
    }
    if intent.epoch != cfg.epoch {
        return Err(Error::State);
    }
    if intent.network_hash != cfg.network_hash {
        return Err(Error::Route);
    }
    if intent.route != ROUTE_ITS_OUT || cfg.route_code != ROUTE_ITS_OUT {
        return Err(Error::Route);
    }
    if intent.chain_id != cfg.destination_chain_id || cfg.destination_chain_id != SEPOLIA_CHAIN_ID {
        return Err(Error::Route);
    }
    if cfg.manager_type != MANAGER_TYPE_NATIVE_INTERCHAIN_TOKEN {
        return Err(Error::Route);
    }
    if cfg.decimals != ORBAX_DECIMALS {
        return Err(Error::Amount);
    }
    if is_zero_32(&cfg.token_id) {
        return Err(Error::Evidence);
    }
    if cfg.dest_chain != String::from_str(env, TRUSTED_DEST_CHAIN) {
        return Err(Error::Route);
    }

    let src_asset_hash: BytesN<32> = env.crypto().sha256(&intent.source_asset).into();
    if src_asset_hash != cfg.source_asset_hash {
        return Err(Error::Route);
    }
    let dst_asset_hash: BytesN<32> = env.crypto().sha256(&intent.destination_asset).into();
    if dst_asset_hash != cfg.destination_asset_hash {
        return Err(Error::Route);
    }
    if intent.action != ACTION_TRANSFER {
        return Err(Error::Route);
    }
    if !is_zero_20(&intent.handler) {
        return Err(Error::Recipient);
    }
    if is_zero_20(&intent.beneficiary) {
        return Err(Error::Recipient);
    }
    if is_zero_32(&intent.nonce) {
        return Err(Error::Replay);
    }
    if now_timestamp >= intent.deadline {
        return Err(Error::Expired);
    }
    if intent.deadline - now_timestamp > MAX_DEADLINE_WINDOW_SECS {
        return Err(Error::Expired);
    }

    if !(ORBAX_MIN_ATOMIC..=ORBAX_MAX_ATOMIC).contains(&intent.gross) {
        return Err(Error::Amount);
    }
    if intent.fee_cap < 0 {
        return Err(Error::Fee);
    }
    if intent.fee_cap >= intent.gross {
        return Err(Error::Fee);
    }
    if intent.minimum <= 0 {
        return Err(Error::Amount);
    }
    let net_floor = intent.gross - intent.fee_cap;
    if net_floor < intent.minimum {
        return Err(Error::Fee);
    }
    if intent.native_cap <= 0 {
        return Err(Error::Fee);
    }

    let digest = compute_intent_digest(env, intent)?;
    if is_zero_32(&digest) {
        return Err(Error::State);
    }

    let beneficiary_bytes = Bytes::from_slice(env, &intent.beneficiary.to_array());
    let gas_token = Token {
        address: xlm_token.clone(),
        amount: intent.native_cap,
    };

    its.interchain_transfer(
        env,
        treasury,
        &cfg.token_id,
        &cfg.dest_chain,
        &beneficiary_bytes,
        intent.gross,
        None,
        Some(gas_token),
    );

    Ok(ItsRequested {
        digest,
        gross: intent.gross,
    })
}

fn parse_config(env: &Env, config: &Bytes) -> Result<ParsedConfig, Error> {
    if config.len() != CONFIG_LEN {
        return Err(Error::Route);
    }
    let mut buf = [0u8; CONFIG_LEN as usize];
    config.copy_into_slice(&mut buf);

    let version = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]);
    if version != CONFIG_VERSION {
        return Err(Error::Version);
    }
    let route_code = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]);
    if route_code != ROUTE_ITS_OUT {
        return Err(Error::Route);
    }
    let destination_chain_id = u64::from_be_bytes([
        buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14], buf[15],
    ]);
    if destination_chain_id != SEPOLIA_CHAIN_ID {
        return Err(Error::Route);
    }
    let manager_type = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]);
    if manager_type != MANAGER_TYPE_NATIVE_INTERCHAIN_TOKEN {
        return Err(Error::Route);
    }
    let decimals = u32::from_be_bytes([buf[20], buf[21], buf[22], buf[23]]);
    if decimals != ORBAX_DECIMALS {
        return Err(Error::Amount);
    }

    let token_id = copy_b32(env, &buf[24..56]);
    if is_zero_32(&token_id) {
        return Err(Error::Evidence);
    }
    let salt = copy_b32(env, &buf[56..88]);
    if is_zero_32(&salt) {
        return Err(Error::Evidence);
    }
    let epoch = copy_b32(env, &buf[88..120]);
    if is_zero_32(&epoch) {
        return Err(Error::State);
    }

    let mut salt_preimage = [0u8; 45];
    salt_preimage[..13].copy_from_slice(ITS_SALT_DOMAIN);
    salt_preimage[13..45].copy_from_slice(&buf[88..120]);
    let expected_salt: BytesN<32> = env
        .crypto()
        .sha256(&Bytes::from_slice(env, &salt_preimage))
        .into();
    if salt != expected_salt {
        return Err(Error::Evidence);
    }

    let network_hash = copy_b32(env, &buf[120..152]);
    if is_zero_32(&network_hash) {
        return Err(Error::Route);
    }
    let source_asset_hash = copy_b32(env, &buf[152..184]);
    if is_zero_32(&source_asset_hash) {
        return Err(Error::Route);
    }
    let destination_asset_hash = copy_b32(env, &buf[184..216]);
    if is_zero_32(&destination_asset_hash) {
        return Err(Error::Route);
    }

    if &buf[216..272] != STELLAR_XLM_SAC_ADDRESS.as_bytes() {
        return Err(Error::Route);
    }
    if &buf[272..288] != TRUSTED_DEST_CHAIN.as_bytes() {
        return Err(Error::Route);
    }
    if &buf[288..344] != STELLAR_ITS_ADDRESS.as_bytes() {
        return Err(Error::Provider);
    }

    Ok(ParsedConfig {
        route_code,
        destination_chain_id,
        manager_type,
        decimals,
        token_id,
        salt,
        epoch,
        network_hash,
        source_asset_hash,
        destination_asset_hash,
        dest_chain: String::from_str(env, TRUSTED_DEST_CHAIN),
    })
}

fn copy_b32(env: &Env, slice: &[u8]) -> BytesN<32> {
    let mut arr = [0u8; 32];
    arr.copy_from_slice(slice);
    BytesN::from_array(env, &arr)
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

fn append_address_strkey(env: &Env, dst: &mut Bytes, addr: &Address) -> Result<(), Error> {
    let s = addr.to_string();
    if s.len() != 56 {
        return Err(Error::Auth);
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

fn is_zero_20(v: &BytesN<20>) -> bool {
    v.to_array() == [0u8; 20]
}

fn is_zero_32(v: &BytesN<32>) -> bool {
    v.to_array() == [0u8; 32]
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use soroban_sdk::{Event, Map, Symbol, TryFromVal, Val};
    use std::vec::Vec as StdVec;

    struct RecordedItsCall {
        caller: Address,
        token_id: BytesN<32>,
        destination_chain: String,
        destination_address: Bytes,
        amount: i128,
        data: Option<Bytes>,
        gas_token: Option<Token>,
    }

    #[derive(Default)]
    struct MockIts {
        calls: StdVec<RecordedItsCall>,
    }

    impl ItsInvoker for MockIts {
        fn interchain_transfer(
            &mut self,
            _env: &Env,
            caller: &Address,
            token_id: &BytesN<32>,
            destination_chain: &String,
            destination_address: &Bytes,
            amount: i128,
            data: Option<Bytes>,
            gas_token: Option<Token>,
        ) {
            self.calls.push(RecordedItsCall {
                caller: caller.clone(),
                token_id: token_id.clone(),
                destination_chain: destination_chain.clone(),
                destination_address: destination_address.clone(),
                amount,
                data,
                gas_token,
            });
        }
    }

    const SRC_ASSET: &str = "runtime:ORBAX:ITS";
    const DST_ASSET: &str = "runtime:ORBAX:ITS";
    const PASSPHRASE: &str = "Test SDF Network ; September 2015";
    const SAMPLE_TREASURY: &str = "CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ";
    const SAMPLE_TOKEN: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";
    const SAMPLE_OPERATOR: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";

    fn build_config_bytes(env: &Env, token_id: [u8; 32], epoch: [u8; 32]) -> Bytes {
        let mut salt_pre = [0u8; 45];
        salt_pre[..13].copy_from_slice(ITS_SALT_DOMAIN);
        salt_pre[13..45].copy_from_slice(&epoch);
        let salt: BytesN<32> = env
            .crypto()
            .sha256(&Bytes::from_slice(env, &salt_pre))
            .into();
        let net_hash: BytesN<32> = env
            .crypto()
            .sha256(&Bytes::from_slice(env, PASSPHRASE.as_bytes()))
            .into();
        let src_hash: BytesN<32> = env
            .crypto()
            .sha256(&Bytes::from_slice(env, SRC_ASSET.as_bytes()))
            .into();
        let dst_hash: BytesN<32> = env
            .crypto()
            .sha256(&Bytes::from_slice(env, DST_ASSET.as_bytes()))
            .into();

        let mut buf = [0u8; CONFIG_LEN as usize];
        buf[0..4].copy_from_slice(&1u32.to_be_bytes());
        buf[4..8].copy_from_slice(&ROUTE_ITS_OUT.to_be_bytes());
        buf[8..16].copy_from_slice(&SEPOLIA_CHAIN_ID.to_be_bytes());
        buf[16..20].copy_from_slice(&MANAGER_TYPE_NATIVE_INTERCHAIN_TOKEN.to_be_bytes());
        buf[20..24].copy_from_slice(&ORBAX_DECIMALS.to_be_bytes());
        buf[24..56].copy_from_slice(&token_id);
        buf[56..88].copy_from_slice(&salt.to_array());
        buf[88..120].copy_from_slice(&epoch);
        buf[120..152].copy_from_slice(&net_hash.to_array());
        buf[152..184].copy_from_slice(&src_hash.to_array());
        buf[184..216].copy_from_slice(&dst_hash.to_array());
        buf[216..272].copy_from_slice(STELLAR_XLM_SAC_ADDRESS.as_bytes());
        buf[272..288].copy_from_slice(TRUSTED_DEST_CHAIN.as_bytes());
        buf[288..344].copy_from_slice(STELLAR_ITS_ADDRESS.as_bytes());
        Bytes::from_slice(env, &buf)
    }

    fn valid_intent(
        env: &Env,
        treasury: &Address,
        proposer: &Address,
        epoch: [u8; 32],
    ) -> BoundIntent {
        let net_hash: BytesN<32> = env
            .crypto()
            .sha256(&Bytes::from_slice(env, PASSPHRASE.as_bytes()))
            .into();
        BoundIntent {
            epoch: BytesN::from_array(env, &epoch),
            org: BytesN::from_array(env, &[0x02u8; 16]),
            treasury: treasury.clone(),
            network_hash: net_hash,
            version: 1,
            policy_hash: BytesN::from_array(env, &[0x03u8; 32]),
            proposer: proposer.clone(),
            grant_id: BytesN::from_array(env, &[0u8; 32]),
            route: ROUTE_ITS_OUT,
            chain_id: SEPOLIA_CHAIN_ID,
            source_asset: Bytes::from_slice(env, SRC_ASSET.as_bytes()),
            destination_asset: Bytes::from_slice(env, DST_ASSET.as_bytes()),
            gross: 1_000_000,
            beneficiary: BytesN::from_array(env, &[0x12u8; 20]),
            action: ACTION_TRANSFER,
            handler: BytesN::from_array(env, &[0u8; 20]),
            minimum: 1_000_000,
            fee_cap: 0,
            native_cap: 980_427,
            quote_hash: BytesN::from_array(env, &[0x04u8; 32]),
            nonce: BytesN::from_array(env, &[0x05u8; 32]),
            deadline: 1_700_003_600,
        }
    }

    #[test]
    fn send_its_invokes_pinned_its_and_emits_its_requested_event() {
        let env = Env::default();
        let treasury = Address::from_string(&String::from_str(&env, SAMPLE_TREASURY));
        let provider = Address::from_string(&String::from_str(&env, STELLAR_ITS_ADDRESS));
        let token = Address::from_string(&String::from_str(&env, SAMPLE_TOKEN));
        let xlm = Address::from_string(&String::from_str(&env, STELLAR_XLM_SAC_ADDRESS));
        let operator = Address::from_string(&String::from_str(&env, SAMPLE_OPERATOR));

        let epoch = [0x42u8; 32];
        let token_id = [0x88u8; 32];
        let cfg_bytes = build_config_bytes(&env, token_id, epoch);
        let parsed =
            validate_init_and_parse_config(&env, &treasury, &provider, &token, &cfg_bytes).unwrap();
        let intent = valid_intent(&env, &treasury, &operator, epoch);
        let expected_digest = compute_intent_digest(&env, &intent).unwrap();

        let mut mock = MockIts::default();
        let event = execute_its_with(
            &env,
            &treasury,
            &provider,
            &token,
            &xlm,
            &parsed,
            &treasury,
            &intent,
            &operator,
            1_700_000_000,
            &mut mock,
        )
        .unwrap();

        assert_eq!(event.digest, expected_digest);
        assert_eq!(event.gross, 1_000_000);
        assert_eq!(mock.calls.len(), 1);

        let call = &mock.calls[0];
        assert_eq!(call.caller, treasury);
        assert_eq!(call.token_id, BytesN::from_array(&env, &token_id));
        assert_eq!(
            call.destination_chain,
            String::from_str(&env, TRUSTED_DEST_CHAIN)
        );
        assert_eq!(
            call.destination_address,
            Bytes::from_slice(&env, &[0x12u8; 20])
        );
        assert_eq!(call.amount, 1_000_000);
        assert_eq!(call.data, None);
        assert_eq!(
            call.gas_token,
            Some(Token {
                address: xlm,
                amount: 980_427,
            })
        );

        let topics = event.topics(&env);
        assert_eq!(topics.len(), 2);
        let t0 = Symbol::try_from_val(&env, &topics.get_unchecked(0)).unwrap();
        let t1 = Symbol::try_from_val(&env, &topics.get_unchecked(1)).unwrap();
        assert_eq!(t0, Symbol::new(&env, "orb1"));
        assert_eq!(t1, Symbol::new(&env, "ItsRequested"));

        let data_val: Val = event.data(&env);
        let data_map = Map::<Symbol, Val>::try_from_val(&env, &data_val).unwrap();
        let ev_digest =
            BytesN::<32>::try_from_val(&env, &data_map.get(Symbol::new(&env, "digest")).unwrap())
                .unwrap();
        let ev_gross =
            i128::try_from_val(&env, &data_map.get(Symbol::new(&env, "gross")).unwrap()).unwrap();
        assert_eq!(ev_digest, expected_digest);
        assert_eq!(ev_gross, 1_000_000);
    }

    #[test]
    fn send_its_rejects_invalid_preflight_without_calling_provider() {
        let env = Env::default();
        let treasury = Address::from_string(&String::from_str(&env, SAMPLE_TREASURY));
        let provider = Address::from_string(&String::from_str(&env, STELLAR_ITS_ADDRESS));
        let token = Address::from_string(&String::from_str(&env, SAMPLE_TOKEN));
        let xlm = Address::from_string(&String::from_str(&env, STELLAR_XLM_SAC_ADDRESS));
        let operator = Address::from_string(&String::from_str(&env, SAMPLE_OPERATOR));

        let epoch = [0x42u8; 32];
        let token_id = [0x88u8; 32];
        let cfg_bytes = build_config_bytes(&env, token_id, epoch);
        let parsed =
            validate_init_and_parse_config(&env, &treasury, &provider, &token, &cfg_bytes).unwrap();
        let base = valid_intent(&env, &treasury, &operator, epoch);
        let mut mock = MockIts::default();

        // Operator cannot equal treasury
        assert_eq!(
            execute_its_with(
                &env,
                &treasury,
                &provider,
                &token,
                &xlm,
                &parsed,
                &treasury,
                &base,
                &treasury,
                1_700_000_000,
                &mut mock,
            ),
            Err(Error::Auth)
        );

        // Non-zero handler / non-TRANSFER action rejected
        let mut bad_handler = base.clone();
        bad_handler.handler = BytesN::from_array(&env, &[0x11u8; 20]);
        assert_eq!(
            execute_its_with(
                &env,
                &treasury,
                &provider,
                &token,
                &xlm,
                &parsed,
                &treasury,
                &bad_handler,
                &operator,
                1_700_000_000,
                &mut mock,
            ),
            Err(Error::Recipient)
        );

        // Over max amount (1_000_001) rejected
        let mut over_amt = base.clone();
        over_amt.gross = 1_000_001;
        assert_eq!(
            execute_its_with(
                &env,
                &treasury,
                &provider,
                &token,
                &xlm,
                &parsed,
                &treasury,
                &over_amt,
                &operator,
                1_700_000_000,
                &mut mock,
            ),
            Err(Error::Amount)
        );

        // Expired deadline rejected
        assert_eq!(
            execute_its_with(
                &env,
                &treasury,
                &provider,
                &token,
                &xlm,
                &parsed,
                &treasury,
                &base,
                &operator,
                1_800_000_000,
                &mut mock,
            ),
            Err(Error::Expired)
        );

        // Zero native_cap rejected (operator gas required)
        let mut zero_gas = base.clone();
        zero_gas.native_cap = 0;
        assert_eq!(
            execute_its_with(
                &env,
                &treasury,
                &provider,
                &token,
                &xlm,
                &parsed,
                &treasury,
                &zero_gas,
                &operator,
                1_700_000_000,
                &mut mock,
            ),
            Err(Error::Fee)
        );

        assert_eq!(mock.calls.len(), 0);
    }

    #[test]
    fn constructor_rejects_wrong_its_provider_or_spoofed_config() {
        let env = Env::default();
        let treasury = Address::from_string(&String::from_str(&env, SAMPLE_TREASURY));
        let provider = Address::from_string(&String::from_str(&env, STELLAR_ITS_ADDRESS));
        let token = Address::from_string(&String::from_str(&env, SAMPLE_TOKEN));

        let epoch = [0x42u8; 32];
        let token_id = [0x88u8; 32];
        let cfg = build_config_bytes(&env, token_id, epoch);

        // Spoofed ITS provider address
        let other = Address::from_string(&String::from_str(
            &env,
            "CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY",
        ));
        assert_eq!(
            validate_init_and_parse_config(&env, &treasury, &other, &token, &cfg),
            Err(Error::Provider)
        );

        // Spoofed manager type != 0
        let mut arr = [0u8; CONFIG_LEN as usize];
        cfg.copy_into_slice(&mut arr);
        let mut bad_mgr = arr;
        bad_mgr[19] = 4; // MintBurn instead of NativeInterchainToken=0
        assert_eq!(
            validate_init_and_parse_config(
                &env,
                &treasury,
                &provider,
                &token,
                &Bytes::from_slice(&env, &bad_mgr),
            ),
            Err(Error::Route)
        );

        // Wrong-case destination chain "Ethereum-Sepolia"
        let mut bad_chain = arr;
        bad_chain[272..288].copy_from_slice(b"Ethereum-Sepolia");
        assert_eq!(
            validate_init_and_parse_config(
                &env,
                &treasury,
                &provider,
                &token,
                &Bytes::from_slice(&env, &bad_chain),
            ),
            Err(Error::Route)
        );

        // Salt mismatch against epoch
        let mut bad_salt = arr;
        bad_salt[56] ^= 0xff;
        assert_eq!(
            validate_init_and_parse_config(
                &env,
                &treasury,
                &provider,
                &token,
                &Bytes::from_slice(&env, &bad_salt),
            ),
            Err(Error::Evidence)
        );
    }

    #[test]
    fn encode_send_to_hub_interchain_transfer_matches_axelar_abi_layout() {
        let env = Env::default();
        let caller = Address::from_string(&String::from_str(&env, STELLAR_ITS_ADDRESS));
        let token_id_arr = [0x88u8; 32];
        let token_id = BytesN::from_array(&env, &token_id_arr);
        let dest_chain = String::from_str(&env, TRUSTED_DEST_CHAIN);
        let dest_addr = Bytes::from_slice(&env, &[0x12u8; 20]);

        let encoded = encode_send_to_hub_interchain_transfer(
            &env,
            &token_id,
            &caller,
            &dest_chain,
            &dest_addr,
            1_000_000,
            &None,
        )
        .unwrap();

        // Outer SendToHub(3, "ethereum-sepolia", bytes[384]) = 96 header + 64 chain + 32 len + 384 inner = 576 bytes
        assert_eq!(encoded.len(), 576);
        let mut raw = [0u8; 576];
        encoded.copy_into_slice(&mut raw);

        // Outer SendToHub header words
        assert_eq!(raw[31], 3); // MessageType::SendToHub
        assert_eq!(u32::from_be_bytes([raw[60], raw[61], raw[62], raw[63]]), 96);
        assert_eq!(
            u32::from_be_bytes([raw[92], raw[93], raw[94], raw[95]]),
            160
        );
        assert_eq!(
            u32::from_be_bytes([raw[124], raw[125], raw[126], raw[127]]),
            16
        );
        assert_eq!(&raw[128..144], b"ethereum-sepolia");
        assert_eq!(
            u32::from_be_bytes([raw[188], raw[189], raw[190], raw[191]]),
            384
        );

        // Inner InterchainTransfer(0, tokenId, src[56], dst[20], amount, data[0])
        let inner = &raw[192..576];
        assert_eq!(&inner[0..32], &[0u8; 32]); // MessageType::InterchainTransfer
        assert_eq!(&inner[32..64], &token_id_arr);
        assert_eq!(
            u32::from_be_bytes([inner[92], inner[93], inner[94], inner[95]]),
            192
        );
        assert_eq!(
            u32::from_be_bytes([inner[124], inner[125], inner[126], inner[127]]),
            288
        );
        assert_eq!(
            u128::from_be_bytes(inner[144..160].try_into().unwrap()),
            1_000_000u128
        );
        assert_eq!(
            u32::from_be_bytes([inner[188], inner[189], inner[190], inner[191]]),
            352
        );
        assert_eq!(
            u32::from_be_bytes([inner[220], inner[221], inner[222], inner[223]]),
            56
        );
        assert_eq!(&inner[224..280], STELLAR_ITS_ADDRESS.as_bytes());
        assert_eq!(
            u32::from_be_bytes([inner[316], inner[317], inner[318], inner[319]]),
            20
        );
        assert_eq!(&inner[320..340], &[0x12u8; 20]);
        assert_eq!(
            u32::from_be_bytes([inner[380], inner[381], inner[382], inner[383]]),
            0
        );
    }

    #[contract]
    struct AnyToken;

    #[contractimpl]
    impl AnyToken {
        pub fn transfer(_env: Env, from: Address, _to: Address, _amount: i128) {
            from.require_auth();
        }
    }

    #[contract]
    struct SilentIts;

    #[contractimpl]
    impl SilentIts {
        pub fn gas_service(env: Env) -> Address {
            env.current_contract_address()
        }
        pub fn its_hub_chain_name(env: Env) -> String {
            String::from_str(&env, "axelar")
        }
        pub fn its_hub_address(env: Env) -> String {
            String::from_str(&env, "hub")
        }
        #[allow(clippy::too_many_arguments)]
        pub fn interchain_transfer(
            _env: Env,
            _caller: Address,
            _token_id: BytesN<32>,
            _destination_chain: String,
            _destination_address: Bytes,
            _amount: i128,
            _data: Option<Bytes>,
            _gas_token: Option<Token>,
        ) {
        }
    }

    struct Sent {
        env: Env,
        rail: Address,
        treasury: Address,
        operator: Address,
        intent: BoundIntent,
    }

    fn sent_setup() -> Sent {
        use soroban_sdk::testutils::{Address as _, EnvTestConfig};

        let env = Env::new_with_config(EnvTestConfig {
            capture_snapshot_at_drop: false,
        });
        env.mock_all_auths_allowing_non_root_auth();
        let address = |s: &str| Address::from_string(&String::from_str(&env, s));
        let provider = address(STELLAR_ITS_ADDRESS);
        env.register_at(&provider, SilentIts, ());
        env.register_at(&address(STELLAR_XLM_SAC_ADDRESS), AnyToken, ());
        let token = env.register(AnyToken, ());
        let (treasury, operator) = (Address::generate(&env), Address::generate(&env));
        let epoch = [0x42u8; 32];
        let config = build_config_bytes(&env, [0x88u8; 32], epoch);
        let rail = env.register(RailAxelar, (treasury.clone(), provider, token, config));
        let mut intent = valid_intent(&env, &treasury, &operator, epoch);
        intent.deadline = 3_600;
        Sent {
            env,
            rail,
            treasury,
            operator,
            intent,
        }
    }

    #[test]
    fn send_its_refuses_the_same_intent_twice_until_the_key_expires() {
        use soroban_sdk::testutils::{storage::Persistent as _, Ledger as _};

        let t = sent_setup();
        // Testnet's minimum persistent TTL is above INSTANCE_TTL_THRESHOLD.
        t.env
            .ledger()
            .with_mut(|l| l.min_persistent_entry_ttl = 120_960);
        let client = RailAxelarClient::new(&t.env, &t.rail);
        client.send_its(&t.treasury, &t.intent, &t.operator);
        assert_eq!(
            client.try_send_its(&t.treasury, &t.intent, &t.operator),
            Err(Ok(Error::Replay))
        );
        let ttl = t.env.as_contract(&t.rail, || {
            let digest = compute_intent_digest(&t.env, &t.intent).unwrap();
            t.env
                .storage()
                .persistent()
                .get_ttl(&DataKey::UsedDigest(digest))
        });
        assert!(ttl >= INSTANCE_TTL_EXTEND, "digest ttl {ttl}");
    }

    #[test]
    fn send_its_bounds_the_deadline() {
        let mut t = sent_setup();
        let client = RailAxelarClient::new(&t.env, &t.rail);
        t.intent.deadline = MAX_DEADLINE_WINDOW_SECS + 1;
        assert_eq!(
            client.try_send_its(&t.treasury, &t.intent, &t.operator),
            Err(Ok(Error::Expired))
        );
        t.intent.deadline = MAX_DEADLINE_WINDOW_SECS;
        client.send_its(&t.treasury, &t.intent, &t.operator);
    }
}
