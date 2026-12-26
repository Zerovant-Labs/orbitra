use crate::auth::{
    base64_encode, format_utc_rfc3339, hex_lower, hex_prefixed, is_valid_address, is_valid_amount,
    is_valid_asset_id, is_valid_hash, is_valid_stellar_strkey, is_valid_uuid_v4, parse_json_body,
    sha256, ApiError, AuthState, Permission,
};
use crate::prep_r3::{
    check_fee_components, quote_preflight, require_authorization_fresh, verify_signing_payload,
    PayloadExpectation,
};
use crate::treasury::{
    action_code, append_audit, auth_mutation, auth_read_fresh, check_treasury_exists,
    derive_scoped_hash, derive_scoped_uuid, encode_snapshot_cursor, evaluate_policy_predicates,
    is_in_flight, json_private_response, limit_reasons, lookup_idem, network_str, page_response,
    parse_canonical_amount, parse_evm_bytes, parse_hex32, parse_rfc3339_utc_seconds,
    parse_snapshot_query, parse_uuid_bytes, post_ledger, push_intent_transition, push_len_bytes,
    route_code, save_idem, serialize_json_str, stale_quote, state_conflict, submission_unknown_err,
    unsupported_route, BackendState, BackendStore, GovernanceAction, IntentAggregate,
    PreparationRecord, ProposalRow, QuoteRow, AGENT_FRESH_OBS_SECS, ORBAX_ASSET_ID,
    ORBLZ_DEST_ASSET_ID, ORBLZ_SOURCE_ASSET_ID, PREP_TTL_SECS, SEPOLIA_CHAIN_ID,
    SEPOLIA_NATIVE_ASSET_ID, SEPOLIA_USDC_ASSET_ID, STELLAR_NATIVE_ASSET_ID, STELLAR_USDC_ASSET_ID,
};
use axum::{
    extract::Request,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use orbitra_rail_common::{
    Ack, Action, AgentProposal, ApprovalRequest, AttemptState, AuditEvent, BoundIntent, Bucket,
    ChainTransaction, ClaimState, Confirm, DestinationAction, ExecutionAttempt, Intent,
    LedgerEntry, Machine, NetworkId, NewIntent, Outcome, Phase, PlanRequest, PolicyState, Prepare,
    Prepared, ProviderMessage, Quote, QuoteRequest, Reason, Receipt, Recovery, RecoveryClaim,
    Report, ReservationState, Role, RouteId, Status, Submit, Transition, User,
};
use std::collections::BTreeMap;

pub const QUOTE_TTL_SECS: u64 = 120; // spec/route-matrix.yaml quoteSeconds
pub const DEFAULT_INTENT_DEADLINE_SECS: u64 = 3_600;

struct RouteQuoteSpec {
    source_network: NetworkId,
    source_asset: &'static str,
    destination_asset: &'static str,
    native_asset: &'static str,
    require_stellar_beneficiary: bool,
    divisible_by_ten: bool,
    allow_deposit: bool,
    fee: u128,
    native_cap: u128,
}

fn resolve_route_spec(
    req: &QuoteRequest,
    gross: u128,
    trace_id: &str,
) -> Result<RouteQuoteSpec, ApiError> {
    match req.route {
        RouteId::CctpStellarSepoliaUsdcV1 => {
            if !req.gross.is_empty() && !gross.is_multiple_of(10) {
                return Err(ApiError::invalid_amount(trace_id));
            }
            Ok(RouteQuoteSpec {
                source_network: NetworkId::StellarTestnet,
                source_asset: STELLAR_USDC_ASSET_ID,
                destination_asset: SEPOLIA_USDC_ASSET_ID,
                native_asset: STELLAR_NATIVE_ASSET_ID,
                require_stellar_beneficiary: false,
                divisible_by_ten: true,
                allow_deposit: true,
                fee: ((gross / 1_000) / 10) * 10,
                native_cap: 100_000,
            })
        }
        RouteId::CctpSepoliaStellarUsdcV1 => Ok(RouteQuoteSpec {
            source_network: NetworkId::Eip15511155111,
            source_asset: SEPOLIA_USDC_ASSET_ID,
            destination_asset: STELLAR_USDC_ASSET_ID,
            native_asset: SEPOLIA_NATIVE_ASSET_ID,
            require_stellar_beneficiary: true,
            divisible_by_ten: false,
            allow_deposit: false,
            fee: gross / 1_000,
            native_cap: 100_000_000_000_000,
        }),
        RouteId::OftStellarSepoliaOrblzV1 => {
            if !req.gross.is_empty() && !gross.is_multiple_of(10) {
                return Err(ApiError::invalid_amount(trace_id));
            }
            Ok(RouteQuoteSpec {
                source_network: NetworkId::StellarTestnet,
                source_asset: ORBLZ_SOURCE_ASSET_ID,
                destination_asset: ORBLZ_DEST_ASSET_ID,
                native_asset: STELLAR_NATIVE_ASSET_ID,
                require_stellar_beneficiary: false,
                divisible_by_ten: true,
                allow_deposit: false,
                fee: 0,
                native_cap: 100_000,
            })
        }
        RouteId::ItsStellarSepoliaOrbaxV1 => Ok(RouteQuoteSpec {
            source_network: NetworkId::StellarTestnet,
            source_asset: ORBAX_ASSET_ID,
            destination_asset: ORBAX_ASSET_ID,
            native_asset: STELLAR_NATIVE_ASSET_ID,
            require_stellar_beneficiary: false,
            divisible_by_ten: false,
            allow_deposit: false,
            fee: gross / 1_000,
            native_cap: 100_000,
        }),
    }
}

/// The treasury refuses a deadline past the next UTC midnight (contract error `Expired`).
fn intent_deadline(now: u64, policy_end: u64) -> u64 {
    now.saturating_add(DEFAULT_INTENT_DEADLINE_SECS)
        .min(policy_end)
        .min((now / 86_400 + 1) * 86_400)
}

pub(crate) fn route_networks(route: &RouteId) -> (NetworkId, NetworkId) {
    match route {
        RouteId::CctpSepoliaStellarUsdcV1 => (NetworkId::Eip15511155111, NetworkId::StellarTestnet),
        RouteId::CctpStellarSepoliaUsdcV1
        | RouteId::OftStellarSepoliaOrblzV1
        | RouteId::ItsStellarSepoliaOrbaxV1 => {
            (NetworkId::StellarTestnet, NetworkId::Eip15511155111)
        }
    }
}

/// The 20 bytes an intent binds for its beneficiary: the EVM address, or a hash prefix of a Stellar one.
pub fn bound_beneficiary(address: &str) -> [u8; 20] {
    parse_evm_bytes(address).unwrap_or_else(|| {
        let h = sha256(address.as_bytes());
        let mut out = [0u8; 20];
        out.copy_from_slice(&h[..20]);
        out
    })
}

/// Derived from stored quote fields only, so a reload reproduces the bound hash.
pub fn compute_quote_hash(quote: &Quote) -> String {
    derive_scoped_hash(
        b"ORBITRA/QUOTE_HASH/1",
        &[
            &quote.id,
            &quote.treasury_id,
            &quote.account_id,
            &route_code(&quote.route).to_string(),
            &quote.asset,
            &quote.gross,
            &quote.beneficiary,
            &action_code(&quote.action).to_string(),
            &quote.destination_asset,
            &quote.fee,
            &quote.minimum,
            &quote.expires_at,
        ],
    )
}

pub fn compute_intent_digest(bound: &BoundIntent) -> String {
    let mut pre = Vec::with_capacity(512);
    pre.extend_from_slice(b"ORBITRA/INTENT/1\0");
    pre.extend_from_slice(&bound.epoch);
    pre.extend_from_slice(&bound.org);
    push_len_bytes(&mut pre, bound.treasury.as_bytes());
    pre.extend_from_slice(&bound.network_hash);
    pre.extend_from_slice(&bound.version.to_be_bytes());
    pre.extend_from_slice(&bound.policy_hash);
    push_len_bytes(&mut pre, bound.proposer.as_bytes());
    pre.extend_from_slice(&bound.grant_id);
    pre.extend_from_slice(&bound.route.to_be_bytes());
    pre.extend_from_slice(&bound.chain_id.to_be_bytes());
    push_len_bytes(&mut pre, bound.source_asset.as_bytes());
    push_len_bytes(&mut pre, bound.destination_asset.as_bytes());
    pre.extend_from_slice(&bound.gross.to_be_bytes());
    pre.extend_from_slice(&bound.beneficiary);
    pre.extend_from_slice(&bound.action.to_be_bytes());
    pre.extend_from_slice(&bound.handler);
    pre.extend_from_slice(&bound.minimum.to_be_bytes());
    pre.extend_from_slice(&bound.fee_cap.to_be_bytes());
    pre.extend_from_slice(&bound.native_cap.to_be_bytes());
    pre.extend_from_slice(&bound.quote_hash);
    pre.extend_from_slice(&bound.nonce);
    pre.extend_from_slice(&bound.deadline.to_be_bytes());
    hex_prefixed(&sha256(&pre))
}

fn status_to_str(status: &Status) -> &'static str {
    match status {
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

pub(crate) fn check_intent_access<'a>(
    s: &'a BackendStore,
    org_id: &str,
    intent_id: &str,
    trace_id: &str,
) -> Result<&'a IntentAggregate, ApiError> {
    if !is_valid_uuid_v4(intent_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    s.intents
        .get(intent_id)
        .filter(|agg| agg.intent.org_id == org_id)
        .ok_or_else(|| ApiError::not_found(trace_id))
}

/// Authenticate a mutation of one intent and refuse a member narrowed on the intent's treasury (GOV-10).
pub(crate) async fn auth_intent_mutation(
    auth: &AuthState,
    backend: &BackendState,
    req: Request,
    perm: Permission,
    intent_id: &str,
    trace_id: &str,
) -> Result<crate::treasury::AuthMutation, ApiError> {
    let ctx = auth_mutation(auth, backend, req, perm, true, None, trace_id).await?;
    let user = &ctx.session.user;
    let treasury_id = {
        let s = backend.store.read().expect("backend read lock");
        check_intent_access(&s, &user.org_id, intent_id, trace_id)?
            .intent
            .treasury_id
            .clone()
    };
    crate::b02::check_write(
        Some(backend),
        &user.org_id,
        &user.id,
        &treasury_id,
        trace_id,
    )
    .await?;
    Ok(ctx)
}

#[allow(clippy::too_many_arguments)]
fn build_quote_for_request(
    s: &BackendStore,
    backend: &BackendState,
    t_row: &crate::treasury::TreasuryRow,
    quote_id: String,
    req: &QuoteRequest,
    now: u64,
    live_fees: Option<crate::rails::LiveQuoteFees>,
    mode: &orbitra_rail_common::Mode,
    trace_id: &str,
) -> Result<QuoteRow, ApiError> {
    let acc = s
        .accounts
        .get(&req.account_id)
        .filter(|a| {
            a.binding.org_id == t_row.treasury.org_id && a.binding.treasury_id == req.treasury_id
        })
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if !acc.binding.enabled {
        return Err(state_conflict(trace_id));
    }
    let gross =
        parse_canonical_amount(&req.gross).map_err(|_| ApiError::invalid_amount(trace_id))?;
    if gross == 0 {
        return Err(ApiError::invalid_amount(trace_id));
    }
    let mut spec = resolve_route_spec(req, gross, trace_id)?;
    if let Some(fees) = live_fees {
        spec.fee = fees.token_fee;
        spec.native_cap = fees.native_cap;
    } else if *mode == orbitra_rail_common::Mode::Testnet {
        // The heuristic fee is a local fixture only.
        return Err(ApiError::dependency_unavailable(trace_id));
    }
    if acc.binding.network != spec.source_network || req.asset != spec.source_asset {
        return Err(unsupported_route(trace_id));
    }
    if req.action == Action::ReferenceDeposit && !spec.allow_deposit {
        return Err(unsupported_route(trace_id));
    }
    if spec.require_stellar_beneficiary {
        // Inbound mints into the treasury contract; a `G` account would be silently redirected.
        if !is_valid_stellar_strkey(&req.beneficiary, 'C')
            || (*mode == orbitra_rail_common::Mode::Testnet
                && req.beneficiary != t_row.treasury.contract)
        {
            return Err(unsupported_route(trace_id));
        }
    } else if parse_evm_bytes(&req.beneficiary).is_none_or(|b| b == [0u8; 20]) {
        return Err(ApiError::invalid_request(trace_id));
    }
    // The rail refuses these at prepare time, long after the user approved: refuse the quote.
    if *mode == orbitra_rail_common::Mode::Testnet {
        let (max, label) = match req.route {
            RouteId::CctpStellarSepoliaUsdcV1 => (
                orbitra_rail_cctp::message::OUTBOUND_MAX_ATOMIC_STELLAR,
                "2 USDC",
            ),
            RouteId::CctpSepoliaStellarUsdcV1 => (
                orbitra_rail_cctp::message::INBOUND_MAX_ATOMIC_SEPOLIA,
                "3 USDC",
            ),
            RouteId::OftStellarSepoliaOrblzV1 => (
                orbitra_rail_layerzero::packet::OUTBOUND_MAX_ATOMIC_STELLAR,
                "1 ORBLZ",
            ),
            RouteId::ItsStellarSepoliaOrbaxV1 => {
                (orbitra_rail_axelar::command::ORBAX_MAX_ATOMIC, "1 ORBAX")
            }
        };
        if i128::try_from(gross).map_or(true, |g| g > max) {
            return Err(crate::treasury::api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                orbitra_rail_common::ErrorCode::InvalidAmount,
                &format!("Amount exceeds the testnet route limit of {label}."),
                "Enter a lower amount.",
                trace_id.into(),
            ));
        }
    }
    if spec.divisible_by_ten && !gross.is_multiple_of(10) {
        return Err(ApiError::invalid_amount(trace_id));
    }
    if spec.fee >= gross {
        return Err(ApiError::invalid_amount(trace_id));
    }
    let net = gross.saturating_sub(spec.fee);
    // Minimum is in destination units; outbound CCTP and OFT contracts compare 6-decimal message units.
    let minimum = match req.route {
        RouteId::CctpStellarSepoliaUsdcV1 | RouteId::OftStellarSepoliaOrblzV1 => net / 10,
        // Inbound CCTP: 6-decimal Sepolia gross, 7-decimal Stellar receipt.
        RouteId::CctpSepoliaStellarUsdcV1 => net
            .checked_mul(10)
            .ok_or_else(|| ApiError::invalid_amount(trace_id))?,
        _ => net,
    };
    if minimum == 0 {
        return Err(ApiError::invalid_amount(trace_id));
    }
    let expires_at = format_utc_rfc3339(now.saturating_add(QUOTE_TTL_SECS));

    let snapshot = match s.policies.values().find(|p| {
        p.policy.org_id == t_row.treasury.org_id
            && p.policy.treasury_id == req.treasury_id
            && p.policy.state == PolicyState::Active
    }) {
        Some(active) => {
            evaluate_policy_predicates(s, t_row, &active.policy, req, now, "", "").snapshot
        }
        None => derive_scoped_hash(
            b"ORBITRA/QUOTE_SNAPSHOT/1",
            &[
                &t_row.treasury.id,
                &req.account_id,
                &route_code(&req.route).to_string(),
                &req.asset,
                &req.gross,
                &req.beneficiary,
                &now.to_string(),
            ],
        ),
    };
    let _ = backend;
    let quote = Quote {
        id: quote_id,
        org_id: t_row.treasury.org_id.clone(),
        treasury_id: req.treasury_id.clone(),
        account_id: req.account_id.clone(),
        route: req.route.clone(),
        asset: req.asset.clone(),
        gross: req.gross.clone(),
        beneficiary: req.beneficiary.clone(),
        action: req.action.clone(),
        destination_asset: spec.destination_asset.to_owned(),
        fee: spec.fee.to_string(),
        fee_cap: spec.fee.to_string(),
        native_asset: spec.native_asset.to_owned(),
        native_cap: spec.native_cap.to_string(),
        minimum: minimum.to_string(),
        expires_at: expires_at.clone(),
        snapshot,
        capacity: None,
    };
    let quote_hash = compute_quote_hash(&quote);
    Ok(QuoteRow {
        row_no: 0,
        quote,
        quote_hash,
        account_network: spec.source_network,
    })
}

pub async fn create_quote(
    auth: &AuthState,
    backend: &BackendState,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Proposer,
        true,
        None,
        trace_id,
    )
    .await?;
    let body: QuoteRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_uuid_v4(&body.treasury_id)
        || !is_valid_uuid_v4(&body.account_id)
        || !is_valid_asset_id(&body.asset)
        || !is_valid_address(&body.beneficiary)
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !is_valid_amount(&body.gross, true) {
        return Err(ApiError::invalid_amount(trace_id));
    }
    let t_row = check_treasury_exists(
        backend,
        &ctx.session.user.org_id,
        &body.treasury_id,
        trace_id,
    )?;
    crate::b02::check_write(
        Some(backend),
        &ctx.session.user.org_id,
        &ctx.session.user.id,
        &body.treasury_id,
        trace_id,
    )
    .await?;
    if ctx.session.user.role == Role::Agent {
        let now = auth.now_secs();
        let has_auth_grant = auth.agent_has_active_grant(
            &ctx.session.user.org_id,
            &ctx.session.user.id,
            Some(&body.treasury_id),
        );
        let has_store_grant = {
            let s = backend.store.read().expect("backend read lock");
            s.delegations.values().any(|d| {
                d.delegation.org_id == ctx.session.user.org_id
                    && d.delegation.treasury_id == body.treasury_id
                    && d.delegation.user_id == ctx.session.user.id
                    && !d.delegation.revoked
                    && parse_rfc3339_utc_seconds(&d.delegation.expires_at)
                        .is_ok_and(|exp| now < exp)
            })
        };
        if !has_auth_grant && !has_store_grant {
            return Err(ApiError::forbidden(trace_id));
        }
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "quote", trace_id)? {
        return Ok(cached);
    }

    if body.route == RouteId::CctpStellarSepoliaUsdcV1
        && body.action == Action::ReferenceDeposit
        && crate::rails::is_route_live_enabled(&backend.config, &body.route)
    {
        if let Some(beneficiary) = parse_evm_bytes(&body.beneficiary) {
            let s = backend.store.read().expect("backend read lock");
            require_linked_beneficiary(&s, &ctx.session.user.org_id, beneficiary, trace_id)?;
        }
    }

    let live_fees =
        match crate::rails::fetch_live_quote_fees(&backend.config, &body, &ctx.session.user.org_id)
            .await
        {
            Ok(v) => v,
            Err(_) => return Err(ApiError::dependency_unavailable(trace_id)),
        };

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let quote_id = auth.new_uuid();
    let quote = {
        let mut s = backend.store.write().expect("backend write lock");
        let mut row = build_quote_for_request(
            &s,
            backend,
            &t_row,
            quote_id.clone(),
            &body,
            now,
            live_fees,
            &auth.mode,
            trace_id,
        )?;
        row.row_no = s.alloc_row_no();
        let quote = row.quote.clone();
        let q_hash = row.quote_hash.clone();
        s.quotes.insert(quote_id, row);
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &body.treasury_id,
            &ctx.session.user.wallet,
            "quote.created",
            &q_hash,
            trace_id,
            &now_str,
        );
        quote
    };
    let mut quote = quote;
    // Only a live route has a deposit contract to read; the stored quote never keeps this.
    if quote.route == RouteId::CctpStellarSepoliaUsdcV1
        && quote.action == Action::ReferenceDeposit
        && crate::rails::is_route_live_enabled(&backend.config, &quote.route)
    {
        let units =
            |v: &str| parse_canonical_amount(v).map_err(|_| ApiError::invalid_amount(trace_id));
        quote.capacity = Some(
            crate::rails::quote_capacity(
                &backend.config,
                &t_row.treasury.contract,
                units(&quote.gross)?,
                units(&quote.fee_cap)?,
                now_str,
            )
            .await,
        );
    }

    let resp_json = serialize_json_str(&quote, trace_id).await?;
    save_idem(auth, backend, &ctx, "quote", StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &quote))
}

pub async fn list_intents(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "intents",
        true,
        now,
        trace_id,
    )?;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let snap = q.snapshot_seq.unwrap_or(s.next_row_no);
        let mut matched: Vec<(u64, String, Intent)> = s
            .intents
            .values()
            .filter(|r| {
                r.intent.org_id == session.user.org_id
                    && r.intent.treasury_id == treasury_id
                    && q.status_filter
                        .as_ref()
                        .is_none_or(|st| &r.intent.status == st)
                    && r.row_no <= snap
                    && (r.row_no > q.last_seq
                        || (r.row_no == q.last_seq && r.intent.id > q.last_id))
            })
            .map(|r| (r.row_no, r.intent.id.clone(), r.intent.clone()))
            .collect();
        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let status_raw = q.status_filter.as_ref().map(status_to_str).unwrap_or("");
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "intents",
                status_raw,
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<Intent> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

