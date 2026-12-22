//! B06: segregated legs (SET-02..06, 10, 11, 13, 14, REL-06).
//!
//! The service stores ordered leg plans and applies the `orbitra-settlement` rules. It prepares and
//! signs nothing: no row here grants spending authority. A dispatch lock is one-way, and leg results
//! enter only through [`observe_leg`], never through a route.

use crate::auth::{
    format_utc_rfc3339, hex_prefixed, is_valid_stellar_strkey, is_valid_uuid_v4, ApiError,
};
use crate::b01::{begin, db_err, nonzero_hash, org_tx, reader, Begun};
use crate::treasury::{json_private_response, parse_canonical_amount, parse_evm_bytes, AppState};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::Router;
use orbitra_settlement::ledger::{
    allocate_legs, check_action_outcome, derive_scoped_hash, plan_digest, plan_leg_id, resolve_leg,
    validate_legs, ActionObservation, AdapterId, AdapterRegistry, Leg, LegAmount, LegState,
    PlanError, SettlementPlan, Sponsorship,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{postgres::PgRow, Postgres, Row, Transaction};

pub fn router() -> Router<AppState> {
    const PLANS: &str = "/api/v1/treasuries/{treasuryId}/settlement-plans";
    Router::new()
        .route(PLANS, post(create))
        .route(&format!("{PLANS}/{{planId}}"), get(read))
        .route(&format!("{PLANS}/{{planId}}/approvals"), post(approve))
        .route(&format!("{PLANS}/{{planId}}/amend"), post(amend))
        .route(&format!("{PLANS}/{{planId}}/self-pay"), post(self_pay))
        .route(&format!("{PLANS}/{{planId}}/dispatch-lock"), post(lock))
        .route(
            &format!("{PLANS}/{{planId}}/legs/{{position}}/resolution"),
            post(resolve),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/sponsor-allowance",
            put(set_allowance),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/settlement-adapters",
            put(set_adapter),
        )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LegInput {
    recipient: String,
    network: String,
    fixed: Option<String>,
    bps: Option<u32>,
    /// Set for a deposit leg: the fewest shares the recipient must receive.
    min_shares: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PlanInput {
    asset: String,
    network: String,
    net: String,
    fee_cap: String,
    sponsor_atoms: String,
    legs: Vec<LegInput>,
}

/// One stored leg. `state` comes from chain observations, `resolution` from an admin.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredLeg {
    leg_id: String,
    recipient: String,
    fixed: Option<String>,
    bps: Option<u32>,
    min_shares: Option<String>,
    amount: String,
    state: String,
    reason: Option<String>,
    resolution: Option<String>,
}

fn rejected(e: PlanError, trace: &str) -> ApiError {
    use PlanError as E;
    let mut out = match e {
        E::ApprovalDigestMismatch
        | E::SponsorExhausted
        | E::SponsorAlreadyReserved
        | E::AdapterNotRegistered
        | E::AdapterMismatch
        | E::ClosedLeg
        | E::LegNotRejected
        | E::AlreadyResolved
        | E::AmendAfterDispatch => crate::treasury::state_conflict(trace),
        _ => ApiError::invalid_request(trace),
    };
    out.body.message = format!("{e:?}");
    out
}

fn conflict(reason: &str, trace: &str) -> ApiError {
    let mut out = crate::treasury::state_conflict(trace);
    out.body.message = reason.to_owned();
    out
}

fn atoms(raw: &str, trace: &str) -> Result<u128, ApiError> {
    parse_canonical_amount(raw).map_err(|_| ApiError::invalid_amount(trace))
}

/// Canonical form, so the same destination cannot appear twice in different spellings.
fn recipient(network: &str, raw: &str, trace: &str) -> Result<String, ApiError> {
    let ok = match network {
        "stellar:testnet" => (is_valid_stellar_strkey(raw, 'G')
            || is_valid_stellar_strkey(raw, 'C'))
        .then(|| raw.to_owned()),
        _ => parse_evm_bytes(raw)
            .filter(|b| b.iter().any(|x| *x != 0))
            .map(|_| raw.to_ascii_lowercase()),
    };
    ok.ok_or_else(|| ApiError::invalid_request(trace))
}

/// Validate and allocate. Returns the stored legs and the digest approvals bind to.
fn build(
    p: &PlanInput,
    treasury: &str,
    revision: i32,
    trace: &str,
) -> Result<(Vec<StoredLeg>, String), ApiError> {
    if !["stellar:testnet", "eip155:11155111"].contains(&p.network.as_str())
        || p.asset.is_empty()
        || p.asset.len() > 150
    {
        return Err(ApiError::invalid_request(trace));
    }
    let net = atoms(&p.net, trace)?;
    if net == 0 {
        return Err(ApiError::invalid_amount(trace));
    }
    let mut legs = Vec::with_capacity(p.legs.len().min(6));
    for l in p.legs.iter().take(6) {
        let amount = match (&l.fixed, l.bps) {
            (Some(a), None) => LegAmount::Fixed(atoms(a, trace)?),
            (None, Some(b)) => LegAmount::Bps(b),
            _ => return Err(ApiError::invalid_request(trace)),
        };
        if let Some(m) = &l.min_shares {
            atoms(m, trace)?;
        }
        legs.push(Leg {
            recipient: recipient(&l.network, &l.recipient, trace)?,
            network: l.network.clone(),
            amount,
        });
    }
    validate_legs(&legs, &p.network).map_err(|e| rejected(e, trace))?;
    let amounts = allocate_legs(net, &legs).map_err(|e| rejected(e, trace))?;
    if amounts.contains(&0) {
        return Err(rejected(PlanError::ZeroAmount, trace));
    }
    let plan = SettlementPlan {
        asset: p.asset.clone(),
        legs,
        fee_cap: atoms(&p.fee_cap, trace)?,
        sponsor_atoms: atoms(&p.sponsor_atoms, trace)?,
    };
    // `plan_digest` covers neither the net, the treasury nor the share minimums, so bind them here,
    // with the revision.
    let mut parts = vec![
        plan_digest(&plan),
        treasury.to_owned(),
        revision.to_string(),
        p.network.clone(),
        net.to_string(),
    ];
    parts.extend(
        p.legs
            .iter()
            .map(|l| l.min_shares.clone().unwrap_or_default()),
    );
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    let digest = derive_scoped_hash(b"orbitra:b06:plan:v1", &refs);
    let stored = plan
        .legs
        .iter()
        .zip(&p.legs)
        .zip(amounts)
        .enumerate()
        .map(|(i, ((leg, input), amount))| StoredLeg {
            leg_id: plan_leg_id(&digest, i),
            recipient: leg.recipient.clone(),
            fixed: input.fixed.clone(),
            bps: input.bps,
            min_shares: input.min_shares.clone(),
            amount: amount.to_string(),
            state: "PENDING".to_owned(),
            reason: None,
            resolution: None,
        })
        .collect();
    Ok((stored, digest))
}

const PLAN_SELECT: &str =
    "SELECT id::text AS id, asset, network, net::text AS net, fee_cap::text AS fee_cap, \
     sponsor_atoms::text AS sponsor_atoms, legs, digest, revision, dispatch, adapter, edited_by::text AS edited_by, \
     body_hash FROM orb_settlement_plan WHERE org_id = $1::uuid AND treasury_id = $2::uuid";

/// The plan row, locked for the rest of the transaction.
async fn locked_plan(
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
        "{PLAN_SELECT} AND id = $3::uuid FOR UPDATE"
    )))
    .bind(org)
    .bind(treasury)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_err("plan", trace))?
    .ok_or_else(|| ApiError::not_found(trace))
}

