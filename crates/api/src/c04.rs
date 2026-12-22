//! R4 recurring, payroll, ERP and webhook rules (T-B2B11, 12, 16, T-REL14). Pure rules over typed
//! inputs, tested locally; not yet called from an API handler and not persisted (C04-service does
//! both). No function here dispatches a payment or sends a webhook.
#![allow(dead_code)]

use crate::auth::{ct_eq, hex_lower, hmac_sha256};
use crate::b08::{digest, signed_by};
use ed25519_dalek::VerifyingKey;
use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, SocketAddr};

// ---- B2B-11: recurring proposals ----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub supplier_id: String,
    pub payee_version: u32,
    pub asset: String,
    pub amount: u128,
    pub maker: String,
}

/// Facts read again for this period. `None` means the read failed, which refuses the proposal.
#[derive(Debug, Clone, Default)]
pub struct CycleFacts {
    pub supplier_active: Option<bool>,
    /// Version of the currently verified payee.
    pub verified_payee_version: Option<u32>,
    pub available: Option<u128>,
    pub approval_threshold: Option<u32>,
    pub eligible_approvers: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CycleRefusal {
    SupplierNotActive,
    PayeeChanged,
    InsufficientFunding,
    QuorumUnreachable,
}

/// A proposal waiting for fresh approvals. It carries no approval from an earlier period and there
/// is no dispatch path from here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// Deterministic per schedule and period, so storage can enforce one proposal per period.
    pub id: [u8; 32],
    pub due: u64,
    pub terms: Template,
    /// Earlier periods that passed unhandled. They are reported and never proposed later.
    pub missed_periods: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cycle {
    Proposed(Proposal),
    Skipped { due: u64 },
    NothingDue,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipError {
    AlreadySkipped,
    NoPeriodLeft,
    Stopped,
}

#[derive(Debug, Clone)]
pub struct Recurring {
    id: String,
    terms: Template,
    /// Period starts in UTC seconds. An explicit list covers any calendar rule and always ends.
    due: Vec<u64>,
    handled: Option<usize>,
    skip: Option<usize>,
    stopped: bool,
}

impl Recurring {
    /// None for a zero amount, or dates that are empty or not strictly ascending.
    pub fn new(id: &str, terms: Template, due: Vec<u64>) -> Option<Self> {
        let ok = terms.amount > 0 && !due.is_empty() && due.windows(2).all(|w| w[0] < w[1]);
        ok.then(|| Self {
            id: id.to_owned(),
            terms,
            due,
            handled: None,
            skip: None,
            stopped: false,
        })
    }

    fn current(&self, now: u64) -> Option<usize> {
        self.due.partition_point(|d| *d <= now).checked_sub(1)
    }

    /// Skip the next period that has no proposal yet. Returns its start for confirmation.
    pub fn skip_next(&mut self, now: u64) -> Result<u64, SkipError> {
        if self.stopped {
            return Err(SkipError::Stopped);
        }
        let next = self
            .handled
            .map_or(0, |h| h + 1)
            .max(self.current(now).unwrap_or(0));
        let due = *self.due.get(next).ok_or(SkipError::NoPeriodLeft)?;
        if self.skip == Some(next) {
            return Err(SkipError::AlreadySkipped);
        }
        self.skip = Some(next);
        Ok(due)
    }

    /// Permanent. A new schedule needs a new review.
    pub fn stop(&mut self) {
        self.stopped = true;
    }

    /// Evaluate the current period. A refusal leaves the period open, so a later call may succeed
    /// after the cause is fixed.
    pub fn tick(&mut self, now: u64, facts: &CycleFacts) -> Result<Cycle, CycleRefusal> {
        if self.stopped {
            return Ok(Cycle::Stopped);
        }
        let Some(cur) = self.current(now).filter(|c| self.handled < Some(*c)) else {
            return Ok(Cycle::NothingDue);
        };
        let due = self.due[cur];
        if self.skip == Some(cur) {
            self.handled = Some(cur);
            self.skip = None;
            return Ok(Cycle::Skipped { due });
        }
        self.recheck(facts)?;
        let missed_periods = cur - self.handled.map_or(0, |h| h + 1);
        self.handled = Some(cur);
        Ok(Cycle::Proposed(Proposal {
            id: digest(
                "orbitra/recurring-proposal/v1",
                &[self.id.as_bytes(), &due.to_be_bytes()],
            ),
            due,
            terms: self.terms.clone(),
            missed_periods,
        }))
    }

    fn recheck(&self, f: &CycleFacts) -> Result<(), CycleRefusal> {
        if f.supplier_active != Some(true) {
            return Err(CycleRefusal::SupplierNotActive);
        }
        if f.verified_payee_version != Some(self.terms.payee_version) {
            return Err(CycleRefusal::PayeeChanged);
        }
        if f.available.is_none_or(|a| a < self.terms.amount) {
            return Err(CycleRefusal::InsufficientFunding);
        }
        // The maker cannot approve, so they do not count toward a reachable quorum.
        let approvers = f
            .eligible_approvers
            .iter()
            .filter(|a| **a != self.terms.maker)
            .count();
        if f.approval_threshold
            .is_none_or(|t| t == 0 || approvers < t as usize)
        {
            return Err(CycleRefusal::QuorumUnreachable);
        }
        Ok(())
    }
}

// ---- B2B-12: role-isolated payroll --------------------------------------------------------------

/// Amounts are smallest units of the run's single asset. No `Debug` output shows an amount or a name.
#[derive(Clone, PartialEq, Eq)]
pub struct PayRow {
    pub employee_id: String,
    pub gross: u128,
    pub deductions: u128,
    pub net: u128,
}

impl std::fmt::Debug for PayRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PayRow{redacted}")
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PayrollSummary {
    pub employees: usize,
    pub gross: u128,
    pub deductions: u128,
    pub net: u128,
}

impl std::fmt::Debug for PayrollSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PayrollSummary{redacted}")
    }
}

