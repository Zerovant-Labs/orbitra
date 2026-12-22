//! C05-service: mandated funding pools (LIQ-01..05) and replenishment proposals (LIQ-06).
//!
//! Nothing here moves or authorizes money. A pool records a plan; only a finalized chain
//! observation may set a commitment to COMMITTED or SUBMISSION_UNKNOWN, and no route does.

use crate::auth::{is_valid_asset_id, ApiError, Permission};
use crate::b08::{amount, db, held, secs, uuid, Call, Tx};
use crate::c02::balances;
use crate::treasury::{check_treasury_exists, AppState};
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use orbitra_agent::replenish::Gate;
use orbitra_settlement::ledger::{
    allocate_weighted, redistribute_shortfall, Mandate, PoolError, PoolPlan,
};
use orbitra_settlement::recovery::{evaluate_funding, CommitmentState, FundingDecision};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

pub fn routes() -> axum::Router<AppState> {
    const BASE: &str = "/api/v1/treasuries/{treasury_id}";
    axum::Router::new()
        .route(&format!("{BASE}/funding-mandates"), post(mandate))
        .route(
            &format!("{BASE}/funding-mandates/{{id}}/revoke"),
            post(revoke),
        )
        .route(&format!("{BASE}/funding-pools"), post(pool))
        .route(
            &format!("{BASE}/funding-pools/{{id}}/evaluate"),
            post(evaluate),
        )
        .route(&format!("{BASE}/replenishments"), post(replenish))
}

macro_rules! authorized {
    ($state:expr, $tre:expr, $req:expr, $perm:expr, $op:expr) => {
        match Call::write(&$state, &$tre, $req, $perm, $op).await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        }
    };
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewMandate {
    account_id: String,
    asset: String,
    weight: u32,
    cap: String,
    allowance: String,
    redistribute_consent: bool,
}

async fn mandate(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, NewMandate) =
        authorized!(state, tre, req, Permission::Admin, "funding.mandate");
    uuid(&b.account_id, &c.t)?;
    if !is_valid_asset_id(&b.asset) || b.weight == 0 {
        return Err(ApiError::invalid_request(&*c.t));
    }
    let (cap, allowance) = (amount(&b.cap, &c.t)?, amount(&b.allowance, &c.t)?);
    let id = c.auth.new_uuid();
    let mut tx = c.tx().await?;
    let done = db(
        sqlx::query(
            "INSERT INTO orb_funding_mandate (id, org_id, treasury_id, account_id, asset, weight, cap, allowance, redistribute_consent) \
             SELECT $1::uuid, $2::uuid, $3::uuid, id, $5, $6, $7::numeric, $8::numeric, $9 \
             FROM orb_account_binding WHERE id = $4::uuid AND treasury_id = $3::uuid AND enabled",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.account_id)
        .bind(&b.asset)
        .bind(i64::from(b.weight))
        .bind(cap.to_string())
        .bind(allowance.to_string())
        .bind(b.redistribute_consent)
        .execute(&mut *tx)
        .await,
        &c.t,
    )?;
    if done.rows_affected() == 0 {
        return Err(ApiError::not_found(&*c.t));
    }
    db(tx.commit().await, &c.t)?;
    c.audit("funding.mandate_created", &id);
    Ok(c.reply(StatusCode::CREATED, json!({"id": id})))
}

