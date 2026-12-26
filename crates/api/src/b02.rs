//! GOV-10 (T-GOV10): organization -> treasury role inheritance.
//!
//! Rules (financial/identity boundary, fail closed):
//! * The organization role is the ceiling. Nothing here can widen it.
//! * A treasury grant can only narrow a member to a read-only AUDITOR view of that one treasury.
//! * No grant = legacy behaviour (the org role applies to every treasury of the org).
//! * An org member never reaches another org's objects: unknown and foreign ids are both 404.
//! * A narrowed member can read but never mutate, so a viewer never inherits signer powers.
//! * Nobody narrows themselves, so every narrowing leaves the calling admin able to write.
//!
//! Also the B02 limits service: observed limit state, unsigned limit transactions and a preflight
//! forecast. The policy contract is the authority for every limit.

use crate::auth::{
    extract_session_token, format_utc_rfc3339, hex_prefixed, role_permits, sha256, ApiError,
    Permission,
};
use crate::b01::{
    amount, approval_until, begin, check_addresses, db_err, fact, finish, load_core, nonzero_hash,
    org_tx, reader, repeated, sc_addresses, sc_i128, sc_map, sc_vec, unobserved, Begun, Call, Core,
    Seen,
};
use crate::rails::{encode_sc_bytes, encode_sc_u32, strkey_to_sc_address};
use crate::treasury::{
    api_error, json_private_response, parse_evm_bytes, parse_rfc3339_utc_seconds, route_code,
    state_conflict, AppState, BackendState, SECONDS_PER_DAY,
};
use crate::{check_authenticated_mutation, check_treasury_scope, is_valid_uuid_v4};
use axum::extract::{FromRequestParts, Path, Query, RawPathParams, Request, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use orbitra_rail_common::{ErrorCode, Role, RouteId, Rules, User};
use serde::Deserialize;
use serde_json::{json as j, Value};
use sqlx::{Postgres, Row, Transaction};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{OnceLock, RwLock};
use stellar_xdr::curr::{
    ContractDataDurability, LedgerEntryData, LedgerKey, LedgerKeyContractData, Limits as XdrLimits,
    ReadXdr, ScAddress, ScMap, ScMapEntry, ScSymbol, ScVal, ScVec, WriteXdr,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denial {
    NotFound,
    Forbidden,
}

/// Roles a treasury grant may carry. Viewer-only by design: narrowing must be enforceable without
/// knowing each route's permission, so it is "read-only, no mutation at all".
pub fn grantable(role: &Role) -> bool {
    matches!(role, Role::Auditor)
}

/// True when `grant` is a legal narrowing under `org_role` (every permission of the grant is already
/// held by the org role, and the grant is viewer-only).
pub fn within_ceiling(org_role: &Role, grant: &Role) -> bool {
    use Permission::*;
    grantable(grant)
        && [Member, HumanRead, HumanAuditExport]
            .into_iter()
            .all(|p| !role_permits(grant, p) || role_permits(org_role, p))
        && matches!(org_role, Role::Admin | Role::Operator | Role::Auditor)
}

/// The role that applies to one treasury. A stored grant above the ceiling fails closed.
pub fn effective_role(org_role: &Role, grant: Option<&Role>) -> Result<Role, Denial> {
    match grant {
        None => Ok(org_role.clone()),
        Some(g) if within_ceiling(org_role, g) => Ok(g.clone()),
        Some(_) => Err(Denial::Forbidden),
    }
}

/// Object boundary: foreign org is indistinguishable from missing; then the narrowed role must permit `perm`.
pub fn authorize(
    caller_org: &str,
    object_org: Option<&str>,
    org_role: &Role,
    grant: Option<&Role>,
    perm: Permission,
) -> Result<(), Denial> {
    if object_org != Some(caller_org) {
        return Err(Denial::NotFound);
    }
    let eff = effective_role(org_role, grant)?;
    if role_permits(&eff, perm) {
        Ok(())
    } else {
        Err(Denial::Forbidden)
    }
}

type Key = (String, String, String);

fn cache() -> &'static RwLock<BTreeSet<Key>> {
    static C: OnceLock<RwLock<BTreeSet<Key>>> = OnceLock::new();
    C.get_or_init(|| RwLock::new(BTreeSet::new()))
}

#[cfg(test)]
pub fn has_grant(org: &str, treasury: &str, user: &str) -> bool {
    cache()
        .read()
        .map(|c| c.contains(&(org.to_owned(), treasury.to_owned(), user.to_owned())))
        .unwrap_or(true) // poisoned lock: fail closed to the narrower view
}

pub(crate) fn set_grant(org: &str, treasury: &str, user: &str, on: bool) {
    if let Ok(mut c) = cache().write() {
        let k = (org.to_owned(), treasury.to_owned(), user.to_owned());
        if on {
            c.insert(k);
        } else {
            c.remove(&k);
        }
    }
}

/// The members narrowed on `treasury`. With a database it is read on every call, because another
/// instance may have written it; without one the process map is the only record.
async fn narrowed(
    backend: Option<&BackendState>,
    org: &str,
    treasury: &str,
) -> Result<BTreeSet<String>, ()> {
    if let Some(pg) = backend.and_then(|b| b.pg.as_ref()) {
        let rows = pg.list_treasury_members(org).await.map_err(|_| ())?;
        return Ok(rows
            .into_iter()
            .filter_map(|(t, u)| (t == treasury).then_some(u))
            .collect());
    }
    let c = cache().read().map_err(|_| ())?;
    Ok(c.iter()
        .filter(|(o, t, _)| o == org && t == treasury)
        .map(|(_, _, u)| u.clone())
        .collect())
}

/// Refuse a mutation of `treasury` by a member narrowed on it. Handlers that reach a treasury through
/// another object (intent, preparation, quote body) call this once the object's treasury is known.
pub async fn check_write(
    backend: Option<&BackendState>,
    org: &str,
    user: &str,
    treasury: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let narrowed = narrowed(backend, org, treasury)
        .await
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    if narrowed.contains(user) {
        return Err(ApiError::forbidden(trace_id));
    }
    Ok(())
}

pub async fn check_preparation_write(
    backend: &BackendState,
    user: &User,
    preparation_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let treasury_id = {
        let s = backend.store.read().expect("backend read lock");
        s.preparations
            .get(preparation_id)
            .filter(|p| p.org_id == user.org_id)
            .map(|p| p.treasury_id.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?
    };
    check_write(
        Some(backend),
        &user.org_id,
        &user.id,
        &treasury_id,
        trace_id,
    )
    .await
}

/// Middleware for every `/treasuries/{treasuryId}` route: a narrowed member may only read the treasury.
/// Uses the router's own decoded parameter, so an encoded id cannot differ from what the handler sees.
/// A foreign id carries no grant of the caller's org and falls through to the handlers' 404.
pub async fn grant_gate(
    State(state): State<AppState>,
    request: Request,
    next: axum::middleware::Next,
) -> Response {
    if matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) {
        return next.run(request).await;
    }
    let (mut parts, body) = request.into_parts();
    let treasury = RawPathParams::from_request_parts(&mut parts, &state)
        .await
        .ok()
        .and_then(|p| {
            p.iter()
                .find(|(k, _)| *k == "treasuryId")
                .map(|(_, v)| v.to_owned())
        });
    let request = Request::from_parts(parts, body);
    let session = extract_session_token(request.headers())
        .ok()
        .flatten()
        .and_then(|tok| state.auth.session_record_by_token(&tok));
    if let (Some(treasury), Some(rec)) = (treasury, session) {
        let t = state.auth.next_trace_id();
        if let Err(e) = check_write(
            state.backend.as_ref(),
            &rec.org_id,
            &rec.user_id,
            &treasury,
            &t,
        )
        .await
        {
            return axum::response::IntoResponse::into_response(e);
        }
    }
    next.run(request).await
}

fn json(status: StatusCode, v: serde_json::Value) -> Response {
    crate::auth::json_cached_response(status, v.to_string())
}

pub async fn list_members(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: axum::http::HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let s = crate::check_authenticated_read(&state.auth, &headers, Permission::Admin, false, &t)?;
    check_treasury_scope(&state.auth, &s.user.org_id, &treasury_id, &t)?;
    let narrowed = narrowed(state.backend.as_ref(), &s.user.org_id, &treasury_id)
        .await
        .map_err(|_| ApiError::dependency_unavailable(t.clone()))?;
    let items: Vec<_> = state
        .auth
        .list_org_users(&s.user.org_id)
        .into_iter()
        .filter(|u| narrowed.contains(&u.id))
        .map(|u| serde_json::json!({"userId": u.id, "role": "AUDITOR"}))
        .collect();
    Ok(json(StatusCode::OK, serde_json::json!({"items": items})))
}

/// Held until the returned transaction is dropped.
async fn narrowing_lock(
    pool: &sqlx::PgPool,
    org: &str,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('orbitra.narrowing:' || $1, 0))")
        .bind(org)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

async fn member_write(
    state: AppState,
    treasury_id: String,
    user_id: String,
    req: Request,
    grant: bool,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let ctx = check_authenticated_mutation(
        &state.auth,
        req,
        Permission::Admin,
        true,
        Some(&treasury_id),
        &t,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_scope(&state.auth, &org, &treasury_id, &t)?;
    if !is_valid_uuid_v4(&user_id) {
        return Err(ApiError::invalid_request(t));
    }
    // The member must belong to the same org; a foreign or unknown id is a 404, never a hint.
    let target = state
        .auth
        .list_org_users(&org)
        .into_iter()
        .find(|u| u.id == user_id)
        .ok_or_else(|| ApiError::not_found(t.clone()))?;
    if grant {
        let body: serde_json::Value = serde_json::from_slice(&ctx.body_bytes)
            .map_err(|_| ApiError::invalid_request(t.clone()))?;
        let want = body.get("role").and_then(|r| r.as_str());
        if want != Some("AUDITOR") || !within_ceiling(&target.role, &Role::Auditor) {
            return Err(ApiError::invalid_request(t));
        }
    }
    // Self-narrowing cannot be undone by the caller. Refusing it, and re-checking under one lock that
    // the caller can still write, also keeps the last writing admin: two admins cannot narrow each
    // other concurrently. The advisory lock covers every instance; the mutex keeps one process from
    // tying up the pool with waiting transactions.
    static NARROWING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _narrowing = NARROWING.lock().await;
    let _lease = match state.backend.as_ref().and_then(|b| b.pg.as_ref()) {
        Some(pg) => Some(
            narrowing_lock(pg.pool(), &org)
                .await
                .map_err(|_| ApiError::dependency_unavailable(t.clone()))?,
        ),
        None => None,
    };
    if grant {
        if user_id == ctx.session.user.id {
            return Err(state_conflict(&t));
        }
        check_write(
            state.backend.as_ref(),
            &org,
            &ctx.session.user.id,
            &treasury_id,
            &t,
        )
        .await?;
    }
    let Some(pg) = state.backend.as_ref().and_then(|b| b.pg.as_ref()) else {
        // No durable store: a grant that would vanish on restart must not be reported as set.
        if state.backend.is_some() {
            return Err(ApiError::dependency_unavailable(t));
        }
        set_grant(&org, &treasury_id, &user_id, grant);
        return Ok(json(
            StatusCode::OK,
            serde_json::json!({"userId": user_id, "role": if grant {"AUDITOR"} else {"NONE"}}),
        ));
    };
    let ok = if grant {
        pg.upsert_treasury_member(&org, &treasury_id, &user_id, &ctx.session.user.id)
            .await
            .map(|_| true)
    } else {
        pg.revoke_treasury_member(&org, &treasury_id, &user_id)
            .await
    }
    .map_err(|_| ApiError::dependency_unavailable(t.clone()))?;
    Ok(json(
        StatusCode::OK,
        serde_json::json!({"userId": user_id, "role": if grant {"AUDITOR"} else {"NONE"}, "changed": ok}),
    ))
}

pub async fn put_member(
    State(state): State<AppState>,
    Path((treasury_id, user_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    member_write(state, treasury_id, user_id, req, true).await
}

pub async fn delete_member(
    State(state): State<AppState>,
    Path((treasury_id, user_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    member_write(state, treasury_id, user_id, req, false).await
}

// ---- B02 limits service ----

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/treasuries/{treasuryId}/limits", get(get_limits))
        .route(
            "/api/v1/treasuries/{treasuryId}/limits/proposals",
            post(propose),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/limits/preflight",
            get(preflight),
        )
}

/// One intent phase that the indexer applied from a confirmed transaction.
struct Phase {
    intent_id: String,
    phase: String,
    asset: String,
    gross: u128,
    held: bool,
    expires_at: Option<u64>,
    ledger: String,
    observed_at: u64,
}

/// Only phases prepared through this service are seen. A direct contract call is not, so every sum
/// built from these rows is a lower bound.
async fn observed_phases(
    tx: &mut Transaction<'_, Postgres>,
    org: &str,
    treasury: &str,
    trace: &str,
) -> Result<Vec<Phase>, ApiError> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (i.id, p.action_payload->>'phase') i.id::text AS intent_id, \
           p.action_payload->>'phase' AS phase, q.asset, q.gross::text AS gross, \
           coalesce(r.state = 'HELD', false) AS held, extract(epoch FROM r.expires_at)::bigint AS expires, \
           t.height::text AS ledger, extract(epoch FROM t.observed_at)::bigint AS observed \
         FROM orb_preparation p \
         JOIN orb_chain_transaction t ON t.org_id = p.org_id AND t.network = p.network \
           AND t.tx_hash = p.tx_hash AND t.result = 'CONFIRMED' \
         JOIN orb_intent i ON i.org_id = p.org_id AND i.id::text = p.action_payload->>'intent_id' \
         JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id \
         LEFT JOIN orb_reservation r ON r.org_id = i.org_id AND r.intent_id = i.id \
         WHERE p.org_id = $1::uuid AND i.treasury_id = $2::uuid AND p.projection_state = 'APPLIED' \
           AND p.action_kind = 'INTENT_PHASE' AND p.action_payload->>'phase' IN ('RESERVE', 'DISPATCH') \
         ORDER BY i.id, p.action_payload->>'phase', t.height DESC",
    )
    .bind(org)
    .bind(treasury)
    .fetch_all(&mut **tx)
    .await
    .map_err(db_err("phases", trace))?;
    rows.iter()
        .map(|r| {
            let bad = || ApiError::dependency_unavailable(trace);
            Ok(Phase {
                intent_id: r.get("intent_id"),
                phase: r.get("phase"),
                asset: r.get("asset"),
                gross: r.get::<String, _>("gross").parse().map_err(|_| bad())?,
                held: r.get("held"),
                expires_at: r
                    .get::<Option<i64>, _>("expires")
                    .and_then(|v| u64::try_from(v).ok()),
                ledger: r.get("ledger"),
                observed_at: u64::try_from(r.get::<i64, _>("observed")).map_err(|_| bad())?,
            })
        })
        .collect()
}

/// Lower bounds of what the contract has committed for one asset.
#[derive(Default, Debug, PartialEq)]
struct Usage {
    held: u128,
    rolling: u128,
    day: u128,
    week: u128,
    month: u128,
    total: u128,
}

/// Starts of the current UTC day, week (Monday) and month.
fn window_starts(now: u64) -> Option<(u64, u64, u64)> {
    let day = now / SECONDS_PER_DAY;
    let week = day.saturating_sub((day + 3) % 7) * SECONDS_PER_DAY; // day 0 was a Thursday
    let date = format_utc_rfc3339(now);
    let month = parse_rfc3339_utc_seconds(&format!("{}-01T00:00:00Z", date.get(..7)?)).ok()?;
    Some((day * SECONDS_PER_DAY, week, month))
}

/// Holds count once in every window. A dispatch counts in the windows it falls in; the rolling window
/// is (now-86400, now].
fn usage(phases: &[Phase], asset: &str, skip_intent: &str, now: u64) -> Option<Usage> {
    let (day, week, month) = window_starts(now)?;
    let mut u = Usage::default();
    let mine = |p: &&Phase| p.asset == asset && p.intent_id != skip_intent;
    for p in phases.iter().filter(mine) {
        if p.phase == "RESERVE" && p.held {
            u.held = u.held.checked_add(p.gross)?;
        }
    }
    (u.rolling, u.day, u.week, u.month, u.total) = (u.held, u.held, u.held, u.held, u.held);
    for p in phases.iter().filter(mine).filter(|p| p.phase == "DISPATCH") {
        let inside = [
            (
                p.observed_at > now.saturating_sub(SECONDS_PER_DAY),
                &mut u.rolling,
            ),
            (p.observed_at >= day, &mut u.day),
            (p.observed_at >= week, &mut u.week),
            (p.observed_at >= month, &mut u.month),
            (true, &mut u.total),
        ];
        for (yes, sum) in inside {
            if yes {
                *sum = sum.checked_add(p.gross)?;
            }
        }
    }
    Some(u)
}

/// Contract values `reserve` reads, keyed by the contract's own storage keys.
struct Ledger(Vec<(ScVal, ScVal)>);

fn sym(name: &str) -> Option<ScVal> {
    Some(ScVal::Symbol(ScSymbol(name.try_into().ok()?)))
}

/// A contracttype enum key: `[variant, payload]`.
fn data_key(name: &str, payload: Option<ScVal>) -> Option<ScVal> {
    let items: Vec<_> = std::iter::once(sym(name)?).chain(payload).collect();
    Some(ScVal::Vec(Some(ScVec(items.try_into().ok()?))))
}

fn sc_bytes32(bytes: &[u8]) -> Option<ScVal> {
    Some(ScVal::Bytes(bytes.to_vec().try_into().ok()?))
}

fn field<'a>(map: &'a ScMap, name: &str) -> Option<&'a ScVal> {
    let key = sym(name)?;
    map.0.iter().find(|e| e.key == key).map(|e| &e.val)
}

fn as_i128(v: &ScVal) -> Option<i128> {
    match v {
        ScVal::I128(p) => Some((i128::from(p.hi) << 64) | i128::from(p.lo)),
        _ => None,
    }
}

impl Ledger {
    fn get(&self, key: &ScVal) -> Option<&ScVal> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Absent is zero, as in the contract; a value of another type is unreadable.
    fn amount(&self, key: &ScVal) -> Option<i128> {
        self.get(key).map_or(Some(0), as_i128)
    }
}

/// One `getLedgerEntries` call, so every value comes from the same ledger.
async fn read_ledger(rpc_url: &str, contract: &ScAddress, keys: &[ScVal]) -> Option<Ledger> {
    let limits = || XdrLimits::len(128 * 1024);
    let keys = keys
        .iter()
        .map(|key| {
            LedgerKey::ContractData(LedgerKeyContractData {
                contract: contract.clone(),
                key: key.clone(),
                durability: ContractDataDurability::Persistent,
            })
            .to_xdr_base64(limits())
            .ok()
        })
        .collect::<Option<Vec<_>>>()?;
    let resp: Value = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .ok()?
        .post(rpc_url.trim())
        .json(&j!({"jsonrpc": "2.0", "id": 1, "method": "getLedgerEntries", "params": {"keys": keys}}))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let entries = resp.get("result")?.get("entries")?.as_array()?;
    entries
        .iter()
        .map(
            |e| match LedgerEntryData::from_xdr_base64(e.get("xdr")?.as_str()?, limits()) {
                Ok(LedgerEntryData::ContractData(d)) => Some((d.key, d.val)),
                _ => None,
            },
        )
        .collect::<Option<Vec<_>>>()
        .map(Ledger)
}

/// What `reserve` will see of one intent.
pub(crate) struct PeriodCheck<'a> {
    pub contract: &'a str,
    pub asset: &'a str,
    pub digest: [u8; 32],
    pub proposer: &'a str,
    pub daily: &'a str,
    pub gross: i128,
}