/// Who asks. The service builds this from the session and stored rights, never from the request.
pub enum Viewer<'a> {
    Employee {
        employee_id: &'a str,
    },
    Administrator {
        permitted: &'a BTreeSet<String>,
        may_export: bool,
    },
}

/// One answer for every denied or unknown read, so a caller cannot probe which employees exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayrollRefused;

/// Row numbers start at 1. No amount or name appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayrollInvalid {
    Empty,
    BadRow(usize),
    DuplicateEmployee(usize),
    TotalOverflow,
}

pub struct PayrollRun {
    rows: Vec<PayRow>,
}

impl std::fmt::Debug for PayrollRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PayrollRun{redacted}")
    }
}

fn sum_rows<'a>(mut rows: impl Iterator<Item = &'a PayRow>) -> Option<PayrollSummary> {
    let zero = PayrollSummary {
        employees: 0,
        gross: 0,
        deductions: 0,
        net: 0,
    };
    rows.try_fold(zero, |s, r| {
        Some(PayrollSummary {
            employees: s.employees + 1,
            gross: s.gross.checked_add(r.gross)?,
            deductions: s.deductions.checked_add(r.deductions)?,
            net: s.net.checked_add(r.net)?,
        })
    })
}

impl PayrollRun {
    pub fn new(rows: Vec<PayRow>) -> Result<Self, PayrollInvalid> {
        if rows.is_empty() {
            return Err(PayrollInvalid::Empty);
        }
        let mut seen = BTreeSet::new();
        for (i, r) in rows.iter().enumerate() {
            let net = r.gross.checked_sub(r.deductions);
            if r.employee_id.is_empty() || r.net == 0 || net != Some(r.net) {
                return Err(PayrollInvalid::BadRow(i + 1));
            }
            if !seen.insert(r.employee_id.as_str()) {
                return Err(PayrollInvalid::DuplicateEmployee(i + 1));
            }
        }
        sum_rows(rows.iter()).ok_or(PayrollInvalid::TotalOverflow)?;
        Ok(Self { rows })
    }

