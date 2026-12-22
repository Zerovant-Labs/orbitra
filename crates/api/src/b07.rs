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

    pub fn register_key(&mut self, source: &str, key_id: &str, key: VerifyingKey, valid_from: u64) -> Result<(), RegistryError> {
        if !self.field_maps.contains_key(source) {
            return Err(RegistryError::UnknownSource);
        }
        self.keys
            .entry((source.to_owned(), key_id.to_owned()))
            .or_insert(KeyRecord { key, valid_from, revoked_at: None });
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
    pub fn accept(&mut self, evidence_id: &str, source: &str, key_id: &str, msg: &[u8], sig: &[u8; 64], signed_at: u64, now: u64) -> Result<(), RegistryError> {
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
    pub fn revoke(&mut self, source: &str, key_id: &str, t: u64) -> Result<Vec<String>, RegistryError> {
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
        self.key_operator.insert(key_id.to_owned(), operator.to_owned());
    }

    pub fn correlate(&mut self, operator: &str, group: &str) {
        self.operator_group.insert(operator.to_owned(), group.to_owned());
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

    pub fn meets_threshold(&self, atts: &[Attestation], digest: &[u8; 32], threshold: usize) -> bool {
        threshold >= 2 && self.independent_votes(atts, digest) >= threshold
    }
}
