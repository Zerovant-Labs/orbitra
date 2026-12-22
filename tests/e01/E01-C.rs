extern crate std;

use soroban_sdk::{Address, Bytes, BytesN, Env, String as SorobanString, Vec};
use std::collections::{BTreeMap, BTreeSet};
use std::prelude::rust_2021::*;
use std::string::ToString;
use std::vec::Vec as StdVec;

use super::dispatch::{
    cfg_digest_for, exec_cfg_approve, exec_dispatch, exec_pin_wasm, exec_remove, exec_revoke,
    exec_rollback, exec_set_pause, exec_set_rails, exec_upgrade, resolve_rail,
};
use super::storage::{
    compute_intent_digest, BoundIntent, ContractError, Grant, PendingPolicy, PolicyBackend, Rules,
    StoredGrant, ACTION_REFERENCE_DEPOSIT, ACTION_TRANSFER, OUTCOME_ABSENT, OUTCOME_DISPATCHED,
    OUTCOME_HELD, ROUTE_CCTP_OUT, ROUTE_ITS_OUT, ROUTE_OFT_OUT, SECONDS_PER_DAY, SEPOLIA_CHAIN_ID,
};
use super::storage::{grant_committed, set_grant_committed};
use super::{
    exec_activate, exec_activate_pending, exec_approve, exec_constructor, exec_delegate,
    exec_expire, exec_queue_policy, exec_reserve, exec_void, CFG_ACTION_ACTIVATE_POLICY,
};

const STELLAR_TESTNET_PASSPHRASE: &[u8] = b"Test SDF Network ; September 2015";
const TREASURY_ADDR: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM";
const ADMIN_1: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const ADMIN_2: &str = "GA7QYNF7SOWQ3GLR2BGMZEHXAVIRZA4KVWLTJJFC7MGXUA74P7UJVSGZ";
const OP_1: &str = "GB7TAYRUZGE6TVT7NHP5SMIZRNQA6PLM423EYISAOAP3MKYIQMVYP2JO";
const AGENT_1: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";
const RAIL_CCTP: &str = "CA7QYNF7SOWQ3GLR2BGMZEHXAVIRZA4KVWLTJJFC7MGXUA74P7UJUWDA";
const BASE_TS: u64 = 1_797_595_200; // 2026-12-18T12:00:00Z

struct IsolatedBackend {
    env: Env,
    treasury: Address,
    network_id: BytesN<32>,
    timestamp: u64,
    admins: Vec<Address>,
    operators: Vec<Address>,
    rails: Vec<Address>,
    epoch: BytesN<32>,
    current_version: u32,
    paused: bool,
    active_wasm: Option<BytesN<32>>,
    prev_wasm: Option<BytesN<32>>,
    wasm_updates: StdVec<[u8; 32]>,
    policies: BTreeMap<u32, Rules>,
    policy_hashes: BTreeMap<u32, BytesN<32>>,
    revoked: BTreeMap<u32, bool>,
    grants: BTreeMap<[u8; 32], StoredGrant>,
    approvals: BTreeMap<([u8; 32], String), u64>,
    holds: BTreeMap<[u8; 32], BoundIntent>,
    nonces: BTreeMap<[u8; 32], BytesN<32>>,
    outcomes: BTreeMap<[u8; 32], u32>,
    used: BTreeMap<(StdVec<u8>, u64), i128>,
    held: BTreeMap<StdVec<u8>, i128>,
    lifetime: BTreeMap<StdVec<u8>, i128>,
    funding_approvals: BTreeMap<([u8; 32], String), u64>,
    funding_used: BTreeMap<[u8; 32], bool>,
    authorized: BTreeSet<String>,
    mock_all_auths: bool,
    fail_rail: bool,
    rail_calls: StdVec<(Address, BytesN<32>)>,
    events: StdVec<&'static str>,
    rails_rev: u64,
    guardians: Option<Vec<Address>>,
    route_mask: u32,
    hold_rails: BTreeMap<[u8; 32], u64>,
    pending: Option<PendingPolicy>,
    cfg_seq: u64,
}

impl IsolatedBackend {
    fn new(env: Env, treasury: Address) -> Self {
        let network_id = env
            .crypto()
            .sha256(&Bytes::from_slice(&env, STELLAR_TESTNET_PASSPHRASE))
            .to_bytes();
        let admins = Vec::new(&env);
        let operators = Vec::new(&env);
        let rails = Vec::new(&env);
        let epoch = BytesN::from_array(&env, &[0u8; 32]);
        Self {
            env,
            treasury,
            network_id,
            timestamp: BASE_TS,
            admins,
            operators,
            rails,
            epoch,
            current_version: 0,
            paused: false,
            active_wasm: None,
            prev_wasm: None,
            wasm_updates: StdVec::new(),
            policies: BTreeMap::new(),
            policy_hashes: BTreeMap::new(),
            revoked: BTreeMap::new(),
            grants: BTreeMap::new(),
            approvals: BTreeMap::new(),
            holds: BTreeMap::new(),
            nonces: BTreeMap::new(),
            outcomes: BTreeMap::new(),
            used: BTreeMap::new(),
            held: BTreeMap::new(),
            lifetime: BTreeMap::new(),
            funding_approvals: BTreeMap::new(),
            funding_used: BTreeMap::new(),
            authorized: BTreeSet::new(),
            mock_all_auths: true,
            fail_rail: false,
            rail_calls: StdVec::new(),
            events: StdVec::new(),
            rails_rev: 0,
            guardians: None,
            route_mask: 0,
            hold_rails: BTreeMap::new(),
            pending: None,
            cfg_seq: 0,
        }
    }
}

fn bytes_to_std(b: &Bytes) -> StdVec<u8> {
    let mut out = StdVec::with_capacity(b.len() as usize);
    for byte in b.iter() {
        out.push(byte);
    }
    out
}

