//! B01: treasury governance service (GOV-01/02/03/06/07/08/20).
//!
//! The policy contract is the authority. This module reads chain observations, prepares unsigned
//! transactions and records what was prepared. It never signs, and a stored proposal grants nothing.
//! A fact is `OBSERVED` only with a ledger, a recent observation and a healthy indexer. Everything
//! else is `UNKNOWN`, with the last observed value kept apart so nobody reads it as current.

use crate::auth::{
    base64_decode, base64_encode, format_utc_rfc3339, hex_prefixed, is_valid_stellar_strkey,
    is_valid_utc_rfc3339, is_valid_uuid_v4, sha256, ApiError, AuthState, Permission,
};
use crate::rails::{
    encode_sc_address, encode_sc_bytes, encode_sc_rules, encode_sc_u32, encode_sc_u64,
    stellar_testnet_passphrase_hash, try_prepare_soroban_invoke_xdr,
};
use crate::treasury::{
    action_code, auth_mutation, auth_read_fresh, beneficiary_bytes, check_treasury_exists,
    json_private_response, parse_canonical_amount, parse_hex32, parse_rfc3339_utc_seconds,
    push_len_bytes, route_code, state_conflict, AppState, AuthMutation, BackendState, TreasuryRow,
    PREP_TTL_SECS, SECONDS_PER_DAY, STALE_BALANCE_SECS,
};
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use orbitra_rail_common::{ErrorCode, Mode, RouteId, Rules};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use sqlx::{postgres::PgRow, Postgres, Row, Transaction};
use std::collections::{BTreeSet, HashMap};

pub const CFG_APPROVAL_MAX_SECS: u64 = 7 * SECONDS_PER_DAY;
const LOOSEN_DELAY_SECS: u64 = 86_400;
const LIST_MAX: i64 = 100;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/treasuries/{treasuryId}/governance",
            get(get_governance),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/governance/proposals",
            get(list_proposals).post(propose),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/governance/proposals/{proposalId}",
            get(get_proposal),
        )
}

// ---- Soroban argument encoding ----

pub fn sc_vec(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = [16u32.to_be_bytes(), 1u32.to_be_bytes()].concat(); // SCV_VEC, present
    out.extend_from_slice(&(items.len() as u32).to_be_bytes());
    out.extend(items.iter().flatten());
    out
}

pub fn sc_i128(v: i128) -> Vec<u8> {
    [&10u32.to_be_bytes()[..], &v.to_be_bytes()[..]].concat() // SCV_I128, hi then lo
}

/// `fields` must be sorted by name, as the Soroban host requires for a struct.
pub fn sc_map(fields: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = [17u32.to_be_bytes(), 1u32.to_be_bytes()].concat(); // SCV_MAP, present
    out.extend_from_slice(&(fields.len() as u32).to_be_bytes());
    for (name, value) in fields {
        out.extend_from_slice(&15u32.to_be_bytes()); // SCV_SYMBOL
        push_len_bytes(&mut out, name.as_bytes());
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend_from_slice(value);
    }
    out
}

pub fn sc_addresses(list: &[String], trace: &str) -> Result<Vec<u8>, ApiError> {
    let items: Option<Vec<_>> = list.iter().map(|a| encode_sc_address(a)).collect();
    Ok(sc_vec(
        &items.ok_or_else(|| ApiError::invalid_request(trace))?,
    ))
}

/// The contract's `RailSlots` struct; an empty slot is `SCV_VOID`.
pub fn sc_rail_slots(
    cctp: &Option<String>,
    oft: &Option<String>,
    its: &Option<String>,
    trace: &str,
) -> Result<Vec<u8>, ApiError> {
    let slot = |a: &Option<String>| match a {
        Some(a) => encode_sc_address(a).ok_or_else(|| ApiError::invalid_request(trace)),
        None => Ok(1u32.to_be_bytes().to_vec()),
    };
    Ok(sc_map(&[
        ("cctp", slot(cctp)?),
        ("its", slot(its)?),
        ("oft", slot(oft)?),
    ]))
}

/// Unique Stellar addresses within the contract's bounds, never the policy contract itself.
pub fn check_addresses(
    list: &[String],
    min: usize,
    max: usize,
    contract: &str,
    trace: &str,
) -> Result<(), ApiError> {
    let ok = (min..=max).contains(&list.len())
        && list.iter().collect::<BTreeSet<_>>().len() == list.len()
        && list.iter().all(|a| {
            a != contract && (is_valid_stellar_strkey(a, 'G') || is_valid_stellar_strkey(a, 'C'))
        });
    ok.then_some(())
        .ok_or_else(|| ApiError::invalid_request(trace))
}

pub fn amount(raw: &str, trace: &str) -> Result<i128, ApiError> {
    parse_canonical_amount(raw)
        .ok()
        .and_then(|v| i128::try_from(v).ok())
        .ok_or_else(|| ApiError::invalid_amount(trace))
}

pub fn nonzero_hash(raw: &str, trace: &str) -> Result<[u8; 32], ApiError> {
    parse_hex32(raw)
        .filter(|h| *h != [0; 32])
        .ok_or_else(|| ApiError::invalid_request(trace))
}

