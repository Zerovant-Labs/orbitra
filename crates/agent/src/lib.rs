pub mod grants;

use std::collections::BTreeMap;
use std::fmt;

pub use orbitra_rail_common::*;

const OBSERVATION_MAX_AGE_SECS: u64 = 60;
pub const DELEGATION_LEASE_SECS: u64 = 30;
const MAX_AMOUNT_DIGITS: usize = 38;
const MAX_TEXT_LEN: usize = 256;

pub fn foundation_status() -> Result<(), DomainError> {
    Err(DomainError::Unavailable)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannerError {
    pub http_status: u16,
    pub code: ErrorCode,
    pub message: String,
    pub next_step: String,
    pub retryable: bool,
}

impl PlannerError {
    pub fn policy_denied(message: impl Into<String>) -> Self {
        Self {
            http_status: 422,
            code: ErrorCode::PolicyDenied,
            message: message.into(),
            next_step: "Review policy limits.".to_owned(),
            retryable: false,
        }
    }

    pub fn stale_quote(message: impl Into<String>) -> Self {
        Self {
            http_status: 409,
            code: ErrorCode::StaleQuote,
            message: message.into(),
            next_step: "Request a new quote.".to_owned(),
            retryable: false,
        }
    }

    pub fn unsupported_route(message: impl Into<String>) -> Self {
        Self {
            http_status: 422,
            code: ErrorCode::UnsupportedRoute,
            message: message.into(),
            next_step: "Review supported routes.".to_owned(),
            retryable: false,
        }
    }

    pub fn invalid_amount(message: impl Into<String>) -> Self {
        Self {
            http_status: 422,
            code: ErrorCode::InvalidAmount,
            message: message.into(),
            next_step: "Check atomic units.".to_owned(),
            retryable: false,
        }
    }

    pub fn invalid_request(message: impl Into<String>) -> Self {
        Self {
            http_status: 400,
            code: ErrorCode::InvalidRequest,
            message: message.into(),
            next_step: "Edit the request.".to_owned(),
            retryable: false,
        }
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self {
            http_status: 503,
            code: ErrorCode::DependencyUnavailable,
            message: message.into(),
            next_step: "Check status before continuing.".to_owned(),
            retryable: true,
        }
    }

    pub fn to_wire_error(&self, trace_id: Id) -> Error {
        Error {
            code: self.code.clone(),
            message: truncate_text(&self.message, MAX_TEXT_LEN),
            next_step: self.next_step.clone(),
            retryable: self.retryable,
            trace_id,
        }
    }
}

impl From<DomainError> for PlannerError {
    fn from(err: DomainError) -> Self {
        match err {
            DomainError::Unavailable => Self::unavailable("Planner dependency is unavailable."),
        }
    }
}

impl fmt::Display for PlannerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HTTP {} {:?}: {}",
            self.http_status, self.code, self.message
        )
    }
}

impl std::error::Error for PlannerError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannerSnapshot {
    pub now: Time,
    pub treasury: Treasury,
    pub policy: PolicyVersion,
    pub delegation: Delegation,
    pub agent: Option<User>,
    pub route_capability: RouteCapability,
    pub source_balance: Balance,
    pub destination_balance: Balance,
    pub committed_inbound: Amount,
    pub used_today: Amount,
    pub held: Amount,
    pub lifetime_dispatched: Amount,
    pub native_balance_available: Amount,
    pub existing_proposals: Vec<AgentProposal>,
}

