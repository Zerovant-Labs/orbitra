//! R4 invoice controls (T-B2B06..10, 13, 14). Pure rules over typed inputs, tested locally; not yet
//! called from an API handler and not persisted (B08-service does both). Fail closed: a missing
//! signature, decision, proof or time holds payment.
#![allow(dead_code)]

use crate::b07::{Attestation, AttestorSet, Claim, RegistryError, SourceRegistry};
use ed25519_dalek::{Signature, VerifyingKey};
use orbitra_rail_common::CreateInvoiceInput;
use std::collections::{BTreeMap, BTreeSet};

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

// ---- B2B-07: three-way match of order, invoice and accepted delivery ----------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    Invoice,
    /// Goods receipt signed by the buyer's receiver. Its unit prices are not compared.
    Delivery,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub kind: DocKind,
    pub org_id: String,
    pub order_id: String,
    pub supplier_id: String,
    pub currency: String,
    pub lines: Vec<Line>,
}

/// A document whose signature was checked. Only `Document::authenticate` builds one, so an
/// unauthenticated document cannot reach the match.
#[derive(Debug, Clone)]
pub struct Authenticated(Document);

impl Document {
    /// Binds the kind, so a signed invoice cannot be presented as a delivery.
    pub fn digest(&self) -> [u8; 32] {
        let kind: &[u8] = match self.kind {
            DocKind::Invoice => b"INVOICE",
            DocKind::Delivery => b"DELIVERY",
        };
        let mut f = vec![kind.to_vec()];
        for s in [
            &self.org_id,
            &self.order_id,
            &self.supplier_id,
            &self.currency,
        ] {
            f.push(s.as_bytes().to_vec());
        }
        push_lines(&mut f, &self.lines);
        digest_owned("orbitra/trade-document/v1", &f)
    }

    pub fn authenticate(self, key: &VerifyingKey, sig: &[u8; 64]) -> Option<Authenticated> {
        signed_by(key, &self.digest(), sig).then_some(Authenticated(self))
    }
}

/// One visible difference. `-` means the value is absent from that document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    pub field: &'static str,
    pub sku: Option<String>,
    pub order: String,
    pub invoice: String,
    pub delivery: String,
}

/// None when the lines are empty, repeat an item or carry a zero quantity.
fn by_sku(lines: &[Line]) -> Option<BTreeMap<&str, &Line>> {
    let m: BTreeMap<&str, &Line> = lines.iter().map(|l| (l.sku.as_str(), l)).collect();
    (!m.is_empty() && m.len() == lines.len() && lines.iter().all(|l| l.quantity > 0)).then_some(m)
}

fn total(lines: &[Line]) -> Option<u128> {
    lines.iter().try_fold(0u128, |a, l| {
        a.checked_add(l.quantity.checked_mul(l.unit_price)?)
    })
}

/// Releases `payable` only when all three documents agree. Otherwise returns every difference.
pub fn three_way_match(
    order: &Order,
    invoice: &Authenticated,
    delivery: &Authenticated,
    payable: u128,
) -> Result<u128, Vec<Mismatch>> {
    let (o, i, d) = (order.terms(), &invoice.0, &delivery.0);
    let mut out = Vec::new();
    let mut differ = |field, sku: Option<&str>, a: String, b: String, c: String| {
        out.push(Mismatch {
            field,
            sku: sku.map(str::to_owned),
            order: a,
            invoice: b,
            delivery: c,
        });
    };
    if order.gate() != OrderGate::Accepted {
        differ(
            "orderAcceptance",
            None,
            format!("{:?}", order.gate()),
            "-".into(),
            "-".into(),
        );
    }
    if (i.kind, d.kind) != (DocKind::Invoice, DocKind::Delivery) {
        differ(
            "documentKind",
            None,
            "-".into(),
            format!("{:?}", i.kind),
            format!("{:?}", d.kind),
        );
    }
    for (field, a, b, c) in [
        ("organization", &o.org_id, &i.org_id, &d.org_id),
        ("order", &o.order_id, &i.order_id, &d.order_id),
        ("supplier", &o.supplier_id, &i.supplier_id, &d.supplier_id),
        ("currency", &o.currency, &i.currency, &d.currency),
    ] {
        if a != b || a != c {
            differ(field, None, a.clone(), b.clone(), c.clone());
        }
    }
    match (by_sku(&o.lines), by_sku(&i.lines), by_sku(&d.lines)) {
        (Some(ol), Some(il), Some(dl)) => {
            let skus: BTreeSet<&str> = ol
                .keys()
                .chain(il.keys())
                .chain(dl.keys())
                .copied()
                .collect();
            let show = |v: Option<u128>| v.map_or("-".to_owned(), |n| n.to_string());
            for s in skus {
                let q = [&ol, &il, &dl].map(|m| m.get(s).map(|l| l.quantity));
                if q[0] != q[1] || q[0] != q[2] {
                    differ("quantity", Some(s), show(q[0]), show(q[1]), show(q[2]));
                }
                let p = [&ol, &il].map(|m| m.get(s).map(|l| l.unit_price));
                if p[0] != p[1] {
                    differ("unitPrice", Some(s), show(p[0]), show(p[1]), "-".into());
                }
            }
        }
        (a, b, c) => {
            let ok = |x: bool| if x { "ok" } else { "invalid" }.to_owned();
            differ(
                "lines",
                None,
                ok(a.is_some()),
                ok(b.is_some()),
                ok(c.is_some()),
            );
        }
    }
    if total(&i.lines) != Some(payable) || payable == 0 {
        differ(
            "total",
            None,
            payable.to_string(),
            total(&i.lines).map_or("overflow".to_owned(), |t| t.to_string()),
            "-".into(),
        );
    }
    if out.is_empty() {
        Ok(payable)
    } else {
        Err(out)
    }
}

// ---- B2B-08: milestones, revisions and remainder ------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestone {
    pub id: String,
    pub amount: u128,
    /// Principal finance already accepted for this milestone.
    pub accepted: u128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MilestoneError {
    /// Milestones would exceed the face, or an acceptance would exceed its milestone.
    Overpayment,
    StaleRevision,
    /// An installment with accepted principal cannot be removed or resized.
    AcceptedInstallment,
    UnknownMilestone,
    InvalidAmount,
    DuplicateMilestone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MilestonePlan {
    face: u128,
    revision: u32,
    items: Vec<Milestone>,
}

impl MilestonePlan {
    pub fn new(face: u128, items: &[(&str, u128)]) -> Result<Self, MilestoneError> {
        let mut plan = Self {
            face: 0,
            revision: 0,
            items: Vec::new(),
        };
        plan.amend(0, face, items)?;
        Ok(plan)
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn items(&self) -> &[Milestone] {
        &self.items
    }

    /// Face not assigned to any milestone. The constructor and `amend` keep the sum within the face.
    pub fn remainder(&self) -> u128 {
        self.face - self.items.iter().map(|m| m.amount).sum::<u128>()
    }

    /// Face not yet accepted by finance.
    pub fn due(&self) -> u128 {
        self.face - self.items.iter().map(|m| m.accepted).sum::<u128>()
    }

    fn next_revision(&self, expected: u32) -> Result<u32, MilestoneError> {
        if expected != self.revision {
            return Err(MilestoneError::StaleRevision);
        }
        self.revision
            .checked_add(1)
            .ok_or(MilestoneError::StaleRevision)
    }

    /// Replace the face and the full milestone list. Refusal changes nothing.
    pub fn amend(
        &mut self,
        expected_revision: u32,
        face: u128,
        items: &[(&str, u128)],
    ) -> Result<(), MilestoneError> {
        let revision = self.next_revision(expected_revision)?;
        if face == 0 {
            return Err(MilestoneError::InvalidAmount);
        }
        let mut next: Vec<Milestone> = Vec::with_capacity(items.len());
        let mut sum = 0u128;
        for (id, amount) in items {
            if *amount == 0 {
                return Err(MilestoneError::InvalidAmount);
            }
            if next.iter().any(|m| m.id == *id) {
                return Err(MilestoneError::DuplicateMilestone);
            }
            sum = sum
                .checked_add(*amount)
                .filter(|s| *s <= face)
                .ok_or(MilestoneError::Overpayment)?;
            let accepted = self
                .items
                .iter()
                .find(|m| m.id == *id)
                .map_or(0, |m| m.accepted);
            next.push(Milestone {
                id: (*id).to_owned(),
                amount: *amount,
                accepted,
            });
        }
        if self
            .items
            .iter()
            .any(|old| old.accepted > 0 && !next.contains(old))
        {
            return Err(MilestoneError::AcceptedInstallment);
        }
        self.face = face;
        self.revision = revision;
        self.items = next;
        Ok(())
    }

    /// Record principal finance accepted against one milestone.
    pub fn accept(
        &mut self,
        expected_revision: u32,
        id: &str,
        amount: u128,
    ) -> Result<(), MilestoneError> {
        let revision = self.next_revision(expected_revision)?;
        if amount == 0 {
            return Err(MilestoneError::InvalidAmount);
        }
        let m = self
            .items
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(MilestoneError::UnknownMilestone)?;
        m.accepted = m
            .accepted
            .checked_add(amount)
            .filter(|a| *a <= m.amount)
            .ok_or(MilestoneError::Overpayment)?;
        self.revision = revision;
        Ok(())
    }
}

// ---- B2B-09: evidence threshold for a conditional milestone -------------------------------------

/// What a source signs: one verdict on one revision of one milestone.
pub fn verdict_message(obligation: &str, milestone: &str, revision: u32, pass: bool) -> [u8; 32] {
    digest(
        "orbitra/milestone-verdict/v1",
        &[
            obligation.as_bytes(),
            milestone.as_bytes(),
            &revision.to_be_bytes(),
            &[u8::from(pass)],
        ],
    )
}

#[derive(Debug, Clone)]
pub struct SignedVerdict {
    pub evidence_id: String,
    pub source: String,
    pub key_id: String,
    pub pass: bool,
    pub signed_at: u64,
    pub signature: [u8; 64],
}

#[derive(Debug, PartialEq, Eq)]
pub enum VerdictError {
    /// Valid or not, this source has no vote on conditional milestones.
    NotEligible,
    Registry(RegistryError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceGate {
    Pending {
        votes: usize,
    },
    Satisfied,
    /// Eligible sources report the condition as not met.
    NotMet,
    /// Eligible sources contradict each other. The vote count does not matter.
    Dispute,
    /// A signing key behind counted evidence was later revoked.
    UnderReview,
}

/// Collects verdicts for one milestone revision. A resolved dispute continues under a new revision;
/// verdicts here are never removed.
#[derive(Debug)]
pub struct MilestoneEvidence {
    obligation: String,
    milestone: String,
    revision: u32,
    threshold: usize,
    verdicts: Vec<(String, Attestation)>,
}

/// Attestor enrolment name of a registry key. Quoting keeps the pair unambiguous.
pub fn attestor_id(source: &str, key_id: &str) -> String {
    format!("{source:?}/{key_id:?}")
}

impl MilestoneEvidence {
    /// None when the configured threshold is below two independent sources.
    pub fn new(obligation: &str, milestone: &str, revision: u32, threshold: usize) -> Option<Self> {
        (threshold >= 2).then(|| Self {
            obligation: obligation.to_owned(),
            milestone: milestone.to_owned(),
            revision,
            threshold,
            verdicts: Vec::new(),
        })
    }

    fn message(&self, pass: bool) -> [u8; 32] {
        verdict_message(&self.obligation, &self.milestone, self.revision, pass)
    }

    pub fn submit(
        &mut self,
        registry: &mut SourceRegistry,
        attestors: &AttestorSet,
        v: &SignedVerdict,
        now: u64,
    ) -> Result<(), VerdictError> {
        let att = Attestation {
            key_id: attestor_id(&v.source, &v.key_id),
            evidence_digest: self.message(v.pass),
        };
        if attestors.independent_votes(std::slice::from_ref(&att), &att.evidence_digest) != 1 {
            return Err(VerdictError::NotEligible);
        }
        registry
            .accept(
                &Claim {
                    evidence_id: &v.evidence_id,
                    source: &v.source,
                    key_id: &v.key_id,
                    msg: &att.evidence_digest,
                    sig: &v.signature,
                    signed_at: v.signed_at,
                },
                now,
            )
            .map_err(VerdictError::Registry)?;
        self.verdicts.push((v.evidence_id.clone(), att));
        Ok(())
    }

    pub fn gate(&self, registry: &SourceRegistry, attestors: &AttestorSet) -> EvidenceGate {
        if self
            .verdicts
            .iter()
            .any(|(id, _)| registry.review.contains(id))
        {
            return EvidenceGate::UnderReview;
        }
        let atts: Vec<Attestation> = self.verdicts.iter().map(|(_, a)| a.clone()).collect();
        let yes = attestors.independent_votes(&atts, &self.message(true));
        let no = attestors.independent_votes(&atts, &self.message(false));
        match (yes, no) {
            (0, 0) => EvidenceGate::Pending { votes: 0 },
            (0, _) => EvidenceGate::NotMet,
            (_, 1..) => EvidenceGate::Dispute,
            (n, 0) if n >= self.threshold => EvidenceGate::Satisfied,
            (votes, 0) => EvidenceGate::Pending { votes },
        }
    }
}

// ---- B2B-10: CSV dry run and batch approval digest ----------------------------------------------

pub const CSV_HEADER: [&str; 8] = [
    "supplierId",
    "invoiceNumber",
    "asset",
    "scale",
    "amount",
    "dueAt",
    "attachmentId",
    "attachmentDigest",
];

/// Outcome of one row against stored obligations. The service answers with its own placement rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    New,
    /// The same obligation with identical terms already exists.
    Duplicate,
}

/// `row` is 1 for the first data row below the header. `reason` never repeats cell content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowResult {
    pub row: usize,
    pub reason: &'static str,
}

#[derive(Debug, Clone)]
pub struct Batch {
    /// Covers the scope, every cell and every row outcome. This is what an approver approves.
    pub digest: [u8; 32],
    pub results: Vec<RowResult>,
    /// Rows to create, in file order. Empty of effects until the service commits them.
    pub accepted: Vec<CreateInvoiceInput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchError {
    MalformedCsv,
    WrongHeader,
    RowCount,
    /// The file or a row outcome changed after approval.
    StaleDigest,
}

/// RFC 4180 records. A quote inside an unquoted cell, or an unclosed quote, is malformed.
fn parse_csv(text: &str) -> Result<Vec<Vec<String>>, BatchError> {
    let mut records = Vec::new();
    let (mut record, mut cell) = (Vec::new(), String::new());
    let (mut quoted, mut closed) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => (quoted, closed) = (false, true),
                _ => cell.push(c),
            }
            continue;
        }
        match c {
            ',' => {
                record.push(std::mem::take(&mut cell));
                closed = false;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => {
                record.push(std::mem::take(&mut cell));
                records.push(std::mem::take(&mut record));
                closed = false;
            }
            '"' if cell.is_empty() && !closed => quoted = true,
            _ if closed || c == '"' => return Err(BatchError::MalformedCsv),
            _ => cell.push(c),
        }
    }
    if quoted {
        return Err(BatchError::MalformedCsv);
    }
    if closed || !cell.is_empty() || !record.is_empty() {
        record.push(cell);
        records.push(record);
    }
    Ok(records)
}

fn parse_row(cells: &[String]) -> Result<CreateInvoiceInput, &'static str> {
    let [supplier_id, invoice_number, asset, scale, amount, due_at, attachment_id, attachment_digest] =
        cells
    else {
        return Err("WRONG_COLUMN_COUNT");
    };
    if crate::treasury::parse_canonical_amount(amount).map_or(true, |v| v == 0) {
        return Err("INVALID_AMOUNT");
    }
    if crate::treasury::parse_rfc3339_utc_seconds(due_at).is_err() {
        return Err("INVALID_DUE_DATE");
    }
    Ok(CreateInvoiceInput {
        supplier_id: supplier_id.clone(),
        invoice_number: invoice_number.clone(),
        asset: asset.clone(),
        scale: scale.parse().map_err(|_| "INVALID_SCALE")?,
        amount: amount.clone(),
        due_at: due_at.clone(),
        attachment_id: attachment_id.clone(),
        attachment_digest: attachment_digest.clone(),
    })
}

