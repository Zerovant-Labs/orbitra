//! B04-service: mandated orders (AGT-02/03/05/06/08/12/13). A mandate only narrows what an agent may
//! dispatch; no row here grants spending authority. A hold is released only while it was never passed to
//! dispatch preparation. Fail closed: unknown intent, asset, network or signature is refused.

use crate::auth::{
    format_utc_rfc3339, is_valid_hash, is_valid_uuid_v4, json_cached_response, role_permits,
    ApiError, Permission,
};
use crate::b07::{backend, begin, db, lock_treasury, org_tx, Tx, Write};
use crate::treasury::{
    api_error, auth_read_fresh, check_treasury_exists, parse_canonical_amount, parse_hex32,
    parse_rfc3339_utc_seconds, AppState, BackendState,
};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use ed25519_dalek::{Signature, VerifyingKey};
use orbitra_agent::{allowance, defense, scope};
use orbitra_rail_common::{Action, ErrorCode, NetworkId, Phase, Role, RouteId, Status};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    let p = |s: &str| format!("/api/v1/treasuries/{{treasuryId}}{s}");
    Router::new()
        .route(&p("/departments"), post(create_department))
        .route(&p("/departments/{departmentId}"), get(get_department))
        .route(&p("/departments/{departmentId}/holds"), post(human_hold))
        .route(&p("/mandates"), post(create_mandate))
        .route(&p("/mandates/{mandateId}/revoke"), post(revoke_mandate))
        .route(&p("/mandates/{mandateId}/allowance"), get(get_allowance))
        .route(&p("/mandates/{mandateId}/orders"), post(place_order))
        .route(
            &p("/mandates/{mandateId}/machine-orders"),
            post(machine_order),
        )
        .route(&p("/mandates/{mandateId}/defense"), post(defend))
        .route(&p("/mandate-orders/{orderId}/decision"), post(decide))
        .route(&p("/mandate-orders/{orderId}/release"), post(release))
}

fn deny(code: &str, msg: &str, t: &str) -> ApiError {
    api_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::PolicyDenied,
        &format!("{code}: {msg}"),
        "Check the mandate, its allowance and the order.",
        t.to_owned(),
    )
}

fn conflict(code: &str, msg: &str, t: &str) -> ApiError {
    api_error(
        StatusCode::CONFLICT,
        ErrorCode::StateConflict,
        &format!("{code}: {msg}"),
        "Read the order before retrying.",
        t.to_owned(),
    )
}

fn atoms(raw: &str, t: &str) -> Result<u128, ApiError> {
    parse_canonical_amount(raw)
        .ok()
        .filter(|a| *a > 0)
        .ok_or_else(|| ApiError::invalid_amount(t))
}

fn secs(now: u64) -> i64 {
    i64::try_from(now).unwrap_or(i64::MAX)
}

fn epoch_secs(raw: &str, t: &str) -> Result<i64, ApiError> {
    parse_rfc3339_utc_seconds(raw)
        .map(secs)
        .map_err(|_| ApiError::invalid_request(t))
}

fn require_uuid(id: &str, t: &str) -> Result<(), ApiError> {
    if is_valid_uuid_v4(id) {
        Ok(())
    } else {
        Err(ApiError::not_found(t))
    }
}

/// Strict ed25519 check of `msg` against a `0x` key and a 128-hex-digit signature.
fn verify_sig(key: &str, msg: &str, sig: &str, t: &str) -> Result<(), ApiError> {
    let bad = || deny("BAD_SIGNATURE", "The message is unsigned or forged.", t);
    if sig.len() != 128 || !sig.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let mut raw = [0u8; 64];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = u8::from_str_radix(&sig[2 * i..2 * i + 2], 16).map_err(|_| bad())?;
    }
    parse_hex32(key)
        .and_then(|k| VerifyingKey::from_bytes(&k).ok())
        .ok_or_else(bad)?
        .verify_strict(msg.as_bytes(), &Signature::from_bytes(&raw))
        .map_err(|_| bad())
}

// ---- intent facts, always read from the server's own records -----------------------------------

struct Facts {
    treasury: String,
    proposer: String,
    digest: String,
    route: RouteId,
    asset: String,
    recipient: String,
    action: Action,
    networks: [NetworkId; 2],
    /// Quoted gross plus the larger of fee and fee ceiling, in source-asset atoms.
    total: u128,
    /// Not yet authorized for dispatch: no preparation and nothing on chain.
    open: bool,
}

fn dispatch_prepared(s: &crate::treasury::BackendStore, intent: &str) -> bool {
    !crate::b08::voided(s, intent)
        && s.preparations
            .values()
            .any(|p| p.subject_id == intent && p.phase == Phase::Dispatch)
}