impl PolicyBackend for IsolatedBackend {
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
        if self.mock_all_auths || self.authorized.contains(&addr.to_string().to_string()) {
            Ok(())
        } else {
            Err(ContractError::Auth)
        }
    }
    fn check_resource_bounds(
        &self,
        _key_bytes_estimate: u32,
        _entry_bytes_estimate: u32,
    ) -> Result<(), ContractError> {
        Ok(())
    }
    fn extend_instance_ttl(&mut self) {}
    fn get_admins(&self) -> Result<Vec<Address>, ContractError> {
        Ok(self.admins.clone())
    }
    fn set_admins(&mut self, admins: &Vec<Address>) -> Result<(), ContractError> {
        self.admins = admins.clone();
        Ok(())
    }
    fn get_operators(&self) -> Result<Vec<Address>, ContractError> {
        Ok(self.operators.clone())
    }
    fn set_operators(&mut self, operators: &Vec<Address>) -> Result<(), ContractError> {
        self.operators = operators.clone();
        Ok(())
    }
    fn get_rails(&self) -> Result<Vec<Address>, ContractError> {
        Ok(self.rails.clone())
    }
    fn set_rails(&mut self, rails: &Vec<Address>) -> Result<(), ContractError> {
        self.rails = rails.clone();
        Ok(())
    }
    fn get_epoch(&self) -> Result<BytesN<32>, ContractError> {
        Ok(self.epoch.clone())
    }
    fn set_epoch(&mut self, epoch: &BytesN<32>) -> Result<(), ContractError> {
        self.epoch = epoch.clone();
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
        Ok(self.policies.contains_key(&version))
    }
    fn set_policy(&mut self, version: u32, rules: &Rules) -> Result<(), ContractError> {
        self.policies.insert(version, rules.clone());
        Ok(())
    }
    fn get_policy(&mut self, version: u32) -> Result<Option<Rules>, ContractError> {
        Ok(self.policies.get(&version).cloned())
    }
    fn peek_policy(&self, version: u32) -> Result<Option<Rules>, ContractError> {
        Ok(self.policies.get(&version).cloned())
    }
    fn set_policy_hash(&mut self, version: u32, hash: &BytesN<32>) -> Result<(), ContractError> {
        self.policy_hashes.insert(version, hash.clone());
        Ok(())
    }
    fn get_policy_hash(&mut self, version: u32) -> Result<Option<BytesN<32>>, ContractError> {
        Ok(self.policy_hashes.get(&version).cloned())
    }
    fn set_revoked(&mut self, version: u32, revoked: bool) -> Result<(), ContractError> {
        self.revoked.insert(version, revoked);
        Ok(())
    }
    fn is_revoked(&mut self, version: u32) -> Result<bool, ContractError> {
        Ok(self.revoked.get(&version).copied().unwrap_or(false))
    }
    fn has_grant(&mut self, grant_id: &BytesN<32>) -> Result<bool, ContractError> {
        Ok(self.grants.contains_key(&grant_id.to_array()))
    }
    fn set_grant(
        &mut self,
        grant_id: &BytesN<32>,
        stored: &StoredGrant,
    ) -> Result<(), ContractError> {
        self.grants.insert(grant_id.to_array(), stored.clone());
        Ok(())
    }
    fn get_grant(&mut self, grant_id: &BytesN<32>) -> Result<Option<StoredGrant>, ContractError> {
        Ok(self.grants.get(&grant_id.to_array()).cloned())
    }
    fn has_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<bool, ContractError> {
        Ok(self
            .approvals
            .contains_key(&(digest.to_array(), admin.to_string().to_string())))
    }
    fn set_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
        until: u64,
    ) -> Result<(), ContractError> {
        self.approvals
            .insert((digest.to_array(), admin.to_string().to_string()), until);
        Ok(())
    }
    fn get_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<Option<u64>, ContractError> {
        Ok(self
            .approvals
            .get(&(digest.to_array(), admin.to_string().to_string()))
            .copied())
    }
    fn set_hold(&mut self, digest: &BytesN<32>, intent: &BoundIntent) -> Result<(), ContractError> {
        self.holds.insert(digest.to_array(), intent.clone());
        Ok(())
    }
    fn get_hold(&mut self, digest: &BytesN<32>) -> Result<Option<BoundIntent>, ContractError> {
        Ok(self.holds.get(&digest.to_array()).cloned())
    }
    fn remove_hold(&mut self, digest: &BytesN<32>) -> Result<(), ContractError> {
        self.holds.remove(&digest.to_array());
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
        Ok(self.nonces.contains_key(&nonce.to_array()))
    }
    fn set_nonce(&mut self, nonce: &BytesN<32>, digest: &BytesN<32>) -> Result<(), ContractError> {
        self.nonces.insert(nonce.to_array(), digest.clone());
        Ok(())
    }
    fn extend_nonce_ttl(&mut self, _nonce: &BytesN<32>) -> Result<(), ContractError> {
        Ok(())
    }
    fn get_outcome(&mut self, digest: &BytesN<32>) -> Result<u32, ContractError> {
        Ok(self
            .outcomes
            .get(&digest.to_array())
            .copied()
            .unwrap_or(OUTCOME_ABSENT))
    }
    fn peek_outcome(&self, digest: &BytesN<32>) -> Result<u32, ContractError> {
        Ok(self
            .outcomes
            .get(&digest.to_array())
            .copied()
            .unwrap_or(OUTCOME_ABSENT))
    }
    fn set_outcome(&mut self, digest: &BytesN<32>, status: u32) -> Result<(), ContractError> {
        self.outcomes.insert(digest.to_array(), status);
        Ok(())
    }
    fn get_used(&mut self, asset: &Bytes, day: u64) -> Result<i128, ContractError> {
        Ok(self
            .used
            .get(&(bytes_to_std(asset), day))
            .copied()
            .unwrap_or(0))
    }
    fn peek_used(&self, asset: &Bytes, day: u64) -> Result<i128, ContractError> {
        Ok(self
            .used
            .get(&(bytes_to_std(asset), day))
            .copied()
            .unwrap_or(0))
    }
    fn get_held(&mut self, asset: &Bytes) -> Result<i128, ContractError> {
        Ok(self.held.get(&bytes_to_std(asset)).copied().unwrap_or(0))
    }
    fn peek_held(&self, asset: &Bytes) -> Result<i128, ContractError> {
        Ok(self.held.get(&bytes_to_std(asset)).copied().unwrap_or(0))
    }
    fn set_held(&mut self, asset: &Bytes, value: i128) -> Result<(), ContractError> {
        self.held.insert(bytes_to_std(asset), value);
        Ok(())
    }
    fn get_lifetime(&mut self, asset: &Bytes) -> Result<i128, ContractError> {
        Ok(self
            .lifetime
            .get(&bytes_to_std(asset))
            .copied()
            .unwrap_or(0))
    }
    fn peek_lifetime(&self, asset: &Bytes) -> Result<i128, ContractError> {
        Ok(self
            .lifetime
            .get(&bytes_to_std(asset))
            .copied()
            .unwrap_or(0))
    }
    fn has_funding_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<bool, ContractError> {
        Ok(self
            .funding_approvals
            .contains_key(&(digest.to_array(), admin.to_string().to_string())))
    }
    fn set_funding_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
        until: u64,
    ) -> Result<(), ContractError> {
        self.funding_approvals
            .insert((digest.to_array(), admin.to_string().to_string()), until);
        Ok(())
    }
    fn has_funding_used(&mut self, digest: &BytesN<32>) -> Result<bool, ContractError> {
        Ok(self
            .funding_used
            .get(&digest.to_array())
            .copied()
            .unwrap_or(false))
    }
    fn set_funding_used(&mut self, digest: &BytesN<32>, used: bool) -> Result<(), ContractError> {
        self.funding_used.insert(digest.to_array(), used);
        Ok(())
    }
    fn emit_initialized(&mut self, _epoch: BytesN<32>) {
        self.events.push("Initialized");
    }
    fn emit_activated(&mut self, _version: u32, _digest: BytesN<32>) {
        self.events.push("Activated");
    }
    fn emit_delegated(&mut self, _grant_id: BytesN<32>) {
        self.events.push("Delegated");
    }
    fn emit_approved(&mut self, _digest: BytesN<32>, _admin: Address, _until: u64) {
        self.events.push("Approved");
    }
    fn emit_funding_approved(&mut self, _digest: BytesN<32>, _admin: Address, _until: u64) {
        self.events.push("FundingApproved");
    }
    fn emit_held(&mut self, _digest: BytesN<32>, _gross: i128) {
        self.events.push("Held");
    }
    fn emit_voided(&mut self, _digest: BytesN<32>) {
        self.events.push("Voided");
    }
    fn emit_released(&mut self, _digest: BytesN<32>) {
        self.events.push("Released");
    }
    fn set_used(&mut self, asset: &Bytes, day: u64, value: i128) -> Result<(), ContractError> {
        self.used.insert((bytes_to_std(asset), day), value);
        Ok(())
    }
    fn set_lifetime(&mut self, asset: &Bytes, value: i128) -> Result<(), ContractError> {
        self.lifetime.insert(bytes_to_std(asset), value);
        Ok(())
    }
    fn dispatch_rail(
        &mut self,
        rail: &Address,
        _operator: &Address,
        intent: &BoundIntent,
    ) -> Result<(), ContractError> {
        if self.fail_rail {
            return Err(ContractError::Provider);
        }
        let digest = compute_intent_digest(&self.env, intent)?;
        self.rail_calls.push((rail.clone(), digest));
        Ok(())
    }
    fn emit_pause_changed(&mut self, _paused: bool) {
        self.events.push("PauseChanged");
    }
    fn emit_revoked(&mut self, _version: u32) {
        self.events.push("Revoked");
    }
    fn emit_removed(&mut self, _grant_id: BytesN<32>) {
        self.events.push("Removed");
    }
    fn emit_dispatched(&mut self, _digest: BytesN<32>, _route: u32, _gross: i128) {
        self.events.push("Dispatched");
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
    fn get_pending(&self) -> Result<Option<PendingPolicy>, ContractError> {
        Ok(self.pending.clone())
    }
    fn set_pending(&mut self, pending: Option<&PendingPolicy>) -> Result<(), ContractError> {
        self.pending = pending.cloned();
        Ok(())
    }
    fn cfg_seq(&self) -> Result<u64, ContractError> {
        Ok(self.cfg_seq)
    }
    fn bump_cfg_seq(&mut self) -> Result<(), ContractError> {
        self.cfg_seq += 1;
        Ok(())
    }
    fn emit_wasm_pinned(&mut self, _wasm_hash: BytesN<32>) {
        self.events.push("WasmPinned");
    }
    fn emit_upgraded(&mut self, _wasm_hash: BytesN<32>) {
        self.events.push("Upgraded");
    }
    fn emit_rolled_back(&mut self, _wasm_hash: BytesN<32>) {
        self.events.push("RolledBack");
    }
    fn emit_rails_updated(&mut self, _count: u32) {
        self.events.push("RailsUpdated");
    }
}