pub type Snapshot = PlannerSnapshot;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanEvaluation {
    pub proposal: AgentProposal,
    pub observed_destination: Amount,
    pub target: Amount,
    pub deficit: Amount,
    pub gross: Amount,
    pub estimated_net: Amount,
    pub fee: Amount,
    pub fee_currency: String,
    pub native_fee_currency: String,
    pub snapshot_hash: Hash,
    pub lease_expires_at: Time,
    pub deduplicated: bool,
    pub requires_human_approval: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DelegationLease {
    proposal: AgentProposal,
    created_at_secs: u64,
    evaluation: PlanEvaluation,
}

// shortcut: `leases` is a per-process cache. The durable lease is the proposal the caller persists
// and passes back in `existing_proposals`; a shared store is needed if callers cannot persist first.
#[derive(Clone, Debug, Default)]
pub struct Planner {
    leases: BTreeMap<Id, DelegationLease>,
}

impl Planner {
    pub fn new() -> Self {
        Self {
            leases: BTreeMap::new(),
        }
    }

    pub fn propose(
        request: PlanRequest,
        snapshot: PlannerSnapshot,
        quote: Quote,
    ) -> Result<AgentProposal, PlannerError> {
        Self::evaluate_plan(request, snapshot, quote).map(|eval| eval.proposal)
    }

    pub fn propose_with_lease(
        &mut self,
        request: PlanRequest,
        mut snapshot: PlannerSnapshot,
        quote: Quote,
    ) -> Result<PlanEvaluation, PlannerError> {
        let now_secs = parse_rfc3339_utc(&snapshot.now).ok_or_else(|| {
            PlannerError::invalid_request("Invalid snapshot.now UTC RFC3339 timestamp.")
        })?;

        if let Some(lease) = self.leases.get(&request.delegation_id) {
            if lease.created_at_secs <= now_secs
                && now_secs - lease.created_at_secs < DELEGATION_LEASE_SECS
            {
                if !snapshot
                    .existing_proposals
                    .iter()
                    .any(|p| p.id == lease.proposal.id)
                {
                    snapshot.existing_proposals.push(lease.proposal.clone());
                }
            } else {
                self.leases.remove(&request.delegation_id);
            }
        }

        let eval = Self::evaluate_plan(request.clone(), snapshot, quote)?;
        if eval.deduplicated {
            if let Some(existing) = self.leases.get(&request.delegation_id) {
                if existing.proposal.snapshot == eval.snapshot_hash {
                    return Ok(PlanEvaluation {
                        deduplicated: true,
                        ..existing.evaluation.clone()
                    });
                }
            }
        }

        self.leases.insert(
            request.delegation_id,
            DelegationLease {
                proposal: eval.proposal.clone(),
                created_at_secs: now_secs,
                evaluation: eval.clone(),
            },
        );
        Ok(eval)
    }

    pub fn evaluate_plan(
        request: PlanRequest,
        snapshot: PlannerSnapshot,
        quote: Quote,
    ) -> Result<PlanEvaluation, PlannerError> {
        // Fail closed: an omitted identity must not skip the role and enabled checks.
        if snapshot.agent.is_none() {
            return Err(PlannerError::policy_denied(
                "Delegated user is missing, disabled, or lacks AGENT role.",
            ));
        }
        Self::evaluate_bounds(request, snapshot, quote)
    }

    /// The checks behind `evaluate_plan`; only the manual path may omit `snapshot.agent`.
    pub(crate) fn evaluate_bounds(
        request: PlanRequest,
        snapshot: PlannerSnapshot,
        quote: Quote,
    ) -> Result<PlanEvaluation, PlannerError> {
        // 1. Validate timestamps and identifiers
        let now_secs = parse_rfc3339_utc(&snapshot.now).ok_or_else(|| {
            PlannerError::invalid_request("Invalid snapshot.now UTC RFC3339 timestamp.")
        })?;

        validate_uuid(&request.delegation_id, "request.delegationId")?;
        validate_uuid(&request.account_id, "request.accountId")?;
        validate_address(&request.beneficiary, "request.beneficiary")?;
        validate_uuid(&snapshot.treasury.id, "treasury.id")?;
        validate_uuid(&snapshot.treasury.org_id, "treasury.orgId")?;
        validate_uuid(&snapshot.policy.id, "policy.id")?;
        validate_uuid(&quote.id, "quote.id")?;

        // 2. Validate structural tenancy and binding consistency
        if snapshot.delegation.id != request.delegation_id {
            return Err(PlannerError::policy_denied(
                "Delegation ID does not match plan request.",
            ));
        }
        if snapshot.delegation.org_id != snapshot.treasury.org_id
            || snapshot.policy.org_id != snapshot.treasury.org_id
            || quote.org_id != snapshot.treasury.org_id
            || snapshot.source_balance.observation.org_id != snapshot.treasury.org_id
            || snapshot.destination_balance.observation.org_id != snapshot.treasury.org_id
        {
            return Err(PlannerError::policy_denied(
                "Cross-organization records cannot be combined in a proposal.",
            ));
        }
        if snapshot.delegation.treasury_id != snapshot.treasury.id
            || snapshot.policy.treasury_id != snapshot.treasury.id
            || quote.treasury_id != snapshot.treasury.id
            || snapshot.source_balance.observation.treasury_id != snapshot.treasury.id
            || snapshot.destination_balance.observation.treasury_id != snapshot.treasury.id
        {
            return Err(PlannerError::policy_denied(
                "Treasury ID mismatch across delegation, policy, quote, or observations.",
            ));
        }
        if snapshot.source_balance.observation.account_id != request.account_id
            || quote.account_id != request.account_id
        {
            return Err(PlannerError::policy_denied(
                "Source account ID mismatch across request, quote, and balance observation.",
            ));
        }
        if quote.beneficiary != request.beneficiary {
            return Err(PlannerError::policy_denied(
                "Quote beneficiary does not match requested beneficiary.",
            ));
        }

        // 3. Parse and validate all amounts strictly
        let target = parse_amount(&request.target, "request.target")?;
        let delegation_cap = parse_amount(&snapshot.delegation.cap, "delegation.cap")?;
        let policy_per_intent =
            parse_amount(&snapshot.policy.rules.per_intent, "policy.perIntent")?;
        let policy_daily = parse_amount(&snapshot.policy.rules.daily, "policy.daily")?;
        let policy_exposure = parse_amount(&snapshot.policy.rules.exposure, "policy.exposure")?;
        let policy_fee_cap = parse_amount(&snapshot.policy.rules.fee_cap, "policy.feeCap")?;
        let policy_native_cap =
            parse_amount(&snapshot.policy.rules.native_cap, "policy.nativeCap")?;
        let policy_minimum = parse_amount(&snapshot.policy.rules.minimum, "policy.minimum")?;

        let source_available =
            parse_amount(&snapshot.source_balance.available, "source.available")?;
        let _source_observed = parse_amount(
            &snapshot.source_balance.observation.observed,
            "source.observed",
        )?;
        let observed_dest = parse_amount(
            &snapshot.destination_balance.observation.observed,
            "destination.observed",
        )?;
        let committed_inbound = parse_amount(&snapshot.committed_inbound, "committedInbound")?;
        let used_today = parse_amount(&snapshot.used_today, "usedToday")?;
        let held = parse_amount(&snapshot.held, "held")?;
        let lifetime_dispatched =
            parse_amount(&snapshot.lifetime_dispatched, "lifetimeDispatched")?;
        let native_available =
            parse_amount(&snapshot.native_balance_available, "nativeBalanceAvailable")?;

        let quote_gross = parse_amount(&quote.gross, "quote.gross")?;
        let quote_fee = parse_amount(&quote.fee, "quote.fee")?;
        let quote_fee_cap = parse_amount(&quote.fee_cap, "quote.feeCap")?;
        let quote_native_cap = parse_amount(&quote.native_cap, "quote.nativeCap")?;
        let quote_minimum = parse_amount(&quote.minimum, "quote.minimum")?;

        // 4. Route & exact asset identity checks (no cross-asset valuation)
        if snapshot.delegation.route != quote.route
            || snapshot.route_capability.route != quote.route
        {
            return Err(PlannerError::unsupported_route(
                "Route mismatch across delegation, route capability, and quote.",
            ));
        }

        let (scale, enforce_shared_u64) = route_precision(&quote.route)?;

        if !snapshot.route_capability.available {
            return Err(PlannerError::unsupported_route(
                "Selected route is currently unavailable.",
            ));
        }
        if snapshot.route_capability.source != NetworkId::StellarTestnet
            || snapshot.route_capability.destination != NetworkId::Eip15511155111
        {
            return Err(PlannerError::unsupported_route(
                "Route capability networks do not match outbound Stellar-to-Sepolia path.",
            ));
        }
        if !snapshot.route_capability.actions.contains(&quote.action) {
            return Err(PlannerError::unsupported_route(
                "Action is not supported on selected route.",
            ));
        }
        if snapshot.delegation.asset != quote.asset
            || snapshot.policy.rules.asset != quote.asset
            || snapshot.route_capability.asset != quote.asset
            || snapshot.source_balance.observation.asset != quote.asset
        {
            return Err(PlannerError::unsupported_route(
                "Cross-asset mismatch: source asset must match route, delegation, and policy.",
            ));
        }
        if snapshot.route_capability.destination_asset != quote.destination_asset
            || snapshot.destination_balance.observation.asset != quote.destination_asset
        {
            return Err(PlannerError::unsupported_route(
                "Cross-asset mismatch: destination asset must match route capability and observation.",
            ));
        }
        if quote.asset == quote.destination_asset
            && quote.route != RouteId::ItsStellarSepoliaOrbaxV1
        {
            return Err(PlannerError::unsupported_route(
                "Source and destination assets cannot be identical across chains.",
            ));
        }

        // 5. Delegation, treasury, and policy authority checks
        if snapshot.delegation.revoked {
            return Err(PlannerError::policy_denied("Delegation has been revoked."));
        }
        let delegation_expires_at = parse_rfc3339_utc(&snapshot.delegation.expires_at)
            .ok_or_else(|| PlannerError::invalid_request("Invalid delegation.expiresAt."))?;
        if now_secs >= delegation_expires_at {
            return Err(PlannerError::policy_denied("Delegation has expired."));
        }
        if let Some(agent) = &snapshot.agent {
            if agent.id != snapshot.delegation.user_id
                || agent.org_id != snapshot.delegation.org_id
                || !agent.enabled
                || agent.role != Role::Agent
            {
                return Err(PlannerError::policy_denied(
                    "Delegated user is missing, disabled, or lacks AGENT role.",
                ));
            }
        }

        if snapshot.treasury.paused {
            return Err(PlannerError::policy_denied("Treasury is paused."));
        }
        if snapshot.policy.state != PolicyState::Active {
            return Err(PlannerError::policy_denied("Policy version is not ACTIVE."));
        }

        let rules = &snapshot.policy.rules;
        if rules.routes.is_empty()
            || rules.beneficiaries.is_empty()
            || rules.actions.is_empty()
            || rules.approvers.is_empty()
            || rules.threshold == 0
            || usize::try_from(rules.threshold).map_or(true, |t| t > rules.approvers.len())
        {
            return Err(PlannerError::policy_denied(
                "Policy rules contain empty allowlists or invalid approval threshold.",
            ));
        }

        let policy_start = parse_rfc3339_utc(&rules.start)
            .ok_or_else(|| PlannerError::invalid_request("Invalid policy.rules.start."))?;
        let policy_end = parse_rfc3339_utc(&rules.end)
            .ok_or_else(|| PlannerError::invalid_request("Invalid policy.rules.end."))?;
        if policy_start >= policy_end || now_secs < policy_start || now_secs >= policy_end {
            return Err(PlannerError::policy_denied(
                "Current time is outside policy active window.",
            ));
        }
        if !rules.routes.contains(&quote.route) {
            return Err(PlannerError::policy_denied(
                "Route is not allowlisted by active policy.",
            ));
        }
        if !rules.beneficiaries.contains(&request.beneficiary) {
            return Err(PlannerError::policy_denied(
                "Beneficiary is not allowlisted by active policy.",
            ));
        }
        if !rules.actions.contains(&quote.action) {
            return Err(PlannerError::policy_denied(
                "Action is not allowlisted by active policy.",
            ));
        }

        // 6. Freshness checks: quote expiry & finalized balance observations <= 60s
        let quote_expires_at = parse_rfc3339_utc(&quote.expires_at)
            .ok_or_else(|| PlannerError::invalid_request("Invalid quote.expiresAt."))?;
        if now_secs >= quote_expires_at {
            return Err(PlannerError::stale_quote("Quote has expired."));
        }

        if snapshot.source_balance.stale || snapshot.destination_balance.stale {
            return Err(PlannerError::stale_quote(
                "Balance observation is marked stale; refresh finalized observations.",
            ));
        }
        let src_obs_secs = parse_rfc3339_utc(&snapshot.source_balance.observation.observed_at)
            .ok_or_else(|| {
                PlannerError::invalid_request("Invalid source_balance.observation.observedAt.")
            })?;
        if src_obs_secs > now_secs || now_secs - src_obs_secs > OBSERVATION_MAX_AGE_SECS {
            return Err(PlannerError::stale_quote(
                "Finalized source balance observation is older than 60s.",
            ));
        }
        let dst_obs_secs = parse_rfc3339_utc(&snapshot.destination_balance.observation.observed_at)
            .ok_or_else(|| {
                PlannerError::invalid_request("Invalid destination_balance.observation.observedAt.")
            })?;
        if dst_obs_secs > now_secs || now_secs - dst_obs_secs > OBSERVATION_MAX_AGE_SECS {
            return Err(PlannerError::stale_quote(
                "Finalized destination balance observation is older than 60s.",
            ));
        }

        // 7. Deficit calculation in destination units
        let covered_dest = observed_dest
            .checked_add(committed_inbound)
            .ok_or_else(|| PlannerError::invalid_amount("Destination coverage overflow."))?;
        if target <= covered_dest {
            return Err(PlannerError::policy_denied(
                "target already met; no action needed",
            ));
        }
        let deficit_dest = target - covered_dest;
        let deficit_source = deficit_dest
            .checked_mul(scale)
            .ok_or_else(|| PlannerError::invalid_amount("Source precision deficit overflow."))?;

        // 8. Capacity bounding and precision representation
        if policy_fee_cap % scale != 0 {
            return Err(PlannerError::invalid_amount(
                "Policy feeCap contains unsupported seventh-digit dust.",
            ));
        }
        if quote_gross == 0 || quote_gross % scale != 0 {
            return Err(PlannerError::invalid_amount(
                "Quote gross must be positive and divisible to destination precision without dust.",
            ));
        }
        if quote_fee_cap % scale != 0 {
            return Err(PlannerError::invalid_amount(
                "Quote feeCap contains unsupported seventh-digit dust.",
            ));
        }

        let daily_committed = used_today
            .checked_add(held)
            .ok_or_else(|| PlannerError::invalid_amount("Daily budget sum overflow."))?;
        let remaining_daily = policy_daily.saturating_sub(daily_committed);

        let exposure_committed = lifetime_dispatched
            .checked_add(held)
            .ok_or_else(|| PlannerError::invalid_amount("Exposure sum overflow."))?;
        let remaining_exposure = policy_exposure.saturating_sub(exposure_committed);

        let raw_bound = source_available
            .min(delegation_cap)
            .min(policy_per_intent)
            .min(remaining_daily)
            .min(remaining_exposure);
        let representable_bound = (raw_bound / scale) * scale;
        if representable_bound == 0 {
            return Err(PlannerError::policy_denied(
                "No representable balance or policy capacity remaining.",
            ));
        }
        let expected_gross = deficit_source.min(representable_bound);

        let gross_dest = quote_gross / scale;
        if enforce_shared_u64 && gross_dest > u128::from(u64::MAX) {
            return Err(PlannerError::invalid_amount(
                "OFT shared amount exceeds u64::MAX.",
            ));
        }

        if quote_gross > representable_bound {
            return Err(PlannerError::policy_denied(
                "Quote gross exceeds available balance, delegation cap, or policy limits.",
            ));
        }
        if quote_gross != expected_gross {
            return Err(PlannerError::policy_denied(format!(
                "Quote gross {quote_gross} must match bounded deficit {expected_gross}."
            )));
        }

        // 9. Quote fee, native gas, and minimum net checks
        if quote_fee > quote_fee_cap {
            return Err(PlannerError::policy_denied(
                "Quote fee exceeds quote feeCap.",
            ));
        }
        if quote_fee >= quote_gross {
            return Err(PlannerError::policy_denied(
                "Quote fee must be strictly less than gross amount.",
            ));
        }
        if quote_fee_cap > policy_fee_cap {
            return Err(PlannerError::policy_denied(
                "Quote feeCap exceeds policy feeCap.",
            ));
        }
        if quote_native_cap > policy_native_cap {
            return Err(PlannerError::policy_denied(
                "Quote nativeCap exceeds policy nativeCap.",
            ));
        }
        if native_available < quote_native_cap {
            return Err(PlannerError::policy_denied(
                "Insufficient native balance for required network and provider fees.",
            ));
        }
        if quote_minimum == 0 || quote_minimum < policy_minimum {
            return Err(PlannerError::policy_denied(
                "Quote minimum is below policy minimum.",
            ));
        }

        let fee_dest = quote_fee.div_ceil(scale);
        let fee_cap_dest = quote_fee_cap / scale;
        let estimated_net = gross_dest.saturating_sub(fee_dest);
        let guaranteed_net = gross_dest.saturating_sub(fee_cap_dest);
        if quote_minimum > guaranteed_net {
            return Err(PlannerError::policy_denied(
                "Guaranteed net after feeCap is below quote minimum.",
            ));
        }

        // 10. Deterministic snapshot hash & 30s lease deduplication
        let snapshot_hash = compute_snapshot_hash(&request, &snapshot);
        for existing in &snapshot.existing_proposals {
            if existing.delegation_id != request.delegation_id {
                continue;
            }
            let existing_secs = parse_rfc3339_utc(&existing.created_at).ok_or_else(|| {
                PlannerError::invalid_request("Invalid existing proposal createdAt.")
            })?;
            if existing_secs <= now_secs && now_secs - existing_secs < DELEGATION_LEASE_SECS {
                if existing.snapshot == snapshot_hash && existing.target == request.target {
                    let lease_expires_at =
                        format_rfc3339_utc(existing_secs + DELEGATION_LEASE_SECS);
                    let fee_currency = extract_asset_symbol(&quote.asset);
                    let native_fee_currency = extract_asset_symbol(&quote.native_asset);
                    return Ok(PlanEvaluation {
                        proposal: existing.clone(),
                        observed_destination: snapshot
                            .destination_balance
                            .observation
                            .observed
                            .clone(),
                        target: request.target,
                        deficit: deficit_dest.to_string(),
                        gross: quote.gross,
                        estimated_net: estimated_net.to_string(),
                        fee: quote.fee,
                        fee_currency,
                        native_fee_currency,
                        snapshot_hash,
                        lease_expires_at,
                        deduplicated: true,
                        requires_human_approval: true,
                    });
                }
                return Err(PlannerError::policy_denied(
                    "Active 30s per-delegation lease held by a different proposal.",
                ));
            }
        }

        let fee_currency = extract_asset_symbol(&quote.asset);
        let native_fee_currency = extract_asset_symbol(&quote.native_asset);
        let reason = format_proposal_reason(
            &snapshot.destination_balance.observation.observed,
            &request.target,
            deficit_dest,
            &quote.gross,
            estimated_net,
            &fee_currency,
            &native_fee_currency,
        );

        let proposal_id = derive_proposal_uuid(&snapshot_hash, &quote.id);
        let lease_expires_at = format_rfc3339_utc(now_secs + DELEGATION_LEASE_SECS);

        let proposal = AgentProposal {
            id: proposal_id,
            org_id: snapshot.treasury.org_id,
            treasury_id: snapshot.treasury.id,
            delegation_id: snapshot.delegation.id,
            quote_id: quote.id,
            reason,
            snapshot: snapshot_hash.clone(),
            target: request.target.clone(),
            created_at: snapshot.now,
        };

        Ok(PlanEvaluation {
            proposal,
            observed_destination: snapshot.destination_balance.observation.observed,
            target: request.target,
            deficit: deficit_dest.to_string(),
            gross: quote.gross,
            estimated_net: estimated_net.to_string(),
            fee: quote.fee,
            fee_currency,
            native_fee_currency,
            snapshot_hash,
            lease_expires_at,
            deduplicated: false,
            requires_human_approval: true,
        })
    }
}

fn route_precision(route: &RouteId) -> Result<(u128, bool), PlannerError> {
    match route {
        RouteId::CctpStellarSepoliaUsdcV1 => Ok((10, false)),
        RouteId::OftStellarSepoliaOrblzV1 => Ok((10, true)),
        RouteId::ItsStellarSepoliaOrbaxV1 => Ok((1, false)),
        RouteId::CctpSepoliaStellarUsdcV1 => Err(PlannerError::unsupported_route(
            "Assisted inbound funding route cannot be used for agent delegation.",
        )),
    }
}

fn route_str(route: &RouteId) -> &'static str {
    match route {
        RouteId::CctpStellarSepoliaUsdcV1 => "cctp-stellar-sepolia-usdc-v1",
        RouteId::CctpSepoliaStellarUsdcV1 => "cctp-sepolia-stellar-usdc-v1",
        RouteId::OftStellarSepoliaOrblzV1 => "oft-stellar-sepolia-orblz-v1",
        RouteId::ItsStellarSepoliaOrbaxV1 => "its-stellar-sepolia-orbax-v1",
    }
}

