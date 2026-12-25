use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::time::Duration;

use orbitra_agent::grants::{
    authorize_proposal, compare_verdicts, derive_grant_id, trace_actor, AuditLog,
    AuthorizeProposalRequest, ProposalAction, TraceStage,
};
use orbitra_agent::{Planner, PlannerSnapshot};
use orbitra_rail_common::{
    Action, AgentProposal, ApprovalRequest, Balance, BalanceObservation, Confirm, Delegation,
    ErrorCode, EvidenceLevel, NetworkId, NewIntent, Phase, PlanRequest, PolicyState, PolicyVersion,
    Prepare, Quote, Role, RouteCapability, RouteId, Rules, Status, Submit, Treasury, User,
};
use orbitra_sdk::poll::{
    derive_idempotency_key, poll_intent, poll_intent_default, IdempotencyGuard, IntentPoller,
    PollOptions, PollRuntime, PollStopReason, SystemPollRuntime, POLL_BACKOFF_AFTER_MS,
    POLL_FAST_INTERVAL_MS, POLL_MAX_DURATION_MS, POLL_SLOW_INTERVAL_MS,
};
use orbitra_sdk::{
    ApproveRequest, Client, CreateIntentRequest, HttpRequest, HttpResponse, IntentConfirmRequest,
    MutationHeaders, OrbitraError, PrepareRequest, ReceiptOutcome, SubmitRequest, Transport,
};

const ORG_ID: &str = "00000000-0000-4000-8000-000000000001";
const TREASURY_ID: &str = "00000000-0000-4000-8000-000000000001";
const ACCOUNT_ID: &str = "00000000-0000-4000-8000-000000000001";
const DEST_ACCOUNT_ID: &str = "00000000-0000-4000-8000-000000000009";
const POLICY_ID: &str = "00000000-0000-4000-8000-000000000001";
const DELEGATION_ID: &str = "00000000-0000-4000-8000-000000000001";
const AGENT_ID: &str = "00000000-0000-4000-8000-000000000010";
const ADMIN_ID: &str = "00000000-0000-4000-8000-000000000020";
const OPERATOR_ID: &str = "00000000-0000-4000-8000-000000000030";
const QUOTE_ID: &str = "00000000-0000-4000-8000-000000000001";
const INTENT_ID: &str = "00000000-0000-4000-8000-000000000001";
const TRACE_ID: &str = "00000000-0000-4000-8000-000000000099";
const HASH_ONE: &str = "0x0000000000000000000000000000000000000000000000000000000000000001";
const CSRF: &str = "0x0000000000000000000000000000000000000000000000000000000000000003";
const TREASURY_ADDR: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
const ADMIN_WALLET: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const OPERATOR_WALLET: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";
const AGENT_WALLET: &str = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const SEPOLIA_BEN: &str = "0x1212121212121212121212121212121212121212";
const STELLAR_USDC: &str =
    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const SEPOLIA_USDC: &str = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const STELLAR_XLM: &str = "stellar:testnet/native/XLM";

fn base_users() -> (User, User, User) {
    let agent = User {
        id: AGENT_ID.to_owned(),
        org_id: ORG_ID.to_owned(),
        wallet: AGENT_WALLET.to_owned(),
        role: Role::Agent,
        enabled: true,
    };
    let admin = User {
        id: ADMIN_ID.to_owned(),
        org_id: ORG_ID.to_owned(),
        wallet: ADMIN_WALLET.to_owned(),
        role: Role::Admin,
        enabled: true,
    };
    let operator = User {
        id: OPERATOR_ID.to_owned(),
        org_id: ORG_ID.to_owned(),
        wallet: OPERATOR_WALLET.to_owned(),
        role: Role::Operator,
        enabled: true,
    };
    (agent, admin, operator)
}