fn addr(env: &Env, s: &str) -> Address {
    Address::from_string(&SorobanString::from_str(env, s))
}

fn asset_bytes(env: &Env) -> Bytes {
    Bytes::from_slice(env, b"stellar:testnet/credit_alphanum4/USDC:GA1111")
}

fn dest_asset_bytes(env: &Env) -> Bytes {
    Bytes::from_slice(
        env,
        b"eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238",
    )
}

fn ben_bytes(env: &Env) -> Bytes {
    Bytes::from_slice(env, &[0x12u8; 20])
}

/// D-074: a loosening version goes through the queue, its delay and the config approval.
fn activate_loosened(backend: &mut IsolatedBackend, admin: &Address, version: u32, rules: Rules) {
    assert_eq!(
        exec_activate(backend, admin.clone(), version, rules.clone()),
        Err(ContractError::State)
    );
    exec_queue_policy(backend, admin.clone(), version, rules).unwrap();
    let pending = backend.pending.clone().unwrap();
    assert!(pending.loosening);
    let digest = cfg_digest_for(backend, CFG_ACTION_ACTIVATE_POLICY, &pending.digest).unwrap();
    exec_cfg_approve(backend, admin.clone(), digest, pending.not_before + 60).unwrap();
    let now = backend.timestamp;
    backend.timestamp = pending.not_before;
    exec_activate_pending(backend, admin.clone()).unwrap();
    // Rewind so the fixed intent deadlines below stay valid.
    backend.timestamp = now;
}