/// The first period limit `reserve` would refuse on. `None` overall: the contract could not be read.
async fn period_refusal(
    rpc_url: &str,
    p: &PeriodCheck<'_>,
    now: u64,
) -> Option<Option<&'static str>> {
    let contract = strkey_to_sc_address(p.contract)?;
    let proposer = ScVal::Address(strkey_to_sc_address(p.proposer)?);
    let asset = sc_bytes32(p.asset.as_bytes())?;
    let (today, week, month) = window_starts(now)?;
    let (today, week, month) = (
        today / SECONDS_PER_DAY,
        week / SECONDS_PER_DAY,
        month / SECONDS_PER_DAY,
    );
    let yesterday = today.checked_sub(1)?;
    let used_key = |day: u64| {
        let entry = |name: &str, val: ScVal| {
            Some(ScMapEntry {
                key: sym(name)?,
                val,
            })
        };
        let map = vec![
            entry("asset", asset.clone())?,
            entry("day", ScVal::U64(day))?,
        ];
        data_key("Used", Some(ScVal::Map(Some(ScMap(map.try_into().ok()?)))))
    };
    let held_key = data_key("Held", Some(asset.clone()))?;
    let exception_key = data_key("Exception", Some(sc_bytes32(&p.digest)?))?;
    let mut keys = vec![
        ScVal::LedgerKeyContractInstance,
        held_key.clone(),
        exception_key.clone(),
    ];
    for day in week.min(month).min(yesterday)..=today {
        keys.push(used_key(day)?);
    }
    let ledger = read_ledger(rpc_url, &contract, &keys).await?;

    // The instance always exists on a deployed treasury; without it nothing below can be trusted.
    let ScVal::ContractInstance(instance) = ledger.get(&ScVal::LedgerKeyContractInstance)? else {
        return None;
    };
    let storage = Ledger(
        instance
            .storage
            .iter()
            .flat_map(|m| m.0.iter())
            .map(|e| (e.key.clone(), e.val.clone()))
            .collect(),
    );
    let held = ledger.amount(&held_key)?;
    let used = |day: u64| ledger.amount(&used_key(day)?);
    let committed = held.saturating_add(p.gross);

    // GOV-12: on unless switched off. An absent log is seeded from the UTC-day counters.
    if storage.get(&data_key("RollOn", None)?) != Some(&ScVal::Bool(false)) {
        let spent = match storage.get(&data_key("RollLog", None)?) {
            Some(ScVal::Vec(Some(log))) => log.0.iter().try_fold(0i128, |sum, entry| {
                let ScVal::Map(Some(entry)) = entry else {
                    return None;
                };
                let ScVal::U64(ts) = field(entry, "ts")? else {
                    return None;
                };
                let inside = *ts <= now && ts.saturating_add(SECONDS_PER_DAY) > now;
                let amount = as_i128(field(entry, "amount")?)?;
                Some(sum.saturating_add(if inside { amount } else { 0 }))
            })?,
            Some(_) => return None,
            // Yesterday is dated to its last second, so it leaves the window a second early.
            None if now < (today + 1) * SECONDS_PER_DAY - 1 => {
                used(yesterday)?.saturating_add(used(today)?)
            }
            None => used(today)?,
        };
        let daily = i128::try_from(p.daily.parse::<u128>().ok()?).ok()?;
        if spent.saturating_add(committed) > daily {
            return Some(Some("rolling 24-hour"));
        }
    }

    // GOV-13 weekly and monthly: 0 or no limits record means off.
    let Some(ScVal::Map(Some(limits))) = storage.get(&data_key("Limits", None)?) else {
        return Some(None);
    };
    // GOV-18: a live exception reviewed by two admins, neither the proposer, waives one rule.
    let waived = |rule: u32| -> Option<bool> {
        let Some(ScVal::Map(Some(e))) = ledger.get(&exception_key) else {
            return Some(false);
        };
        let Some(ScVal::Vec(Some(admins))) = storage.get(&data_key("Admins", None)?) else {
            return None;
        };
        let ScVal::Vec(Some(reviewers)) = field(e, "reviewers")? else {
            return None;
        };
        let valid = reviewers
            .0
            .iter()
            .filter(|r| **r != proposer && admins.0.contains(r))
            .count();
        let live = matches!(field(e, "until")?, ScVal::U64(until) if now < *until);
        Some(*field(e, "rule")? == ScVal::U32(rule) && live && valid >= 2)
    };
    for (rule, window, start) in [(1, "weekly", week), (2, "monthly", month)] {
        let cap = as_i128(field(limits, window)?)?;
        if cap == 0 {
            continue;
        }
        let total =
            (start..=today).try_fold(committed, |sum, day| Some(sum.saturating_add(used(day)?)))?;
        if total > cap && !waived(rule)? {
            return Some(Some(window));
        }
    }
    Some(None)
}

