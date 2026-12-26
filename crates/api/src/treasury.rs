use crate::auth::{
    apply_private_headers, base64_decode, base64_encode, base64url_decode, base64url_encode,
    extract_idempotency_key, format_utc_rfc3339, hex_prefixed, is_valid_address, is_valid_amount,
    is_valid_asset_id, is_valid_evm_address, is_valid_hash, is_valid_network_address,
    is_valid_stellar_strkey, is_valid_utc_rfc3339, is_valid_uuid_v4, json_cached_response,
    parse_json_body, parse_status_str, read_limited_body, request_fingerprint, role_permits,
    sha256, verify_csrf, verify_origin, verify_session, ApiError, AuthState, IdempotencyRecord,
    Permission, VerifiedSession, IDEMPOTENCY_TTL_SECS,
};
use axum::{
    extract::{FromRef, Request},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use orbitra_rail_common::{
    AccountBinding, Ack, Action, AgentProposal, Approval, ApprovalState, AuditEvent, Balance,
    BalanceObservation, Bind, BoundIntent, Bucket, ChainTransaction, ClaimState, Confirm,
    CreateTreasury, Decision, Delegation, DestinationAction, Error, ErrorCode, ExecutionAttempt,
    Intent, LedgerEntry, Machine, NetworkId, NewDelegation, NewPolicy, Organization, Phase,
    PolicyState, PolicyVersion, Prepared, ProofKind, ProviderMessage, Quote, QuoteRequest, Reason,
    Receipt, RecoveryClaim, Reservation, ReservationState, Role, RouteId, Rules, Status, Submit,
    Transition, Treasury, User,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, RwLock},
};

pub const ZERO_HASH: &str = "0x0000000000000000000000000000000000000000000000000000000000000000";
pub const MAX_ATOMIC_U128: u128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;
pub const SECONDS_PER_DAY: u64 = 86_400;
pub const CURSOR_TTL_SECS: u64 = 900;
pub const PREP_TTL_SECS: u64 = 120;
pub const STALE_BALANCE_SECS: u64 = 300;
pub const AGENT_FRESH_OBS_SECS: u64 = 60;

pub const STELLAR_TESTNET_PASSPHRASE: &str = "Test SDF Network ; September 2015";
pub const SEPOLIA_CHAIN_ID: u64 = 11_155_111;
pub const STELLAR_USDC_ASSET_ID: &str =
    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
pub const SEPOLIA_USDC_ASSET_ID: &str =
    "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
pub const ORBLZ_SOURCE_ASSET_ID: &str = "runtime:ORBLZ:SAC";
pub const ORBLZ_DEST_ASSET_ID: &str = "runtime:ORBLZ:OFT";
pub const ORBAX_ASSET_ID: &str = "runtime:ORBAX:ITS";
pub const STELLAR_NATIVE_ASSET_ID: &str = "stellar:testnet/native/XLM";
pub const SEPOLIA_NATIVE_ASSET_ID: &str = "eip155:11155111/native/ETH";
pub const DEFAULT_REFERENCE_DEPOSIT_EVM: &str = "0x3434343434343434343434343434343434343434";
pub const DEFAULT_EPOCH_HEX: &str =
    "0x1111111111111111111111111111111111111111111111111111111111111111";

#[derive(Clone)]
pub struct AppState {
    pub auth: AuthState,
    pub backend: Option<BackendState>,
}

impl FromRef<AppState> for AuthState {
    fn from_ref(state: &AppState) -> Self {
        state.auth.clone()
    }
}

#[derive(Clone, Debug)]
pub struct BackendConfig {
    pub epoch: String,
    pub reference_deposit_evm: String,
    pub rails: crate::rails::ApiRailConfig,
}