/// Same folding as the stored obligation key in `suppliers.rs`: "INV-1042" equals "inv 1042".
fn number_key(n: &str) -> String {
    n.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Evaluate a file. Writes nothing; `place` must be a read-only check against stored obligations.
pub fn dry_run(
    org_id: &str,
    treasury_id: &str,
    csv: &str,
    place: impl Fn(&CreateInvoiceInput) -> Result<Placement, &'static str>,
) -> Result<Batch, BatchError> {
    let records = parse_csv(csv)?;
    let (header, rows) = records.split_first().ok_or(BatchError::WrongHeader)?;
    if header.iter().map(String::as_str).ne(CSV_HEADER) {
        return Err(BatchError::WrongHeader);
    }
    if rows.is_empty() || rows.len() > crate::suppliers::MAX_IMPORT_ROWS {
        return Err(BatchError::RowCount);
    }
    let mut accepted: Vec<CreateInvoiceInput> = Vec::new();
    let mut results = Vec::with_capacity(rows.len());
    let mut fields = vec![org_id.as_bytes().to_vec(), treasury_id.as_bytes().to_vec()];
    for (i, cells) in rows.iter().enumerate() {
        let reason = parse_row(cells).and_then(|input| {
            let earlier = accepted.iter().find(|a| {
                a.supplier_id == input.supplier_id
                    && number_key(&a.invoice_number) == number_key(&input.invoice_number)
            });
            match (earlier, place(&input)?) {
                (None, Placement::New) => {
                    accepted.push(input);
                    Ok("WOULD_CREATE")
                }
                (Some(a), _)
                    if (&a.asset, &a.amount, &a.due_at, &a.attachment_digest)
                        != (
                            &input.asset,
                            &input.amount,
                            &input.due_at,
                            &input.attachment_digest,
                        ) =>
                {
                    Err("DUPLICATE_CONFLICT")
                }
                _ => Ok("DUPLICATE"),
            }
        });
        let reason = reason.unwrap_or_else(|e| e);
        fields.push((cells.len() as u64).to_be_bytes().to_vec());
        fields.extend(cells.iter().map(|c| c.as_bytes().to_vec()));
        fields.push(reason.as_bytes().to_vec());
        results.push(RowResult { row: i + 1, reason });
    }
    Ok(Batch {
        digest: digest_owned("orbitra/invoice-batch/v1", &fields),
        results,
        accepted,
    })
}

/// Re-evaluate the file and return the rows to create only if it is exactly the approved batch.
pub fn confirm(
    org_id: &str,
    treasury_id: &str,
    csv: &str,
    approved: &[u8; 32],
    place: impl Fn(&CreateInvoiceInput) -> Result<Placement, &'static str>,
) -> Result<Batch, BatchError> {
    let mut batch = dry_run(org_id, treasury_id, csv, place)?;
    if &batch.digest != approved {
        return Err(BatchError::StaleDigest);
    }
    for r in &mut batch.results {
        if r.reason == "WOULD_CREATE" {
            r.reason = "CREATED";
        }
    }
    Ok(batch)
}

// ---- B2B-13: cancellation before handoff, dispute after dispatch --------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capacity {
    pub available: u128,
    pub held: u128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Reserved,
    /// The signed transaction may have left our control. No conclusive outcome is known.
    SubmissionUnknown,
    InFlight,
    Funded,
    /// The beneficiary outcome is proven on chain.
    Settled,
    Released,
}

impl Stage {
    /// Text shown beside the cancel and dispute controls.
    pub fn explain(self) -> &'static str {
        match self {
            Self::Reserved => "Nothing was sent. You can cancel and the reserved amount becomes available again.",
            Self::SubmissionUnknown => "The payment may have been sent. It cannot be cancelled or sent again until its result is known.",
            Self::InFlight => "The payment was sent and cannot be cancelled. A dispute holds finance acceptance and does not return the funds.",
            Self::Funded => "The funds belong to the beneficiary at the destination. A dispute does not stop the beneficiary from using or reclaiming them.",
            Self::Settled => "The payment is complete on chain. A dispute holds finance acceptance. A refund is a new payment.",
            Self::Released => "The payment was cancelled before it was sent. The reserved amount was released.",
        }
    }
}

/// Positive evidence that the reservation was never spent. Absence of a transaction is not proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnusedProof {
    /// No signed transaction was ever handed to a wallet, relayer or network.
    NeverHandedOff,
    /// The exact transaction finalized as failed.
    FinalizedFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentError {
    InsufficientCapacity,
    NoProof,
    Irreversible,
    AlreadyReleased,
    WrongStage,
    DisputeOpen,
    NoDispute,
    /// The person who opened the dispute cannot resolve it.
    DutyConflict,
}

#[derive(Debug, Clone)]
pub struct Payment {
    amount: u128,
    stage: Stage,
    dispute_opened_by: Option<String>,
}

impl Payment {
    pub fn reserve(cap: &mut Capacity, amount: u128) -> Result<Self, PaymentError> {
        let left = cap.available.checked_sub(amount).filter(|_| amount > 0);
        let (Some(available), Some(held)) = (left, cap.held.checked_add(amount)) else {
            return Err(PaymentError::InsufficientCapacity);
        };
        *cap = Capacity { available, held };
        Ok(Self {
            amount,
            stage: Stage::Reserved,
            dispute_opened_by: None,
        })
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Release the reservation once, only against proof that matches the stage.
    pub fn cancel(
        &mut self,
        cap: &mut Capacity,
        proof: Option<UnusedProof>,
    ) -> Result<(), PaymentError> {
        match (self.stage, proof) {
            (Stage::Released, _) => return Err(PaymentError::AlreadyReleased),
            (Stage::InFlight | Stage::Funded | Stage::Settled, _) => {
                return Err(PaymentError::Irreversible)
            }
            (Stage::Reserved, Some(UnusedProof::NeverHandedOff))
            | (Stage::SubmissionUnknown, Some(UnusedProof::FinalizedFailure)) => {}
            _ => return Err(PaymentError::NoProof),
        }
        let (Some(held), Some(available)) = (
            cap.held.checked_sub(self.amount),
            cap.available.checked_add(self.amount),
        ) else {
            return Err(PaymentError::InsufficientCapacity);
        };
        *cap = Capacity { available, held };
        self.stage = Stage::Released;
        Ok(())
    }

    /// Record possible handoff before any bytes leave. An open dispute stops it.
    pub fn hand_off(&mut self) -> Result<(), PaymentError> {
        if self.dispute_opened_by.is_some() {
            return Err(PaymentError::DisputeOpen);
        }
        self.step(Stage::Reserved, Stage::SubmissionUnknown)
    }

    /// The source debit is final: the hold is spent and never returns to available.
    pub fn debit_finalized(&mut self, cap: &mut Capacity) -> Result<(), PaymentError> {
        let held = cap
            .held
            .checked_sub(self.amount)
            .ok_or(PaymentError::InsufficientCapacity)?;
        self.step(Stage::SubmissionUnknown, Stage::InFlight)?;
        cap.held = held;
        Ok(())
    }

    pub fn funded(&mut self) -> Result<(), PaymentError> {
        self.step(Stage::InFlight, Stage::Funded)
    }

    /// Beneficiary execute or reclaim. Deliberately ignores the dispute: funded rights stay theirs.
    pub fn beneficiary_settles(&mut self) -> Result<(), PaymentError> {
        self.step(Stage::Funded, Stage::Settled)
    }

    fn step(&mut self, from: Stage, to: Stage) -> Result<(), PaymentError> {
        if self.stage != from {
            return Err(PaymentError::WrongStage);
        }
        self.stage = to;
        Ok(())
    }

    /// The first opener stays on record.
    pub fn dispute(&mut self, by: &str) -> Result<(), PaymentError> {
        if self.stage == Stage::Released {
            return Err(PaymentError::AlreadyReleased);
        }
        self.dispute_opened_by.get_or_insert_with(|| by.to_owned());
        Ok(())
    }

    pub fn resolve_dispute(&mut self, investigator: &str) -> Result<(), PaymentError> {
        match self.dispute_opened_by.as_deref() {
            None => Err(PaymentError::NoDispute),
            Some(by) if by == investigator || investigator.is_empty() => {
                Err(PaymentError::DutyConflict)
            }
            Some(_) => {
                self.dispute_opened_by = None;
                Ok(())
            }
        }
    }

    pub fn finance_may_accept(&self) -> Result<(), PaymentError> {
        if self.dispute_opened_by.is_some() {
            return Err(PaymentError::DisputeOpen);
        }
        if self.stage != Stage::Settled {
            return Err(PaymentError::WrongStage);
        }
        Ok(())
    }
}

// ---- B2B-14: separate deadlines -----------------------------------------------------------------

pub const RECLAIM_DELAY_SECS: u64 = 86_400;

/// The three deadlines that can stop new work. Each is exclusive: `now == deadline` is too late.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deadlines {
    /// Supplier decision on the order terms.
    pub acceptance: u64,
    /// Last moment to submit milestone evidence.
    pub evidence: u64,
    /// Last moment to hand off the source transaction.
    pub execution: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Acceptance,
    Evidence,
    Execution,
}

impl Deadlines {
    /// None unless the steps end in the order in which they happen.
    pub fn new(acceptance: u64, evidence: u64, execution: u64) -> Option<Self> {
        (acceptance < evidence && evidence < execution).then_some(Self {
            acceptance,
            evidence,
            execution,
        })
    }