/// An approval deadline inside the contract's window `(now, now + 7 days]`.
pub fn approval_until(raw: &str, now: u64, trace: &str) -> Result<u64, ApiError> {
    if !is_valid_utc_rfc3339(raw) {
        return Err(ApiError::invalid_request(trace));
    }
    parse_rfc3339_utc_seconds(raw)
        .ok()
        .filter(|u| *u > now && *u <= now.saturating_add(CFG_APPROVAL_MAX_SECS))
        .ok_or_else(|| ApiError::invalid_request(trace))
}

fn rules_sc(rules: &Rules, trace: &str) -> Result<Vec<u8>, ApiError> {
    let bad = || ApiError::invalid_request(trace);
    let beneficiaries: Option<Vec<_>> = rules
        .beneficiaries
        .iter()
        .map(|b| beneficiary_bytes(b))
        .collect();
    encode_sc_rules(
        parse_rfc3339_utc_seconds(&rules.start).map_err(|_| bad())?,
        parse_rfc3339_utc_seconds(&rules.end).map_err(|_| bad())?,
        rules.asset.as_bytes(),
        &rules.routes.iter().map(route_code).collect::<Vec<_>>(),
        &beneficiaries.ok_or_else(bad)?,
        &rules.actions.iter().map(action_code).collect::<Vec<_>>(),
        amount(&rules.per_intent, trace)?,
        amount(&rules.daily, trace)?,
        amount(&rules.exposure, trace)?,
        amount(&rules.fee_cap, trace)?,
        amount(&rules.native_cap, trace)?,
        amount(&rules.minimum, trace)?,
        rules.threshold,
        &rules.approvers,
    )
    .ok_or_else(bad)
}

/// Same rule as the contract's `rules_loosen`: any wider axis makes the whole change loosening.
/// An amount that does not parse also counts as loosening.
pub fn loosens(old: &Rules, new: &Rules) -> bool {
    fn adds<T: PartialEq>(old: &[T], new: &[T]) -> bool {
        new.iter().any(|x| !old.contains(x))
    }
    let raised = |a: &str, b: &str| match (parse_canonical_amount(a), parse_canonical_amount(b)) {
        (Ok(a), Ok(b)) => b > a,
        _ => true,
    };
    new.asset != old.asset
        || new.start < old.start
        || new.end > old.end
        || raised(&old.per_intent, &new.per_intent)
        || raised(&old.daily, &new.daily)
        || raised(&old.exposure, &new.exposure)
        || raised(&old.fee_cap, &new.fee_cap)
        || raised(&old.native_cap, &new.native_cap)
        || raised(&new.minimum, &old.minimum)
        || new.threshold < old.threshold
        || adds(&old.routes, &new.routes)
        || adds(&old.beneficiaries, &new.beneficiaries)
        || adds(&old.actions, &new.actions)
        || adds(&old.approvers, &new.approvers)
}

// ---- Admin quorum digest ----

/// The config action whose digest the admin quorum signs with `cfg_approve`.
pub struct Quorum {
    pub action: u32,
    pub payload: [u8; 32],
    pub when: &'static str,
}

/// Byte-identical to the contract's `compute_cfg_digest`.
pub fn cfg_digest(
    epoch: &[u8; 32],
    contract: &str,
    seq: u64,
    action: u32,
    payload: &[u8; 32],
) -> [u8; 32] {
    let mut buf = b"ORBITRA/CFG/1\0".to_vec();
    buf.extend_from_slice(epoch);
    buf.extend_from_slice(&stellar_testnet_passphrase_hash());
    push_len_bytes(&mut buf, contract.as_bytes());
    buf.extend_from_slice(&seq.to_be_bytes());
    buf.extend_from_slice(&action.to_be_bytes());
    buf.extend_from_slice(payload);
    sha256(&buf)
}

// ---- Observed facts ----

pub struct Seen {
    pub value: Value,
    ledger: Option<String>,
    observed_at: Option<u64>,
    recorded_at: u64,
}

impl Seen {
    /// A fact read from one confirmed transaction.
    pub fn observed(value: Value, ledger: String, at: u64) -> Self {
        Self {
            value,
            ledger: Some(ledger),
            observed_at: Some(at),
            recorded_at: at,
        }
    }
}

/// Why no fact can be current right now, when the indexer itself is not healthy.
pub type IndexerFault = Option<&'static str>;

fn unknown(reason: &str, last: Value) -> Value {
    json!({"status": "UNKNOWN", "value": null, "ledger": null, "observedAt": null,
           "reason": reason, "lastObserved": last})
}

/// The indexer has no observer for this contract state.
pub fn unobserved() -> Value {
    unknown("NO_OBSERVER", Value::Null)
}

pub fn fact(seen: Option<&Seen>, fault: IndexerFault, now: u64) -> Value {
    let Some(s) = seen else {
        return unknown("NO_OBSERVATION", Value::Null);
    };
    let at = s.observed_at.unwrap_or(s.recorded_at);
    let last = json!({"value": s.value, "ledger": s.ledger, "observedAt": format_utc_rfc3339(at)});
    if let Some(reason) = fault {
        return unknown(reason, last);
    }
    if s.ledger.is_none() || s.observed_at.is_none() {
        return unknown("LEDGER_NOT_RECORDED", last);
    }
    if now.abs_diff(at) > STALE_BALANCE_SECS {
        return unknown("STALE", last);
    }
    json!({"status": "OBSERVED", "value": s.value, "ledger": s.ledger,
           "observedAt": format_utc_rfc3339(at), "reason": null, "lastObserved": null})
}

pub fn is_observed(f: &Value) -> bool {
    f["status"] == "OBSERVED"
}

