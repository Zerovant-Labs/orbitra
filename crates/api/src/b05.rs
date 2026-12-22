//! B05: inbound attribution (SET-01).
//!
//! Admins pre-register one receiver per approved plan. Chain facts enter only through [`observe`],
//! never through a route: a caller-supplied observation would be a relayer claim. A CREDITED row
//! records which receiver a burn belongs to. It moves no balance and grants no spending authority.

#[path = "../../../contracts/stellar/rail-cctp/src/attribution.rs"]
mod attribution;

use crate::auth::{format_utc_rfc3339, hex_prefixed, ApiError};
use crate::b01::{begin, db_err, nonzero_hash, org_tx, reader};
use crate::treasury::{json_private_response, state_conflict, AppState};
pub use attribution::Observation;
use attribution::{attribute, Decision, QuarantineReason, Registration};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/treasuries/{treasuryId}/inbound/receivers",
            get(list_receivers).post(register),
        )
        .route(
            "/api/v1/treasuries/{treasuryId}/inbound/observations",
            get(list_observations),
        )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Receiver {
    receiver: String,
    plan_digest: String,
    forwarder: String,
    source_domain: u32,
    nonce: String,
    asset: String,
    min_net: String,
    max_net: String,
}

async fn register(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let b = begin(&state, &treasury_id, req).await?;
    let t = &b.trace;
    let r: Receiver = b.body()?;
    let hex = |raw: &str| nonzero_hash(raw, t).map(|h| hex_prefixed(&h));
    let min = crate::b01::amount(&r.min_net, t)?;
    let max = crate::b01::amount(&r.max_net, t)?;
    if min <= 0 || max < min {
        return Err(ApiError::invalid_amount(t));
    }
    let (receiver, digest) = (hex(&r.receiver)?, hex(&r.plan_digest)?);
    let (forwarder, nonce, asset) = (hex(&r.forwarder)?, hex(&r.nonce)?, hex(&r.asset)?);
    let mut tx = b.tx().await?;
    let id = b.auth.new_uuid();
    let inserted = sqlx::query(
        "INSERT INTO orb_inbound_receiver (id, org_id, treasury_id, receiver, plan_digest, forwarder, \
           source_domain, nonce, asset, min_net, max_net, approved_by, created_at) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9, $10::numeric, $11::numeric, \
           $12::uuid, $13::timestamptz) ON CONFLICT DO NOTHING",
    )
    .bind(&id)
    .bind(b.org())
    .bind(b.treasury())
    .bind(&receiver)
    .bind(&digest)
    .bind(&forwarder)
    .bind(i64::from(r.source_domain))
    .bind(&nonce)
    .bind(&asset)
    .bind(min.to_string())
    .bind(max.to_string())
    .bind(&b.ctx.session.user.id)
    .bind(format_utc_rfc3339(b.now))
    .execute(&mut *tx)
    .await
    .map_err(db_err("receiver", t))?
    .rows_affected();
    let id: String = if inserted == 1 {
        id
    } else {
        // Only an identical repeat is accepted; anything else reuses a receiver or a plan.
        sqlx::query_scalar(
            "SELECT id::text FROM orb_inbound_receiver WHERE org_id = $1::uuid AND treasury_id = $2::uuid \
               AND receiver = $3 AND plan_digest = $4 AND forwarder = $5 AND source_domain = $6 \
               AND nonce = $7 AND asset = $8 AND min_net = $9::numeric AND max_net = $10::numeric",
        )
        .bind(b.org())
        .bind(b.treasury())
        .bind(&receiver)
        .bind(&digest)
        .bind(&forwarder)
        .bind(i64::from(r.source_domain))
        .bind(&nonce)
        .bind(&asset)
        .bind(min.to_string())
        .bind(max.to_string())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err("receiver repeat", t))?
        .ok_or_else(|| state_conflict(t))?
    };
    tx.commit().await.map_err(db_err("commit", t))?;
    Ok(json_private_response(
        StatusCode::CREATED,
        &json!({"id": id, "receiver": receiver, "planDigest": digest, "grantsAuthority": false}),
    ))
}

async fn list_receivers(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let (backend, org, _) = reader(&state, &headers, &treasury_id, &t).await?;
    let mut tx = org_tx(backend, &org, &t).await?;
    let rows = sqlx::query(
        "SELECT id::text AS id, receiver, plan_digest, source_domain, nonce, min_net::text AS min_net, \
           max_net::text AS max_net FROM orb_inbound_receiver \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid ORDER BY created_at DESC, id LIMIT 100",
    )
    .bind(&org)
    .bind(&treasury_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err("receivers", &t))?;
    let items: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"id": r.get::<String, _>("id"), "receiver": r.get::<String, _>("receiver"),
                "planDigest": r.get::<String, _>("plan_digest"),
                "sourceDomain": r.get::<i64, _>("source_domain"), "nonce": r.get::<String, _>("nonce"),
                "minNet": r.get::<String, _>("min_net"), "maxNet": r.get::<String, _>("max_net")})
        })
        .collect();
    Ok(json_private_response(
        StatusCode::OK,
        &json!({"items": items}),
    ))
}