    /// An employee reads their own payslip only. An administrator gets totals, not payslips.
    pub fn payslip(
        &self,
        viewer: &Viewer<'_>,
        employee_id: &str,
    ) -> Result<&PayRow, PayrollRefused> {
        match viewer {
            Viewer::Employee { employee_id: own } if *own == employee_id => self
                .rows
                .iter()
                .find(|r| r.employee_id == employee_id)
                .ok_or(PayrollRefused),
            _ => Err(PayrollRefused),
        }
    }

    fn permitted(&self, permitted: &BTreeSet<String>) -> Vec<&PayRow> {
        self.rows
            .iter()
            .filter(|r| permitted.contains(&r.employee_id))
            .collect()
    }

    pub fn summary(&self, viewer: &Viewer<'_>) -> Result<PayrollSummary, PayrollRefused> {
        let Viewer::Administrator { permitted, .. } = viewer else {
            return Err(PayrollRefused);
        };
        sum_rows(self.permitted(permitted).into_iter())
            .filter(|s| s.employees > 0)
            .ok_or(PayrollRefused)
    }

    /// Row export needs the separate export right and still covers permitted rows only.
    pub fn export(&self, viewer: &Viewer<'_>) -> Result<Vec<&PayRow>, PayrollRefused> {
        match viewer {
            Viewer::Administrator {
                permitted,
                may_export: true,
            } => Ok(self.permitted(permitted)),
            _ => Err(PayrollRefused),
        }
    }
}

impl PayrollSummary {
    /// True only when finalized debits for these employees equal the net total exactly.
    pub fn reconciles(&self, finalized_debits: u128) -> bool {
        self.net == finalized_debits
    }
}

// ---- B2B-16: authenticated ERP import and events ------------------------------------------------

