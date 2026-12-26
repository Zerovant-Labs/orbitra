use crate::identity_r3;
use axum::{
    body::{to_bytes, Bytes},
    extract::Request,
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use ed25519_dalek::SigningKey;
use orbitra_rail_common::{
    Ack, Address, AssetId, Challenge, ChallengeRequest, Error, ErrorCode, Identity, Mode,
    NetworkId, Organization, ProofKind, Role, Status, User, Verify,
};
use std::cell::Cell;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
        Arc, RwLock,
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_BODY_BYTES: usize = 65_536;
pub const SESSION_COOKIE_NAME: &str = "__Host-orbitra";
pub const CSRF_HEADER: &str = "x-orbitra-csrf";
pub const IDEMPOTENCY_HEADER: &str = "idempotency-key";
pub const CHALLENGE_TTL_SECS: u64 = 120;
pub const SESSION_IDLE_TTL_SECS: u64 = 900;
pub const SESSION_ABS_TTL_SECS: u64 = 28_800;
pub const IDEMPOTENCY_TTL_SECS: u64 = 604_800;
pub const BOOTSTRAP_ORG_ID: &str = "00000000-0000-4000-8000-000000000000";

const SHA256_SUMS_BYTES: &[u8] = include_bytes!("../../../spec/SHA256SUMS");
const DEFAULT_SPEC_FALLBACK_HEX: &str =
    "0x0000000000000000000000000000000000000000000000000000000000000001";
const AUTH_SIGNING_KEY_ERR: &str =
    "ORBITRA_AUTH_SIGNING_KEY must be a 32-byte hex or base64 Ed25519 seed";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Permission {
    Public,
    Member,
    HumanRead,
    HumanAuditExport,
    HumanWrite,
    Proposer,
    Planner,
    Signer,
    Beneficiary,
    Admin,
    // Independent payee reviewer (R4 operator duty); a maker-only admin cannot self-verify.
    Reviewer,
}

#[derive(Clone, Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub body: Error,
    pub retry_after: Option<u64>,
}

impl ApiError {
    pub fn invalid_request(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidRequest,
            "Check the highlighted fields.",
            "Edit the request.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn session_required(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            ErrorCode::SessionRequired,
            "Your session has ended.",
            "Connect your wallet again.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn forbidden(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            ErrorCode::Forbidden,
            "You lack the required permission.",
            "Ask a treasury administrator.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn hold_on_chain(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            ErrorCode::StateConflict,
            "Funds are held on chain for this intent.",
            "Sign a void with a treasury administrator to release them.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn self_approval(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            ErrorCode::Forbidden,
            "You created this intent, so you cannot approve it.",
            "Ask another approver in the policy to sign.",
            false,
            trace_id.into(),
            None,
        )
    }

    /// `ContractError` of the treasury policy contract, explained instead of a 503.
    fn contract(code: u32, trace_id: String) -> Self {
        use ErrorCode as C;
        use StatusCode as S;
        let denied = S::UNPROCESSABLE_ENTITY;
        let (status, error, message, next) = match code {
            1 => (
                S::FORBIDDEN,
                C::Forbidden,
                "The treasury contract does not authorize this wallet for this action.",
                "Sign with an authorized wallet.",
            ),
            2 => (
                S::CONFLICT,
                C::StateConflict,
                "The policy version is not the active one on chain.",
                "Use the active policy and create a new intent.",
            ),
            3 => (
                denied,
                C::PolicyDenied,
                "The treasury, route or asset is paused.",
                "Ask an administrator to resume it.",
            ),
            4 => (
                denied,
                C::PolicyDenied,
                "The deadline or policy window has passed.",
                "Create a new intent inside an active window.",
            ),
            5 => (
                denied,
                C::UnsupportedRoute,
                "The treasury contract does not allow this route.",
                "Choose a route the policy allows.",
            ),
            6 => (
                denied,
                C::InvalidAmount,
                "The treasury contract rejected the amount.",
                "Check the amount and minimum receipt.",
            ),
            7 => (
                denied,
                C::PolicyDenied,
                "The amount exceeds the remaining policy budget.",
                "Lower the amount, release held reservations or raise the limit.",
            ),
            8 => (
                S::CONFLICT,
                C::StateConflict,
                "A required approval or grant is missing or revoked.",
                "Refresh approvals and grants.",
            ),
            9 => (
                S::CONFLICT,
                C::StateConflict,
                "This operation was already used on chain.",
                "Refresh the timeline.",
            ),
            10 => (
                denied,
                C::PolicyDenied,
                "The recipient is not allowed by the policy.",
                "Use an allowlisted recipient.",
            ),
            11 => (
                denied,
                C::PolicyDenied,
                "The fee exceeds the policy cap.",
                "Request a new quote or raise the fee cap.",
            ),
            12 => (
                denied,
                C::EvidenceIncomplete,
                "The evidence does not match the chain.",
                "Refresh and use the current policy and quote.",
            ),
            13 => (
                S::CONFLICT,
                C::StateConflict,
                "The treasury is not in a state that allows this step.",
                "Refresh the timeline.",
            ),
            14 => (
                denied,
                C::PolicyDenied,
                "The transfer rail rejected this dispatch.",
                "Check the treasury holds enough of the asset and its rail is set.",
            ),
            15 => (
                denied,
                C::PolicyDenied,
                "The treasury has reached a capacity limit.",
                "Release or settle open reservations.",
            ),
            16 => (
                S::PAYLOAD_TOO_LARGE,
                C::TooLarge,
                "The request exceeds contract resource limits.",
                "Reduce the request size.",
            ),
            17 => (
                S::BAD_REQUEST,
                C::InvalidRequest,
                "The treasury contract rejected a transfer leg.",
                "Check the route and recipients.",
            ),
            18 => (
                S::CONFLICT,
                C::StaleQuote,
                "The treasury contract rejected the quote.",
                "Request a new quote.",
            ),
            _ => (
                S::CONFLICT,
                C::StateConflict,
                "The treasury contract refused this operation.",
                "Refresh and check the policy.",
            ),
        };
        Self::new(status, error, message, next, false, trace_id, None)
    }

    pub fn treasury_unfunded(treasury: &str, trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::PolicyDenied,
            &format!("The treasury contract holds too little USDC. Fund {treasury} under Treasuries, then request a new quote."),
            "Fund the treasury contract.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn cctp_rail_missing(treasury: &str, trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorCode::DependencyUnavailable,
            &format!("This treasury has no working CCTP rail and Sepolia vault. An administrator must run scripts/testnet/wire-cctp-rail.sh {treasury} with its admin identity and epoch."),
            "Deploy the treasury's CCTP rail, then request a new quote.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn not_found(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            ErrorCode::NotFound,
            "This record is unavailable.",
            "Check the treasury and identifier.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn idempotency_mismatch(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            ErrorCode::IdempotencyMismatch,
            "This key belongs to a different request.",
            "Inspect the earlier request.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn too_large(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            ErrorCode::TooLarge,
            "Request exceeds the limit.",
            "Reduce the request size.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn policy_denied(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::PolicyDenied,
            "Policy prevents this transfer.",
            "Review policy limits.",
            false,
            trace_id.into(),
            None,
        )
    }

    /// `reserve` needs the proposer's signature and no current, valid one is stored.
    pub fn proposer_authorization_missing(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::PolicyDenied,
            "Cannot reserve: the proposer has not signed the authorization for this transfer.",
            "Have the proposer sign the reserve authorization, then prepare the reservation again.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn invalid_amount(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::InvalidAmount,
            "Amount or precision is invalid.",
            "Check atomic units.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn invalid_proof(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::InvalidProof,
            "Evidence could not be matched.",
            "Check network and signer.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn rate_limited(trace_id: impl Into<String>, retry_after: u64) -> Self {
        Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            ErrorCode::RateLimited,
            "Too many requests.",
            "Wait for Retry-After.",
            true,
            trace_id.into(),
            Some(retry_after.max(1)),
        )
    }

    pub fn payee_stale(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            ErrorCode::PayeeStale,
            "The payee details changed.",
            "Refresh the supplier and verify the current payee.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn duty_conflict(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            ErrorCode::DutyConflict,
            "A different person must review this change.",
            "Ask an independent operator.",
            false,
            trace_id.into(),
            None,
        )
    }

    pub fn dependency_unavailable(trace_id: impl Into<String>) -> Self {
        if let Some(code) = CONTRACT_ERROR.try_with(Cell::take).ok().flatten() {
            return Self::contract(code, trace_id.into());
        }
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorCode::DependencyUnavailable,
            "A required service is unavailable.",
            "Check status before continuing.",
            true,
            trace_id.into(),
            None,
        )
    }

    fn new(
        status: StatusCode,
        code: ErrorCode,
        message: &str,
        next_step: &str,
        retryable: bool,
        trace_id: String,
        retry_after: Option<u64>,
    ) -> Self {
        Self {
            status,
            body: Error {
                code,
                message: message.to_owned(),
                next_step: next_step.to_owned(),
                retryable,
                trace_id,
            },
            retry_after,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut resp = (self.status, Json(self.body)).into_response();
        let headers = resp.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        if let Some(secs) = self.retry_after {
            if let Ok(val) = HeaderValue::from_str(&secs.to_string()) {
                headers.insert(header::RETRY_AFTER, val);
            }
        }
        resp
    }
}

#[derive(Clone, Debug)]
pub struct ChallengeRecord {
    pub id: String,
    pub org_id: String,
    pub wallet: Address,
    pub kind: ProofKind,
    pub payload_b64: String,
    pub digest: [u8; 32],
    pub expires_at: u64,
    pub used: bool,
    pub expected_domain: String,
    pub expected_uri: String,
    pub nonce: String,
    pub purpose: identity_r3::ChallengePurpose,
    pub server_pubkey: Option<[u8; 32]>,
    pub treasury_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SessionRecord {
    pub id: String,
    pub org_id: String,
    pub user_id: String,
    pub csrf_token: String,
    pub created_at: u64,
    pub last_seen_at: u64,
    pub idle_expires_at: u64,
    pub abs_expires_at: u64,
    pub revoked: bool,
}

#[derive(Clone, Debug)]
pub struct VerifiedSession {
    pub session_id: String,
    pub user: User,
    pub csrf_token: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug)]
pub struct IdempotencyRecord {
    pub body_hash: [u8; 32],
    pub status: StatusCode,
    pub response_json: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug)]
pub struct DelegationScope {
    pub org_id: String,
    pub treasury_id: String,
    pub user_id: String,
    pub active: bool,
}

#[derive(Debug, Default)]
struct AuthStore {
    orgs: BTreeMap<String, Organization>,
    users_by_id: BTreeMap<String, User>,
    users_by_org_wallet: BTreeMap<(String, String), String>,
    challenges: BTreeMap<String, ChallengeRecord>,
    sessions_by_hash: BTreeMap<[u8; 32], SessionRecord>,
    idempotency: BTreeMap<(String, String, String, String), IdempotencyRecord>,
    treasuries: BTreeMap<String, String>,
    accounts: BTreeMap<String, (String, String)>,
    policies: BTreeMap<String, (String, String)>,
    delegations: BTreeMap<String, DelegationScope>,
    intents: BTreeMap<String, (String, String)>,
    preparations: BTreeMap<String, (String, String)>,
}

