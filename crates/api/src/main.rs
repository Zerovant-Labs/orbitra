pub mod auth;
pub mod health;
pub mod intents;
pub mod pg;
pub mod reports;
pub mod treasury;

pub use treasury::{AppState, BackendState};

use auth::{
    apply_private_headers, base64url_decode, base64url_encode, extract_idempotency_key,
    format_utc_rfc3339, handle_challenge, handle_logout, handle_me, handle_verify,
    is_valid_address, is_valid_amount, is_valid_asset_id, is_valid_hash, is_valid_network_address,
    is_valid_stellar_strkey, is_valid_utc_rfc3339, is_valid_uuid_v4, parse_json_body,
    parse_status_str, read_limited_body, request_fingerprint, role_permits, verify_csrf,
    verify_origin, ApiError, Permission, VerifiedSession,
};
pub use auth::{verify_session, AuthState};
use axum::{
    body::to_bytes,
    extract::{Path, RawQuery, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use orbitra_rail_common::{
    Action, ApprovalRequest, Asset, Bind, Capabilities, Challenge, ChallengeRequest, Confirm,
    CreateTreasury, EvidenceLevel, Health, HealthResponse, Network, NetworkId, NewDelegation,
    NewIntent, NewPolicy, Phase, PlanRequest, Prepare, QuoteRequest, Reason, Role, RouteCapability,
    RouteId, Status, Submit, Treasury, User,
};
use std::{
    collections::BTreeSet,
    net::{IpAddr, SocketAddr},
    time::{SystemTime, UNIX_EPOCH},
};

fn now_utc_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format_utc_rfc3339(secs)
}

#[derive(Clone, Debug)]
struct PageQuery {
    offset: usize,
    limit: usize,
    _status: Option<Status>,
}

fn parse_page_query(
    raw_query: Option<&str>,
    route_tag: &str,
    allow_status: bool,
    trace_id: &str,
) -> Result<PageQuery, ApiError> {
    let mut cursor: Option<String> = None;
    let mut limit: Option<usize> = None;
    let mut status: Option<Status> = None;

    if let Some(raw) = raw_query {
        if !raw.is_empty() {
            for pair in raw.split('&') {
                if pair.is_empty() {
                    return Err(ApiError::invalid_request(trace_id));
                }
                let (k_raw, v_raw) = pair
                    .split_once('=')
                    .ok_or_else(|| ApiError::invalid_request(trace_id))?;
                let key =
                    percent_decode(k_raw).ok_or_else(|| ApiError::invalid_request(trace_id))?;
                let val =
                    percent_decode(v_raw).ok_or_else(|| ApiError::invalid_request(trace_id))?;
                match key.as_str() {
                    "cursor" => {
                        if cursor.is_some() || val.is_empty() || val.len() > 1024 {
                            return Err(ApiError::invalid_request(trace_id));
                        }
                        cursor = Some(val);
                    }
                    "limit" => {
                        if limit.is_some() {
                            return Err(ApiError::invalid_request(trace_id));
                        }
                        let parsed = val
                            .parse::<usize>()
                            .map_err(|_| ApiError::invalid_request(trace_id))?;
                        if !(1..=100).contains(&parsed) {
                            return Err(ApiError::invalid_request(trace_id));
                        }
                        limit = Some(parsed);
                    }
                    "status" if allow_status => {
                        if status.is_some() {
                            return Err(ApiError::invalid_request(trace_id));
                        }
                        let parsed = parse_status_str(&val)
                            .ok_or_else(|| ApiError::invalid_request(trace_id))?;
                        status = Some(parsed);
                    }
                    _ => return Err(ApiError::invalid_request(trace_id)),
                }
            }
        }
    }

    let offset = if let Some(ref c) = cursor {
        decode_page_cursor(c, route_tag).ok_or_else(|| ApiError::invalid_request(trace_id))?
    } else {
        0
    };

    Ok(PageQuery {
        offset,
        limit: limit.unwrap_or(25),
        _status: status,
    })
}

fn encode_page_cursor(route_tag: &str, offset: usize) -> String {
    base64url_encode(format!("v1:{route_tag}:{offset}").as_bytes())
}

fn decode_page_cursor(cursor: &str, expected_tag: &str) -> Option<usize> {
    let bytes = base64url_decode(cursor)?;
    let decoded = std::str::from_utf8(&bytes).ok()?;
    let rest = decoded.strip_prefix("v1:")?;
    let (tag, offset_str) = rest.split_once(':')?;
    if tag != expected_tag {
        return None;
    }
    offset_str.parse::<usize>().ok()
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_nibble(bytes[i + 1])?;
            let lo = hex_nibble(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

async fn page_json_response<T: IntoResponse>(
    items_json_resp: T,
    next: &str,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let items_body = items_json_resp.into_response().into_body();
    let items_bytes = to_bytes(items_body, 1_048_576)
        .await
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    let items_str = std::str::from_utf8(&items_bytes)
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    let next_body = Json(next).into_response().into_body();
    let next_bytes = to_bytes(next_body, 4096)
        .await
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    let next_str =
        std::str::from_utf8(&next_bytes).map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    let payload = format!(r#"{{"items":{items_str},"next":{next_str}}}"#);
    Ok((
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            ),
            (
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
        ],
        payload,
    )
        .into_response())
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: Health::Ok,
        checked_at: now_utc_timestamp(),
    })
}

async fn capabilities(State(state): State<AuthState>) -> Json<Capabilities> {
    Json(Capabilities {
        mode: state.mode.clone(),
        version: "1.0.0".to_owned(),
        spec: state.spec_digest.clone(),
        webhooks: false,
    })
}

fn manifest_networks() -> Vec<Network> {
    vec![
        Network {
            id: NetworkId::StellarTestnet,
            provider_ids: vec![
                "CCTP:27".to_owned(),
                "LZ:40600".to_owned(),
                "AXELAR:stellar-2026-q1-2".to_owned(),
            ],
            finality: "closed ledger".to_owned(),
        },
        Network {
            id: NetworkId::Eip15511155111,
            provider_ids: vec![
                "CCTP:0".to_owned(),
                "LZ:40161".to_owned(),
                "AXELAR:ethereum-sepolia".to_owned(),
            ],
            finality: "finalized block".to_owned(),
        },
    ]
}

fn manifest_assets() -> Vec<Asset> {
    vec![
        Asset {
            id: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            network: NetworkId::StellarTestnet,
            decimals: 7,
            symbol: "USDC".to_owned(),
            test_only: true,
        },
        Asset {
            id: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238".to_owned(),
            network: NetworkId::Eip15511155111,
            decimals: 6,
            symbol: "USDC".to_owned(),
            test_only: true,
        },
        Asset {
            id: "stellar:testnet/native/XLM".to_owned(),
            network: NetworkId::StellarTestnet,
            decimals: 7,
            symbol: "XLM".to_owned(),
            test_only: true,
        },
        Asset {
            id: "eip155:11155111/native/ETH".to_owned(),
            network: NetworkId::Eip15511155111,
            decimals: 18,
            symbol: "ETH".to_owned(),
            test_only: true,
        },
    ]
}

fn manifest_routes(checked_at: String) -> Vec<RouteCapability> {
    vec![
        RouteCapability {
            route: RouteId::CctpStellarSepoliaUsdcV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            destination_asset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238".to_owned(),
            actions: vec![Action::ReferenceDeposit],
            evidence: EvidenceLevel::DocVerified,
            available: false,
            reason: "Awaiting testnet evidence".to_owned(),
            checked_at: checked_at.clone(),
        },
        RouteCapability {
            route: RouteId::CctpSepoliaStellarUsdcV1,
            source: NetworkId::Eip15511155111,
            destination: NetworkId::StellarTestnet,
            asset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238".to_owned(),
            destination_asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            actions: vec![Action::Transfer],
            evidence: EvidenceLevel::DocVerified,
            available: false,
            reason: "Awaiting testnet evidence".to_owned(),
            checked_at: checked_at.clone(),
        },
        RouteCapability {
            route: RouteId::OftStellarSepoliaOrblzV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: "runtime:ORBLZ:SAC".to_owned(),
            destination_asset: "runtime:ORBLZ:OFT".to_owned(),
            actions: vec![Action::Transfer],
            evidence: EvidenceLevel::Unverified,
            available: false,
            reason: "Awaiting testnet evidence".to_owned(),
            checked_at: checked_at.clone(),
        },
        RouteCapability {
            route: RouteId::ItsStellarSepoliaOrbaxV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: "runtime:ORBAX:ITS".to_owned(),
            destination_asset: "runtime:ORBAX:ITS".to_owned(),
            actions: vec![Action::Transfer],
            evidence: EvidenceLevel::Unverified,
            available: false,
            reason: "Awaiting testnet evidence".to_owned(),
            checked_at,
        },
    ]
}

async fn networks(
    State(state): State<AuthState>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.next_trace_id();
    let q = parse_page_query(raw_query.as_deref(), "networks", false, &trace_id)?;
    let all = manifest_networks();
    if q.offset > all.len() {
        return Err(ApiError::invalid_request(trace_id));
    }
    let end = (q.offset + q.limit).min(all.len());
    let next = if end < all.len() {
        encode_page_cursor("networks", end)
    } else {
        "END".to_owned()
    };
    let page = all[q.offset..end].to_vec();
    page_json_response(Json(page), &next, &trace_id).await
}

async fn assets(
    State(state): State<AuthState>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.next_trace_id();
    let q = parse_page_query(raw_query.as_deref(), "assets", false, &trace_id)?;
    let all = manifest_assets();
    if q.offset > all.len() {
        return Err(ApiError::invalid_request(trace_id));
    }
    let end = (q.offset + q.limit).min(all.len());
    let next = if end < all.len() {
        encode_page_cursor("assets", end)
    } else {
        "END".to_owned()
    };
    let page = all[q.offset..end].to_vec();
    page_json_response(Json(page), &next, &trace_id).await
}

async fn routes(
    State(state): State<AuthState>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.next_trace_id();
    let q = parse_page_query(raw_query.as_deref(), "routes", false, &trace_id)?;
    let checked_at = format_utc_rfc3339(state.now_secs());
    let all = manifest_routes(checked_at);
    if q.offset > all.len() {
        return Err(ApiError::invalid_request(trace_id));
    }
    let end = (q.offset + q.limit).min(all.len());
    let next = if end < all.len() {
        encode_page_cursor("routes", end)
    } else {
        "END".to_owned()
    };
    let page = all[q.offset..end].to_vec();
    page_json_response(Json(page), &next, &trace_id).await
}

async fn challenge_endpoint(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let headers = req.headers().clone();
    let bytes = read_limited_body(req, &trace_id).await?;
    let resp = handle_challenge(&state.auth, &headers, &bytes, &trace_id).await?;
    let Some(ref backend) = state.backend else {
        return Ok(resp);
    };
    let req_body: ChallengeRequest = parse_json_body(&headers, &bytes, &trace_id).await?;
    let (parts, body) = resp.into_parts();
    let body_bytes = to_bytes(body, 65_536)
        .await
        .map_err(|_| ApiError::dependency_unavailable(trace_id.clone()))?;
    if let Ok(Json(ch)) = Json::<Challenge>::from_bytes(&body_bytes) {
        let exp = treasury::parse_rfc3339_utc_seconds(&ch.expires_at)
            .unwrap_or_else(|_| state.auth.now_secs().saturating_add(120));
        backend.record_challenge(
            ch.id,
            req_body.org_id,
            req_body.wallet,
            req_body.kind,
            ch.payload,
            exp,
        );
    }
    Ok(Response::from_parts(
        parts,
        axum::body::Body::from(body_bytes),
    ))
}

async fn verify_endpoint(
    State(state): State<AuthState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.next_trace_id();
    let headers = req.headers().clone();
    let bytes = read_limited_body(req, &trace_id).await?;
    handle_verify(&state, &headers, &bytes, &trace_id).await
}

async fn logout_endpoint(
    State(state): State<AuthState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.next_trace_id();
    let headers = req.headers().clone();
    let bytes = read_limited_body(req, &trace_id).await?;
    handle_logout(&state, &headers, &bytes, &trace_id)
}

async fn me_endpoint(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.next_trace_id();
    handle_me(&state, &headers, &trace_id)
}

fn check_authenticated_read(
    state: &AuthState,
    headers: &HeaderMap,
    perm: Permission,
    restrict_agent: bool,
    trace_id: &str,
) -> Result<VerifiedSession, ApiError> {
    let session = verify_session(state, headers, trace_id)?;
    if !role_permits(&session.user.role, perm) {
        return Err(ApiError::forbidden(trace_id));
    }
    if restrict_agent && session.user.role == Role::Agent {
        return Err(ApiError::forbidden(trace_id));
    }
    Ok(session)
}

struct MutationCtx {
    session: VerifiedSession,
    headers: HeaderMap,
    idem_key: Option<String>,
    body_bytes: axum::body::Bytes,
    fingerprint: [u8; 32],
}

async fn check_authenticated_mutation(
    state: &AuthState,
    req: Request,
    perm: Permission,
    require_csrf_and_idem: bool,
    agent_treasury_scope: Option<&str>,
    trace_id: &str,
) -> Result<MutationCtx, ApiError> {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let headers = req.headers().clone();
    verify_origin(state, &headers, trace_id)?;
    let session = verify_session(state, &headers, trace_id)?;
    if require_csrf_and_idem {
        verify_csrf(&session, &headers, trace_id)?;
    }
    if !role_permits(&session.user.role, perm) {
        return Err(ApiError::forbidden(trace_id));
    }
    if session.user.role == Role::Agent
        && matches!(perm, Permission::Proposer | Permission::Planner)
        && !state.agent_has_active_grant(
            &session.user.org_id,
            &session.user.id,
            agent_treasury_scope,
        )
    {
        return Err(ApiError::forbidden(trace_id));
    }
    let body_bytes = read_limited_body(req, trace_id).await?;
    let idem_key = if require_csrf_and_idem {
        Some(extract_idempotency_key(&headers, trace_id)?)
    } else {
        None
    };
    let fingerprint = request_fingerprint(&method, &path, &body_bytes);
    Ok(MutationCtx {
        session,
        headers,
        idem_key,
        body_bytes,
        fingerprint,
    })
}

fn check_idempotency_pre_exec(
    state: &AuthState,
    ctx: &MutationCtx,
    op_name: &str,
    trace_id: &str,
) -> Result<Option<Response>, ApiError> {
    let Some(key) = ctx.idem_key.as_deref() else {
        return Ok(None);
    };
    if let Some((status, json)) = state.lookup_idempotency(
        &ctx.session.user.org_id,
        &ctx.session.user.id,
        op_name,
        key,
        ctx.fingerprint,
        trace_id,
    )? {
        return Ok(Some(auth::json_cached_response(status, json)));
    }
    Ok(None)
}

fn check_treasury_scope(
    state: &AuthState,
    org_id: &str,
    treasury_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    if !is_valid_uuid_v4(treasury_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !state.has_treasury_in_org(org_id, treasury_id) {
        return Err(ApiError::not_found(trace_id));
    }
    Ok(())
}

fn check_intent_scope(
    state: &AuthState,
    org_id: &str,
    intent_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    if !is_valid_uuid_v4(intent_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !state.has_intent_in_org(org_id, intent_id) {
        return Err(ApiError::not_found(trace_id));
    }
    Ok(())
}

fn validate_create_treasury(body: &CreateTreasury, trace_id: &str) -> Result<(), ApiError> {
    if body.name.is_empty()
        || body.name.len() > 256
        || body.admins.is_empty()
        || body.admins.len() > 8
        || body.operators.is_empty()
        || body.operators.len() > 8
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    let mut admin_set = BTreeSet::new();
    for a in &body.admins {
        if !is_valid_stellar_strkey(a, 'G') || !admin_set.insert(a.as_str()) {
            return Err(ApiError::invalid_request(trace_id));
        }
    }
    let mut op_set = BTreeSet::new();
    for o in &body.operators {
        if !is_valid_stellar_strkey(o, 'G')
            || admin_set.contains(o.as_str())
            || !op_set.insert(o.as_str())
        {
            return Err(ApiError::invalid_request(trace_id));
        }
    }
    Ok(())
}

fn validate_bind(body: &Bind, trace_id: &str) -> Result<(), ApiError> {
    if !is_valid_network_address(&body.network, &body.address)
        || !is_valid_uuid_v4(&body.proof.challenge_id)
        || body.proof.signature.is_empty()
        || body.proof.signature.len() > 65_536
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    Ok(())
}

fn validate_new_policy(body: &NewPolicy, trace_id: &str) -> Result<(), ApiError> {
    let r = &body.rules;
    if !is_valid_utc_rfc3339(&r.start)
        || !is_valid_utc_rfc3339(&r.end)
        || r.start >= r.end
        || !is_valid_asset_id(&r.asset)
        || r.routes.is_empty()
        || r.routes.len() > 8
        || r.beneficiaries.is_empty()
        || r.beneficiaries.len() > 8
        || r.actions.is_empty()
        || r.actions.len() > 8
        || r.threshold == 0
        || r.approvers.is_empty()
        || r.approvers.len() > 8
        || (r.threshold as usize) > r.approvers.len()
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !is_valid_amount(&r.per_intent, true)
        || !is_valid_amount(&r.daily, true)
        || !is_valid_amount(&r.exposure, true)
        || !is_valid_amount(&r.fee_cap, false)
        || !is_valid_amount(&r.native_cap, false)
        || !is_valid_amount(&r.minimum, true)
    {
        return Err(ApiError::invalid_amount(trace_id));
    }
    let mut bens = BTreeSet::new();
    for b in &r.beneficiaries {
        if !is_valid_address(b) || !bens.insert(b.as_str()) {
            return Err(ApiError::invalid_request(trace_id));
        }
    }
    let mut appr = BTreeSet::new();
    for a in &r.approvers {
        if !is_valid_stellar_strkey(a, 'G') || !appr.insert(a.as_str()) {
            return Err(ApiError::invalid_request(trace_id));
        }
    }
    Ok(())
}

fn validate_quote_request(body: &QuoteRequest, trace_id: &str) -> Result<(), ApiError> {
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
    Ok(())
}

fn validate_new_delegation(body: &NewDelegation, trace_id: &str) -> Result<(), ApiError> {
    if !is_valid_uuid_v4(&body.user_id)
        || !is_valid_asset_id(&body.asset)
        || !is_valid_utc_rfc3339(&body.expires_at)
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !is_valid_amount(&body.cap, true) {
        return Err(ApiError::invalid_amount(trace_id));
    }
    Ok(())
}

fn validate_new_intent(body: &NewIntent, trace_id: &str) -> Result<(), ApiError> {
    if !is_valid_uuid_v4(&body.quote_id)
        || !is_valid_uuid_v4(&body.policy_id)
        || !is_valid_hash(&body.nonce)
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    Ok(())
}

fn validate_confirm(body: &Confirm, trace_id: &str) -> Result<(), ApiError> {
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }
    Ok(())
}

fn validate_reason(body: &Reason, trace_id: &str) -> Result<(), ApiError> {
    if body.reason.is_empty() || body.reason.len() > 256 {
        return Err(ApiError::invalid_request(trace_id));
    }
    Ok(())
}

fn validate_approval(body: &ApprovalRequest, trace_id: &str) -> Result<(), ApiError> {
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }
    Ok(())
}

fn validate_prepare(body: &Prepare, trace_id: &str) -> Result<(), ApiError> {
    if !is_valid_hash(&body.digest) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !matches!(
        body.phase,
        Phase::Reserve | Phase::Dispatch | Phase::Mint | Phase::Deposit | Phase::Void
    ) {
        return Err(ApiError::policy_denied(trace_id));
    }
    Ok(())
}

fn validate_submit(body: &Submit, trace_id: &str) -> Result<(), ApiError> {
    if !is_valid_uuid_v4(&body.preparation_id) || !is_valid_hash(&body.tx_hash) {
        return Err(ApiError::invalid_request(trace_id));
    }
    Ok(())
}

fn validate_plan_request(body: &PlanRequest, trace_id: &str) -> Result<(), ApiError> {
    if !is_valid_uuid_v4(&body.delegation_id)
        || !is_valid_uuid_v4(&body.account_id)
        || !is_valid_address(&body.beneficiary)
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !is_valid_amount(&body.target, false) {
        return Err(ApiError::invalid_amount(trace_id));
    }
    Ok(())
}

// ---- E06-B / E06-C Handlers (fail closed with 503 after full auth/role/CSRF/validation/org-scope) ----

async fn treasuries_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::list_treasuries(
            &state.auth,
            backend,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let _session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "treasuries", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn create_treasury(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::create_treasury(&state.auth, backend, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx =
        check_authenticated_mutation(state, req, Permission::Admin, true, None, &trace_id).await?;
    let body: CreateTreasury = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_create_treasury(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "createTreasury", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn treasury_get(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::get_treasury(&state.auth, backend, &treasury_id, &headers, &trace_id)
            .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn accounts_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::list_accounts(
            &state.auth,
            backend,
            &treasury_id,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, true, &trace_id)?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "accounts", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn link_account(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::link_account(&state.auth, backend, &treasury_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(
        state,
        req,
        Permission::Admin,
        true,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    let body: Bind = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_bind(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "linkAccount", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn unlink_account(
    State(state): State<AppState>,
    Path((treasury_id, account_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::unlink_account(
            &state.auth,
            backend,
            &treasury_id,
            &account_id,
            req,
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(
        state,
        req,
        Permission::Admin,
        true,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    if !is_valid_uuid_v4(&account_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !state.has_account_in_treasury(&ctx.session.user.org_id, &treasury_id, &account_id) {
        return Err(ApiError::not_found(trace_id));
    }
    let body: Reason = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_reason(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "unlink", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn balances_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::list_balances(
            &state.auth,
            backend,
            &treasury_id,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "balances", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn policies_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::list_policies(
            &state.auth,
            backend,
            &treasury_id,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, true, &trace_id)?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "policies", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn create_policy(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::create_policy(&state.auth, backend, &treasury_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(
        state,
        req,
        Permission::Admin,
        true,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    let body: NewPolicy = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_new_policy(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "createPolicy", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn policy_get(
    State(state): State<AppState>,
    Path((treasury_id, policy_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::get_policy(
            &state.auth,
            backend,
            &treasury_id,
            &policy_id,
            &headers,
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, true, &trace_id)?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    if !is_valid_uuid_v4(&policy_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !state.has_policy_in_treasury(&session.user.org_id, &treasury_id, &policy_id) {
        return Err(ApiError::not_found(trace_id));
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn simulate_policy(
    State(state): State<AppState>,
    Path((treasury_id, policy_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::simulate_policy(
            &state.auth,
            backend,
            &treasury_id,
            &policy_id,
            req,
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(
        state,
        req,
        Permission::HumanRead,
        false,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    if !is_valid_uuid_v4(&policy_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !state.has_policy_in_treasury(&ctx.session.user.org_id, &treasury_id, &policy_id) {
        return Err(ApiError::not_found(trace_id));
    }
    let body: QuoteRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_quote_request(&body, &trace_id)?;
    if body.treasury_id != treasury_id {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !state.has_account_in_treasury(&ctx.session.user.org_id, &treasury_id, &body.account_id) {
        return Err(ApiError::not_found(trace_id));
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn policy_confirm_action(
    state: AuthState,
    treasury_id: String,
    policy_id: String,
    op_name: &str,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.next_trace_id();
    let ctx = check_authenticated_mutation(
        &state,
        req,
        Permission::Admin,
        true,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(&state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    if !is_valid_uuid_v4(&policy_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !state.has_policy_in_treasury(&ctx.session.user.org_id, &treasury_id, &policy_id) {
        return Err(ApiError::not_found(trace_id));
    }
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_confirm(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(&state, &ctx, op_name, &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn activate_policy(
    State(state): State<AppState>,
    Path((treasury_id, policy_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::activate_policy(
            &state.auth,
            backend,
            &treasury_id,
            &policy_id,
            req,
            &trace_id,
        )
        .await;
    }
    policy_confirm_action(state.auth, treasury_id, policy_id, "activate", req).await
}

async fn revoke_policy(
    State(state): State<AppState>,
    Path((treasury_id, policy_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::revoke_policy(
            &state.auth,
            backend,
            &treasury_id,
            &policy_id,
            req,
            &trace_id,
        )
        .await;
    }
    policy_confirm_action(state.auth, treasury_id, policy_id, "revokePolicy", req).await
}

async fn delegations_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::list_delegations(
            &state.auth,
            backend,
            &treasury_id,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "delegations", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn create_delegation(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::create_delegation(&state.auth, backend, &treasury_id, req, &trace_id)
            .await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(
        state,
        req,
        Permission::Admin,
        true,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    let body: NewDelegation = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_new_delegation(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "delegate", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn revoke_delegation(
    State(state): State<AppState>,
    Path((treasury_id, delegation_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::revoke_delegation(
            &state.auth,
            backend,
            &treasury_id,
            &delegation_id,
            req,
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(
        state,
        req,
        Permission::Admin,
        true,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    if !is_valid_uuid_v4(&delegation_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !state.has_delegation_in_treasury(&ctx.session.user.org_id, &treasury_id, &delegation_id) {
        return Err(ApiError::not_found(trace_id));
    }
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_confirm(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "revokeDelegation", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn create_quote(State(state): State<AppState>, req: Request) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::create_quote(&state.auth, backend, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(state, req, Permission::Proposer, true, None, &trace_id)
        .await?;
    let body: QuoteRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_quote_request(&body, &trace_id)?;
    check_treasury_scope(
        state,
        &ctx.session.user.org_id,
        &body.treasury_id,
        &trace_id,
    )?;
    if !state.has_account_in_treasury(
        &ctx.session.user.org_id,
        &body.treasury_id,
        &body.account_id,
    ) {
        return Err(ApiError::not_found(trace_id));
    }
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "quote", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn intents_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::list_intents(
            &state.auth,
            backend,
            &treasury_id,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "intents", true, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn create_intent(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::create_intent(&state.auth, backend, &treasury_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(
        state,
        req,
        Permission::Proposer,
        true,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    let body: NewIntent = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_new_intent(&body, &trace_id)?;
    if !state.has_policy_in_treasury(&ctx.session.user.org_id, &treasury_id, &body.policy_id) {
        return Err(ApiError::not_found(trace_id));
    }
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "createIntent", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn intent_get(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::get_intent(&state.auth, backend, &intent_id, &headers, &trace_id).await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    check_intent_scope(state, &session.user.org_id, &intent_id, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn timeline_get(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::get_timeline(
            &state.auth,
            backend,
            &intent_id,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    check_intent_scope(state, &session.user.org_id, &intent_id, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "timeline", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn evaluate_intent(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::evaluate_intent(&state.auth, backend, &intent_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(state, req, Permission::Proposer, true, None, &trace_id)
        .await?;
    check_intent_scope(state, &ctx.session.user.org_id, &intent_id, &trace_id)?;
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_confirm(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "evaluate", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn approve_intent(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::approve_intent(&state.auth, backend, &intent_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx =
        check_authenticated_mutation(state, req, Permission::Admin, true, None, &trace_id).await?;
    check_intent_scope(state, &ctx.session.user.org_id, &intent_id, &trace_id)?;
    let body: ApprovalRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_approval(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "approve", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn prepare_intent(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::prepare_intent(&state.auth, backend, &intent_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx =
        check_authenticated_mutation(state, req, Permission::Signer, true, None, &trace_id).await?;
    check_intent_scope(state, &ctx.session.user.org_id, &intent_id, &trace_id)?;
    let body: Prepare = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_prepare(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "prepare", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn submit_intent(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::submit_intent(&state.auth, backend, &intent_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx =
        check_authenticated_mutation(state, req, Permission::Signer, true, None, &trace_id).await?;
    check_intent_scope(state, &ctx.session.user.org_id, &intent_id, &trace_id)?;
    let body: Submit = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_submit(&body, &trace_id)?;
    if !state.has_preparation_in_org(&ctx.session.user.org_id, &body.preparation_id) {
        return Err(ApiError::not_found(trace_id));
    }
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "submit", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn cancel_intent(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::cancel_intent(&state.auth, backend, &intent_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx =
        check_authenticated_mutation(state, req, Permission::HumanWrite, true, None, &trace_id)
            .await?;
    check_intent_scope(state, &ctx.session.user.org_id, &intent_id, &trace_id)?;
    let body: Reason = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_reason(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "cancel", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn receipt_get(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::get_receipt(&state.auth, backend, &intent_id, &headers, &trace_id).await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    check_intent_scope(state, &session.user.org_id, &intent_id, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn recovery_get(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::get_recovery(&state.auth, backend, &intent_id, &headers, &trace_id).await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    check_intent_scope(state, &session.user.org_id, &intent_id, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn retry_intent(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::retry_intent(&state.auth, backend, &intent_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx =
        check_authenticated_mutation(state, req, Permission::Beneficiary, true, None, &trace_id)
            .await?;
    check_intent_scope(state, &ctx.session.user.org_id, &intent_id, &trace_id)?;
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_confirm(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "retry", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn reclaim_intent(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::reclaim_intent(&state.auth, backend, &intent_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx =
        check_authenticated_mutation(state, req, Permission::Beneficiary, true, None, &trace_id)
            .await?;
    check_intent_scope(state, &ctx.session.user.org_id, &intent_id, &trace_id)?;
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_confirm(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "reclaim", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn ledger_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::list_ledger(
            &state.auth,
            backend,
            &treasury_id,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, true, &trace_id)?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "ledger", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn audit_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::list_audit(
            &state.auth,
            backend,
            &treasury_id,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(
        state,
        &headers,
        Permission::HumanAuditExport,
        true,
        &trace_id,
    )?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "audit", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn reports_get(
    state: State<AppState>,
    treasury_id: Path<String>,
    headers: HeaderMap,
    raw_query: RawQuery,
) -> Result<Response, ApiError> {
    if state.backend.is_some() {
        return reports::export(state, treasury_id, headers, raw_query).await;
    }
    let trace_id = state.auth.next_trace_id();
    let session = check_authenticated_read(
        &state.auth,
        &headers,
        Permission::HumanAuditExport,
        true,
        &trace_id,
    )?;
    check_treasury_scope(&state.auth, &session.user.org_id, &treasury_id, &trace_id)?;
    let _q = parse_page_query(raw_query.0.as_deref(), "reports", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn proposals_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::list_proposals(
            &state.auth,
            backend,
            &treasury_id,
            &headers,
            raw_query.as_deref(),
            &trace_id,
        )
        .await;
    }
    let state = &state.auth;
    let session = check_authenticated_read(state, &headers, Permission::Member, false, &trace_id)?;
    check_treasury_scope(state, &session.user.org_id, &treasury_id, &trace_id)?;
    let _q = parse_page_query(raw_query.as_deref(), "proposals", false, &trace_id)?;
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn propose_plan(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return intents::propose_plan(&state.auth, backend, &treasury_id, req, &trace_id).await;
    }
    let state = &state.auth;
    let ctx = check_authenticated_mutation(
        state,
        req,
        Permission::Planner,
        true,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    let body: PlanRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_plan_request(&body, &trace_id)?;
    if !state.has_delegation_in_treasury(
        &ctx.session.user.org_id,
        &treasury_id,
        &body.delegation_id,
    ) || !state.has_account_in_treasury(&ctx.session.user.org_id, &treasury_id, &body.account_id)
    {
        return Err(ApiError::not_found(trace_id));
    }
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "propose", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn treasury_confirm_action(
    state: AuthState,
    treasury_id: String,
    op_name: &str,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.next_trace_id();
    let ctx = check_authenticated_mutation(
        &state,
        req,
        Permission::Admin,
        true,
        Some(&treasury_id),
        &trace_id,
    )
    .await?;
    check_treasury_scope(&state, &ctx.session.user.org_id, &treasury_id, &trace_id)?;
    let body: Confirm = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_confirm(&body, &trace_id)?;
    if let Some(cached) = check_idempotency_pre_exec(&state, &ctx, op_name, &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn pause_treasury(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::pause_treasury(&state.auth, backend, &treasury_id, req, &trace_id).await;
    }
    treasury_confirm_action(state.auth, treasury_id, "pause", req).await
}

async fn resume_treasury(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::resume_treasury(&state.auth, backend, &treasury_id, req, &trace_id).await;
    }
    treasury_confirm_action(state.auth, treasury_id, "resume", req).await
}

async fn record_transaction(
    State(state): State<AppState>,
    Path(preparation_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::record_transaction(&state.auth, backend, &preparation_id, req, &trace_id)
            .await;
    }
    let state = &state.auth;
    let ctx =
        check_authenticated_mutation(state, req, Permission::Signer, true, None, &trace_id).await?;
    if !is_valid_uuid_v4(&preparation_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !state.has_preparation_in_org(&ctx.session.user.org_id, &preparation_id) {
        return Err(ApiError::not_found(trace_id));
    }
    let body: Submit = parse_json_body(&ctx.headers, &ctx.body_bytes, &trace_id).await?;
    validate_submit(&body, &trace_id)?;
    if body.preparation_id != preparation_id {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = check_idempotency_pre_exec(state, &ctx, "recordTransaction", &trace_id)? {
        return Ok(cached);
    }
    Err(ApiError::dependency_unavailable(trace_id))
}

async fn fallback_not_found(State(state): State<AuthState>) -> Response {
    let mut resp = ApiError::not_found(state.next_trace_id()).into_response();
    apply_private_headers(resp.headers_mut());
    resp
}

pub fn router() -> Router {
    router_with_state(AuthState::local_default())
}

pub fn router_with_state(state: AuthState) -> Router {
    router_with_backend(state, None)
}

pub fn router_with_backend(auth: AuthState, backend: Option<BackendState>) -> Router {
    let state = AppState { auth, backend };
    // Registers all 48 H endpoints (API-01..API-44, API-48..API-51).
    // P-only webhook endpoints (API-45..API-47) are intentionally absent in H and return 404.
    Router::new()
        .route("/healthz", get(health))
        .route("/readyz", get(health::ready))
        .route("/metrics", get(health::metrics))
        .route("/api/v1/capabilities", get(capabilities))
        .route("/api/v1/networks", get(networks))
        .route("/api/v1/assets", get(assets))
        .route("/api/v1/routes", get(routes))
        .route("/api/v1/auth/challenge", post(challenge_endpoint))
        .route("/api/v1/auth/verify", post(verify_endpoint))
        .route("/api/v1/auth/logout", post(logout_endpoint))
        .route("/api/v1/me", get(me_endpoint))
        .route(
            "/api/v1/treasuries",
            get(treasuries_list).post(create_treasury),
        )
        .route("/api/v1/treasuries/{treasuryId}", get(treasury_get))
        .route(
            "/api/v1/treasuries/{treasuryId}/accounts",
            get(accounts_list).post(link_account),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/accounts/{accountId}",
            delete(unlink_account),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/balances",
            get(balances_list),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/policies",
            get(policies_list).post(create_policy),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/policies/{policyId}",
            get(policy_get),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/policies/{policyId}/simulate",
            post(simulate_policy),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/policies/{policyId}/activate",
            post(activate_policy),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/policies/{policyId}/revoke",
            post(revoke_policy),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/delegations",
            get(delegations_list).post(create_delegation),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/delegations/{delegationId}/revoke",
            post(revoke_delegation),
        )
        .route("/api/v1/quotes", post(create_quote))
        .route(
            "/api/v1/treasuries/{treasuryId}/intents",
            get(intents_list).post(create_intent),
        )
        .route("/api/v1/intents/{intentId}", get(intent_get))
        .route("/api/v1/intents/{intentId}/timeline", get(timeline_get))
        .route("/api/v1/intents/{intentId}/evaluate", post(evaluate_intent))
        .route("/api/v1/intents/{intentId}/approvals", post(approve_intent))
        .route("/api/v1/intents/{intentId}/prepare", post(prepare_intent))
        .route("/api/v1/intents/{intentId}/submit", post(submit_intent))
        .route("/api/v1/intents/{intentId}/cancel", post(cancel_intent))
        .route("/api/v1/intents/{intentId}/receipt", get(receipt_get))
        .route("/api/v1/intents/{intentId}/recovery", get(recovery_get))
        .route("/api/v1/intents/{intentId}/retry", post(retry_intent))
        .route("/api/v1/intents/{intentId}/reclaim", post(reclaim_intent))
        .route("/api/v1/treasuries/{treasuryId}/ledger", get(ledger_list))
        .route(
            "/api/v1/treasuries/{treasuryId}/audit-events",
            get(audit_list),
        )
        .route("/api/v1/treasuries/{treasuryId}/reports", get(reports_get))
        .route(
            "/api/v1/treasuries/{treasuryId}/agent-proposals",
            get(proposals_list).post(propose_plan),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/pause",
            post(pause_treasury),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/resume",
            post(resume_treasury),
        )
        .route(
            "/api/v1/preparations/{preparationId}/transactions",
            post(record_transaction),
        )
        .fallback(fallback_not_found)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            persist_after_mutation,
        ))
        .with_state(state)
}

async fn persist_after_mutation(
    State(state): State<AppState>,
    request: Request,
    next: axum::middleware::Next,
) -> Response {
    let is_mutation = !matches!(
        *request.method(),
        axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
    );
    let response = next.run(request).await;
    if is_mutation && response.status().as_u16() < 400 {
        if let Some(backend) = &state.backend {
            if let Some(pg) = &backend.pg {
                if let Err(err) = pg.sync_from_backend(backend).await {
                    let trace_id = state.auth.next_trace_id();
                    let mut resp = ApiError::dependency_unavailable(trace_id).into_response();
                    apply_private_headers(resp.headers_mut());
                    let _ = err;
                    return resp;
                }
            }
        }
    }
    response
}

fn local_bind(mode: &str, slot: &str, container: bool) -> Result<SocketAddr, &'static str> {
    if mode != "LOCAL" {
        return Err("the foundation supports only ORBITRA_MODE=LOCAL");
    }
    let slot: u16 = slot.parse().map_err(|_| "invalid ORBITRA_SLOT")?;
    if slot > 8 {
        return Err("ORBITRA_SLOT must be 0 through 8");
    }
    let bind = if container {
        SocketAddr::new(IpAddr::from([0, 0, 0, 0]), 8080)
    } else {
        SocketAddr::new(IpAddr::from([127, 0, 0, 1]), 8080 + slot)
    };
    Ok(bind)
}

pub fn seed_local_demo_state(backend: &BackendState) {
    let org_id = "00000000-0000-4000-8000-000000000001";
    let op_id = "00000000-0000-4000-8000-000000000001";
    let admin_id = "00000000-0000-4000-8000-000000000002";
    let treasury_id = "00000000-0000-4000-8000-000000000001";

    backend.seed_org(org_id, "Orbitra Local Demo", "2026-12-17T00:00:00Z");
    backend.seed_user(User {
        id: op_id.to_owned(),
        org_id: org_id.to_owned(),
        wallet: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_owned(),
        role: Role::Operator,
        enabled: true,
    });
    backend.seed_user(User {
        id: admin_id.to_owned(),
        org_id: org_id.to_owned(),
        wallet: "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H".to_owned(),
        role: Role::Admin,
        enabled: true,
    });
    backend.seed_treasury(
        Treasury {
            id: treasury_id.to_owned(),
            org_id: org_id.to_owned(),
            name: "Orbitra Demo Treasury".to_owned(),
            contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM".to_owned(),
            epoch: treasury::DEFAULT_EPOCH_HEX.to_owned(),
            paused: false,
            created_at: "2026-12-17T00:00:00Z".to_owned(),
        },
        vec![admin_id.to_owned()],
        vec![op_id.to_owned()],
    );
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind = local_bind(
        &std::env::var("ORBITRA_MODE").unwrap_or_else(|_| "LOCAL".into()),
        &std::env::var("ORBITRA_SLOT").unwrap_or_else(|_| "0".into()),
        std::env::var("ORBITRA_CONTAINER").as_deref() == Ok("1"),
    )?;
    let listener = tokio::net::TcpListener::bind(bind).await?;
    let auth = AuthState::from_env();
    let mut backend = BackendState::from_env();
    if let Ok(database_url) = std::env::var("DATABASE_URL") {
        let trimmed = database_url.trim();
        if !trimmed.is_empty() {
            backend
                .connect_pg(trimmed)
                .await
                .map_err(|e| std::io::Error::other(e))?;
        }
    }
    if std::env::var("ORBITRA_SEED_DEMO").as_deref() == Ok("1") {
        seed_local_demo_state(&backend);
        if let Some(pg) = &backend.pg {
            pg.sync_from_backend(&backend)
                .await
                .map_err(|e| std::io::Error::other(e))?;
        }
    }
    auth.set_ready(true);
    let app = router_with_backend(auth, Some(backend));
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_local_slots() {
        assert_eq!(local_bind("LOCAL", "8", false).unwrap().port(), 8088);
        assert!(local_bind("LOCAL", "9", false).is_err());
        assert!(local_bind("TESTNET", "1", true).is_err());
    }
}

#[cfg(test)]
#[path = "../../../tests/e06/E06-A.rs"]
mod e06_a_tests;

#[cfg(test)]
#[path = "../../../tests/e06/E06-B.rs"]
mod e06_b_tests;

#[cfg(test)]
#[path = "../../../tests/e06/E06-C.rs"]
mod e06_c_tests;