/// Signed by the ERP connection key. Binds the organization, connection, external ID and exact body.
pub fn import_message(org: &str, connection: &str, external_id: &str, body: &[u8]) -> [u8; 32] {
    digest(
        "orbitra/erp-import/v1",
        &[
            org.as_bytes(),
            connection.as_bytes(),
            external_id.as_bytes(),
            body,
        ],
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErpStatus {
    Posted,
    OnHold,
    Cancelled,
}

pub fn event_message(
    org: &str,
    connection: &str,
    external_id: &str,
    seq: u64,
    status: ErpStatus,
) -> [u8; 32] {
    let s: &[u8] = match status {
        ErpStatus::Posted => b"POSTED",
        ErpStatus::OnHold => b"ON_HOLD",
        ErpStatus::Cancelled => b"CANCELLED",
    };
    digest(
        "orbitra/erp-event/v1",
        &[
            org.as_bytes(),
            connection.as_bytes(),
            external_id.as_bytes(),
            &seq.to_be_bytes(),
            s,
        ],
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErpError {
    UnknownConnection,
    BadSignature,
    InvalidExternalId,
    /// The external ID or sequence number already carries different content.
    Conflict,
    /// The body is authentic but the obligation rule refused it.
    Refused(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Imported {
    Created(String),
    Existing(String),
}

#[derive(Debug, Clone, Default)]
struct ErpObject {
    /// Digest of the first accepted body and the obligation it created.
    obligation: Option<([u8; 32], String)>,
    events: BTreeMap<u64, ErpStatus>,
    conflicted: bool,
}

/// What the ERP events say. This can hold a payment; it never approves, accepts or closes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErpView {
    pub obligation_id: Option<String>,
    /// Status after the last event with no gap before it.
    pub status: Option<ErpStatus>,
    pub applied_seq: u64,
    /// Later events arrived and wait for a missing one.
    pub gap: bool,
    pub holds_payment: bool,
}

/// Inbox of one organization. External IDs are unique per connection and never reassigned.
#[derive(Debug)]
pub struct ErpInbox {
    org: String,
    keys: BTreeMap<String, VerifyingKey>,
    objects: BTreeMap<(String, String), ErpObject>,
}

impl ErpInbox {
    pub fn new(org: &str) -> Self {
        Self {
            org: org.to_owned(),
            keys: BTreeMap::new(),
            objects: BTreeMap::new(),
        }
    }

    pub fn connect(&mut self, connection: &str, key: VerifyingKey) {
        self.keys.insert(connection.to_owned(), key);
    }

    fn authenticate(
        &self,
        connection: &str,
        external_id: &str,
        msg: &[u8; 32],
        sig: &[u8; 64],
    ) -> Result<(String, String), ErpError> {
        let key = self
            .keys
            .get(connection)
            .ok_or(ErpError::UnknownConnection)?;
        if !signed_by(key, msg, sig) {
            return Err(ErpError::BadSignature);
        }
        if external_id.is_empty() || external_id.len() > 128 {
            return Err(ErpError::InvalidExternalId);
        }
        Ok((connection.to_owned(), external_id.to_owned()))
    }

    /// `create` runs at most once per external ID. The same signed body returns the first obligation.
    pub fn import(
        &mut self,
        connection: &str,
        external_id: &str,
        body: &[u8],
        sig: &[u8; 64],
        create: impl FnOnce(&[u8]) -> Result<String, &'static str>,
    ) -> Result<Imported, ErpError> {
        let msg = import_message(&self.org, connection, external_id, body);
        let key = self.authenticate(connection, external_id, &msg, sig)?;
        if let Some((first, id)) = self.objects.get(&key).and_then(|o| o.obligation.as_ref()) {
            return if *first == msg {
                Ok(Imported::Existing(id.clone()))
            } else {
                Err(ErpError::Conflict)
            };
        }
        let id = create(body).map_err(ErpError::Refused)?;
        self.objects.entry(key).or_default().obligation = Some((msg, id.clone()));
        Ok(Imported::Created(id))
    }

    /// Store one event. Order of arrival does not matter; `seq` starts at 1.
    pub fn event(
        &mut self,
        connection: &str,
        external_id: &str,
        seq: u64,
        status: ErpStatus,
        sig: &[u8; 64],
    ) -> Result<(), ErpError> {
        let msg = event_message(&self.org, connection, external_id, seq, status);
        let key = self.authenticate(connection, external_id, &msg, sig)?;
        if seq == 0 {
            return Err(ErpError::Conflict);
        }
        let o = self.objects.entry(key).or_default();
        if *o.events.entry(seq).or_insert(status) != status {
            // Two authentic but different facts for one position: keep the first and hold.
            o.conflicted = true;
            return Err(ErpError::Conflict);
        }
        Ok(())
    }

    /// None when nothing with this external ID was ever received.
    pub fn view(&self, connection: &str, external_id: &str) -> Option<ErpView> {
        let o = self
            .objects
            .get(&(connection.to_owned(), external_id.to_owned()))?;
        let prefix = o
            .events
            .iter()
            .zip(1u64..)
            .take_while(|((s, _), n)| *s == n);
        let (applied_seq, status) = prefix
            .last()
            .map_or((0, None), |((s, v), _)| (*s, Some(*v)));
        let gap = o
            .events
            .keys()
            .next_back()
            .is_some_and(|l| *l > applied_seq);
        Some(ErpView {
            obligation_id: o.obligation.as_ref().map(|(_, id)| id.clone()),
            status,
            applied_seq,
            gap,
            holds_payment: o.conflicted
                || gap
                || matches!(status, Some(ErpStatus::OnHold | ErpStatus::Cancelled)),
        })
    }
}

// ---- REL-14: outgoing webhooks ------------------------------------------------------------------

pub const CHALLENGE_TTL_SECS: u64 = 600;
pub const SIGNATURE_TOLERANCE_SECS: u64 = 300;
pub const RETRY_WINDOW_SECS: u64 = 30 * 86_400;
/// Delay after each failed attempt. The last value repeats until the window ends.
const BACKOFF_SECS: [u64; 7] = [60, 300, 1_800, 7_200, 21_600, 43_200, 86_400];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebhookError {
    /// Not a plain `https` URL with a DNS name on port 443 and no credentials or fragment.
    InvalidUrl,
    /// No address was resolved, or at least one is not a public internet address.
    ForbiddenAddress,
    ChallengeExpired,
    OwnershipNotProven,
    MalformedId,
    BadSignature,
    StaleTimestamp,
    Replayed,
}

/// True only for public unicast addresses. IPv6 is an allow list (2000::/3 minus special blocks), so
/// mapped, NAT64, unique-local, link-local and loopback forms are all refused.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(matches!(a, 0 | 10 | 127 | 224..)
                || (a == 100 && (64..128).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..32).contains(&b))
                || (a == 192 && b == 168)
                || (a == 198 && (b == 18 || b == 19))
                || matches!(
                    (a, b, c),
                    (192, 0, 0) | (192, 0, 2) | (192, 88, 99) | (198, 51, 100) | (203, 0, 113)
                )
                // Azure platform endpoint: metadata and host services on a public address.
                || v4.octets() == [168, 63, 129, 16])
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            (s[0] & 0xe000) == 0x2000
                && !(s[0] == 0x2001 && s[1] < 0x0200)
                && !(s[0] == 0x2001 && s[1] == 0x0db8)
                && s[0] != 0x2002
                && !(s[0] == 0x3fff && s[1] < 0x1000)
        }
    }
}

