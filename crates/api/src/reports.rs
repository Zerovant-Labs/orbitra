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

    // Downloads carry no cursor field, so they must be complete.
    let limit = match format {
        ReportFormat::Csv | ReportFormat::Jsonl => usize::MAX,
        _ => query.limit,
    };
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
            limit,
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

// ---- A68 recipient-scoped receipt shares (EVD-13) ----
//
// An operator who has recorded consent turns one settled receipt into an expiring, revocable token.
// The recipient sees only a fixed projection (status, and optionally asset and amount). Nothing that
// names the payer's books or the chain trail is copied in: no intent/treasury/invoice/attachment ids,
// no wallets, no transaction or message ids, no explorer links. The chain transfer itself stays
// publicly visible on its network; the response says so in a header.

use axum::extract::Request;
use orbitra_rail_common::{Ack, CreateShareInput, VerifyShareInput};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex as StdMutex, OnceLock, Weak},
};

use crate::auth::{
    apply_private_headers, ct_eq, hex_lower, is_valid_utc_rfc3339, is_valid_uuid_v4,
    json_cached_response, parse_json_body, read_body_up_to, sha256, AuthState,
};
use crate::treasury::{
    append_audit, auth_mutation, derive_scoped_hash, lookup_idem, parse_rfc3339_utc_seconds,
    save_idem, serialize_json_str, state_conflict, BackendState,
};

pub const SHARE_MAX_TTL_SECS: u64 = 30 * 24 * 3600;
const SHARE_DOMAIN: &[u8] = b"ORBITRA/SHARE_TOKEN/1";
const SHARE_DISCLOSURE: &str =
    "The underlying transfer stays visible on its public chain; this view only withholds Tallyrail records.";

#[derive(Clone, Debug)]
pub struct ShareRec {
    pub receipt_id: String,
    pub org_id: String,
    pub treasury_id: String,
    pub intent_id: String,
    pub token_digest: String,
    pub actor_id: String,
    pub consent_id: String,
    pub projection: serde_json::Value,
    pub created_at_secs: u64,
    pub expires_at_secs: u64,
    pub revoked: bool,
}

type ShareMap = Arc<tokio::sync::Mutex<BTreeMap<String, ShareRec>>>;
type ShareRegistry = StdMutex<
    HashMap<
        usize,
        (
            Weak<std::sync::RwLock<crate::treasury::BackendStore>>,
            ShareMap,
        ),
    >,
>;

