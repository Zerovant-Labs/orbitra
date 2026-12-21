use axum::{
    extract::{Path, RawQuery, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use orbitra_rail_common::{AuditEvent, Bucket, LedgerEntry, Report};

use crate::auth::{format_utc_rfc3339, ApiError, Permission};
use crate::treasury::{
    auth_read, check_treasury_exists, encode_snapshot_cursor, json_private_response,
    parse_snapshot_query, AppState, BackendStore,
};

const DEFAULT_MAX_BYTES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportFormat {
    Json,
    Csv,
    Jsonl,
    Journal,
}

pub async fn export(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ApiError> {
    let trace_id = state.auth.next_trace_id();
    let session = auth_read(
        &state.auth,
        &headers,
        Permission::HumanAuditExport,
        true,
        &trace_id,
    )?;
    let backend = state
        .backend
        .as_ref()
        .ok_or_else(|| ApiError::dependency_unavailable(&trace_id))?;
    backend
        .maybe_refresh_org(&state.auth, &session.user.org_id)
        .await;
    let _ = check_treasury_exists(backend, &session.user.org_id, &treasury_id, &trace_id)?;

    let now = state.auth.now_secs();
    let (format, invoice, cleaned_query) = extract_format_param(raw_query.as_deref())
        .map_err(|_| ApiError::invalid_request(&trace_id))?;
    let user = session.user.id.as_str();
    if format == ReportFormat::Journal {
        return journal_page(
            backend,
            &session.user.org_id,
            &treasury_id,
            user,
            invoice.as_deref(),
            cleaned_query.as_deref(),
            now,
            &trace_id,
        )
        .await;
    }
    if invoice.is_some() {
        return Err(ApiError::invalid_request(&trace_id));
    }
    // Cursors bind actor, treasury and filter, so a page token cannot be replayed elsewhere.
    let tag = format!("reports:{treasury_id}:{user}");
    let query = parse_snapshot_query(
        cleaned_query.as_deref(),
        &session.user.org_id,
        &tag,
        false,
        now,
        &trace_id,
    )?;

    let report = {
        let store = backend.store.read().expect("backend read lock");
        export_snapshot_report(
            &store,
            &session.user.org_id,
            &treasury_id,
            &tag,
            query.snapshot_seq,
            query.last_seq,
            &query.last_id,
            query.limit,
            now,
        )
    };

    match format {
        ReportFormat::Journal => unreachable!("journal handled before the ledger snapshot"),
        ReportFormat::Json => Ok(json_private_response(StatusCode::OK, &report)),
        ReportFormat::Csv => Ok(text_private_download_response(
            "text/csv; charset=utf-8",
            "attachment; filename=\"treasury-report.csv\"",
            format_csv_export(&report),
        )),
        ReportFormat::Jsonl => Ok(text_private_download_response(
            "application/x-ndjson; charset=utf-8",
            "attachment; filename=\"treasury-report.jsonl\"",
            format_jsonl_export(&report),
        )),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn export_snapshot_report(
    store: &BackendStore,
    org_id: &str,
    treasury_id: &str,
    cursor_tag: &str,
    snapshot_seq: Option<u64>,
    last_seq: u64,
    last_id: &str,
    limit: usize,
    now_secs: u64,
) -> Report {
    let snap = snapshot_seq.unwrap_or(store.next_row_no);

    enum CombinedRow<'a> {
        Ledger(&'a LedgerEntry),
        Audit(&'a AuditEvent),
    }

    let mut combined: Vec<(u64, &str, CombinedRow<'_>)> = Vec::new();
    for r in &store.ledger {
        if r.entry.org_id == org_id
            && r.entry.treasury_id == treasury_id
            && r.row_no <= snap
            && (r.row_no > last_seq || (r.row_no == last_seq && r.entry.id.as_str() > last_id))
        {
            combined.push((r.row_no, r.entry.id.as_str(), CombinedRow::Ledger(&r.entry)));
        }
    }
    for r in &store.audit {
        if r.event.org_id == org_id
            && r.event.treasury_id == treasury_id
            && r.row_no <= snap
            && (r.row_no > last_seq || (r.row_no == last_seq && r.event.id.as_str() > last_id))
        {
            combined.push((r.row_no, r.event.id.as_str(), CombinedRow::Audit(&r.event)));
        }
    }

    combined.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    let take = combined.len().min(limit);
    let has_more = combined.len() > take;
    let next = if has_more {
        let last = &combined[take - 1];
        encode_snapshot_cursor(org_id, cursor_tag, "", snap, last.0, last.1, now_secs)
    } else {
        "END".to_owned()
    };

    let mut ledger = Vec::new();
    let mut audit = Vec::new();
    for (_, _, item) in combined.into_iter().take(take) {
        match item {
            CombinedRow::Ledger(entry) => ledger.push(entry.clone()),
            CombinedRow::Audit(event) => audit.push(event.clone()),
        }
    }

    Report {
        as_of: format_utc_rfc3339(now_secs),
        ledger,
        audit,
        next,
    }
}

pub fn redact_sensitive(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;

    while i < len {
        if let Some(advance) = try_redact_postgres_dsn(raw, i, &mut out) {
            i += advance;
            continue;
        }
        if let Some(advance) = try_redact_bearer_token(raw, i, &mut out) {
            i += advance;
            continue;
        }
        if let Some(advance) = try_redact_session_cookie(raw, i, &mut out) {
            i += advance;
            continue;
        }
        if let Some(advance) = try_redact_hex_key(raw, i, &mut out) {
            i += advance;
            continue;
        }

        let ch = raw[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

pub fn sanitize_report_error(err: &str) -> String {
    let redacted = redact_sensitive(err);
    let mut normalized = String::with_capacity(redacted.len().min(DEFAULT_MAX_BYTES));
    let mut prev_space = false;

    for ch in redacted.chars() {
        let mapped = match ch {
            '\r' | '\n' | '\t' => ' ',
            c if c.is_control() => continue,
            c => c,
        };
        if mapped == ' ' {
            if !prev_space && !normalized.is_empty() {
                normalized.push(' ');
                prev_space = true;
            }
        } else {
            normalized.push(mapped);
            prev_space = false;
        }
    }

    let trimmed = normalized.trim();
    if trimmed.len() <= DEFAULT_MAX_BYTES {
        return trimmed.to_owned();
    }

    let target = DEFAULT_MAX_BYTES.saturating_sub(3);
    let mut cut = target;
    while cut > 0 && !trimmed.is_char_boundary(cut) {
        cut -= 1;
    }
    let mut truncated = trimmed[..cut].to_owned();
    truncated.push_str("...");
    truncated
}

pub fn csv_escape_cell(raw: &str) -> String {
    let neutralized = if needs_formula_neutralization(raw) {
        let mut s = String::with_capacity(raw.len() + 1);
        s.push('\'');
        s.push_str(raw);
        s
    } else {
        raw.to_owned()
    };

    if neutralized.contains([',', '"', '\n', '\r']) {
        let mut quoted = String::with_capacity(neutralized.len() + 4);
        quoted.push('"');
        for ch in neutralized.chars() {
            if ch == '"' {
                quoted.push_str("\"\"");
            } else {
                quoted.push(ch);
            }
        }
        quoted.push('"');
        quoted
    } else {
        neutralized
    }
}

pub fn format_csv_export(report: &Report) -> String {
    let mut out = String::from(
        "record_type,as_of,id,treasury_id,primary_ref,secondary_ref,amount,asset,evidence_id,occurred_at\n",
    );

    for entry in &report.ledger {
        let row = [
            csv_escape_cell("ledger"),
            csv_escape_cell(&report.as_of),
            csv_escape_cell(&entry.id),
            csv_escape_cell(&entry.treasury_id),
            csv_escape_cell(&redact_sensitive(bucket_name(&entry.debit))),
            csv_escape_cell(&redact_sensitive(bucket_name(&entry.credit))),
            csv_escape_cell(&entry.amount),
            csv_escape_cell(&entry.asset),
            csv_escape_cell(&entry.evidence_id),
            csv_escape_cell(&entry.occurred_at),
        ];
        out.push_str(&row.join(","));
        out.push('\n');
    }

    for event in &report.audit {
        let actor = redact_sensitive(&event.actor);
        let kind = redact_sensitive(&event.kind);
        let row = [
            csv_escape_cell("audit"),
            csv_escape_cell(&report.as_of),
            csv_escape_cell(&event.id),
            csv_escape_cell(&event.treasury_id),
            csv_escape_cell(&actor),
            csv_escape_cell(&kind),
            csv_escape_cell(""),
            csv_escape_cell(""),
            csv_escape_cell(&event.evidence_id),
            csv_escape_cell(&event.occurred_at),
        ];
        out.push_str(&row.join(","));
        out.push('\n');
    }

    out
}

pub fn format_jsonl_export(report: &Report) -> String {
    let mut out = String::new();
    let as_of = escape_json_str(&report.as_of);

    for entry in &report.ledger {
        out.push_str("{\"recordType\":\"ledger\",\"asOf\":");
        out.push_str(&as_of);
        out.push_str(",\"id\":");
        out.push_str(&escape_json_str(&entry.id));
        out.push_str(",\"treasuryId\":");
        out.push_str(&escape_json_str(&entry.treasury_id));
        out.push_str(",\"debit\":");
        out.push_str(&escape_json_str(bucket_name(&entry.debit)));
        out.push_str(",\"credit\":");
        out.push_str(&escape_json_str(bucket_name(&entry.credit)));
        out.push_str(",\"amount\":");
        out.push_str(&escape_json_str(&entry.amount));
        out.push_str(",\"asset\":");
        out.push_str(&escape_json_str(&entry.asset));
        out.push_str(",\"evidenceId\":");
        out.push_str(&escape_json_str(&entry.evidence_id));
        out.push_str(",\"occurredAt\":");
        out.push_str(&escape_json_str(&entry.occurred_at));
        out.push_str("}\n");
    }

    for event in &report.audit {
        let actor = redact_sensitive(&event.actor);
        let kind = redact_sensitive(&event.kind);
        out.push_str("{\"recordType\":\"audit\",\"asOf\":");
        out.push_str(&as_of);
        out.push_str(",\"id\":");
        out.push_str(&escape_json_str(&event.id));
        out.push_str(",\"treasuryId\":");
        out.push_str(&escape_json_str(&event.treasury_id));
        out.push_str(",\"actor\":");
        out.push_str(&escape_json_str(&actor));
        out.push_str(",\"kind\":");
        out.push_str(&escape_json_str(&kind));
        out.push_str(",\"evidenceId\":");
        out.push_str(&escape_json_str(&event.evidence_id));
        out.push_str(",\"occurredAt\":");
        out.push_str(&escape_json_str(&event.occurred_at));
        out.push_str("}\n");
    }

    out
}

/// Splits `format` and `invoiceId` from the snapshot query. Err on a repeated or malformed invoiceId.
#[allow(clippy::type_complexity)]
fn extract_format_param(
    raw_query: Option<&str>,
) -> Result<(ReportFormat, Option<String>, Option<String>), ()> {
    let Some(raw) = raw_query.filter(|r| !r.is_empty()) else {
        return Ok((ReportFormat::Json, None, None));
    };
    let mut format = ReportFormat::Json;
    let mut invoice: Option<String> = None;
    let mut kept: Vec<&str> = Vec::new();
    for pair in raw.split('&') {
        if let Some(val) = pair.strip_prefix("format=") {
            format = match val {
                "csv" => ReportFormat::Csv,
                "jsonl" | "ndjson" => ReportFormat::Jsonl,
                "journal" => ReportFormat::Journal,
                _ => ReportFormat::Json,
            };
        } else if let Some(val) = pair.strip_prefix("invoiceId=") {
            if invoice.is_some() || !crate::auth::is_valid_uuid_v4(val) {
                return Err(());
            }
            invoice = Some(val.to_owned());
        } else if !pair.is_empty() {
            kept.push(pair);
        }
    }
    let cleaned = (!kept.is_empty()).then(|| kept.join("&"));
    Ok((format, invoice, cleaned))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct JournalLeg {
    decision_id: String,
    invoice_id: String,
    invoice_number: String,
    leg_id: String,
    fact_id: String,
    decision: &'static str,
    actor_id: String,
    amount: String,
    reason: String,
    prior_revision: u32,
    /// false: the fact names no receipt, so gross, fees, liability and tx references are not known here.
    settled: bool,
    balanced: Option<bool>,
    gross: Option<String>,
    fee: Option<String>,
    net: Option<String>,
    received: Option<String>,
    liability: Option<String>,
    disposition: Option<&'static str>,
    source_asset: Option<String>,
    destination_asset: Option<String>,
    source_tx: Option<String>,
    destination_tx: Option<String>,
    totals: Vec<crate::treasury::AssetBalanceTotals>,
    entries: Vec<LedgerEntry>,
}

#[derive(serde::Serialize)]
struct JournalPage {
    #[serde(rename = "asOf")]
    as_of: String,
    items: Vec<JournalLeg>,
    next: String,
}

/// Finance decisions with the balanced journal of the receipt each one accepted, paged under one pinned cut
/// of the append-only decision list. Later decisions and later ledger rows never move a page boundary.
#[allow(clippy::too_many_arguments)]
async fn journal_page(
    backend: &crate::treasury::BackendState,
    org_id: &str,
    treasury_id: &str,
    user: &str,
    invoice: Option<&str>,
    cleaned_query: Option<&str>,
    now: u64,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let tag = format!("journal:{treasury_id}:{user}:{}", invoice.unwrap_or(""));
    let q = parse_snapshot_query(cleaned_query, org_id, &tag, false, now, trace_id)?;
    let (cut, rows) = crate::suppliers::decisions_snapshot(
        backend,
        org_id,
        treasury_id,
        invoice,
        q.snapshot_seq.map(|s| s as usize),
        trace_id,
    )
    .await?;
    // sequence = index + 1; the cursor carries the last sequence and id already returned
    let rows: Vec<_> = rows
        .into_iter()
        .filter(|(i, d, _)| {
            let seq = *i as u64 + 1;
            seq > q.last_seq || (seq == q.last_seq && d.id.as_str() > q.last_id.as_str())
        })
        .collect();
    let take = rows.len().min(q.limit);
    let next = match rows.get(take.wrapping_sub(1)).filter(|_| rows.len() > take) {
        Some((i, d, _)) => {
            encode_snapshot_cursor(org_id, &tag, "", cut as u64, *i as u64 + 1, &d.id, now)
        }
        None => "END".to_owned(),
    };
    let store = backend.store.read().expect("backend read lock");
    let items = rows
        .into_iter()
        .take(take)
        .map(|(_, d, number)| {
            let f = crate::treasury::settlement_facts(&store, org_id, treasury_id, &d.fact_id);
            let s = |v: u128| Some(v.to_string());
            JournalLeg {
                decision_id: d.id,
                invoice_id: d.invoice_id,
                invoice_number: number,
                leg_id: d.leg_id,
                fact_id: d.fact_id,
                decision: d.decision,
                actor_id: d.actor_id,
                amount: d.amount.to_string(),
                reason: d.reason,
                prior_revision: d.prior_revision,
                settled: f.is_some(),
                balanced: f.as_ref().map(|f| f.balanced),
                gross: f.as_ref().and_then(|f| s(f.gross)),
                fee: f.as_ref().and_then(|f| s(f.fee)),
                net: f.as_ref().and_then(|f| s(f.net)),
                received: f.as_ref().and_then(|f| s(f.received)),
                liability: f.as_ref().and_then(|f| s(f.liability)),
                disposition: f.as_ref().map(|f| f.disposition),
                source_asset: f.as_ref().map(|f| f.source_asset.clone()),
                destination_asset: f.as_ref().map(|f| f.destination_asset.clone()),
                source_tx: f.as_ref().and_then(|f| f.source_tx.clone()),
                destination_tx: f.as_ref().map(|f| f.destination_tx.clone()),
                totals: f.as_ref().map(|f| f.totals.clone()).unwrap_or_default(),
                entries: f.map(|f| f.entries).unwrap_or_default(),
            }
        })
        .collect();
    Ok(json_private_response(
        StatusCode::OK,
        &JournalPage {
            as_of: format_utc_rfc3339(now),
            items,
            next,
        },
    ))
}

fn bucket_name(bucket: &Bucket) -> &'static str {
    match bucket {
        Bucket::Opening => "opening",
        Bucket::Free => "free",
        Bucket::Held => "held",
        Bucket::Transit => "transit",
        Bucket::Bridge => "bridge",
        Bucket::Fees => "fees",
        Bucket::Claim => "claim",
        Bucket::Deposit => "deposit",
        Bucket::Beneficiary => "beneficiary",
        Bucket::Discrepancy => "discrepancy",
    }
}

fn escape_json_str(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn needs_formula_neutralization(raw: &str) -> bool {
    if raw.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        return true;
    }
    let trimmed = raw.trim_start_matches([' ', '\t', '\r', '\n']);
    trimmed.starts_with(['=', '+', '-', '@'])
}

fn text_private_download_response(
    content_type: &'static str,
    content_disposition: &'static str,
    body: String,
) -> Response {
    let mut resp = (StatusCode::OK, body).into_response();
    let headers = resp.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static(content_disposition),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store, max-age=0"),
    );
    headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp
}

fn try_redact_postgres_dsn(raw: &str, start: usize, out: &mut String) -> Option<usize> {
    let rest = &raw.as_bytes()[start..];
    let scheme_len = if starts_with_ascii_ignore_case(rest, b"postgresql://") {
        13
    } else if starts_with_ascii_ignore_case(rest, b"postgres://") {
        11
    } else {
        return None;
    };

    let mut end = scheme_len;
    while end < rest.len() {
        let b = rest[end];
        if b.is_ascii_whitespace()
            || matches!(
                b,
                b'"' | b'\'' | b',' | b';' | b')' | b']' | b'}' | b'<' | b'>'
            )
        {
            break;
        }
        end += 1;
    }

    if scheme_len == 13 {
        out.push_str("postgresql://[REDACTED]");
    } else {
        out.push_str("postgres://[REDACTED]");
    }
    Some(end)
}

fn try_redact_bearer_token(raw: &str, start: usize, out: &mut String) -> Option<usize> {
    let bytes = raw.as_bytes();
    if start > 0 && is_word_byte(bytes[start - 1]) {
        return None;
    }
    let rest = &bytes[start..];
    if !starts_with_ascii_ignore_case(rest, b"bearer") {
        return None;
    }
    let mut pos = 6;
    if pos >= rest.len() || !rest[pos].is_ascii_whitespace() {
        return None;
    }
    while pos < rest.len() && rest[pos].is_ascii_whitespace() {
        pos += 1;
    }
    let tok_start = pos;
    while pos < rest.len() {
        let b = rest[pos];
        if b.is_ascii_whitespace()
            || matches!(
                b,
                b'"' | b'\'' | b',' | b';' | b')' | b']' | b'}' | b'<' | b'>'
            )
        {
            break;
        }
        pos += 1;
    }
    if pos == tok_start {
        return None;
    }

    out.push_str("Bearer [REDACTED]");
    Some(pos)
}

fn try_redact_session_cookie(raw: &str, start: usize, out: &mut String) -> Option<usize> {
    let bytes = raw.as_bytes();
    if start > 0 && is_word_byte(bytes[start - 1]) {
        return None;
    }
    let rest = &bytes[start..];
    let matched_prefix = if starts_with_ascii_ignore_case(rest, b"__Host-orbitra=") {
        b"__Host-orbitra=".as_slice()
    } else if starts_with_ascii_ignore_case(rest, b"orbitra_session=") {
        b"orbitra_session=".as_slice()
    } else {
        return None;
    };
    let mut end = matched_prefix.len();
    while end < rest.len() {
        let b = rest[end];
        if b.is_ascii_whitespace()
            || matches!(
                b,
                b';' | b'&' | b'"' | b'\'' | b',' | b')' | b']' | b'}' | b'<' | b'>'
            )
        {
            break;
        }
        end += 1;
    }
    let label = if matched_prefix.len() == b"__Host-orbitra=".len() {
        "__Host-orbitra=[REDACTED]"
    } else {
        "orbitra_session=[REDACTED]"
    };
    out.push_str(label);
    Some(end)
}

fn try_redact_hex_key(raw: &str, start: usize, out: &mut String) -> Option<usize> {
    let bytes = raw.as_bytes();
    if start > 0 && bytes[start - 1].is_ascii_alphanumeric() {
        return None;
    }
    let rest = &bytes[start..];
    let (prefix_len, hex_slice) = if starts_with_ascii_ignore_case(rest, b"0x") {
        (2, &rest[2..])
    } else {
        (0, rest)
    };

    let mut hex_len = 0;
    while hex_len < hex_slice.len() && hex_slice[hex_len].is_ascii_hexdigit() {
        hex_len += 1;
    }
    if hex_len < 64 {
        return None;
    }
    let total = prefix_len + hex_len;
    if total < rest.len() && rest[total].is_ascii_alphanumeric() {
        return None;
    }

    out.push_str("[REDACTED]");
    Some(total)
}

fn starts_with_ascii_ignore_case(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len() && haystack[..needle.len()].eq_ignore_ascii_case(needle)
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_bearer_cookie_dsn_and_hex_key() {
        let key = "a".repeat(64);
        let sample = format!(
            "Authorization: Bearer tok_123.abc Cookie: orbitra_session=sess999; postgres://admin:s3cret@db.local:5432/orbitra key=0x{key}"
        );
        let out = redact_sensitive(&sample);
        assert!(!out.contains("tok_123.abc"));
        assert!(!out.contains("sess999"));
        assert!(!out.contains("admin:s3cret"));
        assert!(!out.contains(&key));
        assert!(out.contains("Bearer [REDACTED]"));
        assert!(out.contains("orbitra_session=[REDACTED]"));
        assert!(out.contains("postgres://[REDACTED]"));
    }

    #[test]
    fn neutralizes_csv_formula_injection_and_quotes() {
        assert_eq!(csv_escape_cell("=CMD()"), "'=CMD()");
        assert_eq!(csv_escape_cell("+1+2"), "'+1+2");
        assert_eq!(csv_escape_cell("-100"), "'-100");
        assert_eq!(csv_escape_cell("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(csv_escape_cell("=a,\"b\""), "\"'=a,\"\"b\"\"\"");
    }

    #[test]
    fn sanitizes_multiline_errors_with_secrets() {
        let err = "line1\npostgres://u:p@host/db\tBearer abc123\r\nok";
        let sanitized = sanitize_report_error(err);
        assert!(!sanitized.contains('\n'));
        assert!(!sanitized.contains('\r'));
        assert!(!sanitized.contains("u:p"));
        assert!(!sanitized.contains("abc123"));
    }
}
