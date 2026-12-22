//! R4 evidence rules (T-EVD04..12). Decision library over typed inputs, tested locally; not yet
//! called from an API handler. Fail closed: unknown source, key or scope is refused.
#![allow(dead_code)]

use ed25519_dalek::{Signature, VerifyingKey};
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
    "Revocation stops further reads. Copies already downloaded cannot be recalled or deleted by Orbitra.";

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
