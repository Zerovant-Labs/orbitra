//! R4 risk controls (T-RISK02..15) and the service that stores their inputs (B03-service).
//! The first half is pure rules over integer smallest units. The second half ("service") loads rows,
//! asks the rules and writes the hold in the same transaction. Fail closed: unknown input blocks.
//! A treasury is enforced once it has a limit revision. Without a durable store none can exist.
#![allow(dead_code)]

use crate::auth::{is_valid_uuid_v4, ApiError, Permission};
use crate::b07::{
    begin, begin_read, db, iso, load_key, lock_treasury, org_tx, parse_signature, parse_time,
    signed_message, unprocessable, Tx, Write,
};
use crate::rails::route_id_str;
use crate::treasury::{
    api_error, parse_canonical_amount, state_conflict, AppState, BackendState, ORBAX_ASSET_ID,
    ORBLZ_DEST_ASSET_ID, ORBLZ_SOURCE_ASSET_ID, SEPOLIA_USDC_ASSET_ID, STELLAR_USDC_ASSET_ID,
};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use orbitra_rail_common::{ErrorCode, Role, RouteId};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum DepegEvent {
    Held { at: u64, deviation_bps: u32 },
    Recovered { at: u64 },
    Acknowledged { at: u64, operator: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepegMonitor {
    pub state: DepegState,
    /// Every response is recorded; never overwritten.
    #[serde(skip)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BreakerState {
    Closed,
    Open { tripped_at: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Breaker {
    pub state: BreakerState,
    consecutive_failures: u8,
    consecutive_good: u8,
    last_failure_at: Option<u64>,
    /// Append-only. Probes are recorded in every state: observation is never suppressed.
    #[serde(skip)]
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

// ==== service (B03) ==============================================================================

const PROVIDERS: [&str; 3] = ["cctp", "oft", "its"];
const ROUTES: [RouteId; 4] = [
    RouteId::CctpStellarSepoliaUsdcV1,
    RouteId::CctpSepoliaStellarUsdcV1,
    RouteId::OftStellarSepoliaOrblzV1,
    RouteId::ItsStellarSepoliaOrbaxV1,
];
/// One dollar. Prices and PROVIDER / NETWORK caps are integers in micro-USD.
const PEG: u128 = 1_000_000;

fn provider_of(route: &RouteId) -> &'static str {
    route_id_str(route).split('-').next().unwrap_or("")
}

fn wire<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn networks_of(route: &RouteId) -> [String; 2] {
    let (a, b) = crate::intents::route_networks(route);
    [wire(&a), wire(&b)]
}

fn asset_decimals(asset: &str) -> Option<u32> {
    match asset {
        STELLAR_USDC_ASSET_ID | ORBLZ_SOURCE_ASSET_ID => Some(7),
        SEPOLIA_USDC_ASSET_ID | ORBLZ_DEST_ASSET_ID | ORBAX_ASSET_ID => Some(6),
        _ => None,
    }
}

fn is_pegged(asset: &str) -> bool {
    asset == STELLAR_USDC_ASSET_ID || asset == SEPOLIA_USDC_ASSET_ID
}

/// Rounds up: exposure is never understated. None on overflow or an unknown asset.
fn micro_usd(atoms: u128, price: u128, asset: &str) -> Option<u128> {
    let unit = 10u128.pow(asset_decimals(asset)?);
    Some(atoms.checked_mul(price)?.div_ceil(unit))
}

fn denied(d: &Denial) -> String {
    format!(
        "{} {} used={} requested={} limit={}",
        d.code, d.subject, d.used, d.requested, d.limit
    )
}

struct Limit {
    scope: String,
    subject: String,
    cap: u128,
}

/// The newest limit revision and its rows. Revision 0 = the treasury is not enforced.
async fn load_limits(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    t: &str,
) -> Result<(i32, Vec<Limit>), ApiError> {
    let rows = sqlx::query(
        "SELECT revision, scope, subject, cap::text AS cap FROM orb_risk_limit \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND revision = \
           (SELECT max(revision) FROM orb_risk_limit WHERE org_id = $1::uuid AND treasury_id = $2::uuid) \
         ORDER BY scope, subject",
    )
    .bind(org)
    .bind(treasury)
    .fetch_all(&mut **tx)
    .await
    .map_err(db(t))?;
    let revision = rows.first().map_or(0, |r| r.get("revision"));
    let mut out = Vec::new();
    for r in rows {
        out.push(Limit {
            scope: r.get("scope"),
            subject: r.get("subject"),
            cap: r
                .get::<String, _>("cap")
                .parse()
                .map_err(|_| ApiError::dependency_unavailable(t))?,
        });
    }
    Ok((revision, out))
}

struct Out {
    intent: String,
    route: RouteId,
    asset: String,
    amount: u128,
}

/// Intents of the treasury that still consume exposure, derived from persisted state: a hold (or a
/// state past approval) with no proven resolution. A lost response or unknown submission keeps counting.
async fn load_outstanding(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    now: u64,
    t: &str,
) -> Result<Vec<Out>, ApiError> {
    let rows = sqlx::query(
        "SELECT i.id::text AS id, q.route, q.asset, q.gross::text AS gross FROM orb_intent i \
         JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id \
         WHERE i.org_id = $1::uuid AND i.treasury_id = $2::uuid \
           AND i.status NOT IN ('DENIED', 'CANCELLED', 'EXPIRED', 'FAILED_SOURCE', 'COMPLETED', 'RECLAIMED') \
           AND NOT EXISTS (SELECT 1 FROM orb_receipt r WHERE r.org_id = i.org_id AND r.intent_id = i.id) \
           AND (i.status NOT IN ('DRAFT', 'AWAITING_APPROVAL', 'AUTHORIZED') \
                OR (i.deadline > to_timestamp($3::double precision) AND EXISTS (SELECT 1 FROM orb_risk_hold h \
                    WHERE h.org_id = i.org_id AND h.treasury_id = i.treasury_id AND h.intent_id = i.id)))",
    )
    .bind(org)
    .bind(treasury)
    .bind(now as f64)
    .fetch_all(&mut **tx)
    .await
    .map_err(db(t))?;
    let bad = || ApiError::dependency_unavailable(t);
    rows.iter()
        .map(|r| {
            Ok(Out {
                intent: r.get("id"),
                route: serde_json::from_value(Value::String(r.get("route"))).map_err(|_| bad())?,
                asset: r.get("asset"),
                amount: r.get::<String, _>("gross").parse().map_err(|_| bad())?,
            })
        })
        .collect()
}

/// The asset's price from independent, unrevoked sources, or why it is unknown (RISK-07).
async fn load_price(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    asset: &str,
    now: u64,
    t: &str,
) -> Result<Result<u128, OracleBlock>, ApiError> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (o.source_id) o.source_id::text AS source_id, s.correlation_group, \
                o.value::text AS value, extract(epoch FROM o.observed_at)::bigint AS at \
         FROM orb_risk_observation o \
         JOIN orb_evidence_source s ON s.org_id = o.org_id AND s.treasury_id = o.treasury_id AND s.id = o.source_id \
         JOIN orb_evidence_key k ON k.org_id = o.org_id AND k.treasury_id = o.treasury_id \
              AND k.source_id = o.source_id AND k.key_id = o.key_id \
         WHERE o.org_id = $1::uuid AND o.treasury_id = $2::uuid AND o.kind = 'PRICE' AND o.subject = $3 \
               AND k.revoked_at IS NULL \
         ORDER BY o.source_id, o.observed_at DESC",
    )
    .bind(org)
    .bind(treasury)
    .bind(asset)
    .fetch_all(&mut **tx)
    .await
    .map_err(db(t))?;
    let obs: Vec<PriceObs> = rows
        .iter()
        .map(|r| PriceObs {
            source: r.get("source_id"),
            upstream: r.get("correlation_group"),
            price: r.get::<String, _>("value").parse().unwrap_or(0),
            observed_at: u64::try_from(r.get::<i64, _>("at")).unwrap_or(0),
        })
        .collect();
    Ok(oracle_decide(&obs, now))
}

/// Prices of every asset in the book. An unknown price is remembered as the reason.
async fn load_prices(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    assets: BTreeSet<&str>,
    now: u64,
    t: &str,
) -> Result<BTreeMap<String, Result<u128, OracleBlock>>, ApiError> {
    let mut out = BTreeMap::new();
    for a in assets {
        out.insert(
            a.to_owned(),
            load_price(tx, org, treasury, a, now, t).await?,
        );
    }
    Ok(out)
}

/// Unique-intent USD book for one provider or network. Err = the asset whose value is unknown.
fn usd_book<'a>(
    items: &'a [Out],
    prices: &BTreeMap<String, Result<u128, OracleBlock>>,
    keep: impl Fn(&Out) -> bool,
    subject: &str,
) -> Result<ExposureBook, &'a str> {
    let mut book = ExposureBook::default();
    for o in items.iter().filter(|o| keep(o)) {
        let usd = prices
            .get(&o.asset)
            .and_then(|p| p.ok())
            .and_then(|p| micro_usd(o.amount, p, &o.asset))
            .ok_or(o.asset.as_str())?;
        // Provider and network are both `subject`: the caller asks for exactly one of them.
        let _ = book.record(&o.intent, subject, route_id_str(&o.route), subject, usd);
    }
    Ok(book)
}

