use crate::{
    format_rfc3339_utc, parse_rfc3339_utc, sha256_hex, PlanEvaluation, Planner, PlannerError,
    PlannerSnapshot,
};
use orbitra_rail_common::{
    AgentProposal, AuditEvent, Delegation, ErrorCode, Hash, Id, PlanRequest, PolicyState,
    PolicyVersion, Quote, Role, Time, Treasury, User,
};

const OBSERVATION_MAX_AGE_SECS: u64 = 60;
const ZERO_HASH: &str = "0x0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProposalAction {
    CreateIntent,
    Evaluate,
    Approve,
    Prepare,
    Submit,
    /// Wallet signing is never delegated: always denied here.
    Sign,
    /// Treasury administration (policy, delegation, pause): ADMIN only.
    Admin,
}

impl ProposalAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CreateIntent => "create_intent",
            Self::Evaluate => "evaluate",
            Self::Approve => "approve",
            Self::Prepare => "prepare",
            Self::Submit => "submit",
            Self::Sign => "sign",
            Self::Admin => "admin",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditLog {
    events: Vec<AuditEvent>,
}

impl Default for AuditLog {
    fn default() -> Self {
        Self::new()
    }
}

impl AuditLog {
    pub fn new() -> Self {
        Self { events: Vec::new() }
    }

    pub fn from_existing(events: Vec<AuditEvent>) -> Result<Self, PlannerError> {
        let log = Self { events };
        if !log.verify_chain() {
            return Err(PlannerError::invalid_request(
                "Existing audit log chain failed integrity verification.",
            ));
        }
        Ok(log)
    }

    pub fn events(&self) -> &[AuditEvent] {
        &self.events
    }

