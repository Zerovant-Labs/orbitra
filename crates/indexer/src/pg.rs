use crate::ingest::{format_utc_rfc3339, parse_rfc3339_utc_seconds, EPOCH_RFC3339};
use crate::outbox::{LeasedOutboxJob, LEASE_DURATION_SECS};
use orbitra_rail_common::{IndexerCheckpoint, NetworkId, OutboxJob, Outcome};
use sqlx::{postgres::PgPoolOptions, PgPool, Postgres, Row, Transaction};

const MIGRATION_0001_SQL: &str = include_str!("../../../migrations/0001_foundation.sql");
const MIGRATION_0002_SQL: &str = include_str!("../../../migrations/0002_projection.sql");
const MIGRATION_0003_SQL: &str = include_str!("../../../migrations/0003_r3_auth.sql");
const MIGRATION_0004_SQL: &str = include_str!("../../../migrations/0004_r3_preparations.sql");
const MIGRATION_0005_SQL: &str = include_str!("../../../migrations/0005_r3_observations.sql");
const MIGRATION_0006_SQL: &str = include_str!("../../../migrations/0006_r3_durable_actions.sql");
const MIGRATION_0007_SQL: &str = include_str!("../../../migrations/0007_r3_treasury_roles.sql");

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
}