    pub fn open(&self, step: Step, now: u64) -> bool {
        now < match step {
            Step::Acceptance => self.acceptance,
            Step::Evidence => self.evidence,
            Step::Execution => self.execution,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeneficiaryRight {
    /// Not funded, or already applied or reclaimed.
    None,
    Execute,
    ExecuteOrReclaim,
}

/// Recovery opens at `funded_at + 86400` and never closes. It takes no `Deadlines`, so no deadline
/// can remove a funded right. `capacity_rejected` is the exact on-chain rejection that opens reclaim
/// at once.
pub fn beneficiary_right(
    funded_at: Option<u64>,
    disposed: bool,
    capacity_rejected: bool,
    now: u64,
) -> BeneficiaryRight {
    let Some(at) = funded_at.filter(|_| !disposed) else {
        return BeneficiaryRight::None;
    };
    if capacity_rejected || at.checked_add(RECLAIM_DELAY_SECS).is_some_and(|t| now >= t) {
        BeneficiaryRight::ExecuteOrReclaim
    } else {
        BeneficiaryRight::Execute
    }
}

// ---- B08-service: persistence, routes and payment gates -----------------------------------------
// Every route needs Postgres: nothing here lives only in memory. One advisory lock per organization
// serializes writes, so checks and inserts in one transaction cannot race.

use crate::auth::{
    format_utc_rfc3339, hex_lower, ApiError, AuthState, Permission, IDEMPOTENCY_TTL_SECS,
};
use crate::suppliers::{AllocRec, AllocState, InvoiceRec, SupplierState};
use crate::treasury::{
    api_error, append_audit, auth_mutation, auth_read_fresh, check_treasury_exists,
    derive_scoped_hash, lookup_idem, save_idem, state_conflict, AppState, AuthMutation,
    BackendState,
};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use orbitra_rail_common::{AttemptState, ErrorCode, Phase, Status, SupplierStatus, User};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Postgres, Row, Transaction};

pub(crate) type Tx = Transaction<'static, Postgres>;

pub(crate) fn db<T>(r: Result<T, sqlx::Error>, t: &str) -> Result<T, ApiError> {
    r.map_err(|e| {
        // The database message can quote row values, so only its class is logged.
        let kind = e
            .as_database_error()
            .and_then(|d| d.code())
            .unwrap_or_default();
        eprintln!("orbitra-api service database error trace_id={t} sqlstate={kind}");
        ApiError::dependency_unavailable(t)
    })
}

/// Tenant-scoped transaction under forced row security, holding the organization's service lock.
pub(crate) async fn tx(backend: &BackendState, org: &str, t: &str) -> Result<Tx, ApiError> {
    let pg = backend
        .pg
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(t))?;
    let mut tx = db(pg.pool().begin().await, t)?;
    db(
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org)
            .execute(&mut *tx)
            .await,
        t,
    )?;
    db(
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx)
            .await,
        t,
    )?;
    db(
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('orbitra/r4-service/' || $1, 0))",
        )
        .bind(org)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    Ok(tx)
}

pub(crate) fn held(msg: &str, next: &str, t: &str) -> ApiError {
    api_error(
        StatusCode::CONFLICT,
        ErrorCode::StateConflict,
        msg,
        next,
        t.to_owned(),
    )
}