pub fn db_err(stage: &'static str, trace: &str) -> impl Fn(sqlx::Error) -> ApiError {
    let trace = trace.to_owned();
    move |e| {
        eprintln!("orbitra-api governance {stage} failed trace_id={trace}: {e}");
        ApiError::dependency_unavailable(trace.clone())
    }
}

/// One transaction under the runtime role with row-level security bound to `org`.
pub async fn org_tx(
    backend: &BackendState,
    org: &str,
    trace: &str,
) -> Result<Transaction<'static, Postgres>, ApiError> {
    let pg = backend
        .pg
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(trace))?;
    let mut tx = pg.pool().begin().await.map_err(db_err("begin", trace))?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org)
        .execute(&mut *tx)
        .await
        .map_err(db_err("scope", trace))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(db_err("role", trace))?;
    Ok(tx)
}

fn secs(row: &PgRow, col: &str) -> Option<u64> {
    row.get::<Option<i64>, _>(col)
        .and_then(|v| u64::try_from(v).ok())
}

pub async fn indexer_state(
    tx: &mut Transaction<'_, Postgres>,
    org: &str,
    now: u64,
    trace: &str,
) -> Result<(IndexerFault, Value), ApiError> {
    let r = sqlx::query(
        "SELECT min(extract(epoch FROM updated_at))::bigint AS at, max(finalized_height)::text AS height, \
           coalesce(bool_or(cursor_gap_detected OR consecutive_failures > 0), false) AS gap \
         FROM orb_indexer_checkpoint WHERE org_id = $1::uuid AND network = 'stellar:testnet'",
    )
    .bind(org)
    .fetch_one(&mut **tx)
    .await
    .map_err(db_err("checkpoint", trace))?;
    let at = secs(&r, "at");
    let fault = match at {
        None => Some("INDEXER_NOT_RUNNING"),
        Some(_) if r.get::<bool, _>("gap") => Some("INDEXER_GAP"),
        Some(at) if now.abs_diff(at) > STALE_BALANCE_SECS => Some("INDEXER_STALE"),
        Some(_) => None,
    };
    Ok((
        fault,
        json!({"finalizedLedger": r.get::<Option<String>, _>("height"),
               "updatedAt": at.map(format_utc_rfc3339), "fault": fault}),
    ))
}

/// The newest finalized transaction of one of `kinds`, as projected by the indexer.
async fn last_applied(
    tx: &mut Transaction<'_, Postgres>,
    org: &str,
    treasury: &str,
    kinds: &[&str],
    trace: &str,
) -> Result<Option<(String, Seen)>, ApiError> {
    let kinds: Vec<String> = kinds.iter().map(|k| (*k).to_owned()).collect();
    let row = sqlx::query(
        "SELECT p.action_kind, p.action_payload, extract(epoch FROM p.updated_at)::bigint AS recorded, \
           t.height::text AS ledger, extract(epoch FROM t.observed_at)::bigint AS observed \
         FROM orb_preparation p LEFT JOIN orb_chain_transaction t ON t.org_id = p.org_id \
           AND t.network = p.network AND t.tx_hash = p.tx_hash AND t.result = 'CONFIRMED' \
         WHERE p.org_id = $1::uuid AND p.treasury_id = $2::uuid AND p.projection_state = 'APPLIED' \
           AND p.action_kind = ANY($3) ORDER BY t.height DESC NULLS LAST, p.updated_at DESC LIMIT 1",
    )
    .bind(org)
    .bind(treasury)
    .bind(kinds)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_err("applied", trace))?;
    Ok(row.map(|r| {
        (
            r.get("action_kind"),
            Seen {
                value: r
                    .get::<Option<Value>, _>("action_payload")
                    .unwrap_or(Value::Null),
                ledger: r.get("ledger"),
                observed_at: secs(&r, "observed"),
                recorded_at: secs(&r, "recorded").unwrap_or(0),
            },
        )
    }))
}

/// Facts shared by the governance view, the limits view and the preflight forecast.
pub struct Core {
    pub fault: IndexerFault,
    pub indexer: Value,
    pub paused: Value,
    pub policy: Value,
    /// Rules of the last policy version seen active, whether or not that is still current.
    pub last_policy: Option<LastPolicy>,
}

pub struct LastPolicy {
    pub id: String,
    pub revoked: bool,
    pub rules: Rules,
}

