use crate::ingest::{
    append_audit_event, format_utc_rfc3339, ingest, is_allowed_outbox_topic, is_valid_hash,
    is_valid_uuid, parse_rfc3339_utc_seconds, sql_escape, AuditSpec, DeadLetterAlert, IndexerError,
    IndexerStore, ObserveEvent, PgExec, EPOCH_RFC3339,
};
use core::fmt;
use orbitra_rail_common::{Incident, OutboxJob, Outcome};

pub const LEASE_DURATION_SECS: u64 = 30;
pub const MAX_ATTEMPTS: u32 = 8;
pub const BACKOFF_SECONDS: [u64; 7] = [2, 4, 8, 16, 30, 60, 120];

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OutboxError {
    InvalidInput(&'static str),
    BroadcastForbidden(String),
    LeaseMismatch,
    AlreadyTerminal,
    Indexer(IndexerError),
}

impl fmt::Display for OutboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(m) => write!(f, "invalid outbox input: {m}"),
            Self::BroadcastForbidden(topic) => {
                write!(f, "never broadcast from a leased outbox job: {topic}")
            }
            Self::LeaseMismatch => write!(f, "outbox conditional lease check failed"),
            Self::AlreadyTerminal => write!(f, "outbox job already in terminal state"),
            Self::Indexer(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for OutboxError {}

impl From<IndexerError> for OutboxError {
    fn from(value: IndexerError) -> Self {
        Self::Indexer(value)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LeasedOutboxJob {
    pub job: OutboxJob,
    pub prior_lease_until: u64,
    pub leased_until: u64,
    pub consumer_id: String,
}

#[derive(Clone, Debug)]
pub enum OutboxEffect {
    Observe(Vec<ObserveEvent>),
    Export {
        treasury_id: String,
        evidence_id: String,
    },
    Fail {
        treasury_id: String,
        evidence_id: String,
        reason: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutboxApplyOutcome {
    pub job_id: String,
    pub outcome: Outcome,
    pub attempts: u32,
    pub due_at: String,
    pub lease_until: String,
    pub transitions_written: usize,
    pub ledger_entries_written: usize,
    pub dead_lettered: bool,
}

pub fn lease_sql(org_id: &str, now_rfc3339: &str, lease_until_rfc3339: &str) -> String {
    format!(
        "WITH candidate AS (\n\
           SELECT id, lease_until\n\
           FROM orb_outbox_job\n\
           WHERE org_id = '{org_id}'\n\
             AND outcome = 'PENDING'\n\
             AND due_at <= '{now_rfc3339}'::timestamptz\n\
             AND lease_until <= '{now_rfc3339}'::timestamptz\n\
           ORDER BY due_at ASC, id ASC\n\
           LIMIT 1\n\
           FOR UPDATE SKIP LOCKED\n\
         )\n\
         UPDATE orb_outbox_job j\n\
         SET lease_until = '{lease_until_rfc3339}'::timestamptz\n\
         FROM candidate\n\
         WHERE j.id = candidate.id\n\
         RETURNING j.id || '|' || j.topic || '|' || j.dedup || '|' || j.subject_id || '|' || \
                   to_char(j.due_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') || '|' || \
                   to_char(j.lease_until AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') || '|' || \
                   j.attempts || '|' || j.outcome || '|' || \
                   to_char(candidate.lease_until AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"');"
    )
}

pub fn backoff_delay_secs(next_attempt: u32) -> Option<u64> {
    if next_attempt == 0 || next_attempt >= MAX_ATTEMPTS {
        return None;
    }
    BACKOFF_SECONDS.get((next_attempt - 1) as usize).copied()
}

pub fn lease(
    store: &mut IndexerStore,
    org_id: &str,
    consumer_id: &str,
    now_secs: u64,
) -> Result<Option<LeasedOutboxJob>, OutboxError> {
    if !is_valid_uuid(org_id) {
        return Err(OutboxError::InvalidInput("org_id"));
    }
    if consumer_id.trim().is_empty() {
        return Err(OutboxError::InvalidInput("consumer_id"));
    }

    let mut best_idx: Option<usize> = None;
    let mut best_key: Option<(u64, String)> = None;
    let mut best_prior_lease: u64 = 0;

    for (idx, job) in store.outbox_jobs.iter().enumerate() {
        if job.org_id != org_id || job.outcome != Outcome::Pending {
            continue;
        }
        let due_secs = parse_rfc3339_utc_seconds(&job.due_at)?;
        let lease_secs = parse_rfc3339_utc_seconds(&job.lease_until)?;
        if due_secs > now_secs || lease_secs > now_secs {
            continue;
        }
        if !is_allowed_outbox_topic(&job.topic) {
            return Err(OutboxError::BroadcastForbidden(job.topic.clone()));
        }
        let cand = (due_secs, job.id.clone());
        if best_key.as_ref().is_none_or(|b| &cand < b) {
            best_key = Some(cand);
            best_idx = Some(idx);
            best_prior_lease = lease_secs;
        }
    }

    let Some(idx) = best_idx else {
        return Ok(None);
    };
    let leased_until = now_secs.saturating_add(LEASE_DURATION_SECS);
    let leased_rfc3339 = format_utc_rfc3339(leased_until);
    store.outbox_jobs[idx].lease_until = leased_rfc3339;
    Ok(Some(LeasedOutboxJob {
        job: store.outbox_jobs[idx].clone(),
        prior_lease_until: best_prior_lease,
        leased_until,
        consumer_id: consumer_id.to_owned(),
    }))
}

pub fn apply(
    store: &mut IndexerStore,
    leased: &LeasedOutboxJob,
    effect: OutboxEffect,
    now_secs: u64,
) -> Result<OutboxApplyOutcome, OutboxError> {
    if !is_allowed_outbox_topic(&leased.job.topic) {
        return Err(OutboxError::BroadcastForbidden(leased.job.topic.clone()));
    }
    let expected_lease_rfc3339 = format_utc_rfc3339(leased.leased_until);
    let now_rfc3339 = format_utc_rfc3339(now_secs);

    let mut staged = store.clone();
    let idx = staged
        .outbox_jobs
        .iter()
        .position(|j| j.org_id == leased.job.org_id && j.id == leased.job.id)
        .ok_or(OutboxError::LeaseMismatch)?;

    {
        let job = &staged.outbox_jobs[idx];
        if job.outcome != Outcome::Pending {
            return Err(OutboxError::AlreadyTerminal);
        }
        if job.lease_until != expected_lease_rfc3339 {
            return Err(OutboxError::LeaseMismatch);
        }
    }

    let mut transitions_written = 0usize;
    let mut ledger_entries_written = 0usize;
    let mut dead_lettered = false;

    match effect {
        OutboxEffect::Observe(events) => {
            if !events.is_empty() {
                let res = ingest(&mut staged, &events, &now_rfc3339)?;
                transitions_written = res.transitions_written;
                ledger_entries_written = res.ledger_entries_written;
            }
            let job = &mut staged.outbox_jobs[idx];
            job.outcome = Outcome::Confirmed;
            job.lease_until = now_rfc3339.clone();
        }
        OutboxEffect::Export {
            treasury_id,
            evidence_id,
        } => {
            if !is_valid_uuid(&treasury_id) || !is_valid_hash(&evidence_id) {
                return Err(OutboxError::InvalidInput("export metadata"));
            }
            append_audit_event(
                &mut staged,
                AuditSpec {
                    org_id: &leased.job.org_id,
                    treasury_id: &treasury_id,
                    actor: "INDEXER",
                    kind: "outbox.export",
                    evidence_id: &evidence_id,
                    trace_id: &leased.job.subject_id,
                    occurred_at: &now_rfc3339,
                },
            )?;
            let job = &mut staged.outbox_jobs[idx];
            job.outcome = Outcome::Confirmed;
            job.lease_until = now_rfc3339.clone();
        }
        OutboxEffect::Fail {
            treasury_id,
            evidence_id,
            reason,
        } => {
            if !is_valid_uuid(&treasury_id) || !is_valid_hash(&evidence_id) {
                return Err(OutboxError::InvalidInput("failure metadata"));
            }
            let next_attempts = staged.outbox_jobs[idx].attempts.saturating_add(1);
            if next_attempts >= MAX_ATTEMPTS {
                dead_lettered = true;
                {
                    let job = &mut staged.outbox_jobs[idx];
                    job.attempts = MAX_ATTEMPTS;
                    job.outcome = Outcome::Failed;
                    job.lease_until = now_rfc3339.clone();
                }
                let inc_id = crate::ingest::derive_scoped_uuid(
                    b"ORBITRA/DEADLETTER/1",
                    &[&leased.job.org_id, &leased.job.id, &evidence_id],
                );
                if !staged.incidents.iter().any(|i| i.id == inc_id) {
                    staged.incidents.push(Incident {
                        id: inc_id,
                        org_id: leased.job.org_id.clone(),
                        treasury_id: treasury_id.clone(),
                        code: "OUTBOX_DEAD_LETTER".to_owned(),
                        evidence_id: evidence_id.clone(),
                        opened_at: now_rfc3339.clone(),
                        closed: false,
                    });
                }
                staged.alerts.push(DeadLetterAlert {
                    org_id: leased.job.org_id.clone(),
                    treasury_id: treasury_id.clone(),
                    job_id: leased.job.id.clone(),
                    subject_id: leased.job.subject_id.clone(),
                    reason,
                    evidence_id: evidence_id.clone(),
                    occurred_at: now_rfc3339.clone(),
                });
                append_audit_event(
                    &mut staged,
                    AuditSpec {
                        org_id: &leased.job.org_id,
                        treasury_id: &treasury_id,
                        actor: "INDEXER",
                        kind: "outbox.dead_letter",
                        evidence_id: &evidence_id,
                        trace_id: &leased.job.subject_id,
                        occurred_at: &now_rfc3339,
                    },
                )?;
            } else {
                let delay = backoff_delay_secs(next_attempts).unwrap_or(120);
                let next_due = format_utc_rfc3339(now_secs.saturating_add(delay));
                let job = &mut staged.outbox_jobs[idx];
                job.attempts = next_attempts;
                job.due_at = next_due;
                job.lease_until = EPOCH_RFC3339.to_owned();
            }
        }
    }

    let final_job = staged.outbox_jobs[idx].clone();
    *store = staged;
    Ok(OutboxApplyOutcome {
        job_id: final_job.id,
        outcome: final_job.outcome,
        attempts: final_job.attempts,
        due_at: final_job.due_at,
        lease_until: final_job.lease_until,
        transitions_written,
        ledger_entries_written,
        dead_lettered,
    })
}

pub fn lease_pg(
    pg: &PgExec,
    org_id: &str,
    consumer_id: &str,
    now_secs: u64,
) -> Result<Option<LeasedOutboxJob>, OutboxError> {
    if !is_valid_uuid(org_id) {
        return Err(OutboxError::InvalidInput("org_id"));
    }
    if consumer_id.trim().is_empty() {
        return Err(OutboxError::InvalidInput("consumer_id"));
    }
    let now_rfc3339 = format_utc_rfc3339(now_secs);
    let leased_until = now_secs.saturating_add(LEASE_DURATION_SECS);
    let leased_rfc3339 = format_utc_rfc3339(leased_until);
    let sql = lease_sql(org_id, &now_rfc3339, &leased_rfc3339);
    let row = pg.exec_tenant_tx(org_id, &sql)?;
    if row.is_empty() {
        return Ok(None);
    }
    let parts: Vec<&str> = row.split('|').collect();
    if parts.len() != 9 {
        return Err(OutboxError::Indexer(IndexerError::Pg(format!(
            "unexpected lease row shape: {row}"
        ))));
    }
    let topic = parts[1].to_owned();
    if !is_allowed_outbox_topic(&topic) {
        return Err(OutboxError::BroadcastForbidden(topic));
    }
    let attempts = parts[6]
        .parse::<u32>()
        .map_err(|_| OutboxError::InvalidInput("attempts"))?;
    let prior_lease_until = parse_rfc3339_utc_seconds(parts[8])?;
    Ok(Some(LeasedOutboxJob {
        job: OutboxJob {
            id: parts[0].to_owned(),
            org_id: org_id.to_owned(),
            topic,
            dedup: parts[2].to_owned(),
            subject_id: parts[3].to_owned(),
            due_at: parts[4].to_owned(),
            lease_until: parts[5].to_owned(),
            attempts,
            outcome: Outcome::Pending,
        },
        prior_lease_until,
        leased_until,
        consumer_id: consumer_id.to_owned(),
    }))
}

pub fn apply_pg(
    pg: &PgExec,
    store: &mut IndexerStore,
    leased: &LeasedOutboxJob,
    effect: OutboxEffect,
    now_secs: u64,
) -> Result<OutboxApplyOutcome, OutboxError> {
    if !is_allowed_outbox_topic(&leased.job.topic) {
        return Err(OutboxError::BroadcastForbidden(leased.job.topic.clone()));
    }
    let expected_lease = format_utc_rfc3339(leased.leased_until);
    let now_rfc3339 = format_utc_rfc3339(now_secs);

    let mut staged = store.clone();
    let prev_tr_len = staged.transitions.len();
    let prev_le_len = staged.ledger.len();
    let prev_au_len = staged.audit.len();
    let prev_inc_len = staged.incidents.len();

    let (next_outcome, next_attempts, next_due_at, next_lease_until, dead_lettered) = match &effect
    {
        OutboxEffect::Observe(events) => {
            if !events.is_empty() {
                ingest(&mut staged, events, &now_rfc3339)?;
            }
            (
                Outcome::Confirmed,
                leased.job.attempts,
                leased.job.due_at.clone(),
                now_rfc3339.clone(),
                false,
            )
        }
        OutboxEffect::Export {
            treasury_id,
            evidence_id,
        } => {
            append_audit_event(
                &mut staged,
                AuditSpec {
                    org_id: &leased.job.org_id,
                    treasury_id,
                    actor: "INDEXER",
                    kind: "outbox.export",
                    evidence_id,
                    trace_id: &leased.job.subject_id,
                    occurred_at: &now_rfc3339,
                },
            )?;
            (
                Outcome::Confirmed,
                leased.job.attempts,
                leased.job.due_at.clone(),
                now_rfc3339.clone(),
                false,
            )
        }
        OutboxEffect::Fail {
            treasury_id,
            evidence_id,
            reason,
        } => {
            let next_attempts = leased.job.attempts.saturating_add(1);
            if next_attempts >= MAX_ATTEMPTS {
                let inc_id = crate::ingest::derive_scoped_uuid(
                    b"ORBITRA/DEADLETTER/1",
                    &[&leased.job.org_id, &leased.job.id, evidence_id],
                );
                if !staged.incidents.iter().any(|i| i.id == inc_id) {
                    staged.incidents.push(Incident {
                        id: inc_id,
                        org_id: leased.job.org_id.clone(),
                        treasury_id: treasury_id.clone(),
                        code: "OUTBOX_DEAD_LETTER".to_owned(),
                        evidence_id: evidence_id.clone(),
                        opened_at: now_rfc3339.clone(),
                        closed: false,
                    });
                }
                staged.alerts.push(DeadLetterAlert {
                    org_id: leased.job.org_id.clone(),
                    treasury_id: treasury_id.clone(),
                    job_id: leased.job.id.clone(),
                    subject_id: leased.job.subject_id.clone(),
                    reason: reason.clone(),
                    evidence_id: evidence_id.clone(),
                    occurred_at: now_rfc3339.clone(),
                });
                append_audit_event(
                    &mut staged,
                    AuditSpec {
                        org_id: &leased.job.org_id,
                        treasury_id,
                        actor: "INDEXER",
                        kind: "outbox.dead_letter",
                        evidence_id,
                        trace_id: &leased.job.subject_id,
                        occurred_at: &now_rfc3339,
                    },
                )?;
                (
                    Outcome::Failed,
                    MAX_ATTEMPTS,
                    leased.job.due_at.clone(),
                    now_rfc3339.clone(),
                    true,
                )
            } else {
                let delay = backoff_delay_secs(next_attempts).unwrap_or(120);
                let next_due = format_utc_rfc3339(now_secs.saturating_add(delay));
                (
                    Outcome::Pending,
                    next_attempts,
                    next_due,
                    EPOCH_RFC3339.to_owned(),
                    false,
                )
            }
        }
    };

    let mut sql = String::new();
    for tr in &staged.transitions[prev_tr_len..] {
        let m_str = crate::ingest::machine_label(&tr.machine);
        sql.push_str(&format!(
            "INSERT INTO orb_transition (id, org_id, subject_id, machine, prior, next, actor, type, revision, evidence_id, attempt, effective_at, observed_at) VALUES \
             ('{}', '{}', '{}', '{m_str}', '{}', '{}', '{}', '{}', {}, '{}', {}, '{}', '{}') \
             ON CONFLICT (org_id, subject_id, machine, next, evidence_id) DO NOTHING;\n",
            tr.id,
            tr.org_id,
            tr.subject_id,
            sql_escape(&tr.prior),
            sql_escape(&tr.next),
            sql_escape(&tr.actor),
            sql_escape(&tr.r#type),
            tr.revision,
            tr.evidence_id,
            tr.attempt,
            tr.effective_at,
            tr.observed_at
        ));
    }
    for le in &staged.ledger[prev_le_len..] {
        sql.push_str(&format!(
            "INSERT INTO orb_ledger_entry (id, org_id, treasury_id, asset, debit, credit, amount, evidence_id, posting_key, occurred_at) VALUES \
             ('{}', '{}', '{}', '{}', '{}', '{}', {}, '{}', '{}', '{}') \
             ON CONFLICT (org_id, posting_key) DO NOTHING;\n",
            le.id,
            le.org_id,
            le.treasury_id,
            sql_escape(&le.asset),
            crate::ingest::bucket_name(&le.debit),
            crate::ingest::bucket_name(&le.credit),
            le.amount,
            le.evidence_id,
            le.posting_key,
            le.occurred_at
        ));
    }
    for ae in &staged.audit[prev_au_len..] {
        sql.push_str(&format!(
            "INSERT INTO orb_audit_event (id, org_id, treasury_id, actor, kind, evidence_id, previous, digest, trace_id, occurred_at) VALUES \
             ('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}') \
             ON CONFLICT (org_id, digest) DO NOTHING;\n",
            ae.id,
            ae.org_id,
            ae.treasury_id,
            sql_escape(&ae.actor),
            sql_escape(&ae.kind),
            ae.evidence_id,
            ae.previous,
            ae.digest,
            ae.trace_id,
            ae.occurred_at
        ));
    }
    for inc in &staged.incidents[prev_inc_len..] {
        sql.push_str(&format!(
            "INSERT INTO orb_incident (id, org_id, treasury_id, code, evidence_id, opened_at, closed) VALUES \
             ('{}', '{}', '{}', '{}', '{}', '{}', {});\n",
            inc.id,
            inc.org_id,
            inc.treasury_id,
            sql_escape(&inc.code),
            inc.evidence_id,
            inc.opened_at,
            inc.closed
        ));
    }

    let out_str = crate::ingest::outcome_name(&next_outcome);
    sql.push_str(&format!(
        "UPDATE orb_outbox_job \
         SET outcome = '{out_str}', attempts = {next_attempts}, due_at = '{next_due_at}'::timestamptz, lease_until = '{next_lease_until}'::timestamptz \
         WHERE org_id = '{}' AND id = '{}' AND outcome = 'PENDING' AND lease_until = '{expected_lease}'::timestamptz \
         RETURNING id;\n",
        leased.job.org_id, leased.job.id
    ));

    let res = pg.exec_tenant_tx(&leased.job.org_id, &sql)?;
    if res.is_empty() {
        return Err(OutboxError::LeaseMismatch);
    }

    if let Some(job_mut) = staged
        .outbox_jobs
        .iter_mut()
        .find(|j| j.org_id == leased.job.org_id && j.id == leased.job.id)
    {
        job_mut.outcome = next_outcome.clone();
        job_mut.attempts = next_attempts;
        job_mut.due_at = next_due_at.clone();
        job_mut.lease_until = next_lease_until.clone();
    }
    let transitions_written = staged
        .transitions
        .len()
        .saturating_sub(store.transitions.len());
    let ledger_entries_written = staged.ledger.len().saturating_sub(store.ledger.len());
    *store = staged;
    Ok(OutboxApplyOutcome {
        job_id: leased.job.id.clone(),
        outcome: next_outcome,
        attempts: next_attempts,
        due_at: next_due_at,
        lease_until: next_lease_until,
        transitions_written,
        ledger_entries_written,
        dead_lettered,
    })
}