fn setup_harness() -> (
    Env,
    IsolatedBackend,
    Rules,
    Address,
    Address,
    Address,
    Address,
) {
    let env = Env::default();
    let treasury = addr(&env, TREASURY_ADDR);
    let admin1 = addr(&env, ADMIN_1);
    let admin2 = addr(&env, ADMIN_2);
    let op1 = addr(&env, OP_1);
    let agent1 = addr(&env, AGENT_1);
    let rail_cctp = addr(&env, RAIL_CCTP);

    let mut backend = IsolatedBackend::new(env.clone(), treasury);
    let admins = Vec::from_array(&env, [admin1.clone(), admin2.clone()]);
    let operators = Vec::from_array(&env, [op1.clone()]);
    let rails = Vec::from_array(&env, [rail_cctp]);
    let epoch = BytesN::from_array(&env, &[0x01u8; 32]);
    exec_constructor(&mut backend, admins, operators, epoch, rails).unwrap();

    let rules = Rules {
        start: BASE_TS - 100,
        end: BASE_TS + 5 * SECONDS_PER_DAY,
        asset: asset_bytes(&env),
        routes: Vec::from_array(&env, [ROUTE_CCTP_OUT]),
        beneficiaries: Vec::from_array(&env, [ben_bytes(&env)]),
        actions: Vec::from_array(&env, [ACTION_REFERENCE_DEPOSIT]),
        per_intent: 5_000_000,
        daily: 10_000_000,
        exposure: 20_000_000,
        fee_cap: 100_000,
        native_cap: 100_000,
        minimum: 100_000,
        threshold: 1,
        approvers: Vec::from_array(&env, [admin1.clone()]),
    };
    exec_activate(&mut backend, admin1.clone(), 1, rules.clone()).unwrap();

    (
        env.clone(),
        backend,
        rules,
        admin1,
        op1,
        agent1,
        addr(&env, RAIL_CCTP),
    )
}

fn sample_intent(
    backend: &IsolatedBackend,
    version: u32,
    proposer: Address,
    grant_id: BytesN<32>,
    gross: i128,
    nonce_byte: u8,
    deadline: u64,
) -> BoundIntent {
    let env = backend.env();
    let policy_hash = backend.policy_hashes.get(&version).unwrap().clone();
    BoundIntent {
        epoch: backend.epoch.clone(),
        org: BytesN::from_array(env, &[0x22u8; 16]),
        treasury: backend.current_contract_address(),
        network_hash: backend.network_id(),
        version,
        policy_hash,
        proposer,
        grant_id,
        route: ROUTE_CCTP_OUT,
        chain_id: SEPOLIA_CHAIN_ID,
        source_asset: asset_bytes(env),
        destination_asset: dest_asset_bytes(env),
        gross,
        beneficiary: BytesN::from_array(env, &[0x12u8; 20]),
        action: ACTION_REFERENCE_DEPOSIT,
        handler: BytesN::from_array(env, &[0x34u8; 20]),
        minimum: (gross / 10) - 10_000,
        fee_cap: 50_000,
        native_cap: 10_000,
        quote_hash: BytesN::from_array(env, &[nonce_byte; 32]),
        nonce: BytesN::from_array(env, &[nonce_byte; 32]),
        deadline,
    }
}

#[test]
fn t004_pause_revoke_grant_removal_and_midnight_block_stale_dispatch() {
    let (env, mut backend, rules, admin1, op1, agent1, _rail) = setup_harness();
    let day0 = BASE_TS / SECONDS_PER_DAY;
    let midnight = (day0 + 1) * SECONDS_PER_DAY;

    let grant_id = BytesN::from_array(&env, &[0x55u8; 32]);
    let grant = Grant {
        id: grant_id.clone(),
        agent: agent1.clone(),
        route: ROUTE_CCTP_OUT,
        asset: asset_bytes(&env),
        cap: 5_000_000,
        until: BASE_TS + 2 * SECONDS_PER_DAY,
    };
    exec_delegate(&mut backend, admin1.clone(), grant).unwrap();

    // Non-admin cannot pause; duplicate pause state rejected; paused blocks both reserve and dispatch.
    assert_eq!(
        exec_set_pause(&mut backend, op1.clone(), true),
        Err(ContractError::Auth)
    );
    exec_set_pause(&mut backend, admin1.clone(), true).unwrap();
    assert_eq!(
        exec_set_pause(&mut backend, admin1.clone(), true),
        Err(ContractError::State)
    );

    let intent1 = sample_intent(
        &backend,
        1,
        agent1.clone(),
        grant_id.clone(),
        2_000_000,
        0x11,
        midnight,
    );
    let d1 = compute_intent_digest(&env, &intent1).unwrap();
    assert_eq!(
        exec_approve(&mut backend, admin1.clone(), intent1.clone(), midnight),
        Err(ContractError::Paused)
    );
    exec_set_pause(&mut backend, admin1.clone(), false).unwrap();

    exec_approve(&mut backend, admin1.clone(), intent1.clone(), midnight).unwrap();
    exec_reserve(&mut backend, op1.clone(), intent1.clone()).unwrap();
    assert_eq!(backend.get_outcome(&d1).unwrap(), OUTCOME_HELD);

    // Pause blocks held dispatch, while unpausing restores recovery/dispatch.
    exec_set_pause(&mut backend, admin1.clone(), true).unwrap();
    assert_eq!(
        exec_dispatch(&mut backend, op1.clone(), intent1.clone()),
        Err(ContractError::Paused)
    );
    exec_set_pause(&mut backend, admin1.clone(), false).unwrap();

    // Revoking delegated grant after hold blocks stale agent dispatch, yet hold remains clean for expiry.
    exec_remove(&mut backend, admin1.clone(), grant_id.clone()).unwrap();
    assert_eq!(
        exec_remove(&mut backend, admin1.clone(), grant_id.clone()),
        Err(ContractError::State)
    );
    assert_eq!(
        exec_dispatch(&mut backend, op1.clone(), intent1),
        Err(ContractError::Approval)
    );

    backend.timestamp = midnight + 1;
    exec_expire(&mut backend, d1.clone()).unwrap();
    assert_eq!(backend.get_held(&asset_bytes(&env)).unwrap(), 0);

    // Crossing UTC midnight after holding a fresh operator intent blocks stale dispatch.
    let next_day_end = ((backend.timestamp / SECONDS_PER_DAY) + 1) * SECONDS_PER_DAY;
    let zero_grant = BytesN::from_array(&env, &[0u8; 32]);
    let intent2 = sample_intent(
        &backend,
        1,
        op1.clone(),
        zero_grant.clone(),
        3_000_000,
        0x12,
        next_day_end,
    );
    exec_approve(&mut backend, admin1.clone(), intent2.clone(), next_day_end).unwrap();
    exec_reserve(&mut backend, op1.clone(), intent2.clone()).unwrap();

    backend.timestamp = next_day_end + 5;
    assert_eq!(
        exec_dispatch(&mut backend, op1.clone(), intent2.clone()),
        Err(ContractError::Expired)
    );
    let d2 = compute_intent_digest(&env, &intent2).unwrap();
    exec_expire(&mut backend, d2).unwrap();

    // Version revocation blocks dispatch on stale policy version, while replacement carries over exposure.
    let day2_end = ((backend.timestamp / SECONDS_PER_DAY) + 1) * SECONDS_PER_DAY;
    let intent3 = sample_intent(
        &backend,
        1,
        op1.clone(),
        zero_grant.clone(),
        4_000_000,
        0x13,
        day2_end,
    );
    exec_approve(&mut backend, admin1.clone(), intent3.clone(), day2_end).unwrap();
    exec_reserve(&mut backend, op1.clone(), intent3.clone()).unwrap();
    exec_dispatch(&mut backend, op1.clone(), intent3).unwrap();
    assert_eq!(backend.get_lifetime(&asset_bytes(&env)).unwrap(), 4_000_000);

    let intent4 = sample_intent(
        &backend,
        1,
        op1.clone(),
        zero_grant,
        2_000_000,
        0x14,
        day2_end,
    );
    exec_approve(&mut backend, admin1.clone(), intent4.clone(), day2_end).unwrap();
    exec_reserve(&mut backend, op1.clone(), intent4.clone()).unwrap();
    exec_revoke(&mut backend, admin1.clone(), 1).unwrap();
    assert_eq!(
        exec_revoke(&mut backend, admin1.clone(), 1),
        Err(ContractError::State)
    );
    assert_eq!(
        exec_dispatch(&mut backend, op1.clone(), intent4),
        Err(ContractError::Version)
    );

    // Replacing a revoked policy, even with the same rules, goes through the queue.
    activate_loosened(&mut backend, &admin1, 2, rules);
    assert_eq!(backend.get_lifetime(&asset_bytes(&env)).unwrap(), 4_000_000);
}

