//! R4 risk controls (T-RISK02..15). Pure decision functions over integer smallest units.
//! Status: decision library, tested locally; not yet called from an API handler (wiring needs
//! the policy/intents modules, outside this lane's task diff). Fail closed: unknown input blocks.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

/// Why a request was refused. `detail` names the exact limiting constraint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denial {
    pub code: &'static str,
    pub subject: String,
    pub used: u128,
    pub requested: u128,
    pub limit: u128,
}

fn within(
    subject: &str,
    code: &'static str,
    used: u128,
    requested: u128,
    limit: u128,
) -> Result<(), Denial> {
    // checked_add: an overflow is a denial, never a wrap into "room".
    match used.checked_add(requested) {
        Some(total) if total <= limit => Ok(()),
        _ => Err(Denial {
            code,
            subject: subject.to_owned(),
            used,
            requested,
            limit,
        }),
    }
}

// ---- RISK-02: outstanding cap per route -------------------------------------------------------

/// Consumption of a route's outstanding cap. Only a proven resolution frees it: a lost response,
/// unknown submission or unresolved dispatch keeps counting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Open,
    Unresolved,
    ProvenResolved,
}

#[derive(Debug, Clone)]
pub struct Consumption {
    pub intent_id: String,
    pub amount: u128,
    pub resolution: Resolution,
}

pub fn outstanding(items: &[Consumption]) -> u128 {
    items
        .iter()
        .filter(|c| c.resolution != Resolution::ProvenResolved)
        .fold(0u128, |a, c| a.saturating_add(c.amount))
}

pub fn route_cap_check(
    route: &str,
    cap: u128,
    items: &[Consumption],
    requested: u128,
) -> Result<(), Denial> {
    within(
        route,
        "ROUTE_OUTSTANDING_CAP",
        outstanding(items),
        requested,
        cap,
    )
}

// ---- RISK-03 / RISK-04: network and provider exposure ------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    provider: String,
    route: String,
    network: String,
    amount: u128,
    released_by: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BookError {
    /// Same intent seen again with different provider, route, network or amount.
    Conflict,
    UnknownIntent,
}

/// Unique-intent exposure book. Keyed by intent id so a second provider's view of the same intent,
/// a replayed observation or a duplicate receipt never counts twice.
#[derive(Debug, Default, Clone)]
pub struct ExposureBook {
    entries: BTreeMap<String, Entry>,
}

impl ExposureBook {
    pub fn record(
        &mut self,
        intent: &str,
        provider: &str,
        route: &str,
        network: &str,
        amount: u128,
    ) -> Result<(), BookError> {
        let new = Entry {
            provider: provider.to_owned(),
            route: route.to_owned(),
            network: network.to_owned(),
            amount,
            released_by: None,
        };
        match self.entries.get(intent) {
            None => {
                self.entries.insert(intent.to_owned(), new);
                Ok(())
            }
            Some(old)
                if old.provider == new.provider
                    && old.route == new.route
                    && old.network == new.network
                    && old.amount == new.amount =>
            {
                Ok(())
            }
            Some(_) => Err(BookError::Conflict),
        }
    }

    /// Release on the first verified receipt. Returns true only when this call freed exposure;
    /// a duplicate receipt (same or different receipt id) frees nothing more.
    pub fn release(&mut self, intent: &str, receipt_id: &str) -> Result<bool, BookError> {
        let e = self
            .entries
            .get_mut(intent)
            .ok_or(BookError::UnknownIntent)?;
        if e.released_by.is_some() {
            return Ok(false);
        }
        e.released_by = Some(receipt_id.to_owned());
        Ok(true)
    }

    fn sum(&self, keep: impl Fn(&Entry) -> bool) -> u128 {
        self.entries
            .values()
            .filter(|e| e.released_by.is_none() && keep(e))
            .fold(0u128, |a, e| a.saturating_add(e.amount))
    }

    pub fn network_exposure(&self, network: &str) -> u128 {
        self.sum(|e| e.network == network)
    }

