use soroban_sdk::{
    auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation},
    contracterror, contractevent, contracttype, symbol_short,
    token::TokenClient,
    xdr::ToXdr,
    Address, Bytes, BytesN, Env, IntoVal, InvokeError, Symbol, TryFromVal, Val, Vec,
};

pub const MAX_ADMINS: u32 = 8;
pub const MAX_OPERATORS: u32 = 8;
pub const MAX_GUARDIANS: u32 = 4;
pub const MAX_LIST_ENTRIES: u32 = 8;
pub const MAX_ASSET_BYTES: u32 = 150;
pub const MAX_BENEFICIARY_BYTES: u32 = 64;

pub const SEPOLIA_CHAIN_ID: u64 = 11_155_111;
pub const SECONDS_PER_DAY: u64 = 86_400;

/// Maximum canonical atomic amount: 10^38 - 1.
pub const MAX_ATOMIC_I128: i128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;

/// Approximate Soroban ledgers per day (~5s ledger close) and 30d/90d TTL bounds.
pub const LEDGERS_PER_DAY: u32 = 17_280;
pub const TTL_THRESHOLD_LEDGERS: u32 = 30 * LEDGERS_PER_DAY;
pub const TTL_EXTEND_TO_LEDGERS: u32 = 90 * LEDGERS_PER_DAY;

/// Fail-closed resource ceilings equal to 80% of Soroban mainnet limits
/// (`soroban-sdk` `InvocationResourceLimits::mainnet`).
pub const MAINNET_INSTRUCTIONS_80: u64 = 480_000_000;
pub const MAINNET_MEM_BYTES_80: u64 = 33_554_432;
pub const MAINNET_DISK_READ_ENTRIES_80: u32 = 80;
pub const MAINNET_WRITE_ENTRIES_80: u32 = 40;
pub const MAINNET_DISK_READ_BYTES_80: u32 = 160_000;
pub const MAINNET_WRITE_BYTES_80: u32 = 105_676;
pub const MAINNET_EVENTS_BYTES_80: u32 = 13_107;
pub const MAINNET_KEY_BYTES_80: u32 = 200;
pub const MAINNET_ENTRY_BYTES_80: u32 = 52_428;

pub const OUTCOME_ABSENT: u32 = 0;
pub const OUTCOME_HELD: u32 = 1;
pub const OUTCOME_DISPATCHED: u32 = 2;
pub const OUTCOME_VOID: u32 = 3;

pub const ROUTE_CCTP_OUT: u32 = 1;
pub const ROUTE_CCTP_IN: u32 = 2;
pub const ROUTE_OFT_OUT: u32 = 3;
pub const ROUTE_ITS_OUT: u32 = 4;

pub const ACTION_TRANSFER: u32 = 0;
pub const ACTION_REFERENCE_DEPOSIT: u32 = 1;

const DOMAIN_INTENT: &[u8] = b"ORBITRA/INTENT/1\0";
const DOMAIN_INTENT_V2: &[u8] = b"ORBITRA/INTENT/2\0";
const DOMAIN_CFG: &[u8] = b"ORBITRA/CFG/1\0";
const DOMAIN_STATE: &[u8] = b"ORBITRA/STATE/1\0";
const DOMAIN_LEGS: &[u8] = b"ORBITRA/LEGS/1\0";
pub const MAX_LEGS: u32 = 5;
const DOMAIN_POLICY: &[u8] = b"ORBITRA/POLICY/1\0";

#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum ContractError {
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
    Leg = 17,
    Quote = 18,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rules {
    pub start: u64,
    pub end: u64,
    pub asset: Bytes,
    pub routes: Vec<u32>,
    pub beneficiaries: Vec<Bytes>,
    pub actions: Vec<u32>,
    pub per_intent: i128,
    pub daily: i128,
    pub exposure: i128,
    pub fee_cap: i128,
    pub native_cap: i128,
    pub minimum: i128,
    pub threshold: u32,
    pub approvers: Vec<Address>,
}

/// AUD-37: one optional rail contract per outbound route, so a rail can never move to another route
/// by its position in a list.
#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RailSlots {
    pub cctp: Option<Address>,
    pub oft: Option<Address>,
    pub its: Option<Address>,
}

impl RailSlots {
    /// The wired rail contracts, for the uniqueness and role-separation checks.
    pub fn wired(&self, env: &Env) -> Vec<Address> {
        let mut out = Vec::new(env);
        for rail in [&self.cctp, &self.oft, &self.its].into_iter().flatten() {
            out.push_back(rail.clone());
        }
        out
    }
}

/// GOV-02: a queued policy version. Loosening waits `LOOSEN_DELAY_SECS`; tightening is immediate
/// once the admin quorum signs. Any admin may veto, which blocks activation until cancelled.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingPolicy {
    pub version: u32,
    pub rules: Rules,
    pub digest: BytesN<32>,
    pub queued_at: u64,
    pub not_before: u64,
    pub loosening: bool,
    pub vetoed: bool,
}

pub const LOOSEN_DELAY_SECS: u64 = 86_400;

/// GOV-11/15: a shared budget pool. Members (department staff or sibling delegate agents) draw
/// from one cap; the pool sits under the policy exposure ceiling (sum of caps <= exposure).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PoolDef {
    pub id: BytesN<32>,
    pub cap: i128,
    pub members: Vec<Address>,
}

/// GOV-12: one dispatched spend inside the rolling 24h window.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollEntry {
    pub ts: u64,
    pub amount: i128,
}

pub const ROLL_WINDOW_SECS: u64 = 86_400;
pub const MAX_ROLL_ENTRIES: u32 = 128;

/// Sum of dispatched spends in the window (now - 86400, now]; the exact left boundary is excluded.
pub fn roll_sum(log: &Vec<RollEntry>, now: u64) -> Result<i128, ContractError> {
    let mut sum: i128 = 0;
    for e in log.iter() {
        if e.ts <= now && e.ts.saturating_add(ROLL_WINDOW_SECS) > now {
            sum = sum.checked_add(e.amount).ok_or(ContractError::Budget)?;
        }
    }
    Ok(sum)
}

/// GOV-14: one verified supplier identity and every typed payee address (alias) that pays it.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PayeeGroup {
    pub id: BytesN<32>,
    pub aliases: Vec<Bytes>,
}

/// Limits added on top of the frozen `Rules`. Every change needs the admin quorum. An amount of 0
/// switches that limit off.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Limits {
    /// GOV-14: lifetime committed amount (held plus dispatched) allowed per payee group.
    pub payee_cap: i128,
    pub groups: Vec<PayeeGroup>,
    /// GOV-16: once rolling 24h spend plus holds reaches this amount, `risk_quorum` approvals are
    /// needed instead of the policy threshold.
    pub risk_at: i128,
    pub risk_quorum: u32,
    /// GOV-13: calendar limits in UTC. Weeks start Monday 00:00, months on the 1st at 00:00.
    pub weekly: i128,
    pub monthly: i128,
}

/// GOV-18: a reviewed waiver of one soft rule for one intent digest.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuleException {
    pub rule: u32,
    pub until: u64,
    pub reviewers: Vec<Address>,
}

/// The only rules an exception may waive. Every other check is a hard ban.
pub const SOFT_WEEKLY: u32 = 1;
pub const SOFT_MONTHLY: u32 = 2;
pub const SOFT_PAYEE_CAP: u32 = 3;
pub const EXCEPTION_REVIEWERS: u32 = 2;

/// UTC day index of the Monday that starts this day's week (day 0 was a Thursday).
pub fn week_start_day(day: u64) -> u64 {
    day.saturating_sub((day + 3) % 7)
}

/// UTC day index of the first day of this day's month (proleptic Gregorian, days since 1970-01-01).
pub fn month_start_day(day: u64) -> u64 {
    let z = day + 719_468; // days since 0000-03-01
    let doe = z % 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let month = (5 * doy + 2) / 153; // March = 0
    let day_of_month = doy - (153 * month + 2) / 5; // 0-based
    day.saturating_sub(day_of_month)
}

pub const MAX_PAYEE_GROUPS: u32 = 16;
pub const MAX_PAYEE_ALIASES: u32 = 4;

pub const MAX_POOLS: u32 = 8;
pub const MAX_POOL_MEMBERS: u32 = 8;

/// True unless `new` is provably no wider than `old` on every axis. Mixed changes count as
/// loosening; anything not comparable (asset change) also fails closed to loosening.
pub fn rules_loosen(old: &Rules, new: &Rules) -> bool {
    fn superset<
        T: soroban_sdk::TryFromVal<Env, soroban_sdk::Val>
            + soroban_sdk::IntoVal<Env, soroban_sdk::Val>
            + Clone
            + PartialEq,
    >(
        old: &Vec<T>,
        new: &Vec<T>,
    ) -> bool {
        new.iter().any(|x| !old.contains(&x))
    }
    new.asset != old.asset
        || new.start < old.start
        || new.end > old.end
        || new.per_intent > old.per_intent
        || new.daily > old.daily
        || new.exposure > old.exposure
        || new.fee_cap > old.fee_cap
        || new.native_cap > old.native_cap
        || new.minimum < old.minimum
        || new.threshold < old.threshold
        || superset(&old.routes, &new.routes)
        || superset(&old.beneficiaries, &new.beneficiaries)
        || superset(&old.actions, &new.actions)
        || superset(&old.approvers, &new.approvers)
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Grant {
    pub id: BytesN<32>,
    pub agent: Address,
    pub route: u32,
    pub asset: Bytes,
    pub cap: i128,
    pub until: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredGrant {
    pub grant: Grant,
    pub revoked: bool,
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

/// One payee leg of an `ORBITRA/INTENT/2` intent (mirrors `orbitra_domain::IntentLeg`).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LegV2 {
    pub position: u32,
    pub payee_version_digest: BytesN<32>,
    pub network: Bytes,
    /// D-070 typed beneficiary: kind byte + payload (0x01 EVM 20 B, 0x02 Stellar 32 B).
    pub beneficiary: Bytes,
    /// 1 = fixed, 2 = bps.
    pub allocation_kind: u32,
    pub value: i128,
    pub minimum: i128,
    pub action: u32,
    pub adapter_version_hash: BytesN<32>,
}

/// The v2 tail of `ORBITRA/INTENT/2`; the v1 body stays in `BoundIntent`.
/// `source_scale`, `dest_scale`, `sponsor_bps`, `total_fee_bps` are range-checked to u8/u16.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntentV2Tail {
    pub policy_authority_epoch: u64,
    pub route_config_revision: u64,
    pub source_scale: u32,
    pub dest_scale: u32,
    pub vault_identity: BytesN<32>,
    pub adapter_code_hash: BytesN<32>,
    pub rule_snapshot: BytesN<32>,
    pub obligation_commitment: BytesN<32>,
    pub payee_version_digest: BytesN<32>,
    pub quote_valid_until: u64,
    pub max_quote_age: u64,
    pub provider_fee_ceiling: i128,
    pub requested_sponsor_fee: i128,
    pub sponsor_ceiling: i128,
    pub sponsor_bps: u32,
    pub total_fee_bps: u32,
    pub fee_payer_commitment: BytesN<32>,
    pub legs: Vec<LegV2>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApprovalKey {
    pub digest: BytesN<32>,
    pub admin: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetDayKey {
    pub asset: Bytes,
    pub day: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Admins,
    Operators,
    Epoch,
    Rails,
    Current,
    Paused,
    ActiveWasm,
    PrevWasm,
    Policy(u32),
    PolicyHash(u32),
    Revoked(u32),
    Grant(BytesN<32>),
    Approval(ApprovalKey),
    Hold(BytesN<32>),
    Nonce(BytesN<32>),
    Outcome(BytesN<32>),
    Used(AssetDayKey),
    Held(Bytes),
    Lifetime(Bytes),
    Funding(ApprovalKey),
    FundUsed(BytesN<32>),
    RailsRev,
    HoldRails(BytesN<32>),
    Guardians,
    RoutePause,
    HoldV2(BytesN<32>),
    CfgThreshold,
    CfgSeq,
    Pending,
    PausedAssets,
    AdminsVer,
    Pools,
    RollOn,
    RollLog,
    Limits,
    HoldCharges(BytesN<32>),
    Exception(BytesN<32>),
    HoldCount,
}

#[contractevent(topics = ["orb1", "Initialized"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Initialized {
    pub epoch: BytesN<32>,
}

#[contractevent(topics = ["orb1", "Activated"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Activated {
    pub version: u32,
    pub digest: BytesN<32>,
}

#[contractevent(topics = ["orb1", "Delegated"])]
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(non_snake_case)]
pub struct Delegated {
    pub grantId: BytesN<32>,
}

#[contractevent(topics = ["orb1", "Approved"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Approved {
    pub digest: BytesN<32>,
    pub admin: Address,
    pub until: u64,
}