async fn supplier_refusal(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    digest: &str,
    limits: &[Limit],
    t: &str,
) -> Result<Vec<String>, ApiError> {
    let invoices = sqlx::query(
        "SELECT i.id::text AS id, i.asset, i.outstanding::text AS outstanding, i.state, \
                s.id::text AS supplier_id, s.name, \
                EXISTS (SELECT 1 FROM orb_allocation a WHERE a.org_id = i.org_id AND a.invoice_id = i.id \
                        AND a.leg_id = $3 AND a.state <> 'RELEASED') AS paying \
         FROM orb_invoice i JOIN orb_supplier s ON s.org_id = i.org_id AND s.id = i.supplier_id \
         WHERE i.org_id = $1::uuid AND i.treasury_id = $2::uuid",
    )
    .bind(org)
    .bind(treasury)
    .bind(digest)
    .fetch_all(&mut **tx)
    .await
    .map_err(db(t))?;
    let mut out = Vec::new();
    for paying in invoices.iter().filter(|r| r.get::<bool, _>("paying")) {
        let (alias, asset) = (
            normalize_alias(paying.get("name")),
            paying.get::<String, _>("asset"),
        );
        // A cap set on any duplicate of this counterparty applies to all of them.
        let cap = limits
            .iter()
            .filter(|l| l.scope == "SUPPLIER")
            .filter(|l| {
                invoices.iter().any(|r| {
                    r.get::<String, _>("supplier_id") == l.subject
                        && normalize_alias(r.get("name")) == alias
                })
            })
            .map(|l| l.cap)
            .min();
        let Some(cap) = cap else { continue };
        let mut book = SupplierBook::default();
        for r in invoices
            .iter()
            .filter(|r| r.get::<String, _>("asset") == asset)
        {
            let state = match r.get::<String, _>("state").as_str() {
                "PAID" | "CLOSED" => InvoiceExposure::Settled,
                "DISPUTED" => InvoiceExposure::Disputed,
                _ => InvoiceExposure::Open,
            };
            book.put_invoice(
                r.get("id"),
                &normalize_alias(r.get("name")),
                r.get::<String, _>("outstanding")
                    .parse()
                    .unwrap_or(u128::MAX),
                state,
            );
        }
        // The invoice being paid is already in the book, so nothing extra is requested.
        if let Err(d) = supplier_cap_check(&book, &alias, cap, 0) {
            out.push(denied(&d));
        }
    }
    Ok(out)
}