fn base_bundle() -> (PlanRequest, PlannerSnapshot, Quote, AgentProposal) {
    let (agent, _, _) = base_users();
    let request = PlanRequest {
        delegation_id: DELEGATION_ID.to_owned(),
        account_id: ACCOUNT_ID.to_owned(),
        beneficiary: SEPOLIA_BEN.to_owned(),
        target: "1000000".to_owned(),
    };
    let snapshot = PlannerSnapshot {
        now: "2026-12-18T12:00:30Z".to_owned(),
        treasury: Treasury {
            id: TREASURY_ID.to_owned(),
            org_id: ORG_ID.to_owned(),
            name: "Fixture".to_owned(),
            contract: TREASURY_ADDR.to_owned(),
            epoch: HASH_ONE.to_owned(),
            paused: false,
            created_at: "2026-12-18T12:00:00Z".to_owned(),
        },
        policy: PolicyVersion {
            id: POLICY_ID.to_owned(),
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            version: 1,
            rules: Rules {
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
                approvers: vec![ADMIN_WALLET.to_owned()],
            },
            digest: HASH_ONE.to_owned(),
            state: PolicyState::Active,
        },
        delegation: Delegation {
            id: DELEGATION_ID.to_owned(),
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            user_id: AGENT_ID.to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC.to_owned(),
            cap: "10000000".to_owned(),
            expires_at: "2026-12-18T12:10:00Z".to_owned(),
            revoked: false,
        },
        agent: Some(agent),
        route_capability: RouteCapability {
            route: RouteId::CctpStellarSepoliaUsdcV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: STELLAR_USDC.to_owned(),
            destination_asset: SEPOLIA_USDC.to_owned(),
            actions: vec![Action::ReferenceDeposit],
            evidence: EvidenceLevel::DocVerified,
            available: true,
            reason: "Local fixture enabled".to_owned(),
            checked_at: "2026-12-18T12:00:00Z".to_owned(),
        },
        source_balance: Balance {
            observation: BalanceObservation {
                id: ACCOUNT_ID.to_owned(),
                org_id: ORG_ID.to_owned(),
                treasury_id: TREASURY_ID.to_owned(),
                account_id: ACCOUNT_ID.to_owned(),
                asset: STELLAR_USDC.to_owned(),
                height: "10000000".to_owned(),
                block_hash: HASH_ONE.to_owned(),
                observed: "10000000".to_owned(),
                observed_at: "2026-12-18T12:00:00Z".to_owned(),
            },
            available: "10000000".to_owned(),
            held: "0".to_owned(),
            in_flight: "0".to_owned(),
            received: "0".to_owned(),
            stale: false,
        },
        destination_balance: Balance {
            observation: BalanceObservation {
                id: DEST_ACCOUNT_ID.to_owned(),
                org_id: ORG_ID.to_owned(),
                treasury_id: TREASURY_ID.to_owned(),
                account_id: DEST_ACCOUNT_ID.to_owned(),
                asset: SEPOLIA_USDC.to_owned(),
                height: "7000000".to_owned(),
                block_hash: HASH_ONE.to_owned(),
                observed: "0".to_owned(),
                observed_at: "2026-12-18T12:00:00Z".to_owned(),
            },
            available: "0".to_owned(),
            held: "0".to_owned(),
            in_flight: "0".to_owned(),
            received: "0".to_owned(),
            stale: false,
        },
        committed_inbound: "0".to_owned(),
        used_today: "0".to_owned(),
        held: "0".to_owned(),
        lifetime_dispatched: "0".to_owned(),
        native_balance_available: "5000000".to_owned(),
        existing_proposals: Vec::new(),
    };
    let quote = Quote {
        capacity: None,
        id: QUOTE_ID.to_owned(),
        org_id: ORG_ID.to_owned(),
        treasury_id: TREASURY_ID.to_owned(),
        account_id: ACCOUNT_ID.to_owned(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        asset: STELLAR_USDC.to_owned(),
        gross: "10000000".to_owned(),
        beneficiary: SEPOLIA_BEN.to_owned(),
        action: Action::ReferenceDeposit,
        destination_asset: SEPOLIA_USDC.to_owned(),
        fee: "50000".to_owned(),
        fee_cap: "60000".to_owned(),
        native_asset: STELLAR_XLM.to_owned(),
        native_cap: "5000000".to_owned(),
        minimum: "994000".to_owned(),
        expires_at: "2026-12-18T12:02:00Z".to_owned(),
        snapshot: HASH_ONE.to_owned(),
    };
    let proposal =
        Planner::propose(request.clone(), snapshot.clone(), quote.clone()).expect("valid proposal");
    (request, snapshot, quote, proposal)
}

fn auth_req(
    action: ProposalAction,
    actor: User,
    snap: &PlannerSnapshot,
    proposal: &AgentProposal,
    quote: &Quote,
) -> AuthorizeProposalRequest {
    AuthorizeProposalRequest {
        now: snap.now.clone(),
        action,
        actor,
        treasury: snap.treasury.clone(),
        policy: snap.policy.clone(),
        delegation: snap.delegation.clone(),
        proposal: proposal.clone(),
        quote: quote.clone(),
        source_observation_at: snap.source_balance.observation.observed_at.clone(),
        destination_observation_at: snap.destination_balance.observation.observed_at.clone(),
        proposal_declined: false,
        nonce: HASH_ONE.to_owned(),
        used_nonces: Vec::new(),
        trace_id: TRACE_ID.to_owned(),
    }
}

#[test]
fn t_027_revoked_agent_tries_approval_denied_with_immutable_audit() {
    let (_req, mut snap, quote, proposal) = base_bundle();
    let (mut agent, admin, _) = base_users();
    let mut log = AuditLog::new();

    // 1. Even an active agent CANNOT approve, prepare, or submit
    let err_approve = authorize_proposal(
        auth_req(
            ProposalAction::Approve,
            agent.clone(),
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect_err("agent cannot approve");
    assert_eq!(err_approve.http_status, 403);
    assert_eq!(err_approve.code, ErrorCode::Forbidden);
    assert_eq!(log.events().len(), 1);
    assert!(log.verify_chain());

    // 2. Revoked agent/delegation tries intent creation or approval -> 403 FORBIDDEN + immutable audit
    snap.delegation.revoked = true;
    agent.enabled = false;
    let err_revoked = authorize_proposal(
        auth_req(
            ProposalAction::Approve,
            agent.clone(),
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect_err("revoked agent approval must deny with FORBIDDEN");
    assert_eq!(err_revoked.http_status, 403);
    assert_eq!(err_revoked.code, ErrorCode::Forbidden);

    let err_revoked_create = authorize_proposal(
        auth_req(
            ProposalAction::CreateIntent,
            agent,
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect_err("revoked delegation create_intent must deny with FORBIDDEN");
    assert_eq!(err_revoked_create.http_status, 403);
    assert_eq!(err_revoked_create.code, ErrorCode::Forbidden);

    assert_eq!(log.events().len(), 3);
    assert!(log.verify_chain());
    assert_eq!(log.events()[1].previous, log.events()[0].digest);
    assert_eq!(log.events()[2].previous, log.events()[1].digest);

    // 3. Tampering breaks audit chain integrity
    let mut tampered = log.events().to_vec();
    tampered[1].kind = "agent.grant.authorized.approve".to_owned();
    assert!(AuditLog::from_existing(tampered).is_err());

    // 4. Proposing identity cannot approve even if role is spoofed, while distinct listed ADMIN succeeds on active grant
    snap.delegation.revoked = false;
    let mut self_approver = admin.clone();
    self_approver.id = AGENT_ID.to_owned();
    let err_self = authorize_proposal(
        auth_req(
            ProposalAction::Approve,
            self_approver,
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect_err("proposing identity cannot approve");
    assert_eq!(err_self.code, ErrorCode::Forbidden);

    let ok_admin = authorize_proposal(
        auth_req(ProposalAction::Approve, admin, &snap, &proposal, &quote),
        &mut log,
    )
    .expect("distinct listed admin approval succeeds");
    assert_eq!(ok_admin.effective_deadline, "2026-12-18T12:02:00Z");
    assert_eq!(
        ok_admin.grant_id,
        derive_grant_id(ORG_ID, DELEGATION_ID).expect("valid grant id")
    );
    let appended = log.append(
        ORG_ID,
        TREASURY_ID,
        ADMIN_ID,
        "agent.grant.custom.recorded",
        HASH_ONE,
        "00000000-0000-4000-8000-000000000099",
        "2026-12-18T12:01:02Z",
    );
    assert_eq!(appended.digest, log.last_digest());
    assert!(log.verify_chain());
}

#[test]
fn t_027_expired_grants_stale_quotes_and_declined_proposals_cannot_execute() {
    let (_req, mut snap, mut quote, proposal) = base_bundle();
    let (agent, _, operator) = base_users();
    let mut log = AuditLog::new();

    // Expired delegation
    snap.delegation.expires_at = "2026-12-18T12:00:30Z".to_owned();
    let err_exp = authorize_proposal(
        auth_req(
            ProposalAction::CreateIntent,
            agent.clone(),
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect_err("expired delegation cannot execute");
    assert_eq!(err_exp.code, ErrorCode::PolicyDenied);

    // Expired quote
    snap.delegation.expires_at = "2026-12-18T12:10:00Z".to_owned();
    quote.expires_at = "2026-12-18T12:00:30Z".to_owned();
    let err_quote = authorize_proposal(
        auth_req(
            ProposalAction::Prepare,
            operator.clone(),
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect_err("stale quote cannot execute");
    assert_eq!(err_quote.http_status, 409);
    assert_eq!(err_quote.code, ErrorCode::StaleQuote);

    // Declined proposal or reused nonce
    quote.expires_at = "2026-12-18T12:02:00Z".to_owned();
    let mut declined = auth_req(
        ProposalAction::CreateIntent,
        agent.clone(),
        &snap,
        &proposal,
        &quote,
    );
    declined.proposal_declined = true;
    let err_declined =
        authorize_proposal(declined, &mut log).expect_err("declined proposal cannot execute");
    assert_eq!(err_declined.code, ErrorCode::PolicyDenied);

    let mut replay = auth_req(ProposalAction::Prepare, operator, &snap, &proposal, &quote);
    replay.used_nonces = vec![HASH_ONE.to_owned()];
    let err_replay = authorize_proposal(replay, &mut log).expect_err("used nonce cannot execute");
    assert_eq!(err_replay.code, ErrorCode::PolicyDenied);

    // Valid grant authorization clamps deadline to min(quote, policy end, next UTC midnight, delegation)
    snap.delegation.expires_at = "2026-12-19T02:00:00Z".to_owned();
    quote.expires_at = "2026-12-19T01:00:00Z".to_owned();
    let ok = authorize_proposal(
        auth_req(
            ProposalAction::CreateIntent,
            agent,
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect("valid authorization succeeds");
    // Next UTC midnight after 2026-12-18T12:00:30Z is 2026-12-19T00:00:00Z
    assert_eq!(ok.effective_deadline, "2026-12-19T00:00:00Z");
    assert!(log.verify_chain());
}

struct FakePollRuntime {
    now_ms: Cell<u64>,
    hidden: Cell<bool>,
    sleeps: RefCell<Vec<u64>>,
}

impl FakePollRuntime {
    fn new(start_ms: u64) -> Self {
        Self {
            now_ms: Cell::new(start_ms),
            hidden: Cell::new(false),
            sleeps: RefCell::new(Vec::new()),
        }
    }
}

impl PollRuntime for &FakePollRuntime {
    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }

    fn sleep(&self, duration: Duration) {
        let ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
        self.sleeps.borrow_mut().push(ms);
        self.now_ms.set(self.now_ms.get().saturating_add(ms));
    }

    fn is_hidden(&self) -> bool {
        self.hidden.get()
    }
}

struct MockTransport<'a> {
    handler: Box<dyn Fn(HttpRequest) -> Result<HttpResponse, OrbitraError> + 'a>,
}

impl<'a> Transport for MockTransport<'a> {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        (self.handler)(request)
    }
}

#[test]
fn t_027_poll_intent_cadence_backoff_30m_timeout_hidden_tab_and_manual_resume() {
    let status_state = RefCell::new(Status::Pending);
    let transport = MockTransport {
        handler: Box::new(|req| {
            if req.url.ends_with("/timeline") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"items\":[{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"subjectId\":\"{INTENT_ID}\",\"machine\":\"source\",\"prior\":\"NONE\",\"next\":\"PENDING\",\"actor\":\"OPERATOR\",\"type\":\"orbitra.source.pending.v1\",\"revision\":1,\"evidenceId\":\"{HASH_ONE}\",\"attempt\":1,\"effectiveAt\":\"2026-12-18T12:00:10Z\",\"observedAt\":\"2026-12-18T12:00:15Z\"}}],\"next\":\"END\"}}"
                    ),
                });
            }
            if req.url.ends_with("/receipt") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"intentId\":\"{INTENT_ID}\",\"messageId\":\"{INTENT_ID}\",\"txId\":\"{INTENT_ID}\",\"asset\":\"{SEPOLIA_USDC}\",\"actual\":\"995000\",\"fee\":\"5000\",\"beneficiary\":\"{SEPOLIA_BEN}\",\"observedAt\":\"2026-12-18T12:31:00Z\"}}"
                    ),
                });
            }
            let st = match *status_state.borrow() {
                Status::Completed => "COMPLETED",
                _ => "PENDING",
            };
            Ok(HttpResponse {
                status: 200,
                headers: BTreeMap::new(),
                body: format!(
                    "{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"treasuryId\":\"{TREASURY_ID}\",\"quoteId\":\"{QUOTE_ID}\",\"policyId\":\"{POLICY_ID}\",\"proposerId\":\"{AGENT_ID}\",\"nonce\":\"{HASH_ONE}\",\"digest\":\"{HASH_ONE}\",\"deadline\":\"2026-12-18T12:35:00Z\",\"status\":\"{st}\",\"revision\":1}}"
                ),
            })
        }),
    };
    let client = Client::new("http://127.0.0.1:8087", &transport).expect("valid loopback");
    let rt = FakePollRuntime::new(1_797_595_200_000);
    let mut poller = IntentPoller::new(&client, PollOptions::new(INTENT_ID), &rt);

    let timeout_snap = poller.start().expect("30m poll completes cleanly");
    assert_eq!(timeout_snap.stop_reason, PollStopReason::Timeout);
    assert_eq!(
        timeout_snap.last_observed_at.as_deref(),
        Some("2026-12-18T12:00:15Z")
    );
    assert_eq!(timeout_snap.transitions.len(), 1);
    assert_eq!(timeout_snap.elapsed_ms, POLL_MAX_DURATION_MS);

    let sleeps = rt.sleeps.borrow().clone();
    // First 24 intervals (elapsed 0..115s < 120s) are 5000ms, then switches to 30000ms
    assert_eq!(sleeps[0], POLL_FAST_INTERVAL_MS);
    assert_eq!(sleeps[23], POLL_FAST_INTERVAL_MS);
    assert_eq!(sleeps[24], POLL_SLOW_INTERVAL_MS);
    assert!(sleeps.iter().sum::<u64>() == POLL_MAX_DURATION_MS);
    const {
        assert!(POLL_BACKOFF_AFTER_MS == 120_000);
    }

    // Manual resume resets timer and completes once status reaches COMPLETED
    *status_state.borrow_mut() = Status::Completed;
    let resumed_snap = poller.resume().expect("manual resume fetches receipt");
    assert_eq!(resumed_snap.stop_reason, PollStopReason::Terminal);
    assert_eq!(resumed_snap.receipt_http_status, Some(200));
    match resumed_snap.receipt {
        Some(ReceiptOutcome::Finalized(r)) => {
            assert_eq!(r.actual, "995000");
            assert_eq!(r.fee, "5000");
        }
        other => panic!("expected finalized receipt, got {other:?}"),
    }

    // poll_intent_default with SystemPollRuntime terminates immediately on COMPLETED intent
    let default_snap = poll_intent_default(&client, INTENT_ID).expect("default poll succeeds");
    assert_eq!(default_snap.stop_reason, PollStopReason::Terminal);
    assert!(SystemPollRuntime.now_ms() > 0);
    SystemPollRuntime.sleep(Duration::ZERO);

    // Manual stop() halts poller cleanly and exposes snapshot/runtime
    let stopper_rt = FakePollRuntime::new(1_797_595_200_000);
    let mut stopper = IntentPoller::new(&client, PollOptions::new(INTENT_ID), &stopper_rt);
    assert_eq!(stopper.snapshot().stop_reason, PollStopReason::Running);
    assert_eq!(stopper.runtime().now_ms(), 1_797_595_200_000);
    stopper.stop();
    assert_eq!(stopper.snapshot().stop_reason, PollStopReason::ManualStop);
    let stopped_snap = stopper.poll_once().expect("manual stop returns snapshot");
    assert_eq!(stopped_snap.stop_reason, PollStopReason::ManualStop);
    assert_eq!(stopped_snap.poll_count, 0);

    // Hidden tab stops polling immediately
    let rt_hidden = FakePollRuntime::new(1_797_595_200_000);
    rt_hidden.hidden.set(true);
    let hidden_snap =
        poll_intent(&client, PollOptions::new(INTENT_ID), &rt_hidden).expect("hidden stop");
    assert_eq!(hidden_snap.stop_reason, PollStopReason::HiddenTab);
    assert_eq!(hidden_snap.poll_count, 0);
}

#[test]
fn t_027_timeline_deduplication_and_idempotency_guard() {
    // Timeline pagination replay deduplicates (revision, id)
    let page_calls = Cell::new(0u32);
    let transport = MockTransport {
        handler: Box::new(|req| {
            if req.url.contains("/timeline") {
                let n = page_calls.get();
                page_calls.set(n + 1);
                if req.url.contains("cursor=c2") {
                    return Ok(HttpResponse {
                        status: 200,
                        headers: BTreeMap::new(),
                        body: format!(
                            "{{\"items\":[{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"subjectId\":\"{INTENT_ID}\",\"machine\":\"proposal\",\"prior\":\"NONE\",\"next\":\"DRAFT\",\"actor\":\"AGENT\",\"type\":\"orbitra.proposal.draft.v1\",\"revision\":1,\"evidenceId\":\"{HASH_ONE}\",\"attempt\":1,\"effectiveAt\":\"2026-12-18T12:00:00Z\",\"observedAt\":\"2026-12-18T12:00:00Z\"}},{{\"id\":\"00000000-0000-4000-8000-000000000002\",\"orgId\":\"{ORG_ID}\",\"subjectId\":\"{INTENT_ID}\",\"machine\":\"proposal\",\"prior\":\"DRAFT\",\"next\":\"COMPLETED\",\"actor\":\"INDEXER\",\"type\":\"orbitra.action.completed.v1\",\"revision\":2,\"evidenceId\":\"{HASH_ONE}\",\"attempt\":1,\"effectiveAt\":\"2026-12-18T12:00:05Z\",\"observedAt\":\"2026-12-18T12:00:05Z\"}}],\"next\":\"END\"}}"
                        ),
                    });
                }
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"items\":[{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"subjectId\":\"{INTENT_ID}\",\"machine\":\"proposal\",\"prior\":\"NONE\",\"next\":\"DRAFT\",\"actor\":\"AGENT\",\"type\":\"orbitra.proposal.draft.v1\",\"revision\":1,\"evidenceId\":\"{HASH_ONE}\",\"attempt\":1,\"effectiveAt\":\"2026-12-18T12:00:00Z\",\"observedAt\":\"2026-12-18T12:00:00Z\"}}],\"next\":\"c2\"}}"
                    ),
                });
            }
            Ok(HttpResponse {
                status: 200,
                headers: BTreeMap::new(),
                body: format!(
                    "{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"treasuryId\":\"{TREASURY_ID}\",\"quoteId\":\"{QUOTE_ID}\",\"policyId\":\"{POLICY_ID}\",\"proposerId\":\"{AGENT_ID}\",\"nonce\":\"{HASH_ONE}\",\"digest\":\"{HASH_ONE}\",\"deadline\":\"2026-12-18T12:02:00Z\",\"status\":\"COMPLETED\",\"revision\":2}}"
                ),
            })
        }),
    };
    let client = Client::new("http://localhost:8087", &transport).expect("valid localhost");
    let rt = FakePollRuntime::new(1_797_595_200_000);
    let snap = poll_intent(
        &client,
        PollOptions {
            fetch_receipt: false,
            ..PollOptions::new(INTENT_ID)
        },
        &rt,
    )
    .expect("deduplicated timeline poll succeeds");
    assert_eq!(snap.transitions.len(), 2);
    assert_eq!(snap.transitions[0].revision, 1);
    assert_eq!(snap.transitions[1].revision, 2);

    // Deterministic idempotency key and mismatch detection
    let k1 = derive_idempotency_key("createIntent", INTENT_ID, HASH_ONE, 1);
    let k2 = derive_idempotency_key("createIntent", INTENT_ID, HASH_ONE, 1);
    let k3 = derive_idempotency_key("createIntent", INTENT_ID, HASH_ONE, 2);
    assert_eq!(k1, k2);
    assert_ne!(k1, k3);
    assert_eq!(k1.len(), 36);

    let mut guard: IdempotencyGuard<String> = IdempotencyGuard::new();
    let calls = Cell::new(0u32);
    let res1 = guard
        .execute("createIntent", &k1, "{\"quoteId\":\"1\"}", |_| {
            calls.set(calls.get() + 1);
            Ok("intent-1".to_owned())
        })
        .expect("initial call succeeds");
    let res2 = guard
        .execute("createIntent", &k1, "{\"quoteId\":\"1\"}", |_| {
            calls.set(calls.get() + 1);
            Ok("should-not-run".to_owned())
        })
        .expect("identical replay returns cached result");
    assert_eq!(res1, "intent-1");
    assert_eq!(res2, "intent-1");
    assert_eq!(calls.get(), 1);

    let err_mismatch = guard
        .execute("createIntent", &k1, "{\"quoteId\":\"2\"}", |_| {
            Ok("bad".to_owned())
        })
        .expect_err("conflicting body with same key must fail with 409 IDEMPOTENCY_MISMATCH");
    assert_eq!(err_mismatch.status, 409);
    assert_eq!(err_mismatch.error.code, ErrorCode::IdempotencyMismatch);
}

#[test]
fn t_027_api_integration_planner_grant_create_intent_and_poll_receipt() {
    let (_req, snap, quote, proposal) = base_bundle();
    let (agent, admin, operator) = base_users();
    let mut log = AuditLog::new();

    // Step 1: Authorize agent proposal -> CreateIntent
    let auth_create = authorize_proposal(
        auth_req(
            ProposalAction::CreateIntent,
            agent,
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect("agent grant creation authorized");

    // Step 2: Authorize human operator evaluation -> Evaluate
    let _auth_evaluate = authorize_proposal(
        auth_req(
            ProposalAction::Evaluate,
            operator.clone(),
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect("human operator evaluate authorized");

    // Step 3: Authorize human admin approval -> Approve
    let _auth_approve = authorize_proposal(
        auth_req(ProposalAction::Approve, admin, &snap, &proposal, &quote),
        &mut log,
    )
    .expect("human admin approval authorized");

    // Step 4: Authorize human operator prepare/submit -> Prepare & Submit
    let _auth_prepare = authorize_proposal(
        auth_req(
            ProposalAction::Prepare,
            operator.clone(),
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect("human operator prepare authorized");
    let _auth_submit = authorize_proposal(
        auth_req(ProposalAction::Submit, operator, &snap, &proposal, &quote),
        &mut log,
    )
    .expect("human operator submit authorized");

    // Step 4: Execute API sequence via orbitra_sdk::Client and poll_intent to COMPLETED
    let stage = Cell::new(0u32);
    let transport = MockTransport {
        handler: Box::new(|req| {
            let path = req.url.strip_prefix("https://orbitra.example").unwrap();
            if path.ends_with("/intents") && req.method == orbitra_sdk::HttpMethod::Post {
                return Ok(HttpResponse {
                    status: 201,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"treasuryId\":\"{TREASURY_ID}\",\"quoteId\":\"{QUOTE_ID}\",\"policyId\":\"{POLICY_ID}\",\"proposerId\":\"{AGENT_ID}\",\"nonce\":\"{HASH_ONE}\",\"digest\":\"{HASH_ONE}\",\"deadline\":\"{}\",\"status\":\"DRAFT\",\"revision\":1}}",
                        auth_create.effective_deadline
                    ),
                });
            }
            if path.ends_with("/evaluate") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"allowed\":true,\"reasons\":[\"Policy ok\"],\"snapshot\":\"{HASH_ONE}\"}}"
                    ),
                });
            }
            if path.ends_with("/approvals") || path.ends_with("/prepare") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"id\":\"{INTENT_ID}\",\"phase\":\"APPROVE\",\"network\":\"stellar:testnet\",\"signer\":\"{ADMIN_WALLET}\",\"unsigned\":\"Zml4dHVyZQ==\",\"digest\":\"{HASH_ONE}\",\"expiresAt\":\"2026-12-18T12:02:00Z\"}}"
                    ),
                });
            }
            if path.ends_with("/submit") {
                return Ok(HttpResponse {
                    status: 202,
                    headers: BTreeMap::new(),
                    body: format!("{{\"id\":\"{INTENT_ID}\",\"accepted\":true}}"),
                });
            }
            if path.ends_with("/timeline") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"items\":[{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"subjectId\":\"{INTENT_ID}\",\"machine\":\"action\",\"prior\":\"ACTION_PENDING\",\"next\":\"COMPLETED\",\"actor\":\"INDEXER\",\"type\":\"orbitra.action.completed.v1\",\"revision\":8,\"evidenceId\":\"{HASH_ONE}\",\"attempt\":1,\"effectiveAt\":\"2026-12-18T12:00:40Z\",\"observedAt\":\"2026-12-18T12:00:40Z\"}}],\"next\":\"END\"}}"
                    ),
                });
            }
            if path.ends_with("/receipt") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"intentId\":\"{INTENT_ID}\",\"messageId\":\"{INTENT_ID}\",\"txId\":\"{INTENT_ID}\",\"asset\":\"{SEPOLIA_USDC}\",\"actual\":\"995000\",\"fee\":\"5000\",\"beneficiary\":\"{SEPOLIA_BEN}\",\"observedAt\":\"2026-12-18T12:00:40Z\"}}"
                    ),
                });
            }
            let st = if stage.get() == 0 {
                stage.set(1);
                "PENDING"
            } else {
                "COMPLETED"
            };
            Ok(HttpResponse {
                status: 200,
                headers: BTreeMap::new(),
                body: format!(
                    "{{\"id\":\"{INTENT_ID}\",\"orgId\":\"{ORG_ID}\",\"treasuryId\":\"{TREASURY_ID}\",\"quoteId\":\"{QUOTE_ID}\",\"policyId\":\"{POLICY_ID}\",\"proposerId\":\"{AGENT_ID}\",\"nonce\":\"{HASH_ONE}\",\"digest\":\"{HASH_ONE}\",\"deadline\":\"{}\",\"status\":\"{st}\",\"revision\":8}}",
                    auth_create.effective_deadline
                ),
            })
        }),
    };

    let client = Client::new("https://orbitra.example", &transport)
        .expect("valid https")
        .with_csrf(CSRF);
    let idem_create = derive_idempotency_key("createIntent", &proposal.id, HASH_ONE, 1);
    let created = client
        .create_intent(CreateIntentRequest {
            treasury_id: TREASURY_ID.to_owned(),
            headers: MutationHeaders {
                idempotency_key: Some(idem_create),
                csrf: None,
            },
            body: NewIntent {
                quote_id: quote.id,
                policy_id: POLICY_ID.to_owned(),
                nonce: HASH_ONE.to_owned(),
            },
        })
        .expect("create_intent succeeds");
    assert_eq!(created.status(), 201);

    let evaluated = client
        .evaluate(IntentConfirmRequest {
            intent_id: created.id.clone(),
            headers: MutationHeaders::default(),
            body: Confirm {
                digest: created.digest.clone(),
            },
        })
        .expect("evaluate succeeds");
    assert!(evaluated.allowed);

    let _approved = client
        .approve(ApproveRequest {
            intent_id: created.id.clone(),
            headers: MutationHeaders::default(),
            body: ApprovalRequest {
                digest: created.digest.clone(),
                approve: true,
            },
        })
        .expect("approve succeeds");

    let prepared = client
        .prepare(PrepareRequest {
            intent_id: created.id.clone(),
            headers: MutationHeaders::default(),
            body: Prepare {
                phase: Phase::Dispatch,
                digest: created.digest.clone(),
            },
        })
        .expect("prepare succeeds");

    let submitted = client
        .submit(SubmitRequest {
            intent_id: created.id.clone(),
            headers: MutationHeaders::default(),
            body: Submit {
                preparation_id: prepared.id.clone(),
                network: NetworkId::StellarTestnet,
                tx_hash: HASH_ONE.to_owned(),
            },
        })
        .expect("submit succeeds");
    assert_eq!(submitted.status(), 202);

    let rt = FakePollRuntime::new(1_797_595_200_000);
    let polled = poll_intent(&client, PollOptions::new(created.id.clone()), &rt)
        .expect("poll_intent completes cleanly");
    assert_eq!(polled.stop_reason, PollStopReason::Terminal);
    assert_eq!(polled.poll_count, 2);
    assert!(matches!(polled.receipt, Some(ReceiptOutcome::Finalized(_))));
    assert!(log.verify_chain());
}