fn legs_of(row: &PgRow, trace: &str) -> Result<Vec<StoredLeg>, ApiError> {
    serde_json::from_value(row.get::<Value, _>("legs"))
        .map_err(|_| ApiError::dependency_unavailable(trace))
}

async fn plan_json(
    tx: &mut Transaction<'_, Postgres>,
    org: &str,
    treasury: &str,
    id: &str,
    trace: &str,
) -> Result<Value, ApiError> {
    let r = locked_plan(tx, org, treasury, id, trace).await?;
    let approvals: Vec<String> = sqlx::query_scalar(
        "SELECT approver::text FROM orb_settlement_approval \
         WHERE org_id = $1::uuid AND plan_id = $2::uuid AND digest = $3 ORDER BY approver",
    )
    .bind(org)
    .bind(id)
    .bind(r.get::<String, _>("digest"))
    .fetch_all(&mut **tx)
    .await
    .map_err(db_err("approvals", trace))?;
    Ok(json!({
        "id": r.get::<String, _>("id"),
        "treasuryId": treasury,
        "asset": r.get::<String, _>("asset"),
        "network": r.get::<String, _>("network"),
        "net": r.get::<String, _>("net"),
        "feeCap": r.get::<String, _>("fee_cap"),
        "sponsorAtoms": r.get::<String, _>("sponsor_atoms"),
        "digest": r.get::<String, _>("digest"),
        "dispatch": r.get::<String, _>("dispatch"),
        "adapter": r.get::<Option<Value>, _>("adapter"),
        "approvals": approvals,
        "legs": r.get::<Value, _>("legs"),
        "grantsAuthority": false,
    }))
}