/// What is being checked, copied out of the in-memory store so no lock is held across the database.
struct Candidate {
    intent: String,
    treasury: String,
    digest: String,
    route: RouteId,
    asset: String,
    destination_asset: String,
    gross: u128,
}

fn candidate(
    backend: &BackendState,
    org: &str,
    intent: &str,
    t: &str,
) -> Result<Candidate, ApiError> {
    let s = backend.store.read().expect("backend read lock");
    let agg = s
        .intents
        .get(intent)
        .filter(|a| a.intent.org_id == org)
        .ok_or_else(|| ApiError::not_found(t))?;
    let q = &s
        .quotes
        .get(&agg.intent.quote_id)
        .ok_or_else(|| ApiError::not_found(t))?
        .quote;
    Ok(Candidate {
        intent: intent.to_owned(),
        treasury: agg.intent.treasury_id.clone(),
        digest: agg.intent.digest.clone(),
        route: q.route.clone(),
        asset: q.asset.clone(),
        destination_asset: q.destination_asset.clone(),
        gross: parse_canonical_amount(&q.gross).map_err(|_| ApiError::invalid_request(t))?,
    })
}

async fn refusals(
    tx: &mut Tx,
    org: &str,
    c: &Candidate,
    limits: &[Limit],
    now: u64,
    t: &str,
) -> Result<Vec<String>, ApiError> {
    let treasury = c.treasury.as_str();
    let mut out = Vec::new();
    let stored: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM orb_intent WHERE org_id = $1::uuid AND id = $2::uuid)",
    )
    .bind(org)
    .bind(&c.intent)
    .fetch_one(&mut **tx)
    .await
    .map_err(db(t))?;
    if !stored {
        return Ok(vec!["INTENT_NOT_PERSISTED".to_owned()]);
    }
    let mut items = load_outstanding(tx, org, treasury, now, t).await?;
    items.retain(|o| o.intent != c.intent);

    let route = route_id_str(&c.route);
    match limits
        .iter()
        .find(|l| l.scope == "ROUTE" && l.subject == route)
    {
        None => out.push(format!("ROUTE_LIMIT_UNKNOWN {route}")),
        Some(l) => {
            let used: Vec<Consumption> = items
                .iter()
                .filter(|o| o.route == c.route)
                .map(|o| Consumption {
                    intent_id: o.intent.clone(),
                    amount: o.amount,
                    resolution: Resolution::Open,
                })
                .collect();
            if let Err(d) = route_cap_check(route, l.cap, &used, c.gross) {
                out.push(denied(&d));
            }
        }
    }

    let provider = provider_of(&c.route);
    let networks = networks_of(&c.route);
    let usd_limits: Vec<&Limit> = limits
        .iter()
        .filter(|l| {
            (l.scope == "PROVIDER" && l.subject == provider)
                || (l.scope == "NETWORK" && networks.contains(&l.subject))
        })
        .collect();
    if !usd_limits.is_empty() {
        let mut assets: BTreeSet<&str> = items.iter().map(|o| o.asset.as_str()).collect();
        assets.insert(&c.asset);
        let prices = load_prices(tx, org, treasury, assets, now, t).await?;
        for l in usd_limits {
            let provider_scope = l.scope == "PROVIDER";
            let book = usd_book(
                &items,
                &prices,
                |o| {
                    if provider_scope {
                        provider_of(&o.route) == l.subject
                    } else {
                        networks_of(&o.route).contains(&l.subject)
                    }
                },
                &l.subject,
            );
            let requested = prices[&c.asset]
                .ok()
                .and_then(|p| micro_usd(c.gross, p, &c.asset));
            match (book, requested) {
                (Ok(book), Some(requested)) => {
                    let check = if provider_scope {
                        provider_ceiling_check(&book, &l.subject, l.cap, requested)
                    } else {
                        network_cap_check(&book, &l.subject, l.cap, requested)
                    };
                    if let Err(d) = check {
                        out.push(denied(&d));
                    }
                }
                (book, _) => {
                    let asset = book.err().unwrap_or(&c.asset);
                    let why = prices
                        .get(asset)
                        .and_then(|p| p.err())
                        .unwrap_or(OracleBlock::Unknown);
                    out.push(format!("PRICE_UNKNOWN {asset} {why:?}"));
                }
            }
        }
    }

    out.extend(supplier_refusal(tx, org, treasury, &c.digest, limits, t).await?);

    let monitors = load_monitors(tx, org, treasury, t).await?;
    for (kind, subject, state) in &monitors {
        if *kind == "BREAKER" && subject == provider && blocked(kind, state) {
            out.push(format!("BREAKER_OPEN {subject}"));
        }
        if *kind == "DEPEG"
            && (*subject == c.asset || *subject == c.destination_asset)
            && blocked(kind, state)
        {
            out.push(format!("DEPEG_HOLD {subject}"));
        }
    }

    // A stored denial stays: neither expiry nor a later ALLOW relaxes it.
    let denial: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM orb_risk_verdict WHERE org_id = $1::uuid AND intent_id = $2::uuid AND verdict = 'DENY')",
    )
    .bind(org)
    .bind(&c.intent)
    .fetch_one(&mut **tx)
    .await
    .map_err(db(t))?;
    if denial {
        out.push("EXTERNAL_VERDICT_DENY".to_owned());
    }
    out.dedup();
    Ok(out)
}

