#![no_std]

pub mod attribution;

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, Address,
    Bytes, BytesN, Env,
};

const CONFIG_VERSION: u32 = 1;
const CONFIG_LEN: u32 = 196;
const ROUTE_CCTP_OUTBOUND: u32 = 1;
const STELLAR_TESTNET_DOMAIN: u32 = 27;
const SEPOLIA_DOMAIN: u32 = 0;
const SEPOLIA_CHAIN_ID: u64 = 11_155_111;
const MIN_STANDARD_FINALITY: u32 = 2000;
const ACTION_REFERENCE_DEPOSIT: u32 = 1;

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
pub struct ParsedConfig {
    pub route_code: u32,
    pub source_domain: u32,
    pub destination_domain: u32,
    pub destination_chain_id: u64,
    pub min_finality_threshold: u32,
    pub vault: BytesN<20>,
    pub reference_deposit: BytesN<20>,
    pub epoch: BytesN<32>,
    pub network_hash: BytesN<32>,
    pub source_asset_hash: BytesN<32>,
    pub destination_asset_hash: BytesN<32>,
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

#[contractevent(topics = ["orb1", "BurnRequested"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BurnRequested {
    pub digest: BytesN<32>,
    pub gross: i128,
}

#[allow(dead_code, clippy::too_many_arguments)]
mod messenger_client {
    use soroban_sdk::{contractclient, Address, Bytes, BytesN, Env};

    #[contractclient(name = "CircleMessengerClient")]
    pub trait CircleMessenger {
        fn deposit_for_burn_with_hook(
            env: Env,
            caller: Address,
            amount: i128,
            destination_domain: u32,
            mint_recipient: BytesN<32>,
            burn_token: Address,
            destination_caller: BytesN<32>,
            max_fee: i128,
            min_finality_threshold: u32,
            hook_data: Bytes,
        );
    }
}

use messenger_client::CircleMessengerClient;

trait MessengerInvoker {
    #[allow(clippy::too_many_arguments)]
    fn deposit_for_burn_with_hook(
        &mut self,
        env: &Env,
        caller: &Address,
        amount: i128,
        destination_domain: u32,
        mint_recipient: &BytesN<32>,
        burn_token: &Address,
        destination_caller: &BytesN<32>,
        max_fee: i128,
        min_finality_threshold: u32,
        hook_data: &Bytes,
    );
    /// Token balance of `who`, read before and after the burn.
    fn balance(&self, env: &Env, token: &Address, who: &Address) -> i128;
    /// Allowance `owner` still grants the messenger.
    fn allowance(&self, env: &Env, token: &Address, owner: &Address) -> i128;
}

struct LiveMessenger<'a> {
    provider: &'a Address,
}

impl MessengerInvoker for LiveMessenger<'_> {
    fn deposit_for_burn_with_hook(
        &mut self,
        env: &Env,
        caller: &Address,
        amount: i128,
        destination_domain: u32,
        mint_recipient: &BytesN<32>,
        burn_token: &Address,
        destination_caller: &BytesN<32>,
        max_fee: i128,
        min_finality_threshold: u32,
        hook_data: &Bytes,
    ) {
        let client = CircleMessengerClient::new(env, self.provider);
        client.deposit_for_burn_with_hook(
            caller,
            &amount,
            &destination_domain,
            mint_recipient,
            burn_token,
            destination_caller,
            &max_fee,
            &min_finality_threshold,
            hook_data,
        );
    }

    fn balance(&self, env: &Env, token: &Address, who: &Address) -> i128 {
        soroban_sdk::token::TokenClient::new(env, token).balance(who)
    }

    fn allowance(&self, env: &Env, token: &Address, owner: &Address) -> i128 {
        soroban_sdk::token::TokenClient::new(env, token).allowance(owner, self.provider)
    }
}

#[contract]
pub struct RailCctp;

#[contractimpl]
impl RailCctp {
    pub fn __constructor(
        env: Env,
        treasury: Address,
        provider: Address,
        token: Address,
        config: Bytes,
    ) {
        let parsed =
            match validate_init_and_parse_config(&env, &treasury, &provider, &token, &config) {
                Ok(c) => c,
                Err(e) => panic_with_error!(&env, e),
            };
        let store = env.storage().instance();
        store.set(&DataKey::Treasury, &treasury);
        store.set(&DataKey::Provider, &provider);
        store.set(&DataKey::Token, &token);
        store.set(&DataKey::Config, &parsed);
        store.set(&DataKey::RawConfig, &config);
    }