impl Default for BackendConfig {
    fn default() -> Self {
        let epoch = match std::env::var("ORBITRA_EPOCH") {
            Ok(v) if is_valid_hash(&v) => v,
            _ => DEFAULT_EPOCH_HEX.to_owned(),
        };
        let reference_deposit_evm = match std::env::var("ORBITRA_REFERENCE_DEPOSIT_EVM") {
            Ok(v) if is_valid_evm_address(&v.trim().to_ascii_lowercase()) => {
                v.trim().to_ascii_lowercase()
            }
            _ => DEFAULT_REFERENCE_DEPOSIT_EVM.to_owned(),
        };
        Self {
            epoch,
            reference_deposit_evm,
            rails: crate::rails::ApiRailConfig::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct TreasuryRow {
    pub row_no: u64,
    pub treasury: Treasury,
    pub admins: Vec<String>,
    pub operators: Vec<String>,
    pub spend_suppressed: bool,
    pub lifetime_dispatched_by_asset: BTreeMap<String, u128>,
    pub daily_used_by_asset_day: BTreeMap<(String, u64), u128>,
}

#[derive(Clone, Debug)]
pub struct AccountRow {
    pub row_no: u64,
    pub binding: AccountBinding,
    /// User who submitted the ownership proof; None for bindings older than migration 0034.
    pub linked_by: Option<String>,
}

#[derive(Clone, Debug)]
pub struct BalanceObsRow {
    pub row_no: u64,
    pub obs: BalanceObservation,
}

#[derive(Clone, Debug)]
pub struct PolicyRow {
    pub row_no: u64,
    pub policy: PolicyVersion,
    pub revision: u32,
}

#[derive(Clone, Debug)]
pub struct DelegationRow {
    pub row_no: u64,
    pub delegation: Delegation,
    pub grant_id: String,
}

#[derive(Clone, Debug)]
pub struct QuoteRow {
    pub row_no: u64,
    pub quote: Quote,
    pub quote_hash: String,
    pub account_network: NetworkId,
}

#[derive(Clone, Debug)]
pub struct IntentAggregate {
    pub row_no: u64,
    pub intent: Intent,
    pub bound: BoundIntent,
    pub assisted_funding: bool,
    pub transitions: Vec<Transition>,
    pub approvals: BTreeMap<String, Approval>,
    pub reservation: Option<Reservation>,
    pub attempts: Vec<ExecutionAttempt>,
    pub chain_txs: Vec<ChainTransaction>,
    pub provider_message: Option<ProviderMessage>,
    pub receipt: Option<Receipt>,
    pub dest_actions: Vec<DestinationAction>,
    pub recovery_claims: Vec<RecoveryClaim>,
    pub funded_at_secs: Option<u64>,
    pub action_failed: bool,
    pub last_action_attempt: u32,
    /// D-079(c): the proposer's authorization for `reserve`, if one was requested.
    pub proposer_auth: Option<crate::proposer_auth::ProposerAuth>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GovernanceAction {
    CreateTreasury {
        treasury_id: String,
        name: String,
        contract: String,
        #[serde(default)]
        epoch: String,
        admins: Vec<String>,
        operators: Vec<String>,
    },
    ActivatePolicy {
        treasury_id: String,
        policy_id: String,
        digest: String,
    },
    RevokePolicy {
        treasury_id: String,
        policy_id: String,
        digest: String,
    },
    CreateDelegation {
        treasury_id: String,
        delegation: Delegation,
        grant_id: String,
    },
    RevokeDelegation {
        treasury_id: String,
        delegation_id: String,
    },
    PauseTreasury {
        treasury_id: String,
    },
    ResumeTreasury {
        treasury_id: String,
    },
    ApproveFunding {
        treasury_id: String,
        contract: String,
        asset: String,
        amount: String,
        network: NetworkId,
        funding_digest: String,
        signer: String,
        until: u64,
    },
    ApproveIntent {
        intent_id: String,
        approver_user_id: String,
        approver_wallet: String,
        digest: String,
        approve: bool,
        expiry: String,
    },
    IntentPhase {
        intent_id: String,
        phase: Phase,
        digest: String,
    },
    IntentRetry {
        intent_id: String,
        attempt: u32,
        digest: String,
    },
    IntentReclaim {
        intent_id: String,
        digest: String,
    },
    LegacyQuarantined {
        reason: String,
    },
}

impl GovernanceAction {
    pub fn action_kind(&self) -> &'static str {
        match self {
            Self::CreateTreasury { .. } => "CREATE_TREASURY",
            Self::ActivatePolicy { .. } => "ACTIVATE_POLICY",
            Self::RevokePolicy { .. } => "REVOKE_POLICY",
            Self::CreateDelegation { .. } => "CREATE_DELEGATION",
            Self::RevokeDelegation { .. } => "REVOKE_DELEGATION",
            Self::PauseTreasury { .. } => "PAUSE_TREASURY",
            Self::ResumeTreasury { .. } => "RESUME_TREASURY",
            Self::ApproveFunding { .. } => "APPROVE_FUNDING",
            Self::ApproveIntent { .. } => "APPROVE_INTENT",
            Self::IntentPhase { .. } => "INTENT_PHASE",
            Self::IntentRetry { .. } => "INTENT_RETRY",
            Self::IntentReclaim { .. } => "INTENT_RECLAIM",
            Self::LegacyQuarantined { .. } => "LEGACY_QUARANTINED",
        }
    }

    pub fn is_create_treasury(&self) -> bool {
        matches!(self, Self::CreateTreasury { .. })
    }
}

#[derive(Clone, Debug)]
pub struct PreparationRecord {
    pub id: String,
    pub org_id: String,
    pub subject_id: String,
    pub treasury_id: String,
    pub phase: Phase,
    pub signer: String,
    pub network: NetworkId,
    pub nonce: String,
    pub digest: String,
    pub unsigned_b64: String,
    pub expires_at: String,
    pub expires_at_secs: u64,
    pub tx_hash: Option<String>,
    pub closed: bool,
    pub projection_state: String,
    pub verified_observation_id: Option<String>,
    pub quarantine_reason: Option<String>,
    pub reserved_subject_id: Option<String>,
    pub action: GovernanceAction,
}

#[derive(Clone, Debug)]
pub struct IssuedLinkChallenge {
    pub id: String,
    pub org_id: String,
    pub wallet: String,
    pub kind: ProofKind,
    pub payload_b64: String,
    pub expires_at: u64,
    pub used: bool,
    pub expected_domain: String,
    pub expected_uri: String,
    pub nonce: String,
    pub request_id: String,
    pub server_pubkey: Option<[u8; 32]>,
}

#[derive(Clone, Debug)]
pub struct LedgerRow {
    pub row_no: u64,
    pub entry: LedgerEntry,
}

#[derive(Clone, Debug)]
pub struct AuditRow {
    pub row_no: u64,
    pub event: AuditEvent,
}

#[derive(Clone, Debug)]
pub struct ProposalRow {
    pub row_no: u64,
    pub proposal: AgentProposal,
    pub route: RouteId,
    pub asset: String,
    pub gross: String,
}

#[derive(Clone, Debug)]
pub struct InvitationRecord {
    pub id: String,
    pub org_id: String,
    pub wallet: String,
    pub role: Role,
    pub token_hash: String,
    pub created_by_user_id: String,
    pub expires_at: String,
    pub expires_at_secs: u64,
    pub used_at: Option<String>,
    pub revoked_at: Option<String>,
    pub created_at: String,
}

#[derive(Clone, Debug)]
pub struct BroadcastLeaseRecord {
    pub id: String,
    pub org_id: String,
    pub preparation_id: String,
    pub signer_user_id: String,
    pub network: NetworkId,
    pub tx_hash: Option<String>,
    pub signed_xdr_sha256: String,
    pub state: String,
    pub leased_at: String,
    pub lease_expires_at: String,
    pub rpc_status: Option<String>,
    pub rpc_error_code: Option<String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct BackendStore {
    pub next_row_no: u64,
    pub orgs: BTreeMap<String, Organization>,
    pub users: BTreeMap<String, User>,
    pub treasuries: BTreeMap<String, TreasuryRow>,
    pub accounts: BTreeMap<String, AccountRow>,
    pub balances: BTreeMap<(String, String, String), BalanceObsRow>,
    pub policies: BTreeMap<String, PolicyRow>,
    pub delegations: BTreeMap<String, DelegationRow>,
    pub quotes: BTreeMap<String, QuoteRow>,
    pub intents: BTreeMap<String, IntentAggregate>,
    pub preparations: BTreeMap<String, PreparationRecord>,
    pub active_nonces: BTreeSet<(String, String, String)>,
    pub link_challenges: BTreeMap<String, IssuedLinkChallenge>,
    pub invitations: BTreeMap<String, InvitationRecord>,
    pub broadcast_leases: BTreeMap<String, BroadcastLeaseRecord>,
    pub ledger: Vec<LedgerRow>,
    pub ledger_posting_keys: BTreeSet<(String, String)>,
    pub audit: Vec<AuditRow>,
    pub audit_heads: BTreeMap<(String, String), String>,
    pub proposals: Vec<ProposalRow>,
    pub outbox_subjects: Vec<(String, String, String)>,
    pub idempotency: BTreeMap<(String, String, String, String), IdempotencyRecord>,
    /// Keys whose effect is still only in memory; the snapshot transaction commits both together.
    pub pending_claims: Vec<IdemClaim>,
    /// TESTNET: the indexer observes USDC balances, so a missing observation denies (AUD-18).
    pub require_usdc_observation: bool,
}

impl BackendStore {
    pub fn alloc_row_no(&mut self) -> u64 {
        self.next_row_no += 1;
        self.next_row_no
    }
}

#[derive(Clone, Debug)]
pub struct BackendState {
    pub config: BackendConfig,
    pub store: Arc<RwLock<BackendStore>>,
    pub pg: Option<crate::pg::PgStore>,
}

static LAST_ORG_REFRESH: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
> = std::sync::OnceLock::new();

pub fn invalidate_org_refresh_cache(org_id: &str) {
    let map =
        LAST_ORG_REFRESH.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard.remove(org_id);
}

impl BackendState {
    pub fn empty() -> Self {
        Self {
            config: BackendConfig::default(),
            store: Arc::new(RwLock::new(BackendStore::default())),
            pg: None,
        }
    }

    pub fn invalidate_org_refresh(&self, org_id: &str) {
        invalidate_org_refresh_cache(org_id);
    }

    pub async fn maybe_refresh_org(&self, auth: &AuthState, org_id: &str) {
        let Some(pg) = &self.pg else {
            return;
        };
        let should_run = {
            let map = LAST_ORG_REFRESH
                .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
            let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
            let now = std::time::Instant::now();
            match guard.get(org_id) {
                Some(prev) if now.duration_since(*prev) < std::time::Duration::from_secs(2) => {
                    false
                }
                _ => {
                    guard.insert(org_id.to_owned(), now);
                    true
                }
            }
        };
        if !should_run {
            return;
        }
        if let Err(err) = pg.refresh_org_projection(auth, self, org_id).await {
            eprintln!("orbitra-api refresh_org_projection deferred org={org_id}: {err}");
        }
    }

    pub async fn connect_pg(&mut self, database_url: &str) -> Result<usize, String> {
        self.connect_pg_with_admin(database_url, None).await
    }

    pub async fn connect_pg_with_admin(
        &mut self,
        database_url: &str,
        admin_database_url: Option<&str>,
    ) -> Result<usize, String> {
        let store = crate::pg::PgStore::connect(database_url).await?;
        let hydrated =
            if let Some(admin_url) = admin_database_url.map(str::trim).filter(|s| !s.is_empty()) {
                let admin_store = crate::pg::PgStore::connect(admin_url).await?;
                let res = async {
                    admin_store.ensure_schema().await?;
                    admin_store.hydrate_store(self).await
                }
                .await;
                admin_store.pool().close().await;
                res?
            } else {
                store.ensure_schema().await?;
                store.hydrate_store(self).await?
            };
        self.pg = Some(store);
        Ok(hydrated)
    }

    pub fn from_env() -> Self {
        Self::local_default()
    }

    pub fn local_default() -> Self {
        Self::empty()
    }

    pub fn record_challenge(
        &self,
        id: String,
        org_id: String,
        wallet: String,
        kind: ProofKind,
        payload_b64: String,
        expires_at: u64,
    ) {
        self.record_challenge_r3(
            id,
            org_id,
            wallet,
            kind,
            payload_b64,
            expires_at,
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_challenge_r3(
        &self,
        id: String,
        org_id: String,
        wallet: String,
        kind: ProofKind,
        payload_b64: String,
        expires_at: u64,
        expected_domain: String,
        expected_uri: String,
        nonce: String,
        request_id: String,
        server_pubkey: Option<[u8; 32]>,
    ) {
        let mut s = self.store.write().expect("backend write lock");
        s.link_challenges.insert(
            id.clone(),
            IssuedLinkChallenge {
                id,
                org_id,
                wallet,
                kind,
                payload_b64,
                expires_at,
                used: false,
                expected_domain,
                expected_uri,
                nonce,
                request_id,
                server_pubkey,
            },
        );
    }

    pub fn seed_org(&self, org_id: &str, name: &str, created_at: &str) {
        let mut s = self.store.write().expect("backend write lock");
        s.orgs.insert(
            org_id.to_owned(),
            Organization {
                id: org_id.to_owned(),
                name: name.to_owned(),
                created_at: created_at.to_owned(),
            },
        );
    }

    pub fn seed_user(&self, user: User) {
        let mut s = self.store.write().expect("backend write lock");
        s.users.insert(user.id.clone(), user);
    }

    pub fn seed_treasury(&self, treasury: Treasury, admins: Vec<String>, operators: Vec<String>) {
        let mut s = self.store.write().expect("backend write lock");
        let row_no = s.alloc_row_no();
        let tid = treasury.id.clone();
        s.treasuries.insert(
            tid,
            TreasuryRow {
                row_no,
                treasury,
                admins,
                operators,
                spend_suppressed: false,
                lifetime_dispatched_by_asset: BTreeMap::new(),
                daily_used_by_asset_day: BTreeMap::new(),
            },
        );
    }

    pub fn seed_account(&self, binding: AccountBinding) {
        let mut s = self.store.write().expect("backend write lock");
        let row_no = s.alloc_row_no();
        s.accounts.insert(
            binding.id.clone(),
            AccountRow {
                row_no,
                binding,
                linked_by: None,
            },
        );
    }

    pub fn seed_balance_observation(&self, obs: BalanceObservation) {
        let mut s = self.store.write().expect("backend write lock");
        let row_no = s.alloc_row_no();
        let key = (
            obs.org_id.clone(),
            obs.account_id.clone(),
            obs.asset.clone(),
        );
        s.balances.insert(key, BalanceObsRow { row_no, obs });
    }

    pub fn seed_policy(&self, policy: PolicyVersion) {
        let mut s = self.store.write().expect("backend write lock");
        let row_no = s.alloc_row_no();
        s.policies.insert(
            policy.id.clone(),
            PolicyRow {
                row_no,
                policy,
                revision: 1,
            },
        );
    }

    pub fn seed_delegation(&self, delegation: Delegation, grant_id: String) {
        let mut s = self.store.write().expect("backend write lock");
        let row_no = s.alloc_row_no();
        s.delegations.insert(
            delegation.id.clone(),
            DelegationRow {
                row_no,
                delegation,
                grant_id,
            },
        );
    }

    pub fn observe_preparation_finalized(
        &self,
        auth: &AuthState,
        prep_id: &str,
        now_secs: u64,
    ) -> Result<(), String> {
        let now_str = format_utc_rfc3339(now_secs);
        let mut s = self.store.write().expect("backend write lock");
        let prep = s
            .preparations
            .get(prep_id)
            .cloned()
            .ok_or_else(|| "unknown preparation".to_owned())?;
        if prep.projection_state == "APPLIED" {
            return Ok(());
        }
        if prep.projection_state == "QUARANTINED"
            || matches!(prep.action, GovernanceAction::LegacyQuarantined { .. })
        {
            return Err("quarantined legacy preparation cannot auto-project".to_owned());
        }
        // TESTNET finality needs a real on-chain tx hash; never substitute the prep digest.
        let ev_id = match prep.tx_hash.clone() {
            Some(h) if !h.trim().is_empty() => h,
            _ if self.config.rails.mode == "TESTNET" => {
                return Err("missing verified tx_hash for finality projection".to_owned());
            }
            _ => format!("local:{}", prep.digest),
        };
        if let Some(p) = s.preparations.get_mut(prep_id) {
            p.closed = true;
            p.projection_state = "APPLIED".to_owned();
        }
        let nonce_key = (
            network_str(&prep.network).to_owned(),
            prep.signer.clone(),
            prep.nonce.clone(),
        );
        s.active_nonces.remove(&nonce_key);

        match prep.action {
            GovernanceAction::CreateTreasury {
                treasury_id,
                name,
                contract,
                epoch,
                admins,
                operators,
            } => {
                let row_no = s.alloc_row_no();
                let resolved_epoch = if is_valid_hash(&epoch) {
                    epoch
                } else {
                    self.config.epoch.clone()
                };
                let t = Treasury {
                    id: treasury_id.clone(),
                    org_id: prep.org_id.clone(),
                    name,
                    contract,
                    epoch: resolved_epoch,
                    paused: false,
                    created_at: now_str.clone(),
                };
                s.treasuries.insert(
                    treasury_id.clone(),
                    TreasuryRow {
                        row_no,
                        treasury: t,
                        admins,
                        operators,
                        spend_suppressed: false,
                        lifetime_dispatched_by_asset: BTreeMap::new(),
                        daily_used_by_asset_day: BTreeMap::new(),
                    },
                );
                auth.seed_treasury(&prep.org_id, &treasury_id);
                let _ = append_audit(
                    &mut s,
                    &prep.org_id,
                    &treasury_id,
                    &prep.signer,
                    "treasury.created",
                    &ev_id,
                    prep_id,
                    &now_str,
                );
            }
            GovernanceAction::ActivatePolicy {
                treasury_id,
                policy_id,
                ..
            } => {
                let active_ids: Vec<String> = s
                    .policies
                    .values()
                    .filter(|p| {
                        p.policy.org_id == prep.org_id
                            && p.policy.treasury_id == treasury_id
                            && p.policy.id != policy_id
                            && matches!(p.policy.state, PolicyState::Active | PolicyState::Paused)
                    })
                    .map(|p| p.policy.id.clone())
                    .collect();
                for old_id in active_ids {
                    if let Some(old_p) = s.policies.get_mut(&old_id) {
                        old_p.policy.state = PolicyState::Revoked;
                        old_p.revision += 1;
                    }
                }
                if let Some(target) = s.policies.get_mut(&policy_id) {
                    if target.policy.state != PolicyState::Draft {
                        return Err("policy is not draft".to_owned());
                    }
                    target.policy.state = PolicyState::Active;
                    target.revision += 1;
                }
                // New policy activation voids unspent approvals on existing non-dispatched intents.
                for agg in s.intents.values_mut() {
                    if agg.intent.org_id == prep.org_id && agg.intent.treasury_id == treasury_id {
                        for app in agg.approvals.values_mut() {
                            if matches!(
                                app.state,
                                ApprovalState::Requested | ApprovalState::Approved
                            ) {
                                app.state = ApprovalState::Void;
                            }
                        }
                    }
                }
                let _ = append_audit(
                    &mut s,
                    &prep.org_id,
                    &treasury_id,
                    &prep.signer,
                    "policy.activated",
                    &ev_id,
                    prep_id,
                    &now_str,
                );
            }
            GovernanceAction::RevokePolicy {
                treasury_id,
                policy_id,
                ..
            } => {
                if let Some(target) = s.policies.get_mut(&policy_id) {
                    target.policy.state = PolicyState::Revoked;
                    target.revision += 1;
                }
                for agg in s.intents.values_mut() {
                    if agg.intent.org_id == prep.org_id
                        && agg.intent.treasury_id == treasury_id
                        && agg.intent.policy_id == policy_id
                    {
                        for app in agg.approvals.values_mut() {
                            if matches!(
                                app.state,
                                ApprovalState::Requested | ApprovalState::Approved
                            ) {
                                app.state = ApprovalState::Void;
                            }
                        }
                    }
                }
                let _ = append_audit(
                    &mut s,
                    &prep.org_id,
                    &treasury_id,
                    &prep.signer,
                    "policy.revoked",
                    &ev_id,
                    prep_id,
                    &now_str,
                );
            }
            GovernanceAction::CreateDelegation {
                treasury_id,
                delegation,
                grant_id,
            } => {
                let row_no = s.alloc_row_no();
                let del_id = delegation.id.clone();
                let uid = delegation.user_id.clone();
                s.delegations.insert(
                    del_id.clone(),
                    DelegationRow {
                        row_no,
                        delegation,
                        grant_id,
                    },
                );
                auth.seed_delegation(&prep.org_id, &treasury_id, &del_id, &uid, true);
                let _ = append_audit(
                    &mut s,
                    &prep.org_id,
                    &treasury_id,
                    &prep.signer,
                    "delegation.created",
                    &ev_id,
                    prep_id,
                    &now_str,
                );
            }
            GovernanceAction::RevokeDelegation {
                treasury_id,
                delegation_id,
            } => {
                if let Some(del) = s.delegations.get_mut(&delegation_id) {
                    del.delegation.revoked = true;
                    let uid = del.delegation.user_id.clone();
                    auth.seed_delegation(&prep.org_id, &treasury_id, &delegation_id, &uid, false);
                }
                let _ = append_audit(
                    &mut s,
                    &prep.org_id,
                    &treasury_id,
                    &prep.signer,
                    "delegation.revoked",
                    &ev_id,
                    prep_id,
                    &now_str,
                );
            }
            GovernanceAction::PauseTreasury { treasury_id } => {
                if let Some(tr) = s.treasuries.get_mut(&treasury_id) {
                    tr.treasury.paused = true;
                }
                for p in s.policies.values_mut() {
                    if p.policy.org_id == prep.org_id
                        && p.policy.treasury_id == treasury_id
                        && p.policy.state == PolicyState::Active
                    {
                        p.policy.state = PolicyState::Paused;
                        p.revision += 1;
                    }
                }
                let _ = append_audit(
                    &mut s,
                    &prep.org_id,
                    &treasury_id,
                    &prep.signer,
                    "treasury.paused",
                    &ev_id,
                    prep_id,
                    &now_str,
                );
            }
            GovernanceAction::ResumeTreasury { treasury_id } => {
                if let Some(tr) = s.treasuries.get_mut(&treasury_id) {
                    tr.treasury.paused = false;
                }
                for p in s.policies.values_mut() {
                    if p.policy.org_id == prep.org_id
                        && p.policy.treasury_id == treasury_id
                        && p.policy.state == PolicyState::Paused
                    {
                        p.policy.state = PolicyState::Active;
                        p.revision += 1;
                    }
                }
                let _ = append_audit(
                    &mut s,
                    &prep.org_id,
                    &treasury_id,
                    &prep.signer,
                    "treasury.resumed",
                    &ev_id,
                    prep_id,
                    &now_str,
                );
            }
            GovernanceAction::ApproveFunding {
                treasury_id,
                funding_digest,
                ..
            } => {
                // Funding approval records authorization only: NEVER pauses treasury and NEVER credits balance.
                let _ = append_audit(
                    &mut s,
                    &prep.org_id,
                    &treasury_id,
                    &prep.signer,
                    "funding.approved",
                    &if prep.tx_hash.is_some() {
                        ev_id.clone()
                    } else {
                        funding_digest
                    },
                    prep_id,
                    &now_str,
                );
            }
            GovernanceAction::LegacyQuarantined { .. } => {
                return Err("quarantined legacy preparation cannot auto-project".to_owned());
            }
            GovernanceAction::ApproveIntent {
                intent_id,
                approver_user_id,
                approver_wallet,
                digest,
                approve,
                expiry,
            } => {
                let Some((org_id, treasury_id, quote_id, policy_id)) =
                    s.intents.get(&intent_id).map(|a| {
                        (
                            a.intent.org_id.clone(),
                            a.intent.treasury_id.clone(),
                            a.intent.quote_id.clone(),
                            a.intent.policy_id.clone(),
                        )
                    })
                else {
                    return Err("missing intent".to_owned());
                };
                let threshold = s
                    .policies
                    .get(&policy_id)
                    .map(|p| p.policy.rules.threshold)
                    .unwrap_or(1);
                let _ = quote_id;
                let mut became_authorized = false;
                let mut became_cancelled = false;
                let mut prior_status_str = String::new();
                if let Some(agg) = s.intents.get_mut(&intent_id) {
                    agg.approvals.insert(
                        approver_user_id.clone(),
                        Approval {
                            id: derive_scoped_uuid(
                                b"ORBITRA/APP_REC/1",
                                &[&org_id, &intent_id, &approver_user_id],
                            ),
                            org_id: org_id.clone(),
                            intent_id: intent_id.clone(),
                            user_id: approver_user_id,
                            digest,
                            expiry,
                            state: if approve {
                                ApprovalState::Approved
                            } else {
                                ApprovalState::Void
                            },
                        },
                    );
                    if approve {
                        let approved_count = agg
                            .approvals
                            .values()
                            .filter(|a| a.state == ApprovalState::Approved)
                            .count() as u32;
                        if approved_count >= threshold
                            && agg.intent.status == Status::AwaitingApproval
                        {
                            agg.intent.status = Status::Authorized;
                            became_authorized = true;
                        }
                    } else if matches!(
                        agg.intent.status,
                        Status::Draft | Status::AwaitingApproval | Status::Authorized
                    ) {
                        prior_status_str = format!("{:?}", agg.intent.status).to_uppercase();
                        agg.intent.status = Status::Cancelled;
                        became_cancelled = true;
                    }
                }
                if became_authorized {
                    push_intent_transition(
                        &mut s,
                        &intent_id,
                        Machine::Proposal,
                        "AWAITING_APPROVAL",
                        "AUTHORIZED",
                        "ADMIN",
                        "orbitra.proposal.authorized.v1",
                        &ev_id,
                        &now_str,
                    );
                } else if became_cancelled {
                    push_intent_transition(
                        &mut s,
                        &intent_id,
                        Machine::Proposal,
                        &if prior_status_str == "AWAITINGAPPROVAL" {
                            "AWAITING_APPROVAL".to_owned()
                        } else {
                            prior_status_str
                        },
                        "CANCELLED",
                        "HUMAN",
                        "orbitra.proposal.cancelled.v1",
                        &ev_id,
                        &now_str,
                    );
                }
                let _ = append_audit(
                    &mut s,
                    &org_id,
                    &treasury_id,
                    &approver_wallet,
                    if approve {
                        "intent.approved"
                    } else {
                        "intent.voided"
                    },
                    &ev_id,
                    &intent_id,
                    &now_str,
                );
            }
            GovernanceAction::IntentPhase {
                intent_id, phase, ..
            } => {
                let (org_id, treasury_id, source_asset, gross, assisted) = {
                    let agg = s
                        .intents
                        .get(&intent_id)
                        .ok_or_else(|| "missing intent".to_owned())?;
                    (
                        agg.intent.org_id.clone(),
                        agg.intent.treasury_id.clone(),
                        agg.bound.source_asset.clone(),
                        agg.bound.gross as u128,
                        agg.assisted_funding,
                    )
                };
                match phase {
                    Phase::Reserve => {
                        if !assisted {
                            post_ledger(
                                &mut s,
                                &org_id,
                                &treasury_id,
                                &source_asset,
                                Bucket::Held,
                                Bucket::Free,
                                gross,
                                &ev_id,
                                &format!("reserve_hold:{intent_id}"),
                                &now_str,
                            )
                            .map_err(|e| quarantine_refused(&mut s, prep_id, e))?;
                            if let Some(agg) = s.intents.get_mut(&intent_id) {
                                agg.reservation = Some(Reservation {
                                    id: derive_scoped_uuid(
                                        b"ORBITRA/RES/1",
                                        &[&org_id, &intent_id],
                                    ),
                                    org_id: org_id.clone(),
                                    intent_id: intent_id.clone(),
                                    gross: gross.to_string(),
                                    asset: source_asset.clone(),
                                    expires_at: agg.intent.deadline.clone(),
                                    state: ReservationState::Held,
                                });
                                agg.intent.status = Status::Reserved;
                            }
                            push_intent_transition(
                                &mut s,
                                &intent_id,
                                Machine::Reservation,
                                "NONE",
                                "HELD",
                                "CONTRACT",
                                "orbitra.reservation.held.v1",
                                &ev_id,
                                &now_str,
                            );
                        }
                    }
                    Phase::Dispatch => {
                        let had_hold = s
                            .intents
                            .get(&intent_id)
                            .and_then(|a| a.reservation.as_ref())
                            .is_some_and(|r| r.state == ReservationState::Held);
                        let from_bucket = if had_hold { Bucket::Held } else { Bucket::Free };
                        post_ledger(
                            &mut s,
                            &org_id,
                            &treasury_id,
                            &source_asset,
                            Bucket::Transit,
                            from_bucket,
                            gross,
                            &ev_id,
                            &format!("source_transit:{intent_id}"),
                            &now_str,
                        )
                        .map_err(|e| quarantine_refused(&mut s, prep_id, e))?;
                        let route = s.intents.get(&intent_id).unwrap().bound.route;
                        if let Some(agg) = s.intents.get_mut(&intent_id) {
                            if let Some(ref mut r) = agg.reservation {
                                r.state = ReservationState::Used;
                            }
                            agg.intent.status = Status::Pending;
                        }
                        if let Some(tr) = s.treasuries.get_mut(&treasury_id) {
                            let cur = tr
                                .lifetime_dispatched_by_asset
                                .get(&source_asset)
                                .copied()
                                .unwrap_or(0);
                            tr.lifetime_dispatched_by_asset
                                .insert(source_asset.clone(), cur.saturating_add(gross));
                            let day = now_secs / SECONDS_PER_DAY;
                            let dcur = tr
                                .daily_used_by_asset_day
                                .get(&(source_asset.clone(), day))
                                .copied()
                                .unwrap_or(0);
                            tr.daily_used_by_asset_day
                                .insert((source_asset.clone(), day), dcur.saturating_add(gross));
                        }
                        push_intent_transition(
                            &mut s,
                            &intent_id,
                            Machine::Proposal,
                            "AUTHORIZED",
                            "DISPATCHED",
                            "CHAIN",
                            "orbitra.proposal.dispatched.v1",
                            &ev_id,
                            &now_str,
                        );
                        if had_hold {
                            push_intent_transition(
                                &mut s,
                                &intent_id,
                                Machine::Reservation,
                                "HELD",
                                "USED",
                                "CONTRACT",
                                "orbitra.reservation.used.v1",
                                &ev_id,
                                &now_str,
                            );
                        }
                        push_intent_transition(
                            &mut s,
                            &intent_id,
                            Machine::Source,
                            "SUBMITTED",
                            "FINALIZED",
                            "INDEXER",
                            "orbitra.source.finalized.v1",
                            &ev_id,
                            &now_str,
                        );
                        push_intent_transition(
                            &mut s,
                            &intent_id,
                            Machine::Delivery,
                            "NONE",
                            "PENDING",
                            "INDEXER",
                            "orbitra.delivery.pending.v1",
                            &ev_id,
                            &now_str,
                        );
                        let _ = route;
                    }
                    Phase::Void => {
                        let had_hold = s
                            .intents
                            .get(&intent_id)
                            .and_then(|a| a.reservation.as_ref())
                            .is_some_and(|r| r.state == ReservationState::Held);
                        if had_hold {
                            post_ledger(
                                &mut s,
                                &org_id,
                                &treasury_id,
                                &source_asset,
                                Bucket::Free,
                                Bucket::Held,
                                gross,
                                &ev_id,
                                &format!("reserve_release:{intent_id}"),
                                &now_str,
                            )
                            .map_err(|e| quarantine_refused(&mut s, prep_id, e))?;
                        }
                        if let Some(agg) = s.intents.get_mut(&intent_id) {
                            if let Some(ref mut r) = agg.reservation {
                                r.state = ReservationState::Released;
                            }
                            agg.intent.status = Status::Cancelled;
                        }
                        if had_hold {
                            push_intent_transition(
                                &mut s,
                                &intent_id,
                                Machine::Reservation,
                                "HELD",
                                "RELEASED",
                                "CONTRACT",
                                "orbitra.reservation.released.v1",
                                &ev_id,
                                &now_str,
                            );
                        }
                        push_intent_transition(
                            &mut s,
                            &intent_id,
                            Machine::Proposal,
                            "AUTHORIZED",
                            "CANCELLED",
                            "HUMAN",
                            "orbitra.proposal.cancelled.v1",
                            &ev_id,
                            &now_str,
                        );
                    }
                    _ => {}
                }
                let _ = append_audit(
                    &mut s,
                    &org_id,
                    &treasury_id,
                    &prep.signer,
                    "intent.phase.finalized",
                    &ev_id,
                    &intent_id,
                    &now_str,
                );
            }
            GovernanceAction::IntentRetry {
                intent_id, attempt, ..
            } => {
                let (org_id, treasury_id) = {
                    let agg = s
                        .intents
                        .get(&intent_id)
                        .ok_or_else(|| "missing intent".to_owned())?;
                    (agg.intent.org_id.clone(), agg.intent.treasury_id.clone())
                };
                if let Some(agg) = s.intents.get_mut(&intent_id) {
                    agg.intent.status = Status::RetryPending;
                    agg.last_action_attempt = attempt;
                }
                push_intent_transition(
                    &mut s,
                    &intent_id,
                    Machine::Action,
                    "ACTION_FAILED",
                    "RETRY_PENDING",
                    "BENEFICIARY",
                    "orbitra.action.retry_pending.v1",
                    &ev_id,
                    &now_str,
                );
                let _ = append_audit(
                    &mut s,
                    &org_id,
                    &treasury_id,
                    &prep.signer,
                    "intent.retry.submitted",
                    &ev_id,
                    &intent_id,
                    &now_str,
                );
            }
            GovernanceAction::IntentReclaim { intent_id, .. } => {
                let (org_id, treasury_id, dest_asset, claim_amt) = {
                    let agg = s
                        .intents
                        .get(&intent_id)
                        .ok_or_else(|| "missing intent".to_owned())?;
                    let amt = agg
                        .recovery_claims
                        .iter()
                        .filter(|c| c.state == ClaimState::Recoverable)
                        .filter_map(|c| parse_canonical_amount(&c.remaining).ok())
                        .sum::<u128>();
                    (
                        agg.intent.org_id.clone(),
                        agg.intent.treasury_id.clone(),
                        agg.bound.destination_asset.clone(),
                        amt,
                    )
                };
                // SET-07: never debit more than the isolated claim bucket of this org, treasury and asset holds.
                let claim_bucket = s
                    .ledger
                    .iter()
                    .filter(|r| {
                        r.entry.org_id == org_id
                            && r.entry.treasury_id == treasury_id
                            && r.entry.asset == dest_asset
                    })
                    .fold(0i128, |acc, r| {
                        let a = parse_canonical_amount(&r.entry.amount).unwrap_or(0) as i128;
                        acc + if r.entry.debit == Bucket::Claim { a } else { 0 }
                            - if r.entry.credit == Bucket::Claim {
                                a
                            } else {
                                0
                            }
                    });
                // Per leg: this intent's own funded claim bounds the debit, whatever other intents hold.
                let leg_claim =
                    intent_claim_funded(&s, &org_id, &treasury_id, &intent_id, &dest_asset);
                if claim_amt as i128 > claim_bucket || claim_amt > leg_claim {
                    if let Some(p) = s.preparations.get_mut(prep_id) {
                        p.projection_state = "QUARANTINED".to_owned();
                        p.quarantine_reason = Some("RECLAIM_EXCEEDS_ISOLATED_CLAIM".to_owned());
                    }
                    return Err("reclaim exceeds isolated claim balance".to_owned());
                }
                if claim_amt > 0 {
                    post_ledger(
                        &mut s,
                        &org_id,
                        &treasury_id,
                        &dest_asset,
                        Bucket::Beneficiary,
                        Bucket::Claim,
                        claim_amt,
                        &ev_id,
                        &format!("claim_reclaim:{intent_id}"),
                        &now_str,
                    )
                    .map_err(|e| quarantine_refused(&mut s, prep_id, e))?;
                }
                if let Some(agg) = s.intents.get_mut(&intent_id) {
                    for c in &mut agg.recovery_claims {
                        c.state = ClaimState::Reclaimed;
                        c.remaining = "0".to_owned();
                    }
                    agg.intent.status = Status::Reclaimed;
                }
                push_intent_transition(
                    &mut s,
                    &intent_id,
                    Machine::Recovery,
                    "RECOVERABLE",
                    "RECLAIMED",
                    "BENEFICIARY",
                    "orbitra.recovery.reclaimed.v1",
                    &ev_id,
                    &now_str,
                );
                let _ = append_audit(
                    &mut s,
                    &org_id,
                    &treasury_id,
                    &prep.signer,
                    "intent.reclaimed",
                    &ev_id,
                    &intent_id,
                    &now_str,
                );
            }
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
pub fn push_intent_transition(
    s: &mut BackendStore,
    intent_id: &str,
    machine: Machine,
    prior: &str,
    next: &str,
    actor: &str,
    event_type: &str,
    evidence_id: &str,
    now_str: &str,
) {
    let Some(agg) = s.intents.get_mut(intent_id) else {
        return;
    };
    agg.intent.revision += 1;
    let rev = agg.intent.revision;
    let tr = Transition {
        id: derive_scoped_uuid(
            b"ORBITRA/TRANSITION/1",
            &[
                &agg.intent.org_id,
                intent_id,
                &rev.to_string(),
                next,
                evidence_id,
            ],
        ),
        org_id: agg.intent.org_id.clone(),
        subject_id: intent_id.to_owned(),
        machine,
        prior: prior.to_owned(),
        next: next.to_owned(),
        actor: actor.to_owned(),
        r#type: event_type.to_owned(),
        revision: rev,
        evidence_id: evidence_id.to_owned(),
        attempt: agg.last_action_attempt,
        effective_at: now_str.to_owned(),
        observed_at: now_str.to_owned(),
    };
    agg.transitions.push(tr);
}

/// Claim funded by one intent's destination leg (ledger entry keyed by that intent), isolated by org,
/// treasury, asset and intent.
pub fn intent_claim_funded(
    s: &BackendStore,
    org_id: &str,
    treasury_id: &str,
    intent_id: &str,
    asset: &str,
) -> u128 {
    let Some(agg) = s.intents.get(intent_id) else {
        return 0;
    };
    let Some(dst_tx) = agg
        .receipt
        .as_ref()
        .and_then(|r| agg.chain_txs.iter().find(|t| t.id == r.tx_id))
        .map(|t| t.tx_hash.as_str())
    else {
        return 0;
    };
    let key = derive_scoped_hash(
        b"ORBITRA/POST/1",
        &[
            org_id,
            treasury_id,
            &format!("dest_claim_funded:{intent_id}"),
            dst_tx,
        ],
    );
    s.ledger
        .iter()
        .filter(|r| {
            r.entry.org_id == org_id
                && r.entry.treasury_id == treasury_id
                && r.entry.asset == asset
                && r.entry.posting_key == key
                && r.entry.debit == Bucket::Claim
        })
        .map(|r| parse_canonical_amount(&r.entry.amount).unwrap_or(0))
        .sum()
}

/// Observed-fact id a payment allocation binds to: one destination receipt of one intent.
pub fn settlement_fact_id(org_id: &str, intent_id: &str, message_key: &str) -> String {
    derive_scoped_hash(b"ORBITRA/FACT/1", &[org_id, intent_id, message_key])
}

/// Per-asset debit and credit totals of one leg journal.
#[derive(Clone, Debug, serde::Serialize)]
pub struct AssetBalanceTotals {
    pub asset: String,
    pub debit: String,
    pub credit: String,
}

/// Balanced journal of one settled leg, read from the immutable ledger and the intent evidence.
#[derive(Clone, Debug)]
pub struct SettlementFacts {
    pub intent_id: String,
    /// Intent digest, which is the leg id a payment allocation names.
    pub leg_id: String,
    /// Destination address the receipt credited, and the one the intent bound.
    pub beneficiary: String,
    pub bound_beneficiary: [u8; 20],
    pub receipt_asset: String,
    pub source_asset: String,
    pub destination_asset: String,
    pub gross: u128,
    pub fee: u128,
    pub net: u128,
    pub received: u128,
    pub liability: u128,
    pub disposition: &'static str,
    pub source_tx: Option<String>,
    pub destination_tx: String,
    pub entries: Vec<LedgerEntry>,
    pub totals: Vec<AssetBalanceTotals>,
    pub balanced: bool,
}

/// Resolve the receipt a fact id names inside one org and treasury. None when no receipt matches.
pub fn settlement_facts(
    s: &BackendStore,
    org_id: &str,
    treasury_id: &str,
    fact_id: &str,
) -> Option<SettlementFacts> {
    let agg = s.intents.values().find(|a| {
        a.intent.org_id == org_id
            && a.intent.treasury_id == treasury_id
            && a.receipt.is_some()
            && a.provider_message.as_ref().is_some_and(|m| {
                settlement_fact_id(org_id, &a.intent.id, &m.message_key) == fact_id
            })
    })?;
    let receipt = agg.receipt.as_ref()?;
    let dst = agg.chain_txs.iter().find(|t| t.id == receipt.tx_id)?;
    let src = agg.chain_txs.iter().find(|t| t.id != receipt.tx_id);
    let id = &agg.intent.id;
    // Only the action run in the receipt's own transaction: a retry replaces the receipt, not the history.
    let completed = agg
        .dest_actions
        .iter()
        .filter(|d| d.tx_id == receipt.tx_id)
        .all(|d| d.result == orbitra_rail_common::Outcome::Confirmed);
    let keys: Vec<String> = [
        format!("source_fee:{id}"),
        format!("source_settled:{id}"),
        format!("dest_credit_complete:{id}"),
        format!("dest_claim_funded:{id}"),
    ]
    .iter()
    .map(|leg| derive_scoped_hash(b"ORBITRA/POST/1", &[org_id, treasury_id, leg, &dst.tx_hash]))
    .collect();
    let entries: Vec<LedgerEntry> = s
        .ledger
        .iter()
        .filter(|r| {
            r.entry.org_id == org_id
                && r.entry.treasury_id == treasury_id
                && keys.contains(&r.entry.posting_key)
        })
        .map(|r| r.entry.clone())
        .collect();
    let sum = |f: &dyn Fn(&LedgerEntry) -> bool| -> u128 {
        entries
            .iter()
            .filter(|e| f(e))
            .map(|e| parse_canonical_amount(&e.amount).unwrap_or(0))
            .sum()
    };
    let src_asset = agg.bound.source_asset.clone();
    let dst_asset = agg.bound.destination_asset.clone();
    let gross = agg.bound.gross.max(0) as u128;
    let fee = sum(&|e| e.debit == Bucket::Fees);
    let net = sum(&|e| e.debit == Bucket::Bridge);
    let received = sum(&|e| matches!(e.debit, Bucket::Beneficiary | Bucket::Claim));
    let funded = sum(&|e| e.debit == Bucket::Claim);
    // Payouts of this intent's claim carry their own evidence id, so the key is rebuilt per row.
    let paid = |leg: &str| -> u128 {
        let leg = format!("{leg}:{id}");
        s.ledger
            .iter()
            .map(|r| &r.entry)
            .filter(|e| {
                e.org_id == org_id
                    && e.treasury_id == treasury_id
                    && e.asset == dst_asset
                    && e.credit == Bucket::Claim
                    && e.posting_key
                        == derive_scoped_hash(
                            b"ORBITRA/POST/1",
                            &[org_id, treasury_id, &leg, &e.evidence_id],
                        )
            })
            .map(|e| parse_canonical_amount(&e.amount).unwrap_or(0))
            .sum()
    };
    // A claim the action later spent completes the leg; one paid back does not.
    let applied = paid("claim_applied");
    let liability = funded.saturating_sub(applied + paid("claim_reclaim"));
    let mut totals: Vec<AssetBalanceTotals> = Vec::new();
    for e in &entries {
        let a = parse_canonical_amount(&e.amount).unwrap_or(0);
        if !totals.iter().any(|t| t.asset == e.asset) {
            totals.push(AssetBalanceTotals {
                asset: e.asset.clone(),
                debit: "0".to_owned(),
                credit: "0".to_owned(),
            });
        }
        let t = totals.iter_mut().find(|t| t.asset == e.asset)?;
        // every entry debits one bucket and credits another by the same amount, so totals are per entry
        t.debit = (t.debit.parse::<u128>().ok()? + a).to_string();
        t.credit = (t.credit.parse::<u128>().ok()? + a).to_string();
    }
    let balanced = totals.iter().all(|t| t.debit == t.credit)
        && fee.checked_add(net) == Some(gross)
        && received == parse_canonical_amount(&receipt.actual).unwrap_or(u128::MAX);
    Some(SettlementFacts {
        intent_id: id.clone(),
        leg_id: agg.intent.digest.clone(),
        beneficiary: receipt.beneficiary.clone(),
        bound_beneficiary: agg.bound.beneficiary,
        receipt_asset: receipt.asset.clone(),
        source_asset: src_asset,
        destination_asset: dst_asset,
        gross,
        fee,
        net,
        received,
        liability,
        // A funded claim can have no action row at all, so `completed` is vacuous for it.
        disposition: match (funded > 0, liability == 0) {
            (false, _) if completed => "COMPLETED",
            (true, true) if applied > 0 => "COMPLETED",
            (true, true) => "RECLAIMED",
            _ => "CLAIM_FUNDED",
        },
        source_tx: src.map(|t| t.tx_hash.clone()),
        destination_tx: dst.tx_hash.clone(),
        entries,
        totals,
        balanced,
    })
}

pub const LEDGER_IDEMPOTENCY_CONFLICT: &str = "LEDGER_IDEMPOTENCY_CONFLICT";

fn quarantine_refused(s: &mut BackendStore, prep_id: &str, reason: String) -> String {
    if let Some(p) = s.preparations.get_mut(prep_id) {
        p.projection_state = "QUARANTINED".to_owned();
        p.quarantine_reason = Some(reason.clone());
    }
    reason
}

/// Ok(true): identical posting already exists. Ok(false): new. Err: invalid, or the same posting key
/// already holds different content (never silently replaced). Used to pre-validate a whole unit of work.
#[allow(clippy::too_many_arguments)]
pub fn ledger_posting_check(
    s: &BackendStore,
    org_id: &str,
    treasury_id: &str,
    asset: &str,
    debit: &Bucket,
    credit: &Bucket,
    amount: u128,
    evidence_id: &str,
    leg: &str,
) -> Result<bool, String> {
    if amount == 0 || debit == credit {
        return Err("invalid ledger posting".to_owned());
    }
    let posting_key =
        derive_scoped_hash(b"ORBITRA/POST/1", &[org_id, treasury_id, leg, evidence_id]);
    if !s
        .ledger_posting_keys
        .contains(&(org_id.to_owned(), posting_key.clone()))
    {
        return Ok(false);
    }
    // shortcut: linear scan of the in-memory ledger, add a key index when volumes need it.
    let same = s.ledger.iter().any(|r| {
        let e = &r.entry;
        e.org_id == org_id
            && e.posting_key == posting_key
            && e.treasury_id == treasury_id
            && e.asset == asset
            && e.debit == *debit
            && e.credit == *credit
            && e.amount == amount.to_string()
    });
    if same {
        Ok(true)
    } else {
        Err(LEDGER_IDEMPOTENCY_CONFLICT.to_owned())
    }
}

#[allow(clippy::too_many_arguments)]
pub fn post_ledger(
    s: &mut BackendStore,
    org_id: &str,
    treasury_id: &str,
    asset: &str,
    debit: Bucket,
    credit: Bucket,
    amount: u128,
    evidence_id: &str,
    leg: &str,
    occurred_at: &str,
) -> Result<(), String> {
    if ledger_posting_check(
        s,
        org_id,
        treasury_id,
        asset,
        &debit,
        &credit,
        amount,
        evidence_id,
        leg,
    )? {
        return Ok(());
    }
    let posting_key =
        derive_scoped_hash(b"ORBITRA/POST/1", &[org_id, treasury_id, leg, evidence_id]);
    let dk = (org_id.to_owned(), posting_key.clone());
    let row_no = s.alloc_row_no();
    // Random, so an exported id cannot be derived from org and intent ids (AUD-07).
    // Idempotency is carried by the posting key alone.
    let mut raw = [0u8; 16];
    getrandom::getrandom(&mut raw).expect("OS CSPRNG unavailable");
    let id = crate::auth::format_uuid_v4(&raw);
    s.ledger_posting_keys.insert(dk);
    s.ledger.push(LedgerRow {
        row_no,
        entry: LedgerEntry {
            id,
            org_id: org_id.to_owned(),
            treasury_id: treasury_id.to_owned(),
            asset: asset.to_owned(),
            debit,
            credit,
            amount: amount.to_string(),
            evidence_id: evidence_id.to_owned(),
            posting_key,
            occurred_at: occurred_at.to_owned(),
        },
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn append_audit(
    s: &mut BackendStore,
    org_id: &str,
    treasury_id: &str,
    actor: &str,
    kind: &str,
    evidence_id: &str,
    trace_id: &str,
    occurred_at: &str,
) -> AuditEvent {
    let head_key = (org_id.to_owned(), treasury_id.to_owned());
    let previous = s
        .audit_heads
        .get(&head_key)
        .cloned()
        .unwrap_or_else(|| ZERO_HASH.to_owned());
    let row_no = s.alloc_row_no();
    let trace_uuid = if is_valid_uuid_v4(trace_id) {
        trace_id.to_owned()
    } else {
        derive_scoped_uuid(b"ORBITRA/TRACE/1", &[org_id, treasury_id, trace_id])
    };
    let mut event = AuditEvent {
        id: String::new(),
        org_id: org_id.to_owned(),
        treasury_id: treasury_id.to_owned(),
        actor: actor.to_owned(),
        kind: kind.to_owned(),
        evidence_id: evidence_id.to_owned(),
        previous,
        digest: String::new(),
        trace_id: trace_uuid,
        occurred_at: occurred_at.to_owned(),
    };
    seal_audit(&mut event, row_no);
    s.audit_heads.insert(head_key, event.digest.clone());
    s.audit.push(AuditRow {
        row_no,
        event: event.clone(),
    });
    event
}

/// Derive the event's id and digest from its content and `previous` link.
pub(crate) fn seal_audit(e: &mut AuditEvent, row_no: u64) {
    e.id = derive_scoped_uuid(
        b"ORBITRA/AUDIT_ID/1",
        &[
            &e.org_id,
            &e.treasury_id,
            &e.previous,
            &e.kind,
            &row_no.to_string(),
        ],
    );
    e.digest = derive_scoped_hash(
        b"ORBITRA/AUDIT/1",
        &[
            &e.id,
            &e.org_id,
            &e.treasury_id,
            &e.actor,
            &e.kind,
            &e.evidence_id,
            &e.previous,
            &e.trace_id,
            &e.occurred_at,
        ],
    );
}

// ---- Shared error constructors, query/cursor snapshot pagination, and idempotency helpers ----

pub fn api_error(
    status: StatusCode,
    code: ErrorCode,
    message: &str,
    next_step: &str,
    trace_id: String,
) -> ApiError {
    ApiError {
        status,
        body: Error {
            code,
            message: message.to_owned(),
            next_step: next_step.to_owned(),
            retryable: false,
            trace_id,
        },
        retry_after: None,
    }
}

pub fn state_conflict(trace_id: impl Into<String>) -> ApiError {
    api_error(
        StatusCode::CONFLICT,
        ErrorCode::StateConflict,
        "The operation changed.",
        "Refresh the timeline.",
        trace_id.into(),
    )
}

pub fn stale_quote(trace_id: impl Into<String>) -> ApiError {
    api_error(
        StatusCode::CONFLICT,
        ErrorCode::StaleQuote,
        "The quote expired.",
        "Request a new quote.",
        trace_id.into(),
    )
}

pub fn submission_unknown_err(trace_id: impl Into<String>) -> ApiError {
    api_error(
        StatusCode::CONFLICT,
        ErrorCode::SubmissionUnknown,
        "Submission remains unresolved.",
        "Inspect the original transaction.",
        trace_id.into(),
    )
}

pub fn unsupported_route(trace_id: impl Into<String>) -> ApiError {
    api_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::UnsupportedRoute,
        "This route is unavailable.",
        "Review supported routes.",
        trace_id.into(),
    )
}

#[derive(Clone, Debug)]
pub struct SnapshotPageQuery {
    pub limit: usize,
    pub status_filter: Option<Status>,
    pub snapshot_seq: Option<u64>,
    pub last_seq: u64,
    pub last_id: String,
}

pub fn parse_snapshot_query(
    raw_query: Option<&str>,
    org_id: &str,
    route_tag: &str,
    allow_status: bool,
    now_secs: u64,
    trace_id: &str,
) -> Result<SnapshotPageQuery, ApiError> {
    let mut cursor: Option<String> = None;
    let mut limit: Option<usize> = None;
    let mut status_filter: Option<Status> = None;
    let mut status_raw = String::new();

    if let Some(raw) = raw_query {
        if !raw.is_empty() {
            for pair in raw.split('&') {
                if pair.is_empty() {
                    return Err(ApiError::invalid_request(trace_id));
                }
                let (k_raw, v_raw) = pair
                    .split_once('=')
                    .ok_or_else(|| ApiError::invalid_request(trace_id))?;
                let key =
                    percent_decode(k_raw).ok_or_else(|| ApiError::invalid_request(trace_id))?;
                let val =
                    percent_decode(v_raw).ok_or_else(|| ApiError::invalid_request(trace_id))?;
                match key.as_str() {
                    "cursor" => {
                        if cursor.is_some() || val.is_empty() || val.len() > 1024 {
                            return Err(ApiError::invalid_request(trace_id));
                        }
                        cursor = Some(val);
                    }
                    "limit" => {
                        if limit.is_some() {
                            return Err(ApiError::invalid_request(trace_id));
                        }
                        let parsed = val
                            .parse::<usize>()
                            .map_err(|_| ApiError::invalid_request(trace_id))?;
                        if !(1..=100).contains(&parsed) {
                            return Err(ApiError::invalid_request(trace_id));
                        }
                        limit = Some(parsed);
                    }
                    "status" if allow_status => {
                        if status_filter.is_some() {
                            return Err(ApiError::invalid_request(trace_id));
                        }
                        let parsed = parse_status_str(&val)
                            .ok_or_else(|| ApiError::invalid_request(trace_id))?;
                        status_raw = val;
                        status_filter = Some(parsed);
                    }
                    _ => return Err(ApiError::invalid_request(trace_id)),
                }
            }
        }
    }

    let filter_hash = derive_scoped_hash(b"ORBITRA/QUERY/1", &[route_tag, &status_raw]);
    let (snapshot_seq, last_seq, last_id) = if let Some(ref tok) = cursor {
        let raw = base64url_decode(tok).ok_or_else(|| ApiError::invalid_request(trace_id))?;
        let text = std::str::from_utf8(&raw).map_err(|_| ApiError::invalid_request(trace_id))?;
        let parts: Vec<&str> = text.split('|').collect();
        if parts.len() != 7 || parts[0] != "v2" {
            return Err(ApiError::invalid_request(trace_id));
        }
        if parts[1] != org_id {
            return Err(ApiError::not_found(trace_id));
        }
        if parts[2] != filter_hash {
            return Err(ApiError::invalid_request(trace_id));
        }
        let snap: u64 = parts[3]
            .parse()
            .map_err(|_| ApiError::invalid_request(trace_id))?;
        let l_seq: u64 = parts[4]
            .parse()
            .map_err(|_| ApiError::invalid_request(trace_id))?;
        let l_id = parts[5].to_owned();
        let exp: u64 = parts[6]
            .parse()
            .map_err(|_| ApiError::invalid_request(trace_id))?;
        if now_secs > exp {
            return Err(ApiError::invalid_request(trace_id));
        }
        (Some(snap), l_seq, l_id)
    } else {
        (None, 0, String::new())
    };

    Ok(SnapshotPageQuery {
        limit: limit.unwrap_or(25),
        status_filter,
        snapshot_seq,
        last_seq,
        last_id,
    })
}

pub fn encode_snapshot_cursor(
    org_id: &str,
    route_tag: &str,
    status_raw: &str,
    snapshot_seq: u64,
    last_seq: u64,
    last_id: &str,
    now_secs: u64,
) -> String {
    let filter_hash = derive_scoped_hash(b"ORBITRA/QUERY/1", &[route_tag, status_raw]);
    let exp = now_secs.saturating_add(CURSOR_TTL_SECS);
    let raw = format!("v2|{org_id}|{filter_hash}|{snapshot_seq}|{last_seq}|{last_id}|{exp}");
    base64url_encode(raw.as_bytes())
}

pub async fn page_response<T>(
    items: Vec<T>,
    next: &str,
    trace_id: &str,
) -> Result<Response, ApiError>
where
    Json<Vec<T>>: IntoResponse,
{
    let items_bytes = axum::body::to_bytes(Json(items).into_response().into_body(), 4_194_304)
        .await
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    let items_str = std::str::from_utf8(&items_bytes)
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    let next_bytes = axum::body::to_bytes(Json(next).into_response().into_body(), 4_096)
        .await
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    let next_str =
        std::str::from_utf8(&next_bytes).map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    let payload = format!(r#"{{"items":{items_str},"next":{next_str}}}"#);
    let mut resp = (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        payload,
    )
        .into_response();
    apply_private_headers(resp.headers_mut());
    Ok(resp)
}

pub fn json_private_response<'a, T: 'a>(status: StatusCode, val: &'a T) -> Response
where
    Json<&'a T>: IntoResponse,
{
    let mut resp = (status, Json(val)).into_response();
    apply_private_headers(resp.headers_mut());
    resp
}

pub async fn serialize_json_str<'a, T: 'a>(val: &'a T, trace_id: &str) -> Result<String, ApiError>
where
    Json<&'a T>: IntoResponse,
{
    let bytes = axum::body::to_bytes(Json(val).into_response().into_body(), 1_048_576)
        .await
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    String::from_utf8(bytes.to_vec()).map_err(|_| ApiError::dependency_unavailable(trace_id))
}

pub struct AuthMutation {
    pub session: VerifiedSession,
    pub headers: HeaderMap,
    pub idem_key: Option<String>,
    pub body_bytes: axum::body::Bytes,
    pub fingerprint: [u8; 32],
    /// Names this request's own orb_idempotency row, so its later transactions do not conflict.
    pub claim: String,
}

/// One idempotency key, to be written in the same transaction as the effect it guards.
#[derive(Clone, Debug)]
pub struct IdemClaim {
    pub org_id: String,
    pub user_id: String,
    pub op: String,
    pub key: String,
    pub body_hash: String,
    pub claim: String,
    pub expires_at: u64,
}

impl AuthMutation {
    pub fn idem_claim(&self, auth: &AuthState, op: &str) -> Option<IdemClaim> {
        Some(IdemClaim {
            org_id: self.session.user.org_id.clone(),
            user_id: self.session.user.id.clone(),
            op: op.to_owned(),
            key: self.idem_key.clone()?,
            body_hash: format!("0x{}", crate::auth::hex_lower(&self.fingerprint)),
            claim: self.claim.clone(),
            expires_at: auth.now_secs().saturating_add(IDEMPOTENCY_TTL_SECS),
        })
    }
}

pub fn auth_read(
    state: &AuthState,
    headers: &HeaderMap,
    perm: Permission,
    restrict_agent: bool,
    trace_id: &str,
) -> Result<VerifiedSession, ApiError> {
    let session = verify_session(state, headers, trace_id)?;
    if !role_permits(&session.user.role, perm) {
        return Err(ApiError::forbidden(trace_id));
    }
    if restrict_agent && session.user.role == Role::Agent {
        return Err(ApiError::forbidden(trace_id));
    }
    Ok(session)
}

pub async fn auth_read_fresh(
    state: &AuthState,
    backend: &BackendState,
    headers: &HeaderMap,
    perm: Permission,
    restrict_agent: bool,
    trace_id: &str,
) -> Result<VerifiedSession, ApiError> {
    let session = auth_read(state, headers, perm, restrict_agent, trace_id)?;
    backend.maybe_refresh_org(state, &session.user.org_id).await;
    Ok(session)
}

pub async fn auth_mutation(
    state: &AuthState,
    backend: &BackendState,
    req: Request,
    perm: Permission,
    require_csrf_and_idem: bool,
    agent_treasury_scope: Option<&str>,
    trace_id: &str,
) -> Result<AuthMutation, ApiError> {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let headers = req.headers().clone();
    verify_origin(state, &headers, trace_id)?;
    let session = verify_session(state, &headers, trace_id)?;
    if require_csrf_and_idem {
        verify_csrf(&session, &headers, trace_id)?;
    }
    backend.maybe_refresh_org(state, &session.user.org_id).await;
    if !role_permits(&session.user.role, perm) {
        return Err(ApiError::forbidden(trace_id));
    }
    if session.user.role == Role::Agent
        && matches!(perm, Permission::Proposer | Permission::Planner)
    {
        let now = state.now_secs();
        let has_in_auth = state.agent_has_active_grant(
            &session.user.org_id,
            &session.user.id,
            agent_treasury_scope,
        );
        let has_in_backend = {
            let s = backend.store.read().expect("backend read lock");
            s.delegations.values().any(|d| {
                d.delegation.org_id == session.user.org_id
                    && d.delegation.user_id == session.user.id
                    && !d.delegation.revoked
                    && agent_treasury_scope.is_none_or(|tid| d.delegation.treasury_id == tid)
                    && parse_rfc3339_utc_seconds(&d.delegation.expires_at)
                        .is_ok_and(|exp| now < exp)
            })
        };
        if !has_in_auth && !has_in_backend {
            return Err(ApiError::forbidden(trace_id));
        }
    }
    let body_bytes = read_limited_body(req, trace_id).await?;
    let idem_key = if require_csrf_and_idem {
        Some(extract_idempotency_key(&headers, trace_id)?)
    } else {
        None
    };
    let fingerprint = request_fingerprint(&method, &path, &body_bytes);
    Ok(AuthMutation {
        session,
        headers,
        idem_key,
        body_bytes,
        fingerprint,
        claim: state.new_uuid(),
    })
}

pub fn lookup_idem(
    auth: &AuthState,
    backend: &BackendState,
    ctx: &AuthMutation,
    op_name: &str,
    trace_id: &str,
) -> Result<Option<Response>, ApiError> {
    let Some(key) = ctx.idem_key.as_deref() else {
        return Ok(None);
    };
    if let Some((status, json)) = auth.lookup_idempotency(
        &ctx.session.user.org_id,
        &ctx.session.user.id,
        op_name,
        key,
        ctx.fingerprint,
        trace_id,
    )? {
        return Ok(Some(json_cached_response(status, json)));
    }
    let now = auth.now_secs();
    let s = backend.store.read().expect("backend read lock");
    let rec_key = (
        ctx.session.user.org_id.clone(),
        ctx.session.user.id.clone(),
        op_name.to_owned(),
        key.to_owned(),
    );
    if let Some(rec) = s.idempotency.get(&rec_key) {
        if now <= rec.expires_at {
            if rec.body_hash != ctx.fingerprint {
                return Err(ApiError::idempotency_mismatch(trace_id));
            }
            return Ok(Some(json_cached_response(
                rec.status,
                rec.response_json.clone(),
            )));
        }
    }
    Ok(None)
}

pub fn save_idem(
    auth: &AuthState,
    backend: &BackendState,
    ctx: &AuthMutation,
    op_name: &str,
    status: StatusCode,
    response_json: String,
) {
    let Some(key) = ctx.idem_key.as_deref() else {
        return;
    };
    let expires_at = auth.now_secs().saturating_add(IDEMPOTENCY_TTL_SECS);
    let rec = IdempotencyRecord {
        body_hash: ctx.fingerprint,
        status,
        response_json: response_json.clone(),
        expires_at,
    };
    auth.seed_idempotency(
        &ctx.session.user.org_id,
        &ctx.session.user.id,
        op_name,
        key,
        rec.clone(),
    );
    let mut s = backend.store.write().expect("backend write lock");
    s.idempotency.insert(
        (
            ctx.session.user.org_id.clone(),
            ctx.session.user.id.clone(),
            op_name.to_owned(),
            key.to_owned(),
        ),
        rec,
    );
    if backend.pg.is_some() {
        s.pending_claims.extend(ctx.idem_claim(auth, op_name));
    }
}

pub fn check_treasury_exists(
    backend: &BackendState,
    org_id: &str,
    treasury_id: &str,
    trace_id: &str,
) -> Result<TreasuryRow, ApiError> {
    if !is_valid_uuid_v4(treasury_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let s = backend.store.read().expect("backend read lock");
    s.treasuries
        .get(treasury_id)
        .filter(|t| t.treasury.org_id == org_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_nib(bytes[i + 1])?;
            let lo = hex_nib(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

const fn hex_nib(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// ---- Route handlers: Treasury, Accounts, Balances, Policies, Delegations, Ledger, Audit ----

pub async fn list_treasuries(
    auth: &AuthState,
    backend: &BackendState,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    backend.maybe_refresh_org(auth, &session.user.org_id).await;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "treasuries",
        false,
        now,
        trace_id,
    )?;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let snap = q.snapshot_seq.unwrap_or(s.next_row_no);
        let mut matched: Vec<(u64, String, Treasury)> = s
            .treasuries
            .values()
            .filter(|r| {
                r.treasury.org_id == session.user.org_id
                    && r.row_no <= snap
                    && (r.row_no > q.last_seq
                        || (r.row_no == q.last_seq && r.treasury.id > q.last_id))
            })
            .map(|r| (r.row_no, r.treasury.id.clone(), r.treasury.clone()))
            .collect();
        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "treasuries",
                "",
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<Treasury> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

pub async fn create_treasury(
    auth: &AuthState,
    backend: &BackendState,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(auth, backend, req, Permission::Admin, true, None, trace_id).await?;
    let body: CreateTreasury = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "createTreasury", trace_id)? {
        return Ok(cached);
    }
    if body.name.is_empty()
        || body.name.len() > 256
        || body.admins.is_empty()
        || body.admins.len() > 8
        || body.operators.is_empty()
        || body.operators.len() > 8
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    let mut admin_set = BTreeSet::new();
    for a in &body.admins {
        if !is_valid_stellar_strkey(a, 'G') || !admin_set.insert(a.as_str()) {
            return Err(ApiError::invalid_request(trace_id));
        }
    }
    let mut op_set = BTreeSet::new();
    for o in &body.operators {
        if !is_valid_stellar_strkey(o, 'G')
            || admin_set.contains(o.as_str())
            || !op_set.insert(o.as_str())
        {
            return Err(ApiError::invalid_request(trace_id));
        }
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let prep_id = auth.new_uuid();
    let treasury_id = auth.new_uuid();
    let nonce = hex_prefixed(&sha256(
        format!("CREATE:{}:{treasury_id}:{prep_id}", ctx.session.user.org_id).as_bytes(),
    ));
    let digest = derive_scoped_hash(
        b"ORBITRA/CREATE_TREASURY/1",
        &[&ctx.session.user.org_id, &treasury_id, &body.name, &nonce],
    );
    let signer = body.admins[0].clone();
    let epoch_raw = sha256(
        format!(
            "ORBITRA/TREASURY_EPOCH/1:{}:{treasury_id}:{nonce}",
            ctx.session.user.org_id
        )
        .as_bytes(),
    );
    let epoch_hex = hex_prefixed(&epoch_raw);

    let (contract, unsigned_b64) = if auth.mode == orbitra_rail_common::Mode::Testnet {
        // AUD-001: Real Soroban CreateContractV2 unsigned deploy XDR when pinned WASM hash and
        // default rails are configured; fail closed (503) otherwise. Never fabricate StrKeys or XDR:*.
        let wasm_hash = backend
            .config
            .rails
            .r3_policy_wasm_hash
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let rails = &backend.config.rails.r3_default_rails;
        if rails.is_empty() || rails.len() > 8 {
            return Err(ApiError::dependency_unavailable(trace_id));
        }
        let mut rail_set = BTreeSet::new();
        for r in rails {
            if !is_valid_stellar_strkey(r, 'C')
                || !rail_set.insert(r.as_str())
                || admin_set.contains(r.as_str())
                || op_set.contains(r.as_str())
            {
                return Err(ApiError::dependency_unavailable(trace_id));
            }
        }
        let salt = sha256(
            format!(
                "ORBITRA/CREATE_TREASURY_SALT/1:{}:{treasury_id}:{nonce}",
                ctx.session.user.org_id
            )
            .as_bytes(),
        );
        let (xdr_b64, expected_contract) = crate::rails::try_prepare_create_treasury_xdr(
            &backend.config.rails.soroban_rpc_url,
            &signer,
            wasm_hash,
            salt,
            &body.admins,
            &body.operators,
            epoch_raw,
            rails,
        )
        .await
        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        (expected_contract, xdr_b64)
    } else {
        let contract = derive_contract_strkey(&ctx.session.user.org_id, &treasury_id);
        let unsigned_b64 = base64_encode(
            format!(
                "XDR:CREATE_TREASURY:{}:{treasury_id}:{contract}:{digest}",
                ctx.session.user.org_id
            )
            .as_bytes(),
        );
        (contract, unsigned_b64)
    };
    let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
    let expires_at = format_utc_rfc3339(expires_at_secs);
    let prepared = Prepared {
        id: prep_id.clone(),
        phase: Phase::Create,
        network: NetworkId::StellarTestnet,
        signer: signer.clone(),
        unsigned: unsigned_b64.clone(),
        digest: digest.clone(),
        expires_at: expires_at.clone(),
    };
    {
        let mut s = backend.store.write().expect("backend write lock");
        let nkey = ("stellar:testnet".to_owned(), signer.clone(), nonce.clone());
        if !s.active_nonces.insert(nkey) {
            return Err(state_conflict(trace_id));
        }
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: treasury_id.clone(),
                treasury_id: treasury_id.clone(),
                phase: Phase::Create,
                signer,
                network: NetworkId::StellarTestnet,
                nonce,
                digest: digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: Some(treasury_id.clone()),
                action: GovernanceAction::CreateTreasury {
                    treasury_id: treasury_id.clone(),
                    name: body.name,
                    contract,
                    epoch: epoch_hex,
                    admins: body.admins,
                    operators: body.operators,
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &treasury_id,
            &ctx.session.user.wallet,
            "treasury.prepare_create",
            &digest,
            trace_id,
            &now_str,
        );
    }
    auth.seed_preparation(&ctx.session.user.org_id, &treasury_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "createTreasury",
        StatusCode::OK,
        resp_json,
    );
    Ok(json_private_response(StatusCode::OK, &prepared))
}

pub async fn get_treasury(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    backend.maybe_refresh_org(auth, &session.user.org_id).await;
    let row = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    Ok(json_private_response(StatusCode::OK, &row.treasury))
}

pub async fn list_accounts(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, true, trace_id).await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "accounts",
        false,
        now,
        trace_id,
    )?;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let snap = q.snapshot_seq.unwrap_or(s.next_row_no);
        let mut matched: Vec<(u64, String, AccountBinding)> = s
            .accounts
            .values()
            .filter(|r| {
                r.binding.org_id == session.user.org_id
                    && r.binding.treasury_id == treasury_id
                    && r.row_no <= snap
                    && (r.row_no > q.last_seq
                        || (r.row_no == q.last_seq && r.binding.id > q.last_id))
            })
            .map(|r| (r.row_no, r.binding.id.clone(), r.binding.clone()))
            .collect();
        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "accounts",
                "",
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<AccountBinding> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

#[derive(Clone, Debug, serde::Deserialize, Eq, PartialEq, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct LinkAccountChallengeRequest {
    #[serde(default, rename = "orgId")]
    org_id: Option<String>,
    wallet: String,
    kind: ProofKind,
}

pub async fn link_account_challenge(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let _ = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    let body: LinkAccountChallengeRequest =
        parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(ref req_org) = body.org_id {
        if req_org != &ctx.session.user.org_id {
            return Err(ApiError::forbidden(trace_id));
        }
    }

    let raw_wallet = body.wallet.trim();
    let wallet = match body.kind {
        ProofKind::Sep10 => {
            if !is_valid_stellar_strkey(raw_wallet, 'G') {
                return Err(ApiError::invalid_request(trace_id));
            }
            raw_wallet.to_owned()
        }
        ProofKind::Siwe => {
            if !is_valid_evm_address(raw_wallet) {
                return Err(ApiError::invalid_request(trace_id));
            }
            raw_wallet.to_ascii_lowercase()
        }
    };

    let now = auth.now_secs();
    let default_exp = now.saturating_add(crate::auth::CHALLENGE_TTL_SECS);
    let issued_str = format_utc_rfc3339(now);
    let challenge_id = auth.new_uuid();
    let nonce_bytes = auth.random_32();
    let nonce = crate::auth::hex_lower(&nonce_bytes);
    let domain = auth.origin_domain().to_owned();

    let (payload_b64, digest, server_pubkey, request_id, rec_expires_at, rec_expires_str) = match (
        &auth.mode, &body.kind,
    ) {
        (orbitra_rail_common::Mode::Testnet, ProofKind::Sep10) => {
            let server_secret = auth
                .auth_signing_secret()
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            let sep10 = crate::identity_r3::build_sep10_challenge(
                &crate::identity_r3::Sep10ChallengeParams {
                    server_secret: &server_secret,
                    client_account: &wallet,
                    domain: &domain,
                    home_domain: &domain,
                    purpose: crate::identity_r3::ChallengePurpose::LinkAccount,
                    nonce: &nonce_bytes,
                    issued_at: now,
                    expires_at: default_exp,
                    network_passphrase: crate::identity_r3::STELLAR_TESTNET_PASSPHRASE,
                },
            )
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
            let exp_str = format_utc_rfc3339(sep10.expires_at);
            (
                sep10.unsigned_xdr_b64,
                sep10.tx_hash,
                Some(sep10.server_pubkey),
                String::new(),
                sep10.expires_at,
                exp_str,
            )
        }
        (orbitra_rail_common::Mode::Local, ProofKind::Sep10) => {
            let exp_str = format_utc_rfc3339(default_exp);
            let raw_payload = format!(
                    "{{\"domain\":\"{}\",\"orgId\":\"{}\",\"treasuryId\":\"{}\",\"wallet\":\"{}\",\"kind\":\"SEP10\",\"purpose\":\"LINK_ACCOUNT\",\"nonce\":\"{}\",\"issuedAt\":\"{}\",\"expiresAt\":\"{}\"}}",
                    auth.allowed_origin,
                    ctx.session.user.org_id,
                    treasury_id,
                    wallet,
                    nonce,
                    issued_str,
                    exp_str
                );
            let b64 = crate::auth::base64_encode(raw_payload.as_bytes());
            let d = sha256(b64.as_bytes());
            (b64, d, None, String::new(), default_exp, exp_str)
        }
        (_, ProofKind::Siwe) => {
            let request_id = format!("LINK_ACCOUNT:{}:{treasury_id}", ctx.session.user.org_id);
            let siwe_msg =
                crate::identity_r3::format_siwe_message(&crate::identity_r3::SiweMessageParams {
                    domain: &domain,
                    address: &wallet,
                    statement: "Link this Ethereum Sepolia EOA to your Tallyrail treasury.",
                    uri: &auth.allowed_origin,
                    chain_id: crate::identity_r3::SEPOLIA_CHAIN_ID,
                    nonce: &nonce,
                    issued_at: now,
                    expires_at: default_exp,
                    request_id: &request_id,
                })
                .map_err(|_| ApiError::invalid_request(trace_id))?;
            let msg_bytes = siwe_msg.as_bytes();
            let exp_str = format_utc_rfc3339(default_exp);
            (
                crate::auth::base64_encode(msg_bytes),
                crate::identity_r3::eip191_personal_sign_hash(msg_bytes),
                None,
                request_id,
                default_exp,
                exp_str,
            )
        }
    };

    if let Some(ref pg) = backend.pg {
        let rec = crate::auth::ChallengeRecord {
            id: challenge_id.clone(),
            org_id: ctx.session.user.org_id.clone(),
            wallet: wallet.clone(),
            kind: body.kind.clone(),
            payload_b64: payload_b64.clone(),
            digest,
            expires_at: rec_expires_at,
            used: false,
            expected_domain: domain.clone(),
            expected_uri: auth.allowed_origin.clone(),
            nonce: nonce.clone(),
            purpose: crate::identity_r3::ChallengePurpose::LinkAccount,
            server_pubkey,
            treasury_id: Some(treasury_id.to_owned()),
        };
        pg.persist_auth_challenge_r3(&rec, None)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    }

    backend.record_challenge_r3(
        challenge_id.clone(),
        ctx.session.user.org_id.clone(),
        wallet,
        body.kind.clone(),
        payload_b64.clone(),
        rec_expires_at,
        domain,
        auth.allowed_origin.clone(),
        nonce,
        request_id,
        server_pubkey,
    );

    Ok(json_private_response(
        StatusCode::OK,
        &orbitra_rail_common::Challenge {
            id: challenge_id,
            payload: payload_b64,
            expires_at: rec_expires_str,
        },
    ))
}

pub async fn link_account(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let _ = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    let body: Bind = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "linkAccount", trace_id)? {
        return Ok(cached);
    }
    if !is_valid_network_address(&body.network, &body.address)
        || !is_valid_uuid_v4(&body.proof.challenge_id)
        || body.proof.signature.is_empty()
        || body.proof.signature.len() > 65_536
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    let Some(sig_bytes) = base64_decode(&body.proof.signature) else {
        return Err(ApiError::invalid_proof(trace_id));
    };
    if sig_bytes.is_empty() {
        return Err(ApiError::invalid_proof(trace_id));
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let expected_kind = match body.network {
        NetworkId::StellarTestnet => ProofKind::Sep10,
        NetworkId::Eip15511155111 => ProofKind::Siwe,
    };

    let binding = {
        let mut s = backend.store.write().expect("backend write lock");
        let ch = s
            .link_challenges
            .get(&body.proof.challenge_id)
            .cloned()
            .ok_or_else(|| ApiError::invalid_proof(trace_id))?;
        if ch.org_id != ctx.session.user.org_id
            || ch.wallet != body.address
            || ch.kind != expected_kind
            || ch.used
            || now > ch.expires_at
        {
            return Err(ApiError::invalid_proof(trace_id));
        }
        let expected_domain = if ch.expected_domain.is_empty() {
            auth.origin_domain()
        } else {
            ch.expected_domain.as_str()
        };
        let expected_uri = if ch.expected_uri.is_empty() {
            auth.allowed_origin.as_str()
        } else {
            ch.expected_uri.as_str()
        };
        let expected_request_id = if ch.request_id.is_empty() {
            format!("LINK_ACCOUNT:{}:{treasury_id}", ctx.session.user.org_id)
        } else {
            ch.request_id.clone()
        };
        let server_pubkey = ch.server_pubkey.or_else(|| {
            if auth.mode == orbitra_rail_common::Mode::Testnet {
                auth.testnet_server_pubkey()
            } else {
                None
            }
        });
        if auth
            .verify_link_proof(
                ch.kind,
                &ch.payload_b64,
                &ch.wallet,
                expected_domain,
                expected_uri,
                &ch.nonce,
                &expected_request_id,
                server_pubkey.as_ref(),
                &body.proof.signature,
                now,
            )
            .is_err()
        {
            return Err(ApiError::invalid_proof(trace_id));
        }

        // Enforce exclusive (network, address) binding across H organizations.
        let mut existing_disabled_id: Option<String> = None;
        for acc in s.accounts.values() {
            if acc.binding.network == body.network && acc.binding.address == body.address {
                if acc.binding.org_id != ctx.session.user.org_id
                    || acc.binding.treasury_id != treasury_id
                    // An enabled binding with no recorded linker is re-proved once to record one.
                    || (acc.binding.enabled && acc.linked_by.is_some())
                {
                    return Err(state_conflict(trace_id));
                }
                existing_disabled_id = Some(acc.binding.id.clone());
            }
        }

        if let Some(ch_mut) = s.link_challenges.get_mut(&body.proof.challenge_id) {
            ch_mut.used = true;
        }

        let binding = if let Some(acc_id) = existing_disabled_id {
            let row = s.accounts.get_mut(&acc_id).expect("checked");
            row.binding.enabled = true;
            row.binding.verified_at = now_str.clone();
            row.linked_by = Some(ctx.session.user.id.clone());
            row.binding.clone()
        } else {
            let acc_id = auth.new_uuid();
            let row_no = s.alloc_row_no();
            let b = AccountBinding {
                id: acc_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                treasury_id: treasury_id.to_owned(),
                network: body.network,
                address: body.address,
                verified_at: now_str.clone(),
                enabled: true,
            };
            s.accounts.insert(
                acc_id,
                AccountRow {
                    row_no,
                    binding: b.clone(),
                    linked_by: Some(ctx.session.user.id.clone()),
                },
            );
            b
        };

        let ev_digest = derive_scoped_hash(
            b"ORBITRA/LINK_ACCOUNT/1",
            &[
                &ctx.session.user.org_id,
                treasury_id,
                &binding.id,
                &binding.address,
            ],
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            treasury_id,
            &ctx.session.user.wallet,
            "account.linked",
            &ev_digest,
            trace_id,
            &now_str,
        );
        binding
    };
    auth.seed_account(&ctx.session.user.org_id, treasury_id, &binding.id);
    let resp_json = serialize_json_str(&binding, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "linkAccount",
        StatusCode::CREATED,
        resp_json,
    );
    Ok(json_private_response(StatusCode::CREATED, &binding))
}

pub async fn unlink_account(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    account_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let _ = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(account_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: Reason = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "unlink", trace_id)? {
        return Ok(cached);
    }
    if body.reason.is_empty() || body.reason.len() > 256 {
        return Err(ApiError::invalid_request(trace_id));
    }

    let now_str = format_utc_rfc3339(auth.now_secs());
    {
        let mut s = backend.store.write().expect("backend write lock");
        let acc = s
            .accounts
            .get(account_id)
            .filter(|a| {
                a.binding.org_id == ctx.session.user.org_id && a.binding.treasury_id == treasury_id
            })
            .map(|a| a.binding.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?;

        if !acc.enabled {
            return Err(state_conflict(trace_id));
        }
        // Require zero observed balance and zero active exposure / holds referencing account.
        let non_zero_balance = s.balances.iter().any(|((org, aid, _), row)| {
            org == &ctx.session.user.org_id
                && aid == account_id
                && parse_canonical_amount(&row.obs.observed).unwrap_or(1) > 0
        });
        if non_zero_balance {
            return Err(state_conflict(trace_id));
        }
        let open_exposure = s.intents.values().any(|agg| {
            if agg.intent.org_id != ctx.session.user.org_id || agg.intent.treasury_id != treasury_id
            {
                return false;
            }
            let quote_matches = s
                .quotes
                .get(&agg.intent.quote_id)
                .is_some_and(|q| q.quote.account_id == account_id);
            quote_matches
                && !matches!(
                    agg.intent.status,
                    Status::Completed
                        | Status::Reclaimed
                        | Status::Cancelled
                        | Status::Expired
                        | Status::Denied
                        | Status::FailedSource
                )
        });
        if open_exposure {
            return Err(state_conflict(trace_id));
        }

        if let Some(row) = s.accounts.get_mut(account_id) {
            row.binding.enabled = false;
        }
        let ev_digest = derive_scoped_hash(
            b"ORBITRA/UNLINK/1",
            &[
                &ctx.session.user.org_id,
                treasury_id,
                account_id,
                &body.reason,
            ],
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            treasury_id,
            &ctx.session.user.wallet,
            "account.unlinked",
            &ev_digest,
            trace_id,
            &now_str,
        );
    }

    let ack = Ack {
        id: account_id.to_owned(),
        accepted: true,
    };
    let resp_json = serialize_json_str(&ack, trace_id).await?;
    save_idem(auth, backend, &ctx, "unlink", StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &ack))
}

/// Dispatched from the source and not yet received. Earlier states are still covered by a held
/// reservation. Balances and the agent planner must share this set (AUD-17).
pub fn is_in_flight(status: &Status) -> bool {
    matches!(
        status,
        Status::Finalized | Status::Pending | Status::Delayed | Status::Delivered
    )
}

/// RISK-01: each exposure belongs to exactly one account row, so it is counted once across accounts.
/// Held and in-flight follow the quote's source account. A receipt follows the linked account that owns
/// the beneficiary address, else the first balance row of that asset in the treasury.
pub fn exposure_for_account(
    s: &BackendStore,
    org_id: &str,
    treasury_id: &str,
    account_id: &str,
    asset: &str,
) -> (u128, u128, u128) {
    let (mut held, mut in_flight, mut received) = (0u128, 0u128, 0u128);
    for agg in s
        .intents
        .values()
        .filter(|a| a.intent.org_id == org_id && a.intent.treasury_id == treasury_id)
    {
        let src = s
            .quotes
            .get(&agg.intent.quote_id)
            .map(|q| q.quote.account_id.as_str());
        if src == Some(account_id) && agg.bound.source_asset == asset {
            if let Some(r) = agg
                .reservation
                .as_ref()
                .filter(|r| r.state == ReservationState::Held)
            {
                held += parse_canonical_amount(&r.gross).unwrap_or(0);
            }
            if is_in_flight(&agg.intent.status) {
                in_flight += agg.bound.gross.max(0) as u128;
            }
        }
        if let Some(r) = agg.receipt.as_ref().filter(|r| r.asset == asset) {
            let owner = s
                .accounts
                .values()
                .find(|a| {
                    a.binding.org_id == org_id
                        && a.binding.treasury_id == treasury_id
                        && a.binding.address.eq_ignore_ascii_case(&r.beneficiary)
                        && s.balances.contains_key(&(
                            org_id.to_owned(),
                            a.binding.id.clone(),
                            asset.to_owned(),
                        ))
                })
                .map(|a| a.binding.id.clone())
                .or_else(|| {
                    s.balances
                        .values()
                        .filter(|b| {
                            b.obs.org_id == org_id
                                && b.obs.treasury_id == treasury_id
                                && b.obs.asset == asset
                        })
                        .min_by_key(|b| b.row_no)
                        .map(|b| b.obs.account_id.clone())
                });
            if owner.as_deref() == Some(account_id) {
                received += parse_canonical_amount(&r.actual).unwrap_or(0);
            }
        }
    }
    (held, in_flight, received)
}

pub async fn list_balances(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "balances",
        false,
        now,
        trace_id,
    )?;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let snap = q.snapshot_seq.unwrap_or(s.next_row_no);
        let mut matched: Vec<(u64, String, Balance)> = Vec::new();
        for row in s.balances.values() {
            if row.obs.org_id != session.user.org_id
                || row.obs.treasury_id != treasury_id
                || row.row_no > snap
            {
                continue;
            }
            if !(row.row_no > q.last_seq || (row.row_no == q.last_seq && row.obs.id > q.last_id)) {
                continue;
            }
            let (held_sum, in_flight_sum, received_sum) = exposure_for_account(
                &s,
                &session.user.org_id,
                treasury_id,
                &row.obs.account_id,
                &row.obs.asset,
            );
            let observed = parse_canonical_amount(&row.obs.observed).unwrap_or(0);
            let available = observed.saturating_sub(held_sum);
            let obs_secs = parse_rfc3339_utc_seconds(&row.obs.observed_at).unwrap_or(0);
            let stale = now.saturating_sub(obs_secs) > STALE_BALANCE_SECS;
            matched.push((
                row.row_no,
                row.obs.id.clone(),
                Balance {
                    observation: row.obs.clone(),
                    available: available.to_string(),
                    held: held_sum.to_string(),
                    in_flight: in_flight_sum.to_string(),
                    received: received_sum.to_string(),
                    stale,
                },
            ));
        }
        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "balances",
                "",
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<Balance> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

pub async fn list_policies(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, true, trace_id).await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "policies",
        false,
        now,
        trace_id,
    )?;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let snap = q.snapshot_seq.unwrap_or(s.next_row_no);
        let mut matched: Vec<(u64, String, PolicyVersion)> = s
            .policies
            .values()
            .filter(|r| {
                r.policy.org_id == session.user.org_id
                    && r.policy.treasury_id == treasury_id
                    && r.row_no <= snap
                    && (r.row_no > q.last_seq
                        || (r.row_no == q.last_seq && r.policy.id > q.last_id))
            })
            .map(|r| (r.row_no, r.policy.id.clone(), r.policy.clone()))
            .collect();
        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "policies",
                "",
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<PolicyVersion> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

pub async fn create_policy(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    let body: NewPolicy = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "createPolicy", trace_id)? {
        return Ok(cached);
    }
    validate_rules_strict(&body.rules, trace_id)?;

    let now_str = format_utc_rfc3339(auth.now_secs());
    let policy_id = auth.new_uuid();
    let policy = {
        let mut s = backend.store.write().expect("backend write lock");
        let next_version = s
            .policies
            .values()
            .filter(|p| {
                p.policy.org_id == ctx.session.user.org_id && p.policy.treasury_id == treasury_id
            })
            .map(|p| p.policy.version)
            .max()
            .unwrap_or(0)
            + 1;
        let digest = compute_policy_digest(
            &t_row.treasury.epoch,
            &t_row.treasury.contract,
            next_version,
            &body.rules,
            trace_id,
        )?;
        let row_no = s.alloc_row_no();
        let policy = PolicyVersion {
            id: policy_id.clone(),
            org_id: ctx.session.user.org_id.clone(),
            treasury_id: treasury_id.to_owned(),
            version: next_version,
            rules: body.rules,
            digest: digest.clone(),
            state: PolicyState::Draft,
        };
        s.policies.insert(
            policy_id.clone(),
            PolicyRow {
                row_no,
                policy: policy.clone(),
                revision: 1,
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            treasury_id,
            &ctx.session.user.wallet,
            "policy.drafted",
            &digest,
            trace_id,
            &now_str,
        );
        policy
    };

    auth.seed_policy(&ctx.session.user.org_id, treasury_id, &policy_id);
    let resp_json = serialize_json_str(&policy, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "createPolicy",
        StatusCode::CREATED,
        resp_json,
    );
    Ok(json_private_response(StatusCode::CREATED, &policy))
}

pub async fn get_policy(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    policy_id: &str,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, true, trace_id).await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(policy_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let s = backend.store.read().expect("backend read lock");
    let row = s
        .policies
        .get(policy_id)
        .filter(|p| p.policy.org_id == session.user.org_id && p.policy.treasury_id == treasury_id)
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    Ok(json_private_response(StatusCode::OK, &row.policy))
}

pub async fn simulate_policy(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    policy_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::HumanRead,
        false,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(policy_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: QuoteRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_uuid_v4(&body.treasury_id)
        || !is_valid_uuid_v4(&body.account_id)
        || !is_valid_asset_id(&body.asset)
        || !is_valid_address(&body.beneficiary)
        || body.treasury_id != treasury_id
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !is_valid_amount(&body.gross, true) {
        return Err(ApiError::invalid_amount(trace_id));
    }

    let now = auth.now_secs();
    let s = backend.store.read().expect("backend read lock");
    let p_row = s
        .policies
        .get(policy_id)
        .filter(|p| {
            p.policy.org_id == ctx.session.user.org_id && p.policy.treasury_id == treasury_id
        })
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    let acc_exists = s.accounts.get(&body.account_id).is_some_and(|a| {
        a.binding.org_id == ctx.session.user.org_id
            && a.binding.treasury_id == treasury_id
            && a.binding.enabled
    });
    if !acc_exists {
        return Err(ApiError::not_found(trace_id));
    }

    let decision = evaluate_policy_predicates(
        &s,
        &t_row,
        &p_row.policy,
        &body,
        now,
        &ctx.session.user.wallet,
        "",
    );
    Ok(json_private_response(StatusCode::OK, &decision))
}

pub async fn activate_policy(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    policy_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(policy_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "activate", trace_id)? {
        return Ok(cached);
    }
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let prep_id = auth.new_uuid();
    let signer_preview = t_row
        .admins
        .first()
        .cloned()
        .unwrap_or_else(|| ctx.session.user.wallet.clone());
    let testnet_unsigned_xdr = if auth.mode == orbitra_rail_common::Mode::Testnet {
        let target_opt = {
            let s = backend.store.read().expect("backend read lock");
            let competing_open = s.preparations.values().any(|p| {
                !p.closed
                    && p.org_id == ctx.session.user.org_id
                    && p.treasury_id == treasury_id
                    && p.phase == Phase::Activate
                    && p.subject_id != policy_id
            });
            if competing_open {
                None
            } else {
                s.policies
                    .get(policy_id)
                    .filter(|p| {
                        p.policy.org_id == ctx.session.user.org_id
                            && p.policy.treasury_id == treasury_id
                            && p.policy.state == PolicyState::Draft
                            && p.policy.digest == body.digest
                    })
                    .map(|p| (p.policy.version, p.policy.rules.clone()))
            }
        };
        if let Some((version, rules)) = target_opt {
            let start_s = parse_rfc3339_utc_seconds(&rules.start)
                .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
            let end_s = parse_rfc3339_utc_seconds(&rules.end)
                .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
            let route_ids: Vec<u32> = rules.routes.iter().map(route_code).collect();
            let action_ids: Vec<u32> = rules.actions.iter().map(action_code).collect();
            let bens: Vec<Vec<u8>> = rules
                .beneficiaries
                .iter()
                .filter_map(|b| beneficiary_bytes(b))
                .collect();
            if bens.len() != rules.beneficiaries.len() {
                return Err(ApiError::dependency_unavailable(trace_id));
            }
            let parse_amt = |raw: &str| raw.parse::<i128>().ok();
            let (Some(pi), Some(da), Some(ex), Some(fc), Some(nc), Some(mn)) = (
                parse_amt(&rules.per_intent),
                parse_amt(&rules.daily),
                parse_amt(&rules.exposure),
                parse_amt(&rules.fee_cap),
                parse_amt(&rules.native_cap),
                parse_amt(&rules.minimum),
            ) else {
                return Err(ApiError::dependency_unavailable(trace_id));
            };
            let admin_sc = crate::rails::encode_sc_address(&signer_preview)
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            let ver_sc = crate::rails::encode_sc_u32(version);
            let rules_sc = crate::rails::encode_sc_rules(
                start_s,
                end_s,
                rules.asset.as_bytes(),
                &route_ids,
                &bens,
                &action_ids,
                pi,
                da,
                ex,
                fc,
                nc,
                mn,
                rules.threshold,
                &rules.approvers,
            )
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            Some(
                crate::rails::try_prepare_soroban_invoke_xdr(
                    &backend.config.rails.soroban_rpc_url,
                    &signer_preview,
                    &t_row.treasury.contract,
                    "activate",
                    &[admin_sc, ver_sc, rules_sc],
                )
                .await
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?,
            )
        } else {
            None
        }
    } else {
        None
    };
    let prepared = {
        let mut s = backend.store.write().expect("backend write lock");
        let p_row = s
            .policies
            .get(policy_id)
            .filter(|p| {
                p.policy.org_id == ctx.session.user.org_id && p.policy.treasury_id == treasury_id
            })
            .map(|p| p.policy.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if p_row.state != PolicyState::Draft || p_row.digest != body.digest {
            return Err(state_conflict(trace_id));
        }
        // Reject stale overlapping draft activation if another ACTIVATE prep for another version is already open.
        let competing_open = s.preparations.values().any(|p| {
            !p.closed
                && p.org_id == ctx.session.user.org_id
                && p.treasury_id == treasury_id
                && p.phase == Phase::Activate
                && p.subject_id != policy_id
        });
        if competing_open {
            return Err(state_conflict(trace_id));
        }

        let signer = signer_preview;
        let nonce = hex_prefixed(&sha256(
            format!("ACTIVATE:{policy_id}:{prep_id}").as_bytes(),
        ));
        let nkey = ("stellar:testnet".to_owned(), signer.clone(), nonce.clone());
        if !s.active_nonces.insert(nkey) {
            return Err(state_conflict(trace_id));
        }
        let unsigned_b64 = if auth.mode == orbitra_rail_common::Mode::Testnet {
            testnet_unsigned_xdr.ok_or_else(|| ApiError::dependency_unavailable(trace_id))?
        } else {
            base64_encode(
                format!(
                    "XDR:ACTIVATE:{}:{}:{}",
                    t_row.treasury.contract, p_row.version, body.digest
                )
                .as_bytes(),
            )
        };
        let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
        let expires_at = format_utc_rfc3339(expires_at_secs);
        let prepared = Prepared {
            id: prep_id.clone(),
            phase: Phase::Activate,
            network: NetworkId::StellarTestnet,
            signer: signer.clone(),
            unsigned: unsigned_b64.clone(),
            digest: body.digest.clone(),
            expires_at: expires_at.clone(),
        };
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: policy_id.to_owned(),
                treasury_id: treasury_id.to_owned(),
                phase: Phase::Activate,
                signer,
                network: NetworkId::StellarTestnet,
                nonce,
                digest: body.digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: GovernanceAction::ActivatePolicy {
                    treasury_id: treasury_id.to_owned(),
                    policy_id: policy_id.to_owned(),
                    digest: body.digest.clone(),
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            treasury_id,
            &ctx.session.user.wallet,
            "policy.prepare_activate",
            &body.digest,
            trace_id,
            &now_str,
        );
        prepared
    };

    auth.seed_preparation(&ctx.session.user.org_id, policy_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(auth, backend, &ctx, "activate", StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &prepared))
}

pub async fn revoke_policy(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    policy_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(policy_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "revokePolicy", trace_id)? {
        return Ok(cached);
    }
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let prep_id = auth.new_uuid();
    let signer_preview = t_row
        .admins
        .first()
        .cloned()
        .unwrap_or_else(|| ctx.session.user.wallet.clone());
    let testnet_unsigned_xdr = if auth.mode == orbitra_rail_common::Mode::Testnet {
        let version_opt = {
            let s = backend.store.read().expect("backend read lock");
            s.policies
                .get(policy_id)
                .filter(|p| {
                    p.policy.org_id == ctx.session.user.org_id
                        && p.policy.treasury_id == treasury_id
                        && matches!(p.policy.state, PolicyState::Active | PolicyState::Paused)
                        && p.policy.digest == body.digest
                })
                .map(|p| p.policy.version)
        };
        let version = version_opt.unwrap_or(0);
        if version > 0 {
            let admin_sc = crate::rails::encode_sc_address(&signer_preview)
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            let ver_sc = crate::rails::encode_sc_u32(version);
            Some(
                crate::rails::try_prepare_soroban_invoke_xdr(
                    &backend.config.rails.soroban_rpc_url,
                    &signer_preview,
                    &t_row.treasury.contract,
                    "revoke",
                    &[admin_sc, ver_sc],
                )
                .await
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?,
            )
        } else {
            None
        }
    } else {
        None
    };
    let prepared = {
        let mut s = backend.store.write().expect("backend write lock");
        let p_row = s
            .policies
            .get(policy_id)
            .filter(|p| {
                p.policy.org_id == ctx.session.user.org_id && p.policy.treasury_id == treasury_id
            })
            .map(|p| p.policy.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if !matches!(p_row.state, PolicyState::Active | PolicyState::Paused)
            || p_row.digest != body.digest
        {
            return Err(state_conflict(trace_id));
        }

        let signer = signer_preview;
        let nonce = hex_prefixed(&sha256(
            format!("REVOKE_POLICY:{policy_id}:{prep_id}").as_bytes(),
        ));
        let nkey = ("stellar:testnet".to_owned(), signer.clone(), nonce.clone());
        if !s.active_nonces.insert(nkey) {
            return Err(state_conflict(trace_id));
        }
        let unsigned_b64 = if auth.mode == orbitra_rail_common::Mode::Testnet {
            testnet_unsigned_xdr.ok_or_else(|| ApiError::dependency_unavailable(trace_id))?
        } else {
            base64_encode(
                format!(
                    "XDR:REVOKE_POLICY:{}:{}:{}",
                    t_row.treasury.contract, p_row.version, body.digest
                )
                .as_bytes(),
            )
        };
        let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
        let expires_at = format_utc_rfc3339(expires_at_secs);
        let prepared = Prepared {
            id: prep_id.clone(),
            phase: Phase::Revoke,
            network: NetworkId::StellarTestnet,
            signer: signer.clone(),
            unsigned: unsigned_b64.clone(),
            digest: body.digest.clone(),
            expires_at: expires_at.clone(),
        };
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: policy_id.to_owned(),
                treasury_id: treasury_id.to_owned(),
                phase: Phase::Revoke,
                signer,
                network: NetworkId::StellarTestnet,
                nonce,
                digest: body.digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: GovernanceAction::RevokePolicy {
                    treasury_id: treasury_id.to_owned(),
                    policy_id: policy_id.to_owned(),
                    digest: body.digest.clone(),
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            treasury_id,
            &ctx.session.user.wallet,
            "policy.prepare_revoke",
            &body.digest,
            trace_id,
            &now_str,
        );
        prepared
    };

    auth.seed_preparation(&ctx.session.user.org_id, policy_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "revokePolicy",
        StatusCode::OK,
        resp_json,
    );
    Ok(json_private_response(StatusCode::OK, &prepared))
}

pub async fn list_delegations(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "delegations",
        false,
        now,
        trace_id,
    )?;
    let is_agent = session.user.role == Role::Agent;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let snap = q.snapshot_seq.unwrap_or(s.next_row_no);
        let mut matched: Vec<(u64, String, Delegation)> = s
            .delegations
            .values()
            .filter(|r| {
                r.delegation.org_id == session.user.org_id
                    && r.delegation.treasury_id == treasury_id
                    && (!is_agent || r.delegation.user_id == session.user.id)
                    && r.row_no <= snap
                    && (r.row_no > q.last_seq
                        || (r.row_no == q.last_seq && r.delegation.id > q.last_id))
            })
            .map(|r| (r.row_no, r.delegation.id.clone(), r.delegation.clone()))
            .collect();
        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "delegations",
                "",
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<Delegation> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

pub async fn create_delegation(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    let body: NewDelegation = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "delegate", trace_id)? {
        return Ok(cached);
    }
    if !is_valid_uuid_v4(&body.user_id)
        || !is_valid_asset_id(&body.asset)
        || !is_valid_utc_rfc3339(&body.expires_at)
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !is_valid_amount(&body.cap, true) {
        return Err(ApiError::invalid_amount(trace_id));
    }

    let now = auth.now_secs();
    let exp_secs = parse_rfc3339_utc_seconds(&body.expires_at)
        .map_err(|_| ApiError::invalid_request(trace_id))?;
    if exp_secs <= now {
        return Err(ApiError::invalid_request(trace_id));
    }
    let now_str = format_utc_rfc3339(now);
    let delegation_id = auth.new_uuid();
    let prep_id = auth.new_uuid();
    let signer_preview = t_row
        .admins
        .first()
        .cloned()
        .unwrap_or_else(|| ctx.session.user.wallet.clone());
    let org_bytes_opt = parse_uuid_bytes(&ctx.session.user.org_id);
    let del_bytes_opt = parse_uuid_bytes(&delegation_id);
    let grant_hash_opt = match (org_bytes_opt, del_bytes_opt) {
        (Some(org_bytes), Some(del_bytes)) => {
            let mut pre = Vec::with_capacity(48);
            pre.extend_from_slice(b"ORBITRA/GRANT/1\0");
            pre.extend_from_slice(&org_bytes);
            pre.extend_from_slice(&del_bytes);
            Some(sha256(&pre))
        }
        _ => None,
    };
    let testnet_unsigned_xdr = if auth.mode == orbitra_rail_common::Mode::Testnet {
        let agent_wallet_opt = {
            let s = backend.store.read().expect("backend read lock");
            s.users
                .get(&body.user_id)
                .filter(|u| {
                    u.org_id == ctx.session.user.org_id && u.role == Role::Agent && u.enabled
                })
                .map(|u| u.wallet.clone())
        };
        if let (Some(agent_wallet), Some(grant_bytes)) = (agent_wallet_opt, grant_hash_opt) {
            let cap_i128 = body
                .cap
                .parse::<i128>()
                .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
            let admin_sc = crate::rails::encode_sc_address(&signer_preview)
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            let grant_sc = crate::rails::encode_sc_grant(
                &grant_bytes,
                &agent_wallet,
                route_code(&body.route),
                body.asset.as_bytes(),
                cap_i128,
                exp_secs,
            )
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            Some(
                crate::rails::try_prepare_soroban_invoke_xdr(
                    &backend.config.rails.soroban_rpc_url,
                    &signer_preview,
                    &t_row.treasury.contract,
                    "delegate",
                    &[admin_sc, grant_sc],
                )
                .await
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?,
            )
        } else {
            None
        }
    } else {
        None
    };
    let prepared = {
        let mut s = backend.store.write().expect("backend write lock");
        let agent_user = s
            .users
            .get(&body.user_id)
            .filter(|u| u.org_id == ctx.session.user.org_id)
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if agent_user.role != Role::Agent || !agent_user.enabled {
            return Err(ApiError::policy_denied(trace_id));
        }

        let grant_hash = grant_hash_opt.ok_or_else(|| ApiError::invalid_request(trace_id))?;
        let grant_id = hex_prefixed(&grant_hash);

        let signer = signer_preview;
        let nonce = hex_prefixed(&sha256(
            format!("DELEGATE:{delegation_id}:{prep_id}").as_bytes(),
        ));
        let nkey = ("stellar:testnet".to_owned(), signer.clone(), nonce.clone());
        if !s.active_nonces.insert(nkey) {
            return Err(state_conflict(trace_id));
        }
        let unsigned_b64 = if auth.mode == orbitra_rail_common::Mode::Testnet {
            testnet_unsigned_xdr.ok_or_else(|| ApiError::dependency_unavailable(trace_id))?
        } else {
            base64_encode(
                format!(
                    "XDR:DELEGATE:{}:{grant_id}:{}",
                    t_row.treasury.contract, agent_user.wallet
                )
                .as_bytes(),
            )
        };
        let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
        let expires_at = format_utc_rfc3339(expires_at_secs);
        let prepared = Prepared {
            id: prep_id.clone(),
            phase: Phase::Delegate,
            network: NetworkId::StellarTestnet,
            signer: signer.clone(),
            unsigned: unsigned_b64.clone(),
            digest: grant_id.clone(),
            expires_at: expires_at.clone(),
        };
        let delegation = Delegation {
            id: delegation_id.clone(),
            org_id: ctx.session.user.org_id.clone(),
            treasury_id: treasury_id.to_owned(),
            user_id: body.user_id,
            route: body.route,
            asset: body.asset,
            cap: body.cap,
            expires_at: body.expires_at,
            revoked: false,
        };
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: delegation_id.clone(),
                treasury_id: treasury_id.to_owned(),
                phase: Phase::Delegate,
                signer,
                network: NetworkId::StellarTestnet,
                nonce,
                digest: grant_id.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: GovernanceAction::CreateDelegation {
                    treasury_id: treasury_id.to_owned(),
                    delegation,
                    grant_id: grant_id.clone(),
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            treasury_id,
            &ctx.session.user.wallet,
            "delegation.prepare_create",
            &grant_id,
            trace_id,
            &now_str,
        );
        prepared
    };

    auth.seed_preparation(&ctx.session.user.org_id, &delegation_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(auth, backend, &ctx, "delegate", StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &prepared))
}

fn is_unset_digest(digest: &str) -> bool {
    digest
        .strip_prefix("0x")
        .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b == b'0'))
}

pub async fn revoke_delegation(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    delegation_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(delegation_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let mut body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "revokeDelegation", trace_id)? {
        return Ok(cached);
    }
    // The Delegation wire carries no grant id, so a client sends zeros and the stored id is used.
    // Ownership is still checked below before anything is prepared.
    if is_unset_digest(&body.digest) {
        if let Some(d) = backend
            .store
            .read()
            .expect("backend read lock")
            .delegations
            .get(delegation_id)
        {
            body.digest = d.grant_id.clone();
        }
    }
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let prep_id = auth.new_uuid();
    let signer_preview = t_row
        .admins
        .first()
        .cloned()
        .unwrap_or_else(|| ctx.session.user.wallet.clone());
    let testnet_unsigned_xdr = if auth.mode == orbitra_rail_common::Mode::Testnet {
        let valid_target = {
            let s = backend.store.read().expect("backend read lock");
            s.delegations.get(delegation_id).is_some_and(|d| {
                d.delegation.org_id == ctx.session.user.org_id
                    && d.delegation.treasury_id == treasury_id
                    && !d.delegation.revoked
                    && d.grant_id == body.digest
            })
        };
        if valid_target {
            let grant_bytes = body
                .digest
                .strip_prefix("0x")
                .filter(|h| h.len() == 64)
                .and_then(|h| {
                    let mut out = [0u8; 32];
                    for (i, slot) in out.iter_mut().enumerate() {
                        *slot = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok()?;
                    }
                    Some(out)
                })
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            let admin_sc = crate::rails::encode_sc_address(&signer_preview)
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            let gid_sc = crate::rails::encode_sc_bytes(&grant_bytes);
            Some(
                crate::rails::try_prepare_soroban_invoke_xdr(
                    &backend.config.rails.soroban_rpc_url,
                    &signer_preview,
                    &t_row.treasury.contract,
                    "remove",
                    &[admin_sc, gid_sc],
                )
                .await
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?,
            )
        } else {
            None
        }
    } else {
        None
    };
    let prepared = {
        let mut s = backend.store.write().expect("backend write lock");
        let d_row = s
            .delegations
            .get(delegation_id)
            .filter(|d| {
                d.delegation.org_id == ctx.session.user.org_id
                    && d.delegation.treasury_id == treasury_id
            })
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if d_row.delegation.revoked || d_row.grant_id != body.digest {
            return Err(state_conflict(trace_id));
        }
        let signer = signer_preview;
        let nonce = hex_prefixed(&sha256(
            format!("REMOVE_GRANT:{delegation_id}:{prep_id}").as_bytes(),
        ));
        let nkey = ("stellar:testnet".to_owned(), signer.clone(), nonce.clone());
        if !s.active_nonces.insert(nkey) {
            return Err(state_conflict(trace_id));
        }
        let unsigned_b64 = if auth.mode == orbitra_rail_common::Mode::Testnet {
            testnet_unsigned_xdr.ok_or_else(|| ApiError::dependency_unavailable(trace_id))?
        } else {
            base64_encode(
                format!(
                    "XDR:REMOVE_GRANT:{}:{}",
                    t_row.treasury.contract, body.digest
                )
                .as_bytes(),
            )
        };
        let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
        let expires_at = format_utc_rfc3339(expires_at_secs);
        let prepared = Prepared {
            id: prep_id.clone(),
            phase: Phase::Remove,
            network: NetworkId::StellarTestnet,
            signer: signer.clone(),
            unsigned: unsigned_b64.clone(),
            digest: body.digest.clone(),
            expires_at: expires_at.clone(),
        };
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: delegation_id.to_owned(),
                treasury_id: treasury_id.to_owned(),
                phase: Phase::Remove,
                signer,
                network: NetworkId::StellarTestnet,
                nonce,
                digest: body.digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: GovernanceAction::RevokeDelegation {
                    treasury_id: treasury_id.to_owned(),
                    delegation_id: delegation_id.to_owned(),
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            treasury_id,
            &ctx.session.user.wallet,
            "delegation.prepare_revoke",
            &body.digest,
            trace_id,
            &now_str,
        );
        prepared
    };

    auth.seed_preparation(&ctx.session.user.org_id, delegation_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "revokeDelegation",
        StatusCode::OK,
        resp_json,
    );
    Ok(json_private_response(StatusCode::OK, &prepared))
}

pub async fn list_ledger(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, true, trace_id).await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "ledger",
        false,
        now,
        trace_id,
    )?;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let snap = q.snapshot_seq.unwrap_or(s.next_row_no);
        let mut matched: Vec<(u64, String, LedgerEntry)> = s
            .ledger
            .iter()
            .filter(|r| {
                r.entry.org_id == session.user.org_id
                    && r.entry.treasury_id == treasury_id
                    && r.row_no <= snap
                    && (r.row_no > q.last_seq || (r.row_no == q.last_seq && r.entry.id > q.last_id))
            })
            .map(|r| (r.row_no, r.entry.id.clone(), r.entry.clone()))
            .collect();
        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "ledger",
                "",
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<LedgerEntry> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

pub async fn list_audit(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session = auth_read_fresh(
        auth,
        backend,
        headers,
        Permission::HumanAuditExport,
        true,
        trace_id,
    )
    .await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "audit",
        false,
        now,
        trace_id,
    )?;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let snap = q.snapshot_seq.unwrap_or(s.next_row_no);
        let mut matched: Vec<(u64, String, AuditEvent)> = s
            .audit
            .iter()
            .filter(|r| {
                r.event.org_id == session.user.org_id
                    && r.event.treasury_id == treasury_id
                    && r.row_no <= snap
                    && (r.row_no > q.last_seq || (r.row_no == q.last_seq && r.event.id > q.last_id))
            })
            .map(|r| (r.row_no, r.event.id.clone(), r.event.clone()))
            .collect();
        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "audit",
                "",
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<AuditEvent> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

pub async fn pause_treasury(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    treasury_pause_resume(auth, backend, treasury_id, true, req, trace_id).await
}

pub async fn resume_treasury(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    treasury_pause_resume(auth, backend, treasury_id, false, req, trace_id).await
}

async fn treasury_pause_resume(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    is_pause: bool,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let op_name = if is_pause { "pause" } else { "resume" };
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, op_name, trace_id)? {
        return Ok(cached);
    }
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let prep_id = auth.new_uuid();
    let testnet_unsigned_xdr = if auth.mode == orbitra_rail_common::Mode::Testnet
        && ((is_pause && !t_row.treasury.paused) || (!is_pause && t_row.treasury.paused))
    {
        let signer_preview = t_row
            .admins
            .first()
            .cloned()
            .unwrap_or_else(|| ctx.session.user.wallet.clone());
        let admin_sc = crate::rails::encode_sc_address(&signer_preview)
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let paused_sc = crate::rails::encode_sc_bool(is_pause);
        Some(
            crate::rails::try_prepare_soroban_invoke_xdr(
                &backend.config.rails.soroban_rpc_url,
                &signer_preview,
                &t_row.treasury.contract,
                "set_pause",
                &[admin_sc, paused_sc],
            )
            .await
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?,
        )
    } else {
        None
    };
    let prepared = {
        let mut s = backend.store.write().expect("backend write lock");
        if is_pause && t_row.treasury.paused {
            return Err(state_conflict(trace_id));
        }
        if !is_pause && !t_row.treasury.paused {
            return Err(state_conflict(trace_id));
        }
        let expected_state = if is_pause {
            PolicyState::Active
        } else {
            PolicyState::Paused
        };
        let matching_policy = s.policies.values().find(|p| {
            p.policy.org_id == ctx.session.user.org_id
                && p.policy.treasury_id == treasury_id
                && p.policy.state == expected_state
        });
        let expected_digest = match matching_policy {
            Some(p) => {
                if !is_pause {
                    let end = parse_rfc3339_utc_seconds(&p.policy.rules.end)
                        .map_err(|_| state_conflict(trace_id))?;
                    if now >= end {
                        return Err(state_conflict(trace_id));
                    }
                }
                p.policy.digest.clone()
            }
            None => {
                if !is_pause {
                    return Err(state_conflict(trace_id));
                }
                t_row.treasury.epoch.clone()
            }
        };
        if body.digest != expected_digest {
            return Err(state_conflict(trace_id));
        }

        let signer = t_row
            .admins
            .first()
            .cloned()
            .unwrap_or_else(|| ctx.session.user.wallet.clone());
        let phase = if is_pause {
            Phase::Pause
        } else {
            Phase::Resume
        };
        let nonce = hex_prefixed(&sha256(
            format!("{op_name}:{treasury_id}:{prep_id}").as_bytes(),
        ));
        let nkey = ("stellar:testnet".to_owned(), signer.clone(), nonce.clone());
        if !s.active_nonces.insert(nkey) {
            return Err(state_conflict(trace_id));
        }
        let unsigned_b64 = if auth.mode == orbitra_rail_common::Mode::Testnet {
            testnet_unsigned_xdr.ok_or_else(|| ApiError::dependency_unavailable(trace_id))?
        } else {
            base64_encode(
                format!(
                    "XDR:{}:{}:{}",
                    op_name.to_uppercase(),
                    t_row.treasury.contract,
                    body.digest
                )
                .as_bytes(),
            )
        };
        let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
        let expires_at = format_utc_rfc3339(expires_at_secs);
        let prepared = Prepared {
            id: prep_id.clone(),
            phase: phase.clone(),
            network: NetworkId::StellarTestnet,
            signer: signer.clone(),
            unsigned: unsigned_b64.clone(),
            digest: body.digest.clone(),
            expires_at: expires_at.clone(),
        };
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: treasury_id.to_owned(),
                treasury_id: treasury_id.to_owned(),
                phase,
                signer,
                network: NetworkId::StellarTestnet,
                nonce,
                digest: body.digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: if is_pause {
                    GovernanceAction::PauseTreasury {
                        treasury_id: treasury_id.to_owned(),
                    }
                } else {
                    GovernanceAction::ResumeTreasury {
                        treasury_id: treasury_id.to_owned(),
                    }
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            treasury_id,
            &ctx.session.user.wallet,
            if is_pause {
                "treasury.prepare_pause"
            } else {
                "treasury.prepare_resume"
            },
            &body.digest,
            trace_id,
            &now_str,
        );
        prepared
    };

    auth.seed_preparation(&ctx.session.user.org_id, treasury_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(auth, backend, &ctx, op_name, StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &prepared))
}

pub async fn record_transaction(
    auth: &AuthState,
    backend: &BackendState,
    preparation_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(auth, backend, req, Permission::Signer, true, None, trace_id).await?;
    if !is_valid_uuid_v4(preparation_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    crate::b02::check_preparation_write(backend, &ctx.session.user, preparation_id, trace_id)
        .await?;
    let body: Submit = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "recordTransaction", trace_id)? {
        return Ok(cached);
    }
    if body.preparation_id != preparation_id
        || !is_valid_uuid_v4(&body.preparation_id)
        || !is_valid_hash(&body.tx_hash)
    {
        return Err(ApiError::invalid_request(trace_id));
    }

    let now_str = format_utc_rfc3339(auth.now_secs());
    {
        let mut s = backend.store.write().expect("backend write lock");
        let prep = s
            .preparations
            .get_mut(preparation_id)
            .filter(|p| p.org_id == ctx.session.user.org_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if prep.closed || prep.network != body.network {
            return Err(state_conflict(trace_id));
        }
        if let Some(ref existing_tx) = prep.tx_hash {
            if existing_tx != &body.tx_hash {
                return Err(submission_unknown_err(trace_id));
            }
        }
        prep.tx_hash = Some(body.tx_hash.clone());
        let subj = prep.subject_id.clone();
        let tid = prep.treasury_id.clone();
        s.outbox_subjects.push((
            ctx.session.user.org_id.clone(),
            "observe.source".to_owned(),
            subj,
        ));
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &tid,
            &ctx.session.user.wallet,
            "preparation.tx_recorded",
            &body.tx_hash,
            trace_id,
            &now_str,
        );
    }

    let ack = Ack {
        id: preparation_id.to_owned(),
        accepted: true,
    };
    let resp_json = serialize_json_str(&ack, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "recordTransaction",
        StatusCode::ACCEPTED,
        resp_json,
    );
    Ok(json_private_response(StatusCode::ACCEPTED, &ack))
}

// ---- Shared canonical policy validation, digests, money, and RFC3339 helpers ----

pub fn validate_rules_strict(rules: &Rules, trace_id: &str) -> Result<(), ApiError> {
    if !is_valid_utc_rfc3339(&rules.start)
        || !is_valid_utc_rfc3339(&rules.end)
        || rules.start >= rules.end
        || !is_valid_asset_id(&rules.asset)
        || rules.routes.is_empty()
        || rules.routes.len() > 8
        || rules.beneficiaries.is_empty()
        || rules.beneficiaries.len() > 8
        || rules.actions.is_empty()
        || rules.actions.len() > 8
        || rules.threshold == 0
        || rules.approvers.is_empty()
        || rules.approvers.len() > 8
        || (rules.threshold as usize) > rules.approvers.len()
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    let route_codes: Vec<u32> = rules.routes.iter().map(route_code).collect();
    if !is_strictly_sorted_u32(&route_codes) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let act_codes: Vec<u32> = rules.actions.iter().map(action_code).collect();
    if !is_strictly_sorted_u32(&act_codes) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let mut ben_bytes: Vec<Vec<u8>> = Vec::with_capacity(rules.beneficiaries.len());
    for b in &rules.beneficiaries {
        if b.starts_with("0x") {
            let evm = parse_evm_bytes(b).ok_or_else(|| ApiError::invalid_request(trace_id))?;
            if evm == [0u8; 20] {
                return Err(ApiError::invalid_request(trace_id));
            }
            ben_bytes.push(evm.to_vec());
        } else if is_valid_address(b) {
            ben_bytes.push(b.as_bytes().to_vec());
        } else {
            return Err(ApiError::invalid_request(trace_id));
        }
    }
    if !is_strictly_sorted_bytes(&ben_bytes) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let mut app_bytes: Vec<Vec<u8>> = Vec::with_capacity(rules.approvers.len());
    for a in &rules.approvers {
        if !is_valid_stellar_strkey(a, 'G') {
            return Err(ApiError::invalid_request(trace_id));
        }
        app_bytes.push(a.as_bytes().to_vec());
    }
    if !is_strictly_sorted_bytes(&app_bytes) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !is_valid_amount(&rules.per_intent, true)
        || !is_valid_amount(&rules.daily, true)
        || !is_valid_amount(&rules.exposure, true)
        || !is_valid_amount(&rules.fee_cap, false)
        || !is_valid_amount(&rules.native_cap, false)
        || !is_valid_amount(&rules.minimum, true)
    {
        return Err(ApiError::invalid_amount(trace_id));
    }
    let per_intent = parse_canonical_amount(&rules.per_intent)
        .map_err(|_| ApiError::invalid_amount(trace_id))?;
    let daily =
        parse_canonical_amount(&rules.daily).map_err(|_| ApiError::invalid_amount(trace_id))?;
    let exposure =
        parse_canonical_amount(&rules.exposure).map_err(|_| ApiError::invalid_amount(trace_id))?;
    if per_intent > daily || daily > exposure {
        return Err(ApiError::policy_denied(trace_id));
    }
    let fee_cap =
        parse_canonical_amount(&rules.fee_cap).map_err(|_| ApiError::invalid_amount(trace_id))?;
    if rules.routes.iter().any(|r| {
        matches!(
            r,
            RouteId::CctpStellarSepoliaUsdcV1 | RouteId::OftStellarSepoliaOrblzV1
        )
    }) && !fee_cap.is_multiple_of(10)
    {
        return Err(ApiError::invalid_amount(trace_id));
    }
    Ok(())
}

pub fn compute_policy_digest(
    epoch_hex: &str,
    treasury_contract: &str,
    version: u32,
    rules: &Rules,
    trace_id: &str,
) -> Result<String, ApiError> {
    let epoch = parse_hex32(epoch_hex).ok_or_else(|| ApiError::invalid_request(trace_id))?;
    let start =
        parse_rfc3339_utc_seconds(&rules.start).map_err(|_| ApiError::invalid_request(trace_id))?;
    let end =
        parse_rfc3339_utc_seconds(&rules.end).map_err(|_| ApiError::invalid_request(trace_id))?;
    let per_intent = parse_canonical_amount(&rules.per_intent)
        .map_err(|_| ApiError::invalid_amount(trace_id))? as i128;
    let daily = parse_canonical_amount(&rules.daily)
        .map_err(|_| ApiError::invalid_amount(trace_id))? as i128;
    let exposure = parse_canonical_amount(&rules.exposure)
        .map_err(|_| ApiError::invalid_amount(trace_id))? as i128;
    let fee_cap = parse_canonical_amount(&rules.fee_cap)
        .map_err(|_| ApiError::invalid_amount(trace_id))? as i128;
    let native_cap = parse_canonical_amount(&rules.native_cap)
        .map_err(|_| ApiError::invalid_amount(trace_id))? as i128;
    let minimum = parse_canonical_amount(&rules.minimum)
        .map_err(|_| ApiError::invalid_amount(trace_id))? as i128;

    let mut pre = Vec::with_capacity(512);
    pre.extend_from_slice(b"ORBITRA/POLICY/1\0");
    pre.extend_from_slice(&epoch);
    push_len_bytes(&mut pre, treasury_contract.as_bytes());
    pre.extend_from_slice(&version.to_be_bytes());
    pre.extend_from_slice(&start.to_be_bytes());
    pre.extend_from_slice(&end.to_be_bytes());
    push_len_bytes(&mut pre, rules.asset.as_bytes());
    pre.extend_from_slice(&(rules.routes.len() as u32).to_be_bytes());
    for r in &rules.routes {
        pre.extend_from_slice(&route_code(r).to_be_bytes());
    }
    pre.extend_from_slice(&(rules.beneficiaries.len() as u32).to_be_bytes());
    for b in &rules.beneficiaries {
        if b.starts_with("0x") {
            let evm = parse_evm_bytes(b).ok_or_else(|| ApiError::invalid_request(trace_id))?;
            push_len_bytes(&mut pre, &evm);
        } else {
            push_len_bytes(&mut pre, b.as_bytes());
        }
    }
    pre.extend_from_slice(&(rules.actions.len() as u32).to_be_bytes());
    for a in &rules.actions {
        pre.extend_from_slice(&action_code(a).to_be_bytes());
    }
    pre.extend_from_slice(&per_intent.to_be_bytes());
    pre.extend_from_slice(&daily.to_be_bytes());
    pre.extend_from_slice(&exposure.to_be_bytes());
    pre.extend_from_slice(&fee_cap.to_be_bytes());
    pre.extend_from_slice(&native_cap.to_be_bytes());
    pre.extend_from_slice(&minimum.to_be_bytes());
    pre.extend_from_slice(&rules.threshold.to_be_bytes());
    pre.extend_from_slice(&(rules.approvers.len() as u32).to_be_bytes());
    for a in &rules.approvers {
        push_len_bytes(&mut pre, a.as_bytes());
    }
    Ok(hex_prefixed(&sha256(&pre)))
}

/// The amount limits `reserve` enforces on chain, as reason codes. Daily and exposure count every
/// held reservation. The second value is `held|usedToday|lifetime`, for the decision snapshot.
pub fn limit_reasons(
    s: &BackendStore,
    t_row: &TreasuryRow,
    rules: &Rules,
    asset: &str,
    gross: u128,
    now_secs: u64,
) -> (Vec<&'static str>, String) {
    let limit = |v: &str| parse_canonical_amount(v).unwrap_or(0);
    let held_sum: u128 = s
        .intents
        .values()
        .filter(|agg| {
            agg.intent.org_id == t_row.treasury.org_id
                && agg.intent.treasury_id == t_row.treasury.id
                && agg.bound.source_asset == asset
        })
        .filter_map(|agg| agg.reservation.as_ref())
        .filter(|r| r.state == ReservationState::Held)
        .filter_map(|r| parse_canonical_amount(&r.gross).ok())
        .sum();
    let day = now_secs / SECONDS_PER_DAY;
    let used_today = t_row
        .daily_used_by_asset_day
        .get(&(asset.to_owned(), day))
        .copied()
        .unwrap_or(0);
    let lifetime = t_row
        .lifetime_dispatched_by_asset
        .get(asset)
        .copied()
        .unwrap_or(0);
    let mut reasons = Vec::new();
    if gross == 0 || gross > limit(&rules.per_intent) {
        reasons.push("EXCEEDS_PER_INTENT_LIMIT");
    }
    if used_today.saturating_add(held_sum).saturating_add(gross) > limit(&rules.daily) {
        reasons.push("EXCEEDS_DAILY_LIMIT");
    }
    if lifetime.saturating_add(held_sum).saturating_add(gross) > limit(&rules.exposure) {
        reasons.push("EXCEEDS_EXPOSURE_LIMIT");
    }
    (reasons, format!("{held_sum}|{used_today}|{lifetime}"))
}

pub fn evaluate_policy_predicates(
    s: &BackendStore,
    t_row: &TreasuryRow,
    policy: &PolicyVersion,
    req: &QuoteRequest,
    now_secs: u64,
    actor: &str,
    intent_id: &str,
) -> Decision {
    let mut reasons = Vec::new();
    if t_row.treasury.paused {
        reasons.push("TREASURY_PAUSED".to_owned());
    }
    if t_row.spend_suppressed {
        reasons.push("SPEND_SUPPRESSED".to_owned());
    }
    if policy.state != PolicyState::Active {
        reasons.push("POLICY_NOT_ACTIVE".to_owned());
    }
    if let (Ok(start), Ok(end)) = (
        parse_rfc3339_utc_seconds(&policy.rules.start),
        parse_rfc3339_utc_seconds(&policy.rules.end),
    ) {
        if now_secs < start || now_secs >= end {
            reasons.push("OUTSIDE_POLICY_WINDOW".to_owned());
        }
    } else {
        reasons.push("INVALID_POLICY_WINDOW".to_owned());
    }
    if req.asset != policy.rules.asset {
        reasons.push("ASSET_NOT_ALLOWED".to_owned());
    }
    if !policy.rules.routes.contains(&req.route) {
        reasons.push("ROUTE_NOT_ALLOWED".to_owned());
    }
    if !policy.rules.beneficiaries.contains(&req.beneficiary) {
        reasons.push("BENEFICIARY_NOT_ALLOWED".to_owned());
    }
    if !policy.rules.actions.contains(&req.action) {
        reasons.push("ACTION_NOT_ALLOWED".to_owned());
    }
    let gross = parse_canonical_amount(&req.gross).unwrap_or(0);
    let (limits, totals) = limit_reasons(s, t_row, &policy.rules, &req.asset, gross, now_secs);
    reasons.extend(limits.into_iter().map(str::to_owned));
    let mut observation = String::new();
    // shortcut: only registered USDC is observed; other assets still pass without an observation.
    let row = s.balances.get(&(
        t_row.treasury.org_id.clone(),
        req.account_id.clone(),
        req.asset.clone(),
    ));
    if row.is_none()
        && s.require_usdc_observation
        && [STELLAR_USDC_ASSET_ID, SEPOLIA_USDC_ASSET_ID].contains(&req.asset.as_str())
    {
        reasons.push("BALANCE_STALE".to_owned());
    }
    if let Some(row) = row {
        let o = &row.obs;
        observation = [&o.observed, &o.observed_at, &o.height, &o.block_hash]
            .map(String::as_str)
            .join("|");
        let age =
            parse_rfc3339_utc_seconds(&row.obs.observed_at).map(|at| now_secs.saturating_sub(at));
        match parse_canonical_amount(&row.obs.observed) {
            Ok(bal) if age.is_ok_and(|a| a <= STALE_BALANCE_SECS) => {
                let (acct_held, _, _) = exposure_for_account(
                    s,
                    &t_row.treasury.org_id,
                    &t_row.treasury.id,
                    &req.account_id,
                    &req.asset,
                );
                if bal.saturating_sub(acct_held) < gross {
                    reasons.push("INSUFFICIENT_AVAILABLE_BALANCE".to_owned());
                }
            }
            _ => reasons.push("BALANCE_STALE".to_owned()),
        }
    }
    let allowed = reasons.is_empty();
    if allowed {
        reasons.push("POLICY_PASSED".to_owned());
    }
    let snapshot = derive_scoped_hash(
        b"ORBITRA/DECISION/1",
        &[
            &t_row.treasury.id,
            &policy.digest,
            &req.gross,
            &req.beneficiary,
            if allowed { "1" } else { "0" },
            actor,
            intent_id,
            &req.account_id,
            &route_code(&req.route).to_string(),
            &req.asset,
            &action_code(&req.action).to_string(),
            &observation,
            &totals,
            &reasons.join(","),
        ],
    );
    Decision {
        allowed,
        reasons,
        snapshot,
    }
}

pub const fn route_code(r: &RouteId) -> u32 {
    match r {
        RouteId::CctpStellarSepoliaUsdcV1 => 1,
        RouteId::CctpSepoliaStellarUsdcV1 => 2,
        RouteId::OftStellarSepoliaOrblzV1 => 3,
        RouteId::ItsStellarSepoliaOrbaxV1 => 4,
    }
}

pub const fn action_code(a: &Action) -> u32 {
    match a {
        Action::Transfer => 0,
        Action::ReferenceDeposit => 1,
    }
}

pub const fn network_str(n: &NetworkId) -> &'static str {
    match n {
        NetworkId::StellarTestnet => "stellar:testnet",
        NetworkId::Eip15511155111 => "eip155:11155111",
    }
}

pub fn push_len_bytes(out: &mut Vec<u8>, b: &[u8]) {
    let len = u32::try_from(b.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(b);
}

fn is_strictly_sorted_u32(items: &[u32]) -> bool {
    items.windows(2).all(|w| w[0] < w[1])
}

fn is_strictly_sorted_bytes(items: &[Vec<u8>]) -> bool {
    items.windows(2).all(|w| w[0] < w[1])
}

pub fn derive_scoped_uuid(domain: &[u8], parts: &[&str]) -> String {
    let mut pre = Vec::with_capacity(64);
    pre.extend_from_slice(domain);
    pre.push(0);
    for p in parts {
        push_len_bytes(&mut pre, p.as_bytes());
    }
    let h = sha256(&pre);
    let mut b = [0u8; 16];
    b.copy_from_slice(&h[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub fn derive_scoped_hash(domain: &[u8], parts: &[&str]) -> String {
    let mut pre = Vec::with_capacity(64);
    pre.extend_from_slice(domain);
    pre.push(0);
    for p in parts {
        push_len_bytes(&mut pre, p.as_bytes());
    }
    hex_prefixed(&sha256(&pre))
}

pub fn parse_canonical_amount(raw: &str) -> Result<u128, &'static str> {
    if raw.is_empty() || raw.len() > 38 {
        return Err("length");
    }
    let b = raw.as_bytes();
    if b.len() > 1 && b[0] == b'0' {
        return Err("leading zero");
    }
    if !b.iter().all(u8::is_ascii_digit) {
        return Err("non-digit");
    }
    let val = raw.parse::<u128>().map_err(|_| "overflow")?;
    if val > MAX_ATOMIC_U128 {
        return Err("max");
    }
    Ok(val)
}

pub fn parse_uuid_bytes(s: &str) -> Option<[u8; 16]> {
    if !is_valid_uuid_v4(s) && s.len() != 36 {
        return None;
    }
    let b = s.as_bytes();
    if b.len() != 36 || b[8] != b'-' || b[13] != b'-' || b[18] != b'-' || b[23] != b'-' {
        return None;
    }
    let mut out = [0u8; 16];
    let mut oi = 0usize;
    let mut i = 0usize;
    while i < 36 {
        if matches!(i, 8 | 13 | 18 | 23) {
            i += 1;
            continue;
        }
        let hi = hex_nib(b[i])?;
        let lo = hex_nib(b[i + 1])?;
        out[oi] = (hi << 4) | lo;
        oi += 1;
        i += 2;
    }
    Some(out)
}

pub fn parse_hex32(s: &str) -> Option<[u8; 32]> {
    if !is_valid_hash(s) {
        return None;
    }
    let b = s.as_bytes();
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_nib(b[2 + i * 2])?;
        let lo = hex_nib(b[2 + i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

/// On-chain policy form of a beneficiary, matching the policy digest: 20 EVM bytes or the
/// Stellar strkey text (inbound routes).
pub fn beneficiary_bytes(b: &str) -> Option<Vec<u8>> {
    if b.starts_with("0x") {
        parse_evm_bytes(b).map(|a| a.to_vec())
    } else {
        is_valid_address(b).then(|| b.as_bytes().to_vec())
    }
}

pub fn parse_evm_bytes(s: &str) -> Option<[u8; 20]> {
    if !is_valid_evm_address(s) {
        return None;
    }
    let b = s.as_bytes();
    let mut out = [0u8; 20];
    for i in 0..20 {
        let hi = hex_nib(b[2 + i * 2])?;
        let lo = hex_nib(b[2 + i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

pub fn parse_rfc3339_utc_seconds(s: &str) -> Result<u64, &'static str> {
    if !is_valid_utc_rfc3339(s) {
        return Err("format");
    }
    let year: i64 = s[0..4].parse().map_err(|_| "y")?;
    let month: i64 = s[5..7].parse().map_err(|_| "m")?;
    let day: i64 = s[8..10].parse().map_err(|_| "d")?;
    let hour: u64 = s[11..13].parse().map_err(|_| "h")?;
    let min: u64 = s[14..16].parse().map_err(|_| "min")?;
    let sec: u64 = s[17..19].parse().map_err(|_| "s")?;
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    if days < 0 {
        return Err("epoch");
    }
    Ok((days as u64) * 86_400 + hour * 3_600 + min * 60 + sec)
}

fn derive_contract_strkey(org_id: &str, treasury_id: &str) -> String {
    let mut payload = [0u8; 35];
    payload[0] = 16; // 'C' version byte (2 << 3)
    let h = sha256(format!("ORBITRA/CONTRACT/{org_id}/{treasury_id}").as_bytes());
    payload[1..33].copy_from_slice(&h);
    let crc = crc16_xmodem(&payload[..33]).to_le_bytes();
    payload[33] = crc[0];
    payload[34] = crc[1];
    base32_encode(&payload)
}

fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= u16::from(b) << 8;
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

fn base32_encode(data: &[u8]) -> String {
    const ALPH: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::with_capacity((data.len() * 8).div_ceil(5));
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for &b in data {
        buf = (buf << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPH[((buf >> bits) & 0x1f) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPH[((buf << (5 - bits)) & 0x1f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod ledger_id_tests {
    use super::*;

    #[test]
    fn entry_ids_are_unpredictable_and_reposting_adds_nothing() {
        let evidence = derive_scoped_hash(b"T", &["e"]);
        let post = |s: &mut BackendStore| {
            post_ledger(
                s,
                "o",
                "t",
                "a",
                Bucket::Free,
                Bucket::Held,
                1,
                &evidence,
                "l",
                "now",
            )
            .expect("post")
        };
        let (mut a, mut b) = (BackendStore::default(), BackendStore::default());
        post(&mut a);
        post(&mut a);
        post(&mut b);
        assert_eq!(a.ledger.len(), 1);
        assert_ne!(a.ledger[0].entry.id, b.ledger[0].entry.id);
    }
}

#[cfg(test)]
mod unset_digest_tests {
    #[test]
    fn only_the_all_zero_hash_is_unset() {
        let zeros = format!("0x{}", "0".repeat(64));
        assert!(super::is_unset_digest(&zeros));
        assert!(!super::is_unset_digest(&zeros.replace("00", "01")));
        assert!(!super::is_unset_digest("0x00"));
    }
}

#[cfg(test)]
mod beneficiary_tests {
    use super::beneficiary_bytes;

    #[test]
    fn stellar_and_evm_beneficiaries_both_encode_for_activation() {
        let c = "CAEYFYEUSVED74IZWTBXS75V4HWDDEW6WEPOHB5V22UQQNEEQG7EV5GF";
        assert_eq!(beneficiary_bytes(c), Some(c.as_bytes().to_vec()));
        let evm = "0x06408059f448f2d12ad66e95e17d1411c34be296";
        assert_eq!(beneficiary_bytes(evm).map(|b| b.len()), Some(20));
        assert_eq!(beneficiary_bytes("nonsense"), None);
    }
}