    /// Provider exposure across all its routes.
    pub fn provider_exposure(&self, provider: &str) -> u128 {
        self.sum(|e| e.provider == provider)
    }

    pub fn route_exposure(&self, route: &str) -> u128 {
        self.sum(|e| e.route == route)
    }
}

pub fn network_cap_check(
    book: &ExposureBook,
    network: &str,
    cap: u128,
    requested: u128,
) -> Result<(), Denial> {
    within(
        network,
        "NETWORK_EXPOSURE_CAP",
        book.network_exposure(network),
        requested,
        cap,
    )
}

/// Denial names the provider id, used, requested and limit.
pub fn provider_ceiling_check(
    book: &ExposureBook,
    provider: &str,
    ceiling: u128,
    requested: u128,
) -> Result<(), Denial> {
    within(
        provider,
        "PROVIDER_CEILING",
        book.provider_exposure(provider),
        requested,
        ceiling,
    )
}

// ---- RISK-05: supplier/counterparty exposure across outstanding invoices ------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceExposure {
    Open,
    /// A disputed allocation still holds its exposure until a proven resolution.
    Disputed,
    Settled,
}

/// Case/space/punctuation folding so "ACME  Ltd." and "acme ltd" are one counterparty.
pub fn normalize_alias(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Default, Clone)]
pub struct SupplierBook {
    alias_to_supplier: BTreeMap<String, String>,
    invoices: BTreeMap<String, (String, u128, InvoiceExposure)>,
}

impl SupplierBook {
    /// Bind an alias to a canonical supplier id. An alias already bound elsewhere is refused.
    pub fn bind_alias(&mut self, supplier_id: &str, alias: &str) -> Result<(), BookError> {
        let key = normalize_alias(alias);
        match self.alias_to_supplier.get(&key) {
            Some(existing) if existing != supplier_id => Err(BookError::Conflict),
            _ => {
                self.alias_to_supplier.insert(key, supplier_id.to_owned());
                Ok(())
            }
        }
    }

    /// Resolve any alias or the id itself to the canonical supplier id.
    pub fn resolve(&self, name_or_id: &str) -> String {
        self.alias_to_supplier
            .get(&normalize_alias(name_or_id))
            .cloned()
            .unwrap_or_else(|| name_or_id.to_owned())
    }

    pub fn put_invoice(
        &mut self,
        invoice_id: &str,
        supplier: &str,
        outstanding: u128,
        state: InvoiceExposure,
    ) {
        let sid = self.resolve(supplier);
        self.invoices
            .insert(invoice_id.to_owned(), (sid, outstanding, state));
    }

    pub fn exposure(&self, supplier: &str) -> u128 {
        let sid = self.resolve(supplier);
        self.invoices
            .values()
            .filter(|(s, _, st)| *s == sid && *st != InvoiceExposure::Settled)
            .fold(0u128, |a, (_, o, _)| a.saturating_add(*o))
    }
}

pub fn supplier_cap_check(
    book: &SupplierBook,
    supplier: &str,
    cap: u128,
    requested: u128,
) -> Result<(), Denial> {
    within(
        &book.resolve(supplier),
        "SUPPLIER_EXPOSURE_CAP",
        book.exposure(supplier),
        requested,
        cap,
    )
}

// ---- RISK-07: oracle freshness, independence and agreement -------------------------------------

pub const ORACLE_MAX_AGE_SECS: u64 = 60;
pub const ORACLE_MIN_SOURCES: usize = 2;
pub const ORACLE_MAX_SPREAD_BPS: u128 = 50;