/// Check every rule and, when all pass, write the hold, in one transaction serialised per treasury
/// across API instances. Empty = allowed.
pub(crate) async fn gate(
    backend: &BackendState,
    org: &str,
    intent: &str,
    phase: &'static str,
    now: u64,
    t: &str,
) -> Result<Vec<String>, ApiError> {
    if backend.pg.is_none() {
        // No durable store: no limit can have been set, so nothing is enforced.
        return Ok(Vec::new());
    }
    let c = candidate(backend, org, intent, t)?;
    let mut tx = org_tx(backend, org, t).await?;
    lock_treasury(&mut tx, &c.treasury, t).await?;
    let (revision, limits) = load_limits(&mut tx, org, &c.treasury, t).await?;
    if revision == 0 {
        return Ok(Vec::new());
    }
    let out = refusals(&mut tx, org, &c, &limits, now, t).await?;
    sqlx::query(
        "INSERT INTO orb_risk_decision (org_id, treasury_id, intent_id, phase, limit_revision, refusals, at) \
         SELECT $1::uuid, $2::uuid, id, $4, $5, $6::jsonb, to_timestamp($7::double precision) \
         FROM orb_intent WHERE org_id = $1::uuid AND id = $3::uuid",
    )
    .bind(org)
    .bind(&c.treasury)
    .bind(&c.intent)
    .bind(phase)
    .bind(revision)
    .bind(json!(out).to_string())
    .bind(now as f64)
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    if out.is_empty() {
        sqlx::query(
            "INSERT INTO orb_risk_hold (org_id, treasury_id, intent_id, held_at) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, to_timestamp($4::double precision)) ON CONFLICT DO NOTHING",
        )
        .bind(org)
        .bind(&c.treasury)
        .bind(&c.intent)
        .bind(now as f64)
        .execute(&mut *tx)
        .await
        .map_err(db(t))?;
    }
    tx.commit().await.map_err(db(t))?;
    Ok(out)
}

/// The prepare-path form of [`gate`]: a refusal is the error.
pub(crate) async fn gate_prepare(
    backend: &BackendState,
    org: &str,
    intent: &str,
    now: u64,
    t: &str,
) -> Result<(), ApiError> {
    let out = gate(backend, org, intent, "PREPARE", now, t).await?;
    if out.is_empty() {
        return Ok(());
    }
    Err(unprocessable(
        ErrorCode::PolicyDenied,
        &format!("Risk limits refuse this transaction: {}", out.join("; ")),
        "Read the treasury risk view, resolve the named constraint and retry.",
        t,
    ))
}

// ---- monitors -----------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Default)]
struct Stored<M> {
    m: M,
    /// Newest observation fed in; older ones never rewind a monitor.
    last: u64,
}

