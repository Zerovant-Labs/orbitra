extern crate std;

use crate::dispatch::{
    cfg_digest_for, cfg_quorum_check, exec_cfg_approve, exec_dispatch, exec_dispatch_v2,
    exec_pause_route, exec_set_cfg_threshold, exec_set_guardians, exec_set_pause, exec_set_rails,
    exec_unpause_route, CFG_ACTION_SET_THRESHOLD,
};
use crate::dispatch::{
    exec_approve_exception, exec_set_limits, exec_set_pool, exec_set_rolling, limits_digest,
};
use crate::dispatch::{
    exec_pause_asset, exec_rotate_admins, exec_unpause_asset, CFG_ACTION_ROTATE_ADMINS,
};
use crate::dispatch::{exec_pin_wasm, exec_upgrade, exec_upgrade_bound, upgrade_digest};
use crate::dispatch::{
    exec_revoke, exec_rollback, quorum_digest, CFG_ACTION_RAISE_POOL, CFG_ACTION_ROLLBACK,
    CFG_ACTION_SET_RAILS,
};
use crate::exec_release_stale;
use crate::storage::{
    address_strkey_bytes, compute_intent_digest, compute_intent_digest_v2, compute_policy_digest,
    BoundIntent, ContractError, DataKey, Grant, IntentV2Tail, LegV2, PendingPolicy, PolicyBackend,
    Rules, StoredGrant, ACTION_REFERENCE_DEPOSIT, ACTION_TRANSFER, LEDGERS_PER_DAY,
    MAINNET_DISK_READ_BYTES_80, MAINNET_DISK_READ_ENTRIES_80, MAINNET_ENTRY_BYTES_80,
    MAINNET_EVENTS_BYTES_80, MAINNET_INSTRUCTIONS_80, MAINNET_KEY_BYTES_80, MAINNET_MEM_BYTES_80,
    MAINNET_WRITE_BYTES_80, MAINNET_WRITE_ENTRIES_80, OUTCOME_ABSENT, OUTCOME_HELD, OUTCOME_VOID,
    ROUTE_CCTP_IN, ROUTE_CCTP_OUT, ROUTE_ITS_OUT, ROUTE_OFT_OUT, SEPOLIA_CHAIN_ID,
    TTL_EXTEND_TO_LEDGERS, TTL_THRESHOLD_LEDGERS,
};
use crate::storage::{
    month_start_day, payee_committed, pool_status, rules_loosen, week_start_day, Limits,
    PayeeGroup, PoolDef, RollEntry, RuleException, SOFT_MONTHLY, SOFT_PAYEE_CAP, SOFT_WEEKLY,
};
use crate::RailSlots;
use crate::{
    exec_activate, exec_approve, exec_approve_funding, exec_approve_v2, exec_budget,
    exec_constructor, exec_delegate, exec_expire, exec_outcome, exec_policy, exec_reserve,
    exec_reserve_v2, exec_void,
};
use crate::{
    exec_activate_pending, exec_cancel_pending, exec_queue_policy, exec_veto_pending,
    CFG_ACTION_ACTIVATE_POLICY,
};
use soroban_sdk::xdr::ToXdr;
use soroban_sdk::{Address, Bytes, BytesN, Env, Vec};
use std::collections::{BTreeMap, BTreeSet};
use std::format;
use std::string::{String, ToString};
use std::vec::Vec as StdVec;

const NOW_TS: u64 = 1_797_595_200; // 2026-12-18T12:00:00Z
const DAY_INDEX: u64 = NOW_TS / 86_400;
const STELLAR_TESTNET_PASSPHRASE: &[u8] = b"Test SDF Network ; September 2015";
const ASSET_USDC: &[u8] =
    b"stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const DEST_ASSET_USDC: &[u8] = b"eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";

const E01A_TREASURY: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
const E01A_ADMIN: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const E01A_OPERATOR: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";

const B32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn encode_strkey(version_byte: u8, payload: &[u8; 32]) -> String {
    let mut raw = [0u8; 35];
    raw[0] = version_byte;
    raw[1..33].copy_from_slice(payload);
    let crc = crc16_xmodem(&raw[..33]).to_le_bytes();
    raw[33] = crc[0];
    raw[34] = crc[1];

    let mut out = String::with_capacity(56);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for &b in &raw {
        acc = (acc << 8) | (b as u32);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let idx = ((acc >> bits) & 0x1f) as usize;
            out.push(B32_ALPHABET[idx] as char);
        }
    }
    out
}

fn make_account(env: &Env, tag: u8) -> Address {
    let mut pk = [tag; 32];
    pk[0] = tag;
    pk[31] = tag.wrapping_mul(17).wrapping_add(3);
    let strkey = encode_strkey(6 << 3, &pk);
    Address::from_str(env, &strkey)
}

fn make_contract_addr(env: &Env, tag: u8) -> Address {
    let mut hash = [tag; 32];
    hash[0] = tag;
    hash[31] = tag.wrapping_mul(29).wrapping_add(7);
    let strkey = encode_strkey(2 << 3, &hash);
    Address::from_str(env, &strkey)
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum SimKey {
    Policy(u32),
    PolicyHash(u32),
    Revoked(u32),
    Grant([u8; 32]),
    Approval([u8; 32], String),
    Hold([u8; 32]),
    Nonce([u8; 32]),
    Outcome([u8; 32]),
    Used(StdVec<u8>, u64),
    Held(StdVec<u8>),
    Lifetime(StdVec<u8>),
    Funding([u8; 32], String),
    FundUsed([u8; 32]),
    HoldV2([u8; 32]),
}

impl SimKey {
    fn from_data_key(key: &DataKey) -> Self {
        match key {
            DataKey::Policy(v) => Self::Policy(*v),
            DataKey::PolicyHash(v) => Self::PolicyHash(*v),
            DataKey::Revoked(v) => Self::Revoked(*v),
            DataKey::Grant(id) => Self::Grant(id.to_array()),
            DataKey::Approval(k) => {
                Self::Approval(k.digest.to_array(), k.admin.to_string().to_string())
            }
            DataKey::Hold(d) => Self::Hold(d.to_array()),
            DataKey::Nonce(n) => Self::Nonce(n.to_array()),
            DataKey::Outcome(d) => Self::Outcome(d.to_array()),
            DataKey::Used(k) => Self::Used(bytes_to_vec(&k.asset), k.day),
            DataKey::Held(a) => Self::Held(bytes_to_vec(a)),
            DataKey::Lifetime(a) => Self::Lifetime(bytes_to_vec(a)),
            DataKey::Funding(k) => {
                Self::Funding(k.digest.to_array(), k.admin.to_string().to_string())
            }
            DataKey::FundUsed(d) => Self::FundUsed(d.to_array()),
            DataKey::HoldV2(d) => Self::HoldV2(d.to_array()),
            DataKey::Admins
            | DataKey::Operators
            | DataKey::Epoch
            | DataKey::Rails
            | DataKey::Current
            | DataKey::Paused
            | DataKey::ActiveWasm
            | DataKey::RailsRev
            | DataKey::HoldRails(_)
            | DataKey::Guardians
            | DataKey::RoutePause
            | DataKey::CfgThreshold
            | DataKey::CfgSeq
            | DataKey::Pending
            | DataKey::PausedAssets
            | DataKey::AdminsVer
            | DataKey::Pools
            | DataKey::RollOn
            | DataKey::RollLog
            | DataKey::Limits
            | DataKey::HoldCharges(_)
            | DataKey::Exception(_)
            | DataKey::HoldCount
            | DataKey::PrevWasm => panic!("instance keys are not stored in persistent storage"),
        }
    }
}

#[derive(Clone, Debug)]
// Address is larger with the SDK test host enabled; a boxed variant would only clutter test code.
#[allow(clippy::large_enum_variant)]
enum SimVal {
    Rules(Rules),
    Bytes32(BytesN<32>),
    Bool(bool),
    Grant(StoredGrant),
    U64(u64),
    U32(u32),
    I128(i128),
    Intent(BoundIntent),
    Tail(IntentV2Tail),
}

#[derive(Clone)]
struct PersistentEntry {
    val: SimVal,
    live_until: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum EventRecord {
    Initialized {
        epoch: [u8; 32],
    },
    Activated {
        version: u32,
        digest: [u8; 32],
    },
    Delegated {
        grant_id: [u8; 32],
    },
    Approved {
        digest: [u8; 32],
        admin: String,
        until: u64,
    },
    FundingApproved {
        digest: [u8; 32],
        admin: String,
        until: u64,
    },
    Held {
        digest: [u8; 32],
        gross: i128,
    },
    Voided {
        digest: [u8; 32],
    },
    Released {
        digest: [u8; 32],
    },
    PauseChanged {
        paused: bool,
    },
    Revoked {
        version: u32,
    },
    Removed {
        grant_id: [u8; 32],
    },
    Dispatched {
        digest: [u8; 32],
        route: u32,
        gross: i128,
    },
    WasmPinned {
        wasm_hash: [u8; 32],
    },
    Upgraded {
        wasm_hash: [u8; 32],
    },
    RolledBack {
        wasm_hash: [u8; 32],
    },
}

#[derive(Clone, Copy, Debug)]
struct ResourceMeter {
    instructions: u64,
    mem_bytes: u64,
    disk_read_entries: u32,
    write_entries: u32,
    disk_read_bytes: u32,
    write_bytes: u32,
    events_bytes: u32,
}

impl Default for ResourceMeter {
    fn default() -> Self {
        Self {
            instructions: 150_000,
            mem_bytes: 256 * 1024,
            disk_read_entries: 1,
            write_entries: 1,
            disk_read_bytes: 512,
            write_bytes: 256,
            events_bytes: 0,
        }
    }
}

fn bytes_to_vec(b: &Bytes) -> StdVec<u8> {
    let mut out = StdVec::with_capacity(b.len() as usize);
    for byte in b.iter() {
        out.push(byte);
    }
    out
}

struct SimBackend {
    env: Env,
    treasury: Address,
    timestamp: u64,
    ledger_seq: u32,
    network_id: BytesN<32>,
    mock_all_auths: bool,
    authorized: BTreeSet<String>,
    admins: Option<Vec<Address>>,
    operators: Option<Vec<Address>>,
    rails: Option<RailSlots>,
    rails_rev: u64,
    guardians: Option<Vec<Address>>,
    route_mask: u32,
    cfg_threshold: u32,
    cfg_seq: u64,
    pending: Option<PendingPolicy>,
    paused_assets: Option<Vec<Bytes>>,
    admins_ver: u32,
    pools: Option<Vec<PoolDef>>,
    roll_on: bool,
    roll_log: Option<Vec<RollEntry>>,
    limits: Option<Limits>,
    exceptions: BTreeMap<[u8; 32], RuleException>,
    hold_charges: BTreeMap<[u8; 32], Vec<Bytes>>,
    hold_rails: BTreeMap<[u8; 32], u64>,
    epoch: Option<BytesN<32>>,
    current_version: u32,
    paused: bool,
    active_wasm: Option<BytesN<32>>,
    prev_wasm: Option<BytesN<32>>,
    wasm_updates: StdVec<[u8; 32]>,
    instance_live_until: u32,
    persistent: BTreeMap<SimKey, PersistentEntry>,
    archived: BTreeMap<SimKey, PersistentEntry>,
    events: StdVec<(&'static str, &'static str, EventRecord)>,
    meter: ResourceMeter,
    last_meter: ResourceMeter,
    injected_overhead: Option<ResourceMeter>,
}

impl SimBackend {
    fn new(env: Env, treasury: Address) -> Self {
        let net_hash = env
            .crypto()
            .sha256(&Bytes::from_slice(&env, STELLAR_TESTNET_PASSPHRASE))
            .to_bytes();
        Self {
            env,
            treasury,
            timestamp: NOW_TS,
            ledger_seq: 100,
            network_id: net_hash,
            mock_all_auths: true,
            authorized: BTreeSet::new(),
            admins: None,
            operators: None,
            rails: None,
            rails_rev: 0,
            guardians: None,
            route_mask: 0,
            cfg_threshold: 1,
            cfg_seq: 0,
            pending: None,
            paused_assets: None,
            admins_ver: 0,
            pools: None,
            roll_on: true,
            roll_log: None,
            limits: None,
            exceptions: BTreeMap::new(),
            hold_charges: BTreeMap::new(),
            hold_rails: BTreeMap::new(),
            epoch: None,
            current_version: 0,
            paused: false,
            active_wasm: None,
            prev_wasm: None,
            wasm_updates: StdVec::new(),
            instance_live_until: 100 + TTL_EXTEND_TO_LEDGERS,
            persistent: BTreeMap::new(),
            archived: BTreeMap::new(),
            events: StdVec::new(),
            meter: ResourceMeter::default(),
            last_meter: ResourceMeter::default(),
            injected_overhead: None,
        }
    }

    fn reset_call_meter(&mut self) {
        self.meter = self.injected_overhead.unwrap_or_default();
    }

    fn finish_call_meter(&mut self) {
        self.last_meter = self.meter;
    }

    fn advance_ledgers(&mut self, delta: u32) {
        self.ledger_seq = self.ledger_seq.saturating_add(delta);
        let keys_to_archive: StdVec<SimKey> = self
            .persistent
            .iter()
            .filter_map(|(k, v)| {
                if self.ledger_seq > v.live_until {
                    Some(k.clone())
                } else {
                    None
                }
            })
            .collect();
        for k in keys_to_archive {
            if let Some(entry) = self.persistent.remove(&k) {
                self.archived.insert(k, entry);
            }
        }
    }

    fn restore_persistent_key(&mut self, key: &DataKey) -> bool {
        let sk = SimKey::from_data_key(key);
        if let Some(mut entry) = self.archived.remove(&sk) {
            entry.live_until = self.ledger_seq + TTL_EXTEND_TO_LEDGERS;
            self.persistent.insert(sk, entry);
            true
        } else {
            false
        }
    }

    fn get_persistent_ttl(&self, key: &DataKey) -> Option<u32> {
        let sk = SimKey::from_data_key(key);
        self.persistent
            .get(&sk)
            .map(|e| e.live_until.saturating_sub(self.ledger_seq))
    }

    fn is_archived(&self, key: &DataKey) -> bool {
        let sk = SimKey::from_data_key(key);
        self.archived.contains_key(&sk)
    }

    fn extend_sim_entry(&mut self, key: &SimKey) {
        if let Some(entry) = self.persistent.get_mut(key) {
            let remaining = entry.live_until.saturating_sub(self.ledger_seq);
            if remaining <= TTL_THRESHOLD_LEDGERS {
                entry.live_until = self.ledger_seq + TTL_EXTEND_TO_LEDGERS;
            }
        }
    }

    fn set_sim_entry(&mut self, key: SimKey, val: SimVal) {
        self.meter.write_entries = self.meter.write_entries.saturating_add(1);
        self.meter.write_bytes = self.meter.write_bytes.saturating_add(128);
        self.meter.instructions = self.meter.instructions.saturating_add(50_000);
        self.archived.remove(&key);
        self.persistent.insert(
            key,
            PersistentEntry {
                val,
                live_until: self.ledger_seq + TTL_EXTEND_TO_LEDGERS,
            },
        );
    }

    fn check_not_archived(&self, key: &SimKey) -> Result<(), ContractError> {
        if self.archived.contains_key(key) {
            return Err(ContractError::State);
        }
        Ok(())
    }

    fn has_sim_entry(&mut self, key: SimKey) -> Result<bool, ContractError> {
        self.check_not_archived(&key)?;
        self.meter.disk_read_entries = self.meter.disk_read_entries.saturating_add(1);
        self.meter.disk_read_bytes = self.meter.disk_read_bytes.saturating_add(96);
        let exists = self.persistent.contains_key(&key);
        if exists {
            self.extend_sim_entry(&key);
        }
        Ok(exists)
    }

    fn peek_sim_entry(&self, key: &SimKey) -> Result<Option<SimVal>, ContractError> {
        self.check_not_archived(key)?;
        Ok(self.persistent.get(key).map(|e| e.val.clone()))
    }

    fn get_sim_entry(&mut self, key: SimKey) -> Result<Option<SimVal>, ContractError> {
        self.check_not_archived(&key)?;
        self.meter.disk_read_entries = self.meter.disk_read_entries.saturating_add(1);
        self.meter.disk_read_bytes = self.meter.disk_read_bytes.saturating_add(128);
        let out = self.persistent.get(&key).map(|e| e.val.clone());
        if out.is_some() {
            self.extend_sim_entry(&key);
        }
        Ok(out)
    }
}

impl PolicyBackend for SimBackend {
    fn env(&self) -> &Env {
        &self.env
    }

    fn current_contract_address(&self) -> Address {
        self.treasury.clone()
    }

    fn ledger_timestamp(&self) -> u64 {
        self.timestamp
    }

    fn network_id(&self) -> BytesN<32> {
        self.network_id.clone()
    }

    fn require_auth(&mut self, addr: &Address) -> Result<(), ContractError> {
        if self.mock_all_auths {
            return Ok(());
        }
        if self.authorized.contains(&addr.to_string().to_string()) {
            Ok(())
        } else {
            Err(ContractError::Auth)
        }
    }

    fn check_resource_bounds(
        &self,
        key_bytes_estimate: u32,
        entry_bytes_estimate: u32,
    ) -> Result<(), ContractError> {
        if key_bytes_estimate > MAINNET_KEY_BYTES_80
            || entry_bytes_estimate > MAINNET_ENTRY_BYTES_80
            || self.meter.instructions > MAINNET_INSTRUCTIONS_80
            || self.meter.mem_bytes > MAINNET_MEM_BYTES_80
            || self.meter.disk_read_entries > MAINNET_DISK_READ_ENTRIES_80
            || self.meter.write_entries > MAINNET_WRITE_ENTRIES_80
            || self.meter.disk_read_bytes > MAINNET_DISK_READ_BYTES_80
            || self.meter.write_bytes > MAINNET_WRITE_BYTES_80
            || self.meter.events_bytes > MAINNET_EVENTS_BYTES_80
        {
            return Err(ContractError::Resource);
        }
        Ok(())
    }

    fn extend_instance_ttl(&mut self) {
        let remaining = self.instance_live_until.saturating_sub(self.ledger_seq);
        if remaining <= TTL_THRESHOLD_LEDGERS {
            self.instance_live_until = self.ledger_seq + TTL_EXTEND_TO_LEDGERS;
        }
    }

    fn get_admins(&self) -> Result<Vec<Address>, ContractError> {
        Ok(self.admins.clone().unwrap_or_else(|| Vec::new(&self.env)))
    }

    fn set_admins(&mut self, admins: &Vec<Address>) -> Result<(), ContractError> {
        self.admins = Some(admins.clone());
        Ok(())
    }

    fn get_operators(&self) -> Result<Vec<Address>, ContractError> {
        Ok(self
            .operators
            .clone()
            .unwrap_or_else(|| Vec::new(&self.env)))
    }

    fn set_operators(&mut self, operators: &Vec<Address>) -> Result<(), ContractError> {
        self.operators = Some(operators.clone());
        Ok(())
    }

    fn get_rails(&self) -> Result<RailSlots, ContractError> {
        Ok(self.rails.clone().unwrap_or_default())
    }

    fn set_rails(&mut self, rails: &RailSlots) -> Result<(), ContractError> {
        self.rails = Some(rails.clone());
        Ok(())
    }

    fn get_epoch(&self) -> Result<BytesN<32>, ContractError> {
        Ok(self
            .epoch
            .clone()
            .unwrap_or_else(|| BytesN::from_array(&self.env, &[0u8; 32])))
    }

    fn set_epoch(&mut self, epoch: &BytesN<32>) -> Result<(), ContractError> {
        self.epoch = Some(epoch.clone());
        Ok(())
    }

    fn get_current_version(&self) -> Result<u32, ContractError> {
        Ok(self.current_version)
    }

    fn set_current_version(&mut self, version: u32) -> Result<(), ContractError> {
        self.current_version = version;
        Ok(())
    }

    fn is_paused(&self) -> Result<bool, ContractError> {
        Ok(self.paused)
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), ContractError> {
        self.paused = paused;
        Ok(())
    }

    fn has_policy(&mut self, version: u32) -> Result<bool, ContractError> {
        self.has_sim_entry(SimKey::Policy(version))
    }

    fn set_policy(&mut self, version: u32, rules: &Rules) -> Result<(), ContractError> {
        self.set_sim_entry(SimKey::Policy(version), SimVal::Rules(rules.clone()));
        Ok(())
    }

    fn get_policy(&mut self, version: u32) -> Result<Option<Rules>, ContractError> {
        match self.get_sim_entry(SimKey::Policy(version))? {
            Some(SimVal::Rules(r)) => Ok(Some(r)),
            Some(_) => Err(ContractError::State),
            None => Ok(None),
        }
    }

    fn peek_policy(&self, version: u32) -> Result<Option<Rules>, ContractError> {
        match self.peek_sim_entry(&SimKey::Policy(version))? {
            Some(SimVal::Rules(r)) => Ok(Some(r)),
            Some(_) => Err(ContractError::State),
            None => Ok(None),
        }
    }

    fn set_policy_hash(&mut self, version: u32, hash: &BytesN<32>) -> Result<(), ContractError> {
        self.set_sim_entry(SimKey::PolicyHash(version), SimVal::Bytes32(hash.clone()));
        Ok(())
    }

    fn get_policy_hash(&mut self, version: u32) -> Result<Option<BytesN<32>>, ContractError> {
        match self.get_sim_entry(SimKey::PolicyHash(version))? {
            Some(SimVal::Bytes32(b)) => Ok(Some(b)),
            Some(_) => Err(ContractError::State),
            None => Ok(None),
        }
    }

    fn set_revoked(&mut self, version: u32, revoked: bool) -> Result<(), ContractError> {
        self.set_sim_entry(SimKey::Revoked(version), SimVal::Bool(revoked));
        Ok(())
    }

    fn is_revoked(&mut self, version: u32) -> Result<bool, ContractError> {
        match self.get_sim_entry(SimKey::Revoked(version))? {
            Some(SimVal::Bool(b)) => Ok(b),
            Some(_) => Err(ContractError::State),
            None => Ok(false),
        }
    }

    fn has_grant(&mut self, grant_id: &BytesN<32>) -> Result<bool, ContractError> {
        self.has_sim_entry(SimKey::Grant(grant_id.to_array()))
    }

    fn set_grant(
        &mut self,
        grant_id: &BytesN<32>,
        stored: &StoredGrant,
    ) -> Result<(), ContractError> {
        self.set_sim_entry(
            SimKey::Grant(grant_id.to_array()),
            SimVal::Grant(stored.clone()),
        );
        Ok(())
    }

    fn get_grant(&mut self, grant_id: &BytesN<32>) -> Result<Option<StoredGrant>, ContractError> {
        match self.get_sim_entry(SimKey::Grant(grant_id.to_array()))? {
            Some(SimVal::Grant(g)) => Ok(Some(g)),
            Some(_) => Err(ContractError::State),
            None => Ok(None),
        }
    }

    fn has_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<bool, ContractError> {
        self.has_sim_entry(SimKey::Approval(
            digest.to_array(),
            admin.to_string().to_string(),
        ))
    }

    fn set_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
        until: u64,
    ) -> Result<(), ContractError> {
        self.set_sim_entry(
            SimKey::Approval(digest.to_array(), admin.to_string().to_string()),
            SimVal::U64(until),
        );
        Ok(())
    }

    fn get_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<Option<u64>, ContractError> {
        match self.get_sim_entry(SimKey::Approval(
            digest.to_array(),
            admin.to_string().to_string(),
        ))? {
            Some(SimVal::U64(u)) => Ok(Some(u)),
            Some(_) => Err(ContractError::State),
            None => Ok(None),
        }
    }

    fn set_hold(&mut self, digest: &BytesN<32>, intent: &BoundIntent) -> Result<(), ContractError> {
        self.set_sim_entry(
            SimKey::Hold(digest.to_array()),
            SimVal::Intent(intent.clone()),
        );
        Ok(())
    }

    fn get_hold(&mut self, digest: &BytesN<32>) -> Result<Option<BoundIntent>, ContractError> {
        match self.get_sim_entry(SimKey::Hold(digest.to_array()))? {
            Some(SimVal::Intent(i)) => Ok(Some(i)),
            Some(_) => Err(ContractError::State),
            None => Ok(None),
        }
    }

    fn set_hold_v2(
        &mut self,
        digest: &BytesN<32>,
        tail: &IntentV2Tail,
    ) -> Result<(), ContractError> {
        self.set_sim_entry(
            SimKey::HoldV2(digest.to_array()),
            SimVal::Tail(tail.clone()),
        );
        Ok(())
    }

    fn get_hold_v2(&mut self, digest: &BytesN<32>) -> Result<Option<IntentV2Tail>, ContractError> {
        match self.get_sim_entry(SimKey::HoldV2(digest.to_array()))? {
            Some(SimVal::Tail(t)) => Ok(Some(t)),
            Some(_) => Err(ContractError::State),
            None => Ok(None),
        }
    }

    fn remove_hold(&mut self, digest: &BytesN<32>) -> Result<(), ContractError> {
        self.meter.write_entries = self.meter.write_entries.saturating_add(1);
        self.persistent.remove(&SimKey::Hold(digest.to_array()));
        Ok(())
    }

    fn get_guardians(&self) -> Result<Vec<Address>, ContractError> {
        Ok(self
            .guardians
            .clone()
            .unwrap_or_else(|| Vec::new(&self.env)))
    }

    fn set_guardians(&mut self, guardians: &Vec<Address>) -> Result<(), ContractError> {
        self.guardians = Some(guardians.clone());
        Ok(())
    }

    fn rolling_on(&self) -> Result<bool, ContractError> {
        Ok(self.roll_on)
    }

    fn set_rolling_on(&mut self, on: bool) -> Result<(), ContractError> {
        self.roll_on = on;
        Ok(())
    }

    fn get_roll_log(&self) -> Result<Vec<RollEntry>, ContractError> {
        Ok(self.roll_log.clone().unwrap_or_else(|| Vec::new(&self.env)))
    }

    fn set_roll_log(&mut self, log: &Vec<RollEntry>) -> Result<(), ContractError> {
        self.roll_log = Some(log.clone());
        Ok(())
    }

    fn get_pools(&self) -> Result<Vec<PoolDef>, ContractError> {
        Ok(self.pools.clone().unwrap_or_else(|| Vec::new(&self.env)))
    }

    fn set_pools(&mut self, pools: &Vec<PoolDef>) -> Result<(), ContractError> {
        self.pools = Some(pools.clone());
        Ok(())
    }

    fn get_limits(&self) -> Result<Option<Limits>, ContractError> {
        Ok(self.limits.clone())
    }

    fn set_limits(&mut self, limits: &Limits) -> Result<(), ContractError> {
        self.limits = Some(limits.clone());
        Ok(())
    }

    fn get_exception(
        &mut self,
        digest: &BytesN<32>,
    ) -> Result<Option<RuleException>, ContractError> {
        Ok(self.exceptions.get(&digest.to_array()).cloned())
    }

    fn set_exception(
        &mut self,
        digest: &BytesN<32>,
        exception: &RuleException,
    ) -> Result<(), ContractError> {
        self.exceptions.insert(digest.to_array(), exception.clone());
        Ok(())
    }

    fn get_hold_charges(&mut self, digest: &BytesN<32>) -> Result<Vec<Bytes>, ContractError> {
        Ok(self
            .hold_charges
            .get(&digest.to_array())
            .cloned()
            .unwrap_or_else(|| Vec::new(&self.env)))
    }

    fn set_hold_charges(
        &mut self,
        digest: &BytesN<32>,
        slots: &Vec<Bytes>,
    ) -> Result<(), ContractError> {
        self.hold_charges.insert(digest.to_array(), slots.clone());
        Ok(())
    }

    fn admins_version(&self) -> Result<u32, ContractError> {
        Ok(self.admins_ver)
    }

    fn bump_admins_version(&mut self) -> Result<(), ContractError> {
        self.admins_ver += 1;
        Ok(())
    }

    fn get_paused_assets(&self) -> Result<Vec<Bytes>, ContractError> {
        Ok(self
            .paused_assets
            .clone()
            .unwrap_or_else(|| Vec::new(&self.env)))
    }

    fn set_paused_assets(&mut self, assets: &Vec<Bytes>) -> Result<(), ContractError> {
        self.paused_assets = Some(assets.clone());
        Ok(())
    }

    fn get_pending(&self) -> Result<Option<PendingPolicy>, ContractError> {
        Ok(self.pending.clone())
    }

    fn set_pending(&mut self, pending: Option<&PendingPolicy>) -> Result<(), ContractError> {
        self.pending = pending.cloned();
        Ok(())
    }

    fn cfg_threshold(&self) -> Result<u32, ContractError> {
        Ok(self.cfg_threshold)
    }

    fn set_cfg_threshold(&mut self, threshold: u32) -> Result<(), ContractError> {
        self.cfg_threshold = threshold;
        Ok(())
    }

    fn cfg_seq(&self) -> Result<u64, ContractError> {
        Ok(self.cfg_seq)
    }

    fn bump_cfg_seq(&mut self) -> Result<(), ContractError> {
        self.cfg_seq += 1;
        Ok(())
    }

    fn route_pause_mask(&self) -> Result<u32, ContractError> {
        Ok(self.route_mask)
    }

    fn set_route_pause_mask(&mut self, mask: u32) -> Result<(), ContractError> {
        self.route_mask = mask;
        Ok(())
    }

    fn rails_rev(&self) -> Result<u64, ContractError> {
        Ok(self.rails_rev)
    }

    fn bump_rails_rev(&mut self) -> Result<(), ContractError> {
        self.rails_rev += 1;
        Ok(())
    }

    fn get_hold_rails_rev(&mut self, digest: &BytesN<32>) -> Result<Option<u64>, ContractError> {
        Ok(self.hold_rails.get(&digest.to_array()).copied())
    }

    fn set_hold_rails_rev(&mut self, digest: &BytesN<32>, rev: u64) -> Result<(), ContractError> {
        self.hold_rails.insert(digest.to_array(), rev);
        Ok(())
    }

    fn has_nonce(&mut self, nonce: &BytesN<32>) -> Result<bool, ContractError> {
        self.has_sim_entry(SimKey::Nonce(nonce.to_array()))
    }

    fn set_nonce(&mut self, nonce: &BytesN<32>, digest: &BytesN<32>) -> Result<(), ContractError> {
        self.set_sim_entry(
            SimKey::Nonce(nonce.to_array()),
            SimVal::Bytes32(digest.clone()),
        );
        Ok(())
    }

    fn extend_nonce_ttl(&mut self, nonce: &BytesN<32>) -> Result<(), ContractError> {
        let sk = SimKey::Nonce(nonce.to_array());
        self.check_not_archived(&sk)?;
        if let Some(entry) = self.persistent.get_mut(&sk) {
            entry.live_until = self.ledger_seq + TTL_EXTEND_TO_LEDGERS;
        }
        Ok(())
    }

    fn get_outcome(&mut self, digest: &BytesN<32>) -> Result<u32, ContractError> {
        match self.get_sim_entry(SimKey::Outcome(digest.to_array()))? {
            Some(SimVal::U32(s)) => Ok(s),
            Some(_) => Err(ContractError::State),
            None => Ok(OUTCOME_ABSENT),
        }
    }

    fn peek_outcome(&self, digest: &BytesN<32>) -> Result<u32, ContractError> {
        match self.peek_sim_entry(&SimKey::Outcome(digest.to_array()))? {
            Some(SimVal::U32(s)) => Ok(s),
            Some(_) => Err(ContractError::State),
            None => Ok(OUTCOME_ABSENT),
        }
    }

    fn set_outcome(&mut self, digest: &BytesN<32>, status: u32) -> Result<(), ContractError> {
        self.set_sim_entry(SimKey::Outcome(digest.to_array()), SimVal::U32(status));
        Ok(())
    }

    fn get_used(&mut self, asset: &Bytes, day: u64) -> Result<i128, ContractError> {
        match self.get_sim_entry(SimKey::Used(bytes_to_vec(asset), day))? {
            Some(SimVal::I128(v)) => Ok(v),
            Some(_) => Err(ContractError::State),
            None => Ok(0),
        }
    }

    fn peek_used(&self, asset: &Bytes, day: u64) -> Result<i128, ContractError> {
        match self.peek_sim_entry(&SimKey::Used(bytes_to_vec(asset), day))? {
            Some(SimVal::I128(v)) => Ok(v),
            Some(_) => Err(ContractError::State),
            None => Ok(0),
        }
    }

    fn get_held(&mut self, asset: &Bytes) -> Result<i128, ContractError> {
        match self.get_sim_entry(SimKey::Held(bytes_to_vec(asset)))? {
            Some(SimVal::I128(v)) => Ok(v),
            Some(_) => Err(ContractError::State),
            None => Ok(0),
        }
    }

    fn peek_held(&self, asset: &Bytes) -> Result<i128, ContractError> {
        match self.peek_sim_entry(&SimKey::Held(bytes_to_vec(asset)))? {
            Some(SimVal::I128(v)) => Ok(v),
            Some(_) => Err(ContractError::State),
            None => Ok(0),
        }
    }

    fn set_held(&mut self, asset: &Bytes, value: i128) -> Result<(), ContractError> {
        self.set_sim_entry(SimKey::Held(bytes_to_vec(asset)), SimVal::I128(value));
        Ok(())
    }

    fn get_lifetime(&mut self, asset: &Bytes) -> Result<i128, ContractError> {
        match self.get_sim_entry(SimKey::Lifetime(bytes_to_vec(asset)))? {
            Some(SimVal::I128(v)) => Ok(v),
            Some(_) => Err(ContractError::State),
            None => Ok(0),
        }
    }

    fn peek_lifetime(&self, asset: &Bytes) -> Result<i128, ContractError> {
        match self.peek_sim_entry(&SimKey::Lifetime(bytes_to_vec(asset)))? {
            Some(SimVal::I128(v)) => Ok(v),
            Some(_) => Err(ContractError::State),
            None => Ok(0),
        }
    }

    fn has_funding_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<bool, ContractError> {
        self.has_sim_entry(SimKey::Funding(
            digest.to_array(),
            admin.to_string().to_string(),
        ))
    }

    fn set_funding_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
        until: u64,
    ) -> Result<(), ContractError> {
        self.set_sim_entry(
            SimKey::Funding(digest.to_array(), admin.to_string().to_string()),
            SimVal::U64(until),
        );
        Ok(())
    }

    fn has_funding_used(&mut self, digest: &BytesN<32>) -> Result<bool, ContractError> {
        self.has_sim_entry(SimKey::FundUsed(digest.to_array()))
    }

    fn set_funding_used(&mut self, digest: &BytesN<32>, used: bool) -> Result<(), ContractError> {
        self.set_sim_entry(SimKey::FundUsed(digest.to_array()), SimVal::Bool(used));
        Ok(())
    }

    fn emit_initialized(&mut self, epoch: BytesN<32>) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        self.events.push((
            "orb1",
            "Initialized",
            EventRecord::Initialized {
                epoch: epoch.to_array(),
            },
        ));
    }

    fn emit_activated(&mut self, version: u32, digest: BytesN<32>) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        self.events.push((
            "orb1",
            "Activated",
            EventRecord::Activated {
                version,
                digest: digest.to_array(),
            },
        ));
    }

    fn emit_delegated(&mut self, grant_id: BytesN<32>) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        self.events.push((
            "orb1",
            "Delegated",
            EventRecord::Delegated {
                grant_id: grant_id.to_array(),
            },
        ));
    }

    fn emit_approved(&mut self, digest: BytesN<32>, admin: Address, until: u64) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(128);
        self.events.push((
            "orb1",
            "Approved",
            EventRecord::Approved {
                digest: digest.to_array(),
                admin: admin.to_string().to_string(),
                until,
            },
        ));
    }

    fn emit_funding_approved(&mut self, digest: BytesN<32>, admin: Address, until: u64) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(128);
        self.events.push((
            "orb1",
            "FundingApproved",
            EventRecord::FundingApproved {
                digest: digest.to_array(),
                admin: admin.to_string().to_string(),
                until,
            },
        ));
    }

    fn emit_held(&mut self, digest: BytesN<32>, gross: i128) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(80);
        self.events.push((
            "orb1",
            "Held",
            EventRecord::Held {
                digest: digest.to_array(),
                gross,
            },
        ));
    }

    fn emit_voided(&mut self, digest: BytesN<32>) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        self.events.push((
            "orb1",
            "Voided",
            EventRecord::Voided {
                digest: digest.to_array(),
            },
        ));
    }

    fn emit_released(&mut self, digest: BytesN<32>) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        self.events.push((
            "orb1",
            "Released",
            EventRecord::Released {
                digest: digest.to_array(),
            },
        ));
    }

    fn set_used(&mut self, asset: &Bytes, day: u64, value: i128) -> Result<(), ContractError> {
        self.set_sim_entry(SimKey::Used(bytes_to_vec(asset), day), SimVal::I128(value));
        Ok(())
    }

    fn set_lifetime(&mut self, asset: &Bytes, value: i128) -> Result<(), ContractError> {
        self.set_sim_entry(SimKey::Lifetime(bytes_to_vec(asset)), SimVal::I128(value));
        Ok(())
    }

    fn dispatch_rail(
        &mut self,
        _rail: &Address,
        _operator: &Address,
        _intent: &BoundIntent,
    ) -> Result<(), ContractError> {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        Ok(())
    }

    fn emit_pause_changed(&mut self, paused: bool) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(48);
        self.events
            .push(("orb1", "PauseChanged", EventRecord::PauseChanged { paused }));
    }

    fn emit_revoked(&mut self, version: u32) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(48);
        self.events
            .push(("orb1", "Revoked", EventRecord::Revoked { version }));
    }

    fn emit_removed(&mut self, grant_id: BytesN<32>) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        self.events.push((
            "orb1",
            "Removed",
            EventRecord::Removed {
                grant_id: grant_id.to_array(),
            },
        ));
    }

    fn emit_dispatched(&mut self, digest: BytesN<32>, route: u32, gross: i128) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(96);
        self.events.push((
            "orb1",
            "Dispatched",
            EventRecord::Dispatched {
                digest: digest.to_array(),
                route,
                gross,
            },
        ));
    }

    fn get_active_wasm(&self) -> Result<Option<BytesN<32>>, ContractError> {
        Ok(self.active_wasm.clone())
    }

    fn set_active_wasm(&mut self, hash: &BytesN<32>) -> Result<(), ContractError> {
        self.active_wasm = Some(hash.clone());
        Ok(())
    }

    fn get_prev_wasm(&self) -> Result<Option<BytesN<32>>, ContractError> {
        Ok(self.prev_wasm.clone())
    }

    fn set_prev_wasm(&mut self, hash: Option<&BytesN<32>>) -> Result<(), ContractError> {
        self.prev_wasm = hash.cloned();
        Ok(())
    }

    fn update_contract_wasm(&mut self, hash: &BytesN<32>) -> Result<(), ContractError> {
        self.wasm_updates.push(hash.to_array());
        Ok(())
    }

    fn emit_wasm_pinned(&mut self, wasm_hash: BytesN<32>) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        self.events.push((
            "orb1",
            "WasmPinned",
            EventRecord::WasmPinned {
                wasm_hash: wasm_hash.to_array(),
            },
        ));
    }

    fn emit_upgraded(&mut self, wasm_hash: BytesN<32>) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        self.events.push((
            "orb1",
            "Upgraded",
            EventRecord::Upgraded {
                wasm_hash: wasm_hash.to_array(),
            },
        ));
    }

    fn emit_rolled_back(&mut self, wasm_hash: BytesN<32>) {
        self.meter.events_bytes = self.meter.events_bytes.saturating_add(64);
        self.events.push((
            "orb1",
            "RolledBack",
            EventRecord::RolledBack {
                wasm_hash: wasm_hash.to_array(),
            },
        ));
    }
}