fn facts(b: &BackendState, org: &str, intent: &str, t: &str) -> Result<Facts, ApiError> {
    let s = b.store.read().expect("backend read lock");
    let agg = s
        .intents
        .get(intent)
        .filter(|a| a.intent.org_id == org)
        .ok_or_else(|| ApiError::not_found(t))?;
    let q = s
        .quotes
        .get(&agg.intent.quote_id)
        .ok_or_else(|| ApiError::dependency_unavailable(t))?;
    let dest = q.quote.destination_asset.split('/').next().unwrap_or("");
    let dest: NetworkId =
        serde_json::from_value(json!(dest)).map_err(|_| ApiError::dependency_unavailable(t))?;
    // From the stored quote: the bound projection of the fee differs after a reload.
    let amount = |raw: &str| parse_canonical_amount(raw).map_err(|_| ApiError::invalid_amount(t));
    let total = amount(&q.quote.gross)?
        .checked_add(amount(&q.quote.fee)?.max(amount(&q.quote.fee_cap)?))
        .ok_or_else(|| ApiError::invalid_amount(t))?;
    Ok(Facts {
        treasury: agg.intent.treasury_id.clone(),
        proposer: agg.intent.proposer_id.clone(),
        digest: agg.intent.digest.clone(),
        route: q.quote.route.clone(),
        asset: q.quote.asset.clone(),
        recipient: q.quote.beneficiary.clone(),
        action: q.quote.action.clone(),
        networks: [q.account_network.clone(), dest],
        total,
        open: !dispatch_prepared(&s, intent)
            && agg.chain_txs.is_empty()
            && matches!(
                agg.intent.status,
                Status::Draft | Status::AwaitingApproval | Status::Authorized | Status::Reserved
            ),
    })
}

fn route_name(r: &RouteId) -> String {
    json!(r).as_str().unwrap_or_default().to_owned()
}

// ---- stored rows --------------------------------------------------------------------------------

struct Mandate {
    id: String,
    agent: String,
    revision: i32,
    asset: String,
    cap: String,
    window: u64,
    expires_at: i64,
    merchants: Vec<Merchant>,
    networks: Vec<NetworkId>,
    actions: Vec<Action>,
    department: Option<String>,
    decision_key: String,
    /// (key, epoch, destination)
    machine: Option<(String, i64, String)>,
    defense: Option<Defense>,
    created_at: i64,
    revoked: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Merchant {
    alias: String,
    recipient: String,
    verified: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Defense {
    route: RouteId,
    trigger: String,
    ttl_secs: u64,
}

async fn load_mandate(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    id: &str,
    t: &str,
) -> Result<Mandate, ApiError> {
    require_uuid(id, t)?;
    let r = sqlx::query(
        "SELECT agent_user_id::text AS agent, revision, asset, cap_atomic, window_secs, expires_at, \
                merchants::text AS merchants, networks::text AS networks, actions::text AS actions, \
                department_id::text AS department, decision_key, machine_key, machine_epoch, \
                machine_destination, defense::text AS defense, created_at, revoked_at \
         FROM orb_mandate WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid",
    )
    .bind(org)
    .bind(treasury)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db(t))?
    .ok_or_else(|| ApiError::not_found(t))?;
    let bad = |_| ApiError::dependency_unavailable(t);
    Ok(Mandate {
        id: id.to_owned(),
        agent: r.get("agent"),
        revision: r.get("revision"),
        asset: r.get("asset"),
        cap: r.get("cap_atomic"),
        window: u64::try_from(r.get::<i64, _>("window_secs")).unwrap_or(0),
        expires_at: r.get("expires_at"),
        merchants: serde_json::from_str(r.get("merchants")).map_err(bad)?,
        networks: serde_json::from_str(r.get("networks")).map_err(bad)?,
        actions: serde_json::from_str(r.get("actions")).map_err(bad)?,
        department: r.get("department"),
        decision_key: r.get("decision_key"),
        machine: r
            .get::<Option<String>, _>("machine_key")
            .map(|k| (k, r.get("machine_epoch"), r.get("machine_destination"))),
        defense: r
            .get::<Option<String>, _>("defense")
            .map(|d| serde_json::from_str(&d).map_err(bad))
            .transpose()?,
        created_at: r.get("created_at"),
        revoked: r.get::<Option<i64>, _>("revoked_at").is_some(),
    })
}

fn live(m: &Mandate, now: u64, t: &str) -> Result<(), ApiError> {
    if m.revoked {
        return Err(deny("MANDATE_REVOKED", "The mandate is revoked.", t));
    }
    if secs(now) >= m.expires_at {
        return Err(deny("MANDATE_EXPIRED", "The mandate has expired.", t));
    }
    Ok(())
}

/// Rolling window view. A live hold always counts. A dispatched one counts until the intent is proven
/// COMPLETED, and only then ages out of the window. An expired hold that never reached dispatch cannot
/// spend any more, so it frees room.
async fn mandate_view(
    tx: &mut Tx,
    b: &BackendState,
    org: &str,
    m: &Mandate,
    now: u64,
    t: &str,
) -> Result<allowance::AllowanceView, ApiError> {
    let rows = sqlx::query(
        "SELECT amount_atomic, state, intent_id, expires_at, dispatched_at, created_at \
         FROM orb_mandate_order WHERE org_id = $1::uuid AND mandate_id = $2::uuid",
    )
    .bind(org)
    .bind(&m.id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db(t))?;
    let entries: Vec<allowance::Entry> = {
        let s = b.store.read().expect("backend read lock");
        rows.iter()
            .map(|r| {
                let state: String = r.get("state");
                let completed = r
                    .get::<Option<String>, _>("intent_id")
                    .and_then(|i| s.intents.get(&i))
                    .is_some_and(|a| a.intent.status == Status::Completed);
                let expired = r
                    .get::<Option<i64>, _>("expires_at")
                    .is_some_and(|e| secs(now) >= e);
                let at: i64 = r
                    .get::<Option<i64>, _>("dispatched_at")
                    .unwrap_or_else(|| r.get("created_at"));
                allowance::Entry {
                    amount: r.get("amount_atomic"),
                    at_secs: u64::try_from(at).unwrap_or(0),
                    state: match state.as_str() {
                        "RELEASED" => allowance::HoldState::Released,
                        "HELD" if expired => allowance::HoldState::Released,
                        "DISPATCHING" if completed => allowance::HoldState::Committed,
                        _ => allowance::HoldState::UnresolvedDispatch,
                    },
                }
            })
            .collect()
    };
    allowance::view(&m.cap, m.window, now, &entries)
        .map_err(|_| ApiError::dependency_unavailable(t))
}

/// (asset, limit, consumed), shared by human holds and agent orders.
/// shortcut: the budget is a lifetime pool; add a period when departments need one.
async fn department(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    id: &str,
    now: u64,
    t: &str,
) -> Result<(String, u128, u128), ApiError> {
    require_uuid(id, t)?;
    let d = sqlx::query(
        "SELECT asset, limit_atomic FROM orb_department_budget \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid",
    )
    .bind(org)
    .bind(treasury)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db(t))?
    .ok_or_else(|| ApiError::not_found(t))?;
    let amounts: Vec<String> = sqlx::query_scalar(
        "SELECT amount_atomic FROM orb_mandate_order WHERE org_id = $1::uuid AND department_id = $2::uuid \
         AND state <> 'RELEASED' AND NOT (state = 'HELD' AND expires_at IS NOT NULL AND expires_at <= $3)",
    )
    .bind(org)
    .bind(id)
    .bind(secs(now))
    .fetch_all(&mut **tx)
    .await
    .map_err(db(t))?;
    let mut used = 0u128;
    for a in amounts {
        used = used
            .checked_add(atoms(&a, t)?)
            .ok_or_else(|| ApiError::invalid_amount(t))?;
    }
    let limit = atoms(d.get("limit_atomic"), t)?;
    Ok((d.get("asset"), limit, used))
}

