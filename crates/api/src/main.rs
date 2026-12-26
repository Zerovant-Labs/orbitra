pub mod auth;
pub mod auth_r3;
pub mod b01;
pub mod b02;
pub mod b03;
pub mod b04;
pub mod b05;
pub mod b06;
pub mod b07;
pub mod b08;
pub mod b09;
pub mod c01;
pub mod c02;
pub mod c03;
pub mod c04;
pub mod c05;
pub mod c06;
pub mod health;
pub mod identity_r3;
pub mod incidents;
pub mod intents;
pub mod org_r3;
pub mod pg;
pub mod prep_r3;
pub mod proposer_auth;
pub mod public_settlement;
pub mod rails;
pub mod ratelimit;
pub mod reports;
pub mod suppliers;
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
        Asset {
            id: "runtime:ORBLZ:SAC".to_owned(),
            network: NetworkId::StellarTestnet,
            decimals: 7,
            symbol: "ORBLZ".to_owned(),
            test_only: true,
        },
        Asset {
            id: "runtime:ORBLZ:OFT".to_owned(),
            network: NetworkId::Eip15511155111,
            decimals: 6,
            symbol: "ORBLZ".to_owned(),
            test_only: true,
        },
        Asset {
            id: "runtime:ORBAX:ITS".to_owned(),
            network: NetworkId::StellarTestnet,
            decimals: 6,
            symbol: "ORBAX".to_owned(),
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
    State(state): State<AppState>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let q = parse_page_query(raw_query.as_deref(), "routes", false, &trace_id)?;
    let checked_at = format_utc_rfc3339(state.auth.now_secs());
    let all = match state.backend {
        Some(ref backend) => rails::resolve_route_capabilities(&backend.config, &checked_at).await,
        None => manifest_routes(checked_at),
    };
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
    ratelimit::check_rate_limit(
        "auth_challenge",
        &ratelimit::extract_client_key(&headers),
        60,
        std::time::Duration::from_secs(60),
        &trace_id,
    )?;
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
        if let Some(rec) = state.auth.challenge_record(&ch.id) {
            if let Some(ref pg) = backend.pg {
                pg.persist_auth_challenge_r3(&rec, None)
                    .await
                    .map_err(|_| ApiError::dependency_unavailable(&trace_id))?;
            }
            if rec.purpose == identity_r3::ChallengePurpose::LinkAccount
                || state.auth.mode == orbitra_rail_common::Mode::Local
            {
                let request_id = format!("LINK_ACCOUNT:{}:{}", req_body.org_id, req_body.org_id);
                backend.record_challenge_r3(
                    ch.id,
                    req_body.org_id,
                    req_body.wallet,
                    req_body.kind,
                    ch.payload,
                    exp,
                    rec.expected_domain,
                    rec.expected_uri,
                    rec.nonce,
                    request_id,
                    rec.server_pubkey,
                );
            }
        } else {
            backend.record_challenge(
                ch.id,
                req_body.org_id,
                req_body.wallet,
                req_body.kind,
                ch.payload,
                exp,
            );
        }
    }
    Ok(Response::from_parts(
        parts,
        axum::body::Body::from(body_bytes),
    ))
}

fn token_from_set_cookie(headers: &HeaderMap) -> Option<String> {
    let prefix = format!("{}=", auth::SESSION_COOKIE_NAME);
    for val in headers.get_all(header::SET_COOKIE) {
        if let Ok(s) = val.to_str() {
            if let Some(first) = s.split(';').next() {
                if let Some(tok) = first.trim().strip_prefix(&prefix) {
                    if !tok.is_empty() {
                        return Some(tok.to_owned());
                    }
                }
            }
        }
    }
    None
}

async fn verify_endpoint(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let headers = req.headers().clone();
    ratelimit::check_rate_limit(
        "auth_verify",
        &ratelimit::extract_client_key(&headers),
        60,
        std::time::Duration::from_secs(60),
        &trace_id,
    )?;
    let bytes = read_limited_body(req, &trace_id).await?;
    let challenge_id_opt =
        parse_json_body::<orbitra_rail_common::Verify>(&headers, &bytes, &trace_id)
            .await
            .ok()
            .map(|v| v.challenge_id);
    let resp = handle_verify(&state.auth, &headers, &bytes, &trace_id).await?;
    if let Some(ref backend) = state.backend {
        if let Some(ref pg) = backend.pg {
            if let Some(tok) = token_from_set_cookie(resp.headers()) {
                let tok_hash = auth::sha256(tok.as_bytes());
                if let Some(sess_rec) = state.auth.session_record_by_token(&tok) {
                    if let Some(ch_id) = challenge_id_opt.as_deref() {
                        match pg
                            .consume_auth_challenge_r3(
                                &sess_rec.org_id,
                                ch_id,
                                state.auth.now_secs(),
                            )
                            .await
                        {
                            Ok(Some(_)) => {}
                            Ok(None) => {
                                state.auth.set_session_revoked(&tok_hash, true);
                                return Err(ApiError::session_required(&trace_id));
                            }
                            Err(_) => {
                                state.auth.set_session_revoked(&tok_hash, true);
                                return Err(ApiError::dependency_unavailable(&trace_id));
                            }
                        }
                    }
                    if pg.insert_session_r3(&tok_hash, &sess_rec).await.is_err() {
                        state.auth.set_session_revoked(&tok_hash, true);
                        return Err(ApiError::dependency_unavailable(&trace_id));
                    }
                }
            }
        }
    }
    Ok(resp)
}

