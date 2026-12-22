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