#[contractevent(topics = ["orb1", "FundingApproved"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FundingApproved {
    pub digest: BytesN<32>,
    pub admin: Address,
    pub until: u64,
}

#[contractevent(topics = ["orb1", "Held"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Held {
    pub digest: BytesN<32>,
    pub gross: i128,
}

#[contractevent(topics = ["orb1", "Voided"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Voided {
    pub digest: BytesN<32>,
}

#[contractevent(topics = ["orb1", "Released"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Released {
    pub digest: BytesN<32>,
}

#[contractevent(topics = ["orb1", "PauseChanged"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PauseChanged {
    pub paused: bool,
}

#[contractevent(topics = ["orb1", "Revoked"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Revoked {
    pub version: u32,
}

#[contractevent(topics = ["orb1", "Removed"])]
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(non_snake_case)]
pub struct Removed {
    pub grantId: BytesN<32>,
}

#[contractevent(topics = ["orb1", "Dispatched"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Dispatched {
    pub digest: BytesN<32>,
    pub route: u32,
    pub gross: i128,
}

#[contractevent(topics = ["orb1", "WasmPinned"])]
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(non_snake_case)]
pub struct WasmPinned {
    pub wasmHash: BytesN<32>,
}

#[contractevent(topics = ["orb1", "Upgraded"])]
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(non_snake_case)]
pub struct Upgraded {
    pub wasmHash: BytesN<32>,
}

#[contractevent(topics = ["orb1", "RolledBack"])]
#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(non_snake_case)]
pub struct RolledBack {
    pub wasmHash: BytesN<32>,
}

#[contractevent(topics = ["orb1", "RailsUpdated"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RailsUpdated {
    pub count: u32,
}

#[contractevent(topics = ["orb1", "RoutePauseChanged"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoutePauseChanged {
    pub route: u32,
    pub paused: bool,
}

/// Abstracts Soroban host storage, ledger, auth, resource ceiling checks, and event emission
/// so contract logic runs identically on-chain and inside hostless unit harnesses.
pub trait PolicyBackend {
    fn env(&self) -> &Env;
    fn current_contract_address(&self) -> Address;
    fn ledger_timestamp(&self) -> u64;
    fn network_id(&self) -> BytesN<32>;
    fn require_auth(&mut self, addr: &Address) -> Result<(), ContractError>;
    fn check_resource_bounds(
        &self,
        key_bytes_estimate: u32,
        entry_bytes_estimate: u32,
    ) -> Result<(), ContractError>;
    fn extend_instance_ttl(&mut self);

    fn get_admins(&self) -> Result<Vec<Address>, ContractError>;
    fn set_admins(&mut self, admins: &Vec<Address>) -> Result<(), ContractError>;
    fn get_operators(&self) -> Result<Vec<Address>, ContractError>;
    fn set_operators(&mut self, operators: &Vec<Address>) -> Result<(), ContractError>;
    fn get_rails(&self) -> Result<RailSlots, ContractError>;
    fn set_rails(&mut self, rails: &RailSlots) -> Result<(), ContractError>;
    fn get_epoch(&self) -> Result<BytesN<32>, ContractError>;
    fn set_epoch(&mut self, epoch: &BytesN<32>) -> Result<(), ContractError>;
    fn get_current_version(&self) -> Result<u32, ContractError>;
    fn set_current_version(&mut self, version: u32) -> Result<(), ContractError>;
    fn is_paused(&self) -> Result<bool, ContractError>;
    fn set_paused(&mut self, paused: bool) -> Result<(), ContractError>;

    fn has_policy(&mut self, version: u32) -> Result<bool, ContractError>;
    fn set_policy(&mut self, version: u32, rules: &Rules) -> Result<(), ContractError>;
    fn get_policy(&mut self, version: u32) -> Result<Option<Rules>, ContractError>;
    fn peek_policy(&self, version: u32) -> Result<Option<Rules>, ContractError>;
    fn set_policy_hash(&mut self, version: u32, hash: &BytesN<32>) -> Result<(), ContractError>;
    fn get_policy_hash(&mut self, version: u32) -> Result<Option<BytesN<32>>, ContractError>;
    fn set_revoked(&mut self, version: u32, revoked: bool) -> Result<(), ContractError>;
    fn is_revoked(&mut self, version: u32) -> Result<bool, ContractError>;

    fn has_grant(&mut self, grant_id: &BytesN<32>) -> Result<bool, ContractError>;
    fn set_grant(
        &mut self,
        grant_id: &BytesN<32>,
        stored: &StoredGrant,
    ) -> Result<(), ContractError>;
    fn get_grant(&mut self, grant_id: &BytesN<32>) -> Result<Option<StoredGrant>, ContractError>;

    fn has_approval(&mut self, digest: &BytesN<32>, admin: &Address)
        -> Result<bool, ContractError>;
    fn set_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
        until: u64,
    ) -> Result<(), ContractError>;
    fn get_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<Option<u64>, ContractError>;

    fn set_hold(&mut self, digest: &BytesN<32>, intent: &BoundIntent) -> Result<(), ContractError>;
    fn get_hold(&mut self, digest: &BytesN<32>) -> Result<Option<BoundIntent>, ContractError>;
    fn remove_hold(&mut self, digest: &BytesN<32>) -> Result<(), ContractError>;
    /// Holds not yet dispatched or released; each will need a rolling-log slot.
    fn hold_count(&self) -> Result<u32, ContractError> {
        Ok(0)
    }

    // v2 tail bound to a hold. Defaults model a backend with no v2 support (legacy).
    fn set_hold_v2(
        &mut self,
        _digest: &BytesN<32>,
        _tail: &IntentV2Tail,
    ) -> Result<(), ContractError> {
        Err(ContractError::State)
    }
    fn get_hold_v2(&mut self, _digest: &BytesN<32>) -> Result<Option<IntentV2Tail>, ContractError> {
        Ok(None)
    }

    // GOV-09: rail code is bound by revision. Defaults model a backend with no rail revisions (legacy).
    fn rails_rev(&self) -> Result<u64, ContractError> {
        Ok(0)
    }
    fn bump_rails_rev(&mut self) -> Result<(), ContractError> {
        Err(ContractError::State) // mutators must be implemented: a silent no-op would hide GOV-09
    }
    fn get_hold_rails_rev(&mut self, _digest: &BytesN<32>) -> Result<Option<u64>, ContractError> {
        Ok(None)
    }
    fn set_hold_rails_rev(&mut self, _digest: &BytesN<32>, _rev: u64) -> Result<(), ContractError> {
        Err(ContractError::State)
    }

    // GOV-04/05: guardians may only pause one route. Defaults model a backend with no guardians and no route pauses (legacy).
    fn get_guardians(&self) -> Result<Vec<Address>, ContractError> {
        Ok(Vec::new(self.env()))
    }
    fn set_guardians(&mut self, _guardians: &Vec<Address>) -> Result<(), ContractError> {
        Err(ContractError::State)
    }
    fn route_pause_mask(&self) -> Result<u32, ContractError> {
        Ok(0)
    }
    fn set_route_pause_mask(&mut self, _mask: u32) -> Result<(), ContractError> {
        Err(ContractError::State)
    }
    fn emit_route_pause_changed(&mut self, _route: u32, _paused: bool) {}

    // GOV-12: rolling 24h spend log. Defaults model a backend with the window disabled.
    fn rolling_on(&self) -> Result<bool, ContractError> {
        Ok(false)
    }
    fn set_rolling_on(&mut self, _on: bool) -> Result<(), ContractError> {
        Err(ContractError::State)
    }
    fn get_roll_log(&self) -> Result<Vec<RollEntry>, ContractError> {
        Ok(Vec::new(self.env()))
    }
    fn set_roll_log(&mut self, _log: &Vec<RollEntry>) -> Result<(), ContractError> {
        Err(ContractError::State)
    }

    // GOV-11/15: shared pools. Defaults model a backend with none.
    fn get_pools(&self) -> Result<Vec<PoolDef>, ContractError> {
        Ok(Vec::new(self.env()))
    }
    fn set_pools(&mut self, _pools: &Vec<PoolDef>) -> Result<(), ContractError> {
        Err(ContractError::State)
    }

    // GOV-14: extra limits, and the pool and payee slots each hold was charged to. Defaults model a backend with none.
    fn get_limits(&self) -> Result<Option<Limits>, ContractError> {
        Ok(None)
    }
    fn set_limits(&mut self, _limits: &Limits) -> Result<(), ContractError> {
        Err(ContractError::State)
    }
    fn get_hold_charges(&mut self, _digest: &BytesN<32>) -> Result<Vec<Bytes>, ContractError> {
        Ok(Vec::new(self.env()))
    }
    fn set_hold_charges(
        &mut self,
        _digest: &BytesN<32>,
        _slots: &Vec<Bytes>,
    ) -> Result<(), ContractError> {
        Err(ContractError::State)
    }

    // GOV-18: reviewed exceptions. Defaults model a backend with none.
    fn get_exception(
        &mut self,
        _digest: &BytesN<32>,
    ) -> Result<Option<RuleException>, ContractError> {
        Ok(None)
    }
    fn set_exception(
        &mut self,
        _digest: &BytesN<32>,
        _exception: &RuleException,
    ) -> Result<(), ContractError> {
        Err(ContractError::State)
    }

    // GOV-08: monotonic effective version of the admin set. Default models a legacy backend.
    fn admins_version(&self) -> Result<u32, ContractError> {
        Ok(0)
    }
    fn bump_admins_version(&mut self) -> Result<(), ContractError> {
        Err(ContractError::State)
    }

    // GOV-06: per-asset pause by canonical identity. Defaults model a backend with none.
    fn get_paused_assets(&self) -> Result<Vec<Bytes>, ContractError> {
        Ok(Vec::new(self.env()))
    }
    fn set_paused_assets(&mut self, _assets: &Vec<Bytes>) -> Result<(), ContractError> {
        Err(ContractError::State)
    }

    // GOV-02: queued policy. Defaults model a legacy backend with no queue.
    fn get_pending(&self) -> Result<Option<PendingPolicy>, ContractError> {
        Ok(None)
    }
    fn set_pending(&mut self, _pending: Option<&PendingPolicy>) -> Result<(), ContractError> {
        Err(ContractError::State)
    }

    // GOV-01: admin quorum for critical config. Defaults model a legacy backend: threshold 1, no sequence.
    fn cfg_threshold(&self) -> Result<u32, ContractError> {
        Ok(1)
    }
    fn set_cfg_threshold(&mut self, _threshold: u32) -> Result<(), ContractError> {
        Err(ContractError::State)
    }
    fn cfg_seq(&self) -> Result<u64, ContractError> {
        Ok(0)
    }
    fn bump_cfg_seq(&mut self) -> Result<(), ContractError> {
        Err(ContractError::State)
    }

    fn has_nonce(&mut self, nonce: &BytesN<32>) -> Result<bool, ContractError>;
    fn set_nonce(&mut self, nonce: &BytesN<32>, digest: &BytesN<32>) -> Result<(), ContractError>;
    fn extend_nonce_ttl(&mut self, nonce: &BytesN<32>) -> Result<(), ContractError>;

    fn get_outcome(&mut self, digest: &BytesN<32>) -> Result<u32, ContractError>;
    fn peek_outcome(&self, digest: &BytesN<32>) -> Result<u32, ContractError>;
    fn set_outcome(&mut self, digest: &BytesN<32>, status: u32) -> Result<(), ContractError>;

    fn get_used(&mut self, asset: &Bytes, day: u64) -> Result<i128, ContractError>;
    fn peek_used(&self, asset: &Bytes, day: u64) -> Result<i128, ContractError>;
    fn get_held(&mut self, asset: &Bytes) -> Result<i128, ContractError>;
    fn peek_held(&self, asset: &Bytes) -> Result<i128, ContractError>;
    fn set_held(&mut self, asset: &Bytes, value: i128) -> Result<(), ContractError>;
    fn get_lifetime(&mut self, asset: &Bytes) -> Result<i128, ContractError>;
    fn peek_lifetime(&self, asset: &Bytes) -> Result<i128, ContractError>;

    fn has_funding_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<bool, ContractError>;
    fn set_funding_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
        until: u64,
    ) -> Result<(), ContractError>;
    fn has_funding_used(&mut self, digest: &BytesN<32>) -> Result<bool, ContractError>;
    fn set_funding_used(&mut self, digest: &BytesN<32>, used: bool) -> Result<(), ContractError>;

    fn emit_initialized(&mut self, epoch: BytesN<32>);
    fn emit_activated(&mut self, version: u32, digest: BytesN<32>);
    fn emit_delegated(&mut self, grant_id: BytesN<32>);
    fn emit_approved(&mut self, digest: BytesN<32>, admin: Address, until: u64);
    fn emit_funding_approved(&mut self, digest: BytesN<32>, admin: Address, until: u64);
    fn emit_held(&mut self, digest: BytesN<32>, gross: i128);
    fn emit_voided(&mut self, digest: BytesN<32>);
    fn emit_released(&mut self, digest: BytesN<32>);

    fn set_used(&mut self, asset: &Bytes, day: u64, value: i128) -> Result<(), ContractError>;
    fn set_lifetime(&mut self, asset: &Bytes, value: i128) -> Result<(), ContractError>;
    fn dispatch_rail(
        &mut self,
        rail: &Address,
        operator: &Address,
        intent: &BoundIntent,
    ) -> Result<(), ContractError>;

    fn emit_pause_changed(&mut self, paused: bool);
    fn emit_revoked(&mut self, version: u32);
    fn emit_removed(&mut self, grant_id: BytesN<32>);
    fn emit_dispatched(&mut self, digest: BytesN<32>, route: u32, gross: i128);

    fn get_active_wasm(&self) -> Result<Option<BytesN<32>>, ContractError>;
    fn set_active_wasm(&mut self, hash: &BytesN<32>) -> Result<(), ContractError>;
    fn get_prev_wasm(&self) -> Result<Option<BytesN<32>>, ContractError>;
    fn set_prev_wasm(&mut self, hash: Option<&BytesN<32>>) -> Result<(), ContractError>;
    fn update_contract_wasm(&mut self, hash: &BytesN<32>) -> Result<(), ContractError>;
    fn emit_wasm_pinned(&mut self, wasm_hash: BytesN<32>);
    fn emit_upgraded(&mut self, wasm_hash: BytesN<32>);
    fn emit_rolled_back(&mut self, wasm_hash: BytesN<32>);
    fn emit_rails_updated(&mut self, _count: u32) {}
}