pub async fn load_core(
    tx: &mut Transaction<'_, Postgres>,
    org: &str,
    treasury: &str,
    now: u64,
    trace: &str,
) -> Result<Core, ApiError> {
    let (fault, indexer) = indexer_state(tx, org, now, trace).await?;
    let paused = last_applied(
        tx,
        org,
        treasury,
        &["PAUSE_TREASURY", "RESUME_TREASURY"],
        trace,
    )
    .await?
    .map(|(kind, seen)| Seen {
        value: json!(kind == "PAUSE_TREASURY"),
        ..seen
    });
    let mut last_policy = None;
    let mut policy = None;
    if let Some((kind, seen)) = last_applied(
        tx,
        org,
        treasury,
        &["ACTIVATE_POLICY", "REVOKE_POLICY"],
        trace,
    )
    .await?
    {
        let id = seen.value["policy_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let row = policy_row(tx, org, treasury, &id, trace).await?;
        if let Some((version, digest, _, rules)) = row {
            let revoked = kind == "REVOKE_POLICY";
            policy = Some(Seen {
                value: json!({"policyId": id, "version": version, "digest": digest,
                    "state": if revoked { "REVOKED" } else { "ACTIVE" }, "rules": rules}),
                ..seen
            });
            last_policy = Some(LastPolicy { id, revoked, rules });
        }
    }
    Ok(Core {
        fault,
        indexer,
        paused: fact(paused.as_ref(), fault, now),
        policy: fact(policy.as_ref(), fault, now),
        last_policy,
    })
}

/// (version, digest, state, rules) of one policy version of this treasury.
async fn policy_row(
    tx: &mut Transaction<'_, Postgres>,
    org: &str,
    treasury: &str,
    policy_id: &str,
    trace: &str,
) -> Result<Option<(u32, String, String, Rules)>, ApiError> {
    let row = sqlx::query(
        "SELECT version, digest, state, rules FROM orb_policy_version \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id::text = $3",
    )
    .bind(org)
    .bind(treasury)
    .bind(policy_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_err("policy", trace))?;
    row.map(|r| {
        let rules = serde_json::from_value(r.get("rules"))
            .map_err(|_| ApiError::dependency_unavailable(trace))?;
        let version = u32::try_from(r.get::<i32, _>("version"))
            .map_err(|_| ApiError::dependency_unavailable(trace))?;
        Ok((version, r.get("digest"), r.get("state"), rules))
    })
    .transpose()
}

/// Authenticated reader of one treasury: 404 for a foreign id, before any database work.
pub async fn reader<'a>(
    state: &'a AppState,
    headers: &HeaderMap,
    treasury_id: &str,
    trace: &str,
) -> Result<(&'a BackendState, String, TreasuryRow), ApiError> {
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(trace))?;
    let s = auth_read_fresh(
        &state.auth,
        backend,
        headers,
        Permission::HumanRead,
        true,
        trace,
    )
    .await?;
    let org = s.user.org_id;
    let row = check_treasury_exists(backend, &org, treasury_id, trace)?;
    Ok((backend, org, row))
}

async fn get_governance(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let (backend, org, row) = reader(&state, &headers, &treasury_id, &t).await?;
    let now = state.auth.now_secs();
    let mut tx = org_tx(backend, &org, &t).await?;
    let core = load_core(&mut tx, &org, &treasury_id, now, &t).await?;
    let created = last_applied(&mut tx, &org, &treasury_id, &["CREATE_TREASURY"], &t).await?;
    let role_set = |key: &str| {
        let seen = created.as_ref().map(|(_, s)| Seen {
            value: s.value[key].clone(),
            ledger: s.ledger.clone(),
            observed_at: s.observed_at,
            recorded_at: s.recorded_at,
        });
        fact(seen.as_ref(), core.fault, now)
    };
    let queued = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{PROPOSAL_SELECT} AND g.action = 'QUEUE_POLICY' ORDER BY g.row_no DESC LIMIT 1"
    )))
    .bind(&org)
    .bind(&treasury_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err("queued", &t))?;
    let routes: Vec<_> = PAUSABLE_ROUTES
        .iter()
        .map(|r| json!({"route": r, "paused": unobserved()}))
        .collect();
    Ok(json_private_response(
        StatusCode::OK,
        &json!({
            "treasuryId": treasury_id,
            "contract": row.treasury.contract,
            "authority": "CONTRACT",
            "asOf": format_utc_rfc3339(now),
            "indexer": core.indexer,
            // Creation-time sets: a rotation has no observer, so freshness is the only guard.
            "admins": role_set("admins"),
            "operators": role_set("operators"),
            "adminsVersion": unobserved(),
            "adminQuorum": unobserved(),
            "guardians": unobserved(),
            "treasuryPaused": core.paused,
            "routePauses": routes,
            "assetPauses": unobserved(),
            "activePolicy": core.policy,
            // The contract's pending policy: diff, activation time and veto state.
            "pendingPolicy": unobserved(),
            "contractWasm": unobserved(),
            "latestQueueProposal": queued.as_ref().map(proposal_json),
        }),
    ))
}

const PAUSABLE_ROUTES: [RouteId; 3] = [
    RouteId::CctpStellarSepoliaUsdcV1,
    RouteId::OftStellarSepoliaOrblzV1,
    RouteId::ItsStellarSepoliaOrbaxV1,
];

// ---- Proposals ----

/// One contract call to prepare.
pub struct Call {
    pub action: &'static str,
    pub function: &'static str,
    /// Arguments after the leading admin address, already encoded.
    pub args: Vec<Vec<u8>>,
    /// False for calls the contract lets anyone submit, which take no admin argument.
    pub admin_arg: bool,
    pub quorum: Option<Quorum>,
    /// What the service expects, for review only. The contract decides.
    pub effect: Value,
}

impl Call {
    pub fn admin(action: &'static str, function: &'static str, args: Vec<Vec<u8>>) -> Self {
        Self {
            action,
            function,
            args,
            admin_arg: true,
            quorum: None,
            effect: Value::Null,
        }
    }

    pub fn quorum(mut self, action: u32, payload: [u8; 32], when: &'static str) -> Self {
        self.quorum = Some(Quorum {
            action,
            payload,
            when,
        });
        self
    }
}

/// An authorized admin request for one treasury, before the contract call is built.
pub struct Begun {
    pub auth: AuthState,
    pub backend: BackendState,
    pub ctx: AuthMutation,
    pub row: TreasuryRow,
    pub trace: String,
    pub now: u64,
}