#[test]
fn t005_dispatch_commits_atomically_prevents_replay_and_rolls_back_on_rail_error() {
    let (env, mut backend, _rules, admin1, op1, _agent1, rail) = setup_harness();
    let day = BASE_TS / SECONDS_PER_DAY;
    let deadline = (day + 1) * SECONDS_PER_DAY;
    let zero_grant = BytesN::from_array(&env, &[0u8; 32]);
    let asset = asset_bytes(&env);

    let intent = sample_intent(
        &backend,
        1,
        op1.clone(),
        zero_grant,
        2_500_000,
        0x21,
        deadline,
    );
    let digest = compute_intent_digest(&env, &intent).unwrap();

    exec_approve(&mut backend, admin1.clone(), intent.clone(), deadline).unwrap();
    exec_reserve(&mut backend, op1.clone(), intent.clone()).unwrap();
    assert_eq!(backend.get_held(&asset).unwrap(), 2_500_000);

    // Ambiguous / failed broadcast rolls back state cleanly with zero partial debit.
    backend.fail_rail = true;
    assert_eq!(
        exec_dispatch(&mut backend, op1.clone(), intent.clone()),
        Err(ContractError::Provider)
    );
    assert_eq!(backend.get_outcome(&digest).unwrap(), OUTCOME_HELD);
    assert_eq!(backend.get_held(&asset).unwrap(), 2_500_000);
    assert_eq!(backend.get_used(&asset, day).unwrap(), 0);
    assert_eq!(backend.get_lifetime(&asset).unwrap(), 0);
    assert!(backend.get_hold(&digest).unwrap().is_some());

    // Once provider recovers, retrying the same held intent commits exactly once.
    backend.fail_rail = false;
    exec_dispatch(&mut backend, op1.clone(), intent.clone()).unwrap();
    assert_eq!(backend.get_outcome(&digest).unwrap(), OUTCOME_DISPATCHED);
    assert_eq!(backend.get_held(&asset).unwrap(), 0);
    assert_eq!(backend.get_used(&asset, day).unwrap(), 2_500_000);
    assert_eq!(backend.get_lifetime(&asset).unwrap(), 2_500_000);
    assert!(backend.get_hold(&digest).unwrap().is_none());
    assert_eq!(backend.rail_calls, std::vec![(rail, digest.clone())]);

    // Repeating finalized dispatch or trying to re-reserve the same digest/nonce is blocked.
    assert_eq!(
        exec_dispatch(&mut backend, op1.clone(), intent.clone()),
        Err(ContractError::State)
    );
    assert_eq!(
        exec_reserve(&mut backend, op1, intent),
        Err(ContractError::Replay)
    );
    assert_eq!(backend.get_used(&asset, day).unwrap(), 2_500_000);
    assert_eq!(backend.get_lifetime(&asset).unwrap(), 2_500_000);
    assert_eq!(backend.events.last().copied(), Some("Dispatched"));
    assert_eq!(backend.approvals.len(), 1);
    let extra_intent = sample_intent(
        &backend,
        1,
        addr(&env, OP_1),
        BytesN::from_array(&env, &[0u8; 32]),
        2_000_000,
        0x22,
        deadline,
    );
    assert!(exec_approve(&mut backend, admin1, extra_intent, deadline).is_ok());
}