async fn load_monitors(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    t: &str,
) -> Result<Vec<(&'static str, String, Value)>, ApiError> {
    Ok(sqlx::query(
        "SELECT kind, subject, state::text AS state FROM orb_risk_monitor \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid ORDER BY kind, subject",
    )
    .bind(org)
    .bind(treasury)
    .fetch_all(&mut **tx)
    .await
    .map_err(db(t))?
    .iter()
    .map(|r| {
        (
            if r.get::<String, _>("kind") == "BREAKER" {
                "BREAKER"
            } else {
                "DEPEG"
            },
            r.get("subject"),
            serde_json::from_str(&r.get::<String, _>("state")).unwrap_or(Value::Null),
        )
    })
    .collect())
}

/// An unreadable state blocks.
fn blocked(kind: &str, state: &Value) -> bool {
    if kind == "BREAKER" {
        serde_json::from_value::<Stored<Breaker>>(state.clone())
            .map_or(true, |s| !s.m.allows_dispatch())
    } else {
        serde_json::from_value::<Stored<DepegMonitor>>(state.clone())
            .map_or(true, |s| !s.m.allows_proposals())
    }
}

async fn load_monitor<M: Default + for<'de> Deserialize<'de>>(
    tx: &mut Tx,
    w: &Write,
    kind: &str,
    subject: &str,
    t: &str,
) -> Result<Option<Stored<M>>, ApiError> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT state::text FROM orb_risk_monitor \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND kind = $3 AND subject = $4",
    )
    .bind(&w.org)
    .bind(&w.treasury)
    .bind(kind)
    .bind(subject)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db(t))?;
    raw.map(|s| serde_json::from_str(&s).map_err(|_| ApiError::dependency_unavailable(t)))
        .transpose()
}

/// Persist the state and append the events this step produced.
async fn save_monitor<M: Serialize, E: Serialize>(
    tx: &mut Tx,
    w: &Write,
    kind: &str,
    subject: &str,
    stored: &Stored<M>,
    events: &[E],
    t: &str,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO orb_risk_monitor (org_id, treasury_id, kind, subject, state, updated_at) \
         VALUES ($1::uuid, $2::uuid, $3, $4, $5::jsonb, to_timestamp($6::double precision)) \
         ON CONFLICT (org_id, treasury_id, kind, subject) DO UPDATE SET state = EXCLUDED.state, updated_at = EXCLUDED.updated_at",
    )
    .bind(&w.org)
    .bind(&w.treasury)
    .bind(kind)
    .bind(subject)
    .bind(json!(stored).to_string())
    .bind(w.now as f64)
    .execute(&mut **tx)
    .await
    .map_err(db(t))?;
    for e in events {
        sqlx::query(
            "INSERT INTO orb_risk_event (org_id, treasury_id, kind, subject, event, at) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5::jsonb, to_timestamp($6::double precision))",
        )
        .bind(&w.org)
        .bind(&w.treasury)
        .bind(kind)
        .bind(subject)
        .bind(json!(e).to_string())
        .bind(w.now as f64)
        .execute(&mut **tx)
        .await
        .map_err(db(t))?;
    }
    Ok(())
}

// ---- routes -------------------------------------------------------------------------------------

macro_rules! begin_write {
    ($body:ty, $state:ident, $treasury:ident, $req:ident, $perm:ident, $op:literal, $t:ident) => {
        match begin::<$body>(&$state, &$treasury, $req, Permission::$perm, $op, $t).await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        }
    };
}

