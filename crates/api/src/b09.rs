//! B09-service: read-only route comparison (LIQ-10) and provider reliability counts (LIQ-11) over the
//! treasury's own quotes and intents. Informational: nothing here grants or changes spending authority.

use crate::auth::{ApiError, Permission};
use crate::b08::Call;
use crate::treasury::{parse_rfc3339_utc_seconds, AppState};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use orbitra_agent::compare::{comparable, RailOption};
use orbitra_agent::provider_stats::{stats, Outcome, Row, WINDOW_SECS};
use orbitra_rail_common::{Machine, RouteId, Status};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn routes() -> axum::Router<AppState> {
    let base = "/api/v1/treasuries/{treasury_id}/routing";
    axum::Router::new()
        .route(&format!("{base}/comparisons"), get(comparisons))
        .route(&format!("{base}/provider-stats"), get(provider_stats))
}

fn wire<T: serde::Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(Value::String(s)) => s,
        other => other.map(|v| v.to_string()).unwrap_or_default(),
    }
}

/// Direction, source finality and recovery class of a route. LayerZero and Axelar are transfer-only
/// with no recovery controls (D-076).
fn class(route: &RouteId) -> (&'static str, &'static str, &'static str) {
    const OUT: &str = "stellar:testnet>eip155:11155111";
    match route {
        RouteId::CctpStellarSepoliaUsdcV1 => (OUT, "closed ledger", "DESTINATION_CLAIM"),
        RouteId::CctpSepoliaStellarUsdcV1 => (
            "eip155:11155111>stellar:testnet",
            "finalized block",
            "DESTINATION_CLAIM",
        ),
        RouteId::OftStellarSepoliaOrblzV1 | RouteId::ItsStellarSepoliaOrbaxV1 => {
            (OUT, "closed ledger", "TRANSFER_ONLY")
        }
    }
}

/// Only unexpired quotes, the latest per route and class. Delivery time is not measured, so it is
/// reported as unknown rather than estimated.
async fn comparisons(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::Member).await?;
    let now = c.now();
    let mut latest: BTreeMap<String, (u64, RailOption)> = BTreeMap::new();
    {
        let s = c.backend.store.read().expect("backend read lock");
        for row in s.quotes.values() {
            let q = &row.quote;
            if q.org_id != c.org
                || q.treasury_id != c.tre
                || !parse_rfc3339_utc_seconds(&q.expires_at).is_ok_and(|e| now < e)
            {
                continue;
            }
            // A fee that does not parse has no total cost: leave the quote out.
            let Ok(total_cost) = q.fee.parse::<u128>() else {
                continue;
            };
            let (direction, finality, recovery) = class(&q.route);
            let o = RailOption {
                rail: wire(&q.route),
                asset: format!("{}>{}", q.asset, q.destination_asset),
                direction: direction.into(),
                action: format!("{} {}", wire(&q.action), q.gross),
                // Native fees are not converted into the asset, so only equal ones are comparable.
                finality: format!("{finality}; native {} {}", q.native_asset, q.native_cap),
                recovery_class: recovery.into(),
                total_cost,
                secs: 0,
            };
            let key = format!("{}|{}|{}|{}", o.rail, o.asset, o.action, o.finality);
            if latest.get(&key).is_none_or(|(n, _)| *n < row.row_no) {
                latest.insert(key, (row.row_no, o));
            }
        }
    }
    let opts: Vec<RailOption> = latest.into_values().map(|(_, o)| o).collect();
    let groups: Vec<Value> = comparable(&opts)
        .into_iter()
        .map(|g| {
            json!(g
                .iter()
                .map(
                    |o| json!({"route": o.rail, "fee": o.total_cost.to_string(), "timeSecs": null})
                )
                .collect::<Vec<_>>())
        })
        .collect();
    Ok(c.reply(
        StatusCode::OK,
        json!({"optionCount": opts.len(), "groups": groups}),
    ))
}

async fn provider_stats(
    State(state): State<AppState>,
    Path(tre): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let c = Call::read(&state, &tre, &headers, Permission::Member).await?;
    let now = c.now();
    // (row, has receipt, source failed)
    let mut rows: Vec<(Row, bool, bool)> = Vec::new();
    {
        let s = c.backend.store.read().expect("backend read lock");
        for a in s.intents.values() {
            if a.intent.org_id != c.org || a.intent.treasury_id != c.tre {
                continue;
            }
            // Counted only once a source submission is recorded, including an ambiguous one.
            let Some(at) = a
                .transitions
                .iter()
                .filter(|t| {
                    t.machine == Machine::Source
                        && matches!(t.next.as_str(), "SUBMITTED" | "SUBMISSION_UNKNOWN")
                })
                .filter_map(|t| parse_rfc3339_utc_seconds(&t.effective_at).ok())
                .min()
            else {
                continue;
            };
            let Some(q) = s.quotes.get(&a.intent.quote_id) else {
                continue;
            };
            let outcome = match a.intent.status {
                Status::Completed => Outcome::ActionComplete,
                Status::Reclaimed => Outcome::Recovered,
                Status::SubmissionUnknown
                | Status::ActionFailed
                | Status::Recoverable
                | Status::RetryPending
                | Status::ReconciliationRequired => Outcome::Unresolved,
                _ => Outcome::Pending,
            };
            let delayed = a.intent.status == Status::Delayed
                || a.transitions.iter().any(|t| t.next == "DELAYED");
            rows.push((
                Row {
                    provider: wire(&q.quote.route),
                    submitted_at_secs: at,
                    outcome,
                    delayed,
                },
                a.receipt.is_some(),
                a.intent.status == Status::FailedSource,
            ));
        }
    }
    let all: Vec<Row> = rows.iter().map(|r| r.0.clone()).collect();
    let providers: Vec<Value> = [
        RouteId::CctpStellarSepoliaUsdcV1,
        RouteId::CctpSepoliaStellarUsdcV1,
        RouteId::OftStellarSepoliaOrblzV1,
        RouteId::ItsStellarSepoliaOrbaxV1,
    ]
    .iter()
    .map(|r| {
        let route = wire(r);
        let st = stats(&route, &all, now);
        let in_window = |x: &&(Row, bool, bool)| {
            x.0.provider == route
                && x.0.submitted_at_secs <= now
                && now - x.0.submitted_at_secs < WINDOW_SECS
        };
        // Delivery is proven by a receipt, whatever happened to the action afterwards.
        let delivered = rows.iter().filter(in_window).filter(|x| x.1).count();
        let failed = rows.iter().filter(in_window).filter(|x| x.2).count() as u64;
        json!({"route": route, "windowSecs": st.window_secs, "submitted": st.submitted,
            "delivered": delivered, "actionComplete": st.action_complete, "delayed": st.delayed,
            "unresolved": st.unresolved, "recovered": st.recovered,
            "pending": st.pending - failed, "sourceFailed": failed})
    })
    .collect();
    Ok(c.reply(StatusCode::OK, json!({"providers": providers})))
}