pub(crate) fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    if s.len() != 2 * N || !s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let mut out = [0u8; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

pub(crate) fn hash(b: &[u8]) -> String {
    format!("0x{}", hex_lower(b))
}

/// Positive atomic amount that fits numeric(38,0).
pub(crate) fn amount(s: &str, t: &str) -> Result<u128, ApiError> {
    crate::treasury::parse_canonical_amount(s)
        .ok()
        .filter(|v| *v > 0 && *v < 10u128.pow(38))
        .ok_or_else(|| ApiError::invalid_amount(t))
}

/// Protocol times are UTC epoch seconds. Anything outside 1..2^62 is refused.
pub(crate) fn secs(v: u64, t: &str) -> Result<i64, ApiError> {
    i64::try_from(v)
        .ok()
        .filter(|v| *v > 0 && *v < 1 << 62)
        .ok_or_else(|| ApiError::invalid_request(t))
}

pub(crate) fn label(s: &str, max: usize, t: &str) -> Result<(), ApiError> {
    if s.trim().is_empty() || s.len() > max || s.chars().any(char::is_control) {
        return Err(ApiError::invalid_request(t));
    }
    Ok(())
}

pub(crate) fn uuid(s: &str, t: &str) -> Result<(), ApiError> {
    if crate::auth::is_valid_uuid_v4(s) {
        Ok(())
    } else {
        Err(ApiError::invalid_request(t))
    }
}

/// One authorized request against one treasury of the caller's organization.
pub(crate) struct Call {
    pub auth: AuthState,
    pub backend: BackendState,
    pub org: String,
    pub user: User,
    pub tre: String,
    pub t: String,
    op: &'static str,
    /// Names this request's own idempotency row, so its later transactions do not conflict.
    claim: String,
    ctx: Option<AuthMutation>,
}

impl Call {
    fn backend_of(state: &AppState, t: &str) -> Result<BackendState, ApiError> {
        state
            .backend
            .clone()
            .filter(|b| b.pg.is_some())
            .ok_or_else(|| ApiError::dependency_unavailable(t))
    }

    pub(crate) async fn read(
        state: &AppState,
        tre: &str,
        headers: &HeaderMap,
        perm: Permission,
    ) -> Result<Self, ApiError> {
        let t = state.auth.next_trace_id();
        let backend = Self::backend_of(state, &t)?;
        let s = auth_read_fresh(&state.auth, &backend, headers, perm, false, &t).await?;
        check_treasury_exists(&backend, &s.user.org_id, tre, &t)?;
        Ok(Self {
            auth: state.auth.clone(),
            backend,
            org: s.user.org_id.clone(),
            user: s.user,
            tre: tre.to_owned(),
            t,
            op: "",
            claim: String::new(),
            ctx: None,
        })
    }

    /// CSRF, origin, idempotency key, role and treasury checks, then the typed body. `Err` inside
    /// `Ok` is the stored reply of an earlier identical request.
    pub(crate) async fn write<B: DeserializeOwned>(
        state: &AppState,
        tre: &str,
        req: Request,
        perm: Permission,
        op: &'static str,
    ) -> Result<Result<(Self, B), Response>, ApiError> {
        let t = state.auth.next_trace_id();
        let backend = Self::backend_of(state, &t)?;
        let ctx = auth_mutation(&state.auth, &backend, req, perm, true, Some(tre), &t).await?;
        let org = ctx.session.user.org_id.clone();
        check_treasury_exists(&backend, &org, tre, &t)?;
        crate::b02::check_write(Some(&backend), &org, &ctx.session.user.id, tre, &t).await?;
        if let Some(cached) = lookup_idem(&state.auth, &backend, &ctx, op, &t)? {
            return Ok(Err(cached));
        }
        let body: B = if ctx.body_bytes.is_empty() {
            serde_json::from_value(Value::Null).map_err(|_| ApiError::invalid_request(&*t))?
        } else {
            crate::auth::require_json_content_type(&ctx.headers, &t)?;
            serde_json::from_slice(&ctx.body_bytes).map_err(|_| ApiError::invalid_request(&*t))?
        };
        Ok(Ok((
            Self {
                auth: state.auth.clone(),
                backend,
                org,
                user: ctx.session.user.clone(),
                tre: tre.to_owned(),
                t,
                op,
                claim: ctx.claim.clone(),
                ctx: Some(ctx),
            },
            body,
        )))
    }

    /// The org transaction. A write claims its idempotency key inside it, so the key commits or
    /// rolls back with the effect, and a second process cannot apply the same key again.
    pub(crate) async fn tx(&self) -> Result<Tx, ApiError> {
        let mut tx = tx(&self.backend, &self.org, &self.t).await?;
        let Some((ctx, key)) = self
            .ctx
            .as_ref()
            .and_then(|c| Some((c, c.idem_key.as_deref()?)))
        else {
            return Ok(tx);
        };
        let body_hash = format!("0x{}", hex_lower(&ctx.fingerprint));
        let expires = format_utc_rfc3339(self.now().saturating_add(IDEMPOTENCY_TTL_SECS));
        db(
            sqlx::query(
                "INSERT INTO orb_idempotency (id, org_id, user_id, operation, key, body_hash, result_id, expires_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::uuid, $6, $7::uuid, $8::timestamptz) \
                 ON CONFLICT (org_id, user_id, operation, key) DO NOTHING",
            )
            .bind(self.auth.new_uuid())
            .bind(&self.org)
            .bind(&self.user.id)
            .bind(self.op)
            .bind(key)
            .bind(&body_hash)
            .bind(&self.claim)
            .bind(expires)
            .execute(&mut *tx)
            .await,
            &self.t,
        )?;
        let row = db(
            sqlx::query(
                "SELECT result_id::text AS claim, body_hash FROM orb_idempotency \
                 WHERE user_id = $1::uuid AND operation = $2 AND key = $3::uuid",
            )
            .bind(&self.user.id)
            .bind(self.op)
            .bind(key)
            .fetch_one(&mut *tx)
            .await,
            &self.t,
        )?;
        if row.get::<String, _>("body_hash") != body_hash {
            return Err(ApiError::idempotency_mismatch(&*self.t));
        }
        if row.get::<String, _>("claim") != self.claim {
            return Err(held(
                "This idempotency key was already applied.",
                "Read the resource before sending a new request.",
                &self.t,
            ));
        }
        Ok(tx)
    }

    pub(crate) fn now(&self) -> u64 {
        self.auth.now_secs()
    }

    pub(crate) fn audit(&self, kind: &str, object_id: &str) {
        let evidence = derive_scoped_hash(b"ORBITRA/SUPPLIER_EVIDENCE/1", &[kind, object_id]);
        let mut s = self.backend.store.write().expect("backend write lock");
        let _ = append_audit(
            &mut s,
            &self.org,
            &self.tre,
            &self.user.id,
            kind,
            &evidence,
            &self.t,
            &format_utc_rfc3339(self.now()),
        );
    }

    /// Reply with `full` now; a replay of the key gets `stored`.
    pub(crate) fn reply_once(&self, status: StatusCode, full: Value, stored: Value) -> Response {
        self.reply(status, stored);
        crate::auth::json_cached_response(status, full.to_string())
    }

    /// Reply, remembering it under the request's idempotency key.
    pub(crate) fn reply(&self, status: StatusCode, v: Value) -> Response {
        let body = v.to_string();
        if let Some(ctx) = &self.ctx {
            save_idem(
                &self.auth,
                &self.backend,
                ctx,
                self.op,
                status,
                body.clone(),
            );
        }
        crate::auth::json_cached_response(status, body)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LineDto {
    sku: String,
    quantity: String,
    unit_price: String,
}

fn lines_in(v: &[LineDto], t: &str) -> Result<Vec<Line>, ApiError> {
    if v.is_empty() || v.len() > 100 {
        return Err(ApiError::invalid_request(t));
    }
    v.iter()
        .map(|l| {
            label(&l.sku, 64, t)?;
            Ok(Line {
                sku: l.sku.clone(),
                quantity: amount(&l.quantity, t)?,
                unit_price: amount(&l.unit_price, t)?,
            })
        })
        .collect()
}

fn lines_out(lines: &[Line]) -> Vec<LineDto> {
    lines
        .iter()
        .map(|l| LineDto {
            sku: l.sku.clone(),
            quantity: l.quantity.to_string(),
            unit_price: l.unit_price.to_string(),
        })
        .collect()
}

fn stored_lines(text: &str, t: &str) -> Result<Vec<Line>, ApiError> {
    let v: Vec<LineDto> =
        serde_json::from_str(text).map_err(|_| ApiError::dependency_unavailable(t))?;
    lines_in(&v, t)
}

fn stellar_key(address: &str) -> Option<VerifyingKey> {
    let k = stellar_strkey::ed25519::PublicKey::from_string(address).ok()?;
    VerifyingKey::from_bytes(&k.0).ok()
}

struct StoredOrder {
    id: String,
    invoice_id: Option<String>,
    created_by: String,
    payee_id: String,
    deadlines: Deadlines,
    deliver_by: u64,
    /// Rebuilt through `Order::decide`, so a stored decision is re-verified on every read.
    order: Order,
}

async fn load_order(
    tx: &mut Tx,
    org: &str,
    tre: &str,
    order_id: &str,
    t: &str,
) -> Result<StoredOrder, ApiError> {
    let r = db(
        sqlx::query(
            "SELECT o.supplier_id::text AS supplier_id, o.invoice_id::text AS invoice_id, \
             o.created_by::text AS created_by, r.revision, r.payee_id::text AS payee_id, r.currency, \
             r.destination, r.lines::text AS lines, r.deliver_by, r.accept_by, r.evidence_by, \
             r.execute_by, r.verdict, r.signed_at, r.signature \
             FROM orb_order o JOIN orb_order_revision r ON r.org_id = o.org_id AND r.order_id = o.id \
             WHERE o.org_id = $1::uuid AND o.treasury_id = $2::uuid AND o.id = $3::uuid \
             ORDER BY r.revision DESC LIMIT 1",
        )
        .bind(org)
        .bind(tre)
        .bind(order_id)
        .fetch_optional(&mut **tx)
        .await,
        t,
    )?
    .ok_or_else(|| ApiError::not_found(t))?;
    let bad = || ApiError::dependency_unavailable(t);
    let destination: String = r.get("destination");
    let time = |c: &str| r.get::<i64, _>(c) as u64;
    let terms = OrderTerms {
        org_id: org.to_owned(),
        order_id: order_id.to_owned(),
        supplier_id: r.get("supplier_id"),
        revision: r.get::<i32, _>("revision") as u32,
        currency: r.get("currency"),
        lines: stored_lines(r.get("lines"), t)?,
        destination: destination.clone(),
        deliver_by: time("deliver_by"),
    };
    let digest = terms.digest();
    let mut order = Order::new(terms, stellar_key(&destination).ok_or_else(bad)?);
    if let Some(v) = r.get::<Option<String>, _>("verdict") {
        let signed_at = time("signed_at");
        let d = SupplierDecision {
            terms_digest: digest,
            verdict: if v == "ACCEPT" {
                Verdict::Accept
            } else {
                Verdict::Reject
            },
            signed_at,
            signature: unhex(r.get::<String, _>("signature").as_str()).ok_or_else(bad)?,
        };
        order.decide(d, signed_at).map_err(|_| bad())?;
    }
    Ok(StoredOrder {
        id: order_id.to_owned(),
        invoice_id: r.get("invoice_id"),
        created_by: r.get("created_by"),
        payee_id: r.get("payee_id"),
        deadlines: Deadlines {
            acceptance: time("accept_by"),
            evidence: time("evidence_by"),
            execution: time("execute_by"),
        },
        deliver_by: time("deliver_by"),
        order,
    })
}

/// The latest signed document of one kind for the current revision.
async fn load_document(
    tx: &mut Tx,
    org: &str,
    o: &StoredOrder,
    kind: DocKind,
    t: &str,
) -> Result<Option<Authenticated>, ApiError> {
    let name = match kind {
        DocKind::Invoice => "INVOICE",
        DocKind::Delivery => "DELIVERY",
    };
    let Some(r) = db(
        sqlx::query(
            "SELECT supplier_id, currency, lines::text AS lines, signer, signature \
             FROM orb_trade_document WHERE org_id = $1::uuid AND order_id = $2::uuid \
             AND revision = $3 AND kind = $4 ORDER BY row_no DESC LIMIT 1",
        )
        .bind(org)
        .bind(&o.id)
        .bind(o.order.terms().revision as i32)
        .bind(name)
        .fetch_optional(&mut **tx)
        .await,
        t,
    )?
    else {
        return Ok(None);
    };
    let bad = || ApiError::dependency_unavailable(t);
    let doc = Document {
        kind,
        org_id: org.to_owned(),
        order_id: o.id.clone(),
        supplier_id: r.get("supplier_id"),
        currency: r.get("currency"),
        lines: stored_lines(r.get("lines"), t)?,
    };
    let key = stellar_key(r.get("signer")).ok_or_else(bad)?;
    let sig = unhex(r.get::<String, _>("signature").as_str()).ok_or_else(bad)?;
    doc.authenticate(&key, &sig).map(Some).ok_or_else(bad)
}

/// `Ok` when the three signed records agree on `payable`. A missing document is a mismatch.
async fn matched(
    tx: &mut Tx,
    org: &str,
    o: &StoredOrder,
    payable: u128,
    t: &str,
) -> Result<Result<(), Vec<Value>>, ApiError> {
    let inv = load_document(tx, org, o, DocKind::Invoice, t).await?;
    let del = load_document(tx, org, o, DocKind::Delivery, t).await?;
    let (Some(inv), Some(del)) = (inv, del) else {
        return Ok(Err(vec![json!({"field": "documentMissing"})]));
    };
    Ok(three_way_match(&o.order, &inv, &del, payable)
        .map(|_| ())
        .map_err(|m| {
            m.into_iter()
                .map(|m| {
                    json!({"field": m.field, "sku": m.sku, "order": m.order,
                           "invoice": m.invoice, "delivery": m.delivery})
                })
                .collect()
        }))
}

// ---- milestones and evidence ----

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MilestoneDto {
    id: String,
    amount: String,
    /// Set on a conditional milestone: independent sources needed, at least two.
    #[serde(default)]
    threshold: Option<u32>,
}

struct StoredPlan {
    revision: u32,
    items: Vec<MilestoneDto>,
    /// `accepted` comes from finance-accepted allocations, never from the plan rows.
    plan: MilestonePlan,
    /// Principal held by allocations that finance has not decided, per milestone.
    held: BTreeMap<String, u128>,
}

async fn load_plan(
    tx: &mut Tx,
    st: &SupplierState,
    org: &str,
    invoice_id: &str,
    t: &str,
) -> Result<Option<StoredPlan>, ApiError> {
    let Some(r) = db(
        sqlx::query(
            "SELECT revision, items::text AS items FROM orb_milestone_plan \
             WHERE org_id = $1::uuid AND invoice_id = $2::uuid ORDER BY revision DESC LIMIT 1",
        )
        .bind(org)
        .bind(invoice_id)
        .fetch_optional(&mut **tx)
        .await,
        t,
    )?
    else {
        return Ok(None);
    };
    let bad = || ApiError::dependency_unavailable(t);
    let revision = r.get::<i32, _>("revision") as u32;
    let items: Vec<MilestoneDto> = serde_json::from_str(r.get("items")).map_err(|_| bad())?;
    let face = st
        .invoices
        .get(invoice_id)
        .and_then(|i| i.invoice.amount.parse::<u128>().ok())
        .ok_or_else(bad)?;
    let map = db(
        sqlx::query(
            "SELECT fact_id, milestone_id FROM orb_allocation_milestone \
             WHERE org_id = $1::uuid AND invoice_id = $2::uuid",
        )
        .bind(org)
        .bind(invoice_id)
        .fetch_all(&mut **tx)
        .await,
        t,
    )?;
    let of: BTreeMap<String, String> = map
        .iter()
        .map(|r| (r.get("fact_id"), r.get("milestone_id")))
        .collect();
    let (mut accepted, mut held) = (BTreeMap::new(), BTreeMap::new());
    for a in st
        .allocations
        .values()
        .filter(|a| a.org_id == org && a.invoice_id == invoice_id)
    {
        let Some(m) = of.get(&a.fact_id) else {
            continue;
        };
        match a.state {
            AllocState::Held => *held.entry(m.clone()).or_insert(0) += a.amount,
            AllocState::Accepted => {
                *accepted.entry(m.clone()).or_insert(0) += a.accepted.unwrap_or(0)
            }
            AllocState::Released => {}
        }
    }
    let plan = MilestonePlan {
        face,
        revision,
        items: items
            .iter()
            .map(|i| {
                Ok(Milestone {
                    id: i.id.clone(),
                    amount: i.amount.parse().map_err(|_| bad())?,
                    accepted: accepted.get(&i.id).copied().unwrap_or(0),
                })
            })
            .collect::<Result<_, ApiError>>()?,
    };
    Ok(Some(StoredPlan {
        revision,
        items,
        plan,
        held,
    }))
}

/// Sources of one treasury and the verdicts already accepted for one milestone revision, replayed
/// at their original acceptance times. Revocations apply afterwards, so they flag for review.
#[allow(clippy::too_many_arguments)]
async fn load_evidence(
    tx: &mut Tx,
    org: &str,
    tre: &str,
    invoice_id: &str,
    milestone: &str,
    revision: u32,
    threshold: u32,
    t: &str,
) -> Result<(MilestoneEvidence, SourceRegistry, AttestorSet), ApiError> {
    let bad = || ApiError::dependency_unavailable(t);
    let mut ev = MilestoneEvidence::new(invoice_id, milestone, revision, threshold as usize)
        .ok_or_else(bad)?;
    let (mut reg, mut att) = (SourceRegistry::default(), AttestorSet::default());
    let sources = db(
        sqlx::query(
            "SELECT source, key_id, operator, correlation_group, public_key, valid_from, revoked_at \
             FROM orb_milestone_source WHERE org_id = $1::uuid AND treasury_id = $2::uuid",
        )
        .bind(org)
        .bind(tre)
        .fetch_all(&mut **tx)
        .await,
        t,
    )?;
    for r in &sources {
        let (source, key_id, operator): (String, String, String) =
            (r.get("source"), r.get("key_id"), r.get("operator"));
        let key = unhex::<32>(r.get::<String, _>("public_key").as_str())
            .and_then(|k| VerifyingKey::from_bytes(&k).ok())
            .ok_or_else(bad)?;
        reg.register_source(&source, &[]);
        reg.register_key(&source, &key_id, key, r.get::<i64, _>("valid_from") as u64)
            .map_err(|_| bad())?;
        att.enroll(&attestor_id(&source, &key_id), &operator);
        if let Some(g) = r.get::<Option<String>, _>("correlation_group") {
            att.correlate(&operator, &g);
        }
    }
    let verdicts = db(
        sqlx::query(
            "SELECT evidence_id::text AS evidence_id, source, key_id, pass, signed_at, signature, \
             accepted_at FROM orb_milestone_verdict WHERE org_id = $1::uuid AND invoice_id = $2::uuid \
             AND milestone_id = $3 AND evidence_revision = $4 ORDER BY row_no",
        )
        .bind(org)
        .bind(invoice_id)
        .bind(milestone)
        .bind(revision as i32)
        .fetch_all(&mut **tx)
        .await,
        t,
    )?;
    for r in &verdicts {
        let v = SignedVerdict {
            evidence_id: r.get("evidence_id"),
            source: r.get("source"),
            key_id: r.get("key_id"),
            pass: r.get("pass"),
            signed_at: r.get::<i64, _>("signed_at") as u64,
            signature: unhex(r.get::<String, _>("signature").as_str()).ok_or_else(bad)?,
        };
        ev.submit(&mut reg, &att, &v, r.get::<i64, _>("accepted_at") as u64)
            .map_err(|_| bad())?;
    }
    for r in &sources {
        if let Some(at) = r.get::<Option<i64>, _>("revoked_at") {
            reg.revoke(r.get("source"), r.get("key_id"), at as u64)
                .map_err(|_| bad())?;
        }
    }
    Ok((ev, reg, att))
}

async fn evidence_gate(
    tx: &mut Tx,
    org: &str,
    tre: &str,
    invoice_id: &str,
    item: &MilestoneDto,
    revision: u32,
    t: &str,
) -> Result<Option<EvidenceGate>, ApiError> {
    let Some(threshold) = item.threshold else {
        return Ok(None);
    };
    let (ev, reg, att) =
        load_evidence(tx, org, tre, invoice_id, &item.id, revision, threshold, t).await?;
    Ok(Some(ev.gate(&reg, &att)))
}

// ---- gates on the existing payment path ----

async fn order_of_invoice(
    tx: &mut Tx,
    org: &str,
    tre: &str,
    invoice_id: &str,
    t: &str,
) -> Result<Option<StoredOrder>, ApiError> {
    let id: Option<String> = db(
        sqlx::query_scalar(
            "SELECT id::text FROM orb_order WHERE org_id = $1::uuid AND invoice_id = $2::uuid",
        )
        .bind(org)
        .bind(invoice_id)
        .fetch_optional(&mut **tx)
        .await,
        t,
    )?;
    match id {
        Some(id) => load_order(tx, org, tre, &id, t).await.map(Some),
        None => Ok(None),
    }
}

/// What every payment step re-checks. An invoice with no order, milestone plan, dispute or ERP hold
/// passes unchanged. `new_work` adds the execution deadline, which never applies to money already sent.
async fn gate_common(
    tx: &mut Tx,
    rec: &InvoiceRec,
    payee_id: &str,
    now: Option<u64>,
    t: &str,
) -> Result<(), ApiError> {
    let (org, tre, inv) = (&rec.org_id, &rec.treasury_id, &rec.invoice.id);
    if let Some(o) = order_of_invoice(tx, org, tre, inv, t).await? {
        if o.order.gate() != OrderGate::Accepted {
            return Err(held(
                "The supplier has not accepted the current order terms.",
                "Record the supplier's signed decision.",
                t,
            ));
        }
        if o.payee_id != payee_id {
            return Err(held(
                "The payee is not the destination the supplier accepted.",
                "Pay the order's payee or revise the order.",
                t,
            ));
        }
        let payable = rec.invoice.amount.parse().unwrap_or(0);
        if matched(tx, org, &o, payable, t).await?.is_err() {
            return Err(held(
                "The order, invoice and delivery do not match.",
                "Read the order to see each difference.",
                t,
            ));
        }
        if now.is_some_and(|n| !o.deadlines.open(Step::Execution, n)) {
            return Err(held(
                "The execution deadline has passed.",
                "Revise the order with new deadlines.",
                t,
            ));
        }
    }
    let open: i64 = db(
        sqlx::query_scalar(
            "SELECT count(*) FROM orb_payment_dispute d JOIN orb_allocation a ON a.id = d.allocation_id \
             WHERE d.org_id = $1::uuid AND a.invoice_id = $2::uuid AND d.resolved_at IS NULL",
        )
        .bind(org)
        .bind(inv)
        .fetch_one(&mut **tx)
        .await,
        t,
    )?;
    if open > 0 {
        return Err(held(
            "A dispute is open on this invoice.",
            "Resolve the dispute first.",
            t,
        ));
    }
    if crate::c04::erp_holds(tx, org, inv, t).await? {
        return Err(held(
            "The ERP system holds this invoice.",
            "Reconcile the ERP status first.",
            t,
        ));
    }
    Ok(())
}

/// The milestone of one payment must exist and, when conditional, have its evidence.
async fn gate_milestone(
    tx: &mut Tx,
    st: &SupplierState,
    rec: &InvoiceRec,
    fact_id: &str,
    t: &str,
) -> Result<Option<(StoredPlan, String)>, ApiError> {
    let Some(p) = load_plan(tx, st, &rec.org_id, &rec.invoice.id, t).await? else {
        return Ok(None);
    };
    let id: Option<String> = db(
        sqlx::query_scalar(
            "SELECT milestone_id FROM orb_allocation_milestone \
             WHERE org_id = $1::uuid AND invoice_id = $2::uuid AND fact_id = $3",
        )
        .bind(&rec.org_id)
        .bind(&rec.invoice.id)
        .bind(fact_id)
        .fetch_optional(&mut **tx)
        .await,
        t,
    )?;
    let item = id
        .as_ref()
        .and_then(|id| p.items.iter().find(|i| &i.id == id))
        .cloned()
        .ok_or_else(|| {
            held(
                "This invoice is paid by milestone.",
                "Reserve the payment against one of its milestones.",
                t,
            )
        })?;
    let gate = evidence_gate(
        tx,
        &rec.org_id,
        &rec.treasury_id,
        &rec.invoice.id,
        &item,
        p.revision,
        t,
    )
    .await?;
    if gate.is_some_and(|g| g != EvidenceGate::Satisfied) {
        return Err(held(
            "The milestone's evidence is not sufficient.",
            "Read the milestones to see the evidence state.",
            t,
        ));
    }
    Ok(Some((p, item.id)))
}

/// Without a database no order, milestone, dispute or ERP link can exist, so there is nothing to hold.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn gate_reserve(
    backend: &BackendState,
    auth: &AuthState,
    st: &SupplierState,
    rec: &InvoiceRec,
    payee_id: &str,
    fact_id: &str,
    amount: u128,
    t: &str,
) -> Result<(), ApiError> {
    if backend.pg.is_none() {
        return Ok(());
    }
    let mut tx = tx(backend, &rec.org_id, t).await?;
    gate_common(&mut tx, rec, payee_id, Some(auth.now_secs()), t).await?;
    if let Some((p, id)) = gate_milestone(&mut tx, st, rec, fact_id, t).await? {
        let m = p.plan.items().iter().find(|m| m.id == id);
        let free = m.map_or(0, |m| {
            m.amount
                .saturating_sub(m.accepted)
                .saturating_sub(p.held.get(&id).copied().unwrap_or(0))
        });
        if amount > free {
            return Err(held(
                "The amount exceeds what the milestone still owes.",
                "Reserve no more than the milestone's unpaid amount.",
                t,
            ));
        }
    }
    Ok(())
}

pub(crate) async fn gate_dispatch(
    backend: &BackendState,
    st: &SupplierState,
    org: &str,
    allocation_id: &str,
    now: u64,
    t: &str,
) -> Result<(), ApiError> {
    if backend.pg.is_none() {
        return Ok(());
    }
    let Some(a) = st
        .allocations
        .get(allocation_id)
        .filter(|a| a.org_id == org)
    else {
        return Err(ApiError::not_found(t));
    };
    let rec = st
        .invoices
        .get(&a.invoice_id)
        .ok_or_else(|| ApiError::not_found(t))?;
    let mut tx = tx(backend, org, t).await?;
    gate_common(&mut tx, rec, &a.payee_id, Some(now), t).await?;
    gate_milestone(&mut tx, st, rec, &a.fact_id, t).await?;
    Ok(())
}

pub(crate) async fn gate_accept(
    backend: &BackendState,
    st: &SupplierState,
    rec: &InvoiceRec,
    alloc: &AllocRec,
    accepted: u128,
    t: &str,
) -> Result<(), ApiError> {
    if backend.pg.is_none() {
        return Ok(());
    }
    let mut tx = tx(backend, &rec.org_id, t).await?;
    gate_common(&mut tx, rec, &alloc.payee_id, None, t).await?;
    if let Some((p, id)) = gate_milestone(&mut tx, st, rec, &alloc.fact_id, t).await? {
        let mut plan = p.plan;
        plan.accept(p.revision, &id, accepted).map_err(|_| {
            held(
                "The amount exceeds what the milestone still owes.",
                "Accept no more than the milestone's unpaid amount.",
                t,
            )
        })?;
    }
    Ok(())
}

/// Record which milestone a payment pays, before its allocation exists. A row without an allocation
/// means nothing, so an earlier failed attempt may be overwritten.
pub(crate) async fn bind_milestone(
    backend: &BackendState,
    st: &SupplierState,
    org: &str,
    invoice_id: &str,
    fact_id: &str,
    milestone_id: &str,
    t: &str,
) -> Result<(), ApiError> {
    label(milestone_id, 64, t)?;
    let mut tx = tx(backend, org, t).await?;
    let known = load_plan(&mut tx, st, org, invoice_id, t)
        .await?
        .is_some_and(|p| p.items.iter().any(|i| i.id == milestone_id));
    if !known || unhex::<32>(fact_id).is_none() {
        return Err(ApiError::invalid_request(t));
    }
    let used = st
        .allocations
        .values()
        .any(|a| a.invoice_id == invoice_id && a.fact_id == fact_id);
    let sql = if used {
        // The allocation exists: the recorded milestone never moves.
        "INSERT INTO orb_allocation_milestone (org_id, invoice_id, fact_id, milestone_id) \
         VALUES ($1::uuid, $2::uuid, $3, $4) ON CONFLICT DO NOTHING"
    } else {
        "INSERT INTO orb_allocation_milestone (org_id, invoice_id, fact_id, milestone_id) \
         VALUES ($1::uuid, $2::uuid, $3, $4) ON CONFLICT (org_id, invoice_id, fact_id) \
         DO UPDATE SET milestone_id = EXCLUDED.milestone_id"
    };
    db(
        sqlx::query(sql)
            .bind(org)
            .bind(invoice_id)
            .bind(fact_id)
            .bind(milestone_id)
            .execute(&mut *tx)
            .await,
        t,
    )?;
    db(tx.commit().await, t)
}

// ---- signing state ----

/// The intent's finalized on-chain void is applied, so its prepared dispatch can never execute. The
/// void lives in the Stellar policy contract: it proves nothing about bytes prepared for another chain.
pub(crate) fn voided(s: &crate::treasury::BackendStore, intent: &str) -> bool {
    let of = || s.preparations.values().filter(|p| p.subject_id == intent);
    of().any(|p| p.phase == Phase::Void && p.projection_state == "APPLIED")
        && of().all(|p| {
            p.phase != Phase::Dispatch
                || p.network == orbitra_rail_common::NetworkId::StellarTestnet
        })
}

/// Where a held payment stands, judged only from stored signing state. A proof is returned only when
/// the bytes provably never left, or can never execute, or the sent transaction is recorded as a
/// finalized source failure. A dispatch preparation counts as a handoff until its intent is voided on
/// chain: the wallet may have signed and sent it.
pub(crate) fn signing_stage(
    s: &crate::treasury::BackendStore,
    a: &AllocRec,
) -> (Stage, Option<UnusedProof>, Option<u64>) {
    let mut out = (Stage::Reserved, Some(UnusedProof::NeverHandedOff), None);
    for g in s.intents.values().filter(|g| {
        g.intent.org_id == a.org_id
            && (g.intent.digest == a.leg_id
                || g.provider_message.as_ref().is_some_and(|m| {
                    crate::treasury::settlement_fact_id(&a.org_id, &g.intent.id, &m.message_key)
                        == a.fact_id
                }))
    }) {
        let status = &g.intent.status;
        if *status == Status::Completed || *status == Status::Reclaimed {
            return (Stage::Settled, None, g.funded_at_secs);
        }
        if g.funded_at_secs.is_some() {
            return (Stage::Funded, None, g.funded_at_secs);
        }
        if voided(s, &g.intent.id) {
            continue;
        }
        let dispatch: Vec<_> = g
            .attempts
            .iter()
            .filter(|t| t.phase == Phase::Dispatch)
            .collect();
        let failed = !dispatch.is_empty()
            && dispatch
                .iter()
                .all(|t| t.state == AttemptState::FailedSource);
        if *status == Status::SubmissionUnknown
            || g.attempts
                .iter()
                .any(|t| t.state == AttemptState::SubmissionUnknown)
        {
            return (Stage::SubmissionUnknown, None, None);
        }
        if failed && *status == Status::FailedSource {
            out = (
                Stage::SubmissionUnknown,
                Some(UnusedProof::FinalizedFailure),
                None,
            );
        } else if !g.chain_txs.is_empty() || !dispatch.is_empty() {
            return (Stage::InFlight, None, None);
        } else if s
            .preparations
            .values()
            .any(|p| p.subject_id == g.intent.id && p.phase == Phase::Dispatch)
        {
            return (Stage::SubmissionUnknown, None, None);
        }
    }
    out
}

/// The one rule for releasing a hold: proof that its payment never left. A prepared dispatch or an
/// unknown outcome is no proof. Every path to `AllocState::Released` goes through here.
pub(crate) async fn check_releasable(
    backend: &BackendState,
    a: &AllocRec,
    t: &str,
) -> Result<(), ApiError> {
    let (stage, proof, _) = {
        let s = backend.store.read().expect("backend read lock");
        signing_stage(&s, a)
    };
    let unused = matches!(
        (stage, proof),
        (Stage::Reserved, Some(UnusedProof::NeverHandedOff))
            | (
                Stage::SubmissionUnknown,
                Some(UnusedProof::FinalizedFailure)
            )
    );
    if !unused {
        return Err(held(
            "There is no proof that this payment was never sent.",
            stage.explain(),
            t,
        ));
    }
    if stage == Stage::Reserved && backend.pg.is_some() {
        // The cache may lag another process: ask the stored signing state as well.
        let mut tx = tx(backend, &a.org_id, t).await?;
        let handed: bool = db(
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM orb_intent i WHERE i.org_id = $1::uuid AND i.digest = $2 \
                 AND (EXISTS (SELECT 1 FROM orb_preparation p WHERE p.org_id = i.org_id \
                        AND p.subject_id = i.id AND p.phase = 'DISPATCH') \
                   OR EXISTS (SELECT 1 FROM orb_execution_attempt e WHERE e.org_id = i.org_id \
                        AND e.intent_id = i.id AND e.phase = 'DISPATCH')) \
                 AND NOT (EXISTS (SELECT 1 FROM orb_preparation v WHERE v.org_id = i.org_id \
                        AND v.subject_id = i.id AND v.phase = 'VOID' AND v.projection_state = 'APPLIED') \
                   AND NOT EXISTS (SELECT 1 FROM orb_preparation f WHERE f.org_id = i.org_id \
                        AND f.subject_id = i.id AND f.phase = 'DISPATCH' AND f.network <> 'stellar:testnet')))",
            )
            .bind(&a.org_id)
            .bind(&a.leg_id)
            .fetch_one(&mut *tx)
            .await,
            t,
        )?;
        if handed {
            return Err(held(
                "There is no proof that this payment was never sent.",
                Stage::SubmissionUnknown.explain(),
                t,
            ));
        }
    }
    Ok(())
}