/// Real Soroban `Env` backend used by all contract entrypoints in WASM and on-chain execution.
pub struct SorobanBackend<'a> {
    env: &'a Env,
}

impl<'a> SorobanBackend<'a> {
    pub fn new(env: &'a Env) -> Self {
        Self { env }
    }
}

impl<'a> PolicyBackend for SorobanBackend<'a> {
    fn env(&self) -> &Env {
        self.env
    }

    fn current_contract_address(&self) -> Address {
        self.env.current_contract_address()
    }

    fn ledger_timestamp(&self) -> u64 {
        self.env.ledger().timestamp()
    }

    fn network_id(&self) -> BytesN<32> {
        self.env.ledger().network_id()
    }

    fn require_auth(&mut self, addr: &Address) -> Result<(), ContractError> {
        addr.require_auth();
        Ok(())
    }

    fn check_resource_bounds(
        &self,
        key_bytes_estimate: u32,
        entry_bytes_estimate: u32,
    ) -> Result<(), ContractError> {
        if key_bytes_estimate > MAINNET_KEY_BYTES_80
            || entry_bytes_estimate > MAINNET_ENTRY_BYTES_80
        {
            return Err(ContractError::Resource);
        }
        Ok(())
    }

    fn extend_instance_ttl(&mut self) {
        extend_instance_ttl(self.env);
    }

    fn get_admins(&self) -> Result<Vec<Address>, ContractError> {
        Ok(get_admins(self.env))
    }

    fn set_admins(&mut self, admins: &Vec<Address>) -> Result<(), ContractError> {
        self.env.storage().instance().set(&DataKey::Admins, admins);
        Ok(())
    }

    fn get_operators(&self) -> Result<Vec<Address>, ContractError> {
        Ok(get_operators(self.env))
    }

    fn set_operators(&mut self, operators: &Vec<Address>) -> Result<(), ContractError> {
        self.env
            .storage()
            .instance()
            .set(&DataKey::Operators, operators);
        Ok(())
    }

    fn get_rails(&self) -> Result<RailSlots, ContractError> {
        Ok(get_rails(self.env))
    }

    fn set_rails(&mut self, rails: &RailSlots) -> Result<(), ContractError> {
        self.env.storage().instance().set(&DataKey::Rails, rails);
        Ok(())
    }

    fn get_epoch(&self) -> Result<BytesN<32>, ContractError> {
        Ok(get_epoch(self.env))
    }

    fn set_epoch(&mut self, epoch: &BytesN<32>) -> Result<(), ContractError> {
        self.env.storage().instance().set(&DataKey::Epoch, epoch);
        Ok(())
    }

    fn get_current_version(&self) -> Result<u32, ContractError> {
        Ok(get_current_version(self.env))
    }

    fn set_current_version(&mut self, version: u32) -> Result<(), ContractError> {
        self.env
            .storage()
            .instance()
            .set(&DataKey::Current, &version);
        Ok(())
    }

    fn is_paused(&self) -> Result<bool, ContractError> {
        Ok(is_paused(self.env))
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), ContractError> {
        self.env.storage().instance().set(&DataKey::Paused, &paused);
        Ok(())
    }

    fn has_policy(&mut self, version: u32) -> Result<bool, ContractError> {
        let key = DataKey::Policy(version);
        let exists = self.env.storage().persistent().has(&key);
        if exists {
            extend_persistent_ttl(self.env, &key);
        }
        Ok(exists)
    }

