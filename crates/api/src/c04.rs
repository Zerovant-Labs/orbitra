//! R4 recurring, payroll, ERP and webhook rules (T-B2B11, 12, 16, T-REL14). Pure rules over typed
//! inputs, tested locally; not yet called from an API handler and not persisted (C04-service does
//! both). No function here dispatches a payment or sends a webhook.
#![allow(dead_code)]

use crate::auth::{ct_eq, hex_lower, hmac_sha256};
use crate::b08::{digest, signed_by};
use ed25519_dalek::VerifyingKey;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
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
        // Names that only resolve inside a network. `pin` still checks every resolved address.
        let name = host.trim_end_matches('.').to_ascii_lowercase();
        if !name.contains('.')
            || [".localhost", ".local", ".internal", ".home.arpa"]
                .iter()
                .any(|s| name.ends_with(s))
        {
            return Err(WebhookError::InvalidUrl);
        }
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

// ---- C04-service: persistence and routes --------------------------------------------------------
// Same rules as the B08 service: Postgres only, one advisory lock per organization. Nothing here
// dispatches a payment, and nothing here sends a webhook: deliveries are stored PENDING and signed when sent.

use crate::auth::{ApiError, AuthState, Permission};
use crate::b08::{db, hash, held, label, secs, tx, unhex, uuid, Call, Tx};
use crate::treasury::{state_conflict, AppState, BackendState};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{delete, get, post, put};
use orbitra_rail_common::{CreateInvoiceInput, PayeeState, PolicyState, SupplierStatus};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

/// Webhook endpoints are `webhook-endpoints`: `/webhooks` stays absent, as the H release asserts.
pub fn routes() -> axum::Router<AppState> {
    let base = "/api/v1/treasuries/{treasuryId}";
    axum::Router::new()
        .route(&format!("{base}/recurring"), post(create_recurring))
        .route(
            &format!("{base}/recurring/{{scheduleId}}"),
            get(get_recurring),
        )
        .route(
            &format!("{base}/recurring/{{scheduleId}}/run"),
            post(run_recurring),
        )
        .route(
            &format!("{base}/recurring/{{scheduleId}}/skip"),
            post(skip_recurring),
        )
        .route(
            &format!("{base}/recurring/{{scheduleId}}/stop"),
            post(stop_recurring),
        )
        .route(&format!("{base}/payroll-runs"), post(create_payroll))
        .route(
            &format!("{base}/payroll-runs/{{runId}}/summary"),
            get(payroll_summary),
        )
        .route(
            &format!("{base}/payroll-runs/{{runId}}/export"),
            get(payroll_export),
        )
        .route(
            &format!("{base}/payroll-runs/{{runId}}/payslips/{{employeeId}}"),
            get(payslip),
        )
        .route(
            &format!("{base}/payroll-rights/{{userId}}"),
            put(grant_right).delete(revoke_right),
        )
        .route(&format!("{base}/erp-connections"), post(create_connection))
        .route(
            &format!("{base}/erp-connections/{{connectionId}}/imports"),
            post(erp_import),
        )
        .route(
            &format!("{base}/erp-connections/{{connectionId}}/events"),
            post(erp_event),
        )
        .route(
            &format!("{base}/erp-connections/{{connectionId}}/objects/{{externalId}}"),
            get(erp_object),
        )
        .route(&format!("{base}/webhook-endpoints"), post(create_webhook))
        .route(
            &format!("{base}/webhook-endpoints/{{webhookId}}"),
            delete(disable_webhook),
        )
        .route(
            &format!("{base}/webhook-endpoints/{{webhookId}}/verify"),
            post(verify_webhook),
        )
        .route(
            &format!("{base}/webhook-endpoints/{{webhookId}}/deliveries"),
            get(list_deliveries),
        )
}

macro_rules! write_call {
    ($state:expr, $tre:expr, $req:expr, $perm:ident, $op:literal) => {
        match Call::write(&$state, &$tre, $req, Permission::$perm, $op).await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        }
    };
}

fn stored(t: &str) -> ApiError {
    ApiError::dependency_unavailable(t)
}

// ---- recurring proposals ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RecurringInput {
    supplier_id: String,
    payee_version: u32,
    asset: String,
    amount: String,
    /// Period starts, UTC seconds, strictly ascending.
    due: Vec<u64>,
}