impl Begun {
    pub fn org(&self) -> &str {
        &self.ctx.session.user.org_id
    }
    pub fn treasury(&self) -> &str {
        &self.row.treasury.id
    }
    pub fn body<T: DeserializeOwned>(&self) -> Result<T, ApiError> {
        serde_json::from_slice(&self.ctx.body_bytes)
            .map_err(|_| ApiError::invalid_request(&self.trace))
    }
    pub async fn tx(&self) -> Result<Transaction<'static, Postgres>, ApiError> {
        org_tx(&self.backend, self.org(), &self.trace).await
    }
}

pub async fn begin(state: &AppState, treasury_id: &str, req: Request) -> Result<Begun, ApiError> {
    let trace = state.auth.next_trace_id();
    let backend = state
        .backend
        .clone()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace))?;
    let ctx = auth_mutation(
        &state.auth,
        &backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        &trace,
    )
    .await?;
    let row = check_treasury_exists(&backend, &ctx.session.user.org_id, treasury_id, &trace)?;
    if !is_valid_stellar_strkey(&ctx.session.user.wallet, 'G') {
        return Err(ApiError::invalid_request(&trace));
    }
    Ok(Begun {
        now: state.auth.now_secs(),
        auth: state.auth.clone(),
        backend,
        ctx,
        row,
        trace,
    })
}

/// Stored in place of a transaction. It is not XDR, so no wallet can sign it.
const AWAITING_QUORUM: &str = "AWAITING_QUORUM";

const PROPOSAL_SELECT: &str =
    "SELECT g.id::text AS id, g.treasury_id::text AS treasury_id, g.action, \
     g.params, g.effect, g.contract, g.function, g.signer, g.unsigned, g.digest, g.tx_hash, g.config_action, \
     g.config_payload, g.config_when, g.created_by::text AS created_by, g.body_hash, \
     extract(epoch FROM g.created_at)::bigint AS created, extract(epoch FROM g.expires_at)::bigint AS expires, \
     t.result, t.height::text AS ledger, extract(epoch FROM t.observed_at)::bigint AS observed \
     FROM orb_governance_proposal g LEFT JOIN orb_chain_transaction t ON t.org_id = g.org_id \
       AND t.network = 'stellar:testnet' AND t.tx_hash = g.tx_hash \
     WHERE g.org_id = $1::uuid AND g.treasury_id = $2::uuid";

fn proposal_json(r: &PgRow) -> Value {
    let hash: Option<String> = r.get("tx_hash");
    let result = match (r.get::<Option<String>, _>("result").as_deref(), &hash) {
        (Some(s @ ("CONFIRMED" | "FAILED")), _) => json!({"status": s, "reason": null,
            "ledger": r.get::<Option<String>, _>("ledger"),
            "observedAt": secs(r, "observed").map(format_utc_rfc3339)}),
        (_, hash) => json!({"status": "UNKNOWN", "ledger": null, "observedAt": null,
            "reason": if hash.is_some() { "NO_OBSERVATION" } else { "NO_TRANSACTION_HASH" }}),
    };
    let quorum = r.get::<Option<i32>, _>("config_action").map(|a| {
        json!({"configAction": a, "payloadHash": r.get::<Option<String>, _>("config_payload"),
               "requiredWhen": r.get::<Option<String>, _>("config_when")})
    });
    json!({
        "id": r.get::<String, _>("id"),
        "treasuryId": r.get::<String, _>("treasury_id"),
        "action": r.get::<String, _>("action"),
        "params": r.get::<Value, _>("params"),
        "effect": r.get::<Value, _>("effect"),
        "network": "stellar:testnet",
        "contract": r.get::<String, _>("contract"),
        "function": r.get::<String, _>("function"),
        "signer": r.get::<String, _>("signer"),
        "unsigned": r.get::<String, _>("unsigned"),
        "digest": r.get::<String, _>("digest"),
        "expectedTxHash": hash,
        "quorum": quorum,
        "createdBy": r.get::<String, _>("created_by"),
        "createdAt": secs(r, "created").map(format_utc_rfc3339),
        "expiresAt": secs(r, "expires").map(format_utc_rfc3339),
        "grantsAuthority": false,
        "result": result,
    })
}

/// The response already recorded for this caller and idempotency key, if any.
async fn replay(
    b: &Begun,
    tx: &mut Transaction<'_, Postgres>,
) -> Result<Option<Response>, ApiError> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{PROPOSAL_SELECT} AND g.created_by = $3::uuid AND g.idem_key = $4"
    )))
    .bind(b.org())
    .bind(b.treasury())
    .bind(&b.ctx.session.user.id)
    .bind(b.ctx.idem_key.as_deref())
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_err("replay", &b.trace))?;
    match row {
        Some(r) if r.get::<String, _>("body_hash") != hex_prefixed(&b.ctx.fingerprint) => {
            Err(ApiError::idempotency_mismatch(&b.trace))
        }
        Some(r) => Ok(Some(json_private_response(
            StatusCode::CREATED,
            &proposal_json(&r),
        ))),
        None => Ok(None),
    }
}

/// Return the recorded proposal when this request is a repeat.
pub async fn repeated(b: &Begun) -> Result<Option<Response>, ApiError> {
    let mut tx = b.tx().await?;
    replay(b, &mut tx).await
}