#[test]
fn t006_admin_gated_pin_upgrade_and_rollback() {
    let (env, mut backend, _rules, admin1, op1, agent1, _rail) = setup_harness();
    let wasm_v1 = BytesN::from_array(&env, &[0x11u8; 32]);
    let wasm_v2 = BytesN::from_array(&env, &[0x22u8; 32]);
    let zero_hash = BytesN::from_array(&env, &[0u8; 32]);

    assert_eq!(
        exec_pin_wasm(&mut backend, op1.clone(), wasm_v1.clone()),
        Err(ContractError::Auth)
    );
    assert_eq!(
        exec_upgrade(&mut backend, agent1.clone(), wasm_v2.clone()),
        Err(ContractError::Auth)
    );
    assert_eq!(exec_rollback(&mut backend, op1), Err(ContractError::Auth));
    assert_eq!(
        exec_pin_wasm(&mut backend, admin1.clone(), zero_hash.clone()),
        Err(ContractError::State)
    );
    assert_eq!(
        exec_rollback(&mut backend, admin1.clone()),
        Err(ContractError::State)
    );

    exec_pin_wasm(&mut backend, admin1.clone(), wasm_v1.clone()).unwrap();
    assert_eq!(backend.active_wasm.as_ref(), Some(&wasm_v1));
    assert_eq!(backend.prev_wasm, None);
    assert_eq!(backend.events.last().copied(), Some("WasmPinned"));
    assert_eq!(
        exec_pin_wasm(&mut backend, admin1.clone(), wasm_v1.clone()),
        Err(ContractError::State)
    );

    assert_eq!(
        exec_upgrade(&mut backend, admin1.clone(), zero_hash),
        Err(ContractError::State)
    );
    assert_eq!(
        exec_upgrade(&mut backend, admin1.clone(), wasm_v1.clone()),
        Err(ContractError::State)
    );

    // D-074: two admins must use the bound upgrade; only a single test admin upgrades directly.
    assert_eq!(
        exec_upgrade(&mut backend, admin1.clone(), wasm_v2.clone()),
        Err(ContractError::State)
    );
    assert!(backend.wasm_updates.is_empty());
    backend.admins = Vec::from_array(&env, [admin1.clone()]);
    exec_upgrade(&mut backend, admin1.clone(), wasm_v2.clone()).unwrap();
    assert_eq!(backend.active_wasm.as_ref(), Some(&wasm_v2));
    assert_eq!(backend.prev_wasm.as_ref(), Some(&wasm_v1));
    assert_eq!(backend.wasm_updates, std::vec![[0x22u8; 32]]);
    assert_eq!(backend.events.last().copied(), Some("Upgraded"));

    exec_rollback(&mut backend, admin1.clone()).unwrap();
    assert_eq!(backend.active_wasm.as_ref(), Some(&wasm_v1));
    assert_eq!(backend.prev_wasm, None);
    assert_eq!(backend.wasm_updates, std::vec![[0x22u8; 32], [0x11u8; 32]]);
    assert_eq!(backend.events.last().copied(), Some("RolledBack"));

    assert_eq!(
        exec_rollback(&mut backend, admin1),
        Err(ContractError::State)
    );
}

#[test]
fn t007_admin_set_rails_and_multi_rail_dispatch() {
    let (env, mut backend, mut rules, admin1, op1, agent1, rail_cctp) = setup_harness();
    let rail_oft = addr(
        &env,
        "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC",
    );
    let rail_its = addr(
        &env,
        "CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP",
    );

    assert_eq!(
        exec_set_rails(
            &mut backend,
            op1.clone(),
            Vec::from_array(
                &env,
                [rail_cctp.clone(), rail_oft.clone(), rail_its.clone()]
            ),
        ),
        Err(ContractError::Auth)
    );

    backend.mock_all_auths = false;
    assert_eq!(
        exec_set_rails(
            &mut backend,
            admin1.clone(),
            Vec::from_array(
                &env,
                [rail_cctp.clone(), rail_oft.clone(), rail_its.clone()]
            ),
        ),
        Err(ContractError::Auth)
    );
    backend.mock_all_auths = true;

    assert_eq!(
        exec_set_rails(
            &mut backend,
            admin1.clone(),
            Vec::from_array(&env, [rail_cctp.clone(), rail_cctp.clone()]),
        ),
        Err(ContractError::Route)
    );
    assert_eq!(
        exec_set_rails(
            &mut backend,
            admin1.clone(),
            Vec::from_array(&env, [rail_cctp.clone(), op1.clone()]),
        ),
        Err(ContractError::Auth)
    );
    let treasury_addr = backend.current_contract_address();
    assert_eq!(
        exec_set_rails(
            &mut backend,
            admin1.clone(),
            Vec::from_array(&env, [treasury_addr]),
        ),
        Err(ContractError::Route)
    );

    let updated = Vec::from_array(
        &env,
        [rail_cctp.clone(), rail_oft.clone(), rail_its.clone()],
    );
    exec_set_rails(&mut backend, admin1.clone(), updated.clone()).unwrap();
    assert_eq!(backend.rails, updated);
    assert_eq!(backend.events.last().copied(), Some("RailsUpdated"));
    assert_eq!(
        resolve_rail(&updated, ROUTE_CCTP_OUT),
        Ok(rail_cctp.clone())
    );
    assert_eq!(resolve_rail(&updated, ROUTE_OFT_OUT), Ok(rail_oft.clone()));
    assert_eq!(resolve_rail(&updated, ROUTE_ITS_OUT), Ok(rail_its.clone()));

    let orblz_asset = Bytes::from_slice(&env, b"runtime:ORBLZ:SAC");
    let orbax_asset = Bytes::from_slice(&env, b"runtime:ORBAX:ITS");

    // Version 2: LayerZero OFT outbound dispatch routes to rail_oft
    rules.asset = orblz_asset.clone();
    rules.routes = Vec::from_array(&env, [ROUTE_OFT_OUT]);
    rules.actions = Vec::from_array(&env, [ACTION_TRANSFER]);
    rules.fee_cap = 0;
    rules.native_cap = 5_000_000;
    rules.minimum = 100_000;
    activate_loosened(&mut backend, &admin1, 2, rules.clone());
    let oft_grant = BytesN::from_array(&env, &[0x44u8; 32]);
    exec_delegate(
        &mut backend,
        admin1.clone(),
        Grant {
            id: oft_grant.clone(),
            agent: agent1.clone(),
            route: ROUTE_OFT_OUT,
            asset: orblz_asset.clone(),
            cap: 5_000_000,
            until: BASE_TS + SECONDS_PER_DAY * 2,
        },
    )
    .unwrap();
    let mut oft_intent = sample_intent(
        &backend,
        2,
        agent1.clone(),
        oft_grant,
        1_000_000,
        0x45,
        BASE_TS + 3600,
    );
    oft_intent.route = ROUTE_OFT_OUT;
    oft_intent.source_asset = orblz_asset;
    oft_intent.destination_asset = Bytes::from_slice(&env, b"runtime:ORBLZ:OFT");
    oft_intent.action = ACTION_TRANSFER;
    oft_intent.handler = BytesN::from_array(&env, &[0u8; 20]);
    oft_intent.fee_cap = 0;
    oft_intent.native_cap = 2_000_000;
    oft_intent.minimum = 100_000;
    exec_approve(
        &mut backend,
        admin1.clone(),
        oft_intent.clone(),
        BASE_TS + 3600,
    )
    .unwrap();
    exec_reserve(&mut backend, op1.clone(), oft_intent.clone()).unwrap();
    exec_dispatch(&mut backend, op1.clone(), oft_intent).unwrap();
    assert_eq!(backend.rail_calls.last().unwrap().0, rail_oft);

    // Version 3: Axelar ITS outbound dispatch routes to rail_its
    rules.asset = orbax_asset.clone();
    rules.routes = Vec::from_array(&env, [ROUTE_ITS_OUT]);
    rules.fee_cap = 100_000;
    rules.minimum = 900_000;
    activate_loosened(&mut backend, &admin1, 3, rules);
    let its_grant = BytesN::from_array(&env, &[0x46u8; 32]);
    exec_delegate(
        &mut backend,
        admin1.clone(),
        Grant {
            id: its_grant.clone(),
            agent: agent1.clone(),
            route: ROUTE_ITS_OUT,
            asset: orbax_asset.clone(),
            cap: 5_000_000,
            until: BASE_TS + SECONDS_PER_DAY * 2,
        },
    )
    .unwrap();
    let mut its_intent = sample_intent(
        &backend,
        3,
        agent1,
        its_grant,
        1_000_000,
        0x47,
        BASE_TS + 3600,
    );
    its_intent.route = ROUTE_ITS_OUT;
    its_intent.source_asset = orbax_asset.clone();
    its_intent.destination_asset = orbax_asset;
    its_intent.action = ACTION_TRANSFER;
    its_intent.handler = BytesN::from_array(&env, &[0u8; 20]);
    its_intent.fee_cap = 0;
    its_intent.native_cap = 1_000_000;
    its_intent.minimum = 900_000;
    exec_approve(&mut backend, admin1, its_intent.clone(), BASE_TS + 3600).unwrap();
    exec_reserve(&mut backend, op1.clone(), its_intent.clone()).unwrap();
    exec_dispatch(&mut backend, op1, its_intent).unwrap();
    assert_eq!(backend.rail_calls.last().unwrap().0, rail_its);
}