/// Clock for the dispatch re-checks that have no `AuthState`. Production auth uses the same one.
pub(crate) fn system_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(u64::MAX, |d| d.as_secs())
}

// ---- routes ----

pub fn routes() -> axum::Router<AppState> {
    let base = "/api/v1/treasuries/{treasuryId}";
    axum::Router::new()
        .route(&format!("{base}/orders"), post(create_order))
        .route(&format!("{base}/orders/{{orderId}}"), get(get_order))
        .route(
            &format!("{base}/orders/{{orderId}}/revisions"),
            post(revise_order),
        )
        .route(
            &format!("{base}/orders/{{orderId}}/decision"),
            post(decide_order),
        )
        .route(
            &format!("{base}/orders/{{orderId}}/invoice"),
            post(link_invoice),
        )
        .route(
            &format!("{base}/orders/{{orderId}}/documents"),
            post(add_document),
        )
        .route(
            &format!("{base}/invoices/{{invoiceId}}/milestones"),
            post(put_milestones).get(get_milestones),
        )
        .route(
            &format!("{base}/invoices/{{invoiceId}}/milestones/{{milestoneId}}/verdicts"),
            post(add_verdict),
        )
        .route(&format!("{base}/milestone-sources"), post(add_source))
        .route(
            &format!("{base}/milestone-sources/{{sourceId}}/revoke"),
            post(revoke_source),
        )
        .route(
            &format!("{base}/invoice-batches/dry-run"),
            post(batch_dry_run),
        )
        .route(&format!("{base}/invoice-batches"), post(batch_commit))
        .route(
            &format!("{base}/allocations/{{allocationId}}/rights"),
            get(rights),
        )
        .route(
            &format!("{base}/allocations/{{allocationId}}/cancel"),
            post(cancel),
        )
        .route(
            &format!("{base}/allocations/{{allocationId}}/disputes"),
            post(open_dispute),
        )
        .route(
            &format!("{base}/disputes/{{disputeId}}/resolve"),
            post(resolve_dispute),
        )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TermsInput {
    supplier_id: String,
    payee_id: String,
    currency: String,
    lines: Vec<LineDto>,
    deliver_by: u64,
    accept_by: u64,
    evidence_by: u64,
    execute_by: u64,
    /// Required when revising: the revision being replaced.
    #[serde(default)]
    expected_revision: Option<u32>,
}

/// The terms' destination is the address of a verified Stellar payee, whose key signs for the
/// supplier. Returns that address after checking the supplier, payee and currency.
async fn verified_destination(c: &Call, b: &TermsInput) -> Result<String, ApiError> {
    uuid(&b.supplier_id, &c.t)?;
    uuid(&b.payee_id, &c.t)?;
    label(&b.currency, 150, &c.t)?;
    let st = crate::suppliers::lock_state(&c.backend, &c.org, &c.t).await?;
    let supplier = st
        .suppliers
        .get(&b.supplier_id)
        .filter(|s| s.org_id == c.org && s.supplier.treasury_id == c.tre)
        .ok_or_else(|| ApiError::not_found(&*c.t))?;
    let payee = st
        .payees
        .get(&b.payee_id)
        .filter(|p| p.org_id == c.org && p.payee.supplier_id == b.supplier_id)
        .ok_or_else(|| ApiError::not_found(&*c.t))?;
    if supplier.supplier.status != SupplierStatus::Verified {
        return Err(ApiError::payee_stale(&*c.t));
    }
    crate::suppliers::check_payee_approvable(&st, &c.org, &b.payee_id, &c.t)?;
    if payee.payee.asset != b.currency || stellar_key(&payee.payee.address).is_none() {
        return Err(held(
            "Orders need a verified Stellar payee paid in the order's currency.",
            "Choose a payee for this currency.",
            &c.t,
        ));
    }
    Ok(payee.payee.address.clone())
}

async fn insert_revision(
    c: &Call,
    tx: &mut Tx,
    order_id: &str,
    revision: u32,
    destination: &str,
    b: &TermsInput,
) -> Result<[u8; 32], ApiError> {
    let t = &c.t;
    let lines = lines_in(&b.lines, t)?;
    let now = c.now();
    let d = Deadlines::new(b.accept_by, b.evidence_by, b.execute_by)
        .filter(|d| d.open(Step::Acceptance, now))
        .ok_or_else(|| ApiError::invalid_request(&**t))?;
    let terms = OrderTerms {
        org_id: c.org.clone(),
        order_id: order_id.to_owned(),
        supplier_id: b.supplier_id.clone(),
        revision,
        currency: b.currency.clone(),
        lines,
        destination: destination.to_owned(),
        deliver_by: b.deliver_by,
    };
    let digest = terms.digest();
    db(
        sqlx::query(
            "INSERT INTO orb_order_revision (org_id, order_id, revision, payee_id, currency, \
             destination, lines, deliver_by, accept_by, evidence_by, execute_by, terms_digest, \
             created_by, created_at) VALUES ($1::uuid, $2::uuid, $3, $4::uuid, $5, $6, $7::jsonb, \
             $8, $9, $10, $11, $12, $13::uuid, $14)",
        )
        .bind(&c.org)
        .bind(order_id)
        .bind(revision as i32)
        .bind(&b.payee_id)
        .bind(&b.currency)
        .bind(destination)
        .bind(json!(lines_out(&terms.lines)).to_string())
        .bind(secs(b.deliver_by, t)?)
        .bind(secs(d.acceptance, t)?)
        .bind(secs(d.evidence, t)?)
        .bind(secs(d.execution, t)?)
        .bind(hash(&digest))
        .bind(&c.user.id)
        .bind(secs(now, t)?)
        .execute(&mut **tx)
        .await,
        t,
    )?;
    Ok(digest)
}

async fn create_order(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, TermsInput) =
        match Call::write(&state, &tre, req, Permission::HumanWrite, "createOrder").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    let destination = verified_destination(&c, &b).await?;
    let id = c.auth.new_uuid();
    let mut tx = c.tx().await?;
    db(
        sqlx::query(
            "INSERT INTO orb_order (id, org_id, treasury_id, supplier_id, created_by, created_at) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid, $6)",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.supplier_id)
        .bind(&c.user.id)
        .bind(secs(c.now(), &c.t)?)
        .execute(&mut *tx)
        .await,
        &c.t,
    )?;
    let digest = insert_revision(&c, &mut tx, &id, 1, &destination, &b).await?;
    db(tx.commit().await, &c.t)?;
    c.audit("ORDER_CREATED", &id);
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"id": id, "revision": 1, "termsDigest": hash(&digest), "destination": destination}),
    ))
}