/// Hash of an unsigned `ENVELOPE_TYPE_TX` with no signatures. Signing does not change it, so it
/// identifies the transaction on chain later.
fn envelope_tx_hash(unsigned_b64: &str) -> Option<String> {
    let raw = base64_decode(unsigned_b64)?;
    let body = raw.strip_suffix(&[0u8; 4])?;
    let tagged = [&stellar_testnet_passphrase_hash()[..], body].concat();
    Some(hex_prefixed(&sha256(&tagged)))
}

/// Build the unsigned transaction, store the record, then answer.
pub async fn finish(b: Begun, call: Call) -> Result<Response, ApiError> {
    let t = &b.trace;
    let user = &b.ctx.session.user;
    let contract = &b.row.treasury.contract;
    let mut args = call.args;
    if call.admin_arg {
        let admin = encode_sc_address(&user.wallet).ok_or_else(|| ApiError::invalid_request(t))?;
        args.insert(0, admin);
    }
    let mut pre = b"ORBITRA/CALL/1\0".to_vec();
    push_len_bytes(&mut pre, contract.as_bytes());
    push_len_bytes(&mut pre, call.function.as_bytes());
    pre.extend(args.iter().flatten());
    let digest = hex_prefixed(&sha256(&pre));
    let (unsigned, tx_hash) = if b.auth.mode == Mode::Testnet {
        let url = &b.backend.config.rails.soroban_rpc_url;
        match try_prepare_soroban_invoke_xdr(url, &user.wallet, contract, call.function, &args)
            .await
        {
            Some(xdr) => {
                let hash = envelope_tx_hash(&xdr);
                (xdr, hash)
            }
            None => match crate::auth::take_contract_error() {
                // A quorum call cannot simulate before its approvals exist, and `cfg_approve`
                // names a recorded proposal. So record it unsignable; proposing again builds it.
                Some(1) if call.quorum.is_some() => (AWAITING_QUORUM.to_owned(), None),
                // A contract refusal is not an outage: retrying the same values cannot succeed.
                Some(code) => {
                    return Err(crate::treasury::api_error(
                        StatusCode::CONFLICT,
                        ErrorCode::StateConflict,
                        &format!("The treasury contract refused this change (error #{code})."),
                        "Check the values against the active policy and limits.",
                        t.to_owned(),
                    ))
                }
                None => return Err(ApiError::dependency_unavailable(t)),
            },
        }
    } else {
        let text = format!("LOCAL_SIM:{}:{contract}:{digest}", call.function);
        (base64_encode(text.as_bytes()), None)
    };
    let params: Value = b.body()?;
    let q = call.quorum.as_ref();
    let mut tx = b.tx().await?;
    // The unique key on (org, user, idempotency key) settles concurrent repeats.
    sqlx::query(
        "INSERT INTO orb_governance_proposal (id, org_id, treasury_id, action, params, effect, contract, \
           function, signer, unsigned, digest, tx_hash, config_action, config_payload, config_when, \
           created_by, idem_key, body_hash, created_at, expires_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
           $16::uuid, $17, $18, $19::timestamptz, $20::timestamptz) \
         ON CONFLICT (org_id, created_by, idem_key) DO NOTHING",
    )
    .bind(b.auth.new_uuid())
    .bind(&user.org_id)
    .bind(b.treasury())
    .bind(call.action)
    .bind(&params)
    .bind(&call.effect)
    .bind(contract)
    .bind(call.function)
    .bind(&user.wallet)
    .bind(&unsigned)
    .bind(&digest)
    .bind(&tx_hash)
    .bind(q.map(|q| q.action as i32))
    .bind(q.map(|q| hex_prefixed(&q.payload)))
    .bind(q.map(|q| q.when))
    .bind(&user.id)
    .bind(b.ctx.idem_key.as_deref())
    .bind(hex_prefixed(&b.ctx.fingerprint))
    .bind(format_utc_rfc3339(b.now))
    .bind(format_utc_rfc3339(b.now.saturating_add(PREP_TTL_SECS)))
    .execute(&mut *tx)
    .await
    .map_err(db_err("insert", t))?;
    // No row means the key was used on another treasury of this org.
    let resp = replay(&b, &mut tx)
        .await?
        .ok_or_else(|| ApiError::idempotency_mismatch(t))?;
    tx.commit().await.map_err(db_err("commit", t))?;
    Ok(resp)
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum GovernanceRequest {
    QueuePolicy {
        policy_id: String,
    },
    ActivatePending {
        policy_id: String,
    },
    VetoPending {},
    CancelPending {},
    CfgApprove {
        proposal_id: String,
        cfg_seq: u64,
        until: String,
    },
    SetThreshold {
        threshold: u32,
    },
    SetGuardians {
        guardians: Vec<String>,
    },
    RotateAdmins {
        admins: Vec<String>,
    },
    SetRails {
        cctp: Option<String>,
        oft: Option<String>,
        its: Option<String>,
    },
    UpgradeBound {
        wasm_hash: String,
        rehearsed_state: String,
    },
    Rollback {
        previous_wasm_hash: String,
    },
    PauseRoute {
        route: RouteId,
    },
    UnpauseRoute {
        route: RouteId,
    },
    PauseAsset {
        asset: String,
    },
    UnpauseAsset {
        asset: String,
    },
}