    pub fn burn(env: Env, treasury: Address, intent: BoundIntent) -> Result<(), Error> {
        let store = env.storage().instance();
        let stored_treasury: Address = store.get(&DataKey::Treasury).ok_or(Error::State)?;
        let provider: Address = store.get(&DataKey::Provider).ok_or(Error::State)?;
        let token: Address = store.get(&DataKey::Token).ok_or(Error::State)?;
        let cfg: ParsedConfig = store.get(&DataKey::Config).ok_or(Error::State)?;

        if treasury != stored_treasury || intent.treasury != stored_treasury {
            return Err(Error::Auth);
        }
        treasury.require_auth();

        let mut messenger = LiveMessenger {
            provider: &provider,
        };
        let event = execute_burn_with(
            &env,
            &stored_treasury,
            &token,
            &cfg,
            &treasury,
            &intent,
            env.ledger().timestamp(),
            true,
            &mut messenger,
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

    pub fn config(env: Env) -> Result<Bytes, Error> {
        env.storage()
            .instance()
            .get(&DataKey::RawConfig)
            .ok_or(Error::State)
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
        return Err(Error::Route);
    }
    parse_config(env, config)
}

#[allow(clippy::too_many_arguments)]
fn execute_burn_with<M: MessengerInvoker>(
    env: &Env,
    stored_treasury: &Address,
    token: &Address,
    cfg: &ParsedConfig,
    treasury: &Address,
    intent: &BoundIntent,
    now_timestamp: u64,
    auth_verified: bool,
    messenger: &mut M,
) -> Result<BurnRequested, Error> {
    if !auth_verified || treasury != stored_treasury || &intent.treasury != stored_treasury {
        return Err(Error::Auth);
    }
    if intent.epoch != cfg.epoch {
        return Err(Error::State);
    }
    if intent.network_hash != cfg.network_hash {
        return Err(Error::Route);
    }
    if intent.route != cfg.route_code {
        return Err(Error::Route);
    }
    if cfg.source_domain != STELLAR_TESTNET_DOMAIN || cfg.destination_domain != SEPOLIA_DOMAIN {
        return Err(Error::Route);
    }
    if cfg.min_finality_threshold < MIN_STANDARD_FINALITY {
        return Err(Error::Route);
    }
    if intent.chain_id != cfg.destination_chain_id {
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
    if intent.action != ACTION_REFERENCE_DEPOSIT {
        return Err(Error::Route);
    }
    if intent.handler != cfg.reference_deposit {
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

    if intent.gross <= 0 || intent.gross % 10 != 0 {
        return Err(Error::Amount);
    }
    let gross_msg = intent.gross / 10;
    if gross_msg > i128::from(u64::MAX) {
        return Err(Error::Amount);
    }

    if intent.fee_cap < 0 || intent.fee_cap % 10 != 0 {
        return Err(Error::Amount);
    }
    if intent.fee_cap >= intent.gross {
        return Err(Error::Fee);
    }
    let fee_cap_msg = intent.fee_cap / 10;

    if intent.minimum <= 0 || intent.minimum > i128::from(u64::MAX) {
        return Err(Error::Amount);
    }
    let net_floor = gross_msg - fee_cap_msg;
    if net_floor < intent.minimum {
        return Err(Error::Fee);
    }
    if intent.native_cap < 0 {
        return Err(Error::Fee);
    }

    let digest = compute_intent_digest(env, intent)?;
    if is_zero_32(&digest) {
        return Err(Error::State);
    }

    let orb1_hook = encode_orb1_hook(
        env,
        &digest,
        &intent.beneficiary,
        &cfg.reference_deposit,
        intent.minimum,
    );
    let vault_b32 = evm_to_bytes32(env, &cfg.vault);

    let balance_before = messenger.balance(env, token, treasury);
    messenger.deposit_for_burn_with_hook(
        env,
        treasury,
        intent.gross,
        cfg.destination_domain,
        &vault_b32,
        token,
        &vault_b32,
        intent.fee_cap,
        cfg.min_finality_threshold,
        &orb1_hook,
    );

    // Actual burn delta must equal gross; gas is native and never leaves principal.
    let balance_after = messenger.balance(env, token, treasury);
    if balance_before.checked_sub(balance_after) != Some(intent.gross) {
        return Err(Error::Evidence);
    }
    // No approval to the messenger may survive the burn.
    if messenger.allowance(env, token, treasury) != 0 {
        return Err(Error::Approval);
    }

    Ok(BurnRequested {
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
    if route_code != ROUTE_CCTP_OUTBOUND {
        return Err(Error::Route);
    }
    let source_domain = u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]);
    let destination_domain = u32::from_be_bytes([buf[12], buf[13], buf[14], buf[15]]);
    if source_domain != STELLAR_TESTNET_DOMAIN || destination_domain != SEPOLIA_DOMAIN {
        return Err(Error::Route);
    }
    let destination_chain_id = u64::from_be_bytes([
        buf[16], buf[17], buf[18], buf[19], buf[20], buf[21], buf[22], buf[23],
    ]);
    if destination_chain_id != SEPOLIA_CHAIN_ID {
        return Err(Error::Route);
    }
    let min_finality_threshold = u32::from_be_bytes([buf[24], buf[25], buf[26], buf[27]]);
    if min_finality_threshold < MIN_STANDARD_FINALITY {
        return Err(Error::Route);
    }

    let mut vault_arr = [0u8; 20];
    vault_arr.copy_from_slice(&buf[28..48]);
    let vault = BytesN::from_array(env, &vault_arr);
    if is_zero_20(&vault) {
        return Err(Error::Recipient);
    }

    let mut ref_arr = [0u8; 20];
    ref_arr.copy_from_slice(&buf[48..68]);
    let reference_deposit = BytesN::from_array(env, &ref_arr);
    if is_zero_20(&reference_deposit) {
        return Err(Error::Recipient);
    }

    let mut epoch_arr = [0u8; 32];
    epoch_arr.copy_from_slice(&buf[68..100]);
    let epoch = BytesN::from_array(env, &epoch_arr);
    if is_zero_32(&epoch) {
        return Err(Error::State);
    }

    let mut net_arr = [0u8; 32];
    net_arr.copy_from_slice(&buf[100..132]);
    let network_hash = BytesN::from_array(env, &net_arr);
    if is_zero_32(&network_hash) {
        return Err(Error::Route);
    }

    let mut src_arr = [0u8; 32];
    src_arr.copy_from_slice(&buf[132..164]);
    let source_asset_hash = BytesN::from_array(env, &src_arr);
    if is_zero_32(&source_asset_hash) {
        return Err(Error::Route);
    }

    let mut dst_arr = [0u8; 32];
    dst_arr.copy_from_slice(&buf[164..196]);
    let destination_asset_hash = BytesN::from_array(env, &dst_arr);
    if is_zero_32(&destination_asset_hash) {
        return Err(Error::Route);
    }

    Ok(ParsedConfig {
        route_code,
        source_domain,
        destination_domain,
        destination_chain_id,
        min_finality_threshold,
        vault,
        reference_deposit,
        epoch,
        network_hash,
        source_asset_hash,
        destination_asset_hash,
    })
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

fn encode_orb1_hook(
    env: &Env,
    digest: &BytesN<32>,
    beneficiary: &BytesN<20>,
    reference_deposit: &BytesN<20>,
    minimum: i128,
) -> Bytes {
    let mut out = [0u8; 92];
    out[0..4].copy_from_slice(b"ORB1");
    out[4..36].copy_from_slice(&digest.to_array());
    out[36..56].copy_from_slice(&beneficiary.to_array());
    out[56..76].copy_from_slice(&reference_deposit.to_array());
    out[76..92].copy_from_slice(&(minimum as u128).to_be_bytes());
    Bytes::from_slice(env, &out)
}

fn evm_to_bytes32(env: &Env, addr: &BytesN<20>) -> BytesN<32> {
    let mut out = [0u8; 32];
    out[12..32].copy_from_slice(&addr.to_array());
    BytesN::from_array(env, &out)
}

fn is_zero_20(v: &BytesN<20>) -> bool {
    v.to_array() == [0u8; 20]
}

fn is_zero_32(v: &BytesN<32>) -> bool {
    v.to_array() == [0u8; 32]
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
mod tests {
    extern crate std;

    use super::*;
    use soroban_sdk::{Event, Map, Symbol, TryFromVal, Val};
    use std::vec::Vec as StdVec;

    struct RecordedBurnCall {
        caller: Address,
        amount: i128,
        destination_domain: u32,
        mint_recipient: BytesN<32>,
        burn_token: Address,
        destination_caller: BytesN<32>,
        max_fee: i128,
        min_finality_threshold: u32,
        hook_data: Bytes,
    }

    struct MockMessenger {
        calls: StdVec<RecordedBurnCall>,
        balance: core::cell::Cell<i128>,
        burn_amount: Option<i128>,
        residual_allowance: i128,
    }

    impl Default for MockMessenger {
        fn default() -> Self {
            Self {
                calls: StdVec::new(),
                balance: core::cell::Cell::new(1_000_000_000),
                burn_amount: None, // None: burn exactly the requested amount
                residual_allowance: 0,
            }
        }
    }

    impl MessengerInvoker for MockMessenger {
        fn deposit_for_burn_with_hook(
            &mut self,
            _env: &Env,
            caller: &Address,
            amount: i128,
            destination_domain: u32,
            mint_recipient: &BytesN<32>,
            burn_token: &Address,
            destination_caller: &BytesN<32>,
            max_fee: i128,
            min_finality_threshold: u32,
            hook_data: &Bytes,
        ) {
            let burned = self.burn_amount.unwrap_or(amount);
            self.balance.set(self.balance.get() - burned);
            self.calls.push(RecordedBurnCall {
                caller: caller.clone(),
                amount,
                destination_domain,
                mint_recipient: mint_recipient.clone(),
                burn_token: burn_token.clone(),
                destination_caller: destination_caller.clone(),
                max_fee,
                min_finality_threshold,
                hook_data: hook_data.clone(),
            });
        }

        fn balance(&self, _: &Env, _: &Address, _: &Address) -> i128 {
            self.balance.get()
        }

        fn allowance(&self, _: &Env, _: &Address, _: &Address) -> i128 {
            self.residual_allowance
        }
    }

    const SRC_ASSET: &str =
        "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
    const DST_ASSET: &str = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
    const PASSPHRASE: &str = "Test SDF Network ; September 2015";
    const FROZEN_MESSENGER: &str = "CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP";
    const FROZEN_TOKEN: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";
    const SAMPLE_TREASURY: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
    const SAMPLE_PROPOSER: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
    const OTHER_CONTRACT: &str = "CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY";

    fn build_config_bytes(
        env: &Env,
        vault: [u8; 20],
        ref_deposit: [u8; 20],
        epoch: [u8; 32],
    ) -> Bytes {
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
        buf[4..8].copy_from_slice(&1u32.to_be_bytes());
        buf[8..12].copy_from_slice(&27u32.to_be_bytes());
        buf[12..16].copy_from_slice(&0u32.to_be_bytes());
        buf[16..24].copy_from_slice(&11_155_111u64.to_be_bytes());
        buf[24..28].copy_from_slice(&2000u32.to_be_bytes());
        buf[28..48].copy_from_slice(&vault);
        buf[48..68].copy_from_slice(&ref_deposit);
        buf[68..100].copy_from_slice(&epoch);
        buf[100..132].copy_from_slice(&net_hash.to_array());
        buf[132..164].copy_from_slice(&src_hash.to_array());
        buf[164..196].copy_from_slice(&dst_hash.to_array());
        Bytes::from_slice(env, &buf)
    }

    fn valid_intent(
        env: &Env,
        treasury: &Address,
        proposer: &Address,
        ref_deposit: [u8; 20],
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
            route: 1,
            chain_id: 11_155_111,
            source_asset: Bytes::from_slice(env, SRC_ASSET.as_bytes()),
            destination_asset: Bytes::from_slice(env, DST_ASSET.as_bytes()),
            gross: 10_000_000,
            beneficiary: BytesN::from_array(env, &[0x12u8; 20]),
            action: 1,
            handler: BytesN::from_array(env, &ref_deposit),
            minimum: 994_000,
            fee_cap: 60_000,
            native_cap: 5_000_000,
            quote_hash: BytesN::from_array(env, &[0x04u8; 32]),
            nonce: BytesN::from_array(env, &[0x05u8; 32]),
            deadline: 1_800_000_000,
        }
    }

    #[test]
    fn burn_invokes_messenger_with_exact_9_args_and_builds_burn_requested_event() {
        let env = Env::default();
        let treasury = Address::from_str(&env, SAMPLE_TREASURY);
        let proposer = Address::from_str(&env, SAMPLE_PROPOSER);
        let provider = Address::from_str(&env, FROZEN_MESSENGER);
        let token = Address::from_str(&env, FROZEN_TOKEN);
        let vault = [0x11u8; 20];
        let ref_deposit = [0x22u8; 20];
        let epoch = [0x01u8; 32];
        let cfg_bytes = build_config_bytes(&env, vault, ref_deposit, epoch);
        let parsed =
            validate_init_and_parse_config(&env, &treasury, &provider, &token, &cfg_bytes).unwrap();

        let intent = valid_intent(&env, &treasury, &proposer, ref_deposit, epoch);
        let expected_digest = compute_intent_digest(&env, &intent).unwrap();
        assert_eq!(
            expected_digest,
            BytesN::from_array(
                &env,
                &[
                    0x1b, 0x9e, 0x41, 0x73, 0x93, 0x67, 0x03, 0x06, 0xea, 0x78, 0x8c, 0xa6, 0x8d,
                    0xaa, 0x47, 0xf6, 0x36, 0x33, 0x27, 0x64, 0xb2, 0x51, 0x19, 0x76, 0x4f, 0xd5,
                    0x6a, 0x3c, 0xdc, 0x52, 0x5b, 0x46,
                ]
            )
        );
        let expected_hook = encode_orb1_hook(
            &env,
            &expected_digest,
            &intent.beneficiary,
            &BytesN::from_array(&env, &ref_deposit),
            intent.minimum,
        );
        let expected_vault_b32 = evm_to_bytes32(&env, &BytesN::from_array(&env, &vault));

        let mut messenger = MockMessenger::default();
        let event = execute_burn_with(
            &env,
            &treasury,
            &token,
            &parsed,
            &treasury,
            &intent,
            1_799_996_400,
            true,
            &mut messenger,
        )
        .unwrap();

        assert_eq!(messenger.calls.len(), 1);
        let call = &messenger.calls[0];
        assert_eq!(call.caller, treasury);
        assert_eq!(call.amount, 10_000_000);
        assert_eq!(call.destination_domain, 0);
        assert_eq!(call.mint_recipient, expected_vault_b32);
        assert_eq!(call.burn_token, token);
        assert_eq!(call.destination_caller, expected_vault_b32);
        assert_eq!(call.max_fee, 60_000);
        assert_eq!(call.min_finality_threshold, 2000);
        assert_eq!(call.hook_data, expected_hook);
        assert_eq!(call.hook_data.len(), 92);

        assert_eq!(event.digest, expected_digest);
        assert_eq!(event.gross, 10_000_000);

        let topics = event.topics(&env);
        assert_eq!(topics.len(), 2);
        assert_eq!(
            Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap(),
            Symbol::new(&env, "orb1")
        );
        assert_eq!(
            Symbol::try_from_val(&env, &topics.get(1).unwrap()).unwrap(),
            Symbol::new(&env, "BurnRequested")
        );

        let data_val: Val = event.data(&env);
        let data_map: Map<Symbol, Val> = Map::try_from_val(&env, &data_val).unwrap();
        assert_eq!(
            BytesN::<32>::try_from_val(&env, &data_map.get(Symbol::new(&env, "digest")).unwrap())
                .unwrap(),
            expected_digest
        );
        assert_eq!(
            i128::try_from_val(&env, &data_map.get(Symbol::new(&env, "gross")).unwrap()).unwrap(),
            10_000_000
        );
    }

    #[test]
    fn burn_rejects_preflight_violations_with_zero_burn() {
        let env = Env::default();
        let treasury = Address::from_str(&env, SAMPLE_TREASURY);
        let proposer = Address::from_str(&env, SAMPLE_PROPOSER);
        let provider = Address::from_str(&env, FROZEN_MESSENGER);
        let token = Address::from_str(&env, FROZEN_TOKEN);
        let other = Address::from_str(&env, OTHER_CONTRACT);
        let vault = [0x11u8; 20];
        let ref_deposit = [0x22u8; 20];
        let epoch = [0x01u8; 32];
        let cfg_bytes = build_config_bytes(&env, vault, ref_deposit, epoch);
        let parsed =
            validate_init_and_parse_config(&env, &treasury, &provider, &token, &cfg_bytes).unwrap();
        let base = valid_intent(&env, &treasury, &proposer, ref_deposit, epoch);

        let mut messenger = MockMessenger::default();

        // Missing auth or wrong treasury
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &base,
                1_799_996_400,
                false,
                &mut messenger,
            ),
            Err(Error::Auth)
        );
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &other,
                &base,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Auth)
        );

        // 7th-digit dust in gross and fee_cap
        let mut dust_gross = base.clone();
        dust_gross.gross = 1_234_561;
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &dust_gross,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Amount)
        );