struct Fixture {
    env: Env,
    backend: SimBackend,
    treasury: Address,
    admin1: Address,
    admin2: Address,
    operator1: Address,
    operator2: Address,
    agent: Address,
    epoch: BytesN<32>,
    asset: Bytes,
    dest_asset: Bytes,
    ben1: [u8; 20],
    ben2: [u8; 20],
    handler: [u8; 20],
}

fn call_activate(
    b: &mut SimBackend,
    admin: Address,
    version: u32,
    rules: Rules,
) -> Result<(), ContractError> {
    b.reset_call_meter();
    let res = exec_activate(b, admin, version, rules);
    b.finish_call_meter();
    res
}

fn call_delegate(b: &mut SimBackend, admin: Address, grant: Grant) -> Result<(), ContractError> {
    b.reset_call_meter();
    let res = exec_delegate(b, admin, grant);
    b.finish_call_meter();
    res
}

fn call_approve(
    b: &mut SimBackend,
    admin: Address,
    intent: BoundIntent,
    until: u64,
) -> Result<(), ContractError> {
    b.reset_call_meter();
    let res = exec_approve(b, admin, intent, until);
    b.finish_call_meter();
    res
}

fn call_approve_funding(
    b: &mut SimBackend,
    admin: Address,
    digest: BytesN<32>,
    until: u64,
) -> Result<(), ContractError> {
    b.reset_call_meter();
    let res = exec_approve_funding(b, admin, digest, until);
    b.finish_call_meter();
    res
}

fn call_reserve(
    b: &mut SimBackend,
    operator: Address,
    intent: BoundIntent,
) -> Result<(), ContractError> {
    b.reset_call_meter();
    let res = exec_reserve(b, operator, intent);
    b.finish_call_meter();
    res
}

fn call_void(b: &mut SimBackend, admin: Address, digest: BytesN<32>) -> Result<(), ContractError> {
    b.reset_call_meter();
    let res = exec_void(b, admin, digest);
    b.finish_call_meter();
    res
}

fn call_expire(b: &mut SimBackend, digest: BytesN<32>) -> Result<(), ContractError> {
    b.reset_call_meter();
    let res = exec_expire(b, digest);
    b.finish_call_meter();
    res
}

fn setup_fixture(threshold: u32, per_intent: i128, daily: i128, exposure: i128) -> Fixture {
    let env = Env::default();
    let treasury = make_contract_addr(&env, 1);
    let mut admin1 = make_account(&env, 10);
    let mut admin2 = make_account(&env, 11);
    if address_strkey_bytes(&admin1) > address_strkey_bytes(&admin2) {
        core::mem::swap(&mut admin1, &mut admin2);
    }
    let operator1 = make_account(&env, 20);
    let operator2 = make_account(&env, 21);
    let agent = make_account(&env, 30);
    let rail = make_contract_addr(&env, 40);
    let epoch = BytesN::from_array(&env, &[0x11; 32]);

    let mut backend = SimBackend::new(env.clone(), treasury.clone());
    let admins = Vec::from_array(&env, [admin1.clone(), admin2.clone()]);
    let operators = Vec::from_array(&env, [operator1.clone(), operator2.clone()]);
    let rails = RailSlots {
        cctp: Some(rail),
        ..Default::default()
    };

    backend.reset_call_meter();
    exec_constructor(&mut backend, admins, operators, epoch.clone(), rails).unwrap();
    backend.finish_call_meter();

    let asset = Bytes::from_slice(&env, ASSET_USDC);
    let dest_asset = Bytes::from_slice(&env, DEST_ASSET_USDC);
    let ben1 = [0x12u8; 20];
    let ben2 = [0x22u8; 20];
    let handler = [0x34u8; 20];

    let rules = Rules {
        start: NOW_TS - 60,
        end: NOW_TS + 86_400,
        asset: asset.clone(),
        routes: Vec::from_array(&env, [ROUTE_CCTP_OUT, ROUTE_OFT_OUT, ROUTE_ITS_OUT]),
        beneficiaries: Vec::from_array(
            &env,
            [
                Bytes::from_array(&env, &ben1),
                Bytes::from_array(&env, &ben2),
            ],
        ),
        actions: Vec::from_array(&env, [ACTION_TRANSFER, ACTION_REFERENCE_DEPOSIT]),
        per_intent,
        daily,
        exposure,
        fee_cap: 1_000_000,
        native_cap: 5_000_000,
        minimum: 990_000,
        threshold,
        approvers: Vec::from_array(&env, [admin1.clone(), admin2.clone()]),
    };

    call_activate(&mut backend, admin1.clone(), 1, rules).unwrap();

    Fixture {
        env,
        backend,
        treasury,
        admin1,
        admin2,
        operator1,
        operator2,
        agent,
        epoch,
        asset,
        dest_asset,
        ben1,
        ben2,
        handler,
    }
}