/// Same test as the contract: a network-qualified key such as `eip155:1/erc20:0x..`, never a ticker.
fn asset_arg(asset: &str, trace: &str) -> Result<Vec<Vec<u8>>, ApiError> {
    let ok = asset.len() <= 150
        && asset.contains(':')
        && asset.bytes().filter(|b| *b == b'/').count() >= 2;
    ok.then(|| vec![encode_sc_bytes(asset.as_bytes())])
        .ok_or_else(|| ApiError::invalid_request(trace))
}

fn route_arg(route: &RouteId, trace: &str) -> Result<Vec<Vec<u8>>, ApiError> {
    PAUSABLE_ROUTES
        .contains(route)
        .then(|| vec![encode_sc_u32(route_code(route))])
        .ok_or_else(|| ApiError::invalid_request(trace))
}

async fn draft_policy(b: &Begun, id: &str) -> Result<(u32, String, String, Rules), ApiError> {
    if !is_valid_uuid_v4(id) {
        return Err(ApiError::invalid_request(&b.trace));
    }
    let mut tx = b.tx().await?;
    policy_row(&mut tx, b.org(), b.treasury(), id, &b.trace)
        .await?
        .ok_or_else(|| ApiError::not_found(&b.trace))
}

async fn queue_policy(b: &Begun, policy_id: &str) -> Result<Call, ApiError> {
    let t = &b.trace;
    let (version, digest, state, rules) = draft_policy(b, policy_id).await?;
    if state != "DRAFT" {
        return Err(state_conflict(t));
    }
    let mut tx = b.tx().await?;
    let core = load_core(&mut tx, b.org(), b.treasury(), b.now, t).await?;
    let (from, loosening) = match &core.last_policy {
        Some(p) => (json!(p.rules), Some(p.revoked || loosens(&p.rules, &rules))),
        None => (Value::Null, None),
    };
    let to = json!(rules);
    let changes: Vec<_> = to
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, v)| from.get(k.as_str()) != Some(*v))
        .map(|(k, v)| json!({"field": k, "from": from.get(k.as_str()), "to": v}))
        .collect();
    let mut call = Call::admin(
        "QUEUE_POLICY",
        "queue_policy",
        vec![encode_sc_u32(version), rules_sc(&rules, t)?],
    );
    call.effect = json!({
        "forecast": true, "policyVersion": version, "policyDigest": digest,
        "baselinePolicyId": core.last_policy.as_ref().map(|p| &p.id),
        "baselineObserved": is_observed(&core.policy),
        "changes": changes,
        // null when no baseline was observed: the contract decides from its own current policy.
        "loosening": loosening,
        "delaySeconds": loosening.map(|l| if l { LOOSEN_DELAY_SECS } else { 0 }),
    });
    Ok(call)
}

/// Approve the exact config digest of a recorded proposal, never a digest supplied by the client.
async fn cfg_approve(b: &Begun, id: &str, seq: u64, until: &str) -> Result<Call, ApiError> {
    let t = &b.trace;
    let until = approval_until(until, b.now, t)?;
    let mut tx = b.tx().await?;
    let row = one_proposal(&mut tx, b.org(), b.treasury(), id, t).await?;
    let (Some(action), Some(payload)) = (
        row.get::<Option<i32>, _>("config_action"),
        row.get::<Option<String>, _>("config_payload")
            .and_then(|p| parse_hex32(&p)),
    ) else {
        return Err(state_conflict(t));
    };
    let epoch =
        parse_hex32(&b.row.treasury.epoch).ok_or_else(|| ApiError::dependency_unavailable(t))?;
    let contract = &b.row.treasury.contract;
    let digest = cfg_digest(&epoch, contract, seq, action as u32, &payload);
    let mut call = Call::admin(
        "CFG_APPROVE",
        "cfg_approve",
        vec![encode_sc_bytes(&digest), encode_sc_u64(until)],
    );
    call.effect = json!({"forecast": true, "configDigest": hex_prefixed(&digest),
        "approvesAction": row.get::<String, _>("action"),
        "approvesParams": row.get::<Value, _>("params"),
        // The contract's sequence has no observer. A wrong value makes the approval useless, not unsafe.
        "cfgSeqSource": "CALLER"});
    Ok(call)
}

