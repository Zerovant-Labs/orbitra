use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::http::HeaderMap;

use crate::auth::ApiError;

const MAX_KEYS: usize = 4096;

#[derive(Clone, Debug)]
struct Bucket {
    window_start: Instant,
    count: u32,
}

#[derive(Debug, Default)]
struct LimiterState {
    buckets: BTreeMap<String, Bucket>,
}

fn state() -> &'static Mutex<LimiterState> {
    static LIM: OnceLock<Mutex<LimiterState>> = OnceLock::new();
    LIM.get_or_init(|| Mutex::new(LimiterState::default()))
}

pub fn extract_client_key(headers: &HeaderMap) -> String {
    if let Some(v) = headers.get("x-real-ip").and_then(|h| h.to_str().ok()) {
        let trimmed = v.trim();
        if !trimmed.is_empty() && trimmed.len() <= 64 {
            return trimmed.to_owned();
        }
    }
    if let Some(v) = headers.get("x-forwarded-for").and_then(|h| h.to_str().ok()) {
        if let Some(first) = v.split(',').next() {
            let trimmed = first.trim();
            if !trimmed.is_empty() && trimmed.len() <= 64 {
                return trimmed.to_owned();
            }
        }
    }
    "local".to_owned()
}

pub fn check_rate_limit(
    bucket: &str,
    client_key: &str,
    limit: u32,
    window: Duration,
    trace_id: &str,
) -> Result<(), ApiError> {
    let now = Instant::now();
    check_at(bucket, client_key, limit, window, now, trace_id)
}

pub fn check_rate_limit_with_total(
    bucket: &str,
    client_key: &str,
    limit: u32,
    total: u32,
    window: Duration,
    trace_id: &str,
) -> Result<(), ApiError> {
    let now = Instant::now();
    check_with_total(bucket, client_key, limit, total, window, now, trace_id)
}

/// A per-client limit under a process-wide one for the same `bucket`. A used-up total refuses
/// before a client key is stored, so spoofed addresses cannot fill the table every limit shares.
fn check_with_total(
    bucket: &str,
    client_key: &str,
    limit: u32,
    total: u32,
    window: Duration,
    now: Instant,
    trace_id: &str,
) -> Result<(), ApiError> {
    let all = format!("{bucket}-all");
    if let Some(b) = state()
        .lock()
        .expect("rate limiter lock")
        .buckets
        .get(&format!("{all}:all"))
    {
        let elapsed = now.saturating_duration_since(b.window_start);
        if elapsed < window && b.count >= total {
            let retry_after = window.saturating_sub(elapsed).as_secs().max(1);
            return Err(ApiError::rate_limited(trace_id, retry_after));
        }
    }
    check_at(bucket, client_key, limit, window, now, trace_id)?;
    check_at(&all, "all", total, window, now, trace_id)
}

fn check_at(
    bucket: &str,
    client_key: &str,
    limit: u32,
    window: Duration,
    now: Instant,
    trace_id: &str,
) -> Result<(), ApiError> {
    let mut guard = state().lock().expect("rate limiter lock");
    if guard.buckets.len() >= MAX_KEYS {
        guard
            .buckets
            .retain(|_, b| now.saturating_duration_since(b.window_start) < window);
        if guard.buckets.len() >= MAX_KEYS {
            return Err(ApiError::rate_limited(trace_id, window.as_secs().max(1)));
        }
    }
    let key = format!("{bucket}:{client_key}");
    let entry = guard.buckets.entry(key).or_insert(Bucket {
        window_start: now,
        count: 0,
    });
    let elapsed = now.saturating_duration_since(entry.window_start);
    if elapsed >= window {
        entry.window_start = now;
        entry.count = 1;
        return Ok(());
    }
    if entry.count >= limit {
        let retry_after = window.saturating_sub(elapsed).as_secs().max(1);
        return Err(ApiError::rate_limited(trace_id, retry_after));
    }
    entry.count = entry.count.saturating_add(1);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;

    #[test]
    fn rate_limiter_enforces_window_and_retry_after() {
        let start = Instant::now();
        let w = Duration::from_secs(60);
        let bucket = "test-rl-bucket";
        assert!(check_at(bucket, "198.51.100.1", 2, w, start, "t1").is_ok());
        assert!(check_at(bucket, "198.51.100.1", 2, w, start, "t2").is_ok());
        let err = check_at(bucket, "198.51.100.1", 2, w, start, "t3").unwrap_err();
        assert_eq!(err.status, StatusCode::TOO_MANY_REQUESTS);
        assert!(err.retry_after.unwrap_or(0) >= 1);
        assert!(check_at(bucket, "198.51.100.2", 2, w, start, "t4").is_ok());
        assert!(check_at(bucket, "198.51.100.1", 2, w, start + w, "t5").is_ok());
    }

    #[test]
    fn an_exhausted_total_stores_no_new_client_key() {
        let (now, w) = (Instant::now(), Duration::from_secs(60));
        let hit = |b: &str, c: &str| check_with_total(b, c, 1, 2, w, now, "t").is_ok();
        // A refused client does not use up the total.
        assert!(hit("test-total", "a"));
        assert!(!hit("test-total", "a"));
        assert!(hit("test-total", "b"));
        // Spoofed addresses past the total must not fill the table every other limit shares.
        assert!(!hit("test-total", "c"));
        assert!(!state().lock().unwrap().buckets.contains_key("test-total:c"));
    }
}
