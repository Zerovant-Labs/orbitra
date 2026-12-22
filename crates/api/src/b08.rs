//! R4 invoice controls (T-B2B06..10, 13, 14). Pure rules over typed inputs, tested locally; not yet
//! called from an API handler and not persisted (B08-service does both). Fail closed: a missing
//! signature, decision, proof or time holds payment.
#![allow(dead_code)]

use ed25519_dalek::{Signature, VerifyingKey};

/// SHA-256 over a domain and length-prefixed fields, so two different field lists never share bytes.
pub fn digest(domain: &str, fields: &[&[u8]]) -> [u8; 32] {
    let mut m = domain.as_bytes().to_vec();
    m.push(0);
    for f in fields {
        m.extend_from_slice(&(f.len() as u64).to_be_bytes());
        m.extend_from_slice(f);
    }
    crate::auth::sha256(&m)
}

pub(crate) fn signed_by(key: &VerifyingKey, msg: &[u8; 32], sig: &[u8; 64]) -> bool {
    key.verify_strict(msg, &Signature::from_bytes(sig)).is_ok()
}

// ---- B2B-06: supplier decision on exact order terms ---------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub sku: String,
    pub quantity: u128,
    /// Smallest units of the document currency.
    pub unit_price: u128,
}

fn push_lines(out: &mut Vec<Vec<u8>>, lines: &[Line]) {
    out.push((lines.len() as u64).to_be_bytes().to_vec());
    for l in lines {
        out.push(l.sku.as_bytes().to_vec());
        out.push(l.quantity.to_be_bytes().to_vec());
        out.push(l.unit_price.to_be_bytes().to_vec());
    }
}

fn digest_owned(domain: &str, fields: &[Vec<u8>]) -> [u8; 32] {
    digest(
        domain,
        &fields.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderTerms {
    pub org_id: String,
    pub order_id: String,
    pub supplier_id: String,
    pub revision: u32,
    pub currency: String,
    pub lines: Vec<Line>,
    pub destination: String,
    pub deliver_by: u64,
}

impl OrderTerms {
    /// Binds every term, including the revision. Any edit gives a different digest.
    pub fn digest(&self) -> [u8; 32] {
        let mut f: Vec<Vec<u8>> = [
            &self.org_id,
            &self.order_id,
            &self.supplier_id,
            &self.currency,
            &self.destination,
        ]
        .iter()
        .map(|s| s.as_bytes().to_vec())
        .collect();
        f.push(self.revision.to_be_bytes().to_vec());
        f.push(self.deliver_by.to_be_bytes().to_vec());
        push_lines(&mut f, &self.lines);
        digest_owned("orbitra/order-terms/v1", &f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Accept,
    Reject,
}

/// What the supplier signs. The terms digest already binds organization, order and revision.
pub fn decision_message(terms: &[u8; 32], verdict: Verdict, signed_at: u64) -> [u8; 32] {
    let v: &[u8] = match verdict {
        Verdict::Accept => b"ACCEPT",
        Verdict::Reject => b"REJECT",
    };
    digest(
        "orbitra/order-decision/v1",
        &[terms, v, &signed_at.to_be_bytes()],
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierDecision {
    pub terms_digest: [u8; 32],
    pub verdict: Verdict,
    pub signed_at: u64,
    pub signature: [u8; 64],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderError {
    /// The signature covers an older or different revision of the terms.
    StaleTerms,
    BadSignature,
    SignedInFuture,
    /// This revision already has the opposite decision. New terms need a new revision.
    AlreadyDecided,
    /// The amendment is not exactly the next revision of the same order and supplier.
    BadRevision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderGate {
    AwaitingSupplier,
    RejectedBySupplier,
    Accepted,
}

#[derive(Debug, Clone)]
pub struct Order {
    terms: OrderTerms,
    supplier_key: VerifyingKey,
    decision: Option<SupplierDecision>,
    /// Append-only: superseded terms with the decision they had.
    pub history: Vec<(OrderTerms, Option<SupplierDecision>)>,
}

impl Order {
    pub fn new(terms: OrderTerms, supplier_key: VerifyingKey) -> Self {
        Self {
            terms,
            supplier_key,
            decision: None,
            history: Vec::new(),
        }
    }

    pub fn terms(&self) -> &OrderTerms {
        &self.terms
    }

    /// Replace the terms. The previous decision moves to history, so the supplier must decide again.
    pub fn amend(&mut self, next: OrderTerms) -> Result<(), OrderError> {
        let cur = &self.terms;
        if cur.revision.checked_add(1) != Some(next.revision)
            || (&cur.org_id, &cur.order_id, &cur.supplier_id)
                != (&next.org_id, &next.order_id, &next.supplier_id)
        {
            return Err(OrderError::BadRevision);
        }
        let old = std::mem::replace(&mut self.terms, next);
        self.history.push((old, self.decision.take()));
        Ok(())
    }

    pub fn decide(&mut self, d: SupplierDecision, now: u64) -> Result<(), OrderError> {
        if d.terms_digest != self.terms.digest() {
            return Err(OrderError::StaleTerms);
        }
        if d.signed_at > now {
            return Err(OrderError::SignedInFuture);
        }
        let msg = decision_message(&d.terms_digest, d.verdict, d.signed_at);
        if !signed_by(&self.supplier_key, &msg, &d.signature) {
            return Err(OrderError::BadSignature);
        }
        match &self.decision {
            Some(old) if old.verdict != d.verdict => Err(OrderError::AlreadyDecided),
            Some(_) => Ok(()),
            None => {
                self.decision = Some(d);
                Ok(())
            }
        }
    }

    /// Payment may proceed only on `Accepted`.
    pub fn gate(&self) -> OrderGate {
        match self.decision.as_ref().map(|d| d.verdict) {
            None => OrderGate::AwaitingSupplier,
            Some(Verdict::Reject) => OrderGate::RejectedBySupplier,
            Some(Verdict::Accept) => OrderGate::Accepted,
        }
    }
}