async fn build(b: &Begun, req: GovernanceRequest) -> Result<Call, ApiError> {
    use GovernanceRequest as G;
    let t = b.trace.as_str();
    let contract = b.row.treasury.contract.as_str();
    Ok(match req {
        G::QueuePolicy { policy_id } => queue_policy(b, &policy_id).await?,
        G::ActivatePending { policy_id } => {
            let (version, digest, _, _) = draft_policy(b, &policy_id).await?;
            let payload = nonzero_hash(&digest, t)?;
            let mut c = Call::admin("ACTIVATE_PENDING", "activate_pending", vec![])
                .quorum(2, payload, "ALWAYS");
            // The call activates whatever the contract holds as pending, so say what was reviewed.
            c.effect = json!({"forecast": true, "expectedPolicyVersion": version,
                "expectedPolicyDigest": digest, "pendingPolicy": unobserved()});
            c
        }
        G::VetoPending {} => Call::admin("VETO_PENDING", "veto_pending", vec![]),
        G::CancelPending {} => Call::admin("CANCEL_PENDING", "cancel_pending", vec![]),
        G::CfgApprove {
            proposal_id,
            cfg_seq,
            until,
        } => cfg_approve(b, &proposal_id, cfg_seq, &until).await?,
        G::SetThreshold { threshold } => {
            if !(1..=8).contains(&threshold) {
                return Err(ApiError::invalid_request(t));
            }
            Call::admin(
                "SET_THRESHOLD",
                "set_cfg_threshold",
                vec![encode_sc_u32(threshold)],
            )
            .quorum(1, sha256(&threshold.to_be_bytes()), "ALWAYS")
        }
        G::SetGuardians { guardians } => {
            check_addresses(&guardians, 0, 4, contract, t)?;
            Call::admin(
                "SET_GUARDIANS",
                "set_guardians",
                vec![sc_addresses(&guardians, t)?],
            )
        }
        G::RotateAdmins { admins } => {
            // GOV-08: a rotation may never leave a single key.
            check_addresses(&admins, 2, 8, contract, t)?;
            let mut buf = Vec::new();
            for a in &admins {
                push_len_bytes(&mut buf, a.as_bytes());
            }
            Call::admin(
                "ROTATE_ADMINS",
                "rotate_admins",
                vec![sc_addresses(&admins, t)?],
            )
            .quorum(3, sha256(&buf), "ALWAYS")
        }
        G::SetRails { cctp, oft, its } => {
            let wired: Vec<String> = [&cctp, &oft, &its].into_iter().flatten().cloned().collect();
            check_addresses(&wired, 1, 3, contract, t)?;
            let arg = sc_rail_slots(&cctp, &oft, &its, t)?;
            let payload = sha256(&arg);
            Call::admin("SET_RAILS", "set_rails", vec![arg]).quorum(
                7,
                payload,
                "THRESHOLD_ABOVE_ONE",
            )
        }
        G::UpgradeBound {
            wasm_hash,
            rehearsed_state,
        } => {
            let wasm = nonzero_hash(&wasm_hash, t)?;
            let state = nonzero_hash(&rehearsed_state, t)?;
            Call::admin(
                "UPGRADE_BOUND",
                "upgrade_bound",
                vec![encode_sc_bytes(&wasm), encode_sc_bytes(&state)],
            )
            .quorum(4, sha256(&[wasm, state].concat()), "ALWAYS")
        }
        G::Rollback { previous_wasm_hash } => {
            let prev = nonzero_hash(&previous_wasm_hash, t)?;
            Call::admin("ROLLBACK", "rollback", vec![]).quorum(
                8,
                sha256(&prev),
                "THRESHOLD_ABOVE_ONE",
            )
        }
        G::PauseRoute { route } => Call::admin("PAUSE_ROUTE", "pause_route", route_arg(&route, t)?),
        G::UnpauseRoute { route } => {
            Call::admin("UNPAUSE_ROUTE", "unpause_route", route_arg(&route, t)?)
        }
        G::PauseAsset { asset } => Call::admin("PAUSE_ASSET", "pause_asset", asset_arg(&asset, t)?),
        G::UnpauseAsset { asset } => {
            Call::admin("UNPAUSE_ASSET", "unpause_asset", asset_arg(&asset, t)?)
        }
    })
}

async fn propose(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let body: GovernanceRequest = b.body()?;
    if let Some(done) = repeated(&b).await? {
        return Ok(done);
    }
    let call = build(&b, body).await?;
    finish(b, call).await
}

async fn one_proposal(
    tx: &mut Transaction<'_, Postgres>,
    org: &str,
    treasury: &str,
    id: &str,
    trace: &str,
) -> Result<PgRow, ApiError> {
    if !is_valid_uuid_v4(id) {
        return Err(ApiError::invalid_request(trace));
    }
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "{PROPOSAL_SELECT} AND g.id = $3::uuid"
    )))
    .bind(org)
    .bind(treasury)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_err("proposal", trace))?
    .ok_or_else(|| ApiError::not_found(trace))
}

async fn get_proposal(
    State(state): State<AppState>,
    Path((treasury_id, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let (backend, org, _) = reader(&state, &headers, &treasury_id, &t).await?;
    let mut tx = org_tx(backend, &org, &t).await?;
    let row = one_proposal(&mut tx, &org, &treasury_id, &id, &t).await?;
    Ok(json_private_response(StatusCode::OK, &proposal_json(&row)))
}

/// Newest first. `before` is the id of the last proposal of the previous page.
async fn list_proposals(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let (backend, org, _) = reader(&state, &headers, &treasury_id, &t).await?;
    let before = q.get("before");
    if before.is_some_and(|b| !is_valid_uuid_v4(b)) {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = org_tx(backend, &org, &t).await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{PROPOSAL_SELECT} AND ($3::uuid IS NULL OR g.row_no < (SELECT c.row_no FROM \
         orb_governance_proposal c WHERE c.org_id = $1::uuid AND c.treasury_id = $2::uuid AND c.id = $3::uuid)) \
         ORDER BY g.row_no DESC LIMIT $4"
    )))
    .bind(&org)
    .bind(&treasury_id)
    .bind(before)
    .bind(LIST_MAX + 1)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err("list", &t))?;
    let items: Vec<_> = rows
        .iter()
        .take(LIST_MAX as usize)
        .map(proposal_json)
        .collect();
    let next = (rows.len() > items.len())
        .then(|| items.last().map(|i| i["id"].clone()))
        .flatten();
    Ok(json_private_response(
        StatusCode::OK,
        &json!({"items": items, "next": next}),
    ))
}

#[cfg(test)]
#[path = "../../../tests/e06/B01.rs"]
pub(crate) mod tests;