const OTHER_DELEGATION_ID: &str = "00000000-0000-4000-8000-000000000002";
const OTHER_AGENT_ID: &str = "00000000-0000-4000-8000-000000000011";

#[test]
fn agt_01_actor_scoped_identity_and_new_delegate_is_proposal_only() {
    let (req, snap, quote, proposal) = base_bundle();
    let (agent, admin, operator) = base_users();

    // Second actor, same treasury and quote: distinct delegation and user => distinct identity.
    let mut snap2 = snap.clone();
    snap2.delegation.id = OTHER_DELEGATION_ID.to_owned();
    snap2.delegation.user_id = OTHER_AGENT_ID.to_owned();
    let mut agent2 = agent.clone();
    agent2.id = OTHER_AGENT_ID.to_owned();
    snap2.agent = Some(agent2);
    let mut req2 = req.clone();
    req2.delegation_id = OTHER_DELEGATION_ID.to_owned();
    let proposal2 = Planner::propose(req2, snap2, quote.clone()).expect("second actor proposal");
    assert_ne!(proposal.id, proposal2.id);
    assert_ne!(proposal.snapshot, proposal2.snapshot);
    assert_ne!(
        derive_grant_id(ORG_ID, DELEGATION_ID).unwrap(),
        derive_grant_id(ORG_ID, OTHER_DELEGATION_ID).unwrap()
    );

    // New delegate may propose (create/evaluate) and nothing else.
    let mut log = AuditLog::new();
    for ok in [ProposalAction::CreateIntent, ProposalAction::Evaluate] {
        authorize_proposal(
            auth_req(ok, agent.clone(), &snap, &proposal, &quote),
            &mut log,
        )
        .expect("delegate may propose");
    }
    for bad in [
        ProposalAction::Approve,
        ProposalAction::Prepare,
        ProposalAction::Submit,
        ProposalAction::Sign,
        ProposalAction::Admin,
    ] {
        let err = authorize_proposal(
            auth_req(bad, agent.clone(), &snap, &proposal, &quote),
            &mut log,
        )
        .expect_err("delegate must be proposal-only");
        assert_eq!(err.code, ErrorCode::Forbidden, "{bad:?}");
    }
    // Signing is never delegated, even to humans; admin actions need ADMIN.
    for human in [admin.clone(), operator.clone()] {
        let err = authorize_proposal(
            auth_req(ProposalAction::Sign, human, &snap, &proposal, &quote),
            &mut log,
        )
        .expect_err("sign never authorized here");
        assert_eq!(err.code, ErrorCode::Forbidden);
    }
    let err = authorize_proposal(
        auth_req(ProposalAction::Admin, operator, &snap, &proposal, &quote),
        &mut log,
    )
    .expect_err("operator is not admin");
    assert_eq!(err.code, ErrorCode::Forbidden);
    authorize_proposal(
        auth_req(ProposalAction::Admin, admin, &snap, &proposal, &quote),
        &mut log,
    )
    .expect("enabled admin may administer");
    assert!(log.verify_chain());
}