    pub fn last_digest(&self) -> &str {
        self.events
            .last()
            .map_or(ZERO_HASH, |event| event.digest.as_str())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append(
        &mut self,
        org_id: &str,
        treasury_id: &str,
        actor: &str,
        kind: &str,
        evidence_id: &str,
        trace_id: &str,
        occurred_at: &str,
    ) -> AuditEvent {
        let previous = self.last_digest().to_owned();
        let event = build_audit_event(
            self.events.len() as u64 + 1,
            org_id,
            treasury_id,
            actor,
            kind,
            evidence_id,
            &previous,
            trace_id,
            occurred_at,
        );
        self.events.push(event.clone());
        event
    }

    pub fn verify_chain(&self) -> bool {
        let mut expected_prev = ZERO_HASH.to_owned();
        for (idx, event) in self.events.iter().enumerate() {
            if event.previous != expected_prev {
                return false;
            }
            let expected_digest = compute_audit_digest(
                &event.org_id,
                &event.treasury_id,
                &event.actor,
                &event.kind,
                &event.evidence_id,
                &event.previous,
                &event.trace_id,
                &event.occurred_at,
            );
            if event.digest != expected_digest {
                return false;
            }
            if idx == usize::MAX {
                return false;
            }
            expected_prev = event.digest.clone();
        }
        true
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorizeProposalRequest {
    pub now: Time,
    pub action: ProposalAction,
    pub actor: User,
    pub treasury: Treasury,
    pub policy: PolicyVersion,
    pub delegation: Delegation,
    pub proposal: AgentProposal,
    pub quote: Quote,
    pub source_observation_at: Time,
    pub destination_observation_at: Time,
    pub proposal_declined: bool,
    pub nonce: Hash,
    pub used_nonces: Vec<Hash>,
    pub trace_id: Id,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorizedProposal {
    pub grant_id: Hash,
    pub effective_deadline: Time,
    pub proposal_id: Id,
    pub quote_id: Id,
    pub delegation_id: Id,
    pub proposer_id: Id,
    pub audit_event: AuditEvent,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorizationResult {
    pub decision: Result<AuthorizedProposal, PlannerError>,
    pub audit_event: AuditEvent,
}

pub fn authorize_proposal(
    request: AuthorizeProposalRequest,
    log: &mut AuditLog,
) -> Result<AuthorizedProposal, PlannerError> {
    let outcome = evaluate_proposal_authorization(request, log.last_digest());
    log.events.push(outcome.audit_event.clone());
    outcome.decision
}

pub fn evaluate_proposal_authorization(
    request: AuthorizeProposalRequest,
    previous_digest: &str,
) -> AuthorizationResult {
    let prev = if previous_digest.is_empty() {
        ZERO_HASH
    } else {
        previous_digest
    };
    let seq = sequence_from_digest(prev);

    match validate_authorization(&request) {
        Ok((grant_id, effective_deadline)) => {
            let kind = format!("agent.grant.authorized.{}", request.action.as_str());
            let event = build_audit_event(
                seq,
                &request.treasury.org_id,
                &request.treasury.id,
                &request.actor.wallet,
                &kind,
                &request.proposal.snapshot,
                prev,
                &request.trace_id,
                &request.now,
            );
            let authorized = AuthorizedProposal {
                grant_id,
                effective_deadline,
                proposal_id: request.proposal.id,
                quote_id: request.quote.id,
                delegation_id: request.delegation.id,
                proposer_id: request.delegation.user_id,
                audit_event: event.clone(),
            };
            AuthorizationResult {
                decision: Ok(authorized),
                audit_event: event,
            }
        }
        Err(err) => {
            let kind = match err.code {
                ErrorCode::Forbidden => {
                    format!("agent.grant.forbidden.{}", request.action.as_str())
                }
                ErrorCode::StaleQuote => {
                    format!("agent.grant.stale_quote.{}", request.action.as_str())
                }
                _ => format!("agent.grant.denied.{}", request.action.as_str()),
            };
            let event = build_audit_event(
                seq,
                &request.treasury.org_id,
                &request.treasury.id,
                &request.actor.wallet,
                &kind,
                &request.proposal.snapshot,
                prev,
                &request.trace_id,
                &request.now,
            );
            AuthorizationResult {
                decision: Err(err),
                audit_event: event,
            }
        }
    }
}

fn validate_authorization(
    request: &AuthorizeProposalRequest,
) -> Result<(Hash, Time), PlannerError> {
    let now_secs = parse_rfc3339_utc(&request.now)
        .ok_or_else(|| PlannerError::invalid_request("Invalid now UTC RFC3339 timestamp."))?;

    let is_agent_actor = request.actor.role == Role::Agent;

    // 1. Role and authority matrix enforcement (agents never approve, prepare, or submit)
    match request.action {
        ProposalAction::Approve => {
            if is_agent_actor {
                return Err(forbidden(
                    "Delegated agent cannot approve proposals or intents.",
                ));
            }
            if request.actor.role != Role::Admin || !request.actor.enabled {
                return Err(forbidden(
                    "Proposal approval requires an enabled ADMIN identity.",
                ));
            }
            if request.actor.id == request.delegation.user_id {
                return Err(forbidden(
                    "Approving admin must be distinct from the proposing identity.",
                ));
            }
            if !request
                .policy
                .rules
                .approvers
                .contains(&request.actor.wallet)
            {
                return Err(forbidden(
                    "Signer wallet is not in active policy approvers allowlist.",
                ));
            }
        }
        ProposalAction::Sign => {
            return Err(forbidden(
                "Signing is performed by the human wallet and is never delegated.",
            ));
        }
        ProposalAction::Admin => {
            // Role::Admin already excludes Role::Agent; no separate agent guard.
            if !request.actor.enabled || request.actor.role != Role::Admin {
                return Err(forbidden(
                    "Administrative actions require an enabled human ADMIN.",
                ));
            }
        }
        ProposalAction::Prepare | ProposalAction::Submit => {
            if is_agent_actor {
                return Err(forbidden(
                    "Delegated agent cannot prepare or submit transactions.",
                ));
            }
            if !request.actor.enabled || !matches!(request.actor.role, Role::Operator | Role::Admin)
            {
                return Err(forbidden(
                    "Prepare and submit require an enabled human OPERATOR or ADMIN.",
                ));
            }
        }
        ProposalAction::CreateIntent | ProposalAction::Evaluate => {
            if !request.actor.enabled {
                return Err(forbidden("Actor identity is disabled."));
            }
            if is_agent_actor && request.actor.id != request.delegation.user_id {
                return Err(forbidden("Agent actor does not match delegation userId."));
            }
            if !matches!(
                request.actor.role,
                Role::Agent | Role::Operator | Role::Admin
            ) {
                return Err(forbidden(
                    "Actor role lacks PROPOSER permission for intent creation or evaluation.",
                ));
            }
        }
    }

    // 2. Tenant and object binding checks
    if request.actor.org_id != request.treasury.org_id
        || request.delegation.org_id != request.treasury.org_id
        || request.policy.org_id != request.treasury.org_id
        || request.proposal.org_id != request.treasury.org_id
        || request.quote.org_id != request.treasury.org_id
    {
        return Err(forbidden(
            "Cross-organization authorization attempt denied.",
        ));
    }

    if request.delegation.treasury_id != request.treasury.id
        || request.policy.treasury_id != request.treasury.id
        || request.proposal.treasury_id != request.treasury.id
        || request.quote.treasury_id != request.treasury.id
    {
        return Err(PlannerError::policy_denied(
            "Treasury ID mismatch across delegation, policy, proposal, and quote.",
        ));
    }

    if request.proposal.delegation_id != request.delegation.id
        || request.proposal.quote_id != request.quote.id
    {
        return Err(PlannerError::policy_denied(
            "Proposal does not originate from the supplied delegation and quote.",
        ));
    }

    // 3. Revoked grant check: revoked agent/grant is denied with FORBIDDEN (INV-027)
    if request.delegation.revoked {
        if is_agent_actor
            || matches!(
                request.action,
                ProposalAction::CreateIntent | ProposalAction::Evaluate
            )
        {
            return Err(forbidden(
                "Delegation has been revoked; proposal authorization denied.",
            ));
        }
        return Err(PlannerError::policy_denied(
            "Originating delegation has been revoked; unused proposal invalidated.",
        ));
    }

    // 4. Declined proposal / nonce replay prevention
    if request.proposal_declined {
        return Err(PlannerError::policy_denied(
            "Declined proposal cannot generate another execution.",
        ));
    }
    if request.used_nonces.iter().any(|n| n == &request.nonce) {
        return Err(PlannerError::policy_denied(
            "Nonce has already been used or invalidated.",
        ));
    }

    // 5. Delegation expiration, treasury pause, and policy state/window
    let delegation_expires_at = parse_rfc3339_utc(&request.delegation.expires_at)
        .ok_or_else(|| PlannerError::invalid_request("Invalid delegation.expiresAt."))?;
    if now_secs >= delegation_expires_at {
        return Err(PlannerError::policy_denied(
            "Delegation grant has expired and cannot execute.",
        ));
    }

    if request.treasury.paused {
        return Err(PlannerError::policy_denied("Treasury is paused."));
    }
    if request.policy.state != PolicyState::Active {
        return Err(PlannerError::policy_denied("Policy version is not ACTIVE."));
    }

    let policy_start = parse_rfc3339_utc(&request.policy.rules.start)
        .ok_or_else(|| PlannerError::invalid_request("Invalid policy.rules.start."))?;
    let policy_end = parse_rfc3339_utc(&request.policy.rules.end)
        .ok_or_else(|| PlannerError::invalid_request("Invalid policy.rules.end."))?;
    if now_secs < policy_start || now_secs >= policy_end {
        return Err(PlannerError::policy_denied(
            "Policy active window has expired or not yet started.",
        ));
    }

    if request.delegation.route != request.quote.route
        || request.delegation.asset != request.quote.asset
        || request.policy.rules.asset != request.quote.asset
        || !request.policy.rules.routes.contains(&request.quote.route)
        || !request
            .policy
            .rules
            .beneficiaries
            .contains(&request.quote.beneficiary)
        || !request.policy.rules.actions.contains(&request.quote.action)
    {
        return Err(PlannerError::policy_denied(
            "Quote route, asset, beneficiary, or action violates delegation or policy.",
        ));
    }

    let cap = parse_u128_amount(&request.delegation.cap)?;
    let gross = parse_u128_amount(&request.quote.gross)?;
    if gross == 0 || gross > cap {
        return Err(PlannerError::policy_denied(
            "Quote gross exceeds delegation cap.",
        ));
    }

    // 6. Quote expiry and observation freshness checks
    let quote_expires_at = parse_rfc3339_utc(&request.quote.expires_at)
        .ok_or_else(|| PlannerError::invalid_request("Invalid quote.expiresAt."))?;
    if now_secs >= quote_expires_at {
        return Err(PlannerError::stale_quote(
            "Quote has expired and cannot execute.",
        ));
    }

    let src_obs = parse_rfc3339_utc(&request.source_observation_at)
        .ok_or_else(|| PlannerError::invalid_request("Invalid source observation timestamp."))?;
    let dst_obs = parse_rfc3339_utc(&request.destination_observation_at).ok_or_else(|| {
        PlannerError::invalid_request("Invalid destination observation timestamp.")
    })?;
    if src_obs > now_secs
        || now_secs - src_obs > OBSERVATION_MAX_AGE_SECS
        || dst_obs > now_secs
        || now_secs - dst_obs > OBSERVATION_MAX_AGE_SECS
    {
        return Err(PlannerError::stale_quote(
            "Balance observations are older than 60s; recompute proposal before execution.",
        ));
    }

    // 7. Compute contract Grant ID and clamped deadline
    let grant_id = derive_grant_id(&request.treasury.org_id, &request.delegation.id)?;
    let next_utc_midnight = ((now_secs / 86_400) + 1) * 86_400;
    let deadline_secs = quote_expires_at
        .min(policy_end)
        .min(next_utc_midnight)
        .min(delegation_expires_at);
    if now_secs >= deadline_secs {
        return Err(PlannerError::policy_denied(
            "Effective deadline has passed.",
        ));
    }

    Ok((grant_id, format_rfc3339_utc(deadline_secs)))
}

/// Delegated (agent bound) and manual (no agent identity) verdicts for one input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerdictParity {
    pub delegated: Result<PlanEvaluation, PlannerError>,
    pub manual: Result<PlanEvaluation, PlannerError>,
}

impl VerdictParity {
    /// Same decision, error code and message, or the same evaluation.
    pub fn identical(&self) -> bool {
        self.delegated == self.manual
    }
}

/// Run the one canonical bounded-proposal check for both paths so they cannot drift.
pub fn compare_verdicts(
    request: &PlanRequest,
    snapshot: &PlannerSnapshot,
    quote: &Quote,
) -> VerdictParity {
    let delegated = Planner::evaluate_plan(request.clone(), snapshot.clone(), quote.clone());
    let mut manual_snapshot = snapshot.clone();
    manual_snapshot.agent = None;
    let manual = Planner::evaluate_bounds(request.clone(), manual_snapshot, quote.clone());
    VerdictParity { delegated, manual }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum TraceStage {
    Proposal,
    Intervention,
    Intent,
    DestinationEvent,
    FinanceDecision,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraceStep {
    pub stage: TraceStage,
    pub kind: String,
    pub actor: String,
    pub evidence_id: Hash,
    pub audit_digest: Hash,
    pub occurred_at: Time,
}

/// Actor history built only from the verified audit chain: ids and digests, no credentials.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActorTrace {
    pub actor: String,
    pub rule_version: u64,
    pub rule_digest: Hash,
    pub steps: Vec<TraceStep>,
    /// Stages with no evidence yet. A trace with gaps is never reported complete.
    pub missing: Vec<TraceStage>,
}

/// Follow `agent_wallet` through events sharing its trace ids: proposal, human
/// intervention, `intent.*`, `destination.*` and `finance.*` audit kinds.
pub fn trace_actor(
    log: &AuditLog,
    treasury_id: &str,
    agent_wallet: &str,
    policy: &PolicyVersion,
) -> Result<ActorTrace, PlannerError> {
    if !log.verify_chain() {
        return Err(PlannerError::invalid_request(
            "Audit log chain failed integrity verification.",
        ));
    }
    let in_treasury = |e: &&AuditEvent| e.treasury_id == treasury_id;
    let traces: Vec<&str> = log
        .events()
        .iter()
        .filter(in_treasury)
        .filter(|e| e.actor == agent_wallet && e.kind.starts_with("agent.grant."))
        .map(|e| e.trace_id.as_str())
        .collect();
    let mut steps = Vec::new();
    for e in log.events().iter().filter(in_treasury) {
        if !traces.contains(&e.trace_id.as_str()) {
            continue;
        }
        let by_agent = e.actor == agent_wallet;
        let stage = if e.kind.starts_with("agent.grant.") {
            if by_agent {
                TraceStage::Proposal
            } else {
                TraceStage::Intervention
            }
        } else if e.kind.starts_with("intent.") {
            TraceStage::Intent
        } else if e.kind.starts_with("destination.") {
            TraceStage::DestinationEvent
        } else if e.kind.starts_with("finance.") {
            TraceStage::FinanceDecision
        } else {
            continue;
        };
        steps.push(TraceStep {
            stage,
            kind: e.kind.clone(),
            actor: e.actor.clone(),
            evidence_id: e.evidence_id.clone(),
            audit_digest: e.digest.clone(),
            occurred_at: e.occurred_at.clone(),
        });
    }
    let missing = [
        TraceStage::Proposal,
        TraceStage::Intervention,
        TraceStage::Intent,
        TraceStage::DestinationEvent,
        TraceStage::FinanceDecision,
    ]
    .into_iter()
    .filter(|st| !steps.iter().any(|s| s.stage == *st))
    .collect();
    Ok(ActorTrace {
        actor: agent_wallet.to_owned(),
        rule_version: u64::from(policy.version),
        rule_digest: policy.digest.clone(),
        steps,
        missing,
    })
}

pub fn derive_grant_id(org_id: &str, delegation_id: &str) -> Result<Hash, PlannerError> {
    let org_bytes = parse_uuid_bytes(org_id)?;
    let del_bytes = parse_uuid_bytes(delegation_id)?;
    let mut preimage = Vec::with_capacity(15 + 16 + 16);
    preimage.extend_from_slice(b"ORBITRA/GRANT/1\0");
    preimage.extend_from_slice(&org_bytes);
    preimage.extend_from_slice(&del_bytes);
    Ok(format!("0x{}", sha256_hex(&preimage)))
}

fn forbidden(message: impl Into<String>) -> PlannerError {
    PlannerError {
        http_status: 403,
        code: ErrorCode::Forbidden,
        message: message.into(),
        next_step: "Ask a treasury administrator.".to_owned(),
        retryable: false,
    }
}

fn parse_u128_amount(raw: &str) -> Result<u128, PlannerError> {
    if raw.is_empty() || raw.len() > 38 {
        return Err(PlannerError::invalid_amount("Invalid atomic amount."));
    }
    if raw == "0" {
        return Ok(0);
    }
    let bytes = raw.as_bytes();
    if bytes[0] < b'1' || bytes[0] > b'9' || !bytes[1..].iter().all(|b| b.is_ascii_digit()) {
        return Err(PlannerError::invalid_amount("Invalid atomic amount."));
    }
    raw.parse::<u128>()
        .map_err(|_| PlannerError::invalid_amount("Invalid atomic amount."))
}

fn parse_uuid_bytes(raw: &str) -> Result<[u8; 16], PlannerError> {
    let b = raw.as_bytes();
    if b.len() != 36 || b[8] != b'-' || b[13] != b'-' || b[18] != b'-' || b[23] != b'-' {
        return Err(PlannerError::invalid_request("Invalid UUID format."));
    }
    let hex_only: String = raw.chars().filter(|c| *c != '-').collect();
    if hex_only.len() != 32 {
        return Err(PlannerError::invalid_request("Invalid UUID hex length."));
    }
    let mut out = [0u8; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        let pair = &hex_only[i * 2..i * 2 + 2];
        *slot = u8::from_str_radix(pair, 16)
            .map_err(|_| PlannerError::invalid_request("Invalid UUID hex digit."))?;
    }
    Ok(out)
}

fn sequence_from_digest(prev_digest: &str) -> u64 {
    let tail = prev_digest.strip_prefix("0x").unwrap_or(prev_digest);
    if tail.len() >= 16 {
        u64::from_str_radix(&tail[tail.len() - 16..], 16)
            .unwrap_or(1)
            .wrapping_add(1)
    } else {
        1
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_audit_digest(
    org_id: &str,
    treasury_id: &str,
    actor: &str,
    kind: &str,
    evidence_id: &str,
    previous: &str,
    trace_id: &str,
    occurred_at: &str,
) -> Hash {
    let mut preimage = Vec::new();
    preimage.extend_from_slice(b"ORBITRA/AUDIT/1\0");
    for part in [
        org_id,
        treasury_id,
        actor,
        kind,
        evidence_id,
        previous,
        trace_id,
        occurred_at,
    ] {
        let b = part.as_bytes();
        let len = u32::try_from(b.len()).unwrap_or(u32::MAX);
        preimage.extend_from_slice(&len.to_be_bytes());
        preimage.extend_from_slice(b);
    }
    format!("0x{}", sha256_hex(&preimage))
}

#[allow(clippy::too_many_arguments)]
fn build_audit_event(
    seq: u64,
    org_id: &str,
    treasury_id: &str,
    actor: &str,
    kind: &str,
    evidence_id: &str,
    previous: &str,
    trace_id: &str,
    occurred_at: &str,
) -> AuditEvent {
    let digest = compute_audit_digest(
        org_id,
        treasury_id,
        actor,
        kind,
        evidence_id,
        previous,
        trace_id,
        occurred_at,
    );
    let id_hash = sha256_hex(format!("{seq}:{digest}").as_bytes());
    let id_bytes = id_hash.as_bytes();
    let mut raw = [0u8; 16];
    for (i, slot) in raw.iter_mut().enumerate() {
        let pair = std::str::from_utf8(&id_bytes[i * 2..i * 2 + 2]).unwrap_or("00");
        *slot = u8::from_str_radix(pair, 16).unwrap_or(0);
    }
    raw[6] = (raw[6] & 0x0F) | 0x40;
    raw[8] = (raw[8] & 0x3F) | 0x80;
    let id = format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        raw[0], raw[1], raw[2], raw[3],
        raw[4], raw[5],
        raw[6], raw[7],
        raw[8], raw[9],
        raw[10], raw[11], raw[12], raw[13], raw[14], raw[15]
    );
    AuditEvent {
        id,
        org_id: org_id.to_owned(),
        treasury_id: treasury_id.to_owned(),
        actor: actor.to_owned(),
        kind: kind.to_owned(),
        evidence_id: evidence_id.to_owned(),
        previous: previous.to_owned(),
        digest,
        trace_id: trace_id.to_owned(),
        occurred_at: occurred_at.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grant_id_derivation_is_deterministic_and_scoped() {
        let a = derive_grant_id(
            "00000000-0000-4000-8000-000000000001",
            "00000000-0000-4000-8000-000000000002",
        )
        .expect("valid uuid pair");
        let b = derive_grant_id(
            "00000000-0000-4000-8000-000000000001",
            "00000000-0000-4000-8000-000000000002",
        )
        .expect("valid uuid pair");
        let c = derive_grant_id(
            "00000000-0000-4000-8000-000000000001",
            "00000000-0000-4000-8000-000000000003",
        )
        .expect("valid uuid pair");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.starts_with("0x"));
        assert_eq!(a.len(), 66);
    }

    #[test]
    fn audit_log_starts_from_zero_chain_head() {
        let log = AuditLog::new();
        assert!(log.events().is_empty());
        assert_eq!(log.last_digest(), ZERO_HASH);
    }
}