fn make_intent(f: &Fixture, nonce_byte: u8, gross: i128, deadline: u64) -> BoundIntent {
    let rules = exec_policy(&f.backend, 1).unwrap();
    let policy_hash = compute_policy_digest(&f.env, &f.epoch, &f.treasury, 1, &rules);
    BoundIntent {
        epoch: f.epoch.clone(),
        org: BytesN::from_array(
            &f.env,
            &[0, 0, 0, 0, 0, 0, 0x40, 0, 0x80, 0, 0, 0, 0, 0, 0, 1],
        ),
        treasury: f.treasury.clone(),
        network_hash: f.backend.network_id(),
        version: 1,
        policy_hash,
        proposer: f.operator1.clone(),
        grant_id: BytesN::from_array(&f.env, &[0u8; 32]),
        route: ROUTE_CCTP_OUT,
        chain_id: SEPOLIA_CHAIN_ID,
        source_asset: f.asset.clone(),
        destination_asset: f.dest_asset.clone(),
        gross,
        beneficiary: BytesN::from_array(&f.env, &f.ben1),
        action: ACTION_REFERENCE_DEPOSIT,
        handler: BytesN::from_array(&f.env, &f.handler),
        minimum: (gross / 10) - 6_000,
        fee_cap: 60_000,
        native_cap: 5_000_000,
        quote_hash: BytesN::from_array(&f.env, &[0x33; 32]),
        nonce: BytesN::from_array(&f.env, &[nonce_byte; 32]),
        deadline,
    }
}

#[test]
fn e01_b1_constructor_validation_auth_and_events() {
    let env = Env::default();
    let admin = make_account(&env, 1);
    let operator = make_account(&env, 2);
    let rail = make_contract_addr(&env, 3);
    let epoch = BytesN::from_array(&env, &[0xaa; 32]);

    // Missing first-admin authorization fails closed with Auth
    let mut unauth_backend = SimBackend::new(env.clone(), make_contract_addr(&env, 99));
    unauth_backend.mock_all_auths = false;
    assert_eq!(
        exec_constructor(
            &mut unauth_backend,
            Vec::from_array(&env, [admin.clone()]),
            Vec::from_array(&env, [operator.clone()]),
            epoch.clone(),
            RailSlots {
                cctp: Some(rail.clone()),
                ..Default::default()
            },
        ),
        Err(ContractError::Auth)
    );

    // Authorized constructor succeeds and emits ("orb1", "Initialized") with epoch
    let mut backend = SimBackend::new(env.clone(), make_contract_addr(&env, 99));
    exec_constructor(
        &mut backend,
        Vec::from_array(&env, [admin.clone()]),
        Vec::from_array(&env, [operator.clone()]),
        epoch.clone(),
        RailSlots {
            cctp: Some(rail.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(backend.events.len(), 1);
    assert_eq!(
        backend.events[0],
        (
            "orb1",
            "Initialized",
            EventRecord::Initialized { epoch: [0xaa; 32] }
        )
    );

    // Reject empty / overlapping / duplicate sets
    let mut bad = SimBackend::new(env.clone(), make_contract_addr(&env, 100));
    assert_eq!(
        exec_constructor(
            &mut bad,
            Vec::new(&env),
            Vec::from_array(&env, [operator.clone()]),
            epoch.clone(),
            RailSlots {
                cctp: Some(rail.clone()),
                ..Default::default()
            },
        ),
        Err(ContractError::Auth)
    );
    assert_eq!(
        exec_constructor(
            &mut bad,
            Vec::from_array(&env, [admin.clone()]),
            Vec::from_array(&env, [admin.clone()]),
            epoch.clone(),
            RailSlots {
                cctp: Some(rail.clone()),
                ..Default::default()
            },
        ),
        Err(ContractError::Auth)
    );
    assert_eq!(
        exec_constructor(
            &mut bad,
            Vec::from_array(&env, [admin.clone(), admin.clone()]),
            Vec::from_array(&env, [operator.clone()]),
            epoch.clone(),
            RailSlots {
                cctp: Some(rail.clone()),
                ..Default::default()
            },
        ),
        Err(ContractError::Auth)
    );

    // >8 admins or no rails rejected
    let nine_admins = Vec::from_array(
        &env,
        [
            make_account(&env, 51),
            make_account(&env, 52),
            make_account(&env, 53),
            make_account(&env, 54),
            make_account(&env, 55),
            make_account(&env, 56),
            make_account(&env, 57),
            make_account(&env, 58),
            make_account(&env, 59),
        ],
    );
    assert_eq!(
        exec_constructor(
            &mut bad,
            nine_admins,
            Vec::from_array(&env, [operator]),
            epoch,
            RailSlots {
                cctp: Some(rail),
                ..Default::default()
            },
        ),
        Err(ContractError::Auth)
    );
}

#[test]
fn e01_b1_policy_activation_delegation_and_funding_approval() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let stored_v1 = exec_policy(&f.backend, 1).unwrap();
    assert_eq!(stored_v1.per_intent, 30_000_000);

    // Verify Activated event payload
    assert_eq!(f.backend.events.len(), 2);
    assert_eq!(f.backend.events[1].0, "orb1");
    assert_eq!(f.backend.events[1].1, "Activated");

    // Non-admin cannot activate
    assert_eq!(
        call_activate(&mut f.backend, f.operator1.clone(), 2, stored_v1.clone()),
        Err(ContractError::Auth)
    );
    // Non-monotonic versions rejected
    assert_eq!(
        call_activate(&mut f.backend, f.admin1.clone(), 1, stored_v1.clone()),
        Err(ContractError::Version)
    );
    assert_eq!(
        call_activate(&mut f.backend, f.admin1.clone(), 3, stored_v1.clone()),
        Err(ContractError::Version)
    );

    // Invalid rules rejected (per_intent > daily, threshold == 0, unsorted approvers)
    let mut bad_rules = stored_v1.clone();
    bad_rules.per_intent = 50_000_000;
    assert_eq!(
        call_activate(&mut f.backend, f.admin1.clone(), 2, bad_rules),
        Err(ContractError::Budget)
    );
    let mut bad_threshold = stored_v1.clone();
    bad_threshold.threshold = 0;
    assert_eq!(
        call_activate(&mut f.backend, f.admin1.clone(), 2, bad_threshold),
        Err(ContractError::Approval)
    );
    let mut unsorted_approvers = stored_v1.clone();
    unsorted_approvers.approvers = Vec::from_array(&f.env, [f.admin2.clone(), f.admin1.clone()]);
    assert_eq!(
        call_activate(&mut f.backend, f.admin1.clone(), 2, unsorted_approvers),
        Err(ContractError::Approval)
    );

    // Version 2 monotonic activation succeeds
    call_activate(&mut f.backend, f.admin2.clone(), 2, stored_v1.clone()).unwrap();
    assert_eq!(exec_policy(&f.backend, 2).unwrap(), stored_v1);

    // Delegation grant validation & storage
    let g_id = BytesN::from_array(&f.env, &[0x77; 32]);
    let grant = Grant {
        id: g_id.clone(),
        agent: f.agent.clone(),
        route: ROUTE_CCTP_OUT,
        asset: f.asset.clone(),
        cap: 20_000_000,
        until: NOW_TS + 120,
    };
    let mut inbound_grant = grant.clone();
    inbound_grant.route = ROUTE_CCTP_IN;
    assert_eq!(
        call_delegate(&mut f.backend, f.admin1.clone(), inbound_grant),
        Err(ContractError::Route)
    );
    let mut admin_grant = grant.clone();
    admin_grant.agent = f.admin1.clone();
    assert_eq!(
        call_delegate(&mut f.backend, f.admin1.clone(), admin_grant),
        Err(ContractError::Auth)
    );
    call_delegate(&mut f.backend, f.admin1.clone(), grant.clone()).unwrap();
    assert_eq!(
        call_delegate(&mut f.backend, f.admin1.clone(), grant),
        Err(ContractError::Replay)
    );
    let last_ev = f.backend.events.last().unwrap();
    assert_eq!(
        last_ev,
        &(
            "orb1",
            "Delegated",
            EventRecord::Delegated {
                grant_id: [0x77; 32]
            }
        )
    );

    // Funding approval (ORBITRA/FUND/1): cannot replay, creates zero reservation/debit
    let fund_digest = BytesN::from_array(&f.env, &[0x88; 32]);
    assert_eq!(
        call_approve_funding(
            &mut f.backend,
            f.operator1.clone(),
            fund_digest.clone(),
            NOW_TS + 120
        ),
        Err(ContractError::Auth)
    );
    assert_eq!(
        call_approve_funding(
            &mut f.backend,
            f.admin1.clone(),
            fund_digest.clone(),
            NOW_TS
        ),
        Err(ContractError::Expired)
    );
    call_approve_funding(
        &mut f.backend,
        f.admin1.clone(),
        fund_digest.clone(),
        NOW_TS + 120,
    )
    .unwrap();
    assert_eq!(
        call_approve_funding(
            &mut f.backend,
            f.admin2.clone(),
            fund_digest.clone(),
            NOW_TS + 120
        ),
        Err(ContractError::Replay)
    );
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        (0, 0, 0)
    );
    assert_eq!(
        exec_outcome(&f.backend, fund_digest).unwrap(),
        OUTCOME_ABSENT
    );
}

#[test]
fn t_002_two_reservations_of_two_against_cap_three_yield_one_hold() {
    // 2.0000000 = 20_000_000; daily cap 3.0000000 = 30_000_000; exposure = 60_000_000
    let mut f = setup_fixture(1, 20_000_000, 30_000_000, 60_000_000);

    let deadline = NOW_TS + 120;
    let intent_1 = make_intent(&f, 1, 20_000_000, deadline);
    let intent_2 = make_intent(&f, 2, 20_000_000, deadline);
    let digest_1 = compute_intent_digest(&f.env, &intent_1).unwrap();
    let digest_2 = compute_intent_digest(&f.env, &intent_2).unwrap();

    call_approve(&mut f.backend, f.admin1.clone(), intent_1.clone(), deadline).unwrap();
    call_approve(&mut f.backend, f.admin1.clone(), intent_2.clone(), deadline).unwrap();

    // First reservation of 2 succeeds
    call_reserve(&mut f.backend, f.operator1.clone(), intent_1.clone()).unwrap();
    assert_eq!(
        exec_outcome(&f.backend, digest_1.clone()).unwrap(),
        OUTCOME_HELD
    );
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        (0, 20_000_000, 0)
    );

    // Second reservation of 2 against daily cap 3 rejected with Budget
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent_2.clone()),
        Err(ContractError::Budget)
    );
    assert_eq!(
        exec_outcome(&f.backend, digest_2.clone()).unwrap(),
        OUTCOME_ABSENT
    );
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        (0, 20_000_000, 0)
    );

    // Voiding first hold releases Held back to 0 without deleting Nonce tombstone
    call_void(&mut f.backend, f.admin1.clone(), digest_1.clone()).unwrap();
    assert_eq!(
        exec_outcome(&f.backend, digest_1.clone()).unwrap(),
        OUTCOME_VOID
    );
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        (0, 0, 0)
    );
    assert!(f
        .backend
        .persistent
        .contains_key(&SimKey::Nonce(intent_1.nonce.to_array())));

    // Replaying intent_1 after void is STILL rejected with Replay
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent_1.clone()),
        Err(ContractError::Replay)
    );
    assert_eq!(
        call_approve(&mut f.backend, f.admin1.clone(), intent_1, deadline),
        Err(ContractError::Replay)
    );

    // Now intent_2 can reserve against released daily capacity
    call_reserve(&mut f.backend, f.operator1.clone(), intent_2.clone()).unwrap();
    assert_eq!(
        exec_outcome(&f.backend, digest_2.clone()).unwrap(),
        OUTCOME_HELD
    );
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        (0, 20_000_000, 0)
    );

    // Expire cannot run at or before deadline
    assert_eq!(
        call_expire(&mut f.backend, digest_2.clone()),
        Err(ContractError::State)
    );

    // Advance clock past deadline -> permissionless expire releases hold
    f.backend.timestamp = deadline + 1;
    call_expire(&mut f.backend, digest_2.clone()).unwrap();
    assert_eq!(
        exec_outcome(&f.backend, digest_2.clone()).unwrap(),
        OUTCOME_VOID
    );
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        (0, 0, 0)
    );
    assert_eq!(f.backend.events.last().unwrap().1, "Released");

    // Replaying intent_2 after expire is STILL rejected with Replay (and mismatched until -> State)
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent_2.clone()),
        Err(ContractError::Replay)
    );
    assert_eq!(
        call_approve(&mut f.backend, f.admin1.clone(), intent_2, deadline),
        Err(ContractError::Replay)
    );
}

#[test]
fn t_003_alter_chain_action_signer_or_recipient_rejects_without_consuming_approval() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);

    let deadline = NOW_TS + 120;
    let valid_intent = make_intent(&f, 10, 10_000_000, deadline);
    let valid_digest = compute_intent_digest(&f.env, &valid_intent).unwrap();

    call_approve(
        &mut f.backend,
        f.admin1.clone(),
        valid_intent.clone(),
        deadline,
    )
    .unwrap();

    // 1. Alter chain_id
    let mut bad_chain = valid_intent.clone();
    bad_chain.chain_id = 1;
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), bad_chain),
        Err(ContractError::Route)
    );

    // 2. Alter action (1 -> 0)
    let mut bad_action = valid_intent.clone();
    bad_action.action = ACTION_TRANSFER;
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), bad_action),
        Err(ContractError::Route)
    );

    // 3. Alter proposer/signer (operator1 -> operator2, both valid operators)
    let mut bad_signer = valid_intent.clone();
    bad_signer.proposer = f.operator2.clone();
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), bad_signer),
        Err(ContractError::Approval)
    );

    // 4. Alter beneficiary/recipient (ben1 -> ben2, both allowlisted)
    let mut bad_recipient = valid_intent.clone();
    bad_recipient.beneficiary = BytesN::from_array(&f.env, &f.ben2);
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), bad_recipient),
        Err(ContractError::Approval)
    );

    // Zero debit and no hold created by any altered submission
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        (0, 0, 0)
    );
    assert_eq!(
        exec_outcome(&f.backend, valid_digest.clone()).unwrap(),
        OUTCOME_ABSENT
    );

    // Original approved intent STILL reserves cleanly (approval was NOT consumed)
    call_reserve(&mut f.backend, f.operator1.clone(), valid_intent).unwrap();
    assert_eq!(
        exec_outcome(&f.backend, valid_digest).unwrap(),
        OUTCOME_HELD
    );
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        (0, 10_000_000, 0)
    );
}

#[test]
fn gov_09_rail_swap_after_approval_voids_dispatch() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 10, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()).unwrap();
    let digest = compute_intent_digest(&f.env, &intent).unwrap();

    // Swap the rail contract after approval and hold: dispatch must fail closed before any external call.
    let new_rail = make_contract_addr(&f.env, 77);
    exec_set_rails(
        &mut f.backend,
        f.admin1.clone(),
        RailSlots {
            cctp: Some(new_rail),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), intent),
        Err(ContractError::Route)
    );
    assert_eq!(exec_outcome(&f.backend, digest).unwrap(), OUTCOME_HELD);
}

/// The approvals name a rail set. A swap between approval and reserve voids them.
#[test]
fn gov_09_rail_swap_between_approval_and_reserve_blocks_reserve() {
    let mut f = setup_fixture(2, 30_000_000, 40_000_000, 60_000_000);
    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 12, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    let rails = RailSlots {
        cctp: Some(make_contract_addr(&f.env, 77)),
        ..Default::default()
    };
    exec_set_rails(&mut f.backend, f.admin1.clone(), rails).unwrap();
    // A later approval cannot join one given for the old rails.
    assert_eq!(
        call_approve(&mut f.backend, f.admin2.clone(), intent, deadline),
        Err(ContractError::Route)
    );

    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let intent = make_intent(&f, 13, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    let rails = RailSlots {
        cctp: Some(make_contract_addr(&f.env, 77)),
        ..Default::default()
    };
    exec_set_rails(&mut f.backend, f.admin1.clone(), rails).unwrap();
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent),
        Err(ContractError::Route)
    );
}

#[test]
fn gov_09_rail_swap_needs_the_configured_quorum() {
    let (mut f, _) = gov02_setup();
    let (a1, a2) = (f.admin1.clone(), f.admin2.clone());
    let rails = RailSlots {
        cctp: Some(make_contract_addr(&f.env, 77)),
        ..Default::default()
    };
    assert_eq!(
        exec_set_rails(&mut f.backend, a1.clone(), rails.clone()),
        Err(ContractError::Auth)
    );
    let payload = rails.clone().to_xdr(&f.env);
    let d = quorum_digest(&f.backend, CFG_ACTION_SET_RAILS, &payload).unwrap();
    sign_all(&mut f, &d, &[&a1, &a2]);
    exec_set_rails(&mut f.backend, a1, rails).unwrap();
}

#[test]
fn gov_09_unchanged_rail_still_dispatches() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 11, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()).unwrap();
    exec_dispatch(&mut f.backend, f.operator1.clone(), intent).unwrap();
}

#[test]
fn gov_04_guardian_pauses_one_route_and_nothing_else() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let guardian = make_account(&f.env, 50);
    let stranger = make_account(&f.env, 51);
    let guardians = Vec::from_array(&f.env, [guardian.clone()]);

    // Only an admin names guardians, and guardians stay disjoint from every other role.
    assert_eq!(
        exec_set_guardians(&mut f.backend, guardian.clone(), guardians.clone()),
        Err(ContractError::Auth)
    );
    for clash in [f.admin1.clone(), f.operator1.clone()] {
        assert_eq!(
            exec_set_guardians(
                &mut f.backend,
                f.admin1.clone(),
                Vec::from_array(&f.env, [clash])
            ),
            Err(ContractError::Auth)
        );
    }
    exec_set_guardians(&mut f.backend, f.admin1.clone(), guardians).unwrap();

    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 60, 10_000_000, deadline);
    // Forbidden: payment, approval, redirection, self-grant, global unpause and route unpause.
    assert_eq!(
        exec_dispatch(&mut f.backend, guardian.clone(), intent.clone()),
        Err(ContractError::Auth)
    );
    assert_eq!(
        call_reserve(&mut f.backend, guardian.clone(), intent.clone()),
        Err(ContractError::Auth)
    );
    assert_eq!(
        call_approve(&mut f.backend, guardian.clone(), intent, deadline),
        Err(ContractError::Auth)
    );
    assert_eq!(
        exec_set_rails(
            &mut f.backend,
            guardian.clone(),
            RailSlots {
                cctp: Some(make_contract_addr(&f.env, 77)),
                ..Default::default()
            }
        ),
        Err(ContractError::Auth)
    );
    let self_grant = Grant {
        id: BytesN::from_array(&f.env, &[0x71; 32]),
        agent: guardian.clone(),
        route: ROUTE_CCTP_OUT,
        asset: f.asset.clone(),
        cap: 1_000_000,
        until: deadline,
    };
    assert_eq!(
        call_delegate(&mut f.backend, guardian.clone(), self_grant.clone()),
        Err(ContractError::Auth)
    );
    // Even an admin cannot turn a guardian into a delegated agent.
    assert_eq!(
        call_delegate(&mut f.backend, f.admin1.clone(), self_grant),
        Err(ContractError::Auth)
    );
    assert_eq!(
        exec_set_pause(&mut f.backend, guardian.clone(), true),
        Err(ContractError::Auth)
    );
    assert_eq!(
        exec_pause_route(&mut f.backend, stranger, ROUTE_CCTP_OUT),
        Err(ContractError::Auth)
    );

    // Allowed: pause one known route, once. Unknown routes are rejected.
    assert_eq!(
        exec_pause_route(&mut f.backend, guardian.clone(), 9),
        Err(ContractError::Route)
    );
    exec_pause_route(&mut f.backend, guardian.clone(), ROUTE_CCTP_OUT).unwrap();
    assert_eq!(
        exec_pause_route(&mut f.backend, guardian.clone(), ROUTE_CCTP_OUT),
        Err(ContractError::State)
    );
    assert_eq!(
        exec_unpause_route(&mut f.backend, guardian, ROUTE_CCTP_OUT),
        Err(ContractError::Auth)
    );
    exec_unpause_route(&mut f.backend, f.admin1.clone(), ROUTE_CCTP_OUT).unwrap();
    assert_eq!(
        exec_unpause_route(&mut f.backend, f.admin1.clone(), ROUTE_CCTP_OUT),
        Err(ContractError::State)
    );
}

#[test]
fn gov_05_route_pause_blocks_new_risk_on_that_route_only() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let guardian = make_account(&f.env, 50);
    exec_set_guardians(
        &mut f.backend,
        f.admin1.clone(),
        Vec::from_array(&f.env, [guardian.clone()]),
    )
    .unwrap();
    exec_set_rails(
        &mut f.backend,
        f.admin1.clone(),
        RailSlots {
            cctp: Some(make_contract_addr(&f.env, 40)),
            oft: Some(make_contract_addr(&f.env, 41)),
            its: None,
        },
    )
    .unwrap();

    let deadline = NOW_TS + 120;
    let g_id = BytesN::from_array(&f.env, &[0x55; 32]);
    call_delegate(
        &mut f.backend,
        f.admin1.clone(),
        Grant {
            id: g_id.clone(),
            agent: f.agent.clone(),
            route: ROUTE_OFT_OUT,
            asset: f.asset.clone(),
            cap: 15_000_000,
            until: deadline,
        },
    )
    .unwrap();

    let cctp = make_intent(&f, 61, 10_000_000, deadline);
    let mut oft = make_intent(&f, 62, 10_000_000, deadline);
    oft.proposer = f.agent.clone();
    oft.grant_id = g_id;
    oft.route = ROUTE_OFT_OUT;
    oft.action = ACTION_TRANSFER;
    oft.handler = BytesN::from_array(&f.env, &[0u8; 20]);
    oft.fee_cap = 0;
    oft.minimum = 1_000_000;
    for i in [&cctp, &oft] {
        call_approve(&mut f.backend, f.admin1.clone(), i.clone(), deadline).unwrap();
        call_reserve(&mut f.backend, f.operator1.clone(), i.clone()).unwrap();
    }

    exec_pause_route(&mut f.backend, guardian, ROUTE_CCTP_OUT).unwrap();

    // CCTP: dispatch, new reserve and new approval are blocked; the other route keeps working.
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), cctp.clone()),
        Err(ContractError::Paused)
    );
    let fresh = make_intent(&f, 63, 10_000_000, deadline);
    assert_eq!(
        call_approve(&mut f.backend, f.admin1.clone(), fresh.clone(), deadline),
        Err(ContractError::Paused)
    );
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), fresh),
        Err(ContractError::Paused)
    );
    exec_dispatch(&mut f.backend, f.operator1.clone(), oft).unwrap();

    // Recovery stays open: an admin can void the paused route's hold and release its budget.
    let digest = compute_intent_digest(&f.env, &cctp).unwrap();
    call_void(&mut f.backend, f.admin1.clone(), digest.clone()).unwrap();
    assert_eq!(exec_outcome(&f.backend, digest).unwrap(), OUTCOME_VOID);
}