#[test]
fn a71_admin_action_denies_agent_and_disabled_admin_allows_enabled_admin() {
    let (_req, snap, quote, proposal) = base_bundle();
    let (agent, admin, _operator) = base_users();
    let mut disabled = admin.clone();
    disabled.enabled = false;
    // An agent carrying every other admin attribute is still denied: role is the gate.
    let mut agent_admin = admin.clone();
    agent_admin.role = Role::Agent;
    let mut log = AuditLog::new();
    for (who, label) in [
        (agent, "agent"),
        (agent_admin, "agent with admin attributes"),
        (disabled, "disabled admin"),
    ] {
        let err = authorize_proposal(
            auth_req(ProposalAction::Admin, who, &snap, &proposal, &quote),
            &mut log,
        )
        .expect_err(label);
        assert_eq!(err.code, ErrorCode::Forbidden, "{label}");
    }
    authorize_proposal(
        auth_req(ProposalAction::Admin, admin, &snap, &proposal, &quote),
        &mut log,
    )
    .expect("enabled admin");
}

#[test]
fn agt_07_manual_and_delegated_verdicts_are_identical_and_denied_agent_cannot_prepare() {
    let (req, snap, quote, proposal) = base_bundle();

    let ok = compare_verdicts(&req, &snap, &quote);
    assert!(ok.identical());
    assert!(ok.delegated.is_ok());

    // revoked, expired, over-limit: same denial code and message on both paths.
    let mut revoked = snap.clone();
    revoked.delegation.revoked = true;
    let mut expired = snap.clone();
    expired.now = "2026-12-18T12:10:00Z".to_owned();
    let mut over_cap = snap.clone();
    over_cap.delegation.cap = "5000000".to_owned();
    let mut over_quote = quote.clone();
    over_quote.gross = "20000000".to_owned();
    let cases = [
        (&revoked, &quote),
        (&expired, &quote),
        (&over_cap, &quote),
        (&snap, &over_quote),
    ];
    for (i, (s, q)) in cases.iter().enumerate() {
        let v = compare_verdicts(&req, s, q);
        assert!(v.delegated.is_err(), "case {i} must be denied");
        assert!(v.identical(), "case {i} verdicts diverge: {v:?}");
    }
    // Agent-only identity defects stay visible only on the delegated path.
    let mut disabled = snap.clone();
    disabled.agent.as_mut().unwrap().enabled = false;
    assert!(!compare_verdicts(&req, &disabled, &quote).identical());

    // Denied agent: no preparation, no self-approval, and each denial is audited.
    let (agent, _, _) = base_users();
    let mut log = AuditLog::new();
    for a in [ProposalAction::Prepare, ProposalAction::Approve] {
        let err = authorize_proposal(
            auth_req(a, agent.clone(), &revoked, &proposal, &quote),
            &mut log,
        )
        .expect_err("denied agent");
        assert_eq!(err.code, ErrorCode::Forbidden);
    }
    assert_eq!(log.events().len(), 2);
}