async fn digest_free(tx: &mut Tx, org: &str, digest: &str, t: &str) -> Result<(), ApiError> {
    let used: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM orb_mandate_order WHERE org_id = $1::uuid AND order_digest = $2)",
    )
    .bind(org)
    .bind(digest)
    .fetch_one(&mut **tx)
    .await
    .map_err(db(t))?;
    if used {
        return Err(conflict(
            "ORDER_CONSUMED",
            "This order digest was already used.",
            t,
        ));
    }
    Ok(())
}

fn done(
    w: Write,
    state: &AppState,
    status: StatusCode,
    kind: &str,
    object: &str,
    mut body: Value,
    t: &str,
) -> Result<Response, ApiError> {
    body["grantsAuthority"] = json!(false);
    w.finish(state, status, kind, object, body, t)
}

macro_rules! start {
    ($state:expr, $treasury:expr, $req:expr, $perm:expr, $op:expr, $t:expr) => {
        match begin(&$state, &$treasury, $req, $perm, $op, $t).await? {
            Ok(v) => v,
            Err(replay) => return Ok(replay),
        }
    };
}

// ---- departments --------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewDepartment {
    name: String,
    asset: String,
    limit: String,
}

async fn create_department(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body): (Write, NewDepartment) = start!(
        state,
        treasury,
        req,
        Permission::Admin,
        "createDepartment",
        t
    );
    atoms(&body.limit, t)?;
    if body.name.is_empty()
        || body.name.len() > 64
        || body.asset.is_empty()
        || body.asset.len() > 150
    {
        return Err(ApiError::invalid_request(t));
    }
    let id = state.auth.new_uuid();
    let mut tx = org_tx(backend(&state, t)?, &w.org, t).await?;
    sqlx::query(
        "INSERT INTO orb_department_budget (id, org_id, treasury_id, name, asset, limit_atomic, created_by, created_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7::uuid, $8)",
    )
    .bind(&id)
    .bind(&w.org)
    .bind(&treasury)
    .bind(&body.name)
    .bind(&body.asset)
    .bind(&body.limit)
    .bind(&w.user)
    .bind(secs(w.now))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"departmentId": id});
    done(
        w,
        &state,
        StatusCode::CREATED,
        "department.created",
        &id,
        out,
        t,
    )
}

/// Session for a read: any member of the organization.
async fn reader(
    state: &AppState,
    treasury: &str,
    headers: &HeaderMap,
    t: &str,
) -> Result<(String, String, Role), ApiError> {
    let b = backend(state, t)?;
    let s = auth_read_fresh(&state.auth, b, headers, Permission::Member, false, t).await?;
    check_treasury_exists(b, &s.user.org_id, treasury, t)?;
    Ok((s.user.org_id, s.user.id, s.user.role))
}

