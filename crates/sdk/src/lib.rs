pub mod plans;
pub mod poll;
pub mod proposer;
pub mod r3;
pub mod services;
pub mod settlement;

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use orbitra_rail_common::*;
pub use plans::*;

const DEFAULT_TIMEOUT_MS: u64 = 10_000;
const MAX_GET_RETRIES: u8 = 2;
const ZERO_TRACE_ID: &str = "00000000-0000-4000-8000-000000000000";

static UUID_COUNTER: AtomicU64 = AtomicU64::new(1);

pub fn foundation_status() -> Result<(), DomainError> {
    Err(DomainError::Unavailable)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Delete,
}

impl HttpMethod {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
        }
    }
}

/// Public SDK method-set version (R4). Bump on any breaking change to a public method or typed result.
pub const SDK_API_VERSION: &str = "1.4.0";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FailureKind {
    /// Quote or observation expired: re-quote.
    Stale,
    /// Rejected by policy or authority: do not retry unchanged.
    Denied,
    /// Outcome unknown or evidence incomplete: never treat as success or failure; reconcile.
    Incomplete,
    Unavailable,
    Other,
}

/// Treasury policy contract error: its name and the API error code it means; mirrors CONTRACT_ERRORS in the TypeScript SDK.
pub fn contract_error(code: u32) -> Option<(&'static str, ErrorCode)> {
    Some(match code {
        1 => ("Auth", ErrorCode::Forbidden),
        2 => ("Version", ErrorCode::StateConflict),
        3 => ("Paused", ErrorCode::StateConflict),
        4 => ("Expired", ErrorCode::StateConflict),
        5 => ("Route", ErrorCode::UnsupportedRoute),
        6 => ("Amount", ErrorCode::InvalidAmount),
        7 => ("Budget", ErrorCode::PolicyDenied),
        8 => ("Approval", ErrorCode::Forbidden),
        9 => ("Replay", ErrorCode::StateConflict),
        10 => ("Recipient", ErrorCode::PolicyDenied),
        11 => ("Fee", ErrorCode::PolicyDenied),
        12 => ("Evidence", ErrorCode::InvalidProof),
        13 => ("State", ErrorCode::StateConflict),
        14 => ("Provider", ErrorCode::DependencyUnavailable),
        15 => ("Capacity", ErrorCode::PolicyDenied),
        16 => ("Resource", ErrorCode::DependencyUnavailable),
        17 => ("Leg", ErrorCode::InvalidRequest),
        18 => ("Quote", ErrorCode::StaleQuote),
        _ => return None,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

/// Status and raw bytes of a binary download.
pub type BinaryResponse = (u16, Vec<u8>);

pub trait Transport {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError>;

    /// Binary reply for document downloads. `HttpResponse` is text, so a transport must opt in.
    fn send_bytes(&self, _request: HttpRequest) -> Result<BinaryResponse, OrbitraError> {
        Err(OrbitraError::invalid_request(
            "Transport does not support binary downloads.",
        ))
    }
}

/// Developer sandbox transport: serves only registered local fixtures, never the network.
/// Production credentials, non-sandbox hosts and wallet/signing paths are refused before any fixture lookup.
#[derive(Debug, Default)]
pub struct SandboxTransport {
    fixtures: std::collections::BTreeMap<(String, String), HttpResponse>,
    calls: std::cell::RefCell<Vec<String>>,
}

impl SandboxTransport {
    pub const HOST_PREFIX: &'static str = "sandbox://";

    pub fn new() -> Self {
        Self::default()
    }

    /// `path` is the part after `sandbox://`, e.g. `api/v1/capabilities`.
    pub fn with_fixture(mut self, method: HttpMethod, path: &str, response: HttpResponse) -> Self {
        self.fixtures
            .insert((format!("{method:?}"), path.to_owned()), response);
        self
    }

    /// Deterministic reset: forgets recorded calls; fixtures are immutable so replay is identical.
    pub fn reset(&self) {
        self.calls.borrow_mut().clear();
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl Transport for SandboxTransport {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        let Some(path) = request.url.strip_prefix(Self::HOST_PREFIX) else {
            return Err(OrbitraError::invalid_request(
                "Sandbox refuses non-sandbox URLs.",
            ));
        };
        let lower = path.to_ascii_lowercase();
        if lower.contains("sign") || lower.contains("wallet") || lower.contains("rpc") {
            return Err(OrbitraError::invalid_request(
                "Sandbox has no signing, wallet or RPC access.",
            ));
        }
        if request
            .headers
            .keys()
            .any(|k| k.eq_ignore_ascii_case("authorization"))
        {
            return Err(OrbitraError::invalid_request(
                "Sandbox refuses real credentials.",
            ));
        }
        self.calls
            .borrow_mut()
            .push(format!("{:?} {path}", request.method));
        self.fixtures
            .get(&(format!("{:?}", request.method), path.to_owned()))
            .cloned()
            .ok_or_else(|| OrbitraError::invalid_request("No sandbox fixture for request."))
    }
}

impl<T: Transport + ?Sized> Transport for &T {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        (*self).send(request)
    }
    fn send_bytes(&self, request: HttpRequest) -> Result<BinaryResponse, OrbitraError> {
        (*self).send_bytes(request)
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        (**self).send(request)
    }
    fn send_bytes(&self, request: HttpRequest) -> Result<BinaryResponse, OrbitraError> {
        (**self).send_bytes(request)
    }
}

impl<T: Transport + ?Sized> Transport for std::sync::Arc<T> {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        (**self).send(request)
    }
    fn send_bytes(&self, request: HttpRequest) -> Result<BinaryResponse, OrbitraError> {
        (**self).send_bytes(request)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OrbitraError {
    pub status: u16,
    pub error: Error,
    pub retry_after_secs: Option<u64>,
}

impl OrbitraError {
    pub fn new(status: u16, error: Error) -> Self {
        Self {
            status,
            error,
            retry_after_secs: None,
        }
    }

    pub fn with_retry_after(mut self, retry_after_secs: Option<u64>) -> Self {
        self.retry_after_secs = retry_after_secs;
        self
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self {
            status: 503,
            error: Error {
                code: ErrorCode::DependencyUnavailable,
                message: message.into(),
                next_step: "Check status before continuing.".to_owned(),
                retryable: true,
                trace_id: ZERO_TRACE_ID.to_owned(),
            },
            retry_after_secs: None,
        }
    }

    pub fn invalid_request(message: impl Into<String>) -> Self {
        Self {
            status: 400,
            error: Error {
                code: ErrorCode::InvalidRequest,
                message: message.into(),
                next_step: "Edit the request.".to_owned(),
                retryable: false,
                trace_id: ZERO_TRACE_ID.to_owned(),
            },
            retry_after_secs: None,
        }
    }

    pub const fn code(&self) -> &ErrorCode {
        &self.error.code
    }

    pub fn is_unavailable(&self) -> bool {
        self.status == 503 || self.error.code == ErrorCode::DependencyUnavailable
    }

    /// Coarse typed outcome so callers can branch without matching every wire code.
    pub fn kind(&self) -> FailureKind {
        match self.error.code {
            ErrorCode::StaleQuote | ErrorCode::PayeeStale => FailureKind::Stale,
            ErrorCode::PolicyDenied
            | ErrorCode::Forbidden
            | ErrorCode::UnsupportedRoute
            | ErrorCode::DutyConflict => FailureKind::Denied,
            ErrorCode::EvidenceIncomplete
            | ErrorCode::AcceptancePending
            | ErrorCode::SubmissionUnknown => FailureKind::Incomplete,
            ErrorCode::DependencyUnavailable | ErrorCode::RateLimited => FailureKind::Unavailable,
            _ => FailureKind::Other,
        }
    }
}

impl From<DomainError> for OrbitraError {
    fn from(err: DomainError) -> Self {
        match err {
            DomainError::Unavailable => Self::unavailable("Tallyrail dependency is unavailable."),
        }
    }
}

impl fmt::Display for OrbitraError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HTTP {} {:?}: {}",
            self.status, self.error.code, self.error.message
        )
    }
}

impl std::error::Error for OrbitraError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Response<T> {
    pub http_status: u16,
    pub body: T,
}

impl<T> Response<T> {
    pub const fn status(&self) -> u16 {
        self.http_status
    }

    pub fn into_inner(self) -> T {
        self.body
    }
}

impl<T> Deref for Response<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.body
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReceiptOutcome {
    Finalized(Box<Receipt>),
    Pending(Ack),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Text,
}

pub type NetworkPage = Page<Network>;
pub type AssetPage = Page<Asset>;
pub type RouteCapabilityPage = Page<RouteCapability>;
pub type TreasuryPage = Page<Treasury>;
pub type AccountBindingPage = Page<AccountBinding>;
pub type BalancePage = Page<Balance>;
pub type PolicyVersionPage = Page<PolicyVersion>;
pub type DelegationPage = Page<Delegation>;
pub type IntentPage = Page<Intent>;
pub type TransitionPage = Page<Transition>;
pub type LedgerEntryPage = Page<LedgerEntry>;
pub type AuditEventPage = Page<AuditEvent>;
pub type AgentProposalPage = Page<AgentProposal>;

/// `incidents` response: recorded incidents with an `asOf` freshness stamp (`next` optional per spec).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IncidentPage {
    pub items: Vec<Incident>,
    pub next: Option<Text>,
    pub as_of: Time,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PageQuery {
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct IntentsQuery {
    pub cursor: Option<String>,
    pub limit: Option<u32>,
    pub status: Option<Status>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MutationHeaders {
    pub idempotency_key: Option<Id>,
    pub csrf: Option<Hash>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LogoutRequest {
    pub headers: MutationHeaders,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreateTreasuryRequest {
    pub headers: MutationHeaders,
    pub body: CreateTreasury,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreasuryRequest {
    pub treasury_id: Id,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreasuryPageRequest {
    pub treasury_id: Id,
    pub query: PageQuery,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinkAccountRequest {
    pub treasury_id: Id,
    pub headers: MutationHeaders,
    pub body: Bind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreatePolicyRequest {
    pub treasury_id: Id,
    pub headers: MutationHeaders,
    pub body: NewPolicy,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyRequest {
    pub treasury_id: Id,
    pub policy_id: Id,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SimulateRequest {
    pub treasury_id: Id,
    pub policy_id: Id,
    pub body: QuoteRequest,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyConfirmRequest {
    pub treasury_id: Id,
    pub policy_id: Id,
    pub headers: MutationHeaders,
    pub body: Confirm,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DelegateRequest {
    pub treasury_id: Id,
    pub headers: MutationHeaders,
    pub body: NewDelegation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RevokeDelegationRequest {
    pub treasury_id: Id,
    pub delegation_id: Id,
    pub headers: MutationHeaders,
    pub body: Confirm,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RequestQuote {
    pub headers: MutationHeaders,
    pub body: QuoteRequest,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntentsRequest {
    pub treasury_id: Id,
    pub query: IntentsQuery,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreateIntentRequest {
    pub treasury_id: Id,
    pub headers: MutationHeaders,
    pub body: NewIntent,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntentRequest {
    pub intent_id: Id,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntentPageRequest {
    pub intent_id: Id,
    pub query: PageQuery,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntentConfirmRequest {
    pub intent_id: Id,
    pub headers: MutationHeaders,
    pub body: Confirm,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApproveRequest {
    pub intent_id: Id,
    pub headers: MutationHeaders,
    pub body: ApprovalRequest,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrepareRequest {
    pub intent_id: Id,
    pub headers: MutationHeaders,
    pub body: Prepare,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubmitRequest {
    pub intent_id: Id,
    pub headers: MutationHeaders,
    pub body: Submit,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CancelRequest {
    pub intent_id: Id,
    pub headers: MutationHeaders,
    pub body: Reason,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProposeRequest {
    pub treasury_id: Id,
    pub headers: MutationHeaders,
    pub body: PlanRequest,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreasuryConfirmRequest {
    pub treasury_id: Id,
    pub headers: MutationHeaders,
    pub body: Confirm,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnlinkRequest {
    pub treasury_id: Id,
    pub account_id: Id,
    pub headers: MutationHeaders,
    pub body: Reason,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordTransactionRequest {
    pub preparation_id: Id,
    pub headers: MutationHeaders,
    pub body: Submit,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ParsedOrigin {
    scheme: String,
    host: String,
    port: Option<u16>,
    base_path: String,
}

impl ParsedOrigin {
    fn origin_key(&self) -> (&str, &str, u16) {
        let port = self.port.unwrap_or(match self.scheme.as_str() {
            "https" => 443,
            _ => 80,
        });
        (&self.scheme, &self.host, port)
    }

    fn render_url(&self, path: &str, query: &[(&str, String)]) -> String {
        let mut out = String::with_capacity(self.scheme.len() + self.host.len() + path.len() + 32);
        out.push_str(&self.scheme);
        out.push_str("://");
        out.push_str(&self.host);
        if let Some(p) = self.port {
            out.push(':');
            out.push_str(&p.to_string());
        }
        out.push_str(&self.base_path);
        out.push_str(path);
        if !query.is_empty() {
            out.push('?');
            for (idx, (k, v)) in query.iter().enumerate() {
                if idx > 0 {
                    out.push('&');
                }
                out.push_str(&percent_encode(k));
                out.push('=');
                out.push_str(&percent_encode(v));
            }
        }
        out
    }
}

fn is_loopback_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    lower == "localhost" || lower == "127.0.0.1" || lower == "[::1]"
}

fn parse_origin(raw: &str) -> Result<ParsedOrigin, OrbitraError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(OrbitraError::invalid_request("base_url must not be empty."));
    }
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https".to_owned(), r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http".to_owned(), r)
    } else {
        return Err(OrbitraError::invalid_request(
            "base_url must use https:// or loopback http://.",
        ));
    };

    if rest.contains('?') || rest.contains('#') {
        return Err(OrbitraError::invalid_request(
            "base_url must not include query or fragment.",
        ));
    }

    let (authority, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };

    if authority.is_empty() || authority.contains('@') {
        return Err(OrbitraError::invalid_request(
            "base_url authority is invalid or contains credentials.",
        ));
    }

    let (host, port) = if authority.starts_with('[') {
        let close = authority
            .find(']')
            .ok_or_else(|| OrbitraError::invalid_request("Invalid IPv6 host in base_url."))?;
        let host_part = &authority[..=close];
        if host_part != "[::1]" && scheme == "http" {
            return Err(OrbitraError::invalid_request(
                "http:// is allowed only for loopback hosts.",
            ));
        }
        let after = &authority[close + 1..];
        let port = if after.is_empty() {
            None
        } else if let Some(p_str) = after.strip_prefix(':') {
            let p: u16 = p_str
                .parse()
                .map_err(|_| OrbitraError::invalid_request("Invalid port in base_url."))?;
            if p == 0 {
                return Err(OrbitraError::invalid_request("Port cannot be zero."));
            }
            Some(p)
        } else {
            return Err(OrbitraError::invalid_request(
                "Invalid authority in base_url.",
            ));
        };
        (host_part.to_ascii_lowercase(), port)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        if h.is_empty() || h.contains(':') {
            return Err(OrbitraError::invalid_request("Invalid host in base_url."));
        }
        let p: u16 = p_str
            .parse()
            .map_err(|_| OrbitraError::invalid_request("Invalid port in base_url."))?;
        if p == 0 {
            return Err(OrbitraError::invalid_request("Port cannot be zero."));
        }
        (h.to_ascii_lowercase(), Some(p))
    } else {
        (authority.to_ascii_lowercase(), None)
    };

    if host.is_empty() || host.chars().any(|c| c.is_whitespace()) {
        return Err(OrbitraError::invalid_request("Invalid host in base_url."));
    }

    if scheme == "http" && !is_loopback_host(&host) {
        return Err(OrbitraError::invalid_request(
            "base_url must use HTTPS except on loopback hosts.",
        ));
    }

    let base_path = path_raw.trim_end_matches('/').to_owned();
    Ok(ParsedOrigin {
        scheme,
        host,
        port,
        base_path,
    })
}

fn validate_path_segment(name: &str, value: &str) -> Result<String, OrbitraError> {
    if value.is_empty()
        || value == "."
        || value == ".."
        || value.contains("..")
        || value.contains('/')
        || value.contains('\\')
        || value.contains('?')
        || value.contains('#')
    {
        return Err(OrbitraError::invalid_request(format!(
            "Invalid path parameter: {name}"
        )));
    }
    Ok(percent_encode(value))
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    out
}

fn generate_uuid_v4() -> String {
    let seq = UUID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut hi = (nanos as u64) ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut lo = ((nanos >> 64) as u64) ^ seq.rotate_left(17).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    // SplitMix64 mixing
    hi = (hi ^ (hi >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    hi = hi ^ (hi >> 27);
    lo = (lo ^ (lo >> 30)).wrapping_mul(0x94D0_49BB_1331_11EB);
    lo = lo ^ (lo >> 31);
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&hi.to_be_bytes());
    bytes[8..].copy_from_slice(&lo.to_be_bytes());
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

#[derive(Clone, Debug)]
pub struct ClientConfig {
    pub base_url: String,
    pub csrf: Option<Hash>,
    pub origin: Option<String>,
    pub timeout_ms: u64,
    pub max_get_retries: u8,
}

impl ClientConfig {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            csrf: None,
            origin: None,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            max_get_retries: MAX_GET_RETRIES,
        }
    }
}

pub struct Client<T: Transport> {
    base: ParsedOrigin,
    transport: T,
    csrf: Option<Hash>,
    timeout_ms: u64,
    max_get_retries: u8,
    sleeper: fn(Duration),
}

impl<T: Transport> Client<T> {
    pub fn new(base_url: impl Into<String>, transport: T) -> Result<Self, OrbitraError> {
        Self::with_config(ClientConfig::new(base_url), transport)
    }

    pub fn with_config(config: ClientConfig, transport: T) -> Result<Self, OrbitraError> {
        if config.timeout_ms == 0 {
            return Err(OrbitraError::invalid_request(
                "timeout_ms must be positive.",
            ));
        }
        if config.max_get_retries > MAX_GET_RETRIES {
            return Err(OrbitraError::invalid_request(
                "max_get_retries cannot exceed 2.",
            ));
        }
        let base = parse_origin(&config.base_url)?;
        if let Some(origin) = config.origin.as_deref() {
            let expected = parse_origin(origin)?;
            if base.origin_key() != expected.origin_key() {
                return Err(OrbitraError::invalid_request(
                    "base_url must be same-origin with configured origin.",
                ));
            }
        }
        Ok(Self {
            base,
            transport,
            csrf: config.csrf,
            timeout_ms: config.timeout_ms,
            max_get_retries: config.max_get_retries,
            sleeper: std::thread::sleep,
        })
    }

    pub fn with_csrf(mut self, csrf: impl Into<Hash>) -> Self {
        self.csrf = Some(csrf.into());
        self
    }

    pub fn with_origin(self, origin: impl Into<String>) -> Result<Self, OrbitraError> {
        let expected = parse_origin(&origin.into())?;
        if self.base.origin_key() != expected.origin_key() {
            return Err(OrbitraError::invalid_request(
                "base_url must be same-origin with configured origin.",
            ));
        }
        Ok(self)
    }

    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Result<Self, OrbitraError> {
        if timeout_ms == 0 {
            return Err(OrbitraError::invalid_request(
                "timeout_ms must be positive.",
            ));
        }
        self.timeout_ms = timeout_ms;
        Ok(self)
    }

    pub fn with_max_get_retries(mut self, max_retries: u8) -> Result<Self, OrbitraError> {
        if max_retries > MAX_GET_RETRIES {
            return Err(OrbitraError::invalid_request(
                "max_get_retries cannot exceed 2.",
            ));
        }
        self.max_get_retries = max_retries;
        Ok(self)
    }

    pub fn with_sleeper(mut self, sleeper: fn(Duration)) -> Self {
        self.sleeper = sleeper;
        self
    }

    fn retry_delay(&self, attempt: u8, retry_after_secs: Option<u64>) -> Option<Duration> {
        let jitter_ms = (UUID_COUNTER.fetch_add(1, Ordering::Relaxed) % 37) + 10;
        if let Some(secs) = retry_after_secs {
            let base_ms = secs.saturating_mul(1000);
            if base_ms > self.timeout_ms {
                return None;
            }
            let total_ms = base_ms.saturating_add(jitter_ms).min(self.timeout_ms);
            return Some(Duration::from_millis(total_ms));
        }
        let backoff = 100u64.saturating_mul(1u64 << attempt);
        Some(Duration::from_millis(
            backoff.saturating_add(jitter_ms).min(self.timeout_ms),
        ))
    }

    fn execute_raw(
        &self,
        method: HttpMethod,
        path: &str,
        query: &[(&str, String)],
        mutation_headers: Option<&MutationHeaders>,
        body: Option<String>,
        allow_ready_degraded: bool,
    ) -> Result<HttpResponse, OrbitraError> {
        let url = self.base.render_url(path, query);
        let mut headers = BTreeMap::new();
        headers.insert("Accept".to_owned(), "application/json".to_owned());
        if body.is_some() {
            headers.insert("Content-Type".to_owned(), "application/json".to_owned());
        }
        if let Some(mh) = mutation_headers {
            let csrf = mh
                .csrf
                .as_deref()
                .or(self.csrf.as_deref())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| {
                    OrbitraError::invalid_request("Mutation requires X-Orbitra-CSRF header.")
                })?;
            let idempotency_key = mh
                .idempotency_key
                .clone()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(generate_uuid_v4);
            headers.insert("Idempotency-Key".to_owned(), idempotency_key);
            headers.insert("X-Orbitra-CSRF".to_owned(), csrf.to_owned());
        }

        let max_retries = match method {
            HttpMethod::Get => self.max_get_retries,
            HttpMethod::Post | HttpMethod::Put | HttpMethod::Delete => 0,
        };

        for attempt in 0..=max_retries {
            let request = HttpRequest {
                method,
                url: url.clone(),
                headers: headers.clone(),
                body: body.clone(),
            };
            match self.transport.send(request) {
                Ok(response) => {
                    let status = response.status;
                    let retry_after = parse_retry_after(&response.headers);
                    let ready_degraded = allow_ready_degraded
                        && status == 503
                        && json::decode_health_response(&response.body).is_ok();
                    if ready_degraded || (200..300).contains(&status) {
                        return Ok(response);
                    }

                    let parsed_err = json::decode_error(&response.body)
                        .unwrap_or_else(|_| fallback_error_for_status(status));
                    let transient = matches!(status, 429 | 502 | 503 | 504) || parsed_err.retryable;
                    if method == HttpMethod::Get && attempt < max_retries && transient {
                        if let Some(delay) = self.retry_delay(attempt, retry_after) {
                            (self.sleeper)(delay);
                            continue;
                        }
                    }
                    return Err(OrbitraError::new(status, parsed_err).with_retry_after(retry_after));
                }
                Err(err) => {
                    if method == HttpMethod::Get && attempt < max_retries && err.error.retryable {
                        if let Some(delay) = self.retry_delay(attempt, err.retry_after_secs) {
                            (self.sleeper)(delay);
                            continue;
                        }
                    }
                    return Err(err);
                }
            }
        }

        Err(OrbitraError::unavailable(
            "Exhausted Tallyrail SDK retries.",
        ))
    }

    fn page_query_pairs(query: &PageQuery) -> Vec<(&'static str, String)> {
        let mut pairs = Vec::new();
        if let Some(cursor) = &query.cursor {
            pairs.push(("cursor", cursor.clone()));
        }
        if let Some(limit) = query.limit {
            pairs.push(("limit", limit.to_string()));
        }
        pairs
    }

    pub fn health(&self) -> Result<Response<HealthResponse>, OrbitraError> {
        let res = self.execute_raw(HttpMethod::Get, "/healthz", &[], None, None, false)?;
        let body = json::decode_health_response(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn ready(&self) -> Result<Response<HealthResponse>, OrbitraError> {
        let res = self.execute_raw(HttpMethod::Get, "/readyz", &[], None, None, true)?;
        let body = json::decode_health_response(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn capabilities(&self) -> Result<Response<Capabilities>, OrbitraError> {
        let res = self.execute_raw(
            HttpMethod::Get,
            "/api/v1/capabilities",
            &[],
            None,
            None,
            false,
        )?;
        let body = json::decode_capabilities(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn networks(&self, query: PageQuery) -> Result<Response<NetworkPage>, OrbitraError> {
        let q = Self::page_query_pairs(&query);
        let res = self.execute_raw(HttpMethod::Get, "/api/v1/networks", &q, None, None, false)?;
        let body = json::decode_network_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn assets(&self, query: PageQuery) -> Result<Response<AssetPage>, OrbitraError> {
        let q = Self::page_query_pairs(&query);
        let res = self.execute_raw(HttpMethod::Get, "/api/v1/assets", &q, None, None, false)?;
        let body = json::decode_asset_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn routes(&self, query: PageQuery) -> Result<Response<RouteCapabilityPage>, OrbitraError> {
        let q = Self::page_query_pairs(&query);
        let res = self.execute_raw(HttpMethod::Get, "/api/v1/routes", &q, None, None, false)?;
        let body = json::decode_route_capability_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn challenge(&self, req: ChallengeRequest) -> Result<Response<Challenge>, OrbitraError> {
        let raw = json::encode_challenge_request(&req);
        let res = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/auth/challenge",
            &[],
            None,
            Some(raw),
            false,
        )?;
        let body = json::decode_challenge(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn verify(&self, req: Verify) -> Result<Response<Identity>, OrbitraError> {
        let raw = json::encode_verify(&req);
        let res = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/auth/verify",
            &[],
            None,
            Some(raw),
            false,
        )?;
        let body = json::decode_identity(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn logout(&self, req: LogoutRequest) -> Result<Response<Ack>, OrbitraError> {
        let res = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/auth/logout",
            &[],
            Some(&req.headers),
            None,
            false,
        )?;
        let body = json::decode_ack(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn me(&self) -> Result<Response<Identity>, OrbitraError> {
        let res = self.execute_raw(HttpMethod::Get, "/api/v1/me", &[], None, None, false)?;
        let body = json::decode_identity(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn treasuries(&self, query: PageQuery) -> Result<Response<TreasuryPage>, OrbitraError> {
        let q = Self::page_query_pairs(&query);
        let res = self.execute_raw(HttpMethod::Get, "/api/v1/treasuries", &q, None, None, false)?;
        let body = json::decode_treasury_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn create_treasury(
        &self,
        req: CreateTreasuryRequest,
    ) -> Result<Response<Prepared>, OrbitraError> {
        let raw = json::encode_create_treasury(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/treasuries",
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn treasury(&self, req: TreasuryRequest) -> Result<Response<Treasury>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}");
        let res = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let body = json::decode_treasury(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn accounts(
        &self,
        req: TreasuryPageRequest,
    ) -> Result<Response<AccountBindingPage>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/accounts");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_account_binding_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn link_account(
        &self,
        req: LinkAccountRequest,
    ) -> Result<Response<AccountBinding>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/accounts");
        let raw = json::encode_bind(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_account_binding(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn balances(
        &self,
        req: TreasuryPageRequest,
    ) -> Result<Response<BalancePage>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/balances");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_balance_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn policies(
        &self,
        req: TreasuryPageRequest,
    ) -> Result<Response<PolicyVersionPage>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/policies");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_policy_version_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn create_policy(
        &self,
        req: CreatePolicyRequest,
    ) -> Result<Response<PolicyVersion>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/policies");
        let raw = json::encode_new_policy(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_policy_version(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn policy(&self, req: PolicyRequest) -> Result<Response<PolicyVersion>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let pid = validate_path_segment("policyId", &req.policy_id)?;
        let path = format!("/api/v1/treasuries/{tid}/policies/{pid}");
        let res = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let body = json::decode_policy_version(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn simulate(&self, req: SimulateRequest) -> Result<Response<Decision>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let pid = validate_path_segment("policyId", &req.policy_id)?;
        let path = format!("/api/v1/treasuries/{tid}/policies/{pid}/simulate");
        let raw = json::encode_quote_request(&req.body);
        let res = self.execute_raw(HttpMethod::Post, &path, &[], None, Some(raw), false)?;
        let body = json::decode_decision(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn activate(&self, req: PolicyConfirmRequest) -> Result<Response<Prepared>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let pid = validate_path_segment("policyId", &req.policy_id)?;
        let path = format!("/api/v1/treasuries/{tid}/policies/{pid}/activate");
        let raw = json::encode_confirm(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn revoke_policy(
        &self,
        req: PolicyConfirmRequest,
    ) -> Result<Response<Prepared>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let pid = validate_path_segment("policyId", &req.policy_id)?;
        let path = format!("/api/v1/treasuries/{tid}/policies/{pid}/revoke");
        let raw = json::encode_confirm(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn delegations(
        &self,
        req: TreasuryPageRequest,
    ) -> Result<Response<DelegationPage>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/delegations");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_delegation_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn delegate(&self, req: DelegateRequest) -> Result<Response<Prepared>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/delegations");
        let raw = json::encode_new_delegation(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn revoke_delegation(
        &self,
        req: RevokeDelegationRequest,
    ) -> Result<Response<Prepared>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let did = validate_path_segment("delegationId", &req.delegation_id)?;
        let path = format!("/api/v1/treasuries/{tid}/delegations/{did}/revoke");
        let raw = json::encode_confirm(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn quote(&self, req: RequestQuote) -> Result<Response<Quote>, OrbitraError> {
        let raw = json::encode_quote_request(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/quotes",
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_quote(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn intents(&self, req: IntentsRequest) -> Result<Response<IntentPage>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/intents");
        let mut q = Vec::new();
        if let Some(cursor) = &req.query.cursor {
            q.push(("cursor", cursor.clone()));
        }
        if let Some(limit) = req.query.limit {
            q.push(("limit", limit.to_string()));
        }
        if let Some(status) = &req.query.status {
            q.push(("status", json::status_str(status).to_owned()));
        }
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_intent_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn create_intent(
        &self,
        req: CreateIntentRequest,
    ) -> Result<Response<Intent>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/intents");
        let raw = json::encode_new_intent(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_intent(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn intent(&self, req: IntentRequest) -> Result<Response<Intent>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}");
        let res = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let body = json::decode_intent(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn timeline(
        &self,
        req: IntentPageRequest,
    ) -> Result<Response<TransitionPage>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/timeline");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_transition_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn evaluate(&self, req: IntentConfirmRequest) -> Result<Response<Decision>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/evaluate");
        let raw = json::encode_confirm(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_decision(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn approve(&self, req: ApproveRequest) -> Result<Response<Prepared>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/approvals");
        let raw = json::encode_approval_request(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn prepare(&self, req: PrepareRequest) -> Result<Response<Prepared>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/prepare");
        let raw = json::encode_prepare(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn submit(&self, req: SubmitRequest) -> Result<Response<Ack>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/submit");
        let raw = json::encode_submit(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_ack(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn cancel(&self, req: CancelRequest) -> Result<Response<Ack>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/cancel");
        let raw = json::encode_reason(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_ack(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn receipt(&self, req: IntentRequest) -> Result<Response<ReceiptOutcome>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/receipt");
        let res = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let outcome = if res.status == 202 {
            ReceiptOutcome::Pending(json::decode_ack(&res.body)?)
        } else {
            ReceiptOutcome::Finalized(Box::new(json::decode_receipt(&res.body)?))
        };
        Ok(Response {
            http_status: res.status,
            body: outcome,
        })
    }

    pub fn recovery(&self, req: IntentRequest) -> Result<Response<Recovery>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/recovery");
        let res = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let body = json::decode_recovery(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn retry(&self, req: IntentConfirmRequest) -> Result<Response<Prepared>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/retry");
        let raw = json::encode_confirm(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn reclaim(&self, req: IntentConfirmRequest) -> Result<Response<Prepared>, OrbitraError> {
        let iid = validate_path_segment("intentId", &req.intent_id)?;
        let path = format!("/api/v1/intents/{iid}/reclaim");
        let raw = json::encode_confirm(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn ledger(
        &self,
        req: TreasuryPageRequest,
    ) -> Result<Response<LedgerEntryPage>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/ledger");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_ledger_entry_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn audit(
        &self,
        req: TreasuryPageRequest,
    ) -> Result<Response<AuditEventPage>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/audit-events");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_audit_event_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    /// Read-only incident records (`GET /treasuries/{id}/incidents`, operationId `incidents`).
    pub fn incidents(
        &self,
        req: TreasuryPageRequest,
    ) -> Result<Response<IncidentPage>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/incidents");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_incident_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn reports(&self, req: TreasuryPageRequest) -> Result<Response<Report>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/reports");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_report(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn proposals(
        &self,
        req: TreasuryPageRequest,
    ) -> Result<Response<AgentProposalPage>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/agent-proposals");
        let q = Self::page_query_pairs(&req.query);
        let res = self.execute_raw(HttpMethod::Get, &path, &q, None, None, false)?;
        let body = json::decode_agent_proposal_page(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn propose(&self, req: ProposeRequest) -> Result<Response<AgentProposal>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/agent-proposals");
        let raw = json::encode_plan_request(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_agent_proposal(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn pause(&self, req: TreasuryConfirmRequest) -> Result<Response<Prepared>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/pause");
        let raw = json::encode_confirm(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn resume(&self, req: TreasuryConfirmRequest) -> Result<Response<Prepared>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let path = format!("/api/v1/treasuries/{tid}/resume");
        let raw = json::encode_confirm(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_prepared(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn unlink(&self, req: UnlinkRequest) -> Result<Response<Ack>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let aid = validate_path_segment("accountId", &req.account_id)?;
        let path = format!("/api/v1/treasuries/{tid}/accounts/{aid}");
        let raw = json::encode_reason(&req.body);
        let res = self.execute_raw(
            HttpMethod::Delete,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_ack(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }

    pub fn record_transaction(
        &self,
        req: RecordTransactionRequest,
    ) -> Result<Response<Ack>, OrbitraError> {
        let pid = validate_path_segment("preparationId", &req.preparation_id)?;
        let path = format!("/api/v1/preparations/{pid}/transactions");
        let raw = json::encode_submit(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        let body = json::decode_ack(&res.body)?;
        Ok(Response {
            http_status: res.status,
            body,
        })
    }
}

fn parse_retry_after(headers: &BTreeMap<String, String>) -> Option<u64> {
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("retry-after") {
            if let Ok(secs) = v.trim().parse::<u64>() {
                return Some(secs);
            }
        }
    }
    None
}

fn fallback_error_for_status(status: u16) -> Error {
    let (code, msg, next_step, retryable) = match status {
        400 => (
            ErrorCode::InvalidRequest,
            "Check the highlighted fields.",
            "Edit the request.",
            false,
        ),
        401 => (
            ErrorCode::SessionRequired,
            "Your session has ended.",
            "Connect your wallet again.",
            false,
        ),
        403 => (
            ErrorCode::Forbidden,
            "You lack the required permission.",
            "Ask a treasury administrator.",
            false,
        ),
        404 => (
            ErrorCode::NotFound,
            "This record is unavailable.",
            "Check the treasury and identifier.",
            false,
        ),
        409 => (
            ErrorCode::StateConflict,
            "The operation changed.",
            "Refresh the timeline.",
            false,
        ),
        413 => (
            ErrorCode::TooLarge,
            "Request exceeds the limit.",
            "Reduce the request size.",
            false,
        ),
        422 => (
            ErrorCode::PolicyDenied,
            "Policy prevents this transfer.",
            "Review policy limits.",
            false,
        ),
        429 => (
            ErrorCode::RateLimited,
            "Too many requests.",
            "Wait for Retry-After.",
            true,
        ),
        503 => (
            ErrorCode::DependencyUnavailable,
            "A required service is unavailable.",
            "Check status before continuing.",
            true,
        ),
        _ if status >= 500 => (
            ErrorCode::Internal,
            "We could not complete the request.",
            "Check operation history.",
            false,
        ),
        _ => (
            ErrorCode::InvalidRequest,
            "Check the highlighted fields.",
            "Edit the request.",
            false,
        ),
    };
    Error {
        code,
        message: msg.to_owned(),
        next_step: next_step.to_owned(),
        retryable,
        trace_id: ZERO_TRACE_ID.to_owned(),
    }
}

/// Exact rule hold. `observed`/`threshold`/`observed_at`/`evidence_age_secs` are None only
/// when the measurement is unknown. Mirrors `orbitra_agent::Hold`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hold {
    pub rule: String,
    pub observed: Option<String>,
    pub threshold: Option<String>,
    pub observed_at: Option<String>,
    pub evidence_age_secs: Option<u32>,
    pub next_step: String,
}

/// Versioned verdict. `supersedes` keeps the original verdict when config changed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Verdict {
    pub schema: u32,
    pub allowed: bool,
    pub config_digest: String,
    pub evaluated_at: String,
    pub holds: Vec<Hold>,
    pub supersedes: Option<Box<Verdict>>,
}

pub const VERDICT_SCHEMA: u32 = 1;

pub mod json {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    pub enum Value {
        Null,
        Bool(bool),
        Int(i64),
        Str(String),
        Array(Vec<Value>),
        Object(BTreeMap<String, Value>),
    }

    pub fn parse(input: &str) -> Result<Value, OrbitraError> {
        let bytes = input.as_bytes();
        let mut idx = 0usize;
        let val = parse_value(bytes, &mut idx, 0)?;
        skip_ws(bytes, &mut idx);
        if idx != bytes.len() {
            return Err(OrbitraError::invalid_request(
                "Trailing characters in JSON.",
            ));
        }
        Ok(val)
    }

    fn skip_ws(bytes: &[u8], idx: &mut usize) {
        while *idx < bytes.len() && matches!(bytes[*idx], b' ' | b'\t' | b'\r' | b'\n') {
            *idx += 1;
        }
    }

    fn parse_value(bytes: &[u8], idx: &mut usize, depth: usize) -> Result<Value, OrbitraError> {
        if depth > 64 {
            return Err(OrbitraError::invalid_request(
                "JSON nesting limit exceeded.",
            ));
        }
        skip_ws(bytes, idx);
        if *idx >= bytes.len() {
            return Err(OrbitraError::invalid_request("Unexpected end of JSON."));
        }
        match bytes[*idx] {
            b'n' => {
                if bytes[*idx..].starts_with(b"null") {
                    *idx += 4;
                    Ok(Value::Null)
                } else {
                    Err(OrbitraError::invalid_request("Invalid literal in JSON."))
                }
            }
            b't' => {
                if bytes[*idx..].starts_with(b"true") {
                    *idx += 4;
                    Ok(Value::Bool(true))
                } else {
                    Err(OrbitraError::invalid_request("Invalid literal in JSON."))
                }
            }
            b'f' => {
                if bytes[*idx..].starts_with(b"false") {
                    *idx += 5;
                    Ok(Value::Bool(false))
                } else {
                    Err(OrbitraError::invalid_request("Invalid literal in JSON."))
                }
            }
            b'"' => Ok(Value::Str(parse_string(bytes, idx)?)),
            b'[' => {
                *idx += 1;
                let mut items = Vec::new();
                skip_ws(bytes, idx);
                if *idx < bytes.len() && bytes[*idx] == b']' {
                    *idx += 1;
                    return Ok(Value::Array(items));
                }
                loop {
                    items.push(parse_value(bytes, idx, depth + 1)?);
                    skip_ws(bytes, idx);
                    if *idx >= bytes.len() {
                        return Err(OrbitraError::invalid_request("Unterminated JSON array."));
                    }
                    match bytes[*idx] {
                        b',' => {
                            *idx += 1;
                        }
                        b']' => {
                            *idx += 1;
                            break;
                        }
                        _ => {
                            return Err(OrbitraError::invalid_request(
                                "Invalid JSON array separator.",
                            ))
                        }
                    }
                }
                Ok(Value::Array(items))
            }
            b'{' => {
                *idx += 1;
                let mut map = BTreeMap::new();
                skip_ws(bytes, idx);
                if *idx < bytes.len() && bytes[*idx] == b'}' {
                    *idx += 1;
                    return Ok(Value::Object(map));
                }
                loop {
                    skip_ws(bytes, idx);
                    if *idx >= bytes.len() || bytes[*idx] != b'"' {
                        return Err(OrbitraError::invalid_request("Expected JSON object key."));
                    }
                    let key = parse_string(bytes, idx)?;
                    skip_ws(bytes, idx);
                    if *idx >= bytes.len() || bytes[*idx] != b':' {
                        return Err(OrbitraError::invalid_request(
                            "Expected ':' after JSON key.",
                        ));
                    }
                    *idx += 1;
                    let val = parse_value(bytes, idx, depth + 1)?;
                    if map.insert(key, val).is_some() {
                        return Err(OrbitraError::invalid_request("Duplicate JSON key."));
                    }
                    skip_ws(bytes, idx);
                    if *idx >= bytes.len() {
                        return Err(OrbitraError::invalid_request("Unterminated JSON object."));
                    }
                    match bytes[*idx] {
                        b',' => {
                            *idx += 1;
                        }
                        b'}' => {
                            *idx += 1;
                            break;
                        }
                        _ => {
                            return Err(OrbitraError::invalid_request(
                                "Invalid JSON object separator.",
                            ))
                        }
                    }
                }
                Ok(Value::Object(map))
            }
            b'-' | b'0'..=b'9' => parse_int(bytes, idx),
            _ => Err(OrbitraError::invalid_request("Unexpected token in JSON.")),
        }
    }

    fn parse_int(bytes: &[u8], idx: &mut usize) -> Result<Value, OrbitraError> {
        let start = *idx;
        if bytes[*idx] == b'-' {
            *idx += 1;
        }
        if *idx >= bytes.len() {
            return Err(OrbitraError::invalid_request("Invalid JSON number."));
        }
        if bytes[*idx] == b'0' {
            *idx += 1;
        } else if bytes[*idx].is_ascii_digit() {
            while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
                *idx += 1;
            }
        } else {
            return Err(OrbitraError::invalid_request("Invalid JSON number."));
        }
        if *idx < bytes.len() && matches!(bytes[*idx], b'.' | b'e' | b'E') {
            return Err(OrbitraError::invalid_request(
                "Fractional or exponential JSON numbers are unsupported.",
            ));
        }
        let s = std::str::from_utf8(&bytes[start..*idx])
            .map_err(|_| OrbitraError::invalid_request("Invalid UTF-8 in JSON number."))?;
        let n = s
            .parse::<i64>()
            .map_err(|_| OrbitraError::invalid_request("JSON integer out of range."))?;
        Ok(Value::Int(n))
    }

    fn parse_string(bytes: &[u8], idx: &mut usize) -> Result<String, OrbitraError> {
        *idx += 1;
        let mut out = String::new();
        while *idx < bytes.len() {
            let b = bytes[*idx];
            if b == b'"' {
                *idx += 1;
                return Ok(out);
            }
            if b < 0x20 {
                return Err(OrbitraError::invalid_request(
                    "Unescaped control char in JSON.",
                ));
            }
            if b == b'\\' {
                *idx += 1;
                if *idx >= bytes.len() {
                    return Err(OrbitraError::invalid_request("Incomplete JSON escape."));
                }
                match bytes[*idx] {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        *idx += 1;
                        let code = parse_hex4(bytes, idx)?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if *idx + 2 > bytes.len() || &bytes[*idx..*idx + 2] != b"\\u" {
                                return Err(OrbitraError::invalid_request(
                                    "Unpaired high surrogate in JSON string.",
                                ));
                            }
                            *idx += 2;
                            let low = parse_hex4(bytes, idx)?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(OrbitraError::invalid_request(
                                    "Invalid low surrogate in JSON string.",
                                ));
                            }
                            let cp = 0x10000
                                + (((u32::from(code) - 0xD800) << 10) | (u32::from(low) - 0xDC00));
                            let ch = char::from_u32(cp).ok_or_else(|| {
                                OrbitraError::invalid_request("Invalid Unicode scalar in JSON.")
                            })?;
                            out.push(ch);
                        } else {
                            let ch = char::from_u32(u32::from(code)).ok_or_else(|| {
                                OrbitraError::invalid_request("Invalid Unicode scalar in JSON.")
                            })?;
                            out.push(ch);
                        }
                        continue;
                    }
                    _ => return Err(OrbitraError::invalid_request("Unknown JSON escape.")),
                }
                *idx += 1;
            } else {
                let s = std::str::from_utf8(&bytes[*idx..])
                    .map_err(|_| OrbitraError::invalid_request("Invalid UTF-8 in JSON string."))?;
                let ch = s
                    .chars()
                    .next()
                    .ok_or_else(|| OrbitraError::invalid_request("Unexpected EOF in JSON."))?;
                out.push(ch);
                *idx += ch.len_utf8();
            }
        }
        Err(OrbitraError::invalid_request("Unterminated JSON string."))
    }

    fn parse_hex4(bytes: &[u8], idx: &mut usize) -> Result<u16, OrbitraError> {
        if *idx + 4 > bytes.len() {
            return Err(OrbitraError::invalid_request(
                "Incomplete \\u escape in JSON.",
            ));
        }
        let hex = std::str::from_utf8(&bytes[*idx..*idx + 4])
            .map_err(|_| OrbitraError::invalid_request("Invalid \\u escape."))?;
        let val = u16::from_str_radix(hex, 16)
            .map_err(|_| OrbitraError::invalid_request("Invalid hex in \\u escape."))?;
        *idx += 4;
        Ok(val)
    }

    pub fn escape_string(s: &str, out: &mut String) {
        out.push('"');
        for ch in s.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\u{0008}' => out.push_str("\\b"),
                '\u{000C}' => out.push_str("\\f"),
                c if (c as u32) < 0x20 => {
                    use fmt::Write;
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }

    struct Obj<'a> {
        map: BTreeMap<String, Value>,
        remaining: usize,
        name: &'a str,
    }

    impl<'a> Obj<'a> {
        fn from_value(name: &'a str, v: Value) -> Result<Self, OrbitraError> {
            match v {
                Value::Object(map) => {
                    let remaining = map.len();
                    Ok(Self {
                        map,
                        remaining,
                        name,
                    })
                }
                _ => Err(OrbitraError::invalid_request(format!(
                    "Expected JSON object for {name}."
                ))),
            }
        }

        fn take(&mut self, key: &str) -> Result<Value, OrbitraError> {
            match self.map.remove(key) {
                Some(v) => {
                    self.remaining -= 1;
                    Ok(v)
                }
                None => Err(OrbitraError::invalid_request(format!(
                    "Missing field '{key}' on {}.",
                    self.name
                ))),
            }
        }

        /// Optional field: absent or null => None.
        fn take_opt(&mut self, key: &str) -> Option<Value> {
            self.map
                .remove(key)
                .inspect(|_| self.remaining -= 1)
                .filter(|v| !matches!(v, Value::Null))
        }

        fn finish(self) -> Result<(), OrbitraError> {
            if self.remaining != 0 {
                let extra: Vec<String> = self.map.keys().cloned().collect();
                return Err(OrbitraError::invalid_request(format!(
                    "Unknown field(s) {:?} on {}.",
                    extra, self.name
                )));
            }
            Ok(())
        }
    }

    fn as_str(v: Value, field: &str) -> Result<String, OrbitraError> {
        match v {
            Value::Str(s) => Ok(s),
            _ => Err(OrbitraError::invalid_request(format!(
                "Expected string for {field}."
            ))),
        }
    }

    fn as_bool(v: Value, field: &str) -> Result<bool, OrbitraError> {
        match v {
            Value::Bool(b) => Ok(b),
            _ => Err(OrbitraError::invalid_request(format!(
                "Expected boolean for {field}."
            ))),
        }
    }

    fn as_u32(v: Value, field: &str) -> Result<u32, OrbitraError> {
        match v {
            Value::Int(i) if i >= 0 && i <= i64::from(u32::MAX) => Ok(i as u32),
            _ => Err(OrbitraError::invalid_request(format!(
                "Expected unsigned 32-bit integer for {field}."
            ))),
        }
    }

    fn as_array(v: Value, field: &str) -> Result<Vec<Value>, OrbitraError> {
        match v {
            Value::Array(arr) => Ok(arr),
            _ => Err(OrbitraError::invalid_request(format!(
                "Expected array for {field}."
            ))),
        }
    }

    fn decode_str_vec(v: Value, field: &str) -> Result<Vec<String>, OrbitraError> {
        as_array(v, field)?
            .into_iter()
            .map(|item| as_str(item, field))
            .collect()
    }

    fn decode_role(v: Value) -> Result<Role, OrbitraError> {
        match as_str(v, "role")?.as_str() {
            "ADMIN" => Ok(Role::Admin),
            "OPERATOR" => Ok(Role::Operator),
            "AUDITOR" => Ok(Role::Auditor),
            "DEVELOPER" => Ok(Role::Developer),
            "AGENT" => Ok(Role::Agent),
            "PUBLIC" => Ok(Role::Public),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid Role: {other}"
            ))),
        }
    }

    fn decode_route_id(v: Value) -> Result<RouteId, OrbitraError> {
        match as_str(v, "route")?.as_str() {
            "cctp-stellar-sepolia-usdc-v1" => Ok(RouteId::CctpStellarSepoliaUsdcV1),
            "cctp-sepolia-stellar-usdc-v1" => Ok(RouteId::CctpSepoliaStellarUsdcV1),
            "oft-stellar-sepolia-orblz-v1" => Ok(RouteId::OftStellarSepoliaOrblzV1),
            "its-stellar-sepolia-orbax-v1" => Ok(RouteId::ItsStellarSepoliaOrbaxV1),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid RouteId: {other}"
            ))),
        }
    }

    fn route_id_str(r: &RouteId) -> &'static str {
        match r {
            RouteId::CctpStellarSepoliaUsdcV1 => "cctp-stellar-sepolia-usdc-v1",
            RouteId::CctpSepoliaStellarUsdcV1 => "cctp-sepolia-stellar-usdc-v1",
            RouteId::OftStellarSepoliaOrblzV1 => "oft-stellar-sepolia-orblz-v1",
            RouteId::ItsStellarSepoliaOrbaxV1 => "its-stellar-sepolia-orbax-v1",
        }
    }

    fn decode_network_id(v: Value) -> Result<NetworkId, OrbitraError> {
        match as_str(v, "network")?.as_str() {
            "stellar:testnet" => Ok(NetworkId::StellarTestnet),
            "eip155:11155111" => Ok(NetworkId::Eip15511155111),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid NetworkId: {other}"
            ))),
        }
    }

    fn network_id_str(n: &NetworkId) -> &'static str {
        match n {
            NetworkId::StellarTestnet => "stellar:testnet",
            NetworkId::Eip15511155111 => "eip155:11155111",
        }
    }

    fn decode_action(v: Value) -> Result<Action, OrbitraError> {
        match as_str(v, "action")?.as_str() {
            "TRANSFER" => Ok(Action::Transfer),
            "REFERENCE_DEPOSIT" => Ok(Action::ReferenceDeposit),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid Action: {other}"
            ))),
        }
    }

    fn action_str(a: &Action) -> &'static str {
        match a {
            Action::Transfer => "TRANSFER",
            Action::ReferenceDeposit => "REFERENCE_DEPOSIT",
        }
    }

    pub fn status_str(s: &Status) -> &'static str {
        match s {
            Status::Draft => "DRAFT",
            Status::Denied => "DENIED",
            Status::AwaitingApproval => "AWAITING_APPROVAL",
            Status::Authorized => "AUTHORIZED",
            Status::Reserved => "RESERVED",
            Status::Prepared => "PREPARED",
            Status::SubmissionUnknown => "SUBMISSION_UNKNOWN",
            Status::Submitted => "SUBMITTED",
            Status::FailedSource => "FAILED_SOURCE",
            Status::Finalized => "FINALIZED",
            Status::Pending => "PENDING",
            Status::Delayed => "DELAYED",
            Status::Delivered => "DELIVERED",
            Status::Received => "RECEIVED",
            Status::ActionPending => "ACTION_PENDING",
            Status::ActionFailed => "ACTION_FAILED",
            Status::Recoverable => "RECOVERABLE",
            Status::RetryPending => "RETRY_PENDING",
            Status::Completed => "COMPLETED",
            Status::Reclaimed => "RECLAIMED",
            Status::ReconciliationRequired => "RECONCILIATION_REQUIRED",
            Status::Cancelled => "CANCELLED",
            Status::Expired => "EXPIRED",
        }
    }

    fn decode_status(v: Value) -> Result<Status, OrbitraError> {
        match as_str(v, "status")?.as_str() {
            "DRAFT" => Ok(Status::Draft),
            "DENIED" => Ok(Status::Denied),
            "AWAITING_APPROVAL" => Ok(Status::AwaitingApproval),
            "AUTHORIZED" => Ok(Status::Authorized),
            "RESERVED" => Ok(Status::Reserved),
            "PREPARED" => Ok(Status::Prepared),
            "SUBMISSION_UNKNOWN" => Ok(Status::SubmissionUnknown),
            "SUBMITTED" => Ok(Status::Submitted),
            "FAILED_SOURCE" => Ok(Status::FailedSource),
            "FINALIZED" => Ok(Status::Finalized),
            "PENDING" => Ok(Status::Pending),
            "DELAYED" => Ok(Status::Delayed),
            "DELIVERED" => Ok(Status::Delivered),
            "RECEIVED" => Ok(Status::Received),
            "ACTION_PENDING" => Ok(Status::ActionPending),
            "ACTION_FAILED" => Ok(Status::ActionFailed),
            "RECOVERABLE" => Ok(Status::Recoverable),
            "RETRY_PENDING" => Ok(Status::RetryPending),
            "COMPLETED" => Ok(Status::Completed),
            "RECLAIMED" => Ok(Status::Reclaimed),
            "RECONCILIATION_REQUIRED" => Ok(Status::ReconciliationRequired),
            "CANCELLED" => Ok(Status::Cancelled),
            "EXPIRED" => Ok(Status::Expired),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid Status: {other}"
            ))),
        }
    }

    fn decode_evidence_level(v: Value) -> Result<EvidenceLevel, OrbitraError> {
        match as_str(v, "evidence")?.as_str() {
            "UNVERIFIED" => Ok(EvidenceLevel::Unverified),
            "DOC_VERIFIED" => Ok(EvidenceLevel::DocVerified),
            "LIVE_VERIFIED" => Ok(EvidenceLevel::LiveVerified),
            "UNSUPPORTED" => Ok(EvidenceLevel::Unsupported),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid EvidenceLevel: {other}"
            ))),
        }
    }

    fn decode_phase(v: Value) -> Result<Phase, OrbitraError> {
        match as_str(v, "phase")?.as_str() {
            "ACTIVATE" => Ok(Phase::Activate),
            "REVOKE" => Ok(Phase::Revoke),
            "PAUSE" => Ok(Phase::Pause),
            "RESUME" => Ok(Phase::Resume),
            "DELEGATE" => Ok(Phase::Delegate),
            "REMOVE" => Ok(Phase::Remove),
            "APPROVE" => Ok(Phase::Approve),
            "RESERVE" => Ok(Phase::Reserve),
            "DISPATCH" => Ok(Phase::Dispatch),
            "MINT" => Ok(Phase::Mint),
            "DEPOSIT" => Ok(Phase::Deposit),
            "RETRY" => Ok(Phase::Retry),
            "RECLAIM" => Ok(Phase::Reclaim),
            "VOID" => Ok(Phase::Void),
            "CREATE" => Ok(Phase::Create),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid Phase: {other}"
            ))),
        }
    }

    fn phase_str(p: &Phase) -> &'static str {
        match p {
            Phase::Activate => "ACTIVATE",
            Phase::Revoke => "REVOKE",
            Phase::Pause => "PAUSE",
            Phase::Resume => "RESUME",
            Phase::Delegate => "DELEGATE",
            Phase::Remove => "REMOVE",
            Phase::Approve => "APPROVE",
            Phase::Reserve => "RESERVE",
            Phase::Dispatch => "DISPATCH",
            Phase::Mint => "MINT",
            Phase::Deposit => "DEPOSIT",
            Phase::Retry => "RETRY",
            Phase::Reclaim => "RECLAIM",
            Phase::Void => "VOID",
            Phase::Create => "CREATE",
        }
    }

    fn proof_kind_str(p: &ProofKind) -> &'static str {
        match p {
            ProofKind::Sep10 => "SEP10",
            ProofKind::Siwe => "SIWE",
        }
    }

    fn decode_mode(v: Value) -> Result<Mode, OrbitraError> {
        match as_str(v, "mode")?.as_str() {
            "LOCAL" => Ok(Mode::Local),
            "TESTNET" => Ok(Mode::Testnet),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid Mode: {other}"
            ))),
        }
    }

    fn decode_policy_state(v: Value) -> Result<PolicyState, OrbitraError> {
        match as_str(v, "state")?.as_str() {
            "DRAFT" => Ok(PolicyState::Draft),
            "ACTIVE" => Ok(PolicyState::Active),
            "PAUSED" => Ok(PolicyState::Paused),
            "REVOKED" => Ok(PolicyState::Revoked),
            "EXPIRED" => Ok(PolicyState::Expired),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid PolicyState: {other}"
            ))),
        }
    }

    fn decode_claim_state(v: Value) -> Result<ClaimState, OrbitraError> {
        match as_str(v, "state")?.as_str() {
            "FUNDED" => Ok(ClaimState::Funded),
            "RECOVERABLE" => Ok(ClaimState::Recoverable),
            "SPENT" => Ok(ClaimState::Spent),
            "RECLAIMED" => Ok(ClaimState::Reclaimed),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid ClaimState: {other}"
            ))),
        }
    }

    fn decode_bucket(v: Value) -> Result<Bucket, OrbitraError> {
        match as_str(v, "bucket")?.as_str() {
            "opening" => Ok(Bucket::Opening),
            "free" => Ok(Bucket::Free),
            "held" => Ok(Bucket::Held),
            "transit" => Ok(Bucket::Transit),
            "bridge" => Ok(Bucket::Bridge),
            "fees" => Ok(Bucket::Fees),
            "claim" => Ok(Bucket::Claim),
            "deposit" => Ok(Bucket::Deposit),
            "beneficiary" => Ok(Bucket::Beneficiary),
            "discrepancy" => Ok(Bucket::Discrepancy),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid Bucket: {other}"
            ))),
        }
    }

    fn decode_health(v: Value) -> Result<Health, OrbitraError> {
        match as_str(v, "status")?.as_str() {
            "OK" => Ok(Health::Ok),
            "DEGRADED" => Ok(Health::Degraded),
            "UNKNOWN" => Ok(Health::Unknown),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid Health: {other}"
            ))),
        }
    }

    fn decode_machine(v: Value) -> Result<Machine, OrbitraError> {
        match as_str(v, "machine")?.as_str() {
            "action" => Ok(Machine::Action),
            "delivery" => Ok(Machine::Delivery),
            "policy" => Ok(Machine::Policy),
            "proposal" => Ok(Machine::Proposal),
            "receipt" => Ok(Machine::Receipt),
            "recovery" => Ok(Machine::Recovery),
            "reservation" => Ok(Machine::Reservation),
            "source" => Ok(Machine::Source),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid Machine: {other}"
            ))),
        }
    }

    fn decode_error_code(v: Value) -> Result<ErrorCode, OrbitraError> {
        match as_str(v, "code")?.as_str() {
            "INVALID_REQUEST" => Ok(ErrorCode::InvalidRequest),
            "SESSION_REQUIRED" => Ok(ErrorCode::SessionRequired),
            "FORBIDDEN" => Ok(ErrorCode::Forbidden),
            "NOT_FOUND" => Ok(ErrorCode::NotFound),
            "STATE_CONFLICT" => Ok(ErrorCode::StateConflict),
            "IDEMPOTENCY_MISMATCH" => Ok(ErrorCode::IdempotencyMismatch),
            "STALE_QUOTE" => Ok(ErrorCode::StaleQuote),
            "SUBMISSION_UNKNOWN" => Ok(ErrorCode::SubmissionUnknown),
            "TOO_LARGE" => Ok(ErrorCode::TooLarge),
            "POLICY_DENIED" => Ok(ErrorCode::PolicyDenied),
            "UNSUPPORTED_ROUTE" => Ok(ErrorCode::UnsupportedRoute),
            "INVALID_AMOUNT" => Ok(ErrorCode::InvalidAmount),
            "INVALID_PROOF" => Ok(ErrorCode::InvalidProof),
            "RATE_LIMITED" => Ok(ErrorCode::RateLimited),
            "INTERNAL" => Ok(ErrorCode::Internal),
            "DEPENDENCY_UNAVAILABLE" => Ok(ErrorCode::DependencyUnavailable),
            "DEPOSIT_OVER_CAPACITY" => Ok(ErrorCode::DepositOverCapacity),
            "DEPOSIT_CAPACITY_UNKNOWN" => Ok(ErrorCode::DepositCapacityUnknown),
            other => Err(OrbitraError::invalid_request(format!(
                "Invalid ErrorCode: {other}"
            ))),
        }
    }

    pub fn decode_verdict(raw: &str) -> Result<Verdict, OrbitraError> {
        decode_verdict_value(parse(raw)?)
    }

    fn opt_str(v: Value, field: &str) -> Result<Option<String>, OrbitraError> {
        match v {
            Value::Null => Ok(None),
            v => as_str(v, field).map(Some),
        }
    }

    fn decode_verdict_value(v: Value) -> Result<Verdict, OrbitraError> {
        let mut obj = Obj::from_value("Verdict", v)?;
        let schema = as_u32(obj.take("schema")?, "schema")?;
        if schema != VERDICT_SCHEMA {
            return Err(OrbitraError::invalid_request(format!(
                "Unsupported verdict schema {schema}."
            )));
        }
        let allowed = match as_str(obj.take("outcome")?, "outcome")?.as_str() {
            "ALLOW" => true,
            "HOLD" => false,
            _ => return Err(OrbitraError::invalid_request("Unknown verdict outcome.")),
        };
        let config_digest = as_str(obj.take("configDigest")?, "configDigest")?;
        let evaluated_at = as_str(obj.take("evaluatedAt")?, "evaluatedAt")?;
        let holds = as_array(obj.take("holds")?, "holds")?
            .into_iter()
            .map(|h| {
                let mut o = Obj::from_value("Hold", h)?;
                let hold = Hold {
                    rule: as_str(o.take("rule")?, "rule")?,
                    observed: opt_str(o.take("observed")?, "observed")?,
                    threshold: opt_str(o.take("threshold")?, "threshold")?,
                    observed_at: opt_str(o.take("observedAt")?, "observedAt")?,
                    evidence_age_secs: match o.take("evidenceAgeSecs")? {
                        Value::Null => None,
                        v => Some(as_u32(v, "evidenceAgeSecs")?),
                    },
                    next_step: as_str(o.take("nextStep")?, "nextStep")?,
                };
                o.finish()?;
                Ok(hold)
            })
            .collect::<Result<Vec<_>, OrbitraError>>()?;
        if allowed != holds.is_empty() {
            return Err(OrbitraError::invalid_request(
                "Verdict outcome contradicts its holds.",
            ));
        }
        let supersedes = match obj.take("supersedes")? {
            Value::Null => None,
            v => Some(Box::new(decode_verdict_value(v)?)),
        };
        obj.finish()?;
        Ok(Verdict {
            schema,
            allowed,
            config_digest,
            evaluated_at,
            holds,
            supersedes,
        })
    }

    pub fn decode_error(raw: &str) -> Result<Error, OrbitraError> {
        decode_error_value(parse(raw)?)
    }

    fn decode_error_value(v: Value) -> Result<Error, OrbitraError> {
        let mut obj = Obj::from_value("Error", v)?;
        let code = decode_error_code(obj.take("code")?)?;
        let message = as_str(obj.take("message")?, "message")?;
        let next_step = as_str(obj.take("nextStep")?, "nextStep")?;
        let retryable = as_bool(obj.take("retryable")?, "retryable")?;
        let trace_id = as_str(obj.take("traceId")?, "traceId")?;
        obj.finish()?;
        Ok(Error {
            code,
            message,
            next_step,
            retryable,
            trace_id,
        })
    }

    pub fn decode_health_response(raw: &str) -> Result<HealthResponse, OrbitraError> {
        let mut obj = Obj::from_value("HealthResponse", parse(raw)?)?;
        let status = decode_health(obj.take("status")?)?;
        let checked_at = as_str(obj.take("checkedAt")?, "checkedAt")?;
        obj.finish()?;
        Ok(HealthResponse { status, checked_at })
    }

    pub fn decode_capabilities(raw: &str) -> Result<Capabilities, OrbitraError> {
        let mut obj = Obj::from_value("Capabilities", parse(raw)?)?;
        let mode = decode_mode(obj.take("mode")?)?;
        let version = as_str(obj.take("version")?, "version")?;
        let spec = as_str(obj.take("spec")?, "spec")?;
        let webhooks = as_bool(obj.take("webhooks")?, "webhooks")?;
        obj.finish()?;
        Ok(Capabilities {
            mode,
            version,
            spec,
            webhooks,
        })
    }

    fn decode_network_value(v: Value) -> Result<Network, OrbitraError> {
        let mut obj = Obj::from_value("Network", v)?;
        let id = decode_network_id(obj.take("id")?)?;
        let provider_ids = decode_str_vec(obj.take("providerIds")?, "providerIds")?;
        let finality = as_str(obj.take("finality")?, "finality")?;
        obj.finish()?;
        Ok(Network {
            id,
            provider_ids,
            finality,
        })
    }

    fn decode_asset_value(v: Value) -> Result<Asset, OrbitraError> {
        let mut obj = Obj::from_value("Asset", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let network = decode_network_id(obj.take("network")?)?;
        let decimals = as_u32(obj.take("decimals")?, "decimals")?;
        let symbol = as_str(obj.take("symbol")?, "symbol")?;
        let test_only = as_bool(obj.take("testOnly")?, "testOnly")?;
        obj.finish()?;
        Ok(Asset {
            id,
            network,
            decimals,
            symbol,
            test_only,
        })
    }

    fn decode_route_capability_value(v: Value) -> Result<RouteCapability, OrbitraError> {
        let mut obj = Obj::from_value("RouteCapability", v)?;
        let route = decode_route_id(obj.take("route")?)?;
        let source = decode_network_id(obj.take("source")?)?;
        let destination = decode_network_id(obj.take("destination")?)?;
        let asset = as_str(obj.take("asset")?, "asset")?;
        let destination_asset = as_str(obj.take("destinationAsset")?, "destinationAsset")?;
        let actions = as_array(obj.take("actions")?, "actions")?
            .into_iter()
            .map(decode_action)
            .collect::<Result<Vec<_>, _>>()?;
        let evidence = decode_evidence_level(obj.take("evidence")?)?;
        let available = as_bool(obj.take("available")?, "available")?;
        let reason = as_str(obj.take("reason")?, "reason")?;
        let checked_at = as_str(obj.take("checkedAt")?, "checkedAt")?;
        obj.finish()?;
        Ok(RouteCapability {
            route,
            source,
            destination,
            asset,
            destination_asset,
            actions,
            evidence,
            available,
            reason,
            checked_at,
        })
    }

    fn decode_user_value(v: Value) -> Result<User, OrbitraError> {
        let mut obj = Obj::from_value("User", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let wallet = as_str(obj.take("wallet")?, "wallet")?;
        let role = decode_role(obj.take("role")?)?;
        let enabled = as_bool(obj.take("enabled")?, "enabled")?;
        obj.finish()?;
        Ok(User {
            id,
            org_id,
            wallet,
            role,
            enabled,
        })
    }

    pub fn decode_challenge(raw: &str) -> Result<Challenge, OrbitraError> {
        let mut obj = Obj::from_value("Challenge", parse(raw)?)?;
        let id = as_str(obj.take("id")?, "id")?;
        let payload = as_str(obj.take("payload")?, "payload")?;
        let expires_at = as_str(obj.take("expiresAt")?, "expiresAt")?;
        obj.finish()?;
        Ok(Challenge {
            id,
            payload,
            expires_at,
        })
    }

    pub fn decode_identity(raw: &str) -> Result<Identity, OrbitraError> {
        let mut obj = Obj::from_value("Identity", parse(raw)?)?;
        let user = decode_user_value(obj.take("user")?)?;
        let expires_at = as_str(obj.take("expiresAt")?, "expiresAt")?;
        obj.finish()?;
        Ok(Identity { user, expires_at })
    }

    pub fn decode_ack(raw: &str) -> Result<Ack, OrbitraError> {
        let mut obj = Obj::from_value("Ack", parse(raw)?)?;
        let id = as_str(obj.take("id")?, "id")?;
        let accepted = as_bool(obj.take("accepted")?, "accepted")?;
        obj.finish()?;
        Ok(Ack { id, accepted })
    }

    pub fn decode_prepared(raw: &str) -> Result<Prepared, OrbitraError> {
        let mut obj = Obj::from_value("Prepared", parse(raw)?)?;
        let id = as_str(obj.take("id")?, "id")?;
        let phase = decode_phase(obj.take("phase")?)?;
        let network = decode_network_id(obj.take("network")?)?;
        let signer = as_str(obj.take("signer")?, "signer")?;
        let unsigned = as_str(obj.take("unsigned")?, "unsigned")?;
        let digest = as_str(obj.take("digest")?, "digest")?;
        let expires_at = as_str(obj.take("expiresAt")?, "expiresAt")?;
        obj.finish()?;
        Ok(Prepared {
            id,
            phase,
            network,
            signer,
            unsigned,
            digest,
            expires_at,
        })
    }

    fn decode_treasury_value(v: Value) -> Result<Treasury, OrbitraError> {
        let mut obj = Obj::from_value("Treasury", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let name = as_str(obj.take("name")?, "name")?;
        let contract = as_str(obj.take("contract")?, "contract")?;
        let epoch = as_str(obj.take("epoch")?, "epoch")?;
        let paused = as_bool(obj.take("paused")?, "paused")?;
        let created_at = as_str(obj.take("createdAt")?, "createdAt")?;
        obj.finish()?;
        Ok(Treasury {
            id,
            org_id,
            name,
            contract,
            epoch,
            paused,
            created_at,
        })
    }

    pub fn decode_treasury(raw: &str) -> Result<Treasury, OrbitraError> {
        decode_treasury_value(parse(raw)?)
    }

    fn decode_account_binding_value(v: Value) -> Result<AccountBinding, OrbitraError> {
        let mut obj = Obj::from_value("AccountBinding", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let network = decode_network_id(obj.take("network")?)?;
        let address = as_str(obj.take("address")?, "address")?;
        let verified_at = as_str(obj.take("verifiedAt")?, "verifiedAt")?;
        let enabled = as_bool(obj.take("enabled")?, "enabled")?;
        obj.finish()?;
        Ok(AccountBinding {
            id,
            org_id,
            treasury_id,
            network,
            address,
            verified_at,
            enabled,
        })
    }

    pub fn decode_account_binding(raw: &str) -> Result<AccountBinding, OrbitraError> {
        decode_account_binding_value(parse(raw)?)
    }

    fn decode_balance_observation_value(v: Value) -> Result<BalanceObservation, OrbitraError> {
        let mut obj = Obj::from_value("BalanceObservation", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let account_id = as_str(obj.take("accountId")?, "accountId")?;
        let asset = as_str(obj.take("asset")?, "asset")?;
        let height = as_str(obj.take("height")?, "height")?;
        let block_hash = as_str(obj.take("blockHash")?, "blockHash")?;
        let observed = as_str(obj.take("observed")?, "observed")?;
        let observed_at = as_str(obj.take("observedAt")?, "observedAt")?;
        obj.finish()?;
        Ok(BalanceObservation {
            id,
            org_id,
            treasury_id,
            account_id,
            asset,
            height,
            block_hash,
            observed,
            observed_at,
        })
    }

    fn decode_balance_value(v: Value) -> Result<Balance, OrbitraError> {
        let mut obj = Obj::from_value("Balance", v)?;
        let observation = decode_balance_observation_value(obj.take("observation")?)?;
        let available = as_str(obj.take("available")?, "available")?;
        let held = as_str(obj.take("held")?, "held")?;
        let in_flight = as_str(obj.take("inFlight")?, "inFlight")?;
        let received = as_str(obj.take("received")?, "received")?;
        let stale = as_bool(obj.take("stale")?, "stale")?;
        obj.finish()?;
        Ok(Balance {
            observation,
            available,
            held,
            in_flight,
            received,
            stale,
        })
    }

    fn decode_rules_value(v: Value) -> Result<Rules, OrbitraError> {
        let mut obj = Obj::from_value("Rules", v)?;
        let start = as_str(obj.take("start")?, "start")?;
        let end = as_str(obj.take("end")?, "end")?;
        let asset = as_str(obj.take("asset")?, "asset")?;
        let routes = as_array(obj.take("routes")?, "routes")?
            .into_iter()
            .map(decode_route_id)
            .collect::<Result<Vec<_>, _>>()?;
        let beneficiaries = decode_str_vec(obj.take("beneficiaries")?, "beneficiaries")?;
        let actions = as_array(obj.take("actions")?, "actions")?
            .into_iter()
            .map(decode_action)
            .collect::<Result<Vec<_>, _>>()?;
        let per_intent = as_str(obj.take("perIntent")?, "perIntent")?;
        let daily = as_str(obj.take("daily")?, "daily")?;
        let exposure = as_str(obj.take("exposure")?, "exposure")?;
        let fee_cap = as_str(obj.take("feeCap")?, "feeCap")?;
        let native_cap = as_str(obj.take("nativeCap")?, "nativeCap")?;
        let minimum = as_str(obj.take("minimum")?, "minimum")?;
        let threshold = as_u32(obj.take("threshold")?, "threshold")?;
        let approvers = decode_str_vec(obj.take("approvers")?, "approvers")?;
        obj.finish()?;
        Ok(Rules {
            start,
            end,
            asset,
            routes,
            beneficiaries,
            actions,
            per_intent,
            daily,
            exposure,
            fee_cap,
            native_cap,
            minimum,
            threshold,
            approvers,
        })
    }

    fn decode_policy_version_value(v: Value) -> Result<PolicyVersion, OrbitraError> {
        let mut obj = Obj::from_value("PolicyVersion", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let version = as_u32(obj.take("version")?, "version")?;
        let rules = decode_rules_value(obj.take("rules")?)?;
        let digest = as_str(obj.take("digest")?, "digest")?;
        let state = decode_policy_state(obj.take("state")?)?;
        obj.finish()?;
        Ok(PolicyVersion {
            id,
            org_id,
            treasury_id,
            version,
            rules,
            digest,
            state,
        })
    }

    pub fn decode_policy_version(raw: &str) -> Result<PolicyVersion, OrbitraError> {
        decode_policy_version_value(parse(raw)?)
    }

    pub fn decode_decision(raw: &str) -> Result<Decision, OrbitraError> {
        let mut obj = Obj::from_value("Decision", parse(raw)?)?;
        let allowed = as_bool(obj.take("allowed")?, "allowed")?;
        let reasons = decode_str_vec(obj.take("reasons")?, "reasons")?;
        let snapshot = as_str(obj.take("snapshot")?, "snapshot")?;
        obj.finish()?;
        Ok(Decision {
            allowed,
            reasons,
            snapshot,
        })
    }

    fn decode_delegation_value(v: Value) -> Result<Delegation, OrbitraError> {
        let mut obj = Obj::from_value("Delegation", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let user_id = as_str(obj.take("userId")?, "userId")?;
        let route = decode_route_id(obj.take("route")?)?;
        let asset = as_str(obj.take("asset")?, "asset")?;
        let cap = as_str(obj.take("cap")?, "cap")?;
        let expires_at = as_str(obj.take("expiresAt")?, "expiresAt")?;
        let revoked = as_bool(obj.take("revoked")?, "revoked")?;
        obj.finish()?;
        Ok(Delegation {
            id,
            org_id,
            treasury_id,
            user_id,
            route,
            asset,
            cap,
            expires_at,
            revoked,
        })
    }

    fn decode_deposit_capacity(v: Value) -> Result<DepositCapacity, OrbitraError> {
        let mut obj = Obj::from_value("DepositCapacity", v)?;
        let cap = obj.take_opt("cap").map(|v| as_str(v, "cap")).transpose()?;
        let net_min = as_str(obj.take("netMin")?, "netMin")?;
        let net_max = as_str(obj.take("netMax")?, "netMax")?;
        let status = match as_str(obj.take("status")?, "status")?.as_str() {
            "FITS" => CapacityStatus::Fits,
            "EXCEEDS" => CapacityStatus::Exceeds,
            "UNCERTAIN" => CapacityStatus::Uncertain,
            other => {
                return Err(OrbitraError::invalid_request(format!(
                    "Invalid CapacityStatus: {other}"
                )))
            }
        };
        let observed_at = as_str(obj.take("observedAt")?, "observedAt")?;
        obj.finish()?;
        Ok(DepositCapacity {
            cap,
            net_min,
            net_max,
            status,
            observed_at,
        })
    }

    pub fn decode_quote(raw: &str) -> Result<Quote, OrbitraError> {
        let mut obj = Obj::from_value("Quote", parse(raw)?)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let account_id = as_str(obj.take("accountId")?, "accountId")?;
        let route = decode_route_id(obj.take("route")?)?;
        let asset = as_str(obj.take("asset")?, "asset")?;
        let gross = as_str(obj.take("gross")?, "gross")?;
        let beneficiary = as_str(obj.take("beneficiary")?, "beneficiary")?;
        let action = decode_action(obj.take("action")?)?;
        let destination_asset = as_str(obj.take("destinationAsset")?, "destinationAsset")?;
        let fee = as_str(obj.take("fee")?, "fee")?;
        let fee_cap = as_str(obj.take("feeCap")?, "feeCap")?;
        let native_asset = as_str(obj.take("nativeAsset")?, "nativeAsset")?;
        let native_cap = as_str(obj.take("nativeCap")?, "nativeCap")?;
        let minimum = as_str(obj.take("minimum")?, "minimum")?;
        let expires_at = as_str(obj.take("expiresAt")?, "expiresAt")?;
        let snapshot = as_str(obj.take("snapshot")?, "snapshot")?;
        let capacity = obj
            .take_opt("capacity")
            .map(decode_deposit_capacity)
            .transpose()?;
        obj.finish()?;
        Ok(Quote {
            capacity,
            id,
            org_id,
            treasury_id,
            account_id,
            route,
            asset,
            gross,
            beneficiary,
            action,
            destination_asset,
            fee,
            fee_cap,
            native_asset,
            native_cap,
            minimum,
            expires_at,
            snapshot,
        })
    }

    fn decode_intent_value(v: Value) -> Result<Intent, OrbitraError> {
        let mut obj = Obj::from_value("Intent", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let quote_id = as_str(obj.take("quoteId")?, "quoteId")?;
        let policy_id = as_str(obj.take("policyId")?, "policyId")?;
        let proposer_id = as_str(obj.take("proposerId")?, "proposerId")?;
        let nonce = as_str(obj.take("nonce")?, "nonce")?;
        let digest = as_str(obj.take("digest")?, "digest")?;
        let deadline = as_str(obj.take("deadline")?, "deadline")?;
        let status = decode_status(obj.take("status")?)?;
        let revision = as_u32(obj.take("revision")?, "revision")?;
        obj.finish()?;
        Ok(Intent {
            id,
            org_id,
            treasury_id,
            quote_id,
            policy_id,
            proposer_id,
            nonce,
            digest,
            deadline,
            status,
            revision,
        })
    }

    pub fn decode_intent(raw: &str) -> Result<Intent, OrbitraError> {
        decode_intent_value(parse(raw)?)
    }

    fn decode_transition_value(v: Value) -> Result<Transition, OrbitraError> {
        let mut obj = Obj::from_value("Transition", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let subject_id = as_str(obj.take("subjectId")?, "subjectId")?;
        let machine = decode_machine(obj.take("machine")?)?;
        let prior = as_str(obj.take("prior")?, "prior")?;
        let next = as_str(obj.take("next")?, "next")?;
        let actor = as_str(obj.take("actor")?, "actor")?;
        let r#type = as_str(obj.take("type")?, "type")?;
        let revision = as_u32(obj.take("revision")?, "revision")?;
        let evidence_id = as_str(obj.take("evidenceId")?, "evidenceId")?;
        let attempt = as_u32(obj.take("attempt")?, "attempt")?;
        let effective_at = as_str(obj.take("effectiveAt")?, "effectiveAt")?;
        let observed_at = as_str(obj.take("observedAt")?, "observedAt")?;
        obj.finish()?;
        Ok(Transition {
            id,
            org_id,
            subject_id,
            machine,
            prior,
            next,
            actor,
            r#type,
            revision,
            evidence_id,
            attempt,
            effective_at,
            observed_at,
        })
    }

    pub fn decode_receipt(raw: &str) -> Result<Receipt, OrbitraError> {
        Ok(decode_receipt_with_legs(raw)?.receipt)
    }

    /// Receipt plus optional per-leg view; a payload without `legs` (v1) decodes with `legs: None`.
    pub fn decode_receipt_with_legs(raw: &str) -> Result<ReceiptWithLegs, OrbitraError> {
        let mut obj = Obj::from_value("Receipt", parse(raw)?)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let intent_id = as_str(obj.take("intentId")?, "intentId")?;
        let message_id = as_str(obj.take("messageId")?, "messageId")?;
        let tx_id = as_str(obj.take("txId")?, "txId")?;
        let asset = as_str(obj.take("asset")?, "asset")?;
        let actual = as_str(obj.take("actual")?, "actual")?;
        let fee = as_str(obj.take("fee")?, "fee")?;
        let beneficiary = as_str(obj.take("beneficiary")?, "beneficiary")?;
        let observed_at = as_str(obj.take("observedAt")?, "observedAt")?;
        let legs = match obj.take_opt("legs") {
            None => None,
            Some(v) => {
                let items = as_array(v, "legs")?;
                if items.is_empty() || items.len() > MAX_PLAN_LEGS {
                    return Err(OrbitraError::invalid_request(
                        "Receipt legs must hold 1..=5 items.",
                    ));
                }
                Some(
                    items
                        .into_iter()
                        .map(decode_receipt_leg)
                        .collect::<Result<Vec<_>, _>>()?,
                )
            }
        };
        obj.finish()?;
        Ok(ReceiptWithLegs {
            receipt: Receipt {
                id,
                org_id,
                intent_id,
                message_id,
                tx_id,
                asset,
                actual,
                fee,
                beneficiary,
                observed_at,
            },
            legs,
        })
    }

    fn decode_receipt_leg(v: Value) -> Result<ReceiptLeg, OrbitraError> {
        let mut o = Obj::from_value("ReceiptLeg", v)?;
        let leg_id = as_str(o.take("legId")?, "legId")?;
        let beneficiary = as_str(o.take("beneficiary")?, "beneficiary")?;
        let net = as_str(o.take("net")?, "net")?;
        let scale = as_u32(o.take("scale")?, "scale")?;
        let asset = as_str(o.take("asset")?, "asset")?;
        let state = match as_str(o.take("state")?, "state")?.as_str() {
            "EXPECTED" => ReceiptLegState::Expected,
            "FUNDED" => ReceiptLegState::Funded,
            "RECOVERABLE" => ReceiptLegState::Recoverable,
            "APPLIED" => ReceiptLegState::Applied,
            "RECLAIMED" => ReceiptLegState::Reclaimed,
            other => {
                return Err(OrbitraError::invalid_request(format!(
                    "Invalid ReceiptLegState: {other}"
                )))
            }
        };
        let finality = match as_str(o.take("finality")?, "finality")?.as_str() {
            "UNKNOWN" => ReceiptLegFinality::Unknown,
            "PROVISIONAL" => ReceiptLegFinality::Provisional,
            "FINAL" => ReceiptLegFinality::Final,
            other => {
                return Err(OrbitraError::invalid_request(format!(
                    "Invalid ReceiptLegFinality: {other}"
                )))
            }
        };
        let attempt = as_u32(o.take("attempt")?, "attempt")?;
        o.finish()?;
        Ok(ReceiptLeg {
            leg_id,
            beneficiary,
            net,
            scale,
            asset,
            state,
            finality,
            attempt,
        })
    }

    /// `fixed` and `bps` are both optional on the wire (v1 legs carry neither); both together is invalid.
    fn decode_leg(v: Value) -> Result<Leg, OrbitraError> {
        let mut o = Obj::from_value("Leg", v)?;
        let position = as_u32(o.take("position")?, "position")?;
        let beneficiary = as_str(o.take("beneficiary")?, "beneficiary")?;
        let payee_version_id = as_str(o.take("payeeVersionId")?, "payeeVersionId")?;
        let minimum = as_str(o.take("minimum")?, "minimum")?;
        let fixed = o
            .take_opt("fixed")
            .map(|v| as_str(v, "fixed"))
            .transpose()?;
        let bps = o.take_opt("bps").map(|v| as_u32(v, "bps")).transpose()?;
        o.finish()?;
        if fixed.is_some() && bps.is_some() {
            return Err(OrbitraError::invalid_request(
                "Leg must not carry both fixed and bps.",
            ));
        }
        Ok(Leg {
            position,
            beneficiary,
            payee_version_id,
            minimum,
            fixed,
            bps,
        })
    }

    pub fn decode_plan(raw: &str) -> Result<Plan, OrbitraError> {
        let mut o = Obj::from_value("Plan", parse(raw)?)?;
        let id = as_str(o.take("id")?, "id")?;
        let obligation_id = as_str(o.take("obligationId")?, "obligationId")?;
        let revision = as_u32(o.take("revision")?, "revision")?;
        let legs = as_array(o.take("legs")?, "legs")?
            .into_iter()
            .map(decode_leg)
            .collect::<Result<Vec<_>, _>>()?;
        let digest = as_str(o.take("digest")?, "digest")?;
        let quote_id = as_str(o.take("quoteId")?, "quoteId")?;
        let deadline = as_str(o.take("deadline")?, "deadline")?;
        let state = match as_str(o.take("state")?, "state")?.as_str() {
            "DRAFT" => PlanState::Draft,
            "APPROVING" => PlanState::Approving,
            "AUTHORIZED" => PlanState::Authorized,
            "LOCKED" => PlanState::Locked,
            "SUPERSEDED" => PlanState::Superseded,
            other => {
                return Err(OrbitraError::invalid_request(format!(
                    "Invalid PlanState: {other}"
                )))
            }
        };
        o.finish()?;
        Ok(Plan {
            id,
            obligation_id,
            revision,
            legs,
            digest,
            quote_id,
            deadline,
            state,
        })
    }

    pub fn decode_revision_ack(raw: &str) -> Result<RevisionAck, OrbitraError> {
        let mut o = Obj::from_value("RevisionAck", parse(raw)?)?;
        let id = as_str(o.take("id")?, "id")?;
        let revision = as_u32(o.take("revision")?, "revision")?;
        o.finish()?;
        Ok(RevisionAck { id, revision })
    }

    pub fn decode_allocation(raw: &str) -> Result<Allocation, OrbitraError> {
        let mut o = Obj::from_value("Allocation", parse(raw)?)?;
        let id = as_str(o.take("id")?, "id")?;
        let invoice_id = as_str(o.take("invoiceId")?, "invoiceId")?;
        let payee_id = as_str(o.take("payeeId")?, "payeeId")?;
        let leg_id = as_str(o.take("legId")?, "legId")?;
        let fact_id = as_str(o.take("factId")?, "factId")?;
        let amount = as_str(o.take("amount")?, "amount")?;
        let state = match as_str(o.take("state")?, "state")?.as_str() {
            "HELD" => AllocationState::Held,
            "ACCEPTED" => AllocationState::Accepted,
            "RELEASED" => AllocationState::Released,
            other => {
                return Err(OrbitraError::invalid_request(format!(
                    "Invalid AllocationState: {other}"
                )))
            }
        };
        o.finish()?;
        Ok(Allocation {
            id,
            invoice_id,
            payee_id,
            leg_id,
            fact_id,
            amount,
            state,
        })
    }

    /// Exactly one of `fixed`/`bps` per leg (spec oneOf); 1..=5 legs.
    pub fn encode_create_plan(v: &CreatePlanInput) -> Result<String, OrbitraError> {
        if v.legs.is_empty() || v.legs.len() > MAX_PLAN_LEGS {
            return Err(OrbitraError::invalid_request("Plan must hold 1..=5 legs."));
        }
        let mut legs = String::from("[");
        for (i, l) in v.legs.iter().enumerate() {
            if l.fixed.is_some() == l.bps.is_some() {
                return Err(OrbitraError::invalid_request(
                    "Leg needs exactly one of fixed or bps.",
                ));
            }
            if i > 0 {
                legs.push(',');
            }
            legs.push('{');
            let mut f = true;
            push_field_u32(&mut legs, &mut f, "position", l.position);
            push_field_str(&mut legs, &mut f, "beneficiary", &l.beneficiary);
            push_field_str(&mut legs, &mut f, "payeeVersionId", &l.payee_version_id);
            push_field_str(&mut legs, &mut f, "minimum", &l.minimum);
            if let Some(x) = &l.fixed {
                push_field_str(&mut legs, &mut f, "fixed", x);
            }
            if let Some(b) = l.bps {
                push_field_u32(&mut legs, &mut f, "bps", b);
            }
            legs.push('}');
        }
        legs.push(']');
        let mut out = String::from("{");
        let mut first = true;
        push_field_u32(&mut out, &mut first, "revision", v.revision);
        push_field_str(&mut out, &mut first, "quoteId", &v.quote_id);
        push_field_raw(&mut out, &mut first, "legs", &legs);
        push_field_str(&mut out, &mut first, "policyId", &v.policy_id);
        push_field_str(&mut out, &mut first, "deadline", &v.deadline);
        out.push('}');
        Ok(out)
    }

    pub fn encode_bind_plan(v: &BindPlanInput) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_u32(&mut out, &mut first, "revision", v.revision);
        push_field_str(&mut out, &mut first, "digest", &v.digest);
        push_field_str(&mut out, &mut first, "nonce", &v.nonce);
        out.push('}');
        out
    }

    pub fn encode_reserve_allocation(v: &ReserveAllocationInput) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "payeeId", &v.payee_id);
        push_field_str(&mut out, &mut first, "legId", &v.leg_id);
        push_field_str(&mut out, &mut first, "factId", &v.fact_id);
        push_field_str(&mut out, &mut first, "amount", &v.amount);
        out.push('}');
        out
    }

    fn decode_recovery_claim_value(v: Value) -> Result<RecoveryClaim, OrbitraError> {
        let mut obj = Obj::from_value("RecoveryClaim", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let receipt_id = as_str(obj.take("receiptId")?, "receiptId")?;
        let beneficiary = as_str(obj.take("beneficiary")?, "beneficiary")?;
        let asset = as_str(obj.take("asset")?, "asset")?;
        let funded = as_str(obj.take("funded")?, "funded")?;
        let remaining = as_str(obj.take("remaining")?, "remaining")?;
        let state = decode_claim_state(obj.take("state")?)?;
        obj.finish()?;
        Ok(RecoveryClaim {
            id,
            org_id,
            receipt_id,
            beneficiary,
            asset,
            funded,
            remaining,
            state,
        })
    }

    pub fn decode_recovery(raw: &str) -> Result<Recovery, OrbitraError> {
        let mut obj = Obj::from_value("Recovery", parse(raw)?)?;
        let claims = as_array(obj.take("claims")?, "claims")?
            .into_iter()
            .map(decode_recovery_claim_value)
            .collect::<Result<Vec<_>, _>>()?;
        let may_retry = as_bool(obj.take("mayRetry")?, "mayRetry")?;
        let may_reclaim = as_bool(obj.take("mayReclaim")?, "mayReclaim")?;
        let reason = as_str(obj.take("reason")?, "reason")?;
        obj.finish()?;
        Ok(Recovery {
            claims,
            may_retry,
            may_reclaim,
            reason,
        })
    }

    fn decode_ledger_entry_value(v: Value) -> Result<LedgerEntry, OrbitraError> {
        let mut obj = Obj::from_value("LedgerEntry", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let asset = as_str(obj.take("asset")?, "asset")?;
        let debit = decode_bucket(obj.take("debit")?)?;
        let credit = decode_bucket(obj.take("credit")?)?;
        let amount = as_str(obj.take("amount")?, "amount")?;
        let evidence_id = as_str(obj.take("evidenceId")?, "evidenceId")?;
        let posting_key = as_str(obj.take("postingKey")?, "postingKey")?;
        let occurred_at = as_str(obj.take("occurredAt")?, "occurredAt")?;
        obj.finish()?;
        Ok(LedgerEntry {
            id,
            org_id,
            treasury_id,
            asset,
            debit,
            credit,
            amount,
            evidence_id,
            posting_key,
            occurred_at,
        })
    }

    fn decode_audit_event_value(v: Value) -> Result<AuditEvent, OrbitraError> {
        let mut obj = Obj::from_value("AuditEvent", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let actor = as_str(obj.take("actor")?, "actor")?;
        let kind = as_str(obj.take("kind")?, "kind")?;
        let evidence_id = as_str(obj.take("evidenceId")?, "evidenceId")?;
        let previous = as_str(obj.take("previous")?, "previous")?;
        let digest = as_str(obj.take("digest")?, "digest")?;
        let trace_id = as_str(obj.take("traceId")?, "traceId")?;
        let occurred_at = as_str(obj.take("occurredAt")?, "occurredAt")?;
        obj.finish()?;
        Ok(AuditEvent {
            id,
            org_id,
            treasury_id,
            actor,
            kind,
            evidence_id,
            previous,
            digest,
            trace_id,
            occurred_at,
        })
    }

    pub fn decode_report(raw: &str) -> Result<Report, OrbitraError> {
        let mut obj = Obj::from_value("Report", parse(raw)?)?;
        let as_of = as_str(obj.take("asOf")?, "asOf")?;
        let ledger = as_array(obj.take("ledger")?, "ledger")?
            .into_iter()
            .map(decode_ledger_entry_value)
            .collect::<Result<Vec<_>, _>>()?;
        let audit = as_array(obj.take("audit")?, "audit")?
            .into_iter()
            .map(decode_audit_event_value)
            .collect::<Result<Vec<_>, _>>()?;
        let next = as_str(obj.take("next")?, "next")?;
        obj.finish()?;
        Ok(Report {
            as_of,
            ledger,
            audit,
            next,
        })
    }

    fn decode_agent_proposal_value(v: Value) -> Result<AgentProposal, OrbitraError> {
        let mut obj = Obj::from_value("AgentProposal", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let delegation_id = as_str(obj.take("delegationId")?, "delegationId")?;
        let quote_id = as_str(obj.take("quoteId")?, "quoteId")?;
        let reason = as_str(obj.take("reason")?, "reason")?;
        let snapshot = as_str(obj.take("snapshot")?, "snapshot")?;
        let target = as_str(obj.take("target")?, "target")?;
        let created_at = as_str(obj.take("createdAt")?, "createdAt")?;
        obj.finish()?;
        Ok(AgentProposal {
            id,
            org_id,
            treasury_id,
            delegation_id,
            quote_id,
            reason,
            snapshot,
            target,
            created_at,
        })
    }

    pub fn decode_agent_proposal(raw: &str) -> Result<AgentProposal, OrbitraError> {
        decode_agent_proposal_value(parse(raw)?)
    }

    fn decode_incident_value(v: Value) -> Result<Incident, OrbitraError> {
        let mut obj = Obj::from_value("Incident", v)?;
        let id = as_str(obj.take("id")?, "id")?;
        let org_id = as_str(obj.take("orgId")?, "orgId")?;
        let treasury_id = as_str(obj.take("treasuryId")?, "treasuryId")?;
        let code = as_str(obj.take("code")?, "code")?;
        let evidence_id = as_str(obj.take("evidenceId")?, "evidenceId")?;
        let opened_at = as_str(obj.take("openedAt")?, "openedAt")?;
        let closed = as_bool(obj.take("closed")?, "closed")?;
        obj.finish()?;
        Ok(Incident {
            id,
            org_id,
            treasury_id,
            code,
            evidence_id,
            opened_at,
            closed,
        })
    }

    pub fn decode_incident_page(raw: &str) -> Result<IncidentPage, OrbitraError> {
        let mut obj = Obj::from_value("IncidentPage", parse(raw)?)?;
        let items = as_array(obj.take("items")?, "items")?
            .into_iter()
            .map(decode_incident_value)
            .collect::<Result<Vec<_>, _>>()?;
        let next = if obj.map.contains_key("next") {
            Some(as_str(obj.take("next")?, "next")?)
        } else {
            None
        };
        let as_of = as_str(obj.take("asOf")?, "asOf")?;
        obj.finish()?;
        Ok(IncidentPage { items, next, as_of })
    }

    fn decode_page<T>(
        raw: &str,
        name: &str,
        item_fn: fn(Value) -> Result<T, OrbitraError>,
    ) -> Result<Page<T>, OrbitraError> {
        let mut obj = Obj::from_value(name, parse(raw)?)?;
        let items = as_array(obj.take("items")?, "items")?
            .into_iter()
            .map(item_fn)
            .collect::<Result<Vec<_>, _>>()?;
        let next = as_str(obj.take("next")?, "next")?;
        obj.finish()?;
        Ok(Page { items, next })
    }

    pub fn decode_network_page(raw: &str) -> Result<NetworkPage, OrbitraError> {
        decode_page(raw, "NetworkPage", decode_network_value)
    }

    pub fn decode_asset_page(raw: &str) -> Result<AssetPage, OrbitraError> {
        decode_page(raw, "AssetPage", decode_asset_value)
    }

    pub fn decode_route_capability_page(raw: &str) -> Result<RouteCapabilityPage, OrbitraError> {
        decode_page(raw, "RouteCapabilityPage", decode_route_capability_value)
    }

    pub fn decode_treasury_page(raw: &str) -> Result<TreasuryPage, OrbitraError> {
        decode_page(raw, "TreasuryPage", decode_treasury_value)
    }

    pub fn decode_account_binding_page(raw: &str) -> Result<AccountBindingPage, OrbitraError> {
        decode_page(raw, "AccountBindingPage", decode_account_binding_value)
    }

    pub fn decode_balance_page(raw: &str) -> Result<BalancePage, OrbitraError> {
        decode_page(raw, "BalancePage", decode_balance_value)
    }

    pub fn decode_policy_version_page(raw: &str) -> Result<PolicyVersionPage, OrbitraError> {
        decode_page(raw, "PolicyVersionPage", decode_policy_version_value)
    }

    pub fn decode_delegation_page(raw: &str) -> Result<DelegationPage, OrbitraError> {
        decode_page(raw, "DelegationPage", decode_delegation_value)
    }

    pub fn decode_intent_page(raw: &str) -> Result<IntentPage, OrbitraError> {
        decode_page(raw, "IntentPage", decode_intent_value)
    }

    pub fn decode_transition_page(raw: &str) -> Result<TransitionPage, OrbitraError> {
        decode_page(raw, "TransitionPage", decode_transition_value)
    }

    pub fn decode_ledger_entry_page(raw: &str) -> Result<LedgerEntryPage, OrbitraError> {
        decode_page(raw, "LedgerEntryPage", decode_ledger_entry_value)
    }

    pub fn decode_audit_event_page(raw: &str) -> Result<AuditEventPage, OrbitraError> {
        decode_page(raw, "AuditEventPage", decode_audit_event_value)
    }

    pub fn decode_agent_proposal_page(raw: &str) -> Result<AgentProposalPage, OrbitraError> {
        decode_page(raw, "AgentProposalPage", decode_agent_proposal_value)
    }

    fn push_field_str(out: &mut String, first: &mut bool, key: &str, val: &str) {
        if !*first {
            out.push(',');
        }
        *first = false;
        escape_string(key, out);
        out.push(':');
        escape_string(val, out);
    }

    fn push_field_bool(out: &mut String, first: &mut bool, key: &str, val: bool) {
        if !*first {
            out.push(',');
        }
        *first = false;
        escape_string(key, out);
        out.push(':');
        out.push_str(if val { "true" } else { "false" });
    }

    fn push_field_u32(out: &mut String, first: &mut bool, key: &str, val: u32) {
        if !*first {
            out.push(',');
        }
        *first = false;
        escape_string(key, out);
        out.push(':');
        out.push_str(&val.to_string());
    }

    fn push_field_str_list(out: &mut String, first: &mut bool, key: &str, vals: &[String]) {
        if !*first {
            out.push(',');
        }
        *first = false;
        escape_string(key, out);
        out.push_str(":[");
        for (i, s) in vals.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            escape_string(s, out);
        }
        out.push(']');
    }

    fn push_field_raw(out: &mut String, first: &mut bool, key: &str, raw_json: &str) {
        if !*first {
            out.push(',');
        }
        *first = false;
        escape_string(key, out);
        out.push(':');
        out.push_str(raw_json);
    }

    pub fn encode_challenge_request(v: &ChallengeRequest) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "orgId", &v.org_id);
        push_field_str(&mut out, &mut first, "wallet", &v.wallet);
        push_field_str(&mut out, &mut first, "kind", proof_kind_str(&v.kind));
        out.push('}');
        out
    }

    pub fn encode_verify(v: &Verify) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "challengeId", &v.challenge_id);
        push_field_str(&mut out, &mut first, "signature", &v.signature);
        out.push('}');
        out
    }

    pub fn encode_create_treasury(v: &CreateTreasury) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "name", &v.name);
        push_field_str_list(&mut out, &mut first, "admins", &v.admins);
        push_field_str_list(&mut out, &mut first, "operators", &v.operators);
        out.push('}');
        out
    }

    pub fn encode_bind(v: &Bind) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "address", &v.address);
        push_field_str(&mut out, &mut first, "network", network_id_str(&v.network));
        push_field_raw(&mut out, &mut first, "proof", &encode_verify(&v.proof));
        out.push('}');
        out
    }

    pub fn encode_rules(v: &Rules) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "start", &v.start);
        push_field_str(&mut out, &mut first, "end", &v.end);
        push_field_str(&mut out, &mut first, "asset", &v.asset);
        let routes: Vec<String> = v
            .routes
            .iter()
            .map(|r| route_id_str(r).to_owned())
            .collect();
        push_field_str_list(&mut out, &mut first, "routes", &routes);
        push_field_str_list(&mut out, &mut first, "beneficiaries", &v.beneficiaries);
        let actions: Vec<String> = v.actions.iter().map(|a| action_str(a).to_owned()).collect();
        push_field_str_list(&mut out, &mut first, "actions", &actions);
        push_field_str(&mut out, &mut first, "perIntent", &v.per_intent);
        push_field_str(&mut out, &mut first, "daily", &v.daily);
        push_field_str(&mut out, &mut first, "exposure", &v.exposure);
        push_field_str(&mut out, &mut first, "feeCap", &v.fee_cap);
        push_field_str(&mut out, &mut first, "nativeCap", &v.native_cap);
        push_field_str(&mut out, &mut first, "minimum", &v.minimum);
        push_field_u32(&mut out, &mut first, "threshold", v.threshold);
        push_field_str_list(&mut out, &mut first, "approvers", &v.approvers);
        out.push('}');
        out
    }

    pub fn encode_new_policy(v: &NewPolicy) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_raw(&mut out, &mut first, "rules", &encode_rules(&v.rules));
        out.push('}');
        out
    }

    pub fn encode_quote_request(v: &QuoteRequest) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "treasuryId", &v.treasury_id);
        push_field_str(&mut out, &mut first, "accountId", &v.account_id);
        push_field_str(&mut out, &mut first, "route", route_id_str(&v.route));
        push_field_str(&mut out, &mut first, "asset", &v.asset);
        push_field_str(&mut out, &mut first, "gross", &v.gross);
        push_field_str(&mut out, &mut first, "beneficiary", &v.beneficiary);
        push_field_str(&mut out, &mut first, "action", action_str(&v.action));
        out.push('}');
        out
    }

    pub fn encode_new_delegation(v: &NewDelegation) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "userId", &v.user_id);
        push_field_str(&mut out, &mut first, "route", route_id_str(&v.route));
        push_field_str(&mut out, &mut first, "asset", &v.asset);
        push_field_str(&mut out, &mut first, "cap", &v.cap);
        push_field_str(&mut out, &mut first, "expiresAt", &v.expires_at);
        out.push('}');
        out
    }

    pub fn encode_new_intent(v: &NewIntent) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "quoteId", &v.quote_id);
        push_field_str(&mut out, &mut first, "policyId", &v.policy_id);
        push_field_str(&mut out, &mut first, "nonce", &v.nonce);
        out.push('}');
        out
    }

    pub fn encode_approval_request(v: &ApprovalRequest) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "digest", &v.digest);
        push_field_bool(&mut out, &mut first, "approve", v.approve);
        out.push('}');
        out
    }

    pub fn encode_prepare(v: &Prepare) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "phase", phase_str(&v.phase));
        push_field_str(&mut out, &mut first, "digest", &v.digest);
        out.push('}');
        out
    }

    pub fn encode_submit(v: &Submit) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "preparationId", &v.preparation_id);
        push_field_str(&mut out, &mut first, "network", network_id_str(&v.network));
        push_field_str(&mut out, &mut first, "txHash", &v.tx_hash);
        out.push('}');
        out
    }

    pub fn encode_plan_request(v: &PlanRequest) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "delegationId", &v.delegation_id);
        push_field_str(&mut out, &mut first, "accountId", &v.account_id);
        push_field_str(&mut out, &mut first, "beneficiary", &v.beneficiary);
        push_field_str(&mut out, &mut first, "target", &v.target);
        out.push('}');
        out
    }

    pub fn encode_confirm(v: &Confirm) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "digest", &v.digest);
        out.push('}');
        out
    }

    pub fn encode_reason(v: &Reason) -> String {
        let mut out = String::from("{");
        let mut first = true;
        push_field_str(&mut out, &mut first, "reason", &v.reason);
        out.push('}');
        out
    }
}