#[test]
fn e01_b2_threshold_two_and_delegated_agent_proposal() {
    let mut f = setup_fixture(2, 30_000_000, 40_000_000, 60_000_000);

    let deadline = NOW_TS + 120;
    let g_id = BytesN::from_array(&f.env, &[0x55; 32]);
    let grant = Grant {
        id: g_id.clone(),
        agent: f.agent.clone(),
        route: ROUTE_OFT_OUT,
        asset: f.asset.clone(),
        cap: 15_000_000,
        until: deadline,
    };
    call_delegate(&mut f.backend, f.admin1.clone(), grant).unwrap();

    let mut intent = make_intent(&f, 20, 10_000_000, deadline);
    intent.proposer = f.agent.clone();
    intent.grant_id = g_id;
    intent.route = ROUTE_OFT_OUT;
    intent.action = ACTION_TRANSFER;
    intent.handler = BytesN::from_array(&f.env, &[0u8; 20]);
    intent.fee_cap = 0;
    intent.minimum = 1_000_000;

    // 1 of 2 approvals is insufficient
    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()),
        Err(ContractError::Approval)
    );
    // Duplicate approval by admin1 rejected
    assert_eq!(
        call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline),
        Err(ContractError::Replay)
    );
    // 2nd distinct admin approves -> threshold met -> reserve succeeds
    call_approve(&mut f.backend, f.admin2.clone(), intent.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), intent).unwrap();
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        (0, 10_000_000, 0)
    );

    // Self-approval (admin == proposer) rejected
    let mut self_intent = make_intent(&f, 21, 10_000_000, deadline);
    self_intent.proposer = f.admin1.clone();
    assert_eq!(
        call_approve(&mut f.backend, f.admin1.clone(), self_intent, deadline),
        Err(ContractError::Auth)
    );

    // Midnight boundary rejected in reserve
    let midnight_intent = make_intent(&f, 22, 10_000_000, (DAY_INDEX + 1) * 86_400 + 1);
    call_approve(
        &mut f.backend,
        f.admin1.clone(),
        midnight_intent.clone(),
        (DAY_INDEX + 1) * 86_400 + 1,
    )
    .unwrap();
    call_approve(
        &mut f.backend,
        f.admin2.clone(),
        midnight_intent.clone(),
        (DAY_INDEX + 1) * 86_400 + 1,
    )
    .unwrap();
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), midnight_intent),
        Err(ContractError::Expired)
    );
}

#[test]
fn t_033_storage_durability_archived_nonce_replay_and_resource_bounds() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);

    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 33, 10_000_000, deadline);
    let digest = compute_intent_digest(&f.env, &intent).unwrap();

    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()).unwrap();

    // Every metered resource stays well below 80% of Soroban mainnet limits
    assert!(f.backend.last_meter.instructions <= MAINNET_INSTRUCTIONS_80);
    assert!(f.backend.last_meter.mem_bytes <= MAINNET_MEM_BYTES_80);
    assert!(f.backend.last_meter.disk_read_entries <= MAINNET_DISK_READ_ENTRIES_80);
    assert!(f.backend.last_meter.write_entries <= MAINNET_WRITE_ENTRIES_80);
    assert!(f.backend.last_meter.disk_read_bytes <= MAINNET_DISK_READ_BYTES_80);
    assert!(f.backend.last_meter.write_bytes <= MAINNET_WRITE_BYTES_80);
    assert!(f.backend.last_meter.events_bytes <= MAINNET_EVENTS_BYTES_80);

    // Persistent TTL extended to 90 days (1_555_200 ledgers)
    assert_eq!(
        f.backend
            .get_persistent_ttl(&DataKey::Nonce(intent.nonce.clone())),
        Some(TTL_EXTEND_TO_LEDGERS)
    );
    assert_eq!(
        f.backend
            .get_persistent_ttl(&DataKey::Outcome(digest.clone())),
        Some(TTL_EXTEND_TO_LEDGERS)
    );
    assert_eq!(
        f.backend
            .instance_live_until
            .saturating_sub(f.backend.ledger_seq),
        TTL_EXTEND_TO_LEDGERS
    );

    // Advance 85 days (within 90d TTL, inside 30d threshold): void keeps Nonce tombstone & bumps to 90d
    f.backend.advance_ledgers(85 * LEDGERS_PER_DAY);
    assert_eq!(
        f.backend
            .get_persistent_ttl(&DataKey::Nonce(intent.nonce.clone())),
        Some(5 * LEDGERS_PER_DAY)
    );
    call_void(&mut f.backend, f.admin1.clone(), digest.clone()).unwrap();
    assert_eq!(
        f.backend
            .get_persistent_ttl(&DataKey::Nonce(intent.nonce.clone())),
        Some(TTL_EXTEND_TO_LEDGERS)
    );

    // Advance another 95 days -> Nonce + Outcome become archived on persistent storage
    f.backend.advance_ledgers(95 * LEDGERS_PER_DAY);
    f.backend.timestamp += (180 * 86_400) as u64;
    let nonce_key = DataKey::Nonce(intent.nonce.clone());
    assert!(f.backend.is_archived(&nonce_key));

    // Accessing an archived nonce WITHOUT restoring fails closed (never treated as unused!)
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()),
        Err(ContractError::State)
    );

    // Restore archived Nonce + Policy(1) + PolicyHash(1) + Revoked(1) + Outcome -> Replay MUST reject!
    assert!(f.backend.restore_persistent_key(&nonce_key));
    assert!(f.backend.restore_persistent_key(&DataKey::Policy(1)));
    assert!(f.backend.restore_persistent_key(&DataKey::PolicyHash(1)));
    assert!(f.backend.restore_persistent_key(&DataKey::Revoked(1)));
    assert!(f.backend.restore_persistent_key(&DataKey::Outcome(digest)));

    assert_eq!(
        call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline),
        Err(ContractError::Replay)
    );
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent),
        Err(ContractError::Replay)
    );

    // Fail-closed simulation when invocation exceeds 80% resource ceiling
    f.backend.injected_overhead = Some(ResourceMeter {
        instructions: MAINNET_INSTRUCTIONS_80 + 1,
        ..ResourceMeter::default()
    });
    let blocked_intent = make_intent(&f, 99, 10_000_000, NOW_TS + 120 + (180 * 86_400));
    assert_eq!(
        call_approve(
            &mut f.backend,
            f.admin1.clone(),
            blocked_intent.clone(),
            blocked_intent.deadline
        ),
        Err(ContractError::Resource)
    );
    f.backend.injected_overhead = None;
}

#[test]
fn e01_b_host_crypto_sha256_matches_e01_a_preimage_bytes() {
    let env = Env::default();
    let treasury = Address::from_str(&env, E01A_TREASURY);
    let admin = Address::from_str(&env, E01A_ADMIN);
    let operator = Address::from_str(&env, E01A_OPERATOR);

    let net_hash = env
        .crypto()
        .sha256(&Bytes::from_slice(&env, STELLAR_TESTNET_PASSPHRASE))
        .to_bytes();

    let intent = BoundIntent {
        epoch: BytesN::from_array(&env, &[0x11; 32]),
        org: BytesN::from_array(
            &env,
            &[0, 0, 0, 0, 0, 0, 0x40, 0, 0x80, 0, 0, 0, 0, 0, 0, 1],
        ),
        treasury: treasury.clone(),
        network_hash: net_hash.clone(),
        version: 1,
        policy_hash: BytesN::from_array(&env, &[0x22; 32]),
        proposer: operator.clone(),
        grant_id: BytesN::from_array(&env, &[0u8; 32]),
        route: ROUTE_CCTP_OUT,
        chain_id: SEPOLIA_CHAIN_ID,
        source_asset: Bytes::from_slice(&env, ASSET_USDC),
        destination_asset: Bytes::from_slice(&env, DEST_ASSET_USDC),
        gross: 10_000_000,
        beneficiary: BytesN::from_array(&env, &[0x12; 20]),
        action: ACTION_REFERENCE_DEPOSIT,
        handler: BytesN::from_array(&env, &[0x34; 20]),
        minimum: 994_000,
        fee_cap: 60_000,
        native_cap: 5_000_000,
        quote_hash: BytesN::from_array(&env, &[0x33; 32]),
        nonce: BytesN::from_array(&env, &[0x44; 32]),
        deadline: 1_797_595_320,
    };

    let host_digest = compute_intent_digest(&env, &intent).unwrap();

    // Independent manual ORBITRA/INTENT/1\0 byte preimage passed directly to Soroban Host SHA-256
    let mut preimage = Bytes::new(&env);
    preimage.extend_from_slice(b"ORBITRA/INTENT/1\0");
    preimage.extend_from_array(&[0x11; 32]);
    preimage.extend_from_array(&[0, 0, 0, 0, 0, 0, 0x40, 0, 0x80, 0, 0, 0, 0, 0, 0, 1]);
    preimage.extend_from_array(&(E01A_TREASURY.len() as u32).to_be_bytes());
    preimage.extend_from_slice(E01A_TREASURY.as_bytes());
    preimage.extend_from_array(&net_hash.to_array());
    preimage.extend_from_array(&1u32.to_be_bytes());
    preimage.extend_from_array(&[0x22; 32]);
    preimage.extend_from_array(&(E01A_OPERATOR.len() as u32).to_be_bytes());
    preimage.extend_from_slice(E01A_OPERATOR.as_bytes());
    preimage.extend_from_array(&[0u8; 32]);
    preimage.extend_from_array(&1u32.to_be_bytes());
    preimage.extend_from_array(&SEPOLIA_CHAIN_ID.to_be_bytes());
    preimage.extend_from_array(&(ASSET_USDC.len() as u32).to_be_bytes());
    preimage.extend_from_slice(ASSET_USDC);
    preimage.extend_from_array(&(DEST_ASSET_USDC.len() as u32).to_be_bytes());
    preimage.extend_from_slice(DEST_ASSET_USDC);
    preimage.extend_from_array(&10_000_000i128.to_be_bytes());
    preimage.extend_from_array(&[0x12; 20]);
    preimage.extend_from_array(&1u32.to_be_bytes());
    preimage.extend_from_array(&[0x34; 20]);
    preimage.extend_from_array(&994_000i128.to_be_bytes());
    preimage.extend_from_array(&60_000i128.to_be_bytes());
    preimage.extend_from_array(&5_000_000i128.to_be_bytes());
    preimage.extend_from_array(&[0x33; 32]);
    preimage.extend_from_array(&[0x44; 32]);
    preimage.extend_from_array(&1_797_595_320u64.to_be_bytes());

    let expected = env.crypto().sha256(&preimage).to_bytes();
    assert_eq!(host_digest, expected);

    // Policy digest domain separation via Soroban Host SHA-256
    let rules = Rules {
        start: NOW_TS - 60,
        end: NOW_TS + 86_400,
        asset: Bytes::from_slice(&env, ASSET_USDC),
        routes: Vec::from_array(&env, [ROUTE_CCTP_OUT]),
        beneficiaries: Vec::from_array(&env, [Bytes::from_array(&env, &[0x12; 20])]),
        actions: Vec::from_array(&env, [ACTION_REFERENCE_DEPOSIT]),
        per_intent: 30_000_000,
        daily: 40_000_000,
        exposure: 60_000_000,
        fee_cap: 1_000_000,
        native_cap: 5_000_000,
        minimum: 990_000,
        threshold: 1,
        approvers: Vec::from_array(&env, [admin]),
    };
    let p_digest_v1 = compute_policy_digest(
        &env,
        &BytesN::from_array(&env, &[0x11; 32]),
        &treasury,
        1,
        &rules,
    );
    let p_digest_v2 = compute_policy_digest(
        &env,
        &BytesN::from_array(&env, &[0x11; 32]),
        &treasury,
        2,
        &rules,
    );
    assert_ne!(p_digest_v1, p_digest_v2);
    assert_ne!(p_digest_v1, host_digest);
}

#[test]
fn a11_set_rails_rejects_guardian_as_rail() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let guardian = make_account(&f.env, 50);
    let rail = make_account(&f.env, 52);
    exec_set_guardians(
        &mut f.backend,
        f.admin1.clone(),
        Vec::from_array(&f.env, [guardian.clone()]),
    )
    .unwrap();
    assert_eq!(
        exec_set_rails(
            &mut f.backend,
            f.admin1.clone(),
            RailSlots {
                cctp: Some(guardian),
                ..Default::default()
            }
        ),
        Err(ContractError::Auth)
    );
    exec_set_rails(
        &mut f.backend,
        f.admin1.clone(),
        RailSlots {
            cctp: Some(rail),
            ..Default::default()
        },
    )
    .unwrap();
}

impl SimBackend {
    /// Restores every archived entry (what a restore footprint would list before spending).
    fn restore_all_archived(&mut self) -> usize {
        let keys: StdVec<SimKey> = self.archived.keys().cloned().collect();
        let n = keys.len();
        for sk in keys {
            if let Some(mut e) = self.archived.remove(&sk) {
                e.live_until = self.ledger_seq + TTL_EXTEND_TO_LEDGERS;
                self.persistent.insert(sk, e);
            }
        }
        n
    }
}

/// REL-10: an outstanding hold and a delegation grant archive; spend fails closed until
/// restored, then dispatches exactly once; no duplicate grant, no lost hold, no second reserve.
#[test]
fn rel_10_archived_hold_restores_before_spending_without_duplicate_or_loss() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let deadline = NOW_TS + 120;
    let grant = Grant {
        id: BytesN::from_array(&f.env, &[0x78; 32]),
        agent: f.agent.clone(),
        route: ROUTE_CCTP_OUT,
        asset: f.asset.clone(),
        cap: 20_000_000,
        until: NOW_TS + 120,
    };
    call_delegate(&mut f.backend, f.admin1.clone(), grant.clone()).unwrap();
    let intent = make_intent(&f, 71, 10_000_000, deadline);
    let digest = compute_intent_digest(&f.env, &intent).unwrap();
    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()).unwrap();
    let budget_before = exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap();
    assert_eq!(
        exec_outcome(&f.backend, digest.clone()).unwrap(),
        OUTCOME_HELD
    );

    // Ledger time passes beyond the 90-day bound with no touch: everything archives.
    f.backend.advance_ledgers(100 * LEDGERS_PER_DAY);
    assert!(f.backend.is_archived(&DataKey::Outcome(digest.clone())));
    assert!(f.backend.is_archived(&DataKey::Grant(grant.id.clone())));

    // Fail closed while archived: no spend, no re-reserve, no duplicate grant, no outcome read.
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), intent.clone()),
        Err(ContractError::State)
    );
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()),
        Err(ContractError::State)
    );
    assert_eq!(
        call_delegate(&mut f.backend, f.admin1.clone(), grant.clone()),
        Err(ContractError::State)
    );
    assert!(exec_outcome(&f.backend, digest.clone()).is_err());

    // Restore, then replays are rejected and the hold survives intact.
    assert!(f.backend.restore_all_archived() > 0);
    assert_eq!(
        exec_outcome(&f.backend, digest.clone()).unwrap(),
        OUTCOME_HELD
    );
    assert_eq!(
        exec_budget(&f.backend, f.asset.clone(), DAY_INDEX).unwrap(),
        budget_before
    );
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()),
        Err(ContractError::Replay)
    );
    assert_eq!(
        call_delegate(&mut f.backend, f.admin1.clone(), grant),
        Err(ContractError::Replay)
    );

    // Spend exactly once.
    exec_dispatch(&mut f.backend, f.operator1.clone(), intent.clone()).unwrap();
    assert_eq!(
        exec_outcome(&f.backend, digest.clone()).unwrap(),
        crate::storage::OUTCOME_DISPATCHED
    );
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), intent),
        Err(ContractError::State)
    );
}

// ---- ORBITRA/INTENT/2 binding (E01v2) ----

fn v2_tail(f: &Fixture) -> IntentV2Tail {
    let payee = BytesN::from_array(&f.env, &[0x51; 32]);
    let mut ben = [0u8; 21];
    ben[0] = 1;
    ben[1..].copy_from_slice(&f.ben1);
    IntentV2Tail {
        policy_authority_epoch: 1,
        route_config_revision: 0,
        source_scale: 6,
        dest_scale: 6,
        vault_identity: BytesN::from_array(&f.env, &[0x52; 32]),
        adapter_code_hash: BytesN::from_array(&f.env, &[0x53; 32]),
        rule_snapshot: BytesN::from_array(&f.env, &[0x54; 32]),
        obligation_commitment: BytesN::from_array(&f.env, &[0x55; 32]),
        payee_version_digest: payee.clone(),
        quote_valid_until: NOW_TS + 100,
        max_quote_age: 300,
        provider_fee_ceiling: 30_000,
        requested_sponsor_fee: 0,
        sponsor_ceiling: 0,
        sponsor_bps: 0,
        total_fee_bps: 100,
        fee_payer_commitment: BytesN::from_array(&f.env, &[0x56; 32]),
        legs: Vec::from_array(
            &f.env,
            [LegV2 {
                position: 0,
                payee_version_digest: payee,
                network: Bytes::from_slice(&f.env, b"eip155:11155111"),
                beneficiary: Bytes::from_slice(&f.env, &ben),
                allocation_kind: 1,
                value: 9_000_000,
                minimum: 1,
                action: ACTION_REFERENCE_DEPOSIT,
                adapter_version_hash: BytesN::from_array(&f.env, &[0x57; 32]),
            }],
        ),
    }
}

fn v2_approved_held(f: &mut Fixture, nonce: u8) -> (BoundIntent, IntentV2Tail) {
    let deadline = NOW_TS + 120;
    let intent = make_intent(f, nonce, 10_000_000, deadline);
    let tail = v2_tail(f);
    exec_approve_v2(
        &mut f.backend,
        f.admin1.clone(),
        intent.clone(),
        tail.clone(),
        deadline,
    )
    .unwrap();
    exec_reserve_v2(
        &mut f.backend,
        f.operator1.clone(),
        intent.clone(),
        tail.clone(),
    )
    .unwrap();
    (intent, tail)
}

#[test]
fn v2_happy_path_binds_v2_digest_and_v1_stays_independent() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let (intent, tail) = v2_approved_held(&mut f, 60);
    let d2 = compute_intent_digest_v2(&f.env, &intent, &tail).unwrap();
    let d1 = compute_intent_digest(&f.env, &intent).unwrap();
    assert_ne!(d1, d2);
    assert_eq!(exec_outcome(&f.backend, d2.clone()).unwrap(), OUTCOME_HELD);
    assert_eq!(
        exec_outcome(&f.backend, d1.clone()).unwrap(),
        OUTCOME_ABSENT
    );
    // A v2 hold cannot be released through the v1 reader.
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), intent.clone()),
        Err(ContractError::State)
    );
    exec_dispatch_v2(&mut f.backend, f.operator1.clone(), intent, tail).unwrap();
    assert_eq!(exec_outcome(&f.backend, d2).unwrap(), 2);
}

#[test]
fn v2_v1_approval_does_not_authorize_v2() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 61, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    let tail = v2_tail(&f);
    assert_eq!(
        exec_reserve_v2(&mut f.backend, f.operator1.clone(), intent, tail),
        Err(ContractError::Approval)
    );
}

#[test]
fn v2_altered_fee_payee_leg_quote_or_route_invalidates_approval() {
    type Mut = fn(&mut BoundIntent, &mut IntentV2Tail);
    let muts: [(&str, Mut); 7] = [
        ("fee", |_, t| t.provider_fee_ceiling = 31_000),
        ("payee", |_, t| {
            let d = BytesN::from_array(t.payee_version_digest.env(), &[0x99; 32]);
            t.payee_version_digest = d.clone();
            let mut l = t.legs.get(0).unwrap();
            l.payee_version_digest = d;
            t.legs.set(0, l);
        }),
        ("leg-beneficiary", |_, t| {
            let mut l = t.legs.get(0).unwrap();
            let mut b = [0u8; 21];
            b[0] = 1;
            b[1..].fill(0x77);
            l.beneficiary = Bytes::from_slice(t.legs.env(), &b);
            t.legs.set(0, l);
        }),
        ("leg-value", |_, t| {
            let mut l = t.legs.get(0).unwrap();
            l.value = 8_000_000;
            t.legs.set(0, l);
        }),
        ("quote-expiry", |_, t| t.quote_valid_until += 1),
        ("quote-hash", |i, _| {
            i.quote_hash = BytesN::from_array(i.quote_hash.env(), &[0x44; 32])
        }),
        ("route", |_, t| t.route_config_revision = 1),
    ];
    for (name, m) in muts {
        let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
        let deadline = NOW_TS + 120;
        let intent = make_intent(&f, 62, 10_000_000, deadline);
        let tail = v2_tail(&f);
        exec_approve_v2(
            &mut f.backend,
            f.admin1.clone(),
            intent.clone(),
            tail.clone(),
            deadline,
        )
        .unwrap();
        let (mut i2, mut t2) = (intent.clone(), tail.clone());
        m(&mut i2, &mut t2);
        let r = exec_reserve_v2(&mut f.backend, f.operator1.clone(), i2.clone(), t2.clone());
        assert!(r.is_err(), "{name}: reserve accepted altered intent");
        // Held under the original digest, then altered dispatch must also fail.
        exec_reserve_v2(&mut f.backend, f.operator1.clone(), intent, tail).unwrap();
        let r = exec_dispatch_v2(&mut f.backend, f.operator1.clone(), i2, t2);
        assert!(r.is_err(), "{name}: dispatch accepted altered intent");
    }
}