fn a12_grant(env: &Env, agent: &Address, cap: i128, until: u64) -> (Grant, BytesN<32>) {
    let id = BytesN::from_array(env, &[0x66u8; 32]);
    let g = Grant {
        id: id.clone(),
        agent: agent.clone(),
        route: ROUTE_CCTP_OUT,
        asset: asset_bytes(env),
        cap,
        until,
    };
    (g, id)
}

#[test]
fn a12_agt09_grant_allowance_is_cumulative_one_winner_for_last_unit() {
    let (env, mut backend, _rules, admin1, op1, agent1, _rail) = setup_harness();
    let midnight = (BASE_TS / SECONDS_PER_DAY + 1) * SECONDS_PER_DAY;
    let (grant, gid) = a12_grant(&env, &agent1, 5_000_000, BASE_TS + 2 * SECONDS_PER_DAY);
    exec_delegate(&mut backend, admin1.clone(), grant).unwrap();

    let mk = |b: &IsolatedBackend, gross: i128, n: u8| {
        sample_intent(b, 1, agent1.clone(), gid.clone(), gross, n, midnight)
    };
    let a = mk(&backend, 3_000_000, 0x21);
    let b = mk(&backend, 3_000_000, 0x22);
    let c = mk(&backend, 2_000_000, 0x23);
    let d = mk(&backend, 1_100_000, 0x24);
    for i in [&a, &b, &c, &d] {
        exec_approve(&mut backend, admin1.clone(), i.clone(), midnight).unwrap();
    }
    let da = compute_intent_digest(&env, &a).unwrap();

    exec_reserve(&mut backend, op1.clone(), a.clone()).unwrap();
    // Loser of the race is denied by budget; no state, nonce or hold is consumed.
    assert_eq!(
        exec_reserve(&mut backend, op1.clone(), b.clone()),
        Err(ContractError::Budget)
    );
    // Winner retry reuses the hold: Replay, held amount unchanged.
    assert_eq!(
        exec_reserve(&mut backend, op1.clone(), a.clone()),
        Err(ContractError::Replay)
    );
    assert_eq!(backend.get_held(&asset_bytes(&env)).unwrap(), 3_000_000);
    // Exactly the cap fits; one atom more does not.
    exec_reserve(&mut backend, op1.clone(), c.clone()).unwrap();
    assert_eq!(
        exec_reserve(&mut backend, op1.clone(), d.clone()),
        Err(ContractError::Budget)
    );

    // Voiding the winner releases its allowance exactly once.
    exec_void(&mut backend, admin1.clone(), da.clone()).unwrap();
    assert_eq!(
        exec_void(&mut backend, admin1.clone(), da),
        Err(ContractError::State)
    );
    exec_reserve(&mut backend, op1.clone(), b).unwrap();
    assert_eq!(
        exec_reserve(&mut backend, op1.clone(), d),
        Err(ContractError::Budget)
    );

    // Dispatch keeps the allowance spent; expiry of a dispatched intent is impossible.
    exec_dispatch(&mut backend, op1.clone(), c.clone()).unwrap();
    let dc = compute_intent_digest(&env, &c).unwrap();
    assert_eq!(exec_expire(&mut backend, dc), Err(ContractError::State));
}

