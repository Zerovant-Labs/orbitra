//! C02-service: approved valuations (GOV-19), concentration (RISK-06) and liquidity stress
//! (RISK-17). Reports only: no authorization path reads them. Weekly and monthly limits (GOV-13)
//! are enforced by the policy contract, not here.

use crate::auth::{is_valid_asset_id, ApiError, Permission};
use crate::b08::{amount, db, held, secs, Call, Tx};
use crate::treasury::AppState;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use orbitra_domain::money::{
    concentration_bps, stress_shortfalls, value_liabilities, value_liability, Amount, LiquidityRow,
    Valuation, ValuedExposure,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use std::collections::BTreeMap;

pub(crate) const BALANCE_MAX_AGE: i64 = 86_400;
const PRICE_MAX_AGE: u64 = 3_600;

pub fn routes() -> axum::Router<AppState> {
    axum::Router::new()
        .route("/api/v1/treasuries/{treasury_id}/valuations", post(approve))
        .route("/api/v1/treasuries/{treasury_id}/exposure", get(exposure))
        .route("/api/v1/treasuries/{treasury_id}/stress", get(stress))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Price {
    asset: String,
    num: String,
    den: String,
    observed_at: u64,
}

fn units(s: &str, t: &str) -> Result<Amount, ApiError> {
    Amount::checked(s).map_err(|_| ApiError::invalid_amount(t))
}

fn add(a: Amount, b: Amount, t: &str) -> Result<Amount, ApiError> {
    a.checked_add(b).map_err(|_| ApiError::invalid_amount(t))
}

/// An admin's write is the approval. Prices are append-only and the latest observation wins.
async fn approve(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (c, b): (Call, Price) =
        match Call::write(&state, &tre, req, Permission::Admin, "valuation.approve").await? {
            Ok(v) => v,
            Err(cached) => return Ok(cached),
        };
    let at = secs(b.observed_at, &c.t)?;
    if !is_valid_asset_id(&b.asset) || b.observed_at > c.now() {
        return Err(ApiError::invalid_request(&*c.t));
    }
    let (num, den) = (amount(&b.num, &c.t)?, amount(&b.den, &c.t)?);
    let id = c.auth.new_uuid();
    let mut tx = c.tx().await?;
    db(
        sqlx::query(
            "INSERT INTO orb_valuation (id, org_id, treasury_id, asset, num, den, observed_at, approved_by) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::numeric, $6::numeric, $7, $8::uuid)",
        )
        .bind(&id)
        .bind(&c.org)
        .bind(&c.tre)
        .bind(&b.asset)
        .bind(num.to_string())
        .bind(den.to_string())
        .bind(at)
        .bind(&c.user.id)
        .execute(&mut *tx)
        .await,
        &c.t,
    )?;
    db(tx.commit().await, &c.t)?;
    c.audit("valuation.approved", &id);
    Ok(c.reply(StatusCode::CREATED, json!({"id": id, "asset": b.asset})))
}

pub(crate) struct Observed {
    pub account: String,
    pub asset: String,
    pub units: u128,
    pub at: i64,
}

/// Latest finalized observation per enabled account and asset. Any of them older than a day blocks.
pub(crate) async fn balances(c: &Call, tx: &mut Tx) -> Result<Vec<Observed>, ApiError> {
    let now = secs(c.now(), &c.t)?;
    let rows = db(
        sqlx::query(
            "SELECT DISTINCT ON (o.account_id, o.asset) o.account_id::text AS account, o.asset, \
             o.observed::text AS observed, extract(epoch FROM o.observed_at)::bigint AS at \
             FROM orb_balance_observation o JOIN orb_account_binding a ON a.id = o.account_id AND a.enabled \
             WHERE o.treasury_id = $1::uuid AND o.observed_at <= to_timestamp($2) \
             ORDER BY o.account_id, o.asset, o.observed_at DESC, o.height DESC",
        )
        .bind(&c.tre)
        .bind(now)
        .fetch_all(&mut **tx)
        .await,
        &c.t,
    )?;
    rows.iter()
        .map(|r| {
            let at: i64 = r.get("at");
            if now - at > BALANCE_MAX_AGE {
                return Err(held(
                    "A balance observation is stale.",
                    "Observe every account, then retry.",
                    &c.t,
                ));
            }
            Ok(Observed {
                account: r.get("account"),
                asset: r.get("asset"),
                units: units(r.get("observed"), &c.t)?.as_u128(),
                at,
            })
        })
        .collect()
}

/// Sum an `(asset, amount::text)` query over one treasury.
async fn by_asset(
    c: &Call,
    tx: &mut Tx,
    sql: &'static str,
) -> Result<BTreeMap<String, Amount>, ApiError> {
    let rows = db(
        sqlx::query(sql).bind(&c.tre).fetch_all(&mut **tx).await,
        &c.t,
    )?;
    let mut out = BTreeMap::new();
    for r in &rows {
        let sum = out.entry(r.get::<String, _>(0)).or_insert(Amount::ZERO);
        *sum = add(*sum, units(r.get(1), &c.t)?, &c.t)?;
    }
    Ok(out)
}

const LIABILITIES: &str = "SELECT asset, outstanding::text FROM orb_invoice \
    WHERE treasury_id = $1::uuid AND state NOT IN ('PAID','CLOSED') AND outstanding > 0";

async fn exposure(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanRead).await?;
    let mut tx = c.tx().await?;
    let prices: Vec<Valuation> = db(
        sqlx::query(
            "SELECT DISTINCT ON (asset) asset, num::text AS num, den::text AS den, observed_at \
             FROM orb_valuation WHERE treasury_id = $1::uuid ORDER BY asset, observed_at DESC, row_no DESC",
        )
        .bind(&c.tre)
        .fetch_all(&mut *tx)
        .await,
        &c.t,
    )?
    .iter()
    .map(|r| {
        Ok(Valuation {
            asset: r.get("asset"),
            num: units(r.get("num"), &c.t)?,
            den: units(r.get("den"), &c.t)?,
            observed_at: r.get::<i64, _>("observed_at") as u64,
            approved: true,
        })
    })
    .collect::<Result<_, ApiError>>()?;
    let owed: Vec<(String, Amount)> = by_asset(&c, &mut tx, LIABILITIES)
        .await?
        .into_iter()
        .collect();
    let held_balances = balances(&c, &mut tx).await?;
    let now = c.now();

    let liabilities: Vec<Value> = owed
        .iter()
        .map(|(asset, a)| {
            let v = value_liability(asset, *a, &prices, now, PRICE_MAX_AGE);
            json!({"asset": asset, "amount": a.to_string(),
                "value": v.as_ref().ok().map(Amount::to_string),
                "blocked": v.err().map(|e| e.to_string())})
        })
        .collect();
    let total = value_liabilities(&owed, &prices, now, PRICE_MAX_AGE).ok();

    // RISK-06: one snapshot only, so observations taken at different times make every share unknown.
    let snapshot = held_balances.iter().map(|o| o.at).max().unwrap_or(0) as u64;
    let rows: Vec<ValuedExposure> = held_balances
        .iter()
        .map(|o| ValuedExposure {
            counterparty: o.asset.clone(),
            snapshot: o.at as u64,
            value: Amount::checked(&o.units.to_string())
                .and_then(|a| value_liability(&o.asset, a, &prices, now, PRICE_MAX_AGE))
                .ok(),
        })
        .collect();
    let mut concentration: BTreeMap<&str, Value> = BTreeMap::new();
    for o in &held_balances {
        concentration.insert(
            &o.asset,
            json!(concentration_bps(&rows, snapshot, &o.asset)),
        );
    }
    Ok(c.reply(
        StatusCode::OK,
        json!({"liabilities": liabilities, "totalValue": total.map(|v| v.to_string()),
            "concentrationBps": concentration}),
    ))
}

/// A hypothetical fee for the report; the service observes no gas price.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Gas {
    gas_asset: Option<String>,
    gas_due: Option<String>,
}