    fn set_policy(&mut self, version: u32, rules: &Rules) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::Policy(version), rules);
        Ok(())
    }

    fn get_policy(&mut self, version: u32) -> Result<Option<Rules>, ContractError> {
        Ok(get_policy(self.env, version))
    }

    fn peek_policy(&self, version: u32) -> Result<Option<Rules>, ContractError> {
        Ok(peek_policy(self.env, version))
    }

    fn set_policy_hash(&mut self, version: u32, hash: &BytesN<32>) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::PolicyHash(version), hash);
        Ok(())
    }

    fn get_policy_hash(&mut self, version: u32) -> Result<Option<BytesN<32>>, ContractError> {
        Ok(get_policy_hash(self.env, version))
    }

    fn set_revoked(&mut self, version: u32, revoked: bool) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::Revoked(version), &revoked);
        Ok(())
    }

    fn is_revoked(&mut self, version: u32) -> Result<bool, ContractError> {
        Ok(is_revoked(self.env, version))
    }

    fn has_grant(&mut self, grant_id: &BytesN<32>) -> Result<bool, ContractError> {
        let key = DataKey::Grant(grant_id.clone());
        let exists = self.env.storage().persistent().has(&key);
        if exists {
            extend_persistent_ttl(self.env, &key);
        }
        Ok(exists)
    }

    fn set_grant(
        &mut self,
        grant_id: &BytesN<32>,
        stored: &StoredGrant,
    ) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::Grant(grant_id.clone()), stored);
        Ok(())
    }

    fn get_grant(&mut self, grant_id: &BytesN<32>) -> Result<Option<StoredGrant>, ContractError> {
        Ok(get_grant(self.env, grant_id))
    }

    fn has_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<bool, ContractError> {
        let key = DataKey::Approval(ApprovalKey {
            digest: digest.clone(),
            admin: admin.clone(),
        });
        let exists = self.env.storage().persistent().has(&key);
        if exists {
            extend_persistent_ttl(self.env, &key);
        }
        Ok(exists)
    }

    fn set_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
        until: u64,
    ) -> Result<(), ContractError> {
        let key = DataKey::Approval(ApprovalKey {
            digest: digest.clone(),
            admin: admin.clone(),
        });
        set_persistent(self.env, &key, &until);
        Ok(())
    }

    fn get_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<Option<u64>, ContractError> {
        Ok(get_approval(self.env, digest, admin))
    }

    fn set_hold(&mut self, digest: &BytesN<32>, intent: &BoundIntent) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::Hold(digest.clone()), intent);
        let next = self.hold_count()?.saturating_add(1);
        self.env
            .storage()
            .instance()
            .set(&DataKey::HoldCount, &next);
        Ok(())
    }

    fn get_hold(&mut self, digest: &BytesN<32>) -> Result<Option<BoundIntent>, ContractError> {
        Ok(get_hold(self.env, digest))
    }

    fn remove_hold(&mut self, digest: &BytesN<32>) -> Result<(), ContractError> {
        self.env
            .storage()
            .persistent()
            .remove(&DataKey::Hold(digest.clone()));
        // shortcut: holds from before an upgrade were never counted, so this undercounts until
        // they clear (holds live under a day).
        let next = self.hold_count()?.saturating_sub(1);
        self.env
            .storage()
            .instance()
            .set(&DataKey::HoldCount, &next);
        Ok(())
    }

    fn set_hold_v2(
        &mut self,
        digest: &BytesN<32>,
        tail: &IntentV2Tail,
    ) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::HoldV2(digest.clone()), tail);
        Ok(())
    }

    fn get_hold_v2(&mut self, digest: &BytesN<32>) -> Result<Option<IntentV2Tail>, ContractError> {
        Ok(get_persistent::<IntentV2Tail>(
            self.env,
            &DataKey::HoldV2(digest.clone()),
        ))
    }

    fn rails_rev(&self) -> Result<u64, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::RailsRev)
            .unwrap_or(0))
    }

    fn bump_rails_rev(&mut self) -> Result<(), ContractError> {
        let next = self
            .rails_rev()?
            .checked_add(1)
            .ok_or(ContractError::State)?;
        self.env.storage().instance().set(&DataKey::RailsRev, &next);
        Ok(())
    }

    fn get_hold_rails_rev(&mut self, digest: &BytesN<32>) -> Result<Option<u64>, ContractError> {
        Ok(self
            .env
            .storage()
            .persistent()
            .get(&DataKey::HoldRails(digest.clone())))
    }

    fn set_hold_rails_rev(&mut self, digest: &BytesN<32>, rev: u64) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::HoldRails(digest.clone()), &rev);
        Ok(())
    }

    fn get_guardians(&self) -> Result<Vec<Address>, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::Guardians)
            .unwrap_or_else(|| Vec::new(self.env)))
    }

    fn set_guardians(&mut self, guardians: &Vec<Address>) -> Result<(), ContractError> {
        self.env
            .storage()
            .instance()
            .set(&DataKey::Guardians, guardians);
        Ok(())
    }

    fn rolling_on(&self) -> Result<bool, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::RollOn)
            .unwrap_or(true))
    }

    fn set_rolling_on(&mut self, on: bool) -> Result<(), ContractError> {
        self.env.storage().instance().set(&DataKey::RollOn, &on);
        Ok(())
    }

    fn get_roll_log(&self) -> Result<Vec<RollEntry>, ContractError> {
        // Absent after an upgrade: seed it, so spend from the last 24h is not forgotten.
        match self.env.storage().instance().get(&DataKey::RollLog) {
            Some(log) => Ok(log),
            None => crate::dispatch::seeded_roll_log(self),
        }
    }

    fn set_roll_log(&mut self, log: &Vec<RollEntry>) -> Result<(), ContractError> {
        self.env.storage().instance().set(&DataKey::RollLog, log);
        Ok(())
    }

    fn hold_count(&self) -> Result<u32, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::HoldCount)
            .unwrap_or(0))
    }

    fn get_pools(&self) -> Result<Vec<PoolDef>, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::Pools)
            .unwrap_or_else(|| Vec::new(self.env)))
    }

    fn set_pools(&mut self, pools: &Vec<PoolDef>) -> Result<(), ContractError> {
        self.env.storage().instance().set(&DataKey::Pools, pools);
        Ok(())
    }

    fn get_limits(&self) -> Result<Option<Limits>, ContractError> {
        Ok(self.env.storage().instance().get(&DataKey::Limits))
    }

    fn set_limits(&mut self, limits: &Limits) -> Result<(), ContractError> {
        self.env.storage().instance().set(&DataKey::Limits, limits);
        Ok(())
    }

    fn get_hold_charges(&mut self, digest: &BytesN<32>) -> Result<Vec<Bytes>, ContractError> {
        Ok(self
            .env
            .storage()
            .persistent()
            .get(&DataKey::HoldCharges(digest.clone()))
            .unwrap_or_else(|| Vec::new(self.env)))
    }

    fn set_hold_charges(
        &mut self,
        digest: &BytesN<32>,
        slots: &Vec<Bytes>,
    ) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::HoldCharges(digest.clone()), slots);
        Ok(())
    }

    fn get_exception(
        &mut self,
        digest: &BytesN<32>,
    ) -> Result<Option<RuleException>, ContractError> {
        let key = DataKey::Exception(digest.clone());
        Ok(self.env.storage().persistent().get(&key))
    }

    fn set_exception(
        &mut self,
        digest: &BytesN<32>,
        exception: &RuleException,
    ) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::Exception(digest.clone()), exception);
        Ok(())
    }

    fn admins_version(&self) -> Result<u32, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::AdminsVer)
            .unwrap_or(0))
    }

    fn bump_admins_version(&mut self) -> Result<(), ContractError> {
        let next = self
            .admins_version()?
            .checked_add(1)
            .ok_or(ContractError::State)?;
        self.env
            .storage()
            .instance()
            .set(&DataKey::AdminsVer, &next);
        Ok(())
    }

    fn get_paused_assets(&self) -> Result<Vec<Bytes>, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::PausedAssets)
            .unwrap_or_else(|| Vec::new(self.env)))
    }

    fn set_paused_assets(&mut self, assets: &Vec<Bytes>) -> Result<(), ContractError> {
        self.env
            .storage()
            .instance()
            .set(&DataKey::PausedAssets, assets);
        Ok(())
    }

    fn get_pending(&self) -> Result<Option<PendingPolicy>, ContractError> {
        Ok(self.env.storage().instance().get(&DataKey::Pending))
    }

    fn set_pending(&mut self, pending: Option<&PendingPolicy>) -> Result<(), ContractError> {
        match pending {
            Some(p) => self.env.storage().instance().set(&DataKey::Pending, p),
            None => self.env.storage().instance().remove(&DataKey::Pending),
        }
        Ok(())
    }

    fn cfg_threshold(&self) -> Result<u32, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::CfgThreshold)
            .unwrap_or(1))
    }

    fn set_cfg_threshold(&mut self, threshold: u32) -> Result<(), ContractError> {
        self.env
            .storage()
            .instance()
            .set(&DataKey::CfgThreshold, &threshold);
        Ok(())
    }

    fn cfg_seq(&self) -> Result<u64, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::CfgSeq)
            .unwrap_or(0))
    }

    fn bump_cfg_seq(&mut self) -> Result<(), ContractError> {
        let next = self.cfg_seq()?.checked_add(1).ok_or(ContractError::State)?;
        self.env.storage().instance().set(&DataKey::CfgSeq, &next);
        Ok(())
    }

    fn route_pause_mask(&self) -> Result<u32, ContractError> {
        Ok(self
            .env
            .storage()
            .instance()
            .get(&DataKey::RoutePause)
            .unwrap_or(0))
    }

    fn set_route_pause_mask(&mut self, mask: u32) -> Result<(), ContractError> {
        self.env
            .storage()
            .instance()
            .set(&DataKey::RoutePause, &mask);
        Ok(())
    }

    fn emit_route_pause_changed(&mut self, route: u32, paused: bool) {
        RoutePauseChanged { route, paused }.publish(self.env);
    }

    fn has_nonce(&mut self, nonce: &BytesN<32>) -> Result<bool, ContractError> {
        Ok(has_nonce(self.env, nonce))
    }

    fn set_nonce(&mut self, nonce: &BytesN<32>, digest: &BytesN<32>) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::Nonce(nonce.clone()), digest);
        Ok(())
    }

    fn extend_nonce_ttl(&mut self, nonce: &BytesN<32>) -> Result<(), ContractError> {
        extend_persistent_ttl(self.env, &DataKey::Nonce(nonce.clone()));
        Ok(())
    }

    fn get_outcome(&mut self, digest: &BytesN<32>) -> Result<u32, ContractError> {
        Ok(get_outcome(self.env, digest))
    }

    fn peek_outcome(&self, digest: &BytesN<32>) -> Result<u32, ContractError> {
        Ok(peek_outcome(self.env, digest))
    }

    fn set_outcome(&mut self, digest: &BytesN<32>, status: u32) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::Outcome(digest.clone()), &status);
        Ok(())
    }

    fn get_used(&mut self, asset: &Bytes, day: u64) -> Result<i128, ContractError> {
        Ok(get_used(self.env, asset, day))
    }

    fn peek_used(&self, asset: &Bytes, day: u64) -> Result<i128, ContractError> {
        Ok(peek_used(self.env, asset, day))
    }

    fn get_held(&mut self, asset: &Bytes) -> Result<i128, ContractError> {
        Ok(get_held(self.env, asset))
    }

    fn peek_held(&self, asset: &Bytes) -> Result<i128, ContractError> {
        Ok(peek_held(self.env, asset))
    }

    fn set_held(&mut self, asset: &Bytes, value: i128) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::Held(asset.clone()), &value);
        Ok(())
    }

    fn get_lifetime(&mut self, asset: &Bytes) -> Result<i128, ContractError> {
        Ok(get_lifetime(self.env, asset))
    }

    fn peek_lifetime(&self, asset: &Bytes) -> Result<i128, ContractError> {
        Ok(peek_lifetime(self.env, asset))
    }

    fn has_funding_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
    ) -> Result<bool, ContractError> {
        Ok(has_funding_approval(self.env, digest, admin))
    }

    fn set_funding_approval(
        &mut self,
        digest: &BytesN<32>,
        admin: &Address,
        until: u64,
    ) -> Result<(), ContractError> {
        let key = DataKey::Funding(ApprovalKey {
            digest: digest.clone(),
            admin: admin.clone(),
        });
        set_persistent(self.env, &key, &until);
        Ok(())
    }

    fn has_funding_used(&mut self, digest: &BytesN<32>) -> Result<bool, ContractError> {
        Ok(has_funding_used(self.env, digest))
    }

    fn set_funding_used(&mut self, digest: &BytesN<32>, used: bool) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::FundUsed(digest.clone()), &used);
        Ok(())
    }

    fn emit_initialized(&mut self, epoch: BytesN<32>) {
        Initialized { epoch }.publish(self.env);
    }

    fn emit_activated(&mut self, version: u32, digest: BytesN<32>) {
        Activated { version, digest }.publish(self.env);
    }

    fn emit_delegated(&mut self, grant_id: BytesN<32>) {
        Delegated { grantId: grant_id }.publish(self.env);
    }

    fn emit_approved(&mut self, digest: BytesN<32>, admin: Address, until: u64) {
        Approved {
            digest,
            admin,
            until,
        }
        .publish(self.env);
    }

    fn emit_funding_approved(&mut self, digest: BytesN<32>, admin: Address, until: u64) {
        FundingApproved {
            digest,
            admin,
            until,
        }
        .publish(self.env);
    }

    fn emit_held(&mut self, digest: BytesN<32>, gross: i128) {
        Held { digest, gross }.publish(self.env);
    }

    fn emit_voided(&mut self, digest: BytesN<32>) {
        Voided { digest }.publish(self.env);
    }

    fn emit_released(&mut self, digest: BytesN<32>) {
        Released { digest }.publish(self.env);
    }

    fn set_used(&mut self, asset: &Bytes, day: u64, value: i128) -> Result<(), ContractError> {
        let key = DataKey::Used(AssetDayKey {
            asset: asset.clone(),
            day,
        });
        set_persistent(self.env, &key, &value);
        Ok(())
    }

    fn set_lifetime(&mut self, asset: &Bytes, value: i128) -> Result<(), ContractError> {
        set_persistent(self.env, &DataKey::Lifetime(asset.clone()), &value);
        Ok(())
    }

    fn dispatch_rail(
        &mut self,
        rail: &Address,
        operator: &Address,
        intent: &BoundIntent,
    ) -> Result<(), ContractError> {
        let treasury = self.current_contract_address();
        let mut args: Vec<Val> = Vec::new(self.env);
        let mut cctp_cleanup: Option<(Address, Address, u32)> = None;
        let token_balance_check: (Address, i128);
        let method_name = match intent.route {
            ROUTE_CCTP_OUT => {
                let (token, provider, live_until, pre_bal) =
                    prepare_cctp_burn_auth(self.env, &treasury, rail, intent)?;
                token_balance_check = (token.clone(), pre_bal);
                cctp_cleanup = Some((token, provider, live_until));
                args.push_back(treasury.clone().into_val(self.env));
                args.push_back(intent.clone().into_val(self.env));
                "burn"
            }
            ROUTE_OFT_OUT => {
                token_balance_check =
                    prepare_rail_token_transfer_auth(self.env, &treasury, rail, intent)?;
                args.push_back(treasury.clone().into_val(self.env));
                args.push_back(intent.clone().into_val(self.env));
                args.push_back(operator.clone().into_val(self.env));
                "send_oft"
            }
            ROUTE_ITS_OUT => {
                token_balance_check =
                    prepare_rail_token_transfer_auth(self.env, &treasury, rail, intent)?;
                args.push_back(treasury.clone().into_val(self.env));
                args.push_back(intent.clone().into_val(self.env));
                args.push_back(operator.clone().into_val(self.env));
                "send_its"
            }
            _ => return Err(ContractError::Route),
        };
        match self.env.try_invoke_contract::<Val, InvokeError>(
            rail,
            &Symbol::new(self.env, method_name),
            args,
        ) {
            Ok(Ok(_)) => {
                if let Some((token, provider, live_until)) = cctp_cleanup {
                    invoke_token_approve(self.env, &token, &treasury, &provider, 0, live_until)?;
                }
                let (token, pre_bal) = token_balance_check;
                let post_bal = TokenClient::new(self.env, &token).balance(&treasury);
                let expected = pre_bal
                    .checked_sub(intent.gross)
                    .ok_or(ContractError::Provider)?;
                if post_bal != expected {
                    return Err(ContractError::Provider);
                }
                Ok(())
            }
            _ => {
                if let Some((token, provider, live_until)) = cctp_cleanup {
                    let _ =
                        invoke_token_approve(self.env, &token, &treasury, &provider, 0, live_until);
                }
                Err(ContractError::Provider)
            }
        }
    }

    fn emit_pause_changed(&mut self, paused: bool) {
        PauseChanged { paused }.publish(self.env);
    }

    fn emit_revoked(&mut self, version: u32) {
        Revoked { version }.publish(self.env);
    }

    fn emit_removed(&mut self, grant_id: BytesN<32>) {
        Removed { grantId: grant_id }.publish(self.env);
    }

    fn emit_dispatched(&mut self, digest: BytesN<32>, route: u32, gross: i128) {
        Dispatched {
            digest,
            route,
            gross,
        }
        .publish(self.env);
    }

    fn get_active_wasm(&self) -> Result<Option<BytesN<32>>, ContractError> {
        Ok(get_active_wasm(self.env))
    }

    fn set_active_wasm(&mut self, hash: &BytesN<32>) -> Result<(), ContractError> {
        self.env
            .storage()
            .instance()
            .set(&DataKey::ActiveWasm, hash);
        Ok(())
    }

    fn get_prev_wasm(&self) -> Result<Option<BytesN<32>>, ContractError> {
        Ok(get_prev_wasm(self.env))
    }

    fn set_prev_wasm(&mut self, hash: Option<&BytesN<32>>) -> Result<(), ContractError> {
        match hash {
            Some(h) => self.env.storage().instance().set(&DataKey::PrevWasm, h),
            None => self.env.storage().instance().remove(&DataKey::PrevWasm),
        }
        Ok(())
    }

    fn update_contract_wasm(&mut self, hash: &BytesN<32>) -> Result<(), ContractError> {
        self.env
            .deployer()
            .update_current_contract_wasm(hash.clone());
        Ok(())
    }

    fn emit_wasm_pinned(&mut self, wasm_hash: BytesN<32>) {
        WasmPinned {
            wasmHash: wasm_hash,
        }
        .publish(self.env);
    }

    fn emit_upgraded(&mut self, wasm_hash: BytesN<32>) {
        Upgraded {
            wasmHash: wasm_hash,
        }
        .publish(self.env);
    }

    fn emit_rolled_back(&mut self, wasm_hash: BytesN<32>) {
        RolledBack {
            wasmHash: wasm_hash,
        }
        .publish(self.env);
    }

    fn emit_rails_updated(&mut self, count: u32) {
        RailsUpdated { count }.publish(self.env);
    }
}

pub fn ttl_bounds(env: &Env) -> (u32, u32) {
    let max_ttl = env.storage().max_ttl();
    let extend_to = TTL_EXTEND_TO_LEDGERS.min(max_ttl);
    let threshold = TTL_THRESHOLD_LEDGERS.min(extend_to);
    (threshold, extend_to)
}

pub fn extend_instance_ttl(env: &Env) {
    let (threshold, extend_to) = ttl_bounds(env);
    if extend_to > 0 {
        env.storage().instance().extend_ttl(threshold, extend_to);
    }
}

pub fn extend_persistent_ttl(env: &Env, key: &DataKey) {
    let (threshold, extend_to) = ttl_bounds(env);
    if extend_to > 0 && env.storage().persistent().has(key) {
        env.storage()
            .persistent()
            .extend_ttl(key, threshold, extend_to);
    }
}

pub fn set_persistent<V: soroban_sdk::IntoVal<Env, soroban_sdk::Val>>(
    env: &Env,
    key: &DataKey,
    val: &V,
) {
    env.storage().persistent().set(key, val);
    extend_persistent_ttl(env, key);
}