/// Memory-only store for a backend without PostgreSQL (local and test runs); keyed like the supplier store.
fn share_map(backend: &BackendState) -> ShareMap {
    static REG: OnceLock<ShareRegistry> = OnceLock::new();
    let mut map = REG
        .get_or_init(|| StdMutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    map.retain(|_, (w, _)| w.strong_count() > 0);
    map.entry(Arc::as_ptr(&backend.store) as usize)
        .or_insert_with(|| (Arc::downgrade(&backend.store), Arc::default()))
        .1
        .clone()
}

fn token_digest(receipt_id: &str, token: &str) -> String {
    derive_scoped_hash(SHARE_DOMAIN, &[receipt_id, token])
}

fn is_hash(s: &str) -> bool {
    s.len() == 66
        && s.starts_with("0x")
        && s[2..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Decimal places of the two approved USDC assets; None for anything else (amount is then withheld).
pub(crate) fn asset_scale(asset: &str) -> Option<u8> {
    if asset == crate::treasury::STELLAR_USDC_ASSET_ID {
        Some(7)
    } else if asset == crate::treasury::SEPOLIA_USDC_ASSET_ID {
        Some(6)
    } else {
        None
    }
}

/// Digest the operator consents to: sha256 of the exact JSON body GET /intents/{id}/receipt returns.
/// A receipt that changed after consent no longer matches (409), so consent cannot widen silently.
pub fn receipt_digest(receipt: &orbitra_rail_common::Receipt) -> String {
    let bytes = serde_json::to_vec(receipt).unwrap_or_default();
    format!("0x{}", hex_lower(&sha256(&bytes)))
}

fn unavailable(trace_id: &str) -> ApiError {
    ApiError::not_found(trace_id)
}

pub async fn create_share(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    intent_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Reviewer,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(intent_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: CreateShareInput = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    let now = auth.now_secs();
    let expires = (is_valid_utc_rfc3339(&body.expires_at))
        .then(|| parse_rfc3339_utc_seconds(&body.expires_at).ok())
        .flatten()
        .filter(|e| *e > now && *e <= now + SHARE_MAX_TTL_SECS);
    let Some(expires_at_secs) = expires else {
        return Err(ApiError::invalid_request(trace_id));
    };
    if !is_hash(&body.digest) || !is_valid_uuid_v4(&body.consent_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "createShare", trace_id)? {
        return Ok(cached);
    }
    let projection = {
        let s = backend.store.read().expect("backend read lock");
        let agg = s
            .intents
            .get(intent_id)
            .filter(|a| a.intent.org_id == org && a.intent.treasury_id == treasury_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let receipt = agg
            .receipt
            .as_ref()
            .ok_or_else(|| state_conflict(trace_id))?;
        if receipt_digest(receipt) != body.digest {
            return Err(state_conflict(trace_id));
        }
        let status = serde_json::to_value(&agg.intent.status).unwrap_or_default();
        let mut p = serde_json::json!({
            "status": status,
            "verifiedAt": receipt.observed_at,
            "scope": if body.show_amount { "RECEIPT_STATUS_AMOUNT" } else { "RECEIPT_STATUS" },
        });
        if body.show_amount {
            let scale =
                asset_scale(&receipt.asset).ok_or_else(|| ApiError::invalid_request(trace_id))?;
            p["asset"] = receipt.asset.clone().into();
            p["amount"] = receipt.actual.clone().into();
            p["scale"] = scale.into();
        }
        p
    };
    let receipt_id = auth.new_uuid();
    let token = hex_lower(&auth.random_32());
    let rec = ShareRec {
        receipt_id: receipt_id.clone(),
        org_id: org.clone(),
        treasury_id: treasury_id.to_owned(),
        intent_id: intent_id.to_owned(),
        token_digest: token_digest(&receipt_id, &token),
        actor_id: ctx.session.user.id.clone(),
        consent_id: body.consent_id.clone(),
        projection,
        created_at_secs: now,
        expires_at_secs,
        revoked: false,
    };
    if let Some(pg) = &backend.pg {
        pg.insert_share(&rec, ctx.idem_claim(auth, "createShare").as_ref())
            .await
            .map_err(|e| {
                crate::suppliers::idem_error(&e, trace_id)
                    .unwrap_or_else(|| ApiError::dependency_unavailable(trace_id))
            })?;
    } else {
        share_map(backend)
            .lock()
            .await
            .insert(receipt_id.clone(), rec);
    }
    audit_share(
        backend,
        auth,
        &org,
        treasury_id,
        &ctx.session.user.id,
        "SHARE_CREATED",
        &receipt_id,
        trace_id,
    );
    let json = serialize_json_str(
        &serde_json::json!({"receiptId": receipt_id, "expiresAt": body.expires_at, "token": token}),
        trace_id,
    )
    .await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "createShare",
        StatusCode::CREATED,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::CREATED, json))
}

pub async fn revoke_share(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    receipt_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Reviewer,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(receipt_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "revokeShare", trace_id)? {
        return Ok(cached);
    }
    let found = if let Some(pg) = &backend.pg {
        pg.revoke_share(
            &org,
            treasury_id,
            receipt_id,
            &ctx.session.user.id,
            auth.now_secs(),
            ctx.idem_claim(auth, "revokeShare").as_ref(),
        )
        .await
        .map_err(|e| {
            crate::suppliers::idem_error(&e, trace_id)
                .unwrap_or_else(|| ApiError::dependency_unavailable(trace_id))
        })?
    } else {
        let m = share_map(backend);
        let mut g = m.lock().await;
        match g
            .get_mut(receipt_id)
            .filter(|r| r.org_id == org && r.treasury_id == treasury_id)
        {
            Some(r) => {
                r.revoked = true;
                true
            }
            None => false,
        }
    };
    if !found {
        return Err(ApiError::not_found(trace_id));
    }
    audit_share(
        backend,
        auth,
        &org,
        treasury_id,
        &ctx.session.user.id,
        "SHARE_REVOKED",
        receipt_id,
        trace_id,
    );
    let ack = Ack {
        id: receipt_id.to_owned(),
        accepted: true,
    };
    let json = serialize_json_str(&ack, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "revokeShare",
        StatusCode::OK,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::OK, json))
}

/// Public, unauthenticated. Every failure (unknown id, wrong token, expired, revoked, malformed) is the
/// same 404, so a caller cannot probe which receipt ids exist.
pub async fn verify_share(
    auth: &AuthState,
    backend: &BackendState,
    receipt_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    crate::ratelimit::check_rate_limit(
        "share_verify",
        &crate::ratelimit::extract_client_key(req.headers()),
        60,
        std::time::Duration::from_secs(60),
        trace_id,
    )?;
    let headers = req.headers().clone();
    let bytes = read_body_up_to(req, 1024, trace_id).await?;
    let body: VerifyShareInput = parse_json_body(&headers, &bytes, trace_id).await?;
    if !is_valid_uuid_v4(receipt_id)
        || body.token.len() != 64
        || !body.token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(unavailable(trace_id));
    }
    let digest = token_digest(receipt_id, &body.token.to_ascii_lowercase());
    let now = auth.now_secs();
    let projection: Option<serde_json::Value> = if let Some(pg) = &backend.pg {
        pg.lookup_share(receipt_id, &digest, now)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?
            .and_then(|t| serde_json::from_str(&t).ok())
    } else {
        share_map(backend)
            .lock()
            .await
            .get(receipt_id)
            .filter(|r| {
                ct_eq(r.token_digest.as_bytes(), digest.as_bytes())
                    && !r.revoked
                    && r.expires_at_secs > now
            })
            .map(|r| r.projection.clone())
    };
    let projection = projection.ok_or_else(|| unavailable(trace_id))?;
    let mut resp = json_cached_response(StatusCode::OK, projection.to_string());
    resp.headers_mut().insert(
        "x-orbitra-disclosure",
        HeaderValue::from_static(SHARE_DISCLOSURE),
    );
    apply_private_headers(resp.headers_mut());
    Ok(resp)
}

#[allow(clippy::too_many_arguments)]
fn audit_share(
    backend: &BackendState,
    auth: &AuthState,
    org: &str,
    treasury_id: &str,
    actor: &str,
    kind: &str,
    receipt_id: &str,
    trace_id: &str,
) {
    let evidence = derive_scoped_hash(b"ORBITRA/SHARE_EVIDENCE/1", &[kind, receipt_id]);
    let mut s = backend.store.write().expect("backend write lock");
    let _ = append_audit(
        &mut s,
        org,
        treasury_id,
        actor,
        kind,
        &evidence,
        trace_id,
        &format_utc_rfc3339(auth.now_secs()),
    );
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