#[test]
fn v2_rejects_invalid_tail_and_stale_quote() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 63, 10_000_000, deadline);
    let mut t = v2_tail(&f);
    t.quote_valid_until = NOW_TS - 1;
    assert_eq!(
        exec_approve_v2(
            &mut f.backend,
            f.admin1.clone(),
            intent.clone(),
            t,
            deadline
        ),
        Err(ContractError::Quote)
    );
    let mut t = v2_tail(&f);
    t.legs = Vec::new(&f.env);
    assert_eq!(
        exec_approve_v2(
            &mut f.backend,
            f.admin1.clone(),
            intent.clone(),
            t,
            deadline
        ),
        Err(ContractError::Leg)
    );
    let mut t = v2_tail(&f);
    t.provider_fee_ceiling = 70_000; // above intent.fee_cap 60_000
    assert_eq!(
        exec_approve_v2(&mut f.backend, f.admin1.clone(), intent, t, deadline),
        Err(ContractError::Fee)
    );
}

fn golden_hex(s: &str) -> std::vec::Vec<u8> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// Contract digest equals the domain digest pinned by spec/fixtures/intent-v2/golden.json
/// (the domain crate's own test asserts `digest_v2` against the same vectors).
#[test]
fn v2_contract_digest_matches_domain_golden_vectors() {
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("../../spec/fixtures/intent-v2/golden.json")).unwrap();
    let env = Env::default();
    let mut checked = 0;
    for c in doc["cases"].as_array().unwrap() {
        let i = &c["intent"];
        let sv = |k: &str| i[k].as_str().unwrap();
        let n = |k: &str| sv(k).parse::<i128>().unwrap();
        let b32 = |s: &str| BytesN::<32>::from_array(&env, &golden_hex(s).try_into().unwrap());
        let by = |s: &str| Bytes::from_slice(&env, s.as_bytes());
        let intent = BoundIntent {
            epoch: b32(sv("epoch")),
            org: BytesN::from_array(
                &env,
                &golden_hex(&sv("org").replace('-', "")).try_into().unwrap(),
            ),
            treasury: Address::from_str(&env, sv("treasury")),
            network_hash: b32(sv("networkHash")),
            version: i["version"].as_u64().unwrap() as u32,
            policy_hash: b32(sv("policyHash")),
            proposer: Address::from_str(&env, sv("proposer")),
            grant_id: b32(sv("grantId")),
            route: i["route"].as_u64().unwrap() as u32,
            chain_id: i["chainId"].as_u64().unwrap(),
            source_asset: by(sv("sourceAsset")),
            destination_asset: by(sv("destinationAsset")),
            gross: n("gross"),
            beneficiary: BytesN::from_array(
                &env,
                &golden_hex(sv("beneficiary")).try_into().unwrap(),
            ),
            action: i["action"].as_u64().unwrap() as u32,
            handler: BytesN::from_array(&env, &golden_hex(sv("handler")).try_into().unwrap()),
            minimum: n("minimum"),
            fee_cap: n("feeCap"),
            native_cap: n("nativeCap"),
            quote_hash: b32(sv("quoteHash")),
            nonce: b32(sv("nonce")),
            deadline: i["deadline"].as_u64().unwrap(),
        };
        let mut legs = Vec::new(&env);
        for l in i["legs"].as_array().unwrap() {
            let ls = |k: &str| l[k].as_str().unwrap();
            legs.push_back(LegV2 {
                position: l["position"].as_u64().unwrap() as u32,
                payee_version_digest: b32(ls("payeeVersionDigest")),
                network: by(ls("network")),
                beneficiary: Bytes::from_slice(&env, &golden_hex(ls("beneficiary"))),
                allocation_kind: if ls("allocationKind") == "bps" { 2 } else { 1 },
                value: ls("value").parse().unwrap(),
                minimum: ls("minimum").parse().unwrap(),
                action: l["action"].as_u64().unwrap() as u32,
                adapter_version_hash: b32(ls("adapterVersionHash")),
            });
        }
        let tail = IntentV2Tail {
            policy_authority_epoch: i["policyAuthorityEpoch"].as_u64().unwrap(),
            route_config_revision: i["routeConfigRevision"].as_u64().unwrap(),
            source_scale: i["sourceScale"].as_u64().unwrap() as u32,
            dest_scale: i["destScale"].as_u64().unwrap() as u32,
            vault_identity: b32(sv("vaultIdentity")),
            adapter_code_hash: b32(sv("adapterCodeHash")),
            rule_snapshot: b32(sv("ruleSnapshot")),
            obligation_commitment: b32(sv("obligationCommitment")),
            payee_version_digest: b32(sv("payeeVersionDigest")),
            quote_valid_until: i["quoteValidUntil"].as_u64().unwrap(),
            max_quote_age: i["maxQuoteAge"].as_u64().unwrap(),
            provider_fee_ceiling: n("providerFeeCeiling"),
            requested_sponsor_fee: n("requestedSponsorFee"),
            sponsor_ceiling: n("sponsorCeiling"),
            sponsor_bps: i["sponsorBps"].as_u64().unwrap() as u32,
            total_fee_bps: i["totalFeeBps"].as_u64().unwrap() as u32,
            fee_payer_commitment: b32(sv("feePayerCommitment")),
            legs,
        };
        let want: [u8; 32] = golden_hex(c["digest"].as_str().unwrap())
            .try_into()
            .unwrap();
        let got = compute_intent_digest_v2(&env, &intent, &tail).unwrap();
        assert_eq!(got.to_array(), want, "case {}", c["id"]);
        if let Some(v1) = c.get("v1Digest").and_then(|v| v.as_str()) {
            let want1: [u8; 32] = golden_hex(v1).try_into().unwrap();
            assert_eq!(
                compute_intent_digest(&env, &intent).unwrap().to_array(),
                want1
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 8);
}

// GOV-01: critical admin quorum is distinct from payment approval.
#[test]
fn gov_01_two_of_three_admins_sign_one_config_digest() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let admin3 = make_account(&f.env, 12);
    let payment_only = make_account(&f.env, 61); // payment approver, never an admin
    let admins = Vec::from_array(&f.env, [f.admin1.clone(), f.admin2.clone(), admin3.clone()]);
    f.backend.set_admins(&admins).unwrap();
    let until = NOW_TS + 3_600;

    // Bootstrap: legacy threshold 1 lets one admin raise it to 2 of 3.
    let payload = |f: &Fixture, t: u32| {
        f.env
            .crypto()
            .sha256(&soroban_sdk::Bytes::from_array(&f.env, &t.to_be_bytes()))
            .to_bytes()
    };
    let d0 = cfg_digest_for(&f.backend, CFG_ACTION_SET_THRESHOLD, &payload(&f, 2)).unwrap();
    exec_cfg_approve(&mut f.backend, f.admin1.clone(), d0.clone(), until).unwrap();
    exec_set_cfg_threshold(&mut f.backend, f.admin1.clone(), 2).unwrap();
    assert_eq!(f.backend.cfg_threshold().unwrap(), 2);
    // Out-of-range thresholds are refused.
    for bad in [0u32, 4] {
        assert_eq!(
            exec_set_cfg_threshold(&mut f.backend, f.admin1.clone(), bad),
            Err(ContractError::State)
        );
    }

    // Next change (back to 3) is signed against the bumped sequence; the old digest is dead.
    let d1 = cfg_digest_for(&f.backend, CFG_ACTION_SET_THRESHOLD, &payload(&f, 3)).unwrap();
    assert_ne!(d0, d1);

    // A payment-only approver cannot sign, even alongside one admin: one admin is below quorum.
    assert_eq!(
        exec_cfg_approve(&mut f.backend, payment_only, d1.clone(), until),
        Err(ContractError::Auth)
    );
    exec_cfg_approve(&mut f.backend, f.admin1.clone(), d1.clone(), until).unwrap();
    assert_eq!(
        cfg_quorum_check(&mut f.backend, &d1),
        Err(ContractError::Auth)
    );
    assert_eq!(
        exec_set_cfg_threshold(&mut f.backend, f.admin1.clone(), 3),
        Err(ContractError::Auth)
    );

    // The same human twice still counts once.
    exec_cfg_approve(&mut f.backend, f.admin1.clone(), d1.clone(), until).unwrap();
    assert_eq!(
        exec_set_cfg_threshold(&mut f.backend, f.admin1.clone(), 3),
        Err(ContractError::Auth)
    );

    // A second distinct admin reaches 2 of 3. Approving a different payload does not help.
    exec_cfg_approve(&mut f.backend, admin3.clone(), d1.clone(), until).unwrap();
    assert_eq!(
        exec_set_cfg_threshold(&mut f.backend, f.admin1.clone(), 2),
        Err(ContractError::Auth)
    );
    exec_set_cfg_threshold(&mut f.backend, f.admin1.clone(), 3).unwrap();
    assert_eq!(f.backend.cfg_threshold().unwrap(), 3);

    // Lower back to 2 with all three admins; replaying the old, still-unexpired "set 3" approvals
    // must fail because the sequence moved on.
    let d2 = cfg_digest_for(&f.backend, CFG_ACTION_SET_THRESHOLD, &payload(&f, 2)).unwrap();
    for a in [f.admin1.clone(), f.admin2.clone(), admin3.clone()] {
        exec_cfg_approve(&mut f.backend, a, d2.clone(), until).unwrap();
    }
    exec_set_cfg_threshold(&mut f.backend, f.admin1.clone(), 2).unwrap();
    assert_eq!(
        exec_set_cfg_threshold(&mut f.backend, f.admin1.clone(), 3),
        Err(ContractError::Auth)
    );
    assert_eq!(f.backend.cfg_threshold().unwrap(), 2);
}

#[test]
fn gov_01_expired_or_overlong_config_approval_is_refused() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let d = cfg_digest_for(
        &f.backend,
        CFG_ACTION_SET_THRESHOLD,
        &BytesN::from_array(&f.env, &[7; 32]),
    )
    .unwrap();
    assert_eq!(
        exec_cfg_approve(&mut f.backend, f.admin1.clone(), d.clone(), NOW_TS),
        Err(ContractError::Expired)
    );
    assert_eq!(
        exec_cfg_approve(&mut f.backend, f.admin1.clone(), d, NOW_TS + 8 * 86_400),
        Err(ContractError::Expired)
    );
}

// GOV-02: loosening waits 86400s, tightening does not, mixed counts as loosening, veto blocks.
fn gov02_setup() -> (Fixture, Rules) {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let cur = f.backend.peek_policy(1).unwrap().unwrap();
    // Two of two admins must sign activation.
    let payload = f
        .env
        .crypto()
        .sha256(&Bytes::from_array(&f.env, &2u32.to_be_bytes()))
        .to_bytes();
    let d = cfg_digest_for(&f.backend, CFG_ACTION_SET_THRESHOLD, &payload).unwrap();
    exec_cfg_approve(&mut f.backend, f.admin1.clone(), d, NOW_TS + 3_600).unwrap();
    exec_set_cfg_threshold(&mut f.backend, f.admin1.clone(), 2).unwrap();
    (f, cur)
}

fn gov02_sign(f: &mut Fixture, pending_digest: &BytesN<32>) {
    let d = cfg_digest_for(&f.backend, CFG_ACTION_ACTIVATE_POLICY, pending_digest).unwrap();
    let until = f.backend.timestamp + 3 * 86_400;
    exec_cfg_approve(&mut f.backend, f.admin1.clone(), d.clone(), until).unwrap();
    exec_cfg_approve(&mut f.backend, f.admin2.clone(), d, until).unwrap();
}

#[test]
fn gov_02_loosening_waits_86400_seconds_then_activates_after_quorum() {
    let (mut f, cur) = gov02_setup();
    let mut loose = cur.clone();
    loose.per_intent += 1;
    // Direct activation of a looser policy is refused: it must be queued.
    assert_eq!(
        exec_activate(&mut f.backend, f.admin1.clone(), 2, loose.clone()),
        Err(ContractError::State)
    );
    exec_queue_policy(&mut f.backend, f.admin1.clone(), 2, loose).unwrap();
    let p = f.backend.get_pending().unwrap().unwrap();
    assert!(p.loosening);
    assert_eq!(p.not_before, NOW_TS + 86_400);
    gov02_sign(&mut f, &p.digest);

    f.backend.timestamp = NOW_TS + 86_399;
    assert_eq!(
        exec_activate_pending(&mut f.backend, f.admin1.clone()),
        Err(ContractError::State)
    );
    f.backend.timestamp = NOW_TS + 86_400;
    exec_activate_pending(&mut f.backend, f.admin1.clone()).unwrap();
    assert_eq!(f.backend.get_current_version().unwrap(), 2);
    assert!(f.backend.get_pending().unwrap().is_none());
}

/// D-074: the delay applies at threshold 1 too; tightening stays immediate.
#[test]
fn gov_02_threshold_one_cannot_skip_the_loosening_delay() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    assert_eq!(f.backend.cfg_threshold().unwrap(), 1);
    let cur = f.backend.peek_policy(1).unwrap().unwrap();
    let mut loose = cur.clone();
    loose.daily += 1;
    assert_eq!(
        exec_activate(&mut f.backend, f.admin1.clone(), 2, loose),
        Err(ContractError::State)
    );
    assert_eq!(f.backend.get_current_version().unwrap(), 1);
    let mut tight = cur;
    tight.per_intent -= 1;
    exec_activate(&mut f.backend, f.admin1.clone(), 2, tight).unwrap();
}

/// D-074: the funding digest is opaque, so a route or asset pause blocks every funding approval.
#[test]
fn gov_05_06_any_route_or_asset_pause_blocks_funding_approval() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let d = BytesN::from_array(&f.env, &[0x88; 32]);
    let until = NOW_TS + 120;
    exec_pause_route(&mut f.backend, f.admin1.clone(), ROUTE_ITS_OUT).unwrap();
    assert_eq!(
        exec_approve_funding(&mut f.backend, f.admin1.clone(), d.clone(), until),
        Err(ContractError::Paused)
    );
    exec_unpause_route(&mut f.backend, f.admin1.clone(), ROUTE_ITS_OUT).unwrap();
    let asset = f.asset.clone();
    exec_pause_asset(&mut f.backend, f.admin1.clone(), asset.clone()).unwrap();
    assert_eq!(
        exec_approve_funding(&mut f.backend, f.admin1.clone(), d.clone(), until),
        Err(ContractError::Paused)
    );
    exec_unpause_asset(&mut f.backend, f.admin1.clone(), asset).unwrap();
    exec_approve_funding(&mut f.backend, f.admin1.clone(), d, until).unwrap();
}

#[test]
fn gov_02_activation_needs_quorum_even_after_delay() {
    let (mut f, cur) = gov02_setup();
    let mut loose = cur.clone();
    loose.daily += 1;
    exec_queue_policy(&mut f.backend, f.admin1.clone(), 2, loose).unwrap();
    let p = f.backend.get_pending().unwrap().unwrap();
    let d = cfg_digest_for(&f.backend, CFG_ACTION_ACTIVATE_POLICY, &p.digest).unwrap();
    exec_cfg_approve(&mut f.backend, f.admin1.clone(), d, NOW_TS + 3 * 86_400).unwrap();
    f.backend.timestamp = NOW_TS + 86_400;
    assert_eq!(
        exec_activate_pending(&mut f.backend, f.admin1.clone()),
        Err(ContractError::Auth)
    );
}

#[test]
fn gov_02_mixed_change_is_loosening_and_tightening_is_immediate() {
    let (mut f, cur) = gov02_setup();
    let mut mixed = cur.clone();
    mixed.per_intent -= 1; // tighter
    mixed.daily += 1; // looser
    assert!(rules_loosen(&cur, &mixed));
    let mut tight = cur.clone();
    tight.per_intent -= 1;
    tight.minimum += 1;
    assert!(!rules_loosen(&cur, &tight));
    exec_queue_policy(&mut f.backend, f.admin1.clone(), 2, mixed).unwrap();
    assert!(f.backend.get_pending().unwrap().unwrap().loosening);
    exec_cancel_pending(&mut f.backend, f.admin2.clone()).unwrap();

    exec_queue_policy(&mut f.backend, f.admin1.clone(), 2, tight).unwrap();
    let p = f.backend.get_pending().unwrap().unwrap();
    assert!(!p.loosening);
    assert_eq!(p.not_before, NOW_TS);
    gov02_sign(&mut f, &p.digest);
    exec_activate_pending(&mut f.backend, f.admin1.clone()).unwrap();
    assert_eq!(f.backend.get_current_version().unwrap(), 2);
}

#[test]
fn gov_02_veto_blocks_activation_until_cancelled() {
    let (mut f, cur) = gov02_setup();
    let mut loose = cur.clone();
    loose.fee_cap += 1;
    let outsider = make_account(&f.env, 62);
    exec_queue_policy(&mut f.backend, f.admin1.clone(), 2, loose.clone()).unwrap();
    assert_eq!(
        exec_veto_pending(&mut f.backend, outsider.clone()),
        Err(ContractError::Auth)
    );
    assert_eq!(
        exec_cancel_pending(&mut f.backend, outsider),
        Err(ContractError::Auth)
    );
    exec_veto_pending(&mut f.backend, f.admin2.clone()).unwrap();
    let p = f.backend.get_pending().unwrap().unwrap();
    gov02_sign(&mut f, &p.digest);
    f.backend.timestamp = NOW_TS + 86_400;
    assert_eq!(
        exec_activate_pending(&mut f.backend, f.admin1.clone()),
        Err(ContractError::State)
    );
    // A second queue is refused while one is pending; cancel clears it.
    assert_eq!(
        exec_queue_policy(&mut f.backend, f.admin1.clone(), 2, loose),
        Err(ContractError::State)
    );
    exec_cancel_pending(&mut f.backend, f.admin1.clone()).unwrap();
    assert!(f.backend.get_pending().unwrap().is_none());
}

// GOV-03: tighten promptly after quorum; over-ceiling hold becomes unusable; funded claim stays.
#[test]
fn gov_03_tightening_voids_over_ceiling_hold_and_keeps_funded_claim() {
    let (mut f, cur) = gov02_setup();
    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 70, 10_000_000, deadline);
    let digest = compute_intent_digest(&f.env, &intent).unwrap();
    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    call_approve(&mut f.backend, f.admin2.clone(), intent.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()).unwrap();
    // A funded claim made before the change (separate digest).
    let funded = BytesN::from_array(&f.env, &[0x77; 32]);
    let funded_until = NOW_TS + 600;
    exec_approve_funding(
        &mut f.backend,
        f.admin1.clone(),
        funded.clone(),
        funded_until,
    )
    .unwrap();
    // While the hold is still valid under the current policy nobody can release it.
    assert_eq!(
        exec_release_stale(&mut f.backend, digest.clone()),
        Err(ContractError::State)
    );

    let mut tight = cur.clone();
    tight.per_intent = 5_000_000; // below the 10_000_000 hold
    exec_queue_policy(&mut f.backend, f.admin1.clone(), 2, tight).unwrap();
    let p = f.backend.get_pending().unwrap().unwrap();
    assert!(!p.loosening);
    // One admin cannot tighten alone; the quorum can, with no delay.
    assert_eq!(
        exec_activate_pending(&mut f.backend, f.admin1.clone()),
        Err(ContractError::Auth)
    );
    gov02_sign(&mut f, &p.digest);
    exec_activate_pending(&mut f.backend, f.admin1.clone()).unwrap();

    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), intent.clone()),
        Err(ContractError::Version)
    );
    let (_, held_before, _) = (0, f.backend.peek_held(&f.asset).unwrap(), 0);
    assert_eq!(held_before, 10_000_000);
    exec_release_stale(&mut f.backend, digest.clone()).unwrap();
    assert_eq!(f.backend.peek_held(&f.asset).unwrap(), 0);
    assert_eq!(f.backend.peek_outcome(&digest).unwrap(), OUTCOME_VOID);
    // Releasing twice is refused (no double release).
    assert_eq!(
        exec_release_stale(&mut f.backend, digest),
        Err(ContractError::State)
    );

    // The funded claim is untouched: still recorded as used, same expiry, cannot be re-funded.
    assert!(f.backend.has_funding_used(&funded).unwrap());
    assert!(f.backend.has_funding_approval(&funded, &f.admin1).unwrap());
    assert_eq!(
        exec_approve_funding(&mut f.backend, f.admin1.clone(), funded, funded_until),
        Err(ContractError::Replay)
    );
}

// GOV-06: pause one canonical asset across every route; other issuers and tickers are untouched.
#[test]
fn gov_06_asset_pause_blocks_every_route_for_that_issuer_only() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let guardian = make_account(&f.env, 50);
    exec_set_guardians(
        &mut f.backend,
        f.admin1.clone(),
        Vec::from_array(&f.env, [guardian.clone()]),
    )
    .unwrap();
    let deadline = NOW_TS + 120;

    // A bare ticker is not an identity.
    let ticker = Bytes::from_slice(&f.env, b"USDC");
    assert_eq!(
        exec_pause_asset(&mut f.backend, f.admin1.clone(), ticker),
        Err(ContractError::Evidence)
    );
    // Strangers cannot pause.
    let stranger = make_account(&f.env, 52);
    assert_eq!(
        exec_pause_asset(&mut f.backend, stranger, f.asset.clone()),
        Err(ContractError::Auth)
    );

    // A different issuer's identical-ticker asset being paused does not affect ours.
    let other = Bytes::from_slice(&f.env, b"stellar:testnet/credit/USDC:GOTHERISSUER");
    exec_pause_asset(&mut f.backend, guardian.clone(), other.clone()).unwrap();
    let open = make_intent(&f, 80, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), open, deadline).unwrap();

    // Hold an intent, then pause our asset: dispatch is blocked as well as new approvals.
    let held = make_intent(&f, 81, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), held.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), held.clone()).unwrap();
    exec_pause_asset(&mut f.backend, guardian.clone(), f.asset.clone()).unwrap();
    assert_eq!(
        exec_pause_asset(&mut f.backend, f.admin1.clone(), f.asset.clone()),
        Err(ContractError::State)
    );
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), held.clone()),
        Err(ContractError::Paused)
    );
    for (i, route) in [ROUTE_CCTP_OUT, ROUTE_OFT_OUT, ROUTE_ITS_OUT]
        .into_iter()
        .enumerate()
    {
        let mut intent = make_intent(&f, 90 + i as u8, 10_000_000, deadline);
        intent.route = route;
        assert_eq!(
            call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline),
            Err(ContractError::Paused)
        );
        assert_eq!(
            call_reserve(&mut f.backend, f.operator1.clone(), intent),
            Err(ContractError::Paused)
        );
    }

    // Guardians never lift a pause; an admin does, and the other issuer's pause stays.
    assert_eq!(
        exec_unpause_asset(&mut f.backend, guardian, f.asset.clone()),
        Err(ContractError::Auth)
    );
    exec_unpause_asset(&mut f.backend, f.admin1.clone(), f.asset.clone()).unwrap();
    assert_eq!(
        exec_unpause_asset(&mut f.backend, f.admin1.clone(), f.asset.clone()),
        Err(ContractError::State)
    );
    assert!(f.backend.get_paused_assets().unwrap().contains(&other));
    exec_dispatch(&mut f.backend, f.operator1.clone(), held).unwrap();
}