#[test]
fn agt_14_actor_trace_spans_proposal_intervention_intent_destination_finance() {
    let (_req, snap, quote, proposal) = base_bundle();
    let (agent, admin, _) = base_users();
    let mut log = AuditLog::new();

    authorize_proposal(
        auth_req(
            ProposalAction::CreateIntent,
            agent,
            &snap,
            &proposal,
            &quote,
        ),
        &mut log,
    )
    .expect("proposal");
    authorize_proposal(
        auth_req(ProposalAction::Approve, admin, &snap, &proposal, &quote),
        &mut log,
    )
    .expect("human approval");

    let partial = trace_actor(&log, TREASURY_ID, AGENT_WALLET, &snap.policy).unwrap();
    assert_eq!(partial.rule_version, 1);
    assert_eq!(partial.rule_digest, HASH_ONE);
    assert_eq!(
        partial.missing,
        vec![
            TraceStage::Intent,
            TraceStage::DestinationEvent,
            TraceStage::FinanceDecision
        ]
    );

    for (actor, kind, ts) in [
        (OPERATOR_WALLET, "intent.created", "2026-12-18T12:01:00Z"),
        (
            "destination-observer",
            "destination.received",
            "2026-12-18T12:05:00Z",
        ),
        (
            ADMIN_WALLET,
            "finance.decision.approved",
            "2026-12-18T12:06:00Z",
        ),
    ] {
        log.append(ORG_ID, TREASURY_ID, actor, kind, HASH_ONE, TRACE_ID, ts);
    }
    let full = trace_actor(&log, TREASURY_ID, AGENT_WALLET, &snap.policy).unwrap();
    assert!(full.missing.is_empty());
    assert_eq!(full.steps.len(), 5);
    assert_eq!(full.steps[0].stage, TraceStage::Proposal);
    assert_eq!(full.steps[1].stage, TraceStage::Intervention);
    // Output carries ids and digests only.
    let dump = format!("{full:?}").to_lowercase();
    assert!(!dump.contains("secret") && !dump.contains("private") && !dump.contains("token"));

    // Other treasury sees nothing; tampered chain is refused.
    let other = trace_actor(
        &log,
        "00000000-0000-4000-8000-0000000000aa",
        AGENT_WALLET,
        &snap.policy,
    )
    .unwrap();
    assert!(other.steps.is_empty());
    let mut events = log.events().to_vec();
    events[0].kind = "agent.grant.authorized.approve".to_owned();
    assert!(AuditLog::from_existing(events).is_err());
}