pub async fn create_intent(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Proposer,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    let body: NewIntent = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_uuid_v4(&body.quote_id)
        || !is_valid_uuid_v4(&body.policy_id)
        || !is_valid_hash(&body.nonce)
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "createIntent", trace_id)? {
        return Ok(cached);
    }

    // The signed handler is this treasury's own reference deposit.
    let vault_cfg = crate::rails::config_for_treasury(&backend.config, &t_row.treasury.contract)
        .await
        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let intent_id = auth.new_uuid();

    // F3: refuse a deposit the destination cannot take before anyone is asked to sign.
    let pending = backend
        .store
        .read()
        .expect("backend read lock")
        .quotes
        .get(&body.quote_id)
        .filter(|q| q.quote.org_id == ctx.session.user.org_id && q.quote.treasury_id == treasury_id)
        .map(|q| q.quote.clone());
    if let Some(q) = pending.filter(|q| {
        q.route == RouteId::CctpStellarSepoliaUsdcV1
            && q.action == Action::ReferenceDeposit
            && crate::rails::is_route_live_enabled(&backend.config, &q.route)
    }) {
        let units =
            |v: &str| parse_canonical_amount(v).map_err(|_| ApiError::invalid_amount(trace_id));
        let handler = parse_evm_bytes(&vault_cfg.reference_deposit_evm)
            .ok_or_else(|| crate::rails::capacity_unknown(trace_id))?;
        require_linked_beneficiary(
            &backend.store.read().expect("backend read lock"),
            &ctx.session.user.org_id,
            bound_beneficiary(&q.beneficiary),
            trace_id,
        )?;
        crate::rails::require_deposit_capacity(
            &vault_cfg,
            handler,
            units(&q.gross)?,
            units(&q.fee_cap)?,
            trace_id,
        )
        .await
        // No intent exists yet, so there is no hold to void.
        .map_err(|mut e| {
            if e.body.code == orbitra_rail_common::ErrorCode::DepositOverCapacity {
                e.body.next_step = "Quote a smaller amount.".to_owned();
            }
            e
        })?;
        let beneficiary = bound_beneficiary(&q.beneficiary);
        crate::rails::require_wallet_beneficiary(&vault_cfg, beneficiary, trace_id).await?;
    }

    let saved_intent = {
        let mut s = backend.store.write().expect("backend write lock");
        let quote_row = s
            .quotes
            .get(&body.quote_id)
            .filter(|q| {
                q.quote.org_id == ctx.session.user.org_id && q.quote.treasury_id == treasury_id
            })
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let quote_exp = parse_rfc3339_utc_seconds(&quote_row.quote.expires_at)
            .map_err(|_| stale_quote(trace_id))?;
        if now >= quote_exp {
            return Err(stale_quote(trace_id));
        }

        let pol_row = s
            .policies
            .get(&body.policy_id)
            .filter(|p| {
                p.policy.org_id == ctx.session.user.org_id && p.policy.treasury_id == treasury_id
            })
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;

        let acc = s
            .accounts
            .get(&quote_row.quote.account_id)
            .filter(|a| {
                a.binding.org_id == ctx.session.user.org_id && a.binding.treasury_id == treasury_id
            })
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if !acc.binding.enabled {
            return Err(state_conflict(trace_id));
        }

        let q_req = QuoteRequest {
            treasury_id: treasury_id.to_owned(),
            account_id: quote_row.quote.account_id.clone(),
            route: quote_row.quote.route.clone(),
            asset: quote_row.quote.asset.clone(),
            gross: quote_row.quote.gross.clone(),
            beneficiary: quote_row.quote.beneficiary.clone(),
            action: quote_row.quote.action.clone(),
        };
        let decision = evaluate_policy_predicates(
            &s,
            &t_row,
            &pol_row.policy,
            &q_req,
            now,
            &ctx.session.user.wallet,
            "",
        );
        if !decision.allowed {
            return Err(ApiError::policy_denied(trace_id));
        }
        let gross = parse_canonical_amount(&quote_row.quote.gross)
            .map_err(|_| ApiError::invalid_amount(trace_id))?;
        let q_fee = parse_canonical_amount(&quote_row.quote.fee)
            .map_err(|_| ApiError::policy_denied(trace_id))?;
        let q_native_cap = parse_canonical_amount(&quote_row.quote.native_cap)
            .map_err(|_| ApiError::policy_denied(trace_id))?;
        let q_min = parse_canonical_amount(&quote_row.quote.minimum)
            .map_err(|_| ApiError::policy_denied(trace_id))?;
        let p_fee_cap = parse_canonical_amount(&pol_row.policy.rules.fee_cap)
            .map_err(|_| ApiError::policy_denied(trace_id))?;
        let p_native_cap = parse_canonical_amount(&pol_row.policy.rules.native_cap)
            .map_err(|_| ApiError::policy_denied(trace_id))?;
        let p_min = parse_canonical_amount(&pol_row.policy.rules.minimum)
            .map_err(|_| ApiError::policy_denied(trace_id))?;
        if q_fee > p_fee_cap || q_native_cap > p_native_cap || q_min < p_min {
            return Err(ApiError::policy_denied(trace_id));
        }

        let grant_id_str = if ctx.session.user.role == Role::Agent {
            let matching = s
                .delegations
                .values()
                .find(|d| {
                    d.delegation.org_id == ctx.session.user.org_id
                        && d.delegation.treasury_id == treasury_id
                        && d.delegation.user_id == ctx.session.user.id
                        && !d.delegation.revoked
                        && d.delegation.route == quote_row.quote.route
                        && d.delegation.asset == quote_row.quote.asset
                        && parse_rfc3339_utc_seconds(&d.delegation.expires_at)
                            .is_ok_and(|exp| now < exp)
                })
                .cloned()
                .ok_or_else(|| ApiError::forbidden(trace_id))?;
            let d_cap = parse_canonical_amount(&matching.delegation.cap)
                .map_err(|_| ApiError::policy_denied(trace_id))?;
            if gross > d_cap {
                return Err(ApiError::policy_denied(trace_id));
            }
            matching.grant_id
        } else {
            format!("0x{}", "0".repeat(64))
        };

        if s.intents
            .values()
            .any(|agg| agg.intent.treasury_id == treasury_id && agg.intent.nonce == body.nonce)
        {
            return Err(state_conflict(trace_id));
        }
        if s.intents
            .values()
            .any(|agg| agg.intent.quote_id == body.quote_id)
        {
            return Err(state_conflict(trace_id));
        }

        let policy_end = parse_rfc3339_utc_seconds(&pol_row.policy.rules.end)
            .map_err(|_| state_conflict(trace_id))?;
        let deadline_secs = intent_deadline(now, policy_end);
        if deadline_secs <= now {
            return Err(ApiError::policy_denied(trace_id));
        }
        let deadline = format_utc_rfc3339(deadline_secs);

        let epoch = parse_hex32(&t_row.treasury.epoch)
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let org_uuid = parse_uuid_bytes(&ctx.session.user.org_id)
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let network_hash = if quote_row.account_network == NetworkId::StellarTestnet {
            crate::rails::stellar_testnet_passphrase_hash()
        } else {
            parse_hex32(&derive_scoped_hash(
                b"ORBITRA/NET/1",
                &[network_str(&quote_row.account_network)],
            ))
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?
        };
        let policy_hash = parse_hex32(&pol_row.policy.digest)
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let grant_id =
            parse_hex32(&grant_id_str).ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let beneficiary_bytes = bound_beneficiary(&quote_row.quote.beneficiary);
        let handler = if quote_row.quote.action == Action::ReferenceDeposit {
            parse_evm_bytes(&vault_cfg.reference_deposit_evm)
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?
        } else {
            [0u8; 20]
        };
        let bound = BoundIntent {
            epoch,
            org: org_uuid,
            treasury: t_row.treasury.contract.clone(),
            network_hash,
            version: pol_row.policy.version,
            policy_hash,
            proposer: ctx.session.user.wallet.clone(),
            grant_id,
            route: route_code(&quote_row.quote.route),
            chain_id: SEPOLIA_CHAIN_ID,
            source_asset: quote_row.quote.asset.clone(),
            destination_asset: quote_row.quote.destination_asset.clone(),
            gross: i128::try_from(gross).map_err(|_| ApiError::invalid_amount(trace_id))?,
            beneficiary: beneficiary_bytes,
            action: action_code(&quote_row.quote.action),
            handler,
            minimum: i128::try_from(q_min).map_err(|_| ApiError::invalid_amount(trace_id))?,
            fee_cap: i128::try_from(q_fee).map_err(|_| ApiError::invalid_amount(trace_id))?,
            native_cap: i128::try_from(q_native_cap)
                .map_err(|_| ApiError::invalid_amount(trace_id))?,
            quote_hash: parse_hex32(&quote_row.quote_hash)
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?,
            nonce: parse_hex32(&body.nonce).ok_or_else(|| ApiError::invalid_request(trace_id))?,
            deadline: deadline_secs,
        };
        let digest = compute_intent_digest(&bound);
        let intent = Intent {
            id: intent_id.clone(),
            org_id: ctx.session.user.org_id.clone(),
            treasury_id: treasury_id.to_owned(),
            quote_id: body.quote_id.clone(),
            policy_id: body.policy_id.clone(),
            proposer_id: ctx.session.user.id.clone(),
            nonce: body.nonce.clone(),
            digest: digest.clone(),
            deadline,
            status: Status::AwaitingApproval,
            revision: 0,
        };
        let row_no = s.alloc_row_no();
        s.intents.insert(
            intent_id.clone(),
            IntentAggregate {
                row_no,
                intent: intent.clone(),
                bound,
                // LOCAL fixtures keep reserving; the real treasury contract refuses inbound intents there.
                assisted_funding: auth.mode == orbitra_rail_common::Mode::Testnet
                    && quote_row.quote.route
                        == orbitra_rail_common::RouteId::CctpSepoliaStellarUsdcV1,
                transitions: Vec::new(),
                approvals: BTreeMap::new(),
                reservation: None,
                attempts: Vec::new(),
                chain_txs: Vec::new(),
                provider_message: None,
                receipt: None,
                dest_actions: Vec::new(),
                recovery_claims: Vec::new(),
                funded_at_secs: None,
                action_failed: false,
                last_action_attempt: 0,
                proposer_auth: None,
            },
        );
        push_intent_transition(
            &mut s,
            &intent_id,
            Machine::Proposal,
            "NONE",
            "AWAITING_APPROVAL",
            if ctx.session.user.role == Role::Agent {
                "AGENT"
            } else {
                "HUMAN"
            },
            "orbitra.proposal.created.v1",
            &digest,
            &now_str,
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            treasury_id,
            &ctx.session.user.wallet,
            "intent.created",
            &digest,
            trace_id,
            &now_str,
        );
        s.intents.get(&intent_id).unwrap().intent.clone()
    };

    auth.seed_intent(&ctx.session.user.org_id, treasury_id, &intent_id);
    let resp_json = serialize_json_str(&saved_intent, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "createIntent",
        StatusCode::CREATED,
        resp_json,
    );
    Ok(json_private_response(StatusCode::CREATED, &saved_intent))
}

pub async fn get_intent(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    let s = backend.store.read().expect("backend read lock");
    let agg = check_intent_access(&s, &session.user.org_id, intent_id, trace_id)?;
    Ok(json_private_response(StatusCode::OK, &agg.intent))
}

pub async fn get_timeline(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "timeline",
        false,
        now,
        trace_id,
    )?;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let agg = check_intent_access(&s, &session.user.org_id, intent_id, trace_id)?;
        let snap = q.snapshot_seq.unwrap_or(agg.transitions.len() as u64);
        let matched: Vec<(u64, String, Transition)> = agg
            .transitions
            .iter()
            .enumerate()
            .map(|(i, tr)| ((i + 1) as u64, tr.id.clone(), tr.clone()))
            .filter(|(seq, id, _)| {
                *seq <= snap
                    && (*seq > q.last_seq
                        || (*seq == q.last_seq && id.as_str() > q.last_id.as_str()))
            })
            .collect();
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "timeline",
                "",
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<Transition> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

