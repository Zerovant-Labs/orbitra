//! R4 evidence rules (T-EVD04..12) and the service that stores their inputs (B07-service).
//! The first half is pure rules. The second half ("service") loads rows, asks the rules and stores the
//! result in one database transaction. Fail closed: unknown source, key or scope is refused.
//! Evidence never moves money: it can only block a finance decision, never make one.
#![allow(dead_code)]

use crate::auth::{
    format_utc_rfc3339, hex_lower, hex_prefixed, is_valid_hash, is_valid_uuid_v4,
    json_cached_response, parse_json_body, role_permits, ApiError, Permission,
};
use crate::treasury::{
    api_error, append_audit, auth_mutation, auth_read_fresh, check_treasury_exists,
    derive_scoped_hash, lookup_idem, parse_canonical_amount, parse_hex32,
    parse_rfc3339_utc_seconds, save_idem, state_conflict, AppState, AuthMutation, BackendState,
    IdemClaim,
};
use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use ed25519_dalek::{Signature, VerifyingKey};
use orbitra_rail_common::{ErrorCode, Role};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use std::collections::{BTreeMap, BTreeSet};

// ---- EVD-04: source registry, signing identities, validity and revocation -----------------------

#[derive(Debug, Clone)]
pub struct KeyRecord {
    pub key: VerifyingKey,
    pub valid_from: u64,
    /// Time T of revocation. Evidence is never deleted; T only changes what is accepted next.
    pub revoked_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accepted {
    pub evidence_id: String,
    pub source: String,
    pub key_id: String,
    pub signed_at: u64,
    pub accepted_at: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RegistryError {
    UnknownSource,
    UnknownKey,
    NotYetValid,
    RevokedKey,
    BadSignature,
    UnmappedField,
    DuplicateEvidence,
}

/// One signed verdict presented for acceptance.
pub struct Claim<'a> {
    pub evidence_id: &'a str,
    pub source: &'a str,
    pub key_id: &'a str,
    pub msg: &'a [u8],
    pub sig: &'a [u8; 64],
    pub signed_at: u64,
}

#[derive(Debug, Default)]
pub struct SourceRegistry {
    keys: BTreeMap<(String, String), KeyRecord>,
    /// source -> (source field -> canonical field). Only mapped fields are readable.
    field_maps: BTreeMap<String, BTreeMap<String, String>>,
    accepted: Vec<Accepted>,
    /// Evidence queued for human review. Entries are only ever added.
    pub review: BTreeSet<String>,
}

impl SourceRegistry {
    pub fn register_source(&mut self, source: &str, fields: &[(&str, &str)]) {
        let m = self.field_maps.entry(source.to_owned()).or_default();
        for (from, to) in fields {
            m.insert((*from).to_owned(), (*to).to_owned());
        }
    }

    pub fn register_key(
        &mut self,
        source: &str,
        key_id: &str,
        key: VerifyingKey,
        valid_from: u64,
    ) -> Result<(), RegistryError> {
        if !self.field_maps.contains_key(source) {
            return Err(RegistryError::UnknownSource);
        }
        self.keys
            .entry((source.to_owned(), key_id.to_owned()))
            .or_insert(KeyRecord {
                key,
                valid_from,
                revoked_at: None,
            });
        Ok(())
    }

    pub fn map_field(&self, source: &str, field: &str) -> Result<&str, RegistryError> {
        self.field_maps
            .get(source)
            .ok_or(RegistryError::UnknownSource)?
            .get(field)
            .map(String::as_str)
            .ok_or(RegistryError::UnmappedField)
    }

    /// Accept one signed verdict. Refused when the key is unknown, not yet valid, revoked at or
    /// before the acceptance time, or when the claim was signed at/after the revocation time.
    pub fn accept(&mut self, c: &Claim<'_>, now: u64) -> Result<(), RegistryError> {
        let (evidence_id, source, key_id, msg, sig, signed_at) =
            (c.evidence_id, c.source, c.key_id, c.msg, c.sig, c.signed_at);
        let rec = self
            .keys
            .get(&(source.to_owned(), key_id.to_owned()))
            .ok_or(RegistryError::UnknownKey)?;
        if signed_at < rec.valid_from {
            return Err(RegistryError::NotYetValid);
        }
        if rec.revoked_at.is_some_and(|t| now >= t || signed_at >= t) {
            return Err(RegistryError::RevokedKey);
        }
        rec.key
            .verify_strict(msg, &Signature::from_bytes(sig))
            .map_err(|_| RegistryError::BadSignature)?;
        if self.accepted.iter().any(|a| a.evidence_id == evidence_id) {
            return Err(RegistryError::DuplicateEvidence);
        }
        self.accepted.push(Accepted {
            evidence_id: evidence_id.to_owned(),
            source: source.to_owned(),
            key_id: key_id.to_owned(),
            signed_at,
            accepted_at: now,
        });
        Ok(())
    }

    /// Revoke at time T. Evidence from this key claiming a signing time at or after T was accepted
    /// before we knew; it stays on record and is queued for human review.
    pub fn revoke(
        &mut self,
        source: &str,
        key_id: &str,
        t: u64,
    ) -> Result<Vec<String>, RegistryError> {
        let rec = self
            .keys
            .get_mut(&(source.to_owned(), key_id.to_owned()))
            .ok_or(RegistryError::UnknownKey)?;
        // first revocation time wins; a later call cannot move T forward past already-contested evidence
        let t = *rec.revoked_at.get_or_insert(t);
        let flagged: Vec<String> = self
            .accepted
            .iter()
            .filter(|a| a.source == source && a.key_id == key_id && a.signed_at >= t)
            .map(|a| a.evidence_id.clone())
            .collect();
        self.review.extend(flagged.iter().cloned());
        Ok(flagged)
    }

    pub fn accepted(&self) -> &[Accepted] {
        &self.accepted
    }
}

// ---- EVD-05: threshold of distinct, independent attestors ---------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attestation {
    pub key_id: String,
    pub evidence_digest: [u8; 32],
}

#[derive(Debug, Default)]
pub struct AttestorSet {
    /// key id -> operator that controls it.
    key_operator: BTreeMap<String, String>,
    /// operator -> correlation group (shared ownership/infrastructure). Missing = its own group.
    operator_group: BTreeMap<String, String>,
}

impl AttestorSet {
    pub fn enroll(&mut self, key_id: &str, operator: &str) {
        self.key_operator
            .insert(key_id.to_owned(), operator.to_owned());
    }

    pub fn correlate(&mut self, operator: &str, group: &str) {
        self.operator_group
            .insert(operator.to_owned(), group.to_owned());
    }

    /// Distinct independent groups attesting exactly `digest`. Unenrolled keys and attestations of
    /// any other digest contribute nothing; two keys of one operator, or two operators in one
    /// correlation group, are one vote.
    pub fn independent_votes(&self, atts: &[Attestation], digest: &[u8; 32]) -> usize {
        let mut groups = BTreeSet::new();
        for a in atts.iter().filter(|a| &a.evidence_digest == digest) {
            if let Some(op) = self.key_operator.get(&a.key_id) {
                groups.insert(self.operator_group.get(op).unwrap_or(op).clone());
            }
        }
        groups.len()
    }

    pub fn meets_threshold(
        &self,
        atts: &[Attestation],
        digest: &[u8; 32],
        threshold: usize,
    ) -> bool {
        threshold >= 2 && self.independent_votes(atts, digest) >= threshold
    }
}

// ---- EVD-07: evidence rule version bound to the obligation --------------------------------------

#[derive(Debug, Default)]
pub struct RuleBook {
    latest: BTreeMap<String, u32>,
}

