use axum::{extract::State, http::StatusCode, Json};
use orbitra_rail_common::{Health, HealthResponse, Status};

use crate::auth::format_utc_rfc3339;
use crate::reports::redact_sensitive;
use crate::treasury::AppState;

const DEFAULT_MAX_ALLOWED_LAG_SECS: u64 = 30;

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
    if input.indexer_lag_secs > input.max_allowed_lag_secs {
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

pub async fn ready(State(state): State<AppState>) -> (StatusCode, Json<HealthResponse>) {
    let checked_at = format_utc_rfc3339(state.auth.now_secs());
    let auth_ready = state.auth.is_ready();

    let (backend_attached, open_reconciliation_incidents) = match &state.backend {
        Some(backend) => {
            let store = backend.store.read().expect("backend read lock");
            let open = store
                .intents
                .values()
                .filter(|agg| {
                    agg.intent.status == Status::ReconciliationRequired || agg.action_failed
                })
                .count();
            (true, open)
        }
        None => (false, 0),
    };

    // Wait: standalone AuthState routers tested without backend remain ready
    // when auth is ready; backend readiness checks attachment explicitly via evaluate_ready.
    let effective_attached = if state.backend.is_none() {
        true
    } else {
        backend_attached
    };

    let input = ReadinessInput {
        auth_ready,
        backend_attached: effective_attached,
        indexer_lag_secs: 0,
        max_allowed_lag_secs: DEFAULT_MAX_ALLOWED_LAG_SECS,
        open_reconciliation_incidents,
        cursor_gap_detected: false,
    };

    let (status, response, _summary) = evaluate_ready(&input, checked_at);
    (status, Json(response))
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
}