pub fn peek_persistent<V: soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>(
    env: &Env,
    key: &DataKey,
) -> Option<V>
where
    V::Error: core::fmt::Debug,
{
    env.storage().persistent().get::<DataKey, V>(key)
}

pub fn get_persistent<V: soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>(
    env: &Env,
    key: &DataKey,
) -> Option<V>
where
    V::Error: core::fmt::Debug,
{
    let val = peek_persistent::<V>(env, key);
    if val.is_some() {
        extend_persistent_ttl(env, key);
    }
    val
}

pub fn get_admins(env: &Env) -> Vec<Address> {
    env.storage()
        .instance()
        .get(&DataKey::Admins)
        .unwrap_or_else(|| Vec::new(env))
}

pub fn get_operators(env: &Env) -> Vec<Address> {
    env.storage()
        .instance()
        .get(&DataKey::Operators)
        .unwrap_or_else(|| Vec::new(env))
}

pub fn get_rails(env: &Env) -> RailSlots {
    // A pre-upgrade `Vec<Address>` reads as unwired: dispatch fails closed, admin recovery still works.
    env.storage()
        .instance()
        .get::<_, Val>(&DataKey::Rails)
        .and_then(|v| RailSlots::try_from_val(env, &v).ok())
        .unwrap_or_default()
}

pub fn get_epoch(env: &Env) -> BytesN<32> {
    env.storage()
        .instance()
        .get(&DataKey::Epoch)
        .unwrap_or_else(|| BytesN::from_array(env, &[0u8; 32]))
}

pub fn get_current_version(env: &Env) -> u32 {
    env.storage().instance().get(&DataKey::Current).unwrap_or(0)
}

pub fn is_paused(env: &Env) -> bool {
    env.storage()
        .instance()
        .get(&DataKey::Paused)
        .unwrap_or(false)
}

pub fn get_active_wasm(env: &Env) -> Option<BytesN<32>> {
    env.storage().instance().get(&DataKey::ActiveWasm)
}

pub fn get_prev_wasm(env: &Env) -> Option<BytesN<32>> {
    env.storage().instance().get(&DataKey::PrevWasm)
}

pub fn is_admin(env: &Env, addr: &Address) -> bool {
    get_admins(env).contains(addr)
}

pub fn is_operator(env: &Env, addr: &Address) -> bool {
    get_operators(env).contains(addr)
}

pub fn is_revoked(env: &Env, version: u32) -> bool {
    get_persistent::<bool>(env, &DataKey::Revoked(version)).unwrap_or(false)
}

pub fn get_policy(env: &Env, version: u32) -> Option<Rules> {
    get_persistent::<Rules>(env, &DataKey::Policy(version))
}

pub fn peek_policy(env: &Env, version: u32) -> Option<Rules> {
    peek_persistent::<Rules>(env, &DataKey::Policy(version))
}

pub fn peek_outcome(env: &Env, digest: &BytesN<32>) -> u32 {
    peek_persistent::<u32>(env, &DataKey::Outcome(digest.clone())).unwrap_or(OUTCOME_ABSENT)
}

pub fn peek_used(env: &Env, asset: &Bytes, day: u64) -> i128 {
    let key = DataKey::Used(AssetDayKey {
        asset: asset.clone(),
        day,
    });
    peek_persistent::<i128>(env, &key).unwrap_or(0)
}

pub fn peek_held(env: &Env, asset: &Bytes) -> i128 {
    peek_persistent::<i128>(env, &DataKey::Held(asset.clone())).unwrap_or(0)
}

pub fn peek_lifetime(env: &Env, asset: &Bytes) -> i128 {
    peek_persistent::<i128>(env, &DataKey::Lifetime(asset.clone())).unwrap_or(0)
}

pub fn get_policy_hash(env: &Env, version: u32) -> Option<BytesN<32>> {
    get_persistent::<BytesN<32>>(env, &DataKey::PolicyHash(version))
}

pub fn get_grant(env: &Env, grant_id: &BytesN<32>) -> Option<StoredGrant> {
    get_persistent::<StoredGrant>(env, &DataKey::Grant(grant_id.clone()))
}

pub fn get_approval(env: &Env, digest: &BytesN<32>, admin: &Address) -> Option<u64> {
    let key = DataKey::Approval(ApprovalKey {
        digest: digest.clone(),
        admin: admin.clone(),
    });
    get_persistent::<u64>(env, &key)
}

pub fn get_hold(env: &Env, digest: &BytesN<32>) -> Option<BoundIntent> {
    get_persistent::<BoundIntent>(env, &DataKey::Hold(digest.clone()))
}

pub fn has_nonce(env: &Env, nonce: &BytesN<32>) -> bool {
    let key = DataKey::Nonce(nonce.clone());
    let exists = env.storage().persistent().has(&key);
    if exists {
        extend_persistent_ttl(env, &key);
    }
    exists
}

pub fn get_outcome(env: &Env, digest: &BytesN<32>) -> u32 {
    get_persistent::<u32>(env, &DataKey::Outcome(digest.clone())).unwrap_or(OUTCOME_ABSENT)
}

pub fn get_used(env: &Env, asset: &Bytes, day: u64) -> i128 {
    let key = DataKey::Used(AssetDayKey {
        asset: asset.clone(),
        day,
    });
    get_persistent::<i128>(env, &key).unwrap_or(0)
}

pub fn get_held(env: &Env, asset: &Bytes) -> i128 {
    get_persistent::<i128>(env, &DataKey::Held(asset.clone())).unwrap_or(0)
}

pub fn get_lifetime(env: &Env, asset: &Bytes) -> i128 {
    get_persistent::<i128>(env, &DataKey::Lifetime(asset.clone())).unwrap_or(0)
}

pub fn has_funding_approval(env: &Env, digest: &BytesN<32>, admin: &Address) -> bool {
    let key = DataKey::Funding(ApprovalKey {
        digest: digest.clone(),
        admin: admin.clone(),
    });
    let exists = env.storage().persistent().has(&key);
    if exists {
        extend_persistent_ttl(env, &key);
    }
    exists
}

pub fn has_funding_used(env: &Env, digest: &BytesN<32>) -> bool {
    let key = DataKey::FundUsed(digest.clone());
    let exists = env.storage().persistent().has(&key);
    if exists {
        extend_persistent_ttl(env, &key);
    }
    exists
}

pub fn is_zero_b32(b: &BytesN<32>) -> bool {
    b.to_array() == [0u8; 32]
}

pub fn is_zero_b20(b: &BytesN<20>) -> bool {
    b.to_array() == [0u8; 20]
}

pub fn address_strkey_bytes(addr: &Address) -> Bytes {
    let s = addr.to_string();
    let len = s.len() as usize;
    if len <= 128 {
        let mut buf = [0u8; 128];
        s.copy_into_slice(&mut buf[..len]);
        Bytes::from_slice(addr.env(), &buf[..len])
    } else {
        (&s).into()
    }
}

pub fn push_address(buf: &mut Bytes, addr: &Address) {
    let str_bytes = address_strkey_bytes(addr);
    buf.extend_from_array(&str_bytes.len().to_be_bytes());
    buf.append(&str_bytes);
}

pub fn push_len_bytes(buf: &mut Bytes, b: &Bytes) {
    buf.extend_from_array(&b.len().to_be_bytes());
    buf.append(b);
}

pub fn compute_policy_digest(
    env: &Env,
    epoch: &BytesN<32>,
    treasury: &Address,
    version: u32,
    rules: &Rules,
) -> BytesN<32> {
    let mut buf = Bytes::new(env);
    buf.extend_from_slice(DOMAIN_POLICY);
    buf.extend_from_array(&epoch.to_array());
    push_address(&mut buf, treasury);
    buf.extend_from_array(&version.to_be_bytes());
    buf.extend_from_array(&rules.start.to_be_bytes());
    buf.extend_from_array(&rules.end.to_be_bytes());
    push_len_bytes(&mut buf, &rules.asset);

    buf.extend_from_array(&rules.routes.len().to_be_bytes());
    for route in rules.routes.iter() {
        buf.extend_from_array(&route.to_be_bytes());
    }

    buf.extend_from_array(&rules.beneficiaries.len().to_be_bytes());
    for ben in rules.beneficiaries.iter() {
        push_len_bytes(&mut buf, &ben);
    }

    buf.extend_from_array(&rules.actions.len().to_be_bytes());
    for action in rules.actions.iter() {
        buf.extend_from_array(&action.to_be_bytes());
    }

    buf.extend_from_array(&rules.per_intent.to_be_bytes());
    buf.extend_from_array(&rules.daily.to_be_bytes());
    buf.extend_from_array(&rules.exposure.to_be_bytes());
    buf.extend_from_array(&rules.fee_cap.to_be_bytes());
    buf.extend_from_array(&rules.native_cap.to_be_bytes());
    buf.extend_from_array(&rules.minimum.to_be_bytes());
    buf.extend_from_array(&rules.threshold.to_be_bytes());

    buf.extend_from_array(&rules.approvers.len().to_be_bytes());
    for approver in rules.approvers.iter() {
        push_address(&mut buf, &approver);
    }

    env.crypto().sha256(&buf).to_bytes()
}

pub fn compute_intent_digest(env: &Env, intent: &BoundIntent) -> Result<BytesN<32>, ContractError> {
    if intent.gross <= 0
        || intent.gross > MAX_ATOMIC_I128
        || intent.minimum < 0
        || intent.minimum > MAX_ATOMIC_I128
        || intent.fee_cap < 0
        || intent.fee_cap > MAX_ATOMIC_I128
        || intent.native_cap < 0
        || intent.native_cap > MAX_ATOMIC_I128
    {
        return Err(ContractError::Amount);
    }
    if intent.source_asset.is_empty() || intent.destination_asset.is_empty() {
        return Err(ContractError::Route);
    }

    let mut buf = Bytes::new(env);
    buf.extend_from_slice(DOMAIN_INTENT);
    buf.extend_from_array(&intent.epoch.to_array());
    buf.extend_from_array(&intent.org.to_array());
    push_address(&mut buf, &intent.treasury);
    buf.extend_from_array(&intent.network_hash.to_array());
    buf.extend_from_array(&intent.version.to_be_bytes());
    buf.extend_from_array(&intent.policy_hash.to_array());
    push_address(&mut buf, &intent.proposer);
    buf.extend_from_array(&intent.grant_id.to_array());
    buf.extend_from_array(&intent.route.to_be_bytes());
    buf.extend_from_array(&intent.chain_id.to_be_bytes());
    push_len_bytes(&mut buf, &intent.source_asset);
    push_len_bytes(&mut buf, &intent.destination_asset);
    buf.extend_from_array(&intent.gross.to_be_bytes());
    buf.extend_from_array(&intent.beneficiary.to_array());
    buf.extend_from_array(&intent.action.to_be_bytes());
    buf.extend_from_array(&intent.handler.to_array());
    buf.extend_from_array(&intent.minimum.to_be_bytes());
    buf.extend_from_array(&intent.fee_cap.to_be_bytes());
    buf.extend_from_array(&intent.native_cap.to_be_bytes());
    buf.extend_from_array(&intent.quote_hash.to_array());
    buf.extend_from_array(&intent.nonce.to_be_bytes_shim());
    buf.extend_from_array(&intent.deadline.to_be_bytes());

    Ok(env.crypto().sha256(&buf).to_bytes())
}

fn push_amount_checked(buf: &mut Bytes, v: i128) -> Result<(), ContractError> {
    if !(0..=MAX_ATOMIC_I128).contains(&v) {
        return Err(ContractError::Amount);
    }
    buf.extend_from_array(&v.to_be_bytes());
    Ok(())
}

pub fn typed_beneficiary_ok(b: &Bytes) -> bool {
    match b.get(0) {
        Some(1) => b.len() == 21,
        Some(2) => b.len() == 33,
        _ => false,
    }
}

/// `ORBITRA/LEGS/1` digest; byte-identical to `orbitra_domain::legs_digest`.
pub fn compute_legs_digest(env: &Env, legs: &Vec<LegV2>) -> Result<BytesN<32>, ContractError> {
    let count = u8::try_from(legs.len()).map_err(|_| ContractError::Leg)?;
    let mut buf = Bytes::new(env);
    buf.extend_from_slice(DOMAIN_LEGS);
    buf.push_back(count);
    for l in legs.iter() {
        let pos = u8::try_from(l.position).map_err(|_| ContractError::Leg)?;
        let kind = u8::try_from(l.allocation_kind).map_err(|_| ContractError::Leg)?;
        if !typed_beneficiary_ok(&l.beneficiary) {
            return Err(ContractError::Leg);
        }
        buf.push_back(pos);
        buf.extend_from_array(&l.payee_version_digest.to_array());
        push_len_bytes(&mut buf, &l.network);
        push_len_bytes(&mut buf, &l.beneficiary);
        buf.push_back(kind);
        push_amount_checked(&mut buf, l.value)?;
        push_amount_checked(&mut buf, l.minimum)?;
        buf.extend_from_array(&l.action.to_be_bytes());
        buf.extend_from_array(&l.adapter_version_hash.to_array());
    }
    Ok(env.crypto().sha256(&buf).to_bytes())
}