async fn stress(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    Query(q): Query<Gas>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanRead).await?;
    let gas = match (q.gas_asset, q.gas_due) {
        (None, None) => None,
        (Some(a), Some(d)) if is_valid_asset_id(&a) => Some((a, units(&d, &c.t)?)),
        _ => return Err(ApiError::invalid_request(&*c.t)),
    };
    let mut tx = c.tx().await?;
    let mut balance = BTreeMap::<String, Amount>::new();
    for o in balances(&c, &mut tx).await? {
        let sum = balance.entry(o.asset).or_insert(Amount::ZERO);
        *sum = add(*sum, units(&o.units.to_string(), &c.t)?, &c.t)?;
    }
    // Open claims are every unpaid invoice and every unspent recovery claim.
    let mut claims = by_asset(&c, &mut tx, LIABILITIES).await?;
    let recovery = by_asset(
        &c,
        &mut tx,
        "SELECT k.asset, k.remaining::text FROM orb_recovery_claim k \
         JOIN orb_receipt r ON r.id = k.receipt_id JOIN orb_intent i ON i.id = r.intent_id \
         WHERE i.treasury_id = $1::uuid AND k.state IN ('FUNDED','RECOVERABLE')",
    )
    .await?;
    for (asset, a) in recovery {
        let sum = claims.entry(asset).or_insert(Amount::ZERO);
        *sum = add(*sum, a, &c.t)?;
    }
    // A debit that may or may not have happened is not liquid.
    let ambiguous = by_asset(
        &c,
        &mut tx,
        "SELECT q.asset, q.gross::text FROM orb_intent i JOIN orb_quote q ON q.id = i.quote_id \
         WHERE i.treasury_id = $1::uuid \
         AND i.status IN ('PREPARED','SUBMISSION_UNKNOWN','SUBMITTED','RECONCILIATION_REQUIRED')",
    )
    .await?;

    let mut assets: Vec<String> = balance.keys().chain(claims.keys()).cloned().collect();
    assets.extend(gas.iter().map(|g| g.0.clone()));
    assets.sort();
    assets.dedup();
    let get = |m: &BTreeMap<String, Amount>, a: &str| m.get(a).copied().unwrap_or(Amount::ZERO);
    let rows: Vec<LiquidityRow> = assets
        .into_iter()
        .map(|asset| {
            let b = get(&balance, &asset);
            LiquidityRow {
                balance: b,
                unavailable: get(&ambiguous, &asset).min(b),
                pending_receipts: Amount::ZERO,
                open_claims: get(&claims, &asset),
                gas_due: gas
                    .as_ref()
                    .filter(|g| g.0 == asset)
                    .map_or(Amount::ZERO, |g| g.1),
                asset,
            }
        })
        .collect();
    let shortfalls = stress_shortfalls(&rows).map_err(|_| {
        held(
            "The stress report cannot be computed.",
            "Check asset identities and amounts.",
            &c.t,
        )
    })?;
    Ok(c.reply(
        StatusCode::OK,
        json!({"shortfalls": shortfalls.iter()
            .map(|(a, s)| json!({"asset": a, "shortfall": s.to_string()}))
            .collect::<Vec<_>>()}),
    ))
}