/// `reserve` also enforces a rolling 24h window and weekly and monthly limits, which live only in
/// contract storage. Apply the same sums before an approval is signed. A check, not a hold:
/// `reserve` still decides.
pub(crate) async fn require_period_limits(
    rpc_url: &str,
    check: &PeriodCheck<'_>,
    now: u64,
    trace: &str,
) -> Result<(), ApiError> {
    let refused = period_refusal(rpc_url, check, now)
        .await
        .ok_or_else(|| ApiError::dependency_unavailable(trace))?;
    let Some(window) = refused else {
        return Ok(());
    };
    Err(api_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::PolicyDenied,
        &format!("This payment would exceed the {window} limit."),
        if window == "rolling 24-hour" {
            "Approve again after earlier payments are more than 24 hours old."
        } else {
            "Approve again in the next period, or after two admins record an exception for this intent."
        },
        trace.to_owned(),
    ))
}

/// A sum that may miss on-chain spend: never current, the floor is kept apart. Nothing seen stays null.
fn partial(at_least: u128) -> Value {
    let mut v = unobserved();
    v["reason"] = j!("PARTIAL_OBSERVATION");
    if at_least > 0 {
        v["lastObserved"] = j!({"atLeast": at_least.to_string()});
    }
    v
}

async fn get_limits(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let (backend, org, _) = reader(&state, &headers, &treasury_id, &t).await?;
    let now = state.auth.now_secs();
    let mut tx = org_tx(backend, &org, &t).await?;
    let core = load_core(&mut tx, &org, &treasury_id, now, &t).await?;
    let phases = observed_phases(&mut tx, &org, &treasury_id, &t).await?;
    let holds: Vec<_> = phases
        .iter()
        .filter(|p| p.phase == "RESERVE" && p.held)
        .map(|p| {
            let seen = Seen::observed(j!({"state": "HELD"}), p.ledger.clone(), p.observed_at);
            j!({"intentId": p.intent_id, "asset": p.asset, "amount": p.gross.to_string(),
                "expiresAt": p.expires_at.map(format_utc_rfc3339),
                "observation": fact(Some(&seen), core.fault, now)})
        })
        .collect();
    let mut assets: BTreeSet<&str> = phases.iter().map(|p| p.asset.as_str()).collect();
    if let Some(p) = &core.last_policy {
        assets.insert(&p.rules.asset);
    }
    let mut spend = BTreeMap::new();
    for asset in assets {
        let u = usage(&phases, asset, "", now)
            .ok_or_else(|| ApiError::dependency_unavailable(t.clone()))?;
        spend.insert(
            asset.to_owned(),
            j!({"held": partial(u.held), "rolling24h": partial(u.rolling), "utcDay": partial(u.day),
                "utcWeek": partial(u.week), "utcMonth": partial(u.month), "total": partial(u.total)}),
        );
    }
    Ok(json_private_response(
        StatusCode::OK,
        &j!({
            "treasuryId": treasury_id,
            "authority": "CONTRACT",
            "asOf": format_utc_rfc3339(now),
            "indexer": core.indexer,
            "activePolicy": core.policy,
            "holds": {"complete": false, "items": holds},
            "usage": spend,
            "rollingWindow": unobserved(),
            "weeklyLimit": unobserved(),
            "monthlyLimit": unobserved(),
            "riskQuorum": unobserved(),
            "pools": unobserved(),
            "payeeGroups": unobserved(),
            "exceptions": unobserved(),
        }),
    ))
}