        let mut dust_fee = base.clone();
        dust_fee.fee_cap = 60_001;
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &dust_fee,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Amount)
        );

        // Stale/excessive fee_cap >= gross or net < minimum
        let mut high_fee = base.clone();
        high_fee.fee_cap = 10_000_000;
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &high_fee,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Fee)
        );

        let mut net_below_min = base.clone();
        net_below_min.fee_cap = 70_000;
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &net_below_min,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Fee)
        );

        // Expired deadline
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &base,
                1_800_000_000,
                true,
                &mut messenger,
            ),
            Err(Error::Expired)
        );

        // Wrong route / chain / action / handler / zero nonce
        let mut wrong_route = base.clone();
        wrong_route.route = 2;
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &wrong_route,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Route)
        );

        let mut wrong_chain = base.clone();
        wrong_chain.chain_id = 1;
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &wrong_chain,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Route)
        );

        let mut wrong_action = base.clone();
        wrong_action.action = 0;
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &wrong_action,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Route)
        );

        let mut wrong_handler = base.clone();
        wrong_handler.handler = BytesN::from_array(&env, &[0x99u8; 20]);
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &wrong_handler,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Recipient)
        );

        let mut zero_nonce = base.clone();
        zero_nonce.nonce = BytesN::from_array(&env, &[0u8; 32]);
        assert_eq!(
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &zero_nonce,
                1_799_996_400,
                true,
                &mut messenger,
            ),
            Err(Error::Replay)
        );

        assert_eq!(messenger.calls.len(), 0);
    }

    #[test]
    fn constructor_rejects_domain_swap_and_duplicate_addresses() {
        let env = Env::default();
        let treasury = Address::from_str(&env, SAMPLE_TREASURY);
        let provider = Address::from_str(&env, FROZEN_MESSENGER);
        let token = Address::from_str(&env, FROZEN_TOKEN);

        let mut swapped = [0u8; CONFIG_LEN as usize];
        swapped[0..4].copy_from_slice(&1u32.to_be_bytes());
        swapped[4..8].copy_from_slice(&1u32.to_be_bytes());
        swapped[8..12].copy_from_slice(&0u32.to_be_bytes());
        swapped[12..16].copy_from_slice(&27u32.to_be_bytes());
        swapped[16..24].copy_from_slice(&11_155_111u64.to_be_bytes());
        swapped[24..28].copy_from_slice(&2000u32.to_be_bytes());
        assert_eq!(
            validate_init_and_parse_config(
                &env,
                &treasury,
                &provider,
                &token,
                &Bytes::from_slice(&env, &swapped)
            ),
            Err(Error::Route)
        );

        let valid_cfg = build_config_bytes(&env, [0x11u8; 20], [0x22u8; 20], [0x01u8; 32]);
        assert_eq!(
            validate_init_and_parse_config(&env, &treasury, &treasury, &token, &valid_cfg),
            Err(Error::Route)
        );
    }

    #[test]
    fn burn_rejects_missing_burn_and_residual_allowance() {
        let env = Env::default();
        let treasury = Address::from_str(&env, SAMPLE_TREASURY);
        let proposer = Address::from_str(&env, SAMPLE_PROPOSER);
        let provider = Address::from_str(&env, FROZEN_MESSENGER);
        let token = Address::from_str(&env, FROZEN_TOKEN);
        let ref_deposit = [0x22u8; 20];
        let epoch = [0x01u8; 32];
        let cfg_bytes = build_config_bytes(&env, [0x11u8; 20], ref_deposit, epoch);
        let parsed =
            validate_init_and_parse_config(&env, &treasury, &provider, &token, &cfg_bytes).unwrap();
        let intent = valid_intent(&env, &treasury, &proposer, ref_deposit, epoch);
        let run = |m: &mut MockMessenger| {
            execute_burn_with(
                &env,
                &treasury,
                &token,
                &parsed,
                &treasury,
                &intent,
                1_799_996_400,
                true,
                m,
            )
        };
        let mut none = MockMessenger {
            burn_amount: Some(0),
            ..Default::default()
        };
        assert_eq!(run(&mut none), Err(Error::Evidence));
        let mut partial = MockMessenger {
            burn_amount: Some(9_999_999),
            ..Default::default()
        };
        assert_eq!(run(&mut partial), Err(Error::Evidence));
        let mut residual = MockMessenger {
            residual_allowance: 1,
            ..Default::default()
        };
        assert_eq!(run(&mut residual), Err(Error::Approval));
    }

    #[contract]
    struct BurningMessenger;

    #[contractimpl]
    impl BurningMessenger {
        #[allow(clippy::too_many_arguments)]
        pub fn deposit_for_burn_with_hook(
            env: Env,
            caller: Address,
            amount: i128,
            _destination_domain: u32,
            _mint_recipient: BytesN<32>,
            burn_token: Address,
            _destination_caller: BytesN<32>,
            _max_fee: i128,
            _min_finality_threshold: u32,
            _hook_data: Bytes,
        ) {
            soroban_sdk::token::TokenClient::new(&env, &burn_token).burn(&caller, &amount);
        }
    }

    struct Sent {
        env: Env,
        rail: Address,
        treasury: Address,
        intent: BoundIntent,
    }

    fn sent_setup() -> Sent {
        use soroban_sdk::testutils::{Address as _, EnvTestConfig};

        let env = Env::new_with_config(EnvTestConfig {
            capture_snapshot_at_drop: false,
        });
        env.mock_all_auths_allowing_non_root_auth();
        let provider = env.register(BurningMessenger, ());
        let token = env
            .register_stellar_asset_contract_v2(Address::generate(&env))
            .address();
        let treasury = Address::generate(&env);
        soroban_sdk::token::StellarAssetClient::new(&env, &token).mint(&treasury, &100_000_000);
        let (ref_deposit, epoch) = ([0x22u8; 20], [0x01u8; 32]);
        let config = build_config_bytes(&env, [0x11u8; 20], ref_deposit, epoch);
        let rail = env.register(RailCctp, (treasury.clone(), provider, token, config));
        let proposer = Address::from_str(&env, SAMPLE_PROPOSER);
        let mut intent = valid_intent(&env, &treasury, &proposer, ref_deposit, epoch);
        intent.deadline = 3_600;
        Sent {
            env,
            rail,
            treasury,
            intent,
        }
    }

    #[test]
    fn burn_refuses_the_same_intent_twice_until_the_key_expires() {
        use soroban_sdk::testutils::{storage::Persistent as _, Ledger as _};

        let t = sent_setup();
        // Testnet's minimum persistent TTL is above INSTANCE_TTL_THRESHOLD.
        t.env
            .ledger()
            .with_mut(|l| l.min_persistent_entry_ttl = 120_960);
        let client = RailCctpClient::new(&t.env, &t.rail);
        client.burn(&t.treasury, &t.intent);
        assert_eq!(
            client.try_burn(&t.treasury, &t.intent),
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
    fn burn_bounds_the_deadline() {
        let mut t = sent_setup();
        let client = RailCctpClient::new(&t.env, &t.rail);
        t.intent.deadline = MAX_DEADLINE_WINDOW_SECS + 1;
        assert_eq!(
            client.try_burn(&t.treasury, &t.intent),
            Err(Ok(Error::Expired))
        );
        t.intent.deadline = MAX_DEADLINE_WINDOW_SECS;
        client.burn(&t.treasury, &t.intent);
    }
}