// GOV-07: disabling an adapter (route) between funding and execute suppresses deposits and retries
// but leaves recovery of the held capacity and the funded claim reachable.
#[test]
fn gov_07_disabled_adapter_blocks_new_risk_but_recovery_stays_reachable() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let guardian = make_account(&f.env, 50);
    exec_set_guardians(
        &mut f.backend,
        f.admin1.clone(),
        Vec::from_array(&f.env, [guardian.clone()]),
    )
    .unwrap();
    let deadline = NOW_TS + 120;

    let funded = BytesN::from_array(&f.env, &[0x78; 32]);
    exec_approve_funding(
        &mut f.backend,
        f.admin1.clone(),
        funded.clone(),
        NOW_TS + 600,
    )
    .unwrap();
    let held = make_intent(&f, 100, 10_000_000, deadline);
    let digest = compute_intent_digest(&f.env, &held).unwrap();
    call_approve(&mut f.backend, f.admin1.clone(), held.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), held.clone()).unwrap();

    // Adapter disabled after funding, before execute.
    exec_pause_route(&mut f.backend, guardian.clone(), held.route).unwrap();
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), held.clone()),
        Err(ContractError::Paused)
    );
    let fresh = make_intent(&f, 101, 10_000_000, deadline);
    assert_eq!(
        call_approve(&mut f.backend, f.admin1.clone(), fresh.clone(), deadline),
        Err(ContractError::Paused)
    );
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), fresh),
        Err(ContractError::Paused)
    );
    // Recovery is not gated by the pause: the admin releases the hold, the funded claim stays.
    assert_eq!(f.backend.peek_held(&f.asset).unwrap(), 10_000_000);
    exec_void(&mut f.backend, f.admin1.clone(), digest.clone()).unwrap();
    assert_eq!(f.backend.peek_held(&f.asset).unwrap(), 0);
    assert_eq!(f.backend.peek_outcome(&digest).unwrap(), OUTCOME_VOID);
    assert!(f.backend.has_funding_used(&funded).unwrap());
    assert!(f.backend.has_funding_approval(&funded, &f.admin1).unwrap());
}

// GOV-08: rotate signers under quorum, keep at least a quorum, retire removed keys.
fn sorted_set(env: &Env, mut v: StdVec<Address>) -> Vec<Address> {
    v.sort_by_key(address_strkey_bytes);
    Vec::from_slice(env, &v)
}

fn rotation_digest(f: &Fixture, set: &Vec<Address>) -> BytesN<32> {
    let mut buf = Bytes::new(&f.env);
    for a in set.iter() {
        crate::storage::push_address(&mut buf, &a);
    }
    let payload = f.env.crypto().sha256(&buf).to_bytes();
    cfg_digest_for(&f.backend, CFG_ACTION_ROTATE_ADMINS, &payload).unwrap()
}

fn sign_all(f: &mut Fixture, digest: &BytesN<32>, who: &[&Address]) {
    for a in who {
        exec_cfg_approve(
            &mut f.backend,
            (*a).clone(),
            digest.clone(),
            NOW_TS + 3 * 86_400,
        )
        .unwrap();
    }
}

#[test]
fn gov_08_rotate_one_key_in_two_of_three_and_reject_single_key_set() {
    let (mut f, _cur) = gov02_setup();
    let a1 = f.admin1.clone();
    let a2 = f.admin2.clone();
    let a3 = make_account(&f.env, 12);
    let a4 = make_account(&f.env, 71);
    f.backend
        .set_admins(&sorted_set(
            &f.env,
            std::vec![a1.clone(), a2.clone(), a3.clone()],
        ))
        .unwrap();
    assert_eq!(f.backend.admins_version().unwrap(), 0);

    // A resulting single-key set is refused, even with full signatures.
    let one = sorted_set(&f.env, std::vec![a1.clone()]);
    let d = rotation_digest(&f, &one);
    sign_all(&mut f, &d, &[&a1, &a2]);
    assert_eq!(
        exec_rotate_admins(&mut f.backend, a1.clone(), one),
        Err(ContractError::Auth)
    );

    // One signature is not enough for a valid rotation.
    let next = sorted_set(&f.env, std::vec![a1.clone(), a2.clone(), a4.clone()]);
    let d = rotation_digest(&f, &next);
    sign_all(&mut f, &d, &[&a3]);
    assert_eq!(
        exec_rotate_admins(&mut f.backend, a1.clone(), next.clone()),
        Err(ContractError::Auth)
    );
    // Two of three (a3 leaving plus a1) rotate a3 out for a4.
    sign_all(&mut f, &d, &[&a1]);
    exec_rotate_admins(&mut f.backend, a1.clone(), next).unwrap();
    assert_eq!(f.backend.admins_version().unwrap(), 1);
    assert!(!f.backend.get_admins().unwrap().contains(&a3));
    assert!(f.backend.get_admins().unwrap().contains(&a4));

    // The removed signer is rejected everywhere.
    let d2 = cfg_digest_for(
        &f.backend,
        CFG_ACTION_ROTATE_ADMINS,
        &BytesN::from_array(&f.env, &[1; 32]),
    )
    .unwrap();
    assert_eq!(
        exec_cfg_approve(&mut f.backend, a3.clone(), d2, NOW_TS + 3_600),
        Err(ContractError::Auth)
    );
    let rules1 = f.backend.peek_policy(1).unwrap().unwrap();
    assert_eq!(
        exec_queue_policy(&mut f.backend, a3.clone(), 2, rules1),
        Err(ContractError::Auth)
    );
}

#[test]
fn gov_08_removed_signer_cannot_complete_old_approvals_or_revive_proposal() {
    let (mut f, cur) = gov02_setup();
    let a1 = f.admin1.clone();
    let a2 = f.admin2.clone();
    let a3 = make_account(&f.env, 12);
    let a4 = make_account(&f.env, 71);
    f.backend
        .set_admins(&sorted_set(
            &f.env,
            std::vec![a1.clone(), a2.clone(), a3.clone()],
        ))
        .unwrap();

    // a3 and a1 queue and sign a tightening activation.
    let mut tight = cur.clone();
    tight.per_intent -= 1;
    exec_queue_policy(&mut f.backend, a3.clone(), 2, tight.clone()).unwrap();
    let p = f.backend.get_pending().unwrap().unwrap();
    let d = cfg_digest_for(&f.backend, CFG_ACTION_ACTIVATE_POLICY, &p.digest).unwrap();
    sign_all(&mut f, &d, &[&a3, &a1]);

    // Rotate a3 out. The rotation itself consumes the quorum and drops the proposal.
    let next = sorted_set(&f.env, std::vec![a1.clone(), a2.clone(), a4.clone()]);
    let rd = rotation_digest(&f, &next);
    sign_all(&mut f, &rd, &[&a1, &a2]);
    exec_rotate_admins(&mut f.backend, a1.clone(), next).unwrap();
    assert!(f.backend.get_pending().unwrap().is_none());
    assert_eq!(
        exec_activate_pending(&mut f.backend, a1.clone()),
        Err(ContractError::State)
    );

    // Re-queueing the same policy: a3's old approval is dead (sequence moved) and a3 cannot sign anew.
    exec_queue_policy(&mut f.backend, a1.clone(), 2, tight).unwrap();
    assert_eq!(
        exec_activate_pending(&mut f.backend, a1.clone()),
        Err(ContractError::Auth)
    );
    let p2 = f.backend.get_pending().unwrap().unwrap();
    let d2 = cfg_digest_for(&f.backend, CFG_ACTION_ACTIVATE_POLICY, &p2.digest).unwrap();
    assert_eq!(
        exec_cfg_approve(&mut f.backend, a3.clone(), d2.clone(), NOW_TS + 3_600),
        Err(ContractError::Auth)
    );
    // a1's pre-rotation signature must not carry over: a2 alone is one signer short.
    sign_all(&mut f, &d2, &[&a2]);
    assert_eq!(
        exec_activate_pending(&mut f.backend, a1.clone()),
        Err(ContractError::Auth)
    );
}

#[test]
fn gov_08_rotation_cannot_strand_the_policy_approvers() {
    let (mut f, _cur) = gov02_setup();
    let a1 = f.admin1.clone();
    let a2 = f.admin2.clone();
    let a4 = make_account(&f.env, 71);
    let a5 = make_account(&f.env, 72);
    // Active policy approvers are admin1/admin2; a set without either leaves nobody to approve.
    let next = sorted_set(&f.env, std::vec![a4, a5]);
    let d = rotation_digest(&f, &next);
    sign_all(&mut f, &d, &[&a1, &a2]);
    assert_eq!(
        exec_rotate_admins(&mut f.backend, a1, next),
        Err(ContractError::Approval)
    );
}

// GOV-20: upgrade bound to the reviewed artifact and the rehearsed authority/policy state.
fn gov20_ready() -> (Fixture, BytesN<32>) {
    let (mut f, _cur) = gov02_setup();
    let a = BytesN::from_array(&f.env, &[0xAA; 32]);
    exec_pin_wasm(&mut f.backend, f.admin1.clone(), a).unwrap();
    let c = crate::storage::compute_state_commitment(&mut f.backend).unwrap();
    (f, c)
}

#[test]
fn gov_20_bound_upgrade_services_existing_liabilities() {
    let (mut f, c) = gov20_ready();
    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 110, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), intent.clone(), deadline).unwrap();
    call_approve(&mut f.backend, f.admin2.clone(), intent.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), intent.clone()).unwrap();

    let b = BytesN::from_array(&f.env, &[0xBB; 32]);
    let d = upgrade_digest(&f.backend, &b, &c).unwrap();
    let (s1, s2) = (f.admin1.clone(), f.admin2.clone());
    sign_all(&mut f, &d, &[&s1, &s2]);
    exec_upgrade_bound(&mut f.backend, f.admin1.clone(), b.clone(), c.clone()).unwrap();
    assert_eq!(f.backend.get_active_wasm().unwrap(), Some(b.clone()));
    assert_eq!(f.backend.wasm_updates, std::vec![b.to_array()]);

    // The liability that predates the upgrade is still serviceable.
    exec_dispatch(&mut f.backend, f.operator1.clone(), intent).unwrap();
    // The approvals are single-use: after a rollback the same signed upgrade cannot be replayed.
    // Rollback restores older code, so one admin alone cannot do it.
    assert_eq!(
        exec_rollback(&mut f.backend, s1.clone()),
        Err(ContractError::Auth)
    );
    let prev = Bytes::from_array(&f.env, &[0xAA; 32]);
    let d = quorum_digest(&f.backend, CFG_ACTION_ROLLBACK, &prev).unwrap();
    sign_all(&mut f, &d, &[&s1, &s2]);
    exec_rollback(&mut f.backend, s1).unwrap();
    assert_eq!(
        exec_upgrade_bound(&mut f.backend, f.admin1.clone(), b, c),
        Err(ContractError::Auth)
    );
}

#[test]
fn gov_20_wrong_artifact_altered_permission_or_missing_quorum_blocks_upgrade() {
    let (mut f, c) = gov20_ready();
    let a1 = f.admin1.clone();
    let a2 = f.admin2.clone();
    let b = BytesN::from_array(&f.env, &[0xBB; 32]);
    let other = BytesN::from_array(&f.env, &[0xDD; 32]);
    let d = upgrade_digest(&f.backend, &b, &c).unwrap();

    // Single-admin upgrade is closed once a quorum exists.
    assert_eq!(
        exec_upgrade(&mut f.backend, a1.clone(), b.clone()),
        Err(ContractError::State)
    );
    // One signature is below quorum.
    sign_all(&mut f, &d, &[&a1]);
    assert_eq!(
        exec_upgrade_bound(&mut f.backend, a1.clone(), b.clone(), c.clone()),
        Err(ContractError::Auth)
    );
    sign_all(&mut f, &d, &[&a2]);
    // Signed artifact is B: a different artifact does not ride the same approvals.
    assert_eq!(
        exec_upgrade_bound(&mut f.backend, a1.clone(), other, c.clone()),
        Err(ContractError::Auth)
    );

    // A permission change after the rehearsal (new guardian) invalidates the rehearsed state.
    let guardian = make_account(&f.env, 50);
    exec_set_guardians(
        &mut f.backend,
        a1.clone(),
        Vec::from_array(&f.env, [guardian]),
    )
    .unwrap();
    assert_eq!(
        exec_upgrade_bound(&mut f.backend, a1.clone(), b.clone(), c),
        Err(ContractError::Evidence)
    );
    assert_eq!(
        f.backend.get_active_wasm().unwrap(),
        Some(BytesN::from_array(&f.env, &[0xAA; 32]))
    );
    assert!(f.backend.wasm_updates.is_empty());

    // Re-rehearse against the new state, sign again, and it passes.
    let c2 = crate::storage::compute_state_commitment(&mut f.backend).unwrap();
    let d2 = upgrade_digest(&f.backend, &b, &c2).unwrap();
    sign_all(&mut f, &d2, &[&a1, &a2]);
    exec_upgrade_bound(&mut f.backend, a1, b, c2).unwrap();
}

// REL-08: rehearse an upgrade on an isolated copy of the accepted history and block any change
// that is not explained by the upgrade itself.
fn rehearsal_snapshot(b: &SimBackend, asset: &Bytes) -> BTreeMap<String, String> {
    let list = |v: &Option<Vec<Address>>| {
        format!(
            "{:?}",
            v.as_ref().map(|l| l
                .iter()
                .map(|a| a.to_string().to_string())
                .collect::<StdVec<_>>())
        )
    };
    let mut m = BTreeMap::new();
    m.insert("admins".into(), list(&b.admins));
    m.insert("operators".into(), list(&b.operators));
    m.insert("rails".into(), format!("{:?}", b.rails));
    m.insert("guardians".into(), list(&b.guardians));
    m.insert("rails_rev".into(), b.rails_rev.to_string());
    m.insert("route_mask".into(), b.route_mask.to_string());
    m.insert("cfg_threshold".into(), b.cfg_threshold.to_string());
    m.insert("cfg_seq".into(), b.cfg_seq.to_string());
    m.insert("admins_ver".into(), b.admins_ver.to_string());
    m.insert("current_version".into(), b.current_version.to_string());
    m.insert("paused".into(), b.paused.to_string());
    m.insert(
        "active_wasm".into(),
        format!("{:?}", b.active_wasm.as_ref().map(|h| h.to_array())),
    );
    m.insert(
        "prev_wasm".into(),
        format!("{:?}", b.prev_wasm.as_ref().map(|h| h.to_array())),
    );
    m.insert("wasm_updates".into(), format!("{:?}", b.wasm_updates));
    m.insert("held".into(), b.peek_held(asset).unwrap().to_string());
    m.insert(
        "used_today".into(),
        b.peek_used(asset, DAY_INDEX).unwrap().to_string(),
    );
    m.insert(
        "lifetime".into(),
        b.peek_lifetime(asset).unwrap().to_string(),
    );
    m.insert("events_len".into(), b.events.len().to_string());
    for (k, e) in b.persistent.iter() {
        m.insert(format!("p:{:?}", k), format!("{:?}", e.val));
    }
    m
}

/// Keys whose change the upgrade itself explains; anything else is unexplained and blocks.
fn unexplained_changes(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> StdVec<String> {
    const EXPLAINED: [&str; 5] = [
        "active_wasm",
        "prev_wasm",
        "wasm_updates",
        "cfg_seq",
        "events_len",
    ];
    let mut out = StdVec::new();
    for k in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        if before.get(k) != after.get(k) && !EXPLAINED.contains(&k.as_str()) {
            out.push(k.clone());
        }
    }
    out
}

fn auth_probe(f: &mut Fixture, held: &BoundIntent) -> StdVec<String> {
    let stranger = make_account(&f.env, 91);
    let digest = BytesN::from_array(&f.env, &[0x31; 32]);
    let r = [
        format!(
            "{:?}",
            exec_cfg_approve(
                &mut f.backend,
                stranger.clone(),
                digest.clone(),
                NOW_TS + 60
            )
        ),
        format!(
            "{:?}",
            exec_pause_route(&mut f.backend, stranger.clone(), ROUTE_CCTP_OUT)
        ),
        format!(
            "{:?}",
            exec_unpause_asset(&mut f.backend, stranger.clone(), f.asset.clone())
        ),
        format!("{:?}", exec_veto_pending(&mut f.backend, stranger.clone())),
        format!(
            "{:?}",
            exec_dispatch(&mut f.backend, stranger, held.clone())
        ),
        format!("{:?}", exec_release_stale(&mut f.backend, digest)),
    ];
    r.into()
}

fn rehearsal_history() -> (Fixture, BoundIntent, BytesN<32>, BytesN<32>) {
    let (mut f, c) = gov20_ready();
    let deadline = NOW_TS + 120;
    let funded = BytesN::from_array(&f.env, &[0x79; 32]);
    exec_approve_funding(
        &mut f.backend,
        f.admin1.clone(),
        funded.clone(),
        NOW_TS + 600,
    )
    .unwrap();
    let held = make_intent(&f, 120, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), held.clone(), deadline).unwrap();
    call_approve(&mut f.backend, f.admin2.clone(), held.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), held.clone()).unwrap();
    let done = make_intent(&f, 121, 10_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), done.clone(), deadline).unwrap();
    call_approve(&mut f.backend, f.admin2.clone(), done.clone(), deadline).unwrap();
    call_reserve(&mut f.backend, f.operator1.clone(), done.clone()).unwrap();
    exec_dispatch(&mut f.backend, f.operator1.clone(), done).unwrap();
    (f, held, funded, c)
}

#[test]
fn rel_08_rehearsal_of_accepted_history_shows_only_upgrade_explained_changes() {
    let (mut f, held, funded, c) = rehearsal_history();
    let b = BytesN::from_array(&f.env, &[0xBB; 32]);
    let d = upgrade_digest(&f.backend, &b, &c).unwrap();
    let (s1, s2) = (f.admin1.clone(), f.admin2.clone());
    sign_all(&mut f, &d, &[&s1, &s2]);
    let before = rehearsal_snapshot(&f.backend, &f.asset);
    let auth_before = auth_probe(&mut f, &held);
    assert_eq!(before["held"], "10000000");

    exec_upgrade_bound(&mut f.backend, f.admin1.clone(), b, c).unwrap();

    let after = rehearsal_snapshot(&f.backend, &f.asset);
    assert_eq!(
        unexplained_changes(&before, &after),
        StdVec::<String>::new()
    );
    // Exactly one new event: Upgraded. Authorization decisions are unchanged.
    assert_eq!(
        f.backend.events.len(),
        before["events_len"].parse::<usize>().unwrap() + 1
    );
    assert_eq!(f.backend.events.last().unwrap().1, "Upgraded");
    assert_eq!(auth_probe(&mut f, &held), auth_before);

    // Balances and unresolved claims recover as before: funded record kept, held hold voidable.
    assert!(f.backend.has_funding_used(&funded).unwrap());
    let digest = compute_intent_digest(&f.env, &held).unwrap();
    exec_void(&mut f.backend, f.admin1.clone(), digest).unwrap();
    assert_eq!(f.backend.peek_held(&f.asset).unwrap(), 0);
}

#[test]
fn rel_08_rehearsal_blocks_an_upgrade_that_silently_changes_state() {
    let (mut f, held, _funded, c) = rehearsal_history();
    let before = rehearsal_snapshot(&f.backend, &f.asset);
    let b = BytesN::from_array(&f.env, &[0xBB; 32]);
    let d = upgrade_digest(&f.backend, &b, &c).unwrap();
    let (s1, s2) = (f.admin1.clone(), f.admin2.clone());
    sign_all(&mut f, &d, &[&s1, &s2]);
    exec_upgrade_bound(&mut f.backend, f.admin1.clone(), b, c).unwrap();

    // Simulated faulty new code: widens permission and drops a hold.
    let rogue = make_account(&f.env, 92);
    f.backend.admins = Some(sorted_set(
        &f.env,
        std::vec![f.admin1.clone(), f.admin2.clone(), rogue],
    ));
    let digest = compute_intent_digest(&f.env, &held).unwrap();
    f.backend
        .persistent
        .remove(&SimKey::Hold(digest.to_array()));
    let unexplained = unexplained_changes(&before, &rehearsal_snapshot(&f.backend, &f.asset));
    assert!(
        unexplained.contains(&"admins".to_string()),
        "{unexplained:?}"
    );
    assert!(
        unexplained.iter().any(|k| k.starts_with("p:Hold")),
        "{unexplained:?}"
    );
}

// GOV-11 / GOV-15: shared pools under the treasury ceiling.
fn pool_id(f: &Fixture, b: u8) -> BytesN<32> {
    BytesN::from_array(&f.env, &[b; 32])
}

fn reserve_for(
    f: &mut Fixture,
    nonce: u8,
    gross: i128,
    who: &Address,
    grant: Option<&BytesN<32>>,
) -> Result<(), ContractError> {
    let deadline = NOW_TS + 120;
    let mut i = make_intent(f, nonce, gross, deadline);
    i.proposer = who.clone();
    if let Some(g) = grant {
        i.grant_id = g.clone();
    }
    call_approve(&mut f.backend, f.admin1.clone(), i.clone(), deadline)?;
    call_reserve(&mut f.backend, f.operator1.clone(), i)
}