impl RuleBook {
    pub fn publish(&mut self, rule_id: &str) -> u32 {
        let r = self.latest.entry(rule_id.to_owned()).or_insert(0);
        *r += 1;
        *r
    }
    pub fn latest(&self, rule_id: &str) -> Option<u32> {
        self.latest.get(rule_id).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewState {
    None,
    /// Evidence behind accepted credit was later revoked or disputed; no further credit until a human decides.
    Open,
    Cleared,
}

#[derive(Debug, Clone)]
pub struct Obligation {
    pub rule_id: String,
    /// Fixed at creation and never rewritten.
    pub pinned_revision: u32,
    pub accepted_under: Option<u32>,
    pub review: ReviewState,
    pub credited: u128,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ObligationError {
    UnknownRule,
    UnknownObligation,
    DuplicateObligation,
    ReviewOpen,
    NotAccepted,
    NoReviewOpen,
    NotAReviewer,
}

#[derive(Debug, Default)]
pub struct ObligationBook {
    items: BTreeMap<String, Obligation>,
    /// Append-only: (obligation, note).
    pub audit: Vec<(String, String)>,
}

impl ObligationBook {
    pub fn create(
        &mut self,
        id: &str,
        rule_id: &str,
        rules: &RuleBook,
    ) -> Result<u32, ObligationError> {
        let rev = rules.latest(rule_id).ok_or(ObligationError::UnknownRule)?;
        if self.items.contains_key(id) {
            return Err(ObligationError::DuplicateObligation);
        }
        self.items.insert(
            id.to_owned(),
            Obligation {
                rule_id: rule_id.to_owned(),
                pinned_revision: rev,
                accepted_under: None,
                review: ReviewState::None,
                credited: 0,
            },
        );
        Ok(rev)
    }

    pub fn get(&self, id: &str) -> Option<&Obligation> {
        self.items.get(id)
    }

    /// Acceptance records the pinned revision, not the latest one.
    pub fn accept(&mut self, id: &str) -> Result<u32, ObligationError> {
        let o = self
            .items
            .get_mut(id)
            .ok_or(ObligationError::UnknownObligation)?;
        o.accepted_under.get_or_insert(o.pinned_revision);
        Ok(o.pinned_revision)
    }

    pub fn credit(&mut self, id: &str, amount: u128) -> Result<(), ObligationError> {
        let o = self
            .items
            .get_mut(id)
            .ok_or(ObligationError::UnknownObligation)?;
        if o.review == ReviewState::Open {
            return Err(ObligationError::ReviewOpen);
        }
        if o.accepted_under.is_none() {
            return Err(ObligationError::NotAccepted);
        }
        o.credited = o
            .credited
            .checked_add(amount)
            .ok_or(ObligationError::NotAccepted)?;
        Ok(())
    }

    /// Revoked or disputed evidence opens review. Credit already booked is not rewritten.
    pub fn evidence_revoked(&mut self, id: &str, why: &str) -> Result<(), ObligationError> {
        let o = self
            .items
            .get_mut(id)
            .ok_or(ObligationError::UnknownObligation)?;
        o.review = ReviewState::Open;
        self.audit
            .push((id.to_owned(), format!("review opened: {why}")));
        Ok(())
    }

    pub fn resolve_review(
        &mut self,
        id: &str,
        reviewer: &str,
        is_reviewer: bool,
    ) -> Result<(), ObligationError> {
        let o = self
            .items
            .get_mut(id)
            .ok_or(ObligationError::UnknownObligation)?;
        if o.review != ReviewState::Open {
            return Err(ObligationError::NoReviewOpen);
        }
        if !is_reviewer || reviewer.is_empty() {
            return Err(ObligationError::NotAReviewer);
        }
        o.review = ReviewState::Cleared;
        self.audit
            .push((id.to_owned(), format!("review cleared by {reviewer}")));
        Ok(())
    }
}

// ---- EVD-08: selective disclosure of signed evidence --------------------------------------------

/// Salted per-field commitment. The salt stops a verifier brute-forcing a hidden low-entropy value.
fn commit(name: &str, value: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut m = b"orbitra/field-commit/v1".to_vec();
    for f in [name.as_bytes(), value.as_bytes()] {
        m.extend_from_slice(&(f.len() as u32).to_be_bytes());
        m.extend_from_slice(f);
    }
    m.extend_from_slice(salt);
    crate::auth::sha256(&m)
}

/// Root over the sorted commitments, the signed object.
pub fn disclosure_root(commitments: &[[u8; 32]]) -> [u8; 32] {
    let mut c = commitments.to_vec();
    c.sort();
    let mut m = b"orbitra/evidence-root/v1".to_vec();
    for x in &c {
        m.extend_from_slice(x);
    }
    crate::auth::sha256(&m)
}

#[derive(Debug, Clone)]
pub struct SignedEvidence {
    pub fields: Vec<(String, String, [u8; 16])>,
    pub root: [u8; 32],
    pub signature: [u8; 64],
}

impl SignedEvidence {
    pub fn issue(
        fields: Vec<(String, String, [u8; 16])>,
        sign: impl Fn(&[u8]) -> [u8; 64],
    ) -> Self {
        let commits: Vec<_> = fields.iter().map(|(n, v, s)| commit(n, v, s)).collect();
        let root = disclosure_root(&commits);
        let signature = sign(&root);
        Self {
            fields,
            root,
            signature,
        }
    }

    /// Reveal only the named fields. Other fields leave as opaque commitments: no name, value or salt.
    pub fn disclose(&self, names: &[&str]) -> Disclosure {
        let mut revealed = Vec::new();
        let mut hidden = Vec::new();
        for (n, v, s) in &self.fields {
            if names.contains(&n.as_str()) {
                revealed.push((n.clone(), v.clone(), *s));
            } else {
                hidden.push(commit(n, v, s));
            }
        }
        Disclosure {
            revealed,
            hidden,
            signature: self.signature,
        }
    }
}

#[derive(Clone)]
pub struct Disclosure {
    pub revealed: Vec<(String, String, [u8; 16])>,
    pub hidden: Vec<[u8; 32]>,
    pub signature: [u8; 64],
}

/// What a recipient may rely on: only the revealed names. Hidden values stay unverified (not
/// "verified false"): the count says how many fields exist but nothing about their content.
#[derive(Debug, PartialEq, Eq)]
pub struct Verified {
    pub verified: Vec<(String, String)>,
    pub hidden_unverified: usize,
}

impl Disclosure {
    pub fn verify(&self, issuer: &VerifyingKey) -> Result<Verified, RegistryError> {
        let mut all: Vec<[u8; 32]> = self.hidden.clone();
        all.extend(self.revealed.iter().map(|(n, v, s)| commit(n, v, s)));
        let root = disclosure_root(&all);
        issuer
            .verify_strict(&root, &Signature::from_bytes(&self.signature))
            .map_err(|_| RegistryError::BadSignature)?;
        Ok(Verified {
            verified: self
                .revealed
                .iter()
                .map(|(n, v, _)| (n.clone(), v.clone()))
                .collect(),
            hidden_unverified: self.hidden.len(),
        })
    }
}

/// Logs and debug output carry field names and counts only. Never a value, salt or hidden commitment.
impl std::fmt::Debug for Disclosure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = self.revealed.iter().map(|(n, _, _)| n.as_str()).collect();
        write!(
            f,
            "Disclosure{{revealed:{names:?},hidden:{}}}",
            self.hidden.len()
        )
    }
}

// ---- EVD-12: scoped, expiring auditor access with log and revocation ----------------------------

pub const COPY_NOTICE: &str =
    "Revocation stops further reads. Copies already downloaded cannot be recalled or deleted by Tallyrail.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessOutcome {
    Allowed,
    Refused(AccessRefusal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessRefusal {
    NoGrant,
    OutOfScope,
    Expired,
    Revoked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessEntry {
    pub at: u64,
    pub auditor: String,
    pub object: String,
    pub outcome: AccessOutcome,
}

#[derive(Debug, Clone)]
struct AuditorGrant {
    objects: BTreeSet<String>,
    expires_at: u64,
    revoked_at: Option<u64>,
}

#[derive(Debug, Default)]
pub struct AuditorAccess {
    grants: BTreeMap<String, AuditorGrant>,
    /// Append-only; refusals are recorded as faithfully as reads.
    pub log: Vec<AccessEntry>,
}

impl AuditorAccess {
    /// Grant read of the named objects only until `expires_at`. Granting again replaces the grant
    /// and clears no history.
    pub fn grant(&mut self, auditor: &str, objects: &[&str], expires_at: u64) {
        self.grants.insert(
            auditor.to_owned(),
            AuditorGrant {
                objects: objects.iter().map(|o| (*o).to_owned()).collect(),
                expires_at,
                revoked_at: None,
            },
        );
    }

    /// Revoke now. Returns the notice that must be shown to the revoking user.
    pub fn revoke(&mut self, auditor: &str, at: u64) -> &'static str {
        if let Some(g) = self.grants.get_mut(auditor) {
            g.revoked_at.get_or_insert(at);
        }
        COPY_NOTICE
    }

    /// One read. Success returns the notice text that the download UI must display.
    pub fn read(
        &mut self,
        auditor: &str,
        object: &str,
        now: u64,
    ) -> Result<&'static str, AccessRefusal> {
        let verdict = match self.grants.get(auditor) {
            None => Err(AccessRefusal::NoGrant),
            Some(g) if g.revoked_at.is_some_and(|t| now >= t) => Err(AccessRefusal::Revoked),
            Some(g) if now >= g.expires_at => Err(AccessRefusal::Expired),
            Some(g) if !g.objects.contains(object) => Err(AccessRefusal::OutOfScope),
            Some(_) => Ok(COPY_NOTICE),
        };
        self.log.push(AccessEntry {
            at: now,
            auditor: auditor.to_owned(),
            object: object.to_owned(),
            outcome: match verdict {
                Ok(_) => AccessOutcome::Allowed,
                Err(r) => AccessOutcome::Refused(r),
            },
        });
        verdict
    }
}

// ==== service (B07) ==============================================================================

pub(crate) type Tx = sqlx::Transaction<'static, sqlx::Postgres>;

/// Database failure: the caller sees 503, the log sees only the SQLSTATE.
pub(crate) fn db(t: &str) -> impl Fn(sqlx::Error) -> ApiError + '_ {
    move |e| {
        let code = e
            .as_database_error()
            .and_then(|d| d.code().map(|c| c.into_owned()))
            .unwrap_or_else(|| "-".to_owned());
        eprintln!("orbitra-api evidence/risk store failed trace_id={t} sqlstate={code}");
        ApiError::dependency_unavailable(t)
    }
}

/// One transaction as the restricted role, scoped to `org` by row-level security. No durable store
/// means no answer: nothing here is kept in memory.
pub(crate) async fn org_tx(backend: &BackendState, org: &str, t: &str) -> Result<Tx, ApiError> {
    let pg = backend
        .pg
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(t))?;
    let mut tx = pg.pool().begin().await.map_err(db(t))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org)
        .execute(&mut *tx)
        .await
        .map_err(db(t))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(db(t))?;
    Ok(tx)
}

/// Serialise every evidence and risk write of one treasury across all API instances until commit.
pub(crate) async fn lock_treasury(tx: &mut Tx, treasury: &str, t: &str) -> Result<(), ApiError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('orbitra.b03b07:' || $1, 0))")
        .bind(treasury)
        .execute(&mut **tx)
        .await
        .map(|_| ())
        .map_err(db(t))
}

pub(crate) fn unprocessable(code: ErrorCode, msg: &str, next: &str, t: &str) -> ApiError {
    api_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        code,
        msg,
        next,
        t.to_owned(),
    )
}

fn conflict(code: ErrorCode, msg: &str, next: &str, t: &str) -> ApiError {
    api_error(StatusCode::CONFLICT, code, msg, next, t.to_owned())
}

pub(crate) fn refused_signature(e: &RegistryError, t: &str) -> ApiError {
    let msg = match e {
        RegistryError::RevokedKey => "The signing key is revoked.",
        RegistryError::NotYetValid => "The signing key was not valid at the signing time.",
        RegistryError::BadSignature => "The signature does not match.",
        RegistryError::UnmappedField => "A field is not in the source's field map.",
        RegistryError::DuplicateEvidence => return state_conflict(t),
        RegistryError::UnknownSource | RegistryError::UnknownKey => return ApiError::not_found(t),
    };
    unprocessable(
        ErrorCode::InvalidProof,
        msg,
        "Ask the source to sign again with a registered key.",
        t,
    )
}

fn claim_error(e: &str, t: &str) -> ApiError {
    crate::suppliers::idem_error(e, t).unwrap_or_else(|| ApiError::dependency_unavailable(t))
}

/// An authenticated, in-scope, not yet replayed mutation of one treasury.
pub(crate) struct Write {
    pub ctx: AuthMutation,
    pub org: String,
    pub treasury: String,
    pub user: String,
    pub now: u64,
    op: &'static str,
}

pub(crate) fn backend<'a>(state: &'a AppState, t: &str) -> Result<&'a BackendState, ApiError> {
    state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(t))
}

/// Origin, session, CSRF, role, treasury scope, narrowed members, body and idempotent replay.
pub(crate) async fn begin<T: serde::de::DeserializeOwned>(
    state: &AppState,
    treasury: &str,
    req: Request,
    perm: Permission,
    op: &'static str,
    t: &str,
) -> Result<Result<(Write, T), Response>, ApiError> {
    let b = backend(state, t)?;
    let ctx = auth_mutation(&state.auth, b, req, perm, true, Some(treasury), t).await?;
    let (org, user) = (ctx.session.user.org_id.clone(), ctx.session.user.id.clone());
    check_treasury_exists(b, &org, treasury, t)?;
    crate::b02::check_write(Some(b), &org, &user, treasury, t).await?;
    let body: T = parse_json_body(&ctx.headers, &ctx.body_bytes, t).await?;
    if let Some(cached) = lookup_idem(&state.auth, b, &ctx, op, t)? {
        return Ok(Err(cached));
    }
    Ok(Ok((
        Write {
            ctx,
            org,
            treasury: treasury.to_owned(),
            user,
            now: state.auth.now_secs(),
            op,
        },
        body,
    )))
}