/// `ORBITRA/INTENT/2` digest; byte-identical to `orbitra_domain::IntentV2::digest_v2`.
/// Any altered v1 body field, fee, payee, leg, quote or route commitment changes it.
/// GOV-01: digest an admin quorum signs. Domain-separated from intent digests and bound to
/// epoch, network, contract, a per-contract sequence (replay) and the action payload hash.
pub fn compute_cfg_digest(
    env: &Env,
    epoch: &BytesN<32>,
    network_id: &BytesN<32>,
    contract: &Address,
    seq: u64,
    action: u32,
    payload_hash: &BytesN<32>,
) -> BytesN<32> {
    let mut buf = Bytes::new(env);
    buf.extend_from_slice(DOMAIN_CFG);
    buf.extend_from_array(&epoch.to_array());
    buf.extend_from_array(&network_id.to_array());
    push_address(&mut buf, contract);
    buf.extend_from_array(&seq.to_be_bytes());
    buf.extend_from_array(&action.to_be_bytes());
    buf.extend_from_array(&payload_hash.to_array());
    env.crypto().sha256(&buf).to_bytes()
}

pub fn compute_intent_digest_v2(
    env: &Env,
    intent: &BoundIntent,
    tail: &IntentV2Tail,
) -> Result<BytesN<32>, ContractError> {
    // Same v1 field validation as the v1 digest (amount bounds, non-empty assets).
    compute_intent_digest(env, intent)?;
    let source_scale = u8::try_from(tail.source_scale).map_err(|_| ContractError::Amount)?;
    let dest_scale = u8::try_from(tail.dest_scale).map_err(|_| ContractError::Amount)?;
    let sponsor_bps = u16::try_from(tail.sponsor_bps).map_err(|_| ContractError::Fee)?;
    let total_fee_bps = u16::try_from(tail.total_fee_bps).map_err(|_| ContractError::Fee)?;

    let mut buf = Bytes::new(env);
    buf.extend_from_slice(DOMAIN_INTENT_V2);
    buf.extend_from_array(&intent.epoch.to_array());
    buf.extend_from_array(&intent.org.to_array());
    push_address(&mut buf, &intent.treasury);
    buf.extend_from_array(&intent.network_hash.to_array());
    buf.extend_from_array(&intent.version.to_be_bytes());
    buf.extend_from_array(&intent.policy_hash.to_array());
    push_address(&mut buf, &intent.proposer);
    buf.extend_from_array(&intent.grant_id.to_array());
    buf.extend_from_array(&intent.route.to_be_bytes());
    buf.extend_from_array(&intent.chain_id.to_be_bytes());
    push_len_bytes(&mut buf, &intent.source_asset);
    push_len_bytes(&mut buf, &intent.destination_asset);
    buf.extend_from_array(&intent.gross.to_be_bytes());
    buf.extend_from_array(&intent.beneficiary.to_array());
    buf.extend_from_array(&intent.action.to_be_bytes());
    buf.extend_from_array(&intent.handler.to_array());
    buf.extend_from_array(&intent.minimum.to_be_bytes());
    buf.extend_from_array(&intent.fee_cap.to_be_bytes());
    buf.extend_from_array(&intent.native_cap.to_be_bytes());
    buf.extend_from_array(&intent.quote_hash.to_array());
    buf.extend_from_array(&intent.nonce.to_array());
    buf.extend_from_array(&intent.deadline.to_be_bytes());
    buf.extend_from_array(&tail.policy_authority_epoch.to_be_bytes());
    buf.extend_from_array(&tail.route_config_revision.to_be_bytes());
    buf.push_back(source_scale);
    buf.push_back(dest_scale);
    buf.extend_from_array(&tail.vault_identity.to_array());
    buf.extend_from_array(&tail.adapter_code_hash.to_array());
    buf.extend_from_array(&tail.rule_snapshot.to_array());
    buf.extend_from_array(&tail.obligation_commitment.to_array());
    buf.extend_from_array(&tail.payee_version_digest.to_array());
    buf.extend_from_array(&tail.quote_valid_until.to_be_bytes());
    buf.extend_from_array(&tail.max_quote_age.to_be_bytes());
    push_amount_checked(&mut buf, tail.provider_fee_ceiling)?;
    push_amount_checked(&mut buf, tail.requested_sponsor_fee)?;
    push_amount_checked(&mut buf, tail.sponsor_ceiling)?;
    buf.extend_from_array(&sponsor_bps.to_be_bytes());
    buf.extend_from_array(&total_fee_bps.to_be_bytes());
    buf.extend_from_array(&tail.fee_payer_commitment.to_array());
    buf.extend_from_array(&compute_legs_digest(env, &tail.legs)?.to_array());
    Ok(env.crypto().sha256(&buf).to_bytes())
}

/// Mechanical v2 checks (mirror `IntentV2::deny_reason`): legs, fees, quote freshness, route revision.
/// `rails_rev` is the current rail-set revision; `route_config_revision` must equal it.
pub fn validate_tail(
    intent: &BoundIntent,
    tail: &IntentV2Tail,
    now: u64,
    rails_rev: u64,
) -> Result<(), ContractError> {
    if tail.route_config_revision != rails_rev {
        return Err(ContractError::Route);
    }
    let zero = [0u8; 32];
    let n = tail.legs.len();
    // shortcut: rails pay intent.beneficiary alone, so only that payee may be charged; allow
    // up to MAX_LEGS once a rail splits.
    let mut paid = Bytes::from_array(tail.legs.env(), &[1u8]);
    paid.extend_from_array(&intent.beneficiary.to_array());
    if n != 1 || tail.legs.get(0).map(|l| l.beneficiary) != Some(paid) {
        return Err(ContractError::Leg);
    }
    if tail.payee_version_digest.to_array() == zero {
        return Err(ContractError::Leg);
    }
    let (mut bps_sum, mut fixed_sum) = (0i128, 0i128);
    let mut any_bps = false;
    for (i, l) in tail.legs.iter().enumerate() {
        if l.position as usize != i || l.value <= 0 || l.value > MAX_ATOMIC_I128 {
            return Err(ContractError::Leg);
        }
        if l.payee_version_digest.to_array() == zero || !typed_beneficiary_ok(&l.beneficiary) {
            return Err(ContractError::Leg);
        }
        let acc = match l.allocation_kind {
            1 => &mut fixed_sum,
            2 => {
                any_bps = true;
                &mut bps_sum
            }
            _ => return Err(ContractError::Leg),
        };
        *acc = acc.checked_add(l.value).ok_or(ContractError::Leg)?;
    }
    if tail.legs.get(0).map(|l| l.payee_version_digest) != Some(tail.payee_version_digest.clone()) {
        return Err(ContractError::Leg);
    }
    if any_bps && bps_sum != 10_000 {
        return Err(ContractError::Leg);
    }
    // Quote freshness: issued = valid_until - max_quote_age; age must not exceed max_quote_age.
    if now > tail.quote_valid_until || tail.max_quote_age == 0 {
        return Err(ContractError::Quote);
    }
    match tail.quote_valid_until.checked_sub(tail.max_quote_age) {
        Some(issued) if now.saturating_sub(issued) <= tail.max_quote_age => {}
        _ => return Err(ContractError::Quote),
    }
    let fees = tail
        .provider_fee_ceiling
        .checked_add(tail.requested_sponsor_fee)
        .ok_or(ContractError::Fee)?;
    let fixed_total = fees.checked_add(fixed_sum).ok_or(ContractError::Fee)?;
    if fixed_total > intent.gross {
        return Err(ContractError::Fee);
    }
    if intent
        .minimum
        .checked_add(fees)
        .is_none_or(|f| intent.gross < f)
    {
        return Err(ContractError::Amount);
    }
    if fees > intent.fee_cap || tail.requested_sponsor_fee > tail.sponsor_ceiling {
        return Err(ContractError::Fee);
    }
    let bps_ok = |fee: i128, bps: u32| {
        fee.checked_mul(10_000)
            .zip(intent.gross.checked_mul(i128::from(bps)))
            .is_some_and(|(a, c)| a <= c)
    };
    if tail.sponsor_bps > tail.total_fee_bps
        || tail.total_fee_bps > 10_000
        || !bps_ok(tail.requested_sponsor_fee, tail.sponsor_bps)
        || !bps_ok(fees, tail.total_fee_bps)
    {
        return Err(ContractError::Fee);
    }
    Ok(())
}

trait BytesN32Ext {
    fn to_be_bytes_shim(&self) -> [u8; 32];
}

impl BytesN32Ext for BytesN<32> {
    fn to_be_bytes_shim(&self) -> [u8; 32] {
        self.to_array()
    }
}

/// True when `route` (1..=4) has its pause bit set. Routes outside 1..=31 are never paused.
pub const MAX_PAUSED_ASSETS: u32 = 16;

/// GOV-20: commitment to everything an upgrade must not silently change: who may act (admins,
/// operators, guardians, rails and their revision, quorum threshold, admin-set version) and which
/// policy version and hash are active. A rehearsal records it; the upgrade recomputes and compares.
pub fn compute_state_commitment<B: PolicyBackend>(
    backend: &mut B,
) -> Result<BytesN<32>, ContractError> {
    let env = backend.env().clone();
    let mut buf = Bytes::new(&env);
    buf.extend_from_slice(DOMAIN_STATE);
    for list in [
        backend.get_admins()?,
        backend.get_operators()?,
        backend.get_guardians()?,
    ] {
        buf.extend_from_array(&list.len().to_be_bytes());
        for a in list.iter() {
            push_address(&mut buf, &a);
        }
    }
    // The slot struct, not a list, so moving a rail to another route changes the commitment.
    buf.append(&backend.get_rails()?.to_xdr(&env));
    buf.extend_from_array(&backend.cfg_threshold()?.to_be_bytes());
    buf.extend_from_array(&backend.admins_version()?.to_be_bytes());
    buf.extend_from_array(&backend.rails_rev()?.to_be_bytes());
    let current = backend.get_current_version()?;
    buf.extend_from_array(&current.to_be_bytes());
    if let Some(h) = backend.get_policy_hash(current)? {
        buf.extend_from_array(&h.to_array());
    }
    Ok(env.crypto().sha256(&buf).to_bytes())
}

/// GOV-06: a canonical asset key is `<chain-namespace>:<ref>/<kind>/<id>` (issuer or contract).
/// A bare ticker like `USDC` is not an identity and is refused.
pub fn asset_key_is_canonical(asset: &Bytes) -> bool {
    if asset.is_empty() || asset.len() > MAX_ASSET_BYTES {
        return false;
    }
    let (mut colon, mut slashes) = (false, 0u32);
    for b in asset.iter() {
        if b == b':' {
            colon = true;
        } else if b == b'/' {
            slashes += 1;
        }
    }
    colon && slashes >= 2
}

pub fn asset_is_paused<B: PolicyBackend>(
    backend: &B,
    asset: &Bytes,
) -> Result<bool, ContractError> {
    Ok(backend.get_paused_assets()?.contains(asset))
}

pub fn route_is_paused<B: PolicyBackend>(backend: &B, route: u32) -> Result<bool, ContractError> {
    if route == 0 || route > 31 {
        return Ok(false);
    }
    Ok(backend.route_pause_mask()? & (1u32 << route) != 0)
}

pub fn validate_unique_set(
    list: &Vec<Address>,
    min_len: u32,
    max_len: u32,
    err: ContractError,
) -> Result<(), ContractError> {
    let len = list.len();
    if len < min_len || len > max_len {
        return Err(err);
    }
    for i in 0..len {
        let a = list.get(i).ok_or(err)?;
        for j in (i + 1)..len {
            let b = list.get(j).ok_or(err)?;
            if a == b {
                return Err(err);
            }
        }
    }
    Ok(())
}

pub fn ensure_disjoint(
    a: &Vec<Address>,
    b: &Vec<Address>,
    err: ContractError,
) -> Result<(), ContractError> {
    for item in a.iter() {
        if b.contains(&item) {
            return Err(err);
        }
    }
    Ok(())
}

pub fn estimate_rules_bytes(rules: &Rules) -> u32 {
    let mut size: u32 = 16 + 16 * 6 + 4 + rules.asset.len();
    size = size.saturating_add(rules.routes.len().saturating_mul(4));
    for b in rules.beneficiaries.iter() {
        size = size.saturating_add(4 + b.len());
    }
    size = size.saturating_add(rules.actions.len().saturating_mul(4));
    size = size.saturating_add(rules.approvers.len().saturating_mul(64));
    size
}