/// What the forecast knows about one intent.
struct Planned {
    asset: String,
    gross: u128,
    beneficiary: String,
    route: u32,
    policy_id: String,
}

fn check(rule: &str, outcome: &str, limit: Option<u128>, would_use: Option<u128>) -> Value {
    j!({"rule": rule, "outcome": outcome, "limit": limit.map(|v| v.to_string()),
        "wouldUseAtLeast": would_use.map(|v| v.to_string())})
}

/// Forecast of the contract's answer. A rule refuses only on current facts; a usage rule can never be
/// `WITHIN`, because observed spend is a lower bound.
fn forecast(core: &Core, used: &Usage, plan: &Planned) -> Vec<Value> {
    let verdict = |refused: bool, otherwise: &'static str| {
        if refused {
            "WOULD_REFUSE"
        } else {
            otherwise
        }
    };
    let paused = if core.paused["status"] != "OBSERVED" {
        "UNKNOWN"
    } else {
        verdict(core.paused["value"] == true, "WITHIN")
    };
    let mut out = vec![check("TREASURY_PAUSED", paused, None, None)];
    let fresh = core
        .last_policy
        .as_ref()
        .filter(|_| core.policy["status"] == "OBSERVED");
    const UNSEEN: [&str; 7] = [
        "ROUTE_PAUSED",
        "ASSET_PAUSED",
        "WEEKLY",
        "MONTHLY",
        "PAYEE_CAP",
        "POOL",
        "RISK_QUORUM",
    ];
    if let Some(p) = fresh {
        let r: &Rules = &p.rules;
        out.push(check(
            "POLICY_VERSION",
            verdict(p.revoked || p.id != plan.policy_id, "WITHIN"),
            None,
            None,
        ));
        out.push(check(
            "ASSET",
            verdict(r.asset != plan.asset, "WITHIN"),
            None,
            None,
        ));
        out.push(check(
            "ROUTE",
            verdict(
                !r.routes.iter().any(|x| route_code(x) == plan.route),
                "WITHIN",
            ),
            None,
            None,
        ));
        out.push(check(
            "BENEFICIARY",
            verdict(
                !r.beneficiaries
                    .iter()
                    .any(|b| b.eq_ignore_ascii_case(&plan.beneficiary)),
                "WITHIN",
            ),
            None,
            None,
        ));
        for (rule, limit, base, complete) in [
            ("PER_INTENT", &r.per_intent, 0, true),
            ("DAILY", &r.daily, used.day, false),
            ("EXPOSURE", &r.exposure, used.total, false),
        ] {
            let limit = limit.parse::<u128>().ok();
            let total = base.checked_add(plan.gross);
            let outcome = match (limit, total) {
                (Some(l), Some(v)) if v > l => "WOULD_REFUSE",
                (Some(_), Some(_)) if complete => "WITHIN",
                _ => "UNKNOWN",
            };
            out.push(check(rule, outcome, limit, total));
        }
        // The window may be off on chain, so it never refuses here.
        out.push(check(
            "ROLLING_24H",
            "UNKNOWN",
            r.daily.parse().ok(),
            used.rolling.checked_add(plan.gross),
        ));
    } else {
        out.extend(
            [
                "POLICY_VERSION",
                "ASSET",
                "ROUTE",
                "BENEFICIARY",
                "PER_INTENT",
                "DAILY",
                "EXPOSURE",
                "ROLLING_24H",
            ]
            .map(|rule| check(rule, "UNKNOWN", None, None)),
        );
    }
    out.extend(UNSEEN.map(|rule| check(rule, "UNKNOWN", None, None)));
    out
}

