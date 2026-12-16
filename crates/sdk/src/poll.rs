use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{
    Client, Error, ErrorCode, Id, Intent, IntentPageRequest, IntentRequest, OrbitraError,
    PageQuery, ReceiptOutcome, Status, Time, Transition, Transport,
};

pub const POLL_FAST_INTERVAL_MS: u64 = 5_000;
pub const POLL_BACKOFF_AFTER_MS: u64 = 120_000;
pub const POLL_SLOW_INTERVAL_MS: u64 = 30_000;
pub const POLL_MAX_DURATION_MS: u64 = 1_800_000;

const ZERO_TRACE_ID: &str = "00000000-0000-4000-8000-000000000000";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PollStopReason {
    Running,
    Terminal,
    Timeout,
    HiddenTab,
    ManualStop,
    Error,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PollSnapshot {
    pub intent_id: Id,
    pub intent: Option<Intent>,
    pub transitions: Vec<Transition>,
    pub receipt: Option<ReceiptOutcome>,
    pub receipt_http_status: Option<u16>,
    pub last_observed_at: Option<Time>,
    pub last_polled_at_ms: Option<u64>,
    pub current_interval_ms: u64,
    pub elapsed_ms: u64,
    pub poll_count: u32,
    pub stop_reason: PollStopReason,
    pub error: Option<OrbitraError>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PollOptions {
    pub intent_id: Id,
    pub fetch_receipt: bool,
    pub stop_on_recoverable: bool,
    pub fast_interval_ms: u64,
    pub backoff_after_ms: u64,
    pub slow_interval_ms: u64,
    pub max_duration_ms: u64,
}

impl PollOptions {
    pub fn new(intent_id: impl Into<Id>) -> Self {
        Self {
            intent_id: intent_id.into(),
            fetch_receipt: true,
            stop_on_recoverable: false,
            fast_interval_ms: POLL_FAST_INTERVAL_MS,
            backoff_after_ms: POLL_BACKOFF_AFTER_MS,
            slow_interval_ms: POLL_SLOW_INTERVAL_MS,
            max_duration_ms: POLL_MAX_DURATION_MS,
        }
    }
}

pub trait PollRuntime {
    fn now_ms(&self) -> u64;
    fn sleep(&self, duration: Duration);
    fn is_hidden(&self) -> bool {
        false
    }
    fn is_stopped(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemPollRuntime;

impl PollRuntime for SystemPollRuntime {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    }

    fn sleep(&self, duration: Duration) {
        if !duration.is_zero() {
            std::thread::sleep(duration);
        }
    }
}

pub fn is_terminal_status(status: &Status, stop_on_recoverable: bool) -> bool {
    match status {
        Status::Completed
        | Status::Reclaimed
        | Status::ReconciliationRequired
        | Status::FailedSource
        | Status::Cancelled
        | Status::Expired
        | Status::Denied => true,
        Status::Recoverable | Status::ActionFailed => stop_on_recoverable,
        _ => false,
    }
}

pub struct IntentPoller<'a, T: Transport, R: PollRuntime> {
    client: &'a Client<T>,
    options: PollOptions,
    runtime: R,
    seen_transitions: BTreeSet<(u32, Id)>,
    transitions_by_key: BTreeMap<(u32, Id), Transition>,
    cursor: Option<String>,
    session_start_ms: Option<u64>,
    manual_stopped: bool,
    snapshot: PollSnapshot,
}

impl<'a, T: Transport, R: PollRuntime> IntentPoller<'a, T, R> {
    pub fn new(client: &'a Client<T>, options: PollOptions, runtime: R) -> Self {
        let intent_id = options.intent_id.clone();
        let fast = options.fast_interval_ms;
        Self {
            client,
            options,
            runtime,
            seen_transitions: BTreeSet::new(),
            transitions_by_key: BTreeMap::new(),
            cursor: None,
            session_start_ms: None,
            manual_stopped: false,
            snapshot: PollSnapshot {
                intent_id,
                intent: None,
                transitions: Vec::new(),
                receipt: None,
                receipt_http_status: None,
                last_observed_at: None,
                last_polled_at_ms: None,
                current_interval_ms: fast,
                elapsed_ms: 0,
                poll_count: 0,
                stop_reason: PollStopReason::Running,
                error: None,
            },
        }
    }

    pub fn snapshot(&self) -> &PollSnapshot {
        &self.snapshot
    }

    pub fn runtime(&self) -> &R {
        &self.runtime
    }

    pub fn stop(&mut self) {
        self.manual_stopped = true;
        if self.snapshot.stop_reason == PollStopReason::Running {
            self.snapshot.stop_reason = PollStopReason::ManualStop;
        }
    }

    pub fn poll_once(&mut self) -> Result<PollSnapshot, OrbitraError> {
        let now_ms = self.runtime.now_ms();
        let start_ms = *self.session_start_ms.get_or_insert(now_ms);
        let elapsed_ms = now_ms.saturating_sub(start_ms);

        if self.runtime.is_hidden() {
            self.snapshot.elapsed_ms = elapsed_ms;
            self.snapshot.stop_reason = PollStopReason::HiddenTab;
            return Ok(self.snapshot.clone());
        }
        if self.manual_stopped || self.runtime.is_stopped() {
            self.snapshot.elapsed_ms = elapsed_ms;
            self.snapshot.stop_reason = PollStopReason::ManualStop;
            return Ok(self.snapshot.clone());
        }

        let intent_resp = self.client.intent(IntentRequest {
            intent_id: self.options.intent_id.clone(),
        })?;
        let intent = intent_resp.into_inner();

        let mut next_cursor = self.cursor.clone();
        for _ in 0..20 {
            let page_resp = self.client.timeline(IntentPageRequest {
                intent_id: self.options.intent_id.clone(),
                query: PageQuery {
                    cursor: next_cursor.clone(),
                    limit: None,
                },
            })?;
            let page = page_resp.into_inner();
            let empty_items = page.items.is_empty();
            for tr in page.items {
                let key = (tr.revision, tr.id.clone());
                self.seen_transitions.insert(key.clone());
                self.transitions_by_key.insert(key, tr);
            }
            if page.next == "END"
                || Some(page.next.as_str()) == next_cursor.as_deref()
                || empty_items
            {
                if page.next != "END" && !page.next.is_empty() && page.next != "Fixture" {
                    self.cursor = Some(page.next);
                }
                break;
            }
            self.cursor = Some(page.next.clone());
            next_cursor = Some(page.next);
        }

        let transitions: Vec<Transition> = self.transitions_by_key.values().cloned().collect();

        let should_fetch_receipt = self.options.fetch_receipt
            && matches!(
                intent.status,
                Status::Completed
                    | Status::Received
                    | Status::ActionPending
                    | Status::ActionFailed
                    | Status::Recoverable
            );
        let needs_receipt = !matches!(self.snapshot.receipt, Some(ReceiptOutcome::Finalized(_)));
        if should_fetch_receipt && needs_receipt {
            match self.client.receipt(IntentRequest {
                intent_id: self.options.intent_id.clone(),
            }) {
                Ok(resp) => {
                    self.snapshot.receipt_http_status = Some(resp.status());
                    self.snapshot.receipt = Some(resp.into_inner());
                }
                Err(err) if err.status == 404 => {}
                Err(err) => {
                    self.snapshot.stop_reason = PollStopReason::Error;
                    self.snapshot.error = Some(err.clone());
                    return Err(err);
                }
            }
        }

        let last_observed_at = transitions
            .last()
            .map(|t| t.observed_at.clone())
            .unwrap_or_else(|| format_utc_ms(now_ms));

        let next_interval_ms = if elapsed_ms >= self.options.backoff_after_ms {
            self.options.slow_interval_ms
        } else {
            self.options.fast_interval_ms
        };

        let stop_reason = if is_terminal_status(&intent.status, self.options.stop_on_recoverable) {
            PollStopReason::Terminal
        } else if elapsed_ms >= self.options.max_duration_ms {
            PollStopReason::Timeout
        } else {
            PollStopReason::Running
        };

        self.snapshot.intent = Some(intent);
        self.snapshot.transitions = transitions;
        self.snapshot.last_observed_at = Some(last_observed_at);
        self.snapshot.last_polled_at_ms = Some(now_ms);
        self.snapshot.current_interval_ms = next_interval_ms;
        self.snapshot.elapsed_ms = elapsed_ms;
        self.snapshot.poll_count = self.snapshot.poll_count.saturating_add(1);
        self.snapshot.stop_reason = stop_reason;
        self.snapshot.error = None;

        Ok(self.snapshot.clone())
    }

    pub fn start(&mut self) -> Result<PollSnapshot, OrbitraError> {
        self.manual_stopped = false;
        self.session_start_ms = Some(self.runtime.now_ms());
        self.run_loop()
    }

    pub fn resume(&mut self) -> Result<PollSnapshot, OrbitraError> {
        self.manual_stopped = false;
        self.session_start_ms = Some(self.runtime.now_ms());
        self.snapshot.elapsed_ms = 0;
        self.snapshot.current_interval_ms = self.options.fast_interval_ms;
        self.snapshot.stop_reason = PollStopReason::Running;
        self.snapshot.error = None;
        self.run_loop()
    }

    fn run_loop(&mut self) -> Result<PollSnapshot, OrbitraError> {
        loop {
            if self.runtime.is_hidden() {
                let elapsed = self
                    .session_start_ms
                    .map_or(0, |s| self.runtime.now_ms().saturating_sub(s));
                self.snapshot.elapsed_ms = elapsed;
                self.snapshot.stop_reason = PollStopReason::HiddenTab;
                return Ok(self.snapshot.clone());
            }
            if self.manual_stopped || self.runtime.is_stopped() {
                self.snapshot.stop_reason = PollStopReason::ManualStop;
                return Ok(self.snapshot.clone());
            }

            let snap = match self.poll_once() {
                Ok(s) => s,
                Err(err) => {
                    self.snapshot.stop_reason = PollStopReason::Error;
                    self.snapshot.error = Some(err.clone());
                    return Err(err);
                }
            };

            if snap.stop_reason != PollStopReason::Running {
                return Ok(snap);
            }

            let remaining_ms = self.options.max_duration_ms.saturating_sub(snap.elapsed_ms);
            if remaining_ms == 0 {
                self.snapshot.stop_reason = PollStopReason::Timeout;
                return Ok(self.snapshot.clone());
            }

            let wait_ms = snap.current_interval_ms.min(remaining_ms);
            self.runtime.sleep(Duration::from_millis(wait_ms));

            if self.runtime.is_hidden() {
                let elapsed = self
                    .session_start_ms
                    .map_or(0, |s| self.runtime.now_ms().saturating_sub(s));
                self.snapshot.elapsed_ms = elapsed;
                self.snapshot.stop_reason = PollStopReason::HiddenTab;
                return Ok(self.snapshot.clone());
            }
            if self.manual_stopped || self.runtime.is_stopped() {
                self.snapshot.stop_reason = PollStopReason::ManualStop;
                return Ok(self.snapshot.clone());
            }
            let post_sleep_elapsed = self
                .session_start_ms
                .map_or(0, |s| self.runtime.now_ms().saturating_sub(s));
            if post_sleep_elapsed >= self.options.max_duration_ms {
                self.snapshot.elapsed_ms = post_sleep_elapsed;
                self.snapshot.stop_reason = PollStopReason::Timeout;
                return Ok(self.snapshot.clone());
            }
        }
    }
}

pub fn poll_intent<T: Transport, R: PollRuntime>(
    client: &Client<T>,
    options: PollOptions,
    runtime: R,
) -> Result<PollSnapshot, OrbitraError> {
    let mut poller = IntentPoller::new(client, options, runtime);
    poller.start()
}

pub fn poll_intent_default<T: Transport>(
    client: &Client<T>,
    intent_id: impl Into<Id>,
) -> Result<PollSnapshot, OrbitraError> {
    poll_intent(client, PollOptions::new(intent_id), SystemPollRuntime)
}

pub fn derive_idempotency_key(operation: &str, subject_id: &str, digest: &str, attempt: u32) -> Id {
    let mut preimage = Vec::new();
    preimage.extend_from_slice(b"ORBITRA/IDEMPOTENCY/1\0");
    preimage.extend_from_slice(operation.as_bytes());
    preimage.push(0);
    preimage.extend_from_slice(subject_id.as_bytes());
    preimage.push(0);
    preimage.extend_from_slice(digest.as_bytes());
    preimage.push(0);
    preimage.extend_from_slice(attempt.to_string().as_bytes());

    let hash = sha256_bytes(&preimage);
    let mut b = [0u8; 16];
    b.copy_from_slice(&hash[..16]);
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3],
        b[4], b[5],
        b[6], b[7],
        b[8], b[9],
        b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

#[derive(Clone, Debug)]
struct IdempotencyEntry<V> {
    body_hash: [u8; 32],
    result: V,
}

#[derive(Clone, Debug)]
pub struct IdempotencyGuard<V> {
    records: BTreeMap<(String, Id), IdempotencyEntry<V>>,
}

impl<V> Default for IdempotencyGuard<V> {
    fn default() -> Self {
        Self {
            records: BTreeMap::new(),
        }
    }
}

impl<V: Clone> IdempotencyGuard<V> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn execute<F>(
        &mut self,
        operation: &str,
        key: &str,
        canonical_body: &str,
        call: F,
    ) -> Result<V, OrbitraError>
    where
        F: FnOnce(&str) -> Result<V, OrbitraError>,
    {
        let body_hash = sha256_bytes(canonical_body.as_bytes());
        let map_key = (operation.to_owned(), key.to_owned());
        if let Some(existing) = self.records.get(&map_key) {
            if existing.body_hash != body_hash {
                return Err(OrbitraError::new(
                    409,
                    Error {
                        code: ErrorCode::IdempotencyMismatch,
                        message: "This key belongs to a different request.".to_owned(),
                        next_step: "Inspect the earlier request.".to_owned(),
                        retryable: false,
                        trace_id: ZERO_TRACE_ID.to_owned(),
                    },
                ));
            }
            return Ok(existing.result.clone());
        }
        let result = call(key)?;
        self.records.insert(
            map_key,
            IdempotencyEntry {
                body_hash,
                result: result.clone(),
            },
        );
        Ok(result)
    }
}

fn format_utc_ms(ms: u64) -> String {
    let secs = ms / 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut buf = data.to_vec();
    buf.push(0x80);
    while (buf.len() % 64) != 56 {
        buf.push(0);
    }
    buf.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in buf.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (&wi, &ki) in w.iter().zip(K.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(ki)
                .wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_constants_and_idempotency_key_match_spec() {
        assert_eq!(POLL_FAST_INTERVAL_MS, 5_000);
        assert_eq!(POLL_BACKOFF_AFTER_MS, 120_000);
        assert_eq!(POLL_SLOW_INTERVAL_MS, 30_000);
        assert_eq!(POLL_MAX_DURATION_MS, 1_800_000);

        let k0 = derive_idempotency_key("submit", "int-1", "0xaa", 0);
        let k0_repeat = derive_idempotency_key("submit", "int-1", "0xaa", 0);
        let k1 = derive_idempotency_key("submit", "int-1", "0xaa", 1);
        assert_eq!(k0, k0_repeat);
        assert_ne!(k0, k1);
        assert_eq!(k0.len(), 36);
    }

    #[test]
    fn idempotency_guard_replays_identical_body_and_rejects_mismatch() {
        let mut guard: IdempotencyGuard<u32> = IdempotencyGuard::new();
        let key = derive_idempotency_key("submit", "int-2", "0xbb", 0);
        let first = guard
            .execute("submit", &key, "{\"amount\":\"10\"}", |_| Ok(42))
            .expect("initial call succeeds");
        let replay = guard
            .execute("submit", &key, "{\"amount\":\"10\"}", |_| {
                panic!("replay must not invoke closure")
            })
            .expect("replay succeeds");
        assert_eq!(first, 42);
        assert_eq!(replay, 42);

        let err = guard
            .execute("submit", &key, "{\"amount\":\"99\"}", |_| Ok(99))
            .expect_err("different payload must return 409 mismatch");
        assert_eq!(err.status, 409);
        assert_eq!(err.error.code, ErrorCode::IdempotencyMismatch);
    }
}