pub fn estimate_intent_bytes(intent: &BoundIntent) -> u32 {
    32 * 5
        + 16 * 5
        + 20 * 2
        + 8 * 2
        + 4 * 3
        + 64 * 2
        + intent.source_asset.len()
        + intent.destination_asset.len()
}

pub fn validate_rules_with_admins(
    rules: &Rules,
    admins: &Vec<Address>,
) -> Result<(), ContractError> {
    if rules.start >= rules.end {
        return Err(ContractError::Expired);
    }
    if rules.asset.is_empty() || rules.asset.len() > MAX_ASSET_BYTES {
        return Err(ContractError::Route);
    }

    let r_len = rules.routes.len();
    if r_len == 0 || r_len > MAX_LIST_ENTRIES {
        return Err(ContractError::Route);
    }
    let mut prev_route: Option<u32> = None;
    for r in rules.routes.iter() {
        if !(ROUTE_CCTP_OUT..=ROUTE_ITS_OUT).contains(&r) {
            return Err(ContractError::Route);
        }
        if let Some(prev) = prev_route {
            if prev >= r {
                return Err(ContractError::Route);
            }
        }
        prev_route = Some(r);
    }

    let b_len = rules.beneficiaries.len();
    if b_len == 0 || b_len > MAX_LIST_ENTRIES {
        return Err(ContractError::Recipient);
    }
    let mut prev_ben: Option<Bytes> = None;
    for b in rules.beneficiaries.iter() {
        if b.is_empty() || b.len() > MAX_BENEFICIARY_BYTES {
            return Err(ContractError::Recipient);
        }
        if b.len() == 20 {
            let mut all_zero = true;
            for i in 0..20 {
                if b.get(i).unwrap_or(0) != 0 {
                    all_zero = false;
                    break;
                }
            }
            if all_zero {
                return Err(ContractError::Recipient);
            }
        }
        if let Some(prev) = prev_ben {
            if prev >= b {
                return Err(ContractError::Recipient);
            }
        }
        prev_ben = Some(b);
    }

    let a_len = rules.actions.len();
    if a_len == 0 || a_len > MAX_LIST_ENTRIES {
        return Err(ContractError::Route);
    }
    let mut prev_action: Option<u32> = None;
    for act in rules.actions.iter() {
        if act != ACTION_TRANSFER && act != ACTION_REFERENCE_DEPOSIT {
            return Err(ContractError::Route);
        }
        if let Some(prev) = prev_action {
            if prev >= act {
                return Err(ContractError::Route);
            }
        }
        prev_action = Some(act);
    }

    if rules.per_intent <= 0
        || rules.daily <= 0
        || rules.exposure <= 0
        || rules.per_intent > MAX_ATOMIC_I128
        || rules.daily > MAX_ATOMIC_I128
        || rules.exposure > MAX_ATOMIC_I128
        || rules.minimum <= 0
        || rules.minimum > MAX_ATOMIC_I128
    {
        return Err(ContractError::Amount);
    }
    if rules.per_intent > rules.daily || rules.daily > rules.exposure {
        return Err(ContractError::Budget);
    }
    if rules.fee_cap < 0
        || rules.fee_cap > MAX_ATOMIC_I128
        || rules.native_cap < 0
        || rules.native_cap > MAX_ATOMIC_I128
    {
        return Err(ContractError::Fee);
    }

    let app_len = rules.approvers.len();
    if app_len == 0 || app_len > MAX_LIST_ENTRIES {
        return Err(ContractError::Approval);
    }
    let mut prev_strkey: Option<Bytes> = None;
    for app in rules.approvers.iter() {
        if !admins.contains(&app) {
            return Err(ContractError::Auth);
        }
        let s_bytes = address_strkey_bytes(&app);
        if let Some(prev) = prev_strkey {
            if prev >= s_bytes {
                return Err(ContractError::Approval);
            }
        }
        prev_strkey = Some(s_bytes);
    }
    if rules.threshold == 0 || rules.threshold > app_len {
        return Err(ContractError::Approval);
    }

    Ok(())
}

pub fn validate_rules(env: &Env, rules: &Rules) -> Result<(), ContractError> {
    validate_rules_with_admins(rules, &get_admins(env))
}

pub fn validate_intent_with_backend<B: PolicyBackend>(
    backend: &B,
    intent: &BoundIntent,
    rules: &Rules,
) -> Result<(), ContractError> {
    if intent.epoch != backend.get_epoch()? {
        return Err(ContractError::State);
    }
    if intent.treasury != backend.current_contract_address() {
        return Err(ContractError::State);
    }
    if intent.network_hash != backend.network_id() {
        return Err(ContractError::Route);
    }
    if intent.chain_id != SEPOLIA_CHAIN_ID {
        return Err(ContractError::Route);
    }
    if intent.route != ROUTE_CCTP_OUT
        && intent.route != ROUTE_OFT_OUT
        && intent.route != ROUTE_ITS_OUT
    {
        return Err(ContractError::Route);
    }
    if !rules.routes.contains(intent.route) {
        return Err(ContractError::Route);
    }
    if intent.source_asset != rules.asset
        || intent.destination_asset.is_empty()
        || intent.destination_asset.len() > MAX_ASSET_BYTES
    {
        return Err(ContractError::Route);
    }
    if is_zero_b20(&intent.beneficiary) {
        return Err(ContractError::Recipient);
    }
    let ben_bytes = Bytes::from_array(backend.env(), &intent.beneficiary.to_array());
    if !rules.beneficiaries.contains(&ben_bytes) {
        return Err(ContractError::Recipient);
    }
    if intent.action != ACTION_TRANSFER && intent.action != ACTION_REFERENCE_DEPOSIT {
        return Err(ContractError::Route);
    }
    if !rules.actions.contains(intent.action) {
        return Err(ContractError::Route);
    }
    match (intent.route, intent.action) {
        (ROUTE_CCTP_OUT, ACTION_REFERENCE_DEPOSIT) => {
            if is_zero_b20(&intent.handler) {
                return Err(ContractError::Recipient);
            }
        }
        (ROUTE_OFT_OUT | ROUTE_ITS_OUT, ACTION_TRANSFER) => {
            if !is_zero_b20(&intent.handler) {
                return Err(ContractError::Recipient);
            }
        }
        _ => return Err(ContractError::Route),
    }

    if intent.gross <= 0
        || intent.gross > MAX_ATOMIC_I128
        || intent.minimum <= 0
        || intent.minimum > MAX_ATOMIC_I128
    {
        return Err(ContractError::Amount);
    }
    if intent.fee_cap < 0
        || intent.fee_cap > MAX_ATOMIC_I128
        || intent.native_cap < 0
        || intent.native_cap > MAX_ATOMIC_I128
    {
        return Err(ContractError::Fee);
    }
    if intent.fee_cap >= intent.gross {
        return Err(ContractError::Fee);
    }
    if intent.fee_cap > rules.fee_cap || intent.native_cap > rules.native_cap {
        return Err(ContractError::Fee);
    }
    if intent.minimum < rules.minimum {
        return Err(ContractError::Budget);
    }

    match intent.route {
        ROUTE_CCTP_OUT => {
            if intent.gross % 10 != 0 || intent.fee_cap % 10 != 0 {
                return Err(ContractError::Amount);
            }
            let gross_dest = intent.gross / 10;
            let fee_dest = intent.fee_cap / 10;
            let net = gross_dest
                .checked_sub(fee_dest)
                .ok_or(ContractError::Amount)?;
            if net < intent.minimum {
                return Err(ContractError::Amount);
            }
        }
        ROUTE_OFT_OUT => {
            if intent.gross % 10 != 0 || intent.fee_cap % 10 != 0 {
                return Err(ContractError::Amount);
            }
            let shared = intent.gross / 10;
            if shared > (u64::MAX as i128) {
                return Err(ContractError::Amount);
            }
            let fee_dest = intent.fee_cap / 10;
            let net = shared.checked_sub(fee_dest).ok_or(ContractError::Amount)?;
            if net < intent.minimum {
                return Err(ContractError::Amount);
            }
        }
        ROUTE_ITS_OUT => {
            let net = intent
                .gross
                .checked_sub(intent.fee_cap)
                .ok_or(ContractError::Amount)?;
            if net < intent.minimum {
                return Err(ContractError::Amount);
            }
        }
        _ => return Err(ContractError::Route),
    }

    Ok(())
}

// shortcut: grant allowance lives at the Used(grant_id, u64::MAX) slot (a day no ledger reaches) to avoid a new DataKey; give it its own key at the next storage migration.
const GRANT_SLOT_DAY: u64 = u64::MAX;

fn grant_slot<B: PolicyBackend>(backend: &B, grant_id: &BytesN<32>) -> Bytes {
    Bytes::from_array(backend.env(), &grant_id.to_array())
}

/// AGT-09: committed (held + dispatched) amount of a delegated grant; zero for operator/admin intents.
pub fn grant_committed<B: PolicyBackend>(
    backend: &mut B,
    grant_id: &BytesN<32>,
) -> Result<i128, ContractError> {
    if is_zero_b32(grant_id) {
        return Ok(0);
    }
    let slot = grant_slot(backend, grant_id);
    backend.get_used(&slot, GRANT_SLOT_DAY)
}

pub fn set_grant_committed<B: PolicyBackend>(
    backend: &mut B,
    grant_id: &BytesN<32>,
    value: i128,
) -> Result<(), ContractError> {
    if is_zero_b32(grant_id) {
        return Ok(());
    }
    let slot = grant_slot(backend, grant_id);
    backend.set_used(&slot, GRANT_SLOT_DAY, value)
}

/// Reserve-side check: committed + gross must stay within the signed cap, with checked math.
pub fn grant_reserve_amount<B: PolicyBackend>(
    backend: &mut B,
    intent: &BoundIntent,
) -> Result<Option<i128>, ContractError> {
    if is_zero_b32(&intent.grant_id) {
        return Ok(None);
    }
    let stored = backend
        .get_grant(&intent.grant_id)?
        .ok_or(ContractError::Approval)?;
    let next = grant_committed(backend, &intent.grant_id)?
        .checked_add(intent.gross)
        .ok_or(ContractError::Budget)?;
    if next > stored.grant.cap {
        return Err(ContractError::Budget);
    }
    Ok(Some(next))
}

fn pool_slot<B: PolicyBackend>(backend: &B, id: &BytesN<32>) -> Bytes {
    let mut b = Bytes::from_slice(backend.env(), b"POOL");
    b.extend_from_array(&id.to_array());
    b
}

pub fn pool_of<B: PolicyBackend>(
    backend: &B,
    who: &Address,
) -> Result<Option<PoolDef>, ContractError> {
    for p in backend.get_pools()?.iter() {
        if p.members.contains(who) {
            return Ok(Some(p));
        }
    }
    Ok(None)
}

pub fn pool_committed<B: PolicyBackend>(
    backend: &mut B,
    id: &BytesN<32>,
) -> Result<i128, ContractError> {
    let slot = pool_slot(backend, id);
    backend.get_used(&slot, GRANT_SLOT_DAY)
}

/// (cap, committed, remaining) for one pool.
pub fn pool_status<B: PolicyBackend>(
    backend: &mut B,
    id: &BytesN<32>,
) -> Result<(i128, i128, i128), ContractError> {
    let pool = backend
        .get_pools()?
        .iter()
        .find(|p| &p.id == id)
        .ok_or(ContractError::State)?;
    let committed = pool_committed(backend, id)?;
    Ok((pool.cap, committed, pool.cap.saturating_sub(committed)))
}

/// Reserve side: the proposer's pool must have room for the gross. Returns that pool.
pub fn pool_check<B: PolicyBackend>(
    backend: &mut B,
    intent: &BoundIntent,
) -> Result<Option<BytesN<32>>, ContractError> {
    let Some(pool) = pool_of(backend, &intent.proposer)? else {
        return Ok(None);
    };
    let next = pool_committed(backend, &pool.id)?
        .checked_add(intent.gross)
        .ok_or(ContractError::Budget)?;
    if next > pool.cap {
        return Err(ContractError::Budget);
    }
    Ok(Some(pool.id))
}

pub fn payee_slot<B: PolicyBackend>(backend: &B, id: &BytesN<32>) -> Bytes {
    let mut b = Bytes::from_slice(backend.env(), b"PAYEE");
    b.extend_from_array(&id.to_array());
    b
}

pub fn payee_committed<B: PolicyBackend>(
    backend: &B,
    id: &BytesN<32>,
) -> Result<i128, ContractError> {
    backend.peek_used(&payee_slot(backend, id), GRANT_SLOT_DAY)
}

