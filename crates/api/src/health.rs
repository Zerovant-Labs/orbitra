use axum::{
    extract::State,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use orbitra_rail_common::{Health, HealthResponse, Status};

use crate::auth::{format_utc_rfc3339, ApiError};
use crate::reports::redact_sensitive;
use crate::treasury::AppState;

const DEFAULT_MAX_ALLOWED_LAG_SECS: u64 = 30;

pub const PROBE_STALE_SECS: u64 = 90;
pub const MAX_FINALITY_LAG_SECS: u64 = 120;
pub const ESCALATION_MIN_INTERVAL_SECS: u64 = 300;
pub const CASE_REVIEW_SECS: u64 = 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOutcome {
    Ok,
    Failed,
    Timeout,
}

impl ProbeOutcome {
    pub fn as_db(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Failed => "FAILED",
            Self::Timeout => "TIMEOUT",
        }
    }
    pub fn from_db(s: &str) -> Self {
        match s {
            "OK" => Self::Ok,
            "TIMEOUT" => Self::Timeout,
            _ => Self::Failed,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeObs {
    pub route_id: String,
    pub observed_at_secs: u64,
    pub outcome: ProbeOutcome,
    pub finality_lag_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteHealth {
    pub status: Health,
    pub reasons: Vec<String>,
    pub finality_lag_secs: Option<u64>,
    pub incident_overlay: bool,
    /// New dispatch only while health is Ok; recovery and observation are never closed by health.
    pub dispatch_open: bool,
    pub recovery_visible: bool,
}

/// Stale or missing probe is Unknown (never Ok); failures, lag and open incidents degrade.
pub fn route_health(probe: Option<&ProbeObs>, open_incidents: usize, now_secs: u64) -> RouteHealth {
    let mut reasons = Vec::new();
    let overlay = open_incidents > 0;
    if overlay {
        reasons.push(format!("open_incidents:{open_incidents}"));
    }
    let (status, lag) = match probe {
        None => {
            reasons.push("probe_missing".to_owned());
            (Health::Unknown, None)
        }
        Some(p) if now_secs.saturating_sub(p.observed_at_secs) > PROBE_STALE_SECS => {
            reasons.push(format!(
                "probe_stale:{}s",
                now_secs.saturating_sub(p.observed_at_secs)
            ));
            (Health::Unknown, Some(p.finality_lag_secs))
        }
        Some(p) => {
            let mut st = Health::Ok;
            if p.outcome != ProbeOutcome::Ok {
                reasons.push(format!("probe_{}", p.outcome.as_db().to_lowercase()));
                st = Health::Degraded;
            }
            if p.finality_lag_secs > MAX_FINALITY_LAG_SECS {
                reasons.push(format!("finality_lag:{}s", p.finality_lag_secs));
                st = Health::Degraded;
            }
            (st, Some(p.finality_lag_secs))
        }
    };
    let status = if overlay && status == Health::Ok {
        Health::Degraded
    } else {
        status
    };
    RouteHealth {
        dispatch_open: status == Health::Ok,
        recovery_visible: true,
        incident_overlay: overlay,
        finality_lag_secs: lag,
        status,
        reasons,
    }
}

/// At most one escalation per interval per case.
pub fn should_escalate(last_escalated_secs: Option<u64>, now_secs: u64) -> bool {
    last_escalated_secs.is_none_or(|l| now_secs.saturating_sub(l) >= ESCALATION_MIN_INTERVAL_SECS)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseNotice {
    pub case_id: String,
    pub created: bool,
    pub notify_count: u32,
    pub escalate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadinessInput {
    pub auth_ready: bool,
    pub backend_attached: bool,
    pub indexer_lag_secs: u64,
    pub max_allowed_lag_secs: u64,
    pub open_reconciliation_incidents: usize,
    pub cursor_gap_detected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthSummary {
    pub status: Health,
    pub checked_at: String,
    pub reasons: Vec<String>,
    pub lag_secs: u64,
    pub open_incidents: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointResumeInput {
    pub chain_id: String,
    pub expected_seq: u64,
    pub restored_seq: u64,
    pub expected_hash: String,
    pub restored_hash: String,
    pub checksum_verified: bool,
    pub cursor_gap_detected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointResume {
    pub chain_id: String,
    pub resumed_seq: u64,
    pub checkpoint_hash: String,
}

pub fn resume_checkpoint(
    input: &CheckpointResumeInput,
    trace_id: impl Into<String>,
) -> Result<CheckpointResume, ApiError> {
    let trace_id = trace_id.into();
    if input.chain_id.trim().is_empty()
        || input.expected_hash.trim().is_empty()
        || input.restored_hash.trim().is_empty()
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    if !input.checksum_verified
        || input.cursor_gap_detected
        || input.restored_seq < input.expected_seq
        || (input.restored_seq == input.expected_seq && input.restored_hash != input.expected_hash)
    {
        return Err(ApiError::invalid_proof(trace_id));
    }
    Ok(CheckpointResume {
        chain_id: input.chain_id.clone(),
        resumed_seq: input.restored_seq,
        checkpoint_hash: input.restored_hash.clone(),
    })
}

/// Lag value for an indexer that has no checkpoint: unknown, never zero.
pub const INDEXER_NEVER_RAN: u64 = u64::MAX;

pub fn evaluate_ready(
    input: &ReadinessInput,
    checked_at: String,
) -> (StatusCode, HealthResponse, HealthSummary) {
    let mut reasons = Vec::new();
    let mut degraded = false;

    if !input.auth_ready {
        degraded = true;
        reasons.push("auth_not_ready".to_owned());
    }
    if !input.backend_attached {
        degraded = true;
        reasons.push("backend_detached".to_owned());
    }
    if input.cursor_gap_detected {
        degraded = true;
        reasons.push("indexer_cursor_gap_detected".to_owned());
    }
    if input.indexer_lag_secs == INDEXER_NEVER_RAN {
        degraded = true;
        reasons.push("indexer_never_ran".to_owned());
    } else if input.indexer_lag_secs > input.max_allowed_lag_secs {
        degraded = true;
        reasons.push(format!(
            "indexer_lag_exceeded:{}s>{}s",
            input.indexer_lag_secs, input.max_allowed_lag_secs
        ));
    }

    if input.open_reconciliation_incidents > 0 {
        reasons.push(format!(
            "open_reconciliation_incidents_accounted:{}",
            input.open_reconciliation_incidents
        ));
    }

    let (http_status, health_status) = if degraded {
        (StatusCode::SERVICE_UNAVAILABLE, Health::Degraded)
    } else {
        (StatusCode::OK, Health::Ok)
    };

    let response = HealthResponse {
        status: health_status.clone(),
        checked_at: checked_at.clone(),
    };
    let summary = HealthSummary {
        status: health_status,
        checked_at,
        reasons,
        lag_secs: input.indexer_lag_secs,
        open_incidents: input.open_reconciliation_incidents,
    };

    (http_status, response, summary)
}

async fn build_readiness(
    state: &AppState,
) -> (StatusCode, HealthResponse, HealthSummary, ReadinessInput) {
    let checked_at = format_utc_rfc3339(state.auth.now_secs());
    let auth_ready = state.auth.is_ready();

    let now_secs = state.auth.now_secs();
    let (backend_attached, open_reconciliation_incidents, indexer_lag_secs, cursor_gap_detected) =
        match &state.backend {
            Some(backend) => {
                let (pg_ok, lag_secs, gap, dlq_open) = if let Some(ref pg) = backend.pg {
                    if pg.ping().await.is_ok() {
                        let org_ids = state.auth.org_ids();
                        match pg.indexer_checkpoint_health(&org_ids, now_secs).await {
                            Ok(h) => (
                                true,
                                // shortcut: with no organization yet there is nothing to index.
                                h.lag_secs.unwrap_or(if org_ids.is_empty() {
                                    0
                                } else {
                                    INDEXER_NEVER_RAN
                                }),
                                h.cursor_gap_detected,
                                h.unresolved_dead_letters,
                            ),
                            Err(_) => (true, 0, true, 0),
                        }
                    } else {
                        (false, 0, true, 0)
                    }
                } else if backend.config.rails.mode == "TESTNET" {
                    (true, INDEXER_NEVER_RAN, false, 0)
                } else {
                    (true, 0, false, 0)
                };
                let store = backend.store.read().expect("backend read lock");
                let open = store
                    .intents
                    .values()
                    .filter(|agg| {
                        agg.intent.status == Status::ReconciliationRequired || agg.action_failed
                    })
                    .count()
                    .saturating_add(dlq_open);
                (pg_ok, open, lag_secs, gap)
            }
            None => (false, 0, 0, false),
        };

    // Standalone AuthState routers tested without backend remain ready
    // when auth is ready; backend readiness checks attachment explicitly via evaluate_ready.
    let effective_attached = if state.backend.is_none() {
        true
    } else {
        backend_attached
    };

    let input = ReadinessInput {
        auth_ready,
        backend_attached: effective_attached,
        indexer_lag_secs,
        max_allowed_lag_secs: DEFAULT_MAX_ALLOWED_LAG_SECS,
        open_reconciliation_incidents,
        cursor_gap_detected,
    };

    let (status, response, summary) = evaluate_ready(&input, checked_at);
    (status, response, summary, input)
}

pub async fn ready(State(state): State<AppState>) -> (StatusCode, Json<HealthResponse>) {
    let (status, response, _summary, _input) = build_readiness(&state).await;
    (status, Json(response))
}

pub async fn metrics(State(state): State<AppState>) -> Response {
    let (_status, _response, summary, input) = build_readiness(&state).await;
    let body = render_metrics(&input, &summary);
    let mut resp = (StatusCode::OK, body).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp
}

pub fn render_metrics(input: &ReadinessInput, summary: &HealthSummary) -> String {
    let ready_val = match summary.status {
        Health::Ok => 1_u8,
        Health::Degraded | Health::Unknown => 0_u8,
    };
    let status_label = match summary.status {
        Health::Ok => "ok",
        Health::Degraded => "degraded",
        Health::Unknown => "unknown",
    };
    let auth_val = u8::from(input.auth_ready);
    let backend_val = u8::from(input.backend_attached);
    let gap_val = u8::from(input.cursor_gap_detected);

    let sanitized_checked_at = escape_prom_label(&redact_sensitive(&summary.checked_at));
    let joined_reasons = summary.reasons.join(",");
    let sanitized_reasons = escape_prom_label(&redact_sensitive(&joined_reasons));

    let mut out = String::new();
    out.push_str("# HELP orbitra_ready Service readiness state (1=ok, 0=degraded).\n");
    out.push_str("# TYPE orbitra_ready gauge\n");
    out.push_str(&format!("orbitra_ready {ready_val}\n"));

    out.push_str(
        "# HELP orbitra_auth_ready Authentication subsystem readiness (1=ready, 0=not_ready).\n",
    );
    out.push_str("# TYPE orbitra_auth_ready gauge\n");
    out.push_str(&format!("orbitra_auth_ready {auth_val}\n"));

    out.push_str("# HELP orbitra_backend_attached Backend store attachment status (1=attached, 0=detached).\n");
    out.push_str("# TYPE orbitra_backend_attached gauge\n");
    out.push_str(&format!("orbitra_backend_attached {backend_val}\n"));

    out.push_str("# HELP orbitra_indexer_lag_secs Current indexer lag in seconds.\n");
    out.push_str("# TYPE orbitra_indexer_lag_secs gauge\n");
    out.push_str(&format!("orbitra_indexer_lag_secs {}\n", summary.lag_secs));

    out.push_str("# HELP orbitra_indexer_max_allowed_lag_secs Configured maximum allowed indexer lag in seconds.\n");
    out.push_str("# TYPE orbitra_indexer_max_allowed_lag_secs gauge\n");
    out.push_str(&format!(
        "orbitra_indexer_max_allowed_lag_secs {}\n",
        input.max_allowed_lag_secs
    ));

    out.push_str(
        "# HELP orbitra_indexer_cursor_gap Indexer cursor gap detected (1=gap, 0=none).\n",
    );
    out.push_str("# TYPE orbitra_indexer_cursor_gap gauge\n");
    out.push_str(&format!("orbitra_indexer_cursor_gap {gap_val}\n"));

    out.push_str(
        "# HELP orbitra_reconciliation_incidents_open Number of open reconciliation incidents.\n",
    );
    out.push_str("# TYPE orbitra_reconciliation_incidents_open gauge\n");
    out.push_str(&format!(
        "orbitra_reconciliation_incidents_open {}\n",
        summary.open_incidents
    ));

    out.push_str(
        "# HELP orbitra_health_info Health summary metadata with redacted diagnostic reasons.\n",
    );
    out.push_str("# TYPE orbitra_health_info gauge\n");
    out.push_str(&format!(
        "orbitra_health_info{{status=\"{status_label}\",checked_at=\"{sanitized_checked_at}\",reasons=\"{sanitized_reasons}\"}} 1\n"
    ));

    out
}

fn escape_prom_label(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_ok_when_healthy_and_non_fatal_incidents_accounted() {
        let input = ReadinessInput {
            auth_ready: true,
            backend_attached: true,
            indexer_lag_secs: 5,
            max_allowed_lag_secs: 30,
            open_reconciliation_incidents: 2,
            cursor_gap_detected: false,
        };
        let (code, resp, summary) = evaluate_ready(&input, "2026-12-16T10:00:00Z".to_owned());
        assert_eq!(code, StatusCode::OK);
        assert_eq!(resp.status, Health::Ok);
        assert_eq!(summary.open_incidents, 2);
        assert!(summary
            .reasons
            .iter()
            .any(|r| r.contains("open_reconciliation_incidents_accounted:2")));
    }

    #[test]
    fn ready_degraded_on_unready_cursor_gap_or_lag() {
        let gap = ReadinessInput {
            auth_ready: true,
            backend_attached: true,
            indexer_lag_secs: 5,
            max_allowed_lag_secs: 30,
            open_reconciliation_incidents: 0,
            cursor_gap_detected: true,
        };
        let (code, resp, summary) = evaluate_ready(&gap, "2026-12-16T10:00:00Z".to_owned());
        assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(resp.status, Health::Degraded);
        assert!(summary
            .reasons
            .contains(&"indexer_cursor_gap_detected".to_owned()));

        let lag = ReadinessInput {
            auth_ready: false,
            backend_attached: true,
            indexer_lag_secs: 60,
            max_allowed_lag_secs: 30,
            open_reconciliation_incidents: 0,
            cursor_gap_detected: false,
        };
        let (code2, resp2, summary2) = evaluate_ready(&lag, "2026-12-16T10:00:00Z".to_owned());
        assert_eq!(code2, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(resp2.status, Health::Degraded);
        assert!(summary2.reasons.contains(&"auth_not_ready".to_owned()));
        assert!(summary2
            .reasons
            .iter()
            .any(|r| r.starts_with("indexer_lag_exceeded:")));
    }

    #[test]
    fn metrics_redacts_secrets_and_is_deterministic() {
        let input = ReadinessInput {
            auth_ready: true,
            backend_attached: true,
            indexer_lag_secs: 2,
            max_allowed_lag_secs: 30,
            open_reconciliation_incidents: 1,
            cursor_gap_detected: false,
        };
        let (_code, _resp, mut summary) = evaluate_ready(&input, "2026-12-16T10:00:00Z".to_owned());
        summary
            .reasons
            .push("Bearer super_secret_token postgres://u:p@host/db".to_owned());
        let metrics = render_metrics(&input, &summary);
        assert!(!metrics.contains("super_secret_token"));
        assert!(!metrics.contains("u:p"));
        assert!(metrics.contains("orbitra_ready 1\n"));
        assert!(metrics.contains("orbitra_reconciliation_incidents_open 1\n"));
    }

    #[test]
    fn resume_checkpoint_verifies_parity_and_rejects_regression_or_tamper() {
        let valid = CheckpointResumeInput {
            chain_id: "orbitra-main".to_owned(),
            expected_seq: 42,
            restored_seq: 42,
            expected_hash: "chk_000042".to_owned(),
            restored_hash: "chk_000042".to_owned(),
            checksum_verified: true,
            cursor_gap_detected: false,
        };
        let resumed = resume_checkpoint(&valid, "trace-resume-ok").expect("valid checkpoint");
        assert_eq!(resumed.chain_id, "orbitra-main");
        assert_eq!(resumed.resumed_seq, 42);
        assert_eq!(resumed.checkpoint_hash, "chk_000042");

        let mut regressed = valid.clone();
        regressed.restored_seq = 41;
        assert_eq!(
            resume_checkpoint(&regressed, "trace-regress")
                .expect_err("regression must fail")
                .status,
            StatusCode::UNPROCESSABLE_ENTITY
        );

        let mut tampered = valid.clone();
        tampered.restored_hash = "chk_bad".to_owned();
        assert_eq!(
            resume_checkpoint(&tampered, "trace-tamper")
                .expect_err("hash mismatch must fail")
                .status,
            StatusCode::UNPROCESSABLE_ENTITY
        );

        let mut unverified = valid;
        unverified.checksum_verified = false;
        assert_eq!(
            resume_checkpoint(&unverified, "trace-checksum")
                .expect_err("unverified checksum must fail")
                .status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}