/// Credited and quarantined burns. Quarantined funds are unattributed and stay held.
async fn list_observations(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let (backend, org, _) = reader(&state, &headers, &treasury_id, &t).await?;
    let mut tx = org_tx(backend, &org, &t).await?;
    // An unsolicited burn has no treasury, so every treasury of the org sees it.
    let rows = sqlx::query(
        "SELECT source_domain, nonce, status, reason, receiver_id::text AS receiver_id, \
           minted::text AS minted FROM orb_inbound_observation \
         WHERE org_id = $1::uuid AND (treasury_id = $2::uuid OR treasury_id IS NULL) \
         ORDER BY observed_at DESC, nonce LIMIT 100",
    )
    .bind(&org)
    .bind(&treasury_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err("observations", &t))?;
    let items: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"sourceDomain": r.get::<i64, _>("source_domain"),
                "nonce": r.get::<String, _>("nonce"), "status": r.get::<String, _>("status"),
                "reason": r.get::<Option<String>, _>("reason"),
                "receiverId": r.get::<Option<String>, _>("receiver_id"),
                "minted": r.get::<String, _>("minted")})
        })
        .collect();
    Ok(json_private_response(
        StatusCode::OK,
        &json!({"items": items}),
    ))
}

/// The verdict of one chain observation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Verdict {
    Credited(i128),
    /// The burn already has a verdict; this delivery credits zero.
    Replay,
    Quarantined(&'static str),
}

/// Record one forwarder mint. A non-final observation is not stored, so it can be replayed once final.
// shortcut: no indexer observer for forwarder mints exists yet, so only tests call this and governed
// inbound stays held. Wire it to the observer when the attribution experiment (system.md) passes.
#[allow(dead_code)]
pub async fn observe(
    backend: &crate::treasury::BackendState,
    org: &str,
    obs: &Observation,
    now: u64,
    trace: &str,
) -> Result<Verdict, ApiError> {
    if !obs.finalized {
        return Ok(Verdict::Quarantined("NOT_FINAL"));
    }
    let nonce = hex_prefixed(&obs.nonce);
    let domain = i64::from(obs.source_domain);
    let mut tx = org_tx(backend, org, trace).await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, $2))")
        .bind(&nonce)
        .bind(domain)
        .execute(&mut *tx)
        .await
        .map_err(db_err("lock", trace))?;
    let seen: Option<String> = sqlx::query_scalar(
        "SELECT status FROM orb_inbound_observation \
         WHERE org_id = $1::uuid AND source_domain = $2 AND nonce = $3",
    )
    .bind(org)
    .bind(domain)
    .bind(&nonce)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err("seen", trace))?;
    if seen.is_some() {
        return Ok(Verdict::Replay);
    }
    let rows = sqlx::query(
        "SELECT id::text AS id, treasury_id::text AS treasury_id, receiver, plan_digest, forwarder, asset, \
           min_net::text AS min_net, max_net::text AS max_net FROM orb_inbound_receiver \
         WHERE org_id = $1::uuid AND source_domain = $2 AND nonce = $3",
    )
    .bind(org)
    .bind(domain)
    .bind(&nonce)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err("match", trace))?;
    let bad = || ApiError::dependency_unavailable(trace);
    let regs = rows
        .iter()
        .map(|r| {
            let hash = |c: &str| crate::treasury::parse_hex32(&r.get::<String, _>(c));
            Some(Registration {
                receiver: hash("receiver")?,
                plan_digest: hash("plan_digest")?,
                forwarder: hash("forwarder")?,
                source_domain: obs.source_domain,
                nonce: obs.nonce,
                asset: hash("asset")?,
                min_net: r.get::<String, _>("min_net").parse().ok()?,
                max_net: r.get::<String, _>("max_net").parse().ok()?,
                used: false,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(bad)?;
    // A mismatched or wrong-amount mint still belongs to the treasury that expected the nonce.
    let treasury = (rows.len() == 1).then(|| rows[0].get::<String, _>("treasury_id"));
    let (verdict, reason, receiver) = match attribute(&regs, obs) {
        Decision::Credit { index, net } => (
            Verdict::Credited(net),
            None,
            Some(rows[index].get::<String, _>("id")),
        ),
        Decision::Replay => return Ok(Verdict::Replay),
        Decision::Quarantine(q) => {
            let code = match q {
                QuarantineReason::NotFinal => return Ok(Verdict::Quarantined("NOT_FINAL")),
                QuarantineReason::Unsolicited => "UNSOLICITED",
                QuarantineReason::Ambiguous => "AMBIGUOUS",
                QuarantineReason::Mismatch => "MISMATCH",
                QuarantineReason::Amount => "AMOUNT",
            };
            (Verdict::Quarantined(code), Some(code), None)
        }
    };
    sqlx::query(
        "INSERT INTO orb_inbound_observation (org_id, source_domain, nonce, status, reason, receiver_id, \
           treasury_id, hook_receiver, minted, receiver_delta, observed_at) \
         VALUES ($1::uuid, $2, $3, $4, $5, $6::uuid, $7::uuid, $8, $9::numeric, $10::numeric, $11::timestamptz)",
    )
    .bind(org)
    .bind(domain)
    .bind(&nonce)
    .bind(if reason.is_none() { "CREDITED" } else { "QUARANTINED" })
    .bind(reason)
    .bind(receiver)
    .bind(treasury)
    .bind(hex_prefixed(&obs.hook_receiver))
    .bind(obs.minted.to_string())
    .bind(obs.receiver_delta.to_string())
    .bind(format_utc_rfc3339(now))
    .execute(&mut *tx)
    .await
    .map_err(db_err("verdict", trace))?;
    tx.commit().await.map_err(db_err("commit", trace))?;
    Ok(verdict)
}

#[cfg(test)]
#[path = "../../../tests/e06/B05.rs"]
mod tests;