async fn get_department(
    State(state): State<AppState>,
    Path((treasury, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (org, _, role) = reader(&state, &treasury, &headers, t).await?;
    if !role_permits(&role, Permission::HumanRead) {
        return Err(ApiError::forbidden(t));
    }
    let mut tx = org_tx(backend(&state, t)?, &org, t).await?;
    let (asset, limit, used) =
        department(&mut tx, &org, &treasury, &id, state.auth.now_secs(), t).await?;
    let out = json!({"departmentId": id, "asset": asset, "limit": limit.to_string(),
        "consumed": used.to_string(), "remaining": limit.saturating_sub(used).to_string()});
    Ok(json_cached_response(StatusCode::OK, out.to_string()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HumanHold {
    reference: String,
    amount: String,
}

async fn human_hold(
    State(state): State<AppState>,
    Path((treasury, dept)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body): (Write, HumanHold) = start!(
        state,
        treasury,
        req,
        Permission::HumanWrite,
        "holdDepartmentBudget",
        t
    );
    let amount = atoms(&body.amount, t)?;
    if !is_valid_hash(&body.reference) {
        return Err(ApiError::invalid_request(t));
    }
    let id = state.auth.new_uuid();
    let mut tx = org_tx(backend(&state, t)?, &w.org, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let (_, limit, used) = department(&mut tx, &w.org, &treasury, &dept, w.now, t).await?;
    if amount > limit.saturating_sub(used) {
        return Err(deny(
            "DEPARTMENT_BUDGET",
            "The department budget is exhausted.",
            t,
        ));
    }
    digest_free(&mut tx, &w.org, &body.reference, t).await?;
    sqlx::query(
        "INSERT INTO orb_mandate_order (id, org_id, treasury_id, department_id, order_digest, amount_atomic, \
         max_total_debit, created_by, created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $6, $7::uuid, $8)",
    )
    .bind(&id)
    .bind(&w.org)
    .bind(&treasury)
    .bind(&dept)
    .bind(&body.reference)
    .bind(&body.amount)
    .bind(&w.user)
    .bind(secs(w.now))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"orderId": id, "state": "HELD"});
    done(
        w,
        &state,
        StatusCode::CREATED,
        "department.held",
        &id,
        out,
        t,
    )
}

// ---- mandates -----------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Machine {
    key: String,
    epoch: i64,
    destination: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewMandate {
    agent_user_id: String,
    asset: String,
    cap: String,
    window_secs: i64,
    expires_at: String,
    merchants: Vec<Merchant>,
    networks: Vec<NetworkId>,
    actions: Vec<Action>,
    department_id: Option<String>,
    decision_key: String,
    machine: Option<Machine>,
    defense: Option<Defense>,
}

/// Human admin only, so an agent can never create or widen its own mandate.
async fn create_mandate(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body): (Write, NewMandate) =
        start!(state, treasury, req, Permission::Admin, "createMandate", t);
    atoms(&body.cap, t)?;
    let expires = epoch_secs(&body.expires_at, t)?;
    if body.window_secs <= 0
        || expires <= secs(w.now)
        || body.asset.is_empty()
        || body.asset.len() > 150
        || parse_hex32(&body.decision_key).is_none()
        || body
            .machine
            .as_ref()
            .is_some_and(|m| parse_hex32(&m.key).is_none() || m.destination.is_empty())
    {
        return Err(ApiError::invalid_request(t));
    }
    let json_text = |v: serde_json::Result<String>| v.map_err(|_| ApiError::invalid_request(t));
    let merchants = json_text(serde_json::to_string(&body.merchants))?;
    let networks = json_text(serde_json::to_string(&body.networks))?;
    let actions = json_text(serde_json::to_string(&body.actions))?;
    let defense = body
        .defense
        .as_ref()
        .map(|d| json_text(serde_json::to_string(d)))
        .transpose()?;
    let b = backend(&state, t)?;
    let is_agent = {
        let s = b.store.read().expect("backend read lock");
        s.users
            .get(&body.agent_user_id)
            .is_some_and(|u| u.org_id == w.org && u.role == Role::Agent && u.enabled)
    };
    if !is_agent {
        return Err(deny(
            "NOT_AN_AGENT",
            "A mandate is issued to an agent user.",
            t,
        ));
    }
    let id = state.auth.new_uuid();
    let mut tx = org_tx(b, &w.org, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    if let Some(d) = &body.department_id {
        let (asset, ..) = department(&mut tx, &w.org, &treasury, d, w.now, t).await?;
        if asset != body.asset {
            return Err(deny(
                "ASSET_MISMATCH",
                "The department budget uses another asset.",
                t,
            ));
        }
    }
    let revision: i32 = sqlx::query_scalar(
        "SELECT COALESCE(max(revision), 0) + 1 FROM orb_mandate \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND agent_user_id = $3::uuid",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&body.agent_user_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db(t))?;
    sqlx::query(
        "INSERT INTO orb_mandate (id, org_id, treasury_id, agent_user_id, revision, asset, cap_atomic, window_secs, \
         expires_at, merchants, networks, actions, department_id, decision_key, machine_key, machine_epoch, \
         machine_destination, defense, created_by, created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, \
         $6, $7, $8, $9, $10::jsonb, $11::jsonb, $12::jsonb, $13::uuid, $14, $15, $16, $17, $18::jsonb, $19::uuid, $20)",
    )
    .bind(&id)
    .bind(&w.org)
    .bind(&treasury)
    .bind(&body.agent_user_id)
    .bind(revision)
    .bind(&body.asset)
    .bind(&body.cap)
    .bind(body.window_secs)
    .bind(expires)
    .bind(merchants)
    .bind(networks)
    .bind(actions)
    .bind(&body.department_id)
    .bind(&body.decision_key)
    .bind(body.machine.as_ref().map(|m| &m.key))
    .bind(body.machine.as_ref().map(|m| m.epoch))
    .bind(body.machine.as_ref().map(|m| &m.destination))
    .bind(defense)
    .bind(&w.user)
    .bind(secs(w.now))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"mandateId": id, "revision": revision});
    done(
        w,
        &state,
        StatusCode::CREATED,
        "mandate.created",
        &id,
        out,
        t,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

/// Holds stay: revoking stops new orders and dispatch, it does not free anything.
async fn revoke_mandate(
    State(state): State<AppState>,
    Path((treasury, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, _): (Write, Empty) =
        start!(state, treasury, req, Permission::Admin, "revokeMandate", t);
    let mut tx = org_tx(backend(&state, t)?, &w.org, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    load_mandate(&mut tx, &w.org, &treasury, &id, t).await?;
    sqlx::query(
        "UPDATE orb_mandate SET revoked_at = COALESCE(revoked_at, $3) WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(&w.org)
    .bind(&id)
    .bind(secs(w.now))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"mandateId": id, "revoked": true});
    done(w, &state, StatusCode::OK, "mandate.revoked", &id, out, t)
}

async fn get_allowance(
    State(state): State<AppState>,
    Path((treasury, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (org, user, role) = reader(&state, &treasury, &headers, t).await?;
    let b = backend(&state, t)?;
    let mut tx = org_tx(b, &org, t).await?;
    let m = load_mandate(&mut tx, &org, &treasury, &id, t).await?;
    if m.agent != user && !role_permits(&role, Permission::HumanRead) {
        return Err(ApiError::forbidden(t));
    }
    let v = mandate_view(&mut tx, b, &org, &m, state.auth.now_secs(), t).await?;
    let out = json!({"mandateId": id, "revision": m.revision, "revoked": m.revoked,
        "expiresAt": format_utc_rfc3339(u64::try_from(m.expires_at).unwrap_or(0)),
        "cap": v.cap.to_string(), "consumed": v.consumed.to_string(),
        "remaining": v.remaining.to_string(), "grantsAuthority": false});
    Ok(json_cached_response(StatusCode::OK, out.to_string()))
}

// ---- orders -------------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Order {
    intent_id: String,
    merchant_alias: String,
    max_total_debit: String,
    expires_at: String,
}

/// Bind one intent to the mandate and hold its total debit. Every spend field comes from the stored
/// intent; the caller only names it and sets the ceiling and expiry.
async fn place(
    state: &AppState,
    tx: &mut Tx,
    w: &Write,
    m: &Mandate,
    o: &Order,
    t: &str,
) -> Result<(String, Facts), ApiError> {
    let b = backend(state, t)?;
    live(m, w.now, t)?;
    let f = facts(b, &w.org, &o.intent_id, t)?;
    if f.treasury != w.treasury {
        return Err(ApiError::not_found(t));
    }
    if f.proposer != m.agent {
        return Err(deny(
            "WRONG_ACTOR",
            "The intent was proposed by someone else.",
            t,
        ));
    }
    if !f.open {
        return Err(conflict(
            "INTENT_NOT_OPEN",
            "The intent is already past authorization.",
            t,
        ));
    }
    let expires = epoch_secs(&o.expires_at, t)?;
    if expires <= secs(w.now) || expires > m.expires_at {
        return Err(deny(
            "BAD_EXPIRY",
            "The order expiry is past or outlives the mandate.",
            t,
        ));
    }
    let rules = scope::Mandate {
        merchants: m
            .merchants
            .iter()
            .map(|x| scope::Merchant {
                alias: x.alias.clone(),
                recipient: x.recipient.clone(),
                verified: x.verified,
            })
            .collect(),
        assets: vec![m.asset.clone()],
        networks: m.networks.clone(),
        actions: m.actions.clone(),
    };
    // Both ends of the route must be allowlisted.
    for network in &f.networks {
        let spend = scope::Spend {
            merchant_alias: o.merchant_alias.clone(),
            recipient: f.recipient.clone(),
            asset: f.asset.clone(),
            network: network.clone(),
            action: f.action.clone(),
            grant_asset: m.asset.clone(),
        };
        scope::check(&rules, &spend).map_err(|e| deny("OUT_OF_SCOPE", &e.message, t))?;
    }
    if f.total > atoms(&o.max_total_debit, t)? {
        return Err(deny(
            "DEBIT_CEILING",
            "Total debit exceeds the order ceiling.",
            t,
        ));
    }
    digest_free(tx, &w.org, &f.digest, t).await?;
    let amount = f.total.to_string();
    let view = mandate_view(tx, b, &w.org, m, w.now, t).await?;
    allowance::enforce(&view, &amount).map_err(|e| deny("ALLOWANCE", &e.message, t))?;
    if let Some(d) = &m.department {
        let (_, limit, used) = department(tx, &w.org, &w.treasury, d, w.now, t).await?;
        if f.total > limit.saturating_sub(used) {
            return Err(deny(
                "DEPARTMENT_BUDGET",
                "The department budget is exhausted.",
                t,
            ));
        }
    }
    let id = state.auth.new_uuid();
    sqlx::query(
        "INSERT INTO orb_mandate_order (id, org_id, treasury_id, mandate_id, department_id, intent_id, order_digest, \
         amount_atomic, max_total_debit, expires_at, created_by, created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, \
         $4::uuid, $5::uuid, $6, $7, $8, $9, $10, $11::uuid, $12)",
    )
    .bind(&id)
    .bind(&w.org)
    .bind(&w.treasury)
    .bind(&m.id)
    .bind(&m.department)
    .bind(&o.intent_id)
    .bind(&f.digest)
    .bind(&amount)
    .bind(&o.max_total_debit)
    .bind(expires)
    .bind(&w.user)
    .bind(secs(w.now))
    .execute(&mut **tx)
    .await
    .map_err(db(t))?;
    Ok((id, f))
}

/// An agent acts only under its own mandate; admins and operators may act for it.
fn own(w: &Write, agent: Option<&str>, t: &str) -> Result<(), ApiError> {
    if w.ctx.session.user.role == Role::Agent && agent != Some(w.user.as_str()) {
        return Err(ApiError::forbidden(t));
    }
    Ok(())
}

async fn place_order(
    State(state): State<AppState>,
    Path((treasury, mandate)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body): (Write, Order) = start!(
        state,
        treasury,
        req,
        Permission::Proposer,
        "placeMandateOrder",
        t
    );
    let mut tx = org_tx(backend(&state, t)?, &w.org, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let m = load_mandate(&mut tx, &w.org, &treasury, &mandate, t).await?;
    own(&w, Some(&m.agent), t)?;
    if m.machine.is_some() {
        return Err(deny(
            "MACHINE_ONLY",
            "This mandate takes signed machine orders only.",
            t,
        ));
    }
    let (id, f) = place(&state, &mut tx, &w, &m, &body, t).await?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"orderId": id, "state": "HELD", "intentDigest": f.digest,
        "amount": f.total.to_string()});
    done(
        w,
        &state,
        StatusCode::CREATED,
        "mandate.order.held",
        &id,
        out,
        t,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MachineOrder {
    epoch: i64,
    seq: i64,
    destination: String,
    signature: String,
    order: Order,
}

/// AGT-13: signed epoch, strict next sequence, fixed destination. An exact duplicate returns the order
/// it created.
async fn machine_order(
    State(state): State<AppState>,
    Path((treasury, mandate)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body): (Write, MachineOrder) = start!(
        state,
        treasury,
        req,
        Permission::Proposer,
        "placeMachineOrder",
        t
    );
    let mut tx = org_tx(backend(&state, t)?, &w.org, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let m = load_mandate(&mut tx, &w.org, &treasury, &mandate, t).await?;
    own(&w, Some(&m.agent), t)?;
    let (key, epoch, destination) = m
        .machine
        .clone()
        .ok_or_else(|| deny("NOT_MACHINE", "This mandate has no machine signer.", t))?;
    let o = &body.order;
    let terms = format!(
        "ORBITRA/MANDATE_SEQ/1\n{mandate}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        body.epoch,
        body.seq,
        body.destination,
        o.intent_id,
        o.merchant_alias,
        o.max_total_debit,
        o.expires_at
    );
    verify_sig(&key, &terms, &body.signature, t)?;
    if body.epoch != epoch {
        return Err(deny("OLD_EPOCH", "The message epoch is not current.", t));
    }
    if body.destination != destination {
        return Err(deny("DESTINATION_CHANGED", "The destination changed.", t));
    }
    let prior = sqlx::query(
        "SELECT signed_terms, order_id::text AS order_id FROM orb_mandate_message \
         WHERE org_id = $1::uuid AND mandate_id = $2::uuid AND epoch = $3 AND seq = $4",
    )
    .bind(&w.org)
    .bind(&mandate)
    .bind(epoch)
    .bind(body.seq)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db(t))?;
    if let Some(r) = prior {
        if r.get::<String, _>("signed_terms") != terms {
            return Err(conflict(
                "SEQUENCE_REUSED",
                "Sequence reused with new terms.",
                t,
            ));
        }
        let id: String = r.get("order_id");
        tx.commit().await.map_err(db(t))?;
        let out = json!({"orderId": id, "seq": body.seq, "duplicate": true});
        return done(
            w,
            &state,
            StatusCode::OK,
            "mandate.order.duplicate",
            &id,
            out,
            t,
        );
    }
    let next: i64 = sqlx::query_scalar(
        "SELECT COALESCE(max(seq), 0) + 1 FROM orb_mandate_message \
         WHERE org_id = $1::uuid AND mandate_id = $2::uuid AND epoch = $3",
    )
    .bind(&w.org)
    .bind(&mandate)
    .bind(epoch)
    .fetch_one(&mut *tx)
    .await
    .map_err(db(t))?;
    if body.seq != next {
        return Err(conflict("SEQUENCE_GAP", "Sequence gap or regression.", t));
    }
    let (id, f) = place(&state, &mut tx, &w, &m, o, t).await?;
    // Returning drops the transaction, so the hold placed above is rolled back.
    if f.recipient != destination {
        return Err(deny(
            "DESTINATION_CHANGED",
            "The intent pays another destination.",
            t,
        ));
    }
    sqlx::query(
        "INSERT INTO orb_mandate_message (org_id, mandate_id, epoch, seq, signed_terms, order_id, created_at) \
         VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::uuid, $7)",
    )
    .bind(&w.org)
    .bind(&mandate)
    .bind(epoch)
    .bind(body.seq)
    .bind(&terms)
    .bind(&id)
    .bind(secs(w.now))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"orderId": id, "seq": body.seq, "duplicate": false});
    done(
        w,
        &state,
        StatusCode::CREATED,
        "mandate.order.held",
        &id,
        out,
        t,
    )
}

struct Held {
    mandate: Option<String>,
    intent: Option<String>,
    digest: String,
    state: String,
    decision_seq: i64,
}

async fn load_order(
    tx: &mut Tx,
    org: &str,
    treasury: &str,
    id: &str,
    t: &str,
) -> Result<Held, ApiError> {
    require_uuid(id, t)?;
    let r = sqlx::query(
        "SELECT mandate_id::text AS mandate, intent_id, order_digest, state, decision_seq FROM orb_mandate_order \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id = $3::uuid FOR UPDATE",
    )
    .bind(org)
    .bind(treasury)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db(t))?
    .ok_or_else(|| ApiError::not_found(t))?;
    Ok(Held {
        mandate: r.get("mandate"),
        intent: r.get("intent_id"),
        digest: r.get("order_digest"),
        state: r.get("state"),
        decision_seq: r.get("decision_seq"),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Decision {
    actor: String,
    rule_revision: i32,
    intent_digest: String,
    verdict: String,
    seq: i64,
    signature: String,
}

/// AGT-06: the decision signer's answer, bound to actor, mandate revision and exact intent. `seq` must
/// rise, so an older answer cannot be replayed over a newer one. BLOCK frees the never-dispatched hold.
async fn decide(
    State(state): State<AppState>,
    Path((treasury, order)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body): (Write, Decision) = start!(
        state,
        treasury,
        req,
        Permission::Proposer,
        "decideMandateOrder",
        t
    );
    if !matches!(body.verdict.as_str(), "ALLOW" | "HOLD" | "BLOCK") {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = org_tx(backend(&state, t)?, &w.org, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let h = load_order(&mut tx, &w.org, &treasury, &order, t).await?;
    let mandate = h.mandate.as_deref().ok_or_else(|| ApiError::not_found(t))?;
    let m = load_mandate(&mut tx, &w.org, &treasury, mandate, t).await?;
    own(&w, Some(&m.agent), t)?;
    if body.actor != m.agent || body.rule_revision != m.revision || body.intent_digest != h.digest {
        return Err(deny(
            "DECISION_MISMATCH",
            "Actor, rule revision or intent does not match.",
            t,
        ));
    }
    let msg = format!(
        "ORBITRA/MANDATE_DECISION/1\n{mandate}\n{}\n{}\n{}\n{}\n{}",
        body.rule_revision, body.actor, body.intent_digest, body.verdict, body.seq
    );
    verify_sig(&m.decision_key, &msg, &body.signature, t)?;
    if h.state != "HELD" || body.seq <= h.decision_seq {
        return Err(conflict(
            "DECISION_STALE",
            "The order no longer takes this decision.",
            t,
        ));
    }
    let next = if body.verdict == "BLOCK" {
        "RELEASED"
    } else {
        "HELD"
    };
    sqlx::query(
        "UPDATE orb_mandate_order SET verdict = $3, decision_seq = $4, state = $5, \
         released_at = CASE WHEN $5 = 'RELEASED' THEN $6::bigint END WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(&w.org)
    .bind(&order)
    .bind(&body.verdict)
    .bind(body.seq)
    .bind(next)
    .bind(secs(w.now))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"orderId": order, "verdict": body.verdict, "state": next});
    done(
        w,
        &state,
        StatusCode::OK,
        "mandate.order.decided",
        &order,
        out,
        t,
    )
}

/// Give an unused hold back. Refused once dispatch was prepared, whatever its outcome.
async fn release(
    State(state): State<AppState>,
    Path((treasury, order)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, _): (Write, Empty) = start!(
        state,
        treasury,
        req,
        Permission::Proposer,
        "releaseMandateOrder",
        t
    );
    let b = backend(&state, t)?;
    let mut tx = org_tx(b, &w.org, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let h = load_order(&mut tx, &w.org, &treasury, &order, t).await?;
    let agent = match &h.mandate {
        Some(m) => Some(load_mandate(&mut tx, &w.org, &treasury, m, t).await?.agent),
        None => None,
    };
    own(&w, agent.as_deref(), t)?;
    let prepared = h
        .intent
        .as_deref()
        .is_some_and(|i| dispatch_prepared(&b.store.read().expect("backend read lock"), i));
    if h.state != "HELD" || prepared {
        return Err(conflict(
            "HOLD_NOT_RELEASABLE",
            "Dispatch is prepared or unknown, or the hold is already released.",
            t,
        ));
    }
    sqlx::query(
        "UPDATE orb_mandate_order SET state = 'RELEASED', released_at = $3 WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(&w.org)
    .bind(&order)
    .bind(secs(w.now))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"orderId": order, "state": "RELEASED"});
    done(
        w,
        &state,
        StatusCode::OK,
        "mandate.order.released",
        &order,
        out,
        t,
    )
}

// ---- preauthorized defense ----------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Defend {
    action: String,
    route: Option<String>,
    trigger: Option<String>,
}

/// AGT-12: the one thing an agent may do on its own is freeze the named route for the named trigger,
/// inside the grant's TTL. There is no unfreeze, payout or mandate change here.
async fn defend(
    State(state): State<AppState>,
    Path((treasury, mandate)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body): (Write, Defend) = start!(
        state,
        treasury,
        req,
        Permission::Proposer,
        "mandateDefense",
        t
    );
    let mut tx = org_tx(backend(&state, t)?, &w.org, t).await?;
    lock_treasury(&mut tx, &treasury, t).await?;
    let m = load_mandate(&mut tx, &w.org, &treasury, &mandate, t).await?;
    own(&w, Some(&m.agent), t)?;
    live(&m, w.now, t)?;
    let d = m
        .defense
        .as_ref()
        .ok_or_else(|| deny("NO_DEFENSE_GRANT", "No defense is preauthorized.", t))?;
    let action = match body.action.as_str() {
        "FREEZE_ROUTE" => defense::Action::FreezeRoute {
            route: body.route.unwrap_or_default(),
            trigger: body.trigger.unwrap_or_default(),
        },
        "PAYOUT" => defense::Action::Payout,
        "UNPAUSE" => defense::Action::Unpause,
        "CHANGE_OWN_MANDATE" => defense::Action::ChangeOwnMandate,
        _ => return Err(ApiError::invalid_request(t)),
    };
    let grant = defense::Grant {
        route: route_name(&d.route),
        trigger: d.trigger.clone(),
        granted_at_secs: u64::try_from(m.created_at).unwrap_or(0),
        ttl_secs: d.ttl_secs,
    };
    defense::authorize(&grant, &action, w.now)
        .map_err(|e| deny("DEFENSE_REFUSED", &e.message, t))?;
    let until = grant.granted_at_secs.saturating_add(grant.ttl_secs);
    sqlx::query(
        "INSERT INTO orb_defense_freeze (org_id, treasury_id, mandate_id, route, trigger_name, expires_at, created_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7) ON CONFLICT DO NOTHING",
    )
    .bind(&w.org)
    .bind(&treasury)
    .bind(&mandate)
    .bind(&grant.route)
    .bind(&grant.trigger)
    .bind(secs(until))
    .bind(secs(w.now))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))?;
    let out = json!({"route": grant.route, "frozenUntil": format_utc_rfc3339(until)});
    done(
        w,
        &state,
        StatusCode::OK,
        "mandate.route.frozen",
        &mandate,
        out,
        t,
    )
}

// ---- dispatch gate ------------------------------------------------------------------------------

/// Called before a dispatch preparation is stored. Refuses a frozen route, and for an agent that ever
/// had a mandate here requires its live ALLOWed order. Passing turns the hold into DISPATCHING, which
/// nothing releases, so a failed or unknown preparation stays consumed.
pub(crate) async fn gate_dispatch(
    b: &BackendState,
    org: &str,
    intent: &str,
    now: u64,
    t: &str,
) -> Result<(), ApiError> {
    if b.pg.is_none() {
        // Mandates and freezes exist only in Postgres.
        return Ok(());
    }
    let f = facts(b, org, intent, t)?;
    let mut tx = org_tx(b, org, t).await?;
    lock_treasury(&mut tx, &f.treasury, t).await?;
    let frozen: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM orb_defense_freeze WHERE org_id = $1::uuid AND treasury_id = $2::uuid \
         AND route = $3 AND expires_at > $4)",
    )
    .bind(org)
    .bind(&f.treasury)
    .bind(route_name(&f.route))
    .bind(secs(now))
    .fetch_one(&mut *tx)
    .await
    .map_err(db(t))?;
    if frozen {
        return Err(deny(
            "ROUTE_FROZEN",
            "The route is frozen by a preauthorized defense.",
            t,
        ));
    }
    let mandated: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM orb_mandate WHERE org_id = $1::uuid AND treasury_id = $2::uuid \
         AND agent_user_id::text = $3)",
    )
    .bind(org)
    .bind(&f.treasury)
    .bind(&f.proposer)
    .fetch_one(&mut *tx)
    .await
    .map_err(db(t))?;
    if !mandated {
        return tx.commit().await.map_err(db(t));
    }
    let r = sqlx::query(
        "SELECT id::text AS id, mandate_id::text AS mandate, order_digest, amount_atomic, max_total_debit, \
         expires_at, state, verdict FROM orb_mandate_order \
         WHERE org_id = $1::uuid AND intent_id = $2 AND mandate_id IS NOT NULL FOR UPDATE",
    )
    .bind(org)
    .bind(intent)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db(t))?
    .ok_or_else(|| deny("NO_MANDATED_ORDER", "This agent needs a mandated order.", t))?;
    let id: String = r.get("id");
    let mandate: String = r.get("mandate");
    let m = load_mandate(&mut tx, org, &f.treasury, &mandate, t).await?;
    live(&m, now, t)?;
    if r.get::<String, _>("state") == "RELEASED"
        || r.get::<Option<i64>, _>("expires_at")
            .is_none_or(|e| secs(now) >= e)
    {
        return Err(deny("ORDER_DEAD", "The order is released or expired.", t));
    }
    if r.get::<Option<String>, _>("verdict").as_deref() != Some("ALLOW") {
        return Err(deny(
            "NO_ALLOW_DECISION",
            "The order has no ALLOW decision.",
            t,
        ));
    }
    if r.get::<String, _>("order_digest") != f.digest
        || f.total > atoms(r.get("amount_atomic"), t)?
        || f.total > atoms(r.get("max_total_debit"), t)?
    {
        return Err(deny(
            "ORDER_MISMATCH",
            "The intent differs from the order.",
            t,
        ));
    }
    sqlx::query(
        "UPDATE orb_mandate_order SET state = 'DISPATCHING', dispatched_at = COALESCE(dispatched_at, $3) \
         WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(org)
    .bind(&id)
    .bind(secs(now))
    .execute(&mut *tx)
    .await
    .map_err(db(t))?;
    tx.commit().await.map_err(db(t))
}