#[test]
fn risk_12_holds_carry_rule_observation_threshold_age_and_next_step() {
    use orbitra_agent::{evaluate_verdict, VerdictOutcome};
    let (req, mut snap, mut quote, _) = base_bundle();
    snap.policy.rules.per_intent = "25000".to_owned();
    quote.gross = "25001".to_owned();
    let v = evaluate_verdict(&req, &snap, &quote);
    assert_eq!(v.outcome, VerdictOutcome::Hold);
    let h = v
        .holds
        .iter()
        .find(|h| h.rule == "policy.per_intent")
        .expect("per-intent hold");
    assert_eq!(h.observed.as_deref(), Some("25001"));
    assert_eq!(h.threshold.as_deref(), Some("25000"));
    assert_eq!(h.observed_at.as_deref(), Some(snap.now.as_str()));
    assert_eq!(h.evidence_age_secs, Some(0));
    assert!(h.next_step.contains("25000"));
    // exactly at the limit is not a hold for this rule
    quote.gross = "25000".to_owned();
    assert!(evaluate_verdict(&req, &snap, &quote)
        .holds
        .iter()
        .all(|h| h.rule != "policy.per_intent"));

    // stale evidence reports measured age against the 60s threshold
    let (req, mut snap, quote, _) = base_bundle();
    snap.now = "2026-12-18T12:01:30Z".to_owned();
    let v = evaluate_verdict(&req, &snap, &quote);
    let h = v
        .holds
        .iter()
        .find(|h| h.rule == "evidence.source_age")
        .expect("age hold");
    assert_eq!(
        (h.observed.as_deref(), h.threshold.as_deref()),
        (Some("90"), Some("60"))
    );
    assert_eq!(h.evidence_age_secs, Some(90));

    // unknown measurement is never invented
    let (req, snap, mut quote, _) = base_bundle();
    quote.fee_cap = "not-a-number".to_owned();
    let v = evaluate_verdict(&req, &snap, &quote);
    let h = v
        .holds
        .iter()
        .find(|h| h.rule == "policy.fee_cap")
        .expect("unknown hold");
    assert_eq!(h.observed, None);
    assert_eq!(h.threshold.as_deref(), Some("100000"));

    // clean bundle allows; planner-only refusals still surface as a hold
    let (req, snap, quote, _) = base_bundle();
    let v = evaluate_verdict(&req, &snap, &quote);
    assert_eq!(v.outcome, VerdictOutcome::Allow);
    let mut bad = req.clone();
    bad.target = "0".to_owned();
    let v = evaluate_verdict(&bad, &snap, &quote);
    assert!(v
        .holds
        .iter()
        .any(|h| h.rule.starts_with("planner.") && h.observed.is_none()));
}