/// Receipt-bundle verification. `verify_receipt` is offline: it proves bundle
/// integrity only and never establishes current finality. `recheck_receipt`
/// asks independent endpoints for the receipt fresh; any failure is UNKNOWN.
pub mod verify {
    use super::*;
    use crate::json::Value;

    pub const BUNDLE_VERSION: i64 = 1;
    pub const EVENTS_REQUIRED: [&str; 3] = ["SOURCE_TX", "DESTINATION_RECEIPT", "LEDGER_POST"];

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct CommitmentLeg {
        pub position: u32,
        pub beneficiary: String,
        pub payee_version_id: String,
        pub minimum: String,
    }

    /// Canonical terms of the approved action. Leg order is significant.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Commitment {
        pub obligation_id: String,
        pub revision: u32,
        pub quote_id: String,
        pub deadline: String,
        pub policy_digest: String,
        pub fee_ceiling: String,
        pub legs: Vec<CommitmentLeg>,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Bundle {
        pub receipt: Receipt,
        pub commitment: Commitment,
        pub commitment_digest: String,
        /// Finality recorded when the bundle was captured; never current.
        pub finality: Option<ReceiptLegFinality>,
        pub ledger_actual: String,
        pub events: Vec<String>,
        pub manifest_expires_at: String,
        pub bundle_digest: String,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Finding {
        pub code: &'static str,
        pub detail: String,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub enum CurrentFinality {
        /// Offline checks can never establish this; run `recheck_receipt`.
        NotEstablished,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct OfflineReport {
        pub findings: Vec<Finding>,
        pub current_finality: CurrentFinality,
    }

    impl OfflineReport {
        /// True means integrity checks passed; it does not mean completion.
        pub fn integrity_ok(&self) -> bool {
            self.findings.is_empty()
        }
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum RecheckOutcome {
        Confirmed,
        Pending,
        Conflict,
        Unknown,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct EndpointResult {
        pub endpoint: String,
        pub outcome: RecheckOutcome,
        pub code: &'static str,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct RecheckReport {
        pub outcome: RecheckOutcome,
        pub endpoints: Vec<EndpointResult>,
    }

    fn hex(bytes: &[u8]) -> String {
        let mut s = String::from("0x");
        for b in bytes {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }

    fn digest(domain: &str, fields: &[&str]) -> String {
        let mut pre = domain.as_bytes().to_vec();
        for f in fields {
            pre.push(0);
            pre.extend_from_slice(f.as_bytes());
        }
        hex(&sha256_bytes(&pre))
    }

    /// sha256 over `ORBITRA/ACTION_COMMITMENT/1` and the fields in fixed order.
    pub fn commitment_digest(c: &Commitment) -> String {
        let revision = c.revision.to_string();
        let count = c.legs.len().to_string();
        let positions: Vec<String> = c.legs.iter().map(|l| l.position.to_string()).collect();
        let mut f: Vec<&str> = vec![
            &c.obligation_id,
            &revision,
            &c.quote_id,
            &c.deadline,
            &c.policy_digest,
            &c.fee_ceiling,
            &count,
        ];
        for (l, p) in c.legs.iter().zip(&positions) {
            f.extend([p.as_str(), &l.beneficiary, &l.payee_version_id, &l.minimum]);
        }
        digest("ORBITRA/ACTION_COMMITMENT/1", &f)
    }

    /// sha256 over `ORBITRA/RECEIPT_BUNDLE/1` and every other bundle field.
    pub fn bundle_digest(b: &Bundle) -> String {
        let r = &b.receipt;
        let fin = b.finality.as_ref().map_or("", finality_str);
        let events = b.events.join(",");
        digest(
            "ORBITRA/RECEIPT_BUNDLE/1",
            &[
                &r.id,
                &r.org_id,
                &r.intent_id,
                &r.message_id,
                &r.tx_id,
                &r.asset,
                &r.actual,
                &r.fee,
                &r.beneficiary,
                &r.observed_at,
                &b.commitment_digest,
                fin,
                &b.ledger_actual,
                &events,
                &b.manifest_expires_at,
            ],
        )
    }

    fn finality_str(f: &ReceiptLegFinality) -> &'static str {
        match f {
            ReceiptLegFinality::Unknown => "UNKNOWN",
            ReceiptLegFinality::Provisional => "PROVISIONAL",
            ReceiptLegFinality::Final => "FINAL",
        }
    }

    fn bad(msg: &str) -> OrbitraError {
        OrbitraError::invalid_request(format!("Bundle: {msg}"))
    }

    fn take(o: &mut BTreeMap<String, Value>, k: &str) -> Result<Value, OrbitraError> {
        o.remove(k).ok_or_else(|| bad(&format!("missing {k}")))
    }

    fn s(v: Value, k: &str) -> Result<String, OrbitraError> {
        match v {
            Value::Str(x) if !x.contains('\0') => Ok(x),
            _ => Err(bad(&format!("{k} must be a string"))),
        }
    }

    fn n(v: Value, k: &str) -> Result<u32, OrbitraError> {
        match v {
            Value::Int(x) => u32::try_from(x).map_err(|_| bad(&format!("{k} out of range"))),
            _ => Err(bad(&format!("{k} must be an integer"))),
        }
    }

    fn obj(v: Value, k: &str) -> Result<BTreeMap<String, Value>, OrbitraError> {
        match v {
            Value::Object(m) => Ok(m),
            _ => Err(bad(&format!("{k} must be an object"))),
        }
    }

    fn done(o: BTreeMap<String, Value>, k: &str) -> Result<(), OrbitraError> {
        match o.into_keys().next() {
            Some(extra) => Err(bad(&format!("unknown field {k}.{extra}"))),
            None => Ok(()),
        }
    }

    /// Strict parse: unknown or missing fields and wrong versions are errors.
    /// A missing `finality` is allowed and reported by `verify_receipt`.
    pub fn parse_bundle(raw: &str) -> Result<Bundle, OrbitraError> {
        let mut o = obj(json::parse(raw)?, "bundle")?;
        if take(&mut o, "version")? != Value::Int(BUNDLE_VERSION) {
            return Err(bad("unsupported version"));
        }
        let mut r = obj(take(&mut o, "receipt")?, "receipt")?;
        let receipt = Receipt {
            id: s(take(&mut r, "id")?, "id")?,
            org_id: s(take(&mut r, "orgId")?, "orgId")?,
            intent_id: s(take(&mut r, "intentId")?, "intentId")?,
            message_id: s(take(&mut r, "messageId")?, "messageId")?,
            tx_id: s(take(&mut r, "txId")?, "txId")?,
            asset: s(take(&mut r, "asset")?, "asset")?,
            actual: s(take(&mut r, "actual")?, "actual")?,
            fee: s(take(&mut r, "fee")?, "fee")?,
            beneficiary: s(take(&mut r, "beneficiary")?, "beneficiary")?,
            observed_at: s(take(&mut r, "observedAt")?, "observedAt")?,
        };
        done(r, "receipt")?;
        let mut c = obj(take(&mut o, "commitment")?, "commitment")?;
        let obligation_id = s(take(&mut c, "obligationId")?, "obligationId")?;
        let revision = n(take(&mut c, "revision")?, "revision")?;
        let quote_id = s(take(&mut c, "quoteId")?, "quoteId")?;
        let deadline = s(take(&mut c, "deadline")?, "deadline")?;
        let policy_digest = s(take(&mut c, "policyDigest")?, "policyDigest")?;
        let fee_ceiling = s(take(&mut c, "feeCeiling")?, "feeCeiling")?;
        let mut legs = Vec::new();
        let Value::Array(raw_legs) = take(&mut c, "legs")? else {
            return Err(bad("legs must be an array"));
        };
        for lv in raw_legs {
            let mut l = obj(lv, "leg")?;
            let leg = CommitmentLeg {
                position: n(take(&mut l, "position")?, "position")?,
                beneficiary: s(take(&mut l, "beneficiary")?, "beneficiary")?,
                payee_version_id: s(take(&mut l, "payeeVersionId")?, "payeeVersionId")?,
                minimum: s(take(&mut l, "minimum")?, "minimum")?,
            };
            done(l, "leg")?;
            legs.push(leg);
        }
        done(c, "commitment")?;
        let commitment = Commitment {
            obligation_id,
            revision,
            quote_id,
            deadline,
            policy_digest,
            fee_ceiling,
            legs,
        };
        let finality = match o.remove("finality") {
            None | Some(Value::Null) => None,
            Some(Value::Str(f)) => Some(match f.as_str() {
                "UNKNOWN" => ReceiptLegFinality::Unknown,
                "PROVISIONAL" => ReceiptLegFinality::Provisional,
                "FINAL" => ReceiptLegFinality::Final,
                _ => return Err(bad("unknown finality")),
            }),
            Some(_) => return Err(bad("finality must be a string")),
        };
        let mut events = Vec::new();
        let Value::Array(ev) = take(&mut o, "events")? else {
            return Err(bad("events must be an array"));
        };
        for e in ev {
            events.push(s(e, "events")?);
        }
        let b = Bundle {
            receipt,
            commitment,
            commitment_digest: s(take(&mut o, "commitmentDigest")?, "commitmentDigest")?,
            finality,
            ledger_actual: s(take(&mut o, "ledgerActual")?, "ledgerActual")?,
            events,
            manifest_expires_at: s(take(&mut o, "manifestExpiresAt")?, "manifestExpiresAt")?,
            bundle_digest: s(take(&mut o, "bundleDigest")?, "bundleDigest")?,
        };
        done(o, "bundle")?;
        Ok(b)
    }

    fn amount(v: &str) -> Option<u128> {
        if v.is_empty() || !v.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        v.parse().ok()
    }

    fn find(out: &mut Vec<Finding>, code: &'static str, detail: impl Into<String>) {
        out.push(Finding {
            code,
            detail: detail.into(),
        });
    }

    /// Offline integrity check. `now` is an RFC 3339 UTC timestamp supplied by
    /// the caller (same `...Z` format as the bundle). Never reads the network.
    pub fn verify_receipt(b: &Bundle, now: &str) -> OfflineReport {
        let mut f = Vec::new();
        if commitment_digest(&b.commitment) != b.commitment_digest {
            find(
                &mut f,
                "COMMITMENT_MISMATCH",
                "commitment fields do not hash to commitmentDigest",
            );
        }
        if bundle_digest(b) != b.bundle_digest {
            find(
                &mut f,
                "BUNDLE_DIGEST_MISMATCH",
                "bundle fields do not hash to bundleDigest",
            );
        }
        for (i, l) in b.commitment.legs.iter().enumerate() {
            if l.position as usize != i {
                find(
                    &mut f,
                    "LEG_ORDER_INVALID",
                    format!("leg {i} has position {}", l.position),
                );
            }
        }
        for want in EVENTS_REQUIRED {
            if !b.events.iter().any(|e| e == want) {
                find(&mut f, "EVENT_MISSING", want);
            }
        }
        let actual = amount(&b.receipt.actual);
        match (actual, amount(&b.ledger_actual)) {
            (Some(a), Some(l)) if a == l => {}
            (Some(_), Some(_)) => find(
                &mut f,
                "LEDGER_CONFLICT",
                "ledgerActual differs from receipt.actual",
            ),
            _ => find(
                &mut f,
                "AMOUNT_INVALID",
                "receipt.actual or ledgerActual is not a decimal integer",
            ),
        }
        match b
            .commitment
            .legs
            .iter()
            .find(|l| l.beneficiary == b.receipt.beneficiary)
        {
            None => find(
                &mut f,
                "RECIPIENT_NOT_COMMITTED",
                "receipt.beneficiary is not a committed leg",
            ),
            Some(l) => {
                if let (Some(a), Some(m)) = (actual, amount(&l.minimum)) {
                    if a < m {
                        find(
                            &mut f,
                            "AMOUNT_BELOW_MINIMUM",
                            "receipt.actual is below the committed minimum",
                        );
                    }
                }
            }
        }
        if b.manifest_expires_at.as_str() <= now {
            find(
                &mut f,
                "MANIFEST_STALE",
                "manifestExpiresAt is not after now",
            );
        }
        match b.finality {
            None => find(&mut f, "FINALITY_MISSING", "bundle records no finality"),
            Some(ReceiptLegFinality::Final) => {}
            Some(_) => find(
                &mut f,
                "FINALITY_NOT_FINAL",
                "recorded finality is not FINAL",
            ),
        }
        OfflineReport {
            findings: f,
            current_finality: CurrentFinality::NotEstablished,
        }
    }

    fn same(a: &Receipt, b: &Receipt) -> bool {
        // observed_at differs per observer and is not financial evidence.
        a.id == b.id
            && a.org_id == b.org_id
            && a.intent_id == b.intent_id
            && a.message_id == b.message_id
            && a.tx_id == b.tx_id
            && a.asset == b.asset
            && a.actual == b.actual
            && a.fee == b.fee
            && a.beneficiary == b.beneficiary
    }

    /// Fresh network verification. Only an equal FINALIZED receipt from every
    /// endpoint yields `Confirmed`; errors and timeouts are `Unknown`, never
    /// failure. An empty endpoint list, or a bundle without recorded FINAL
    /// finality, is `Unknown` unless an endpoint conflicts.
    pub fn recheck_receipt<T: Transport>(
        b: &Bundle,
        endpoints: &[String],
        transport: &T,
    ) -> RecheckReport {
        let mut results = Vec::new();
        for ep in endpoints {
            let (outcome, code) = match Client::new(ep.clone(), transport) {
                Err(_) => (RecheckOutcome::Unknown, "ENDPOINT_INVALID"),
                Ok(c) => match c.receipt(IntentRequest {
                    intent_id: b.receipt.intent_id.clone(),
                }) {
                    Err(_) => (RecheckOutcome::Unknown, "RPC_UNAVAILABLE"),
                    Ok(r) => match r.body {
                        ReceiptOutcome::Pending(_) => (RecheckOutcome::Pending, "RECEIPT_PENDING"),
                        ReceiptOutcome::Finalized(fresh) if same(&fresh, &b.receipt) => {
                            (RecheckOutcome::Confirmed, "RECEIPT_CONFIRMED")
                        }
                        ReceiptOutcome::Finalized(_) => {
                            (RecheckOutcome::Conflict, "RECEIPT_CONFLICT")
                        }
                    },
                },
            };
            results.push(EndpointResult {
                endpoint: ep.clone(),
                outcome,
                code,
            });
        }
        let has = |o| results.iter().any(|r| r.outcome == o);
        let outcome = if results.is_empty()
            || (b.finality != Some(ReceiptLegFinality::Final) && !has(RecheckOutcome::Conflict))
        {
            RecheckOutcome::Unknown
        } else if has(RecheckOutcome::Conflict) {
            RecheckOutcome::Conflict
        } else if results
            .iter()
            .all(|r| r.outcome == RecheckOutcome::Confirmed)
        {
            RecheckOutcome::Confirmed
        } else if has(RecheckOutcome::Unknown) {
            RecheckOutcome::Unknown
        } else {
            RecheckOutcome::Pending
        };
        RecheckReport {
            outcome,
            endpoints: results,
        }
    }

    fn sha256_bytes(data: &[u8]) -> [u8; 32] {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut state: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ];
        let bit_len = (data.len() as u64).wrapping_mul(8);
        let mut buf = data.to_vec();
        buf.push(0x80);
        while (buf.len() % 64) != 56 {
            buf.push(0);
        }
        buf.extend_from_slice(&bit_len.to_be_bytes());

        for chunk in buf.as_chunks::<64>().0 {
            let mut w = [0u32; 64];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([
                    chunk[i * 4],
                    chunk[i * 4 + 1],
                    chunk[i * 4 + 2],
                    chunk[i * 4 + 3],
                ]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
            for (&wi, &ki) in w.iter().zip(K.iter()) {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let temp1 = h
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(ki)
                    .wrapping_add(wi);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let temp2 = s0.wrapping_add(maj);

                h = g;
                g = f;
                f = e;
                e = d.wrapping_add(temp1);
                d = c;
                c = b;
                b = a;
                a = temp1.wrapping_add(temp2);
            }
            state[0] = state[0].wrapping_add(a);
            state[1] = state[1].wrapping_add(b);
            state[2] = state[2].wrapping_add(c);
            state[3] = state[3].wrapping_add(d);
            state[4] = state[4].wrapping_add(e);
            state[5] = state[5].wrapping_add(f);
            state[6] = state[6].wrapping_add(g);
            state[7] = state[7].wrapping_add(h);
        }

        let mut out = [0u8; 32];
        for (i, word) in state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const UUID: &str = "00000000-0000-4000-8000-000000000001";
    const IDEMPOTENCY: &str = "00000000-0000-4000-8000-000000000002";
    const CSRF: &str = "0x0000000000000000000000000000000000000000000000000000000000000003";
    const DIGEST: &str = "0x0000000000000000000000000000000000000000000000000000000000000001";
    const STELLAR_WALLET: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
    const STELLAR_OP: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";
    const SEPOLIA_BEN: &str = "0x1212121212121212121212121212121212121212";
    const STELLAR_USDC: &str =
        "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";

    thread_local! {
        static RECORDED_SLEEPS: RefCell<Vec<Duration>> = const { RefCell::new(Vec::new()) };
    }

    fn record_sleep(d: Duration) {
        RECORDED_SLEEPS.with(|s| s.borrow_mut().push(d));
    }

    struct MockTransport<'a> {
        handler: Box<dyn Fn(HttpRequest) -> Result<HttpResponse, OrbitraError> + 'a>,
    }

    impl<'a> Transport for MockTransport<'a> {
        fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError> {
            (self.handler)(request)
        }
    }

    fn fixture_root() -> BTreeMap<String, json::Value> {
        let raw = include_str!("../../../spec/fixtures/http.json");
        match json::parse(raw).expect("valid http.json") {
            json::Value::Object(m) => m,
            _ => panic!("expected root object in http.json"),
        }
    }

    fn fixture_field<'a>(obj: &'a BTreeMap<String, json::Value>, key: &str) -> &'a json::Value {
        obj.get(key).expect("missing fixture key")
    }

    fn assert_fixture_request_and_return(
        op: &str,
        req: HttpRequest,
        root: &BTreeMap<String, json::Value>,
    ) -> HttpResponse {
        let fx = match fixture_field(root, op) {
            json::Value::Object(m) => m,
            _ => panic!("expected object for op {op}"),
        };
        let expected_method = match fixture_field(fx, "method") {
            json::Value::Str(s) => s.as_str(),
            _ => panic!("expected method string"),
        };
        assert_eq!(req.method.as_str(), expected_method, "op {op} method");

        let expected_path = match fixture_field(fx, "path") {
            json::Value::Str(s) => s.as_str(),
            _ => panic!("expected path string"),
        };
        let actual_path = req
            .url
            .strip_prefix("https://orbitra.example")
            .expect("same-origin url");
        assert_eq!(actual_path, expected_path, "op {op} path");

        if let json::Value::Object(exp_headers) = fixture_field(fx, "headers") {
            for (k, v) in exp_headers {
                if let json::Value::Str(exp_v) = v {
                    assert_eq!(req.headers.get(k), Some(exp_v), "op {op} header {k}");
                }
            }
        }

        if let Some(json::Value::Object(exp_body)) = fx.get("body") {
            if !exp_body.is_empty() {
                let raw_body = req.body.as_deref().expect("expected request body");
                let parsed_body = json::parse(raw_body).expect("valid encoded body json");
                assert_eq!(
                    parsed_body,
                    json::Value::Object(exp_body.clone()),
                    "op {op} body"
                );
            }
        }

        let status = match fixture_field(fx, "status") {
            json::Value::Int(n) => *n as u16,
            _ => panic!("expected status int"),
        };
        let resp_json = encode_json_value(fixture_field(fx, "response"));
        HttpResponse {
            status,
            headers: BTreeMap::new(),
            body: resp_json,
        }
    }

    fn encode_json_value(v: &json::Value) -> String {
        match v {
            json::Value::Null => "null".to_owned(),
            json::Value::Bool(b) => if *b { "true" } else { "false" }.to_owned(),
            json::Value::Int(n) => n.to_string(),
            json::Value::Str(s) => {
                let mut out = String::new();
                json::escape_string(s, &mut out);
                out
            }
            json::Value::Array(items) => {
                let parts: Vec<String> = items.iter().map(encode_json_value).collect();
                format!("[{}]", parts.join(","))
            }
            json::Value::Object(map) => {
                let parts: Vec<String> = map
                    .iter()
                    .map(|(k, val)| {
                        let mut ks = String::new();
                        json::escape_string(k, &mut ks);
                        format!("{ks}:{}", encode_json_value(val))
                    })
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
        }
    }

    fn headers() -> MutationHeaders {
        MutationHeaders {
            idempotency_key: Some(IDEMPOTENCY.to_owned()),
            csrf: Some(CSRF.to_owned()),
        }
    }

    fn fixture_rules() -> Rules {
        Rules {
            start: "2026-12-18T12:00:00Z".to_owned(),
            end: "2026-12-19T12:00:00Z".to_owned(),
            asset: STELLAR_USDC.to_owned(),
            routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
            beneficiaries: vec![SEPOLIA_BEN.to_owned()],
            actions: vec![Action::ReferenceDeposit],
            per_intent: "30000000".to_owned(),
            daily: "40000000".to_owned(),
            exposure: "60000000".to_owned(),
            fee_cap: "100000".to_owned(),
            native_cap: "5000000".to_owned(),
            minimum: "990000".to_owned(),
            threshold: 1,
            approvers: vec![STELLAR_WALLET.to_owned()],
        }
    }

    fn fixture_quote_req() -> QuoteRequest {
        QuoteRequest {
            treasury_id: UUID.to_owned(),
            account_id: UUID.to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC.to_owned(),
            gross: "10000000".to_owned(),
            beneficiary: SEPOLIA_BEN.to_owned(),
            action: Action::ReferenceDeposit,
        }
    }

    #[test]
    fn foundation_reports_unavailable() {
        assert_eq!(
            orbitra_rail_common::DomainError::Unavailable.code(),
            "DEPENDENCY_UNAVAILABLE"
        );
        assert!(foundation_status().is_err());
    }

    #[test]
    fn contract_errors_match_contract_enum() {
        let src = include_str!("../../../contracts/stellar/treasury-policy/src/storage.rs");
        let body = src.split("pub enum ContractError {").nth(1).expect("enum");
        let want: Vec<(u32, &str)> = body
            .split('}')
            .next()
            .expect("enum body")
            .split(',')
            .filter_map(|l| l.trim().split_once(" = "))
            .map(|(name, code)| (code.parse().expect("code"), name))
            .collect();
        let got: Vec<(u32, &str)> = (0..=100)
            .filter_map(|c| contract_error(c).map(|(name, _)| (c, name)))
            .collect();
        assert_eq!(got.len(), 18);
        assert_eq!(got, want);
        assert_eq!(contract_error(17), Some(("Leg", ErrorCode::InvalidRequest)));
        assert_eq!(contract_error(18), Some(("Quote", ErrorCode::StaleQuote)));
    }

    #[test]
    fn incidents_decode_optional_next_and_reject_unknown_field() {
        let ok = r#"{"items":[{"id":"a","orgId":"o","treasuryId":"t","code":"c","evidenceId":"e","openedAt":"t","closed":true}],"asOf":"t"}"#;
        let p = json::decode_incident_page(ok).expect("decodes");
        assert!(p.items[0].closed);
        assert_eq!(p.next, None);
        assert!(json::decode_incident_page(&ok.replace("closed", "bogus")).is_err());
        assert!(json::decode_incident_page(&ok.replace(r#","asOf":"t""#, "")).is_err());
    }

    #[test]
    fn url_security_enforces_same_origin_https_and_loopback() {
        let noop = MockTransport {
            handler: Box::new(|_| Err(OrbitraError::unavailable("offline"))),
        };
        assert!(Client::new("http://example.com", &noop).is_err());
        assert!(Client::new("ftp://localhost:8080", &noop).is_err());
        assert!(Client::new("https://user:pass@orbitra.example", &noop).is_err());
        assert!(Client::new("https://orbitra.example?x=1", &noop).is_err());

        assert!(Client::new("http://localhost:8087", &noop).is_ok());
        assert!(Client::new("http://127.0.0.1:8087", &noop).is_ok());
        assert!(Client::new("http://[::1]:8087", &noop).is_ok());

        let c = Client::new("https://api.orbitra.example", &noop).expect("https valid");
        assert!(c.with_origin("https://app.orbitra.example").is_err());

        let c2 = Client::new("https://orbitra.example", &noop)
            .expect("https valid")
            .with_origin("https://orbitra.example")
            .expect("same origin passes");
        let err = c2
            .treasury(TreasuryRequest {
                treasury_id: "../admin".to_owned(),
            })
            .expect_err("path traversal must fail");
        assert_eq!(err.error.code, ErrorCode::InvalidRequest);
    }

    #[test]
    fn http_fixture_conformance_all_48_h_operations() {
        let root = fixture_root();
        // Fixture keys must be exactly the spec's operationIds (no hard-coded count).
        let spec_ops: std::collections::BTreeSet<&str> = include_str!("../../../spec/openapi.yaml")
            .lines()
            .filter_map(|l| l.trim().strip_prefix("operationId: "))
            .collect();
        let fx_ops: std::collections::BTreeSet<&str> = root.keys().map(String::as_str).collect();
        assert_eq!(fx_ops, spec_ops);
        let current_op = RefCell::new(String::new());
        let transport = MockTransport {
            handler: Box::new(|req| {
                let op = current_op.borrow().clone();
                Ok(assert_fixture_request_and_return(&op, req, &root))
            }),
        };
        let client = Client::new("https://orbitra.example", &transport).expect("valid client");

        let mut tested = 0usize;
        let covered = RefCell::new(std::collections::BTreeSet::<String>::new());
        macro_rules! check_op {
            ($name:literal, $call:expr) => {{
                assert!(
                    covered.borrow_mut().insert($name.to_owned()),
                    "duplicate {}",
                    $name
                );
                *current_op.borrow_mut() = $name.to_owned();
                let res = $call.expect(concat!("fixture failed for ", $name));
                let expected_status = match fixture_field(
                    match fixture_field(&root, $name) {
                        json::Value::Object(m) => m,
                        _ => unreachable!(),
                    },
                    "status",
                ) {
                    json::Value::Int(n) => *n as u16,
                    _ => unreachable!(),
                };
                assert_eq!(
                    res.status(),
                    expected_status,
                    "status mismatch on {}",
                    $name
                );
                tested += 1;
            }};
        }

        check_op!("health", client.health());
        check_op!("ready", client.ready());
        check_op!("capabilities", client.capabilities());
        check_op!("networks", client.networks(PageQuery::default()));
        check_op!("assets", client.assets(PageQuery::default()));
        check_op!("routes", client.routes(PageQuery::default()));
        check_op!(
            "challenge",
            client.challenge(ChallengeRequest {
                org_id: UUID.to_owned(),
                wallet: STELLAR_WALLET.to_owned(),
                kind: ProofKind::Sep10,
            })
        );
        check_op!(
            "verify",
            client.verify(Verify {
                challenge_id: UUID.to_owned(),
                signature: "Zml4dHVyZQ==".to_owned(),
            })
        );
        check_op!(
            "logout",
            client.logout(LogoutRequest { headers: headers() })
        );
        check_op!("me", client.me());
        check_op!("treasuries", client.treasuries(PageQuery::default()));
        check_op!(
            "createTreasury",
            client.create_treasury(CreateTreasuryRequest {
                headers: headers(),
                body: CreateTreasury {
                    name: "Fixture".to_owned(),
                    admins: vec![STELLAR_WALLET.to_owned()],
                    operators: vec![STELLAR_OP.to_owned()],
                },
            })
        );
        check_op!(
            "treasury",
            client.treasury(TreasuryRequest {
                treasury_id: UUID.to_owned(),
            })
        );
        check_op!(
            "accounts",
            client.accounts(TreasuryPageRequest {
                treasury_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "linkAccount",
            client.link_account(LinkAccountRequest {
                treasury_id: UUID.to_owned(),
                headers: headers(),
                body: Bind {
                    address: STELLAR_WALLET.to_owned(),
                    network: NetworkId::StellarTestnet,
                    proof: Verify {
                        challenge_id: UUID.to_owned(),
                        signature: "Zml4dHVyZQ==".to_owned(),
                    },
                },
            })
        );
        check_op!(
            "balances",
            client.balances(TreasuryPageRequest {
                treasury_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "policies",
            client.policies(TreasuryPageRequest {
                treasury_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "createPolicy",
            client.create_policy(CreatePolicyRequest {
                treasury_id: UUID.to_owned(),
                headers: headers(),
                body: NewPolicy {
                    rules: fixture_rules(),
                },
            })
        );
        check_op!(
            "policy",
            client.policy(PolicyRequest {
                treasury_id: UUID.to_owned(),
                policy_id: UUID.to_owned(),
            })
        );
        check_op!(
            "simulate",
            client.simulate(SimulateRequest {
                treasury_id: UUID.to_owned(),
                policy_id: UUID.to_owned(),
                body: fixture_quote_req(),
            })
        );
        check_op!(
            "activate",
            client.activate(PolicyConfirmRequest {
                treasury_id: UUID.to_owned(),
                policy_id: UUID.to_owned(),
                headers: headers(),
                body: Confirm {
                    digest: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "revokePolicy",
            client.revoke_policy(PolicyConfirmRequest {
                treasury_id: UUID.to_owned(),
                policy_id: UUID.to_owned(),
                headers: headers(),
                body: Confirm {
                    digest: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "delegations",
            client.delegations(TreasuryPageRequest {
                treasury_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "delegate",
            client.delegate(DelegateRequest {
                treasury_id: UUID.to_owned(),
                headers: headers(),
                body: NewDelegation {
                    user_id: UUID.to_owned(),
                    route: RouteId::CctpStellarSepoliaUsdcV1,
                    asset: STELLAR_USDC.to_owned(),
                    cap: "10000000".to_owned(),
                    expires_at: "2026-12-18T12:02:00Z".to_owned(),
                },
            })
        );
        check_op!(
            "revokeDelegation",
            client.revoke_delegation(RevokeDelegationRequest {
                treasury_id: UUID.to_owned(),
                delegation_id: UUID.to_owned(),
                headers: headers(),
                body: Confirm {
                    digest: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "quote",
            client.quote(RequestQuote {
                headers: headers(),
                body: fixture_quote_req(),
            })
        );
        check_op!(
            "intents",
            client.intents(IntentsRequest {
                treasury_id: UUID.to_owned(),
                query: IntentsQuery::default(),
            })
        );
        check_op!(
            "createIntent",
            client.create_intent(CreateIntentRequest {
                treasury_id: UUID.to_owned(),
                headers: headers(),
                body: NewIntent {
                    quote_id: UUID.to_owned(),
                    policy_id: UUID.to_owned(),
                    nonce: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "intent",
            client.intent(IntentRequest {
                intent_id: UUID.to_owned(),
            })
        );
        check_op!(
            "timeline",
            client.timeline(IntentPageRequest {
                intent_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "evaluate",
            client.evaluate(IntentConfirmRequest {
                intent_id: UUID.to_owned(),
                headers: headers(),
                body: Confirm {
                    digest: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "approve",
            client.approve(ApproveRequest {
                intent_id: UUID.to_owned(),
                headers: headers(),
                body: ApprovalRequest {
                    digest: DIGEST.to_owned(),
                    approve: true,
                },
            })
        );
        check_op!(
            "prepare",
            client.prepare(PrepareRequest {
                intent_id: UUID.to_owned(),
                headers: headers(),
                body: Prepare {
                    phase: Phase::Reserve,
                    digest: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "submit",
            client.submit(SubmitRequest {
                intent_id: UUID.to_owned(),
                headers: headers(),
                body: Submit {
                    preparation_id: UUID.to_owned(),
                    network: NetworkId::StellarTestnet,
                    tx_hash: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "cancel",
            client.cancel(CancelRequest {
                intent_id: UUID.to_owned(),
                headers: headers(),
                body: Reason {
                    reason: "Fixture".to_owned(),
                },
            })
        );
        check_op!(
            "receipt",
            client.receipt(IntentRequest {
                intent_id: UUID.to_owned(),
            })
        );
        check_op!(
            "recovery",
            client.recovery(IntentRequest {
                intent_id: UUID.to_owned(),
            })
        );
        check_op!(
            "retry",
            client.retry(IntentConfirmRequest {
                intent_id: UUID.to_owned(),
                headers: headers(),
                body: Confirm {
                    digest: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "reclaim",
            client.reclaim(IntentConfirmRequest {
                intent_id: UUID.to_owned(),
                headers: headers(),
                body: Confirm {
                    digest: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "ledger",
            client.ledger(TreasuryPageRequest {
                treasury_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "audit",
            client.audit(TreasuryPageRequest {
                treasury_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "incidents",
            client.incidents(TreasuryPageRequest {
                treasury_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "reports",
            client.reports(TreasuryPageRequest {
                treasury_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "proposals",
            client.proposals(TreasuryPageRequest {
                treasury_id: UUID.to_owned(),
                query: PageQuery::default(),
            })
        );
        check_op!(
            "propose",
            client.propose(ProposeRequest {
                treasury_id: UUID.to_owned(),
                headers: headers(),
                body: PlanRequest {
                    delegation_id: UUID.to_owned(),
                    account_id: UUID.to_owned(),
                    beneficiary: SEPOLIA_BEN.to_owned(),
                    target: "10000000".to_owned(),
                },
            })
        );
        check_op!(
            "pause",
            client.pause(TreasuryConfirmRequest {
                treasury_id: UUID.to_owned(),
                headers: headers(),
                body: Confirm {
                    digest: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "resume",
            client.resume(TreasuryConfirmRequest {
                treasury_id: UUID.to_owned(),
                headers: headers(),
                body: Confirm {
                    digest: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "unlink",
            client.unlink(UnlinkRequest {
                treasury_id: UUID.to_owned(),
                account_id: UUID.to_owned(),
                headers: headers(),
                body: Reason {
                    reason: "Fixture".to_owned(),
                },
            })
        );
        check_op!(
            "recordTransaction",
            client.record_transaction(RecordTransactionRequest {
                preparation_id: UUID.to_owned(),
                headers: headers(),
                body: Submit {
                    preparation_id: UUID.to_owned(),
                    network: NetworkId::StellarTestnet,
                    tx_hash: DIGEST.to_owned(),
                },
            })
        );

        check_op!(
            "createPlan",
            client.create_plan(CreatePlanRequest {
                treasury_id: UUID.to_owned(),
                invoice_id: UUID.to_owned(),
                headers: headers(),
                body: CreatePlanInput {
                    revision: 1,
                    quote_id: UUID.to_owned(),
                    legs: vec![Leg {
                        position: 1,
                        beneficiary: STELLAR_WALLET.to_owned(),
                        payee_version_id: UUID.to_owned(),
                        minimum: "1000000".to_owned(),
                        fixed: Some("1000000".to_owned()),
                        bps: None,
                    }],
                    policy_id: UUID.to_owned(),
                    deadline: "2026-12-18T12:00:00Z".to_owned(),
                },
            })
        );
        check_op!(
            "bindPlan",
            client.bind_plan(BindPlanRequest {
                treasury_id: UUID.to_owned(),
                plan_id: UUID.to_owned(),
                headers: headers(),
                body: BindPlanInput {
                    revision: 1,
                    digest: DIGEST.to_owned(),
                    nonce: DIGEST.to_owned(),
                },
            })
        );
        check_op!(
            "reserveAllocation",
            client.reserve_allocation(ReserveAllocationRequest {
                treasury_id: UUID.to_owned(),
                invoice_id: UUID.to_owned(),
                headers: headers(),
                body: ReserveAllocationInput {
                    payee_id: UUID.to_owned(),
                    leg_id: DIGEST.to_owned(),
                    fact_id: DIGEST.to_owned(),
                    amount: "1000000".to_owned(),
                },
            })
        );
        check_op!(
            "checkAllocationDispatchable",
            client.check_allocation_dispatchable(CheckAllocationDispatchableRequest {
                treasury_id: UUID.to_owned(),
                allocation_id: UUID.to_owned(),
                headers: headers(),
            })
        );

        // Every op the SDK exercises is a real spec op; count is derived from the calls made.
        let covered = covered.borrow();
        assert_eq!(tested, covered.len());
        assert!(covered.iter().all(|n| spec_ops.contains(n.as_str())));
    }

    #[test]
    fn get_retries_up_to_two_with_retry_after_and_never_retries_mutations() {
        RECORDED_SLEEPS.with(|s| s.borrow_mut().clear());
        let get_attempts = RefCell::new(0u32);
        let get_transport = MockTransport {
            handler: Box::new(|_| {
                let mut count = get_attempts.borrow_mut();
                *count += 1;
                if *count <= 2 {
                    let mut h = BTreeMap::new();
                    h.insert("Retry-After".to_owned(), "1".to_owned());
                    Ok(HttpResponse {
                        status: 429,
                        headers: h,
                        body: format!(
                            "{{\"code\":\"RATE_LIMITED\",\"message\":\"Too many requests.\",\"nextStep\":\"Wait for Retry-After.\",\"retryable\":true,\"traceId\":\"{UUID}\"}}"
                        ),
                    })
                } else {
                    Ok(HttpResponse {
                        status: 200,
                        headers: BTreeMap::new(),
                        body: "{\"status\":\"OK\",\"checkedAt\":\"2026-12-18T12:00:00Z\"}"
                            .to_owned(),
                    })
                }
            }),
        };
        let client = Client::new("http://127.0.0.1:8087", &get_transport)
            .expect("loopback valid")
            .with_sleeper(record_sleep);
        let res = client.health().expect("3rd attempt succeeds");
        assert_eq!(res.status(), 200);
        assert_eq!(*get_attempts.borrow(), 3);
        RECORDED_SLEEPS.with(|s| {
            let sleeps = s.borrow();
            assert_eq!(sleeps.len(), 2);
            assert!(sleeps[0] >= Duration::from_secs(1));
            assert!(sleeps[1] >= Duration::from_secs(1));
        });

        let post_attempts = RefCell::new(0u32);
        let post_transport = MockTransport {
            handler: Box::new(|req| {
                *post_attempts.borrow_mut() += 1;
                assert!(req.headers.contains_key("Idempotency-Key"));
                assert_eq!(
                    req.headers.get("X-Orbitra-CSRF").map(String::as_str),
                    Some(CSRF)
                );
                Ok(HttpResponse {
                    status: 503,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"code\":\"DEPENDENCY_UNAVAILABLE\",\"message\":\"Down\",\"nextStep\":\"Wait\",\"retryable\":true,\"traceId\":\"{UUID}\"}}"
                    ),
                })
            }),
        };
        let mut_client = Client::new("http://127.0.0.1:8087", &post_transport)
            .expect("loopback valid")
            .with_csrf(CSRF)
            .with_sleeper(record_sleep);
        let err = mut_client
            .submit(SubmitRequest {
                intent_id: UUID.to_owned(),
                headers: MutationHeaders::default(),
                body: Submit {
                    preparation_id: UUID.to_owned(),
                    network: NetworkId::StellarTestnet,
                    tx_hash: DIGEST.to_owned(),
                },
            })
            .expect_err("503 on submit must fail without retry");
        assert_eq!(*post_attempts.borrow(), 1);
        assert_eq!(err.status, 503);
        assert_eq!(err.error.code, ErrorCode::DependencyUnavailable);
    }

    #[test]
    fn preserves_http_status_for_degraded_ready_and_pending_receipt() {
        let transport = MockTransport {
            handler: Box::new(|req| {
                if req.url.ends_with("/readyz") {
                    Ok(HttpResponse {
                        status: 503,
                        headers: BTreeMap::new(),
                        body: "{\"status\":\"DEGRADED\",\"checkedAt\":\"2026-12-18T12:00:00Z\"}"
                            .to_owned(),
                    })
                } else {
                    Ok(HttpResponse {
                        status: 202,
                        headers: BTreeMap::new(),
                        body: format!("{{\"id\":\"{UUID}\",\"accepted\":true}}"),
                    })
                }
            }),
        };
        let client = Client::new("http://[::1]:8087", &transport).expect("ipv6 loopback valid");
        let ready_res = client.ready().expect("503 HealthResponse must decode");
        assert_eq!(ready_res.status(), 503);
        assert_eq!(ready_res.body.status, Health::Degraded);

        let receipt_res = client
            .receipt(IntentRequest {
                intent_id: UUID.to_owned(),
            })
            .expect("202 Ack must decode");
        assert_eq!(receipt_res.status(), 202);
        assert_eq!(
            receipt_res.body,
            ReceiptOutcome::Pending(Ack {
                id: UUID.to_owned(),
                accepted: true,
            })
        );

        let query_transport = MockTransport {
            handler: Box::new(|req| {
                assert_eq!(
                    req.url,
                    format!(
                        "http://[::1]:8087/api/v1/treasuries/{UUID}/intents?cursor=cur%201&limit=10&status=DRAFT"
                    )
                );
                Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: "{\"items\":[],\"next\":\"END\"}".to_owned(),
                })
            }),
        };
        let q_client =
            Client::new("http://[::1]:8087", &query_transport).expect("ipv6 loopback valid");
        let page = q_client
            .intents(IntentsRequest {
                treasury_id: UUID.to_owned(),
                query: IntentsQuery {
                    cursor: Some("cur 1".to_owned()),
                    limit: Some(10),
                    status: Some(Status::Draft),
                },
            })
            .expect("query params must encode properly");
        assert_eq!(page.body.next, "END");
    }

    const LEG_BPS: &str = r#"{"position":1,"beneficiary":"GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF","payeeVersionId":"00000000-0000-4000-8000-000000000001","minimum":"1","bps":2500}"#;

    fn receipt_json(legs: Option<&str>) -> String {
        let mut o = format!(
            r#"{{"id":"{UUID}","orgId":"{UUID}","intentId":"{UUID}","messageId":"{UUID}","txId":"{UUID}","asset":"a","actual":"1","fee":"0","beneficiary":"b","observedAt":"2026-12-18T12:00:00Z""#
        );
        if let Some(l) = legs {
            o.push_str(&format!(r#","legs":{l}"#));
        }
        o.push('}');
        o
    }

    fn leg_json(finality: &str) -> String {
        format!(
            r#"{{"legId":"{DIGEST}","beneficiary":"b","net":"1","scale":7,"asset":"a","state":"FUNDED","finality":"{finality}","attempt":1}}"#
        )
    }

    #[test]
    fn leg_fixed_bps_roundtrip_and_oneof() {
        let plan = |leg: &str| {
            format!(
                r#"{{"id":"{UUID}","obligationId":"{UUID}","revision":1,"legs":[{leg}],"digest":"{DIGEST}","quoteId":"{UUID}","deadline":"d","state":"DRAFT"}}"#
            )
        };
        let p = json::decode_plan(&plan(LEG_BPS)).unwrap();
        assert_eq!((p.legs[0].bps, p.legs[0].fixed.clone()), (Some(2500), None));
        let input = CreatePlanInput {
            revision: 1,
            quote_id: UUID.to_owned(),
            legs: p.legs.clone(),
            policy_id: UUID.to_owned(),
            deadline: "d".to_owned(),
        };
        let enc = json::encode_create_plan(&input).unwrap();
        assert!(enc.contains(r#""bps":2500"#) && !enc.contains("fixed"));
        // legacy leg (neither) still decodes; both is rejected on decode and encode.
        let legacy = LEG_BPS.replace(r#","bps":2500"#, "");
        assert_eq!(json::decode_plan(&plan(&legacy)).unwrap().legs[0].bps, None);
        let both = LEG_BPS.replace(r#""bps":2500"#, r#""bps":1,"fixed":"1""#);
        assert!(json::decode_plan(&plan(&both)).is_err());
        let mut bad = input.clone();
        bad.legs[0].fixed = Some("1".to_owned());
        assert!(json::encode_create_plan(&bad).is_err());
        bad.legs[0].bps = None;
        bad.legs[0].fixed = None;
        assert!(json::encode_create_plan(&bad).is_err());
        bad.legs.clear();
        assert!(json::encode_create_plan(&bad).is_err());
    }

    #[test]
    fn receipt_legs_decode_and_completeness_matches_rail_common() {
        let v1 = json::decode_receipt_with_legs(&receipt_json(None)).unwrap();
        assert!(v1.legs.is_none() && !v1.legs_complete());
        assert!(json::decode_receipt(&receipt_json(None)).is_ok());
        // v2 payload still decodes through the legacy decoder (legs dropped).
        let one = format!("[{}]", leg_json("FINAL"));
        assert!(json::decode_receipt(&receipt_json(Some(&one))).is_ok());
        let r = json::decode_receipt_with_legs(&receipt_json(Some(&one))).unwrap();
        assert!(r.legs_complete());
        assert_eq!(r.legs.as_deref().map(receipt_legs_complete), Some(true));
        // mutations: UNKNOWN finality, empty beneficiary, >5 legs, empty array.
        let unk = format!("[{}]", leg_json("UNKNOWN"));
        let r = json::decode_receipt_with_legs(&receipt_json(Some(&unk))).unwrap();
        assert!(!r.legs_complete());
        let nob = format!(
            "[{}]",
            leg_json("FINAL").replace(r#""beneficiary":"b""#, r#""beneficiary":"""#)
        );
        assert!(!json::decode_receipt_with_legs(&receipt_json(Some(&nob)))
            .unwrap()
            .legs_complete());
        let six = format!("[{}]", vec![leg_json("FINAL"); 6].join(","));
        assert!(json::decode_receipt_with_legs(&receipt_json(Some(&six))).is_err());
        assert!(json::decode_receipt_with_legs(&receipt_json(Some("[]"))).is_err());
        let extra = leg_json("FINAL").replace("\"attempt\":1", "\"attempt\":1,\"zzz\":1");
        assert!(
            json::decode_receipt_with_legs(&receipt_json(Some(&format!("[{extra}]")))).is_err()
        );
    }
}