async fn create_recurring(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, RecurringInput) =
        write_call!(state, tre, req, HumanWrite, "createRecurring");
    let t = &c.t;
    uuid(&b.supplier_id, t)?;
    label(&b.asset, 150, t)?;
    let value = crate::b08::amount(&b.amount, t)?;
    if b.due.len() > 400 || b.payee_version == 0 || b.payee_version > i32::MAX as u32 {
        return Err(ApiError::invalid_request(&**t));
    }
    let due = b
        .due
        .iter()
        .map(|d| secs(*d, t))
        .collect::<Result<Vec<_>, _>>()?;
    let terms = Template {
        supplier_id: b.supplier_id.clone(),
        payee_version: b.payee_version,
        asset: b.asset.clone(),
        amount: value,
        maker: c.user.wallet.clone(),
    };
    let id = c.auth.new_uuid();
    Recurring::new(&id, terms, b.due.clone()).ok_or_else(|| ApiError::invalid_request(&**t))?;
    {
        let st = crate::suppliers::lock_state(&c.backend, &c.org, t).await?;
        st.suppliers
            .get(&b.supplier_id)
            .filter(|s| s.org_id == c.org && s.supplier.treasury_id == c.tre)
            .ok_or_else(|| ApiError::not_found(&**t))?;
    }
    let mut tx = c.tx().await?;
    db(
        sqlx::query(
            "INSERT INTO orb_recurring (id, org_id, treasury_id, supplier_id, payee_version, asset, \
             amount, maker, due, created_by, created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, \
             $4::uuid, $5, $6, $7::numeric, $8, $9, $10::uuid, $11)",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.supplier_id)
        .bind(b.payee_version as i32)
        .bind(&b.asset)
        .bind(value.to_string())
        .bind(&c.user.wallet)
        .bind(&due)
        .bind(&c.user.id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    c.audit("RECURRING_CREATED", &id);
    Ok(c.reply(StatusCode::CREATED, json!({"id": id})))
}

async fn load_recurring(c: &Call, tx: &mut Tx, id: &str) -> Result<Recurring, ApiError> {
    uuid(id, &c.t)?;
    let r = db(
        sqlx::query(
            "SELECT supplier_id::text AS supplier_id, payee_version, asset, amount::text AS amount, \
             maker, due, handled, skip, stopped FROM orb_recurring \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await,
        &c.t,
    )?
    .ok_or_else(|| ApiError::not_found(&*c.t))?;
    Ok(Recurring {
        id: id.to_owned(),
        terms: Template {
            supplier_id: r.get("supplier_id"),
            payee_version: r.get::<i32, _>("payee_version") as u32,
            asset: r.get("asset"),
            amount: r
                .get::<String, _>("amount")
                .parse()
                .map_err(|_| stored(&c.t))?,
            maker: r.get("maker"),
        },
        due: r
            .get::<Vec<i64>, _>("due")
            .into_iter()
            .map(|d| d as u64)
            .collect(),
        handled: r.get::<Option<i32>, _>("handled").map(|v| v as usize),
        skip: r.get::<Option<i32>, _>("skip").map(|v| v as usize),
        stopped: r.get("stopped"),
    })
}

async fn save_recurring(c: &Call, tx: &mut Tx, r: &Recurring) -> Result<(), ApiError> {
    db(
        sqlx::query(
            "UPDATE orb_recurring SET handled = $3, skip = $4, stopped = $5 \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(&c.org)
        .bind(&r.id)
        .bind(r.handled.map(|v| v as i32))
        .bind(r.skip.map(|v| v as i32))
        .bind(r.stopped)
        .execute(&mut **tx)
        .await,
        &c.t,
    )?;
    Ok(())
}

async fn get_recurring(
    State(state): State<AppState>,
    Path((tre, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanAuditExport).await?;
    let mut tx = c.tx().await?;
    let r = load_recurring(&c, &mut tx, &id).await?;
    let rows = db(
        sqlx::query(
            "SELECT due, digest, missed_periods FROM orb_recurring_proposal \
             WHERE org_id = $1::uuid AND schedule_id = $2::uuid ORDER BY due",
        )
        .bind(&c.org)
        .bind(&id)
        .fetch_all(&mut *tx)
        .await,
        &c.t,
    )?;
    let proposals: Vec<Value> = rows
        .iter()
        .map(|p| {
            json!({"id": p.get::<String, _>("digest"), "due": p.get::<i64, _>("due"),
                   "missedPeriods": p.get::<i32, _>("missed_periods"),
                   "state": "AWAITING_APPROVAL"})
        })
        .collect();
    Ok(c.reply(
        StatusCode::OK,
        json!({"id": id, "supplierId": r.terms.supplier_id, "payeeVersion": r.terms.payee_version,
               "asset": r.terms.asset, "amount": r.terms.amount.to_string(), "due": r.due,
               "stopped": r.stopped, "proposals": proposals}),
    ))
}

/// Read supplier, funding and quorum again. Anything unreadable stays `None` and refuses.
async fn cycle_facts(c: &Call, terms: &Template) -> Result<CycleFacts, ApiError> {
    let st = crate::suppliers::lock_state(&c.backend, &c.org, &c.t).await?;
    let supplier_active = st
        .suppliers
        .get(&terms.supplier_id)
        .filter(|s| s.org_id == c.org)
        .map(|s| s.supplier.status == SupplierStatus::Verified);
    let verified_payee_version = st
        .payees
        .values()
        .find(|p| {
            p.org_id == c.org
                && p.payee.supplier_id == terms.supplier_id
                && p.payee.asset == terms.asset
                && p.payee.state == PayeeState::Verified
        })
        .map(|p| p.payee.version);
    let now = c.now();
    let s = c.backend.store.read().expect("backend read lock");
    let available = s
        .balances
        .values()
        .filter(|b| {
            b.obs.org_id == c.org
                && b.obs.treasury_id == c.tre
                && b.obs.asset == terms.asset
                && crate::treasury::parse_rfc3339_utc_seconds(&b.obs.observed_at)
                    .is_ok_and(|at| now.saturating_sub(at) <= crate::treasury::STALE_BALANCE_SECS)
        })
        .filter_map(|b| {
            let (held, _, _) = crate::treasury::exposure_for_account(
                &s,
                &c.org,
                &c.tre,
                &b.obs.account_id,
                &b.obs.asset,
            );
            let seen = crate::treasury::parse_canonical_amount(&b.obs.observed).ok()?;
            Some(seen.saturating_sub(held))
        })
        .reduce(u128::saturating_add);
    let rules = s
        .policies
        .values()
        .find(|p| {
            p.policy.org_id == c.org
                && p.policy.treasury_id == c.tre
                && p.policy.state == PolicyState::Active
        })
        .map(|p| &p.policy.rules);
    Ok(CycleFacts {
        supplier_active,
        verified_payee_version,
        available,
        approval_threshold: rules.map(|r| r.threshold),
        eligible_approvers: rules
            .map(|r| r.approvers.iter().cloned().collect())
            .unwrap_or_default(),
    })
}

/// Evaluate the current period. Creates at most one proposal and never a payment.
async fn run_recurring(
    State(state): State<AppState>,
    Path((tre, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, _): (Call, Value) = write_call!(state, tre, req, HumanWrite, "runRecurring");
    let terms = {
        let mut tx = c.tx().await?;
        load_recurring(&c, &mut tx, &id).await?.terms
    };
    let facts = cycle_facts(&c, &terms).await?;
    let mut tx = c.tx().await?;
    let mut r = load_recurring(&c, &mut tx, &id).await?;
    let now = c.now();
    let cycle = r.tick(now, &facts).map_err(|e| {
        let next = match e {
            CycleRefusal::SupplierNotActive => "Verify the supplier.",
            CycleRefusal::PayeeChanged => "Create a new schedule for the current payee.",
            CycleRefusal::InsufficientFunding => "Fund the treasury and refresh its balance.",
            CycleRefusal::QuorumUnreachable => "Activate a policy with enough other approvers.",
        };
        held("This period cannot be proposed yet.", next, &c.t)
    })?;
    let body = match &cycle {
        Cycle::Proposed(p) => {
            db(
                sqlx::query(
                    "INSERT INTO orb_recurring_proposal (org_id, schedule_id, due, digest, \
                     missed_periods, created_at) VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6)",
                )
                .bind(&c.org)
                .bind(&id)
                .bind(secs(p.due, &c.t)?)
                .bind(hash(&p.id))
                .bind(p.missed_periods as i32)
                .bind(secs(now, &c.t)?)
                .execute(&mut *tx)
                .await,
                &c.t,
            )?;
            let data = json!({"scheduleId": id, "proposalId": hash(&p.id), "due": p.due});
            let key = format!("recurring.proposed:{}", hash(&p.id));
            enqueue(&c, &mut tx, &key, "recurring.proposed", data).await?;
            json!({"result": "PROPOSED", "proposalId": hash(&p.id), "due": p.due,
                   "missedPeriods": p.missed_periods, "state": "AWAITING_APPROVAL"})
        }
        Cycle::Skipped { due } => json!({"result": "SKIPPED", "due": due}),
        Cycle::NothingDue => json!({"result": "NOTHING_DUE"}),
        Cycle::Stopped => json!({"result": "STOPPED"}),
    };
    save_recurring(&c, &mut tx, &r).await?;
    db(tx.commit().await, &c.t)?;
    c.audit("RECURRING_RUN", &id);
    Ok(c.reply(StatusCode::OK, body))
}

async fn skip_recurring(
    State(state): State<AppState>,
    Path((tre, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, _): (Call, Value) = write_call!(state, tre, req, HumanWrite, "skipRecurring");
    let mut tx = c.tx().await?;
    let mut r = load_recurring(&c, &mut tx, &id).await?;
    let due = r.skip_next(c.now()).map_err(|_| state_conflict(&*c.t))?;
    save_recurring(&c, &mut tx, &r).await?;
    db(tx.commit().await, &c.t)?;
    c.audit("RECURRING_SKIPPED", &id);
    Ok(c.reply(StatusCode::OK, json!({"id": id, "skippedDue": due})))
}

async fn stop_recurring(
    State(state): State<AppState>,
    Path((tre, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, _): (Call, Value) = write_call!(state, tre, req, HumanWrite, "stopRecurring");
    let mut tx = c.tx().await?;
    let mut r = load_recurring(&c, &mut tx, &id).await?;
    r.stop();
    save_recurring(&c, &mut tx, &r).await?;
    db(tx.commit().await, &c.t)?;
    c.audit("RECURRING_STOPPED", &id);
    Ok(c.reply(StatusCode::OK, json!({"id": id, "stopped": true})))
}

// ---- payroll ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PayRowInput {
    employee_id: String,
    gross: String,
    deductions: String,
    net: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PayrollInput {
    period: String,
    asset: String,
    rows: Vec<PayRowInput>,
}

async fn member_exists(c: &Call, tx: &mut Tx, user_id: &str) -> Result<bool, ApiError> {
    let n: i64 = db(
        sqlx::query_scalar(
            "SELECT count(*) FROM orb_user WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(&c.org)
        .bind(user_id)
        .fetch_one(&mut **tx)
        .await,
        &c.t,
    )?;
    Ok(n == 1)
}

fn summary_json(s: &PayrollSummary) -> Value {
    json!({"employees": s.employees, "gross": s.gross.to_string(),
           "deductions": s.deductions.to_string(), "net": s.net.to_string()})
}

fn row_json(r: &PayRow) -> Value {
    json!({"employeeId": r.employee_id, "gross": r.gross.to_string(),
           "deductions": r.deductions.to_string(), "net": r.net.to_string()})
}

async fn create_payroll(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, PayrollInput) = write_call!(state, tre, req, Admin, "createPayrollRun");
    let t = &c.t;
    label(&b.period, 7, t)?;
    label(&b.asset, 150, t)?;
    let month_ok = b.period.len() == 7
        && b.period.as_bytes()[4] == b'-'
        && b.period[..4].bytes().all(|d| d.is_ascii_digit())
        && b.period[5..]
            .parse::<u8>()
            .is_ok_and(|m| (1..=12).contains(&m));
    if !month_ok || b.rows.len() > 500 {
        return Err(ApiError::invalid_request(&**t));
    }
    let mut rows = Vec::with_capacity(b.rows.len());
    for r in &b.rows {
        uuid(&r.employee_id, t)?;
        let deductions = crate::treasury::parse_canonical_amount(&r.deductions)
            .map_err(|_| ApiError::invalid_amount(&**t))?;
        rows.push(PayRow {
            employee_id: r.employee_id.clone(),
            gross: crate::b08::amount(&r.gross, t)?,
            deductions,
            net: crate::b08::amount(&r.net, t)?,
        });
    }
    let run = PayrollRun::new(rows).map_err(|e| {
        // Row numbers only: never an amount or a name.
        let next = match e {
            PayrollInvalid::Empty => "Add at least one row.".to_owned(),
            PayrollInvalid::BadRow(n) => format!("Check row {n}: net is gross minus deductions."),
            PayrollInvalid::DuplicateEmployee(n) => format!("Row {n} repeats an employee."),
            PayrollInvalid::TotalOverflow => "Split the run.".to_owned(),
        };
        crate::treasury::api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            orbitra_rail_common::ErrorCode::InvalidAmount,
            "The payroll rows are not valid.",
            &next,
            t.clone(),
        )
    })?;
    let fields: Vec<String> = [b.period.clone(), b.asset.clone()]
        .into_iter()
        .chain(run.rows.iter().flat_map(|r| {
            [
                r.employee_id.clone(),
                r.gross.to_string(),
                r.deductions.to_string(),
                r.net.to_string(),
            ]
        }))
        .collect();
    let fingerprint = hash(&digest(
        "orbitra/payroll-run/v1",
        &fields.iter().map(String::as_bytes).collect::<Vec<_>>(),
    ));
    let id = c.auth.new_uuid();
    let mut tx = c.tx().await?;
    let earlier = db(
        sqlx::query(
            "SELECT id::text AS id, digest FROM orb_payroll_run \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND period = $3",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.period)
        .fetch_optional(&mut *tx)
        .await,
        t,
    )?;
    let all: BTreeSet<String> = run.rows.iter().map(|r| r.employee_id.clone()).collect();
    let summary = run
        .summary(&Viewer::Administrator {
            permitted: &all,
            may_export: false,
        })
        .map_err(|_| stored(t))?;
    if let Some(e) = earlier {
        if e.get::<String, _>("digest") != fingerprint {
            return Err(held(
                "This period already has a different payroll run.",
                "Read the existing run.",
                t,
            ));
        }
        return Ok(c.reply(
            StatusCode::OK,
            json!({"id": e.get::<String, _>("id"), "summary": summary_json(&summary)}),
        ));
    }
    for r in &run.rows {
        if !member_exists(&c, &mut tx, &r.employee_id).await? {
            return Err(ApiError::not_found(&**t));
        }
    }
    db(
        sqlx::query(
            "INSERT INTO orb_payroll_run (id, org_id, treasury_id, period, asset, digest, \
             created_by, created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7::uuid, $8)",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.period)
        .bind(&b.asset)
        .bind(&fingerprint)
        .bind(&c.user.id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    for r in &run.rows {
        db(
            sqlx::query(
                "INSERT INTO orb_payroll_row (org_id, run_id, employee_id, gross, deductions, net) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::numeric, $5::numeric, $6::numeric)",
            )
            .bind(&c.org)
            .bind(&id)
            .bind(&r.employee_id)
            .bind(r.gross.to_string())
            .bind(r.deductions.to_string())
            .bind(r.net.to_string())
            .execute(&mut *tx)
            .await,
            t,
        )?;
    }
    db(tx.commit().await, t)?;
    c.audit("PAYROLL_CREATED", &id);
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"id": id, "summary": summary_json(&summary)}),
    ))
}

async fn load_payroll(c: &Call, run_id: &str) -> Result<PayrollRun, ApiError> {
    uuid(run_id, &c.t)?;
    let mut tx = c.tx().await?;
    let rows = db(
        sqlx::query(
            "SELECT w.employee_id::text AS employee_id, w.gross::text AS gross, \
             w.deductions::text AS deductions, w.net::text AS net FROM orb_payroll_row w \
             JOIN orb_payroll_run r ON r.org_id = w.org_id AND r.id = w.run_id \
             WHERE r.org_id = $1::uuid AND r.treasury_id = $2::uuid AND r.id = $3::uuid \
             ORDER BY w.employee_id",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(run_id)
        .fetch_all(&mut *tx)
        .await,
        &c.t,
    )?;
    if rows.is_empty() {
        return Err(ApiError::not_found(&*c.t));
    }
    let n = |r: &sqlx::postgres::PgRow, col: &str| {
        r.get::<String, _>(col)
            .parse::<u128>()
            .map_err(|_| stored(&c.t))
    };
    let rows = rows
        .iter()
        .map(|r| {
            Ok(PayRow {
                employee_id: r.get("employee_id"),
                gross: n(r, "gross")?,
                deductions: n(r, "deductions")?,
                net: n(r, "net")?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    PayrollRun::new(rows).map_err(|_| stored(&c.t))
}

fn everyone(run: &PayrollRun) -> BTreeSet<String> {
    run.rows.iter().map(|r| r.employee_id.clone()).collect()
}

async fn payroll_summary(
    State(state): State<AppState>,
    Path((tre, run_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::Admin).await?;
    let run = load_payroll(&c, &run_id).await?;
    let permitted = everyone(&run);
    let s = run
        .summary(&Viewer::Administrator {
            permitted: &permitted,
            may_export: false,
        })
        .map_err(|_| ApiError::not_found(&*c.t))?;
    Ok(c.reply(StatusCode::OK, summary_json(&s)))
}

async fn payroll_export(
    State(state): State<AppState>,
    Path((tre, run_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::Admin).await?;
    let mut tx = c.tx().await?;
    let may_export: bool = db(
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM orb_payroll_right WHERE org_id = $1::uuid \
             AND treasury_id = $2::uuid AND user_id = $3::uuid AND revoked_at IS NULL)",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&c.user.id)
        .fetch_one(&mut *tx)
        .await,
        &c.t,
    )?;
    drop(tx);
    let run = load_payroll(&c, &run_id).await?;
    let permitted = everyone(&run);
    let rows: Vec<Value> = run
        .export(&Viewer::Administrator {
            permitted: &permitted,
            may_export,
        })
        .map_err(|_| ApiError::forbidden(&*c.t))?
        .into_iter()
        .map(row_json)
        .collect();
    c.audit("PAYROLL_EXPORTED", &run_id);
    Ok(c.reply(StatusCode::OK, json!({"rows": rows})))
}

/// An employee's own payslip. Every other read, including an administrator's, is 404.
async fn payslip(
    State(state): State<AppState>,
    Path((tre, run_id, employee_id)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::Member).await?;
    let run = load_payroll(&c, &run_id).await?;
    let row = run
        .payslip(
            &Viewer::Employee {
                employee_id: &c.user.id,
            },
            &employee_id,
        )
        .map_err(|_| ApiError::not_found(&*c.t))?;
    Ok(c.reply(StatusCode::OK, row_json(row)))
}

async fn set_right(
    state: AppState,
    tre: String,
    user_id: String,
    req: Request,
    grant: bool,
) -> Result<Response, ApiError> {
    let op = if grant {
        "grantPayrollExport"
    } else {
        "revokePayrollExport"
    };
    let (c, _): (Call, Value) = match Call::write(&state, &tre, req, Permission::Admin, op).await? {
        Ok(v) => v,
        Err(cached) => return Ok(cached),
    };
    uuid(&user_id, &c.t)?;
    if grant && user_id == c.user.id {
        return Err(ApiError::duty_conflict(&*c.t));
    }
    let mut tx = c.tx().await?;
    if !member_exists(&c, &mut tx, &user_id).await? {
        return Err(ApiError::not_found(&*c.t));
    }
    let sql = if grant {
        "INSERT INTO orb_payroll_right (org_id, treasury_id, user_id, granted_by, created_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5) \
         ON CONFLICT (org_id, treasury_id, user_id) DO UPDATE SET \
         granted_by = EXCLUDED.granted_by, created_at = EXCLUDED.created_at, revoked_at = NULL"
    } else {
        "UPDATE orb_payroll_right SET revoked_at = $5 WHERE org_id = $1::uuid \
         AND treasury_id = $2::uuid AND user_id = $3::uuid AND $4::uuid IS NOT NULL \
         AND revoked_at IS NULL"
    };
    db(
        sqlx::query(sql)
            .bind(&c.org)
            .bind(&c.tre)
            .bind(&user_id)
            .bind(&c.user.id)
            .bind(secs(c.now(), &c.t)?)
            .execute(&mut *tx)
            .await,
        &c.t,
    )?;
    db(tx.commit().await, &c.t)?;
    c.audit(op, &user_id);
    Ok(c.reply(StatusCode::OK, json!({"userId": user_id, "export": grant})))
}

async fn grant_right(
    State(state): State<AppState>,
    Path((tre, user_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    set_right(state, tre, user_id, req, true).await
}

async fn revoke_right(
    State(state): State<AppState>,
    Path((tre, user_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    set_right(state, tre, user_id, req, false).await
}

// ---- ERP ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConnectionInput {
    public_key: String,
}

async fn create_connection(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, ConnectionInput) =
        write_call!(state, tre, req, Admin, "createErpConnection");
    unhex::<32>(&b.public_key)
        .and_then(|k| VerifyingKey::from_bytes(&k).ok())
        .ok_or_else(|| ApiError::invalid_request(&*c.t))?;
    let id = c.auth.new_uuid();
    let mut tx = c.tx().await?;
    db(
        sqlx::query(
            "INSERT INTO orb_erp_connection (id, org_id, treasury_id, public_key, created_by, \
             created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::uuid, $6)",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(b.public_key.trim_start_matches("0x"))
        .bind(&c.user.id)
        .bind(secs(c.now(), &c.t)?)
        .execute(&mut *tx)
        .await,
        &c.t,
    )?;
    db(tx.commit().await, &c.t)?;
    c.audit("ERP_CONNECTED", &id);
    Ok(c.reply(StatusCode::CREATED, json!({"id": id})))
}

/// The connection's key, or 404 for any id outside this organization and treasury.
async fn connection_key(c: &Call, tx: &mut Tx, id: &str) -> Result<VerifyingKey, ApiError> {
    uuid(id, &c.t)?;
    let key: Option<String> = db(
        sqlx::query_scalar(
            "SELECT public_key FROM orb_erp_connection \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await,
        &c.t,
    )?;
    let key = key.ok_or_else(|| ApiError::not_found(&*c.t))?;
    unhex::<32>(&key)
        .and_then(|k| VerifyingKey::from_bytes(&k).ok())
        .ok_or_else(|| stored(&c.t))
}

fn external_id_ok(id: &str, t: &str) -> Result<(), ApiError> {
    label(id, 128, t)
}

async fn touch_object(
    c: &Call,
    tx: &mut Tx,
    connection: &str,
    external_id: &str,
) -> Result<(), ApiError> {
    db(
        sqlx::query(
            "INSERT INTO orb_erp_object (org_id, connection_id, external_id, created_at) \
             VALUES ($1::uuid, $2::uuid, $3, $4) ON CONFLICT DO NOTHING",
        )
        .bind(&c.org)
        .bind(connection)
        .bind(external_id)
        .bind(secs(c.now(), &c.t)?)
        .execute(&mut **tx)
        .await,
        &c.t,
    )?;
    Ok(())
}

async fn mark_conflicted(
    c: &Call,
    tx: &mut Tx,
    connection: &str,
    external_id: &str,
) -> Result<(), ApiError> {
    db(
        sqlx::query(
            "UPDATE orb_erp_object SET conflicted = true \
             WHERE org_id = $1::uuid AND connection_id = $2::uuid AND external_id = $3",
        )
        .bind(&c.org)
        .bind(connection)
        .bind(external_id)
        .execute(&mut **tx)
        .await,
        &c.t,
    )?;
    Ok(())
}

fn status_name(s: ErpStatus) -> &'static str {
    match s {
        ErpStatus::Posted => "POSTED",
        ErpStatus::OnHold => "ON_HOLD",
        ErpStatus::Cancelled => "CANCELLED",
    }
}

fn status_of(s: &str) -> Option<ErpStatus> {
    match s {
        "POSTED" => Some(ErpStatus::Posted),
        "ON_HOLD" => Some(ErpStatus::OnHold),
        "CANCELLED" => Some(ErpStatus::Cancelled),
        _ => None,
    }
}

/// The stored object and its events as an `ErpView`, so `ErpInbox::view` decides order and holds.
async fn load_view(
    tx: &mut Tx,
    org: &str,
    connection: &str,
    external_id: &str,
    t: &str,
) -> Result<Option<ErpView>, ApiError> {
    let Some(o) = db(
        sqlx::query(
            "SELECT invoice_id::text AS invoice_id, conflicted FROM orb_erp_object \
             WHERE org_id = $1::uuid AND connection_id = $2::uuid AND external_id = $3",
        )
        .bind(org)
        .bind(connection)
        .bind(external_id)
        .fetch_optional(&mut **tx)
        .await,
        t,
    )?
    else {
        return Ok(None);
    };
    let events = db(
        sqlx::query(
            "SELECT seq, status FROM orb_erp_event \
             WHERE org_id = $1::uuid AND connection_id = $2::uuid AND external_id = $3",
        )
        .bind(org)
        .bind(connection)
        .bind(external_id)
        .fetch_all(&mut **tx)
        .await,
        t,
    )?;
    let mut object = ErpObject {
        obligation: o
            .get::<Option<String>, _>("invoice_id")
            .map(|id| ([0; 32], id)),
        conflicted: o.get("conflicted"),
        ..ErpObject::default()
    };
    for e in events {
        let status = status_of(e.get("status")).ok_or_else(|| stored(t))?;
        object.events.insert(e.get::<i64, _>("seq") as u64, status);
    }
    let mut inbox = ErpInbox::new(org);
    inbox
        .objects
        .insert((connection.to_owned(), external_id.to_owned()), object);
    Ok(inbox.view(connection, external_id))
}

/// True while any ERP object for this invoice is on hold, cancelled, conflicted or has a gap.
pub(crate) async fn erp_holds(
    tx: &mut Tx,
    org: &str,
    invoice_id: &str,
    t: &str,
) -> Result<bool, ApiError> {
    let objects = db(
        sqlx::query(
            "SELECT connection_id::text AS connection_id, external_id FROM orb_erp_object \
             WHERE org_id = $1::uuid AND invoice_id = $2::uuid",
        )
        .bind(org)
        .bind(invoice_id)
        .fetch_all(&mut **tx)
        .await,
        t,
    )?;
    for o in objects {
        let view = load_view(tx, org, o.get("connection_id"), o.get("external_id"), t).await?;
        if view.is_some_and(|v| v.holds_payment) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn view_json(v: &ErpView) -> Value {
    json!({"obligationId": v.obligation_id, "status": v.status.map(status_name),
           "appliedSeq": v.applied_seq, "gap": v.gap, "holdsPayment": v.holds_payment})
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ImportInput {
    external_id: String,
    /// The signed bytes: a JSON invoice as `createInvoice` takes it.
    body: String,
    signature: String,
}

async fn erp_import(
    State(state): State<AppState>,
    Path((tre, connection)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, ImportInput) = write_call!(state, tre, req, HumanWrite, "erpImport");
    let t = &c.t;
    let mut st = crate::suppliers::lock_state(&c.backend, &c.org, t).await?;
    // The key is claimed after the invoice exists, so a failed import can be retried.
    let mut tx = tx(&c.backend, &c.org, t).await?;
    let key = connection_key(&c, &mut tx, &connection).await?;
    let msg = import_message(&c.org, &connection, &b.external_id, b.body.as_bytes());
    let sig: [u8; 64] = unhex(&b.signature).ok_or_else(|| ApiError::invalid_request(&**t))?;
    if !signed_by(&key, &msg, &sig) {
        return Err(ApiError::invalid_proof(&**t));
    }
    external_id_ok(&b.external_id, t)?;
    let row: CreateInvoiceInput =
        serde_json::from_str(&b.body).map_err(|_| ApiError::invalid_request(&**t))?;
    let earlier = db(
        sqlx::query(
            "SELECT body_digest, invoice_id::text AS invoice_id FROM orb_erp_object \
             WHERE org_id = $1::uuid AND connection_id = $2::uuid AND external_id = $3",
        )
        .bind(&c.org)
        .bind(&connection)
        .bind(&b.external_id)
        .fetch_optional(&mut *tx)
        .await,
        t,
    )?
    .and_then(|r| {
        Some((
            r.get::<Option<String>, _>("body_digest")?,
            r.get::<Option<String>, _>("invoice_id")?,
        ))
    });
    let (planned, result, status) = match earlier {
        Some((first, id)) if first == hash(&msg) => (id, "EXISTING", StatusCode::OK),
        Some(_) => {
            mark_conflicted(&c, &mut tx, &connection, &b.external_id).await?;
            db(tx.commit().await, t)?;
            return Err(held(
                "This external ID already carries different content.",
                "Reconcile the record in the ERP system.",
                t,
            ));
        }
        None => {
            let existing = crate::suppliers::preview_row(&st, &c.org, &c.tre, &row)
                .map_err(|reason| held("The obligation rules refused this row.", reason, t))?;
            let new = existing.is_none();
            let id = existing.unwrap_or_else(|| c.auth.new_uuid());
            touch_object(&c, &mut tx, &connection, &b.external_id).await?;
            db(
                sqlx::query(
                    "UPDATE orb_erp_object SET body_digest = $4, invoice_id = $5::uuid \
                     WHERE org_id = $1::uuid AND connection_id = $2::uuid AND external_id = $3 \
                     AND body_digest IS NULL",
                )
                .bind(&c.org)
                .bind(&connection)
                .bind(&b.external_id)
                .bind(hash(&msg))
                .bind(&id)
                .execute(&mut *tx)
                .await,
                t,
            )?;
            if new {
                (id, "CREATED", StatusCode::CREATED)
            } else {
                (id, "EXISTING", StatusCode::OK)
            }
        }
    };
    db(tx.commit().await, t)?;
    // The id is durable first: a crash here is repaired by replaying the same signed import.
    if !st.invoices.contains_key(&planned) {
        crate::suppliers::create_rows(
            &c.auth,
            &c.backend,
            &mut st,
            &c.org,
            &c.tre,
            &c.user.id,
            &[(planned.clone(), row)],
            Default::default(),
            t,
        )
        .await?;
    }
    db(c.tx().await?.commit().await, t)?;
    c.audit("ERP_IMPORTED", &planned);
    Ok(c.reply(status, json!({"obligationId": planned, "result": result})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EventInput {
    external_id: String,
    seq: u64,
    status: String,
    signature: String,
}

async fn erp_event(
    State(state): State<AppState>,
    Path((tre, connection)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, EventInput) = write_call!(state, tre, req, HumanWrite, "erpEvent");
    let t = &c.t;
    let status = status_of(&b.status).ok_or_else(|| ApiError::invalid_request(&**t))?;
    let seq = secs(b.seq, t)?;
    let mut tx = c.tx().await?;
    let key = connection_key(&c, &mut tx, &connection).await?;
    let msg = event_message(&c.org, &connection, &b.external_id, b.seq, status);
    let sig: [u8; 64] = unhex(&b.signature).ok_or_else(|| ApiError::invalid_request(&**t))?;
    if !signed_by(&key, &msg, &sig) {
        return Err(ApiError::invalid_proof(&**t));
    }
    external_id_ok(&b.external_id, t)?;
    touch_object(&c, &mut tx, &connection, &b.external_id).await?;
    let done = db(
        sqlx::query(
            "INSERT INTO orb_erp_event (org_id, connection_id, external_id, seq, status, \
             signature, received_at) VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6, $7) \
             ON CONFLICT DO NOTHING",
        )
        .bind(&c.org)
        .bind(&connection)
        .bind(&b.external_id)
        .bind(seq)
        .bind(&b.status)
        .bind(b.signature.trim_start_matches("0x"))
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    if done.rows_affected() == 0 {
        let first: String = db(
            sqlx::query_scalar(
                "SELECT status FROM orb_erp_event WHERE org_id = $1::uuid \
                 AND connection_id = $2::uuid AND external_id = $3 AND seq = $4",
            )
            .bind(&c.org)
            .bind(&connection)
            .bind(&b.external_id)
            .bind(seq)
            .fetch_one(&mut *tx)
            .await,
            t,
        )?;
        if first != b.status {
            // Two authentic but different facts for one position: keep the first and hold.
            mark_conflicted(&c, &mut tx, &connection, &b.external_id).await?;
            db(tx.commit().await, t)?;
            return Err(held(
                "This sequence number already carries a different status.",
                "Reconcile the record in the ERP system.",
                t,
            ));
        }
    }
    let view = load_view(&mut tx, &c.org, &connection, &b.external_id, t)
        .await?
        .ok_or_else(|| stored(t))?;
    if done.rows_affected() == 1 {
        let data = json!({"connectionId": connection, "externalId": b.external_id,
                          "seq": b.seq, "status": b.status});
        let key = format!(
            "erp.status:{}",
            hash(&digest(
                "orbitra/erp-status-event/v1",
                &[
                    connection.as_bytes(),
                    b.external_id.as_bytes(),
                    &b.seq.to_be_bytes()
                ],
            ))
        );
        enqueue(&c, &mut tx, &key, "erp.status", data).await?;
    }
    db(tx.commit().await, t)?;
    c.audit("ERP_EVENT", &connection);
    Ok(c.reply(StatusCode::OK, view_json(&view)))
}

async fn erp_object(
    State(state): State<AppState>,
    Path((tre, connection, external_id)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanAuditExport).await?;
    let mut tx = c.tx().await?;
    connection_key(&c, &mut tx, &connection).await?;
    let view = load_view(&mut tx, &c.org, &connection, &external_id, &c.t)
        .await?
        .ok_or_else(|| ApiError::not_found(&*c.t))?;
    Ok(c.reply(StatusCode::OK, view_json(&view)))
}

// ---- webhooks: stored sealed, signed, sent by `send_due` ----

/// Binds a sealed secret to its own row, so it cannot be moved to another endpoint.
fn secret_aad(org: &str, endpoint: &str) -> Aad<Vec<u8>> {
    Aad::from(format!("orbitra/webhook-secret/v1/{org}/{endpoint}").into_bytes())
}

fn aead(key: &[u8; 32]) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, key).expect("32-byte key"))
}

/// `v1:` + hex nonce + hex ciphertext and tag. `nonce` must be fresh random bytes.
fn seal_secret(
    key: &[u8; 32],
    nonce: [u8; 12],
    org: &str,
    endpoint: &str,
    secret: &[u8; 32],
) -> String {
    let mut buf = secret.to_vec();
    aead(key)
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            secret_aad(org, endpoint),
            &mut buf,
        )
        .expect("sealing 32 bytes");
    format!("v1:{}{}", hex_lower(&nonce), hex_lower(&buf))
}

fn open_secret(key: &[u8; 32], org: &str, endpoint: &str, stored: &str) -> Option<[u8; 32]> {
    let (nonce, sealed) = stored.strip_prefix("v1:")?.split_at_checked(24)?;
    let mut buf = unhex::<48>(sealed)?;
    aead(key)
        .open_in_place(
            Nonce::assume_unique_for_key(unhex::<12>(nonce)?),
            secret_aad(org, endpoint),
            &mut buf,
        )
        .ok()?
        .try_into()
        .ok()
}

/// Without the key no webhook secret is written or used.
fn webhook_key(auth: &AuthState, t: &str) -> Result<[u8; 32], ApiError> {
    auth.webhook_key()
        .ok_or_else(|| ApiError::dependency_unavailable(t))
}

/// Live endpoints one organization may hold, so one tenant cannot fill the sender.
pub(crate) const MAX_ENDPOINTS_PER_ORG: i64 = 10;

/// Store one pending delivery per verified endpoint of the treasury, in the caller's transaction.
/// It is signed when sent, so an unset or rotated webhook key delays it and never drops it.
async fn enqueue(
    c: &Call,
    tx: &mut Tx,
    event_key: &str,
    kind: &str,
    data: Value,
) -> Result<(), ApiError> {
    let endpoints = db(
        sqlx::query(
            "SELECT id::text AS id FROM orb_webhook_endpoint WHERE org_id = $1::uuid \
             AND treasury_id = $2::uuid AND verified_at IS NOT NULL AND disabled_at IS NULL",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .fetch_all(&mut **tx)
        .await,
        &c.t,
    )?;
    let body = json!({"type": kind, "data": data}).to_string();
    let now = secs(c.now(), &c.t)?;
    for e in endpoints {
        db(
            sqlx::query(
                "INSERT INTO orb_webhook_delivery (id, org_id, endpoint_id, event_key, body, \
                 signed_at, signature, next_at, created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, \
                 $4, $5, $6, '', $6, $6) ON CONFLICT DO NOTHING",
            )
            .bind(c.auth.new_uuid())
            .bind(&c.org)
            .bind(e.get::<String, _>("id"))
            .bind(event_key)
            .bind(&body)
            .bind(now)
            .execute(&mut **tx)
            .await,
            &c.t,
        )?;
    }
    Ok(())
}

/// Longer than the DNS and HTTP timeouts together, so a live holder always finishes inside it.
const LEASE_SECS: u64 = 60;
const DNS_TIMEOUT_SECS: u64 = 5;
const ANSWER_LIMIT: usize = 1024;

/// The outbound network. Tests replace it; nothing else decides which address is allowed.
pub(crate) trait Net: Send + Sync {
    fn resolve(&self, host: &str) -> impl Future<Output = Vec<IpAddr>> + Send;
    /// Status and the start of the body. `None` is a transport failure.
    fn post(
        &self,
        host: &str,
        addr: SocketAddr,
        url: &str,
        headers: [(&'static str, String); 4],
        body: String,
    ) -> impl Future<Output = Option<(u16, String)>> + Send;
}

pub(crate) struct PublicNet;

impl Net for PublicNet {
    async fn resolve(&self, host: &str) -> Vec<IpAddr> {
        let lookup = tokio::time::timeout(
            std::time::Duration::from_secs(DNS_TIMEOUT_SECS),
            tokio::net::lookup_host((host, 443)),
        );
        match lookup.await {
            Ok(Ok(found)) => found.map(|a| a.ip()).collect(),
            _ => Vec::new(),
        }
    }

    async fn post(
        &self,
        host: &str,
        addr: SocketAddr,
        url: &str,
        headers: [(&'static str, String); 4],
        body: String,
    ) -> Option<(u16, String)> {
        // The error is dropped on purpose: it prints the URL, which may hold a token.
        let mut req = pinned_client(host, addr).ok()?.post(url).body(body);
        for (name, value) in headers {
            req = req.header(name, value);
        }
        let mut res = req.send().await.ok()?;
        let status = res.status().as_u16();
        let mut answer = Vec::new();
        while answer.len() < ANSWER_LIMIT {
            let Ok(Some(chunk)) = res.chunk().await else {
                break;
            };
            answer.extend_from_slice(&chunk[..chunk.len().min(ANSWER_LIMIT - answer.len())]);
        }
        Some((status, String::from_utf8_lossy(&answer).into_owned()))
    }
}

fn signed_headers(
    e: &Endpoint,
    id: &str,
    timestamp: u64,
    body: &[u8],
) -> [(&'static str, String); 4] {
    [
        ("content-type", "application/json".to_owned()),
        ("orbitra-webhook-id", id.to_owned()),
        ("orbitra-webhook-timestamp", timestamp.to_string()),
        ("orbitra-webhook-signature", e.sign(id, timestamp, body)),
    ]
}

/// One signed POST to a fresh, public resolution of the endpoint. No redirect is followed.
async fn call<N: Net>(
    net: &N,
    e: &Endpoint,
    id: &str,
    now: u64,
    body: String,
) -> Option<(u16, String)> {
    let ips = net.resolve(&e.host).await;
    let addr = pin(&ips).ok()?;
    let headers = signed_headers(e, id, now, body.as_bytes());
    net.post(&e.host, addr, &e.url, headers, body).await
}

/// Ask the URL itself to answer the registration challenge.
pub(crate) async fn probe<N: Net>(net: &N, e: &mut Endpoint, id: &str, now: u64) -> bool {
    let body = json!({"type": "webhook.verification", "endpointId": id,
                      "challenge": hex_lower(&e.challenge)})
    .to_string();
    match call(net, e, id, now, body).await {
        Some((status, answer)) => e.verify_ownership(status, &answer, now).is_ok(),
        None => false,
    }
}

struct Claimed {
    id: String,
    url: String,
    body: String,
    created_at: u64,
    secret: Option<[u8; 32]>,
}

/// Lease the oldest due delivery by pushing `next_at` past the attempt. The organization lock held by
/// `tx` makes the claim exclusive between instances, and a crashed holder's row comes due again.
async fn claim(
    backend: &BackendState,
    key: &[u8; 32],
    org: &str,
    now: u64,
    t: &str,
) -> Result<Option<Claimed>, ApiError> {
    let mut tx = tx(backend, org, t).await?;
    let Some(r) = db(
        sqlx::query(
            "SELECT d.id::text AS id, d.body, d.created_at, e.url, e.secret, e.id::text AS endpoint \
             FROM orb_webhook_delivery d JOIN orb_webhook_endpoint e \
             ON e.org_id = d.org_id AND e.id = d.endpoint_id \
             WHERE d.org_id = $1::uuid AND d.state = 'PENDING' AND d.next_at <= $2 \
             AND e.verified_at IS NOT NULL AND e.disabled_at IS NULL \
             ORDER BY d.next_at, d.id LIMIT 1",
        )
        .bind(org)
        .bind(secs(now, t)?)
        .fetch_optional(&mut *tx)
        .await,
        t,
    )?
    else {
        return Ok(None);
    };
    let c = Claimed {
        id: r.get("id"),
        url: r.get("url"),
        body: r.get("body"),
        created_at: r.get::<i64, _>("created_at") as u64,
        secret: open_secret(
            key,
            org,
            &r.get::<String, _>("endpoint"),
            &r.get::<String, _>("secret"),
        ),
    };
    // Each attempt is stored with its own timestamp, so a receiver can tell a retry from a replay.
    let sig = c
        .secret
        .map(|s| signature(&s, &c.id, now, c.body.as_bytes()));
    db(
        sqlx::query(
            "UPDATE orb_webhook_delivery SET next_at = $3, signed_at = COALESCE($4, signed_at), \
             signature = COALESCE($5, signature) WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org)
        .bind(&c.id)
        .bind(secs(now + LEASE_SECS, t)?)
        .bind(sig.is_some().then(|| secs(now, t)).transpose()?)
        .bind(sig)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    Ok(Some(c))
}

/// Record the result of the attempt the caller leased. `None` status is a transport failure or a
/// refused address. Returns false when no attempt was counted: finished, or past the retry window.
pub(crate) async fn record_attempt(
    backend: &BackendState,
    org: &str,
    delivery_id: &str,
    status: Option<u16>,
    now: u64,
    t: &str,
) -> Result<bool, ApiError> {
    let mut tx = tx(backend, org, t).await?;
    let r = db(
        sqlx::query(
            "SELECT created_at, attempts, state FROM orb_webhook_delivery \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org)
        .bind(delivery_id)
        .fetch_optional(&mut *tx)
        .await,
        t,
    )?
    .ok_or_else(|| ApiError::not_found(t))?;
    if r.get::<String, _>("state") != "PENDING" {
        return Ok(false);
    }
    let mut d = Delivery {
        created_at: r.get::<i64, _>("created_at") as u64,
        attempts: r.get::<i32, _>("attempts") as u32,
        state: DeliveryState::Pending { next_at: now },
    };
    let due = d.due(now);
    if due {
        d.record(now, status);
    }
    let (name, next_at) = match d.state() {
        DeliveryState::Pending { next_at } => ("PENDING", Some(secs(next_at, t)?)),
        DeliveryState::Delivered => ("DELIVERED", None),
        DeliveryState::DeadLetter => ("DEAD_LETTER", None),
    };
    db(
        sqlx::query(
            "UPDATE orb_webhook_delivery SET attempts = $3, state = $4, next_at = $5, \
             last_status = COALESCE($6, last_status) WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org)
        .bind(delivery_id)
        .bind(d.attempts() as i32)
        .bind(name)
        .bind(next_at)
        .bind(status.filter(|_| due).map(i32::from))
        .execute(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    Ok(due)
}

/// How long one organization may hold its lane in one pass. `send_due` runs eight lanes.
const ORG_PASS_SECS: u64 = 10;

/// Send what is due for every organization. Delivery is at least once. Returns the requests made.
// shortcut: one request at a time within an organization, and eight slow organizations can
// still delay the rest for a pass. Run a task per endpoint when that shows.
pub(crate) async fn send_due<N: Net>(net: &N, auth: &AuthState, backend: &BackendState) -> usize {
    let Some(key) = auth.webhook_key() else {
        return 0;
    };
    let orgs = std::sync::Mutex::new(auth.org_ids().into_iter());
    let next = || orgs.lock().expect("webhook org queue").next();
    let lane = || async {
        let mut sent = 0;
        while let Some(org) = next() {
            sent += send_org(net, auth, backend, &key, &org).await;
        }
        sent
    };
    let n = tokio::join!(
        lane(),
        lane(),
        lane(),
        lane(),
        lane(),
        lane(),
        lane(),
        lane()
    );
    n.0 + n.1 + n.2 + n.3 + n.4 + n.5 + n.6 + n.7
}

async fn send_org<N: Net>(
    net: &N,
    auth: &AuthState,
    backend: &BackendState,
    key: &[u8; 32],
    org: &str,
) -> usize {
    let started = tokio::time::Instant::now();
    let mut sent = 0;
    for _ in 0..100 {
        if started.elapsed().as_secs() >= ORG_PASS_SECS {
            break;
        }
        let t = auth.next_trace_id();
        let now = auth.now_secs();
        let c = match claim(backend, key, org, now, &t).await {
            Ok(Some(c)) => c,
            Ok(None) => break,
            Err(_) => {
                eprintln!("orbitra-api webhook claim failed trace_id={t}");
                break;
            }
        };
        let mut status = None;
        // Past the window nothing is sent; `record_attempt` dead-letters the row.
        if now < c.created_at.saturating_add(RETRY_WINDOW_SECS) {
            // `register` applies the URL rules again to the stored value.
            if let Some(mut e) = c
                .secret
                .and_then(|s| Endpoint::register(&c.url, s, [0; 32], now).ok())
            {
                e.verified = true;
                sent += 1;
                status = call(net, &e, &c.id, now, c.body).await.map(|r| r.0);
            }
        }
        if record_attempt(backend, org, &c.id, status, auth.now_secs(), &t)
            .await
            .is_err()
        {
            eprintln!(
                "orbitra-api webhook result not stored trace_id={t} delivery={}",
                c.id
            );
            break;
        }
    }
    sent
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WebhookInput {
    url: String,
}

async fn create_webhook(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, WebhookInput) = write_call!(state, tre, req, Admin, "createWebhook");
    let t = &c.t;
    if b.url.len() > 2048 {
        return Err(ApiError::invalid_request(&**t));
    }
    let (secret, challenge) = (c.auth.random_32(), c.auth.random_32());
    let e = Endpoint::register(&b.url, secret, challenge, c.now())
        .map_err(|_| ApiError::invalid_request(&**t))?;
    let id = c.auth.new_uuid();
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&c.auth.random_32()[..12]);
    let sealed = seal_secret(&webhook_key(&c.auth, t)?, nonce, &c.org, &id, &secret);
    let mut tx = c.tx().await?;
    let held: i64 = db(
        sqlx::query_scalar(
            "SELECT count(*) FROM orb_webhook_endpoint WHERE org_id = $1::uuid \
             AND disabled_at IS NULL",
        )
        .bind(&c.org)
        .fetch_one(&mut *tx)
        .await,
        t,
    )?;
    if held >= MAX_ENDPOINTS_PER_ORG {
        return Err(state_conflict(&**t));
    }
    db(
        sqlx::query(
            "INSERT INTO orb_webhook_endpoint (id, org_id, treasury_id, url, secret, challenge, \
             challenge_expires_at, created_by, created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, \
             $4, $5, $6, $7, $8::uuid, $9)",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&e.url)
        .bind(sealed)
        .bind(hex_lower(&challenge))
        .bind(secs(e.challenge_expires_at, t)?)
        .bind(&c.user.id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    c.audit("WEBHOOK_REGISTERED", &id);
    let shown = json!({"id": id, "challenge": hex_lower(&challenge),
                       "challengeExpiresAt": e.challenge_expires_at});
    let mut once = shown.clone();
    once["secret"] = json!(hex_lower(&secret));
    // A replay of the same key returns the endpoint without the secret, which is never stored twice.
    Ok(c.reply_once(StatusCode::CREATED, once, shown))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnershipInput {
    status: u16,
    answer: String,
}

/// Ownership means the URL itself answers the challenge: the server probes it. Only a LOCAL loopback
/// deployment may instead relay the answer, by sending a non-zero `status`.
async fn verify_webhook(
    State(state): State<AppState>,
    Path((tre, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, OwnershipInput) = write_call!(state, tre, req, Admin, "verifyWebhook");
    let t = &c.t;
    uuid(&id, t)?;
    let mut tx = c.tx().await?;
    let r = db(
        sqlx::query(
            "SELECT url, secret, challenge, challenge_expires_at FROM orb_webhook_endpoint \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid \
             AND disabled_at IS NULL",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await,
        t,
    )?
    .ok_or_else(|| ApiError::not_found(&**t))?;
    // Rolled back: no transaction or idempotency claim is held across the network.
    drop(tx);
    let bytes = |col: &str| unhex::<32>(r.get::<String, _>(col).as_str()).ok_or_else(|| stored(t));
    let mut e = Endpoint {
        url: r.get("url"),
        host: reqwest::Url::parse(r.get::<String, _>("url").as_str())
            .ok()
            .and_then(|u| u.domain().map(str::to_owned))
            .ok_or_else(|| stored(t))?,
        secret: open_secret(
            &webhook_key(&c.auth, t)?,
            &c.org,
            &id,
            &r.get::<String, _>("secret"),
        )
        .ok_or_else(|| stored(t))?,
        challenge: bytes("challenge")?,
        challenge_expires_at: r.get::<i64, _>("challenge_expires_at") as u64,
        verified: false,
    };
    if b.status != 0 && crate::suppliers::local_proof_allowed(&c.auth) {
        e.verify_ownership(b.status, &b.answer, c.now())
            .map_err(|_| ApiError::invalid_proof(&**t))?;
    } else if !probe(&PublicNet, &mut e, &id, c.now()).await {
        return Err(ApiError::invalid_proof(&**t));
    }
    let mut tx = c.tx().await?;
    db(
        sqlx::query(
            "UPDATE orb_webhook_endpoint SET verified_at = COALESCE(verified_at, $3) \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(&c.org)
        .bind(&id)
        .bind(secs(c.now(), t)?)
        .execute(&mut *tx)
        .await,
        t,
    )?;
    db(tx.commit().await, t)?;
    c.audit("WEBHOOK_VERIFIED", &id);
    Ok(c.reply(StatusCode::OK, json!({"id": id, "verified": true})))
}

async fn disable_webhook(
    State(state): State<AppState>,
    Path((tre, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, _): (Call, Value) = write_call!(state, tre, req, Admin, "disableWebhook");
    uuid(&id, &c.t)?;
    let mut tx = c.tx().await?;
    let done = db(
        sqlx::query(
            "UPDATE orb_webhook_endpoint SET disabled_at = COALESCE(disabled_at, $4) \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&id)
        .bind(secs(c.now(), &c.t)?)
        .execute(&mut *tx)
        .await,
        &c.t,
    )?;
    if done.rows_affected() == 0 {
        return Err(ApiError::not_found(&*c.t));
    }
    db(tx.commit().await, &c.t)?;
    c.audit("WEBHOOK_DISABLED", &id);
    Ok(c.reply(StatusCode::OK, json!({"id": id, "disabled": true})))
}

async fn list_deliveries(
    State(state): State<AppState>,
    Path((tre, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::Admin).await?;
    uuid(&id, &c.t)?;
    let mut tx = c.tx().await?;
    let known: bool = db(
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM orb_webhook_endpoint WHERE org_id = $1::uuid \
             AND treasury_id = $2::uuid AND id = $3::uuid)",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&id)
        .fetch_one(&mut *tx)
        .await,
        &c.t,
    )?;
    if !known {
        return Err(ApiError::not_found(&*c.t));
    }
    let rows = db(
        sqlx::query(
            "SELECT id::text AS id, body, signed_at, signature, attempts, state, next_at, \
             last_status, created_at FROM orb_webhook_delivery \
             WHERE org_id = $1::uuid AND endpoint_id = $2::uuid ORDER BY created_at DESC, id \
             LIMIT 100",
        )
        .bind(&c.org)
        .bind(&id)
        .fetch_all(&mut *tx)
        .await,
        &c.t,
    )?;
    let items: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"id": r.get::<String, _>("id"), "body": r.get::<String, _>("body"),
                   "signedAt": r.get::<i64, _>("signed_at"),
                   "signature": r.get::<String, _>("signature"),
                   "attempts": r.get::<i32, _>("attempts"), "state": r.get::<String, _>("state"),
                   "nextAt": r.get::<Option<i64>, _>("next_at"),
                   "lastStatus": r.get::<Option<i32>, _>("last_status"),
                   "createdAt": r.get::<i64, _>("created_at")})
        })
        .collect();
    Ok(c.reply(
        StatusCode::OK,
        json!({"items": items, "sending": if c.auth.webhook_key().is_some() { "ENABLED" } else { "DISABLED" }}),
    ))
}