#[test]
fn risk_12_sdk_decodes_the_exact_agent_wire_verdict() {
    use orbitra_agent::evaluate_verdict;
    let (req, mut snap, mut quote, _) = base_bundle();
    snap.policy.rules.per_intent = "25000".to_owned();
    quote.gross = "25001".to_owned();
    quote.fee_cap = "bad".to_owned();
    let v = evaluate_verdict(&req, &snap, &quote);
    let d = orbitra_sdk::json::decode_verdict(&v.to_json()).expect("decode");
    assert!(!d.allowed);
    assert_eq!(d.config_digest, v.config_digest);
    assert_eq!(d.holds.len(), v.holds.len());
    for (a, b) in d.holds.iter().zip(&v.holds) {
        assert_eq!(
            (&a.rule, &a.observed, &a.threshold),
            (&b.rule, &b.observed, &b.threshold)
        );
        assert_eq!(a.evidence_age_secs.map(u64::from), b.evidence_age_secs);
    }
    // contradictory outcome and unknown schema are rejected
    let tampered = v.to_json().replace("\"HOLD\"", "\"ALLOW\"");
    assert!(orbitra_sdk::json::decode_verdict(&tampered).is_err());
    let future = v.to_json().replacen("\"schema\":1", "\"schema\":2", 1);
    assert!(orbitra_sdk::json::decode_verdict(&future).is_err());
}