#[test]
fn gov_11_department_allocation_binds_below_treasury_ceiling() {
    let mut f = setup_fixture(1, 500_000_000, 1_000_000_000, 1_000_000_000);
    let dept = pool_id(&f, 0xD1);
    let members = Vec::from_array(&f.env, [f.operator1.clone()]);
    // Allocations may not exceed the treasury exposure ceiling (100).
    assert_eq!(
        exec_set_pool(
            &mut f.backend,
            f.admin1.clone(),
            dept.clone(),
            1_010_000_000,
            members.clone()
        ),
        Err(ContractError::Budget)
    );
    exec_set_pool(
        &mut f.backend,
        f.admin1.clone(),
        dept.clone(),
        400_000_000,
        members,
    )
    .unwrap();

    let op = f.operator1.clone();
    reserve_for(&mut f, 130, 350_000_000, &op, None).unwrap();
    assert_eq!(
        pool_status(&mut f.backend, &dept).unwrap(),
        (400_000_000, 350_000_000, 50_000_000)
    );
    // The remaining 5 reserves once...
    reserve_for(&mut f, 131, 50_000_000, &op, None).unwrap();
    assert_eq!(
        pool_status(&mut f.backend, &dept).unwrap(),
        (400_000_000, 400_000_000, 0)
    );
    // ...and the next atom of spend fails the department although the treasury has 60 spare.
    assert_eq!(
        reserve_for(&mut f, 132, 100_000_000, &op, None),
        Err(ContractError::Budget)
    );
    assert_eq!(f.backend.peek_held(&f.asset).unwrap(), 400_000_000);

    // Voiding a hold returns its amount to the department exactly once.
    let deadline = NOW_TS + 120;
    let i = make_intent(&f, 131, 50_000_000, deadline);
    let d = compute_intent_digest(&f.env, &i).unwrap();
    exec_void(&mut f.backend, f.admin1.clone(), d.clone()).unwrap();
    assert_eq!(
        pool_status(&mut f.backend, &dept).unwrap(),
        (400_000_000, 350_000_000, 50_000_000)
    );
    assert_eq!(
        exec_void(&mut f.backend, f.admin1.clone(), d),
        Err(ContractError::State)
    );
    assert_eq!(pool_status(&mut f.backend, &dept).unwrap().1, 350_000_000);
}

#[test]
fn gov_11_membership_is_exclusive_and_frozen_while_committed() {
    let mut f = setup_fixture(1, 500_000_000, 1_000_000_000, 1_000_000_000);
    let (a, b) = (pool_id(&f, 0xD1), pool_id(&f, 0xD2));
    let op1 = f.operator1.clone();
    let op2 = f.operator2.clone();
    exec_set_pool(
        &mut f.backend,
        f.admin1.clone(),
        a.clone(),
        400_000_000,
        Vec::from_array(&f.env, [op1.clone()]),
    )
    .unwrap();
    // One proposer cannot sit in two pools; the sum of caps stays under the ceiling.
    assert_eq!(
        exec_set_pool(
            &mut f.backend,
            f.admin1.clone(),
            b.clone(),
            100_000_000,
            Vec::from_array(&f.env, [op1.clone()])
        ),
        Err(ContractError::Auth)
    );
    assert_eq!(
        exec_set_pool(
            &mut f.backend,
            f.admin1.clone(),
            b.clone(),
            610_000_000,
            Vec::from_array(&f.env, [op2.clone()])
        ),
        Err(ContractError::Budget)
    );
    reserve_for(&mut f, 140, 100_000_000, &op1, None).unwrap();
    // Members cannot be swapped while amounts are committed, but the cap may be tightened.
    assert_eq!(
        exec_set_pool(
            &mut f.backend,
            f.admin1.clone(),
            a.clone(),
            400_000_000,
            Vec::from_array(&f.env, [op2])
        ),
        Err(ContractError::State)
    );
    exec_set_pool(
        &mut f.backend,
        f.admin1.clone(),
        a.clone(),
        120_000_000,
        Vec::from_array(&f.env, [op1.clone()]),
    )
    .unwrap();
    assert_eq!(
        reserve_for(&mut f, 141, 30_000_000, &op1, None),
        Err(ContractError::Budget)
    );
    let outsider = stranger_of(&f);
    assert_eq!(
        exec_set_pool(
            &mut f.backend,
            outsider,
            a,
            1,
            Vec::from_array(&f.env, [op1])
        ),
        Err(ContractError::Auth)
    );
}

fn stranger_of(f: &Fixture) -> Address {
    make_account(&f.env, 93)
}

#[test]
fn gov_15_delegates_share_one_parent_cap() {
    let mut f = setup_fixture(1, 1_000_000_000, 2_000_000_000, 2_000_000_000);
    let agent_b = make_account(&f.env, 80);
    let agent_a = f.agent.clone();
    let deadline = NOW_TS + 120;
    let (ga, gb) = (pool_id(&f, 0xA1), pool_id(&f, 0xA2));
    for (g, ag) in [(&ga, &agent_a), (&gb, &agent_b)] {
        call_delegate(
            &mut f.backend,
            f.admin1.clone(),
            Grant {
                id: g.clone(),
                agent: ag.clone(),
                route: ROUTE_CCTP_OUT,
                asset: f.asset.clone(),
                cap: 900_000_000,
                until: deadline,
            },
        )
        .unwrap();
    }
    let parent = pool_id(&f, 0xAA);
    exec_set_pool(
        &mut f.backend,
        f.admin1.clone(),
        parent.clone(),
        1_000_000_000,
        Vec::from_array(&f.env, [agent_a.clone(), agent_b.clone()]),
    )
    .unwrap();

    reserve_for(&mut f, 150, 600_000_000, &agent_a, Some(&ga)).unwrap();
    // Individual caps (90) would allow 41, the shared parent (100) does not; order does not matter.
    assert_eq!(
        reserve_for(&mut f, 151, 410_000_000, &agent_b, Some(&gb)),
        Err(ContractError::Budget)
    );
    assert_eq!(
        reserve_for(&mut f, 152, 410_000_000, &agent_a, Some(&ga)),
        Err(ContractError::Budget)
    );
    reserve_for(&mut f, 153, 400_000_000, &agent_b, Some(&gb)).unwrap();
    assert_eq!(
        pool_status(&mut f.backend, &parent).unwrap(),
        (1_000_000_000, 1_000_000_000, 0)
    );
}

// GOV-12: rolling 24h spend counts dispatches in (now-86400, now] and holds once.
fn extend_policy_window(f: &mut Fixture) {
    let mut r = f.backend.peek_policy(1).unwrap().unwrap();
    r.end += 5 * 86_400;
    f.backend.set_policy(1, &r).unwrap();
    let h = compute_policy_digest(&f.env, &f.epoch, &f.treasury, 1, &r);
    f.backend.set_policy_hash(1, &h).unwrap();
}

fn hold_at(f: &mut Fixture, nonce: u8, gross: i128) -> Result<BoundIntent, ContractError> {
    let deadline = f.backend.timestamp + 120;
    let i = make_intent(f, nonce, gross, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), i.clone(), deadline)?;
    call_reserve(&mut f.backend, f.operator1.clone(), i.clone())?;
    Ok(i)
}

#[test]
fn gov_12_rolling_window_counts_dispatch_and_holds_with_exclusive_left_edge() {
    let mut f = setup_fixture(1, 700_000_000, 1_000_000_000, 5_000_000_000);
    extend_policy_window(&mut f);
    exec_set_rolling(&mut f.backend, f.admin1.clone(), true).unwrap();

    // 600 dispatched at T0.
    let a = hold_at(&mut f, 160, 600_000_000).unwrap();
    exec_dispatch(&mut f.backend, f.operator1.clone(), a).unwrap();

    // One second before the window closes (new UTC day): 600 + 500 > 1000 although the UTC-day
    // counter is empty. 400 fits, and a further hold sees it exactly once.
    f.backend.timestamp = NOW_TS + 86_399;
    assert_ne!(f.backend.timestamp / 86_400, NOW_TS / 86_400);
    assert_eq!(
        hold_at(&mut f, 161, 500_000_000).err(),
        Some(ContractError::Budget)
    );
    let b = hold_at(&mut f, 162, 400_000_000).unwrap();
    assert_eq!(
        hold_at(&mut f, 163, 100_000_000).err(),
        Some(ContractError::Budget)
    );

    // Exactly 86400s after the dispatch the left boundary is excluded: that 600 no longer counts.
    exec_void(
        &mut f.backend,
        f.admin1.clone(),
        compute_intent_digest(&f.env, &b).unwrap(),
    )
    .unwrap();
    f.backend.timestamp = NOW_TS + 86_400;
    let c = hold_at(&mut f, 164, 500_000_000).unwrap();
    exec_dispatch(&mut f.backend, f.operator1.clone(), c).unwrap();
    // And the new dispatch now counts: 500 spent + 500 hold fits, +10 more does not.
    hold_at(&mut f, 165, 500_000_000).unwrap();
    assert_eq!(
        hold_at(&mut f, 166, 100_000_000).err(),
        Some(ContractError::Budget)
    );
}

// AUD-38 / D-079(a): a new treasury has the window on; midnight does not reset the daily cap.
#[test]
fn aud_38_the_rolling_window_is_on_by_default_at_reserve_and_dispatch() {
    let mut f = setup_fixture(1, 700_000_000, 1_000_000_000, 5_000_000_000);
    extend_policy_window(&mut f);
    let a = hold_at(&mut f, 170, 600_000_000).unwrap();
    exec_dispatch(&mut f.backend, f.operator1.clone(), a).unwrap();
    f.backend.timestamp = NOW_TS + 86_399; // next UTC day
    assert_eq!(
        hold_at(&mut f, 171, 500_000_000).err(),
        Some(ContractError::Budget)
    );
}

#[test]
fn gov_12_with_the_window_switched_off_the_utc_day_reset_applies() {
    let mut f = setup_fixture(1, 700_000_000, 1_000_000_000, 5_000_000_000);
    extend_policy_window(&mut f);
    exec_set_rolling(&mut f.backend, f.admin1.clone(), false).unwrap();
    let a = hold_at(&mut f, 170, 600_000_000).unwrap();
    exec_dispatch(&mut f.backend, f.operator1.clone(), a).unwrap();
    f.backend.timestamp = NOW_TS + 86_399; // next UTC day
    hold_at(&mut f, 171, 500_000_000).unwrap();
}

#[test]
fn gov_12_disabling_the_window_needs_the_quorum_once_configured() {
    let (mut f, _cur) = gov02_setup();
    let a1 = f.admin1.clone();
    exec_set_rolling(&mut f.backend, a1.clone(), true).unwrap();
    assert_eq!(
        exec_set_rolling(&mut f.backend, a1.clone(), false),
        Err(ContractError::Auth)
    );
    assert!(f.backend.rolling_on().unwrap());
}

/// A hold made before its proposer joined a pool must not give that pool capacity it never took.
#[test]
fn gov_11_release_of_an_uncharged_hold_does_not_free_the_pool() {
    let mut f = setup_fixture(1, 500_000_000, 2_000_000_000, 2_000_000_000);
    let early = hold_at(&mut f, 180, 400_000_000).unwrap();
    let pool = pool_id(&f, 0xD1);
    let members = Vec::from_array(&f.env, [f.operator1.clone()]);
    exec_set_pool(
        &mut f.backend,
        f.admin1.clone(),
        pool.clone(),
        400_000_000,
        members,
    )
    .unwrap();
    hold_at(&mut f, 181, 400_000_000).unwrap();
    let d = compute_intent_digest(&f.env, &early).unwrap();
    exec_void(&mut f.backend, f.admin1.clone(), d).unwrap();
    assert_eq!(pool_status(&mut f.backend, &pool).unwrap().1, 400_000_000);
    assert_eq!(
        hold_at(&mut f, 182, 400_000_000).err(),
        Some(ContractError::Budget)
    );
}

// GOV-14: payments to every alias of one supplier share one cap.
fn evm_alias(f: &Fixture, raw: &[u8; 20]) -> Bytes {
    let mut b = Bytes::from_array(&f.env, &[1u8]);
    b.extend_from_array(raw);
    b
}

fn payee_limits(f: &Fixture, cap: i128, aliases: &[[u8; 20]]) -> Limits {
    let mut list = Vec::new(&f.env);
    for a in aliases {
        list.push_back(evm_alias(f, a));
    }
    Limits {
        payee_cap: cap,
        groups: Vec::from_array(
            &f.env,
            [PayeeGroup {
                id: BytesN::from_array(&f.env, &[0xE1; 32]),
                aliases: list,
            }],
        ),
        risk_at: 0,
        risk_quorum: 0,
        weekly: 0,
        monthly: 0,
    }
}

fn apply_limits(f: &mut Fixture, limits: &Limits) -> Result<(), ContractError> {
    let d = limits_digest(&f.backend, limits)?;
    let until = f.backend.timestamp + 3_600;
    exec_cfg_approve(&mut f.backend, f.admin1.clone(), d, until)?;
    exec_set_limits(&mut f.backend, f.admin1.clone(), limits.clone())
}

fn pay(
    f: &mut Fixture,
    nonce: u8,
    gross: i128,
    to: [u8; 20],
) -> Result<BoundIntent, ContractError> {
    let deadline = f.backend.timestamp + 120;
    let mut i = make_intent(f, nonce, gross, deadline);
    i.beneficiary = BytesN::from_array(&f.env, &to);
    call_approve(&mut f.backend, f.admin1.clone(), i.clone(), deadline)?;
    call_reserve(&mut f.backend, f.operator1.clone(), i.clone())?;
    Ok(i)
}

#[test]
fn gov_14_two_aliases_of_one_supplier_share_the_cap() {
    let mut f = setup_fixture(1, 1_000_000_000, 5_000_000_000, 5_000_000_000);
    let (b1, b2) = (f.ben1, f.ben2);
    let limits = payee_limits(&f, 1_000_000_000, &[b1, b2]);
    apply_limits(&mut f, &limits).unwrap();
    let id = limits.groups.get(0).unwrap().id;

    // 60 to one alias, then 60 to the other: 120 > 100.
    let first = pay(&mut f, 190, 600_000_000, b1).unwrap();
    assert_eq!(
        pay(&mut f, 191, 600_000_000, b2).err(),
        Some(ContractError::Budget)
    );
    // Exactly the remainder fits; dispatch keeps it counted, void returns it once.
    let second = pay(&mut f, 192, 400_000_000, b2).unwrap();
    exec_dispatch(&mut f.backend, f.operator1.clone(), first).unwrap();
    assert_eq!(payee_committed(&f.backend, &id).unwrap(), 1_000_000_000);
    let d = compute_intent_digest(&f.env, &second).unwrap();
    exec_void(&mut f.backend, f.admin1.clone(), d.clone()).unwrap();
    assert_eq!(
        exec_void(&mut f.backend, f.admin1.clone(), d),
        Err(ContractError::State)
    );
    assert_eq!(payee_committed(&f.backend, &id).unwrap(), 600_000_000);
}

#[test]
fn gov_14_unmapped_payee_blocks_approval_reserve_and_dispatch() {
    let mut f = setup_fixture(1, 1_000_000_000, 5_000_000_000, 5_000_000_000);
    let (b1, b2) = (f.ben1, f.ben2);
    // Held before the cap exists: dispatch must refuse it once its payee needs an identity.
    let early = pay(&mut f, 193, 100_000_000, b2).unwrap();
    // Mapped now, but this hold never charged the group.
    let uncharged = pay(&mut f, 196, 100_000_000, b1).unwrap();
    let limits = payee_limits(&f, 1_000_000_000, &[b1]);
    apply_limits(&mut f, &limits).unwrap();
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), early),
        Err(ContractError::Recipient)
    );
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), uncharged),
        Err(ContractError::Recipient)
    );
    let deadline = NOW_TS + 120;
    let mut i = make_intent(&f, 194, 100_000_000, deadline);
    i.beneficiary = BytesN::from_array(&f.env, &b2);
    assert_eq!(
        call_approve(&mut f.backend, f.admin1.clone(), i, deadline),
        Err(ContractError::Recipient)
    );
}

#[test]
fn gov_14_split_legs_charge_each_supplier_and_lowered_cap_blocks_dispatch() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let b1 = f.ben1;
    let limits = payee_limits(&f, 25_000_000, &[b1]);
    apply_limits(&mut f, &limits).unwrap();
    let id = limits.groups.get(0).unwrap().id;
    let (intent, tail) = v2_approved_held(&mut f, 195);
    assert_eq!(payee_committed(&f.backend, &id).unwrap(), 10_000_000);

    let mut unknown = tail.clone();
    let mut leg = unknown.legs.get(0).unwrap();
    leg.beneficiary = evm_alias(&f, &[0x99; 20]);
    unknown.legs.set(0, leg);
    assert_eq!(
        crate::storage::payee_groups(&f.backend, &intent, Some(&unknown)),
        Err(ContractError::Recipient)
    );

    let lower = payee_limits(&f, 9_999_999, &[b1]);
    apply_limits(&mut f, &lower).unwrap();
    assert_eq!(
        exec_dispatch_v2(&mut f.backend, f.operator1.clone(), intent, tail),
        Err(ContractError::Budget)
    );
}

#[test]
fn gov_14_limits_need_the_quorum_and_one_identity_per_alias() {
    let (mut f, _) = gov02_setup();
    let (b1, b2) = (f.ben1, f.ben2);
    let good = payee_limits(&f, 1_000, &[b1]);
    // One of two admins is not enough, and a signature for other limits does not count.
    assert_eq!(apply_limits(&mut f, &good), Err(ContractError::Auth));
    let d = limits_digest(&f.backend, &good).unwrap();
    exec_cfg_approve(&mut f.backend, f.admin2.clone(), d, NOW_TS + 3_600).unwrap();
    let wider = payee_limits(&f, 1_001, &[b1]);
    assert_eq!(
        exec_set_limits(&mut f.backend, f.admin1.clone(), wider),
        Err(ContractError::Auth)
    );
    exec_set_limits(&mut f.backend, f.admin1.clone(), good.clone()).unwrap();
    // Single use.
    assert_eq!(
        exec_set_limits(&mut f.backend, f.admin1.clone(), good.clone()),
        Err(ContractError::Auth)
    );

    let mut shared = payee_limits(&f, 1_000, &[b1, b2]);
    shared.groups.push_back(PayeeGroup {
        id: BytesN::from_array(&f.env, &[0xE2; 32]),
        aliases: Vec::from_array(&f.env, [evm_alias(&f, &b2)]),
    });
    let mut none = good.clone();
    none.groups = Vec::new(&f.env);
    for bad in [payee_limits(&f, 1_000, &[b1, b1]), shared, none] {
        assert_eq!(
            exec_set_limits(&mut f.backend, f.admin1.clone(), bad),
            Err(ContractError::Recipient)
        );
    }
}

// Independent review findings on the merged governance code.
#[test]
fn gov_01_config_approval_is_not_a_payment_approval_and_can_be_renewed() {
    let mut f = setup_fixture(2, 30_000_000, 40_000_000, 60_000_000);
    let a1 = f.admin1.clone();
    let deadline = NOW_TS + 120;
    let intent = make_intent(&f, 200, 10_000_000, deadline);
    let d = compute_intent_digest(&f.env, &intent).unwrap();
    // One real approval of two, plus a config approval over the intent digest.
    call_approve(&mut f.backend, f.admin2.clone(), intent.clone(), deadline).unwrap();
    exec_cfg_approve(&mut f.backend, a1.clone(), d, deadline).unwrap();
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), intent),
        Err(ContractError::Approval)
    );

    let c = BytesN::from_array(&f.env, &[0x77; 32]);
    exec_cfg_approve(&mut f.backend, a1.clone(), c.clone(), NOW_TS + 10).unwrap();
    f.backend.timestamp = NOW_TS + 10;
    assert_eq!(
        cfg_quorum_check(&mut f.backend, &c),
        Err(ContractError::Auth)
    );
    exec_cfg_approve(&mut f.backend, a1, c.clone(), NOW_TS + 100).unwrap();
    cfg_quorum_check(&mut f.backend, &c).unwrap();
}

#[test]
fn gov_02_a_revoked_policy_is_replaced_only_through_the_queue() {
    let (mut f, cur) = gov02_setup();
    exec_revoke(&mut f.backend, f.admin1.clone(), 1).unwrap();
    assert_eq!(
        exec_activate(&mut f.backend, f.admin2.clone(), 2, cur.clone()),
        Err(ContractError::State)
    );
    exec_queue_policy(&mut f.backend, f.admin2.clone(), 2, cur).unwrap();
    let p = f.backend.get_pending().unwrap().unwrap();
    assert!(p.loosening);
    assert_eq!(p.not_before, NOW_TS + 86_400);
}

#[test]
fn gov_11_raising_a_pool_cap_needs_the_configured_quorum() {
    let (mut f, _) = gov02_setup();
    let (a1, a2) = (f.admin1.clone(), f.admin2.clone());
    let members = Vec::from_array(&f.env, [f.operator1.clone()]);
    let id = pool_id(&f, 0xD1);
    let set = |f: &mut Fixture, cap: i128| {
        exec_set_pool(&mut f.backend, a1.clone(), id.clone(), cap, members.clone())
    };
    set(&mut f, 2_000).unwrap();
    set(&mut f, 1_000).unwrap(); // tightening stays immediate
    assert_eq!(set(&mut f, 1_001), Err(ContractError::Auth));
    let payload = PoolDef {
        id: id.clone(),
        cap: 1_001,
        members: members.clone(),
    }
    .to_xdr(&f.env);
    let d = quorum_digest(&f.backend, CFG_ACTION_RAISE_POOL, &payload).unwrap();
    sign_all(&mut f, &d, &[&a1, &a2]);
    set(&mut f, 1_001).unwrap();
}

#[test]
fn gov_12_enabling_the_window_keeps_spend_from_the_last_day() {
    let mut f = setup_fixture(1, 1_000_000_000, 1_000_000_000, 5_000_000_000);
    extend_policy_window(&mut f);
    let a = hold_at(&mut f, 201, 1_000_000_000).unwrap();
    exec_dispatch(&mut f.backend, f.operator1.clone(), a).unwrap();
    // Next UTC day, 13 hours later: the day counter is empty but the 24h budget is spent.
    f.backend.timestamp = NOW_TS + 13 * 3_600;
    exec_set_rolling(&mut f.backend, f.admin1.clone(), true).unwrap();
    assert_eq!(
        hold_at(&mut f, 202, 100_000_000).err(),
        Some(ContractError::Budget)
    );
    // Enabling twice does not count it twice.
    exec_set_rolling(&mut f.backend, f.admin1.clone(), true).unwrap();
    assert_eq!(f.backend.get_roll_log().unwrap().len(), 1);
    // Yesterday counts until 24h after its last second.
    f.backend.timestamp = (DAY_INDEX + 2) * 86_400 - 1;
    exec_set_rolling(&mut f.backend, f.admin1.clone(), true).unwrap();
    hold_at(&mut f, 203, 1_000_000_000).unwrap_err(); // deadline would cross midnight
    f.backend.timestamp = (DAY_INDEX + 2) * 86_400;
    hold_at(&mut f, 204, 1_000_000_000).unwrap();
}