async fn revoke(
    State(state): State<AppState>,
    Path((tre, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, ()): (Call, ()) = authorized!(state, tre, req, Permission::Admin, "funding.revoke");
    uuid(&id, &c.t)?;
    let mut tx = c.tx().await?;
    let done = db(
        sqlx::query(
            "UPDATE orb_funding_mandate SET revoked_at = coalesce(revoked_at, $3) \
             WHERE id = $1::uuid AND treasury_id = $2::uuid",
        )
        .bind(&id)
        .bind(&c.tre)
        .bind(secs(c.now(), &c.t)?)
        .execute(&mut *tx)
        .await,
        &c.t,
    )?;
    if done.rows_affected() == 0 {
        return Err(ApiError::not_found(&*c.t));
    }
    db(tx.commit().await, &c.t)?;
    c.audit("funding.mandate_revoked", &id);
    Ok(c.reply(StatusCode::OK, json!({"id": id, "revoked": true})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewPool {
    asset: String,
    amount: String,
    deadline: u64,
    mandates: Vec<String>,
}

fn refused(e: PoolError, t: &str) -> ApiError {
    let why = match e {
        PoolError::Revoked(_) => "A funding mandate is revoked.",
        PoolError::AssetMismatch(_) => "A funding mandate is bound to another asset.",
        PoolError::DuplicateContributor(_) => "A contributor is listed twice.",
        PoolError::InsufficientLeftoverCapacity { .. } => {
            "The shortfall has no consenting leftover capacity."
        }
        _ => "The pool cannot be planned.",
    };
    held(why, "Change the mandates or the amount.", t)
}

/// The listed mandates with what is still spendable: every commitment not unwound counts against the
/// account's observed balance and against the mandate's allowance and cap.
async fn mandates(
    c: &Call,
    tx: &mut Tx,
    ids: &[String],
) -> Result<Vec<(String, Mandate)>, ApiError> {
    let seen = balances(c, tx).await?;
    let mut out = Vec::new();
    for id in ids {
        uuid(id, &c.t)?;
        let r = db(
            sqlx::query(
                "SELECT m.account_id::text AS account, a.address, m.asset, m.weight, m.cap::text AS cap, \
                 m.allowance::text AS allowance, m.redistribute_consent AS consent, \
                 (m.revoked_at IS NOT NULL OR NOT a.enabled) AS revoked, \
                 COALESCE((SELECT SUM(p.amount) FROM orb_pool_commitment p JOIN orb_funding_mandate o ON o.id = p.mandate_id \
                   WHERE o.account_id = m.account_id AND o.asset = m.asset AND p.state <> 'UNWOUND'), 0)::text AS reserved, \
                 COALESCE((SELECT SUM(p.amount) FROM orb_pool_commitment p \
                   WHERE p.mandate_id = m.id AND p.state <> 'UNWOUND'), 0)::text AS used \
                 FROM orb_funding_mandate m JOIN orb_account_binding a ON a.id = m.account_id \
                 WHERE m.id = $1::uuid AND m.treasury_id = $2::uuid",
            )
            .bind(id)
            .bind(&c.tre)
            .fetch_optional(&mut **tx)
            .await,
            &c.t,
        )?
        .ok_or_else(|| ApiError::not_found(&*c.t))?;
        let (account, asset): (String, String) = (r.get("account"), r.get("asset"));
        let number = |k: &str| {
            r.get::<&str, _>(k)
                .parse::<u128>()
                .map_err(|_| ApiError::invalid_amount(&*c.t))
        };
        let observed = seen
            .iter()
            .find(|o| o.account == account && o.asset == asset)
            .map_or(0, |o| o.units);
        out.push((
            id.clone(),
            Mandate {
                source: r.get("address"),
                weight: r.get::<i64, _>("weight") as u128,
                balance: observed.saturating_sub(number("reserved")?),
                // The cap is read as cumulative, the narrower reading.
                allowance: number("allowance")?.saturating_sub(number("used")?),
                cap: number("cap")?.saturating_sub(number("used")?),
                redistribute_consent: r.get("consent"),
                revoked: r.get("revoked"),
                contributor: account,
                asset,
            },
        ));
    }
    Ok(out)
}

async fn pool(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, NewPool) =
        authorized!(state, tre, req, Permission::HumanWrite, "funding.pool");
    let total = amount(&b.amount, &c.t)?;
    let deadline = secs(b.deadline, &c.t)?;
    if !is_valid_asset_id(&b.asset) || b.deadline <= c.now() || b.mandates.len() > 32 {
        return Err(ApiError::invalid_request(&*c.t));
    }
    let mut tx = c.tx().await?;
    // Two pools must not both read the same remaining capacity, on this instance or another.
    db(
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('orbitra.pool:' || $1, 0))")
            .bind(&c.tre)
            .execute(&mut *tx)
            .await,
        &c.t,
    )?;
    let found = mandates(&c, &mut tx, &b.mandates).await?;
    let list: Vec<Mandate> = found.iter().map(|m| m.1.clone()).collect();
    let plan: PoolPlan = allocate_weighted(&list, &b.asset, total)
        .and_then(|p| redistribute_shortfall(&p, &list))
        .map_err(|e| refused(e, &c.t))?;
    let id = c.auth.new_uuid();
    db(
        sqlx::query(
            "INSERT INTO orb_funding_pool (id, org_id, treasury_id, asset, amount, deadline) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::numeric, $6)",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.asset)
        .bind(total.to_string())
        .bind(deadline)
        .execute(&mut *tx)
        .await,
        &c.t,
    )?;
    let mut allocations = Vec::new();
    for (account, units) in &plan.allocations {
        let mandate = &found
            .iter()
            .find(|m| &m.1.contributor == account)
            .expect("planned")
            .0;
        db(
            sqlx::query(
                "INSERT INTO orb_pool_commitment (pool_id, mandate_id, org_id, amount, state) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::numeric, 'PLANNED')",
            )
            .bind(&id)
            .bind(mandate)
            .bind(&c.org)
            .bind(units.to_string())
            .execute(&mut *tx)
            .await,
            &c.t,
        )?;
        allocations.push(json!({"mandateId": mandate, "amount": units.to_string()}));
    }
    db(tx.commit().await, &c.t)?;
    c.audit("funding.pool_planned", &id);
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"id": id, "asset": b.asset, "amount": total.to_string(), "allocations": allocations}),
    ))
}

