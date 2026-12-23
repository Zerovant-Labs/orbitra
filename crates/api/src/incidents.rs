//! Read-only incident list over `orb_incident`. Assign and resolve are not served.

use crate::auth::{format_utc_rfc3339, ApiError, Permission};
use crate::b08::{db, Call};
use crate::treasury::{encode_snapshot_cursor, parse_snapshot_query, AppState};
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use serde_json::{json, Value};
use sqlx::Row;

pub fn routes() -> axum::Router<AppState> {
    axum::Router::new().route("/api/v1/treasuries/{treasuryId}/incidents", get(list))
}

async fn list(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanAuditExport).await?;
    let now = c.now();
    let q = parse_snapshot_query(raw.as_deref(), &c.org, "incidents", false, now, &c.t)?;
    let mut tx = c.tx().await?;
    let snap = match q.snapshot_seq {
        Some(s) => s,
        None => db(
            sqlx::query_scalar::<_, i64>("SELECT COALESCE(MAX(row_no), 0) FROM orb_incident")
                .fetch_one(&mut *tx)
                .await,
            &c.t,
        )? as u64,
    };
    // org_id is filtered here as well as by row-level security. row_no is unique.
    let mut rows = db(
        sqlx::query(
            "SELECT row_no, id::text AS id, code, evidence_id, closed, \
             extract(epoch FROM opened_at)::bigint AS opened FROM orb_incident \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND row_no > $3 AND row_no <= $4 \
             ORDER BY row_no LIMIT $5",
        )
        .bind(&c.org)
        .bind(&c.tre)
        .bind(q.last_seq as i64)
        .bind(snap as i64)
        .bind(q.limit as i64 + 1)
        .fetch_all(&mut *tx)
        .await,
        &c.t,
    )?;
    db(tx.commit().await, &c.t)?;
    let more = rows.len() > q.limit;
    rows.truncate(q.limit);
    let next = match rows.last().filter(|_| more) {
        Some(r) => encode_snapshot_cursor(
            &c.org,
            "incidents",
            "",
            snap,
            r.get::<i64, _>("row_no") as u64,
            r.get("id"),
            now,
        ),
        None => "END".to_owned(),
    };
    let items: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.get::<String, _>("id"),
                "orgId": c.org,
                "treasuryId": c.tre,
                "code": r.get::<String, _>("code"),
                "evidenceId": r.get::<String, _>("evidence_id"),
                "openedAt": format_utc_rfc3339(r.get::<i64, _>("opened") as u64),
                "closed": r.get::<bool, _>("closed"),
            })
        })
        .collect();
    Ok(c.reply(
        StatusCode::OK,
        json!({"items": items, "next": next, "asOf": format_utc_rfc3339(now)}),
    ))
}