#[derive(Debug, Clone)]
pub struct PriceObs {
    pub source: String,
    /// Upstream the source derives from. Two sources with the same upstream are correlated, not independent.
    pub upstream: String,
    /// Positive integer price in fixed scale; zero or negative is never representable.
    pub price: u128,
    pub observed_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OracleBlock {
    /// Nothing known: dependent decisions block.
    Unknown,
    Stale,
    InsufficientIndependentSources,
    Divergent,
    InvalidPrice,
}

/// Returns the lower of the agreeing prices (conservative) or the reason dependent decisions block.
pub fn oracle_decide(obs: &[PriceObs], now: u64) -> Result<u128, OracleBlock> {
    if obs.is_empty() {
        return Err(OracleBlock::Unknown);
    }
    if obs.iter().any(|o| o.price == 0) {
        return Err(OracleBlock::InvalidPrice);
    }
    // future-dated observations are not fresh evidence either
    let fresh: Vec<&PriceObs> = obs
        .iter()
        .filter(|o| o.observed_at <= now && now - o.observed_at <= ORACLE_MAX_AGE_SECS)
        .collect();
    if fresh.is_empty() {
        return Err(OracleBlock::Stale);
    }
    let sources: BTreeSet<&str> = fresh.iter().map(|o| o.source.as_str()).collect();
    let upstreams: BTreeSet<&str> = fresh.iter().map(|o| o.upstream.as_str()).collect();
    if sources.len() < ORACLE_MIN_SOURCES || upstreams.len() < ORACLE_MIN_SOURCES {
        return Err(
            if fresh.len() < obs.len() && sources.len() < ORACLE_MIN_SOURCES {
                OracleBlock::Stale
            } else {
                OracleBlock::InsufficientIndependentSources
            },
        );
    }
    let lo = fresh.iter().map(|o| o.price).min().unwrap_or(0);
    let hi = fresh.iter().map(|o| o.price).max().unwrap_or(0);
    // spread <= 50 bps of the lower positive price; checked_mul: overflow is divergence.
    let ok = hi
        .checked_sub(lo)
        .and_then(|d| d.checked_mul(10_000))
        .zip(lo.checked_mul(ORACLE_MAX_SPREAD_BPS))
        .is_some_and(|(l, r)| l <= r);
    if ok {
        Ok(lo)
    } else {
        Err(OracleBlock::Divergent)
    }
}

// ---- RISK-08: stablecoin deviation hold and recovery -------------------------------------------

pub const DEPEG_HOLD_BPS: u32 = 100;
pub const DEPEG_CLEAR_BPS: u32 = 50;
pub const DEPEG_SAMPLE_SECS: u64 = 30;
pub const DEPEG_CLEAR_SAMPLES: u8 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepegState {
    Normal,
    /// Dependent proposals are held. `good` counts consecutive 30s samples within 50 bps.
    Held {
        since: u64,
        good: u8,
        last_sample: u64,
    },
    /// Quiet again but a human must acknowledge before reevaluation.
    AwaitingAck {
        since: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepegEvent {
    Held { at: u64, deviation_bps: u32 },
    Recovered { at: u64 },
    Acknowledged { at: u64, operator: String },
}

#[derive(Debug, Clone)]
pub struct DepegMonitor {
    pub state: DepegState,
    /// Every response is recorded; never overwritten.
    pub log: Vec<DepegEvent>,
}

impl Default for DepegMonitor {
    fn default() -> Self {
        Self {
            state: DepegState::Normal,
            log: Vec::new(),
        }
    }
}

impl DepegMonitor {
    pub fn allows_proposals(&self) -> bool {
        self.state == DepegState::Normal
    }

    /// Feed one sample. `deviation_bps` is the absolute deviation from peg.
    pub fn sample(&mut self, at: u64, deviation_bps: u32) {
        match self.state.clone() {
            DepegState::Normal => {
                if deviation_bps >= DEPEG_HOLD_BPS {
                    self.state = DepegState::Held {
                        since: at,
                        good: 0,
                        last_sample: at,
                    };
                    self.log.push(DepegEvent::Held { at, deviation_bps });
                }
            }
            DepegState::Held {
                since,
                good,
                last_sample,
            } => {
                if deviation_bps > DEPEG_CLEAR_BPS {
                    // a bad sample restarts the clean streak
                    self.state = DepegState::Held {
                        since,
                        good: 0,
                        last_sample: at,
                    };
                } else if at.saturating_sub(last_sample) >= DEPEG_SAMPLE_SECS {
                    let good = good + 1;
                    if good >= DEPEG_CLEAR_SAMPLES {
                        self.state = DepegState::AwaitingAck { since };
                        self.log.push(DepegEvent::Recovered { at });
                    } else {
                        self.state = DepegState::Held {
                            since,
                            good,
                            last_sample: at,
                        };
                    }
                }
                // an in-spacing duplicate sample is ignored: it is not an independent observation
            }
            DepegState::AwaitingAck { since } => {
                if deviation_bps >= DEPEG_HOLD_BPS {
                    self.state = DepegState::Held {
                        since: at,
                        good: 0,
                        last_sample: at,
                    };
                    self.log.push(DepegEvent::Held { at, deviation_bps });
                } else if deviation_bps > DEPEG_CLEAR_BPS {
                    self.state = DepegState::Held {
                        since,
                        good: 0,
                        last_sample: at,
                    };
                }
            }
        }
    }

    /// Operator acknowledgement allows reevaluation, only after a recorded recovery.
    pub fn acknowledge(&mut self, at: u64, operator: &str) -> bool {
        if operator.is_empty() || !matches!(self.state, DepegState::AwaitingAck { .. }) {
            return false;
        }
        self.state = DepegState::Normal;
        self.log.push(DepegEvent::Acknowledged {
            at,
            operator: operator.to_owned(),
        });
        true
    }
}

// ---- RISK-13: external signed verdict (advisory only) ------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerdictKind {
    Allow,
    Deny,
}

/// What a trusted external screening issuer attests. Bound to one actor and one quote.
#[derive(Debug, Clone)]
pub struct Verdict {
    pub issuer: String,
    pub actor: String,
    pub quote_id: String,
    pub nonce: String,
    pub expires_at: u64,
    pub kind: VerdictKind,
    pub signature: [u8; 64],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerdictError {
    UntrustedIssuer,
    Revoked,
    BadSignature,
    Expired,
    WrongActor,
    WrongQuote,
    Replay,
}

/// Canonical signed bytes. Length-prefixed fields: no field can bleed into the next.
pub fn verdict_message(v: &Verdict) -> Vec<u8> {
    let mut m = b"orbitra/risk-verdict/v1".to_vec();
    for f in [&v.issuer, &v.actor, &v.quote_id, &v.nonce] {
        m.extend_from_slice(&(f.len() as u32).to_be_bytes());
        m.extend_from_slice(f.as_bytes());
    }
    m.extend_from_slice(&v.expires_at.to_be_bytes());
    m.push(match v.kind {
        VerdictKind::Allow => 1,
        VerdictKind::Deny => 2,
    });
    m
}

#[derive(Debug, Default)]
pub struct VerdictVerifier {
    trusted: BTreeMap<String, ed25519_dalek::VerifyingKey>,
    revoked: BTreeSet<String>,
    seen: BTreeSet<(String, String)>,
}

impl VerdictVerifier {
    pub fn trust(&mut self, issuer: &str, key: ed25519_dalek::VerifyingKey) {
        self.trusted.insert(issuer.to_owned(), key);
    }

    pub fn revoke(&mut self, issuer: &str) {
        self.revoked.insert(issuer.to_owned());
    }

    /// Verify scope, issuer, signature and expiry, then consume the nonce. The nonce is consumed
    /// only after every other check passes, so a bad replay attempt cannot burn a good verdict.
    pub fn verify(
        &mut self,
        v: &Verdict,
        actor: &str,
        quote_id: &str,
        now: u64,
    ) -> Result<VerdictKind, VerdictError> {
        let key = self
            .trusted
            .get(&v.issuer)
            .ok_or(VerdictError::UntrustedIssuer)?;
        if self.revoked.contains(&v.issuer) {
            return Err(VerdictError::Revoked);
        }
        let sig = ed25519_dalek::Signature::from_bytes(&v.signature);
        key.verify_strict(&verdict_message(v), &sig)
            .map_err(|_| VerdictError::BadSignature)?;
        if now >= v.expires_at {
            return Err(VerdictError::Expired);
        }
        if v.actor != actor {
            return Err(VerdictError::WrongActor);
        }
        if v.quote_id != quote_id {
            return Err(VerdictError::WrongQuote);
        }
        if !self.seen.insert((v.issuer.clone(), v.nonce.clone())) {
            return Err(VerdictError::Replay);
        }
        Ok(v.kind)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Final {
    Allow,
    Deny,
}

/// A verdict can only add a denial. It never turns a local denial into an allow, and an invalid
/// or missing verdict never relaxes anything.
pub fn combine(local_allows: bool, verdict: Result<VerdictKind, VerdictError>) -> Final {
    match (local_allows, verdict) {
        (true, Ok(VerdictKind::Deny)) => Final::Deny,
        (true, _) => Final::Allow,
        (false, _) => Final::Deny,
    }
}

// ---- RISK-15: circuit breaker with hysteresis, cooldown and audited manual reset ---------------

pub const BREAKER_TRIP_FAILURES: u8 = 3;
pub const BREAKER_QUIET_SECS: u64 = 300;
pub const BREAKER_RESET_GOOD_PROBES: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakerState {
    Closed,
    Open { tripped_at: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BreakerEvent {
    Probe {
        at: u64,
        ok: bool,
    },
    Tripped {
        at: u64,
    },
    Reset {
        at: u64,
        admin: String,
        reason: String,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum ResetError {
    NotOpen,
    NotAdmin,
    NoReason,
    /// Fewer than 5 minutes since the last failed probe.
    NotQuiet,
    /// Need three consecutive good probes.
    NotRecovered,
}

#[derive(Debug, Clone)]
pub struct Breaker {
    pub state: BreakerState,
    consecutive_failures: u8,
    consecutive_good: u8,
    last_failure_at: Option<u64>,
    /// Append-only. Probes are recorded in every state: observation is never suppressed.
    pub log: Vec<BreakerEvent>,
}

impl Default for Breaker {
    fn default() -> Self {
        Self {
            state: BreakerState::Closed,
            consecutive_failures: 0,
            consecutive_good: 0,
            last_failure_at: None,
            log: Vec::new(),
        }
    }
}

impl Breaker {
    /// New dependent dispatch is allowed only while closed.
    pub fn allows_dispatch(&self) -> bool {
        self.state == BreakerState::Closed
    }

    pub fn probe(&mut self, at: u64, ok: bool) {
        self.log.push(BreakerEvent::Probe { at, ok });
        if ok {
            self.consecutive_failures = 0;
            self.consecutive_good = self.consecutive_good.saturating_add(1);
            return;
        }
        self.consecutive_good = 0;
        self.last_failure_at = Some(at);
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.state == BreakerState::Closed && self.consecutive_failures >= BREAKER_TRIP_FAILURES
        {
            self.state = BreakerState::Open { tripped_at: at };
            self.log.push(BreakerEvent::Tripped { at });
        }
    }

    /// Hysteresis: tripping needs 3 failures, closing needs 5 quiet minutes + 3 good probes + an
    /// admin acting with a recorded reason. Good probes alone never close it.
    pub fn manual_reset(
        &mut self,
        at: u64,
        admin: &str,
        is_admin: bool,
        reason: &str,
    ) -> Result<(), ResetError> {
        if !matches!(self.state, BreakerState::Open { .. }) {
            return Err(ResetError::NotOpen);
        }
        if !is_admin || admin.is_empty() {
            return Err(ResetError::NotAdmin);
        }
        if reason.trim().is_empty() {
            return Err(ResetError::NoReason);
        }
        if self
            .last_failure_at
            .is_some_and(|f| at.saturating_sub(f) < BREAKER_QUIET_SECS)
        {
            return Err(ResetError::NotQuiet);
        }
        if self.consecutive_good < BREAKER_RESET_GOOD_PROBES {
            return Err(ResetError::NotRecovered);
        }
        self.state = BreakerState::Closed;
        self.consecutive_failures = 0;
        self.log.push(BreakerEvent::Reset {
            at,
            admin: admin.to_owned(),
            reason: reason.to_owned(),
        });
        Ok(())
    }
}