/// Re-read mandates, then decide on observed commitments. A missed deadline unwinds each eligible
/// commitment once; an unknown submission stays held.
async fn evaluate(
    State(state): State<AppState>,
    Path((tre, id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, ()): (Call, ()) =
        authorized!(state, tre, req, Permission::HumanWrite, "funding.evaluate");
    uuid(&id, &c.t)?;
    let mut tx = c.tx().await?;
    let head = db(
        sqlx::query(
            "SELECT asset, amount::text AS amount, deadline FROM orb_funding_pool \
             WHERE id = $1::uuid AND treasury_id = $2::uuid",
        )
        .bind(&id)
        .bind(&c.tre)
        .fetch_optional(&mut *tx)
        .await,
        &c.t,
    )?
    .ok_or_else(|| ApiError::not_found(&*c.t))?;
    let asset: String = head.get("asset");
    let threshold = amount(head.get("amount"), &c.t)?;
    let deadline = head.get::<i64, _>("deadline") as u64;
    let rows = db(
        sqlx::query(
            "SELECT p.mandate_id::text AS mandate, p.amount::text AS amount, p.state, \
             (m.revoked_at IS NOT NULL OR NOT a.enabled) AS revoked FROM orb_pool_commitment p \
             JOIN orb_funding_mandate m ON m.id = p.mandate_id \
             JOIN orb_account_binding a ON a.id = m.account_id \
             WHERE p.pool_id = $1::uuid ORDER BY p.mandate_id",
        )
        .bind(&id)
        .fetch_all(&mut *tx)
        .await,
        &c.t,
    )?;
    let revoked = rows.iter().any(|r| r.get("revoked"));
    let mut commitments = Vec::new();
    for r in &rows {
        let state = match r.get::<&str, _>("state") {
            "COMMITTED" => CommitmentState::Committed,
            "SUBMISSION_UNKNOWN" => CommitmentState::SubmissionUnknown,
            "UNWOUND" => CommitmentState::Unwound,
            _ => continue,
        };
        commitments.push((r.get("mandate"), amount(r.get("amount"), &c.t)?, state));
    }
    // A revoked participant makes the threshold unreachable.
    let needed = if revoked { u128::MAX } else { threshold };
    let (decision, refunds) = evaluate_funding(&asset, &mut commitments, needed, deadline, c.now());
    for e in &refunds {
        db(
            sqlx::query(
                "INSERT INTO orb_pool_refund (pool_id, mandate_id, org_id, asset, amount) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::numeric)",
            )
            .bind(&id)
            .bind(&e.contributor)
            .bind(&c.org)
            .bind(&e.asset)
            .bind(e.amount.to_string())
            .execute(&mut *tx)
            .await,
            &c.t,
        )?;
    }
    if decision == FundingDecision::Blocked {
        // Nothing was submitted for a PLANNED share, so it is released without a refund.
        db(
            sqlx::query(
                "UPDATE orb_pool_commitment SET state = 'UNWOUND' \
                 WHERE pool_id = $1::uuid AND state IN ('PLANNED','COMMITTED')",
            )
            .bind(&id)
            .execute(&mut *tx)
            .await,
            &c.t,
        )?;
    }
    db(tx.commit().await, &c.t)?;
    c.audit("funding.evaluated", &id);
    let decision = match decision {
        _ if revoked && decision == FundingDecision::Pending => "REVOKED_HELD",
        FundingDecision::Pending => "PENDING",
        FundingDecision::Dispatch => "THRESHOLD_MET",
        FundingDecision::Blocked => "BLOCKED",
    };
    let refunds: Vec<Value> = refunds
        .iter()
        .map(|e| json!({"mandateId": e.contributor, "asset": e.asset, "amount": e.amount.to_string()}))
        .collect();
    Ok(c.reply(
        StatusCode::OK,
        json!({"decision": decision, "refunds": refunds, "authorizesSpend": false}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Floor {
    asset: String,
    floor: String,
}

async fn replenish(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, Floor) =
        authorized!(state, tre, req, Permission::HumanWrite, "funding.replenish");
    let floor = amount(&b.floor, &c.t)?;
    if !is_valid_asset_id(&b.asset) {
        return Err(ApiError::invalid_request(&*c.t));
    }
    let paused = check_treasury_exists(&c.backend, &c.org, &c.tre, &c.t)?
        .treasury
        .paused;
    let now = secs(c.now(), &c.t)?;
    let mut tx = c.tx().await?;
    let seen: Vec<u128> = balances(&c, &mut tx)
        .await?
        .into_iter()
        .filter(|o| o.asset == b.asset)
        .map(|o| o.units)
        .collect();
    if seen.is_empty() {
        return Err(held(
            "No fresh balance observation for this asset.",
            "Observe every account, then retry.",
            &c.t,
        ));
    }
    let balance = seen.iter().fold(0u128, |a, v| a.saturating_add(*v));
    let active: bool = db(
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM orb_policy_version WHERE treasury_id = $1::uuid AND state = 'ACTIVE')",
        )
        .bind(&c.tre)
        .fetch_one(&mut *tx)
        .await,
        &c.t,
    )?;
    // Minimum receipts of this asset still on the way to one of the treasury's own accounts.
    let pending: String = db(
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(q.minimum), 0)::text FROM orb_intent i JOIN orb_quote q ON q.id = i.quote_id \
             WHERE i.treasury_id = $1::uuid AND q.destination_asset = $2 \
             AND i.status IN ('SUBMISSION_UNKNOWN','SUBMITTED','FINALIZED','PENDING','DELAYED','DELIVERED') \
             AND q.beneficiary IN (SELECT address FROM orb_account_binding WHERE treasury_id = $1::uuid AND enabled)",
        )
        .bind(&c.tre)
        .bind(&b.asset)
        .fetch_one(&mut *tx)
        .await,
        &c.t,
    )?;
    let last: Option<i64> = db(
        sqlx::query_scalar(
            "SELECT max(proposed_at) FROM orb_replenishment WHERE treasury_id = $1::uuid AND asset = $2",
        )
        .bind(&c.tre)
        .bind(&b.asset)
        .fetch_one(&mut *tx)
        .await,
        &c.t,
    )?;
    let shortfall = Gate::after(last.map(|v| v as u64))
        .probe(
            &balance.to_string(),
            &pending,
            &floor.to_string(),
            active && !paused,
            c.now(),
        )
        .map_err(|_| ApiError::invalid_amount(&*c.t))?;
    let Some(shortfall) = shortfall else {
        return Ok(c.reply(StatusCode::OK, json!({"proposal": null})));
    };
    let id = c.auth.new_uuid();
    db(
        sqlx::query(
            "INSERT INTO orb_replenishment (id, org_id, treasury_id, asset, floor, shortfall, proposed_at) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::numeric, $6::numeric, $7)",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.asset)
        .bind(floor.to_string())
        .bind(shortfall.to_string())
        .bind(now)
        .execute(&mut *tx)
        .await,
        &c.t,
    )?;
    db(tx.commit().await, &c.t)?;
    c.audit("funding.replenishment_proposed", &id);
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"proposal": {"id": id, "asset": b.asset, "shortfall": shortfall.to_string()},
            "authorizesSpend": false}),
    ))
}