fn extract_asset_symbol(asset_id: &str) -> String {
    let lower = asset_id.to_ascii_lowercase();
    if lower.contains("0x1c7d4b196cb0c7b01d743fbc6116a902379c7238")
        || asset_id.contains("/credit/USDC:")
    {
        return "USDC".to_owned();
    }
    if asset_id.contains("ORBLZ") {
        return "ORBLZ".to_owned();
    }
    if asset_id.contains("ORBAX") {
        return "ORBAX".to_owned();
    }
    if asset_id.ends_with("/XLM") || asset_id.contains("/native/XLM") {
        return "XLM".to_owned();
    }
    if let Some(after_slash) = asset_id.rsplit('/').next() {
        let sym = after_slash.split(':').next().unwrap_or(after_slash);
        if !sym.is_empty() && sym.len() <= 16 {
            return sym.to_owned();
        }
    }
    if let Some(mid) = asset_id.split(':').nth(1) {
        if !mid.is_empty() && mid.len() <= 16 {
            return mid.to_owned();
        }
    }
    "ASSET".to_owned()
}

fn format_proposal_reason(
    observed: &str,
    target: &str,
    deficit: u128,
    gross: &str,
    estimated_net: u128,
    fee_currency: &str,
    native_fee_currency: &str,
) -> String {
    let fee_tag = if fee_currency == native_fee_currency {
        fee_currency.to_owned()
    } else {
        format!("{fee_currency}/{native_fee_currency}")
    };
    let full = format!(
        "observed={observed};target={target};deficit={deficit};gross={gross};estimated_net={estimated_net};fee_currency={fee_tag};requires_human_approval=true"
    );
    if full.len() <= MAX_TEXT_LEN {
        return full;
    }
    let compact = format!(
        "obs={observed};tgt={target};def={deficit};gross={gross};net={estimated_net};fee={fee_tag};human_approval=true"
    );
    truncate_text(&compact, MAX_TEXT_LEN)
}