impl Write {
    /// The effect's transaction: the idempotency key commits or rolls back with it, so no other
    /// instance can apply it again.
    pub(crate) async fn tx(&self, state: &AppState, t: &str) -> Result<Tx, ApiError> {
        let mut tx = org_tx(backend(state, t)?, &self.org, t).await?;
        if let Some(claim) = self.claim(state) {
            crate::pg::claim_idem(&mut tx, &claim)
                .await
                .map_err(|e| claim_error(&e, t))?;
        }
        Ok(tx)
    }

    fn claim(&self, state: &AppState) -> Option<IdemClaim> {
        self.ctx.idem_claim(&state.auth, self.op)
    }

    /// Called after the module's transaction committed: audit, remember the response, answer.
    pub(crate) fn finish(
        self,
        state: &AppState,
        status: StatusCode,
        audit_kind: &str,
        object: &str,
        body: Value,
        t: &str,
    ) -> Result<Response, ApiError> {
        let b = backend(state, t)?;
        {
            let mut s = b.store.write().expect("backend write lock");
            let _ = append_audit(
                &mut s,
                &self.org,
                &self.treasury,
                &self.user,
                audit_kind,
                &derive_scoped_hash(b"ORBITRA/EVIDENCE_RISK/1", &[audit_kind, object]),
                t,
                &format_utc_rfc3339(self.now),
            );
        }
        let text = body.to_string();
        save_idem(&state.auth, b, &self.ctx, self.op, status, text.clone());
        Ok(json_cached_response(status, text))
    }
}

pub(crate) struct Reader {
    pub org: String,
    pub user: String,
    pub role: Role,
    pub now: u64,
}

pub(crate) async fn begin_read(
    state: &AppState,
    treasury: &str,
    headers: &HeaderMap,
    perm: Permission,
    t: &str,
) -> Result<Reader, ApiError> {
    let b = backend(state, t)?;
    let session = auth_read_fresh(&state.auth, b, headers, perm, true, t).await?;
    check_treasury_exists(b, &session.user.org_id, treasury, t)?;
    Ok(Reader {
        org: session.user.org_id,
        user: session.user.id,
        role: session.user.role,
        now: state.auth.now_secs(),
    })
}

pub(crate) fn iso(secs: i64) -> String {
    format_utc_rfc3339(u64::try_from(secs).unwrap_or(0))
}

fn iso_opt(secs: Option<i64>) -> Value {
    secs.map_or(Value::Null, |s| json!(iso(s)))
}

pub(crate) fn parse_time(raw: &str, t: &str) -> Result<u64, ApiError> {
    parse_rfc3339_utc_seconds(raw).map_err(|_| ApiError::invalid_request(t))
}

pub(crate) fn parse_signature(raw: &str, t: &str) -> Result<[u8; 64], ApiError> {
    raw.strip_prefix("0x")
        .and_then(unhex)
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| ApiError::invalid_request(t))
}

fn unhex(h: &str) -> Option<Vec<u8>> {
    if !h.is_ascii() || !h.len().is_multiple_of(2) {
        return None;
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok())
        .collect()
}