async fn logout_endpoint(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let headers = req.headers().clone();
    let prior_tok = auth::extract_session_token(&headers).ok().flatten();
    let prior_org = prior_tok
        .as_deref()
        .and_then(|t| state.auth.session_record_by_token(t))
        .map(|r| r.org_id);
    let bytes = read_limited_body(req, &trace_id).await?;
    let resp = handle_logout(&state.auth, &headers, &bytes, &trace_id)?;
    if let (Some(ref backend), Some(tok), Some(org_id)) = (&state.backend, prior_tok, prior_org) {
        if let Some(ref pg) = backend.pg {
            let tok_hash = auth::sha256(tok.as_bytes());
            if pg.revoke_session_r3(&org_id, &tok_hash).await.is_err() {
                state.auth.set_session_revoked(&tok_hash, false);
                return Err(ApiError::dependency_unavailable(&trace_id));
            }
        }
    }
    Ok(resp)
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

async fn link_account_challenge(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    if let Some(ref backend) = state.backend {
        return treasury::link_account_challenge(
            &state.auth,
            backend,
            &treasury_id,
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

async fn proposer_authorization(
    State(state): State<AppState>,
    Path(intent_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    match state.backend {
        Some(ref backend) => {
            proposer_auth::proposer_authorization(&state.auth, backend, &intent_id, req, &trace_id)
                .await
        }
        None => Err(ApiError::dependency_unavailable(trace_id)),
    }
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

async fn select_org_endpoint(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let prior_tok = auth::extract_session_token(req.headers()).ok().flatten();
    let prior_org = prior_tok
        .as_deref()
        .and_then(|t| state.auth.session_record_by_token(t))
        .map(|r| r.org_id);
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    let resp = org_r3::select_organization(&state.auth, backend, req, &trace_id).await?;
    if let Some(ref pg) = backend.pg {
        let new_tok_opt = token_from_set_cookie(resp.headers());
        let new_hash_opt = new_tok_opt.as_deref().map(|t| auth::sha256(t.as_bytes()));
        if let (Some(old_tok), Some(old_org)) = (&prior_tok, &prior_org) {
            let old_hash = auth::sha256(old_tok.as_bytes());
            if pg.revoke_session_r3(old_org, &old_hash).await.is_err() {
                state.auth.set_session_revoked(&old_hash, false);
                if let Some(ref nh) = new_hash_opt {
                    state.auth.set_session_revoked(nh, true);
                }
                return Err(ApiError::dependency_unavailable(&trace_id));
            }
        }
        if let (Some(new_tok), Some(new_hash)) = (new_tok_opt.as_deref(), new_hash_opt.as_ref()) {
            if let Some(new_rec) = state.auth.session_record_by_token(new_tok) {
                if pg.insert_session_r3(new_hash, &new_rec).await.is_err() {
                    state.auth.set_session_revoked(new_hash, true);
                    if let Some(ref old_tok) = prior_tok {
                        state
                            .auth
                            .set_session_revoked(&auth::sha256(old_tok.as_bytes()), false);
                    }
                    return Err(ApiError::dependency_unavailable(&trace_id));
                }
            }
        }
    }
    Ok(resp)
}

async fn register_challenge_endpoint(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    ratelimit::check_rate_limit(
        "auth_register",
        &ratelimit::extract_client_key(req.headers()),
        30,
        std::time::Duration::from_secs(60),
        &trace_id,
    )?;
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    auth_r3::register_challenge(&state.auth, backend, req, &trace_id).await
}

async fn register_verify_endpoint(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    ratelimit::check_rate_limit(
        "auth_register",
        &ratelimit::extract_client_key(req.headers()),
        30,
        std::time::Duration::from_secs(60),
        &trace_id,
    )?;
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    auth_r3::register_verify(&state.auth, backend, req, &trace_id).await
}

async fn invite_challenge_endpoint(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    ratelimit::check_rate_limit(
        "auth_invite",
        &ratelimit::extract_client_key(req.headers()),
        30,
        std::time::Duration::from_secs(60),
        &trace_id,
    )?;
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    auth_r3::invitation_challenge(&state.auth, backend, req, &trace_id).await
}

async fn invite_accept_endpoint(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    ratelimit::check_rate_limit(
        "auth_invite",
        &ratelimit::extract_client_key(req.headers()),
        30,
        std::time::Duration::from_secs(60),
        &trace_id,
    )?;
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    auth_r3::invitation_accept(&state.auth, backend, req, &trace_id).await
}

async fn org_members_list(
    State(state): State<AppState>,
    Path(org_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    org_r3::list_members(&state.auth, backend, &org_id, &headers, &trace_id).await
}

async fn org_invitations_list(
    State(state): State<AppState>,
    Path(org_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    org_r3::list_invitations(&state.auth, backend, &org_id, &headers, &trace_id).await
}

async fn org_invitations_create(
    State(state): State<AppState>,
    Path(org_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    org_r3::create_invitation(&state.auth, backend, &org_id, req, &trace_id).await
}

async fn org_invitations_revoke(
    State(state): State<AppState>,
    Path((org_id, invitation_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    org_r3::revoke_invitation(
        &state.auth,
        backend,
        &org_id,
        &invitation_id,
        req,
        &trace_id,
    )
    .await
}

async fn preparation_get(
    State(state): State<AppState>,
    Path(preparation_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    prep_r3::get_preparation(&state.auth, backend, &preparation_id, &headers, &trace_id).await
}

async fn preparation_broadcast(
    State(state): State<AppState>,
    Path(preparation_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    ratelimit::check_rate_limit(
        "prep_broadcast",
        &ratelimit::extract_client_key(req.headers()),
        30,
        std::time::Duration::from_secs(60),
        &trace_id,
    )?;
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    prep_r3::broadcast_preparation(&state.auth, backend, &preparation_id, req, &trace_id).await
}

async fn funding_prepare(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    prep_r3::prepare_funding(&state.auth, backend, &treasury_id, req, &trace_id).await
}

macro_rules! backend_or_503 {
    ($state:expr, $trace:expr) => {
        $state
            .backend
            .as_ref()
            .ok_or_else(|| ApiError::dependency_unavailable(&$trace))?
    };
}

async fn suppliers_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    let q = parse_page_query(raw_query.as_deref(), "suppliers", false, &trace_id)?;
    let (items, more) = suppliers::list_suppliers(
        &state.auth,
        backend,
        &treasury_id,
        q.offset,
        q.limit,
        &headers,
        &trace_id,
    )
    .await?;
    let next = if more {
        encode_page_cursor("suppliers", q.offset + q.limit)
    } else {
        "END".to_owned()
    };
    page_json_response(Json(items), &next, &trace_id).await
}

async fn suppliers_create(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::create_supplier(&state.auth, backend, &treasury_id, req, &trace_id).await
}

async fn invoices_list(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    let q = parse_page_query(raw_query.as_deref(), "invoices", false, &trace_id)?;
    let (items, more) = suppliers::list_invoices(
        &state.auth,
        backend,
        &treasury_id,
        q.offset,
        q.limit,
        &headers,
        &trace_id,
    )
    .await?;
    let next = if more {
        encode_page_cursor("invoices", q.offset + q.limit)
    } else {
        "END".to_owned()
    };
    page_json_response(Json(items), &next, &trace_id).await
}

async fn invoices_create(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::create_invoice(&state.auth, backend, &treasury_id, req, &trace_id).await
}

async fn invoices_import(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::import_invoices(&state.auth, backend, &treasury_id, req, &trace_id).await
}

async fn invoice_decide(
    State(state): State<AppState>,
    Path((treasury_id, invoice_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::decide_invoice(
        &state.auth,
        backend,
        &treasury_id,
        &invoice_id,
        req,
        &trace_id,
    )
    .await
}

async fn plan_create(
    State(state): State<AppState>,
    Path((treasury_id, invoice_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::create_plan_route(
        &state.auth,
        backend,
        &treasury_id,
        &invoice_id,
        req,
        &trace_id,
    )
    .await
}

async fn plan_bind(
    State(state): State<AppState>,
    Path((treasury_id, plan_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::bind_plan_route(&state.auth, backend, &treasury_id, &plan_id, req, &trace_id).await
}

async fn allocation_reserve(
    State(state): State<AppState>,
    Path((treasury_id, invoice_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::reserve_allocation_route(
        &state.auth,
        backend,
        &treasury_id,
        &invoice_id,
        req,
        &trace_id,
    )
    .await
}

async fn allocation_dispatch_check(
    State(state): State<AppState>,
    Path((treasury_id, allocation_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::check_allocation_route(
        &state.auth,
        backend,
        &treasury_id,
        &allocation_id,
        req,
        &trace_id,
    )
    .await
}

async fn payees_list(
    State(state): State<AppState>,
    Path((treasury_id, supplier_id)): Path<(String, String)>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    let q = parse_page_query(raw_query.as_deref(), "payees", false, &trace_id)?;
    suppliers::list_payees(
        &state.auth,
        backend,
        &treasury_id,
        &supplier_id,
        q.offset,
        q.limit,
        &headers,
        &trace_id,
    )
    .await
}

async fn payees_revise(
    State(state): State<AppState>,
    Path((treasury_id, supplier_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::revise_payee(
        &state.auth,
        backend,
        &treasury_id,
        &supplier_id,
        req,
        &trace_id,
    )
    .await
}

async fn payee_challenge_endpoint(
    State(state): State<AppState>,
    Path((treasury_id, payee_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::payee_challenge(
        &state.auth,
        backend,
        &treasury_id,
        &payee_id,
        req,
        &trace_id,
    )
    .await
}

async fn payee_verify_endpoint(
    State(state): State<AppState>,
    Path((treasury_id, payee_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::verify_payee(
        &state.auth,
        backend,
        &treasury_id,
        &payee_id,
        req,
        &trace_id,
    )
    .await
}

async fn attachment_upload(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::upload_attachment(&state.auth, backend, &treasury_id, req, &trace_id).await
}

async fn attachment_download(
    State(state): State<AppState>,
    Path((treasury_id, attachment_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    suppliers::download_attachment(
        &state.auth,
        backend,
        &treasury_id,
        &attachment_id,
        &headers,
        &trace_id,
    )
    .await
}

async fn share_create(
    State(state): State<AppState>,
    Path((treasury_id, intent_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    reports::create_share(
        &state.auth,
        backend,
        &treasury_id,
        &intent_id,
        req,
        &trace_id,
    )
    .await
}

async fn share_revoke(
    State(state): State<AppState>,
    Path((treasury_id, receipt_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    reports::revoke_share(
        &state.auth,
        backend,
        &treasury_id,
        &receipt_id,
        req,
        &trace_id,
    )
    .await
}

async fn share_verify(
    State(state): State<AppState>,
    Path(receipt_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let backend = backend_or_503!(state, trace_id);
    reports::verify_share(&state.auth, backend, &receipt_id, req, &trace_id).await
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
        .route(
            "/api/v1/auth/select-organization",
            post(select_org_endpoint),
        )
        .route(
            "/api/v1/auth/register/challenge",
            post(register_challenge_endpoint),
        )
        .route(
            "/api/v1/auth/register/verify",
            post(register_verify_endpoint),
        )
        .route(
            "/api/v1/auth/invitations/challenge",
            post(invite_challenge_endpoint),
        )
        .route(
            "/api/v1/auth/invitations/accept",
            post(invite_accept_endpoint),
        )
        .route("/api/v1/me", get(me_endpoint))
        .route(
            "/api/v1/organizations/{orgId}/members",
            get(org_members_list),
        )
        .route(
            "/api/v1/organizations/{orgId}/invitations",
            get(org_invitations_list).post(org_invitations_create),
        )
        .route(
            "/api/v1/organizations/{orgId}/invitations/{invitationId}",
            delete(org_invitations_revoke),
        )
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
            "/api/v1/treasuries/{treasuryId}/accounts/challenge",
            post(link_account_challenge),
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
        .route(
            "/api/v1/treasuries/{treasuryId}/suppliers",
            get(suppliers_list).post(suppliers_create),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/invoices",
            get(invoices_list).post(invoices_create),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/invoices/import",
            post(invoices_import),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/decisions",
            post(invoice_decide),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/suppliers/{supplierId}/payees",
            get(payees_list).post(payees_revise),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/payees/{payeeId}/challenge",
            post(payee_challenge_endpoint),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/payees/{payeeId}/verify",
            post(payee_verify_endpoint),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/allocations",
            post(allocation_reserve),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/plans",
            post(plan_create),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/plans/{planId}/intents",
            post(plan_bind),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/allocations/{allocationId}/dispatch-check",
            post(allocation_dispatch_check),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/attachments",
            post(attachment_upload).layer(axum::extract::DefaultBodyLimit::max(
                suppliers::MAX_ATTACHMENT_BYTES + 1024,
            )),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/attachments/{attachmentId}",
            get(attachment_download),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/intents/{intentId}/shares",
            post(share_create),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/shares/{receiptId}",
            axum::routing::delete(share_revoke),
        )
        .route(
            "/api/v1/public/receipts/{receiptId}/verify",
            post(share_verify),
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
        .route(
            "/api/v1/intents/{intentId}/proposer-authorization",
            post(proposer_authorization),
        )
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
        .route("/api/v1/preparations/{preparationId}", get(preparation_get))
        .route(
            "/api/v1/preparations/{preparationId}/broadcast",
            post(preparation_broadcast),
        )
        .route(
            "/api/v1/preparations/{preparationId}/transactions",
            post(record_transaction),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/funding/prepare",
            post(funding_prepare),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/members",
            get(b02::list_members),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/members/{userId}",
            axum::routing::put(b02::put_member).delete(b02::delete_member),
        )
        .merge(b01::router())
        .merge(b02::router())
        .merge(b03::routes())
        .merge(b05::router().merge(b06::router()))
        .merge(b07::routes())
        .merge(b08::routes())
        .merge(c01::routes())
        .merge(c02::routes())
        .merge(c04::routes())
        .merge(c05::routes())
        .merge(b09::routes())
        .merge(c06::routes())
        .merge(b04::routes())
        .merge(c03::routes())
        .merge(incidents::routes())
        .merge(public_settlement::routes())
        .fallback(fallback_not_found)
        .layer(axum::middleware::from_fn(auth::contract_error_scope))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            persist_after_mutation,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            b02::grant_gate,
        ))
        .with_state(state)
}

fn pg_mutation_gate() -> &'static tokio::sync::Mutex<()> {
    static GATE: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    GATE.get_or_init(|| tokio::sync::Mutex::new(()))
}

async fn persist_after_mutation(
    State(state): State<AppState>,
    request: Request,
    next: axum::middleware::Next,
) -> Response {
    let path = request.uri().path().to_owned();
    let is_broadcast_route =
        path.starts_with("/api/v1/preparations/") && path.ends_with("/broadcast");
    // Direct-PG R3 auth routes commit org/user/challenge/session atomically inside their handlers.
    // Never follow them with a snapshot sync that could turn a committed 201+Set-Cookie into 503.
    let is_direct_pg_auth_route = matches!(
        path.as_str(),
        "/api/v1/auth/register/challenge"
            | "/api/v1/auth/register/verify"
            | "/api/v1/auth/invitations/challenge"
            | "/api/v1/auth/invitations/accept"
            | "/api/v1/auth/select-organization"
    ) || (path.starts_with("/api/v1/treasuries/")
        && path.ends_with("/accounts/challenge"));
    // Public share verification only reads; it must not take the mutation gate or trigger a snapshot sync.
    let is_mutation = !path.starts_with("/api/v1/public/")
        && !matches!(
            *request.method(),
            axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
        );
    // Broadcast commits claim and outcome via direct PostgreSQL transactions (AUD-002),
    // independent of HTTP status class (202/422/502). Never snapshot-sync or roll it back.
    if is_broadcast_route || is_direct_pg_auth_route {
        return next.run(request).await;
    }
    let has_pg = state
        .backend
        .as_ref()
        .is_some_and(|backend| backend.pg.is_some());
    // Serialize PG-backed mutations so snapshot rollback cannot clobber a concurrent commit.
    let _gate = if is_mutation && has_pg {
        Some(pg_mutation_gate().lock().await)
    } else {
        None
    };
    let rollback_snapshot = if is_mutation && has_pg {
        state
            .backend
            .as_ref()
            .and_then(|backend| backend.store.read().ok().map(|guard| guard.clone()))
    } else {
        None
    };
    let response = next.run(request).await;
    if is_mutation && response.status().as_u16() < 400 {
        if let Some(backend) = &state.backend {
            if let Some(pg) = &backend.pg {
                if let Err(err) = pg.sync_from_backend(backend).await {
                    if let Some(prev) = rollback_snapshot {
                        if let Ok(mut guard) = backend.store.write() {
                            *guard = prev;
                            // A refused claim left from an earlier request must not fail the next one.
                            guard.pending_claims.clear();
                        }
                    }
                    let trace_id = state.auth.next_trace_id();
                    if let Some(refused) = suppliers::idem_error(&err, &trace_id) {
                        let mut resp = refused.into_response();
                        apply_private_headers(resp.headers_mut());
                        return resp;
                    }
                    let safe_stage = err.split(':').next().unwrap_or("sync_error");
                    eprintln!("orbitra-api persist_after_mutation failed path={path} trace_id={trace_id} stage={safe_stage}");
                    let mut resp = ApiError::dependency_unavailable(trace_id).into_response();
                    apply_private_headers(resp.headers_mut());
                    return resp;
                }
            }
        }
    }
    response
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OrbitraMode {
    Local,
    Testnet,
}

impl OrbitraMode {
    fn parse(raw: &str) -> Result<Self, &'static str> {
        match raw.trim() {
            "LOCAL" => Ok(Self::Local),
            "TESTNET" => Ok(Self::Testnet),
            _ => Err("ORBITRA_MODE must be LOCAL or TESTNET"),
        }
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TestnetRuntimeExtension {
    soroban_rpc_url: Option<String>,
    sepolia_rpc_url: Option<String>,
    iris_base_url: Option<String>,
    lz_scan_base_url: Option<String>,
    axelarscan_base_url: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TestnetManifest {
    mode: String,
    revision: String,
    epoch: String,
    spec_digest: String,
    routes_enabled: Vec<String>,
    #[serde(default)]
    runtime: Option<TestnetRuntimeExtension>,
    #[serde(default)]
    #[allow(dead_code)]
    contracts: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Default)]
struct TestnetEnv {
    manifest_path: Option<String>,
    database_url: Option<String>,
    seed_demo: Option<String>,
    soroban_rpc_url: Option<String>,
    sepolia_rpc_url: Option<String>,
}

impl TestnetEnv {
    fn from_process() -> Self {
        Self {
            manifest_path: std::env::var("ORBITRA_MANIFEST").ok(),
            database_url: std::env::var("DATABASE_URL").ok(),
            seed_demo: std::env::var("ORBITRA_SEED_DEMO").ok(),
            soroban_rpc_url: std::env::var("ORBITRA_SOROBAN_RPC_URL").ok(),
            sepolia_rpc_url: std::env::var("ORBITRA_SEPOLIA_RPC_URL").ok(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TestnetConfig {
    revision: String,
    epoch: String,
    spec_digest: String,
    routes_enabled: Vec<String>,
    database_url: String,
    soroban_rpc_url: Option<String>,
    sepolia_rpc_url: Option<String>,
    iris_base_url: Option<String>,
    lz_scan_base_url: Option<String>,
    axelarscan_base_url: Option<String>,
}

impl TestnetConfig {
    fn summary(&self) -> String {
        format!(
            concat!(
                "mode=TESTNET revision={} epoch={} spec_digest={} routes={} ",
                "soroban_rpc={} sepolia_rpc={} iris={} lz_scan={} axelarscan={}"
            ),
            self.revision,
            self.epoch,
            self.spec_digest,
            self.routes_enabled.len(),
            self.soroban_rpc_url.is_some(),
            self.sepolia_rpc_url.is_some(),
            self.iris_base_url.is_some(),
            self.lz_scan_base_url.is_some(),
            self.axelarscan_base_url.is_some(),
        )
    }
}

fn is_lower_hex(s: &str, expected_len: usize) -> bool {
    s.len() == expected_len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_postgres_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.bytes().any(|b| b.is_ascii_whitespace()) {
        return false;
    }
    let rest = trimmed
        .strip_prefix("postgres://")
        .or_else(|| trimmed.strip_prefix("postgresql://"));
    rest.is_some_and(|tail| !tail.is_empty())
}

fn is_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.bytes().any(|b| b.is_ascii_whitespace()) {
        return false;
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"));
    rest.is_some_and(|tail| !tail.is_empty() && !tail.starts_with('/'))
}

fn is_truthy_flag(raw: Option<&str>) -> bool {
    raw.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true"))
}

fn resolve_optional_url(
    name: &str,
    env_val: Option<&str>,
    manifest_val: Option<&str>,
) -> Result<Option<String>, String> {
    let chosen = env_val
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| manifest_val.map(str::trim).filter(|s| !s.is_empty()));
    match chosen {
        Some(url) if is_http_url(url) => Ok(Some(url.to_owned())),
        Some(_) => Err(format!("{name} must be a valid http:// or https:// URL")),
        None => Ok(None),
    }
}

fn validate_testnet_manifest(
    manifest_json: &str,
    env: &TestnetEnv,
) -> Result<TestnetConfig, String> {
    if is_truthy_flag(env.seed_demo.as_deref()) {
        return Err("ORBITRA_SEED_DEMO=1 is forbidden in TESTNET mode".to_owned());
    }

    let database_url = env
        .database_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "DATABASE_URL is required in TESTNET mode".to_owned())?;
    if !is_postgres_url(database_url) {
        return Err(
            "DATABASE_URL in TESTNET mode must start with postgres:// or postgresql://".to_owned(),
        );
    }

    let manifest: TestnetManifest = serde_json::from_str(manifest_json)
        .map_err(|err| format!("invalid TESTNET manifest JSON: {err}"))?;

    if manifest.mode != "TESTNET" {
        return Err("TESTNET manifest mode must be TESTNET".to_owned());
    }
    if manifest.revision != "R2.1" {
        return Err("TESTNET manifest revision must be R2.1".to_owned());
    }
    if !manifest
        .epoch
        .strip_prefix("0x")
        .is_some_and(|rest| is_lower_hex(rest, 64))
    {
        return Err("TESTNET manifest epoch must match ^0x[a-f0-9]{64}$".to_owned());
    }
    if !is_lower_hex(&manifest.spec_digest, 64) {
        return Err("TESTNET manifest specDigest must match ^[a-f0-9]{64}$".to_owned());
    }

    let mut seen_routes = std::collections::BTreeSet::new();
    for route in &manifest.routes_enabled {
        let trimmed = route.trim();
        if trimmed.is_empty()
            || trimmed != route
            || trimmed.bytes().any(|b| b.is_ascii_whitespace())
        {
            return Err("TESTNET manifest routesEnabled contains an invalid route".to_owned());
        }
        if !seen_routes.insert(trimmed.to_owned()) {
            return Err("TESTNET manifest routesEnabled contains duplicate routes".to_owned());
        }
    }

    let runtime = manifest.runtime.unwrap_or_default();
    let soroban_rpc_url = resolve_optional_url(
        "ORBITRA_SOROBAN_RPC_URL",
        env.soroban_rpc_url.as_deref(),
        runtime.soroban_rpc_url.as_deref(),
    )?;
    let sepolia_rpc_url = resolve_optional_url(
        "ORBITRA_SEPOLIA_RPC_URL",
        env.sepolia_rpc_url.as_deref(),
        runtime.sepolia_rpc_url.as_deref(),
    )?;
    let iris_base_url =
        resolve_optional_url("irisBaseUrl", None, runtime.iris_base_url.as_deref())?;
    let lz_scan_base_url =
        resolve_optional_url("lzScanBaseUrl", None, runtime.lz_scan_base_url.as_deref())?;
    let axelarscan_base_url = resolve_optional_url(
        "axelarscanBaseUrl",
        None,
        runtime.axelarscan_base_url.as_deref(),
    )?;

    if !manifest.routes_enabled.is_empty()
        && (soroban_rpc_url.is_none() || sepolia_rpc_url.is_none())
    {
        return Err(
            "enabled TESTNET routes require ORBITRA_SOROBAN_RPC_URL and ORBITRA_SEPOLIA_RPC_URL"
                .to_owned(),
        );
    }

    Ok(TestnetConfig {
        revision: manifest.revision,
        epoch: manifest.epoch,
        spec_digest: manifest.spec_digest,
        routes_enabled: manifest.routes_enabled,
        database_url: database_url.to_owned(),
        soroban_rpc_url,
        sepolia_rpc_url,
        iris_base_url,
        lz_scan_base_url,
        axelarscan_base_url,
    })
}

fn load_testnet_config(env: &TestnetEnv) -> Result<TestnetConfig, String> {
    if is_truthy_flag(env.seed_demo.as_deref()) {
        return Err("ORBITRA_SEED_DEMO=1 is forbidden in TESTNET mode".to_owned());
    }
    let manifest_path = env
        .manifest_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "ORBITRA_MANIFEST is required in TESTNET mode".to_owned())?;
    let manifest_json = std::fs::read_to_string(manifest_path)
        .map_err(|err| format!("failed to read ORBITRA_MANIFEST ({manifest_path}): {err}"))?;
    validate_testnet_manifest(&manifest_json, env)
}

fn local_bind(mode: &str, slot: &str, container: bool) -> Result<SocketAddr, &'static str> {
    let _parsed = OrbitraMode::parse(mode)?;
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

    backend.seed_org(org_id, "Tallyrail Local Demo", "2026-12-17T00:00:00Z");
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
            name: "Tallyrail Demo Treasury".to_owned(),
            contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM".to_owned(),
            epoch: treasury::DEFAULT_EPOCH_HEX.to_owned(),
            paused: false,
            created_at: "2026-12-17T00:00:00Z".to_owned(),
        },
        vec![admin_id.to_owned()],
        vec![op_id.to_owned()],
    );
}

fn sync_auth_from_backend(auth: &AuthState, backend: &BackendState) -> (usize, usize, usize) {
    let s = backend.store.read().expect("backend store read lock");
    for org in s.orgs.values() {
        auth.seed_org(&org.id, &org.name);
    }
    for user in s.users.values() {
        auth.seed_user(user.clone());
    }
    for tr in s.treasuries.values() {
        auth.seed_treasury(&tr.treasury.org_id, &tr.treasury.id);
    }
    for acc in s.accounts.values() {
        auth.seed_account(
            &acc.binding.org_id,
            &acc.binding.treasury_id,
            &acc.binding.id,
        );
    }
    for pol in s.policies.values() {
        auth.seed_policy(&pol.policy.org_id, &pol.policy.treasury_id, &pol.policy.id);
    }
    for del in s.delegations.values() {
        auth.seed_delegation(
            &del.delegation.org_id,
            &del.delegation.treasury_id,
            &del.delegation.id,
            &del.delegation.user_id,
            !del.delegation.revoked,
        );
    }
    for agg in s.intents.values() {
        auth.seed_intent(&agg.intent.org_id, &agg.intent.treasury_id, &agg.intent.id);
    }
    for prep in s.preparations.values() {
        auth.seed_preparation(&prep.org_id, &prep.subject_id, &prep.id);
    }
    (s.orgs.len(), s.users.len(), s.treasuries.len())
}

/// Sends nothing until a database and the webhook secret key are configured.
fn spawn_webhook_sender(auth: &AuthState, backend: &BackendState) {
    if backend.pg.is_none() {
        return;
    }
    let (auth, backend) = (auth.clone(), backend.clone());
    tokio::spawn(async move {
        loop {
            c04::send_due(&c04::PublicNet, &auth, &backend).await;
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
    });
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mode_raw = std::env::var("ORBITRA_MODE").unwrap_or_else(|_| "LOCAL".into());
    let slot_raw = std::env::var("ORBITRA_SLOT").unwrap_or_else(|_| "0".into());
    let container = std::env::var("ORBITRA_CONTAINER").as_deref() == Ok("1");
    let mode = OrbitraMode::parse(&mode_raw)?;
    let bind = local_bind(&mode_raw, &slot_raw, container)?;

    match mode {
        OrbitraMode::Local => {
            let listener = tokio::net::TcpListener::bind(bind).await?;
            let auth = AuthState::from_env();
            let mut backend = BackendState::from_env();
            if let Ok(database_url) = std::env::var("DATABASE_URL") {
                let trimmed = database_url.trim();
                if !trimmed.is_empty() {
                    let admin_url = std::env::var("ORBITRA_DATABASE_ADMIN_URL")
                        .ok()
                        .or_else(|| std::env::var("DATABASE_ADMIN_URL").ok());
                    backend
                        .connect_pg_with_admin(trimmed, admin_url.as_deref())
                        .await
                        .map_err(std::io::Error::other)?;
                    let _ = sync_auth_from_backend(&auth, &backend);
                }
            }
            if std::env::var("ORBITRA_SEED_DEMO").as_deref() == Ok("1") {
                seed_local_demo_state(&backend);
                if let Some(pg) = &backend.pg {
                    pg.sync_from_backend(&backend)
                        .await
                        .map_err(std::io::Error::other)?;
                }
            }
            auth.set_ready(true);
            spawn_webhook_sender(&auth, &backend);
            let app = router_with_backend(auth, Some(backend));
            axum::serve(listener, app).await?;
        }
        OrbitraMode::Testnet => {
            let env = TestnetEnv::from_process();
            let config = load_testnet_config(&env).map_err(std::io::Error::other)?;
            rails::check_testnet_env(&|k| std::env::var(k).ok()).map_err(std::io::Error::other)?;
            let listener = tokio::net::TcpListener::bind(bind).await?;
            let prefixed_digest = if config.spec_digest.starts_with("0x") {
                config.spec_digest.clone()
            } else {
                format!("0x{}", config.spec_digest)
            };
            let auth =
                AuthState::from_testnet_env(prefixed_digest).map_err(std::io::Error::other)?;
            let mut backend = BackendState::from_env();
            backend.config.epoch = config.epoch.clone();
            backend.config.rails.mode = "TESTNET".to_owned();
            backend
                .store
                .write()
                .expect("write")
                .require_usdc_observation = true;
            backend.config.rails.routes_enabled = config.routes_enabled.iter().cloned().collect();
            if let Some(ref url) = config.soroban_rpc_url {
                backend.config.rails.soroban_rpc_url = url.clone();
            }
            if let Some(ref url) = config.sepolia_rpc_url {
                backend.config.rails.sepolia_rpc_url = url.clone();
            }
            if let Some(ref url) = config.iris_base_url {
                backend.config.rails.iris_base_url = url.clone();
            }
            if let Some(ref url) = config.lz_scan_base_url {
                backend.config.rails.lz_scan_base_url = url.clone();
            }
            if let Some(ref url) = config.axelarscan_base_url {
                backend.config.rails.axelarscan_base_url = url.clone();
            }
            let admin_url = std::env::var("ORBITRA_DATABASE_ADMIN_URL")
                .ok()
                .or_else(|| std::env::var("DATABASE_ADMIN_URL").ok());
            let hydrated_rows = backend
                .connect_pg_with_admin(&config.database_url, admin_url.as_deref())
                .await
                .map_err(std::io::Error::other)?;
            let (auth_orgs, auth_users, auth_treasuries) = sync_auth_from_backend(&auth, &backend);
            eprintln!(
                "orbitra-api {} hydrated_rows={} auth_orgs={} auth_users={} auth_treasuries={}",
                config.summary(),
                hydrated_rows,
                auth_orgs,
                auth_users,
                auth_treasuries
            );
            auth.set_ready(true);
            spawn_webhook_sender(&auth, &backend);
            let app = router_with_backend(auth, Some(backend));
            axum::serve(listener, app).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_local_and_testnet_slots_and_rejects_invalid_modes() {
        assert_eq!(local_bind("LOCAL", "8", false).unwrap().port(), 8088);
        assert_eq!(local_bind("TESTNET", "1", false).unwrap().port(), 8081);
        assert_eq!(local_bind("TESTNET", "1", true).unwrap().port(), 8080);
        assert!(local_bind("LOCAL", "9", false).is_err());
        assert!(local_bind("MAINNET", "1", true).is_err());
    }

    #[test]
    fn sync_auth_from_backend_copies_hydrated_orgs_users_and_treasuries() {
        let auth = AuthState::local_default();
        let backend = BackendState::empty();
        let org_id = "b3e2593b-545c-46b5-b208-4b0aacb5fad3";
        let user_id = "443dd68d-7ba1-4799-b82a-dde4b5fdef66";
        let tr_id = "60c03fe9-d356-4b7b-8454-60ce68134a59";
        backend.seed_org(org_id, "R3 Live", "2026-12-20T00:00:00Z");
        backend.seed_user(User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: "GBQP5DB5QMU3WJ46H7RKLTNYE55ARLMT7CZ2DXVPGZYNN5CGTWPIHP3C".to_owned(),
            role: Role::Admin,
            enabled: true,
        });
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "Operations Treasury".to_owned(),
                contract: "CDSJ2VM6UWA6DWE67OTHUX2TD4JILQRO7Q2V2CBGAYLS73JKYKVDUG2A".to_owned(),
                epoch: format!("0x{}", "11".repeat(32)),
                paused: false,
                created_at: "2026-12-20T00:00:00Z".to_owned(),
            },
            vec![user_id.to_owned()],
            vec![],
        );

        let (orgs, users, treasuries) = sync_auth_from_backend(&auth, &backend);
        assert_eq!((orgs, users, treasuries), (1, 1, 1));
        assert!(auth.org_ids().iter().any(|id| id == org_id));
    }

    #[tokio::test]
    async fn testnet_link_account_challenge_allows_external_sep10_and_siwe_and_rejects_purpose_mixup(
    ) {
        use ed25519_dalek::{Signer as _, SigningKey};
        use stellar_strkey::ed25519::PublicKey as StrkeyPublicKey;
        use stellar_xdr::curr::{
            DecoratedSignature, Hash, Limits, ReadXdr, Signature, SignatureHint,
            TransactionEnvelope, TransactionSignaturePayload,
            TransactionSignaturePayloadTaggedTransaction, WriteXdr,
        };

        let server_secret = [0x11u8; 32];
        let admin_secret = [0x22u8; 32];
        let external_secret = [0x33u8; 32];
        let evm_secret = [0x44u8; 32];

        let g_of = |sec: &[u8; 32]| -> String {
            let pk = SigningKey::from_bytes(sec).verifying_key().to_bytes();
            StrkeyPublicKey(pk).to_string()
        };
        let sign_sep10 = |xdr_b64: &str, sec: &[u8; 32]| -> String {
            let limits = Limits::len(16_384);
            let mut env =
                TransactionEnvelope::from_xdr_base64(xdr_b64, limits.clone()).expect("xdr");
            if let TransactionEnvelope::Tx(ref mut v1) = env {
                let net_id = Hash(auth::sha256(
                    identity_r3::STELLAR_TESTNET_PASSPHRASE.as_bytes(),
                ));
                let payload = TransactionSignaturePayload {
                    network_id: net_id,
                    tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(
                        v1.tx.clone(),
                    ),
                };
                let tx_hash = auth::sha256(&payload.to_xdr(limits.clone()).expect("payload xdr"));
                let sk = SigningKey::from_bytes(sec);
                let sig = sk.sign(&tx_hash);
                let pk = sk.verifying_key().to_bytes();
                let mut hint = [0u8; 4];
                hint.copy_from_slice(&pk[28..32]);
                let mut sigs = v1.signatures.to_vec();
                sigs.push(DecoratedSignature {
                    hint: SignatureHint(hint),
                    signature: Signature(sig.to_bytes().to_vec().try_into().expect("sig64")),
                });
                v1.signatures = sigs.try_into().expect("sigs");
            }
            env.to_xdr_base64(limits).expect("signed xdr")
        };

        let admin_wallet = g_of(&admin_secret);
        let external_wallet = g_of(&external_secret);
        let evm_sk = k256::ecdsa::SigningKey::from_bytes((&evm_secret).into()).expect("k256");
        let evm_encoded = evm_sk.verifying_key().to_encoded_point(false);
        let evm_hash = identity_r3::keccak256(&evm_encoded.as_bytes()[1..65]);
        let evm_wallet = format!("0x{}", auth::hex_lower(&evm_hash[12..32]));

        let mut auth_state = AuthState::empty("https://orbitra.example");
        auth_state.mode = orbitra_rail_common::Mode::Testnet;
        auth_state.set_auth_signing_secret_for_test(server_secret);
        auth_state.set_ready(true);

        let backend = BackendState::empty();
        let org_id = "b3e2593b-545c-46b5-b208-4b0aacb5fad3";
        let user_id = "443dd68d-7ba1-4799-b82a-dde4b5fdef66";
        let tr_id = "60c03fe9-d356-4b7b-8454-60ce68134a59";
        backend.seed_org(org_id, "R3 Live", "2026-12-20T00:00:00Z");
        backend.seed_user(User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: admin_wallet.clone(),
            role: Role::Admin,
            enabled: true,
        });
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "Operations Treasury".to_owned(),
                contract: "CDSJ2VM6UWA6DWE67OTHUX2TD4JILQRO7Q2V2CBGAYLS73JKYKVDUG2A".to_owned(),
                epoch: format!("0x{}", "f0".repeat(32)),
                paused: false,
                created_at: "2026-12-20T00:00:00Z".to_owned(),
            },
            vec![user_id.to_owned()],
            vec![user_id.to_owned()],
        );
        let _ = sync_auth_from_backend(&auth_state, &backend);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let app = router_with_backend(auth_state, Some(backend));
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let base = format!("http://{addr}");

        // 1. Login via SEP-10 as org ADMIN
        let login_ch_resp = client
            .post(format!("{base}/api/v1/auth/challenge"))
            .header("origin", "https://orbitra.example")
            .json(&serde_json::json!({
                "orgId": org_id,
                "wallet": admin_wallet,
                "kind": "SEP10"
            }))
            .send()
            .await
            .expect("login challenge");
        assert_eq!(login_ch_resp.status(), 200);
        let login_ch: Challenge = login_ch_resp.json().await.expect("challenge json");
        let login_sig = sign_sep10(&login_ch.payload, &admin_secret);

        let verify_resp = client
            .post(format!("{base}/api/v1/auth/verify"))
            .header("origin", "https://orbitra.example")
            .json(&serde_json::json!({
                "challengeId": login_ch.id,
                "signature": login_sig
            }))
            .send()
            .await
            .expect("login verify");
        assert_eq!(verify_resp.status(), 200);
        let csrf = verify_resp
            .headers()
            .get("x-orbitra-csrf")
            .expect("csrf header")
            .to_str()
            .expect("csrf str")
            .to_owned();
        let set_cookie = verify_resp
            .headers()
            .get("set-cookie")
            .expect("set-cookie header")
            .to_str()
            .expect("cookie str")
            .to_owned();
        let cookie_pair = set_cookie
            .split(';')
            .next()
            .expect("cookie pair")
            .to_owned();

        // 2. Link external Stellar account (not an org member!) via /accounts/challenge + /accounts
        let link_ch_resp = client
            .post(format!(
                "{base}/api/v1/treasuries/{tr_id}/accounts/challenge"
            ))
            .header("origin", "https://orbitra.example")
            .header("cookie", &cookie_pair)
            .header("x-orbitra-csrf", &csrf)
            .header("idempotency-key", "00000000-0000-4000-8000-000000000100")
            .json(&serde_json::json!({
                "orgId": org_id,
                "wallet": external_wallet,
                "kind": "SEP10"
            }))
            .send()
            .await
            .expect("link challenge");
        assert_eq!(link_ch_resp.status(), 200);
        let link_ch: Challenge = link_ch_resp.json().await.expect("link ch json");
        let link_sig = sign_sep10(&link_ch.payload, &external_secret);

        // Reject LINK_ACCOUNT challenge on /auth/verify (purpose separation)
        let misused_login = client
            .post(format!("{base}/api/v1/auth/verify"))
            .header("origin", "https://orbitra.example")
            .json(&serde_json::json!({
                "challengeId": link_ch.id,
                "signature": link_sig
            }))
            .send()
            .await
            .expect("misused login");
        assert_eq!(misused_login.status(), 401);

        let link_resp = client
            .post(format!("{base}/api/v1/treasuries/{tr_id}/accounts"))
            .header("origin", "https://orbitra.example")
            .header("cookie", &cookie_pair)
            .header("x-orbitra-csrf", &csrf)
            .header("idempotency-key", "00000000-0000-4000-8000-000000000101")
            .json(&serde_json::json!({
                "address": external_wallet,
                "network": "stellar:testnet",
                "proof": {
                    "challengeId": link_ch.id,
                    "signature": link_sig
                }
            }))
            .send()
            .await
            .expect("link account");
        assert_eq!(link_resp.status(), 201);

        // 3. Reject LOGIN challenge passed to /accounts (purpose separation)
        let second_login_ch: Challenge = client
            .post(format!("{base}/api/v1/auth/challenge"))
            .header("origin", "https://orbitra.example")
            .json(&serde_json::json!({
                "orgId": org_id,
                "wallet": admin_wallet,
                "kind": "SEP10"
            }))
            .send()
            .await
            .expect("login ch 2")
            .json()
            .await
            .expect("json");
        let second_login_sig = sign_sep10(&second_login_ch.payload, &admin_secret);
        let rejected_mixup = client
            .post(format!("{base}/api/v1/treasuries/{tr_id}/accounts"))
            .header("origin", "https://orbitra.example")
            .header("cookie", &cookie_pair)
            .header("x-orbitra-csrf", &csrf)
            .header("idempotency-key", "00000000-0000-4000-8000-000000000102")
            .json(&serde_json::json!({
                "address": admin_wallet,
                "network": "stellar:testnet",
                "proof": {
                    "challengeId": second_login_ch.id,
                    "signature": second_login_sig
                }
            }))
            .send()
            .await
            .expect("rejected mixup");
        assert_eq!(rejected_mixup.status(), 422);

        // 4. Link Sepolia EOA via /accounts/challenge SIWE
        let siwe_ch_resp = client
            .post(format!(
                "{base}/api/v1/treasuries/{tr_id}/accounts/challenge"
            ))
            .header("origin", "https://orbitra.example")
            .header("cookie", &cookie_pair)
            .header("x-orbitra-csrf", &csrf)
            .header("idempotency-key", "00000000-0000-4000-8000-000000000104")
            .json(&serde_json::json!({
                "orgId": org_id,
                "wallet": evm_wallet,
                "kind": "SIWE"
            }))
            .send()
            .await
            .expect("siwe ch");
        assert_eq!(siwe_ch_resp.status(), 200);
        let siwe_ch: Challenge = siwe_ch_resp.json().await.expect("siwe ch json");
        let msg_bytes = auth::base64_decode(&siwe_ch.payload).expect("b64");
        let digest = identity_r3::eip191_personal_sign_hash(&msg_bytes);
        let (esig, rec_id) = evm_sk.sign_prehash_recoverable(&digest).expect("sign");
        let mut sig65 = [0u8; 65];
        sig65[..64].copy_from_slice(&esig.to_bytes());
        sig65[64] = rec_id.to_byte() + 27;
        let siwe_sig = auth::base64_encode(&sig65);

        let siwe_link_resp = client
            .post(format!("{base}/api/v1/treasuries/{tr_id}/accounts"))
            .header("origin", "https://orbitra.example")
            .header("cookie", &cookie_pair)
            .header("x-orbitra-csrf", &csrf)
            .header("idempotency-key", "00000000-0000-4000-8000-000000000103")
            .json(&serde_json::json!({
                "address": evm_wallet,
                "network": "eip155:11155111",
                "proof": {
                    "challengeId": siwe_ch.id,
                    "signature": siwe_sig
                }
            }))
            .send()
            .await
            .expect("siwe link");
        assert_eq!(siwe_link_resp.status(), 201);
    }
}

#[cfg(test)]
mod testnet_mode_tests {
    use super::*;

    fn valid_epoch() -> String {
        format!("0x{}", "a".repeat(64))
    }

    fn valid_digest() -> String {
        "0123456789abcdef".repeat(4)
    }

    fn base_manifest_json() -> String {
        serde_json::json!({
            "mode": "TESTNET",
            "revision": "R2.1",
            "epoch": valid_epoch(),
            "specDigest": valid_digest(),
            "routesEnabled": []
        })
        .to_string()
    }

    fn base_env() -> TestnetEnv {
        TestnetEnv {
            manifest_path: Some("/tmp/unused.json".to_owned()),
            database_url: Some("postgres://orbitra:secret@127.0.0.1:5432/orbitra".to_owned()),
            seed_demo: None,
            soroban_rpc_url: Some("https://soroban-testnet.stellar.org".to_owned()),
            sepolia_rpc_url: Some("https://rpc.sepolia.org".to_owned()),
        }
    }

    #[test]
    fn orbitra_mode_accepts_local_and_testnet_and_rejects_others() {
        assert_eq!(OrbitraMode::parse("LOCAL"), Ok(OrbitraMode::Local));
        assert_eq!(OrbitraMode::parse("TESTNET"), Ok(OrbitraMode::Testnet));
        assert!(OrbitraMode::parse("MAINNET").is_err());
        assert!(OrbitraMode::parse("").is_err());
    }

    #[test]
    fn testnet_manifest_accepts_valid_schema_and_runtime_override() {
        let cfg = validate_testnet_manifest(&base_manifest_json(), &base_env())
            .expect("valid manifest should load");
        assert_eq!(cfg.revision, "R2.1");
        assert!(cfg.routes_enabled.is_empty());
        assert_eq!(
            cfg.soroban_rpc_url.as_deref(),
            Some("https://soroban-testnet.stellar.org")
        );

        let unlocked = serde_json::json!({
            "mode": "TESTNET",
            "revision": "R2.1",
            "epoch": valid_epoch(),
            "specDigest": valid_digest(),
            "routesEnabled": ["cctp", "layerzero", "axelar"],
            "runtime": {
                "sorobanRpcUrl": "https://manifest-soroban.example.org",
                "sepoliaRpcUrl": "https://manifest-sepolia.example.org",
                "irisBaseUrl": "https://iris-api-sandbox.circle.com"
            }
        })
        .to_string();
        let mut env = base_env();
        env.database_url = Some("postgresql://orbitra@db.internal:5432/testnet".to_owned());
        let cfg = validate_testnet_manifest(&unlocked, &env).expect("unlocked testnet valid");
        assert_eq!(cfg.routes_enabled, vec!["cctp", "layerzero", "axelar"]);
        assert_eq!(
            cfg.soroban_rpc_url.as_deref(),
            Some("https://soroban-testnet.stellar.org")
        );
        assert_eq!(
            cfg.iris_base_url.as_deref(),
            Some("https://iris-api-sandbox.circle.com")
        );
    }

    #[test]
    fn testnet_fails_closed_on_seed_demo_and_database_url() {
        let mut env = base_env();
        env.seed_demo = Some("1".to_owned());
        assert!(validate_testnet_manifest(&base_manifest_json(), &env).is_err());

        let mut env = base_env();
        env.database_url = None;
        assert!(validate_testnet_manifest(&base_manifest_json(), &env).is_err());

        let mut env = base_env();
        env.database_url = Some("sqlite:///tmp/local.db".to_owned());
        assert!(validate_testnet_manifest(&base_manifest_json(), &env).is_err());
    }

    #[test]
    fn testnet_fails_closed_on_invalid_manifest_fields() {
        let env = base_env();

        let bad_mode = serde_json::json!({
            "mode": "LOCAL",
            "revision": "R2.1",
            "epoch": valid_epoch(),
            "specDigest": valid_digest(),
            "routesEnabled": []
        })
        .to_string();
        assert!(validate_testnet_manifest(&bad_mode, &env).is_err());

        let bad_revision = serde_json::json!({
            "mode": "TESTNET",
            "revision": "R2.0",
            "epoch": valid_epoch(),
            "specDigest": valid_digest(),
            "routesEnabled": []
        })
        .to_string();
        assert!(validate_testnet_manifest(&bad_revision, &env).is_err());

        let upper_epoch = serde_json::json!({
            "mode": "TESTNET",
            "revision": "R2.1",
            "epoch": format!("0x{}", "A".repeat(64)),
            "specDigest": valid_digest(),
            "routesEnabled": []
        })
        .to_string();
        assert!(validate_testnet_manifest(&upper_epoch, &env).is_err());

        let prefixed_digest = serde_json::json!({
            "mode": "TESTNET",
            "revision": "R2.1",
            "epoch": valid_epoch(),
            "specDigest": format!("0x{}", valid_digest()),
            "routesEnabled": []
        })
        .to_string();
        assert!(validate_testnet_manifest(&prefixed_digest, &env).is_err());

        let extra_field = serde_json::json!({
            "mode": "TESTNET",
            "revision": "R2.1",
            "epoch": valid_epoch(),
            "specDigest": valid_digest(),
            "routesEnabled": [],
            "unexpected": true
        })
        .to_string();
        assert!(validate_testnet_manifest(&extra_field, &env).is_err());

        let routes_without_rpcs = serde_json::json!({
            "mode": "TESTNET",
            "revision": "R2.1",
            "epoch": valid_epoch(),
            "specDigest": valid_digest(),
            "routesEnabled": ["cctp"]
        })
        .to_string();
        let mut missing_rpc_env = base_env();
        missing_rpc_env.soroban_rpc_url = None;
        assert!(validate_testnet_manifest(&routes_without_rpcs, &missing_rpc_env).is_err());
    }

    #[test]
    fn load_testnet_config_reads_manifest_file_and_fails_on_missing_path() {
        let mut env = base_env();
        env.manifest_path = None;
        assert!(load_testnet_config(&env).is_err());

        let path = std::env::temp_dir().join(format!(
            "orbitra-testnet-manifest-{}.json",
            std::process::id()
        ));
        std::fs::write(&path, base_manifest_json()).expect("write temp manifest");
        env.manifest_path = Some(path.to_string_lossy().into_owned());
        let loaded = load_testnet_config(&env);
        let _ = std::fs::remove_file(&path);
        assert!(loaded.is_ok());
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

#[cfg(test)]
#[path = "../../../tests/e06/E06-D.rs"]
mod e06_d_tests;

#[cfg(test)]
#[path = "../../../tests/e06/B07.rs"]
mod b07_tests;

#[cfg(test)]
#[path = "../../../tests/e06/B03.rs"]
mod b03_tests;

#[cfg(test)]
#[path = "../../../tests/e06/B08.rs"]
mod e06_b08_tests;

#[cfg(test)]
#[path = "../../../tests/e06/C04.rs"]
mod e06_c04_tests;

#[cfg(test)]
#[path = "../../../tests/e06/B09.rs"]
mod e06_b09_tests;

#[cfg(test)]
#[path = "../../../tests/e06/C06.rs"]
mod e06_c06_tests;

#[cfg(test)]
#[path = "../../../tests/e06/C01.rs"]
mod e06_c01_tests;

#[cfg(test)]
#[path = "../../../tests/e06/C02.rs"]
mod e06_c02_tests;

#[cfg(test)]
#[path = "../../../tests/e06/C05.rs"]
mod e06_c05_tests;

#[cfg(test)]
#[path = "../../../tests/e06/B04.rs"]
mod e06_b04_tests;

#[cfg(test)]
#[path = "../../../tests/e06/C03.rs"]
mod e06_c03_tests;

#[cfg(test)]
#[path = "../../../tests/e06/REVfix.rs"]
mod e06_revfix_tests;

#[cfg(test)]
#[path = "../../../tests/e06/INC.rs"]
mod e06_inc_tests;