async fn preflight(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let (backend, org, _) = reader(&state, &headers, &treasury_id, &t).await?;
    let id = q
        .get("intentId")
        .filter(|id| is_valid_uuid_v4(id))
        .ok_or_else(|| ApiError::invalid_request(t.clone()))?;
    let now = state.auth.now_secs();
    let mut tx = org_tx(backend, &org, &t).await?;
    let row = sqlx::query(
        "SELECT i.status, i.policy_id::text AS policy_id, q.asset, q.gross::text AS gross, q.beneficiary, q.route \
         FROM orb_intent i JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id \
         WHERE i.org_id = $1::uuid AND i.treasury_id = $2::uuid AND i.id = $3::uuid",
    )
    .bind(&org)
    .bind(&treasury_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err("intent", &t))?
    .ok_or_else(|| ApiError::not_found(t.clone()))?;
    if !matches!(
        row.get::<String, _>("status").as_str(),
        "DRAFT" | "AWAITING_APPROVAL" | "AUTHORIZED" | "RESERVED" | "PREPARED"
    ) {
        return Err(state_conflict(&t));
    }
    let bad = || ApiError::dependency_unavailable(t.clone());
    let route: RouteId =
        serde_json::from_value(j!(row.get::<String, _>("route"))).map_err(|_| bad())?;
    let plan = Planned {
        asset: row.get("asset"),
        gross: row.get::<String, _>("gross").parse().map_err(|_| bad())?,
        beneficiary: row.get("beneficiary"),
        route: route_code(&route),
        policy_id: row.get("policy_id"),
    };
    let core = load_core(&mut tx, &org, &treasury_id, now, &t).await?;
    let phases = observed_phases(&mut tx, &org, &treasury_id, &t).await?;
    let used = usage(&phases, &plan.asset, id, now).ok_or_else(bad)?;
    let checks = forecast(&core, &used, &plan);
    let refused: Vec<_> = checks
        .iter()
        .filter(|c| c["outcome"] == "WOULD_REFUSE")
        .map(|c| c["rule"].clone())
        .collect();
    Ok(json_private_response(
        StatusCode::OK,
        &j!({
            "forecast": true,
            "authority": "CONTRACT",
            "intentId": id,
            "asOf": format_utc_rfc3339(now),
            // Never "allowed": several limits have no observer.
            "outcome": if refused.is_empty() { "UNKNOWN" } else { "WOULD_REFUSE" },
            "refusedBy": refused,
            "checks": checks,
        }),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Group {
    id: String,
    aliases: Vec<String>,
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum LimitRequest {
    SetLimits {
        payee_cap: String,
        groups: Vec<Group>,
        risk_at: String,
        risk_quorum: u32,
        weekly: String,
        monthly: String,
    },
    SetPool {
        pool_id: String,
        cap: String,
        members: Vec<String>,
    },
    SetRolling {
        on: bool,
    },
    ApproveException {
        digest: String,
        rule: SoftRule,
        until: String,
    },
    ReleaseStale {
        digest: String,
    },
}

/// The only rules the contract lets an exception waive.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum SoftRule {
    Weekly = 1,
    Monthly = 2,
    PayeeCap = 3,
}

/// XDR of the contract's `Limits`, with its bounds: 16 groups of 1 to 4 aliases, one identity per alias.
fn limits_sc(
    payee_cap: i128,
    groups: &[Group],
    risk_at: i128,
    risk_quorum: u32,
    weekly: i128,
    monthly: i128,
    trace: &str,
) -> Result<Vec<u8>, ApiError> {
    let bad = || ApiError::invalid_request(trace);
    if groups.len() > 16 || (payee_cap > 0 && groups.is_empty()) {
        return Err(bad());
    }
    let (mut ids, mut aliases) = (BTreeSet::new(), BTreeSet::new());
    let mut items = Vec::new();
    for g in groups {
        if !(1..=4).contains(&g.aliases.len()) {
            return Err(bad());
        }
        let id = nonzero_hash(&g.id, trace)?;
        if !ids.insert(id) {
            return Err(bad());
        }
        let mut list = Vec::new();
        for a in &g.aliases {
            let evm = parse_evm_bytes(a).ok_or_else(bad)?;
            if !aliases.insert(evm) {
                return Err(bad());
            }
            // Typed beneficiary: tag 1 is a 20-byte EVM address.
            list.push(encode_sc_bytes(&[&[1u8][..], &evm].concat()));
        }
        items.push(sc_map(&[
            ("aliases", sc_vec(&list)),
            ("id", encode_sc_bytes(&id)),
        ]));
    }
    Ok(sc_map(&[
        ("groups", sc_vec(&items)),
        ("monthly", sc_i128(monthly)),
        ("payee_cap", sc_i128(payee_cap)),
        ("risk_at", sc_i128(risk_at)),
        ("risk_quorum", encode_sc_u32(risk_quorum)),
        ("weekly", sc_i128(weekly)),
    ]))
}

/// GOV-18: the proposer's review never counts on chain, so do not prepare it.
async fn check_reviewer(b: &Begun, digest: &str) -> Result<(), ApiError> {
    let mut tx = b.tx().await?;
    let proposer: String = sqlx::query_scalar(
        "SELECT proposer_id::text FROM orb_intent \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND digest = $3",
    )
    .bind(b.org())
    .bind(b.treasury())
    .bind(digest)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err("digest", &b.trace))?
    .ok_or_else(|| ApiError::not_found(&b.trace))?;
    if proposer == b.ctx.session.user.id {
        return Err(ApiError::forbidden(&b.trace));
    }
    Ok(())
}

async fn build(b: &Begun, req: LimitRequest) -> Result<Call, ApiError> {
    use LimitRequest as L;
    let t = b.trace.as_str();
    let contract = b.row.treasury.contract.as_str();
    Ok(match req {
        L::SetLimits {
            payee_cap,
            groups,
            risk_at,
            risk_quorum,
            weekly,
            monthly,
        } => {
            let arg = limits_sc(
                amount(&payee_cap, t)?,
                &groups,
                amount(&risk_at, t)?,
                risk_quorum,
                amount(&weekly, t)?,
                amount(&monthly, t)?,
                t,
            )?;
            let payload = sha256(&arg);
            Call::admin("SET_LIMITS", "set_limits", vec![arg]).quorum(6, payload, "ALWAYS")
        }
        L::SetPool {
            pool_id,
            cap,
            members,
        } => {
            let id = encode_sc_bytes(&nonzero_hash(&pool_id, t)?);
            let cap = amount(&cap, t)?;
            if cap <= 0 {
                return Err(ApiError::invalid_amount(t));
            }
            check_addresses(&members, 1, 8, contract, t)?;
            let members = sc_addresses(&members, t)?;
            let cap = sc_i128(cap);
            let def = sc_map(&[
                ("cap", cap.clone()),
                ("id", id.clone()),
                ("members", members.clone()),
            ]);
            Call::admin("SET_POOL", "set_pool", vec![id, cap, members]).quorum(
                9,
                sha256(&def),
                "CAP_RAISED",
            )
        }
        L::SetRolling { on } => {
            let arg = [0u32.to_be_bytes(), u32::from(on).to_be_bytes()].concat(); // SCV_BOOL
            let call = Call::admin("SET_ROLLING", "set_rolling", vec![arg]);
            if on {
                call
            } else {
                call.quorum(5, sha256(&[0u8]), "THRESHOLD_ABOVE_ONE")
            }
        }
        L::ApproveException {
            digest,
            rule,
            until,
        } => {
            let hash = nonzero_hash(&digest, t)?;
            let until = approval_until(&until, b.now, t)?;
            check_reviewer(b, &hex_prefixed(&hash)).await?;
            Call::admin(
                "APPROVE_EXCEPTION",
                "approve_exception",
                vec![
                    encode_sc_bytes(&hash),
                    encode_sc_u32(rule as u32),
                    crate::rails::encode_sc_u64(until),
                ],
            )
        }
        L::ReleaseStale { digest } => {
            let hash = nonzero_hash(&digest, t)?;
            Call {
                admin_arg: false,
                ..Call::admin(
                    "RELEASE_STALE",
                    "release_stale",
                    vec![encode_sc_bytes(&hash)],
                )
            }
        }
    })
}

/// Recorded in the same append-only table as governance proposals, and read back from there.
async fn propose(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let body: LimitRequest = b.body()?;
    if let Some(done) = repeated(&b).await? {
        return Ok(done);
    }
    let call = build(&b, body).await?;
    finish(b, call).await
}

#[cfg(test)]
#[path = "../../../tests/e06/B02.rs"]
mod service_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const ORG_A: &str = "00000000-0000-4000-8000-0000000000a1";
    const ORG_B: &str = "00000000-0000-4000-8000-0000000000b1";

    #[test]
    fn gov_10_foreign_org_object_is_not_found() {
        for role in [Role::Admin, Role::Operator, Role::Auditor] {
            assert_eq!(
                authorize(ORG_A, Some(ORG_B), &role, None, Permission::Member),
                Err(Denial::NotFound)
            );
            assert_eq!(
                authorize(ORG_A, None, &role, None, Permission::Member),
                Err(Denial::NotFound)
            );
        }
        assert_eq!(
            authorize(
                ORG_A,
                Some(ORG_A),
                &Role::Operator,
                None,
                Permission::Signer
            ),
            Ok(())
        );
    }

    #[test]
    fn gov_10_viewer_grant_never_inherits_signer_powers() {
        let g = Role::Auditor;
        for org in [Role::Admin, Role::Operator] {
            for p in [
                Permission::Signer,
                Permission::HumanWrite,
                Permission::Admin,
                Permission::Proposer,
                Permission::Beneficiary,
            ] {
                assert_eq!(
                    authorize(ORG_A, Some(ORG_A), &org, Some(&g), p),
                    Err(Denial::Forbidden),
                    "{org:?} narrowed must not hold {p:?}"
                );
            }
            assert_eq!(
                authorize(
                    ORG_A,
                    Some(ORG_A),
                    &org,
                    Some(&g),
                    Permission::HumanAuditExport
                ),
                Ok(())
            );
        }
        // negative control: without the grant the same org role does sign.
        assert_eq!(
            authorize(
                ORG_A,
                Some(ORG_A),
                &Role::Operator,
                None,
                Permission::Signer
            ),
            Ok(())
        );
    }

    #[test]
    fn gov_10_grant_cannot_widen_or_apply_to_non_members() {
        assert!(!within_ceiling(&Role::Developer, &Role::Auditor));
        assert!(!within_ceiling(&Role::Agent, &Role::Auditor));
        assert!(!within_ceiling(&Role::Public, &Role::Auditor));
        for wider in [
            Role::Admin,
            Role::Operator,
            Role::Developer,
            Role::Agent,
            Role::Public,
        ] {
            assert!(!grantable(&wider));
            assert_eq!(
                effective_role(&Role::Admin, Some(&wider)),
                Err(Denial::Forbidden)
            );
        }
        assert_eq!(effective_role(&Role::Operator, None), Ok(Role::Operator));
        assert_eq!(
            effective_role(&Role::Operator, Some(&Role::Auditor)),
            Ok(Role::Auditor)
        );
    }

    #[test]
    fn gov_10_grant_cache_scopes_by_org_treasury_user() {
        set_grant(ORG_A, "t1", "u1", true);
        assert!(has_grant(ORG_A, "t1", "u1"));
        assert!(!has_grant(ORG_B, "t1", "u1"));
        assert!(!has_grant(ORG_A, "t2", "u1"));
        set_grant(ORG_A, "t1", "u1", false);
        assert!(!has_grant(ORG_A, "t1", "u1"));
    }
}