#[derive(Clone)]
pub struct AuthState {
    pub mode: Mode,
    pub spec_digest: String,
    pub allowed_origin: String,
    ready: Arc<AtomicBool>,
    clock_offset_secs: Arc<AtomicI64>,
    fixed_now_secs: Arc<AtomicU64>,
    auth_signing_secret: Arc<RwLock<Option<[u8; 32]>>>,
    webhook_key: Arc<RwLock<Option<[u8; 32]>>>,
    store: Arc<RwLock<AuthStore>>,
}

impl std::fmt::Debug for AuthState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let has_secret = self
            .auth_signing_secret
            .read()
            .map(|g| g.is_some())
            .unwrap_or(false);
        f.debug_struct("AuthState")
            .field("mode", &self.mode)
            .field("spec_digest", &self.spec_digest)
            .field("allowed_origin", &self.allowed_origin)
            .field("ready", &self.ready)
            .field("has_auth_signing_secret", &has_secret)
            .finish_non_exhaustive()
    }
}

impl AuthState {
    pub fn empty(allowed_origin: impl Into<String>) -> Self {
        let spec_digest = match std::env::var("ORBITRA_SPEC_DIGEST") {
            Ok(val) if is_valid_hash(&val) => val,
            _ => {
                if SHA256_SUMS_BYTES.is_empty() {
                    DEFAULT_SPEC_FALLBACK_HEX.to_owned()
                } else {
                    hex_prefixed(&sha256(SHA256_SUMS_BYTES))
                }
            }
        };
        Self {
            mode: Mode::Local,
            spec_digest,
            allowed_origin: allowed_origin.into(),
            ready: Arc::new(AtomicBool::new(false)),
            clock_offset_secs: Arc::new(AtomicI64::new(0)),
            fixed_now_secs: Arc::new(AtomicU64::new(0)),
            auth_signing_secret: Arc::new(RwLock::new(None)),
            // Absent or malformed leaves no key, and every webhook secret operation refuses.
            webhook_key: Arc::new(RwLock::new(
                std::env::var("ORBITRA_WEBHOOK_SECRET_KEY")
                    .ok()
                    .and_then(|raw| crate::b08::unhex::<32>(raw.trim())),
            )),
            store: Arc::new(RwLock::new(AuthStore::default())),
        }
    }

    pub fn from_env() -> Self {
        let origin =
            std::env::var("ORBITRA_ORIGIN").unwrap_or_else(|_| "http://localhost:3000".to_owned());
        let state = Self::empty(origin);
        state.seed_local_fixture();
        state
    }