/// GOV-14: the distinct payee groups an intent pays. Empty when the cap is off. A payee without a
/// verified group is refused. `validate_tail` ties the one v2 leg to the header beneficiary.
pub fn payee_groups<B: PolicyBackend>(
    backend: &B,
    intent: &BoundIntent,
    tail: Option<&IntentV2Tail>,
) -> Result<Vec<BytesN<32>>, ContractError> {
    let env = backend.env();
    let mut out = Vec::new(env);
    let Some(limits) = backend.get_limits()?.filter(|l| l.payee_cap > 0) else {
        return Ok(out);
    };
    let mut payees: Vec<Bytes> = Vec::new(env);
    match tail {
        Some(t) => payees.extend(t.legs.iter().map(|l| l.beneficiary)),
        None => {
            let mut typed = Bytes::from_array(env, &[1u8]);
            typed.extend_from_array(&intent.beneficiary.to_array());
            payees.push_back(typed);
        }
    }
    for payee in payees.iter() {
        let group = limits
            .groups
            .iter()
            .find(|g| g.aliases.contains(&payee))
            .ok_or(ContractError::Recipient)?;
        if !out.contains(&group.id) {
            out.push_back(group.id);
        }
    }
    Ok(out)
}

/// Reserve side: every group must have room for the gross.
pub fn payee_check<B: PolicyBackend>(
    backend: &B,
    groups: &Vec<BytesN<32>>,
    gross: i128,
) -> Result<(), ContractError> {
    let cap = backend.get_limits()?.map_or(0, |l| l.payee_cap);
    for id in groups.iter() {
        let next = payee_committed(backend, &id)?
            .checked_add(gross)
            .ok_or(ContractError::Budget)?;
        if next > cap {
            return Err(ContractError::Budget);
        }
    }
    Ok(())
}

/// Reserve side: add the gross to each pool and payee slot and remember them, so the release returns
/// it to exactly the slots that were charged even if pools or groups change meanwhile.
pub fn charge_hold<B: PolicyBackend>(
    backend: &mut B,
    digest: &BytesN<32>,
    pool: Option<BytesN<32>>,
    payees: &Vec<BytesN<32>>,
    gross: i128,
) -> Result<(), ContractError> {
    let mut slots = Vec::new(backend.env());
    if let Some(id) = pool {
        slots.push_back(pool_slot(backend, &id));
    }
    for id in payees.iter() {
        slots.push_back(payee_slot(backend, &id));
    }
    if slots.is_empty() {
        return Ok(());
    }
    for slot in slots.iter() {
        let next = backend
            .get_used(&slot, GRANT_SLOT_DAY)?
            .checked_add(gross)
            .ok_or(ContractError::Budget)?;
        backend.set_used(&slot, GRANT_SLOT_DAY, next)?;
    }
    backend.set_hold_charges(digest, &slots)
}

/// GOV-16: approvals needed when `cumulative` is committed in the rolling window.
pub fn required_approvals<B: PolicyBackend>(
    backend: &B,
    base: u32,
    cumulative: i128,
) -> Result<u32, ContractError> {
    Ok(match backend.get_limits()? {
        Some(l) if l.risk_at > 0 && cumulative >= l.risk_at => base.max(l.risk_quorum),
        _ => base,
    })
}

/// GOV-13: `committed` is this payment plus every other hold. Holds end before the next midnight, so
/// they always belong to the current week and month. Spend comes from the UTC-day counters, so a
/// limit set mid-period counts what was already spent.
pub fn calendar_check<B: PolicyBackend>(
    backend: &B,
    asset: &Bytes,
    now: u64,
    committed: i128,
    rule: u32,
) -> Result<(), ContractError> {
    let Some(limits) = backend.get_limits()? else {
        return Ok(());
    };
    let day = now / SECONDS_PER_DAY;
    let (cap, start) = if rule == SOFT_WEEKLY {
        (limits.weekly, week_start_day(day))
    } else {
        (limits.monthly, month_start_day(day))
    };
    if cap == 0 {
        return Ok(());
    }
    let mut total = committed;
    for d in start..=day {
        total = total
            .checked_add(backend.peek_used(asset, d)?)
            .ok_or(ContractError::Budget)?;
    }
    if total > cap {
        return Err(ContractError::Budget);
    }
    Ok(())
}

/// GOV-18: let a reviewed exception waive a `Budget` refusal of exactly one soft rule. Reviewers must
/// still be admins and may not include the proposer. The digest dispatches at most once, which makes
/// the exception single-use.
pub fn or_exception<B: PolicyBackend>(
    backend: &mut B,
    check: Result<(), ContractError>,
    digest: &BytesN<32>,
    proposer: &Address,
    rule: u32,
) -> Result<(), ContractError> {
    if check != Err(ContractError::Budget) {
        return check;
    }
    let Some(e) = backend.get_exception(digest)? else {
        return check;
    };
    let admins = backend.get_admins()?;
    let valid = e
        .reviewers
        .iter()
        .filter(|r| r != proposer && admins.contains(r))
        .count() as u32;
    if e.rule == rule && backend.ledger_timestamp() < e.until && valid >= EXCEPTION_REVIEWERS {
        return Ok(());
    }
    check
}

/// Void/expire side: undo `charge_hold`. The caller has checked that the hold is still open.
pub fn release_charges<B: PolicyBackend>(
    backend: &mut B,
    digest: &BytesN<32>,
    gross: i128,
) -> Result<(), ContractError> {
    for slot in backend.get_hold_charges(digest)?.iter() {
        let next = backend
            .get_used(&slot, GRANT_SLOT_DAY)?
            .checked_sub(gross)
            .filter(|v| *v >= 0)
            .ok_or(ContractError::State)?;
        backend.set_used(&slot, GRANT_SLOT_DAY, next)?;
    }
    Ok(())
}

/// Void/expire side: give a held intent's gross back to its grant exactly once.
pub fn grant_release<B: PolicyBackend>(
    backend: &mut B,
    intent: &BoundIntent,
) -> Result<(), ContractError> {
    if is_zero_b32(&intent.grant_id) {
        return Ok(());
    }
    // shortcut: legacy holds never committed their gross, so clamp at 0 (a negative total would grant extra allowance); a legacy release can under-count another live hold, no deployed contract, drop at next storage migration.
    let next = grant_committed(backend, &intent.grant_id)?
        .saturating_sub(intent.gross)
        .max(0);
    set_grant_committed(backend, &intent.grant_id, next)
}

pub fn validate_proposer_and_grant_with_backend<B: PolicyBackend>(
    backend: &mut B,
    intent: &BoundIntent,
    now: u64,
) -> Result<(), ContractError> {
    if is_zero_b32(&intent.grant_id) {
        let is_adm = backend.get_admins()?.contains(&intent.proposer);
        let is_op = backend.get_operators()?.contains(&intent.proposer);
        if !is_adm && !is_op {
            return Err(ContractError::Auth);
        }
        return Ok(());
    }

    let stored = backend
        .get_grant(&intent.grant_id)?
        .ok_or(ContractError::Approval)?;
    if stored.revoked {
        return Err(ContractError::Approval);
    }
    let grant = stored.grant;
    if grant.agent != intent.proposer {
        return Err(ContractError::Auth);
    }
    if grant.route != intent.route || grant.asset != intent.source_asset {
        return Err(ContractError::Route);
    }
    // AGT-04: the grant window is half-open, so the exact expiry second is already expired.
    if now >= grant.until || intent.deadline > grant.until {
        return Err(ContractError::Expired);
    }
    if intent.gross > grant.cap {
        return Err(ContractError::Budget);
    }
    Ok(())
}

const CCTP_CONFIG_LEN: u32 = 196;

fn invoke_rail_view_address(
    env: &Env,
    rail: &Address,
    name: &str,
) -> Result<Address, ContractError> {
    match env.try_invoke_contract::<Address, InvokeError>(
        rail,
        &Symbol::new(env, name),
        Vec::new(env),
    ) {
        Ok(Ok(addr)) => Ok(addr),
        _ => Err(ContractError::Provider),
    }
}

fn invoke_rail_view_bytes(env: &Env, rail: &Address, name: &str) -> Result<Bytes, ContractError> {
    match env.try_invoke_contract::<Bytes, InvokeError>(
        rail,
        &Symbol::new(env, name),
        Vec::new(env),
    ) {
        Ok(Ok(bytes)) => Ok(bytes),
        _ => Err(ContractError::Provider),
    }
}

fn invoke_token_approve(
    env: &Env,
    token: &Address,
    treasury: &Address,
    spender: &Address,
    amount: i128,
    live_until: u32,
) -> Result<(), ContractError> {
    let mut args: Vec<Val> = Vec::new(env);
    args.push_back(treasury.clone().into_val(env));
    args.push_back(spender.clone().into_val(env));
    args.push_back(amount.into_val(env));
    args.push_back(live_until.into_val(env));
    match env.try_invoke_contract::<Val, InvokeError>(token, &Symbol::new(env, "approve"), args) {
        Ok(Ok(_)) => Ok(()),
        _ => Err(ContractError::Provider),
    }
}

fn prepare_cctp_burn_auth(
    env: &Env,
    treasury: &Address,
    rail: &Address,
    intent: &BoundIntent,
) -> Result<(Address, Address, u32, i128), ContractError> {
    let provider = invoke_rail_view_address(env, rail, "provider")?;
    let token = invoke_rail_view_address(env, rail, "token")?;
    let raw_cfg = invoke_rail_view_bytes(env, rail, "config")?;
    if raw_cfg.len() != CCTP_CONFIG_LEN {
        return Err(ContractError::Provider);
    }

    let mut cfg_buf = [0u8; CCTP_CONFIG_LEN as usize];
    raw_cfg.copy_into_slice(&mut cfg_buf);

    let destination_domain =
        u32::from_be_bytes([cfg_buf[12], cfg_buf[13], cfg_buf[14], cfg_buf[15]]);
    let min_finality_threshold =
        u32::from_be_bytes([cfg_buf[24], cfg_buf[25], cfg_buf[26], cfg_buf[27]]);

    let mut vault_arr = [0u8; 32];
    vault_arr[12..32].copy_from_slice(&cfg_buf[28..48]);
    let vault_b32 = BytesN::from_array(env, &vault_arr);

    let digest = compute_intent_digest(env, intent)?;
    let mut hook_buf = [0u8; 92];
    hook_buf[0..4].copy_from_slice(b"ORB1");
    hook_buf[4..36].copy_from_slice(&digest.to_array());
    hook_buf[36..56].copy_from_slice(&intent.beneficiary.to_array());
    hook_buf[56..76].copy_from_slice(&cfg_buf[48..68]);
    hook_buf[76..92].copy_from_slice(&(intent.minimum as u128).to_be_bytes());
    let orb1_hook = Bytes::from_slice(env, &hook_buf);

    let live_until = env.ledger().sequence().saturating_add(10);
    invoke_token_approve(env, &token, treasury, &provider, intent.gross, live_until)?;

    let mut messenger_args: Vec<Val> = Vec::new(env);
    messenger_args.push_back(treasury.clone().into_val(env));
    messenger_args.push_back(intent.gross.into_val(env));
    messenger_args.push_back(destination_domain.into_val(env));
    messenger_args.push_back(vault_b32.clone().into_val(env));
    messenger_args.push_back(token.clone().into_val(env));
    messenger_args.push_back(vault_b32.into_val(env));
    messenger_args.push_back(intent.fee_cap.into_val(env));
    messenger_args.push_back(min_finality_threshold.into_val(env));
    messenger_args.push_back(orb1_hook.into_val(env));

    // Read before authorizing: the authorization covers only the next contract call.
    let pre_bal = TokenClient::new(env, &token).balance(treasury);
    env.authorize_as_current_contract(Vec::from_array(
        env,
        [InvokerContractAuthEntry::Contract(SubContractInvocation {
            context: ContractContext {
                contract: provider.clone(),
                fn_name: Symbol::new(env, "deposit_for_burn_with_hook"),
                args: messenger_args,
            },
            sub_invocations: Vec::new(env),
        })],
    ));

    Ok((token, provider, live_until, pre_bal))
}

fn prepare_rail_token_transfer_auth(
    env: &Env,
    treasury: &Address,
    rail: &Address,
    intent: &BoundIntent,
) -> Result<(Address, i128), ContractError> {
    let token = invoke_rail_view_address(env, rail, "token")?;
    let pre_bal = TokenClient::new(env, &token).balance(treasury);
    env.authorize_as_current_contract(Vec::from_array(
        env,
        [InvokerContractAuthEntry::Contract(SubContractInvocation {
            context: ContractContext {
                contract: token.clone(),
                fn_name: symbol_short!("transfer"),
                args: Vec::from_array(
                    env,
                    [
                        treasury.clone().into_val(env),
                        rail.clone().into_val(env),
                        intent.gross.into_val(env),
                    ],
                ),
            },
            sub_invocations: Vec::new(env),
        })],
    ));
    Ok((token, pre_bal))
}
