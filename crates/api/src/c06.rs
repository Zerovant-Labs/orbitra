//! C06-service: stored balance forecasts (LIQ-09) scored against later observations (LIQ-12).
//! Advisory only: no authorization path reads this table, and weak evidence gives no number.
//!
//! Outflows are invoices outstanding and due by the horizon, plus allocations still HELD against later
//! invoices. The service knows no inbound allocations, so that model term is zero.

use crate::auth::{is_valid_asset_id, ApiError, Permission};
use crate::b08::{db, held, Call, Tx};
use crate::treasury::AppState;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use orbitra_agent::backtest::{judge, Verdict};
use orbitra_agent::forecast::{predict, score, Case};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

const DAY: i64 = 86_400;
/// Larger sums are refused, so error totals over a year of forecasts cannot overflow.
const MAX_UNITS: i128 = 10i128.pow(32);

pub fn routes() -> axum::Router<AppState> {
    axum::Router::new().route(
        "/api/v1/treasuries/{treasury_id}/forecasts",
        get(backtest).post(create),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Scope {
    asset: String,
    horizon_days: i32,
}

impl Scope {
    fn check(&self, t: &str) -> Result<(), ApiError> {
        if !is_valid_asset_id(&self.asset) || !(1..=90).contains(&self.horizon_days) {
            return Err(ApiError::invalid_request(t));
        }
        Ok(())
    }
}

fn units(s: &str, t: &str) -> Result<i128, ApiError> {
    s.parse::<i128>()
        .ok()
        .filter(|v| (0..MAX_UNITS).contains(v))
        .ok_or_else(|| {
            held(
                "Amount is out of forecasting range.",
                "No forecast is available for this asset.",
                t,
            )
        })
}

fn sum(values: &[String], t: &str) -> Result<i128, ApiError> {
    values
        .iter()
        .try_fold(0i128, |a, v| units(&(a + units(v, t)?).to_string(), t))
}

async fn create(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, Scope) =
        match Call::write(&state, &tre, req, Permission::HumanWrite, "forecast.create").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    b.check(&c.t)?;
    let now = i64::try_from(c.now()).map_err(|_| ApiError::invalid_request(&*c.t))?;
    let horizon = now + i64::from(b.horizon_days) * DAY;
    let mut tx = c.tx().await?;

    let rows = db(
        sqlx::query(
            "SELECT DISTINCT ON (account_id) account_id::text AS account, observed::text AS observed, \
             extract(epoch FROM observed_at)::bigint AS at FROM orb_balance_observation o \
             WHERE treasury_id = $1::uuid AND asset = $2 AND observed_at <= to_timestamp($3) \
             AND EXISTS (SELECT 1 FROM orb_account_binding a WHERE a.id = o.account_id AND a.enabled) \
             ORDER BY account_id, observed_at DESC, height DESC",
        )
        .bind(&c.tre)
        .bind(&b.asset)
        .bind(now)
        .fetch_all(&mut *tx)
        .await,
        &c.t,
    )?;
    if rows.is_empty() || rows.iter().any(|r| now - r.get::<i64, _>("at") > DAY) {
        return Err(held(
            "No fresh balance observation for this asset.",
            "Observe every account, then request the forecast again.",
            &c.t,
        ));
    }
    let accounts: Vec<String> = rows.iter().map(|r| r.get("account")).collect();
    let balances: Vec<String> = rows.iter().map(|r| r.get("observed")).collect();
    let balance = sum(&balances, &c.t)?;

    let outflows: String = db(
        sqlx::query_scalar(
            "SELECT (COALESCE((SELECT SUM(outstanding) FROM orb_invoice WHERE treasury_id = $1::uuid \
               AND asset = $2 AND due_at <= to_timestamp($3) AND state NOT IN ('PAID','CLOSED')), 0) \
             + COALESCE((SELECT SUM(a.amount) FROM orb_allocation a JOIN orb_invoice i ON i.id = a.invoice_id \
               WHERE a.treasury_id = $1::uuid AND i.asset = $2 AND i.due_at > to_timestamp($3) \
               AND a.state = 'HELD'), 0))::text",
        )
        .bind(&c.tre)
        .bind(&b.asset)
        .bind(horizon)
        .fetch_one(&mut *tx)
        .await,
        &c.t,
    )?;
    units(&outflows, &c.t)?;

    let id = c.auth.new_uuid();
    let done = db(
        sqlx::query(
            "INSERT INTO orb_forecast (id, org_id, treasury_id, asset, horizon_days, made_day, made_at, \
             horizon_at, accounts, balance, outflows) VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, \
             $7, $8, $9::uuid[], $10::numeric, $11::numeric) ON CONFLICT DO NOTHING",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.asset)
        .bind(b.horizon_days)
        .bind(now / DAY)
        .bind(now)
        .bind(horizon)
        .bind(&accounts)
        .bind(balance.to_string())
        .bind(&outflows)
        .execute(&mut *tx)
        .await,
        &c.t,
    )?;
    if done.rows_affected() == 0 {
        return Err(held(
            "A forecast for this asset and horizon was already recorded today.",
            "Read the recorded forecasts.",
            &c.t,
        ));
    }
    db(tx.commit().await, &c.t)?;
    c.audit("forecast.recorded", &id);
    // The number itself is only shown by the read, after the backtest allows it.
    Ok(c.reply(
        StatusCode::CREATED,
        json!({"id": id, "asset": b.asset, "horizonDays": b.horizon_days, "horizonAt": horizon,
            "balance": balance.to_string(), "outflows": outflows, "advisory": true}),
    ))
}

/// The first observation of every forecast account within a day after the horizon, or none.
async fn outcome(
    c: &Call,
    tx: &mut Tx,
    asset: &str,
    accounts: &[String],
    horizon: i64,
) -> Result<Option<i128>, ApiError> {
    let seen: Vec<String> = db(
        sqlx::query_scalar(
            "SELECT v FROM (SELECT DISTINCT ON (account_id) observed::text AS v \
             FROM orb_balance_observation WHERE treasury_id = $1::uuid AND asset = $2 \
             AND account_id = ANY($3::uuid[]) AND observed_at >= to_timestamp($4) \
             AND observed_at < to_timestamp($5) ORDER BY account_id, observed_at, height) o",
        )
        .bind(&c.tre)
        .bind(asset)
        .bind(accounts)
        .bind(horizon)
        .bind(horizon + DAY)
        .fetch_all(&mut **tx)
        .await,
        &c.t,
    )?;
    if seen.len() != accounts.len() {
        return Ok(None);
    }
    sum(&seen, &c.t).map(Some)
}

async fn backtest(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    Query(q): Query<Scope>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanRead).await?;
    q.check(&c.t)?;
    let mut tx = c.tx().await?;
    // shortcut: scores the latest 365 forecasts with one outcome query each; join them if it gets slow.
    let rows = db(
        sqlx::query(
            "SELECT id::text AS id, made_at, horizon_at, accounts::text[] AS accounts, \
             balance::text AS balance, outflows::text AS outflows FROM orb_forecast \
             WHERE treasury_id = $1::uuid AND asset = $2 AND horizon_days = $3 \
             ORDER BY made_at DESC LIMIT 365",
        )
        .bind(&c.tre)
        .bind(&q.asset)
        .bind(q.horizon_days)
        .fetch_all(&mut *tx)
        .await,
        &c.t,
    )?;
    let mut cases = Vec::new();
    let mut items = Vec::new();
    for r in &rows {
        let horizon: i64 = r.get("horizon_at");
        let accounts: Vec<String> = r.get("accounts");
        let actual = outcome(&c, &mut tx, &q.asset, &accounts, horizon).await?;
        let case = Case {
            asset: q.asset.clone(),
            balance: units(r.get("balance"), &c.t)?,
            due_invoices: units(r.get("outflows"), &c.t)?,
            unsettled_allocations: 0,
            actual: actual.unwrap_or_default(),
        };
        items.push((
            r.get::<String, _>("id"),
            r.get::<i64, _>("made_at"),
            horizon,
            predict(&case),
            actual,
        ));
        if actual.is_some() {
            cases.push(case);
        }
    }
    let s = score(&q.asset, &cases);
    let (n, model, baseline) = (s.n, s.model_abs_err, s.baseline_abs_err);
    let (advisory, reason) = match judge(s) {
        Verdict::Advisory(_) => (true, None),
        Verdict::Abstain(why) => (false, Some(why)),
    };
    let forecasts: Vec<Value> = items
        .into_iter()
        .map(|(id, made_at, horizon_at, predicted, actual)| {
            json!({"id": id, "madeAt": made_at, "horizonAt": horizon_at,
                "predicted": advisory.then(|| predicted.to_string()),
                "actual": actual.map(|a| a.to_string())})
        })
        .collect();
    Ok(c.reply(
        StatusCode::OK,
        json!({"asset": q.asset, "horizonDays": q.horizon_days, "advisory": true,
            "verdict": if advisory { "ADVISORY" } else { "ABSTAIN" }, "reason": reason,
            "observations": n, "modelAbsError": model.to_string(),
            "baselineAbsError": baseline.to_string(), "forecasts": forecasts}),
    ))
}