    pub fn from_testnet_env(spec_digest: String) -> Result<Self, &'static str> {
        let raw_origin = std::env::var("ORBITRA_ORIGIN")
            .map_err(|_| "ORBITRA_ORIGIN is required in TESTNET mode")?;
        let origin = validate_testnet_origin(&raw_origin)?;
        let auth_signing_secret = match std::env::var("ORBITRA_AUTH_SIGNING_KEY") {
            Ok(raw) if !raw.trim().is_empty() => Some(parse_auth_signing_key(&raw)?),
            Ok(_) | Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => return Err(AUTH_SIGNING_KEY_ERR),
        };
        let mut state = Self::empty(origin);
        state.mode = Mode::Testnet;
        if let Some(secret) = auth_signing_secret {
            *state
                .auth_signing_secret
                .write()
                .expect("auth signing secret write lock") = Some(secret);
        }
        if is_valid_hash(&spec_digest) {
            state.spec_digest = spec_digest;
        }
        Ok(state)
    }

    /// The key that seals webhook signing secrets at rest.
    pub(crate) fn webhook_key(&self) -> Option<[u8; 32]> {
        *self.webhook_key.read().expect("webhook key read lock")
    }

    #[cfg(test)]
    pub(crate) fn set_webhook_key_for_test(&self, key: Option<[u8; 32]>) {
        *self.webhook_key.write().expect("webhook key write lock") = key;
    }

    pub fn set_auth_signing_secret_for_test(&self, secret: [u8; 32]) {
        let mut guard = self
            .auth_signing_secret
            .write()
            .expect("auth signing secret write lock");
        *guard = Some(secret);
    }

    pub fn has_auth_signing_secret(&self) -> bool {
        self.auth_signing_secret
            .read()
            .expect("auth signing secret read lock")
            .is_some()
    }

    pub(crate) fn auth_signing_secret(&self) -> Option<[u8; 32]> {
        *self
            .auth_signing_secret
            .read()
            .expect("auth signing secret read lock")
    }

    pub(crate) fn testnet_server_pubkey(&self) -> Option<[u8; 32]> {
        self.auth_signing_secret()
            .map(|secret| SigningKey::from_bytes(&secret).verifying_key().to_bytes())
    }

    pub fn store_challenge(&self, rec: ChallengeRecord) {
        let mut store = self.store.write().expect("auth store write lock");
        store.challenges.insert(rec.id.clone(), rec);
    }

    pub fn mark_challenge_used(&self, challenge_id: &str) -> bool {
        let mut store = self.store.write().expect("auth store write lock");
        if let Some(ch) = store.challenges.get_mut(challenge_id) {
            if ch.used {
                return false;
            }
            ch.used = true;
            return true;
        }
        false
    }

    pub fn insert_session_record(&self, token_hash: [u8; 32], rec: SessionRecord) {
        let mut store = self.store.write().expect("auth store write lock");
        store.sessions_by_hash.insert(token_hash, rec);
    }

    pub fn session_record_by_token(&self, token: &str) -> Option<SessionRecord> {
        let token_hash = sha256(token.as_bytes());
        let store = self.store.read().expect("auth store read lock");
        store.sessions_by_hash.get(&token_hash).cloned()
    }

    pub(crate) fn set_session_revoked(&self, token_hash: &[u8; 32], revoked: bool) {
        let mut store = self.store.write().expect("auth store write lock");
        if let Some(rec) = store.sessions_by_hash.get_mut(token_hash) {
            rec.revoked = revoked;
        }
    }

    pub fn origin_domain(&self) -> &str {
        origin_domain(&self.allowed_origin)
    }

    pub fn challenge_record(&self, challenge_id: &str) -> Option<ChallengeRecord> {
        let store = self.store.read().expect("auth store read lock");
        store.challenges.get(challenge_id).cloned()
    }

    pub fn list_org_users(&self, org_id: &str) -> Vec<User> {
        let store = self.store.read().expect("auth store read lock");
        store
            .users_by_id
            .values()
            .filter(|u| u.org_id == org_id)
            .cloned()
            .collect()
    }

    pub fn switch_session_org(
        &self,
        old_token: &str,
        wallet: &str,
        target_org_id: &str,
        trace_id: &str,
    ) -> Result<(VerifiedSession, String), ApiError> {
        let old_hash = sha256(old_token.as_bytes());
        let now = self.now_secs();
        let new_token = base64url_encode(&self.random_32());
        let new_hash = sha256(new_token.as_bytes());
        let new_csrf = hex_prefixed(&self.random_32());
        let new_session_id = self.new_uuid();

        let mut store = self.store.write().expect("auth store write lock");
        let old = store
            .sessions_by_hash
            .get(&old_hash)
            .ok_or_else(|| ApiError::session_required(trace_id))?;
        if old.revoked || now >= old.idle_expires_at || now >= old.abs_expires_at {
            return Err(ApiError::session_required(trace_id));
        }
        let target_user_id = store
            .users_by_org_wallet
            .get(&(target_org_id.to_owned(), wallet.to_owned()))
            .cloned()
            .ok_or_else(|| ApiError::forbidden(trace_id))?;
        let target_user = store
            .users_by_id
            .get(&target_user_id)
            .cloned()
            .ok_or_else(|| ApiError::forbidden(trace_id))?;
        if !target_user.enabled || target_user.role == Role::Public {
            return Err(ApiError::forbidden(trace_id));
        }
        if let Some(old_mut) = store.sessions_by_hash.get_mut(&old_hash) {
            old_mut.revoked = true;
        }
        let idle_expires_at = now.saturating_add(SESSION_IDLE_TTL_SECS);
        let abs_expires_at = now.saturating_add(SESSION_ABS_TTL_SECS);
        let expires_at = idle_expires_at.min(abs_expires_at);
        store.sessions_by_hash.insert(
            new_hash,
            SessionRecord {
                id: new_session_id.clone(),
                org_id: target_org_id.to_owned(),
                user_id: target_user.id.clone(),
                csrf_token: new_csrf.clone(),
                created_at: now,
                last_seen_at: now,
                idle_expires_at,
                abs_expires_at,
                revoked: false,
            },
        );
        Ok((
            VerifiedSession {
                session_id: new_session_id,
                user: target_user,
                csrf_token: new_csrf,
                expires_at,
            },
            new_token,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn verify_link_proof(
        &self,
        kind: ProofKind,
        payload_b64: &str,
        wallet: &str,
        expected_domain: &str,
        expected_uri: &str,
        expected_nonce: &str,
        expected_request_id: &str,
        server_pubkey: Option<&[u8; 32]>,
        signature_b64: &str,
        now_secs: u64,
    ) -> Result<[u8; 32], identity_r3::IdentityError> {
        let sig_bytes = decode_link_signature(&kind, signature_b64)
            .ok_or(identity_r3::IdentityError::InvalidSignature)?;
        if sig_bytes.is_empty() {
            return Err(identity_r3::IdentityError::InvalidSignature);
        }

        let crypto_result = match kind {
            ProofKind::Sep10 => match server_pubkey {
                None => Err(identity_r3::IdentityError::MissingSignature),
                Some(server_pk) => {
                    let key_ok = match self.auth_signing_secret() {
                        Some(secret) => {
                            let expected_pk =
                                SigningKey::from_bytes(&secret).verifying_key().to_bytes();
                            ct_eq(server_pk, &expected_pk)
                        }
                        None => self.mode != Mode::Testnet,
                    };
                    if !key_ok {
                        Err(identity_r3::IdentityError::InvalidSignature)
                    } else {
                        identity_r3::verify_sep10_response(&identity_r3::Sep10VerifyParams {
                            signed_xdr_b64: signature_b64,
                            expected_challenge_xdr_b64: payload_b64,
                            expected_server_pubkey: server_pk,
                            expected_client_account: wallet,
                            expected_domain,
                            expected_home_domain: expected_domain,
                            expected_purpose: identity_r3::ChallengePurpose::LinkAccount,
                            network_passphrase: identity_r3::STELLAR_TESTNET_PASSPHRASE,
                            now_secs,
                        })
                        .map(|proof| proof.tx_hash)
                    }
                }
            },
            ProofKind::Siwe => match base64_decode(payload_b64) {
                None => Err(identity_r3::IdentityError::InvalidInput),
                Some(msg_bytes) => match std::str::from_utf8(&msg_bytes) {
                    Err(_) => Err(identity_r3::IdentityError::InvalidInput),
                    Ok(message) => {
                        identity_r3::verify_siwe_signature(&identity_r3::SiweVerifyParams {
                            message,
                            signature: &sig_bytes,
                            expected_address: wallet,
                            expected_domain,
                            expected_uri,
                            expected_chain_id: identity_r3::SEPOLIA_CHAIN_ID,
                            expected_nonce,
                            expected_request_id,
                            now_secs,
                        })
                        .map(|proof| proof.message_digest)
                    }
                },
            },
        };

        if self.mode == Mode::Local {
            if let Ok(digest) = crypto_result {
                return Ok(digest);
            }
            let expected_sig =
                sha256(format!("ORBITRA-LOCAL-PROOF-V1:{wallet}:{payload_b64}").as_bytes());
            if ct_eq(&sig_bytes, &expected_sig) {
                return Ok(expected_sig);
            }
        }

        crypto_result
    }

    pub fn local_default() -> Self {
        let state = Self::empty("http://localhost:3000");
        state.seed_local_fixture();
        state
    }

    fn seed_local_fixture(&self) {
        let fixture_org = "00000000-0000-4000-8000-000000000001";
        let fixture_op_user = "00000000-0000-4000-8000-000000000001";
        let fixture_admin_user = "00000000-0000-4000-8000-000000000002";
        self.seed_org(fixture_org, "Fixture");
        self.seed_user(User {
            id: fixture_op_user.to_owned(),
            org_id: fixture_org.to_owned(),
            wallet: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_owned(),
            role: Role::Operator,
            enabled: true,
        });
        self.seed_user(User {
            id: fixture_admin_user.to_owned(),
            org_id: fixture_org.to_owned(),
            wallet: "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H".to_owned(),
            role: Role::Admin,
            enabled: true,
        });
        self.seed_treasury(fixture_org, fixture_org);
        self.seed_account(fixture_org, fixture_org, fixture_org);
        self.seed_policy(fixture_org, fixture_org, fixture_org);
        self.seed_delegation(fixture_org, fixture_org, fixture_org, fixture_op_user, true);
        self.seed_intent(fixture_org, fixture_org, fixture_org);
        self.seed_preparation(fixture_org, fixture_org, fixture_org);
    }

    pub fn set_ready(&self, ready: bool) {
        self.ready.store(ready, Ordering::SeqCst);
    }

    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    pub fn set_fixed_now_secs(&self, now: u64) {
        self.fixed_now_secs.store(now, Ordering::SeqCst);
    }

    pub fn advance_time_secs(&self, delta: i64) {
        self.clock_offset_secs.fetch_add(delta, Ordering::SeqCst);
    }

    pub fn now_secs(&self) -> u64 {
        let fixed = self.fixed_now_secs.load(Ordering::SeqCst);
        let base = if fixed > 0 { fixed } else { system_now_secs() };
        let offset = self.clock_offset_secs.load(Ordering::SeqCst);
        if offset >= 0 {
            base.saturating_add(offset as u64)
        } else {
            base.saturating_sub(offset.unsigned_abs())
        }
    }

    pub fn next_trace_id(&self) -> String {
        self.new_uuid()
    }

    pub fn new_uuid(&self) -> String {
        let bytes = self.random_32();
        format_uuid_v4(&bytes[..16])
    }

    pub(crate) fn random_32(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        getrandom::getrandom(&mut out).expect("OS CSPRNG unavailable");
        out
    }

    pub fn org_ids(&self) -> Vec<String> {
        let store = self.store.read().expect("auth store read lock");
        store.orgs.keys().cloned().collect()
    }

    pub fn seed_org(&self, org_id: &str, name: &str) {
        let mut store = self.store.write().expect("auth store write lock");
        store.orgs.insert(
            org_id.to_owned(),
            Organization {
                id: org_id.to_owned(),
                name: name.to_owned(),
                created_at: format_utc_rfc3339(self.now_secs()),
            },
        );
    }

    pub fn seed_user(&self, user: User) {
        let mut store = self.store.write().expect("auth store write lock");
        store
            .users_by_org_wallet
            .insert((user.org_id.clone(), user.wallet.clone()), user.id.clone());
        store.users_by_id.insert(user.id.clone(), user);
    }

    pub fn seed_treasury(&self, org_id: &str, treasury_id: &str) {
        let mut store = self.store.write().expect("auth store write lock");
        store
            .treasuries
            .insert(treasury_id.to_owned(), org_id.to_owned());
    }

    pub fn seed_account(&self, org_id: &str, treasury_id: &str, account_id: &str) {
        let mut store = self.store.write().expect("auth store write lock");
        store.accounts.insert(
            account_id.to_owned(),
            (org_id.to_owned(), treasury_id.to_owned()),
        );
    }

    pub fn seed_policy(&self, org_id: &str, treasury_id: &str, policy_id: &str) {
        let mut store = self.store.write().expect("auth store write lock");
        store.policies.insert(
            policy_id.to_owned(),
            (org_id.to_owned(), treasury_id.to_owned()),
        );
    }

    pub fn seed_delegation(
        &self,
        org_id: &str,
        treasury_id: &str,
        delegation_id: &str,
        user_id: &str,
        active: bool,
    ) {
        let mut store = self.store.write().expect("auth store write lock");
        store.delegations.insert(
            delegation_id.to_owned(),
            DelegationScope {
                org_id: org_id.to_owned(),
                treasury_id: treasury_id.to_owned(),
                user_id: user_id.to_owned(),
                active,
            },
        );
    }

    pub fn seed_intent(&self, org_id: &str, treasury_id: &str, intent_id: &str) {
        let mut store = self.store.write().expect("auth store write lock");
        store.intents.insert(
            intent_id.to_owned(),
            (org_id.to_owned(), treasury_id.to_owned()),
        );
    }

    pub fn seed_preparation(&self, org_id: &str, subject_id: &str, preparation_id: &str) {
        let mut store = self.store.write().expect("auth store write lock");
        store.preparations.insert(
            preparation_id.to_owned(),
            (org_id.to_owned(), subject_id.to_owned()),
        );
    }

    pub fn seed_idempotency(
        &self,
        org_id: &str,
        user_id: &str,
        operation: &str,
        key: &str,
        record: IdempotencyRecord,
    ) {
        let mut store = self.store.write().expect("auth store write lock");
        store.idempotency.insert(
            (
                org_id.to_owned(),
                user_id.to_owned(),
                operation.to_owned(),
                key.to_owned(),
            ),
            record,
        );
    }

    pub fn challenge_count(&self) -> usize {
        self.store
            .read()
            .expect("auth store read lock")
            .challenges
            .len()
    }

    pub fn session_count(&self) -> usize {
        self.store
            .read()
            .expect("auth store read lock")
            .sessions_by_hash
            .len()
    }

    pub fn has_treasury_in_org(&self, org_id: &str, treasury_id: &str) -> bool {
        let store = self.store.read().expect("auth store read lock");
        store
            .treasuries
            .get(treasury_id)
            .is_some_and(|owner| owner == org_id)
    }

    pub fn has_account_in_treasury(
        &self,
        org_id: &str,
        treasury_id: &str,
        account_id: &str,
    ) -> bool {
        let store = self.store.read().expect("auth store read lock");
        store
            .accounts
            .get(account_id)
            .is_some_and(|(o, t)| o == org_id && t == treasury_id)
    }

    pub fn has_policy_in_treasury(&self, org_id: &str, treasury_id: &str, policy_id: &str) -> bool {
        let store = self.store.read().expect("auth store read lock");
        store
            .policies
            .get(policy_id)
            .is_some_and(|(o, t)| o == org_id && t == treasury_id)
    }

    pub fn has_delegation_in_treasury(
        &self,
        org_id: &str,
        treasury_id: &str,
        delegation_id: &str,
    ) -> bool {
        let store = self.store.read().expect("auth store read lock");
        store
            .delegations
            .get(delegation_id)
            .is_some_and(|d| d.org_id == org_id && d.treasury_id == treasury_id)
    }

    pub fn has_intent_in_org(&self, org_id: &str, intent_id: &str) -> bool {
        let store = self.store.read().expect("auth store read lock");
        store
            .intents
            .get(intent_id)
            .is_some_and(|(o, _)| o == org_id)
    }

    pub fn has_preparation_in_org(&self, org_id: &str, preparation_id: &str) -> bool {
        let store = self.store.read().expect("auth store read lock");
        store
            .preparations
            .get(preparation_id)
            .is_some_and(|(o, _)| o == org_id)
    }

    pub fn agent_has_active_grant(
        &self,
        org_id: &str,
        user_id: &str,
        treasury_id: Option<&str>,
    ) -> bool {
        let store = self.store.read().expect("auth store read lock");
        store.delegations.values().any(|d| {
            d.active
                && d.org_id == org_id
                && d.user_id == user_id
                && treasury_id.is_none_or(|t| d.treasury_id == t)
        })
    }

    pub fn lookup_idempotency(
        &self,
        org_id: &str,
        user_id: &str,
        operation: &str,
        key: &str,
        body_hash: [u8; 32],
        trace_id: &str,
    ) -> Result<Option<(StatusCode, String)>, ApiError> {
        let now = self.now_secs();
        let store = self.store.read().expect("auth store read lock");
        let map_key = (
            org_id.to_owned(),
            user_id.to_owned(),
            operation.to_owned(),
            key.to_owned(),
        );
        if let Some(entry) = store.idempotency.get(&map_key) {
            if now < entry.expires_at {
                if !ct_eq(&entry.body_hash, &body_hash) {
                    return Err(ApiError::idempotency_mismatch(trace_id));
                }
                return Ok(Some((entry.status, entry.response_json.clone())));
            }
        }
        Ok(None)
    }
}

pub fn role_permits(role: &Role, perm: Permission) -> bool {
    match perm {
        Permission::Public => true,
        Permission::Member => !matches!(role, Role::Public),
        Permission::HumanRead => matches!(
            role,
            Role::Admin | Role::Operator | Role::Auditor | Role::Developer
        ),
        Permission::HumanAuditExport => {
            matches!(role, Role::Admin | Role::Operator | Role::Auditor)
        }
        Permission::HumanWrite => matches!(role, Role::Admin | Role::Operator),
        Permission::Proposer => matches!(role, Role::Admin | Role::Operator | Role::Agent),
        Permission::Planner => matches!(role, Role::Operator | Role::Agent),
        Permission::Signer => matches!(role, Role::Admin | Role::Operator),
        Permission::Beneficiary => matches!(role, Role::Admin | Role::Operator),
        Permission::Admin => matches!(role, Role::Admin),
        Permission::Reviewer => matches!(role, Role::Operator),
    }
}

pub fn verify_origin(
    state: &AuthState,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<(), ApiError> {
    if let Some(sec_fetch) = headers.get("sec-fetch-site") {
        let Ok(val) = sec_fetch.to_str() else {
            return Err(ApiError::forbidden(trace_id));
        };
        if val.eq_ignore_ascii_case("cross-site") {
            return Err(ApiError::forbidden(trace_id));
        }
    }
    let mut origins = headers.get_all(header::ORIGIN).iter();
    if let Some(first) = origins.next() {
        if origins.next().is_some() {
            return Err(ApiError::forbidden(trace_id));
        }
        let Ok(origin_str) = first.to_str() else {
            return Err(ApiError::forbidden(trace_id));
        };
        if origin_str != state.allowed_origin {
            return Err(ApiError::forbidden(trace_id));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub struct InvalidCookie;

pub fn extract_session_token(headers: &HeaderMap) -> Result<Option<String>, InvalidCookie> {
    let mut found: Option<String> = None;
    for value in headers.get_all(header::COOKIE) {
        let cookie_str = value.to_str().map_err(|_| InvalidCookie)?;
        for part in cookie_str.split(';') {
            let trimmed = part.trim();
            if let Some(rest) = trimmed.strip_prefix(SESSION_COOKIE_NAME) {
                let Some(token) = rest.strip_prefix('=') else {
                    continue;
                };
                if token.is_empty() || found.is_some() {
                    return Err(InvalidCookie);
                }
                found = Some(token.to_owned());
            }
        }
    }
    Ok(found)
}

pub fn verify_session(
    state: &AuthState,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<VerifiedSession, ApiError> {
    let token = match extract_session_token(headers) {
        Ok(Some(t)) => t,
        Ok(None) | Err(InvalidCookie) => return Err(ApiError::session_required(trace_id)),
    };
    let token_hash = sha256(token.as_bytes());
    let now = state.now_secs();
    let mut store = state.store.write().expect("auth store write lock");
    let session = store
        .sessions_by_hash
        .get_mut(&token_hash)
        .ok_or_else(|| ApiError::session_required(trace_id))?;
    if session.revoked || now >= session.idle_expires_at || now >= session.abs_expires_at {
        return Err(ApiError::session_required(trace_id));
    }
    session.last_seen_at = now;
    session.idle_expires_at =
        (now.saturating_add(SESSION_IDLE_TTL_SECS)).min(session.abs_expires_at);
    let session_id = session.id.clone();
    let user_id = session.user_id.clone();
    let org_id = session.org_id.clone();
    let csrf_token = session.csrf_token.clone();
    let expires_at = session.idle_expires_at.min(session.abs_expires_at);
    let user = store
        .users_by_id
        .get(&user_id)
        .filter(|u| u.org_id == org_id && u.enabled && u.role != Role::Public)
        .cloned()
        .ok_or_else(|| ApiError::session_required(trace_id))?;
    Ok(VerifiedSession {
        session_id,
        user,
        csrf_token,
        expires_at,
    })
}

pub fn verify_csrf(
    session: &VerifiedSession,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<(), ApiError> {
    let mut vals = headers.get_all(CSRF_HEADER).iter();
    let Some(first) = vals.next() else {
        return Err(ApiError::forbidden(trace_id));
    };
    if vals.next().is_some() {
        return Err(ApiError::forbidden(trace_id));
    }
    let Ok(csrf_str) = first.to_str() else {
        return Err(ApiError::forbidden(trace_id));
    };
    if !is_valid_hash(csrf_str) {
        return Err(ApiError::forbidden(trace_id));
    }
    if !ct_eq(csrf_str.as_bytes(), session.csrf_token.as_bytes()) {
        return Err(ApiError::forbidden(trace_id));
    }
    Ok(())
}

pub fn extract_idempotency_key(headers: &HeaderMap, trace_id: &str) -> Result<String, ApiError> {
    let mut vals = headers.get_all(IDEMPOTENCY_HEADER).iter();
    let Some(first) = vals.next() else {
        return Err(ApiError::invalid_request(trace_id));
    };
    if vals.next().is_some() {
        return Err(ApiError::invalid_request(trace_id));
    }
    let Ok(key_str) = first.to_str() else {
        return Err(ApiError::invalid_request(trace_id));
    };
    if !is_valid_uuid_v4(key_str) {
        return Err(ApiError::invalid_request(trace_id));
    }
    Ok(key_str.to_owned())
}

pub async fn read_limited_body(req: Request, trace_id: &str) -> Result<Bytes, ApiError> {
    if let Some(cl) = req.headers().get(header::CONTENT_LENGTH) {
        let Ok(cl_str) = cl.to_str() else {
            return Err(ApiError::invalid_request(trace_id));
        };
        let Ok(cl_val) = cl_str.trim().parse::<usize>() else {
            return Err(ApiError::invalid_request(trace_id));
        };
        if cl_val > MAX_BODY_BYTES {
            return Err(ApiError::too_large(trace_id));
        }
    }
    to_bytes(req.into_body(), MAX_BODY_BYTES)
        .await
        .map_err(|_| ApiError::too_large(trace_id))
}

/// Like `read_limited_body` with a caller-chosen cap (attachment upload only).
pub async fn read_body_up_to(req: Request, max: usize, trace_id: &str) -> Result<Bytes, ApiError> {
    if let Some(cl) = req.headers().get(header::CONTENT_LENGTH) {
        let cl_val = cl
            .to_str()
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .ok_or_else(|| ApiError::invalid_request(trace_id))?;
        if cl_val > max {
            return Err(ApiError::too_large(trace_id));
        }
    }
    to_bytes(req.into_body(), max)
        .await
        .map_err(|_| ApiError::too_large(trace_id))
}

pub fn require_json_content_type(headers: &HeaderMap, trace_id: &str) -> Result<(), ApiError> {
    let Some(ct) = headers.get(header::CONTENT_TYPE) else {
        return Err(ApiError::invalid_request(trace_id));
    };
    let Ok(ct_str) = ct.to_str() else {
        return Err(ApiError::invalid_request(trace_id));
    };
    let media = ct_str.split(';').next().unwrap_or("").trim();
    if !media.eq_ignore_ascii_case("application/json") {
        return Err(ApiError::invalid_request(trace_id));
    }
    Ok(())
}

pub async fn parse_json_body<T>(
    headers: &HeaderMap,
    bytes: &[u8],
    trace_id: &str,
) -> Result<T, ApiError>
where
    Json<T>: axum::extract::FromRequest<()>,
{
    require_json_content_type(headers, trace_id)?;
    let mut req = Request::new(axum::body::Body::from(bytes.to_vec()));
    *req.headers_mut() = headers.clone();
    <Json<T> as axum::extract::FromRequest<()>>::from_request(req, &())
        .await
        .map(|Json(val)| val)
        .map_err(|_| ApiError::invalid_request(trace_id))
}

pub fn request_fingerprint(method: &Method, path: &str, body: &[u8]) -> [u8; 32] {
    let mut data = Vec::with_capacity(method.as_str().len() + path.len() + body.len() + 2);
    data.extend_from_slice(method.as_str().as_bytes());
    data.push(b'\n');
    data.extend_from_slice(path.as_bytes());
    data.push(b'\n');
    data.extend_from_slice(body);
    sha256(&data)
}

pub fn sign_local_challenge(wallet: &str, challenge_payload: &str) -> String {
    let msg = format!("ORBITRA-LOCAL-PROOF-V1:{wallet}:{challenge_payload}");
    base64_encode(&sha256(msg.as_bytes()))
}

pub async fn handle_challenge(
    state: &AuthState,
    headers: &HeaderMap,
    body_bytes: &[u8],
    trace_id: &str,
) -> Result<Response, ApiError> {
    verify_origin(state, headers, trace_id)?;
    let req: ChallengeRequest = parse_json_body(headers, body_bytes, trace_id).await?;
    if !is_valid_uuid_v4(&req.org_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if req.org_id == BOOTSTRAP_ORG_ID {
        return Err(ApiError::not_found(trace_id));
    }
    match req.kind {
        ProofKind::Sep10 => {
            if !is_valid_stellar_strkey(&req.wallet, 'G') {
                return Err(ApiError::invalid_request(trace_id));
            }
        }
        ProofKind::Siwe => {
            if !is_valid_evm_address(&req.wallet) {
                return Err(ApiError::invalid_request(trace_id));
            }
            // SIWE challenges are permitted only inside an existing authenticated session for linkAccount.
            let session = verify_session(state, headers, trace_id)
                .map_err(|_| ApiError::forbidden(trace_id))?;
            if state.mode == Mode::Testnet && session.user.org_id != req.org_id {
                return Err(ApiError::forbidden(trace_id));
            }
        }
    }

    let testnet_server_secret = if state.mode == Mode::Testnet && req.kind == ProofKind::Sep10 {
        Some(
            state
                .auth_signing_secret()
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?,
        )
    } else {
        None
    };

    let now = state.now_secs();
    let expires_at = now.saturating_add(CHALLENGE_TTL_SECS);
    let challenge_id = state.new_uuid();
    let nonce_bytes = state.random_32();
    let nonce = hex_lower(&nonce_bytes);
    let expires_str = format_utc_rfc3339(expires_at);
    let issued_str = format_utc_rfc3339(now);
    let domain = state.origin_domain().to_owned();

    let mut store = state.store.write().expect("auth store write lock");
    if !store.orgs.contains_key(&req.org_id) {
        return Err(ApiError::not_found(trace_id));
    }
    if req.kind == ProofKind::Sep10 {
        let Some(uid) = store
            .users_by_org_wallet
            .get(&(req.org_id.clone(), req.wallet.clone()))
            .cloned()
        else {
            return Err(ApiError::not_found(trace_id));
        };
        let Some(user) = store.users_by_id.get(&uid) else {
            return Err(ApiError::not_found(trace_id));
        };
        if !user.enabled || user.role == Role::Public {
            return Err(ApiError::forbidden(trace_id));
        }
    }

    let (payload_b64, digest, purpose, server_pubkey, record_expires_at, record_expires_str) =
        if state.mode == Mode::Testnet {
            match req.kind {
                ProofKind::Sep10 => {
                    let server_secret = testnet_server_secret
                        .as_ref()
                        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
                    let sep10 =
                        identity_r3::build_sep10_challenge(&identity_r3::Sep10ChallengeParams {
                            server_secret,
                            client_account: &req.wallet,
                            domain: &domain,
                            home_domain: &domain,
                            purpose: identity_r3::ChallengePurpose::Login,
                            nonce: &nonce_bytes,
                            issued_at: now,
                            expires_at,
                            network_passphrase: identity_r3::STELLAR_TESTNET_PASSPHRASE,
                        })
                        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
                    let exp_str = format_utc_rfc3339(sep10.expires_at);
                    (
                        sep10.unsigned_xdr_b64,
                        sep10.tx_hash,
                        identity_r3::ChallengePurpose::Login,
                        Some(sep10.server_pubkey),
                        sep10.expires_at,
                        exp_str,
                    )
                }
                ProofKind::Siwe => {
                    let request_id = format!("LINK_ACCOUNT:{}:{}", req.org_id, req.org_id);
                    let siwe_msg =
                        identity_r3::format_siwe_message(&identity_r3::SiweMessageParams {
                            domain: &domain,
                            address: &req.wallet,
                            statement: "Link this Ethereum Sepolia EOA to your Tallyrail treasury.",
                            uri: &state.allowed_origin,
                            chain_id: identity_r3::SEPOLIA_CHAIN_ID,
                            nonce: &nonce,
                            issued_at: now,
                            expires_at,
                            request_id: &request_id,
                        })
                        .map_err(|_| ApiError::invalid_request(trace_id))?;
                    let msg_bytes = siwe_msg.as_bytes();
                    (
                        base64_encode(msg_bytes),
                        identity_r3::eip191_personal_sign_hash(msg_bytes),
                        identity_r3::ChallengePurpose::LinkAccount,
                        None,
                        expires_at,
                        expires_str,
                    )
                }
            }
        } else {
            let (kind_label, purpose) = match req.kind {
                ProofKind::Sep10 => ("SEP10", identity_r3::ChallengePurpose::Login),
                ProofKind::Siwe => ("SIWE", identity_r3::ChallengePurpose::LinkAccount),
            };
            let raw_payload = format!(
                "{{\"domain\":\"{}\",\"orgId\":\"{}\",\"wallet\":\"{}\",\"kind\":\"{}\",\"nonce\":\"{}\",\"issuedAt\":\"{}\",\"expiresAt\":\"{}\"}}",
                state.allowed_origin, req.org_id, req.wallet, kind_label, nonce, issued_str, expires_str
            );
            let b64 = base64_encode(raw_payload.as_bytes());
            let d = sha256(b64.as_bytes());
            (b64, d, purpose, None, expires_at, expires_str)
        };

    store.challenges.insert(
        challenge_id.clone(),
        ChallengeRecord {
            id: challenge_id.clone(),
            org_id: req.org_id,
            wallet: req.wallet,
            kind: req.kind,
            payload_b64: payload_b64.clone(),
            digest,
            expires_at: record_expires_at,
            used: false,
            expected_domain: domain,
            expected_uri: state.allowed_origin.clone(),
            nonce,
            purpose,
            server_pubkey,
            treasury_id: None,
        },
    );

    let mut resp = Json(Challenge {
        id: challenge_id,
        payload: payload_b64,
        expires_at: record_expires_str,
    })
    .into_response();
    apply_private_headers(resp.headers_mut());
    Ok(resp)
}

pub async fn handle_verify(
    state: &AuthState,
    headers: &HeaderMap,
    body_bytes: &[u8],
    trace_id: &str,
) -> Result<Response, ApiError> {
    verify_origin(state, headers, trace_id)?;
    let req: Verify = parse_json_body(headers, body_bytes, trace_id).await?;
    if !is_valid_uuid_v4(&req.challenge_id)
        || req.signature.is_empty()
        || req.signature.len() > 65_536
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    let Some(sig_bytes) = base64_decode(&req.signature) else {
        return Err(ApiError::invalid_proof(trace_id));
    };
    if sig_bytes.is_empty() {
        return Err(ApiError::invalid_proof(trace_id));
    }

    let testnet_server_pubkey = if state.mode == Mode::Testnet {
        let secret = state
            .auth_signing_secret()
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        Some(SigningKey::from_bytes(&secret).verifying_key().to_bytes())
    } else {
        None
    };

    let now = state.now_secs();
    let session_token = base64url_encode(&state.random_32());
    let token_hash = sha256(session_token.as_bytes());
    let csrf_token = hex_prefixed(&state.random_32());
    let session_id = state.new_uuid();

    let mut store = state.store.write().expect("auth store write lock");
    let (org_id, wallet) = {
        let ch = store
            .challenges
            .get(&req.challenge_id)
            .ok_or_else(|| ApiError::session_required(trace_id))?;
        if ch.kind == ProofKind::Siwe {
            return Err(ApiError::forbidden(trace_id));
        }
        if ch.used || now > ch.expires_at {
            return Err(ApiError::session_required(trace_id));
        }
        if state.mode == Mode::Local {
            let expected_sig = sha256(
                format!("ORBITRA-LOCAL-PROOF-V1:{}:{}", ch.wallet, ch.payload_b64).as_bytes(),
            );
            if !ct_eq(&sig_bytes, &expected_sig) {
                return Err(ApiError::invalid_proof(trace_id));
            }
        } else {
            if ch.purpose != identity_r3::ChallengePurpose::Login {
                return Err(ApiError::invalid_proof(trace_id));
            }
            let Some(ref server_pubkey) = ch.server_pubkey else {
                return Err(ApiError::invalid_proof(trace_id));
            };
            let Some(ref active_server_pubkey) = testnet_server_pubkey else {
                return Err(ApiError::dependency_unavailable(trace_id));
            };
            if !ct_eq(server_pubkey, active_server_pubkey) {
                return Err(ApiError::invalid_proof(trace_id));
            }
            let verified = identity_r3::verify_sep10_response(&identity_r3::Sep10VerifyParams {
                signed_xdr_b64: &req.signature,
                expected_challenge_xdr_b64: &ch.payload_b64,
                expected_server_pubkey: server_pubkey,
                expected_client_account: &ch.wallet,
                expected_domain: &ch.expected_domain,
                expected_home_domain: &ch.expected_domain,
                expected_purpose: identity_r3::ChallengePurpose::Login,
                network_passphrase: identity_r3::STELLAR_TESTNET_PASSPHRASE,
                now_secs: now,
            })
            .map_err(|err| match err {
                identity_r3::IdentityError::Expired => ApiError::session_required(trace_id),
                _ => ApiError::invalid_proof(trace_id),
            })?;
            if !ct_eq(&verified.tx_hash, &ch.digest) || verified.client_account != ch.wallet {
                return Err(ApiError::invalid_proof(trace_id));
            }
        }
        (ch.org_id.clone(), ch.wallet.clone())
    };

    let user_id = store
        .users_by_org_wallet
        .get(&(org_id.clone(), wallet))
        .cloned()
        .ok_or_else(|| ApiError::session_required(trace_id))?;
    let user = store
        .users_by_id
        .get(&user_id)
        .cloned()
        .ok_or_else(|| ApiError::session_required(trace_id))?;
    if !user.enabled || user.role == Role::Public {
        return Err(ApiError::forbidden(trace_id));
    }

    // Consume single-use challenge before inserting the new session.
    if let Some(ch) = store.challenges.get_mut(&req.challenge_id) {
        ch.used = true;
    }

    let idle_expires_at = now.saturating_add(SESSION_IDLE_TTL_SECS);
    let abs_expires_at = now.saturating_add(SESSION_ABS_TTL_SECS);
    let expires_at = idle_expires_at.min(abs_expires_at);
    store.sessions_by_hash.insert(
        token_hash,
        SessionRecord {
            id: session_id,
            org_id,
            user_id,
            csrf_token: csrf_token.clone(),
            created_at: now,
            last_seen_at: now,
            idle_expires_at,
            abs_expires_at,
            revoked: false,
        },
    );

    let mut resp = Json(Identity {
        user,
        expires_at: format_utc_rfc3339(expires_at),
    })
    .into_response();
    let headers = resp.headers_mut();
    apply_private_headers(headers);
    let cookie = format!(
        "{SESSION_COOKIE_NAME}={session_token}; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_IDLE_TTL_SECS}"
    );
    if let Ok(cookie_val) = HeaderValue::from_str(&cookie) {
        headers.append(header::SET_COOKIE, cookie_val);
    }
    if let Ok(csrf_val) = HeaderValue::from_str(&csrf_token) {
        headers.insert(CSRF_HEADER, csrf_val);
    }
    Ok(resp)
}

pub fn handle_logout(
    state: &AuthState,
    headers: &HeaderMap,
    body_bytes: &[u8],
    trace_id: &str,
) -> Result<Response, ApiError> {
    verify_origin(state, headers, trace_id)?;
    let session = verify_session(state, headers, trace_id)?;
    verify_csrf(&session, headers, trace_id)?;
    let idem_key = extract_idempotency_key(headers, trace_id)?;
    if !is_empty_or_empty_json_object(headers, body_bytes) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let fp = request_fingerprint(&Method::POST, "/api/v1/auth/logout", body_bytes);
    if let Some((status, json)) = state.lookup_idempotency(
        &session.user.org_id,
        &session.user.id,
        "logout",
        &idem_key,
        fp,
        trace_id,
    )? {
        return Ok(json_cached_response(status, json));
    }

    let token = extract_session_token(headers)
        .ok()
        .flatten()
        .ok_or_else(|| ApiError::session_required(trace_id))?;
    let token_hash = sha256(token.as_bytes());
    let now = state.now_secs();
    {
        let mut store = state.store.write().expect("auth store write lock");
        if let Some(rec) = store.sessions_by_hash.get_mut(&token_hash) {
            rec.revoked = true;
        }
        let ack_json = format!(r#"{{"id":"{}","accepted":true}}"#, session.session_id);
        store.idempotency.insert(
            (
                session.user.org_id.clone(),
                session.user.id.clone(),
                "logout".to_owned(),
                idem_key,
            ),
            IdempotencyRecord {
                body_hash: fp,
                status: StatusCode::OK,
                response_json: ack_json,
                expires_at: now.saturating_add(IDEMPOTENCY_TTL_SECS),
            },
        );
    }

    let mut resp = Json(Ack {
        id: session.session_id,
        accepted: true,
    })
    .into_response();
    let resp_headers = resp.headers_mut();
    apply_private_headers(resp_headers);
    let clear_cookie =
        format!("{SESSION_COOKIE_NAME}=; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=0");
    if let Ok(cookie_val) = HeaderValue::from_str(&clear_cookie) {
        resp_headers.append(header::SET_COOKIE, cookie_val);
    }
    Ok(resp)
}

pub fn handle_me(
    state: &AuthState,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session = verify_session(state, headers, trace_id)?;
    let mut resp = Json(Identity {
        user: session.user,
        expires_at: format_utc_rfc3339(session.expires_at),
    })
    .into_response();
    apply_private_headers(resp.headers_mut());
    Ok(resp)
}

pub fn apply_private_headers(headers: &mut HeaderMap) {
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
}

pub fn json_cached_response(status: StatusCode, body_json: String) -> Response {
    let mut resp = (
        status,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        body_json,
    )
        .into_response();
    apply_private_headers(resp.headers_mut());
    resp
}

fn is_empty_or_empty_json_object(headers: &HeaderMap, body: &[u8]) -> bool {
    let trimmed = trim_ascii_bytes(body);
    if trimmed.is_empty() {
        return true;
    }
    if require_json_content_type(headers, "check").is_err() {
        return false;
    }
    let no_ws: Vec<u8> = trimmed
        .iter()
        .copied()
        .filter(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .collect();
    no_ws == b"{}"
}

fn trim_ascii_bytes(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .map_or(start, |idx| idx + 1);
    &bytes[start..end]
}

pub fn is_valid_uuid_v4(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, &c) in b.iter().enumerate() {
        match i {
            8 | 13 | 18 | 23 => {
                if c != b'-' {
                    return false;
                }
            }
            14 => {
                if c != b'4' {
                    return false;
                }
            }
            19 => {
                if !matches!(c, b'8' | b'9' | b'a' | b'b') {
                    return false;
                }
            }
            _ => {
                if !matches!(c, b'0'..=b'9' | b'a'..=b'f') {
                    return false;
                }
            }
        }
    }
    true
}

pub fn is_valid_hash(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("0x") else {
        return false;
    };
    rest.len() == 64 && rest.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_valid_evm_address(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("0x") else {
        return false;
    };
    rest.len() == 40 && rest.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_valid_stellar_strkey(s: &str, expected_prefix: char) -> bool {
    if s.len() != 56 || !s.starts_with(expected_prefix) {
        return false;
    }
    let expected_version = match expected_prefix {
        'G' => 48u8,
        'C' => 16u8,
        _ => return false,
    };
    let Some(raw) = base32_decode_strkey(s) else {
        return false;
    };
    if raw.len() != 35 || raw[0] != expected_version {
        return false;
    }
    let expected_crc = crc16_xmodem(&raw[..33]);
    let actual_crc = u16::from_le_bytes([raw[33], raw[34]]);
    expected_crc == actual_crc
}

pub fn is_valid_address(s: &str) -> bool {
    is_valid_stellar_strkey(s, 'G') || is_valid_stellar_strkey(s, 'C') || is_valid_evm_address(s)
}

pub fn is_valid_network_address(network: &NetworkId, s: &str) -> bool {
    match network {
        NetworkId::StellarTestnet => {
            is_valid_stellar_strkey(s, 'G') || is_valid_stellar_strkey(s, 'C')
        }
        NetworkId::Eip15511155111 => is_valid_evm_address(s),
    }
}

pub fn is_valid_amount(s: &str, strictly_positive: bool) -> bool {
    if s.is_empty() || s.len() > 38 {
        return false;
    }
    if s == "0" {
        return !strictly_positive;
    }
    let bytes = s.as_bytes();
    matches!(bytes[0], b'1'..=b'9') && bytes[1..].iter().all(|c| c.is_ascii_digit())
}

pub fn is_valid_asset_id(s: &AssetId) -> bool {
    !s.is_empty() && s.len() <= 150
}

pub fn is_valid_utc_rfc3339(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 20 {
        return false;
    }
    if b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return false;
    }
    let Ok(year) = s[0..4].parse::<u32>() else {
        return false;
    };
    let Ok(month) = s[5..7].parse::<u32>() else {
        return false;
    };
    let Ok(day) = s[8..10].parse::<u32>() else {
        return false;
    };
    let Ok(hour) = s[11..13].parse::<u32>() else {
        return false;
    };
    let Ok(minute) = s[14..16].parse::<u32>() else {
        return false;
    };
    let Ok(second) = s[17..19].parse::<u32>() else {
        return false;
    };
    year >= 1970
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour <= 23
        && minute <= 59
        && second <= 59
}

pub fn parse_status_str(s: &str) -> Option<Status> {
    match s {
        "DRAFT" => Some(Status::Draft),
        "DENIED" => Some(Status::Denied),
        "AWAITING_APPROVAL" => Some(Status::AwaitingApproval),
        "AUTHORIZED" => Some(Status::Authorized),
        "RESERVED" => Some(Status::Reserved),
        "PREPARED" => Some(Status::Prepared),
        "SUBMISSION_UNKNOWN" => Some(Status::SubmissionUnknown),
        "SUBMITTED" => Some(Status::Submitted),
        "FAILED_SOURCE" => Some(Status::FailedSource),
        "FINALIZED" => Some(Status::Finalized),
        "PENDING" => Some(Status::Pending),
        "DELAYED" => Some(Status::Delayed),
        "DELIVERED" => Some(Status::Delivered),
        "RECEIVED" => Some(Status::Received),
        "ACTION_PENDING" => Some(Status::ActionPending),
        "ACTION_FAILED" => Some(Status::ActionFailed),
        "RECOVERABLE" => Some(Status::Recoverable),
        "RETRY_PENDING" => Some(Status::RetryPending),
        "COMPLETED" => Some(Status::Completed),
        "RECLAIMED" => Some(Status::Reclaimed),
        "RECONCILIATION_REQUIRED" => Some(Status::ReconciliationRequired),
        "CANCELLED" => Some(Status::Cancelled),
        "EXPIRED" => Some(Status::Expired),
        _ => None,
    }
}

fn system_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn format_utc_rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn civil_from_days(days_since_unix_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_unix_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

pub(crate) fn format_uuid_v4(raw16: &[u8]) -> String {
    let mut b = [0u8; 16];
    b.copy_from_slice(&raw16[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let kh = sha256(key);
        k[..32].copy_from_slice(&kh);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);

    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn hex_prefixed(bytes: &[u8; 32]) -> String {
    format!("0x{}", hex_lower(bytes))
}

pub fn base64_encode(input: &[u8]) -> String {
    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
        out.push(B64[(b0 >> 2) as usize] as char);
        out.push(B64[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for (idx, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let is_last = (idx + 1) * 4 == bytes.len();
        let v0 = b64_val(chunk[0])?;
        let v1 = b64_val(chunk[1])?;
        let p2 = chunk[2] == b'=';
        let p3 = chunk[3] == b'=';
        if !is_last && (p2 || p3) {
            return None;
        }
        if p2 && !p3 {
            return None;
        }
        let v2 = if p2 { 0 } else { b64_val(chunk[2])? };
        let v3 = if p3 { 0 } else { b64_val(chunk[3])? };
        out.push((v0 << 2) | (v1 >> 4));
        if !p2 {
            out.push((v1 << 4) | (v2 >> 2));
        }
        if !p3 {
            out.push((v2 << 6) | v3);
        }
    }
    Some(out)
}

fn b64_val(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub fn base64url_encode(input: &[u8]) -> String {
    base64_encode(input)
        .replace('+', "-")
        .replace('/', "_")
        .trim_end_matches('=')
        .to_owned()
}

pub fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    if input.is_empty() || input.contains('+') || input.contains('/') || input.contains('=') {
        return None;
    }
    let mut standard = input.replace('-', "+").replace('_', "/");
    match standard.len() % 4 {
        0 => {}
        2 => standard.push_str("=="),
        3 => standard.push('='),
        _ => return None,
    }
    base64_decode(&standard)
}

fn base32_decode_strkey(input: &str) -> Option<Vec<u8>> {
    if input.len() != 56 {
        return None;
    }
    let mut out = Vec::with_capacity(35);
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    for ch in input.bytes() {
        let val = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'2'..=b'7' => ch - b'2' + 26,
            _ => return None,
        };
        buffer = (buffer << 5) | u32::from(val);
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xff) as u8);
        }
    }
    if bits_left != 0 {
        return None;
    }
    Some(out)
}

pub fn origin_domain(origin: &str) -> &str {
    let trimmed = origin.trim().trim_end_matches('/');
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    without_scheme.split('/').next().unwrap_or(without_scheme)
}

fn decode_hex_bytes(hex_str: &str) -> Option<Vec<u8>> {
    if hex_str.is_empty()
        || !hex_str.len().is_multiple_of(2)
        || !hex_str.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let mut out = Vec::with_capacity(hex_str.len() / 2);
    for i in (0..hex_str.len()).step_by(2) {
        out.push(u8::from_str_radix(&hex_str[i..i + 2], 16).ok()?);
    }
    Some(out)
}

fn decode_link_signature(kind: &ProofKind, raw: &str) -> Option<Vec<u8>> {
    let trimmed = raw.trim();
    if *kind == ProofKind::Siwe {
        if let Some(hex_str) = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
        {
            return decode_hex_bytes(hex_str);
        }
    }
    base64_decode(trimmed)
}

fn parse_auth_signing_key(raw: &str) -> Result<[u8; 32], &'static str> {
    let trimmed = raw.trim();
    let hex_str = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex_str.len() == 64 {
        if let Some(decoded) = decode_hex_bytes(hex_str) {
            return decoded.try_into().map_err(|_| AUTH_SIGNING_KEY_ERR);
        }
    }
    if let Some(decoded) = base64_decode(trimmed) {
        if decoded.len() == 32 {
            return decoded.try_into().map_err(|_| AUTH_SIGNING_KEY_ERR);
        }
    }
    Err(AUTH_SIGNING_KEY_ERR)
}

fn validate_testnet_origin(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err("ORBITRA_ORIGIN must be a valid https:// origin in TESTNET mode");
    }
    let rest = trimmed
        .strip_prefix("https://")
        .ok_or("ORBITRA_ORIGIN must use https:// in TESTNET mode")?;
    let host = rest.split('/').next().unwrap_or("");
    let host_no_port = host.split(':').next().unwrap_or("");
    if host_no_port.is_empty()
        || rest.contains('/')
        || host_no_port.eq_ignore_ascii_case("localhost")
        || host_no_port == "127.0.0.1"
        || host_no_port == "0.0.0.0"
        || host_no_port.starts_with('[')
    {
        return Err("ORBITRA_ORIGIN must be a public https:// origin without path in TESTNET mode");
    }
    Ok(trimmed.to_owned())
}

fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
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

#[cfg(test)]
mod r3_auth_tests {
    #[test]
    fn agent_role_may_propose_and_plan_but_never_sign_approve_or_grant() {
        use super::{role_permits, Permission, Role};
        for p in [Permission::Proposer, Permission::Planner] {
            assert!(role_permits(&Role::Agent, p));
        }
        for p in [
            Permission::HumanRead,
            Permission::HumanAuditExport,
            Permission::HumanWrite,
            Permission::Signer,
            Permission::Beneficiary,
            Permission::Admin,
            Permission::Reviewer,
        ] {
            assert!(!role_permits(&Role::Agent, p));
        }
    }

    use super::*;
    use ed25519_dalek::Signer;
    use stellar_strkey::ed25519::PublicKey as StrkeyPublicKey;
    use stellar_xdr::curr::{
        DecoratedSignature, Hash, Limits, ReadXdr, SequenceNumber, Signature, SignatureHint,
        TransactionEnvelope, TransactionSignaturePayload,
        TransactionSignaturePayloadTaggedTransaction, WriteXdr,
    };

    const TEST_ORIGIN: &str = "https://orbitra.79-137-204-191.nip.io";
    const TEST_DOMAIN: &str = "orbitra.79-137-204-191.nip.io";
    const TEST_ORG_ID: &str = "11111111-1111-4111-8111-111111111111";
    const TEST_OTHER_ORG_ID: &str = "22222222-2222-4222-8222-222222222222";
    const TEST_USER_ID: &str = "33333333-3333-4333-8333-333333333333";
    const TEST_NOW: u64 = 1_797_600_000;

    fn test_g_address(secret: &[u8; 32]) -> String {
        let sk = SigningKey::from_bytes(secret);
        StrkeyPublicKey(sk.verifying_key().to_bytes()).to_string()
    }

    fn testnet_state(server_secret: Option<[u8; 32]>, client_g: &str) -> AuthState {
        let mut auth = AuthState::empty(TEST_ORIGIN);
        auth.mode = Mode::Testnet;
        auth.set_fixed_now_secs(TEST_NOW);
        if let Some(secret) = server_secret {
            auth.set_auth_signing_secret_for_test(secret);
        }
        auth.seed_org(TEST_ORG_ID, "Tallyrail Test Org");
        auth.seed_org(TEST_OTHER_ORG_ID, "Tallyrail Other Org");
        auth.seed_user(User {
            id: TEST_USER_ID.to_owned(),
            org_id: TEST_ORG_ID.to_owned(),
            wallet: client_g.to_owned(),
            role: Role::Admin,
            enabled: true,
        });
        auth
    }

    fn json_headers(cookie: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::ORIGIN, HeaderValue::from_static(TEST_ORIGIN));
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        if let Some(c) = cookie {
            headers.insert(header::COOKIE, HeaderValue::from_str(c).expect("cookie"));
        }
        headers
    }

    fn sign_sep10_as_client(
        unsigned_xdr: &str,
        client_secret: &[u8; 32],
        passphrase: &str,
    ) -> String {
        let limits = Limits::len(16_384);
        let mut env =
            TransactionEnvelope::from_xdr_base64(unsigned_xdr, limits.clone()).expect("decode xdr");
        if let TransactionEnvelope::Tx(ref mut v1) = env {
            let network_id = Hash(sha256(passphrase.as_bytes()));
            let payload = TransactionSignaturePayload {
                network_id,
                tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(v1.tx.clone()),
            };
            let payload_bytes = payload.to_xdr(limits.clone()).expect("payload xdr");
            let tx_hash = sha256(&payload_bytes);
            let client_sk = SigningKey::from_bytes(client_secret);
            let sig = client_sk.sign(&tx_hash);
            let pubkey = client_sk.verifying_key().to_bytes();
            let mut hint = [0u8; 4];
            hint.copy_from_slice(&pubkey[28..32]);
            let decorated = DecoratedSignature {
                hint: SignatureHint(hint),
                signature: Signature(sig.to_bytes().to_vec().try_into().expect("sig bytes")),
            };
            let mut sigs = v1.signatures.to_vec();
            sigs.push(decorated);
            v1.signatures = sigs.try_into().expect("sigs");
        }
        env.to_xdr_base64(limits).expect("encode xdr")
    }

    fn evm_addr_from_secret(secret: &[u8; 32]) -> String {
        let sk = k256::ecdsa::SigningKey::from_bytes(secret.into()).expect("k256 key");
        let encoded = sk.verifying_key().to_encoded_point(false);
        let hash = identity_r3::keccak256(&encoded.as_bytes()[1..65]);
        format!("0x{}", hex_lower(&hash[12..32]))
    }

    fn sign_siwe_bytes(msg: &str, secret: &[u8; 32]) -> [u8; 65] {
        let sk = k256::ecdsa::SigningKey::from_bytes(secret.into()).expect("k256 key");
        let digest = identity_r3::eip191_personal_sign_hash(msg.as_bytes());
        let (sig, rec_id) = sk
            .sign_prehash_recoverable(&digest)
            .expect("sign recoverable");
        let mut sig65 = [0u8; 65];
        sig65[..64].copy_from_slice(&sig.to_bytes());
        sig65[64] = rec_id.to_byte() + 27;
        sig65
    }

    fn sign_siwe_b64(msg: &str, secret: &[u8; 32]) -> String {
        base64_encode(&sign_siwe_bytes(msg, secret))
    }

    fn sign_siwe_hex(msg: &str, secret: &[u8; 32]) -> String {
        format!("0x{}", hex_lower(&sign_siwe_bytes(msg, secret)))
    }

    async fn read_challenge(resp: Response) -> Challenge {
        assert_eq!(resp.status(), StatusCode::OK);
        let body = to_bytes(resp.into_body(), MAX_BODY_BYTES)
            .await
            .expect("read body");
        serde_json::from_slice(&body).expect("parse challenge")
    }

    async fn issue_sep10_challenge(auth: &AuthState, client_g: &str) -> Challenge {
        let req_bytes = serde_json::to_vec(&ChallengeRequest {
            org_id: TEST_ORG_ID.to_owned(),
            wallet: client_g.to_owned(),
            kind: ProofKind::Sep10,
        })
        .expect("serialize");
        let resp = handle_challenge(auth, &json_headers(None), &req_bytes, "trace-ch")
            .await
            .expect("challenge ok");
        read_challenge(resp).await
    }

    async fn submit_verify(
        auth: &AuthState,
        challenge_id: &str,
        signature: &str,
    ) -> Result<Response, ApiError> {
        let req_bytes = serde_json::to_vec(&Verify {
            challenge_id: challenge_id.to_owned(),
            signature: signature.to_owned(),
        })
        .expect("serialize");
        handle_verify(auth, &json_headers(None), &req_bytes, "trace-v").await
    }

    #[test]
    fn testnet_origin_rejects_localhost_http_and_paths() {
        assert!(validate_testnet_origin("").is_err());
        assert!(validate_testnet_origin("http://orbitra.example.com").is_err());
        assert!(validate_testnet_origin("https://localhost:3000").is_err());
        assert!(validate_testnet_origin("https://127.0.0.1:8080").is_err());
        assert!(validate_testnet_origin("https://orbitra.example.com/app").is_err());
        assert_eq!(
            validate_testnet_origin("https://orbitra.79-137-204-191.nip.io/").unwrap(),
            "https://orbitra.79-137-204-191.nip.io"
        );
    }

    #[test]
    fn random_32_uses_os_csprng_and_produces_distinct_values() {
        let auth = AuthState::empty(TEST_ORIGIN);
        let a = auth.random_32();
        let b = auth.random_32();
        assert_ne!(a, [0u8; 32]);
        assert_ne!(a, b);
    }

    #[test]
    fn parse_auth_signing_key_accepts_hex_and_base64_and_rejects_malformed() {
        let expected = [0xabu8; 32];
        let lower_hex = hex_lower(&expected);
        let upper_hex = lower_hex.to_ascii_uppercase();
        let prefixed = format!("0x{lower_hex}");
        let prefixed_upper = format!("0X{upper_hex}");
        let b64 = base64_encode(&expected);

        assert_eq!(parse_auth_signing_key(&lower_hex).unwrap(), expected);
        assert_eq!(parse_auth_signing_key(&upper_hex).unwrap(), expected);
        assert_eq!(parse_auth_signing_key(&prefixed).unwrap(), expected);
        assert_eq!(parse_auth_signing_key(&prefixed_upper).unwrap(), expected);
        assert_eq!(parse_auth_signing_key(&b64).unwrap(), expected);
        assert_eq!(
            parse_auth_signing_key(&format!("  {prefixed}\n")).unwrap(),
            expected
        );

        assert_eq!(
            parse_auth_signing_key("bad").unwrap_err(),
            AUTH_SIGNING_KEY_ERR
        );
        assert_eq!(
            parse_auth_signing_key("0x1234").unwrap_err(),
            AUTH_SIGNING_KEY_ERR
        );
        assert_eq!(
            parse_auth_signing_key(&lower_hex[..63]).unwrap_err(),
            AUTH_SIGNING_KEY_ERR
        );
        assert_eq!(
            parse_auth_signing_key(&format!("{lower_hex}aa")).unwrap_err(),
            AUTH_SIGNING_KEY_ERR
        );
        assert_eq!(
            parse_auth_signing_key(&base64_encode(&[0xabu8; 31])).unwrap_err(),
            AUTH_SIGNING_KEY_ERR
        );
        assert_eq!(
            parse_auth_signing_key(&base64_encode(&[0xabu8; 33])).unwrap_err(),
            AUTH_SIGNING_KEY_ERR
        );
    }

    #[test]
    fn auth_state_debug_redacts_signing_secret() {
        let auth = AuthState::empty(TEST_ORIGIN);
        assert!(!auth.has_auth_signing_secret());
        let dbg_unset = format!("{auth:?}");
        assert!(dbg_unset.contains("has_auth_signing_secret: false"));

        let secret = [0xa5u8; 32];
        auth.set_auth_signing_secret_for_test(secret);
        assert!(auth.has_auth_signing_secret());
        let dbg_set = format!("{auth:?}");
        assert!(dbg_set.contains("has_auth_signing_secret: true"));
        assert!(!dbg_set.contains("a5a5a5a5"));
        assert!(!dbg_set.contains("165, 165"));
    }

    #[tokio::test]
    async fn testnet_challenge_and_verify_fail_closed_when_signing_key_unset() {
        let client_g = test_g_address(&[0x22u8; 32]);
        let auth = testnet_state(None, &client_g);
        let req_bytes = serde_json::to_vec(&ChallengeRequest {
            org_id: TEST_ORG_ID.to_owned(),
            wallet: client_g,
            kind: ProofKind::Sep10,
        })
        .expect("serialize");
        let err = handle_challenge(&auth, &json_headers(None), &req_bytes, "trace-503")
            .await
            .unwrap_err();
        assert_eq!(err.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(err.body.code, ErrorCode::DependencyUnavailable);
        assert_eq!(auth.challenge_count(), 0);

        let verify_err = submit_verify(
            &auth,
            "44444444-4444-4444-8444-444444444444",
            &base64_encode(&[1u8; 8]),
        )
        .await
        .unwrap_err();
        assert_eq!(verify_err.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(verify_err.body.code, ErrorCode::DependencyUnavailable);
    }

    #[tokio::test]
    async fn testnet_sep10_challenge_verify_roundtrip_sets_cookie_and_csrf() {
        let server_secret = [0x11u8; 32];
        let client_secret = [0x22u8; 32];
        let client_g = test_g_address(&client_secret);
        let auth = testnet_state(Some(server_secret), &client_g);

        let ch = issue_sep10_challenge(&auth, &client_g).await;
        let env = TransactionEnvelope::from_xdr_base64(&ch.payload, Limits::len(16_384))
            .expect("valid sep10 xdr");
        match env {
            TransactionEnvelope::Tx(v1) => {
                assert_eq!(v1.tx.seq_num, SequenceNumber(0));
                assert_eq!(v1.tx.operations.len(), 3);
                assert_eq!(v1.signatures.len(), 1);
            }
            _ => panic!("expected TransactionEnvelope::Tx"),
        }

        let signed = sign_sep10_as_client(
            &ch.payload,
            &client_secret,
            identity_r3::STELLAR_TESTNET_PASSPHRASE,
        );
        let resp = submit_verify(&auth, &ch.id, &signed)
            .await
            .expect("verify ok");
        assert_eq!(resp.status(), StatusCode::OK);

        let cookie_hdr = resp
            .headers()
            .get(header::SET_COOKIE)
            .expect("set-cookie")
            .to_str()
            .expect("cookie str");
        assert!(cookie_hdr.starts_with("__Host-orbitra="));
        assert!(cookie_hdr.contains("Secure; HttpOnly; SameSite=Strict; Path=/"));

        let csrf = resp
            .headers()
            .get(CSRF_HEADER)
            .expect("csrf header")
            .to_str()
            .expect("csrf str");
        assert!(is_valid_hash(csrf));

        let cookie_pair = cookie_hdr.split(';').next().expect("cookie pair");
        let me_resp =
            handle_me(&auth, &json_headers(Some(cookie_pair)), "trace-me").expect("me ok");
        assert_eq!(me_resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn testnet_verify_rejects_local_proof_wrong_signer_expired_and_replay() {
        let server_secret = [0x11u8; 32];
        let client_secret = [0x22u8; 32];
        let other_secret = [0x33u8; 32];
        let client_g = test_g_address(&client_secret);
        let auth = testnet_state(Some(server_secret), &client_g);

        let ch = issue_sep10_challenge(&auth, &client_g).await;

        let err_literal = submit_verify(&auth, &ch.id, "ORBITRA-LOCAL-PROOF-V1")
            .await
            .unwrap_err();
        assert_eq!(err_literal.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(err_literal.body.code, ErrorCode::InvalidProof);

        let legacy_sig = sign_local_challenge(&client_g, &ch.payload);
        let err_legacy = submit_verify(&auth, &ch.id, &legacy_sig).await.unwrap_err();
        assert_eq!(err_legacy.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(err_legacy.body.code, ErrorCode::InvalidProof);

        let wrong_signer = sign_sep10_as_client(
            &ch.payload,
            &other_secret,
            identity_r3::STELLAR_TESTNET_PASSPHRASE,
        );
        let err_wrong = submit_verify(&auth, &ch.id, &wrong_signer)
            .await
            .unwrap_err();
        assert_eq!(err_wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(err_wrong.body.code, ErrorCode::InvalidProof);

        // Failed attempts must not consume the challenge.
        let valid_sig = sign_sep10_as_client(
            &ch.payload,
            &client_secret,
            identity_r3::STELLAR_TESTNET_PASSPHRASE,
        );
        let ok = submit_verify(&auth, &ch.id, &valid_sig)
            .await
            .expect("valid sig succeeds after rejected attempts");
        assert_eq!(ok.status(), StatusCode::OK);

        // Replaying the consumed challenge must fail.
        let err_replay = submit_verify(&auth, &ch.id, &valid_sig).await.unwrap_err();
        assert_eq!(err_replay.status, StatusCode::UNAUTHORIZED);
        assert_eq!(err_replay.body.code, ErrorCode::SessionRequired);

        // Expired challenge must fail.
        let ch2 = issue_sep10_challenge(&auth, &client_g).await;
        let valid_sig2 = sign_sep10_as_client(
            &ch2.payload,
            &client_secret,
            identity_r3::STELLAR_TESTNET_PASSPHRASE,
        );
        auth.advance_time_secs(CHALLENGE_TTL_SECS as i64 + 1);
        let err_expired = submit_verify(&auth, &ch2.id, &valid_sig2)
            .await
            .unwrap_err();
        assert_eq!(err_expired.status, StatusCode::UNAUTHORIZED);
        assert_eq!(err_expired.body.code, ErrorCode::SessionRequired);
    }

    #[tokio::test]
    async fn testnet_siwe_challenge_returns_eip4361_and_login_verify_is_forbidden() {
        let server_secret = [0x11u8; 32];
        let client_secret = [0x22u8; 32];
        let evm_secret = [0x55u8; 32];
        let client_g = test_g_address(&client_secret);
        let evm_addr = evm_addr_from_secret(&evm_secret);
        let auth = testnet_state(Some(server_secret), &client_g);

        let login_ch = issue_sep10_challenge(&auth, &client_g).await;
        let login_sig = sign_sep10_as_client(
            &login_ch.payload,
            &client_secret,
            identity_r3::STELLAR_TESTNET_PASSPHRASE,
        );
        let login_resp = submit_verify(&auth, &login_ch.id, &login_sig)
            .await
            .expect("login ok");
        let cookie_pair = login_resp
            .headers()
            .get(header::SET_COOKIE)
            .expect("cookie")
            .to_str()
            .expect("cookie str")
            .split(';')
            .next()
            .expect("pair")
            .to_owned();

        // Cross-org SIWE challenge must be forbidden.
        let cross_req = serde_json::to_vec(&ChallengeRequest {
            org_id: TEST_OTHER_ORG_ID.to_owned(),
            wallet: evm_addr.clone(),
            kind: ProofKind::Siwe,
        })
        .expect("serialize");
        let cross_err = handle_challenge(
            &auth,
            &json_headers(Some(&cookie_pair)),
            &cross_req,
            "trace-cross",
        )
        .await
        .unwrap_err();
        assert_eq!(cross_err.status, StatusCode::FORBIDDEN);

        let siwe_req = serde_json::to_vec(&ChallengeRequest {
            org_id: TEST_ORG_ID.to_owned(),
            wallet: evm_addr.clone(),
            kind: ProofKind::Siwe,
        })
        .expect("serialize");
        let siwe_resp = handle_challenge(
            &auth,
            &json_headers(Some(&cookie_pair)),
            &siwe_req,
            "trace-siwe",
        )
        .await
        .expect("siwe challenge ok");
        let siwe_ch = read_challenge(siwe_resp).await;
        let msg_bytes = base64_decode(&siwe_ch.payload).expect("base64 payload");
        let msg = std::str::from_utf8(&msg_bytes).expect("utf8 siwe");
        assert!(msg.starts_with(&format!(
            "{TEST_DOMAIN} wants you to sign in with your Ethereum account:\n{evm_addr}"
        )));
        assert!(msg.contains("Chain ID: 11155111"));
        assert!(msg.contains(&format!(
            "Request ID: LINK_ACCOUNT:{TEST_ORG_ID}:{TEST_ORG_ID}"
        )));

        let siwe_sig = sign_siwe_b64(msg, &evm_secret);
        let err_login = submit_verify(&auth, &siwe_ch.id, &siwe_sig)
            .await
            .unwrap_err();
        assert_eq!(err_login.status, StatusCode::FORBIDDEN);
        assert_eq!(err_login.body.code, ErrorCode::Forbidden);
    }

    #[test]
    fn verify_link_proof_siwe_and_sep10_testnet_roundtrip_and_negatives() {
        let server_secret = [0x11u8; 32];
        let client_secret = [0x22u8; 32];
        let evm_secret = [0x55u8; 32];
        let client_g = test_g_address(&client_secret);
        let server_pub = SigningKey::from_bytes(&server_secret)
            .verifying_key()
            .to_bytes();
        let evm_addr = evm_addr_from_secret(&evm_secret);
        let other_addr = evm_addr_from_secret(&[0x66u8; 32]);
        let auth = testnet_state(Some(server_secret), &client_g);

        let nonce = "abcdef0123456789";
        let request_id = "LINK_ACCOUNT:org-1:tr-1";
        let siwe_msg = identity_r3::format_siwe_message(&identity_r3::SiweMessageParams {
            domain: TEST_DOMAIN,
            address: &evm_addr,
            statement: "Link this Ethereum Sepolia EOA to your Tallyrail treasury.",
            uri: TEST_ORIGIN,
            chain_id: identity_r3::SEPOLIA_CHAIN_ID,
            nonce,
            issued_at: TEST_NOW,
            expires_at: TEST_NOW + CHALLENGE_TTL_SECS,
            request_id,
        })
        .expect("format siwe");
        let siwe_payload_b64 = base64_encode(siwe_msg.as_bytes());
        let siwe_sig_b64 = sign_siwe_b64(&siwe_msg, &evm_secret);
        let siwe_sig_hex = sign_siwe_hex(&siwe_msg, &evm_secret);
        let expected_digest = identity_r3::eip191_personal_sign_hash(siwe_msg.as_bytes());

        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Siwe,
                &siwe_payload_b64,
                &evm_addr,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                None,
                &siwe_sig_b64,
                TEST_NOW + 10,
            )
            .unwrap(),
            expected_digest
        );
        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Siwe,
                &siwe_payload_b64,
                &evm_addr,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                None,
                &siwe_sig_hex,
                TEST_NOW + 10,
            )
            .unwrap(),
            expected_digest
        );
        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Siwe,
                &siwe_payload_b64,
                &evm_addr,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                None,
                &siwe_sig_hex[..130],
                TEST_NOW + 10,
            )
            .unwrap_err(),
            identity_r3::IdentityError::InvalidSignature
        );
        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Siwe,
                &siwe_payload_b64,
                &other_addr,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                None,
                &siwe_sig_b64,
                TEST_NOW + 10,
            )
            .unwrap_err(),
            identity_r3::IdentityError::AddressMismatch
        );
        let legacy_siwe = sign_local_challenge(&evm_addr, &siwe_payload_b64);
        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Siwe,
                &siwe_payload_b64,
                &evm_addr,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                None,
                &legacy_siwe,
                TEST_NOW + 10,
            )
            .unwrap_err(),
            identity_r3::IdentityError::InvalidSignature
        );
        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Siwe,
                &siwe_payload_b64,
                &evm_addr,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                None,
                "ORBITRA-LOCAL-PROOF-V1",
                TEST_NOW + 10,
            )
            .unwrap_err(),
            identity_r3::IdentityError::InvalidSignature
        );

        let link_ch = identity_r3::build_sep10_challenge(&identity_r3::Sep10ChallengeParams {
            server_secret: &server_secret,
            client_account: &client_g,
            domain: TEST_DOMAIN,
            home_domain: TEST_DOMAIN,
            purpose: identity_r3::ChallengePurpose::LinkAccount,
            nonce: &[0x77u8; 32],
            issued_at: TEST_NOW,
            expires_at: TEST_NOW + CHALLENGE_TTL_SECS,
            network_passphrase: identity_r3::STELLAR_TESTNET_PASSPHRASE,
        })
        .expect("build sep10 link challenge");
        let link_sig = sign_sep10_as_client(
            &link_ch.unsigned_xdr_b64,
            &client_secret,
            identity_r3::STELLAR_TESTNET_PASSPHRASE,
        );
        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Sep10,
                &link_ch.unsigned_xdr_b64,
                &client_g,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                Some(&server_pub),
                &link_sig,
                TEST_NOW + 10,
            )
            .unwrap(),
            link_ch.tx_hash
        );
        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Sep10,
                &link_ch.unsigned_xdr_b64,
                &client_g,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                None,
                &link_sig,
                TEST_NOW + 10,
            )
            .unwrap_err(),
            identity_r3::IdentityError::MissingSignature
        );
        let legacy_sep10 = sign_local_challenge(&client_g, &link_ch.unsigned_xdr_b64);
        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Sep10,
                &link_ch.unsigned_xdr_b64,
                &client_g,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                Some(&server_pub),
                &legacy_sep10,
                TEST_NOW + 10,
            )
            .unwrap_err(),
            identity_r3::IdentityError::InvalidXdr
        );

        let login_ch = identity_r3::build_sep10_challenge(&identity_r3::Sep10ChallengeParams {
            server_secret: &server_secret,
            client_account: &client_g,
            domain: TEST_DOMAIN,
            home_domain: TEST_DOMAIN,
            purpose: identity_r3::ChallengePurpose::Login,
            nonce: &[0x88u8; 32],
            issued_at: TEST_NOW,
            expires_at: TEST_NOW + CHALLENGE_TTL_SECS,
            network_passphrase: identity_r3::STELLAR_TESTNET_PASSPHRASE,
        })
        .expect("build sep10 login challenge");
        let login_sig = sign_sep10_as_client(
            &login_ch.unsigned_xdr_b64,
            &client_secret,
            identity_r3::STELLAR_TESTNET_PASSPHRASE,
        );
        assert_eq!(
            auth.verify_link_proof(
                ProofKind::Sep10,
                &login_ch.unsigned_xdr_b64,
                &client_g,
                TEST_DOMAIN,
                TEST_ORIGIN,
                nonce,
                request_id,
                Some(&server_pub),
                &login_sig,
                TEST_NOW + 10,
            )
            .unwrap_err(),
            identity_r3::IdentityError::InvalidOperations
        );

        // Local mode remains backward compatible with ORBITRA-LOCAL-PROOF-V1.
        let local = AuthState::local_default();
        let local_payload = base64_encode(b"{\"local\":true}");
        let local_sig = sign_local_challenge(&evm_addr, &local_payload);
        assert!(local
            .verify_link_proof(
                ProofKind::Siwe,
                &local_payload,
                &evm_addr,
                "localhost:3000",
                "http://localhost:3000",
                nonce,
                request_id,
                None,
                &local_sig,
                TEST_NOW,
            )
            .is_ok());
    }
}