fn truncate_text(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

fn parse_amount(raw: &str, field: &str) -> Result<u128, PlannerError> {
    if raw.is_empty() || raw.len() > MAX_AMOUNT_DIGITS {
        return Err(PlannerError::invalid_amount(format!(
            "Invalid atomic amount length for {field}."
        )));
    }
    if raw == "0" {
        return Ok(0);
    }
    let bytes = raw.as_bytes();
    if bytes[0] < b'1' || bytes[0] > b'9' || !bytes[1..].iter().all(|b| b.is_ascii_digit()) {
        return Err(PlannerError::invalid_amount(format!(
            "Amount {field} must match canonical nonnegative integer string."
        )));
    }
    let val = raw
        .parse::<u128>()
        .map_err(|_| PlannerError::invalid_amount(format!("Amount {field} parse failure.")))?;
    const MAX_TEN_38_MINUS_1: u128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;
    if val > MAX_TEN_38_MINUS_1 {
        return Err(PlannerError::invalid_amount(format!(
            "Amount {field} exceeds 10^38 - 1."
        )));
    }
    Ok(val)
}

fn validate_uuid(raw: &str, field: &str) -> Result<(), PlannerError> {
    let b = raw.as_bytes();
    if b.len() != 36 {
        return Err(PlannerError::invalid_request(format!(
            "Invalid UUID length for {field}."
        )));
    }
    for (i, &ch) in b.iter().enumerate() {
        let valid = match i {
            8 | 13 | 18 | 23 => ch == b'-',
            _ => matches!(ch, b'0'..=b'9' | b'a'..=b'f'),
        };
        if !valid {
            return Err(PlannerError::invalid_request(format!(
                "Invalid UUID format for {field}."
            )));
        }
    }
    Ok(())
}

fn validate_address(raw: &str, field: &str) -> Result<(), PlannerError> {
    let valid = if let Some(hex_part) = raw.strip_prefix("0x") {
        hex_part.len() == 40
            && hex_part
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    } else if raw.len() == 56 && (raw.starts_with('G') || raw.starts_with('C')) {
        raw.bytes().all(|b| matches!(b, b'A'..=b'Z' | b'2'..=b'7'))
    } else {
        false
    };
    if !valid {
        return Err(PlannerError::invalid_request(format!(
            "Invalid address format for {field}."
        )));
    }
    Ok(())
}

pub fn compute_snapshot_hash(request: &PlanRequest, snapshot: &PlannerSnapshot) -> Hash {
    let mut hasher = Sha256::new();
    hasher.update(b"ORBITRA/AGENT_SNAPSHOT/1\0");

    // Delegation
    hash_str(&mut hasher, &snapshot.delegation.id);
    hash_str(&mut hasher, &snapshot.delegation.org_id);
    hash_str(&mut hasher, &snapshot.delegation.treasury_id);
    hash_str(&mut hasher, &snapshot.delegation.user_id);
    hash_str(&mut hasher, route_str(&snapshot.delegation.route));
    hash_str(&mut hasher, &snapshot.delegation.asset);
    hash_str(&mut hasher, &snapshot.delegation.cap);
    hash_str(&mut hasher, &snapshot.delegation.expires_at);

    // Target & recipient
    hash_str(&mut hasher, &request.target);
    hash_str(&mut hasher, &request.beneficiary);
    hash_str(&mut hasher, &request.account_id);

    // Policy
    hash_str(&mut hasher, &snapshot.policy.id);
    hasher.update(&snapshot.policy.version.to_be_bytes());
    hash_str(&mut hasher, &snapshot.policy.digest);

    // Finalized source and destination observations + committed inbound
    hash_observation(&mut hasher, &snapshot.source_balance.observation);
    hash_str(&mut hasher, &snapshot.source_balance.available);
    hash_observation(&mut hasher, &snapshot.destination_balance.observation);
    hash_str(&mut hasher, &snapshot.committed_inbound);

    let digest = hasher.finalize();
    format!("0x{}", hex_lower(&digest))
}

fn hash_observation(hasher: &mut Sha256, obs: &BalanceObservation) {
    hash_str(hasher, &obs.id);
    hash_str(hasher, &obs.account_id);
    hash_str(hasher, &obs.asset);
    hash_str(hasher, &obs.height);
    hash_str(hasher, &obs.block_hash);
    hash_str(hasher, &obs.observed);
    hash_str(hasher, &obs.observed_at);
}

fn hash_str(hasher: &mut Sha256, s: &str) {
    let bytes = s.as_bytes();
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    hasher.update(&len.to_be_bytes());
    hasher.update(bytes);
}

fn derive_proposal_uuid(snapshot_hash: &str, quote_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"ORBITRA/PROPOSAL_ID/1\0");
    hash_str(&mut hasher, snapshot_hash);
    hash_str(&mut hasher, quote_id);
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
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

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex_lower(&hasher.finalize())
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

pub fn parse_rfc3339_utc(raw: &str) -> Option<u64> {
    let b = raw.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let year: i64 = std::str::from_utf8(&b[0..4]).ok()?.parse().ok()?;
    let month: u32 = std::str::from_utf8(&b[5..7]).ok()?.parse().ok()?;
    let day: u32 = std::str::from_utf8(&b[8..10]).ok()?.parse().ok()?;
    let hour: u32 = std::str::from_utf8(&b[11..13]).ok()?.parse().ok()?;
    let minute: u32 = std::str::from_utf8(&b[14..16]).ok()?.parse().ok()?;
    let second: u32 = std::str::from_utf8(&b[17..19]).ok()?.parse().ok()?;

    if year < 1970 || !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let max_day = days_in_month(year, month);
    if day < 1 || day > max_day {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if days < 0 {
        return None;
    }
    Some(
        (days as u64) * 86_400
            + u64::from(hour) * 3_600
            + u64::from(minute) * 60
            + u64::from(second),
    )
}

pub fn format_rfc3339_utc(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

#[derive(Clone)]
struct Sha256 {
    state: [u32; 8],
    bit_len: u64,
    buffer: [u8; 64],
    buf_len: usize,
}

impl Sha256 {
    const H: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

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

    fn new() -> Self {
        Self {
            state: Self::H,
            bit_len: 0,
            buffer: [0u8; 64],
            buf_len: 0,
        }
    }

    fn update(&mut self, data: &[u8]) {
        self.bit_len = self.bit_len.wrapping_add((data.len() as u64) * 8);
        let mut idx = 0usize;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buffer[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            idx += take;
            if self.buf_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while idx + 64 <= data.len() {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[idx..idx + 64]);
            self.compress(&block);
            idx += 64;
        }
        if idx < data.len() {
            let rem = data.len() - idx;
            self.buffer[..rem].copy_from_slice(&data[idx..]);
            self.buf_len = rem;
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.bit_len;
        self.buffer[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buffer[self.buf_len..] {
                *b = 0;
            }
            let block = self.buffer;
            self.compress(&block);
            self.buffer = [0u8; 64];
        } else {
            for b in &mut self.buffer[self.buf_len..56] {
                *b = 0;
            }
        }
        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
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

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for (&wi, &ki) in w.iter().zip(Self::K.iter()) {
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

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

// ---- Versioned verdicts and exact holds (RISK-12, RISK-18) ----

/// Wire version of `Verdict`. Readers must ignore nothing: unknown versions are rejected by clients.
pub const VERDICT_SCHEMA: u32 = 1;

/// One failed or unmeasurable rule. `observed`/`threshold` are None only when the
/// measurement is unknown; they are never invented.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hold {
    pub rule: String,
    pub observed: Option<String>,
    pub threshold: Option<String>,
    pub observed_at: Option<Time>,
    pub evidence_age_secs: Option<u64>,
    pub next_step: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerdictOutcome {
    Allow,
    Hold,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Verdict {
    pub schema: u32,
    pub outcome: VerdictOutcome,
    pub config_digest: Hash,
    pub evaluated_at: Time,
    pub holds: Vec<Hold>,
    /// Original verdict when a changed config produced this one; preserved unmodified.
    pub supersedes: Option<Box<Verdict>>,
}

/// Digest of every rule input that can change a verdict, independent of `policy.digest`.
pub fn config_digest(snapshot: &PlannerSnapshot) -> Hash {
    let mut h = Sha256::new();
    h.update(b"ORBITRA/VERDICT_CONFIG/1\0");
    let p = &snapshot.policy;
    let r = &p.rules;
    hash_str(&mut h, &p.id);
    h.update(&p.version.to_be_bytes());
    for s in [
        &r.start,
        &r.end,
        &r.asset,
        &r.per_intent,
        &r.daily,
        &r.exposure,
        &r.fee_cap,
        &r.native_cap,
        &r.minimum,
    ] {
        hash_str(&mut h, s);
    }
    h.update(&r.threshold.to_be_bytes());
    for route in &r.routes {
        hash_str(&mut h, route_str(route));
    }
    for s in r.beneficiaries.iter().chain(r.approvers.iter()) {
        hash_str(&mut h, s);
    }
    hash_str(&mut h, &format!("{:?}", r.actions));
    hash_str(&mut h, &format!("{:?}", p.state));
    hash_str(&mut h, &snapshot.delegation.cap);
    hash_str(&mut h, &snapshot.delegation.expires_at);
    h.update(&OBSERVATION_MAX_AGE_SECS.to_be_bytes());
    format!("0x{}", hex_lower(&h.finalize()))
}

fn age(now: u64, at: &str) -> Option<u64> {
    parse_rfc3339_utc(at).map(|t| now.saturating_sub(t))
}

/// One rule comparison. `floor` flips the test (observed must not fall below threshold).
/// An unmeasurable side yields a hold with the unknown side left empty.
fn check(
    rule: &str,
    observed: Option<u128>,
    threshold: Option<u128>,
    floor: bool,
    now: Option<u64>,
    at: &str,
    next_step: String,
) -> Option<Hold> {
    let bad = match (observed, threshold) {
        (Some(o), Some(t)) => (floor && o < t) || (!floor && o > t),
        _ => true,
    };
    bad.then(|| Hold {
        rule: rule.to_owned(),
        observed: observed.map(|v| v.to_string()),
        threshold: threshold.map(|v| v.to_string()),
        observed_at: now.map(|_| at.to_owned()),
        evidence_age_secs: now.and_then(|n| age(n, at)),
        next_step,
    })
}

/// Compute every hold (no short circuit), then fall back to the planner's own refusal.
pub fn evaluate_verdict(
    request: &PlanRequest,
    snapshot: &PlannerSnapshot,
    quote: &Quote,
) -> Verdict {
    let now = parse_rfc3339_utc(&snapshot.now);
    let mut holds = Vec::new();
    let r = &snapshot.policy.rules;
    let a = |s: &str| parse_amount(s, "x").ok();
    let gross = a(&quote.gross);
    let src_at = snapshot.source_balance.observation.observed_at.clone();
    let dst_at = snapshot.destination_balance.observation.observed_at.clone();

    let sum = |xs: &[&str]| xs.iter().try_fold(0u128, |acc, s| acc.checked_add(a(s)?));
    let with_gross = |base: Option<u128>| match (base, gross) {
        (Some(b), Some(g)) => b.checked_add(g),
        _ => None,
    };
    let n = snapshot.now.as_str();
    // minimum is a floor: hold when the quote minimum is below the policy minimum
    holds.extend(check(
        "policy.minimum",
        a(&quote.minimum),
        a(&r.minimum),
        true,
        now,
        &snapshot.now,
        "Request a quote with a higher minimum receive.".to_owned(),
    ));
    let mut over = |rule: &str, o: Option<u128>, t: Option<u128>, at: &str, fix: String| {
        holds.extend(check(rule, o, t, false, now, at, fix));
    };
    over(
        "policy.per_intent",
        gross,
        a(&r.per_intent),
        n,
        format!("Lower the amount to at most {}.", r.per_intent),
    );
    over(
        "policy.daily",
        with_gross(sum(&[&snapshot.used_today, &snapshot.held])),
        a(&r.daily),
        n,
        "Wait for the daily window or lower the amount.".to_owned(),
    );
    over(
        "policy.exposure",
        with_gross(sum(&[&snapshot.lifetime_dispatched, &snapshot.held])),
        a(&r.exposure),
        n,
        "Settle outstanding exposure or lower the amount.".to_owned(),
    );
    over(
        "delegation.cap",
        gross,
        a(&snapshot.delegation.cap),
        n,
        format!("Lower the amount to at most {}.", snapshot.delegation.cap),
    );
    over(
        "balance.available",
        gross,
        a(&snapshot.source_balance.available),
        &src_at,
        "Fund the source account or lower the amount.".to_owned(),
    );
    over(
        "policy.fee_cap",
        a(&quote.fee_cap),
        a(&r.fee_cap),
        n,
        "Request a quote within the policy fee cap.".to_owned(),
    );
    over(
        "policy.native_cap",
        a(&quote.native_cap),
        a(&r.native_cap),
        n,
        "Request a quote within the policy native cap.".to_owned(),
    );
    over(
        "balance.native",
        a(&quote.native_cap),
        a(&snapshot.native_balance_available),
        n,
        "Top up the native fee balance.".to_owned(),
    );
    for (rule, at) in [
        ("evidence.source_age", &src_at),
        ("evidence.destination_age", &dst_at),
    ] {
        let secs = now.and_then(|t| age(t, at));
        over(
            rule,
            secs.map(u128::from),
            Some(u128::from(OBSERVATION_MAX_AGE_SECS)),
            at,
            "Refresh the finalized balance observation.".to_owned(),
        );
    }
    if let (Some(t), Some(e)) = (now, parse_rfc3339_utc(&quote.expires_at)) {
        over(
            "quote.expiry",
            Some(u128::from(t)),
            Some(u128::from(e).saturating_sub(1)),
            n,
            "Request a new quote.".to_owned(),
        );
    }
    let flag = |rule: &str, bad: bool, fix: &str| {
        bad.then(|| Hold {
            rule: rule.to_owned(),
            observed: Some("true".to_owned()),
            threshold: Some("false".to_owned()),
            observed_at: Some(snapshot.now.clone()),
            evidence_age_secs: Some(0),
            next_step: fix.to_owned(),
        })
    };
    holds.extend(flag(
        "treasury.paused",
        snapshot.treasury.paused,
        "Wait for an admin to unpause.",
    ));
    holds.extend(flag(
        "delegation.revoked",
        snapshot.delegation.revoked,
        "Request a new delegation.",
    ));
    holds.extend(flag(
        "evidence.source_stale",
        snapshot.source_balance.stale,
        "Refresh the finalized balance observation.",
    ));
    holds.extend(flag(
        "evidence.destination_stale",
        snapshot.destination_balance.stale,
        "Refresh the finalized balance observation.",
    ));

    if holds.is_empty() {
        if let Err(e) = Planner::evaluate_plan(request.clone(), snapshot.clone(), quote.clone()) {
            holds.push(Hold {
                rule: format!("planner.{:?}", e.code),
                observed: None,
                threshold: None,
                observed_at: None,
                evidence_age_secs: None,
                next_step: e.next_step,
            });
        }
    }
    Verdict {
        schema: VERDICT_SCHEMA,
        outcome: if holds.is_empty() {
            VerdictOutcome::Allow
        } else {
            VerdictOutcome::Hold
        },
        config_digest: config_digest(snapshot),
        evaluated_at: snapshot.now.clone(),
        holds,
        supersedes: None,
    }
}

fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn js_opt(v: &Option<String>) -> String {
    v.as_deref().map_or("null".to_owned(), js)
}

impl Verdict {
    /// Wire JSON consumed by the Rust and TypeScript SDK decoders.
    pub fn to_json(&self) -> String {
        let holds: Vec<String> = self
            .holds
            .iter()
            .map(|h| {
                format!(
                    "{{\"rule\":{},\"observed\":{},\"threshold\":{},\"observedAt\":{},\"evidenceAgeSecs\":{},\"nextStep\":{}}}",
                    js(&h.rule),
                    js_opt(&h.observed),
                    js_opt(&h.threshold),
                    js_opt(&h.observed_at),
                    h.evidence_age_secs.map_or("null".to_owned(), |a| a.to_string()),
                    js(&h.next_step)
                )
            })
            .collect();
        format!(
            "{{\"schema\":{},\"outcome\":\"{}\",\"configDigest\":{},\"evaluatedAt\":{},\"holds\":[{}],\"supersedes\":{}}}",
            self.schema,
            if self.outcome == VerdictOutcome::Allow { "ALLOW" } else { "HOLD" },
            js(&self.config_digest),
            js(&self.evaluated_at),
            holds.join(","),
            self.supersedes.as_ref().map_or("null".to_owned(), |v| v.to_json())
        )
    }
}

/// Archived inputs plus the verdict they produced. Replays use the archived config only.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArchivedVerdict {
    pub request: PlanRequest,
    pub snapshot: PlannerSnapshot,
    pub quote: Quote,
    pub verdict: Verdict,
}

impl ArchivedVerdict {
    pub fn archive(request: PlanRequest, snapshot: PlannerSnapshot, quote: Quote) -> Self {
        let verdict = evaluate_verdict(&request, &snapshot, &quote);
        Self {
            request,
            snapshot,
            quote,
            verdict,
        }
    }

    /// Original inputs against the original config digest; must equal the stored verdict.
    pub fn replay(&self) -> Verdict {
        evaluate_verdict(&self.request, &self.snapshot, &self.quote)
    }

    /// Same archived inputs under a changed policy. Equal digest returns the original;
    /// otherwise a distinct verdict that keeps the original reasons and time.
    pub fn reevaluate(&self, policy: PolicyVersion) -> Verdict {
        let mut snapshot = self.snapshot.clone();
        snapshot.policy = policy;
        let mut v = evaluate_verdict(&self.request, &snapshot, &self.quote);
        if v.config_digest == self.verdict.config_digest {
            return self.verdict.clone();
        }
        v.supersedes = Some(Box::new(self.verdict.clone()));
        v
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn foundation_reports_unavailable() {
        assert_eq!(
            orbitra_rail_common::DomainError::Unavailable.code(),
            "DEPENDENCY_UNAVAILABLE"
        );
    }
}

#[cfg(test)]
#[path = "../../../tests/e07/E07-A.rs"]
mod e07_a_tests;

/// R4 AGT-02: per-agent rolling allowance, enforced before submit.
pub mod allowance {
    use super::{parse_amount, PlannerError};

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum HoldState {
        Committed,
        Held,
        /// Dispatch outcome unknown: stays consumed regardless of window age.
        UnresolvedDispatch,
        /// Unused hold given back: frees room.
        Released,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Entry {
        pub amount: String,
        pub at_secs: u64,
        pub state: HoldState,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct AllowanceView {
        pub cap: u128,
        pub consumed: u128,
        pub remaining: u128,
    }

    pub fn view(
        cap: &str,
        window_secs: u64,
        now_secs: u64,
        entries: &[Entry],
    ) -> Result<AllowanceView, PlannerError> {
        let cap = parse_amount(cap, "allowance.cap")?;
        let mut consumed: u128 = 0;
        for e in entries {
            let in_window = e.at_secs <= now_secs && now_secs - e.at_secs < window_secs;
            let counts = match e.state {
                HoldState::Released => false,
                HoldState::UnresolvedDispatch => true,
                HoldState::Committed | HoldState::Held => in_window,
            };
            if counts {
                consumed = consumed
                    .checked_add(parse_amount(&e.amount, "allowance.entry")?)
                    .ok_or_else(|| PlannerError::invalid_amount("Allowance sum overflow."))?;
            }
        }
        Ok(AllowanceView {
            cap,
            consumed,
            remaining: cap.saturating_sub(consumed),
        })
    }

    /// Fails closed when `amount` exceeds the remaining allowance.
    pub fn enforce(view: &AllowanceView, amount: &str) -> Result<(), PlannerError> {
        let amount = parse_amount(amount, "allowance.amount")?;
        if amount == 0 || amount > view.remaining {
            return Err(PlannerError::policy_denied(format!(
                "Agent allowance exceeded: requested {amount}, remaining {}.",
                view.remaining
            )));
        }
        Ok(())
    }
}

/// R4 AGT-03: exact-match merchant/asset/network/action scope.
pub mod scope {
    use super::PlannerError;
    use orbitra_rail_common::{Action, NetworkId};

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Merchant {
        pub alias: String,
        pub recipient: String,
        pub verified: bool,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Mandate {
        pub merchants: Vec<Merchant>,
        pub assets: Vec<String>,
        pub networks: Vec<NetworkId>,
        pub actions: Vec<Action>,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Spend {
        pub merchant_alias: String,
        pub recipient: String,
        pub asset: String,
        pub network: NetworkId,
        pub action: Action,
        /// Asset the grant was issued for.
        pub grant_asset: String,
    }

    /// Byte-exact matching: case, whitespace or checksum variants of a recipient are different recipients.
    pub fn check(m: &Mandate, s: &Spend) -> Result<(), PlannerError> {
        let merchant = m
            .merchants
            .iter()
            .find(|x| x.alias == s.merchant_alias)
            .ok_or_else(|| PlannerError::policy_denied("Merchant alias is not listed."))?;
        if !merchant.verified {
            return Err(PlannerError::policy_denied("Merchant alias is unverified."));
        }
        if merchant.recipient != s.recipient {
            return Err(PlannerError::policy_denied(
                "Recipient does not exactly match the listed merchant recipient.",
            ));
        }
        if !m.assets.contains(&s.asset) {
            return Err(PlannerError::policy_denied("Asset is not allowlisted."));
        }
        if s.grant_asset != s.asset {
            return Err(PlannerError::policy_denied(
                "Grant is for a different asset.",
            ));
        }
        if !m.networks.contains(&s.network) {
            return Err(PlannerError::policy_denied("Network is not allowlisted."));
        }
        if !m.actions.contains(&s.action) {
            return Err(PlannerError::policy_denied("Action is not allowlisted."));
        }
        Ok(())
    }
}

/// R4 AGT-05: one purchase bound to order digest, max total debit and expiry; single use.
pub mod purchase {
    use super::{parse_amount, PlannerError};
    use std::collections::BTreeSet;

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Binding {
        pub order_digest: String,
        pub max_total_debit: String,
        pub expires_at_secs: u64,
    }

    #[derive(Debug, Default)]
    pub struct Ledger {
        consumed: BTreeSet<String>,
    }

    impl Ledger {
        pub fn new() -> Self {
            Self::default()
        }

        /// Consumes the binding once. Digest, ceiling and expiry are all checked before it is marked used.
        pub fn consume(
            &mut self,
            b: &Binding,
            order_digest: &str,
            total_debit: &str,
            now_secs: u64,
        ) -> Result<(), PlannerError> {
            if b.order_digest != order_digest {
                return Err(PlannerError::policy_denied(
                    "Order digest does not match binding.",
                ));
            }
            if now_secs >= b.expires_at_secs {
                return Err(PlannerError::policy_denied("Purchase binding has expired."));
            }
            if parse_amount(total_debit, "purchase.totalDebit")?
                > parse_amount(&b.max_total_debit, "purchase.maxTotalDebit")?
            {
                return Err(PlannerError::policy_denied(
                    "Total debit exceeds bound ceiling.",
                ));
            }
            if !self.consumed.insert(b.order_digest.clone()) {
                return Err(PlannerError::policy_denied(
                    "Purchase binding already consumed.",
                ));
            }
            Ok(())
        }
    }
}

/// R4 AGT-06: allow/hold/block decisions bound to actor, rule revision and exact intent.
pub mod decision {
    use super::{sha256_hex, PlannerError};

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum Verdict {
        Allow,
        Hold,
        Block,
    }

    impl Verdict {
        fn as_str(self) -> &'static str {
            match self {
                Self::Allow => "allow",
                Self::Hold => "hold",
                Self::Block => "block",
            }
        }
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Response {
        pub actor: String,
        pub rule_revision: u64,
        pub intent_digest: String,
        pub verdict: Verdict,
        pub tag: String,
    }

    // shortcut: keyed SHA-256 tag stands in for the decision signer's signature; swap for the real verifier when the signer boundary is signed off.
    pub fn tag(key: &[u8], actor: &str, rev: u64, intent: &str, v: Verdict) -> String {
        let mut buf = key.to_vec();
        buf.extend_from_slice(format!("|{actor}|{rev}|{intent}|{}", v.as_str()).as_bytes());
        sha256_hex(&buf)
    }

    /// Missing, mismatched or unauthentic decisions fail closed (error) — never Allow.
    pub fn verify(
        key: &[u8],
        actor: &str,
        rule_revision: u64,
        intent_digest: &str,
        resp: Option<&Response>,
    ) -> Result<Verdict, PlannerError> {
        let r = resp.ok_or_else(|| PlannerError::policy_denied("Missing decision; blocked."))?;
        if r.actor != actor || r.rule_revision != rule_revision || r.intent_digest != intent_digest
        {
            return Err(PlannerError::policy_denied(
                "Decision actor, rule revision or intent does not match.",
            ));
        }
        if r.tag != tag(key, &r.actor, r.rule_revision, &r.intent_digest, r.verdict) {
            return Err(PlannerError::policy_denied(
                "Decision is unsigned or forged.",
            ));
        }
        Ok(r.verdict)
    }
}

/// R4 AGT-08: department budget shared by human and agent spending; one atomic reserve path.
pub mod department {
    use super::{parse_amount, PlannerError};

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum Spender {
        Human,
        Agent,
    }

    #[derive(Debug)]
    pub struct Budget {
        limit: u128,
        reserved: u128,
    }

    impl Budget {
        pub fn new(limit: &str) -> Result<Self, PlannerError> {
            Ok(Self {
                limit: parse_amount(limit, "department.limit")?,
                reserved: 0,
            })
        }

        pub fn remaining(&self) -> u128 {
            self.limit - self.reserved
        }

        /// Both spender kinds draw from the same pool; the &mut receiver serialises concurrent callers.
        pub fn reserve(&mut self, _who: Spender, amount: &str) -> Result<(), PlannerError> {
            let a = parse_amount(amount, "department.amount")?;
            if a == 0 || a > self.remaining() {
                return Err(PlannerError::policy_denied("Department budget exhausted."));
            }
            self.reserved += a;
            Ok(())
        }

        pub fn release(&mut self, amount: &str) -> Result<(), PlannerError> {
            let a = parse_amount(amount, "department.amount")?;
            self.reserved = self
                .reserved
                .checked_sub(a)
                .ok_or_else(|| PlannerError::invalid_amount("Release exceeds reserved."))?;
            Ok(())
        }
    }
}

/// R4 AGT-12: the only autonomous defense is a preauthorized route freeze for a named trigger within TTL.
pub mod defense {
    use super::PlannerError;

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Grant {
        pub route: String,
        pub trigger: String,
        pub granted_at_secs: u64,
        pub ttl_secs: u64,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub enum Action {
        FreezeRoute { route: String, trigger: String },
        Payout,
        Unpause,
        ChangeOwnMandate,
    }

    pub fn authorize(g: &Grant, a: &Action, now_secs: u64) -> Result<(), PlannerError> {
        match a {
            Action::FreezeRoute { route, trigger } => {
                if *route != g.route || *trigger != g.trigger {
                    return Err(PlannerError::policy_denied(
                        "Freeze route or trigger not preauthorized.",
                    ));
                }
                if now_secs < g.granted_at_secs || now_secs - g.granted_at_secs >= g.ttl_secs {
                    return Err(PlannerError::policy_denied("Defense grant expired."));
                }
                Ok(())
            }
            _ => Err(PlannerError::policy_denied(
                "Action is outside preauthorized defense.",
            )),
        }
    }
}

/// R4 AGT-13: machine messages carry (epoch, sequence, destination, terms) under one tag; strict next-sequence.
pub mod sequence {
    use super::{sha256_hex, PlannerError};

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Message {
        pub epoch: u64,
        pub seq: u64,
        pub destination: String,
        pub terms_digest: String,
        pub tag: String,
    }

    // shortcut: keyed SHA-256 tag stands in for the machine signer's signature; replace with real verification at the signer boundary.
    pub fn tag(key: &[u8], epoch: u64, seq: u64, destination: &str, terms: &str) -> String {
        let mut buf = key.to_vec();
        buf.extend_from_slice(format!("|{epoch}|{seq}|{destination}|{terms}").as_bytes());
        sha256_hex(&buf)
    }

    pub struct Gate {
        key: Vec<u8>,
        epoch: u64,
        destination: String,
        next_seq: u64,
        last: Option<(Message, String)>,
    }

    impl Gate {
        pub fn new(key: &[u8], epoch: u64, destination: &str) -> Self {
            Self {
                key: key.to_vec(),
                epoch,
                destination: destination.to_owned(),
                next_seq: 1,
                last: None,
            }
        }

        /// Returns the result for the message; an exact duplicate of the last accepted message returns the prior result.
        pub fn accept(&mut self, m: &Message, result: &str) -> Result<String, PlannerError> {
            if m.tag != tag(&self.key, m.epoch, m.seq, &m.destination, &m.terms_digest) {
                return Err(PlannerError::policy_denied("Message is unauthenticated."));
            }
            if m.epoch != self.epoch {
                return Err(PlannerError::policy_denied("Message epoch is not current."));
            }
            if m.destination != self.destination {
                return Err(PlannerError::policy_denied("Destination changed."));
            }
            if let Some((prev, prior)) = &self.last {
                if prev.seq == m.seq {
                    if prev == m {
                        return Ok(prior.clone());
                    }
                    return Err(PlannerError::policy_denied(
                        "Sequence reused with different terms.",
                    ));
                }
            }
            if m.seq != self.next_seq {
                return Err(PlannerError::policy_denied("Sequence gap or regression."));
            }
            self.next_seq += 1;
            self.last = Some((m.clone(), result.to_owned()));
            Ok(result.to_owned())
        }
    }
}

/// R4 LIQ-10: rails are compared only inside an identical (asset, direction, action, finality, recovery) class.
pub mod compare {
    use std::collections::BTreeMap;

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct RailOption {
        pub rail: String,
        pub asset: String,
        pub direction: String,
        pub action: String,
        pub finality: String,
        pub recovery_class: String,
        pub total_cost: u128,
        pub secs: u64,
    }

    type Key = (String, String, String, String, String);

    /// Groups with fewer than two options are not comparable and are omitted. Each group sorts by cost, then time, then rail.
    pub fn comparable(opts: &[RailOption]) -> Vec<Vec<RailOption>> {
        let mut groups: BTreeMap<Key, Vec<RailOption>> = BTreeMap::new();
        for o in opts {
            groups
                .entry((
                    o.asset.clone(),
                    o.direction.clone(),
                    o.action.clone(),
                    o.finality.clone(),
                    o.recovery_class.clone(),
                ))
                .or_default()
                .push(o.clone());
        }
        groups
            .into_values()
            .filter(|g| g.len() >= 2)
            .map(|mut g| {
                g.sort_by(|a, b| {
                    (a.total_cost, a.secs, &a.rail).cmp(&(b.total_cost, b.secs, &b.rail))
                });
                g
            })
            .collect()
    }
}

/// R4 LIQ-11: provider reliability counts with explicit window, sample size and denominator.
pub mod provider_stats {
    pub const WINDOW_SECS: u64 = 30 * 86_400;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum Outcome {
        /// Not yet delivered: never counted as success.
        Pending,
        Delivered,
        ActionComplete,
        Unresolved,
        Recovered,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Row {
        pub provider: String,
        pub submitted_at_secs: u64,
        pub outcome: Outcome,
        pub delayed: bool,
    }

    #[derive(Clone, Debug, Default, Eq, PartialEq)]
    pub struct Stats {
        pub window_secs: u64,
        /// Denominator: every submission in the window, whatever its outcome.
        pub submitted: u64,
        pub delivered: u64,
        pub action_complete: u64,
        pub delayed: u64,
        pub unresolved: u64,
        pub recovered: u64,
        pub pending: u64,
    }

    pub fn stats(provider: &str, rows: &[Row], now_secs: u64) -> Stats {
        let mut s = Stats {
            window_secs: WINDOW_SECS,
            ..Stats::default()
        };
        for r in rows.iter().filter(|r| {
            r.provider == provider
                && r.submitted_at_secs <= now_secs
                && now_secs - r.submitted_at_secs < WINDOW_SECS
        }) {
            s.submitted += 1;
            if r.delayed {
                s.delayed += 1;
            }
            match r.outcome {
                Outcome::Pending => s.pending += 1,
                Outcome::Delivered => s.delivered += 1,
                Outcome::ActionComplete => {
                    s.delivered += 1;
                    s.action_complete += 1;
                }
                Outcome::Unresolved => s.unresolved += 1,
                Outcome::Recovered => s.recovered += 1,
            }
        }
        s
    }
}

/// R4 LIQ-06: replenishment proposal when balance (net of pending receipts) is below the reserve floor.
pub mod replenish {
    use super::{parse_amount, PlannerError};

    pub const COOLDOWN_SECS: u64 = 3_600;

    #[derive(Debug, Default)]
    pub struct Gate {
        last_proposed_at: Option<u64>,
    }

    impl Gate {
        pub fn new() -> Self {
            Self::default()
        }

        /// A gate restored from the last stored proposal time.
        pub fn after(last_proposed_at: Option<u64>) -> Self {
            Self { last_proposed_at }
        }

        /// Returns the shortfall to propose, or None. Policy is revalidated on every probe; pending receipts count toward cover.
        pub fn probe(
            &mut self,
            balance: &str,
            pending_receipts: &str,
            floor: &str,
            policy_ok: bool,
            now_secs: u64,
        ) -> Result<Option<u128>, PlannerError> {
            let covered = parse_amount(balance, "replenish.balance")?
                .checked_add(parse_amount(pending_receipts, "replenish.pending")?)
                .ok_or_else(|| PlannerError::invalid_amount("Cover overflow."))?;
            let floor = parse_amount(floor, "replenish.floor")?;
            if !policy_ok || covered >= floor {
                return Ok(None);
            }
            if let Some(t) = self.last_proposed_at {
                if now_secs < t.saturating_add(COOLDOWN_SECS) {
                    return Ok(None);
                }
            }
            self.last_proposed_at = Some(now_secs);
            Ok(Some(floor - covered))
        }
    }
}

/// R4 LIQ-09: per-asset balance forecast from due invoices and unsettled allocations, scored against "unchanged balance".
pub mod forecast {
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Case {
        pub asset: String,
        pub balance: i128,
        pub due_invoices: i128,
        pub unsettled_allocations: i128,
        /// Finalized balance on the held-out date.
        pub actual: i128,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Score {
        pub n: u64,
        pub model_abs_err: u128,
        pub baseline_abs_err: u128,
    }

    /// Outflows (due invoices) reduce the balance; unsettled allocations are inbound.
    pub fn predict(c: &Case) -> i128 {
        c.balance - c.due_invoices + c.unsettled_allocations
    }

    /// Sums of absolute errors (MAE = sum / n); integers keep the comparison exact. Cases of other assets are ignored.
    pub fn score(asset: &str, cases: &[Case]) -> Score {
        let mut s = Score {
            n: 0,
            model_abs_err: 0,
            baseline_abs_err: 0,
        };
        for c in cases.iter().filter(|c| c.asset == asset) {
            s.n += 1;
            s.model_abs_err += predict(c).abs_diff(c.actual);
            s.baseline_abs_err += c.balance.abs_diff(c.actual);
        }
        s
    }

    impl Score {
        /// model MAE < baseline MAE, compared without division.
        pub fn beats_baseline(&self) -> bool {
            self.n > 0 && self.model_abs_err < self.baseline_abs_err
        }
    }
}

/// R4 LIQ-12: a forecast is advisory display data only. It is never an input to `Planner` evaluation or any authorization path.
pub mod backtest {
    use super::forecast::Score;

    pub const MIN_OBSERVATIONS: u64 = 30;

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub enum Verdict {
        Abstain(&'static str),
        /// Advisory only; carries no spend authority.
        Advisory(Score),
    }

    pub fn judge(score: Score) -> Verdict {
        if score.n < MIN_OBSERVATIONS {
            return Verdict::Abstain("fewer than 30 comparable observations");
        }
        if !score.beats_baseline() {
            return Verdict::Abstain("no improvement over unchanged-balance baseline");
        }
        Verdict::Advisory(score)
    }
}

/// R4 AGT-11: MCP tool surface limited to named read/propose tools; no signer, filesystem, URL or secret access.
pub mod mcp {
    use super::PlannerError;

    pub const TOOLS: &[&str] = &[
        "read_balances",
        "read_policy",
        "read_intent",
        "propose_transfer",
        "propose_replenishment",
    ];

    const FORBIDDEN_ARG_KEYS: &[&str] = &[
        "secret",
        "private_key",
        "seed",
        "mnemonic",
        "password",
        "token",
        "api_key",
        "path",
        "file",
        "url",
        "uri",
        "command",
    ];

    /// Authorizes one tool call. Tool names are an exact allowlist; argument keys naming secrets, files or URLs are refused,
    /// as are values that look like URLs or file paths. Prompt text cannot widen this list.
    pub fn authorize(tool: &str, args: &[(&str, &str)]) -> Result<(), PlannerError> {
        if !TOOLS.contains(&tool) {
            return Err(PlannerError::policy_denied(
                "Tool is not in the read/propose allowlist.",
            ));
        }
        for (k, v) in args {
            let key = k.to_ascii_lowercase();
            if FORBIDDEN_ARG_KEYS.iter().any(|f| key.contains(f)) {
                return Err(PlannerError::policy_denied(
                    "Argument names a secret, file or URL capability.",
                ));
            }
            let val = v.to_ascii_lowercase();
            if val.contains("://")
                || val.starts_with('/')
                || val.starts_with("~/")
                || val.contains("..")
            {
                return Err(PlannerError::policy_denied(
                    "Argument value looks like a URL or file path.",
                ));
            }
        }
        Ok(())
    }
}
