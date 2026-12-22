//! C03-service: scoped read/proposal tools (AGT-11). The tool list is exact, arguments are strict, and
//! there is no signer, filesystem, URL or privileged tool. A proposal is a note for a human: it creates
//! no intent, hold or approval.

use crate::auth::{
    format_utc_rfc3339, is_valid_uuid_v4, json_cached_response, ApiError, Permission,
};
use crate::b07::{backend, begin, db, org_tx, Write};
use crate::treasury::{
    api_error, auth_read_fresh, check_treasury_exists, parse_canonical_amount, AppState,
};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use orbitra_agent::mcp;
use orbitra_rail_common::{ErrorCode, PolicyState};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use std::collections::BTreeMap;

pub fn routes() -> Router<AppState> {
    let p = |s: &str| format!("/api/v1/treasuries/{{treasuryId}}{s}");
    Router::new()
        .route(&p("/agent-tools/{tool}"), post(call))
        .route(&p("/agent-tool-proposals"), get(list_proposals))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    args: BTreeMap<String, String>,
}

/// Exact argument names per tool, sorted.
fn arg_names(tool: &str) -> &'static [&'static str] {
    match tool {
        "read_intent" => &["intentId"],
        "propose_transfer" => &["amount", "asset", "destination"],
        "propose_replenishment" => &["accountId", "amount", "asset"],
        _ => &[],
    }
}

async fn call(
    State(state): State<AppState>,
    Path((treasury, tool)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let (w, body): (Write, Call) = match begin(
        &state,
        &treasury,
        req,
        Permission::Planner,
        "callAgentTool",
        t,
    )
    .await?
    {
        Ok(v) => v,
        Err(replay) => return Ok(replay),
    };
    let args: Vec<(&str, &str)> = body
        .args
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    mcp::authorize(&tool, &args).map_err(|e| {
        api_error(
            StatusCode::FORBIDDEN,
            ErrorCode::Forbidden,
            &format!("TOOL_DENIED: {}", e.message),
            "Use a listed read or proposal tool.",
            t.to_owned(),
        )
    })?;
    if !body
        .args
        .keys()
        .map(String::as_str)
        .eq(arg_names(&tool).iter().copied())
        || body.args.values().any(|v| v.is_empty() || v.len() > 150)
    {
        return Err(ApiError::invalid_request(t));
    }
    let b = backend(&state, t)?;
    let mut out = match tool.as_str() {
        "read_balances" => {
            let s = b.store.read().expect("backend read lock");
            let rows: Vec<Value> = s
                .balances
                .values()
                .filter(|r| r.obs.org_id == w.org && r.obs.treasury_id == treasury)
                .map(|r| json!(r.obs))
                .collect();
            json!({"balances": rows})
        }
        "read_policy" => {
            let s = b.store.read().expect("backend read lock");
            let active: Vec<Value> = s
                .policies
                .values()
                .map(|r| &r.policy)
                .filter(|p| {
                    p.org_id == w.org && p.treasury_id == treasury && p.state == PolicyState::Active
                })
                .map(|p| json!(p))
                .collect();
            json!({"policies": active})
        }
        "read_intent" => {
            let s = b.store.read().expect("backend read lock");
            let intent = s
                .intents
                .get(&body.args["intentId"])
                .map(|a| &a.intent)
                .filter(|i| i.org_id == w.org && i.treasury_id == treasury)
                .ok_or_else(|| ApiError::not_found(t))?;
            json!({"intent": intent})
        }
        _ => {
            if !parse_canonical_amount(&body.args["amount"]).is_ok_and(|a| a > 0) {
                return Err(ApiError::invalid_amount(t));
            }
            if body
                .args
                .get("accountId")
                .is_some_and(|a| !is_valid_uuid_v4(a))
            {
                return Err(ApiError::invalid_request(t));
            }
            let id = state.auth.new_uuid();
            let mut tx = org_tx(b, &w.org, t).await?;
            sqlx::query(
                "INSERT INTO orb_tool_proposal (id, org_id, treasury_id, actor_id, tool, args, created_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6::jsonb, $7)",
            )
            .bind(&id)
            .bind(&w.org)
            .bind(&treasury)
            .bind(&w.user)
            .bind(&tool)
            .bind(json!(body.args).to_string())
            .bind(i64::try_from(w.now).unwrap_or(i64::MAX))
            .execute(&mut *tx)
            .await
            .map_err(db(t))?;
            tx.commit().await.map_err(db(t))?;
            json!({"proposalId": id, "status": "PROPOSED"})
        }
    };
    out["tool"] = json!(tool);
    out["grantsAuthority"] = json!(false);
    w.finish(&state, StatusCode::OK, "agent.tool.called", &tool, out, t)
}

async fn list_proposals(
    State(state): State<AppState>,
    Path(treasury): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let t = &state.auth.next_trace_id();
    let b = backend(&state, t)?;
    let s = auth_read_fresh(&state.auth, b, &headers, Permission::HumanRead, true, t).await?;
    let org = s.user.org_id;
    check_treasury_exists(b, &org, &treasury, t)?;
    let mut tx = org_tx(b, &org, t).await?;
    // shortcut: newest 100 only; add a cursor when a reviewer needs older ones.
    let rows = sqlx::query(
        "SELECT id::text AS id, actor_id::text AS actor, tool, args::text AS args, created_at FROM orb_tool_proposal \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid ORDER BY row_no DESC LIMIT 100",
    )
    .bind(&org)
    .bind(&treasury)
    .fetch_all(&mut *tx)
    .await
    .map_err(db(t))?;
    let items: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"proposalId": r.get::<String, _>("id"), "actorId": r.get::<String, _>("actor"),
                "tool": r.get::<String, _>("tool"),
                "args": serde_json::from_str::<Value>(r.get("args")).unwrap_or(Value::Null),
                "createdAt": format_utc_rfc3339(u64::try_from(r.get::<i64, _>("created_at")).unwrap_or(0))})
        })
        .collect();
    Ok(json_cached_response(
        StatusCode::OK,
        json!({"items": items}).to_string(),
    ))
}