/// Answer with the plan as stored, then commit.
async fn done(
    mut tx: Transaction<'static, Postgres>,
    b: &Begun,
    id: &str,
    status: StatusCode,
) -> Result<Response, ApiError> {
    let body = plan_json(&mut tx, b.org(), b.treasury(), id, &b.trace).await?;
    tx.commit().await.map_err(db_err("commit", &b.trace))?;
    Ok(json_private_response(status, &body))
}

/// Check the sponsor allowance against what other plans already reserve. The allowance row is locked,
/// so two plans cannot both take the last atoms.
async fn reserve_sponsor(
    tx: &mut Transaction<'_, Postgres>,
    b: &Begun,
    plan_id: &str,
    wanted: u128,
) -> Result<(), ApiError> {
    if wanted == 0 {
        return Ok(());
    }
    let t = &b.trace;
    let allowance: Option<String> = sqlx::query_scalar(
        "SELECT allowance::text FROM orb_sponsor_allowance \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid FOR UPDATE",
    )
    .bind(b.org())
    .bind(b.treasury())
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_err("allowance", t))?;
    let used: String = sqlx::query_scalar(
        "SELECT coalesce(sum(sponsor_atoms), 0)::text FROM orb_settlement_plan \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND id <> $3::uuid",
    )
    .bind(b.org())
    .bind(b.treasury())
    .bind(plan_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(db_err("reserved", t))?;
    let free = atoms(allowance.as_deref().unwrap_or("0"), t)?.saturating_sub(atoms(&used, t)?);
    Sponsorship {
        allowance: free,
        ..Default::default()
    }
    .reserve(&SettlementPlan {
        asset: String::new(),
        legs: Vec::new(),
        fee_cap: 0,
        sponsor_atoms: wanted,
    })
    .map_err(|e| rejected(e, t))
}

async fn create(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let t = &b.trace;
    let p: PlanInput = b.body()?;
    let (legs, digest) = build(&p, b.treasury(), 0, t)?;
    let body_hash = hex_prefixed(&b.ctx.fingerprint);
    let mut tx = b.tx().await?;
    let repeat = sqlx::query(
        "SELECT id::text AS id, body_hash FROM orb_settlement_plan \
         WHERE org_id = $1::uuid AND created_by = $2::uuid AND idem_key = $3",
    )
    .bind(b.org())
    .bind(&b.ctx.session.user.id)
    .bind(b.ctx.idem_key.as_deref())
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err("repeat", t))?;
    if let Some(r) = repeat {
        if r.get::<String, _>("body_hash") != body_hash {
            return Err(ApiError::idempotency_mismatch(t));
        }
        let id: String = r.get("id");
        return done(tx, &b, &id, StatusCode::CREATED).await;
    }
    let id = b.auth.new_uuid();
    let sponsor = atoms(&p.sponsor_atoms, t)?;
    reserve_sponsor(&mut tx, &b, &id, sponsor).await?;
    sqlx::query(
        "INSERT INTO orb_settlement_plan (id, org_id, treasury_id, asset, network, net, fee_cap, \
           sponsor_atoms, legs, digest, edited_by, created_by, idem_key, body_hash, created_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6::numeric, $7::numeric, $8::numeric, $9, $10, \
           $11::uuid, $11::uuid, $12, $13, $14::timestamptz)",
    )
    .bind(&id)
    .bind(b.org())
    .bind(b.treasury())
    .bind(&p.asset)
    .bind(&p.network)
    .bind(&p.net)
    .bind(&p.fee_cap)
    .bind(sponsor.to_string())
    .bind(json!(legs))
    .bind(&digest)
    .bind(&b.ctx.session.user.id)
    .bind(b.ctx.idem_key.as_deref())
    .bind(&body_hash)
    .bind(format_utc_rfc3339(b.now))
    .execute(&mut *tx)
    .await
    .map_err(db_err("insert", t))?;
    done(tx, &b, &id, StatusCode::CREATED).await
}