// GOV-16: a larger quorum from a cumulative amount.
fn risk_fixture() -> Fixture {
    let mut f = setup_fixture(1, 2_000_000_000, 5_000_000_000, 9_000_000_000);
    let limits = Limits {
        payee_cap: 0,
        groups: Vec::new(&f.env),
        risk_at: 1_000_000_000,
        risk_quorum: 2,
        weekly: 0,
        monthly: 0,
    };
    // Refused while the rolling window is off.
    exec_set_rolling(&mut f.backend, f.admin1.clone(), false).unwrap();
    assert_eq!(apply_limits(&mut f, &limits), Err(ContractError::State));
    exec_set_rolling(&mut f.backend, f.admin1.clone(), true).unwrap();
    apply_limits(&mut f, &limits).unwrap();
    f
}

fn hold_with(
    f: &mut Fixture,
    nonce: u8,
    gross: i128,
    both: bool,
) -> Result<BoundIntent, ContractError> {
    let deadline = f.backend.timestamp + 120;
    let i = make_intent(f, nonce, gross, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), i.clone(), deadline)?;
    if both {
        call_approve(&mut f.backend, f.admin2.clone(), i.clone(), deadline)?;
    }
    call_reserve(&mut f.backend, f.operator1.clone(), i.clone())?;
    Ok(i)
}

#[test]
fn gov_16_exact_boundary_and_split_need_the_larger_quorum() {
    let mut f = risk_fixture();
    // One unit step below 100 needs one approval; exactly 100 needs two.
    let below = hold_with(&mut f, 210, 999_999_990, false).unwrap();
    let d = compute_intent_digest(&f.env, &below).unwrap();
    exec_void(&mut f.backend, f.admin1.clone(), d).unwrap();
    assert_eq!(
        hold_with(&mut f, 211, 1_000_000_000, false).err(),
        Some(ContractError::Approval)
    );
    // Split 60 + 40 reaches the same threshold.
    hold_with(&mut f, 212, 600_000_000, false).unwrap();
    assert_eq!(
        hold_with(&mut f, 213, 400_000_000, false).err(),
        Some(ContractError::Approval)
    );
    hold_with(&mut f, 214, 400_000_000, true).unwrap();
}

#[test]
fn gov_16_dispatch_rechecks_the_cumulative_amount() {
    let mut f = risk_fixture();
    let small = hold_with(&mut f, 215, 600_000_000, false).unwrap();
    let second = hold_with(&mut f, 216, 400_000_000, true).unwrap();
    // The two-approval payment goes first; now the one-approval payment would reach 100.
    exec_dispatch(&mut f.backend, f.operator1.clone(), second).unwrap();
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), small),
        Err(ContractError::Approval)
    );
}

#[test]
fn gov_16_split_across_midnight_and_disabling_the_window_do_not_evade() {
    let mut f = risk_fixture();
    extend_policy_window(&mut f);
    f.backend.timestamp = (DAY_INDEX + 1) * 86_400 - 121;
    let a = hold_with(&mut f, 217, 600_000_000, false).unwrap();
    exec_dispatch(&mut f.backend, f.operator1.clone(), a).unwrap();
    f.backend.timestamp = (DAY_INDEX + 1) * 86_400 + 1;
    assert_eq!(
        hold_with(&mut f, 218, 400_000_000, false).err(),
        Some(ContractError::Approval)
    );
    assert_eq!(
        exec_set_rolling(&mut f.backend, f.admin1.clone(), false),
        Err(ContractError::State)
    );
    // A quorum that cannot be met, or is not larger, is refused.
    for q in [1, 3] {
        let bad = Limits {
            risk_quorum: q,
            ..f.backend.limits.clone().unwrap()
        };
        assert_eq!(apply_limits(&mut f, &bad), Err(ContractError::Approval));
    }
}

// GOV-13: UTC calendar limits.
#[test]
fn gov_13_week_and_month_starts_match_the_calendar() {
    // Independent day-by-day calendar from 1970-01-01 (a Thursday) to 2105.
    let (mut y, mut m, mut d) = (1970u32, 1u32, 1u32);
    let (mut month_start, mut week_start) = (0u64, 0u64);
    for day in 0..49_400u64 {
        if d == 1 {
            month_start = day;
        }
        if day % 7 == 4 {
            week_start = day; // 1970-01-05 was a Monday
        }
        assert_eq!(month_start_day(day), month_start, "{y}-{m}-{d}");
        assert_eq!(week_start_day(day), week_start, "{y}-{m}-{d}");
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let len = match m {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        d += 1;
        if d > len {
            d = 1;
            m += 1;
        }
        if m > 12 {
            m = 1;
            y += 1;
        }
    }
}

const LEAP_DAY: u64 = 21_243; // 2028-02-29, a Tuesday

fn calendar_fixture(weekly: i128, monthly: i128) -> Fixture {
    let mut f = setup_fixture(1, 1_000_000_000, 1_000_000_000, 9_000_000_000);
    let mut r = f.backend.peek_policy(1).unwrap().unwrap();
    r.end = (LEAP_DAY + 60) * 86_400;
    f.backend.set_policy(1, &r).unwrap();
    let h = compute_policy_digest(&f.env, &f.epoch, &f.treasury, 1, &r);
    f.backend.set_policy_hash(1, &h).unwrap();
    f.backend.timestamp = LEAP_DAY * 86_400 + 3_600;
    let limits = Limits {
        weekly,
        monthly,
        ..payee_limits(&f, 0, &[])
    };
    let limits = Limits {
        groups: Vec::new(&f.env),
        ..limits
    };
    apply_limits(&mut f, &limits).unwrap();
    f
}

fn spend(f: &mut Fixture, nonce: u8, gross: i128) -> Result<(), ContractError> {
    let i = hold_at(f, nonce, gross)?;
    exec_dispatch(&mut f.backend, f.operator1.clone(), i)
}

#[test]
fn gov_13_month_resets_after_leap_day_while_the_week_continues() {
    assert_eq!(month_start_day(LEAP_DAY), LEAP_DAY - 28);
    assert_eq!(month_start_day(LEAP_DAY + 1), LEAP_DAY + 1);
    assert_eq!(week_start_day(LEAP_DAY), LEAP_DAY - 1);

    let mut f = calendar_fixture(1_000_000_000, 700_000_000);
    spend(&mut f, 220, 600_000_000).unwrap();
    // Leap day: the month has 10 left, the week 40.
    assert_eq!(spend(&mut f, 221, 110_000_000), Err(ContractError::Budget));
    // 1 March 00:00 exactly: the month is new, the same week still counts the 60.
    f.backend.timestamp = (LEAP_DAY + 1) * 86_400;
    assert_eq!(spend(&mut f, 222, 410_000_000), Err(ContractError::Budget));
    spend(&mut f, 223, 400_000_000).unwrap();
    // Sunday 23:5x still belongs to the week; Monday 00:00 resets it, and the month keeps its 40.
    f.backend.timestamp = (LEAP_DAY + 6) * 86_400 - 200;
    assert_eq!(spend(&mut f, 224, 100_000_000), Err(ContractError::Budget));
    f.backend.timestamp = (LEAP_DAY + 6) * 86_400;
    assert_eq!(spend(&mut f, 225, 310_000_000), Err(ContractError::Budget));
    spend(&mut f, 226, 300_000_000).unwrap();
}

#[test]
fn gov_13_holds_count_and_a_limit_set_mid_period_sees_earlier_spend() {
    let mut f = calendar_fixture(0, 0);
    spend(&mut f, 227, 300_000_000).unwrap();
    let held = hold_at(&mut f, 228, 300_000_000).unwrap();
    let limits = Limits {
        weekly: 599_999_999,
        ..f.backend.limits.clone().unwrap()
    };
    apply_limits(&mut f, &limits).unwrap();
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), held.clone()),
        Err(ContractError::Budget)
    );
    let exact = Limits {
        weekly: 600_000_000,
        ..limits
    };
    apply_limits(&mut f, &exact).unwrap();
    assert_eq!(
        hold_at(&mut f, 229, 100_000_000).err(),
        Some(ContractError::Budget)
    );
    exec_dispatch(&mut f.backend, f.operator1.clone(), held).unwrap();
}

// GOV-18: two reviewers may waive one soft rule for one exact payment.
fn review(
    f: &mut Fixture,
    who: &Address,
    i: &BoundIntent,
    rule: u32,
    until: u64,
) -> Result<(), ContractError> {
    let d = compute_intent_digest(&f.env, i).unwrap();
    exec_approve_exception(&mut f.backend, who.clone(), d, rule, until)
}

fn over_weekly(f: &mut Fixture, nonce: u8) -> (BoundIntent, u64) {
    let deadline = f.backend.timestamp + 120;
    let i = make_intent(f, nonce, 200_000_000, deadline);
    call_approve(&mut f.backend, f.admin1.clone(), i.clone(), deadline).unwrap();
    (i, deadline)
}

#[test]
fn gov_18_two_reviewers_waive_one_exact_payment_once() {
    let mut f = calendar_fixture(100_000_000, 0);
    let (a1, a2, op) = (f.admin1.clone(), f.admin2.clone(), f.operator1.clone());
    let (i, until) = over_weekly(&mut f, 230);
    let reserve =
        |f: &mut Fixture, i: &BoundIntent| call_reserve(&mut f.backend, op.clone(), i.clone());
    assert_eq!(reserve(&mut f, &i), Err(ContractError::Budget));
    review(&mut f, &a1, &i, SOFT_WEEKLY, until).unwrap();
    // One reviewer, or the same one twice, is not enough.
    assert_eq!(
        review(&mut f, &a1, &i, SOFT_WEEKLY, until),
        Err(ContractError::Replay)
    );
    assert_eq!(reserve(&mut f, &i), Err(ContractError::Budget));
    // The second reviewer must agree on the same rule and expiry.
    for (rule, t) in [(SOFT_MONTHLY, until), (SOFT_WEEKLY, until + 1)] {
        assert_eq!(
            review(&mut f, &a2, &i, rule, t),
            Err(ContractError::Evidence)
        );
    }
    review(&mut f, &a2, &i, SOFT_WEEKLY, until).unwrap();
    // Another payment gains nothing.
    let (other, _) = over_weekly(&mut f, 231);
    assert_eq!(reserve(&mut f, &other), Err(ContractError::Budget));

    reserve(&mut f, &i).unwrap();
    exec_dispatch(&mut f.backend, op.clone(), i.clone()).unwrap();
    assert_eq!(reserve(&mut f, &i), Err(ContractError::Replay));
    assert_eq!(
        review(&mut f, &a1, &i, SOFT_WEEKLY, until + 60),
        Err(ContractError::Replay)
    );
}

#[test]
fn gov_18_expiry_wrong_rule_and_proposer_review_do_not_waive() {
    let mut f = calendar_fixture(100_000_000, 0);
    let (a1, a2, op) = (f.admin1.clone(), f.admin2.clone(), f.operator1.clone());
    // Exact expiry second is already expired.
    let (i, _) = over_weekly(&mut f, 232);
    let until = f.backend.timestamp + 60;
    review(&mut f, &a1, &i, SOFT_WEEKLY, until).unwrap();
    review(&mut f, &a2, &i, SOFT_WEEKLY, until).unwrap();
    f.backend.timestamp = until;
    assert_eq!(
        call_reserve(&mut f.backend, op.clone(), i),
        Err(ContractError::Budget)
    );
    // A waiver of another soft rule does not apply.
    let (i, until) = over_weekly(&mut f, 233);
    review(&mut f, &a1, &i, SOFT_PAYEE_CAP, until).unwrap();
    review(&mut f, &a2, &i, SOFT_PAYEE_CAP, until).unwrap();
    assert_eq!(
        call_reserve(&mut f.backend, op.clone(), i),
        Err(ContractError::Budget)
    );
    // The proposer's own review does not count.
    let deadline = f.backend.timestamp + 120;
    let mut i = make_intent(&f, 234, 200_000_000, deadline);
    i.proposer = a2.clone();
    call_approve(&mut f.backend, a1.clone(), i.clone(), deadline).unwrap();
    review(&mut f, &a1, &i, SOFT_WEEKLY, deadline).unwrap();
    review(&mut f, &a2, &i, SOFT_WEEKLY, deadline).unwrap();
    assert_eq!(
        call_reserve(&mut f.backend, op.clone(), i),
        Err(ContractError::Budget)
    );
    // Operators cannot review, and hard rules have no waiver number.
    let (i, until) = over_weekly(&mut f, 235);
    assert_eq!(
        review(&mut f, &op, &i, SOFT_WEEKLY, until),
        Err(ContractError::Auth)
    );
    for rule in [0, 4, u32::MAX] {
        assert_eq!(
            review(&mut f, &a1, &i, rule, until),
            Err(ContractError::State)
        );
    }
}

#[test]
fn gov_18_hard_rules_hold_with_every_exception_present() {
    for rule in [SOFT_WEEKLY, SOFT_MONTHLY, SOFT_PAYEE_CAP] {
        let mut f = calendar_fixture(0, 0);
        let (a1, a2, op) = (f.admin1.clone(), f.admin2.clone(), f.operator1.clone());
        let deadline = f.backend.timestamp + 120;
        let good = make_intent(&f, 236, 200_000_000, deadline);
        let mut wrong_payee = good.clone();
        wrong_payee.beneficiary = BytesN::from_array(&f.env, &[0x99; 20]);
        let mut over_cap = good.clone();
        over_cap.gross = 1_000_000_010;
        for (i, want) in [
            (&wrong_payee, ContractError::Recipient),
            (&over_cap, ContractError::Budget),
            (&good, ContractError::Paused),
        ] {
            review(&mut f, &a1, i, rule, deadline).unwrap();
            review(&mut f, &a2, i, rule, deadline).unwrap();
            if want == ContractError::Paused {
                call_approve(&mut f.backend, a1.clone(), i.clone(), deadline).unwrap();
                let asset = f.asset.clone();
                exec_pause_asset(&mut f.backend, a1.clone(), asset).unwrap();
            } else if want == ContractError::Budget {
                call_approve(&mut f.backend, a1.clone(), i.clone(), deadline).unwrap();
            }
            assert_eq!(
                call_reserve(&mut f.backend, op.clone(), i.clone()),
                Err(want)
            );
        }
    }
}

// GOV-14: the rails pay intent.beneficiary, so the leg that is charged must be that payee.
#[test]
fn v2_leg_payee_must_be_the_paid_beneficiary() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let deadline = NOW_TS + 120;
    let mut intent = make_intent(&f, 210, 10_000_000, deadline);
    let tail = v2_tail(&f); // charges ben1
    intent.beneficiary = BytesN::from_array(&f.env, &f.ben2); // pays ben2
    let admin = f.admin1.clone();
    let approve =
        |f: &mut Fixture, i: &BoundIntent, t: IntentV2Tail| -> Result<(), ContractError> {
            exec_approve_v2(&mut f.backend, admin.clone(), i.clone(), t, deadline)
        };
    assert_eq!(
        approve(&mut f, &intent, tail.clone()),
        Err(ContractError::Leg)
    );

    // No rail splits yet: a second leg is refused even when one leg matches.
    intent.beneficiary = BytesN::from_array(&f.env, &f.ben1);
    let mut split = tail.clone();
    let mut second = split.legs.get(0).unwrap();
    second.position = 1;
    second.value = 1;
    split.legs.push_back(second);
    assert_eq!(approve(&mut f, &intent, split), Err(ContractError::Leg));
    assert_eq!(approve(&mut f, &intent, tail), Ok(()));
}

#[test]
fn reserve_requires_the_named_proposer_to_sign() {
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let deadline = NOW_TS + 120;
    let mut i = make_intent(&f, 211, 10_000_000, deadline);
    // The operator names an admin as proposer without that admin's signature.
    i.proposer = f.admin1.clone();
    call_approve(&mut f.backend, f.admin2.clone(), i.clone(), deadline).unwrap();
    f.backend.mock_all_auths = false;
    f.backend.authorized = [f.operator1.to_string().to_string()].into_iter().collect();
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), i.clone()),
        Err(ContractError::Auth)
    );
    f.backend
        .authorized
        .insert(f.admin1.to_string().to_string());
    assert_eq!(call_reserve(&mut f.backend, f.operator1.clone(), i), Ok(()));
}

#[test]
fn removing_a_pool_member_needs_the_quorum() {
    let (mut f, _) = gov02_setup();
    let id = pool_id(&f, 0xD7);
    let (op1, op2) = (f.operator1.clone(), f.operator2.clone());
    let both = Vec::from_array(&f.env, [op1.clone(), op2.clone()]);
    let only = Vec::from_array(&f.env, [op2.clone()]);
    let admin = f.admin1.clone();
    let set = |f: &mut Fixture, m: &Vec<Address>| {
        exec_set_pool(&mut f.backend, admin.clone(), id.clone(), 1_000, m.clone())
    };
    set(&mut f, &only).unwrap();
    set(&mut f, &both).unwrap(); // adding a member only tightens
    assert_eq!(set(&mut f, &only), Err(ContractError::Auth));
}

#[test]
fn rotated_out_admin_approvals_stop_counting() {
    let mut f = setup_fixture(2, 30_000_000, 40_000_000, 60_000_000);
    let deadline = NOW_TS + 120;
    let held = make_intent(&f, 212, 10_000_000, deadline);
    let pending = make_intent(&f, 213, 10_000_000, deadline);
    for i in [&held, &pending] {
        for a in [f.admin1.clone(), f.admin2.clone()] {
            call_approve(&mut f.backend, a, i.clone(), deadline).unwrap();
        }
    }
    call_reserve(&mut f.backend, f.operator1.clone(), held.clone()).unwrap();
    let rotated = Vec::from_array(&f.env, [f.admin1.clone(), make_account(&f.env, 95)]);
    f.backend.set_admins(&rotated).unwrap();
    assert_eq!(
        call_reserve(&mut f.backend, f.operator1.clone(), pending),
        Err(ContractError::Approval)
    );
    assert_eq!(
        exec_dispatch(&mut f.backend, f.operator1.clone(), held),
        Err(ContractError::Approval)
    );
}

// AUD-38: the on-chain backend itself, not the mock, defaults the window on.
#[test]
fn aud_38_a_newly_constructed_contract_has_the_rolling_window_on() {
    use crate::storage::SorobanBackend;
    use crate::TreasuryPolicy;
    let env = Env::default();
    env.mock_all_auths();
    let admins = Vec::from_array(&env, [make_account(&env, 1)]);
    let operators = Vec::from_array(&env, [make_account(&env, 2)]);
    let epoch = BytesN::from_array(&env, &[7u8; 32]);
    let rails = RailSlots {
        cctp: Some(make_contract_addr(&env, 9)),
        ..Default::default()
    };
    let id = env.register(TreasuryPolicy, (admins, operators, epoch, rails));
    env.as_contract(&id, || {
        assert!(SorobanBackend::new(&env).rolling_on().unwrap());
    });
}

// AUD-37: the quorum payload the API signs over is this XDR (see tests/e06/B01.rs).
#[test]
fn aud_37_rail_slots_xdr_matches_the_api_encoding() {
    let env = Env::default();
    let rail = Address::from_str(
        &env,
        "CAEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBEEQTD2L",
    );
    let slots = RailSlots {
        oft: Some(rail),
        ..Default::default()
    };
    let hex: String = slots
        .to_xdr(&env)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(hex, "0000001100000001000000030000000f0000000463637470000000010000000f0000000369747300000000010000000f000000036f66740000000012000000010909090909090909090909090909090909090909090909090909090909090909");
}

// Integer boundary vectors. CCTP and OFT are 7->6 decimals (no dust, net = (gross - fee) / 10), ITS is 6->6.
#[test]
fn amount_boundary_vectors() {
    use ContractError::{Amount, Budget, Fee};
    let mut f = setup_fixture(1, 30_000_000, 40_000_000, 60_000_000);
    let rules = exec_policy(&f.backend, 1).unwrap();
    let base = make_intent(&f, 250, 10_000_000, NOW_TS + 120);
    let top = 100_000_000_000_000_000_000_000_000_000_000_000_000i128;
    // (gross, fee_cap, minimum in destination units, expected)
    for (gross, fee_cap, minimum, want) in [
        (0, 0, 990_000, Err(Amount)),
        (-10, 0, 990_000, Err(Amount)),
        (i128::MAX, 60_000, 990_000, Err(Amount)),
        (top, 60_000, 990_000, Err(Amount)),
        (10_000_001, 60_000, 990_000, Err(Amount)),
        (10_000_000, 60_001, 990_000, Err(Amount)),
        (60_000, 60_000, 990_000, Err(Fee)),
        (60_000, 60_010, 990_000, Err(Fee)),
        (11_000_000, 1_000_000, 1_000_000, Ok(())),
        (11_000_000, 1_000_010, 990_000, Err(Fee)),
        (10_000_000, 60_000, 994_000, Ok(())),
        (10_000_000, 60_000, 994_001, Err(Amount)),
        (10_000_000, 60_000, 990_000, Ok(())),
        (10_000_000, 60_000, 989_999, Err(Budget)),
    ] {
        let mut i = base.clone();
        (i.gross, i.fee_cap, i.minimum) = (gross, fee_cap, minimum);
        assert_eq!(
            crate::storage::validate_intent_with_backend(&f.backend, &i, &rules),
            want,
            "gross {gross} fee {fee_cap} minimum {minimum}"
        );
    }

    let mut its = base.clone();
    its.route = ROUTE_ITS_OUT;
    its.action = ACTION_TRANSFER;
    its.handler = BytesN::from_array(&f.env, &[0u8; 20]);
    (its.gross, its.fee_cap, its.minimum) = (1_000_001, 1, 1_000_000);
    assert_eq!(
        crate::storage::validate_intent_with_backend(&f.backend, &its, &rules),
        Ok(())
    );

    // Per-payment cap: one step above is refused and holds nothing, the exact cap reserves.
    let op = f.operator1.clone();
    assert_eq!(reserve_for(&mut f, 251, 30_000_010, &op, None), Err(Budget));
    assert_eq!(reserve_for(&mut f, 252, 30_000_000, &op, None), Ok(()));
}