tokio::task_local! {
    /// Contract error code of the last failed simulation in this request.
    static CONTRACT_ERROR: Cell<Option<u32>>;
}

/// Remember (or clear) the contract error of a simulation, for `dependency_unavailable`.
pub fn note_simulation_error(text: Option<&str>) {
    let code = text
        .and_then(|t| t.split_once("Error(Contract, #")?.1.split_once(')'))
        .and_then(|(code, _)| code.parse().ok());
    let _ = CONTRACT_ERROR.try_with(|c| c.set(code));
}

/// Whether the last simulation failed with the contract's `Auth` error. Clears it.
pub fn simulation_refused_auth() -> bool {
    CONTRACT_ERROR.try_with(Cell::take).ok().flatten() == Some(1)
}

/// The contract error code of the last failed simulation, if it failed on one. Clears it.
pub fn take_contract_error() -> Option<u32> {
    CONTRACT_ERROR.try_with(Cell::take).ok().flatten()
}

pub async fn contract_error_scope(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    CONTRACT_ERROR.scope(Cell::new(None), next.run(req)).await
}

#[cfg(test)]
mod contract_error_tests {
    use super::*;

    #[tokio::test]
    async fn only_a_contract_auth_refusal_reads_as_auth() {
        CONTRACT_ERROR
            .scope(Cell::new(None), async {
                note_simulation_error(Some("HostError: Error(Contract, #7)"));
                assert!(!simulation_refused_auth());
                note_simulation_error(Some("HostError: Error(Contract, #1)"));
                assert!(simulation_refused_auth());
                assert!(!simulation_refused_auth());
            })
            .await;
    }

    #[tokio::test]
    async fn simulation_contract_error_replaces_503_only_in_its_request() {
        let budget = Some("\"HostError: Error(Contract, #7)\"");
        CONTRACT_ERROR
            .scope(Cell::new(None), async {
                note_simulation_error(budget);
                let e = ApiError::dependency_unavailable("t");
                assert_eq!(e.status, StatusCode::UNPROCESSABLE_ENTITY);
                assert_eq!(e.body.code, ErrorCode::PolicyDenied);
                let next = ApiError::dependency_unavailable("t");
                assert_eq!(next.status, StatusCode::SERVICE_UNAVAILABLE);
                note_simulation_error(budget);
                note_simulation_error(None);
                let cleared = ApiError::dependency_unavailable("t");
                assert_eq!(cleared.status, StatusCode::SERVICE_UNAVAILABLE);
            })
            .await;
    }
}