async fn write_tx(state: &AppState, w: &Write, t: &str) -> Result<Tx, ApiError> {
    let mut tx = org_tx(crate::b07::backend(state, t)?, &w.org, t).await?;
    lock_treasury(&mut tx, &w.treasury, t).await?;
    Ok(tx)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LimitInput {
    scope: String,
    subject: String,
    cap: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewLimits {
    limits: Vec<LimitInput>,
}

async fn set_limits(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = begin_write!(NewLimits, state, treasury, req, Admin, "setRiskLimits", t);
    let mut seen = BTreeSet::new();
    let known = |l: &LimitInput| match l.scope.as_str() {
        "ROUTE" => ROUTES.iter().any(|r| route_id_str(r) == l.subject),
        "PROVIDER" => PROVIDERS.contains(&l.subject.as_str()),
        "NETWORK" => ROUTES.iter().any(|r| networks_of(r).contains(&l.subject)),
        "SUPPLIER" => is_valid_uuid_v4(&l.subject),
        _ => false,
    };
    if body.limits.is_empty()
        || body.limits.len() > 100
        || !body.limits.iter().all(|l| {
            known(l)
                && parse_canonical_amount(&l.cap).is_ok()
                && seen.insert((l.scope.clone(), l.subject.clone()))
        })
    {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = write_tx(&state, &w, t).await?;
    let revision = load_limits(&mut tx, &w.org, &w.treasury, t).await?.0 + 1;
    for l in &body.limits {
        if l.scope == "SUPPLIER" {
            let ours: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM orb_supplier WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid)",
            )
            .bind(&w.org)
            .bind(&w.treasury)
            .bind(&l.subject)
            .fetch_one(&mut *tx)
            .await
            .map_err(db(t))?;
            if !ours {
                return Err(ApiError::not_found(t));
            }
        }
        sqlx::query(
            "INSERT INTO orb_risk_limit (org_id, treasury_id, revision, scope, subject, cap, set_by, set_at) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::numeric, $7::uuid, to_timestamp($8::double precision))",
        )
        .bind(&w.org)
        .bind(&w.treasury)
        .bind(revision)
        .bind(&l.scope)
        .bind(&l.subject)
        .bind(&l.cap)
        .bind(&w.user)
        .bind(w.now as f64)
        .execute(&mut *tx)
        .await
        .map_err(db(t))?;
    }
    tx.commit().await.map_err(db(t))?;
    let out = json!({ "revision": revision, "count": body.limits.len() });
    let object = revision.to_string();
    w.finish(
        &state,
        StatusCode::CREATED,
        "risk.limits.set",
        &object,
        out,
        t,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewObservation {
    source_id: String,
    key_id: String,
    kind: String,
    subject: String,
    value: String,
    observed_at: String,
    signature: String,
}

async fn submit_observation(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = begin_write!(
        NewObservation,
        state,
        treasury,
        req,
        HumanWrite,
        "submitRiskObservation",
        t
    );
    let at = parse_time(&body.observed_at, t)?;
    let signature = parse_signature(&body.signature, t)?;
    let value = parse_canonical_amount(&body.value).map_err(|_| ApiError::invalid_request(t))?;
    let price = body.kind == "PRICE" && value > 0 && asset_decimals(&body.subject).is_some();
    let probe = body.kind == "PROBE" && value <= 1 && PROVIDERS.contains(&body.subject.as_str());
    if !price && !probe {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = write_tx(&state, &w, t).await?;
    let key = load_key(
        &mut tx,
        &w.org,
        &w.treasury,
        &body.source_id,
        &body.key_id,
        t,
    )
    .await?;
    let msg = signed_message(
        b"orbitra/risk-observation/v1",
        &[&w.treasury, &body.kind, &body.subject, &body.value],
        at,
    );
    key.check(&body.observed_at, &msg, &signature, at, w.now)
        .map_err(|e| crate::b07::refused_signature(&e, t))?;
    let inserted = sqlx::query(
        "INSERT INTO orb_risk_observation (org_id, treasury_id, source_id, key_id, kind, subject, value, observed_at, received_at, signature) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7::numeric, to_timestamp($8::double precision), to_timestamp($9::double precision), $10) \
         ON CONFLICT DO NOTHING",
    )
    .bind(&w.org)
    .bind(&w.treasury)
    .bind(&body.source_id)
    .bind(&body.key_id)
    .bind(&body.kind)
    .bind(&body.subject)
    .bind(&body.value)
    .bind(at as f64)
    .bind(w.now as f64)
    .bind(body.signature.trim_start_matches("0x"))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?
    .rows_affected();
    if inserted == 0 {
        return Err(state_conflict(t));
    }
    // A late good sample is recorded but never counts toward recovery; a late bad one still counts.
    let fresh = w.now.saturating_sub(at) <= ORACLE_MAX_AGE_SECS;
    if probe {
        let mut m: Stored<Breaker> = load_monitor(&mut tx, &w, "BREAKER", &body.subject, t)
            .await?
            .unwrap_or_default();
        if at > m.last && (fresh || value == 0) {
            m.m.probe(at, value == 1);
            m.last = at;
            save_monitor(&mut tx, &w, "BREAKER", &body.subject, &m, &m.m.log, t).await?;
        }
    } else if is_pegged(&body.subject) {
        let mut m: Stored<DepegMonitor> = load_monitor(&mut tx, &w, "DEPEG", &body.subject, t)
            .await?
            .unwrap_or_default();
        let bps = u32::try_from(value.abs_diff(PEG).saturating_mul(10_000).div_ceil(PEG))
            .unwrap_or(u32::MAX);
        if at > m.last && (fresh || bps > DEPEG_CLEAR_BPS) {
            m.m.sample(at, bps);
            m.last = at;
            save_monitor(&mut tx, &w, "DEPEG", &body.subject, &m, &m.m.log, t).await?;
        }
    }
    tx.commit().await.map_err(db(t))?;
    let out = json!({ "kind": body.kind, "subject": body.subject, "observedAt": iso(at as i64) });
    let object = format!("{}:{}:{at}", body.source_id, body.subject);
    w.finish(
        &state,
        StatusCode::CREATED,
        "risk.observation",
        &object,
        out,
        t,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResetBreaker {
    provider: String,
    reason: String,
}

async fn reset_breaker(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = begin_write!(ResetBreaker, state, treasury, req, Admin, "resetBreaker", t);
    if body.reason.len() > 256 {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = write_tx(&state, &w, t).await?;
    let mut m: Stored<Breaker> = load_monitor(&mut tx, &w, "BREAKER", &body.provider, t)
        .await?
        .ok_or_else(|| ApiError::not_found(t))?;
    let is_admin = w.ctx.session.user.role == Role::Admin;
    m.m.manual_reset(w.now, &w.user, is_admin, &body.reason)
        .map_err(|e| {
            api_error(
                StatusCode::CONFLICT,
                ErrorCode::StateConflict,
                &format!("The breaker cannot be reset: {e:?}."),
                "Wait for five quiet minutes and three good probes, then give a reason.",
                t.to_owned(),
            )
        })?;
    save_monitor(&mut tx, &w, "BREAKER", &body.provider, &m, &m.m.log, t).await?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({ "provider": body.provider, "state": "CLOSED" });
    w.finish(
        &state,
        StatusCode::OK,
        "risk.breaker.reset",
        &body.provider,
        out,
        t,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AckDepeg {
    asset: String,
}

async fn ack_depeg(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = begin_write!(AckDepeg, state, treasury, req, Signer, "ackDepeg", t);
    let mut tx = write_tx(&state, &w, t).await?;
    let mut m: Stored<DepegMonitor> = load_monitor(&mut tx, &w, "DEPEG", &body.asset, t)
        .await?
        .ok_or_else(|| ApiError::not_found(t))?;
    if !m.m.acknowledge(w.now, &w.user) {
        return Err(state_conflict(t));
    }
    save_monitor(&mut tx, &w, "DEPEG", &body.asset, &m, &m.m.log, t).await?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({ "asset": body.asset, "state": "NORMAL" });
    w.finish(
        &state,
        StatusCode::OK,
        "risk.depeg.ack",
        &body.asset,
        out,
        t,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewVerdict {
    source_id: String,
    key_id: String,
    intent_id: String,
    actor_id: String,
    quote_id: String,
    nonce: String,
    verdict: String,
    expires_at: String,
    signature: String,
}

async fn submit_verdict(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body) = begin_write!(
        NewVerdict,
        state,
        treasury,
        req,
        HumanWrite,
        "submitRiskVerdict",
        t
    );
    let kind = match body.verdict.as_str() {
        "ALLOW" => VerdictKind::Allow,
        "DENY" => VerdictKind::Deny,
        _ => return Err(ApiError::invalid_request(t)),
    };
    if body.nonce.is_empty() || body.nonce.len() > 128 {
        return Err(ApiError::invalid_request(t));
    }
    let v = Verdict {
        issuer: body.source_id.clone(),
        actor: body.actor_id.clone(),
        quote_id: body.quote_id.clone(),
        nonce: body.nonce.clone(),
        expires_at: parse_time(&body.expires_at, t)?,
        kind,
        signature: parse_signature(&body.signature, t)?,
    };
    // The intent's own actor and quote are the scope the verdict must name.
    let (actor, quote) = {
        let s = crate::b07::backend(&state, t)?
            .store
            .read()
            .expect("backend read lock");
        let agg = s
            .intents
            .get(&body.intent_id)
            .filter(|a| a.intent.org_id == w.org && a.intent.treasury_id == w.treasury)
            .ok_or_else(|| ApiError::not_found(t))?;
        (agg.intent.proposer_id.clone(), agg.intent.quote_id.clone())
    };
    let mut tx = write_tx(&state, &w, t).await?;
    let key = load_key(
        &mut tx,
        &w.org,
        &w.treasury,
        &body.source_id,
        &body.key_id,
        t,
    )
    .await?;
    let mut verifier = VerdictVerifier::default();
    verifier.trust(&v.issuer, key.key);
    if key.revoked_at.is_some() || key.valid_from > w.now {
        verifier.revoke(&v.issuer);
    }
    verifier.verify(&v, &actor, &quote, w.now).map_err(|e| {
        unprocessable(
            ErrorCode::InvalidProof,
            &format!("The verdict is refused: {e:?}."),
            "Ask the issuer for a current verdict on this intent.",
            t,
        )
    })?;
    let inserted = sqlx::query(
        "INSERT INTO orb_risk_verdict (org_id, treasury_id, source_id, nonce, key_id, intent_id, actor_id, quote_id, verdict, expires_at, received_at, signature) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6::uuid, $7::uuid, $8::uuid, $9, to_timestamp($10::double precision), to_timestamp($11::double precision), $12) \
         ON CONFLICT DO NOTHING",
    )
    .bind(&w.org)
    .bind(&w.treasury)
    .bind(&body.source_id)
    .bind(&body.nonce)
    .bind(&body.key_id)
    .bind(&body.intent_id)
    .bind(&actor)
    .bind(&quote)
    .bind(&body.verdict)
    .bind(v.expires_at as f64)
    .bind(w.now as f64)
    .bind(body.signature.trim_start_matches("0x"))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?
    .rows_affected();
    if inserted == 0 {
        return Err(state_conflict(t));
    }
    tx.commit().await.map_err(db(t))?;
    let out = json!({ "intentId": body.intent_id, "verdict": body.verdict });
    let object = format!("{}:{}", body.source_id, body.nonce);
    w.finish(&state, StatusCode::CREATED, "risk.verdict", &object, out, t)
}

/// Exposure, limits, recent refusals, monitor and price state, and evidence status, as of now.
async fn risk_view(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let r = begin_read(&state, &treasury, &headers, Permission::HumanAuditExport, t).await?;
    let mut tx = org_tx(crate::b07::backend(&state, t)?, &r.org, t).await?;
    let (revision, limits) = load_limits(&mut tx, &r.org, &treasury, t).await?;
    let items = load_outstanding(&mut tx, &r.org, &treasury, r.now, t).await?;
    let mut assets: BTreeSet<&str> = items.iter().map(|o| o.asset.as_str()).collect();
    assets.insert(STELLAR_USDC_ASSET_ID);
    assets.insert(SEPOLIA_USDC_ASSET_ID);
    let prices = load_prices(&mut tx, &r.org, &treasury, assets, r.now, t).await?;
    let mut routes = BTreeMap::new();
    let mut usd = BTreeMap::new();
    for o in &items {
        let e = routes.entry(route_id_str(&o.route)).or_insert(0u128);
        *e = e.saturating_add(o.amount);
        let mut subjects = vec![("PROVIDER", provider_of(&o.route).to_owned())];
        subjects.extend(networks_of(&o.route).into_iter().map(|n| ("NETWORK", n)));
        let value = prices
            .get(&o.asset)
            .and_then(|p| p.ok())
            .and_then(|p| micro_usd(o.amount, p, &o.asset));
        for key in subjects {
            // One unknown value makes the whole total unknown (null), never smaller.
            let e = usd.entry(key).or_insert(Some(0u128));
            *e = e.zip(value).map(|(a, b)| a.saturating_add(b));
        }
    }
    let monitors: Vec<Value> = load_monitors(&mut tx, &r.org, &treasury, t)
        .await?
        .into_iter()
        .map(|(kind, subject, state)| {
            json!({ "kind": kind, "subject": subject, "blocked": blocked(kind, &state), "state": state["m"], "lastObservedAt": iso(state["last"].as_i64().unwrap_or(0)) })
        })
        .collect();
    let recent = sqlx::query(
        "SELECT intent_id::text AS intent_id, phase, limit_revision, refusals::text AS refusals, \
                extract(epoch FROM at)::bigint AS at \
         FROM orb_risk_decision WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND refusals <> '[]'::jsonb \
         ORDER BY row_no DESC LIMIT 50",
    )
    .bind(&r.org)
    .bind(&treasury)
    .fetch_all(&mut *tx)
    .await
    .map_err(db(t))?;
    let evidence = crate::b07::status_summary(&mut tx, &r.org, &treasury, t).await?;
    let body = json!({
        "asOf": iso(r.now as i64),
        "enforced": revision > 0,
        "limitRevision": revision,
        "limits": limits.iter().map(|l| json!({ "scope": l.scope, "subject": l.subject, "cap": l.cap.to_string() })).collect::<Vec<_>>(),
        "exposure": {
            "routes": routes.iter().map(|(k, v)| json!({ "route": k, "amount": v.to_string() })).collect::<Vec<_>>(),
            "microUsd": usd.iter().map(|((scope, subject), v)| json!({ "scope": scope, "subject": subject, "amount": v.map(|v| v.to_string()) })).collect::<Vec<_>>(),
        },
        "prices": prices.iter().map(|(asset, p)| json!({ "asset": asset, "microUsd": p.ok().map(|v| v.to_string()), "unknown": p.err().map(|e| format!("{e:?}")) })).collect::<Vec<_>>(),
        "monitors": monitors,
        "refusals": recent.iter().map(|d| json!({
            "intentId": d.get::<String, _>("intent_id"),
            "phase": d.get::<String, _>("phase"),
            "limitRevision": d.get::<i32, _>("limit_revision"),
            "reasons": serde_json::from_str::<Value>(&d.get::<String, _>("refusals")).unwrap_or(Value::Null),
            "at": iso(d.get("at")),
        })).collect::<Vec<_>>(),
        "evidence": evidence,
    });
    Ok(crate::auth::json_cached_response(
        StatusCode::OK,
        body.to_string(),
    ))
}

pub fn routes() -> Router<AppState> {
    const T: &str = "/api/v1/treasuries/{treasuryId}/risk";
    let p = |s: &str| format!("{T}{s}");
    Router::new()
        .route(T, get(risk_view))
        .route(&p("/limits"), post(set_limits))
        .route(&p("/observations"), post(submit_observation))
        .route(&p("/verdicts"), post(submit_verdict))
        .route(&p("/breakers/reset"), post(reset_breaker))
        .route(&p("/depegs/ack"), post(ack_depeg))
}
