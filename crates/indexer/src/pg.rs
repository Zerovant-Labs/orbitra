use crate::ingest::{
    bucket_name, format_utc_rfc3339, ingest, network_name, parse_rfc3339_utc_seconds,
    render_ingest_sql, rewind, InboxEntry, IndexerStore, IngestOutcome, ObserveEvent,
    RewindOutcome, RewindRequest, EPOCH_RFC3339,
};
use crate::outbox::{LeasedOutboxJob, LEASE_DURATION_SECS};
use orbitra_rail_common::{Bucket, IndexerCheckpoint, LedgerEntry, NetworkId, OutboxJob, Outcome};
use sqlx::{postgres::PgPoolOptions, PgPool, Postgres, Row, Transaction};

const MIGRATION_0001_SQL: &str = include_str!("../../../migrations/0001_foundation.sql");
const MIGRATION_0002_SQL: &str = include_str!("../../../migrations/0002_projection.sql");
const MIGRATION_0003_SQL: &str = include_str!("../../../migrations/0003_r3_auth.sql");
const MIGRATION_0004_SQL: &str = include_str!("../../../migrations/0004_r3_preparations.sql");
const MIGRATION_0005_SQL: &str = include_str!("../../../migrations/0005_r3_observations.sql");
const MIGRATION_0006_SQL: &str = include_str!("../../../migrations/0006_r3_durable_actions.sql");
const MIGRATION_0007_SQL: &str = include_str!("../../../migrations/0007_r3_treasury_roles.sql");
const MIGRATION_0008_SQL: &str = include_str!("../../../migrations/0008_r4_evidence.sql");
const MIGRATION_0016_SQL: &str = include_str!("../../../migrations/0016_r4_burn_snapshot.sql");
const MIGRATION_0015_SQL: &str = include_str!("../../../migrations/0015_r4_indexer_fixes.sql");
const MIGRATION_0021_SQL: &str = include_str!("../../../migrations/0021_r4_b01_b02.sql");
const MIGRATION_0033_SQL: &str = include_str!("../../../migrations/0033_balance_refresh.sql");

#[derive(Clone, Debug)]
pub struct PgIndexerStore {
    pool: PgPool,
}

fn network_db_str(network: &NetworkId) -> &'static str {
    match network {
        NetworkId::StellarTestnet => "stellar:testnet",
        NetworkId::Eip15511155111 => "eip155:11155111",
    }
}

fn outcome_from_db(raw: &str) -> Result<Outcome, String> {
    match raw {
        "PENDING" => Ok(Outcome::Pending),
        "CONFIRMED" => Ok(Outcome::Confirmed),
        "FAILED" => Ok(Outcome::Failed),
        "UNKNOWN" => Ok(Outcome::Unknown),
        _ => Err(format!("unknown outcome '{raw}'")),
    }
}

async fn scope_rls(tx: &mut Transaction<'_, Postgres>, org_id: &str) -> Result<(), String> {
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| format!("set_config orbitra.org: {e}"))?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut **tx)
        .await
        .map_err(|e| format!("SET LOCAL ROLE orbitra_runtime: {e}"))?;
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub struct InboxRecord<'a> {
    pub id: &'a str,
    pub org_id: &'a str,
    pub network: &'a NetworkId,
    pub event_key: &'a str,
    pub payload_hash: &'a str,
    pub height: u64,
    pub position: i32,
    pub observed_at: &'a str,
}