async fn read(
    State(state): State<AppState>,
    Path((treasury_id, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let (backend, org, _) = reader(&state, &headers, &treasury_id, &t).await?;
    let mut tx = org_tx(backend, &org, &t).await?;
    let body = plan_json(&mut tx, &org, &treasury_id, &id, &t).await?;
    Ok(json_private_response(StatusCode::OK, &body))
}

/// Every plan change names the digest it was decided on.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Bound {
    digest: String,
}

/// Lock the plan and require that the caller saw its current digest.
async fn current(
    tx: &mut Transaction<'_, Postgres>,
    b: &Begun,
    id: &str,
    digest: &str,
) -> Result<PgRow, ApiError> {
    let row = locked_plan(tx, b.org(), b.treasury(), id, &b.trace).await?;
    if row.get::<String, _>("digest") != digest {
        return Err(rejected(PlanError::ApprovalDigestMismatch, &b.trace));
    }
    Ok(row)
}

async fn approve(
    State(state): State<AppState>,
    Path((treasury_id, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let body: Bound = b.body()?;
    let mut tx = b.tx().await?;
    let row = current(&mut tx, &b, &id, &body.digest).await?;
    if row.get::<String, _>("edited_by") == b.ctx.session.user.id {
        return Err(conflict("SelfApproval", &b.trace));
    }
    sqlx::query(
        "INSERT INTO orb_settlement_approval (org_id, plan_id, digest, approver, approved_at) \
         VALUES ($1::uuid, $2::uuid, $3, $4::uuid, $5::timestamptz) ON CONFLICT DO NOTHING",
    )
    .bind(b.org())
    .bind(&id)
    .bind(&body.digest)
    .bind(&b.ctx.session.user.id)
    .bind(format_utc_rfc3339(b.now))
    .execute(&mut *tx)
    .await
    .map_err(db_err("approve", &b.trace))?;
    done(tx, &b, &id, StatusCode::OK).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Amend {
    digest: String,
    plan: PlanInput,
}

/// Replace a plan that cannot have been dispatched. The new digest has no approvals.
async fn replace(
    mut tx: Transaction<'static, Postgres>,
    b: &Begun,
    id: &str,
    revision: i32,
    p: &PlanInput,
) -> Result<Response, ApiError> {
    let t = &b.trace;
    let revision = revision
        .checked_add(1)
        .ok_or_else(|| conflict("RevisionExhausted", t))?;
    let (legs, digest) = build(p, b.treasury(), revision, t)?;
    let sponsor = atoms(&p.sponsor_atoms, t)?;
    reserve_sponsor(&mut tx, b, id, sponsor).await?;
    sqlx::query(
        "UPDATE orb_settlement_plan SET sponsor_atoms = $3::numeric, legs = $4, digest = $5, \
           edited_by = $6::uuid, revision = $7 WHERE org_id = $1::uuid AND id = $2::uuid AND dispatch = 'NONE'",
    )
    .bind(b.org())
    .bind(id)
    .bind(sponsor.to_string())
    .bind(json!(legs))
    .bind(&digest)
    .bind(&b.ctx.session.user.id)
    .bind(revision)
    .execute(&mut *tx)
    .await
    .map_err(db_err("amend", t))?;
    done(tx, b, id, StatusCode::OK).await
}

/// Legs, sponsor and share minimums may change. Asset, network, net and fee cap need a new plan.
async fn amend(
    State(state): State<AppState>,
    Path((treasury_id, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let body: Amend = b.body()?;
    let mut tx = b.tx().await?;
    let row = current(&mut tx, &b, &id, &body.digest).await?;
    if row.get::<String, _>("dispatch") != "NONE" {
        return Err(rejected(PlanError::AmendAfterDispatch, &b.trace));
    }
    let p = &body.plan;
    let fixed = [
        ("asset", &p.asset),
        ("network", &p.network),
        ("net", &p.net),
        ("fee_cap", &p.fee_cap),
    ];
    if fixed.iter().any(|(c, v)| row.get::<String, _>(*c) != **v) {
        return Err(ApiError::invalid_request(&b.trace));
    }
    replace(tx, &b, &id, row.get("revision"), p).await
}

/// Drop sponsorship: the reservation is released once, and the approvals die with the old digest.
async fn self_pay(
    State(state): State<AppState>,
    Path((treasury_id, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let body: Bound = b.body()?;
    let mut tx = b.tx().await?;
    let row = current(&mut tx, &b, &id, &body.digest).await?;
    if row.get::<String, _>("dispatch") != "NONE" {
        return Err(rejected(PlanError::AmendAfterDispatch, &b.trace));
    }
    if row.get::<String, _>("sponsor_atoms") == "0" {
        return Err(conflict("NotSponsored", &b.trace));
    }
    let network: String = row.get("network");
    let p = PlanInput {
        asset: row.get("asset"),
        net: row.get("net"),
        fee_cap: row.get("fee_cap"),
        sponsor_atoms: "0".to_owned(),
        legs: legs_of(&row, &b.trace)?
            .into_iter()
            .map(|l| LegInput {
                recipient: l.recipient,
                network: network.clone(),
                fixed: l.fixed,
                bps: l.bps,
                min_shares: l.min_shares,
            })
            .collect(),
        network,
    };
    replace(tx, &b, &id, row.get("revision"), &p).await
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Adapter {
    address: String,
    code_hash: String,
    version: u32,
    operation: String,
}

impl Adapter {
    fn id(&self) -> AdapterId {
        AdapterId {
            address: self.address.clone(),
            code_hash: self.code_hash.clone(),
            version: self.version,
            operation: self.operation.clone(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SetAdapter {
    adapter: Adapter,
    registered: bool,
}

/// Unregistering blocks new locks only. Plans already locked keep their adapter and their claims.
async fn set_adapter(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let t = &b.trace;
    let body: SetAdapter = b.body()?;
    let a = &body.adapter;
    nonzero_hash(&a.code_hash, t)?;
    if a.address.is_empty()
        || a.address.len() > 128
        || a.operation.is_empty()
        || a.operation.len() > 40
        || !a
            .operation
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c == b'_')
    {
        return Err(ApiError::invalid_request(t));
    }
    let mut tx = b.tx().await?;
    sqlx::query(
        "INSERT INTO orb_settlement_adapter (org_id, treasury_id, address, code_hash, version, operation, \
           registered, updated_by, updated_at) \
         VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6, $7, $8::uuid, $9::timestamptz) \
         ON CONFLICT (org_id, treasury_id, address, code_hash, version, operation) \
         DO UPDATE SET registered = EXCLUDED.registered, updated_by = EXCLUDED.updated_by, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(b.org())
    .bind(b.treasury())
    .bind(&a.address)
    .bind(&a.code_hash)
    .bind(i64::from(a.version))
    .bind(&a.operation)
    .bind(body.registered)
    .bind(&b.ctx.session.user.id)
    .bind(format_utc_rfc3339(b.now))
    .execute(&mut *tx)
    .await
    .map_err(db_err("adapter", t))?;
    tx.commit().await.map_err(db_err("commit", t))?;
    Ok(json_private_response(
        StatusCode::OK,
        &json!({"adapter": a, "registered": body.registered}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Allowance {
    allowance: String,
}

async fn set_allowance(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let t = &b.trace;
    let body: Allowance = b.body()?;
    atoms(&body.allowance, t)?;
    let mut tx = b.tx().await?;
    sqlx::query(
        "INSERT INTO orb_sponsor_allowance (org_id, treasury_id, allowance, updated_by, updated_at) \
         VALUES ($1::uuid, $2::uuid, $3::numeric, $4::uuid, $5::timestamptz) \
         ON CONFLICT (org_id, treasury_id) DO UPDATE SET allowance = EXCLUDED.allowance, \
           updated_by = EXCLUDED.updated_by, updated_at = EXCLUDED.updated_at",
    )
    .bind(b.org())
    .bind(b.treasury())
    .bind(&body.allowance)
    .bind(&b.ctx.session.user.id)
    .bind(format_utc_rfc3339(b.now))
    .execute(&mut *tx)
    .await
    .map_err(db_err("allowance", t))?;
    tx.commit().await.map_err(db_err("commit", t))?;
    Ok(json_private_response(
        StatusCode::OK,
        &json!({"allowance": body.allowance}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Lock {
    digest: String,
    adapter: Adapter,
}

/// Mark that a dispatch may happen from now on. Needs a second admin's approval of this digest and a
/// registered adapter. One-way: the plan and its sponsor reservation cannot change afterwards.
async fn lock(
    State(state): State<AppState>,
    Path((treasury_id, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let t = &b.trace;
    let body: Lock = b.body()?;
    let mut tx = b.tx().await?;
    let row = current(&mut tx, &b, &id, &body.digest).await?;
    if row.get::<String, _>("dispatch") != "NONE" {
        return if row.get::<Option<Value>, _>("adapter") == Some(json!(body.adapter)) {
            done(tx, &b, &id, StatusCode::OK).await
        } else {
            Err(conflict("AlreadyLocked", t))
        };
    }
    let approvals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM orb_settlement_approval \
         WHERE org_id = $1::uuid AND plan_id = $2::uuid AND digest = $3",
    )
    .bind(b.org())
    .bind(&id)
    .bind(&body.digest)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err("approvals", t))?;
    if approvals == 0 {
        return Err(conflict("NotApproved", t));
    }
    let mut registry = AdapterRegistry::default();
    for r in sqlx::query(
        "SELECT address, code_hash, version, operation FROM orb_settlement_adapter \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND registered FOR SHARE",
    )
    .bind(b.org())
    .bind(b.treasury())
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err("registry", t))?
    {
        registry.register(&AdapterId {
            address: r.get("address"),
            code_hash: r.get("code_hash"),
            version: u32::try_from(r.get::<i64, _>("version"))
                .map_err(|_| ApiError::dependency_unavailable(t))?,
            operation: r.get("operation"),
        });
    }
    registry
        .can_dispatch(&body.adapter.id())
        .map_err(|e| rejected(e, t))?;
    sqlx::query(
        "UPDATE orb_settlement_plan SET dispatch = 'LOCKED', adapter = $3 \
         WHERE org_id = $1::uuid AND id = $2::uuid AND dispatch = 'NONE'",
    )
    .bind(b.org())
    .bind(&id)
    .bind(json!(body.adapter))
    .execute(&mut *tx)
    .await
    .map_err(db_err("lock", t))?;
    done(tx, &b, &id, StatusCode::OK).await
}

fn leg_state(leg: &StoredLeg) -> LegState {
    match (leg.state.as_str(), leg.resolution.as_deref()) {
        ("APPLIED", _) => LegState::Applied,
        (_, Some("RETRY")) => LegState::Retried,
        (_, Some(_)) => LegState::Reclaimed,
        ("REJECTED", None) => LegState::Rejected,
        _ => LegState::Pending,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Choice {
    Retry,
    Reclaim,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Resolve {
    digest: String,
    action: Choice,
}

/// Claim the one recovery slot of a rejected leg. It records the choice, not that money moved.
// shortcut: a claimed slot is never released; release it from a chain observer once multi-leg
// recovery contracts exist.
async fn resolve(
    State(state): State<AppState>,
    Path((treasury_id, id, position)): Path<(String, String, usize)>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let t = &b.trace;
    let body: Resolve = b.body()?;
    let mut tx = b.tx().await?;
    let row = current(&mut tx, &b, &id, &body.digest).await?;
    let mut legs = legs_of(&row, t)?;
    let leg = legs
        .get_mut(position)
        .ok_or_else(|| ApiError::not_found(t))?;
    let retry = matches!(body.action, Choice::Retry);
    let action = if retry { "RETRY" } else { "RECLAIM" };
    resolve_leg(&mut leg_state(leg), retry).map_err(|e| rejected(e, t))?;
    leg.resolution = Some(action.to_owned());
    store_legs(&mut tx, b.org(), &id, &legs, t).await?;
    done(tx, &b, &id, StatusCode::OK).await
}

async fn store_legs(
    tx: &mut Transaction<'_, Postgres>,
    org: &str,
    id: &str,
    legs: &[StoredLeg],
    trace: &str,
) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE orb_settlement_plan SET legs = $3 WHERE org_id = $1::uuid AND id = $2::uuid",
    )
    .bind(org)
    .bind(id)
    .bind(json!(legs))
    .execute(&mut **tx)
    .await
    .map_err(db_err("legs", trace))?;
    Ok(())
}

/// Chain-derived result of one leg.
#[allow(dead_code)]
pub enum LegResult {
    Applied,
    Rejected,
    /// A deposit leg: applied only if the outcome passes, otherwise the original claim stays.
    Action(ActionObservation),
}

/// Record a leg result. Applied legs are immutable, and nothing applies before the dispatch lock or
/// after the leg was claimed for reclaim. Returns the reason when the leg ends up rejected.
// shortcut: no multi-leg contract emits these yet, so only tests call this.
#[allow(dead_code)]
pub async fn observe_leg(
    backend: &crate::treasury::BackendState,
    org: &str,
    treasury: &str,
    plan_id: &str,
    position: usize,
    result: LegResult,
    trace: &str,
) -> Result<Option<String>, ApiError> {
    let mut tx = org_tx(backend, org, trace).await?;
    let row = locked_plan(&mut tx, org, treasury, plan_id, trace).await?;
    if row.get::<String, _>("dispatch") != "LOCKED" {
        return Err(conflict("NotDispatched", trace));
    }
    let mut legs = legs_of(&row, trace)?;
    let leg = legs
        .get_mut(position)
        .ok_or_else(|| ApiError::not_found(trace))?;
    let reason = match result {
        LegResult::Rejected => Some("REJECTED".to_owned()),
        LegResult::Applied if leg.min_shares.is_some() => {
            return Err(conflict("ActionOutcomeRequired", trace))
        }
        LegResult::Applied => None,
        LegResult::Action(o) => {
            let min = leg
                .min_shares
                .as_deref()
                .ok_or_else(|| conflict("NotAnActionLeg", trace))?;
            check_action_outcome(
                atoms(min, trace)?,
                &leg.recipient,
                atoms(&leg.amount, trace)?,
                &o,
            )
            .err()
            .map(|e| format!("{e:?}"))
        }
    };
    let next = if reason.is_none() {
        "APPLIED"
    } else {
        "REJECTED"
    };
    if leg.state == next {
        return Ok(leg.reason.clone());
    }
    let allowed = match leg_state(leg) {
        LegState::Pending => true,
        // A claimed retry is the one way a rejected leg can still apply.
        LegState::Retried => next == "APPLIED",
        _ => false,
    };
    if !allowed {
        return Err(rejected(PlanError::ClosedLeg, trace));
    }
    leg.state = next.to_owned();
    leg.reason = reason.clone();
    store_legs(&mut tx, org, plan_id, &legs, trace).await?;
    tx.commit().await.map_err(db_err("commit", trace))?;
    Ok(reason)
}

#[cfg(test)]
#[path = "../../../tests/e06/B06.rs"]
mod tests;