fn text_ok(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

/// Length-prefixed signed bytes, so no field can bleed into the next.
pub(crate) fn signed_message(domain: &[u8], parts: &[&str], at: u64) -> Vec<u8> {
    let mut m = domain.to_vec();
    for p in parts {
        m.extend_from_slice(&(p.len() as u32).to_be_bytes());
        m.extend_from_slice(p.as_bytes());
    }
    m.extend_from_slice(&at.to_be_bytes());
    m
}

// ---- sources and keys (EVD-04) ------------------------------------------------------------------

/// A stored signing key with the identity of the source that owns it, read fresh in every transaction.
pub(crate) struct StoredKey {
    pub source: String,
    pub key_id: String,
    pub public_key: String,
    pub key: VerifyingKey,
    pub valid_from: u64,
    pub revoked_at: Option<u64>,
    field_map: BTreeMap<String, String>,
}

pub(crate) async fn load_key(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    source: &str,
    key_id: &str,
    t: &str,
) -> Result<StoredKey, ApiError> {
    if !is_valid_uuid_v4(source) {
        return Err(ApiError::invalid_request(t));
    }
    let r = sqlx::query(
        "SELECT k.public_key, extract(epoch FROM k.valid_from)::bigint AS valid_from, \
                extract(epoch FROM k.revoked_at)::bigint AS revoked_at, s.field_map::text AS field_map \
         FROM orb_evidence_key k JOIN orb_evidence_source s \
           ON s.org_id = k.org_id AND s.treasury_id = k.treasury_id AND s.id = k.source_id \
         WHERE k.org_id = $1::uuid AND k.treasury_id = $2::uuid AND k.source_id = $3::uuid AND k.key_id = $4",
    )
    .bind(org)
    .bind(treasury)
    .bind(source)
    .bind(key_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db(t))?
    .ok_or_else(|| ApiError::not_found(t))?;
    let public_key: String = r.get("public_key");
    let key = parse_hex32(&public_key)
        .and_then(|b| VerifyingKey::from_bytes(&b).ok())
        .ok_or_else(|| ApiError::dependency_unavailable(t))?;
    Ok(StoredKey {
        source: source.to_owned(),
        key_id: key_id.to_owned(),
        public_key,
        key,
        valid_from: u64::try_from(r.get::<i64, _>("valid_from")).unwrap_or(u64::MAX),
        revoked_at: r
            .get::<Option<i64>, _>("revoked_at")
            .map(|v| u64::try_from(v).unwrap_or(0)),
        field_map: serde_json::from_str(&r.get::<String, _>("field_map"))
            .map_err(|_| ApiError::dependency_unavailable(t))?,
    })
}

impl StoredKey {
    fn registry(&self) -> Result<SourceRegistry, RegistryError> {
        let mut reg = SourceRegistry::default();
        let fields: Vec<(&str, &str)> = self
            .field_map
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        reg.register_source(&self.source, &fields);
        reg.register_key(&self.source, &self.key_id, self.key, self.valid_from)?;
        if let Some(at) = self.revoked_at {
            reg.revoke(&self.source, &self.key_id, at)?;
        }
        Ok(reg)
    }

    /// Check one signed statement against the key as stored right now. A signing time in the future is
    /// refused: it would let a source date a statement past its own revocation review.
    pub(crate) fn check(
        &self,
        id: &str,
        msg: &[u8],
        sig: &[u8; 64],
        signed_at: u64,
        now: u64,
    ) -> Result<(), RegistryError> {
        if signed_at > now {
            return Err(RegistryError::NotYetValid);
        }
        self.registry()?.accept(
            &Claim {
                evidence_id: id,
                source: &self.source,
                key_id: &self.key_id,
                msg,
                sig,
                signed_at,
            },
            now,
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewSource {
    name: String,
    operator: String,
    correlation_group: Option<String>,
    field_map: BTreeMap<String, String>,
}

async fn create_source(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<NewSource>(
        &state,
        &treasury,
        req,
        Permission::Admin,
        "createEvidenceSource",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    let group = body
        .correlation_group
        .unwrap_or_else(|| body.operator.clone());
    if !text_ok(&body.name, 120)
        || !text_ok(&body.operator, 120)
        || !text_ok(&group, 120)
        // An operator that normalises to nothing could not be told apart from another one.
        || crate::b03::normalize_alias(&body.operator).is_empty()
        || crate::b03::normalize_alias(&group).is_empty()
        || body.field_map.len() > MAX_FIELDS
        || body
            .field_map
            .iter()
            .any(|(a, b)| !text_ok(a, 64) || !text_ok(b, 64) || ENVELOPE.contains(&a.as_str()))
        || body.field_map.values().collect::<BTreeSet<_>>().len() != body.field_map.len()
    {
        return Err(ApiError::invalid_request(t));
    }
    let id = state.auth.new_uuid();
    let mut tx = w.tx(&state, t).await?;
    let n = sqlx::query(
        "INSERT INTO orb_evidence_source (id, org_id, treasury_id, name, operator, correlation_group, field_map, created_by, created_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7::jsonb, $8::uuid, to_timestamp($9::double precision)) \
         ON CONFLICT DO NOTHING",
    )
    .bind(&id)
    .bind(&w.org)
    .bind(&treasury)
    .bind(&body.name)
    .bind(&body.operator)
    .bind(&group)
    .bind(json!(body.field_map).to_string())
    .bind(&w.user)
    .bind(w.now as f64)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?
    .rows_affected();
    if n == 0 {
        return Err(state_conflict(t));
    }
    tx.commit().await.map_err(db(t))?;
    let out = json!({"id": id, "name": body.name, "operator": body.operator,
        "correlationGroup": group, "fieldMap": body.field_map});
    w.finish(
        &state,
        StatusCode::CREATED,
        "evidence.source.registered",
        &id,
        out,
        t,
    )
}

async fn list_sources(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let r = begin_read(&state, &treasury, &headers, Permission::HumanAuditExport, t).await?;
    let mut tx = org_tx(backend(&state, t)?, &r.org, t).await?;
    let keys = sqlx::query(
        "SELECT source_id::text AS source_id, key_id, public_key, extract(epoch FROM valid_from)::bigint AS valid_from, \
                extract(epoch FROM revoked_at)::bigint AS revoked_at, revoke_reason \
         FROM orb_evidence_key WHERE org_id = $1::uuid AND treasury_id = $2::uuid ORDER BY created_at, key_id",
    )
    .bind(&r.org)
    .bind(&treasury)
    .fetch_all(&mut *tx)
    .await
    .map_err(db(t))?;
    let mut by_source: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for k in keys {
        by_source
            .entry(k.get("source_id"))
            .or_default()
            .push(json!({
                "keyId": k.get::<String, _>("key_id"),
                "publicKey": k.get::<String, _>("public_key"),
                "validFrom": iso(k.get("valid_from")),
                "revokedAt": iso_opt(k.get("revoked_at")),
                "revokeReason": k.get::<Option<String>, _>("revoke_reason"),
            }));
    }
    let items: Vec<Value> = sqlx::query(
        "SELECT id::text AS id, name, operator, correlation_group, field_map::text AS field_map \
         FROM orb_evidence_source WHERE org_id = $1::uuid AND treasury_id = $2::uuid ORDER BY row_no",
    )
    .bind(&r.org)
    .bind(&treasury)
    .fetch_all(&mut *tx)
    .await
    .map_err(db(t))?
    .iter()
    .map(|s| {
        let id: String = s.get("id");
        json!({
            "keys": by_source.remove(&id).unwrap_or_default(),
            "id": id,
            "name": s.get::<String, _>("name"),
            "operator": s.get::<String, _>("operator"),
            "correlationGroup": s.get::<String, _>("correlation_group"),
            "fieldMap": serde_json::from_str::<Value>(&s.get::<String, _>("field_map")).unwrap_or(Value::Null),
        })
    })
    .collect();
    Ok(json_cached_response(
        StatusCode::OK,
        json!({"items": items, "asOf": format_utc_rfc3339(r.now)}).to_string(),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewKey {
    key_id: String,
    public_key: String,
    valid_from: String,
}

async fn create_key(
    State(state): State<AppState>,
    Path((treasury, source)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<NewKey>(
        &state,
        &treasury,
        req,
        Permission::Admin,
        "registerEvidenceKey",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    let valid_from = parse_time(&body.valid_from, t)?;
    let key_id_ok = (1..=64).contains(&body.key_id.len())
        && body
            .key_id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_');
    let key_ok = parse_hex32(&body.public_key)
        .and_then(|b| VerifyingKey::from_bytes(&b).ok())
        .is_some_and(|k| !k.is_weak());
    if !is_valid_uuid_v4(&source) || !key_id_ok || !key_ok {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = w.tx(&state, t).await?;
    let known: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM orb_evidence_source WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid)",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&source)
    .fetch_one(&mut *tx)
    .await
    .map_err(db(t))?;
    if !known {
        return Err(ApiError::not_found(t));
    }
    // The same public key under a second source would let one operator vote twice: unique per treasury.
    let n = sqlx::query(
        "INSERT INTO orb_evidence_key (org_id, treasury_id, source_id, key_id, public_key, valid_from, created_by, created_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, to_timestamp($6::double precision), $7::uuid, to_timestamp($8::double precision)) \
         ON CONFLICT DO NOTHING",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&source)
    .bind(&body.key_id)
    .bind(&body.public_key)
    .bind(valid_from as f64)
    .bind(&w.user)
    .bind(w.now as f64)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?
    .rows_affected();
    if n == 0 {
        return Err(state_conflict(t));
    }
    tx.commit().await.map_err(db(t))?;
    let out = json!({"sourceId": source, "keyId": body.key_id, "publicKey": body.public_key,
        "validFrom": body.valid_from, "revokedAt": Value::Null});
    let object = format!("{source}/{}", body.key_id);
    w.finish(
        &state,
        StatusCode::CREATED,
        "evidence.key.registered",
        &object,
        out,
        t,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RevokeKey {
    effective_at: String,
    reason: String,
}

/// Revoke at time T. Evidence and attestations this key signed at or after T stay on record and are
/// queued for human review; an obligation accepted on such evidence stops taking credit.
async fn revoke_key(
    State(state): State<AppState>,
    Path((treasury, source, key_id)): Path<(String, String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<RevokeKey>(
        &state,
        &treasury,
        req,
        Permission::Admin,
        "revokeEvidenceKey",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    let at = parse_time(&body.effective_at, t)?;
    if at > w.now || !text_ok(&body.reason, 200) {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = w.tx(&state, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let key = load_key(&mut tx, &w.org, &treasury, &source, &key_id, t).await?;
    let mut reg = key.registry().map_err(|e| refused_signature(&e, t))?;
    // Everything this key vouched for, as submitter or as attestor.
    reg.accepted = sqlx::query(
        "SELECT id::text AS id, extract(epoch FROM signed_at)::bigint AS at FROM orb_evidence_record \
          WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND source_id = $3::uuid AND key_id = $4 \
         UNION ALL \
         SELECT evidence_id::text, extract(epoch FROM signed_at)::bigint FROM orb_evidence_attestation \
          WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND source_id = $3::uuid AND key_id = $4",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&source)
    .bind(&key_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db(t))?
    .iter()
    .map(|r| Accepted {
        evidence_id: r.get("id"),
        source: source.clone(),
        key_id: key_id.clone(),
        signed_at: u64::try_from(r.get::<i64, _>("at")).unwrap_or(u64::MAX),
        accepted_at: w.now,
    })
    .collect();
    let mut flagged = reg
        .revoke(&source, &key_id, at)
        .map_err(|e| refused_signature(&e, t))?;
    flagged.sort();
    flagged.dedup();
    let effective = key.revoked_at.unwrap_or(at);
    sqlx::query(
        "UPDATE orb_evidence_key SET revoked_at = to_timestamp($5::double precision), revoked_by = $6::uuid, revoke_reason = $7 \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND source_id = $3::uuid AND key_id = $4 AND revoked_at IS NULL",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&source)
    .bind(&key_id)
    .bind(at as f64)
    .bind(&w.user)
    .bind(&body.reason)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    if key.revoked_at.is_none() {
        for e in &flagged {
            open_review(&mut tx, &w, e, "SIGNING_KEY_REVOKED", t).await?;
        }
    }
    tx.commit().await.map_err(db(t))?;
    let out = json!({"sourceId": source, "keyId": key_id,
        "revokedAt": format_utc_rfc3339(effective), "flaggedForReview": flagged});
    let object = format!("{source}/{key_id}");
    w.finish(
        &state,
        StatusCode::OK,
        "evidence.key.revoked",
        &object,
        out,
        t,
    )
}

// ---- evidence records and attestations (EVD-04, EVD-05) -----------------------------------------

const MAX_FIELDS: usize = 32;
/// Fields every source signs under these exact names; they bind the statement to one treasury, one
/// identity and one time. Everything else must be in the source's field map.
const ENVELOPE: [&str; 5] = [
    "evidenceId",
    "treasuryId",
    "signedAt",
    "invoiceId",
    "documentDigest",
];

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Field {
    name: String,
    value: String,
    salt: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewEvidence {
    source_id: String,
    key_id: String,
    document_id: Option<String>,
    fields: Vec<Field>,
    signature: String,
}

fn to_signed(fields: &[Field], signature: [u8; 64]) -> Option<SignedEvidence> {
    let fields = fields
        .iter()
        .map(|f| {
            let salt: [u8; 16] = unhex(&f.salt)?.try_into().ok()?;
            Some((f.name.clone(), f.value.clone(), salt))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(SignedEvidence::issue(fields, |_| signature))
}

async fn submit_evidence(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<NewEvidence>(
        &state,
        &treasury,
        req,
        Permission::HumanWrite,
        "submitEvidence",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    let sig = parse_signature(&body.signature, t)?;
    let names: BTreeSet<&str> = body.fields.iter().map(|f| f.name.as_str()).collect();
    if names.len() != body.fields.len()
        || body.fields.len() > MAX_FIELDS
        || body
            .fields
            .iter()
            .any(|f| !text_ok(&f.name, 64) || !text_ok(&f.value, 512))
    {
        return Err(ApiError::invalid_request(t));
    }
    let env = |n: &str| {
        body.fields
            .iter()
            .find(|f| f.name == n)
            .map(|f| f.value.as_str())
    };
    let (Some(external_id), Some(signed_treasury), Some(signed_at)) =
        (env("evidenceId"), env("treasuryId"), env("signedAt"))
    else {
        return Err(ApiError::invalid_request(t));
    };
    let signed_at = parse_time(signed_at, t)?;
    if signed_treasury != treasury || !text_ok(external_id, 128) {
        return Err(ApiError::invalid_request(t));
    }
    let signed = to_signed(&body.fields, sig).ok_or_else(|| ApiError::invalid_request(t))?;
    let invoice = env("invoiceId").map(str::to_owned);
    if invoice.as_ref().is_some_and(|i| !is_valid_uuid_v4(i))
        || body
            .document_id
            .as_ref()
            .is_some_and(|d| !is_valid_uuid_v4(d))
    {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = w.tx(&state, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let key = load_key(&mut tx, &w.org, &treasury, &body.source_id, &body.key_id, t).await?;
    key.check(external_id, &signed.root, &sig, signed_at, w.now)
        .map_err(|e| refused_signature(&e, t))?;
    let reg = key.registry().map_err(|e| refused_signature(&e, t))?;
    for f in &body.fields {
        if !ENVELOPE.contains(&f.name.as_str()) {
            reg.map_field(&body.source_id, &f.name)
                .map_err(|e| refused_signature(&e, t))?;
        }
    }
    if let Some(i) = &invoice {
        let known: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM orb_invoice WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid)",
        )
        .bind(&w.org)
        .bind(&treasury)
        .bind(i)
        .fetch_one(&mut *tx)
        .await
        .map_err(db(t))?;
        if !known {
            return Err(ApiError::not_found(t));
        }
    }
    if let Some(d) = &body.document_id {
        let digest: Option<String> = sqlx::query_scalar(
            "SELECT digest FROM orb_file WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid",
        )
        .bind(&w.org)
        .bind(&treasury)
        .bind(d)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db(t))?;
        // The source must have signed this exact file, not only sent it along.
        if digest.ok_or_else(|| ApiError::not_found(t))? != env("documentDigest").unwrap_or("") {
            return Err(ApiError::invalid_proof(t));
        }
    }
    let id = state.auth.new_uuid();
    let digest = hex_prefixed(&signed.root);
    let n = sqlx::query(
        "INSERT INTO orb_evidence_record (id, org_id, treasury_id, source_id, key_id, external_id, invoice_id, document_id, \
           fields, digest, signature, signed_at, accepted_at, submitted_by) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7::uuid, $8::uuid, $9::jsonb, $10, $11, \
           to_timestamp($12::double precision), to_timestamp($13::double precision), $14::uuid) \
         ON CONFLICT DO NOTHING",
    )
    .bind(&id)
    .bind(&w.org)
    .bind(&treasury)
    .bind(&body.source_id)
    .bind(&body.key_id)
    .bind(external_id)
    .bind(&invoice)
    .bind(&body.document_id)
    .bind(json!(body.fields).to_string())
    .bind(&digest)
    .bind(hex_lower(&sig))
    .bind(signed_at as f64)
    .bind(w.now as f64)
    .bind(&w.user)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?
    .rows_affected();
    if n == 0 {
        return Err(refused_signature(&RegistryError::DuplicateEvidence, t));
    }
    tx.commit().await.map_err(db(t))?;
    let out = json!({"id": id, "digest": digest, "status": "ACCEPTED",
        "signedAt": format_utc_rfc3339(signed_at), "acceptedAt": format_utc_rfc3339(w.now)});
    w.finish(
        &state,
        StatusCode::CREATED,
        "evidence.accepted",
        &id,
        out,
        t,
    )
}

/// One stored record. `fields` are private: they leave only through `gate`.
struct Record {
    source: String,
    key_id: String,
    invoice: Option<String>,
    document: Option<String>,
    fields: Vec<Field>,
    digest: String,
    signature: [u8; 64],
    signed_at: i64,
    accepted_at: i64,
    submitted_by: String,
    under_review: bool,
}

async fn load_record(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    id: &str,
    t: &str,
) -> Result<Record, ApiError> {
    if !is_valid_uuid_v4(id) {
        return Err(ApiError::invalid_request(t));
    }
    let r = sqlx::query(
        "SELECT e.source_id::text AS source_id, e.key_id, e.invoice_id::text AS invoice_id, e.document_id::text AS document_id, \
                e.fields::text AS fields, e.digest, e.signature, extract(epoch FROM e.signed_at)::bigint AS signed_at, \
                extract(epoch FROM e.accepted_at)::bigint AS accepted_at, e.submitted_by::text AS submitted_by, \
                EXISTS (SELECT 1 FROM orb_evidence_review v WHERE v.org_id = e.org_id AND v.treasury_id = e.treasury_id \
                        AND v.evidence_id = e.id AND v.cleared_at IS NULL) AS under_review \
         FROM orb_evidence_record e WHERE e.org_id = $1::uuid AND e.treasury_id = $2::uuid AND e.id = $3::uuid",
    )
    .bind(org)
    .bind(treasury)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db(t))?
    .ok_or_else(|| ApiError::not_found(t))?;
    let bad = || ApiError::dependency_unavailable(t);
    Ok(Record {
        source: r.get("source_id"),
        key_id: r.get("key_id"),
        invoice: r.get("invoice_id"),
        document: r.get("document_id"),
        fields: serde_json::from_str(&r.get::<String, _>("fields")).map_err(|_| bad())?,
        digest: r.get("digest"),
        signature: unhex(&r.get::<String, _>("signature"))
            .and_then(|v| v.try_into().ok())
            .ok_or_else(bad)?,
        signed_at: r.get("signed_at"),
        accepted_at: r.get("accepted_at"),
        submitted_by: r.get("submitted_by"),
        under_review: r.get("under_review"),
    })
}

/// Independent votes per evidence id. Statements a revoked key signed at or after its revocation do
/// not vote. Operator names are folded so "Acme Ltd." and "acme ltd" are one operator.
async fn votes(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    ids: &[String],
    t: &str,
) -> Result<BTreeMap<String, (AttestorSet, Vec<Attestation>)>, ApiError> {
    let rows = sqlx::query(
        "SELECT x.evidence_id::text AS evidence_id, x.source_id::text || '/' || x.key_id AS key, s.operator, \
                s.correlation_group, x.digest \
         FROM (SELECT org_id, treasury_id, id AS evidence_id, source_id, key_id, digest, signed_at FROM orb_evidence_record \
               UNION ALL \
               SELECT org_id, treasury_id, evidence_id, source_id, key_id, digest, signed_at FROM orb_evidence_attestation) x \
         JOIN orb_evidence_key k ON k.org_id = x.org_id AND k.treasury_id = x.treasury_id \
              AND k.source_id = x.source_id AND k.key_id = x.key_id \
         JOIN orb_evidence_source s ON s.org_id = x.org_id AND s.treasury_id = x.treasury_id AND s.id = x.source_id \
         WHERE x.org_id = $1::uuid AND x.treasury_id = $2::uuid AND x.evidence_id = ANY($3::text[]::uuid[]) \
           AND (k.revoked_at IS NULL OR x.signed_at < k.revoked_at) ORDER BY s.row_no",
    )
    .bind(org)
    .bind(treasury)
    .bind(ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(db(t))?;
    let mut out: BTreeMap<String, (AttestorSet, Vec<Attestation>)> = BTreeMap::new();
    for r in rows {
        let (set, atts) = out.entry(r.get("evidence_id")).or_default();
        let key: String = r.get("key");
        let op = crate::b03::normalize_alias(&r.get::<String, _>("operator"));
        let group = crate::b03::normalize_alias(&r.get::<String, _>("correlation_group"));
        set.enroll(&key, &op);
        set.correlate(&op, &group);
        atts.push(Attestation {
            key_id: key,
            evidence_digest: parse_hex32(&r.get::<String, _>("digest"))
                .ok_or_else(|| ApiError::dependency_unavailable(t))?,
        });
    }
    Ok(out)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewAttestation {
    source_id: String,
    key_id: String,
    signed_at: String,
    signature: String,
}

/// Bytes an independent operator signs to attest a digest it verified itself.
pub(crate) fn attestation_message(treasury: &str, digest: &str, signed_at: u64) -> Vec<u8> {
    signed_message(
        b"orbitra/evidence-attest/v1",
        &[treasury, digest],
        signed_at,
    )
}

async fn attest(
    State(state): State<AppState>,
    Path((treasury, evidence)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<NewAttestation>(
        &state,
        &treasury,
        req,
        Permission::HumanWrite,
        "attestEvidence",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    let sig = parse_signature(&body.signature, t)?;
    let signed_at = parse_time(&body.signed_at, t)?;
    let mut tx = w.tx(&state, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let rec = load_record(&mut tx, &w.org, &treasury, &evidence, t).await?;
    let key = load_key(&mut tx, &w.org, &treasury, &body.source_id, &body.key_id, t).await?;
    let msg = attestation_message(&treasury, &rec.digest, signed_at);
    key.check(&evidence, &msg, &sig, signed_at, w.now)
        .map_err(|e| refused_signature(&e, t))?;
    let n = sqlx::query(
        "INSERT INTO orb_evidence_attestation (org_id, treasury_id, evidence_id, source_id, key_id, digest, signature, signed_at, accepted_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7, to_timestamp($8::double precision), to_timestamp($9::double precision)) \
         ON CONFLICT DO NOTHING",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&evidence)
    .bind(&body.source_id)
    .bind(&body.key_id)
    .bind(&rec.digest)
    .bind(hex_lower(&sig))
    .bind(signed_at as f64)
    .bind(w.now as f64)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?
    .rows_affected();
    if n == 0 {
        return Err(state_conflict(t));
    }
    let v = votes(
        &mut tx,
        &w.org,
        &treasury,
        std::slice::from_ref(&evidence),
        t,
    )
    .await?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"evidenceId": evidence, "digest": rec.digest,
        "independentVotes": count_votes(&v, &evidence, &rec.digest)});
    w.finish(
        &state,
        StatusCode::CREATED,
        "evidence.attested",
        &evidence,
        out,
        t,
    )
}

fn count_votes(
    v: &BTreeMap<String, (AttestorSet, Vec<Attestation>)>,
    id: &str,
    digest: &str,
) -> usize {
    match (v.get(id), parse_hex32(digest)) {
        (Some((set, atts)), Some(d)) => set.independent_votes(atts, &d),
        _ => 0,
    }
}

pub(crate) const PAGE: i64 = 50;

/// `cursor` is the row number to continue below. A missing cursor starts at the newest row.
fn cursor(q: &BTreeMap<String, String>, t: &str) -> Result<i64, ApiError> {
    q.get("cursor").map_or(Ok(i64::MAX), |c| {
        c.parse().map_err(|_| ApiError::invalid_request(t))
    })
}

fn page(items: Vec<(i64, Value)>, now: u64) -> Response {
    let next = if items.len() as i64 == PAGE {
        items.last().map(|(n, _)| n.to_string())
    } else {
        None
    };
    let items: Vec<Value> = items.into_iter().map(|(_, v)| v).collect();
    json_cached_response(
        StatusCode::OK,
        json!({"items": items, "next": next, "asOf": format_utc_rfc3339(now)}).to_string(),
    )
}

/// Status of each record without any field name or value. A grant-bound reader sees only granted ids.
async fn list_evidence(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    Query(q): Query<BTreeMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let r = begin_read(&state, &treasury, &headers, Permission::HumanAuditExport, t).await?;
    let before = cursor(&q, t)?;
    let mut tx = org_tx(backend(&state, t)?, &r.org, t).await?;
    let only: Option<Vec<String>> = if needs_grant(&mut tx, &r, &treasury, t).await? {
        let g = latest_grant(&mut tx, &r, &treasury, t).await?;
        Some(
            g.filter(|g| g.revoked_at.is_none() && r.now < g.expires_at)
                .map(|g| g.objects)
                .unwrap_or_default(),
        )
    } else {
        None
    };
    let rows = sqlx::query(
        "SELECT e.row_no, e.id::text AS id, e.source_id::text AS source_id, e.key_id, e.invoice_id::text AS invoice_id, \
                e.document_id IS NOT NULL AS has_document, e.digest, extract(epoch FROM e.signed_at)::bigint AS signed_at, \
                extract(epoch FROM e.accepted_at)::bigint AS accepted_at, extract(epoch FROM k.revoked_at)::bigint AS key_revoked_at, \
                (SELECT v.reason FROM orb_evidence_review v WHERE v.org_id = e.org_id AND v.treasury_id = e.treasury_id \
                 AND v.evidence_id = e.id AND v.cleared_at IS NULL) AS review_reason \
         FROM orb_evidence_record e JOIN orb_evidence_key k ON k.org_id = e.org_id AND k.treasury_id = e.treasury_id \
              AND k.source_id = e.source_id AND k.key_id = e.key_id \
         WHERE e.org_id = $1::uuid AND e.treasury_id = $2::uuid AND e.row_no < $3 \
           AND ($4::text[] IS NULL OR e.id = ANY($4::text[]::uuid[])) \
         ORDER BY e.row_no DESC LIMIT $5",
    )
    .bind(&r.org)
    .bind(&treasury)
    .bind(before)
    .bind(&only)
    .bind(PAGE)
    .fetch_all(&mut *tx)
    .await
    .map_err(db(t))?;
    let ids: Vec<String> = rows.iter().map(|e| e.get("id")).collect();
    let v = votes(&mut tx, &r.org, &treasury, &ids, t).await?;
    let items = rows
        .iter()
        .map(|e| {
            let (id, digest): (String, String) = (e.get("id"), e.get("digest"));
            let review: Option<String> = e.get("review_reason");
            (
                e.get("row_no"),
                json!({
                    "independentVotes": count_votes(&v, &id, &digest),
                    "id": id,
                    "sourceId": e.get::<String, _>("source_id"),
                    "keyId": e.get::<String, _>("key_id"),
                    "keyRevokedAt": iso_opt(e.get("key_revoked_at")),
                    "invoiceId": e.get::<Option<String>, _>("invoice_id"),
                    "hasDocument": e.get::<bool, _>("has_document"),
                    "digest": digest,
                    "status": if review.is_some() { "UNDER_REVIEW" } else { "ACCEPTED" },
                    "reviewReason": review,
                    "signedAt": iso(e.get("signed_at")),
                    "acceptedAt": iso(e.get("accepted_at")),
                }),
            )
        })
        .collect();
    Ok(page(items, r.now))
}

// ---- reviews, rules and obligations (EVD-04, EVD-07) --------------------------------------------

/// Queue evidence for human review and stop further credit on an obligation accepted on it. Nothing is
/// deleted and no booked credit changes.
async fn open_review(
    tx: &mut Tx,
    w: &Write,
    evidence: &str,
    reason: &str,
    t: &str,
) -> Result<bool, ApiError> {
    let opened = sqlx::query(
        "INSERT INTO orb_evidence_review (id, org_id, treasury_id, evidence_id, reason, opened_by, opened_at) \
         VALUES (gen_random_uuid(), $1::uuid, $2::uuid, $3::uuid, $4, $5::uuid, to_timestamp($6::double precision)) \
         ON CONFLICT DO NOTHING",
    )
    .bind(&w.org)
    .bind(&w.treasury)
    .bind(evidence)
    .bind(reason)
    .bind(&w.user)
    .bind(w.now as f64)
    .execute(&mut **tx)
    .await
    .map_err(db(t))?
    .rows_affected()
        == 1;
    for (invoice, _, mut book) in
        load_obligations(tx, &w.org, &w.treasury, None, Some(evidence), t).await?
    {
        book.evidence_revoked(&invoice, reason)
            .map_err(|_| state_conflict(t))?;
        store_review(tx, w, &invoice, &book, t).await?;
    }
    Ok(opened)
}

/// Obligation rows by invoice, or by the evidence they were accepted on, each as a one-entry book.
async fn load_obligations(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    invoice: Option<&str>,
    evidence: Option<&str>,
    t: &str,
) -> Result<Vec<(String, i32, ObligationBook)>, ApiError> {
    Ok(sqlx::query(
        "SELECT o.invoice_id::text AS invoice_id, o.pinned_revision, o.accepted_under, o.review, r.threshold \
         FROM orb_obligation_evidence o JOIN orb_evidence_rule r ON r.org_id = o.org_id \
              AND r.treasury_id = o.treasury_id AND r.revision = o.pinned_revision \
         WHERE o.org_id = $1::uuid AND o.treasury_id = $2::uuid \
           AND ($3::uuid IS NULL OR o.invoice_id = $3::uuid) AND ($4::uuid IS NULL OR o.accepted_evidence = $4::uuid)",
    )
    .bind(org)
    .bind(treasury)
    .bind(invoice)
    .bind(evidence)
    .fetch_all(&mut **tx)
    .await
    .map_err(db(t))?
    .iter()
    .map(|r| {
        let id: String = r.get("invoice_id");
        let mut book = ObligationBook::default();
        book.items.insert(
            id.clone(),
            Obligation {
                rule_id: "acceptance".to_owned(),
                pinned_revision: r.get::<i32, _>("pinned_revision").unsigned_abs(),
                accepted_under: r
                    .get::<Option<i32>, _>("accepted_under")
                    .map(i32::unsigned_abs),
                review: match r.get::<String, _>("review").as_str() {
                    "NONE" => ReviewState::None,
                    "CLEARED" => ReviewState::Cleared,
                    _ => ReviewState::Open,
                },
                credited: 0,
            },
        );
        (id, r.get("threshold"), book)
    })
    .collect())
}

async fn store_review(
    tx: &mut Tx,
    w: &Write,
    invoice: &str,
    book: &ObligationBook,
    t: &str,
) -> Result<(), ApiError> {
    let review = match book.get(invoice).map(|o| o.review) {
        Some(ReviewState::None) => "NONE",
        Some(ReviewState::Cleared) => "CLEARED",
        _ => "OPEN",
    };
    sqlx::query(
        "UPDATE orb_obligation_evidence SET review = $4 \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND invoice_id = $3::uuid",
    )
    .bind(&w.org)
    .bind(&w.treasury)
    .bind(invoice)
    .bind(review)
    .execute(&mut **tx)
    .await
    .map(|_| ())
    .map_err(db(t))
}

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum ReviewAction {
    Open,
    Clear,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewInput {
    action: ReviewAction,
    reason: String,
}

/// A human disputes evidence or, after looking at it, clears the review. The submitter cannot clear.
async fn review_evidence(
    State(state): State<AppState>,
    Path((treasury, evidence)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<ReviewInput>(
        &state,
        &treasury,
        req,
        Permission::Reviewer,
        "reviewEvidence",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    if !text_ok(&body.reason, 200) {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = w.tx(&state, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let rec = load_record(&mut tx, &w.org, &treasury, &evidence, t).await?;
    let (status, kind) = match body.action {
        ReviewAction::Open => {
            if !open_review(&mut tx, &w, &evidence, &body.reason, t).await? {
                return Err(state_conflict(t));
            }
            ("UNDER_REVIEW", "evidence.review.opened")
        }
        ReviewAction::Clear => {
            if !rec.under_review {
                return Err(state_conflict(t));
            }
            if rec.submitted_by == w.user {
                return Err(ApiError::duty_conflict(t));
            }
            sqlx::query(
                "UPDATE orb_evidence_review SET cleared_by = $4::uuid, cleared_at = to_timestamp($5::double precision), clear_reason = $6 \
                 WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND evidence_id = $3::uuid AND cleared_at IS NULL",
            )
            .bind(&w.org)
            .bind(&treasury)
            .bind(&evidence)
            .bind(&w.user)
            .bind(w.now as f64)
            .bind(&body.reason)
            .execute(&mut *tx)
            .await
            .map_err(db(t))?;
            for (invoice, _, mut book) in
                load_obligations(&mut tx, &w.org, &treasury, None, Some(&evidence), t).await?
            {
                book.resolve_review(&invoice, &w.user, true)
                    .map_err(|_| state_conflict(t))?;
                store_review(&mut tx, &w, &invoice, &book, t).await?;
            }
            ("ACCEPTED", "evidence.review.cleared")
        }
    };
    tx.commit().await.map_err(db(t))?;
    let out = json!({"evidenceId": evidence, "status": status});
    w.finish(&state, StatusCode::OK, kind, &evidence, out, t)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewRule {
    /// The revision this one replaces; 0 for the first rule.
    revision: i32,
    threshold: i32,
}

/// Publish the next acceptance rule. Invoices created from now on pin it; earlier ones keep theirs.
async fn publish_rule(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<NewRule>(
        &state,
        &treasury,
        req,
        Permission::Admin,
        "publishEvidenceRule",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    if !(2..=10).contains(&body.threshold) {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = w.tx(&state, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let current: i32 = sqlx::query_scalar(
        "SELECT coalesce(max(revision), 0) FROM orb_evidence_rule WHERE org_id = $1::uuid AND treasury_id = $2::uuid",
    )
    .bind(&w.org)
    .bind(&treasury)
    .fetch_one(&mut *tx)
    .await
    .map_err(db(t))?;
    if body.revision != current {
        return Err(state_conflict(t));
    }
    let next = current.checked_add(1).ok_or_else(|| state_conflict(t))?;
    sqlx::query(
        "INSERT INTO orb_evidence_rule (org_id, treasury_id, revision, threshold, created_by, created_at) \
         VALUES ($1::uuid, $2::uuid, $3, $4, $5::uuid, to_timestamp($6::double precision))",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(next)
    .bind(body.threshold)
    .bind(&w.user)
    .bind(w.now as f64)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"revision": next, "threshold": body.threshold});
    w.finish(
        &state,
        StatusCode::CREATED,
        "evidence.rule.published",
        &next.to_string(),
        out,
        t,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct AcceptInput {
    evidence_id: String,
}

fn incomplete(msg: &str, t: &str) -> ApiError {
    conflict(
        ErrorCode::EvidenceIncomplete,
        msg,
        "Review the evidence for this invoice.",
        t,
    )
}

/// A reviewer accepts evidence for an invoice under the rule revision pinned when it was created. This
/// moves no money: it only lets a later finance decision proceed.
async fn accept_for_invoice(
    State(state): State<AppState>,
    Path((treasury, invoice)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<AcceptInput>(
        &state,
        &treasury,
        req,
        Permission::Reviewer,
        "acceptInvoiceEvidence",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    if !is_valid_uuid_v4(&invoice) {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = w.tx(&state, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let (_, threshold, mut book) =
        load_obligations(&mut tx, &w.org, &treasury, Some(&invoice), None, t)
            .await?
            .pop()
            .ok_or_else(|| ApiError::not_found(t))?;
    let rec = load_record(&mut tx, &w.org, &treasury, &body.evidence_id, t).await?;
    if rec.invoice.as_deref() != Some(invoice.as_str()) {
        return Err(state_conflict(t));
    }
    if rec.submitted_by == w.user {
        return Err(ApiError::duty_conflict(t));
    }
    if rec.under_review {
        return Err(incomplete("The evidence is under review.", t));
    }
    let v = votes(
        &mut tx,
        &w.org,
        &treasury,
        std::slice::from_ref(&body.evidence_id),
        t,
    )
    .await?;
    let digest = parse_hex32(&rec.digest).ok_or_else(|| ApiError::dependency_unavailable(t))?;
    let enough = v.get(&body.evidence_id).is_some_and(|(set, atts)| {
        set.meets_threshold(atts, &digest, usize::try_from(threshold).unwrap_or(0))
    });
    if !enough {
        return Err(incomplete(
            "Not enough independent operators attested this evidence.",
            t,
        ));
    }
    let o = book
        .get(&invoice)
        .cloned()
        .ok_or_else(|| state_conflict(t))?;
    if o.review == ReviewState::Open {
        // Sound evidence replaces the contested one; the reviewer's acceptance resolves the review.
        book.resolve_review(&invoice, &w.user, true)
            .map_err(|_| state_conflict(t))?;
    } else if o.accepted_under.is_some() {
        return Err(state_conflict(t));
    }
    let revision = book.accept(&invoice).map_err(|_| state_conflict(t))?;
    sqlx::query(
        "UPDATE orb_obligation_evidence SET accepted_under = $4, accepted_evidence = $5::uuid, accepted_by = $6::uuid \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND invoice_id = $3::uuid",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&invoice)
    .bind(i32::try_from(revision).map_err(|_| state_conflict(t))?)
    .bind(&body.evidence_id)
    .bind(&w.user)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    store_review(&mut tx, &w, &invoice, &book, t).await?;
    tx.commit().await.map_err(db(t))?;
    let out =
        json!({"invoiceId": invoice, "evidenceId": body.evidence_id, "acceptedUnder": revision});
    w.finish(
        &state,
        StatusCode::OK,
        "evidence.obligation.accepted",
        &invoice,
        out,
        t,
    )
}

/// Gate in front of a finance ACCEPT: an invoice that pinned an evidence rule needs accepted evidence
/// and no open review. An invoice without a pinned rule is not affected.
pub async fn check_credit(
    backend: &BackendState,
    org: &str,
    treasury: &str,
    invoice: &str,
    t: &str,
) -> Result<(), ApiError> {
    if backend.pg.is_none() {
        // No durable store: no rule can have been published, so none is pinned.
        return Ok(());
    }
    let mut tx = org_tx(backend, org, t).await?;
    let row = load_obligations(&mut tx, org, treasury, Some(invoice), None, t)
        .await?
        .pop();
    tx.commit().await.map_err(db(t))?;
    let Some((id, _, mut book)) = row else {
        return Ok(());
    };
    book.credit(&id, 0).map_err(|e| match e {
        ObligationError::ReviewOpen => incomplete("The accepted evidence is under review.", t),
        _ => incomplete("No evidence was accepted for this invoice.", t),
    })
}

// ---- stable external payment id (EVD-06) --------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmDigest {
    digest: String,
}

/// Record that this evidence reports one external payment. The same payment id through two provider
/// versions is one row; a different amount or asset disputes it and sends this evidence to review.
async fn consume_payment(
    State(state): State<AppState>,
    Path((treasury, evidence)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<ConfirmDigest>(
        &state,
        &treasury,
        req,
        Permission::Reviewer,
        "consumeEvidencePayment",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    let b = backend(&state, t)?;
    let mut tx = org_tx(b, &w.org, t).await?;
    let rec = load_record(&mut tx, &w.org, &treasury, &evidence, t).await?;
    let key = load_key(&mut tx, &w.org, &treasury, &rec.source, &rec.key_id, t).await?;
    tx.commit().await.map_err(db(t))?;
    if !is_valid_hash(&body.digest) || body.digest != rec.digest {
        return Err(state_conflict(t));
    }
    if rec.under_review {
        return Err(incomplete("The evidence is under review.", t));
    }
    let reg = key.registry().map_err(|e| refused_signature(&e, t))?;
    let canonical = |want: &str| {
        rec.fields
            .iter()
            .find(|f| reg.map_field(&rec.source, &f.name) == Ok(want))
            .map(|f| f.value.as_str())
    };
    let (Some(payment), Some(asset), Some(amount), Some(version)) = (
        canonical("paymentId"),
        canonical("asset"),
        canonical("amount"),
        canonical("providerVersion"),
    ) else {
        return Err(incomplete("The evidence does not report a payment.", t));
    };
    if payment.len() > 128 || !parse_canonical_amount(amount).is_ok_and(|a| a > 0) {
        return Err(ApiError::invalid_amount(t));
    }
    let pg =
        b.pg.as_ref()
            .ok_or_else(|| ApiError::dependency_unavailable(t))?;
    let outcome = pg
        .consume_payment(
            &w.org,
            payment,
            asset,
            amount,
            version,
            w.claim(&state).as_ref(),
        )
        .await
        .map_err(|e| claim_error(&e, t))?;
    let outcome = match outcome {
        crate::pg::PaymentOutcome::Consumed => "CONSUMED",
        crate::pg::PaymentOutcome::Duplicate => "DUPLICATE",
        crate::pg::PaymentOutcome::Disputed => {
            let mut tx = w.tx(&state, t).await?;
            lock_treasury(&mut tx, &treasury, t).await?;
            open_review(&mut tx, &w, &evidence, "PAYMENT_AMOUNT_CONFLICT", t).await?;
            tx.commit().await.map_err(db(t))?;
            "DISPUTED"
        }
    };
    let out = json!({"evidenceId": evidence, "outcome": outcome});
    w.finish(
        &state,
        StatusCode::OK,
        "evidence.payment.consumed",
        &evidence,
        out,
        t,
    )
}

// ---- access grants, disclosure and access log (EVD-08, EVD-12) ----------------------------------

/// Name a grant must carry to download the attached file.
const DOCUMENT_FIELD: &str = "document";

struct StoredGrant {
    objects: Vec<String>,
    fields: Vec<String>,
    expires_at: u64,
    revoked_at: Option<u64>,
}

/// Admins and operators read directly, unless they are narrowed to a read-only view of this treasury.
/// Everyone else needs a grant. Read from the database so a narrowing on another instance counts now.
async fn needs_grant(tx: &mut Tx, r: &Reader, treasury: &str, t: &str) -> Result<bool, ApiError> {
    if !role_permits(&r.role, Permission::HumanWrite) {
        return Ok(true);
    }
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM orb_treasury_member WHERE org_id = $1::uuid AND treasury_id = $2::uuid \
         AND user_id = $3::uuid AND revoked_at IS NULL)",
    )
    .bind(&r.org)
    .bind(treasury)
    .bind(&r.user)
    .fetch_one(&mut **tx)
    .await
    .map_err(db(t))
}

async fn latest_grant(
    tx: &mut Tx,
    r: &Reader,
    treasury: &str,
    t: &str,
) -> Result<Option<StoredGrant>, ApiError> {
    Ok(sqlx::query(
        "SELECT evidence_ids::text[] AS objects, fields, extract(epoch FROM expires_at)::bigint AS expires_at, \
                extract(epoch FROM revoked_at)::bigint AS revoked_at \
         FROM orb_evidence_grant WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND user_id = $3::uuid \
         ORDER BY row_no DESC LIMIT 1",
    )
    .bind(&r.org)
    .bind(treasury)
    .bind(&r.user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db(t))?
    .map(|g| StoredGrant {
        objects: g.get("objects"),
        fields: g.get("fields"),
        expires_at: u64::try_from(g.get::<i64, _>("expires_at")).unwrap_or(0),
        revoked_at: g
            .get::<Option<i64>, _>("revoked_at")
            .map(|v| u64::try_from(v).unwrap_or(0)),
    }))
}

/// The only way private evidence leaves the store: check this object for this reader, write the log
/// row, commit, and only then hand the record out. A refusal is logged as faithfully as a read.
async fn gate(
    state: &AppState,
    r: &Reader,
    treasury: &str,
    evidence: &str,
    fields: &[String],
    t: &str,
) -> Result<(Record, StoredKey), ApiError> {
    let mut tx = org_tx(backend(state, t)?, &r.org, t).await?;
    let rec = load_record(&mut tx, &r.org, treasury, evidence, t).await?;
    let key = load_key(&mut tx, &r.org, treasury, &rec.source, &rec.key_id, t).await?;
    let verdict = if needs_grant(&mut tx, r, treasury, t).await? {
        let mut access = AuditorAccess::default();
        let grant = latest_grant(&mut tx, r, treasury, t).await?;
        if let Some(g) = &grant {
            let objects: Vec<&str> = g.objects.iter().map(String::as_str).collect();
            access.grant(&r.user, &objects, g.expires_at);
            if let Some(at) = g.revoked_at {
                access.revoke(&r.user, at);
            }
        }
        access
            .read(&r.user, evidence, r.now)
            .map(|_| ())
            .and_then(|()| {
                let allowed = grant.is_some_and(|g| fields.iter().all(|f| g.fields.contains(f)));
                allowed.then_some(()).ok_or(AccessRefusal::OutOfScope)
            })
    } else {
        Ok(())
    };
    let outcome = match verdict {
        Ok(()) => "ALLOWED",
        Err(AccessRefusal::NoGrant) => "NO_GRANT",
        Err(AccessRefusal::OutOfScope) => "OUT_OF_SCOPE",
        Err(AccessRefusal::Expired) => "EXPIRED",
        Err(AccessRefusal::Revoked) => "REVOKED",
    };
    sqlx::query(
        "INSERT INTO orb_evidence_access (id, org_id, treasury_id, evidence_id, user_id, fields, outcome, at) \
         VALUES (gen_random_uuid(), $1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, to_timestamp($7::double precision))",
    )
    .bind(&r.org)
    .bind(treasury)
    .bind(evidence)
    .bind(&r.user)
    .bind(fields)
    .bind(outcome)
    .bind(r.now as f64)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    if verdict.is_err() {
        return Err(ApiError::forbidden(t));
    }
    Ok((rec, key))
}

/// Selected fields with their salts, commitments for the rest, and the source's signature. A recipient
/// can verify the named fields offline; it learns nothing about the hidden ones but their number.
async fn disclose_evidence(
    State(state): State<AppState>,
    Path((treasury, evidence)): Path<(String, String)>,
    Query(q): Query<BTreeMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let r = begin_read(&state, &treasury, &headers, Permission::HumanAuditExport, t).await?;
    let want: Vec<String> = q
        .get("fields")
        .map(|f| f.split(',').map(str::to_owned).collect())
        .unwrap_or_default();
    if want.is_empty() || want.len() > MAX_FIELDS || want.iter().any(|f| !text_ok(f, 64)) {
        return Err(ApiError::invalid_request(t));
    }
    let (rec, key) = gate(&state, &r, &treasury, &evidence, &want, t).await?;
    if want
        .iter()
        .any(|n| !rec.fields.iter().any(|f| f.name == *n))
    {
        return Err(ApiError::invalid_request(t));
    }
    let names: Vec<&str> = want.iter().map(String::as_str).collect();
    let d = to_signed(&rec.fields, rec.signature)
        .ok_or_else(|| ApiError::dependency_unavailable(t))?
        .disclose(&names);
    // A stored row that no longer matches its signature must not be presented as verifiable.
    let v = d
        .verify(&key.key)
        .map_err(|_| ApiError::dependency_unavailable(t))?;
    let revealed: Vec<Value> = d
        .revealed
        .iter()
        .map(|(n, v, s)| json!({"name": n, "value": v, "salt": hex_lower(s)}))
        .collect();
    let hidden: Vec<String> = d.hidden.iter().map(hex_prefixed).collect();
    Ok(json_cached_response(
        StatusCode::OK,
        json!({
            "evidenceId": evidence,
            "digest": rec.digest,
            "status": if rec.under_review { "UNDER_REVIEW" } else { "ACCEPTED" },
            "revealed": revealed,
            "hiddenCommitments": hidden,
            "hiddenUnverified": v.hidden_unverified,
            "signature": format!("0x{}", hex_lower(&d.signature)),
            "provenance": {
                "sourceId": rec.source,
                "keyId": rec.key_id,
                "publicKey": key.public_key,
                "keyRevokedAt": key.revoked_at.map(format_utc_rfc3339),
                "signedAt": iso(rec.signed_at),
                "acceptedAt": iso(rec.accepted_at),
            },
            "notice": COPY_NOTICE,
        })
        .to_string(),
    ))
}

async fn download_document(
    State(state): State<AppState>,
    Path((treasury, evidence)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let r = begin_read(&state, &treasury, &headers, Permission::HumanAuditExport, t).await?;
    let want = [DOCUMENT_FIELD.to_owned()];
    let (rec, _) = gate(&state, &r, &treasury, &evidence, &want, t).await?;
    let file = rec.document.ok_or_else(|| ApiError::not_found(t))?;
    let bytes = backend(&state, t)?
        .pg
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(t))?
        .load_file_content(&r.org, &file)
        .await
        .map_err(|_| ApiError::dependency_unavailable(t))?
        .ok_or_else(|| ApiError::not_found(t))?;
    let signed = rec
        .fields
        .iter()
        .find(|f| f.name == "documentDigest")
        .map(|f| f.value.clone());
    if signed != Some(hex_prefixed(&crate::auth::sha256(&bytes))) {
        return Err(ApiError::dependency_unavailable(t));
    }
    let mut resp = Response::new(axum::body::Body::from(bytes));
    let h = resp.headers_mut();
    crate::auth::apply_private_headers(h);
    for (k, v) in [
        (header::CONTENT_TYPE, "application/pdf"),
        (
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"evidence.pdf\"",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; sandbox",
        ),
    ] {
        h.insert(k, HeaderValue::from_static(v));
    }
    h.insert("x-orbitra-notice", HeaderValue::from_static(COPY_NOTICE));
    Ok(resp)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewGrant {
    user_id: String,
    evidence_ids: Vec<String>,
    fields: Vec<String>,
    expires_at: String,
}

/// Grant one member read of the named evidence and fields until `expiresAt`. It replaces that member's
/// earlier grant, which stays on record as revoked.
async fn create_grant(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<NewGrant>(
        &state,
        &treasury,
        req,
        Permission::Admin,
        "grantEvidenceAccess",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    let expires = parse_time(&body.expires_at, t)?;
    let ids: BTreeSet<String> = body.evidence_ids.iter().cloned().collect();
    if expires <= w.now
        || !(1..=50).contains(&ids.len())
        || ids.iter().any(|i| !is_valid_uuid_v4(i))
        || !(1..=MAX_FIELDS).contains(&body.fields.len())
        || body.fields.iter().any(|f| !text_ok(f, 64))
    {
        return Err(ApiError::invalid_request(t));
    }
    let member = state
        .auth
        .list_org_users(&w.org)
        .into_iter()
        .find(|u| u.id == body.user_id && u.enabled)
        .ok_or_else(|| ApiError::not_found(t))?;
    if !role_permits(&member.role, Permission::HumanAuditExport) {
        return Err(ApiError::invalid_request(t));
    }
    let ids: Vec<String> = ids.into_iter().collect();
    let mut tx = w.tx(&state, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let known: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM orb_evidence_record WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = ANY($3::text[]::uuid[])",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&ids)
    .fetch_one(&mut *tx)
    .await
    .map_err(db(t))?;
    if usize::try_from(known) != Ok(ids.len()) {
        return Err(ApiError::not_found(t));
    }
    revoke_grants(&mut tx, &w, "user_id", &body.user_id, t).await?;
    let id = state.auth.new_uuid();
    sqlx::query(
        "INSERT INTO orb_evidence_grant (id, org_id, treasury_id, user_id, evidence_ids, fields, granted_by, created_at, expires_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::text[]::uuid[], $6, $7::uuid, to_timestamp($8::double precision), to_timestamp($9::double precision))",
    )
    .bind(&id)
    .bind(&w.org)
    .bind(&treasury)
    .bind(&body.user_id)
    .bind(&ids)
    .bind(&body.fields)
    .bind(&w.user)
    .bind(w.now as f64)
    .bind(expires as f64)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"id": id, "userId": body.user_id, "evidenceIds": ids, "fields": body.fields,
        "expiresAt": body.expires_at, "revokedAt": Value::Null, "notice": COPY_NOTICE});
    w.finish(
        &state,
        StatusCode::CREATED,
        "evidence.access.granted",
        &id,
        out,
        t,
    )
}

/// `column` is one of two constants in this file, never input.
async fn revoke_grants(
    tx: &mut Tx,
    w: &Write,
    column: &'static str,
    value: &str,
    t: &str,
) -> Result<(), ApiError> {
    // `column` is one of the two literals above, never input.
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE orb_evidence_grant SET revoked_at = to_timestamp($4::double precision), revoked_by = $5::uuid \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND {column} = $3::uuid AND revoked_at IS NULL"
    )))
    .bind(&w.org)
    .bind(&w.treasury)
    .bind(value)
    .bind(w.now as f64)
    .bind(&w.user)
    .execute(&mut **tx)
    .await
    .map(|_| ())
    .map_err(db(t))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevokeGrant {
    reason: String,
}

async fn revoke_grant(
    State(state): State<AppState>,
    Path((treasury, grant)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = match begin::<RevokeGrant>(
        &state,
        &treasury,
        req,
        Permission::Admin,
        "revokeEvidenceAccess",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    if !is_valid_uuid_v4(&grant) || !text_ok(&body.reason, 200) {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = w.tx(&state, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    revoke_grants(&mut tx, &w, "id", &grant, t).await?;
    let at: Option<i64> = sqlx::query_scalar(
        "SELECT extract(epoch FROM revoked_at)::bigint FROM orb_evidence_grant \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&grant)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db(t))?;
    let at = at.ok_or_else(|| ApiError::not_found(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"id": grant, "revokedAt": iso(at), "notice": COPY_NOTICE});
    w.finish(
        &state,
        StatusCode::OK,
        "evidence.access.revoked",
        &grant,
        out,
        t,
    )
}

async fn list_grants(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    Query(q): Query<BTreeMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let r = begin_read(&state, &treasury, &headers, Permission::Admin, t).await?;
    let before = cursor(&q, t)?;
    let mut tx = org_tx(backend(&state, t)?, &r.org, t).await?;
    let items = sqlx::query(
        "SELECT row_no, id::text AS id, user_id::text AS user_id, evidence_ids::text[] AS ids, fields, \
                extract(epoch FROM created_at)::bigint AS created_at, extract(epoch FROM expires_at)::bigint AS expires_at, \
                extract(epoch FROM revoked_at)::bigint AS revoked_at \
         FROM orb_evidence_grant WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND row_no < $3 \
         ORDER BY row_no DESC LIMIT $4",
    )
    .bind(&r.org)
    .bind(&treasury)
    .bind(before)
    .bind(PAGE)
    .fetch_all(&mut *tx)
    .await
    .map_err(db(t))?
    .iter()
    .map(|g| {
        (
            g.get("row_no"),
            json!({
                "id": g.get::<String, _>("id"),
                "userId": g.get::<String, _>("user_id"),
                "evidenceIds": g.get::<Vec<String>, _>("ids"),
                "fields": g.get::<Vec<String>, _>("fields"),
                "createdAt": iso(g.get("created_at")),
                "expiresAt": iso(g.get("expires_at")),
                "revokedAt": iso_opt(g.get("revoked_at")),
            }),
        )
    })
    .collect();
    Ok(page(items, r.now))
}

async fn access_log(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    Query(q): Query<BTreeMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let r = begin_read(&state, &treasury, &headers, Permission::Admin, t).await?;
    let before = cursor(&q, t)?;
    let mut tx = org_tx(backend(&state, t)?, &r.org, t).await?;
    let items = sqlx::query(
        "SELECT row_no, evidence_id::text AS evidence_id, user_id::text AS user_id, fields, outcome, \
                extract(epoch FROM at)::bigint AS at \
         FROM orb_evidence_access WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND row_no < $3 \
         ORDER BY row_no DESC LIMIT $4",
    )
    .bind(&r.org)
    .bind(&treasury)
    .bind(before)
    .bind(PAGE)
    .fetch_all(&mut *tx)
    .await
    .map_err(db(t))?
    .iter()
    .map(|a| {
        (
            a.get("row_no"),
            json!({
                "evidenceId": a.get::<String, _>("evidence_id"),
                "userId": a.get::<String, _>("user_id"),
                "fields": a.get::<Vec<String>, _>("fields"),
                "outcome": a.get::<String, _>("outcome"),
                "at": iso(a.get("at")),
            }),
        )
    })
    .collect();
    Ok(page(items, r.now))
}

/// Counts for the treasury risk view.
pub(crate) async fn status_summary(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    t: &str,
) -> Result<Value, ApiError> {
    let r = sqlx::query(
        "SELECT (SELECT count(*) FROM orb_evidence_source WHERE org_id = $1::uuid AND treasury_id = $2::uuid) AS sources, \
           (SELECT count(*) FROM orb_evidence_key WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND revoked_at IS NOT NULL) AS revoked_keys, \
           (SELECT count(*) FROM orb_evidence_record WHERE org_id = $1::uuid AND treasury_id = $2::uuid) AS records, \
           (SELECT count(*) FROM orb_evidence_review WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND cleared_at IS NULL) AS open_reviews, \
           (SELECT count(*) FROM orb_obligation_evidence WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND review = 'OPEN') AS blocked_obligations, \
           (SELECT max(revision) FROM orb_evidence_rule WHERE org_id = $1::uuid AND treasury_id = $2::uuid) AS rule_revision, \
           (SELECT extract(epoch FROM max(accepted_at))::bigint FROM orb_evidence_record WHERE org_id = $1::uuid AND treasury_id = $2::uuid) AS latest",
    )
    .bind(org)
    .bind(treasury)
    .fetch_one(&mut **tx)
    .await
    .map_err(db(t))?;
    Ok(json!({
        "sources": r.get::<i64, _>("sources"),
        "revokedKeys": r.get::<i64, _>("revoked_keys"),
        "records": r.get::<i64, _>("records"),
        "openReviews": r.get::<i64, _>("open_reviews"),
        "obligationsUnderReview": r.get::<i64, _>("blocked_obligations"),
        "ruleRevision": r.get::<Option<i32>, _>("rule_revision"),
        "latestAcceptedAt": iso_opt(r.get("latest")),
    }))
}

pub fn routes() -> Router<AppState> {
    const T: &str = "/api/v1/treasuries/{treasuryId}";
    let p = |s: &str| format!("{T}{s}");
    Router::new()
        .route(
            &p("/evidence/sources"),
            get(list_sources).post(create_source),
        )
        .route(&p("/evidence/sources/{sourceId}/keys"), post(create_key))
        .route(
            &p("/evidence/sources/{sourceId}/keys/{keyId}/revoke"),
            post(revoke_key),
        )
        .route(&p("/evidence/rules"), post(publish_rule))
        .route(&p("/evidence"), get(list_evidence).post(submit_evidence))
        .route(&p("/evidence/{evidenceId}/attestations"), post(attest))
        .route(&p("/evidence/{evidenceId}/reviews"), post(review_evidence))
        .route(&p("/evidence/{evidenceId}/payment"), post(consume_payment))
        .route(
            &p("/evidence/{evidenceId}/disclosure"),
            get(disclose_evidence),
        )
        .route(
            &p("/evidence/{evidenceId}/document"),
            get(download_document),
        )
        .route(
            &p("/invoices/{invoiceId}/evidence-acceptance"),
            post(accept_for_invoice),
        )
        .route(&p("/evidence/grants"), get(list_grants).post(create_grant))
        .route(&p("/evidence/grants/{grantId}/revoke"), post(revoke_grant))
        .route(&p("/evidence/access-log"), get(access_log))
}