impl PgIndexerStore {
    pub async fn connect(database_url: &str) -> Result<Self, String> {
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(database_url)
            .await
            .map_err(|e| format!("postgres connect failed: {e}"))?;
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn ensure_schema(&self) -> Result<(), String> {
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|e| format!("acquire schema conn failed: {e}"))?;
        sqlx::query("SELECT pg_advisory_lock(7421901)")
            .execute(&mut *conn)
            .await
            .map_err(|e| format!("schema advisory lock failed: {e}"))?;
        let res = async {
            let existing: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_organization')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check failed: {e}"))?;
            if existing.is_none() {
                sqlx::raw_sql(MIGRATION_0001_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0001_foundation.sql failed: {e}"))?;
            }
            let mut missing_view = false;
            for view in [
                "public.orb_balance_projection",
                "public.orb_intent_timeline_projection",
                "public.orb_outbox_queue_projection",
            ] {
                let v: Option<String> = sqlx::query_scalar("SELECT to_regclass($1)::text")
                    .bind(view)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("projection check {view} failed: {e}"))?;
                if v.is_none() {
                    missing_view = true;
                    break;
                }
            }
            if missing_view {
                sqlx::raw_sql(MIGRATION_0002_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0002_projection.sql failed: {e}"))?;
            }
            for (marker, sql, name) in [
                ("public.orb_invitation", MIGRATION_0003_SQL, "0003_r3_auth.sql"),
                (
                    "public.orb_broadcast_lease",
                    MIGRATION_0004_SQL,
                    "0004_r3_preparations.sql",
                ),
                (
                    "public.orb_dead_letter",
                    MIGRATION_0005_SQL,
                    "0005_r3_observations.sql",
                ),
                (
                    "public.orb_governance_proposal",
                    MIGRATION_0021_SQL,
                    "0021_r4_b01_b02.sql",
                ),
            ] {
                let present: Option<String> = sqlx::query_scalar("SELECT to_regclass($1)::text")
                    .bind(marker)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check {marker} failed: {e}"))?;
                if present.is_none() {
                    sqlx::raw_sql(sql)
                        .execute(&mut *conn)
                        .await
                        .map_err(|e| format!("apply {name} failed: {e}"))?;
                }
            }
            let has_action_payload: bool = sqlx::query_scalar(
                "SELECT EXISTS ( \
                   SELECT 1 FROM information_schema.columns \
                   WHERE table_schema = 'public' AND table_name = 'orb_preparation' AND column_name = 'action_payload' \
                 )",
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| format!("schema check orb_preparation.action_payload failed: {e}"))?;
            if !has_action_payload {
                sqlx::raw_sql(MIGRATION_0006_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0006_r3_durable_actions.sql failed: {e}"))?;
            }
            let has_r3_role_idx: Option<String> = sqlx::query_scalar(
                "SELECT to_regclass('public.idx_orb_preparation_org_applied_kind')::text",
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| format!("schema check 0007 idx failed: {e}"))?;
            if has_r3_role_idx.is_none() {
                sqlx::raw_sql(MIGRATION_0007_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0007_r3_treasury_roles.sql failed: {e}"))?;
            }
            let has_rewind: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM information_schema.columns \
                 WHERE table_schema = 'public' AND table_name = 'orb_inbox' AND column_name = 'evidence_digest')",
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| format!("schema check 0008 failed: {e}"))?;
            if !has_rewind {
                sqlx::raw_sql(MIGRATION_0008_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0008_r4_evidence.sql failed: {e}"))?;
            }
            let has_tombstone: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM information_schema.columns \
                 WHERE table_schema = 'public' AND table_name = 'orb_inbox' AND column_name = 'rewound_by')",
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| format!("schema check 0015 failed: {e}"))?;
            if !has_tombstone {
                sqlx::raw_sql(MIGRATION_0015_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0015_r4_indexer_fixes.sql failed: {e}"))?;
            }
            // 0016 is idempotent, so it runs each start.
            sqlx::raw_sql(MIGRATION_0016_SQL)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("apply 0016_r4_burn_snapshot.sql failed: {e}"))?;
            // A grant is idempotent.
            sqlx::raw_sql(MIGRATION_0033_SQL)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("apply 0033_balance_refresh.sql failed: {e}"))?;
            Ok(())
        }
        .await;
        let _ = sqlx::query("SELECT pg_advisory_unlock(7421901)")
            .execute(&mut *conn)
            .await;
        res
    }

    pub async fn upsert_checkpoint_sqlx(&self, cp: &IndexerCheckpoint) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin cp tx: {e}"))?;
        scope_rls(&mut tx, &cp.org_id).await?;
        let net = network_db_str(&cp.network);
        sqlx::query(
            "INSERT INTO orb_indexer_checkpoint (id, org_id, network, stream, height, block_hash, cursor, updated_at) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5::numeric(38,0), $6, $7, $8::timestamptz) \
             ON CONFLICT (org_id, network, stream) DO UPDATE SET \
               height = EXCLUDED.height, \
               block_hash = EXCLUDED.block_hash, \
               cursor = EXCLUDED.cursor, \
               updated_at = EXCLUDED.updated_at",
        )
        .bind(&cp.id)
        .bind(&cp.org_id)
        .bind(net)
        .bind(&cp.stream)
        .bind(&cp.height)
        .bind(&cp.block_hash)
        .bind(&cp.cursor)
        .bind(&cp.updated_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("upsert_checkpoint_sqlx: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit cp tx: {e}"))?;
        Ok(())
    }

    pub async fn insert_inbox_sqlx(&self, rec: &InboxRecord<'_>) -> Result<bool, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin inbox tx: {e}"))?;
        scope_rls(&mut tx, rec.org_id).await?;
        let res = sqlx::query(
            "INSERT INTO orb_inbox (id, org_id, network, event_key, payload_hash, height, position, observed_at) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::numeric(38,0), $7, $8::timestamptz) \
             ON CONFLICT (org_id, network, event_key) DO NOTHING",
        )
        .bind(rec.id)
        .bind(rec.org_id)
        .bind(network_db_str(rec.network))
        .bind(rec.event_key)
        .bind(rec.payload_hash)
        .bind(rec.height.to_string())
        .bind(rec.position)
        .bind(rec.observed_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("insert_inbox_sqlx: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit inbox tx: {e}"))?;
        Ok(res.rows_affected() > 0)
    }

    /// Persist one batch atomically through sqlx: evidence, inbox, checkpoint (forward only), transitions,
    /// postings, audit, outbox and incidents commit together or not at all. The in-memory store is only
    /// replaced after the commit, so a crash on either side of the commit is recovered by replaying the
    /// same batch: every statement is `ON CONFLICT DO NOTHING`.
    pub async fn ingest_sqlx(
        &self,
        store: &mut IndexerStore,
        batch: &[ObserveEvent],
        now_rfc3339: &str,
    ) -> Result<IngestOutcome, String> {
        let Some(first) = batch.first() else {
            return Ok(IngestOutcome::default());
        };
        let org_id = first.org_id.clone();
        if batch.iter().any(|e| e.org_id != org_id) {
            return Err("tenant mismatch in batch".to_owned());
        }
        let prev = [
            store.transitions.len(),
            store.ledger.len(),
            store.audit.len(),
            store.outbox_jobs.len(),
            store.incidents.len(),
        ];
        let mut staged = store.clone();
        // A rewind (possibly by another client or before a restart) tombstones inbox rows in PG only.
        // Pull those in so a re-observation is applied as the next generation, not deduplicated away.
        {
            let net = network_name(&first.network);
            let keys: Vec<String> = batch.iter().map(|e| e.event_key.clone()).collect();
            let mut rtx = self
                .pool
                .begin()
                .await
                .map_err(|e| format!("begin tombstone read: {e}"))?;
            scope_rls(&mut rtx, &org_id).await?;
            let rows = sqlx::query(
                "SELECT event_key, payload_hash, height::text AS height, position, \
                   to_char(observed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS observed_at, \
                   evidence_digest, block_hash, subject_id::text AS subject_id, treasury_id::text AS treasury_id, \
                   id::text AS id, rewound_by::text AS rewound_by, generation \
                 FROM orb_inbox WHERE org_id=$1::uuid AND network=$2 AND event_key = ANY($3) AND rewound_by IS NOT NULL",
            )
            .bind(&org_id)
            .bind(net)
            .bind(&keys)
            .fetch_all(&mut *rtx)
            .await
            .map_err(|e| format!("tombstone read: {e}"))?;
            // Another client's rewind also extended the audit chain: continue from the stored head.
            for t in batch
                .iter()
                .map(|e| e.treasury_id.clone())
                .collect::<std::collections::BTreeSet<_>>()
            {
                let head: Option<String> = sqlx::query_scalar(
                    "SELECT a.digest FROM orb_audit_event a WHERE a.org_id=$1::uuid AND a.treasury_id=$2::uuid \
                     AND NOT EXISTS (SELECT 1 FROM orb_audit_event b WHERE b.org_id=a.org_id AND b.treasury_id=a.treasury_id AND b.previous=a.digest)",
                )
                .bind(&org_id)
                .bind(&t)
                .fetch_optional(&mut *rtx)
                .await
                .map_err(|e| format!("audit head read: {e}"))?;
                if let Some(h) = head {
                    staged.audit_heads.insert((org_id.clone(), t), h);
                }
            }
            rtx.commit()
                .await
                .map_err(|e| format!("commit tombstone read: {e}"))?;
            for r in rows {
                let ek: String = r.get("event_key");
                let ev = batch
                    .iter()
                    .find(|e| e.event_key == ek)
                    .expect("selected by key");
                let entry = InboxEntry {
                    id: r.get("id"),
                    org_id: org_id.clone(),
                    network: ev.network.clone(),
                    event_key: ek.clone(),
                    payload_hash: r.get("payload_hash"),
                    height: r.get::<String, _>("height").parse().unwrap_or(0),
                    position: u32::try_from(r.get::<i32, _>("position")).unwrap_or(0),
                    observed_at: r.get("observed_at"),
                    evidence_id: r
                        .get::<Option<String>, _>("evidence_digest")
                        .unwrap_or_else(|| ev.evidence_id.clone()),
                    block_hash: r
                        .get::<Option<String>, _>("block_hash")
                        .unwrap_or_else(|| ev.block_hash.clone()),
                    subject_id: r
                        .get::<Option<String>, _>("subject_id")
                        .unwrap_or_else(|| ev.subject_id.clone()),
                    treasury_id: r
                        .get::<Option<String>, _>("treasury_id")
                        .unwrap_or_else(|| ev.treasury_id.clone()),
                    stream: ev.stream.clone(),
                    rewound_by: r.get("rewound_by"),
                    generation: u32::try_from(r.get::<i32, _>("generation")).unwrap_or(0),
                };
                staged
                    .inbox
                    .insert((org_id.clone(), net.to_owned(), ek), entry);
            }
        }
        let outcome = ingest(&mut staged, batch, now_rfc3339).map_err(|e| e.to_string())?;
        let sql = render_ingest_sql(batch, &staged, prev, now_rfc3339);
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin ingest tx: {e}"))?;
        scope_rls(&mut tx, &org_id).await?;
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("ingest_sqlx: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit ingest tx: {e}"))?;
        *store = staged;
        Ok(outcome)
    }

    /// Rewind to the common ancestor in one transaction. State is hydrated from PG (not from memory), so a
    /// restarted or second client reaches the same append-only result; a replay returns `replayed`.
    pub async fn rewind_sqlx(&self, req: &RewindRequest) -> Result<RewindOutcome, String> {
        let org = req.org_id.as_str();
        let net = network_name(&req.network);
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin rewind tx: {e}"))?;
        scope_rls(&mut tx, org).await?;
        // Serialise concurrent rewinds of the same stream; the second sees the first's rows.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("rewind:{org}:{net}:{}", req.stream))
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("rewind lock: {e}"))?;
        let mut store = IndexerStore::default();
        let cp = sqlx::query(
            "SELECT id::text, height::text AS height, block_hash, cursor FROM orb_indexer_checkpoint \
             WHERE org_id=$1::uuid AND network=$2 AND stream=$3",
        )
        .bind(org)
        .bind(net)
        .bind(&req.stream)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("rewind checkpoint: {e}"))?
        .ok_or_else(|| "rewind without checkpoint".to_owned())?;
        store.checkpoints.insert(
            (org.to_owned(), net.to_owned(), req.stream.clone()),
            IndexerCheckpoint {
                id: cp.get("id"),
                org_id: org.to_owned(),
                network: req.network.clone(),
                stream: req.stream.clone(),
                height: cp.get("height"),
                block_hash: cp.get("block_hash"),
                cursor: cp.get("cursor"),
                updated_at: EPOCH_RFC3339.to_owned(),
            },
        );

        let rows = sqlx::query(
            "SELECT i.id::text AS id, i.event_key, i.payload_hash, i.height::text AS height, i.position, \
               to_char(i.observed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS observed_at, \
               i.evidence_digest, i.block_hash, i.subject_id::text AS subject_id, i.treasury_id::text AS treasury_id, \
               i.generation \
             FROM orb_inbox i \
             WHERE i.org_id=$1::uuid AND i.network=$2 AND i.height > $3::numeric \
               AND i.rewound_by IS NULL AND (i.stream = $4 OR i.stream IS NULL) \
             ORDER BY i.height, i.position, i.event_key",
        )
        .bind(org)
        .bind(net)
        .bind(req.ancestor_height.to_string())
        .bind(&req.stream)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("rewind inbox: {e}"))?;
        let mut digests: Vec<String> = Vec::new();
        for r in &rows {
            // Fail closed: a pre-0008 row has no evidence link, so its effects cannot be found.
            let (Some(digest), Some(block_hash), Some(subject_id), Some(treasury_id)) = (
                r.get::<Option<String>, _>("evidence_digest"),
                r.get::<Option<String>, _>("block_hash"),
                r.get::<Option<String>, _>("subject_id"),
                r.get::<Option<String>, _>("treasury_id"),
            ) else {
                return Err(
                    "REWIND_LEGACY_INBOX_ROW: observation predates 0008 evidence link".to_owned(),
                );
            };
            let entry = InboxEntry {
                id: r.get("id"),
                org_id: org.to_owned(),
                network: req.network.clone(),
                event_key: r.get("event_key"),
                payload_hash: r.get("payload_hash"),
                height: r
                    .get::<String, _>("height")
                    .parse()
                    .map_err(|_| "inbox height".to_owned())?,
                position: u32::try_from(r.get::<i32, _>("position")).unwrap_or(0),
                observed_at: r.get("observed_at"),
                evidence_id: digest.clone(),
                block_hash,
                subject_id,
                treasury_id,
                // NULL stream = written before 0015: reversed conservatively (never left standing).
                stream: req.stream.clone(),
                rewound_by: None,
                generation: u32::try_from(r.get::<i32, _>("generation")).unwrap_or(0),
            };
            digests.push(digest);
            store.inbox.insert(
                (org.to_owned(), net.to_owned(), entry.event_key.clone()),
                entry,
            );
        }
        // Reversal keys are derived from each original posting, so an earlier rewind's reversal is found too.
        let originals = sqlx::query(
            "SELECT posting_key, evidence_id FROM orb_ledger_entry WHERE org_id=$1::uuid AND evidence_id = ANY($2)",
        )
        .bind(org)
        .bind(&digests)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("rewind originals: {e}"))?;
        let mut reversal_keys: Vec<String> = Vec::new();
        for o in &originals {
            let digest: String = o.get("evidence_id");
            let pk: String = o.get("posting_key");
            // Key on (subject_id, evidence_id): every removed observation sharing the digest.
            for e in store.inbox.values().filter(|e| e.evidence_id == digest) {
                reversal_keys.push(crate::ingest::derive_posting_key(
                    org,
                    &e.subject_id,
                    &format!("rewind:{pk}"),
                    &digest,
                ));
            }
        }
        let ledger = sqlx::query(
            "SELECT id::text AS id, treasury_id::text AS treasury_id, asset, debit, credit, amount::text AS amount, \
               evidence_id, posting_key, \
               to_char(occurred_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS occurred_at \
             FROM orb_ledger_entry WHERE org_id=$1::uuid AND (evidence_id = ANY($2) OR evidence_id = $3 OR posting_key = ANY($4)) \
             ORDER BY row_no",
        )
        .bind(org)
        .bind(&digests)
        .bind(&req.evidence_id)
        .bind(&reversal_keys)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("rewind ledger: {e}"))?;
        let bucket = |name: &str| -> Result<Bucket, String> {
            serde_json::from_value(serde_json::Value::String(name.to_owned()))
                .map_err(|e| format!("bucket {name}: {e}"))
        };
        for r in &ledger {
            let entry = LedgerEntry {
                id: r.get("id"),
                org_id: org.to_owned(),
                treasury_id: r.get("treasury_id"),
                asset: r.get("asset"),
                debit: bucket(r.get::<&str, _>("debit"))?,
                credit: bucket(r.get::<&str, _>("credit"))?,
                amount: r.get("amount"),
                evidence_id: r.get("evidence_id"),
                posting_key: r.get("posting_key"),
                occurred_at: r.get("occurred_at"),
            };
            store
                .ledger_keys
                .insert((org.to_owned(), entry.posting_key.clone()), entry.clone());
            store.ledger.push(entry);
        }
        let treasuries: Vec<String> = store
            .inbox
            .values()
            .map(|e| e.treasury_id.clone())
            .chain(store.ledger.iter().map(|l| l.treasury_id.clone()))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        for t in &treasuries {
            // Same lock as the API and daemon appenders: without it a concurrent append takes this head
            // and ON CONFLICT DO NOTHING below silently drops the rewind's audit event.
            sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1), hashtext($2))")
                .bind(org)
                .bind(t)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("rewind audit lock: {e}"))?;
            let head: Option<String> = sqlx::query_scalar(
                "SELECT a.digest FROM orb_audit_event a WHERE a.org_id=$1::uuid AND a.treasury_id=$2::uuid \
                 AND NOT EXISTS (SELECT 1 FROM orb_audit_event b WHERE b.org_id=a.org_id AND b.treasury_id=a.treasury_id AND b.previous=a.digest)",
            )
            .bind(org)
            .bind(t)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| format!("rewind audit head: {e}"))?;
            if let Some(h) = head {
                store.audit_heads.insert((org.to_owned(), t.clone()), h);
            }
        }

        let (n_ledger, n_audit, n_inc) =
            (store.ledger.len(), store.audit.len(), store.incidents.len());
        let out = rewind(&mut store, req).map_err(|e| e.to_string())?;

        if out.replayed {
            return Ok(out);
        }
        let ev_id =
            crate::ingest::derive_scoped_uuid(b"ORBITRA/EVIDENCE/1", &[org, &req.evidence_id]);
        let mut sql = format!(
            "INSERT INTO orb_evidence (id, org_id, network, digest, location, captured_at) VALUES ('{ev_id}', '{org}', '{net}', '{}', '{}', '{}') ON CONFLICT (org_id, digest) DO NOTHING;\n",
            req.evidence_id,
            crate::ingest::sql_escape(&req.evidence_location),
            req.observed_at,
        );
        for le in &store.ledger[n_ledger..] {
            sql.push_str(&format!(
                "INSERT INTO orb_ledger_entry (id, org_id, treasury_id, asset, debit, credit, amount, evidence_id, posting_key, occurred_at) VALUES ('{}', '{org}', '{}', '{}', '{}', '{}', {}, '{}', '{}', '{}') ON CONFLICT (org_id, posting_key) DO NOTHING;\n",
                le.id, le.treasury_id, crate::ingest::sql_escape(&le.asset), bucket_name(&le.debit), bucket_name(&le.credit),
                le.amount, le.evidence_id, le.posting_key, le.occurred_at
            ));
        }
        for ae in &store.audit[n_audit..] {
            sql.push_str(&format!(
                "INSERT INTO orb_audit_event (id, org_id, treasury_id, actor, kind, evidence_id, previous, digest, trace_id, occurred_at) VALUES ('{}', '{org}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}') ON CONFLICT DO NOTHING;\n",
                ae.id, ae.treasury_id, crate::ingest::sql_escape(&ae.actor), crate::ingest::sql_escape(&ae.kind),
                ae.evidence_id, ae.previous, ae.digest, ae.trace_id, ae.occurred_at
            ));
        }
        let rid = crate::ingest::rewind_id(req);
        for e in store
            .inbox
            .values()
            .filter(|e| e.rewound_by.as_deref() == Some(rid.as_str()))
        {
            sql.push_str(&format!(
                "UPDATE orb_inbox SET rewound_by='{rid}' WHERE org_id='{org}' AND network='{net}' AND event_key='{}' AND rewound_by IS NULL;\n",
                e.event_key
            ));
        }
        for inc in &store.incidents[n_inc..] {
            sql.push_str(&format!(
                "INSERT INTO orb_incident (id, org_id, treasury_id, code, evidence_id, opened_at, closed) VALUES ('{}', '{org}', '{}', '{}', '{}', '{}', false) ON CONFLICT DO NOTHING;\n",
                inc.id, inc.treasury_id, crate::ingest::sql_escape(&inc.code), inc.evidence_id, inc.opened_at
            ));
        }
        sql.push_str(&format!(
            "UPDATE orb_indexer_checkpoint SET height={}, block_hash='{}', cursor='{}', updated_at='{}', cursor_gap_detected=false \
             WHERE org_id='{org}' AND network='{net}' AND stream='{}';\n",
            req.ancestor_height, req.ancestor_hash, crate::ingest::sql_escape(&req.cursor), req.observed_at,
            crate::ingest::sql_escape(&req.stream)
        ));
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("rewind_sqlx: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit rewind tx: {e}"))?;
        Ok(out)
    }

    pub async fn lease_outbox_sqlx(
        &self,
        org_id: &str,
        consumer_id: &str,
        now_secs: u64,
    ) -> Result<Option<LeasedOutboxJob>, String> {
        let now_rfc3339 = format_utc_rfc3339(now_secs);
        let lease_until_secs = now_secs.saturating_add(LEASE_DURATION_SECS);
        let lease_until_rfc3339 = format_utc_rfc3339(lease_until_secs);

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin lease tx: {e}"))?;
        scope_rls(&mut tx, org_id).await?;

        let row_opt = sqlx::query(
            "WITH candidate AS ( \
               SELECT id, lease_until \
               FROM orb_outbox_job \
               WHERE org_id = $1::uuid \
                 AND outcome = 'PENDING' \
                 AND due_at <= $2::timestamptz \
                 AND lease_until <= $2::timestamptz \
               ORDER BY due_at ASC, id ASC \
               LIMIT 1 \
               FOR UPDATE SKIP LOCKED \
             ) \
             UPDATE orb_outbox_job j \
             SET lease_until = $3::timestamptz \
             FROM candidate \
             WHERE j.id = candidate.id \
             RETURNING j.id::text, j.topic, j.dedup, j.subject_id::text, \
               to_char(j.due_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS due_at, \
               to_char(j.lease_until AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS lease_until, \
               j.attempts, j.outcome, \
               to_char(candidate.lease_until AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS prior_lease_until",
        )
        .bind(org_id)
        .bind(&now_rfc3339)
        .bind(&lease_until_rfc3339)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("lease_outbox_sqlx: {e}"))?;

        tx.commit()
            .await
            .map_err(|e| format!("commit lease tx: {e}"))?;

        let Some(r) = row_opt else {
            return Ok(None);
        };
        let prior_s: String = r.get("prior_lease_until");
        let prior_lease_until = parse_rfc3339_utc_seconds(&prior_s).unwrap_or(0);
        let outcome = outcome_from_db(r.get::<&str, _>("outcome"))?;
        let job = OutboxJob {
            id: r.get("id"),
            org_id: org_id.to_owned(),
            topic: r.get("topic"),
            dedup: r.get("dedup"),
            subject_id: r.get("subject_id"),
            due_at: r.get("due_at"),
            lease_until: r.get("lease_until"),
            attempts: u32::try_from(r.get::<i32, _>("attempts")).unwrap_or(0),
            outcome,
        };
        Ok(Some(LeasedOutboxJob {
            job,
            prior_lease_until,
            leased_until: lease_until_secs,
            consumer_id: consumer_id.to_owned(),
        }))
    }
}