/// The one address to connect to. A single non-public answer refuses the whole set.
pub fn pin(resolved: &[IpAddr]) -> Result<SocketAddr, WebhookError> {
    match resolved.first() {
        Some(ip) if resolved.iter().all(|ip| is_public(*ip)) => Ok(SocketAddr::new(*ip, 443)),
        _ => Err(WebhookError::ForbiddenAddress),
    }
}

/// Client that connects to the pinned address whatever DNS says later, and follows no redirect.
/// Build it for one attempt from a fresh `pin`, then discard it.
pub fn pinned_client(host: &str, addr: SocketAddr) -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .resolve(host, addr)
        .timeout(std::time::Duration::from_secs(10))
        .build()
}

pub struct Endpoint {
    url: String,
    host: String,
    secret: [u8; 32],
    challenge: [u8; 32],
    challenge_expires_at: u64,
    verified: bool,
}

/// Never prints the secret, the challenge or the URL, which may hold a token.
impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Endpoint{{verified:{}}}", self.verified)
    }
}

/// The answer the endpoint must return. Only the holder of the signing secret can compute it, so a
/// third-party server that echoes requests does not pass.
pub fn ownership_answer(secret: &[u8; 32], challenge: &[u8; 32]) -> String {
    let mut m = b"orbitra/webhook-ownership/v1\0".to_vec();
    m.extend_from_slice(challenge);
    hex_lower(&hmac_sha256(secret, &m))
}

impl Endpoint {
    /// `secret` and `challenge` must be fresh random bytes.
    pub fn register(
        url: &str,
        secret: [u8; 32],
        challenge: [u8; 32],
        now: u64,
    ) -> Result<Self, WebhookError> {
        let u = reqwest::Url::parse(url).map_err(|_| WebhookError::InvalidUrl)?;
        // `domain()` is None for every IP literal, including short, octal and hex IPv4 forms.
        let host = u.domain().ok_or(WebhookError::InvalidUrl)?.to_owned();
        if u.scheme() != "https"
            || u.port().is_some()
            || !u.username().is_empty()
            || u.password().is_some()
            || u.fragment().is_some()
        {
            return Err(WebhookError::InvalidUrl);
        }
        Ok(Self {
            url: u.into(),
            host,
            secret,
            challenge,
            challenge_expires_at: now.saturating_add(CHALLENGE_TTL_SECS),
            verified: false,
        })
    }

    pub fn verify_ownership(
        &mut self,
        status: u16,
        answer: &str,
        now: u64,
    ) -> Result<(), WebhookError> {
        if now >= self.challenge_expires_at {
            return Err(WebhookError::ChallengeExpired);
        }
        let want = ownership_answer(&self.secret, &self.challenge);
        if status != 200 || !ct_eq(answer.trim().as_bytes(), want.as_bytes()) {
            return Err(WebhookError::OwnershipNotProven);
        }
        self.verified = true;
        Ok(())
    }

    /// URL, host and address for one attempt. Call again with a fresh DNS answer for each retry.
    pub fn target(&self, resolved: &[IpAddr]) -> Result<(&str, &str, SocketAddr), WebhookError> {
        if !self.verified {
            return Err(WebhookError::OwnershipNotProven);
        }
        Ok((&self.url, &self.host, pin(resolved)?))
    }

