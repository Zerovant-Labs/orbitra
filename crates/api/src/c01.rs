//! C01-service: protocol deposit (SET-12) and new corridor (SET-17) qualification.
//!
//! Both fail closed and keep no state: no protocol is approved (T-SET12 blocked, D-076) and no
//! corridor has live evidence (T-SET17). No route accepts a claim that would open either one.

use crate::auth::{ApiError, Permission};
use crate::b08::Call;
use crate::treasury::AppState;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use orbitra_rail_cctp::observe::{corridor_gate, CorridorEvidence};
use serde_json::json;

pub fn routes() -> axum::Router<AppState> {
    axum::Router::new().route(
        "/api/v1/treasuries/{treasury_id}/qualifications",
        get(qualifications),
    )
}

async fn qualifications(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::HumanRead).await?;
    // No server-verified corridor results exist, so the gate sees none.
    let corridor = corridor_gate(&CorridorEvidence::default());
    Ok(c.reply(
        StatusCode::OK,
        json!({
            "protocolDeposit": {"qualified": false, "reason": "PROTOCOL_NOT_APPROVED"},
            "corridor": {"qualified": corridor.is_ok(), "reason": corridor.err()},
        }),
    ))
}