#[test]
fn risk_18_replay_uses_original_config_and_changed_rules_make_a_distinct_verdict() {
    use orbitra_agent::{ArchivedVerdict, VerdictOutcome};
    let (req, snap, quote, _) = base_bundle();
    let archived = ArchivedVerdict::archive(req, snap.clone(), quote);
    assert_eq!(archived.verdict.outcome, VerdictOutcome::Allow);
    assert_eq!(
        archived.replay(),
        archived.verdict,
        "replay is deterministic"
    );

    // same policy: original returned, no new verdict
    assert_eq!(archived.reevaluate(snap.policy.clone()), archived.verdict);

    // tightened rule: distinct digest, original reason and time preserved, no stale allow
    let mut tighter = snap.policy.clone();
    tighter.rules.per_intent = "5000000".to_owned();
    let changed = archived.reevaluate(tighter);
    assert_eq!(changed.outcome, VerdictOutcome::Hold);
    assert_ne!(changed.config_digest, archived.verdict.config_digest);
    assert!(changed.holds.iter().any(|h| h.rule == "policy.per_intent"
        && h.threshold.as_deref() == Some("5000000")
        && h.observed.as_deref() == Some("10000000")));
    let orig = changed.supersedes.as_deref().expect("supersedes original");
    assert_eq!(orig, &archived.verdict);
    assert_eq!(orig.outcome, VerdictOutcome::Allow);
    assert_eq!(orig.evaluated_at, archived.verdict.evaluated_at);
    // archive itself is untouched and still replays to the original
    assert_eq!(archived.replay(), archived.verdict);
}