#[test]
fn a12_agt09_expire_releases_grant_allowance_exactly_once() {
    let (env, mut backend, _rules, admin1, op1, agent1, _rail) = setup_harness();
    let midnight = (BASE_TS / SECONDS_PER_DAY + 1) * SECONDS_PER_DAY;
    let (grant, gid) = a12_grant(&env, &agent1, 3_000_000, BASE_TS + 2 * SECONDS_PER_DAY);
    exec_delegate(&mut backend, admin1.clone(), grant).unwrap();
    let a = sample_intent(
        &backend,
        1,
        agent1.clone(),
        gid.clone(),
        3_000_000,
        0x31,
        midnight,
    );
    let b = sample_intent(
        &backend,
        1,
        agent1.clone(),
        gid.clone(),
        3_000_000,
        0x32,
        midnight,
    );
    exec_approve(&mut backend, admin1.clone(), a.clone(), midnight).unwrap();
    exec_approve(&mut backend, admin1.clone(), b.clone(), midnight).unwrap();
    exec_reserve(&mut backend, op1.clone(), a.clone()).unwrap();
    assert_eq!(
        exec_reserve(&mut backend, op1.clone(), b.clone()),
        Err(ContractError::Budget)
    );

    backend.timestamp = midnight + 1;
    let da = compute_intent_digest(&env, &a).unwrap();
    exec_expire(&mut backend, da.clone()).unwrap();
    assert_eq!(exec_expire(&mut backend, da), Err(ContractError::State));
    // Allowance came back once: not negative, not double-credited.
    assert_eq!(backend.get_held(&asset_bytes(&env)).unwrap(), 0);
    let b2 = sample_intent(
        &backend,
        1,
        agent1.clone(),
        gid.clone(),
        3_000_000,
        0x33,
        midnight + SECONDS_PER_DAY,
    );
    let b3 = sample_intent(
        &backend,
        1,
        agent1,
        gid,
        1_100_000,
        0x34,
        midnight + SECONDS_PER_DAY,
    );
    exec_approve(
        &mut backend,
        admin1.clone(),
        b2.clone(),
        midnight + SECONDS_PER_DAY,
    )
    .unwrap();
    exec_approve(&mut backend, admin1, b3.clone(), midnight + SECONDS_PER_DAY).unwrap();
    exec_reserve(&mut backend, op1.clone(), b2).unwrap();
    assert_eq!(
        exec_reserve(&mut backend, op1, b3),
        Err(ContractError::Budget)
    );
}

#[test]
fn a12_agt04_exact_expiry_and_revoke_refuse_reserve_and_dispatch() {
    let (env, mut backend, _rules, admin1, op1, agent1, _rail) = setup_harness();
    let until = BASE_TS + 600;
    let (grant, gid) = a12_grant(&env, &agent1, 5_000_000, until);
    exec_delegate(&mut backend, admin1.clone(), grant).unwrap();

    // Simulated and approved while valid; held; then exact expiry arrives.
    let a = sample_intent(
        &backend,
        1,
        agent1.clone(),
        gid.clone(),
        1_100_000,
        0x41,
        until,
    );
    exec_approve(&mut backend, admin1.clone(), a.clone(), until).unwrap();
    exec_reserve(&mut backend, op1.clone(), a.clone()).unwrap();
    backend.timestamp = until;
    assert_eq!(
        exec_dispatch(&mut backend, op1.clone(), a),
        Err(ContractError::Expired)
    );

    // Reserve at the exact expiry second is refused too.
    backend.timestamp = BASE_TS;
    let b = sample_intent(
        &backend,
        1,
        agent1.clone(),
        gid.clone(),
        1_100_000,
        0x42,
        until,
    );
    exec_approve(&mut backend, admin1.clone(), b.clone(), until).unwrap();
    backend.timestamp = until;
    assert_eq!(
        exec_reserve(&mut backend, op1.clone(), b),
        Err(ContractError::Expired)
    );

    // Revoke after proposal: reserve refused.
    backend.timestamp = BASE_TS;
    let (g2, gid2) = {
        let id = BytesN::from_array(&env, &[0x67u8; 32]);
        (
            Grant {
                id: id.clone(),
                agent: agent1.clone(),
                route: ROUTE_CCTP_OUT,
                asset: asset_bytes(&env),
                cap: 5_000_000,
                until: BASE_TS + SECONDS_PER_DAY,
            },
            id,
        )
    };
    exec_delegate(&mut backend, admin1.clone(), g2).unwrap();
    let c = sample_intent(
        &backend,
        1,
        agent1,
        gid2.clone(),
        1_100_000,
        0x43,
        BASE_TS + 3600,
    );
    exec_approve(&mut backend, admin1.clone(), c.clone(), BASE_TS + 3600).unwrap();
    exec_remove(&mut backend, admin1, gid2).unwrap();
    assert_eq!(
        exec_reserve(&mut backend, op1, c),
        Err(ContractError::Approval)
    );
}

#[test]
fn a12_legacy_hold_without_committed_amount_still_voids_and_expires() {
    let (env, mut backend, _rules, admin1, op1, agent1, _rail) = setup_harness();
    let midnight = (BASE_TS / SECONDS_PER_DAY + 1) * SECONDS_PER_DAY;
    let (grant, gid) = a12_grant(&env, &agent1, 5_000_000, BASE_TS + 2 * SECONDS_PER_DAY);
    exec_delegate(&mut backend, admin1.clone(), grant).unwrap();
    let a = sample_intent(
        &backend,
        1,
        agent1.clone(),
        gid.clone(),
        2_000_000,
        0x41,
        midnight,
    );
    let b = sample_intent(
        &backend,
        1,
        agent1.clone(),
        gid.clone(),
        2_000_000,
        0x42,
        midnight,
    );
    exec_approve(&mut backend, admin1.clone(), a.clone(), midnight).unwrap();
    exec_approve(&mut backend, admin1.clone(), b.clone(), midnight).unwrap();
    exec_reserve(&mut backend, op1.clone(), a.clone()).unwrap();
    exec_reserve(&mut backend, op1.clone(), b.clone()).unwrap();
    // Simulate holds made before cumulative accounting: nothing was committed.
    set_grant_committed(&mut backend, &gid, 0).unwrap();

    let da = compute_intent_digest(&env, &a).unwrap();
    let db = compute_intent_digest(&env, &b).unwrap();
    // Funds must never stay locked: void and expire both complete, no underflow abort.
    exec_void(&mut backend, admin1, da).unwrap();
    backend.timestamp = midnight + 1;
    exec_expire(&mut backend, db).unwrap();
    assert_eq!(backend.get_held(&asset_bytes(&env)).unwrap(), 0);
    assert_eq!(grant_committed(&mut backend, &gid).unwrap(), 0);
}