    /// Signature header value for one attempt.
    pub fn sign(&self, id: &str, timestamp: u64, body: &[u8]) -> String {
        signature(&self.secret, id, timestamp, body)
    }
}

fn signature(secret: &[u8; 32], id: &str, timestamp: u64, body: &[u8]) -> String {
    let mut m = format!("v1.{id}.{timestamp}.").into_bytes();
    m.extend_from_slice(body);
    format!("v1={}", hex_lower(&hmac_sha256(secret, &m)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Receipt {
    Fresh,
    /// A genuine retry of a delivery already processed. Answer 200 and do nothing.
    AlreadyProcessed,
}

/// Reference receiver check. Each attempt has a new timestamp and signature, so a repeated signature
/// is a replay while a repeated delivery ID under a new signature is a retry.
#[derive(Debug, Default)]
pub struct ReplayGuard {
    signatures: BTreeMap<String, u64>,
    deliveries: BTreeMap<String, u64>,
}

impl ReplayGuard {
    pub fn check(
        &mut self,
        secret: &[u8; 32],
        id: &str,
        timestamp: u64,
        body: &[u8],
        sig: &str,
        now: u64,
    ) -> Result<Receipt, WebhookError> {
        // A UUID holds no dot, so the signed string splits in one way only.
        if !crate::auth::is_valid_uuid_v4(id) {
            return Err(WebhookError::MalformedId);
        }
        if !ct_eq(
            sig.as_bytes(),
            signature(secret, id, timestamp, body).as_bytes(),
        ) {
            return Err(WebhookError::BadSignature);
        }
        if now.abs_diff(timestamp) >= SIGNATURE_TOLERANCE_SECS {
            return Err(WebhookError::StaleTimestamp);
        }
        self.signatures
            .retain(|_, t| now < t.saturating_add(SIGNATURE_TOLERANCE_SECS));
        self.deliveries
            .retain(|_, t| now < t.saturating_add(RETRY_WINDOW_SECS + SIGNATURE_TOLERANCE_SECS));
        if self.signatures.insert(sig.to_owned(), timestamp).is_some() {
            return Err(WebhookError::Replayed);
        }
        Ok(match self.deliveries.insert(id.to_owned(), now) {
            Some(_) => Receipt::AlreadyProcessed,
            None => Receipt::Fresh,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryState {
    Pending {
        next_at: u64,
    },
    Delivered,
    /// The 30-day window ended. An operator must act; nothing retries.
    DeadLetter,
}

#[derive(Debug, Clone)]
pub struct Delivery {
    created_at: u64,
    attempts: u32,
    state: DeliveryState,
}

impl Delivery {
    pub fn new(created_at: u64) -> Self {
        Self {
            created_at,
            attempts: 0,
            state: DeliveryState::Pending {
                next_at: created_at,
            },
        }
    }

    pub fn state(&self) -> DeliveryState {
        self.state
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    fn ends_at(&self) -> u64 {
        self.created_at.saturating_add(RETRY_WINDOW_SECS)
    }

    /// True when an attempt may start now. A sender that was down past the window gets no attempt.
    pub fn due(&mut self, now: u64) -> bool {
        let DeliveryState::Pending { next_at } = self.state else {
            return false;
        };
        if now >= self.ends_at() {
            self.state = DeliveryState::DeadLetter;
            return false;
        }
        now >= next_at
    }

    /// Record the attempt result. Only 2xx delivers; a redirect is a failure like any other. `None`
    /// is a transport error or a refused address.
    pub fn record(&mut self, now: u64, status: Option<u16>) {
        if !matches!(self.state, DeliveryState::Pending { .. }) {
            return;
        }
        let step = (self.attempts as usize).min(BACKOFF_SECS.len() - 1);
        self.attempts = self.attempts.saturating_add(1);
        let next_at = now.saturating_add(BACKOFF_SECS[step]);
        self.state = if status.is_some_and(|s| (200..300).contains(&s)) {
            DeliveryState::Delivered
        } else if next_at >= self.ends_at() {
            DeliveryState::DeadLetter
        } else {
            DeliveryState::Pending { next_at }
        };
    }
}