pub fn epoch_default_rfc3339() -> &'static str {
    EPOCH_RFC3339
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_and_network_mappings_match_migrations() {
        assert_eq!(
            network_db_str(&NetworkId::StellarTestnet),
            "stellar:testnet"
        );
        assert_eq!(
            network_db_str(&NetworkId::Eip15511155111),
            "eip155:11155111"
        );
        assert_eq!(outcome_from_db("PENDING").unwrap(), Outcome::Pending);
        assert_eq!(epoch_default_rfc3339(), "1970-01-01T00:00:00Z");
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_indexer_checkpoint_inbox_and_outbox_lease() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = PgIndexerStore::connect(&db_url).await.expect("connect pg");
        pg.ensure_schema().await.expect("apply migrations");

        let org_id = "00000000-0000-4000-8000-0000000000c1";
        let cp_id = "00000000-0000-4000-8000-0000000000c2";
        let inbox_id = "00000000-0000-4000-8000-0000000000c3";
        let job_id = "00000000-0000-4000-8000-0000000000c4";
        let subj_id = "00000000-0000-4000-8000-0000000000c5";

        sqlx::query(
            "INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, 'Indexer Test Org', '2026-12-17T00:00:00Z') ON CONFLICT (id) DO NOTHING",
        )
        .bind(org_id)
        .execute(pg.pool())
        .await
        .expect("insert org");

        let cp = IndexerCheckpoint {
            id: cp_id.to_owned(),
            org_id: org_id.to_owned(),
            network: NetworkId::StellarTestnet,
            stream: "soroban:events".to_owned(),
            height: "6286384".to_owned(),
            block_hash: "0x1111111111111111111111111111111111111111111111111111111111111111"
                .to_owned(),
            cursor: "6286384-1".to_owned(),
            updated_at: "2026-12-17T00:00:00Z".to_owned(),
        };
        pg.upsert_checkpoint_sqlx(&cp)
            .await
            .expect("upsert checkpoint");

        let ev_key = "0x2222222222222222222222222222222222222222222222222222222222222222";
        let inserted_1 = pg
            .insert_inbox_sqlx(&InboxRecord {
                id: inbox_id,
                org_id,
                network: &NetworkId::StellarTestnet,
                event_key: ev_key,
                payload_hash: ev_key,
                height: 6_286_384,
                position: 0,
                observed_at: "2026-12-17T00:00:00Z",
            })
            .await
            .expect("first inbox insert");
        let inserted_2 = pg
            .insert_inbox_sqlx(&InboxRecord {
                id: inbox_id,
                org_id,
                network: &NetworkId::StellarTestnet,
                event_key: ev_key,
                payload_hash: ev_key,
                height: 6_286_384,
                position: 0,
                observed_at: "2026-12-17T00:00:00Z",
            })
            .await
            .expect("duplicate inbox dedup");
        assert!(inserted_1);
        assert!(!inserted_2);

        let mut tx = pg.pool().begin().await.expect("begin seed job tx");
        scope_rls(&mut tx, org_id).await.expect("scope rls");
        sqlx::query(
            "INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) \
             VALUES ($1::uuid, $2::uuid, 'observe', $3, $4::uuid, '2026-12-17T00:00:00Z'::timestamptz, '1970-01-01T00:00:00Z'::timestamptz, 0, 'PENDING') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(job_id)
        .bind(org_id)
        .bind("0x3333333333333333333333333333333333333333333333333333333333333333")
        .bind(subj_id)
        .execute(&mut *tx)
        .await
        .expect("insert outbox job");
        tx.commit().await.expect("commit job tx");

        let leased = pg
            .lease_outbox_sqlx(org_id, "indexer-1", 1_797_595_200)
            .await
            .expect("lease job")
            .expect("must return job");
        assert_eq!(leased.job.id, job_id);
        let conflict = pg
            .lease_outbox_sqlx(org_id, "indexer-2", 1_797_595_205)
            .await
            .expect("second lease attempt");
        assert!(conflict.is_none());
    }

    // ---- A61: REL-11 / REL-12 live tests (two independent DB clients) ----
    use crate::ingest::rewind_tests::{evm_event, request, spec, INTENT, ORG, TREASURY};
    use crate::ingest::{IndexerStore, ObserveFact};

    async fn a61_seed(pg: &PgIndexerStore, org: &str, treasury: &str) {
        pg.ensure_schema().await.expect("apply migrations");
        let mut tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, 'A61 Org', now()) ON CONFLICT (id) DO NOTHING")
            .bind(org).execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) VALUES ($1::uuid, $2::uuid, 'A61 T', 'CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ', $3, false, now()) ON CONFLICT (id) DO NOTHING")
            .bind(treasury).bind(org).bind(format!("0x{}", treasury.replace('-', "").repeat(2))).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }

    async fn a61_count(pg: &PgIndexerStore, org: &str, table: &str, filter: &str) -> i64 {
        let mut tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org)
            .execute(&mut *tx)
            .await
            .unwrap();
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE org_id='{org}' AND {filter}"
        )))
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        n
    }

    const ORG2: &str = "00000000-0000-4000-8000-0000000062a1";
    const TREASURY2: &str = "00000000-0000-4000-8000-0000000062a2";

    fn a61_store() -> IndexerStore {
        let mut s = IndexerStore::default();
        s.register_intent(spec()).unwrap();
        s
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_a61_rel11_rewind_removes_evm_observation_across_two_clients() {
        let url = std::env::var("ORBITRA_TEST_DATABASE_URL").expect("ORBITRA_TEST_DATABASE_URL");
        let (c1, c2) = (
            PgIndexerStore::connect(&url).await.unwrap(),
            PgIndexerStore::connect(&url).await.unwrap(),
        );
        a61_seed(&c1, ORG, TREASURY).await;
        let (a, b) = (
            evm_event(1000, "a", 3_000_000),
            evm_event(1001, "b", 2_000_000),
        );
        let mut store = a61_store();
        c1.ingest_sqlx(&mut store, &[a.clone(), b.clone()], "2026-12-22T10:00:02Z")
            .await
            .unwrap();
        // delayed finality: checkpoint reached 1001 but the observation is not final; a reorg removes it.
        assert_eq!(a61_count(&c1, ORG, "orb_ledger_entry", "true").await, 2);

        let req = request(&a, "live");
        let (r1, r2) = tokio::join!(c1.rewind_sqlx(&req), c2.rewind_sqlx(&req));
        let (o1, o2) = (r1.unwrap(), r2.unwrap());
        assert_eq!(
            [o1.replayed, o2.replayed].iter().filter(|x| **x).count(),
            1,
            "exactly one client applies"
        );
        assert_eq!(a61_count(&c2, ORG, "orb_ledger_entry", "true").await, 3);
        assert_eq!(
            a61_count(
                &c2,
                ORG,
                "orb_ledger_entry",
                &format!("evidence_id='{}'", req.evidence_id)
            )
            .await,
            1
        );
        assert_eq!(
            a61_count(&c2, ORG, "orb_incident", "code='REORG_REWIND'").await,
            1
        );
        assert_eq!(
            a61_count(&c2, ORG, "orb_audit_event", "kind='ledger.rewind'").await,
            1
        );
        assert_eq!(
            a61_count(&c2, ORG, "orb_inbox", "true").await,
            2,
            "inbox rows are never deleted"
        );
        assert_eq!(
            a61_count(&c2, ORG, "orb_indexer_checkpoint", "height=1000").await,
            1
        );
        // net per bucket is zero after the inverse: free - opening == original 3_000_000 only
        let mut tx = c2.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(ORG)
            .execute(&mut *tx)
            .await
            .unwrap();
        let net: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT coalesce(sum(CASE WHEN debit='free' THEN amount WHEN credit='free' THEN -amount END),0)::text FROM orb_ledger_entry WHERE org_id='{ORG}'"
        ))).fetch_one(&mut *tx).await.unwrap();
        assert_eq!(net, "3000000");
        // replay from either client is a no-op
        assert!(c1.rewind_sqlx(&req).await.unwrap().replayed);
        assert_eq!(a61_count(&c1, ORG, "orb_ledger_entry", "true").await, 3);

        // IDXfix: the removed row is tombstoned; the same event re-included later is posted again.
        assert_eq!(
            a61_count(&c1, ORG, "orb_inbox", "rewound_by IS NOT NULL").await,
            1
        );
        store
            .intents
            .get_mut(INTENT)
            .unwrap()
            .reconciliation_required = false;
        c1.ingest_sqlx(&mut store, std::slice::from_ref(&b), "2026-12-22T10:10:00Z")
            .await
            .unwrap();
        assert_eq!(
            a61_count(
                &c1,
                ORG,
                "orb_inbox",
                "rewound_by IS NULL AND generation = 1"
            )
            .await,
            1
        );
        assert_eq!(a61_count(&c1, ORG, "orb_ledger_entry", "true").await, 4);
        // a second rewind reverses the generation-1 posting once; replay of it adds nothing
        let req2 = request(&a, "live2");
        assert!(!c2.rewind_sqlx(&req2).await.unwrap().replayed);
        assert_eq!(a61_count(&c2, ORG, "orb_ledger_entry", "true").await, 5);
        assert!(c1.rewind_sqlx(&req2).await.unwrap().replayed);
        assert_eq!(a61_count(&c1, ORG, "orb_ledger_entry", "true").await, 5);
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_rewind_audit_survives_concurrent_append() {
        const ORG3: &str = "00000000-0000-4000-8000-0000000063a1";
        const TREASURY3: &str = "00000000-0000-4000-8000-0000000063a2";
        let url = std::env::var("ORBITRA_TEST_DATABASE_URL").expect("ORBITRA_TEST_DATABASE_URL");
        let pg = PgIndexerStore::connect(&url).await.unwrap();
        a61_seed(&pg, ORG3, TREASURY3).await;
        let ev = |h: u64, tag: &str| {
            let mut e = evm_event(h, tag, 1_000_000);
            e.org_id = ORG3.to_owned();
            e.treasury_id = TREASURY3.to_owned();
            e
        };
        let (a, b) = (ev(1000, "a"), ev(1001, "b"));
        let mut sp = spec();
        sp.org_id = ORG3.to_owned();
        sp.treasury_id = TREASURY3.to_owned();
        let mut store = IndexerStore::default();
        store.register_intent(sp).unwrap();
        pg.ingest_sqlx(&mut store, &[a.clone(), b], "2026-12-22T10:00:02Z")
            .await
            .unwrap();

        // Another appender holds the audit lock with an uncommitted head, stamped later than the rewind.
        let mut other = pg.pool().begin().await.unwrap();
        scope_rls(&mut other, ORG3).await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1), hashtext($2))")
            .bind(ORG3)
            .bind(TREASURY3)
            .execute(&mut *other)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO orb_audit_event (id, org_id, treasury_id, actor, kind, evidence_id, previous, digest, trace_id, occurred_at) \
             SELECT gen_random_uuid(), $1::uuid, $2::uuid, 'API', 'other', '0x' || repeat('1', 64), \
               COALESCE((SELECT a.digest FROM orb_audit_event a WHERE a.org_id=$1::uuid AND a.treasury_id=$2::uuid \
                 AND NOT EXISTS (SELECT 1 FROM orb_audit_event b WHERE b.org_id=a.org_id AND b.treasury_id=a.treasury_id AND b.previous=a.digest)), \
                 '0x' || repeat('0', 64)), \
               '0x' || repeat('2', 64), gen_random_uuid(), '2099-01-01T00:00:00Z'",
        )
        .bind(ORG3)
        .bind(TREASURY3)
        .execute(&mut *other)
        .await
        .unwrap();

        let mut req = request(&a, "race");
        req.org_id = ORG3.to_owned();
        let pg2 = pg.clone();
        let rewind = tokio::spawn(async move { pg2.rewind_sqlx(&req).await });
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        other.commit().await.unwrap();
        rewind.await.unwrap().unwrap();
        assert_eq!(
            a61_count(&pg, ORG3, "orb_audit_event", "kind='ledger.rewind'").await,
            1,
            "rewind audit event must not be dropped"
        );

        // The daemon appender must extend the chain tip, not the latest timestamp.
        let mut tx = pg.pool().begin().await.unwrap();
        scope_rls(&mut tx, ORG3).await.unwrap();
        let appended = crate::daemon::append_audit_event_tx(
            &mut tx,
            ORG3,
            TREASURY3,
            ORG3,
            "INDEXER",
            "after.rewind",
            &format!("0x{}", "3".repeat(64)),
            "payload",
        )
        .await;
        assert!(appended.is_ok(), "append after rewind hit a taken head");
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_a61_rel12_kill_before_and_after_persist_gives_one_effect() {
        let url = std::env::var("ORBITRA_TEST_DATABASE_URL").expect("ORBITRA_TEST_DATABASE_URL");
        let (c1, c2) = (
            PgIndexerStore::connect(&url).await.unwrap(),
            PgIndexerStore::connect(&url).await.unwrap(),
        );
        a61_seed(&c1, ORG2, TREASURY2).await;
        let intent = "00000000-0000-4000-8000-0000000062b3";
        let mut sp = spec();
        sp.intent_id = intent.to_owned();
        sp.assisted_funding = true;
        sp.org_id = ORG2.to_owned();
        sp.treasury_id = TREASURY2.to_owned();
        let mk = |h: u64, tag: &str, fact: ObserveFact, topic: Option<&str>| {
            let mut e = evm_event(h, tag, 1);
            e.subject_id = intent.to_owned();
            e.org_id = ORG2.to_owned();
            e.treasury_id = TREASURY2.to_owned();
            e.network = orbitra_rail_common::NetworkId::StellarTestnet;
            e.stream = "a61:rel12".to_owned();
            e.outbox_topic = topic.map(str::to_owned);
            e.fact = fact;
            e
        };
        let batch = vec![
            mk(7000, "d", ObserveFact::ProposalDraft, None),
            mk(7001, "w", ObserveFact::ProposalAwaitingApproval, None),
            mk(7002, "z", ObserveFact::ProposalAuthorized, None),
            mk(7003, "p", ObserveFact::SourcePrepared, None),
            mk(
                7004,
                "l",
                ObserveFact::SourceBroadcastLeased,
                Some("observe.source"),
            ),
            mk(
                7005,
                "o",
                ObserveFact::OpeningBalance { amount: 4_000_000 },
                None,
            ),
        ];
        let fresh = || {
            let mut s = IndexerStore::default();
            s.register_intent(sp.clone()).unwrap();
            s
        };
        let now = "2026-12-22T10:00:02Z";

        // Kill BEFORE commit: statements executed, transaction dropped (connection lost) -> nothing persists.
        {
            let mut staged = fresh();
            let prev = [0usize; 5];
            crate::ingest::ingest(&mut staged, &batch, now).unwrap();
            let sql = crate::ingest::render_ingest_sql(&batch, &staged, prev, now);
            let mut tx = c1.pool().begin().await.unwrap();
            scope_rls(&mut tx, ORG2).await.unwrap();
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
                .execute(&mut *tx)
                .await
                .unwrap();
            drop(tx);
        }
        let f = format!("subject_id='{intent}'");
        assert_eq!(
            a61_count(&c1, ORG2, "orb_inbox", &format!("subject_id='{intent}'")).await,
            0
        );
        assert_eq!(a61_count(&c1, ORG2, "orb_outbox_job", &f).await, 0);

        // Commit, then kill AFTER persist: in-memory state is lost, a restarted process on a second client
        // replays the same batch; the other client replays concurrently.
        let mut s1 = fresh();
        let first = c1.ingest_sqlx(&mut s1, &batch, now).await.unwrap();
        assert_eq!(first.outbox_jobs_enqueued, 1);
        let (mut s2, mut s3) = (fresh(), fresh());
        let (r2, r3) = tokio::join!(
            c2.ingest_sqlx(&mut s2, &batch, now),
            c1.ingest_sqlx(&mut s3, &batch, now)
        );
        r2.unwrap();
        r3.unwrap();
        assert_eq!(
            a61_count(&c2, ORG2, "orb_inbox", &format!("subject_id='{intent}'")).await,
            6,
            "one event per observation"
        );
        assert_eq!(
            a61_count(&c2, ORG2, "orb_outbox_job", &f).await,
            1,
            "one outbox effect"
        );
        assert_eq!(
            a61_count(
                &c2,
                ORG2,
                "orb_ledger_entry",
                "debit='free' AND credit='opening' AND amount=4000000"
            )
            .await,
            1,
            "one posting"
        );
        assert_eq!(
            a61_count(&c2, ORG2, "orb_transition", &f).await,
            5,
            "one transition per state change"
        );
        let mut s4 = fresh();
        c2.ingest_sqlx(&mut s4, &batch[..3], now).await.unwrap();
        // an older replayed observation never moves the cursor backwards
        assert_eq!(
            a61_count(
                &c2,
                ORG2,
                "orb_indexer_checkpoint",
                "stream='a61:rel12' AND height=7005"
            )
            .await,
            1
        );
    }
}