pub async fn evaluate_intent(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_intent_mutation(
        auth,
        backend,
        req,
        Permission::Proposer,
        intent_id,
        trace_id,
    )
    .await?;
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "evaluate", trace_id)? {
        return Ok(cached);
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let decision = {
        let mut s = backend.store.write().expect("backend write lock");
        let (treasury_id, quote_id, policy_id, intent_digest) = {
            let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
            (
                agg.intent.treasury_id.clone(),
                agg.intent.quote_id.clone(),
                agg.intent.policy_id.clone(),
                agg.intent.digest.clone(),
            )
        };
        if body.digest != intent_digest {
            return Err(state_conflict(trace_id));
        }
        let t_row = s
            .treasuries
            .get(&treasury_id)
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let quote = s
            .quotes
            .get(&quote_id)
            .map(|q| q.quote.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let policy = s
            .policies
            .get(&policy_id)
            .map(|p| p.policy.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?;

        let q_req = QuoteRequest {
            treasury_id: treasury_id.clone(),
            account_id: quote.account_id,
            route: quote.route,
            asset: quote.asset,
            gross: quote.gross,
            beneficiary: quote.beneficiary,
            action: quote.action,
        };
        let decision = evaluate_policy_predicates(
            &s,
            &t_row,
            &policy,
            &q_req,
            now,
            &ctx.session.user.wallet,
            intent_id,
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &treasury_id,
            &ctx.session.user.wallet,
            "intent.evaluated",
            &decision.snapshot,
            trace_id,
            &now_str,
        );
        decision
    };

    let mut decision = decision;
    if decision.allowed {
        let org = &ctx.session.user.org_id;
        let refused = crate::b03::gate(backend, org, intent_id, "EVALUATE", now, trace_id).await?;
        if !refused.is_empty() {
            (decision.allowed, decision.reasons) = (false, refused);
        }
    }

    let resp_json = serialize_json_str(&decision, trace_id).await?;
    save_idem(auth, backend, &ctx, "evaluate", StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &decision))
}

pub async fn approve_intent(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx =
        auth_intent_mutation(auth, backend, req, Permission::Admin, intent_id, trace_id).await?;
    let body: ApprovalRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "approve", trace_id)? {
        return Ok(cached);
    }
    if body.approve {
        let org = &ctx.session.user.org_id;
        require_payable_policy(backend, org, intent_id, auth.now_secs(), trace_id)?;
        require_intent_capacity(backend, &ctx.session.user.org_id, intent_id, trace_id).await?;
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let prep_id = auth.new_uuid();
    let testnet_approve_snap = if auth.mode == orbitra_rail_common::Mode::Testnet {
        let s = backend.store.read().expect("backend read lock");
        let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
        let already = agg
            .approvals
            .get(&ctx.session.user.id)
            .is_some_and(|a| a.state == orbitra_rail_common::ApprovalState::Approved);
        if body.digest != agg.intent.digest {
            return Err(state_conflict(trace_id));
        }
        if body.approve {
            if agg.intent.status != Status::AwaitingApproval || already {
                return Err(state_conflict(trace_id));
            }
            let deadline_secs = parse_rfc3339_utc_seconds(&agg.intent.deadline).unwrap_or(0);
            if now >= deadline_secs {
                return Err(state_conflict(trace_id));
            }
        } else if !agg.chain_txs.is_empty()
            || !matches!(
                agg.intent.status,
                Status::Draft | Status::AwaitingApproval | Status::Authorized
            )
        {
            return Err(state_conflict(trace_id));
        }
        let t_row = s
            .treasuries
            .get(&agg.intent.treasury_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let pol_row = s
            .policies
            .get(&agg.intent.policy_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if !pol_row
            .policy
            .rules
            .approvers
            .contains(&ctx.session.user.wallet)
            && (body.approve || !t_row.admins.contains(&ctx.session.user.wallet))
        {
            return Err(ApiError::forbidden(trace_id));
        }
        // The treasury contract refuses self-approval; say so instead of failing simulation.
        if body.approve && agg.bound.proposer == ctx.session.user.wallet {
            return Err(ApiError::self_approval(trace_id));
        }
        let deadline_secs = parse_rfc3339_utc_seconds(&agg.intent.deadline).unwrap_or(0);
        Some((
            t_row.treasury.contract.clone(),
            ctx.session.user.wallet.clone(),
            agg.bound.clone(),
            deadline_secs,
            agg.assisted_funding,
            pol_row.policy.rules.daily.clone(),
        ))
    } else {
        None
    };
    let testnet_unsigned_xdr = if let Some((contract, signer, bound, until_secs, assisted, daily)) =
        testnet_approve_snap
    {
        // Assisted funding is never reserved, so no period limit applies to it.
        if body.approve && !assisted {
            let check = crate::b02::PeriodCheck {
                contract: &contract,
                asset: &bound.source_asset,
                digest: parse_hex32(&body.digest)
                    .ok_or_else(|| ApiError::invalid_request(trace_id))?,
                proposer: &bound.proposer,
                daily: &daily,
                gross: bound.gross,
            };
            let url = &backend.config.rails.soroban_rpc_url;
            crate::b02::require_period_limits(url, &check, now, trace_id).await?;
        }
        let admin_sc = crate::rails::encode_sc_address(&signer)
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let xdr = if body.approve && assisted {
            // The treasury's outbound checks refuse an inbound intent; it takes a
            // single-use funding approval over the intent digest instead.
            let digest32 =
                parse_hex32(&body.digest).ok_or_else(|| ApiError::invalid_request(trace_id))?;
            crate::rails::try_prepare_soroban_invoke_xdr(
                &backend.config.rails.soroban_rpc_url,
                &signer,
                &contract,
                "approve_funding",
                &[
                    admin_sc,
                    crate::rails::encode_sc_bytes(&digest32),
                    crate::rails::encode_sc_u64(until_secs),
                ],
            )
            .await
        } else if body.approve {
            let intent_sc = crate::rails::encode_bound_intent_scval(&bound)
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            let until_sc = crate::rails::encode_sc_u64(until_secs);
            crate::rails::try_prepare_soroban_invoke_xdr(
                &backend.config.rails.soroban_rpc_url,
                &signer,
                &contract,
                "approve",
                &[admin_sc, intent_sc, until_sc],
            )
            .await
        } else {
            let digest32 =
                parse_hex32(&body.digest).ok_or_else(|| ApiError::invalid_request(trace_id))?;
            let digest_sc = crate::rails::encode_sc_bytes(&digest32);
            crate::rails::try_prepare_soroban_invoke_xdr(
                &backend.config.rails.soroban_rpc_url,
                &signer,
                &contract,
                "void",
                &[admin_sc, digest_sc],
            )
            .await
        }
        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        Some(xdr)
    } else {
        None
    };
    let prepared = {
        let mut s = backend.store.write().expect("backend write lock");
        let (treasury_id, policy_id, intent_digest, intent_status, deadline, already_approved) = {
            let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
            let already = agg
                .approvals
                .get(&ctx.session.user.id)
                .is_some_and(|a| a.state == orbitra_rail_common::ApprovalState::Approved);
            (
                agg.intent.treasury_id.clone(),
                agg.intent.policy_id.clone(),
                agg.intent.digest.clone(),
                agg.intent.status.clone(),
                agg.intent.deadline.clone(),
                already,
            )
        };
        if body.digest != intent_digest {
            return Err(state_conflict(trace_id));
        }
        if body.approve {
            if intent_status != Status::AwaitingApproval || already_approved {
                return Err(state_conflict(trace_id));
            }
            let deadline_secs = parse_rfc3339_utc_seconds(&deadline).unwrap_or(0);
            if now >= deadline_secs {
                return Err(state_conflict(trace_id));
            }
        } else if !matches!(
            intent_status,
            Status::Draft | Status::AwaitingApproval | Status::Authorized
        ) {
            return Err(state_conflict(trace_id));
        }

        let t_row = s
            .treasuries
            .get(&treasury_id)
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let pol_row = s
            .policies
            .get(&policy_id)
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if !pol_row
            .policy
            .rules
            .approvers
            .contains(&ctx.session.user.wallet)
            && (body.approve || !t_row.admins.contains(&ctx.session.user.wallet))
        {
            return Err(ApiError::forbidden(trace_id));
        }

        let signer = ctx.session.user.wallet.clone();
        let nonce = hex_prefixed(&sha256(format!("approve:{intent_id}:{prep_id}").as_bytes()));
        if !s
            .active_nonces
            .insert(("stellar:testnet".to_owned(), signer.clone(), nonce.clone()))
        {
            return Err(state_conflict(trace_id));
        }
        let unsigned_b64 = if let Some(real_xdr) = testnet_unsigned_xdr {
            real_xdr
        } else if auth.mode == orbitra_rail_common::Mode::Testnet {
            return Err(ApiError::dependency_unavailable(trace_id));
        } else {
            base64_encode(
                format!(
                    "XDR:APPROVE:{}:{}:{}",
                    t_row.treasury.contract,
                    body.digest,
                    if body.approve { "1" } else { "0" }
                )
                .as_bytes(),
            )
        };
        let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
        let expires_at = format_utc_rfc3339(expires_at_secs);
        let prep_phase = if body.approve {
            Phase::Approve
        } else {
            Phase::Void
        };
        let prepared = Prepared {
            id: prep_id.clone(),
            phase: prep_phase.clone(),
            network: NetworkId::StellarTestnet,
            signer: signer.clone(),
            unsigned: unsigned_b64.clone(),
            digest: body.digest.clone(),
            expires_at: expires_at.clone(),
        };
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: intent_id.to_owned(),
                treasury_id: treasury_id.clone(),
                phase: prep_phase,
                signer,
                network: NetworkId::StellarTestnet,
                nonce,
                digest: body.digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: GovernanceAction::ApproveIntent {
                    intent_id: intent_id.to_owned(),
                    approver_user_id: ctx.session.user.id.clone(),
                    approver_wallet: ctx.session.user.wallet.clone(),
                    digest: body.digest,
                    approve: body.approve,
                    expiry: deadline,
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &treasury_id,
            &ctx.session.user.wallet,
            "intent.prepare_approve",
            &intent_digest,
            trace_id,
            &now_str,
        );
        prepared
    };

    auth.seed_preparation(&ctx.session.user.org_id, intent_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(auth, backend, &ctx, "approve", StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &prepared))
}

/// The inbound burn is signed by an external EVM wallet and nothing on chain makes it one-shot, so
/// a prepared one without a hash counts as possibly sent.
fn inbound_burn_unknown(trace_id: &str) -> ApiError {
    crate::treasury::api_error(
        StatusCode::CONFLICT,
        orbitra_rail_common::ErrorCode::SubmissionUnknown,
        "A burn was already prepared for this intent and may have been sent.",
        "Check your Sepolia wallet and do not sign again. If nothing was sent, void this intent if it holds budget and create a new one.",
        trace_id.into(),
    )
}

/// `void` also covers intents cancelled off-chain whose hold the contract still carries;
/// simulation refuses it when nothing is left to void.
/// A second payload for a step that already has a sent transaction could move the funds twice
/// (burn, mint, deposit). The indexer takes minutes to move the intent status, so check the hash.
/// Only a proven failure reopens the step.
fn refuse_resubmit(
    s: &BackendStore,
    intent_id: &str,
    phase: &Phase,
    trace_id: &str,
) -> Result<(), ApiError> {
    let inbound_burn = *phase == Phase::Dispatch
        && s.intents
            .get(intent_id)
            .is_some_and(|a| a.bound.route == route_code(&RouteId::CctpSepoliaStellarUsdcV1));
    for p in s.preparations.values() {
        if p.subject_id != intent_id || &p.phase != phase || p.projection_state == "FAILED" {
            continue;
        }
        let Some(hash) = p.tx_hash.as_deref() else {
            if inbound_burn {
                return Err(inbound_burn_unknown(trace_id));
            }
            continue;
        };
        let lease = s.broadcast_leases.get(&p.id).map(|l| l.state.as_str());
        let failed = lease == Some("FAILED_SOURCE")
            || s.intents.get(intent_id).is_some_and(|a| {
                a.chain_txs
                    .iter()
                    .any(|t| t.tx_hash == hash && t.result == Outcome::Failed)
            });
        if failed {
            continue;
        }
        return Err(if matches!(lease, Some("LEASED" | "SUBMISSION_UNKNOWN")) {
            submission_unknown_err(trace_id)
        } else {
            crate::treasury::api_error(
                StatusCode::CONFLICT,
                orbitra_rail_common::ErrorCode::StateConflict,
                "A transaction for this step was already sent.",
                "Wait for confirmation. Do not sign it again.",
                trace_id.into(),
            )
        });
    }
    Ok(())
}

fn voidable(agg: &IntentAggregate) -> bool {
    let released = agg
        .reservation
        .as_ref()
        .is_some_and(|r| r.state == ReservationState::Released);
    agg.chain_txs.is_empty()
        && match agg.intent.status {
            Status::AwaitingApproval | Status::Authorized | Status::Reserved => true,
            Status::Cancelled => released,
            _ => false,
        }
}

/// The bound intent and digest when it is an outbound reference deposit.
fn bound_deposit(
    backend: &BackendState,
    org_id: &str,
    intent_id: &str,
    trace_id: &str,
) -> Result<Option<(BoundIntent, String)>, ApiError> {
    let s = backend.store.read().expect("backend read lock");
    let agg = check_intent_access(&s, org_id, intent_id, trace_id)?;
    Ok(
        (agg.bound.route == route_code(&RouteId::CctpStellarSepoliaUsdcV1)
            && agg.bound.action == action_code(&Action::ReferenceDeposit))
        .then(|| (agg.bound.clone(), agg.intent.digest.clone())),
    )
}

/// The same check for a claim the vault already holds, on `retry` and `deposit`. It does not
/// depend on the route being enabled: funded claims stay actionable after dispatch is turned off.
async fn require_claim_capacity(
    backend: &BackendState,
    org_id: &str,
    intent_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    if backend.config.rails.mode != "TESTNET" {
        return Ok(());
    }
    let Some((bound, digest)) = bound_deposit(backend, org_id, intent_id, trace_id)? else {
        return Ok(());
    };
    let cfg = crate::rails::config_for_treasury(&backend.config, &bound.treasury)
        .await
        .ok_or_else(|| crate::rails::capacity_unknown(trace_id))?;
    crate::rails::require_claim_capacity(&cfg, bound.handler, &digest, trace_id).await
}

/// A live reference deposit pays only a wallet this organization proved by SIWE: only that key can
/// retry or reclaim, and an address with a private key cannot have contract code deployed to it.
fn require_linked_beneficiary(
    s: &BackendStore,
    org_id: &str,
    beneficiary: [u8; 20],
    trace_id: &str,
) -> Result<(), ApiError> {
    let linked = s.accounts.values().any(|a| {
        a.binding.org_id == org_id
            && a.binding.enabled
            && a.binding.network == NetworkId::Eip15511155111
            && a.linked_by.is_some()
            && parse_evm_bytes(&a.binding.address) == Some(beneficiary)
    });
    if linked {
        return Ok(());
    }
    Err(crate::treasury::api_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        orbitra_rail_common::ErrorCode::UnsupportedRoute,
        "The beneficiary must be a linked wallet of your organization.",
        "Link that Sepolia wallet by signing in with it, then request a new quote.",
        trace_id.into(),
    ))
}

/// `approve` on chain checks neither the amount limits nor the policy version, `reserve` does:
/// refuse here so no admin signs an approval that can never be reserved.
fn require_payable_policy(
    backend: &BackendState,
    org_id: &str,
    intent_id: &str,
    now: u64,
    trace_id: &str,
) -> Result<(), ApiError> {
    let s = backend.store.read().expect("backend read lock");
    let agg = check_intent_access(&s, org_id, intent_id, trace_id)?;
    let payable = s
        .policies
        .get(&agg.intent.policy_id)
        .zip(s.treasuries.get(&agg.intent.treasury_id))
        .is_some_and(|(p, t)| {
            let gross = u128::try_from(agg.bound.gross).unwrap_or(0);
            let asset = &agg.bound.source_asset;
            let (over, _) = limit_reasons(&s, t, &p.policy.rules, asset, gross, now);
            // Assisted funding is never reserved, so only its per-payment cap applies.
            p.policy.state == PolicyState::Active
                && over
                    .iter()
                    .all(|r| agg.assisted_funding && *r != "EXCEEDS_PER_INTENT_LIMIT")
        });
    if payable {
        Ok(())
    } else {
        Err(ApiError::policy_denied(trace_id))
    }
}

/// Re-reads the beneficiary link, destination cap and beneficiary code for a bound intent before an
/// approval, reservation or dispatch signature. Holds are released by the existing cancel and void
/// paths.
pub(crate) async fn require_intent_capacity(
    backend: &BackendState,
    org_id: &str,
    intent_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let Some((bound, _)) = bound_deposit(backend, org_id, intent_id, trace_id)? else {
        return Ok(());
    };
    if !crate::rails::is_route_live_enabled(&backend.config, &RouteId::CctpStellarSepoliaUsdcV1) {
        return Ok(());
    }
    require_linked_beneficiary(
        &backend.store.read().expect("backend read lock"),
        org_id,
        bound.beneficiary,
        trace_id,
    )?;
    let cfg = crate::rails::config_for_treasury(&backend.config, &bound.treasury)
        .await
        .ok_or_else(|| crate::rails::capacity_unknown(trace_id))?;
    crate::rails::require_deposit_capacity(
        &cfg,
        bound.handler,
        u128::try_from(bound.gross).map_err(|_| ApiError::invalid_amount(trace_id))?,
        u128::try_from(bound.fee_cap).map_err(|_| ApiError::invalid_amount(trace_id))?,
        trace_id,
    )
    .await?;
    crate::rails::require_wallet_beneficiary(&cfg, bound.beneficiary, trace_id).await
}

pub async fn prepare_intent(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx =
        auth_intent_mutation(auth, backend, req, Permission::Signer, intent_id, trace_id).await?;
    let body: Prepare = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !matches!(
        body.phase,
        Phase::Reserve | Phase::Dispatch | Phase::Mint | Phase::Deposit | Phase::Void
    ) {
        return Err(ApiError::policy_denied(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "prepare", trace_id)? {
        return Ok(cached);
    }
    {
        let s = backend.store.read().expect("backend read lock");
        refuse_resubmit(&s, intent_id, &body.phase, trace_id)?;
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    // New exposure only: mint, deposit and void must stay possible for recovery.
    if matches!(body.phase, Phase::Reserve | Phase::Dispatch) {
        let org = &ctx.session.user.org_id;
        crate::b03::gate_prepare(backend, org, intent_id, now, trace_id).await?;
        require_intent_capacity(backend, org, intent_id, trace_id).await?;
    }
    if body.phase == Phase::Deposit {
        require_claim_capacity(backend, &ctx.session.user.org_id, intent_id, trace_id).await?;
    }
    let prep_id = auth.new_uuid();
    let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
    let expires_at = format_utc_rfc3339(expires_at_secs);

    // Dispatch re-check for a supplier payment bound to this intent (allocation leg = intent digest):
    // PAYEE_STALE when the destination changed, STATE_CONFLICT when the hold is gone. No allocation = no check.
    if body.phase == Phase::Dispatch {
        let digest = body.digest.clone();
        crate::suppliers::check_dispatch_for_leg(
            backend,
            &ctx.session.user.org_id,
            &digest,
            trace_id,
        )
        .await?;
    }

    let live_dispatch = if body.phase == Phase::Dispatch {
        let snap = {
            let s = backend.store.read().expect("backend read lock");
            let agg =
                check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?.clone();
            if body.digest != agg.intent.digest {
                return Err(state_conflict(trace_id));
            }
            let t_row = s
                .treasuries
                .get(&agg.intent.treasury_id)
                .cloned()
                .ok_or_else(|| ApiError::not_found(trace_id))?;
            let q_row = s
                .quotes
                .get(&agg.intent.quote_id)
                .cloned()
                .ok_or_else(|| ApiError::not_found(trace_id))?;
            let (src_net, _) = route_networks(&q_row.quote.route);
            let signer = match src_net {
                NetworkId::StellarTestnet => t_row
                    .operators
                    .first()
                    .or_else(|| t_row.admins.first())
                    .cloned()
                    .unwrap_or_else(|| ctx.session.user.wallet.clone()),
                NetworkId::Eip15511155111 => s
                    .accounts
                    .get(&q_row.quote.account_id)
                    .filter(|a| a.binding.network == NetworkId::Eip15511155111)
                    .map(|a| a.binding.address.clone())
                    .filter(|a| a.starts_with("0x"))
                    .unwrap_or_else(|| {
                        if backend.config.rails.funding_source_eoa.starts_with("0x") {
                            backend.config.rails.funding_source_eoa.clone()
                        } else {
                            q_row.quote.beneficiary.clone()
                        }
                    }),
            };
            // A62: fail closed before any RPC or wallet request.
            require_authorization_fresh(&s, &agg, now, true).map_err(|f| f.into_api(trace_id))?;
            quote_preflight(&q_row.quote, now, QUOTE_TTL_SECS, true)
                .map_err(|f| f.into_api(trace_id))?;
            let (gross, fee, cap) = (
                parse_canonical_amount(&q_row.quote.gross),
                parse_canonical_amount(&q_row.quote.fee),
                parse_canonical_amount(&q_row.quote.fee_cap),
            );
            match (gross, fee, cap) {
                (Ok(g), Ok(f), Ok(c)) => check_fee_components(g, f, 0, c)
                    .map(|_| ())
                    .map_err(|f| f.into_api(trace_id))?,
                _ => return Err(ApiError::policy_denied(trace_id)),
            }
            let quote_hash = parse_hex32(&q_row.quote_hash)
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            (agg, q_row.quote, quote_hash, t_row, signer)
        };
        let vault_cfg =
            crate::rails::config_for_treasury(&backend.config, &snap.3.treasury.contract)
                .await
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        if snap.1.route == RouteId::CctpStellarSepoliaUsdcV1
            && crate::rails::is_route_live_enabled(&vault_cfg, &snap.1.route)
            && !crate::rails::vault_serves(&vault_cfg, &snap.3.treasury.contract).await
        {
            return Err(ApiError::cctp_rail_missing(
                &snap.3.treasury.contract,
                trace_id,
            ));
        }
        let built = crate::rails::prepare_dispatch_payload(
            &vault_cfg,
            &snap.0,
            &snap.1,
            snap.2,
            &snap.3,
            &snap.4,
            &prep_id,
            now,
            &expires_at,
            trace_id,
        )
        .await?;
        // Live payloads are decoded and matched to the approved intent before a wallet sees them.
        // Non-live fixture payloads are opaque placeholders and never reach a signer.
        if let Some((_, raw)) = &built {
            if crate::rails::is_route_live_enabled(&backend.config, &snap.1.route) {
                verify_signing_payload(
                    raw,
                    &PayloadExpectation {
                        bound: &snap.0.bound,
                        quote: &snap.1,
                        intent: &snap.0.intent,
                        signer: &snap.4,
                        treasury_contract: &snap.3.treasury.contract,
                        soroban_method: "dispatch",
                    },
                )
                .map_err(|f| f.into_api(trace_id))?;
                // Record the burner's balance before anything is signed; fail closed if unreadable.
                if snap.1.route == RouteId::CctpStellarSepoliaUsdcV1 {
                    crate::rails::snapshot_pre_burn(
                        &backend.config,
                        backend.pg.as_ref().map(|p| p.pool()),
                        &ctx.session.user.org_id,
                        &prep_id,
                        &snap.3.treasury.contract,
                    )
                    .await
                    .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
                }
            }
        }
        built
    } else {
        None
    };

    let testnet_phase_xdr = if auth.mode == orbitra_rail_common::Mode::Testnet
        && body.phase != Phase::Dispatch
    {
        match body.phase {
            Phase::Reserve => {
                let snap = {
                    let s = backend.store.read().expect("backend read lock");
                    let agg =
                        check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
                    if body.digest != agg.intent.digest {
                        return Err(state_conflict(trace_id));
                    }
                    let has_hold = agg
                        .reservation
                        .as_ref()
                        .is_some_and(|r| r.state == ReservationState::Held);
                    let t_row = s
                        .treasuries
                        .get(&agg.intent.treasury_id)
                        .ok_or_else(|| ApiError::not_found(trace_id))?;
                    let pol_row = s
                        .policies
                        .get(&agg.intent.policy_id)
                        .ok_or_else(|| ApiError::not_found(trace_id))?;
                    let deadline_secs =
                        parse_rfc3339_utc_seconds(&agg.intent.deadline).unwrap_or(0);
                    if agg.intent.status != Status::Authorized
                        || has_hold
                        || t_row.treasury.paused
                        || t_row.spend_suppressed
                        || pol_row.policy.state != PolicyState::Active
                        || now >= deadline_secs
                    {
                        return Err(state_conflict(trace_id));
                    }
                    // The contract needs the proposer's signature too: an operator proposer
                    // is the source account; any other proposer signs an auth entry.
                    let signer = crate::proposer_auth::reserve_operator(
                        &t_row.operators,
                        &t_row.admins,
                        &agg.bound.proposer,
                    )
                    .cloned()
                    .unwrap_or_else(|| ctx.session.user.wallet.clone());
                    let auth_entries = if signer == agg.bound.proposer {
                        Vec::new()
                    } else {
                        crate::proposer_auth::reserve_auth_entries(
                            agg,
                            &t_row.treasury.contract,
                            &signer,
                            now,
                        )
                        .ok_or_else(|| ApiError::proposer_authorization_missing(trace_id))?
                    };
                    require_authorization_fresh(&s, agg, now, false)
                        .map_err(|f| f.into_api(trace_id))?;
                    let quote = s
                        .quotes
                        .get(&agg.intent.quote_id)
                        .map(|q| q.quote.clone())
                        .ok_or_else(|| ApiError::not_found(trace_id))?;
                    (
                        t_row.treasury.contract.clone(),
                        signer,
                        agg.bound.clone(),
                        agg.intent.clone(),
                        quote,
                        auth_entries,
                    )
                };
                let op_sc = crate::rails::encode_sc_address(&snap.1)
                    .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
                let intent_sc = crate::rails::encode_bound_intent_scval(&snap.2)
                    .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
                let xdr = crate::rails::try_prepare_soroban_invoke_with_auth(
                    &backend.config.rails.soroban_rpc_url,
                    &snap.1,
                    &snap.0,
                    "reserve",
                    &[op_sc, intent_sc],
                    &snap.5,
                )
                .await
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
                verify_signing_payload(
                    &xdr,
                    &PayloadExpectation {
                        bound: &snap.2,
                        quote: &snap.4,
                        intent: &snap.3,
                        signer: &snap.1,
                        treasury_contract: &snap.0,
                        soroban_method: "reserve",
                    },
                )
                .map_err(|f| f.into_api(trace_id))?;
                Some(xdr)
            }
            Phase::Void => {
                let snap = {
                    let s = backend.store.read().expect("backend read lock");
                    let agg =
                        check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
                    if body.digest != agg.intent.digest {
                        return Err(state_conflict(trace_id));
                    }
                    if !voidable(agg) {
                        return Err(state_conflict(trace_id));
                    }
                    let t_row = s
                        .treasuries
                        .get(&agg.intent.treasury_id)
                        .ok_or_else(|| ApiError::not_found(trace_id))?;
                    let signer = t_row
                        .admins
                        .first()
                        .cloned()
                        .unwrap_or_else(|| ctx.session.user.wallet.clone());
                    let digest32 = parse_hex32(&body.digest)
                        .ok_or_else(|| ApiError::invalid_request(trace_id))?;
                    (t_row.treasury.contract.clone(), signer, digest32)
                };
                let admin_sc = crate::rails::encode_sc_address(&snap.1)
                    .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
                let digest_sc = crate::rails::encode_sc_bytes(&snap.2);
                let xdr = crate::rails::try_prepare_soroban_invoke_xdr(
                    &backend.config.rails.soroban_rpc_url,
                    &snap.1,
                    &snap.0,
                    "void",
                    &[admin_sc, digest_sc],
                )
                .await
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
                Some(xdr)
            }
            Phase::Mint | Phase::Deposit => {
                let (hashes, signer, treasury_id) = {
                    let s = backend.store.read().expect("backend read lock");
                    let agg =
                        check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
                    if body.digest != agg.intent.digest {
                        return Err(state_conflict(trace_id));
                    }
                    let quote = &s
                        .quotes
                        .get(&agg.intent.quote_id)
                        .ok_or_else(|| ApiError::not_found(trace_id))?
                        .quote;
                    let inbound = quote.route == RouteId::CctpSepoliaStellarUsdcV1;
                    if !(quote.route == RouteId::CctpStellarSepoliaUsdcV1
                        || inbound && body.phase == Phase::Mint)
                    {
                        return Err(ApiError::dependency_unavailable(trace_id));
                    }
                    let burn_network = if inbound {
                        NetworkId::Eip15511155111
                    } else {
                        NetworkId::StellarTestnet
                    };
                    let hashes: Vec<String> = agg
                        .chain_txs
                        .iter()
                        .rev()
                        .filter(|t| t.network == burn_network)
                        .map(|t| t.tx_hash.clone())
                        .collect();
                    let signer = if inbound {
                        ctx.session.user.wallet.clone()
                    } else {
                        quote.beneficiary.clone()
                    };
                    (hashes, signer, agg.intent.treasury_id.clone())
                };
                // None: Circle has not attested the burn yet, or no burn is recorded.
                let org = &ctx.session.user.org_id;
                let t_row = check_treasury_exists(backend, org, &treasury_id, trace_id)?;
                let vault_cfg =
                    crate::rails::config_for_treasury(&backend.config, &t_row.treasury.contract)
                        .await
                        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
                let payload = if signer.starts_with('G') {
                    crate::rails::prepare_inbound_mint_payload(&backend.config, &hashes, &signer)
                        .await
                } else {
                    crate::rails::prepare_destination_payload(
                        &vault_cfg,
                        body.phase == Phase::Mint,
                        &hashes,
                        &body.digest,
                        &signer,
                    )
                    .await
                }
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
                Some(payload)
            }
            _ => return Err(ApiError::policy_denied(trace_id)),
        }
    } else {
        None
    };

    let prepared = {
        // Checked again under the supplier lock and held until the preparation is stored, so no release can
        // slip in between.
        let _holds = if body.phase == Phase::Dispatch {
            let org = &ctx.session.user.org_id;
            Some(
                crate::suppliers::check_dispatch_for_leg(backend, org, &body.digest, trace_id)
                    .await?,
            )
        } else {
            None
        };

        // Mandate gate: a passed hold stays consumed even if a later check refuses this preparation.
        if body.phase == Phase::Dispatch {
            let org = &ctx.session.user.org_id;
            crate::b04::gate_dispatch(backend, org, intent_id, now, trace_id).await?;
        }

        let mut s = backend.store.write().expect("backend write lock");
        let (
            treasury_id,
            quote_id,
            policy_id,
            intent_digest,
            status,
            deadline,
            has_hold,
            assisted,
            attempt_seq,
        ) = {
            let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
            let held = agg
                .reservation
                .as_ref()
                .is_some_and(|r| r.state == ReservationState::Held);
            (
                agg.intent.treasury_id.clone(),
                agg.intent.quote_id.clone(),
                agg.intent.policy_id.clone(),
                agg.intent.digest.clone(),
                agg.intent.status.clone(),
                agg.intent.deadline.clone(),
                held,
                agg.assisted_funding,
                (agg.attempts.len() + 1) as u32,
            )
        };
        if body.digest != intent_digest {
            return Err(state_conflict(trace_id));
        }
        let t_row = s
            .treasuries
            .get(&treasury_id)
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let quote = s
            .quotes
            .get(&quote_id)
            .map(|q| q.quote.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let pol_row = s
            .policies
            .get(&policy_id)
            .cloned()
            .ok_or_else(|| ApiError::not_found(trace_id))?;

        if matches!(body.phase, Phase::Reserve | Phase::Dispatch) {
            let agg = s
                .intents
                .get(intent_id)
                .ok_or_else(|| ApiError::not_found(trace_id))?;
            require_authorization_fresh(&s, agg, now, body.phase == Phase::Dispatch)
                .map_err(|f| f.into_api(trace_id))?;
        }

        let (src_net, dst_net) = route_networks(&quote.route);
        let deadline_secs = parse_rfc3339_utc_seconds(&deadline).unwrap_or(0);
        let prep_network = match body.phase {
            Phase::Reserve => {
                if status != Status::Authorized
                    || has_hold
                    || t_row.treasury.paused
                    || t_row.spend_suppressed
                    || pol_row.policy.state != PolicyState::Active
                    || now >= deadline_secs
                {
                    return Err(state_conflict(trace_id));
                }
                NetworkId::StellarTestnet
            }
            Phase::Dispatch => {
                let valid_state =
                    status == Status::Reserved || (assisted && status == Status::Authorized);
                if !valid_state
                    || t_row.treasury.paused
                    || t_row.spend_suppressed
                    || pol_row.policy.state != PolicyState::Active
                    || now >= deadline_secs
                {
                    return Err(state_conflict(trace_id));
                }
                src_net
            }
            Phase::Mint | Phase::Deposit => {
                let ready = if body.phase == Phase::Mint {
                    matches!(
                        status,
                        Status::Finalized | Status::Pending | Status::Delayed | Status::Delivered
                    )
                } else {
                    matches!(
                        status,
                        Status::Pending | Status::Delivered | Status::Received
                    )
                };
                if !ready {
                    return Err(state_conflict(trace_id));
                }
                dst_net
            }
            Phase::Void => {
                if !s.intents.get(intent_id).is_some_and(voidable) {
                    return Err(state_conflict(trace_id));
                }
                NetworkId::StellarTestnet
            }
            _ => return Err(ApiError::policy_denied(trace_id)),
        };

        let signer = match prep_network {
            NetworkId::StellarTestnet => {
                if body.phase == Phase::Mint {
                    // Anyone may relay an attested mint: whoever pressed the button signs it.
                    ctx.session.user.wallet.clone()
                } else if body.phase == Phase::Void {
                    t_row
                        .admins
                        .first()
                        .cloned()
                        .unwrap_or_else(|| ctx.session.user.wallet.clone())
                } else {
                    // The recorded signer must be the reserve envelope's source account.
                    let proposer = match s.intents.get(intent_id) {
                        Some(a) if body.phase == Phase::Reserve => a.bound.proposer.clone(),
                        _ => String::new(),
                    };
                    crate::proposer_auth::reserve_operator(
                        &t_row.operators,
                        &t_row.admins,
                        &proposer,
                    )
                    .cloned()
                    .unwrap_or_else(|| ctx.session.user.wallet.clone())
                }
            }
            NetworkId::Eip15511155111 => {
                if body.phase == Phase::Dispatch {
                    s.accounts
                        .get(&quote.account_id)
                        .filter(|a| a.binding.network == NetworkId::Eip15511155111)
                        .map(|a| a.binding.address.clone())
                        .filter(|a| a.starts_with("0x"))
                        .unwrap_or_else(|| {
                            if backend.config.rails.funding_source_eoa.starts_with("0x") {
                                backend.config.rails.funding_source_eoa.clone()
                            } else {
                                quote.beneficiary.clone()
                            }
                        })
                } else {
                    quote.beneficiary.clone()
                }
            }
        };
        // Burn once, atomically: the early check above read a snapshot, so two concurrent prepares can
        // both pass it. Re-check under the write lock that also pushes the attempt.
        let inbound = quote.route == RouteId::CctpSepoliaStellarUsdcV1;
        if body.phase == Phase::Dispatch
            && (inbound || quote.route == RouteId::CctpStellarSepoliaUsdcV1)
        {
            let prior = s
                .intents
                .get(intent_id)
                .and_then(|a| crate::rails::burn_already_recorded(a, &prep_network));
            match prior {
                Some(true) if inbound => return Err(inbound_burn_unknown(trace_id)),
                Some(true) => return Err(submission_unknown_err(trace_id)),
                Some(false) => return Err(state_conflict(trace_id)),
                None => {}
            }
        }
        let nonce = hex_prefixed(&sha256(
            format!("prepare:{intent_id}:{:?}:{prep_id}", body.phase).as_bytes(),
        ));
        if !s.active_nonces.insert((
            network_str(&prep_network).to_owned(),
            signer.clone(),
            nonce.clone(),
        )) {
            return Err(state_conflict(trace_id));
        }
        let (unsigned_b64, prepared) = if let Some((prep_from_rail, raw_b64)) = live_dispatch {
            (raw_b64, prep_from_rail)
        } else if let Some(real_xdr) = testnet_phase_xdr {
            let prepared = Prepared {
                id: prep_id.clone(),
                phase: body.phase.clone(),
                network: prep_network.clone(),
                signer: signer.clone(),
                unsigned: real_xdr.clone(),
                digest: body.digest.clone(),
                expires_at: expires_at.clone(),
            };
            (real_xdr, prepared)
        } else if auth.mode == orbitra_rail_common::Mode::Testnet {
            return Err(ApiError::dependency_unavailable(trace_id));
        } else {
            let unsigned_b64 = base64_encode(
                format!(
                    "TX:{:?}:{}:{}:{}",
                    body.phase, t_row.treasury.contract, body.digest, attempt_seq
                )
                .as_bytes(),
            );
            let prepared = Prepared {
                id: prep_id.clone(),
                phase: body.phase.clone(),
                network: prep_network.clone(),
                signer: signer.clone(),
                unsigned: unsigned_b64.clone(),
                digest: body.digest.clone(),
                expires_at: expires_at.clone(),
            };
            (unsigned_b64, prepared)
        };
        let unsigned_hash = hex_prefixed(&sha256(unsigned_b64.as_bytes()));
        let persisted_phase = prepared.phase.clone();
        if let Some(agg) = s.intents.get_mut(intent_id) {
            agg.attempts.push(ExecutionAttempt {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                intent_id: intent_id.to_owned(),
                phase: persisted_phase.clone(),
                sequence: attempt_seq,
                signer: signer.clone(),
                network: prep_network.clone(),
                unsigned_hash,
                expires_at: expires_at.clone(),
                state: AttemptState::Prepared,
            });
        }
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: intent_id.to_owned(),
                treasury_id: treasury_id.clone(),
                phase: persisted_phase.clone(),
                signer,
                network: prep_network,
                nonce,
                digest: body.digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: GovernanceAction::IntentPhase {
                    intent_id: intent_id.to_owned(),
                    phase: persisted_phase,
                    digest: body.digest,
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &treasury_id,
            &ctx.session.user.wallet,
            "intent.prepared",
            &intent_digest,
            trace_id,
            &now_str,
        );
        prepared
    };

    auth.seed_preparation(&ctx.session.user.org_id, intent_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(auth, backend, &ctx, "prepare", StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &prepared))
}

pub async fn submit_intent(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx =
        auth_intent_mutation(auth, backend, req, Permission::Signer, intent_id, trace_id).await?;
    let body: Submit = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_uuid_v4(&body.preparation_id) || !is_valid_hash(&body.tx_hash) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "submit", trace_id)? {
        return Ok(cached);
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    {
        let mut s = backend.store.write().expect("backend write lock");
        let _ = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
        let (prep_subject, prep_treasury, prep_net, prep_closed, prep_tx, prep_phase) = {
            let p = s
                .preparations
                .get(&body.preparation_id)
                .filter(|p| p.org_id == ctx.session.user.org_id)
                .ok_or_else(|| ApiError::not_found(trace_id))?;
            (
                p.subject_id.clone(),
                p.treasury_id.clone(),
                p.network.clone(),
                p.closed,
                p.tx_hash.clone(),
                p.phase.clone(),
            )
        };
        if prep_subject != intent_id || prep_closed || prep_net != body.network {
            return Err(state_conflict(trace_id));
        }
        if let Some(ref existing) = prep_tx {
            if existing != &body.tx_hash {
                return Err(submission_unknown_err(trace_id));
            }
        }
        if let Some(agg) = s.intents.get(intent_id) {
            if agg.chain_txs.iter().any(|tx| tx.result == Outcome::Unknown) {
                return Err(submission_unknown_err(trace_id));
            }
        }

        if let Some(p) = s.preparations.get_mut(&body.preparation_id) {
            p.tx_hash = Some(body.tx_hash.clone());
        }
        let tx_id = derive_scoped_uuid(
            b"ORBITRA/CHAIN_TX/1",
            &[
                &ctx.session.user.org_id,
                &body.preparation_id,
                &body.tx_hash,
            ],
        );
        let fee_asset = match body.network {
            NetworkId::StellarTestnet => STELLAR_NATIVE_ASSET_ID.to_owned(),
            NetworkId::Eip15511155111 => SEPOLIA_NATIVE_ASSET_ID.to_owned(),
        };
        let transition_info = if let Some(agg) = s.intents.get_mut(intent_id) {
            for att in &mut agg.attempts {
                if att.id == body.preparation_id {
                    att.state = AttemptState::Submitted;
                }
            }
            agg.chain_txs.push(ChainTransaction {
                id: tx_id,
                org_id: ctx.session.user.org_id.clone(),
                network: body.network.clone(),
                tx_hash: body.tx_hash.clone(),
                height: "0".to_owned(),
                block_hash: crate::treasury::ZERO_HASH.to_owned(),
                result: Outcome::Pending,
                fee_asset,
                fee: "0".to_owned(),
                observed_at: now_str.clone(),
            });
            if matches!(prep_phase, Phase::Dispatch) {
                Some((
                    Machine::Source,
                    "NONE",
                    "SUBMITTED",
                    "CLIENT",
                    "orbitra.source.submitted.v1",
                ))
            } else {
                None
            }
        } else {
            None
        };
        if let Some((machine, prior, next, actor, ev_type)) = transition_info {
            push_intent_transition(
                &mut s,
                intent_id,
                machine,
                prior,
                next,
                actor,
                ev_type,
                &body.tx_hash,
                &now_str,
            );
        }
        s.outbox_subjects.push((
            ctx.session.user.org_id.clone(),
            "observe.source".to_owned(),
            intent_id.to_owned(),
        ));
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &prep_treasury,
            &ctx.session.user.wallet,
            "intent.submitted",
            &body.tx_hash,
            trace_id,
            &now_str,
        );
    }

    let ack = Ack {
        id: intent_id.to_owned(),
        accepted: true,
    };
    let resp_json = serialize_json_str(&ack, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "submit",
        StatusCode::ACCEPTED,
        resp_json,
    );
    Ok(json_private_response(StatusCode::ACCEPTED, &ack))
}

pub async fn cancel_intent(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_intent_mutation(
        auth,
        backend,
        req,
        Permission::HumanWrite,
        intent_id,
        trace_id,
    )
    .await?;
    let body: Reason = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if body.reason.is_empty() || body.reason.len() > 256 {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "cancel", trace_id)? {
        return Ok(cached);
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    {
        let mut s = backend.store.write().expect("backend write lock");
        let (treasury_id, status, prior_str, had_hold, source_asset, gross, has_submitted) = {
            let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
            let held = agg
                .reservation
                .as_ref()
                .is_some_and(|r| r.state == ReservationState::Held);
            (
                agg.intent.treasury_id.clone(),
                agg.intent.status.clone(),
                status_to_str(&agg.intent.status).to_owned(),
                held,
                agg.bound.source_asset.clone(),
                agg.bound.gross as u128,
                !agg.chain_txs.is_empty(),
            )
        };
        // A prepared dispatch may already be signed and sent: only the chain can void it then.
        let dispatch_prepared = s
            .preparations
            .values()
            .any(|p| p.subject_id == intent_id && p.phase == Phase::Dispatch);
        if has_submitted
            || dispatch_prepared
            || !matches!(
                status,
                Status::Draft | Status::AwaitingApproval | Status::Authorized | Status::Reserved
            )
        {
            return Err(state_conflict(trace_id));
        }

        // A reserved hold lives in the contract: only a signed `void` can free it.
        if had_hold && auth.mode == orbitra_rail_common::Mode::Testnet {
            return Err(ApiError::hold_on_chain(trace_id));
        }

        let ev_id = derive_scoped_hash(b"ORBITRA/CANCEL/1", &[intent_id, &body.reason, &now_str]);
        if had_hold {
            post_ledger(
                &mut s,
                &ctx.session.user.org_id,
                &treasury_id,
                &source_asset,
                Bucket::Free,
                Bucket::Held,
                gross,
                &ev_id,
                &format!("cancel_release:{intent_id}"),
                &now_str,
            )
            .map_err(|_| state_conflict(trace_id))?;
        }
        if let Some(agg) = s.intents.get_mut(intent_id) {
            if let Some(ref mut r) = agg.reservation {
                if r.state == ReservationState::Held {
                    r.state = ReservationState::Released;
                }
            }
            agg.intent.status = Status::Cancelled;
        }
        if had_hold {
            push_intent_transition(
                &mut s,
                intent_id,
                Machine::Reservation,
                "HELD",
                "RELEASED",
                "HUMAN",
                "orbitra.reservation.released.v1",
                &ev_id,
                &now_str,
            );
        }
        push_intent_transition(
            &mut s,
            intent_id,
            Machine::Proposal,
            &prior_str,
            "CANCELLED",
            "HUMAN",
            "orbitra.proposal.cancelled.v1",
            &ev_id,
            &now_str,
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &treasury_id,
            &ctx.session.user.wallet,
            "intent.cancelled",
            &ev_id,
            trace_id,
            &now_str,
        );
    }

    let ack = Ack {
        id: intent_id.to_owned(),
        accepted: true,
    };
    let resp_json = serialize_json_str(&ack, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "cancel",
        StatusCode::ACCEPTED,
        resp_json,
    );
    Ok(json_private_response(StatusCode::ACCEPTED, &ack))
}

pub async fn get_receipt(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    let s = backend.store.read().expect("backend read lock");
    let agg = check_intent_access(&s, &session.user.org_id, intent_id, trace_id)?;
    match &agg.receipt {
        Some(receipt) => Ok(json_private_response(StatusCode::OK, receipt)),
        None => Ok(json_private_response(
            StatusCode::ACCEPTED,
            &Ack {
                id: intent_id.to_owned(),
                accepted: true,
            },
        )),
    }
}

/// The claim beneficiary, or the user whose proof linked that address to this treasury. The
/// transaction itself is still signed by the beneficiary's wallet.
// The link is org-wide, not per treasury: an address binds to one treasury only, and the vault checks msg.sender.
fn may_act_for(s: &BackendStore, agg: &IntentAggregate, user: &User, beneficiary: &str) -> bool {
    beneficiary.eq_ignore_ascii_case(&user.wallet)
        || s.accounts.values().any(|a| {
            a.linked_by.as_deref() == Some(user.id.as_str())
                && a.binding.enabled
                && a.binding.org_id == agg.intent.org_id
                && a.binding.address.eq_ignore_ascii_case(beneficiary)
        })
}

/// One eligibility rule for GET recovery and both POSTs (F02 vectors): only the claim beneficiary may act
/// (an admin cannot substitute), a RECOVERABLE claim is reclaimable at once (OrbitraVault's 24 h delay
/// applies only to FUNDED claims), and any broadcast retry/reclaim whose
/// outcome is not yet applied (unknown submission) suppresses every further attempt.
fn recovery_view(
    s: &BackendStore,
    agg: &IntentAggregate,
    caller: &User,
) -> (bool, bool, &'static str) {
    let Some(claim) = agg.recovery_claims.iter().find(|c| {
        c.state == ClaimState::Recoverable
            && parse_canonical_amount(&c.remaining).is_ok_and(|a| a > 0)
    }) else {
        return (false, false, "NO_RECOVERABLE_CLAIM");
    };
    if agg.intent.status != Status::ActionFailed {
        return (false, false, "NO_RECOVERABLE_CLAIM");
    }
    let unknown = s.preparations.values().any(|p| {
        p.subject_id == agg.intent.id
            && p.org_id == agg.intent.org_id
            && matches!(p.phase, Phase::Retry | Phase::Reclaim)
            && p.tx_hash.is_some()
            && !matches!(p.projection_state.as_str(), "APPLIED" | "FAILED")
    });
    if unknown {
        return (false, false, "SUBMISSION_UNKNOWN");
    }
    if !may_act_for(s, agg, caller, &claim.beneficiary) {
        return (false, false, "NOT_CLAIM_BENEFICIARY");
    }
    let paused = s
        .treasuries
        .get(&agg.intent.treasury_id)
        .is_some_and(|t| t.treasury.paused);
    (!paused, true, "CLAIM_RECOVERABLE")
}

pub async fn get_recovery(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    let s = backend.store.read().expect("backend read lock");
    let agg = check_intent_access(&s, &session.user.org_id, intent_id, trace_id)?;
    let (may_retry, may_reclaim, reason) = recovery_view(&s, agg, &session.user);
    Ok(json_private_response(
        StatusCode::OK,
        &Recovery {
            claims: agg.recovery_claims.clone(),
            may_retry,
            may_reclaim,
            reason: reason.to_owned(),
        },
    ))
}

pub async fn retry_intent(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_intent_mutation(
        auth,
        backend,
        req,
        Permission::Beneficiary,
        intent_id,
        trace_id,
    )
    .await?;
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "retry", trace_id)? {
        return Ok(cached);
    }
    // Callers who may not retry get their usual refusal below, not a capacity answer.
    let may_retry = {
        let s = backend.store.read().expect("backend read lock");
        let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
        recovery_view(&s, agg, &ctx.session.user).0
    };
    if may_retry {
        require_claim_capacity(backend, &ctx.session.user.org_id, intent_id, trace_id).await?;
    }

    let treasury_id = {
        let store = backend.store.read().expect("backend read lock");
        check_intent_access(&store, &ctx.session.user.org_id, intent_id, trace_id)?
            .intent
            .treasury_id
            .clone()
    };
    let org = &ctx.session.user.org_id;
    let t_row = check_treasury_exists(backend, org, &treasury_id, trace_id)?;
    let vault_cfg = crate::rails::config_for_treasury(&backend.config, &t_row.treasury.contract)
        .await
        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
    // Stored attempt sequences count every phase; the vault accepts only its own last attempt + 1.
    let vault_attempt = if auth.mode == orbitra_rail_common::Mode::Testnet {
        crate::rails::vault_last_attempt(&vault_cfg, &body.digest).await
    } else {
        None
    };
    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let prep_id = auth.new_uuid();
    let prepared = {
        let mut s = backend.store.write().expect("backend write lock");
        let (treasury_id, quote_id, intent_digest, status, claim_beneficiary, last_attempt) = {
            let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
            let claim = agg
                .recovery_claims
                .iter()
                .find(|c| {
                    c.state == ClaimState::Recoverable
                        && parse_canonical_amount(&c.remaining).is_ok_and(|a| a > 0)
                })
                .ok_or_else(|| state_conflict(trace_id))?;
            (
                agg.intent.treasury_id.clone(),
                agg.intent.quote_id.clone(),
                agg.intent.digest.clone(),
                agg.intent.status.clone(),
                claim.beneficiary.clone(),
                agg.last_action_attempt,
            )
        };
        if body.digest != intent_digest || status != Status::ActionFailed {
            return Err(state_conflict(trace_id));
        }
        let view = {
            let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
            if !may_act_for(&s, agg, &ctx.session.user, &claim_beneficiary) {
                return Err(ApiError::forbidden(trace_id));
            }
            recovery_view(&s, agg, &ctx.session.user)
        };
        if view.2 == "SUBMISSION_UNKNOWN" || !view.0 {
            return Err(state_conflict(trace_id));
        }
        let route = s
            .quotes
            .get(&quote_id)
            .map(|q| q.quote.route.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if route != RouteId::CctpStellarSepoliaUsdcV1 {
            return Err(unsupported_route(trace_id));
        }
        if auth.mode == orbitra_rail_common::Mode::Testnet
            && (vault_cfg.rails.vault_evm == [0u8; 20]
                || vault_cfg.rails.vault_evm == crate::rails::DEFAULT_LOCAL_VAULT_EVM)
        {
            return Err(ApiError::dependency_unavailable(trace_id));
        }
        if auth.mode == orbitra_rail_common::Mode::Testnet && vault_attempt.is_none() {
            return Err(ApiError::dependency_unavailable(trace_id));
        }
        let attempt = vault_attempt.unwrap_or(last_attempt).saturating_add(1);
        let (_, dst_net) = route_networks(&route);
        let signer = claim_beneficiary;
        let nonce = hex_prefixed(&sha256(format!("retry:{intent_id}:{prep_id}").as_bytes()));
        if !s.active_nonces.insert((
            network_str(&dst_net).to_owned(),
            signer.clone(),
            nonce.clone(),
        )) {
            return Err(state_conflict(trace_id));
        }
        let unsigned_b64 = if dst_net == NetworkId::Eip15511155111 {
            let selector = orbitra_rail_cctp::prepare::keccak256(b"execute(bytes32,uint32)");
            let digest_bytes =
                parse_hex32(&body.digest).ok_or_else(|| ApiError::invalid_request(trace_id))?;
            let mut calldata = Vec::with_capacity(68);
            calldata.extend_from_slice(&selector[..4]);
            calldata.extend_from_slice(&digest_bytes);
            let mut attempt_word = [0u8; 32];
            attempt_word[28..32].copy_from_slice(&attempt.to_be_bytes());
            calldata.extend_from_slice(&attempt_word);
            let vault_addr = format!("0x{}", hex_lower(&vault_cfg.rails.vault_evm));
            crate::rails::encode_evm_json_envelope(
                network_str(&dst_net),
                &signer,
                &vault_addr,
                "execute",
                "0xaa36a7",
                &calldata,
                &body.digest,
                None,
                None,
                None,
                None,
                Some(&nonce),
                None,
            )
        } else if auth.mode == orbitra_rail_common::Mode::Testnet {
            return Err(ApiError::dependency_unavailable(trace_id));
        } else {
            base64_encode(format!("TX:RETRY:{intent_id}:{attempt}:{}", body.digest).as_bytes())
        };
        let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
        let expires_at = format_utc_rfc3339(expires_at_secs);
        let prepared = Prepared {
            id: prep_id.clone(),
            phase: Phase::Retry,
            network: dst_net.clone(),
            signer: signer.clone(),
            unsigned: unsigned_b64.clone(),
            digest: body.digest.clone(),
            expires_at: expires_at.clone(),
        };
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: intent_id.to_owned(),
                treasury_id: treasury_id.clone(),
                phase: Phase::Retry,
                signer,
                network: dst_net,
                nonce,
                digest: body.digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: GovernanceAction::IntentRetry {
                    intent_id: intent_id.to_owned(),
                    attempt,
                    digest: body.digest,
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &treasury_id,
            &ctx.session.user.wallet,
            "intent.prepare_retry",
            &intent_digest,
            trace_id,
            &now_str,
        );
        prepared
    };

    auth.seed_preparation(&ctx.session.user.org_id, intent_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(auth, backend, &ctx, "retry", StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &prepared))
}

pub async fn reclaim_intent(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_intent_mutation(
        auth,
        backend,
        req,
        Permission::Beneficiary,
        intent_id,
        trace_id,
    )
    .await?;
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "reclaim", trace_id)? {
        return Ok(cached);
    }

    let treasury_id = {
        let store = backend.store.read().expect("backend read lock");
        check_intent_access(&store, &ctx.session.user.org_id, intent_id, trace_id)?
            .intent
            .treasury_id
            .clone()
    };
    let org = &ctx.session.user.org_id;
    let t_row = check_treasury_exists(backend, org, &treasury_id, trace_id)?;
    let vault_cfg = crate::rails::config_for_treasury(&backend.config, &t_row.treasury.contract)
        .await
        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let prep_id = auth.new_uuid();
    let prepared = {
        let mut s = backend.store.write().expect("backend write lock");
        let (treasury_id, quote_id, intent_digest, status, claim_beneficiary) = {
            let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
            let claim = agg
                .recovery_claims
                .iter()
                .find(|c| {
                    c.state == ClaimState::Recoverable
                        && parse_canonical_amount(&c.remaining).is_ok_and(|a| a > 0)
                })
                .ok_or_else(|| state_conflict(trace_id))?;
            (
                agg.intent.treasury_id.clone(),
                agg.intent.quote_id.clone(),
                agg.intent.digest.clone(),
                agg.intent.status.clone(),
                claim.beneficiary.clone(),
            )
        };
        if body.digest != intent_digest || status != Status::ActionFailed {
            return Err(state_conflict(trace_id));
        }
        let view = {
            let agg = check_intent_access(&s, &ctx.session.user.org_id, intent_id, trace_id)?;
            if !may_act_for(&s, agg, &ctx.session.user, &claim_beneficiary) {
                return Err(ApiError::forbidden(trace_id));
            }
            recovery_view(&s, agg, &ctx.session.user)
        };
        if view.2 == "SUBMISSION_UNKNOWN" || !view.1 {
            return Err(state_conflict(trace_id));
        }
        let route = s
            .quotes
            .get(&quote_id)
            .map(|q| q.quote.route.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if route != RouteId::CctpStellarSepoliaUsdcV1 {
            return Err(unsupported_route(trace_id));
        }
        if auth.mode == orbitra_rail_common::Mode::Testnet
            && (vault_cfg.rails.vault_evm == [0u8; 20]
                || vault_cfg.rails.vault_evm == crate::rails::DEFAULT_LOCAL_VAULT_EVM)
        {
            return Err(ApiError::dependency_unavailable(trace_id));
        }
        let (_, dst_net) = route_networks(&route);
        let signer = claim_beneficiary;
        let nonce = hex_prefixed(&sha256(format!("reclaim:{intent_id}:{prep_id}").as_bytes()));
        if !s.active_nonces.insert((
            network_str(&dst_net).to_owned(),
            signer.clone(),
            nonce.clone(),
        )) {
            return Err(state_conflict(trace_id));
        }
        let unsigned_b64 = if dst_net == NetworkId::Eip15511155111 {
            let selector = orbitra_rail_cctp::prepare::keccak256(b"reclaim(bytes32)");
            let digest_bytes =
                parse_hex32(&body.digest).ok_or_else(|| ApiError::invalid_request(trace_id))?;
            let mut calldata = Vec::with_capacity(36);
            calldata.extend_from_slice(&selector[..4]);
            calldata.extend_from_slice(&digest_bytes);
            let vault_addr = format!("0x{}", hex_lower(&vault_cfg.rails.vault_evm));
            crate::rails::encode_evm_json_envelope(
                network_str(&dst_net),
                &signer,
                &vault_addr,
                "reclaim",
                "0xaa36a7",
                &calldata,
                &body.digest,
                None,
                None,
                None,
                None,
                Some(&nonce),
                None,
            )
        } else if auth.mode == orbitra_rail_common::Mode::Testnet {
            return Err(ApiError::dependency_unavailable(trace_id));
        } else {
            base64_encode(format!("TX:RECLAIM:{intent_id}:{}", body.digest).as_bytes())
        };
        let expires_at_secs = now.saturating_add(PREP_TTL_SECS);
        let expires_at = format_utc_rfc3339(expires_at_secs);
        let prepared = Prepared {
            id: prep_id.clone(),
            phase: Phase::Reclaim,
            network: dst_net.clone(),
            signer: signer.clone(),
            unsigned: unsigned_b64.clone(),
            digest: body.digest.clone(),
            expires_at: expires_at.clone(),
        };
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: intent_id.to_owned(),
                treasury_id: treasury_id.clone(),
                phase: Phase::Reclaim,
                signer,
                network: dst_net,
                nonce,
                digest: body.digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: GovernanceAction::IntentReclaim {
                    intent_id: intent_id.to_owned(),
                    digest: body.digest,
                },
            },
        );
        let _ = append_audit(
            &mut s,
            &ctx.session.user.org_id,
            &treasury_id,
            &ctx.session.user.wallet,
            "intent.prepare_reclaim",
            &intent_digest,
            trace_id,
            &now_str,
        );
        prepared
    };

    auth.seed_preparation(&ctx.session.user.org_id, intent_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(auth, backend, &ctx, "reclaim", StatusCode::OK, resp_json);
    Ok(json_private_response(StatusCode::OK, &prepared))
}

pub async fn get_reports(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session = auth_read_fresh(
        auth,
        backend,
        headers,
        Permission::HumanAuditExport,
        true,
        trace_id,
    )
    .await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "reports",
        false,
        now,
        trace_id,
    )?;
    let s = backend.store.read().expect("backend read lock");
    let snap = q.snapshot_seq.unwrap_or(s.next_row_no);

    enum ReportRow {
        Ledger(LedgerEntry),
        Audit(AuditEvent),
    }

    let mut combined: Vec<(u64, String, ReportRow)> = Vec::new();
    for r in &s.ledger {
        if r.entry.org_id == session.user.org_id
            && r.entry.treasury_id == treasury_id
            && r.row_no <= snap
            && (r.row_no > q.last_seq || (r.row_no == q.last_seq && r.entry.id > q.last_id))
        {
            combined.push((
                r.row_no,
                r.entry.id.clone(),
                ReportRow::Ledger(r.entry.clone()),
            ));
        }
    }
    for r in &s.audit {
        if r.event.org_id == session.user.org_id
            && r.event.treasury_id == treasury_id
            && r.row_no <= snap
            && (r.row_no > q.last_seq || (r.row_no == q.last_seq && r.event.id > q.last_id))
        {
            combined.push((
                r.row_no,
                r.event.id.clone(),
                ReportRow::Audit(r.event.clone()),
            ));
        }
    }
    combined.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let has_more = combined.len() > q.limit;
    let take = combined.len().min(q.limit);
    let next = if has_more {
        let last = &combined[take - 1];
        encode_snapshot_cursor(
            &session.user.org_id,
            "reports",
            "",
            snap,
            last.0,
            &last.1,
            now,
        )
    } else {
        "END".to_owned()
    };
    let mut ledger = Vec::new();
    let mut audit = Vec::new();
    for (_, _, item) in combined.into_iter().take(take) {
        match item {
            ReportRow::Ledger(e) => ledger.push(e),
            ReportRow::Audit(e) => audit.push(e),
        }
    }
    let report = Report {
        as_of: format_utc_rfc3339(now),
        ledger,
        audit,
        next,
    };
    Ok(json_private_response(StatusCode::OK, &report))
}

pub async fn list_proposals(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    headers: &HeaderMap,
    raw_query: Option<&str>,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Member, false, trace_id).await?;
    let _ = check_treasury_exists(backend, &session.user.org_id, treasury_id, trace_id)?;
    let now = auth.now_secs();
    let q = parse_snapshot_query(
        raw_query,
        &session.user.org_id,
        "proposals",
        false,
        now,
        trace_id,
    )?;
    let (items, next) = {
        let s = backend.store.read().expect("backend read lock");
        let snap = q.snapshot_seq.unwrap_or(s.next_row_no);
        let mut matched: Vec<(u64, String, AgentProposal)> = s
            .proposals
            .iter()
            .filter(|r| {
                r.proposal.org_id == session.user.org_id
                    && r.proposal.treasury_id == treasury_id
                    && r.row_no <= snap
                    && (r.row_no > q.last_seq
                        || (r.row_no == q.last_seq && r.proposal.id > q.last_id))
            })
            .map(|r| (r.row_no, r.proposal.id.clone(), r.proposal.clone()))
            .collect();
        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let has_more = matched.len() > q.limit;
        let take = matched.len().min(q.limit);
        let next = if has_more {
            let last = &matched[take - 1];
            encode_snapshot_cursor(
                &session.user.org_id,
                "proposals",
                "",
                snap,
                last.0,
                &last.1,
                now,
            )
        } else {
            "END".to_owned()
        };
        let items: Vec<AgentProposal> = matched.into_iter().take(take).map(|x| x.2).collect();
        (items, next)
    };
    page_response(items, &next, trace_id).await
}

/// Funds already committed toward a rebalance target, so the planner must not propose them again.
fn counts_toward_target(reservation: Option<&ReservationState>, status: &Status) -> bool {
    reservation == Some(&ReservationState::Held)
        || is_in_flight(status)
        || *status == Status::RetryPending
}

#[cfg(test)]
mod planner_in_flight_tests {
    use super::*;

    #[test]
    fn aud_17_planner_counts_every_held_or_in_flight_intent() {
        let held = Some(&ReservationState::Held);
        for s in [
            Status::Reserved,
            Status::Prepared,
            Status::Submitted,
            Status::SubmissionUnknown,
        ] {
            assert!(counts_toward_target(held, &s));
        }
        for s in [
            Status::Finalized,
            Status::Pending,
            Status::Delayed,
            Status::Delivered,
            Status::RetryPending,
        ] {
            assert!(counts_toward_target(Some(&ReservationState::Used), &s));
        }
        assert!(!counts_toward_target(None, &Status::Authorized));
        assert!(!counts_toward_target(
            Some(&ReservationState::Released),
            &Status::Cancelled
        ));
    }
}

pub async fn propose_plan(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Planner,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    let body: PlanRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_uuid_v4(&body.delegation_id)
        || !is_valid_uuid_v4(&body.account_id)
        || !is_valid_address(&body.beneficiary)
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !is_valid_amount(&body.target, false) {
        return Err(ApiError::invalid_amount(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "propose", trace_id)? {
        return Ok(cached);
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let proposal_id = auth.new_uuid();
    let quote_id = auth.new_uuid();

    let mut fetched: Option<(String, crate::rails::LiveQuoteFees)> = None;
    let proposal = loop {
        let q_req = {
            let mut s = backend.store.write().expect("backend write lock");
            let del_row = s
                .delegations
                .get(&body.delegation_id)
                .filter(|d| {
                    d.delegation.org_id == ctx.session.user.org_id
                        && d.delegation.treasury_id == treasury_id
                })
                .cloned()
                .ok_or_else(|| ApiError::not_found(trace_id))?;
            if del_row.delegation.revoked {
                return Err(ApiError::forbidden(trace_id));
            }
            if ctx.session.user.role == Role::Agent
                && del_row.delegation.user_id != ctx.session.user.id
            {
                return Err(ApiError::forbidden(trace_id));
            }
            let del_exp = parse_rfc3339_utc_seconds(&del_row.delegation.expires_at)
                .map_err(|_| ApiError::forbidden(trace_id))?;
            if now >= del_exp {
                return Err(ApiError::forbidden(trace_id));
            }
            let target = parse_canonical_amount(&body.target)
                .map_err(|_| ApiError::invalid_amount(trace_id))?;
            // agent-protocol.md: target and deficit are in destination units.
            let route = del_row.delegation.route.clone();
            let scale: u128 = match route {
                RouteId::CctpStellarSepoliaUsdcV1 | RouteId::OftStellarSepoliaOrblzV1 => 10,
                RouteId::ItsStellarSepoliaOrbaxV1 => 1,
                RouteId::CctpSepoliaStellarUsdcV1 => return Err(unsupported_route(trace_id)),
            };
            let destination_asset = resolve_route_spec(
                &QuoteRequest {
                    treasury_id: treasury_id.to_owned(),
                    account_id: body.account_id.clone(),
                    route: route.clone(),
                    asset: del_row.delegation.asset.clone(),
                    gross: String::new(),
                    beneficiary: body.beneficiary.clone(),
                    action: Action::Transfer,
                },
                0,
                trace_id,
            )?
            .destination_asset;
            let network = route_networks(&route).1;
            let destination = s
                .accounts
                .values()
                .find(|a| {
                    a.binding.org_id == ctx.session.user.org_id
                        && a.binding.treasury_id == treasury_id
                        && a.binding.enabled
                        && a.binding.network == network
                        && a.binding.address.eq_ignore_ascii_case(&body.beneficiary)
                })
                .map(|a| a.binding.id.clone())
                .ok_or_else(|| state_conflict(trace_id))?;
            // Ownership before any balance lookup: a bounded gross would reveal another balance.
            let source = s
                .accounts
                .get(&body.account_id)
                .filter(|a| {
                    a.binding.org_id == ctx.session.user.org_id
                        && a.binding.treasury_id == treasury_id
                })
                .ok_or_else(|| ApiError::not_found(trace_id))?;
            if !source.binding.enabled {
                return Err(state_conflict(trace_id));
            }
            let fresh = |account: &str, asset: &str| -> Result<u128, ApiError> {
                let obs = s
                    .balances
                    .get(&(
                        ctx.session.user.org_id.clone(),
                        account.to_owned(),
                        asset.to_owned(),
                    ))
                    .ok_or_else(|| state_conflict(trace_id))?;
                let obs_secs = parse_rfc3339_utc_seconds(&obs.obs.observed_at)
                    .map_err(|_| state_conflict(trace_id))?;
                if now.saturating_sub(obs_secs) > AGENT_FRESH_OBS_SECS {
                    return Err(state_conflict(trace_id));
                }
                parse_canonical_amount(&obs.obs.observed).map_err(|_| state_conflict(trace_id))
            };
            // Fail on a stale source balance before anything else; it bounds the gross below.
            fresh(&body.account_id, &del_row.delegation.asset)?;
            let observed_amt = fresh(&destination, destination_asset)?;
            let beneficiary = bound_beneficiary(&body.beneficiary);
            let in_flight: u128 = s
                .intents
                .values()
                .filter(|agg| {
                    agg.intent.org_id == ctx.session.user.org_id
                        && agg.intent.treasury_id == treasury_id
                        && agg.bound.destination_asset == destination_asset
                        && agg.bound.beneficiary == beneficiary
                        && counts_toward_target(
                            agg.reservation.as_ref().map(|r| &r.state),
                            &agg.intent.status,
                        )
                })
                .map(|agg| agg.bound.gross as u128 / scale)
                .sum();
            let current = observed_amt.saturating_add(in_flight);
            let deficit = target
                .saturating_sub(current)
                .checked_mul(scale)
                .ok_or_else(|| ApiError::invalid_amount(trace_id))?;
            let cap = parse_canonical_amount(&del_row.delegation.cap)
                .map_err(|_| ApiError::policy_denied(trace_id))?;
            let gross = deficit.min(cap);
            if gross == 0 {
                return Err(ApiError::policy_denied(trace_id));
            }

            let mut q_req = QuoteRequest {
                treasury_id: treasury_id.to_owned(),
                account_id: body.account_id.clone(),
                route: del_row.delegation.route.clone(),
                asset: del_row.delegation.asset.clone(),
                gross: gross.to_string(),
                beneficiary: body.beneficiary.clone(),
                action: Action::Transfer,
            };
            // AUD-13: bound by available balance and each active policy's remaining limits, then
            // keep only what that policy accepts (pause, window, beneficiary).
            // Read the treasury again: it can change during the fee fetch.
            let t_now = s
                .treasuries
                .get(treasury_id)
                .ok_or_else(|| ApiError::not_found(trace_id))?;
            let org = &ctx.session.user.org_id;
            let asset = &q_req.asset;
            let amount = |v: &str| parse_canonical_amount(v).unwrap_or(0);
            let held: u128 = s
                .intents
                .values()
                .filter(|agg| {
                    agg.intent.org_id == *org
                        && agg.intent.treasury_id == treasury_id
                        && agg.bound.source_asset == *asset
                })
                .filter_map(|agg| agg.reservation.as_ref())
                .filter(|r| r.state == ReservationState::Held)
                .map(|r| amount(&r.gross))
                .sum();
            let used_today = t_now
                .daily_used_by_asset_day
                .get(&(asset.clone(), now / crate::treasury::SECONDS_PER_DAY))
                .copied()
                .unwrap_or(0);
            let lifetime = t_now
                .lifetime_dispatched_by_asset
                .get(asset)
                .copied()
                .unwrap_or(0);
            let account_held = crate::treasury::exposure_for_account(
                &s,
                org,
                treasury_id,
                &body.account_id,
                asset,
            )
            .0;
            let available = fresh(&body.account_id, asset)?.saturating_sub(account_held);
            let bounded = s
                .policies
                .values()
                .filter(|p| {
                    p.policy.org_id == *org
                        && p.policy.treasury_id == treasury_id
                        && p.policy.state == PolicyState::Active
                })
                .filter_map(|p| {
                    let rules = &p.policy.rules;
                    let max = gross
                        .min(available)
                        .min(amount(&rules.per_intent))
                        .min(amount(&rules.daily).saturating_sub(used_today.saturating_add(held)))
                        .min(amount(&rules.exposure).saturating_sub(lifetime.saturating_add(held)));
                    // Round down to what the destination precision can carry.
                    let req = QuoteRequest {
                        gross: (max - max % scale).to_string(),
                        ..q_req.clone()
                    };
                    evaluate_policy_predicates(
                        &s,
                        t_now,
                        &p.policy,
                        &req,
                        now,
                        &ctx.session.user.wallet,
                        "",
                    )
                    .allowed
                    .then_some(max - max % scale)
                })
                .max()
                .ok_or_else(|| ApiError::policy_denied(trace_id))?;
            q_req.gross = bounded.to_string();
            let live_fees = match &fetched {
                Some((gross, fees)) if *gross == q_req.gross => Some(*fees),
                _ => None,
            };
            if auth.mode == orbitra_rail_common::Mode::Testnet && live_fees.is_none() {
                q_req
            } else {
                let mut quote_row = build_quote_for_request(
                    &s,
                    backend,
                    &t_row,
                    quote_id.clone(),
                    &q_req,
                    now,
                    live_fees,
                    &auth.mode,
                    trace_id,
                )?;
                // Intent creation denies a quote outside its policy's fee caps or minimum.
                let q = &quote_row.quote;
                let creatable = s.policies.values().any(|p| {
                    let rules = &p.policy.rules;
                    p.policy.org_id == *org
                        && p.policy.treasury_id == treasury_id
                        && p.policy.state == PolicyState::Active
                        && amount(&q.fee) <= amount(&rules.fee_cap)
                        && amount(&q.native_cap) <= amount(&rules.native_cap)
                        && amount(&q.minimum) >= amount(&rules.minimum)
                        && evaluate_policy_predicates(
                            &s,
                            t_now,
                            &p.policy,
                            &q_req,
                            now,
                            &ctx.session.user.wallet,
                            "",
                        )
                        .allowed
                });
                if !creatable {
                    return Err(ApiError::policy_denied(trace_id));
                }
                // AUD-24: the persisted proposal is the delegation lease, so it survives a restart.
                let held = s.proposals.iter().rev().find(|p| {
                    p.proposal.org_id == *org
                        && p.proposal.delegation_id == body.delegation_id
                        && parse_rfc3339_utc_seconds(&p.proposal.created_at).is_ok_and(|at| {
                            now.saturating_sub(at) < orbitra_agent::DELEGATION_LEASE_SECS
                        })
                });
                if let Some(held) = held {
                    let same = held.proposal.target == body.target
                        && s.quotes.get(&held.proposal.quote_id).is_some_and(|h| {
                            h.quote.account_id == body.account_id
                                && h.quote.beneficiary == body.beneficiary
                        });
                    if !same {
                        return Err(ApiError::policy_denied(trace_id));
                    }
                    break held.proposal.clone();
                }
                quote_row.row_no = s.alloc_row_no();
                let snapshot = quote_row.quote.snapshot.clone();
                s.quotes.insert(quote_id.clone(), quote_row);

                let proposal = AgentProposal {
                    id: proposal_id,
                    org_id: ctx.session.user.org_id.clone(),
                    treasury_id: treasury_id.to_owned(),
                    delegation_id: body.delegation_id,
                    quote_id,
                    reason: "DEFICIT_REBALANCE".to_owned(),
                    snapshot: snapshot.clone(),
                    target: body.target,
                    created_at: now_str.clone(),
                };
                let row_no = s.alloc_row_no();
                s.proposals.push(ProposalRow {
                    row_no,
                    proposal: proposal.clone(),
                    route: del_row.delegation.route,
                    asset: del_row.delegation.asset,
                    gross: q_req.gross.clone(),
                });
                let _ = append_audit(
                    &mut s,
                    &ctx.session.user.org_id,
                    treasury_id,
                    &ctx.session.user.wallet,
                    "agent.proposed",
                    &snapshot,
                    trace_id,
                    &now_str,
                );
                break proposal;
            }
        };
        let fees =
            crate::rails::fetch_live_quote_fees(&backend.config, &q_req, &ctx.session.user.org_id)
                .await
                .ok()
                .flatten()
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        fetched = Some((q_req.gross, fees));
    };

    let resp_json = serialize_json_str(&proposal, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "propose",
        StatusCode::CREATED,
        resp_json,
    );
    Ok(json_private_response(StatusCode::CREATED, &proposal))
}

impl BackendState {
    pub fn seed_opening_balance(
        &self,
        org_id: &str,
        treasury_id: &str,
        asset: &str,
        amount: u128,
        evidence_id: &str,
        occurred_at: &str,
    ) -> Result<(), String> {
        let mut s = self.store.write().expect("backend write lock");
        post_ledger(
            &mut s,
            org_id,
            treasury_id,
            asset,
            Bucket::Free,
            Bucket::Opening,
            amount,
            evidence_id,
            &format!("opening:{treasury_id}:{asset}"),
            occurred_at,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn observe_destination_outcome(
        &self,
        org_id: &str,
        intent_id: &str,
        tx_hash: &str,
        message_key: &str,
        actual_dest: u128,
        fee_src: u128,
        action_succeeded: bool,
        now_secs: u64,
    ) -> Result<(), String> {
        let now_str = format_utc_rfc3339(now_secs);
        let mut s = self.store.write().expect("backend write lock");
        let (treasury_id, source_asset, dest_asset, gross, route, beneficiary_addr, action) = {
            let agg = s
                .intents
                .get(intent_id)
                .filter(|a| a.intent.org_id == org_id)
                .ok_or_else(|| "missing intent".to_owned())?;
            let q = s
                .quotes
                .get(&agg.intent.quote_id)
                .ok_or_else(|| "missing quote".to_owned())?;
            (
                agg.intent.treasury_id.clone(),
                agg.bound.source_asset.clone(),
                agg.bound.destination_asset.clone(),
                agg.bound.gross as u128,
                q.quote.route.clone(),
                q.quote.beneficiary.clone(),
                q.quote.action.clone(),
            )
        };

        // EVD-02: a receipt leg without event id, tx reference or beneficiary is never projected.
        if message_key.is_empty() || tx_hash.is_empty() || beneficiary_addr.is_empty() {
            return Err("receipt leg incomplete".to_owned());
        }
        let (_, dst_net) = route_networks(&route);
        let msg_id = derive_scoped_uuid(b"ORBITRA/MSG/1", &[org_id, intent_id, message_key]);
        let dst_tx_id = derive_scoped_uuid(b"ORBITRA/DST_TX/1", &[org_id, intent_id, tx_hash]);
        let receipt_id =
            derive_scoped_uuid(b"ORBITRA/RECEIPT/1", &[org_id, intent_id, message_key]);
        let source_tx_id = s
            .intents
            .get(intent_id)
            .and_then(|a| a.chain_txs.first())
            .map(|t| t.id.clone())
            .unwrap_or_else(|| derive_scoped_uuid(b"ORBITRA/SRC_TX/1", &[org_id, intent_id]));

        // Balanced settlement: gross = fee + settled, and every posting must be new or identical before any
        // state changes, so a conflicting replay aborts the whole unit instead of leaving half a journal.
        let src_settle = gross
            .checked_sub(fee_src)
            .ok_or_else(|| "fee exceeds gross".to_owned())?;
        {
            let (dest_bucket, dest_leg) = if action_succeeded {
                (
                    Bucket::Beneficiary,
                    format!("dest_credit_complete:{intent_id}"),
                )
            } else {
                (Bucket::Claim, format!("dest_claim_funded:{intent_id}"))
            };
            let planned = [
                (
                    &source_asset,
                    Bucket::Fees,
                    Bucket::Transit,
                    fee_src,
                    format!("source_fee:{intent_id}"),
                ),
                (
                    &source_asset,
                    Bucket::Bridge,
                    Bucket::Transit,
                    src_settle,
                    format!("source_settled:{intent_id}"),
                ),
                (
                    &dest_asset,
                    dest_bucket,
                    Bucket::Opening,
                    actual_dest,
                    dest_leg,
                ),
            ];
            for (asset, d, c, amt, leg) in &planned {
                if *amt > 0 {
                    crate::treasury::ledger_posting_check(
                        &s,
                        org_id,
                        &treasury_id,
                        asset,
                        d,
                        c,
                        *amt,
                        tx_hash,
                        leg,
                    )?;
                }
            }
        }
        if fee_src > 0 {
            post_ledger(
                &mut s,
                org_id,
                &treasury_id,
                &source_asset,
                Bucket::Fees,
                Bucket::Transit,
                fee_src,
                tx_hash,
                &format!("source_fee:{intent_id}"),
                &now_str,
            )?;
        }
        if src_settle > 0 {
            post_ledger(
                &mut s,
                org_id,
                &treasury_id,
                &source_asset,
                Bucket::Bridge,
                Bucket::Transit,
                src_settle,
                tx_hash,
                &format!("source_settled:{intent_id}"),
                &now_str,
            )?;
        }

        if let Some(agg) = s.intents.get_mut(intent_id) {
            agg.provider_message = Some(ProviderMessage {
                id: msg_id.clone(),
                org_id: org_id.to_owned(),
                intent_id: intent_id.to_owned(),
                route,
                source_tx_id,
                message_key: message_key.to_owned(),
                payload_hash: agg.intent.digest.clone(),
                outcome: Outcome::Confirmed,
            });
            agg.receipt = Some(Receipt {
                id: receipt_id.clone(),
                org_id: org_id.to_owned(),
                intent_id: intent_id.to_owned(),
                message_id: msg_id,
                tx_id: dst_tx_id.clone(),
                asset: dest_asset.clone(),
                actual: actual_dest.to_string(),
                fee: fee_src.to_string(),
                beneficiary: beneficiary_addr.clone(),
                observed_at: now_str.clone(),
            });
            agg.chain_txs.push(ChainTransaction {
                id: dst_tx_id.clone(),
                org_id: org_id.to_owned(),
                network: dst_net,
                tx_hash: tx_hash.to_owned(),
                height: "100".to_owned(),
                block_hash: tx_hash.to_owned(),
                result: if action_succeeded {
                    Outcome::Confirmed
                } else {
                    Outcome::Failed
                },
                fee_asset: dest_asset.clone(),
                fee: "0".to_owned(),
                observed_at: now_str.clone(),
            });
            agg.dest_actions.push(DestinationAction {
                id: derive_scoped_uuid(b"ORBITRA/DST_ACT/1", &[org_id, intent_id, tx_hash]),
                org_id: org_id.to_owned(),
                receipt_id: receipt_id.clone(),
                sequence: 1,
                action,
                result: if action_succeeded {
                    Outcome::Confirmed
                } else {
                    Outcome::Failed
                },
                tx_id: dst_tx_id,
            });
        }

        push_intent_transition(
            &mut s,
            intent_id,
            Machine::Delivery,
            "PENDING",
            "DELIVERED",
            "INDEXER",
            "orbitra.delivery.delivered.v1",
            tx_hash,
            &now_str,
        );

        if action_succeeded {
            if let Some(agg) = s.intents.get_mut(intent_id) {
                agg.intent.status = Status::Completed;
            }
            push_intent_transition(
                &mut s,
                intent_id,
                Machine::Action,
                "NONE",
                "COMPLETED",
                "CONTRACT",
                "orbitra.action.completed.v1",
                tx_hash,
                &now_str,
            );
            post_ledger(
                &mut s,
                org_id,
                &treasury_id,
                &dest_asset,
                Bucket::Beneficiary,
                Bucket::Opening,
                actual_dest,
                tx_hash,
                &format!("dest_credit_complete:{intent_id}"),
                &now_str,
            )?;
        } else {
            let claim_id =
                derive_scoped_uuid(b"ORBITRA/CLAIM/1", &[org_id, intent_id, &receipt_id]);
            if let Some(agg) = s.intents.get_mut(intent_id) {
                agg.funded_at_secs = Some(now_secs);
                agg.action_failed = true;
                agg.intent.status = Status::ActionFailed;
                agg.recovery_claims.push(RecoveryClaim {
                    id: claim_id,
                    org_id: org_id.to_owned(),
                    receipt_id,
                    beneficiary: beneficiary_addr,
                    asset: dest_asset.clone(),
                    funded: actual_dest.to_string(),
                    remaining: actual_dest.to_string(),
                    state: ClaimState::Recoverable,
                });
            }
            push_intent_transition(
                &mut s,
                intent_id,
                Machine::Action,
                "NONE",
                "ACTION_FAILED",
                "CONTRACT",
                "orbitra.action.failed.v1",
                tx_hash,
                &now_str,
            );
            push_intent_transition(
                &mut s,
                intent_id,
                Machine::Recovery,
                "NONE",
                "RECOVERABLE",
                "CONTRACT",
                "orbitra.recovery.recoverable.v1",
                tx_hash,
                &now_str,
            );
            post_ledger(
                &mut s,
                org_id,
                &treasury_id,
                &dest_asset,
                Bucket::Claim,
                Bucket::Opening,
                actual_dest,
                tx_hash,
                &format!("dest_claim_funded:{intent_id}"),
                &now_str,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{handle_challenge, handle_verify, CSRF_HEADER};
    use crate::router_with_backend;
    use axum::http::header;
    use orbitra_rail_common::{
        Mode, PolicyState, PolicyVersion, RecoveryClaim, Rules, Treasury, User,
    };
    use tokio::net::TcpListener;

    async fn spawn_api(app: axum::Router) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        format!("http://{addr}")
    }

    #[test]
    fn intent_deadline_stops_at_utc_midnight() {
        let day = 86_400 * 20_000;
        assert_eq!(super::intent_deadline(day + 60, day * 2), day + 3_660);
        assert_eq!(super::intent_deadline(day - 600, day * 2), day);
        assert_eq!(super::intent_deadline(day - 600, day - 60), day - 60);
    }

    #[tokio::test]
    async fn recovery_routes_and_vault_guards_enforce_cctp_outbound_only() {
        let org_id = "00000000-0000-4000-8000-000000000211";
        let tr_id = "00000000-0000-4000-8000-000000000212";
        let pol_id = "00000000-0000-4000-8000-000000000213";
        let q_oft_id = "00000000-0000-4000-8000-000000000214";
        let q_cctp_id = "00000000-0000-4000-8000-000000000215";
        let int_oft_id = "00000000-0000-4000-8000-000000000216";
        let int_cctp_id = "00000000-0000-4000-8000-000000000217";
        let user_id = "00000000-0000-4000-8000-000000000218";
        let acc_id = "00000000-0000-4000-8000-000000000219";
        let digest = "0x0606060606060606060606060606060606060606060606060606060606060606";
        let now = 1_797_700_000u64;
        let contract = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        let admin_sk_bytes = [0x91u8; 32];
        let sk = ed25519_dalek::SigningKey::from_bytes(&admin_sk_bytes);
        let admin_pk = sk.verifying_key().to_bytes();
        let admin_g = stellar_strkey::ed25519::PublicKey(admin_pk).to_string();

        let mut auth = AuthState::empty("https://orbitra.79-137-204-191.nip.io");
        auth.mode = Mode::Testnet;
        auth.set_auth_signing_secret_for_test([0x92u8; 32]);
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "Recovery Guard Org");
        auth.seed_user(User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: admin_g.clone(),
            role: Role::Admin,
            enabled: true,
        });
        auth.seed_intent(org_id, tr_id, int_oft_id);
        auth.seed_intent(org_id, tr_id, int_cctp_id);

        let mut backend = BackendState::empty();
        backend.config.rails.mode = "TESTNET".to_owned();
        backend.config.rails.vault_evm = crate::rails::DEFAULT_LOCAL_VAULT_EVM;
        backend.seed_org(org_id, "Recovery Guard Org", &format_utc_rfc3339(now));
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "T".to_owned(),
                contract: contract.to_owned(),
                epoch: "0x1111111111111111111111111111111111111111111111111111111111111111"
                    .to_owned(),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![admin_g.clone()],
            vec![admin_g.clone()],
        );
        backend.seed_policy(PolicyVersion {
            id: pol_id.to_owned(),
            org_id: org_id.to_owned(),
            treasury_id: tr_id.to_owned(),
            version: 1,
            rules: Rules {
                start: format_utc_rfc3339(now - 60),
                end: format_utc_rfc3339(now + 7200),
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                routes: vec![
                    RouteId::OftStellarSepoliaOrblzV1,
                    RouteId::CctpStellarSepoliaUsdcV1,
                ],
                beneficiaries: vec!["0x1111111111111111111111111111111111111111".to_owned()],
                actions: vec![Action::ReferenceDeposit],
                per_intent: "10000000".to_owned(),
                daily: "10000000".to_owned(),
                exposure: "10000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "1000000".to_owned(),
                minimum: "100".to_owned(),
                threshold: 1,
                approvers: vec![admin_g.clone()],
            },
            digest: "0x4444444444444444444444444444444444444444444444444444444444444444".to_owned(),
            state: PolicyState::Active,
        });
        {
            let mut s = backend.store.write().unwrap();
            for (q_id, route, asset, dst_asset) in [
                (
                    q_oft_id,
                    RouteId::OftStellarSepoliaOrblzV1,
                    ORBLZ_SOURCE_ASSET_ID,
                    ORBLZ_DEST_ASSET_ID,
                ),
                (
                    q_cctp_id,
                    RouteId::CctpStellarSepoliaUsdcV1,
                    STELLAR_USDC_ASSET_ID,
                    SEPOLIA_USDC_ASSET_ID,
                ),
            ] {
                let q_row = s.alloc_row_no();
                s.quotes.insert(
                    q_id.to_owned(),
                    QuoteRow {
                        row_no: q_row,
                        quote: Quote {
                            capacity: None,
                            id: q_id.to_owned(),
                            org_id: org_id.to_owned(),
                            treasury_id: tr_id.to_owned(),
                            account_id: acc_id.to_owned(),
                            route,
                            asset: asset.to_owned(),
                            gross: "1000000".to_owned(),
                            beneficiary: "0x1111111111111111111111111111111111111111".to_owned(),
                            action: Action::ReferenceDeposit,
                            destination_asset: dst_asset.to_owned(),
                            fee: "0".to_owned(),
                            fee_cap: "10000".to_owned(),
                            native_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
                            native_cap: "100000".to_owned(),
                            minimum: "99000".to_owned(),
                            expires_at: format_utc_rfc3339(now + 3600),
                            snapshot:
                                "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                                    .to_owned(),
                        },
                        quote_hash:
                            "0x7777777777777777777777777777777777777777777777777777777777777777"
                                .to_owned(),
                        account_network: NetworkId::StellarTestnet,
                    },
                );
            }
            for (int_id, q_id, route_code_val) in
                [(int_oft_id, q_oft_id, 2u32), (int_cctp_id, q_cctp_id, 1u32)]
            {
                let i_row = s.alloc_row_no();
                s.intents.insert(
                    int_id.to_owned(),
                    IntentAggregate {
                        row_no: i_row,
                        intent: Intent {
                            id: int_id.to_owned(),
                            org_id: org_id.to_owned(),
                            treasury_id: tr_id.to_owned(),
                            quote_id: q_id.to_owned(),
                            policy_id: pol_id.to_owned(),
                            proposer_id: user_id.to_owned(),
                            nonce:
                                "0x8888888888888888888888888888888888888888888888888888888888888888"
                                    .to_owned(),
                            digest: digest.to_owned(),
                            deadline: format_utc_rfc3339(now + 3600),
                            status: Status::ActionFailed,
                            revision: 1,
                        },
                        bound: BoundIntent {
                            epoch: [0x11; 32],
                            org: [0x22; 16],
                            treasury: contract.to_owned(),
                            network_hash: [0x33; 32],
                            version: 1,
                            policy_hash: [0x44; 32],
                            proposer: admin_g.clone(),
                            grant_id: [0; 32],
                            route: route_code_val,
                            chain_id: SEPOLIA_CHAIN_ID,
                            source_asset: STELLAR_USDC_ASSET_ID.to_owned(),
                            destination_asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                            gross: 1_000_000,
                            beneficiary: [0x11; 20],
                            action: 1,
                            handler: [0x22; 20],
                            minimum: 99_000,
                            fee_cap: 10_000,
                            native_cap: 100_000,
                            quote_hash: [0x77; 32],
                            nonce: [0x88; 32],
                            deadline: now + 3600,
                        },
                        assisted_funding: false,
                        transitions: Vec::new(),
                        approvals: BTreeMap::new(),
                        reservation: None,
                        attempts: Vec::new(),
                        chain_txs: Vec::new(),
                        provider_message: None,
                        receipt: None,
                        dest_actions: Vec::new(),
                        recovery_claims: vec![RecoveryClaim {
                            id: "00000000-0000-4000-8000-000000000220".to_owned(),
                            org_id: org_id.to_owned(),
                            receipt_id: "00000000-0000-4000-8000-000000000221".to_owned(),
                            beneficiary: admin_g.clone(),
                            asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                            funded: "99000".to_owned(),
                            remaining: "99000".to_owned(),
                            state: ClaimState::Recoverable,
                        }],
                        funded_at_secs: Some(now.saturating_sub(86_410)),
                        action_failed: true,
                        last_action_attempt: 0,
                        proposer_auth: None,
                    },
                );
            }
        }

        // The dispatch gate reads networks from the route: "runtime:ORBLZ:OFT" names no network.
        let gate = crate::b04::facts(&backend, org_id, int_oft_id, "t").expect("OFT gate facts");
        assert_eq!(gate.networks[1], NetworkId::Eip15511155111);

        let app = router_with_backend(auth.clone(), Some(backend.clone()));
        let base = spawn_api(app).await;
        let client = reqwest::Client::new();
        let mut h = axum::http::HeaderMap::new();
        h.insert(
            "origin",
            "https://orbitra.79-137-204-191.nip.io".parse().unwrap(),
        );
        h.insert("content-type", "application/json".parse().unwrap());
        let ch_resp = handle_challenge(
            &auth,
            &h,
            format!(r#"{{"orgId":"{org_id}","wallet":"{admin_g}","kind":"SEP10"}}"#).as_bytes(),
            "rec-ch",
        )
        .await
        .unwrap();
        let ch_bytes = axum::body::to_bytes(ch_resp.into_body(), 65536)
            .await
            .unwrap();
        let ch: orbitra_rail_common::Challenge = serde_json::from_slice(&ch_bytes).unwrap();
        let limits = stellar_xdr::curr::Limits::len(65_536);
        let mut env = <stellar_xdr::curr::TransactionEnvelope as stellar_xdr::curr::ReadXdr>::from_xdr_base64(&ch.payload, limits.clone()).unwrap();
        if let stellar_xdr::curr::TransactionEnvelope::Tx(ref mut v1) = env {
            let net_id = stellar_xdr::curr::Hash(sha256(
                crate::identity_r3::STELLAR_TESTNET_PASSPHRASE.as_bytes(),
            ));
            let payload = stellar_xdr::curr::TransactionSignaturePayload {
                network_id: net_id,
                tagged_transaction:
                    stellar_xdr::curr::TransactionSignaturePayloadTaggedTransaction::Tx(
                        v1.tx.clone(),
                    ),
            };
            let raw =
                stellar_xdr::curr::WriteXdr::to_xdr(&payload, stellar_xdr::curr::Limits::none())
                    .unwrap();
            let hash = sha256(&raw);
            let sig: ed25519_dalek::Signature = ed25519_dalek::Signer::sign(&sk, &hash);
            let mut hint = [0u8; 4];
            hint.copy_from_slice(&admin_pk[28..32]);
            let mut sigs = v1.signatures.to_vec();
            sigs.push(stellar_xdr::curr::DecoratedSignature {
                hint: stellar_xdr::curr::SignatureHint(hint),
                signature: stellar_xdr::curr::Signature(
                    sig.to_bytes().to_vec().try_into().unwrap(),
                ),
            });
            v1.signatures = sigs.try_into().unwrap();
        }
        let signed = stellar_xdr::curr::WriteXdr::to_xdr_base64(&env, limits).unwrap();
        let vf_resp = handle_verify(
            &auth,
            &h,
            format!(r#"{{"challengeId":"{}","signature":"{signed}"}}"#, ch.id).as_bytes(),
            "rec-vf",
        )
        .await
        .unwrap();
        let cookie = vf_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let csrf = vf_resp
            .headers()
            .get(CSRF_HEADER)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();

        // 1. Non-CCTP-outbound routes fail closed with 422 unsupported_route on both retry & reclaim.
        for path in ["retry", "reclaim"] {
            let r = client
                .post(format!("{base}/api/v1/intents/{int_oft_id}/{path}"))
                .header("Origin", "https://orbitra.79-137-204-191.nip.io")
                .header("Cookie", &cookie)
                .header(CSRF_HEADER, &csrf)
                .header(
                    "idempotency-key",
                    format!(
                        "55555555-5555-4555-8555-55555555550{path}",
                        path = if path == "retry" { "1" } else { "2" }
                    ),
                )
                .header("Content-Type", "application/json")
                .body(format!(r#"{{"digest":"{digest}"}}"#))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), reqwest::StatusCode::UNPROCESSABLE_ENTITY);
            let txt = r.text().await.unwrap();
            assert!(txt.contains("UNSUPPORTED_ROUTE"), "unexpected error: {txt}");
        }

        // 2. Testnet DEFAULT_LOCAL_VAULT_EVM fails closed with 503 dependency_unavailable.
        for path in ["retry", "reclaim"] {
            let r = client
                .post(format!("{base}/api/v1/intents/{int_cctp_id}/{path}"))
                .header("Origin", "https://orbitra.79-137-204-191.nip.io")
                .header("Cookie", &cookie)
                .header(CSRF_HEADER, &csrf)
                .header(
                    "idempotency-key",
                    format!(
                        "55555555-5555-4555-8555-55555555551{path}",
                        path = if path == "retry" { "1" } else { "2" }
                    ),
                )
                .header("Content-Type", "application/json")
                .body(format!(r#"{{"digest":"{digest}"}}"#))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);
        }

        // F02/A65: admin cannot substitute for the claim beneficiary; GET and both POSTs agree.
        backend
            .store
            .write()
            .unwrap()
            .intents
            .get_mut(int_cctp_id)
            .unwrap()
            .recovery_claims[0]
            .beneficiary = "0x1111111111111111111111111111111111111111".to_owned();
        let get_recovery = || async {
            client
                .get(format!("{base}/api/v1/intents/{int_cctp_id}/recovery"))
                .header("Cookie", &cookie)
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap()
        };
        let body = get_recovery().await;
        assert!(body.contains("NOT_CLAIM_BENEFICIARY") && body.contains("\"mayRetry\":false"));
        for path in ["retry", "reclaim"] {
            let r = client
                .post(format!("{base}/api/v1/intents/{int_cctp_id}/{path}"))
                .header("Origin", "https://orbitra.79-137-204-191.nip.io")
                .header("Cookie", &cookie)
                .header(CSRF_HEADER, &csrf)
                .header(
                    "idempotency-key",
                    format!(
                        "55555555-5555-4555-8555-5555555556{}",
                        if path == "retry" { "01" } else { "02" }
                    ),
                )
                .header("Content-Type", "application/json")
                .body(format!(r#"{{"digest":"{digest}"}}"#))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), reqwest::StatusCode::FORBIDDEN, "{path}");
        }

        // Unknown broadcast: an unapplied broadcast retry suppresses any further attempt.
        {
            let mut s = backend.store.write().unwrap();
            s.intents.get_mut(int_cctp_id).unwrap().recovery_claims[0].beneficiary =
                admin_g.clone();
            s.preparations.insert(
                "unk".to_owned(),
                PreparationRecord {
                    id: "unk".to_owned(),
                    org_id: org_id.to_owned(),
                    subject_id: int_cctp_id.to_owned(),
                    treasury_id: tr_id.to_owned(),
                    phase: Phase::Retry,
                    signer: admin_g.clone(),
                    network: NetworkId::Eip15511155111,
                    nonce: "n".to_owned(),
                    digest: digest.to_owned(),
                    unsigned_b64: String::new(),
                    expires_at: format_utc_rfc3339(now + 60),
                    expires_at_secs: now + 60,
                    tx_hash: Some("0xabc".to_owned()),
                    closed: false,
                    projection_state: "UNAPPLIED".to_owned(),
                    verified_observation_id: None,
                    quarantine_reason: None,
                    reserved_subject_id: None,
                    action: GovernanceAction::IntentRetry {
                        intent_id: int_cctp_id.to_owned(),
                        attempt: 1,
                        digest: digest.to_owned(),
                    },
                },
            );
        }
        assert!(get_recovery().await.contains("SUBMISSION_UNKNOWN"));
        // a quarantined broadcast with a tx hash is still an unknown outcome, never a free retry
        backend
            .store
            .write()
            .unwrap()
            .preparations
            .get_mut("unk")
            .unwrap()
            .projection_state = "QUARANTINED".to_owned();
        assert!(get_recovery().await.contains("SUBMISSION_UNKNOWN"));
        for path in ["retry", "reclaim"] {
            let r = client
                .post(format!("{base}/api/v1/intents/{int_cctp_id}/{path}"))
                .header("Origin", "https://orbitra.79-137-204-191.nip.io")
                .header("Cookie", &cookie)
                .header(CSRF_HEADER, &csrf)
                .header(
                    "idempotency-key",
                    format!(
                        "55555555-5555-4555-8555-5555555557{}",
                        if path == "retry" { "01" } else { "02" }
                    ),
                )
                .header("Content-Type", "application/json")
                .body(format!(r#"{{"digest":"{digest}"}}"#))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), reqwest::StatusCode::CONFLICT, "{path}");
        }

        // 3. approve_intent with approve=false on Completed status conflicts (409) cleanly before RPC.
        backend
            .store
            .write()
            .unwrap()
            .intents
            .get_mut(int_cctp_id)
            .unwrap()
            .intent
            .status = Status::Completed;
        let void_conflict = client
            .post(format!("{base}/api/v1/intents/{int_cctp_id}/approvals"))
            .header("Origin", "https://orbitra.79-137-204-191.nip.io")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "55555555-5555-4555-8555-555555555521")
            .header("Content-Type", "application/json")
            .body(format!(r#"{{"digest":"{digest}","approve":false}}"#))
            .send()
            .await
            .unwrap();
        assert_eq!(void_conflict.status(), reqwest::StatusCode::CONFLICT);
    }

    /// SEP-10 login; returns (session cookie, CSRF token).
    async fn sign_in(
        auth: &AuthState,
        origin: &str,
        org_id: &str,
        sk: &ed25519_dalek::SigningKey,
    ) -> (String, String) {
        let mut h = axum::http::HeaderMap::new();
        h.insert("origin", origin.parse().unwrap());
        h.insert("content-type", "application/json".parse().unwrap());
        let pk = sk.verifying_key().to_bytes();
        let wallet = stellar_strkey::ed25519::PublicKey(pk).to_string();
        let body = format!(r#"{{"orgId":"{org_id}","wallet":"{wallet}","kind":"SEP10"}}"#);
        let resp = handle_challenge(auth, &h, body.as_bytes(), "aud-ch")
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let ch: orbitra_rail_common::Challenge = serde_json::from_slice(&bytes).unwrap();
        let limits = stellar_xdr::curr::Limits::len(65_536);
        let mut env = <stellar_xdr::curr::TransactionEnvelope as stellar_xdr::curr::ReadXdr>::from_xdr_base64(&ch.payload, limits.clone()).unwrap();
        if let stellar_xdr::curr::TransactionEnvelope::Tx(ref mut v1) = env {
            let payload = stellar_xdr::curr::TransactionSignaturePayload {
                network_id: stellar_xdr::curr::Hash(sha256(
                    crate::identity_r3::STELLAR_TESTNET_PASSPHRASE.as_bytes(),
                )),
                tagged_transaction:
                    stellar_xdr::curr::TransactionSignaturePayloadTaggedTransaction::Tx(
                        v1.tx.clone(),
                    ),
            };
            let raw =
                stellar_xdr::curr::WriteXdr::to_xdr(&payload, stellar_xdr::curr::Limits::none())
                    .unwrap();
            let sig: ed25519_dalek::Signature = ed25519_dalek::Signer::sign(sk, &sha256(&raw));
            let mut sigs = v1.signatures.to_vec();
            sigs.push(stellar_xdr::curr::DecoratedSignature {
                hint: stellar_xdr::curr::SignatureHint(pk[28..32].try_into().unwrap()),
                signature: stellar_xdr::curr::Signature(
                    sig.to_bytes().to_vec().try_into().unwrap(),
                ),
            });
            v1.signatures = sigs.try_into().unwrap();
        }
        let signed = stellar_xdr::curr::WriteXdr::to_xdr_base64(&env, limits).unwrap();
        let body = format!(r#"{{"challengeId":"{}","signature":"{signed}"}}"#, ch.id);
        let resp = handle_verify(auth, &h, body.as_bytes(), "aud-vf")
            .await
            .unwrap();
        let header_str = |name: &str| resp.headers()[name].to_str().unwrap().to_owned();
        let cookie = header_str(header::SET_COOKIE.as_str());
        let cookie = cookie.split(';').next().unwrap().to_owned();
        (cookie, header_str(CSRF_HEADER))
    }

    /// Testnet API with no route enabled, a signed-in treasury admin who is not a policy approver,
    /// and one intent awaiting approval. `local` shares the session but runs in Local mode.
    #[tokio::test]
    async fn testnet_requires_live_quote_and_approval_requires_approver() {
        const ORIGIN: &str = "https://orbitra.79-137-204-191.nip.io";
        let id = |n: u32| format!("00000000-0000-4000-8000-{n:012}");
        let (org_id, tr_id, pol_id, user_id) = (id(301), id(302), id(303), id(304));
        let (acc_id, del_id, int_id) = (id(305), id(306), id(307));
        let digest = format!("0x{}", "06".repeat(32));
        let now = 1_797_700_000u64;
        let contract = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        let sk = ed25519_dalek::SigningKey::from_bytes(&[0x93u8; 32]);
        let admin_pk = sk.verifying_key().to_bytes();
        let admin_g = stellar_strkey::ed25519::PublicKey(admin_pk).to_string();
        let beneficiary = "0x1111111111111111111111111111111111111111";

        let mut auth = AuthState::empty(ORIGIN);
        auth.mode = Mode::Testnet;
        auth.set_auth_signing_secret_for_test([0x92u8; 32]);
        auth.set_fixed_now_secs(now);
        auth.seed_org(&org_id, "Audit Org");
        auth.seed_user(User {
            id: user_id.clone(),
            org_id: org_id.clone(),
            wallet: admin_g.clone(),
            role: Role::Admin,
            enabled: true,
        });
        auth.seed_intent(&org_id, &tr_id, &int_id);

        let mut backend = BackendState::empty();
        backend.config.rails.mode = "TESTNET".to_owned();
        backend.config.rails.routes_enabled.clear();
        backend.config.rails.soroban_rpc_url = "http://127.0.0.1:1".to_owned();
        backend.seed_org(&org_id, "Audit Org", &format_utc_rfc3339(now));
        backend.seed_treasury(
            Treasury {
                id: tr_id.clone(),
                org_id: org_id.clone(),
                name: "T".to_owned(),
                contract: contract.to_owned(),
                epoch: format!("0x{}", "11".repeat(32)),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![admin_g.clone()],
            vec![admin_g.clone()],
        );
        backend.seed_account(orbitra_rail_common::AccountBinding {
            id: acc_id.clone(),
            org_id: org_id.clone(),
            treasury_id: tr_id.clone(),
            network: NetworkId::StellarTestnet,
            address: admin_g.clone(),
            verified_at: format_utc_rfc3339(now),
            enabled: true,
        });
        backend.seed_policy(PolicyVersion {
            id: pol_id.clone(),
            org_id: org_id.clone(),
            treasury_id: tr_id.clone(),
            version: 1,
            rules: Rules {
                start: format_utc_rfc3339(now - 60),
                end: format_utc_rfc3339(now + 7200),
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
                beneficiaries: vec![beneficiary.to_owned()],
                actions: vec![Action::Transfer],
                per_intent: "10000000".to_owned(),
                daily: "10000000".to_owned(),
                exposure: "10000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "1000000".to_owned(),
                minimum: "100".to_owned(),
                threshold: 1,
                approvers: vec!["GOTHERAPPROVER".to_owned()],
            },
            digest: format!("0x{}", "44".repeat(32)),
            state: PolicyState::Active,
        });
        backend.seed_delegation(
            orbitra_rail_common::Delegation {
                id: del_id.clone(),
                org_id: org_id.clone(),
                treasury_id: tr_id.clone(),
                user_id: user_id.clone(),
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                cap: "10000000".to_owned(),
                expires_at: format_utc_rfc3339(now + 3600),
                revoked: false,
            },
            "grant".to_owned(),
        );
        backend.seed_balance_observation(orbitra_rail_common::BalanceObservation {
            id: id(308),
            org_id: org_id.clone(),
            treasury_id: tr_id.clone(),
            account_id: acc_id.clone(),
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            height: "1".to_owned(),
            block_hash: format!("0x{}", "22".repeat(32)),
            observed: "1000000".to_owned(),
            observed_at: format_utc_rfc3339(now),
        });
        backend.seed_account(orbitra_rail_common::AccountBinding {
            id: id(311),
            org_id: org_id.clone(),
            treasury_id: tr_id.clone(),
            network: NetworkId::Eip15511155111,
            address: beneficiary.to_owned(),
            verified_at: format_utc_rfc3339(now),
            enabled: true,
        });
        backend.seed_balance_observation(orbitra_rail_common::BalanceObservation {
            id: id(312),
            org_id: org_id.clone(),
            treasury_id: tr_id.clone(),
            account_id: id(311),
            asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
            height: "1".to_owned(),
            block_hash: format!("0x{}", "22".repeat(32)),
            observed: "0".to_owned(),
            observed_at: format_utc_rfc3339(now),
        });
        {
            let mut s = backend.store.write().unwrap();
            let row_no = s.alloc_row_no();
            s.intents.insert(
                int_id.clone(),
                IntentAggregate {
                    row_no,
                    intent: Intent {
                        id: int_id.clone(),
                        org_id: org_id.clone(),
                        treasury_id: tr_id.clone(),
                        quote_id: id(309),
                        policy_id: pol_id.clone(),
                        proposer_id: user_id.clone(),
                        nonce: format!("0x{}", "88".repeat(32)),
                        digest: digest.clone(),
                        deadline: format_utc_rfc3339(now + 3600),
                        status: Status::AwaitingApproval,
                        revision: 1,
                    },
                    bound: BoundIntent {
                        epoch: [0x11; 32],
                        org: [0x22; 16],
                        treasury: contract.to_owned(),
                        network_hash: [0x33; 32],
                        version: 1,
                        policy_hash: [0x44; 32],
                        proposer: admin_g.clone(),
                        grant_id: [0; 32],
                        route: 1,
                        chain_id: SEPOLIA_CHAIN_ID,
                        source_asset: STELLAR_USDC_ASSET_ID.to_owned(),
                        destination_asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                        gross: 1_000_000,
                        beneficiary: [0x11; 20],
                        action: 0,
                        handler: [0x22; 20],
                        minimum: 99_000,
                        fee_cap: 10_000,
                        native_cap: 100_000,
                        quote_hash: [0x77; 32],
                        nonce: [0x88; 32],
                        deadline: now + 3600,
                    },
                    assisted_funding: false,
                    transitions: Vec::new(),
                    approvals: BTreeMap::new(),
                    reservation: None,
                    attempts: Vec::new(),
                    chain_txs: Vec::new(),
                    provider_message: None,
                    receipt: None,
                    dest_actions: Vec::new(),
                    recovery_claims: Vec::new(),
                    funded_at_secs: None,
                    action_failed: false,
                    last_action_attempt: 0,
                    proposer_auth: None,
                },
            );
        }

        let operator_sk = ed25519_dalek::SigningKey::from_bytes(&[0x94u8; 32]);
        let operator_g =
            stellar_strkey::ed25519::PublicKey(operator_sk.verifying_key().to_bytes()).to_string();
        auth.seed_user(User {
            id: id(310),
            org_id: org_id.clone(),
            wallet: operator_g,
            role: Role::Operator,
            enabled: true,
        });
        let admin = sign_in(&auth, ORIGIN, &org_id, &sk).await;
        let operator = sign_in(&auth, ORIGIN, &org_id, &operator_sk).await;

        let testnet = spawn_api(router_with_backend(auth.clone(), Some(backend.clone()))).await;
        let mut local_auth = auth.clone();
        local_auth.mode = Mode::Local;
        let local = spawn_api(router_with_backend(local_auth, Some(backend.clone()))).await;
        let client = reqwest::Client::new();
        let post = async |who: &(String, String), url: String, key: u32, body: String| {
            let r = client
                .post(url)
                .header("Origin", ORIGIN)
                .header("Cookie", &who.0)
                .header(CSRF_HEADER, &who.1)
                .header("idempotency-key", id(key))
                .header("Content-Type", "application/json")
                .body(body)
                .send()
                .await
                .unwrap();
            (r.status().as_u16(), r.text().await.unwrap())
        };

        // AUD-40: no live route means no quote, direct or through a proposal.
        let quote = format!(
            r#"{{"treasuryId":"{tr_id}","accountId":"{acc_id}","route":"{}","asset":"{STELLAR_USDC_ASSET_ID}","gross":"1000000","beneficiary":"{beneficiary}","action":"{}"}}"#,
            serde_json::to_value(RouteId::CctpStellarSepoliaUsdcV1)
                .unwrap()
                .as_str()
                .unwrap(),
            serde_json::to_value(Action::Transfer)
                .unwrap()
                .as_str()
                .unwrap(),
        );
        let (status, txt) = post(&admin, format!("{testnet}/api/v1/quotes"), 401, quote).await;
        assert_eq!(status, 503, "quote: {txt}");
        let plan = format!(
            r#"{{"delegationId":"{del_id}","accountId":"{acc_id}","beneficiary":"{beneficiary}","target":"100000"}}"#
        );
        let url = format!("{testnet}/api/v1/treasuries/{tr_id}/agent-proposals");
        let (status, txt) = post(&operator, url, 402, plan).await;
        assert_eq!(status, 503, "proposal: {txt}");
        assert!(backend.store.read().unwrap().quotes.is_empty());

        // AUD-41: a non-approver admin cannot prepare an approve, but can still prepare a void.
        let approve = format!(r#"{{"digest":"{digest}","approve":true}}"#);
        for (base, key) in [(&testnet, 403), (&local, 404)] {
            let url = format!("{base}/api/v1/intents/{int_id}/approvals");
            let (status, txt) = post(&admin, url, key, approve.clone()).await;
            assert_eq!(status, 403, "approve: {txt}");
        }
        let void = format!(r#"{{"digest":"{digest}","approve":false}}"#);
        let url = format!("{local}/api/v1/intents/{int_id}/approvals");
        let (status, txt) = post(&admin, url, 405, void).await;
        assert!(status < 300, "void: {status} {txt}");

        // A proposer that is not an operator cannot sign `reserve`: refuse before any RPC call.
        {
            let mut s = backend.store.write().unwrap();
            let agg = s.intents.get_mut(&int_id).unwrap();
            agg.intent.status = Status::Authorized;
            agg.bound.proposer = "GAGENT".to_owned();
        }
        let reserve = format!(r#"{{"digest":"{digest}","phase":"RESERVE"}}"#);
        let url = format!("{testnet}/api/v1/intents/{int_id}/prepare");
        let (status, txt) = post(&admin, url, 406, reserve).await;
        assert_eq!(status, 422, "reserve: {txt}");
        assert!(txt.contains("has not signed"), "reserve: {txt}");

        // D-079(c): the proposer signs an auth entry; the operator then reserves with exactly it.
        use ed25519_dalek::Signer as _;
        use stellar_xdr::curr::{Limits, ReadXdr, SorobanCredentials, TransactionEnvelope};
        let agent_sk = ed25519_dalek::SigningKey::from_bytes(&[0x95u8; 32]);
        let agent_g =
            stellar_strkey::ed25519::PublicKey(agent_sk.verifying_key().to_bytes()).to_string();
        {
            let mut s = backend.store.write().unwrap();
            let agg = s.intents.get_mut(&int_id).unwrap();
            agg.bound.proposer = agent_g.clone();
            let quote_id = agg.intent.quote_id.clone();
            // Zero grant: the proposer must be an admin or operator, as on chain.
            s.treasuries
                .get_mut(&tr_id)
                .unwrap()
                .admins
                .push(agent_g.clone());
            let agg = s.intents.get_mut(&int_id).unwrap();
            agg.approvals.insert(
                user_id.clone(),
                orbitra_rail_common::Approval {
                    id: id(311),
                    org_id: org_id.clone(),
                    intent_id: int_id.clone(),
                    user_id: user_id.clone(),
                    digest: digest.clone(),
                    expiry: format_utc_rfc3339(now + 600),
                    state: orbitra_rail_common::ApprovalState::Approved,
                },
            );
            s.policies.get_mut(&pol_id).unwrap().policy.rules.approvers = vec![admin_g.clone()];
            let q = crate::treasury::QuoteRow {
                row_no: s.alloc_row_no(),
                quote_hash: format!("0x{}", "77".repeat(32)),
                account_network: NetworkId::StellarTestnet,
                quote: orbitra_rail_common::Quote {
                    capacity: None,
                    id: quote_id.clone(),
                    org_id: org_id.clone(),
                    treasury_id: tr_id.clone(),
                    account_id: acc_id.clone(),
                    route: RouteId::CctpStellarSepoliaUsdcV1,
                    asset: STELLAR_USDC_ASSET_ID.to_owned(),
                    gross: "1000000".to_owned(),
                    beneficiary: beneficiary.to_owned(),
                    action: Action::Transfer,
                    destination_asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                    fee: "10000".to_owned(),
                    fee_cap: "10000".to_owned(),
                    native_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
                    native_cap: "100000".to_owned(),
                    minimum: "99000".to_owned(),
                    expires_at: format_utc_rfc3339(now + 600),
                    snapshot: format!("0x{}", "33".repeat(32)),
                },
            };
            s.quotes.insert(quote_id, q.clone());
            s.users.insert(
                user_id.clone(),
                User {
                    id: user_id.clone(),
                    org_id: org_id.clone(),
                    wallet: admin_g.clone(),
                    role: Role::Admin,
                    enabled: true,
                },
            );
            let pol_hash = s.policies[&pol_id].policy.digest.clone();
            let agg = s.intents.get_mut(&int_id).unwrap();
            agg.bound.quote_hash = parse_hex32(&q.quote_hash).unwrap();
            agg.bound.policy_hash = parse_hex32(&pol_hash).unwrap();
            agg.bound.minimum = q.quote.minimum.parse().unwrap();
            agg.bound.fee_cap = q.quote.fee.parse().unwrap();
            agg.bound.native_cap = q.quote.native_cap.parse().unwrap();
            agg.bound.route = crate::treasury::route_code(&q.quote.route);
            agg.bound.action = crate::treasury::action_code(&q.quote.action);
            agg.bound.beneficiary = crate::treasury::parse_evm_bytes(&q.quote.beneficiary).unwrap();
            agg.bound.grant_id = [0; 32];
        }
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log = seen.clone();
        let rpc = spawn_api(axum::Router::new().route(
            "/",
            axum::routing::post(move |body: String| {
                let log = log.clone();
                async move {
                    let req: serde_json::Value = serde_json::from_str(&body).unwrap();
                    let result = match req["method"].as_str().unwrap() {
                        "getLatestLedger" => serde_json::json!({"sequence": 1000}),
                        "getLedgerEntries" => serde_json::json!({"entries": [{"xdr": crate::auth::base64_encode(&[0u8; 56])}]}),
                        _ => {
                            let tx = req["params"]["transaction"].as_str().unwrap().to_owned();
                            log.lock().unwrap().push(tx);
                            serde_json::json!({
                                "minResourceFee": "100",
                                "transactionData": crate::auth::base64_encode(&[0u8; 32]),
                                "results": [{"auth": []}],
                            })
                        }
                    };
                    serde_json::json!({"jsonrpc": "2.0", "id": 1, "result": result}).to_string()
                }
            }),
        ))
        .await;
        let mut with_rpc = backend.clone();
        with_rpc.config.rails.soroban_rpc_url = rpc;
        let api = spawn_api(router_with_backend(auth.clone(), Some(with_rpc))).await;
        let authz = format!("{api}/api/v1/intents/{int_id}/proposer-authorization");

        let (status, txt) = post(
            &admin,
            authz.clone(),
            500,
            format!(r#"{{"digest":"{digest}"}}"#),
        )
        .await;
        assert_eq!(status, 200, "issue: {txt}");
        let issued: serde_json::Value = serde_json::from_str(&txt).unwrap();
        assert_eq!(issued["signed"], false);
        assert_eq!(issued["signatureExpirationLedger"], 1000 + 720);
        let preimage = crate::auth::base64_decode(issued["preimage"].as_str().unwrap()).unwrap();
        let signed = |sk: &ed25519_dalek::SigningKey| {
            let sig = sk.sign(&crate::auth::sha256(&preimage)).to_bytes();
            format!(
                r#"{{"digest":"{digest}","signature":"{}"}}"#,
                crate::auth::base64_encode(&sig)
            )
        };
        // Another key, or another digest, is refused.
        let (status, txt) = post(&admin, authz.clone(), 501, signed(&operator_sk)).await;
        assert_eq!(status, 422, "wrong key: {txt}");
        let other = format!(r#"{{"digest":"0x{}"}}"#, "07".repeat(32));
        let (status, txt) = post(&admin, authz.clone(), 502, other).await;
        assert_eq!(status, 409, "wrong digest: {txt}");

        let (status, txt) = post(&admin, authz.clone(), 503, signed(&agent_sk)).await;
        assert_eq!(status, 200, "sign: {txt}");
        assert!(txt.contains(r#""signed":true"#), "sign: {txt}");

        // A changed intent makes the stored signature useless.
        let gross = {
            let mut s = backend.store.write().unwrap();
            let agg = s.intents.get_mut(&int_id).unwrap();
            agg.bound.gross += 1;
            assert!(
                crate::proposer_auth::reserve_auth_entries(agg, contract, &admin_g, now).is_none()
            );
            agg.bound.gross -= 1;
            assert!(
                crate::proposer_auth::reserve_auth_entries(agg, contract, &admin_g, now).is_some()
            );
            assert!(
                crate::proposer_auth::reserve_auth_entries(agg, contract, &agent_g, now).is_none()
            );
            assert!(crate::proposer_auth::reserve_auth_entries(
                agg,
                contract,
                &admin_g,
                now + 3600
            )
            .is_none());
            agg.bound.gross
        };
        assert_eq!(gross, 1_000_000);

        let reserve = format!(r#"{{"digest":"{digest}","phase":"RESERVE"}}"#);
        let url = format!("{api}/api/v1/intents/{int_id}/prepare");
        let (status, txt) = post(&admin, url, 504, reserve).await;
        assert_eq!(status, 200, "reserve: {txt}");
        let prepared: serde_json::Value = serde_json::from_str(&txt).unwrap();
        assert_eq!(prepared["signer"], admin_g.as_str());
        let unsigned = prepared["unsigned"].as_str().unwrap();
        let TransactionEnvelope::Tx(v1) =
            TransactionEnvelope::from_xdr_base64(unsigned, Limits::len(1 << 16)).unwrap()
        else {
            panic!("envelope");
        };
        let stellar_xdr::curr::OperationBody::InvokeHostFunction(op) = &v1.tx.operations[0].body
        else {
            panic!("operation");
        };
        assert_eq!(op.auth.len(), 2);
        assert_eq!(op.auth[0].credentials, SorobanCredentials::SourceAccount);
        assert!(matches!(
            op.auth[1].credentials,
            SorobanCredentials::Address(_)
        ));
        assert_eq!(op.auth[0].root_invocation, op.auth[1].root_invocation);
        // The simulation enforced the same entries the operator is asked to sign.
        let sim = seen.lock().unwrap().last().cloned().unwrap();
        let TransactionEnvelope::Tx(sim) =
            TransactionEnvelope::from_xdr_base64(&sim, Limits::len(1 << 16)).unwrap()
        else {
            panic!("sim envelope");
        };
        assert_eq!(sim.tx.operations[0].body, v1.tx.operations[0].body);
    }

    #[test]
    fn deposit_capacity_classifies_in_destination_base_units() {
        use orbitra_rail_common::CapacityStatus as S;
        let status = |gross, fee_cap, cap| {
            crate::rails::classify_deposit(gross, fee_cap, cap, String::new()).status
        };
        let cap = Some(1_000_000);
        assert_eq!(status(9_999_990, 0, cap), S::Fits);
        assert_eq!(status(10_000_000, 0, cap), S::Fits);
        assert_eq!(status(10_000_010, 0, cap), S::Exceeds);
        assert_eq!(status(10_000_010, 20, cap), S::Uncertain);
        assert_eq!(status(10_000_010, 10, cap), S::Uncertain);
        assert_eq!(status(15_000_000, 0, cap), S::Exceeds);
        assert_eq!(status(1_000_000, 0, None), S::Uncertain);
        let huge = crate::rails::classify_deposit(10, 0, Some(u128::MAX), String::new());
        assert_eq!((huge.status, huge.cap), (S::Fits, None));
    }

    /// T03 and T04 over HTTP: the deposit contract's own capacity gates intent, approval and reserve.
    #[tokio::test]
    async fn t03_over_capacity_deposit_stops_before_any_signature() {
        use std::sync::{Arc, Mutex};
        const ORIGIN: &str = "https://orbitra.79-137-204-191.nip.io";
        let id = |n: u32| format!("00000000-0000-4000-8000-{n:012}");
        let (org_id, tr_id, pol_id, user_id, acc_id) =
            (id(601), id(602), id(603), id(604), id(605));
        let now = 1_797_700_000u64;
        let contract = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        let sk = ed25519_dalek::SigningKey::from_bytes(&[0x96u8; 32]);
        let admin_g = stellar_strkey::ed25519::PublicKey(sk.verifying_key().to_bytes()).to_string();
        let beneficiary = "0x1111111111111111111111111111111111111111";

        // (capacity, token) answered by the deposit contract.
        let usdc = orbitra_rail_cctp::message::SEPOLIA_USDC_ERC20
            .trim_start_matches("0x")
            .to_ascii_lowercase();
        let chain = Arc::new(Mutex::new((1_000_000u128, usdc.clone())));
        let state = chain.clone();
        let vault = crate::auth::hex_lower(&[0x77; 20]);
        let claim_net = Arc::new(Mutex::new(1_500_000u128));
        let net_state = claim_net.clone();
        // The beneficiary's `eth_getCode` answer; `None` is a failed read.
        let code = Arc::new(Mutex::new(Some("0x".to_owned())));
        let code_state = code.clone();
        let sepolia = spawn_api(axum::Router::new().route(
            "/",
            axum::routing::post(move |body: String| {
                let code = code_state.lock().unwrap().clone();
                let (cap, token) = state.lock().unwrap().clone();
                let vault = vault.clone();
                let net = *net_state.lock().unwrap();
                async move {
                    let req: serde_json::Value = serde_json::from_str(&body).unwrap();
                    if req["method"] == "eth_getCode" {
                        assert_eq!(req["params"][0], beneficiary);
                        return serde_json::json!({"jsonrpc": "2.0", "id": 1, "result": code})
                            .to_string();
                    }
                    let data = req["params"][0]["data"].as_str().unwrap().to_owned();
                    let selector = |sig: &str| {
                        let h = orbitra_rail_cctp::prepare::keccak256(sig.as_bytes());
                        format!("0x{}", crate::auth::hex_lower(&h[..4]))
                    };
                    let result = if data == selector("token()") {
                        format!("0x{token:0>64}")
                    } else if data == selector("vault()") {
                        format!("0x{vault:0>64}")
                    } else if data.starts_with(&selector("claims(bytes32)")) {
                        format!("0x{:0>128}{net:064x}{:0>192}", "", "")
                    } else {
                        assert_eq!(data, selector("capacity()"));
                        format!("0x{cap:064x}")
                    };
                    serde_json::json!({"jsonrpc": "2.0", "id": 1, "result": result}).to_string()
                }
            }),
        ))
        .await;

        let mut auth = AuthState::empty(ORIGIN);
        auth.mode = Mode::Testnet;
        auth.set_auth_signing_secret_for_test([0x92u8; 32]);
        auth.set_fixed_now_secs(now);
        auth.seed_org(&org_id, "Cap Org");
        auth.seed_user(User {
            id: user_id.clone(),
            org_id: org_id.clone(),
            wallet: admin_g.clone(),
            role: Role::Admin,
            enabled: true,
        });
        auth.seed_treasury(&org_id, &tr_id);

        let mut backend = BackendState::empty();
        backend.config.rails.mode = "TESTNET".to_owned();
        backend.config.rails.routes_enabled = [String::from("cctp-stellar-sepolia-usdc-v1")].into();
        backend.config.rails.soroban_rpc_url = String::new();
        backend.config.rails.iris_base_url = "http://127.0.0.1:9".to_owned();
        backend.config.rails.sepolia_rpc_url = sepolia;
        backend.config.rails.vault_evm = [0x77; 20];
        backend.config.reference_deposit_evm = format!("0x{}", "34".repeat(20));
        backend.seed_org(&org_id, "Cap Org", &format_utc_rfc3339(now));
        backend.seed_treasury(
            Treasury {
                id: tr_id.clone(),
                org_id: org_id.clone(),
                name: "T".to_owned(),
                contract: contract.to_owned(),
                epoch: format!("0x{}", "11".repeat(32)),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![admin_g.clone()],
            vec![admin_g.clone()],
        );
        backend.seed_account(orbitra_rail_common::AccountBinding {
            id: acc_id.clone(),
            org_id: org_id.clone(),
            treasury_id: tr_id.clone(),
            network: NetworkId::StellarTestnet,
            address: admin_g.clone(),
            verified_at: format_utc_rfc3339(now),
            enabled: true,
        });
        backend.seed_policy(PolicyVersion {
            id: pol_id.clone(),
            org_id: org_id.clone(),
            treasury_id: tr_id.clone(),
            version: 1,
            rules: Rules {
                start: format_utc_rfc3339(now - 60),
                end: format_utc_rfc3339(now + 7200),
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
                beneficiaries: vec![beneficiary.to_owned()],
                actions: vec![Action::ReferenceDeposit],
                per_intent: "20000000".to_owned(),
                daily: "200000000".to_owned(),
                exposure: "200000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "1000000".to_owned(),
                minimum: "100".to_owned(),
                threshold: 1,
                approvers: vec![admin_g.clone()],
            },
            digest: format!("0x{}", "44".repeat(32)),
            state: PolicyState::Active,
        });
        let seed_quote = |n: u32, gross: &str, fee: &str| {
            let mut s = backend.store.write().unwrap();
            let quote = orbitra_rail_common::Quote {
                capacity: None,
                id: id(n),
                org_id: org_id.clone(),
                treasury_id: tr_id.clone(),
                account_id: acc_id.clone(),
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                gross: gross.to_owned(),
                beneficiary: beneficiary.to_owned(),
                action: Action::ReferenceDeposit,
                destination_asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                fee: fee.to_owned(),
                fee_cap: fee.to_owned(),
                native_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
                native_cap: "100000".to_owned(),
                minimum: "100".to_owned(),
                expires_at: format_utc_rfc3339(now + 600),
                snapshot: format!("0x{}", "33".repeat(32)),
            };
            let row = crate::treasury::QuoteRow {
                row_no: s.alloc_row_no(),
                quote_hash: compute_quote_hash(&quote),
                account_network: NetworkId::StellarTestnet,
                quote,
            };
            s.quotes.insert(id(n), row);
        };

        let admin = sign_in(&auth, ORIGIN, &org_id, &sk).await;
        let api = spawn_api(router_with_backend(auth.clone(), Some(backend.clone()))).await;
        let client = reqwest::Client::new();
        let post = async |path: String, key: u32, body: String| {
            let r = client
                .post(format!("{api}/api/v1/{path}"))
                .header("Origin", ORIGIN)
                .header("Cookie", &admin.0)
                .header(CSRF_HEADER, &admin.1)
                .header("idempotency-key", id(key))
                .header("Content-Type", "application/json")
                .body(body)
                .send()
                .await
                .unwrap();
            (r.status().as_u16(), r.text().await.unwrap())
        };
        let propose = async |n: u32| {
            let body = format!(
                r#"{{"quoteId":"{}","policyId":"{pol_id}","nonce":"0x{n:064x}"}}"#,
                id(n)
            );
            post(format!("treasuries/{tr_id}/intents"), n, body).await
        };

        // Only a wallet this organization proved by SIWE can retry or reclaim, so only it is paid.
        let quote_body = format!(
            r#"{{"treasuryId":"{tr_id}","accountId":"{acc_id}","route":"cctp-stellar-sepolia-usdc-v1","asset":"{STELLAR_USDC_ASSET_ID}","gross":"1000000","beneficiary":"{beneficiary}","action":"REFERENCE_DEPOSIT"}}"#
        );
        let set_link = |enabled: bool| {
            let mut s = backend.store.write().unwrap();
            s.accounts.get_mut(&id(606)).unwrap().binding.enabled = enabled;
        };
        for (n, known) in [(730, false), (731, true)] {
            if known {
                // Bound, but no proof is recorded for it.
                backend.seed_account(orbitra_rail_common::AccountBinding {
                    id: id(606),
                    org_id: org_id.clone(),
                    treasury_id: tr_id.clone(),
                    network: NetworkId::Eip15511155111,
                    address: beneficiary.to_owned(),
                    verified_at: format_utc_rfc3339(now),
                    enabled: true,
                });
            }
            let (status, txt) = post("quotes".to_owned(), n, quote_body.clone()).await;
            assert_eq!(status, 422, "quote unlinked: {txt}");
            assert!(txt.contains("linked wallet"), "{txt}");
            seed_quote(n, "1000000", "0");
            let (status, txt) = propose(n).await;
            assert_eq!(status, 422, "intent unlinked: {txt}");
            assert!(txt.contains("linked wallet"), "{txt}");
        }
        assert!(backend.store.read().unwrap().intents.is_empty());
        backend
            .store
            .write()
            .unwrap()
            .accounts
            .get_mut(&id(606))
            .unwrap()
            .linked_by = Some(user_id.clone());
        let (_, txt) = post("quotes".to_owned(), 732, quote_body.clone()).await;
        assert!(!txt.contains("linked wallet"), "quote linked: {txt}");

        // cap-1 and cap pass; cap+1, the recorded 1.50 and a straddle do not.
        for (n, gross, fee, want) in [
            (701, "9999990", "0", 201),
            (702, "10000000", "0", 201),
            (703, "10000010", "0", 422),
            (704, "15000000", "0", 422),
            (705, "10000010", "20", 503),
        ] {
            seed_quote(n, gross, fee);
            let before = backend.store.read().unwrap().intents.len();
            let (status, txt) = propose(n).await;
            assert_eq!(status, want, "gross {gross}: {txt}");
            let added = backend.store.read().unwrap().intents.len() - before;
            assert_eq!(added, usize::from(want == 201), "gross {gross}");
            match want {
                422 => {
                    assert!(txt.contains("DEPOSIT_OVER_CAPACITY"), "{txt}");
                    assert!(!txt.contains("this intent"), "no intent exists yet: {txt}");
                }
                503 => assert!(txt.contains("DEPOSIT_CAPACITY_UNKNOWN"), "{txt}"),
                _ => {}
            }
        }

        seed_quote(716, "10000010", "0");
        backend
            .store
            .write()
            .unwrap()
            .quotes
            .get_mut(&id(716))
            .unwrap()
            .quote
            .fee_cap = "20".to_owned();
        let (status, txt) = propose(716).await;
        assert_eq!(status, 503, "fee ceiling: {txt}");

        // A substituted token leaves the capacity unconfirmed.
        chain.lock().unwrap().1 = "99".repeat(20);
        seed_quote(706, "1000000", "0");
        let (status, txt) = propose(706).await;
        assert_eq!(status, 503, "token: {txt}");
        chain.lock().unwrap().1 = usdc.clone();

        // A contract beneficiary could never retry or reclaim; a plain or EIP-7702 wallet can.
        // The plain wallet ("0x") is every accepted intent above.
        let delegated = format!("0xef0100{}", "55".repeat(20));
        for (n, reply, want) in [
            (721, Some("0x6080604052".to_owned()), 422),
            (722, Some(delegated[..delegated.len() - 2].to_owned()), 422),
            (723, None, 503),
            (724, Some(delegated.clone()), 201),
        ] {
            *code.lock().unwrap() = reply;
            seed_quote(n, "1000000", "0");
            let before = backend.store.read().unwrap().intents.len();
            let (status, txt) = propose(n).await;
            assert_eq!(status, want, "beneficiary {n}: {txt}");
            let added = backend.store.read().unwrap().intents.len() - before;
            assert_eq!(added, usize::from(want == 201), "beneficiary {n}");
            match want {
                422 => assert!(txt.contains("UNSUPPORTED_ROUTE"), "{txt}"),
                503 => assert!(
                    txt.contains("DEPENDENCY_UNAVAILABLE") && txt.contains(r#""retryable":true"#),
                    "{txt}"
                ),
                _ => {}
            }
        }
        *code.lock().unwrap() = Some("0x".to_owned());

        // An approval is not signed above the per-payment cap, or under a replaced policy.
        for (n, per_intent, state) in [
            (733, "9999999", PolicyState::Active),
            (734, "20000000", PolicyState::Revoked),
            (735, "20000000", PolicyState::Active),
        ] {
            {
                let mut s = backend.store.write().unwrap();
                let policy = &mut s.policies.get_mut(&pol_id).unwrap().policy;
                policy.rules.per_intent = per_intent.to_owned();
                policy.state = state.clone();
            }
            if n == 735 {
                break;
            }
            let digest = backend
                .store
                .read()
                .unwrap()
                .intents
                .values()
                .find(|a| a.intent.quote_id == id(702))
                .map(|a| (a.intent.id.clone(), a.intent.digest.clone()))
                .unwrap();
            let body = format!(r#"{{"digest":"{}","approve":true}}"#, digest.1);
            let (status, txt) = post(format!("intents/{}/approvals", digest.0), n, body).await;
            assert_eq!(status, 422, "approve {per_intent} {state:?}: {txt}");
            assert!(txt.contains("POLICY_DENIED"), "{txt}");
        }

        // Nor when today's spend or lifetime exposure leaves no room: only `reserve` checks those on chain.
        let (held_id, held_digest) = {
            let s = backend.store.read().unwrap();
            let mut all = s.intents.values();
            let agg = all.find(|a| a.intent.quote_id == id(702)).unwrap();
            (agg.intent.id.clone(), agg.intent.digest.clone())
        };
        let spent = (STELLAR_USDC_ASSET_ID.to_owned(), now / 86_400);
        for (key, daily) in [(739, true), (740, false)] {
            let set = |units: u128| {
                let mut s = backend.store.write().unwrap();
                let t = s.treasuries.get_mut(&tr_id).unwrap();
                if daily {
                    t.daily_used_by_asset_day.insert(spent.clone(), units);
                } else {
                    let asset = STELLAR_USDC_ASSET_ID.to_owned();
                    t.lifetime_dispatched_by_asset.insert(asset, units);
                }
            };
            set(190_000_001);
            let body = format!(r#"{{"digest":"{held_digest}","approve":true}}"#);
            let (status, txt) = post(format!("intents/{held_id}/approvals"), key, body).await;
            assert_eq!(status, 422, "approve daily={daily}: {txt}");
            assert!(txt.contains("POLICY_DENIED"), "{txt}");
            set(0);
        }

        // An intent that already exists is re-checked before approval and reservation.
        let (int_id, digest) = {
            let s = backend.store.read().unwrap();
            let agg = s
                .intents
                .values()
                .find(|a| a.intent.quote_id == id(702))
                .unwrap();
            (agg.intent.id.clone(), agg.intent.digest.clone())
        };
        chain.lock().unwrap().0 = 999_999;
        let approve = format!(r#"{{"digest":"{digest}","approve":true}}"#);
        let (status, txt) = post(format!("intents/{int_id}/approvals"), 707, approve).await;
        assert_eq!(status, 422, "approve: {txt}");
        for (phase, key) in [("RESERVE", 708), ("DISPATCH", 709)] {
            let body = format!(r#"{{"digest":"{digest}","phase":"{phase}"}}"#);
            let (status, txt) = post(format!("intents/{int_id}/prepare"), key, body).await;
            assert_eq!(status, 422, "{phase}: {txt}");
            assert!(txt.contains("DEPOSIT_OVER_CAPACITY"), "{phase}: {txt}");
        }
        assert!(backend.store.read().unwrap().preparations.is_empty());

        // A burn prepared while it still fit is not broadcast once it no longer does.
        let prep_id = id(717);
        backend.store.write().unwrap().preparations.insert(
            prep_id.clone(),
            crate::treasury::PreparationRecord {
                id: prep_id.clone(),
                org_id: org_id.clone(),
                subject_id: int_id.clone(),
                treasury_id: tr_id.clone(),
                phase: Phase::Dispatch,
                signer: admin_g.clone(),
                network: NetworkId::StellarTestnet,
                nonce: "n".to_owned(),
                digest: digest.clone(),
                unsigned_b64: "AAAA".to_owned(),
                expires_at: format_utc_rfc3339(now + 120),
                expires_at_secs: now + 120,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: crate::treasury::GovernanceAction::IntentPhase {
                    intent_id: int_id.clone(),
                    phase: Phase::Dispatch,
                    digest: digest.clone(),
                },
            },
        );
        auth.seed_preparation(&org_id, &int_id, &prep_id);
        let body = r#"{"network":"stellar:testnet","signedTxXdr":"AAAA"}"#.to_owned();
        let (status, txt) = post(format!("preparations/{prep_id}/broadcast"), 718, body).await;
        assert_eq!(status, 422, "broadcast: {txt}");
        assert!(txt.contains("DEPOSIT_OVER_CAPACITY"), "broadcast: {txt}");
        backend.store.write().unwrap().preparations.remove(&prep_id);

        // Code deployed at the beneficiary after the intent was saved stops every new signature.
        chain.lock().unwrap().0 = 1_000_000;
        *code.lock().unwrap() = Some("0x6080604052".to_owned());
        let approve = format!(r#"{{"digest":"{digest}","approve":true}}"#);
        let (status, txt) = post(format!("intents/{int_id}/approvals"), 719, approve).await;
        assert_eq!(status, 422, "approve contract: {txt}");
        for (phase, key) in [("RESERVE", 720), ("DISPATCH", 725)] {
            let body = format!(r#"{{"digest":"{digest}","phase":"{phase}"}}"#);
            let (status, txt) = post(format!("intents/{int_id}/prepare"), key, body).await;
            assert_eq!(status, 422, "{phase} contract: {txt}");
            assert!(txt.contains("UNSUPPORTED_ROUTE"), "{phase}: {txt}");
        }
        assert!(backend.store.read().unwrap().preparations.is_empty());

        // A wallet unlinked after the intent was saved stops every new signature too.
        *code.lock().unwrap() = Some("0x".to_owned());
        set_link(false);
        let approve = format!(r#"{{"digest":"{digest}","approve":true}}"#);
        let (status, txt) = post(format!("intents/{int_id}/approvals"), 736, approve).await;
        assert_eq!(status, 422, "approve unlinked: {txt}");
        assert!(txt.contains("linked wallet"), "{txt}");
        for (phase, key) in [("RESERVE", 737), ("DISPATCH", 738)] {
            let body = format!(r#"{{"digest":"{digest}","phase":"{phase}"}}"#);
            let (status, txt) = post(format!("intents/{int_id}/prepare"), key, body).await;
            assert_eq!(status, 422, "{phase} unlinked: {txt}");
            assert!(txt.contains("linked wallet"), "{phase}: {txt}");
        }
        set_link(true);

        // The treasury's deposit contract changing under a bound intent is a conflict.
        backend
            .store
            .write()
            .unwrap()
            .intents
            .get_mut(&int_id)
            .unwrap()
            .bound
            .handler = [0x56; 20];
        let body = format!(r#"{{"digest":"{digest}","phase":"RESERVE"}}"#);
        let (status, txt) = post(format!("intents/{int_id}/prepare"), 710, body).await;
        assert_eq!(status, 409, "handler: {txt}");

        // A funded claim above the cap: no retry, no deposit, reclaim stays open.
        // The beneficiary still has code here: a funded claim is never gated on it.
        *code.lock().unwrap() = Some("0x6080604052".to_owned());
        {
            let mut s = backend.store.write().unwrap();
            let agg = s.intents.get_mut(&int_id).unwrap();
            agg.bound.handler = [0x34; 20];
            agg.intent.status = Status::ActionFailed;
            agg.recovery_claims.push(RecoveryClaim {
                id: id(607),
                org_id: org_id.clone(),
                receipt_id: id(608),
                beneficiary: beneficiary.to_owned(),
                asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                funded: "1500000".to_owned(),
                remaining: "1500000".to_owned(),
                state: ClaimState::Recoverable,
            });
        }
        let confirm = format!(r#"{{"digest":"{digest}"}}"#);
        let (status, txt) = post(format!("intents/{int_id}/retry"), 711, confirm.clone()).await;
        assert_eq!(status, 422, "retry: {txt}");
        assert!(txt.contains("DEPOSIT_OVER_CAPACITY"), "retry: {txt}");
        assert!(txt.contains("Reclaim the funded claim"), "retry: {txt}");
        chain.lock().unwrap().1 = "99".repeat(20);
        let (status, txt) = post(format!("intents/{int_id}/retry"), 712, confirm.clone()).await;
        assert_eq!(status, 503, "retry unread: {txt}");
        assert!(
            txt.contains("DEPOSIT_CAPACITY_UNKNOWN"),
            "retry unread: {txt}"
        );
        let (status, txt) = post(format!("intents/{int_id}/reclaim"), 713, confirm.clone()).await;
        assert_eq!(status, 200, "reclaim: {txt}");
        chain.lock().unwrap().1 = usdc.clone();
        *claim_net.lock().unwrap() = 1_000_000;
        let (status, txt) = post(format!("intents/{int_id}/retry"), 714, confirm).await;
        assert_eq!(status, 200, "retry at cap: {txt}");

        *claim_net.lock().unwrap() = 1_000_001;
        backend
            .store
            .write()
            .unwrap()
            .intents
            .get_mut(&int_id)
            .unwrap()
            .intent
            .status = Status::Received;
        // Nor does the deposit of a funded claim ask for the link: it is still the cap that answers.
        set_link(false);
        let body = format!(r#"{{"digest":"{digest}","phase":"DEPOSIT"}}"#);
        let (status, txt) = post(format!("intents/{int_id}/prepare"), 715, body).await;
        assert_eq!(status, 422, "deposit: {txt}");
        assert!(txt.contains("DEPOSIT_OVER_CAPACITY"), "deposit: {txt}");
    }
}