async fn revise_order(
    State(state): State<AppState>,
    Path((tre, order_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, TermsInput) =
        match Call::write(&state, &tre, req, Permission::HumanWrite, "reviseOrder").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    uuid(&order_id, &c.t)?;
    let destination = verified_destination(&c, &b).await?;
    let mut tx = c.tx().await?;
    let o = load_order(&mut tx, &c.org, &c.tre, &order_id, &c.t).await?;
    let cur = o.order.terms().revision;
    if b.expected_revision != Some(cur) || b.supplier_id != o.order.terms().supplier_id {
        return Err(state_conflict(&*c.t));
    }
    let next = cur.checked_add(1).ok_or_else(|| state_conflict(&*c.t))?;
    let digest = insert_revision(&c, &mut tx, &order_id, next, &destination, &b).await?;
    db(tx.commit().await, &c.t)?;
    c.audit("ORDER_REVISED", &order_id);
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"id": order_id, "revision": next, "termsDigest": hash(&digest), "destination": destination}),
    ))
}

async fn get_order(
    State(state): State<AppState>,
    Path((tre, order_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanAuditExport).await?;
    uuid(&order_id, &c.t)?;
    let st = crate::suppliers::lock_state(&c.backend, &c.org, &c.t).await?;
    let mut tx = c.tx().await?;
    let o = load_order(&mut tx, &c.org, &c.tre, &order_id, &c.t).await?;
    let payable = o
        .invoice_id
        .as_ref()
        .and_then(|i| st.invoices.get(i))
        .and_then(|i| i.invoice.amount.parse::<u128>().ok());
    let result = match payable {
        Some(p) => matched(&mut tx, &c.org, &o, p, &c.t).await?,
        None => Err(vec![json!({"field": "invoiceMissing"})]),
    };
    let terms = o.order.terms();
    let gate = match o.order.gate() {
        OrderGate::AwaitingSupplier => "AWAITING_SUPPLIER",
        OrderGate::RejectedBySupplier => "REJECTED_BY_SUPPLIER",
        OrderGate::Accepted => "ACCEPTED",
    };
    let now = c.now();
    Ok(c.reply(
        StatusCode::OK,
        json!({
            "id": o.id, "supplierId": terms.supplier_id, "payeeId": o.payee_id,
            "invoiceId": o.invoice_id, "revision": terms.revision, "currency": terms.currency,
            "destination": terms.destination, "lines": lines_out(&terms.lines),
            "termsDigest": hash(&terms.digest()), "supplierGate": gate,
            "matched": result.is_ok(), "mismatches": result.err().unwrap_or_default(),
            "deliverBy": o.deliver_by,
            "acceptBy": o.deadlines.acceptance, "evidenceBy": o.deadlines.evidence,
            "executeBy": o.deadlines.execution,
            "open": {"acceptance": o.deadlines.open(Step::Acceptance, now),
                     "evidence": o.deadlines.open(Step::Evidence, now),
                     "execution": o.deadlines.open(Step::Execution, now)},
        }),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DecisionInput {
    terms_digest: String,
    verdict: String,
    signed_at: u64,
    signature: String,
}

async fn decide_order(
    State(state): State<AppState>,
    Path((tre, order_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, DecisionInput) =
        match Call::write(&state, &tre, req, Permission::HumanWrite, "decideOrder").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    uuid(&order_id, &c.t)?;
    let t = &c.t;
    let verdict = match b.verdict.as_str() {
        "ACCEPT" => Verdict::Accept,
        "REJECT" => Verdict::Reject,
        _ => return Err(ApiError::invalid_request(&**t)),
    };
    let d = SupplierDecision {
        terms_digest: unhex(&b.terms_digest).ok_or_else(|| ApiError::invalid_request(&**t))?,
        verdict,
        signed_at: b.signed_at,
        signature: unhex(&b.signature).ok_or_else(|| ApiError::invalid_request(&**t))?,
    };
    let mut tx = c.tx().await?;
    let mut o = load_order(&mut tx, &c.org, &c.tre, &order_id, t).await?;
    let fresh = o.order.gate() == OrderGate::AwaitingSupplier;
    let now = c.now();
    o.order.decide(d, now).map_err(|e| match e {
        OrderError::BadSignature | OrderError::SignedInFuture => ApiError::invalid_proof(&**t),
        _ => held(
            "The terms changed or already have the opposite decision.",
            "Read the order and have the supplier sign the current revision.",
            t,
        ),
    })?;
    if fresh {
        if !o.deadlines.open(Step::Acceptance, now) {
            return Err(held(
                "The acceptance deadline has passed.",
                "Revise the order with a new deadline.",
                t,
            ));
        }
        db(
            sqlx::query(
                "UPDATE orb_order_revision SET verdict = $4, signed_at = $5, signature = $6, \
                 decided_at = $7 WHERE org_id = $1::uuid AND order_id = $2::uuid AND revision = $3 \
                 AND verdict IS NULL",
            )
            .bind(&c.org)
            .bind(&order_id)
            .bind(o.order.terms().revision as i32)
            .bind(&b.verdict)
            .bind(secs(b.signed_at, t)?)
            .bind(b.signature.trim_start_matches("0x"))
            .bind(secs(now, t)?)
            .execute(&mut *tx)
            .await,
            t,
        )?;
        db(tx.commit().await, t)?;
        c.audit("ORDER_DECIDED", &order_id);
    }
    Ok(c.reply(
        StatusCode::OK,
        json!({"id": order_id, "revision": o.order.terms().revision, "verdict": b.verdict}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LinkInput {
    invoice_id: String,
}

async fn link_invoice(
    State(state): State<AppState>,
    Path((tre, order_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, LinkInput) = match Call::write(
        &state,
        &tre,
        req,
        Permission::HumanWrite,
        "linkOrderInvoice",
    )
    .await?
    {
        Ok(v) => v,
        Err(cached) => return Ok(cached),
    };
    uuid(&order_id, &c.t)?;
    uuid(&b.invoice_id, &c.t)?;
    let st = crate::suppliers::lock_state(&c.backend, &c.org, &c.t).await?;
    let inv = st
        .invoices
        .get(&b.invoice_id)
        .filter(|i| i.org_id == c.org && i.treasury_id == c.tre)
        .ok_or_else(|| ApiError::not_found(&*c.t))?;
    let mut tx = c.tx().await?;
    let o = load_order(&mut tx, &c.org, &c.tre, &order_id, &c.t).await?;
    if o.invoice_id.as_deref() != Some(b.invoice_id.as_str()) {
        let terms = o.order.terms();
        // An invoice that already has money held cannot gain conditions after the fact.
        let busy = st
            .allocations
            .values()
            .any(|a| a.invoice_id == b.invoice_id && a.state != AllocState::Released);
        let taken = order_of_invoice(&mut tx, &c.org, &c.tre, &b.invoice_id, &c.t)
            .await?
            .is_some();
        if o.invoice_id.is_some()
            || busy
            || taken
            || inv.invoice.supplier_id != terms.supplier_id
            || inv.invoice.asset != terms.currency
        {
            return Err(state_conflict(&*c.t));
        }
        db(
            sqlx::query(
                "UPDATE orb_order SET invoice_id = $3::uuid \
                 WHERE org_id = $1::uuid AND id = $2::uuid AND invoice_id IS NULL",
            )
            .bind(&c.org)
            .bind(&order_id)
            .bind(&b.invoice_id)
            .execute(&mut *tx)
            .await,
            &c.t,
        )?;
        db(tx.commit().await, &c.t)?;
        c.audit("ORDER_INVOICE_LINKED", &order_id);
    }
    Ok(c.reply(
        StatusCode::OK,
        json!({"id": order_id, "invoiceId": b.invoice_id}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DocumentInput {
    kind: String,
    supplier_id: String,
    currency: String,
    lines: Vec<LineDto>,
    signature: String,
}

async fn add_document(
    State(state): State<AppState>,
    Path((tre, order_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, DocumentInput) = match Call::write(
        &state,
        &tre,
        req,
        Permission::HumanWrite,
        "addTradeDocument",
    )
    .await?
    {
        Ok(v) => v,
        Err(cached) => return Ok(cached),
    };
    uuid(&order_id, &c.t)?;
    let t = &c.t;
    let kind = match b.kind.as_str() {
        "INVOICE" => DocKind::Invoice,
        "DELIVERY" => DocKind::Delivery,
        _ => return Err(ApiError::invalid_request(&**t)),
    };
    label(&b.supplier_id, 64, t)?;
    label(&b.currency, 150, t)?;
    let lines = lines_in(&b.lines, t)?;
    let mut tx = c.tx().await?;
    let o = load_order(&mut tx, &c.org, &c.tre, &order_id, t).await?;
    // The supplier signs its invoice. The buyer's receiver signs delivery with their own wallet,
    // and may not be the person who raised the order.
    let signer = match kind {
        DocKind::Invoice => o.order.terms().destination.clone(),
        DocKind::Delivery if o.created_by == c.user.id => {
            return Err(ApiError::duty_conflict(&**t))
        }
        DocKind::Delivery => c.user.wallet.clone(),
    };
    let doc = Document {
        kind,
        org_id: c.org.clone(),
        order_id: order_id.clone(),
        supplier_id: b.supplier_id.clone(),
        currency: b.currency.clone(),
        lines,
    };
    let digest = doc.digest();
    let sig: [u8; 64] = unhex(&b.signature).ok_or_else(|| ApiError::invalid_request(&**t))?;
    let key = stellar_key(&signer).ok_or_else(|| ApiError::invalid_proof(&**t))?;
    let stored = lines_out(&doc.lines);
    doc.authenticate(&key, &sig)
        .ok_or_else(|| ApiError::invalid_proof(&**t))?;
    db(
        sqlx::query(
            "INSERT INTO orb_trade_document (org_id, order_id, revision, kind, digest, supplier_id, \
             currency, lines, signer, signature, created_by, created_at) VALUES ($1::uuid, \
             $2::uuid, $3, $4, $5, $6, $7, $8::jsonb, $9, $10, $11::uuid, $12)",
        )
        .bind(&c.org)
        .bind(&order_id)
        .bind(o.order.terms().revision as i32)
        .bind(&b.kind)
        .bind(hash(&digest))
        .bind(&b.supplier_id)
        .bind(&b.currency)
        .bind(json!(stored).to_string())
        .bind(&signer)
        .bind(b.signature.trim_start_matches("0x"))
        .bind(&c.user.id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    c.audit("TRADE_DOCUMENT_ADDED", &order_id);
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"orderId": order_id, "kind": b.kind, "revision": o.order.terms().revision,
               "digest": hash(&digest)}),
    ))
}

/// The invoice of the path treasury, or 404.
fn scoped_invoice<'a>(
    c: &Call,
    st: &'a SupplierState,
    invoice_id: &str,
) -> Result<&'a InvoiceRec, ApiError> {
    uuid(invoice_id, &c.t)?;
    st.invoices
        .get(invoice_id)
        .filter(|i| i.org_id == c.org && i.treasury_id == c.tre)
        .ok_or_else(|| ApiError::not_found(&*c.t))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MilestonesInput {
    /// 0 creates the plan.
    expected_revision: u32,
    items: Vec<MilestoneDto>,
}

async fn put_milestones(
    State(state): State<AppState>,
    Path((tre, invoice_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, MilestonesInput) =
        match Call::write(&state, &tre, req, Permission::HumanWrite, "putMilestones").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    let t = &c.t;
    if b.items.is_empty() || b.items.len() > 50 {
        return Err(ApiError::invalid_request(&**t));
    }
    let mut pairs = Vec::with_capacity(b.items.len());
    for i in &b.items {
        label(&i.id, 64, t)?;
        if i.threshold.is_some_and(|n| !(2..=16).contains(&n)) {
            return Err(ApiError::invalid_request(&**t));
        }
        pairs.push((i.id.as_str(), amount(&i.amount, t)?));
    }
    let st = crate::suppliers::lock_state(&c.backend, &c.org, t).await?;
    let inv = scoped_invoice(&c, &st, &invoice_id)?;
    let face: u128 = inv
        .invoice
        .amount
        .parse()
        .map_err(|_| ApiError::dependency_unavailable(&**t))?;
    let mut tx = c.tx().await?;
    let refused = |e| match e {
        MilestoneError::Overpayment => api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::InvalidAmount,
            "The milestones exceed the invoice amount.",
            "Keep the total within the invoice amount.",
            t.clone(),
        ),
        MilestoneError::StaleRevision | MilestoneError::AcceptedInstallment => held(
            "The plan changed, or a paid or held installment would change.",
            "Read the plan and keep those installments.",
            t,
        ),
        _ => ApiError::invalid_request(&**t),
    };
    let revision = match load_plan(&mut tx, &st, &c.org, &invoice_id, t).await? {
        None => {
            // Money already held or accepted was never bound to a milestone.
            let paid = st
                .allocations
                .values()
                .any(|a| a.invoice_id == invoice_id && a.state != AllocState::Released);
            if b.expected_revision != 0 || paid {
                return Err(state_conflict(&**t));
            }
            MilestonePlan::new(face, &pairs)
                .map_err(refused)?
                .revision()
        }
        Some(p) => {
            let mut plan = p.plan;
            // A held payment fixes its installment exactly like an accepted one.
            for m in &mut plan.items {
                m.accepted += p.held.get(&m.id).copied().unwrap_or(0);
            }
            plan.amend(b.expected_revision, face, &pairs)
                .map_err(refused)?;
            // An evidence condition only tightens: dropping, lowering or moving money out from
            // under it would let one operator pay without the evidence.
            let weakened = p.items.iter().any(|old| {
                old.threshold.is_some()
                    && !b.items.iter().zip(&pairs).any(|(n, (_, amount))| {
                        n.id == old.id
                            && n.threshold >= old.threshold
                            && old.amount.parse::<u128>().is_ok_and(|a| *amount >= a)
                    })
            });
            if weakened {
                return Err(held(
                    "An evidence condition cannot be removed or weakened.",
                    "Keep that installment, its amount and its threshold.",
                    t,
                ));
            }
            let moved = p.items.iter().any(|old| {
                p.held.contains_key(&old.id)
                    && !b
                        .items
                        .iter()
                        .any(|n| n.id == old.id && n.threshold == old.threshold)
            });
            if moved {
                return Err(state_conflict(&**t));
            }
            plan.revision()
        }
    };
    db(
        sqlx::query(
            "INSERT INTO orb_milestone_plan (org_id, invoice_id, revision, items, created_by, \
             created_at) VALUES ($1::uuid, $2::uuid, $3, $4::jsonb, $5::uuid, $6)",
        )
        .bind(&c.org)
        .bind(&invoice_id)
        .bind(revision as i32)
        .bind(json!(b.items).to_string())
        .bind(&c.user.id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    c.audit("MILESTONES_SET", &invoice_id);
    Ok(c.reply(
        StatusCode::OK,
        json!({"invoiceId": invoice_id, "revision": revision}),
    ))
}

fn gate_name(g: Option<EvidenceGate>) -> &'static str {
    match g {
        None => "NOT_REQUIRED",
        Some(EvidenceGate::Pending { .. }) => "PENDING",
        Some(EvidenceGate::Satisfied) => "SATISFIED",
        Some(EvidenceGate::NotMet) => "NOT_MET",
        Some(EvidenceGate::Dispute) => "DISPUTE",
        Some(EvidenceGate::UnderReview) => "UNDER_REVIEW",
    }
}

async fn get_milestones(
    State(state): State<AppState>,
    Path((tre, invoice_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanAuditExport).await?;
    let st = crate::suppliers::lock_state(&c.backend, &c.org, &c.t).await?;
    scoped_invoice(&c, &st, &invoice_id)?;
    let mut tx = c.tx().await?;
    let p = load_plan(&mut tx, &st, &c.org, &invoice_id, &c.t)
        .await?
        .ok_or_else(|| ApiError::not_found(&*c.t))?;
    let mut items = Vec::new();
    for (i, m) in p.items.iter().zip(p.plan.items()) {
        let gate = evidence_gate(&mut tx, &c.org, &c.tre, &invoice_id, i, p.revision, &c.t).await?;
        items.push(
            json!({"id": i.id, "amount": i.amount, "threshold": i.threshold,
            "accepted": m.accepted.to_string(),
            "held": p.held.get(&i.id).copied().unwrap_or(0).to_string(),
            "evidence": gate_name(gate)}),
        );
    }
    Ok(c.reply(
        StatusCode::OK,
        json!({"invoiceId": invoice_id, "revision": p.revision, "items": items,
               "remainder": p.plan.remainder().to_string(), "due": p.plan.due().to_string()}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SourceInput {
    source: String,
    key_id: String,
    operator: String,
    #[serde(default)]
    correlation_group: Option<String>,
    public_key: String,
    valid_from: u64,
}

async fn add_source(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, SourceInput) =
        match Call::write(&state, &tre, req, Permission::Admin, "addMilestoneSource").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    let t = &c.t;
    for v in [&b.source, &b.key_id, &b.operator] {
        label(v, 64, t)?;
    }
    if let Some(g) = &b.correlation_group {
        label(g, 64, t)?;
    }
    unhex::<32>(&b.public_key)
        .and_then(|k| VerifyingKey::from_bytes(&k).ok())
        .ok_or_else(|| ApiError::invalid_request(&**t))?;
    let id = c.auth.new_uuid();
    let mut tx = c.tx().await?;
    let done = db(
        sqlx::query(
            "INSERT INTO orb_milestone_source (id, org_id, treasury_id, source, key_id, operator, \
             correlation_group, public_key, valid_from, created_by, created_at) VALUES ($1::uuid, \
             $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9, $10::uuid, $11) ON CONFLICT DO NOTHING",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.source)
        .bind(&b.key_id)
        .bind(&b.operator)
        .bind(&b.correlation_group)
        .bind(b.public_key.trim_start_matches("0x"))
        .bind(secs(b.valid_from, t)?)
        .bind(&c.user.id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    if done.rows_affected() == 0 {
        return Err(state_conflict(&**t));
    }
    db(tx.commit().await, t)?;
    c.audit("MILESTONE_SOURCE_ADDED", &id);
    Ok(c.reply(StatusCode::CREATED, json!({"id": id})))
}

async fn revoke_source(
    State(state): State<AppState>,
    Path((tre, source_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, _): (Call, Value) = match Call::write(
        &state,
        &tre,
        req,
        Permission::Admin,
        "revokeMilestoneSource",
    )
    .await?
    {
        Ok(v) => v,
        Err(cached) => return Ok(cached),
    };
    uuid(&source_id, &c.t)?;
    let mut tx = c.tx().await?;
    // The first revocation time wins.
    let at: Option<i64> = db(
        sqlx::query_scalar(
            "UPDATE orb_milestone_source SET revoked_at = COALESCE(revoked_at, $4) \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid \
             RETURNING revoked_at",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&source_id)
        .bind(secs(c.now(), &c.t)?)
        .fetch_optional(&mut *tx)
        .await,
        &c.t,
    )?;
    let at = at.ok_or_else(|| ApiError::not_found(&*c.t))?;
    db(tx.commit().await, &c.t)?;
    c.audit("MILESTONE_SOURCE_REVOKED", &source_id);
    Ok(c.reply(StatusCode::OK, json!({"id": source_id, "revokedAt": at})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VerdictInput {
    evidence_id: String,
    /// The plan revision the source signed.
    revision: u32,
    source: String,
    key_id: String,
    pass: bool,
    signed_at: u64,
    signature: String,
}

async fn add_verdict(
    State(state): State<AppState>,
    Path((tre, invoice_id, milestone_id)): Path<(String, String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, VerdictInput) =
        match Call::write(&state, &tre, req, Permission::HumanWrite, "addVerdict").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    let t = &c.t;
    uuid(&b.evidence_id, t)?;
    let st = crate::suppliers::lock_state(&c.backend, &c.org, t).await?;
    scoped_invoice(&c, &st, &invoice_id)?;
    let mut tx = c.tx().await?;
    let p = load_plan(&mut tx, &st, &c.org, &invoice_id, t)
        .await?
        .ok_or_else(|| ApiError::not_found(&**t))?;
    let item = p
        .items
        .iter()
        .find(|i| i.id == milestone_id)
        .ok_or_else(|| ApiError::not_found(&**t))?;
    let threshold = item
        .threshold
        .filter(|_| b.revision == p.revision)
        .ok_or_else(|| state_conflict(&**t))?;
    let now = c.now();
    if let Some(o) = order_of_invoice(&mut tx, &c.org, &c.tre, &invoice_id, t).await? {
        if !o.deadlines.open(Step::Evidence, now) {
            return Err(held(
                "The evidence deadline has passed.",
                "Revise the order with a new deadline.",
                t,
            ));
        }
    }
    let (mut ev, mut reg, att) = load_evidence(
        &mut tx,
        &c.org,
        &c.tre,
        &invoice_id,
        &milestone_id,
        p.revision,
        threshold,
        t,
    )
    .await?;
    let v = SignedVerdict {
        evidence_id: b.evidence_id.clone(),
        source: b.source.clone(),
        key_id: b.key_id.clone(),
        pass: b.pass,
        signed_at: b.signed_at,
        signature: unhex(&b.signature).ok_or_else(|| ApiError::invalid_request(&**t))?,
    };
    if b.signed_at > now {
        return Err(ApiError::invalid_proof(&**t));
    }
    ev.submit(&mut reg, &att, &v, now).map_err(|e| match e {
        VerdictError::Registry(RegistryError::DuplicateEvidence) => state_conflict(&**t),
        _ => ApiError::invalid_proof(&**t),
    })?;
    let gate = gate_name(Some(ev.gate(&reg, &att)));
    let done = db(
        sqlx::query(
            "INSERT INTO orb_milestone_verdict (org_id, evidence_id, invoice_id, milestone_id, \
             evidence_revision, source, key_id, pass, signed_at, signature, accepted_at) VALUES \
             ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9, $10, $11) \
             ON CONFLICT DO NOTHING",
        )
        .bind(&c.org)
        .bind(&b.evidence_id)
        .bind(&invoice_id)
        .bind(&milestone_id)
        .bind(p.revision as i32)
        .bind(&b.source)
        .bind(&b.key_id)
        .bind(b.pass)
        .bind(secs(b.signed_at, t)?)
        .bind(b.signature.trim_start_matches("0x"))
        .bind(secs(now, t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    if done.rows_affected() == 0 {
        return Err(state_conflict(&**t));
    }
    db(tx.commit().await, t)?;
    c.audit("MILESTONE_VERDICT_ADDED", &invoice_id);
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"milestoneId": milestone_id, "evidence": gate}),
    ))
}

// ---- CSV batches ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BatchInput {
    csv: String,
    /// Absent on the dry run; the dry run's digest on commit.
    #[serde(default)]
    digest: Option<String>,
}

fn batch_error(e: BatchError, t: &str) -> ApiError {
    match e {
        BatchError::StaleDigest => held(
            "The file or a row outcome changed after the dry run.",
            "Run the dry run again and approve the new digest.",
            t,
        ),
        _ => ApiError::invalid_request(t),
    }
}

fn place(
    st: &SupplierState,
    org: &str,
    tre: &str,
    row: &CreateInvoiceInput,
) -> Result<Placement, &'static str> {
    crate::suppliers::preview_row(st, org, tre, row).map(|existing| match existing {
        Some(_) => Placement::Duplicate,
        None => Placement::New,
    })
}

fn rows_json(results: &[RowResult]) -> Value {
    results
        .iter()
        .map(|r| json!({"row": r.row, "reason": r.reason}))
        .collect()
}

async fn batch_dry_run(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, BatchInput) = match Call::write(
        &state,
        &tre,
        req,
        Permission::HumanWrite,
        "dryRunInvoiceBatch",
    )
    .await?
    {
        Ok(v) => v,
        Err(cached) => return Ok(cached),
    };
    let st = crate::suppliers::lock_state(&c.backend, &c.org, &c.t).await?;
    let batch = dry_run(&c.org, &c.tre, &b.csv, |row| {
        place(&st, &c.org, &c.tre, row)
    })
    .map_err(|e| batch_error(e, &c.t))?;
    Ok(c.reply(
        StatusCode::OK,
        json!({"digest": hash(&batch.digest), "rows": rows_json(&batch.results)}),
    ))
}

async fn batch_commit(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, BatchInput) = match Call::write(
        &state,
        &tre,
        req,
        Permission::HumanWrite,
        "commitInvoiceBatch",
    )
    .await?
    {
        Ok(v) => v,
        Err(cached) => return Ok(cached),
    };
    let t = &c.t;
    let text = b
        .digest
        .as_deref()
        .ok_or_else(|| ApiError::invalid_request(&**t))?;
    let approved: [u8; 32] = unhex(text).ok_or_else(|| ApiError::invalid_request(&**t))?;
    let mut st = crate::suppliers::lock_state(&c.backend, &c.org, t).await?;
    // Reads only: the key is claimed with the batch row, so a failed commit can be retried.
    let mut tx = tx(&c.backend, &c.org, t).await?;
    let stored: Option<String> = db(
        sqlx::query_scalar(
            "SELECT results::text FROM orb_invoice_batch \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND digest = $3",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(hash(&approved))
        .fetch_optional(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    if let Some(rows) = stored {
        let rows: Value =
            serde_json::from_str(&rows).map_err(|_| ApiError::dependency_unavailable(&**t))?;
        return Ok(c.reply(
            StatusCode::OK,
            json!({"digest": hash(&approved), "rows": rows}),
        ));
    }
    let batch = confirm(&c.org, &c.tre, &b.csv, &approved, |row| {
        place(&st, &c.org, &c.tre, row)
    })
    .map_err(|e| batch_error(e, t))?;
    let planned: Vec<(String, CreateInvoiceInput)> = batch
        .accepted
        .iter()
        .map(|r| (c.auth.new_uuid(), r.clone()))
        .collect();
    let ids = crate::suppliers::create_rows(
        &c.auth, &c.backend, &mut st, &c.org, &c.tre, &c.user.id, &planned, t,
    )
    .await?;
    let mut ids = ids.into_iter();
    let rows: Value = batch
        .results
        .iter()
        .map(|r| {
            let id = (r.reason == "CREATED").then(|| ids.next()).flatten();
            json!({"row": r.row, "reason": r.reason, "invoiceId": id})
        })
        .collect();
    let id = c.auth.new_uuid();
    let mut tx = c.tx().await?;
    db(
        sqlx::query(
            "INSERT INTO orb_invoice_batch (id, org_id, treasury_id, digest, results, created_by, \
             created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::jsonb, $6::uuid, $7) \
             ON CONFLICT DO NOTHING",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(hash(&approved))
        .bind(rows.to_string())
        .bind(&c.user.id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    c.audit("INVOICE_BATCH_COMMITTED", &id);
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"digest": hash(&approved), "rows": rows}),
    ))
}

// ---- cancellation, disputes and rights ----

fn scoped_allocation<'a>(
    c: &Call,
    st: &'a SupplierState,
    allocation_id: &str,
) -> Result<&'a AllocRec, ApiError> {
    uuid(allocation_id, &c.t)?;
    st.allocations
        .get(allocation_id)
        .filter(|a| a.org_id == c.org && a.treasury_id == c.tre)
        .ok_or_else(|| ApiError::not_found(&*c.t))
}

fn stage_name(s: Stage) -> &'static str {
    match s {
        Stage::Reserved => "RESERVED",
        Stage::SubmissionUnknown => "SUBMISSION_UNKNOWN",
        Stage::InFlight => "IN_FLIGHT",
        Stage::Funded => "FUNDED",
        Stage::Settled => "SETTLED",
        Stage::Released => "RELEASED",
    }
}

async fn rights(
    State(state): State<AppState>,
    Path((tre, allocation_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanAuditExport).await?;
    let st = crate::suppliers::lock_state(&c.backend, &c.org, &c.t).await?;
    let a = scoped_allocation(&c, &st, &allocation_id)?;
    let (stage, _, funded_at) = {
        let s = c.backend.store.read().expect("backend read lock");
        signing_stage(&s, a)
    };
    let stage = if a.state == AllocState::Released {
        Stage::Released
    } else {
        stage
    };
    let right = match beneficiary_right(funded_at, stage == Stage::Settled, false, c.now()) {
        BeneficiaryRight::None => "NONE",
        BeneficiaryRight::Execute => "EXECUTE",
        BeneficiaryRight::ExecuteOrReclaim => "EXECUTE_OR_RECLAIM",
    };
    let mut tx = c.tx().await?;
    let dispute: Option<String> = db(
        sqlx::query_scalar(
            "SELECT id::text FROM orb_payment_dispute \
             WHERE org_id = $1::uuid AND allocation_id = $2::uuid AND resolved_at IS NULL",
        )
        .bind(&c.org)
        .bind(&allocation_id)
        .fetch_optional(&mut *tx)
        .await,
        &c.t,
    )?;
    Ok(c.reply(
        StatusCode::OK,
        json!({"allocationId": allocation_id, "state": a.state.as_str(), "stage": stage_name(stage),
               "explanation": stage.explain(), "beneficiaryRight": right, "fundedAt": funded_at,
               "openDisputeId": dispute}),
    ))
}

async fn cancel(
    State(state): State<AppState>,
    Path((tre, allocation_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, _): (Call, Value) = match Call::write(
        &state,
        &tre,
        req,
        Permission::HumanWrite,
        "cancelAllocation",
    )
    .await?
    {
        Ok(v) => v,
        Err(cached) => return Ok(cached),
    };
    let mut st = crate::suppliers::lock_state(&c.backend, &c.org, &c.t).await?;
    let a = scoped_allocation(&c, &st, &allocation_id)?;
    if a.state != AllocState::Held {
        return Err(held(
            "This reservation is already released or settled.",
            "Read the payment rights.",
            &c.t,
        ));
    }
    check_releasable(&c.backend, a, &c.t).await?;
    crate::suppliers::release_allocation(&c.backend, &mut st, &c.org, &allocation_id, &c.t).await?;
    c.audit("ALLOCATION_CANCELLED", &allocation_id);
    Ok(c.reply(
        StatusCode::OK,
        json!({"allocationId": allocation_id, "state": "RELEASED",
               "explanation": Stage::Released.explain()}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DisputeInput {
    reason: String,
}

async fn open_dispute(
    State(state): State<AppState>,
    Path((tre, allocation_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, DisputeInput) =
        match Call::write(&state, &tre, req, Permission::HumanWrite, "openDispute").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    let t = &c.t;
    label(&b.reason, 800, t)?;
    let st = crate::suppliers::lock_state(&c.backend, &c.org, t).await?;
    let a = scoped_allocation(&c, &st, &allocation_id)?;
    if a.state == AllocState::Released {
        return Err(state_conflict(&**t));
    }
    let (stage, _, _) = {
        let s = c.backend.store.read().expect("backend read lock");
        signing_stage(&s, a)
    };
    let id = c.auth.new_uuid();
    let mut tx = c.tx().await?;
    let done = db(
        sqlx::query(
            "INSERT INTO orb_payment_dispute (id, org_id, allocation_id, reason, opened_by, \
             opened_at) VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::uuid, $6) \
             ON CONFLICT DO NOTHING",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&allocation_id)
        .bind(&b.reason)
        .bind(&c.user.id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    if done.rows_affected() == 0 {
        return Err(held(
            "A dispute is already open on this payment.",
            "Resolve it before opening another.",
            t,
        ));
    }
    db(tx.commit().await, t)?;
    c.audit("PAYMENT_DISPUTED", &allocation_id);
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"id": id, "allocationId": allocation_id, "stage": stage_name(stage),
               "explanation": stage.explain()}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResolveInput {
    resolution: String,
}

async fn resolve_dispute(
    State(state): State<AppState>,
    Path((tre, dispute_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, ResolveInput) =
        match Call::write(&state, &tre, req, Permission::Reviewer, "resolveDispute").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    let t = &c.t;
    uuid(&dispute_id, t)?;
    label(&b.resolution, 800, t)?;
    let mut tx = c.tx().await?;
    let r = db(
        sqlx::query(
            "SELECT d.opened_by::text AS opened_by, d.resolved_at FROM orb_payment_dispute d \
             JOIN orb_allocation a ON a.id = d.allocation_id \
             WHERE d.org_id = $1::uuid AND a.treasury_id = $2::uuid AND d.id = $3::uuid",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&dispute_id)
        .fetch_optional(&mut *tx)
        .await,
        t,
    )?
    .ok_or_else(|| ApiError::not_found(&**t))?;
    if r.get::<String, _>("opened_by") == c.user.id {
        return Err(ApiError::duty_conflict(&**t));
    }
    if r.get::<Option<i64>, _>("resolved_at").is_some() {
        return Err(state_conflict(&**t));
    }
    db(
        sqlx::query(
            "UPDATE orb_payment_dispute SET resolution = $3, resolved_by = $4::uuid, \
             resolved_at = $5 WHERE org_id = $1::uuid AND id = $2::uuid AND resolved_at IS NULL",
        )
        .bind(&c.org)
        .bind(&dispute_id)
        .bind(&b.resolution)
        .bind(&c.user.id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    c.audit("DISPUTE_RESOLVED", &dispute_id);
    Ok(c.reply(
        StatusCode::OK,
        json!({"id": dispute_id, "state": "RESOLVED"}),
    ))
}
