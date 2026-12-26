use crate::auth::{format_utc_rfc3339, format_uuid_v4, hex_prefixed, sha256};
use crate::treasury::{
    action_code, derive_scoped_hash, network_str, parse_canonical_amount, parse_hex32,
    parse_rfc3339_utc_seconds, route_code, AccountRow, AuditRow, BackendState, BackendStore,
    BalanceObsRow, DelegationRow, GovernanceAction, IdemClaim, IntentAggregate,
    IssuedLinkChallenge, LedgerRow, PolicyRow, PreparationRecord, ProposalRow, QuoteRow,
    TreasuryRow, SECONDS_PER_DAY,
};
use orbitra_rail_common::{
    AccountBinding, Action, AgentProposal, Approval, ApprovalState, AttemptState, AuditEvent,
    BalanceObservation, BoundIntent, Bucket, ChainTransaction, ClaimState, Delegation,
    DestinationAction, ExecutionAttempt, Id, Intent, LedgerEntry, Machine, NetworkId, Organization,
    Outcome, Phase, PolicyState, PolicyVersion, ProofKind, ProviderMessage, Quote, Receipt,
    RecoveryClaim, Reservation, ReservationState, Role, RouteId, Rules, Status, Transition,
    Treasury, User,
};
use serde::{de::DeserializeOwned, Serialize};
use sqlx::{postgres::PgPoolOptions, PgPool, Postgres, Row, Transaction};
use std::collections::{BTreeMap, BTreeSet};

const MIGRATION_0001_SQL: &str = include_str!("../../../migrations/0001_foundation.sql");
const MIGRATION_0002_SQL: &str = include_str!("../../../migrations/0002_projection.sql");
const MIGRATION_0003_SQL: &str = include_str!("../../../migrations/0003_r3_auth.sql");
const MIGRATION_0004_SQL: &str = include_str!("../../../migrations/0004_r3_preparations.sql");
const MIGRATION_0005_SQL: &str = include_str!("../../../migrations/0005_r3_observations.sql");
const MIGRATION_0006_SQL: &str = include_str!("../../../migrations/0006_r3_durable_actions.sql");
const MIGRATION_0007_SQL: &str = include_str!("../../../migrations/0007_r3_treasury_roles.sql");
const MIGRATION_0008_SQL: &str = include_str!("../../../migrations/0008_r4_evidence.sql");
const MIGRATION_0009_SQL: &str = include_str!("../../../migrations/0009_r4_suppliers.sql");
const MIGRATION_0010_SQL: &str = include_str!("../../../migrations/0010_r4_obligations.sql");
const MIGRATION_0011_SQL: &str = include_str!("../../../migrations/0011_r4_acceptance.sql");
const MIGRATION_0012_SQL: &str = include_str!("../../../migrations/0012_r4_incidents.sql");
const MIGRATION_0013_SQL: &str = include_str!("../../../migrations/0013_r4_shares.sql");
const MIGRATION_0014_SQL: &str = include_str!("../../../migrations/0014_r4_review_fixes.sql");
const MIGRATION_0015_SQL: &str = include_str!("../../../migrations/0015_r4_indexer_fixes.sql");
const MIGRATION_0016_SQL: &str = include_str!("../../../migrations/0016_r4_burn_snapshot.sql");
const MIGRATION_0017_SQL: &str = include_str!("../../../migrations/0017_r4_treasury_members.sql");
const MIGRATION_0018_SQL: &str =
    include_str!("../../../migrations/0018_r4_payment_consumption.sql");
const MIGRATION_0019_SQL: &str = include_str!("../../../migrations/0019_r4_alloc_legs.sql");
const MIGRATION_0021_SQL: &str = include_str!("../../../migrations/0021_r4_b01_b02.sql");
const MIGRATION_0022_SQL: &str = include_str!("../../../migrations/0022_r4_b03_b07.sql");
const MIGRATION_0023_SQL: &str = include_str!("../../../migrations/0023_r4_b08_c04.sql");
const MIGRATION_0024_SQL: &str = include_str!("../../../migrations/0024_r4_b04_c03.sql");
const MIGRATION_0025_SQL: &str = include_str!("../../../migrations/0025_r4_b05_b06.sql");
const MIGRATION_0026_SQL: &str = include_str!("../../../migrations/0026_r4_b09_c06.sql");
const MIGRATION_0027_SQL: &str = include_str!("../../../migrations/0027_r4_c01_c02_c05.sql");
const MIGRATION_0028_SQL: &str = include_str!("../../../migrations/0028_intent_binding.sql");
const MIGRATION_0029_SQL: &str = include_str!("../../../migrations/0029_secrets_assisted.sql");
const MIGRATION_0032_SQL: &str = include_str!("../../../migrations/0032_r4_proposer_auth.sql");
const MIGRATION_0033_SQL: &str = include_str!("../../../migrations/0033_balance_refresh.sql");
const MIGRATION_0034_SQL: &str = include_str!("../../../migrations/0034_binding_linked_by.sql");

/// Canonical syntactic validation for a Stellar Ed25519 public key (`^G[A-Z2-7]{55}$`).
pub fn is_valid_stellar_g_address(candidate: &str) -> bool {
    let bytes = candidate.as_bytes();
    if bytes.len() != 56 || bytes[0] != b'G' {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|b| matches!(b, b'A'..=b'Z' | b'2'..=b'7'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizedTreasuryPrepRoles {
    pub prep_id: String,
    pub admins: Vec<String>,
    pub operators: Vec<String>,
}

fn parse_validated_g_list(
    payload: &serde_json::Value,
    field: &str,
    prep_id: &str,
    treasury_id: &str,
) -> Vec<String> {
    let mut set = BTreeSet::new();
    let Some(items) = payload.get(field).and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    for item in items {
        match item.as_str() {
            Some(addr) if is_valid_stellar_g_address(addr) => {
                set.insert(addr.to_owned());
            }
            Some(invalid) => {
                eprintln!(
                    "orbitra-api: rejected non-Stellar G-address in finalized CREATE_TREASURY prep_id={prep_id} treasury_id={treasury_id} field={field} len={}",
                    invalid.len()
                );
            }
            None => {}
        }
    }
    set.into_iter().collect()
}

pub fn extract_finalized_create_treasury_roles<I>(
    applied_create_preps: I,
) -> std::collections::HashMap<String, FinalizedTreasuryPrepRoles>
where
    I: IntoIterator<Item = (String, serde_json::Value)>,
{
    let mut out = std::collections::HashMap::new();
    for (prep_id, payload) in applied_create_preps {
        let candidate = if let Some(inner) = payload
            .as_object()
            .filter(|m| m.len() == 1)
            .and_then(|m| m.get("CreateTreasury").or_else(|| m.get("CREATE_TREASURY")))
        {
            inner
        } else {
            &payload
        };
        if let Some(kind) = candidate.get("kind").and_then(serde_json::Value::as_str) {
            if kind != "CREATE_TREASURY" {
                continue;
            }
        }
        let Some(treasury_id) = candidate
            .get("treasury_id")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let admins = parse_validated_g_list(candidate, "admins", &prep_id, treasury_id);
        let operators = parse_validated_g_list(candidate, "operators", &prep_id, treasury_id);
        out.insert(
            treasury_id.to_owned(),
            FinalizedTreasuryPrepRoles {
                prep_id,
                admins,
                operators,
            },
        );
    }
    out
}

pub fn resolve_treasury_roles<'a, I>(
    org_id: &str,
    treasury_id: &str,
    finalized_prep_roles: &std::collections::HashMap<String, FinalizedTreasuryPrepRoles>,
    users: I,
) -> (Vec<String>, Vec<String>)
where
    I: IntoIterator<Item = &'a User>,
{
    if let Some(prep_roles) = finalized_prep_roles.get(treasury_id) {
        return (prep_roles.admins.clone(), prep_roles.operators.clone());
    }
    let mut admins = BTreeSet::new();
    let mut operators = BTreeSet::new();
    for u in users {
        if u.org_id != org_id || !u.enabled {
            continue;
        }
        match u.role {
            Role::Admin if is_valid_stellar_g_address(&u.wallet) => {
                admins.insert(u.wallet.clone());
            }
            Role::Operator if is_valid_stellar_g_address(&u.wallet) => {
                operators.insert(u.wallet.clone());
            }
            _ => {}
        }
    }
    (
        admins.into_iter().collect(),
        operators.into_iter().collect(),
    )
}

async fn fetch_finalized_create_treasury_roles_tx(
    tx: &mut Transaction<'_, Postgres>,
    org_id: &str,
) -> Result<std::collections::HashMap<String, FinalizedTreasuryPrepRoles>, String> {
    let rows: Vec<(String, serde_json::Value)> = sqlx::query_as(
        "SELECT id::text, action_payload \
         FROM orb_preparation \
         WHERE org_id = $1::uuid \
           AND action_kind = 'CREATE_TREASURY' \
           AND projection_state = 'APPLIED' \
           AND action_payload IS NOT NULL \
         ORDER BY updated_at ASC, id ASC",
    )
    .bind(org_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(|e| format!("fetch finalized CREATE_TREASURY preps: {e}"))?;
    Ok(extract_finalized_create_treasury_roles(rows))
}

static ORG_REFRESH_FLIGHT: std::sync::OnceLock<std::sync::Mutex<BTreeSet<String>>> =
    std::sync::OnceLock::new();

struct OrgRefreshGuard {
    org_id: String,
}

impl Drop for OrgRefreshGuard {
    fn drop(&mut self) {
        if let Some(m) = ORG_REFRESH_FLIGHT.get() {
            let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
            g.remove(&self.org_id);
        }
    }
}

async fn acquire_org_refresh_guard(org_id: &str) -> OrgRefreshGuard {
    loop {
        let acquired = {
            let m = ORG_REFRESH_FLIGHT.get_or_init(|| std::sync::Mutex::new(BTreeSet::new()));
            let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
            g.insert(org_id.to_owned())
        };
        if acquired {
            return OrgRefreshGuard {
                org_id: org_id.to_owned(),
            };
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

#[derive(Clone, Debug)]
pub struct BroadcastClaimRow {
    pub preparation_id: String,
    pub org_id: String,
    pub treasury_id: Option<String>,
    pub phase: Phase,
    pub network: NetworkId,
    pub signer: String,
    pub unsigned_b64: String,
    pub expires_at_secs: u64,
    pub closed: bool,
    pub status: String,
    pub tx_hash: Option<String>,
}

#[derive(Clone, Debug)]
pub enum BroadcastClaimOutcome {
    Claimed {
        treasury_id: Option<String>,
    },
    IdemReplay {
        http_status: u16,
        body_json: String,
    },
    IdemConflict,
    NotFound,
    Conflict,
    Forbidden,
    /// The dispatch route was frozen after the preparation was issued.
    Frozen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentOutcome {
    Consumed,
    Duplicate,
    Disputed,
}

#[derive(Clone, Debug)]
pub struct PgStore {
    pool: PgPool,
}

fn enum_to_db_str<T: Serialize>(value: &T) -> Result<String, String> {
    let encoded = serde_json::to_string(value).map_err(|e| format!("encode enum: {e}"))?;
    Ok(encoded.trim_matches('"').to_owned())
}

fn enum_from_db_str<T: DeserializeOwned>(raw: &str) -> Result<T, String> {
    let quoted = serde_json::to_string(raw).map_err(|e| format!("quote enum: {e}"))?;
    serde_json::from_str::<T>(&quoted).map_err(|e| format!("decode enum '{raw}': {e}"))
}

fn ensure_hex32_str(raw: &str, domain: &[u8]) -> String {
    if parse_hex32(raw).is_some() {
        raw.to_owned()
    } else {
        derive_scoped_hash(domain, &[raw])
    }
}

fn bytes_to_hex32_or_utf8(bytes: &[u8]) -> String {
    if bytes.len() == 32 {
        let mut out = String::with_capacity(66);
        out.push_str("0x");
        for b in bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

async fn normalize_tx(tx: &mut Transaction<'_, Postgres>, org_id: &str) -> Result<(), String> {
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexerCheckpointHealth {
    pub lag_secs: Option<u64>,
    pub cursor_gap_detected: bool,
    pub max_consecutive_failures: i32,
    pub unresolved_dead_letters: usize,
}

/// The checkpoint time readiness reports, from (oldest checkpoint, has pending work) per org:
/// the oldest one with work waiting; with none waiting, the freshest, so an org nobody indexes
/// does not degrade readiness while a stopped indexer still does.
fn checkpoint_epoch(orgs: &[(u64, bool)]) -> Option<u64> {
    orgs.iter()
        .filter(|(_, active)| *active)
        .map(|(ts, _)| *ts)
        .min()
        .or_else(|| orgs.iter().map(|(ts, _)| *ts).max())
}

impl PgStore {
    pub async fn connect(database_url: &str) -> Result<Self, String> {
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect(database_url)
            .await
            .map_err(|e| format!("postgres connect failed: {e}"))?;
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn ping(&self) -> Result<(), String> {
        sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(&self.pool)
            .await
            .map(|_| ())
            .map_err(|e| format!("postgres ping failed: {e}"))
    }

    pub async fn indexer_checkpoint_health(
        &self,
        org_ids: &[String],
        now_secs: u64,
    ) -> Result<IndexerCheckpointHealth, String> {
        let mut epochs: Vec<(u64, bool)> = Vec::new();
        let mut any_cursor_gap = false;
        let mut max_consecutive_failures: i32 = 0;
        let mut unresolved_dead_letters: usize = 0;
        for org_id in org_ids {
            let mut tx = self
                .pool
                .begin()
                .await
                .map_err(|e| format!("checkpoint health begin tx: {e}"))?;
            normalize_tx(&mut tx, org_id).await?;
            let row = sqlx::query(
                "SELECT MIN(EXTRACT(EPOCH FROM updated_at))::bigint AS min_epoch, \
                        COALESCE(BOOL_OR(cursor_gap_detected), false) AS any_gap, \
                        COALESCE(MAX(consecutive_failures), 0)::integer AS max_fail, \
                        EXISTS(SELECT 1 FROM orb_outbox_job \
                               WHERE org_id = $1::uuid AND outcome = 'PENDING') AS active \
                 FROM orb_indexer_checkpoint WHERE org_id = $1::uuid",
            )
            .bind(org_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("checkpoint health query: {e}"))?;
            let min_epoch: Option<i64> = row.get("min_epoch");
            let gap: bool = row.get("any_gap");
            let max_fail: i32 = row.get("max_fail");
            let dlq_count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*)::bigint FROM orb_dead_letter \
                 WHERE org_id = $1::uuid AND resolved_at IS NULL",
            )
            .bind(org_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("dead letter health query: {e}"))?;
            tx.commit()
                .await
                .map_err(|e| format!("checkpoint health commit: {e}"))?;
            if let Some(ts) = min_epoch {
                epochs.push((u64::try_from(ts.max(0)).unwrap_or(0), row.get("active")));
            }
            any_cursor_gap |= gap;
            max_consecutive_failures = max_consecutive_failures.max(max_fail);
            unresolved_dead_letters = unresolved_dead_letters
                .saturating_add(usize::try_from(dlq_count.max(0)).unwrap_or(0));
        }
        let lag_secs = checkpoint_epoch(&epochs).map(|ts| now_secs.saturating_sub(ts));
        Ok(IndexerCheckpointHealth {
            lag_secs,
            cursor_gap_detected: any_cursor_gap || max_consecutive_failures >= 3,
            max_consecutive_failures,
            unresolved_dead_letters,
        })
    }

    /// Upsert the latest probe for a route (newest observation wins).
    pub async fn record_route_probe(
        &self,
        org_id: &str,
        probe: &crate::health::ProbeObs,
    ) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("probe begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        sqlx::query(
            "INSERT INTO orb_route_probe (org_id, route_id, observed_at, outcome, finality_lag_secs) \
             VALUES ($1::uuid, $2, to_timestamp($3::double precision), $4, $5) \
             ON CONFLICT (org_id, route_id) DO UPDATE SET observed_at = EXCLUDED.observed_at, \
               outcome = EXCLUDED.outcome, finality_lag_secs = EXCLUDED.finality_lag_secs \
             WHERE orb_route_probe.observed_at <= EXCLUDED.observed_at",
        )
        .bind(org_id)
        .bind(&probe.route_id)
        .bind(probe.observed_at_secs as f64)
        .bind(probe.outcome.as_db())
        .bind(i64::try_from(probe.finality_lag_secs).unwrap_or(i64::MAX))
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("record route probe: {e}"))?;
        tx.commit().await.map_err(|e| format!("probe commit: {e}"))
    }

    pub async fn route_health(
        &self,
        org_id: &str,
        route_id: &str,
        now_secs: u64,
    ) -> Result<crate::health::RouteHealth, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("route health begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let row = sqlx::query(
            "SELECT EXTRACT(EPOCH FROM observed_at)::bigint AS at, outcome, finality_lag_secs \
             FROM orb_route_probe WHERE org_id = $1::uuid AND route_id = $2",
        )
        .bind(org_id)
        .bind(route_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("route probe query: {e}"))?;
        let open: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM orb_incident WHERE org_id = $1::uuid AND NOT closed",
        )
        .bind(org_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| format!("open incident count: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("route health commit: {e}"))?;
        let probe = row.map(|r| crate::health::ProbeObs {
            route_id: route_id.to_owned(),
            observed_at_secs: u64::try_from(r.get::<i64, _>("at")).unwrap_or(0),
            outcome: crate::health::ProbeOutcome::from_db(&r.get::<String, _>("outcome")),
            finality_lag_secs: u64::try_from(r.get::<i64, _>("finality_lag_secs")).unwrap_or(0),
        });
        Ok(crate::health::route_health(
            probe.as_ref(),
            usize::try_from(open).unwrap_or(0),
            now_secs,
        ))
    }

    /// One case per subject. A repeat notification bumps chronology only; `escalate` is true at most
    /// once per escalation interval.
    pub async fn notify_operator_case(
        &self,
        org_id: &str,
        treasury_id: &str,
        subject_key: &str,
        reason: &str,
        owner: &str,
        now_secs: u64,
    ) -> Result<crate::health::CaseNotice, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("case begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let id = format_uuid_v4(
            &sha256(format!("orb_operator_case|{org_id}|{subject_key}").as_bytes())[..16],
        );
        let row = sqlx::query(
            "INSERT INTO orb_operator_case (id, org_id, treasury_id, subject_key, reason, owner, \
               first_seen, last_seen, next_review) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, to_timestamp($7::double precision), \
               to_timestamp($7::double precision), to_timestamp(($7 + $8)::double precision)) \
             ON CONFLICT (org_id, subject_key) DO UPDATE SET \
               last_seen = GREATEST(orb_operator_case.last_seen, EXCLUDED.last_seen), \
               notify_count = orb_operator_case.notify_count + 1 \
             RETURNING id::text AS id, notify_count, (xmax = 0) AS created, \
               EXTRACT(EPOCH FROM last_escalated_at)::bigint AS esc, status",
        )
        .bind(&id)
        .bind(org_id)
        .bind(treasury_id)
        .bind(subject_key)
        .bind(reason)
        .bind(owner)
        .bind(now_secs as i64)
        .bind(crate::health::CASE_REVIEW_SECS as i64)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| format!("notify operator case: {e}"))?;
        let last_esc: Option<i64> = row.get("esc");
        let open = row.get::<String, _>("status") == "OPEN";
        let escalate = open
            && crate::health::should_escalate(
                last_esc.and_then(|v| u64::try_from(v).ok()),
                now_secs,
            );
        if escalate {
            sqlx::query(
                "UPDATE orb_operator_case SET last_escalated_at = to_timestamp($2::double precision) \
                 WHERE id = $1::uuid",
            )
            .bind(row.get::<String, _>("id"))
            .bind(now_secs as f64)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("case escalate: {e}"))?;
        }
        tx.commit().await.map_err(|e| format!("case commit: {e}"))?;
        Ok(crate::health::CaseNotice {
            case_id: row.get("id"),
            created: row.get("created"),
            notify_count: u32::try_from(row.get::<i32, _>("notify_count")).unwrap_or(u32::MAX),
            escalate,
        })
    }

    /// Audited resolution of an operator case. Returns false when already resolved or absent.
    pub async fn resolve_operator_case(
        &self,
        org_id: &str,
        case_id: &str,
        actor: &str,
        note: &str,
        now_secs: u64,
    ) -> Result<bool, String> {
        self.resolve_row(true, org_id, case_id, actor, note, now_secs)
            .await
    }

    /// Audited incident reset; the incident row and its evidence stay, only `closed` and resolution change.
    pub async fn resolve_incident(
        &self,
        org_id: &str,
        incident_id: &str,
        actor: &str,
        note: &str,
        now_secs: u64,
    ) -> Result<bool, String> {
        self.resolve_row(false, org_id, incident_id, actor, note, now_secs)
            .await
    }

    async fn resolve_row(
        &self,
        is_case: bool,
        org_id: &str,
        id: &str,
        actor: &str,
        note: &str,
        now_secs: u64,
    ) -> Result<bool, String> {
        if note.trim().is_empty() || actor.trim().is_empty() {
            return Err("resolution requires actor and note".to_owned());
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("resolve begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let sql = if is_case {
            "UPDATE orb_operator_case SET status = 'RESOLVED', resolved_at = to_timestamp($3::double precision), \
             resolution = $4, resolved_by = $5 WHERE org_id = $1::uuid AND id = $2::uuid AND status = 'OPEN'"
        } else {
            "UPDATE orb_incident SET closed = true, resolved_at = to_timestamp($3::double precision), \
             resolution = $4, resolved_by = $5 WHERE org_id = $1::uuid AND id = $2::uuid AND NOT closed"
        };
        let n = sqlx::query(sql)
            .bind(org_id)
            .bind(id)
            .bind(now_secs as f64)
            .bind(note)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("resolve row: {e}"))?
            .rows_affected();
        tx.commit()
            .await
            .map_err(|e| format!("resolve commit: {e}"))?;
        Ok(n == 1)
    }

    /// EVD-06: consume one stable external payment id exactly once, whatever the provider version.
    /// The primary key serialises concurrent callers. A repeat with the same amount is a duplicate;
    /// a different amount marks the row DISPUTED (first amount kept) and consumes nothing new.
    pub async fn consume_payment(
        &self,
        org_id: &str,
        stable_payment_id: &str,
        asset: &str,
        amount: &str,
        provider_version: &str,
        claim: Option<&IdemClaim>,
    ) -> Result<PaymentOutcome, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("consume begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        if let Some(claim) = claim {
            claim_idem(&mut tx, claim).await?;
        }
        let inserted = sqlx::query(
            "INSERT INTO orb_payment_consumption (org_id, stable_payment_id, asset, amount, first_provider_version, state) \
             VALUES ($1::uuid, $2, $3, $4::numeric, $5, 'CONSUMED') ON CONFLICT (org_id, stable_payment_id) DO NOTHING",
        )
        .bind(org_id)
        .bind(stable_payment_id)
        .bind(asset)
        .bind(amount)
        .bind(provider_version)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("consume insert: {e}"))?
        .rows_affected();
        let outcome = if inserted == 1 {
            PaymentOutcome::Consumed
        } else {
            // Lock the winner row; the amount comparison and the dispute flip are one statement.
            let (same_asset, same_amount): (bool, bool) = sqlx::query_as(
                "SELECT asset = $3, amount = $4::numeric FROM orb_payment_consumption \
                 WHERE org_id = $1::uuid AND stable_payment_id = $2 FOR UPDATE",
            )
            .bind(org_id)
            .bind(stable_payment_id)
            .bind(asset)
            .bind(amount)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("consume read: {e}"))?;
            if same_asset && same_amount {
                PaymentOutcome::Duplicate
            } else {
                sqlx::query(
                    "UPDATE orb_payment_consumption SET state = 'DISPUTED', conflicting_amount = COALESCE(conflicting_amount, $3::numeric) \
                     WHERE org_id = $1::uuid AND stable_payment_id = $2",
                )
                .bind(org_id)
                .bind(stable_payment_id)
                .bind(amount)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("consume dispute: {e}"))?;
                PaymentOutcome::Disputed
            }
        };
        tx.commit()
            .await
            .map_err(|e| format!("consume commit: {e}"))?;
        Ok(outcome)
    }

    /// GOV-10: grant (or re-grant) a read-only treasury narrowing. Org-scoped by RLS.
    pub async fn upsert_treasury_member(
        &self,
        org_id: &str,
        treasury_id: &str,
        user_id: &str,
        granted_by: &str,
    ) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("member begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        sqlx::query(
            "INSERT INTO orb_treasury_member (org_id, treasury_id, user_id, role, granted_by) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, 'AUDITOR', $4::uuid) \
             ON CONFLICT (org_id, treasury_id, user_id) DO UPDATE SET revoked_at = NULL, granted_by = EXCLUDED.granted_by",
        )
        .bind(org_id)
        .bind(treasury_id)
        .bind(user_id)
        .bind(granted_by)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("upsert member: {e}"))?;
        tx.commit().await.map_err(|e| format!("member commit: {e}"))
    }

    /// GOV-10: revoke a narrowing. Returns false when none was active. Row stays as evidence.
    pub async fn revoke_treasury_member(
        &self,
        org_id: &str,
        treasury_id: &str,
        user_id: &str,
    ) -> Result<bool, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("member begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let n = sqlx::query(
            "UPDATE orb_treasury_member SET revoked_at = now() \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND user_id = $3::uuid AND revoked_at IS NULL",
        )
        .bind(org_id)
        .bind(treasury_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("revoke member: {e}"))?
        .rows_affected();
        tx.commit()
            .await
            .map_err(|e| format!("member commit: {e}"))?;
        Ok(n == 1)
    }

    /// GOV-10: active narrowings of one org as (treasury_id, user_id).
    pub async fn list_treasury_members(
        &self,
        org_id: &str,
    ) -> Result<Vec<(String, String)>, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("member begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT treasury_id::text, user_id::text FROM orb_treasury_member \
             WHERE org_id = $1::uuid AND revoked_at IS NULL ORDER BY treasury_id, user_id",
        )
        .bind(org_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("list members: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("member commit: {e}"))?;
        Ok(rows)
    }

    /// Persist one operator-approved share. The token itself is never stored, only its digest.
    pub async fn insert_share(
        &self,
        r: &crate::reports::ShareRec,
        claim: Option<&IdemClaim>,
    ) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("share begin: {e}"))?;
        normalize_tx(&mut tx, &r.org_id).await?;
        if let Some(claim) = claim {
            claim_idem(&mut tx, claim).await?;
        }
        sqlx::query(
            "INSERT INTO orb_share (receipt_id, org_id, treasury_id, intent_id, token_digest, actor_id, \
               consent_id, projection, created_at, expires_at) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6::uuid, $7::uuid, $8::jsonb, \
               to_timestamp($9::double precision), to_timestamp($10::double precision))",
        )
        .bind(&r.receipt_id)
        .bind(&r.org_id)
        .bind(&r.treasury_id)
        .bind(&r.intent_id)
        .bind(&r.token_digest)
        .bind(&r.actor_id)
        .bind(&r.consent_id)
        .bind(r.projection.to_string())
        .bind(r.created_at_secs as f64)
        .bind(r.expires_at_secs as f64)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("insert share: {e}"))?;
        tx.commit().await.map_err(|e| format!("share commit: {e}"))
    }

    /// Revoke a share in this treasury. Repeats keep the first revocation. False when no such share.
    pub async fn revoke_share(
        &self,
        org_id: &str,
        treasury_id: &str,
        receipt_id: &str,
        actor_id: &str,
        now_secs: u64,
        claim: Option<&IdemClaim>,
    ) -> Result<bool, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("revoke begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        if let Some(claim) = claim {
            claim_idem(&mut tx, claim).await?;
        }
        let n = sqlx::query(
            "UPDATE orb_share SET revoked_at = COALESCE(revoked_at, to_timestamp($4::double precision)), \
               revoked_by = COALESCE(revoked_by, $5::uuid) \
             WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND receipt_id = $3::uuid",
        )
        .bind(org_id)
        .bind(treasury_id)
        .bind(receipt_id)
        .bind(now_secs as f64)
        .bind(actor_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("revoke share: {e}"))?
        .rows_affected();
        // Nothing revoked: roll the key back too, so a repeat gets the same answer.
        if n == 1 {
            tx.commit()
                .await
                .map_err(|e| format!("revoke commit: {e}"))?;
        }
        Ok(n == 1)
    }

    /// Public lookup: projection text for the exact unexpired, unrevoked receipt id + token digest.
    pub async fn lookup_share(
        &self,
        receipt_id: &str,
        token_digest: &str,
        now_secs: u64,
    ) -> Result<Option<String>, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("lookup begin: {e}"))?;
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("lookup role: {e}"))?;
        let out: Option<String> = sqlx::query_scalar(
            "SELECT orb_share_lookup($1::uuid, $2, to_timestamp($3::double precision))",
        )
        .bind(receipt_id)
        .bind(token_digest)
        .bind(now_secs as f64)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| format!("lookup share: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("lookup commit: {e}"))?;
        Ok(out)
    }

    pub async fn ensure_schema(&self) -> Result<(), String> {
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|e| format!("acquire schema lock conn: {e}"))?;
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
            let has_action_payload: Option<i32> = sqlx::query_scalar(
                "SELECT 1 FROM information_schema.columns \
                 WHERE table_schema = 'public' AND table_name = 'orb_preparation' AND column_name = 'action_payload'",
            )
            .fetch_optional(&mut *conn)
            .await
            .map_err(|e| format!("schema check 0006 failed: {e}"))?;
            if has_action_payload.is_none() {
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
            .map_err(|e| format!("schema check 0007 failed: {e}"))?;
            if has_r3_role_idx.is_none() {
                sqlx::raw_sql(MIGRATION_0007_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0007_r3_treasury_roles.sql failed: {e}"))?;
            }
            let has_inbox_evidence: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM information_schema.columns \
                 WHERE table_schema = 'public' AND table_name = 'orb_inbox' AND column_name = 'evidence_digest')",
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| format!("schema check 0008 failed: {e}"))?;
            if !has_inbox_evidence {
                sqlx::raw_sql(MIGRATION_0008_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0008_r4_evidence.sql failed: {e}"))?;
            }
            let has_suppliers: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_supplier')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0009 failed: {e}"))?;
            if has_suppliers.is_none() {
                sqlx::raw_sql(MIGRATION_0009_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0009_r4_suppliers.sql failed: {e}"))?;
            }
            let has_invoices: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_invoice')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0010 failed: {e}"))?;
            if has_invoices.is_none() {
                sqlx::raw_sql(MIGRATION_0010_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0010_r4_obligations.sql failed: {e}"))?;
            }
            let has_decisions: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_finance_decision')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0011 failed: {e}"))?;
            if has_decisions.is_none() {
                sqlx::raw_sql(MIGRATION_0011_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0011_r4_acceptance.sql failed: {e}"))?;
            }
            let has_probes: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_route_probe')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0012 failed: {e}"))?;
            if has_probes.is_none() {
                sqlx::raw_sql(MIGRATION_0012_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0012_r4_incidents.sql failed: {e}"))?;
            }
            // 0013 and 0014 are idempotent (IF NOT EXISTS / DROP+CREATE / OR REPLACE), so they run each start.
            sqlx::raw_sql(MIGRATION_0013_SQL)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("apply 0013_r4_shares.sql failed: {e}"))?;
            // 0014 is idempotent (DROP/CREATE IF [NOT] EXISTS), so it simply runs each start.
            sqlx::raw_sql(MIGRATION_0014_SQL)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("apply 0014_r4_review_fixes.sql failed: {e}"))?;
            // The indexer daemon reads orb_inbox.rewound_by and applies no migration itself. Applied
            // once: ALTER TABLE would queue behind a serving instance.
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
            // 0016 is idempotent (IF NOT EXISTS / DROP+CREATE POLICY), so it runs each start.
            sqlx::raw_sql(MIGRATION_0016_SQL)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("apply 0016_r4_burn_snapshot.sql failed: {e}"))?;
            // 0017 is idempotent (IF NOT EXISTS / DROP+CREATE POLICY), so it runs each start.
            sqlx::raw_sql(MIGRATION_0017_SQL)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("apply 0017_r4_treasury_members.sql failed: {e}"))?;
            // 0018 is idempotent (IF NOT EXISTS / DROP+CREATE POLICY), so it runs each start.
            sqlx::raw_sql(MIGRATION_0018_SQL)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("apply 0018_r4_payment_consumption.sql failed: {e}"))?;
            // 0019 is idempotent (DROP/CREATE IF [NOT] EXISTS, OR REPLACE), so it runs each start.
            sqlx::raw_sql(MIGRATION_0019_SQL)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("apply 0019_r4_alloc_legs.sql failed: {e}"))?;
            // Applied once: DROP POLICY would deadlock with a serving instance.
            let applied: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_governance_proposal')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0021 failed: {e}"))?;
            if applied.is_none() {
                sqlx::raw_sql(MIGRATION_0021_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0021_r4_b01_b02.sql failed: {e}"))?;
            }
            // Applied once: its DROP TRIGGER / DROP POLICY would deadlock with a serving instance.
            let applied: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_risk_decision')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0022 failed: {e}"))?;
            if applied.is_none() {
                sqlx::raw_sql(MIGRATION_0022_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0022_r4_b03_b07.sql failed: {e}"))?;
            }
            // 0023 is one transaction, so its last table marks it applied. Re-running its policy
            // and grant statements on every start would deadlock against live traffic.
            let has_deliveries: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_webhook_delivery')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0023 failed: {e}"))?;
            if has_deliveries.is_none() {
                sqlx::raw_sql(MIGRATION_0023_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0023_r4_b08_c04.sql failed: {e}"))?;
            }
            let has_tool_proposals: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_tool_proposal')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0024 failed: {e}"))?;
            if has_tool_proposals.is_none() {
                sqlx::raw_sql(MIGRATION_0024_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0024_r4_b04_c03.sql failed: {e}"))?;
            }
            // Applied once: DROP POLICY would deadlock with a serving instance.
            let applied: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_settlement_adapter')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0025 failed: {e}"))?;
            if applied.is_none() {
                sqlx::raw_sql(MIGRATION_0025_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0025_r4_b05_b06.sql failed: {e}"))?;
            }
            let has_forecasts: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_forecast')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0026 failed: {e}"))?;
            if has_forecasts.is_none() {
                sqlx::raw_sql(MIGRATION_0026_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0026_r4_b09_c06.sql failed: {e}"))?;
            }
            let has_pools: Option<String> =
                sqlx::query_scalar("SELECT to_regclass('public.orb_funding_pool')::text")
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(|e| format!("schema check 0027 failed: {e}"))?;
            if has_pools.is_none() {
                sqlx::raw_sql(MIGRATION_0027_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0027_r4_c01_c02_c05.sql failed: {e}"))?;
            }
            // 0028 adds both columns in one transaction, so one of them stands for both.
            let has_binding: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'orb_intent' AND column_name = 'bound')",
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| format!("schema check 0028 failed: {e}"))?;
            if !has_binding {
                sqlx::raw_sql(MIGRATION_0028_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0028_intent_binding.sql failed: {e}"))?;
            }
            // 0029 is one transaction, so its column stands for all of it.
            let has_assisted: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'orb_intent' AND column_name = 'assisted_funding')",
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| format!("schema check 0029 failed: {e}"))?;
            if !has_assisted {
                sqlx::raw_sql(MIGRATION_0029_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0029_secrets_assisted.sql failed: {e}"))?;
            }
            let has_proposer_auth: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'orb_intent' AND column_name = 'proposer_auth')",
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| format!("schema check 0032 failed: {e}"))?;
            if !has_proposer_auth {
                sqlx::raw_sql(MIGRATION_0032_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0032_r4_proposer_auth.sql failed: {e}"))?;
            }
            // A grant is idempotent.
            sqlx::raw_sql(MIGRATION_0033_SQL)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("apply 0033_balance_refresh.sql failed: {e}"))?;
            let has_linked_by: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'orb_account_binding' AND column_name = 'linked_by')",
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| format!("schema check 0034 failed: {e}"))?;
            if !has_linked_by {
                sqlx::raw_sql(MIGRATION_0034_SQL)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("apply 0034_binding_linked_by.sql failed: {e}"))?;
            }
            sqlx::query("SELECT set_config('orbitra.org', $1, false)")
                .bind(crate::auth::BOOTSTRAP_ORG_ID)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("bootstrap set_config failed: {e}"))?;
            sqlx::query(
                "INSERT INTO orb_organization (id, name, created_at) \
                 VALUES ($1::uuid, '__orbitra_bootstrap__', '2026-12-19T00:00:00Z'::timestamptz) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind(crate::auth::BOOTSTRAP_ORG_ID)
            .execute(&mut *conn)
            .await
            .map_err(|e| format!("bootstrap sentinel org failed: {e}"))?;
            let _ = sqlx::query("SELECT set_config('orbitra.org', '', false)")
                .execute(&mut *conn)
                .await;
            Ok(())
        }
        .await;
        let _ = sqlx::query("SELECT pg_advisory_unlock(7421901)")
            .execute(&mut *conn)
            .await;
        res
    }

    /// Persist one supplier operation atomically (A63). Rows upsert only lifecycle columns on conflict.
    pub async fn persist_supplier_delta(
        &self,
        org_id: &str,
        d: &crate::suppliers::Delta,
    ) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("supplier begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        if let Some(claim) = &d.claim {
            claim_idem(&mut tx, claim).await?;
        }
        if let Some(b) = &d.batch {
            sqlx::query(
                "INSERT INTO orb_invoice_batch (id, org_id, treasury_id, digest, results, created_by, \
                 created_at) VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::jsonb, $6::uuid, $7) \
                 ON CONFLICT DO NOTHING",
            )
            .bind(&b.id)
            .bind(org_id)
            .bind(&b.treasury_id)
            .bind(&b.digest)
            .bind(&b.results)
            .bind(&b.created_by)
            .bind(b.created_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("invoice batch insert: {e}"))?;
        }
        for s in &d.suppliers {
            let x = &s.supplier;
            sqlx::query(
                "INSERT INTO orb_supplier (id, org_id, treasury_id, name, owner_id, created_by, status, revision) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::uuid, $6::uuid, $7, $8) \
                 ON CONFLICT (id) DO UPDATE SET status = EXCLUDED.status, revision = EXCLUDED.revision",
            )
            .bind(&x.id)
            .bind(org_id)
            .bind(&x.treasury_id)
            .bind(&x.name)
            .bind(&x.owner_id)
            .bind(&s.created_by)
            .bind(enum_to_db_str(&x.status)?)
            .bind(x.revision as i32)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("supplier upsert: {e}"))?;
        }
        // Superseded rows first so the one-VERIFIED partial unique index never sees two at once.
        let mut payees: Vec<&crate::suppliers::PayeeRec> = d.payees.iter().collect();
        payees.sort_by_key(|p| p.payee.state != orbitra_rail_common::PayeeState::Superseded);
        for p in payees {
            let x = &p.payee;
            sqlx::query(
                "INSERT INTO orb_payee (id, org_id, treasury_id, supplier_id, version, network, asset, address, state, \
                   created_by, proof_digest, reviewer, verification_method, verified_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7, $8, $9, $10::uuid, $11, $12::uuid, $13, $14::timestamptz) \
                 ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state, proof_digest = EXCLUDED.proof_digest, \
                   reviewer = EXCLUDED.reviewer, verification_method = EXCLUDED.verification_method, verified_at = EXCLUDED.verified_at",
            )
            .bind(&x.id)
            .bind(org_id)
            .bind(&p.treasury_id)
            .bind(&x.supplier_id)
            .bind(x.version as i32)
            .bind(enum_to_db_str(&x.network)?)
            .bind(&x.asset)
            .bind(&x.address)
            .bind(enum_to_db_str(&x.state)?)
            .bind(&p.created_by)
            .bind(&p.proof_digest)
            .bind(&p.reviewer)
            .bind(&p.method)
            .bind(&p.verified_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("payee upsert: {e}"))?;
        }
        for c in &d.challenges {
            sqlx::query(
                "INSERT INTO orb_payee_challenge (id, org_id, payee_id, revision, nonce, address, payload, issued_by, expires_at, consumed_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8::uuid, to_timestamp($9), \
                   CASE WHEN $10::bigint IS NULL THEN NULL ELSE to_timestamp($10::bigint) END) \
                 ON CONFLICT (id) DO UPDATE SET consumed_at = EXCLUDED.consumed_at",
            )
            .bind(&c.id)
            .bind(org_id)
            .bind(&c.payee_id)
            .bind(c.revision as i32)
            .bind(&c.nonce)
            .bind(&c.address)
            .bind(format!("{}\n{}", c.request_id, c.payload_b64))
            .bind(&c.issued_by)
            .bind(c.expires_at as f64)
            .bind(c.consumed_at.map(|v| v as i64))
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("payee challenge upsert: {e}"))?;
        }
        for (f, bytes) in &d.files {
            sqlx::query(
                "INSERT INTO orb_file (id, org_id, treasury_id, storage_key, digest, owner_id, bytes, scan_state, content, created_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6::uuid, $7, 'STATIC_CHECKED', $8, $9::timestamptz)",
            )
            .bind(&f.id)
            .bind(org_id)
            .bind(&f.treasury_id)
            .bind(&f.storage_key)
            .bind(&f.digest)
            .bind(&f.owner_id)
            .bind(f.bytes as i64)
            .bind(bytes)
            .bind(&f.created_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("file insert: {e}"))?;
        }
        for i in &d.invoices {
            let x = &i.invoice;
            let done = sqlx::query(
                "INSERT INTO orb_invoice (id, org_id, treasury_id, supplier_id, invoice_number, dedupe_key, asset, scale, amount, \
                   outstanding, due_at, attachment_id, attachment_digest, state, revision, created_by) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7, $8, $9::numeric, $10::numeric, $11::timestamptz, \
                   $12::uuid, $13, $14, $15, $16::uuid) \
                 ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state, outstanding = EXCLUDED.outstanding, revision = EXCLUDED.revision \
                   WHERE orb_invoice.revision = EXCLUDED.revision - 1",
            )
            .bind(&x.id)
            .bind(org_id)
            .bind(&i.treasury_id)
            .bind(&x.supplier_id)
            .bind(&x.invoice_number)
            .bind(&i.dedupe_key)
            .bind(&x.asset)
            .bind(x.scale as i32)
            .bind(&x.amount)
            .bind(&x.outstanding)
            .bind(&x.due_at)
            .bind(&i.attachment_id)
            .bind(&i.attachment_digest)
            .bind(enum_to_db_str(&x.state)?)
            .bind(x.revision as i32)
            .bind(&i.created_by)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("invoice upsert: {e}"))?;
            // Compare-and-swap lost: a stale cache must not regress the stored revision.
            if done.rows_affected() != 1 {
                return Err("invoice upsert: stale revision".to_owned());
            }
        }
        // Released/accepted rows first so the one-HELD-per-leg index never sees two at once.
        let mut allocs: Vec<&crate::suppliers::AllocRec> = d.allocations.iter().collect();
        allocs.sort_by_key(|a| a.state == crate::suppliers::AllocState::Held);
        for a in allocs {
            let done = sqlx::query(
                "INSERT INTO orb_allocation (id, org_id, treasury_id, invoice_id, payee_id, fact_id, leg_id, amount, accepted_amount, state, created_by) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid, $6, $7, $8::numeric, $9::numeric, $10, $11::uuid) \
                 ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state, accepted_amount = EXCLUDED.accepted_amount \
                   WHERE orb_allocation.state = 'HELD' OR orb_allocation.state = EXCLUDED.state",
            )
            .bind(&a.id)
            .bind(org_id)
            .bind(&a.treasury_id)
            .bind(&a.invoice_id)
            .bind(&a.payee_id)
            .bind(&a.fact_id)
            .bind(&a.leg_id)
            .bind(a.amount.to_string())
            .bind(a.accepted.map(|v| v.to_string()))
            .bind(a.state.as_str())
            .bind(&a.created_by)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("allocation upsert: {e}"))?;
            if done.rows_affected() != 1 {
                return Err("allocation upsert: stale state".to_owned());
            }
        }
        for x in &d.decisions {
            sqlx::query(
                "INSERT INTO orb_finance_decision (id, org_id, treasury_id, invoice_id, leg_id, fact_id, actor_id, decision, amount, reason, prior_revision) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7::uuid, $8, $9::numeric, $10, $11)",
            )
            .bind(&x.id)
            .bind(org_id)
            .bind(&x.treasury_id)
            .bind(&x.invoice_id)
            .bind(&x.leg_id)
            .bind(&x.fact_id)
            .bind(&x.actor_id)
            .bind(x.decision)
            .bind(x.amount.to_string())
            .bind(&x.reason)
            .bind(x.prior_revision as i32)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("finance decision insert: {e}"))?;
        }
        tx.commit()
            .await
            .map_err(|e| format!("supplier commit: {e}"))
    }

    /// Load one organization's supplier state (file bodies stay in the database).
    pub async fn load_supplier_state(
        &self,
        org_id: &str,
    ) -> Result<crate::suppliers::Delta, String> {
        use crate::suppliers::{ChallengeRec, Delta, FileRec, PayeeRec, SupplierRec};
        use orbitra_rail_common::{Payee, Supplier};
        use sqlx::Row;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("supplier load begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let mut d = Delta::default();
        for r in sqlx::query(
            "SELECT id::text, treasury_id::text, name, owner_id::text, created_by::text, status, revision FROM orb_supplier ORDER BY row_no",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("supplier load: {e}"))?
        {
            d.suppliers.push(SupplierRec {
                supplier: Supplier {
                    id: r.get(0),
                    treasury_id: r.get(1),
                    name: r.get(2),
                    owner_id: r.get(3),
                    status: enum_from_db_str(&r.get::<String, _>(5))?,
                    revision: r.get::<i32, _>(6) as u32,
                },
                org_id: org_id.to_owned(),
                created_by: r.get(4),
            });
        }
        for r in sqlx::query(
            "SELECT id::text, treasury_id::text, supplier_id::text, version, network, asset, address, state, created_by::text, \
             proof_digest, reviewer::text, verification_method, \
             to_char(verified_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') FROM orb_payee ORDER BY row_no",
        )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| format!("payee load: {e}"))?
        {
            d.payees.push(PayeeRec {
                payee: Payee {
                    id: r.get(0),
                    supplier_id: r.get(2),
                    version: r.get::<i32, _>(3) as u32,
                    network: enum_from_db_str(&r.get::<String, _>(4))?,
                    asset: r.get(5),
                    address: r.get(6),
                    state: enum_from_db_str(&r.get::<String, _>(7))?,
                },
                org_id: org_id.to_owned(),
                treasury_id: r.get(1),
                created_by: r.get(8),
                proof_digest: r.get(9),
                reviewer: r.get(10),
                method: r.get(11),
                verified_at: r.get(12),
            });
        }
        for r in sqlx::query(
            "SELECT id::text, payee_id::text, revision, nonce, address, payload, issued_by::text, \
             extract(epoch FROM expires_at)::bigint, extract(epoch FROM consumed_at)::bigint FROM orb_payee_challenge",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("payee challenge load: {e}"))?
        {
            let combined: String = r.get(5);
            let (request_id, payload_b64) = combined.split_once('\n').unwrap_or(("", &combined));
            d.challenges.push(ChallengeRec {
                id: r.get(0),
                org_id: org_id.to_owned(),
                payee_id: r.get(1),
                revision: r.get::<i32, _>(2) as u32,
                nonce: r.get(3),
                address: r.get(4),
                payload_b64: payload_b64.to_owned(),
                request_id: request_id.to_owned(),
                issued_by: r.get(6),
                expires_at: r.get::<i64, _>(7) as u64,
                consumed_at: r.get::<Option<i64>, _>(8).map(|v| v as u64),
            });
        }
        let mut files = Vec::new();
        for r in sqlx::query(
            "SELECT id::text, treasury_id::text, storage_key, digest, owner_id::text, bytes, \
             to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') FROM orb_file ORDER BY created_at",
        )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| format!("file load: {e}"))?
        {
            files.push(FileRec {
                id: r.get(0),
                org_id: org_id.to_owned(),
                treasury_id: r.get(1),
                storage_key: r.get(2),
                digest: r.get(3),
                owner_id: r.get(4),
                bytes: r.get::<i64, _>(5) as usize,
                created_at: r.get(6),
                content: None,
            });
        }
        for r in sqlx::query(
            "SELECT id::text, treasury_id::text, supplier_id::text, invoice_number, dedupe_key, asset, scale, amount::text, \
             outstanding::text, to_char(due_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), attachment_id::text, \
             attachment_digest, state, revision, created_by::text FROM orb_invoice ORDER BY row_no",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("invoice load: {e}"))?
        {
            d.invoices.push(crate::suppliers::InvoiceRec {
                invoice: orbitra_rail_common::Invoice {
                    id: r.get(0),
                    supplier_id: r.get(2),
                    invoice_number: r.get(3),
                    asset: r.get(5),
                    scale: r.get::<i32, _>(6) as u32,
                    amount: r.get(7),
                    due_at: r.get(9),
                    outstanding: r.get(8),
                    state: enum_from_db_str(&r.get::<String, _>(12))?,
                    revision: r.get::<i32, _>(13) as u32,
                },
                org_id: org_id.to_owned(),
                treasury_id: r.get(1),
                dedupe_key: r.get(4),
                attachment_id: r.get(10),
                attachment_digest: r.get(11),
                created_by: r.get(14),
                seq: d.invoices.len() as u64,
            });
        }
        for r in sqlx::query(
            "SELECT id::text, treasury_id::text, invoice_id::text, payee_id::text, fact_id, leg_id, amount::text, \
             accepted_amount::text, state, created_by::text FROM orb_allocation ORDER BY row_no",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("allocation load: {e}"))?
        {
            let num = |v: String| v.parse::<u128>().map_err(|e| format!("allocation amount: {e}"));
            d.allocations.push(crate::suppliers::AllocRec {
                id: r.get(0),
                org_id: org_id.to_owned(),
                treasury_id: r.get(1),
                invoice_id: r.get(2),
                payee_id: r.get(3),
                fact_id: r.get(4),
                leg_id: r.get(5),
                amount: num(r.get(6))?,
                accepted: r.get::<Option<String>, _>(7).map(num).transpose()?,
                state: crate::suppliers::AllocState::from_db(&r.get::<String, _>(8))?,
                created_by: r.get(9),
            });
        }
        for r in sqlx::query(
            "SELECT id::text, treasury_id::text, invoice_id::text, leg_id, fact_id, actor_id::text, decision, amount::text, \
             reason, prior_revision FROM orb_finance_decision ORDER BY row_no",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("decision load: {e}"))?
        {
            d.decisions.push(crate::suppliers::DecisionRec {
                id: r.get(0),
                org_id: org_id.to_owned(),
                treasury_id: r.get(1),
                invoice_id: r.get(2),
                leg_id: r.get(3),
                fact_id: r.get(4),
                actor_id: r.get(5),
                decision: match r.get::<String, _>(6).as_str() {
                    "ACCEPT" => "ACCEPT",
                    "DISPUTE" => "DISPUTE",
                    "RESOLVE" => "RESOLVE",
                    "CLOSE" => "CLOSE",
                    o => return Err(format!("decision kind '{o}'")),
                },
                amount: r
                    .get::<String, _>(7)
                    .parse::<u128>()
                    .map_err(|e| format!("decision amount: {e}"))?,
                reason: r.get(8),
                prior_revision: r.get::<i32, _>(9) as u32,
            });
        }
        tx.commit()
            .await
            .map_err(|e| format!("supplier load commit: {e}"))?;
        // File metadata only: bodies are read on demand, so they do not travel through Delta.
        d.files = Vec::new();
        for f in files {
            d.files.push((f, Vec::new()));
        }
        Ok(d)
    }

    pub async fn load_file_content(
        &self,
        org_id: &str,
        file_id: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("file begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let out: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT content FROM orb_file WHERE id = $1::uuid")
                .bind(file_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| format!("file load: {e}"))?;
        tx.commit().await.map_err(|e| format!("file commit: {e}"))?;
        Ok(out)
    }

    pub async fn bootstrap_org(&self, org: &Organization) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("bootstrap_org begin {}: {e}", org.id))?;
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(&org.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("bootstrap_org set_config {}: {e}", org.id))?;
        sqlx::query(
            "INSERT INTO orb_organization (id, name, created_at) \
             VALUES ($1::uuid, $2, $3::timestamptz) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&org.id)
        .bind(&org.name)
        .bind(&org.created_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("bootstrap_org {}: {e}", org.id))?;
        tx.commit()
            .await
            .map_err(|e| format!("bootstrap_org commit {}: {e}", org.id))?;
        Ok(())
    }

    pub async fn bootstrap_user(&self, user: &User) -> Result<(), String> {
        let role = enum_to_db_str(&user.role)?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("bootstrap_user begin {}: {e}", user.id))?;
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(&user.org_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("bootstrap_user set_config {}: {e}", user.id))?;
        sqlx::query(
            "INSERT INTO orb_user (id, org_id, wallet, role, enabled) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&user.id)
        .bind(&user.org_id)
        .bind(&user.wallet)
        .bind(&role)
        .bind(user.enabled)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("bootstrap_user {}: {e}", user.id))?;
        tx.commit()
            .await
            .map_err(|e| format!("bootstrap_user commit {}: {e}", user.id))?;
        Ok(())
    }

    pub async fn persist_auth_challenge_r3(
        &self,
        ch: &crate::auth::ChallengeRecord,
        invitation_id: Option<&str>,
    ) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("persist_auth_challenge begin: {e}"))?;
        normalize_tx(&mut tx, &ch.org_id).await?;
        let kind = enum_to_db_str(&ch.kind)?;
        let purpose = match ch.purpose {
            crate::identity_r3::ChallengePurpose::Login => "LOGIN",
            crate::identity_r3::ChallengePurpose::Register => "REGISTER",
            crate::identity_r3::ChallengePurpose::AcceptInvite => "ACCEPT_INVITE",
            crate::identity_r3::ChallengePurpose::LinkAccount => "LINK_ACCOUNT",
        };
        let format = match ch.kind {
            ProofKind::Sep10 => "SEP10_XDR",
            ProofKind::Siwe => "SIWE_MESSAGE",
        };
        let expires_at = format_utc_rfc3339(ch.expires_at);
        let nonce_opt = if ch.nonce.is_empty() {
            None
        } else {
            Some(ch.nonce.as_str())
        };
        let domain_opt = if ch.expected_domain.is_empty() {
            None
        } else {
            Some(ch.expected_domain.as_str())
        };
        let uri_opt = if ch.expected_uri.is_empty() {
            None
        } else {
            Some(ch.expected_uri.as_str())
        };
        let payload_opt = if ch.payload_b64.is_empty() {
            None
        } else {
            Some(ch.payload_b64.as_str())
        };
        sqlx::query(
            "INSERT INTO orb_challenge \
               (id, org_id, wallet, kind, digest, expires_at, used, purpose, format, payload_b64, expected_domain, expected_uri, nonce, treasury_id, invitation_id, used_at) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::timestamptz, $7, $8, $9, $10, $11, $12, $13, $14::uuid, $15::uuid, NULL) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&ch.id)
        .bind(&ch.org_id)
        .bind(&ch.wallet)
        .bind(&kind)
        .bind(ch.digest.as_slice())
        .bind(&expires_at)
        .bind(ch.used)
        .bind(purpose)
        .bind(format)
        .bind(payload_opt)
        .bind(domain_opt)
        .bind(uri_opt)
        .bind(nonce_opt)
        .bind(&ch.treasury_id)
        .bind(invitation_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("persist_auth_challenge_r3 {}: {e}", ch.id))?;
        tx.commit()
            .await
            .map_err(|e| format!("persist_auth_challenge commit: {e}"))?;
        Ok(())
    }

    pub async fn consume_auth_challenge_r3(
        &self,
        org_id: &str,
        challenge_id: &str,
        now_secs: u64,
    ) -> Result<Option<(String, String, Option<String>)>, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("consume_auth_challenge begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let now_rfc = format_utc_rfc3339(now_secs);
        let row = sqlx::query(
            "UPDATE orb_challenge \
             SET used = true, used_at = $3::timestamptz \
             WHERE org_id = $1::uuid AND id = $2::uuid AND NOT used AND expires_at >= $3::timestamptz \
             RETURNING wallet, purpose, invitation_id::text",
        )
        .bind(org_id)
        .bind(challenge_id)
        .bind(&now_rfc)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("consume_auth_challenge_r3 {challenge_id}: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("consume_auth_challenge commit: {e}"))?;
        Ok(row.map(|r| (r.get(0), r.get(1), r.get(2))))
    }

    pub async fn lookup_challenge_invite_role_r3(
        &self,
        org_id: &str,
        invitation_id: &str,
    ) -> Result<Option<(String, Role)>, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("lookup_invite_role begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let row = sqlx::query(
            "SELECT wallet, role FROM orb_invitation WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(invitation_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("lookup_challenge_invite_role_r3: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("lookup_invite_role commit: {e}"))?;
        match row {
            Some(r) => {
                let role: Role = enum_from_db_str(r.get::<&str, _>(1))?;
                Ok(Some((r.get(0), role)))
            }
            None => Ok(None),
        }
    }

    pub async fn insert_session_r3(
        &self,
        token_hash: &[u8; 32],
        rec: &crate::auth::SessionRecord,
    ) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("insert_session_r3 begin: {e}"))?;
        normalize_tx(&mut tx, &rec.org_id).await?;
        let token_hash_hex = hex_prefixed(token_hash);
        let csrf_hash_hex = hex_prefixed(&sha256(rec.csrf_token.as_bytes()));
        let idle_rfc = format_utc_rfc3339(rec.idle_expires_at);
        let abs_rfc = format_utc_rfc3339(rec.abs_expires_at);
        let created_rfc = format_utc_rfc3339(rec.created_at);
        sqlx::query(
            "INSERT INTO orb_session \
               (id, org_id, user_id, token_hash, expires_at, revoked, csrf_hash, idle_expires_at, created_at, auth_version, org_selected) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::timestamptz, $6, $7, $8::timestamptz, $9::timestamptz, 'R3', true) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&rec.id)
        .bind(&rec.org_id)
        .bind(&rec.user_id)
        .bind(&token_hash_hex)
        .bind(&abs_rfc)
        .bind(rec.revoked)
        .bind(&csrf_hash_hex)
        .bind(&idle_rfc)
        .bind(&created_rfc)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("insert_session_r3 {}: {e}", rec.id))?;
        tx.commit()
            .await
            .map_err(|e| format!("insert_session_r3 commit: {e}"))?;
        Ok(())
    }

    pub async fn revoke_session_r3(
        &self,
        org_id: &str,
        token_hash: &[u8; 32],
    ) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("revoke_session_r3 begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let token_hash_hex = hex_prefixed(token_hash);
        sqlx::query(
            "UPDATE orb_session SET revoked = true WHERE org_id = $1::uuid AND token_hash = $2",
        )
        .bind(org_id)
        .bind(&token_hash_hex)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("revoke_session_r3: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("revoke_session_r3 commit: {e}"))?;
        Ok(())
    }

    pub async fn find_invitation_by_token_hash(
        &self,
        org_id: &str,
        token_hash: &str,
    ) -> Result<Option<(String, String, Role, String, Option<String>, Option<String>)>, String>
    {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("find_invitation begin: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let row = sqlx::query(
            "SELECT id::text, wallet, role, \
                    to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                    to_char(used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                    to_char(revoked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
             FROM orb_invitation WHERE org_id = $1::uuid AND token_hash = $2",
        )
        .bind(org_id)
        .bind(token_hash)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("find_invitation_by_token_hash: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("find_invitation commit: {e}"))?;
        match row {
            Some(r) => {
                let role: Role = enum_from_db_str(r.get::<&str, _>(2))?;
                Ok(Some((
                    r.get(0),
                    r.get(1),
                    role,
                    r.get(3),
                    r.get(4),
                    r.get(5),
                )))
            }
            None => Ok(None),
        }
    }

    pub async fn register_org_and_admin_atomic(
        &self,
        org_id: &str,
        org_name: &str,
        user_id: &str,
        wallet: &str,
        now_secs: u64,
    ) -> Result<(Organization, User), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("register_org begin: {e}"))?;
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("register_org set_config: {e}"))?;
        let created_at = format_utc_rfc3339(now_secs);
        sqlx::query(
            "INSERT INTO orb_organization (id, name, created_at) \
             VALUES ($1::uuid, $2, $3::timestamptz)",
        )
        .bind(org_id)
        .bind(org_name)
        .bind(&created_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("register_org insert org: {e}"))?;
        sqlx::query(
            "INSERT INTO orb_user (id, org_id, wallet, role, enabled) \
             VALUES ($1::uuid, $2::uuid, $3, 'ADMIN', true)",
        )
        .bind(user_id)
        .bind(org_id)
        .bind(wallet)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("register_org insert admin: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("register_org commit: {e}"))?;
        Ok((
            Organization {
                id: org_id.to_owned(),
                name: org_name.to_owned(),
                created_at,
            },
            User {
                id: user_id.to_owned(),
                org_id: org_id.to_owned(),
                wallet: wallet.to_owned(),
                role: Role::Admin,
                enabled: true,
            },
        ))
    }

    pub async fn accept_invitation_atomic(
        &self,
        org_id: &str,
        invitation_id: &str,
        wallet: &str,
        new_user_id: &str,
        now_secs: u64,
    ) -> Result<Option<User>, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("accept_invitation begin: {e}"))?;
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("accept_invitation set_config: {e}"))?;
        let now_rfc = format_utc_rfc3339(now_secs);
        let inv_row = sqlx::query(
            "UPDATE orb_invitation \
             SET used_at = $4::timestamptz \
             WHERE org_id = $1::uuid AND id = $2::uuid AND wallet = $3 \
               AND used_at IS NULL AND revoked_at IS NULL AND expires_at >= $4::timestamptz \
             RETURNING role",
        )
        .bind(org_id)
        .bind(invitation_id)
        .bind(wallet)
        .bind(&now_rfc)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("accept_invitation update inv: {e}"))?;
        let Some(inv_row) = inv_row else {
            return Ok(None);
        };
        let role_str: String = inv_row.get(0);
        let invited_role: Role = enum_from_db_str(&role_str)?;
        let inserted = sqlx::query_scalar::<_, String>(
            "INSERT INTO orb_user (id, org_id, wallet, role, enabled) \
             VALUES ($1::uuid, $2::uuid, $3, $4, true) \
             ON CONFLICT (org_id, wallet) DO NOTHING \
             RETURNING id::text",
        )
        .bind(new_user_id)
        .bind(org_id)
        .bind(wallet)
        .bind(&role_str)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("accept_invitation insert user: {e}"))?;
        let user = if let Some(uid) = inserted {
            User {
                id: uid,
                org_id: org_id.to_owned(),
                wallet: wallet.to_owned(),
                role: invited_role,
                enabled: true,
            }
        } else {
            let existing = sqlx::query(
                "SELECT id::text, role, enabled FROM orb_user WHERE org_id = $1::uuid AND wallet = $2",
            )
            .bind(org_id)
            .bind(wallet)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("accept_invitation fetch existing user: {e}"))?;
            let enabled: bool = existing.get(2);
            if !enabled {
                return Ok(None);
            }
            let existing_role: Role = enum_from_db_str(existing.get::<&str, _>(1))?;
            User {
                id: existing.get(0),
                org_id: org_id.to_owned(),
                wallet: wallet.to_owned(),
                role: existing_role,
                enabled: true,
            }
        };
        tx.commit()
            .await
            .map_err(|e| format!("accept_invitation commit: {e}"))?;
        Ok(Some(user))
    }

    pub async fn sync_from_backend(&self, backend: &BackendState) -> Result<(), String> {
        // One sync at a time, so a snapshot never misses the re-chaining of the one before it.
        static SYNC: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _sync = SYNC.lock().await;
        let (orgs, users, snapshot_by_org) = {
            let guard = backend
                .store
                .read()
                .map_err(|_| "backend read lock poisoned".to_owned())?;
            let orgs: Vec<Organization> = guard.orgs.values().cloned().collect();
            let users: Vec<User> = guard.users.values().cloned().collect();
            let mut by_org: BTreeMap<Id, OrgSnapshot> = BTreeMap::new();
            for org in &orgs {
                by_org.insert(org.id.clone(), OrgSnapshot::collect(&org.id, &guard));
            }
            (orgs, users, by_org)
        };

        for org in &orgs {
            self.bootstrap_org(org).await?;
        }
        for user in &users {
            self.bootstrap_user(user).await?;
        }
        for (org_id, snap) in snapshot_by_org {
            let rechained = self.sync_org_snapshot(&org_id, &snap).await?;
            let mut s = backend
                .store
                .write()
                .map_err(|_| "backend write lock poisoned".to_owned())?;
            s.pending_claims
                .retain(|c| !snap.claims.iter().any(|done| done.claim == c.claim));
            for (old, event) in rechained {
                let head = (event.org_id.clone(), event.treasury_id.clone());
                if s.audit_heads.get(&head) == Some(&old) {
                    s.audit_heads.insert(head, event.digest.clone());
                }
                if let Some(row) = s.audit.iter_mut().find(|r| r.event.digest == old) {
                    row.event = event;
                }
            }
        }
        Ok(())
    }

    /// Returns the audit events that had to be re-chained, each with its in-memory digest.
    async fn sync_org_snapshot(
        &self,
        org_id: &str,
        snap: &OrgSnapshot,
    ) -> Result<Vec<(String, AuditEvent)>, String> {
        let known_applied_prep_ids: Vec<String> = snap
            .preparations
            .iter()
            .filter(|p| p.projection_state.eq_ignore_ascii_case("APPLIED"))
            .map(|p| p.id.clone())
            .collect();

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin sync tx: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        // First, so a key that was already applied aborts before any effect is written.
        for claim in &snap.claims {
            claim_idem(&mut tx, claim).await?;
        }

        for row in &snap.treasuries {
            let t = &row.treasury;
            sqlx::query(
                "INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) \
                 VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6, $7::timestamptz) \
                 ON CONFLICT (id) DO UPDATE SET \
                   paused = CASE \
                     WHEN EXISTS ( \
                       SELECT 1 FROM orb_preparation p \
                       WHERE p.org_id = orb_treasury.org_id \
                         AND p.action_kind IN ('PAUSE_TREASURY', 'RESUME_TREASURY') \
                         AND p.projection_state = 'APPLIED' \
                         AND (p.action_payload->>'treasury_id') = orb_treasury.id::text \
                         AND NOT (p.id = ANY($8::text[]::uuid[])) \
                     ) THEN orb_treasury.paused \
                     ELSE EXCLUDED.paused \
                   END \
                 WHERE orb_treasury.org_id = EXCLUDED.org_id \
                   AND NOT EXISTS ( \
                     SELECT 1 FROM orb_preparation p \
                     WHERE p.org_id = orb_treasury.org_id \
                       AND p.action_kind IN ('CREATE_TREASURY', 'PAUSE_TREASURY', 'RESUME_TREASURY') \
                       AND p.projection_state = 'APPLIED' \
                       AND (p.action_payload->>'treasury_id') = orb_treasury.id::text \
                       AND NOT (p.id = ANY($8::text[]::uuid[])) \
                   )",
            )
            .bind(&t.id)
            .bind(&t.org_id)
            .bind(&t.name)
            .bind(&t.contract)
            .bind(ensure_hex32_str(&t.epoch, b"EPOCH"))
            .bind(t.paused)
            .bind(&t.created_at)
            .bind(&known_applied_prep_ids)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_treasury {}: {e}", t.id))?;
        }

        for row in &snap.accounts {
            let a = &row.binding;
            let net = enum_to_db_str(&a.network)?;
            sqlx::query(
                "INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled, linked_by) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6::timestamptz, $7, $8::uuid) \
                 ON CONFLICT (id) DO UPDATE SET enabled = EXCLUDED.enabled, \
                 verified_at = EXCLUDED.verified_at, linked_by = EXCLUDED.linked_by",
            )
            .bind(&a.id)
            .bind(&a.org_id)
            .bind(&a.treasury_id)
            .bind(&net)
            .bind(&a.address)
            .bind(&a.verified_at)
            .bind(a.enabled)
            .bind(&row.linked_by)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_account_binding {}: {e}", a.id))?;
        }

        for row in &snap.balances {
            let b = &row.obs;
            sqlx::query(
                "INSERT INTO orb_balance_observation (id, org_id, treasury_id, account_id, asset, height, block_hash, observed, observed_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6::numeric(38,0), $7, $8::numeric(38,0), $9::timestamptz) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind(&b.id)
            .bind(&b.org_id)
            .bind(&b.treasury_id)
            .bind(&b.account_id)
            .bind(&b.asset)
            .bind(&b.height)
            .bind(ensure_hex32_str(&b.block_hash, b"BLOCK_HASH"))
            .bind(&b.observed)
            .bind(&b.observed_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("insert orb_balance_observation {}: {e}", b.id))?;
        }

        for row in &snap.policies {
            let p = &row.policy;
            let state = enum_to_db_str(&p.state)?;
            let rules_json =
                serde_json::to_string(&p.rules).map_err(|e| format!("rules json: {e}"))?;
            sqlx::query(
                "INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::jsonb, $6, $7) \
                 ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state \
                 WHERE orb_policy_version.org_id = EXCLUDED.org_id \
                   AND (CASE EXCLUDED.state WHEN 'DRAFT' THEN 10 WHEN 'ACTIVE' THEN 20 WHEN 'PAUSED' THEN 20 ELSE 30 END) \
                    >= (CASE orb_policy_version.state WHEN 'DRAFT' THEN 10 WHEN 'ACTIVE' THEN 20 WHEN 'PAUSED' THEN 20 ELSE 30 END) \
                   AND NOT EXISTS ( \
                     SELECT 1 FROM orb_preparation p \
                     WHERE p.org_id = orb_policy_version.org_id \
                       AND p.action_kind IN ('ACTIVATE_POLICY', 'REVOKE_POLICY', 'PAUSE_TREASURY', 'RESUME_TREASURY') \
                       AND p.projection_state = 'APPLIED' \
                       AND (p.action_payload->>'treasury_id') = orb_policy_version.treasury_id::text \
                       AND NOT (p.id = ANY($8::text[]::uuid[])) \
                   )",
            )
            .bind(&p.id)
            .bind(&p.org_id)
            .bind(&p.treasury_id)
            .bind(i32::try_from(p.version).unwrap_or(1))
            .bind(&rules_json)
            .bind(ensure_hex32_str(&p.digest, b"POLICY_DIGEST"))
            .bind(&state)
            .bind(&known_applied_prep_ids)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_policy_version {}: {e}", p.id))?;
        }

        for row in &snap.delegations {
            let d = &row.delegation;
            let route = enum_to_db_str(&d.route)?;
            sqlx::query(
                "INSERT INTO orb_delegation (id, org_id, treasury_id, user_id, route, asset, cap, expires_at, revoked, grant_id) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7::numeric(38,0), $8::timestamptz, $9, $11) \
                 ON CONFLICT (id) DO UPDATE SET revoked = (orb_delegation.revoked OR EXCLUDED.revoked) \
                 WHERE orb_delegation.org_id = EXCLUDED.org_id \
                   AND NOT EXISTS ( \
                     SELECT 1 FROM orb_preparation p \
                     WHERE p.org_id = orb_delegation.org_id \
                       AND p.action_kind = 'REVOKE_DELEGATION' \
                       AND p.projection_state = 'APPLIED' \
                       AND (p.action_payload->>'delegation_id') = orb_delegation.id::text \
                       AND NOT (p.id = ANY($10::text[]::uuid[])) \
                   )",
            )
            .bind(&d.id)
            .bind(&d.org_id)
            .bind(&d.treasury_id)
            .bind(&d.user_id)
            .bind(&route)
            .bind(&d.asset)
            .bind(&d.cap)
            .bind(&d.expires_at)
            .bind(d.revoked)
            .bind(&known_applied_prep_ids)
            .bind(&row.grant_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_delegation {}: {e}", d.id))?;
        }

        for row in &snap.quotes {
            let q = &row.quote;
            let route = enum_to_db_str(&q.route)?;
            let action = enum_to_db_str(&q.action)?;
            sqlx::query(
                "INSERT INTO orb_quote (id, org_id, treasury_id, account_id, route, asset, gross, beneficiary, action, destination_asset, fee, fee_cap, native_asset, native_cap, minimum, expires_at, snapshot) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7::numeric(38,0), $8, $9, $10, $11::numeric(38,0), $12::numeric(38,0), $13, $14::numeric(38,0), $15::numeric(38,0), $16::timestamptz, $17) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind(&q.id)
            .bind(&q.org_id)
            .bind(&q.treasury_id)
            .bind(&q.account_id)
            .bind(&route)
            .bind(&q.asset)
            .bind(&q.gross)
            .bind(&q.beneficiary)
            .bind(&action)
            .bind(&q.destination_asset)
            .bind(&q.fee)
            .bind(&q.fee_cap)
            .bind(&q.native_asset)
            .bind(&q.native_cap)
            .bind(&q.minimum)
            .bind(&q.expires_at)
            .bind(ensure_hex32_str(&q.snapshot, b"QUOTE_SNAPSHOT"))
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("insert orb_quote {}: {e}", q.id))?;
        }

        for agg in &snap.intents {
            let i = &agg.intent;
            let status = enum_to_db_str(&i.status)?;
            // RECEIVED and ACTION_FAILED come from the indexer; the API leaves them only with a higher revision.
            sqlx::query(
                "INSERT INTO orb_intent (id, org_id, treasury_id, quote_id, policy_id, proposer_id, nonce, digest, deadline, status, revision, bound, assisted_funding, proposer_auth) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid, $6::uuid, $7, $8, $9::timestamptz, $10, $11, $13, $14, $15) \
                 ON CONFLICT (id) DO UPDATE SET status = EXCLUDED.status, revision = EXCLUDED.revision, proposer_auth = COALESCE(EXCLUDED.proposer_auth, orb_intent.proposer_auth) \
                 WHERE orb_intent.org_id = EXCLUDED.org_id \
                   AND (EXCLUDED.revision > orb_intent.revision \
                        OR (EXCLUDED.revision = orb_intent.revision \
                            AND orb_intent.status NOT IN ('COMPLETED', 'RECLAIMED', 'CANCELLED', 'EXPIRED', 'RECEIVED', 'ACTION_FAILED'))) \
                   AND NOT EXISTS ( \
                     SELECT 1 FROM orb_preparation p \
                     WHERE p.org_id = orb_intent.org_id \
                       AND p.projection_state = 'APPLIED' \
                       AND (p.action_payload->>'intent_id') = orb_intent.id::text \
                       AND NOT (p.id = ANY($12::text[]::uuid[])) \
                   )",
            )
            .bind(&i.id)
            .bind(&i.org_id)
            .bind(&i.treasury_id)
            .bind(&i.quote_id)
            .bind(&i.policy_id)
            .bind(&i.proposer_id)
            .bind(ensure_hex32_str(&i.nonce, b"INTENT_NONCE"))
            .bind(ensure_hex32_str(&i.digest, b"INTENT_DIGEST"))
            .bind(&i.deadline)
            .bind(&status)
            .bind(i32::try_from(i.revision).unwrap_or(0))
            .bind(&known_applied_prep_ids)
            .bind(
                serde_json::to_string(&agg.bound)
                    .map_err(|e| format!("encode intent binding {}: {e}", i.id))?,
            )
            .bind(agg.assisted_funding)
            .bind(
                agg.proposer_auth
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|e| format!("encode proposer authorization {}: {e}", i.id))?,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_intent {}: {e}", i.id))?;

            for ap in agg.approvals.values() {
                let state = enum_to_db_str(&ap.state)?;
                sqlx::query(
                    "INSERT INTO orb_approval (id, org_id, intent_id, user_id, digest, expiry, state) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6::timestamptz, $7) \
                     ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state \
                     WHERE orb_approval.org_id = EXCLUDED.org_id \
                       AND orb_approval.state NOT IN ('CONSUMED', 'VOID') \
                       AND NOT EXISTS ( \
                         SELECT 1 FROM orb_preparation p \
                         WHERE p.org_id = orb_approval.org_id \
                           AND p.projection_state = 'APPLIED' \
                           AND p.action_kind IN ('APPROVE_INTENT', 'ACTIVATE_POLICY', 'REVOKE_POLICY', 'INTENT_PHASE') \
                           AND NOT (p.id = ANY($8::text[]::uuid[])) \
                       )",
                )
                .bind(&ap.id)
                .bind(&ap.org_id)
                .bind(&ap.intent_id)
                .bind(&ap.user_id)
                .bind(ensure_hex32_str(&ap.digest, b"APPROVAL_DIGEST"))
                .bind(&ap.expiry)
                .bind(&state)
                .bind(&known_applied_prep_ids)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("upsert orb_approval {}: {e}", ap.id))?;
            }

            if let Some(res) = &agg.reservation {
                let state = enum_to_db_str(&res.state)?;
                sqlx::query(
                    "INSERT INTO orb_reservation (id, org_id, intent_id, gross, asset, expires_at, state) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4::numeric(38,0), $5, $6::timestamptz, $7) \
                     ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state \
                     WHERE orb_reservation.org_id = EXCLUDED.org_id AND orb_reservation.state = 'HELD'",
                )
                .bind(&res.id)
                .bind(&res.org_id)
                .bind(&res.intent_id)
                .bind(&res.gross)
                .bind(&res.asset)
                .bind(&res.expires_at)
                .bind(&state)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("upsert orb_reservation {}: {e}", res.id))?;
            }

            for ea in &agg.attempts {
                let phase = enum_to_db_str(&ea.phase)?;
                let network = enum_to_db_str(&ea.network)?;
                let state = enum_to_db_str(&ea.state)?;
                sqlx::query(
                    "INSERT INTO orb_execution_attempt (id, org_id, intent_id, phase, sequence, signer, network, unsigned_hash, expires_at, state) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9::timestamptz, $10) \
                     ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state",
                )
                .bind(&ea.id)
                .bind(&ea.org_id)
                .bind(&ea.intent_id)
                .bind(&phase)
                .bind(i32::try_from(ea.sequence).unwrap_or(0))
                .bind(&ea.signer)
                .bind(&network)
                .bind(ensure_hex32_str(&ea.unsigned_hash, b"UNSIGNED_HASH"))
                .bind(&ea.expires_at)
                .bind(&state)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("upsert orb_execution_attempt {}: {e}", ea.id))?;
            }

            for ct in &agg.chain_txs {
                let network = enum_to_db_str(&ct.network)?;
                let result = enum_to_db_str(&ct.result)?;
                sqlx::query(
                    "INSERT INTO orb_chain_transaction (id, org_id, network, tx_hash, height, block_hash, result, fee_asset, fee, observed_at) \
                     VALUES ($1::uuid, $2::uuid, $3, $4, $5::numeric(38,0), $6, $7, $8, $9::numeric(38,0), $10::timestamptz) \
                     ON CONFLICT (id) DO NOTHING",
                )
                .bind(&ct.id)
                .bind(&ct.org_id)
                .bind(&network)
                .bind(ensure_hex32_str(&ct.tx_hash, b"TX_HASH"))
                .bind(&ct.height)
                .bind(ensure_hex32_str(&ct.block_hash, b"TX_BLK_HASH"))
                .bind(&result)
                .bind(&ct.fee_asset)
                .bind(&ct.fee)
                .bind(&ct.observed_at)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("insert orb_chain_transaction {}: {e}", ct.id))?;
            }

            if let Some(pm) = &agg.provider_message {
                let route = enum_to_db_str(&pm.route)?;
                let outcome = enum_to_db_str(&pm.outcome)?;
                sqlx::query(
                    "INSERT INTO orb_provider_message (id, org_id, intent_id, route, source_tx_id, message_key, payload_hash, outcome) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::uuid, $6, $7, $8) \
                     ON CONFLICT (id) DO UPDATE SET outcome = EXCLUDED.outcome",
                )
                .bind(&pm.id)
                .bind(&pm.org_id)
                .bind(&pm.intent_id)
                .bind(&route)
                .bind(&pm.source_tx_id)
                .bind(ensure_hex32_str(&pm.message_key, b"MSG_KEY"))
                .bind(ensure_hex32_str(&pm.payload_hash, b"MSG_PAYLOAD"))
                .bind(&outcome)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("upsert orb_provider_message {}: {e}", pm.id))?;
            }

            if let Some(rc) = &agg.receipt {
                sqlx::query(
                    "INSERT INTO orb_receipt (id, org_id, intent_id, message_id, tx_id, asset, actual, fee, beneficiary, observed_at) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid, $6, $7::numeric(38,0), $8::numeric(38,0), $9, $10::timestamptz) \
                     ON CONFLICT (id) DO NOTHING",
                )
                .bind(&rc.id)
                .bind(&rc.org_id)
                .bind(&rc.intent_id)
                .bind(&rc.message_id)
                .bind(&rc.tx_id)
                .bind(&rc.asset)
                .bind(&rc.actual)
                .bind(&rc.fee)
                .bind(&rc.beneficiary)
                .bind(&rc.observed_at)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("insert orb_receipt {}: {e}", rc.id))?;
            }

            for da in &agg.dest_actions {
                let action = enum_to_db_str(&da.action)?;
                let result = enum_to_db_str(&da.result)?;
                sqlx::query(
                    "INSERT INTO orb_destination_action (id, org_id, receipt_id, sequence, action, result, tx_id) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7::uuid) \
                     ON CONFLICT (id) DO NOTHING",
                )
                .bind(&da.id)
                .bind(&da.org_id)
                .bind(&da.receipt_id)
                .bind(i32::try_from(da.sequence).unwrap_or(0))
                .bind(&action)
                .bind(&result)
                .bind(&da.tx_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("insert orb_destination_action {}: {e}", da.id))?;
            }

            for rc in &agg.recovery_claims {
                let state = enum_to_db_str(&rc.state)?;
                // Closed claims are final; the indexer closes them behind this memory copy.
                sqlx::query(
                    "INSERT INTO orb_recovery_claim (id, org_id, receipt_id, beneficiary, asset, funded, remaining, state) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6::numeric(38,0), $7::numeric(38,0), $8) \
                     ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state, remaining = EXCLUDED.remaining \
                     WHERE orb_recovery_claim.state NOT IN ('SPENT', 'RECLAIMED')",
                )
                .bind(&rc.id)
                .bind(&rc.org_id)
                .bind(&rc.receipt_id)
                .bind(&rc.beneficiary)
                .bind(&rc.asset)
                .bind(&rc.funded)
                .bind(&rc.remaining)
                .bind(&state)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("upsert orb_recovery_claim {}: {e}", rc.id))?;
            }

            for tr in &agg.transitions {
                let machine = enum_to_db_str(&tr.machine)?;
                sqlx::query(
                    "INSERT INTO orb_transition (id, org_id, subject_id, machine, prior, next, actor, type, revision, evidence_id, attempt, effective_at, observed_at) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9, $10, $11, $12::timestamptz, $13::timestamptz) \
                     ON CONFLICT (id) DO NOTHING",
                )
                .bind(&tr.id)
                .bind(&tr.org_id)
                .bind(&tr.subject_id)
                .bind(&machine)
                .bind(&tr.prior)
                .bind(&tr.next)
                .bind(&tr.actor)
                .bind(&tr.r#type)
                .bind(i32::try_from(tr.revision).unwrap_or(0))
                .bind(ensure_hex32_str(&tr.evidence_id, b"EVIDENCE"))
                .bind(i32::try_from(tr.attempt).unwrap_or(0))
                .bind(&tr.effective_at)
                .bind(&tr.observed_at)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("insert orb_transition {}: {e}", tr.id))?;
            }
        }

        for row in &snap.proposals {
            let p = &row.proposal;
            sqlx::query(
                "INSERT INTO orb_agent_proposal (id, org_id, treasury_id, delegation_id, quote_id, reason, snapshot, target, created_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid, $6, $7, $8::numeric(38,0), $9::timestamptz) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind(&p.id)
            .bind(&p.org_id)
            .bind(&p.treasury_id)
            .bind(&p.delegation_id)
            .bind(&p.quote_id)
            .bind(&p.reason)
            .bind(ensure_hex32_str(&p.snapshot, b"PROPOSAL_SNAP"))
            .bind(&p.target)
            .bind(&p.created_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("insert orb_agent_proposal {}: {e}", p.id))?;
        }

        for row in &snap.ledger {
            let le = &row.entry;
            let debit = enum_to_db_str(&le.debit)?;
            let credit = enum_to_db_str(&le.credit)?;
            sqlx::query(
                "INSERT INTO orb_ledger_entry (id, org_id, treasury_id, asset, debit, credit, amount, evidence_id, posting_key, occurred_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7::numeric(38,0), $8, $9, $10::timestamptz) \
                 ON CONFLICT DO NOTHING",
            )
            .bind(&le.id)
            .bind(&le.org_id)
            .bind(&le.treasury_id)
            .bind(&le.asset)
            .bind(&debit)
            .bind(&credit)
            .bind(&le.amount)
            .bind(ensure_hex32_str(&le.evidence_id, b"LEDGER_EVIDENCE"))
            .bind(ensure_hex32_str(&le.posting_key, b"POSTING_KEY"))
            .bind(&le.occurred_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("insert orb_ledger_entry {}: {e}", le.id))?;
            // Same posting key must carry the same body; a different body aborts the whole unit.
            let body_hash = crate::treasury::derive_scoped_hash(
                b"ORBITRA/POSTBODY/1",
                &[&le.treasury_id, &le.asset, &debit, &credit, &le.amount],
            );
            let posting_key = ensure_hex32_str(&le.posting_key, b"POSTING_KEY");
            sqlx::query(
                "INSERT INTO orb_posting_guard (org_id, posting_key, body_hash, entry_id) \
                 VALUES ($1::uuid, $2, $3, COALESCE((SELECT id FROM orb_ledger_entry WHERE org_id = $1::uuid AND posting_key = $2), $4::uuid)) \
                 ON CONFLICT (org_id, posting_key) DO NOTHING",
            )
            .bind(&le.org_id)
            .bind(&posting_key)
            .bind(&body_hash)
            .bind(&le.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("insert orb_posting_guard {}: {e}", le.id))?;
            let kept: String = sqlx::query_scalar(
                "SELECT body_hash FROM orb_posting_guard WHERE org_id = $1::uuid AND posting_key = $2",
            )
            .bind(&le.org_id)
            .bind(&posting_key)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("read orb_posting_guard {}: {e}", le.id))?;
            if kept != body_hash {
                return Err(format!(
                    "{} {}",
                    crate::treasury::LEDGER_IDEMPOTENCY_CONFLICT,
                    le.id
                ));
            }
        }

        let synced_treasury_ids: BTreeSet<&str> = snap
            .treasuries
            .iter()
            .map(|t| t.treasury.id.as_str())
            .collect();
        let mut rechained = Vec::new();
        let audited: BTreeSet<&str> = snap
            .audit
            .iter()
            .map(|r| r.event.treasury_id.as_str())
            .filter(|t| synced_treasury_ids.contains(t))
            .collect();
        for treasury_id in audited {
            // The indexer's audit lock: the stored head cannot move until this transaction ends.
            sqlx::query("SET LOCAL lock_timeout = '5s'")
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("audit lock timeout: {e}"))?;
            sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1), hashtext($2))")
                .bind(org_id)
                .bind(treasury_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("lock audit head: {e}"))?;
            let stored: Vec<(String, String)> = sqlx::query_as(
                "SELECT previous, digest FROM orb_audit_event \
                 WHERE org_id = $1::uuid AND treasury_id = $2::uuid ORDER BY row_no",
            )
            .bind(org_id)
            .bind(treasury_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| format!("read audit chain: {e}"))?;
            let linked: BTreeSet<&str> = stored.iter().map(|r| r.0.as_str()).collect();
            let known: BTreeSet<&str> = stored.iter().map(|r| r.1.as_str()).collect();
            let mut head = stored
                .iter()
                .rev()
                .find(|r| !linked.contains(r.1.as_str()))
                .map_or_else(|| crate::treasury::ZERO_HASH.to_owned(), |r| r.1.clone());
            for row in &snap.audit {
                if row.event.treasury_id != treasury_id || known.contains(row.event.digest.as_str())
                {
                    continue;
                }
                let mut ae = row.event.clone();
                if ae.previous != head {
                    ae.previous = head.clone();
                    crate::treasury::seal_audit(&mut ae, row.row_no);
                    rechained.push((row.event.digest.clone(), ae.clone()));
                }
                head = ae.digest.clone();
                sqlx::query(
                    "INSERT INTO orb_audit_event (id, org_id, treasury_id, actor, kind, evidence_id, previous, digest, trace_id, occurred_at) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9::uuid, $10::timestamptz)",
                )
                .bind(&ae.id)
                .bind(&ae.org_id)
                .bind(&ae.treasury_id)
                .bind(&ae.actor)
                .bind(&ae.kind)
                .bind(ensure_hex32_str(&ae.evidence_id, b"AUDIT_EVIDENCE"))
                .bind(ensure_hex32_str(&ae.previous, b"AUDIT_PREV"))
                .bind(ensure_hex32_str(&ae.digest, b"AUDIT_DIGEST"))
                .bind(&ae.trace_id)
                .bind(&ae.occurred_at)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("insert orb_audit_event {}: {e}", ae.id))?;
            }
        }

        for prep in &snap.preparations {
            let phase = enum_to_db_str(&prep.phase)?;
            let network = enum_to_db_str(&prep.network)?;
            let digest_bytes = parse_hex32(&prep.digest)
                .map(|b| b.to_vec())
                .unwrap_or_else(|| prep.digest.as_bytes().to_vec());
            let unsigned_bytes = prep.unsigned_b64.as_bytes().to_vec();
            let action_kind = prep.action.action_kind();
            let is_quarantined = matches!(prep.action, GovernanceAction::LegacyQuarantined { .. });
            let action_payload = if is_quarantined {
                None
            } else {
                Some(
                    serde_json::to_value(&prep.action)
                        .map_err(|e| format!("encode action payload {}: {e}", prep.id))?,
                )
            };
            let action_digest = parse_hex32(&prep.digest).map(|_| prep.digest.clone());
            // Pending CreateTreasury must keep treasury_id NULL until finality registers orb_treasury.
            let treasury_id_opt = if (prep.action.is_create_treasury()
                && prep.projection_state != "APPLIED")
                || prep.treasury_id.is_empty()
                || is_quarantined
            {
                None
            } else {
                Some(prep.treasury_id.as_str())
            };
            sqlx::query(
                "INSERT INTO orb_preparation ( \
                   id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, \
                   expires_at, tx_hash, closed, action_version, action_kind, action_payload, action_digest, \
                   projection_state, verified_observation_id, quarantine_reason, reserved_subject_id \
                 ) \
                 VALUES ( \
                   $1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7, $8, $9, $10, \
                   $11::timestamptz, $12, $13, 1, $14, $15, $16, \
                   $17, $18::uuid, $19, $20::uuid \
                 ) \
                 ON CONFLICT (id) DO UPDATE SET \
                   tx_hash = COALESCE(orb_preparation.tx_hash, CASE WHEN orb_preparation.status = 'PREPARED' THEN EXCLUDED.tx_hash ELSE NULL END), \
                   closed = CASE WHEN orb_preparation.projection_state IN ('APPLIED', 'QUARANTINED') THEN orb_preparation.closed WHEN orb_preparation.status = 'PREPARED' THEN EXCLUDED.closed ELSE orb_preparation.closed END, \
                   treasury_id = COALESCE(EXCLUDED.treasury_id, orb_preparation.treasury_id), \
                   projection_state = CASE WHEN orb_preparation.projection_state IN ('APPLIED', 'QUARANTINED', 'FAILED') THEN orb_preparation.projection_state ELSE EXCLUDED.projection_state END, \
                   verified_observation_id = COALESCE(orb_preparation.verified_observation_id, EXCLUDED.verified_observation_id), \
                   quarantine_reason = COALESCE(orb_preparation.quarantine_reason, EXCLUDED.quarantine_reason) \
                 WHERE orb_preparation.org_id = EXCLUDED.org_id \
                   AND orb_preparation.projection_state NOT IN ('APPLIED', 'QUARANTINED')",
            )
            .bind(&prep.id)
            .bind(&prep.org_id)
            .bind(&prep.subject_id)
            .bind(treasury_id_opt)
            .bind(&phase)
            .bind(&prep.signer)
            .bind(&network)
            .bind(&prep.nonce)
            .bind(&digest_bytes)
            .bind(&unsigned_bytes)
            .bind(&prep.expires_at)
            .bind(&prep.tx_hash)
            .bind(prep.closed)
            .bind(action_kind)
            .bind(&action_payload)
            .bind(&action_digest)
            .bind(&prep.projection_state)
            .bind(&prep.verified_observation_id)
            .bind(&prep.quarantine_reason)
            .bind(&prep.reserved_subject_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_preparation {}: {e}", prep.id))?;
        }

        for ch in &snap.link_challenges {
            let kind = enum_to_db_str(&ch.kind)?;
            let format = match ch.kind {
                ProofKind::Sep10 => "SEP10_XDR",
                ProofKind::Siwe => "SIWE_MESSAGE",
            };
            let digest_bytes =
                sha256(format!("{}:{}:{}", ch.id, ch.wallet, ch.payload_b64).as_bytes()).to_vec();
            let expires_at = format_utc_rfc3339(ch.expires_at);
            let payload_opt = if ch.payload_b64.is_empty() {
                None
            } else {
                Some(ch.payload_b64.as_str())
            };
            let domain_opt = if ch.expected_domain.is_empty() {
                None
            } else {
                Some(ch.expected_domain.as_str())
            };
            let uri_opt = if ch.expected_uri.is_empty() {
                None
            } else {
                Some(ch.expected_uri.as_str())
            };
            let nonce_opt = if ch.nonce.is_empty() {
                None
            } else {
                Some(ch.nonce.as_str())
            };
            sqlx::query(
                "INSERT INTO orb_challenge \
                   (id, org_id, wallet, kind, digest, expires_at, used, purpose, format, payload_b64, expected_domain, expected_uri, nonce) \
                 VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::timestamptz, $7, 'LINK_ACCOUNT', $8, $9, $10, $11, $12) \
                 ON CONFLICT (id) DO UPDATE SET used = EXCLUDED.used",
            )
            .bind(&ch.id)
            .bind(&ch.org_id)
            .bind(&ch.wallet)
            .bind(&kind)
            .bind(&digest_bytes)
            .bind(&expires_at)
            .bind(ch.used)
            .bind(format)
            .bind(payload_opt)
            .bind(domain_opt)
            .bind(uri_opt)
            .bind(nonce_opt)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_challenge {}: {e}", ch.id))?;
        }

        for (out_org, topic, subject_id) in &snap.outbox_subjects {
            if out_org != org_id {
                continue;
            }
            let dedup_raw = sha256(format!("outbox:{org_id}:{topic}:{subject_id}").as_bytes());
            let dedup = hex_prefixed(&dedup_raw);
            let job_id = format_uuid_v4(&dedup_raw[..16]);
            sqlx::query(
                "INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) \
                 VALUES ($1::uuid, $2::uuid, $3, $4, $5::uuid, now(), now(), 0, 'PENDING') \
                 ON CONFLICT (org_id, dedup) DO NOTHING",
            )
            .bind(&job_id)
            .bind(org_id)
            .bind(topic)
            .bind(&dedup)
            .bind(subject_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("insert orb_outbox_job {subject_id}: {e}"))?;
        }

        for inv in &snap.invitations {
            let role = enum_to_db_str(&inv.role)?;
            sqlx::query(
                "INSERT INTO orb_invitation (id, org_id, wallet, role, token_hash, created_by_user_id, expires_at, used_at, revoked_at, created_at) \
                 VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::uuid, $7::timestamptz, $8::timestamptz, $9::timestamptz, $10::timestamptz) \
                 ON CONFLICT (id) DO UPDATE SET used_at = EXCLUDED.used_at, revoked_at = EXCLUDED.revoked_at",
            )
            .bind(&inv.id)
            .bind(&inv.org_id)
            .bind(&inv.wallet)
            .bind(&role)
            .bind(&inv.token_hash)
            .bind(&inv.created_by_user_id)
            .bind(&inv.expires_at)
            .bind(&inv.used_at)
            .bind(&inv.revoked_at)
            .bind(&inv.created_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_invitation {}: {e}", inv.id))?;
        }

        for lease in &snap.broadcast_leases {
            let network = enum_to_db_str(&lease.network)?;
            sqlx::query(
                "INSERT INTO orb_broadcast_lease (id, org_id, preparation_id, signer_user_id, network, tx_hash, signed_xdr_sha256, state, leased_at, lease_expires_at, rpc_status, rpc_error_code, updated_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7, $8, $9::timestamptz, $10::timestamptz, $11, $12, $13::timestamptz) \
                 ON CONFLICT (org_id, preparation_id) DO NOTHING",
            )
            .bind(&lease.id)
            .bind(&lease.org_id)
            .bind(&lease.preparation_id)
            .bind(&lease.signer_user_id)
            .bind(&network)
            .bind(&lease.tx_hash)
            .bind(&lease.signed_xdr_sha256)
            .bind(&lease.state)
            .bind(&lease.leased_at)
            .bind(&lease.lease_expires_at)
            .bind(&lease.rpc_status)
            .bind(&lease.rpc_error_code)
            .bind(&lease.updated_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_broadcast_lease {}: {e}", lease.preparation_id))?;
        }

        let pg_has_unseen_applied: bool = sqlx::query_scalar(
            "SELECT EXISTS ( \
               SELECT 1 FROM orb_preparation \
               WHERE org_id = $1::uuid \
                 AND projection_state = 'APPLIED' \
                 AND NOT (id = ANY($2::text[]::uuid[])) \
             )",
        )
        .bind(org_id)
        .bind(&known_applied_prep_ids)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| format!("check unseen applied preps: {e}"))?;

        tx.commit()
            .await
            .map_err(|e| format!("commit sync tx: {e}"))?;
        if pg_has_unseen_applied {
            crate::treasury::invalidate_org_refresh_cache(org_id);
        }
        Ok(rechained)
    }

    async fn load_org_projection_tx(
        tx: &mut Transaction<'_, Postgres>,
        org_id: &str,
        loaded: &mut BackendStore,
    ) -> Result<usize, String> {
        let mut count = 0usize;
        let finalized_prep_roles = fetch_finalized_create_treasury_roles_tx(tx, org_id).await?;

        let treasuries = sqlx::query(
            "SELECT id::text, org_id::text, name, contract, epoch, paused, \
             to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, row_no \
             FROM orb_treasury WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_treasury: {e}"))?;
        for r in treasuries {
            let row_no_u = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no_u);
            let id: String = r.get("id");
            let (admins, operators) =
                resolve_treasury_roles(org_id, &id, &finalized_prep_roles, loaded.users.values());
            loaded.treasuries.insert(
                id.clone(),
                TreasuryRow {
                    row_no: row_no_u,
                    treasury: Treasury {
                        id,
                        org_id: r.get("org_id"),
                        name: r.get("name"),
                        contract: r.get("contract"),
                        epoch: r.get("epoch"),
                        paused: r.get("paused"),
                        created_at: r.get("created_at"),
                    },
                    admins,
                    operators,
                    spend_suppressed: false,
                    lifetime_dispatched_by_asset: BTreeMap::new(),
                    daily_used_by_asset_day: BTreeMap::new(),
                },
            );
            count += 1;
        }

        let accounts = sqlx::query(
            "SELECT id::text, org_id::text, treasury_id::text, network, address, \
             to_char(verified_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS verified_at, enabled, row_no, linked_by::text \
             FROM orb_account_binding WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_account_binding: {e}"))?;
        for r in accounts {
            let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no);
            let id: String = r.get("id");
            let network: NetworkId = enum_from_db_str(r.get::<&str, _>("network"))?;
            loaded.accounts.insert(
                id.clone(),
                AccountRow {
                    row_no,
                    binding: AccountBinding {
                        id,
                        org_id: r.get("org_id"),
                        treasury_id: r.get("treasury_id"),
                        network,
                        address: r.get("address"),
                        verified_at: r.get("verified_at"),
                        enabled: r.get("enabled"),
                    },
                    linked_by: r.get("linked_by"),
                },
            );
            count += 1;
        }

        // The table is append-only and grows every indexer cycle; the map keeps only the newest row per key.
        let balances = sqlx::query(
            "SELECT DISTINCT ON (account_id, asset) id::text, org_id::text, treasury_id::text, account_id::text, asset, height::text, block_hash, observed::text, \
             to_char(observed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS observed_at, row_no \
             FROM orb_balance_observation WHERE org_id = $1::uuid ORDER BY account_id, asset, row_no DESC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_balance_observation: {e}"))?;
        for r in balances {
            let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no);
            let obs = BalanceObservation {
                id: r.get("id"),
                org_id: r.get("org_id"),
                treasury_id: r.get("treasury_id"),
                account_id: r.get("account_id"),
                asset: r.get("asset"),
                height: r.get("height"),
                block_hash: r.get("block_hash"),
                observed: r.get("observed"),
                observed_at: r.get("observed_at"),
            };
            loaded.balances.insert(
                (
                    obs.org_id.clone(),
                    obs.account_id.clone(),
                    obs.asset.clone(),
                ),
                BalanceObsRow { row_no, obs },
            );
            count += 1;
        }

        let policies = sqlx::query(
            "SELECT id::text, org_id::text, treasury_id::text, version, rules::text AS rules_json, digest, state, row_no \
             FROM orb_policy_version WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_policy_version: {e}"))?;
        for r in policies {
            let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no);
            let id: String = r.get("id");
            let rules: Rules = serde_json::from_str(r.get::<&str, _>("rules_json"))
                .map_err(|e| format!("decode rules json: {e}"))?;
            let state: PolicyState = enum_from_db_str(r.get::<&str, _>("state"))?;
            loaded.policies.insert(
                id.clone(),
                PolicyRow {
                    row_no,
                    policy: PolicyVersion {
                        id,
                        org_id: r.get("org_id"),
                        treasury_id: r.get("treasury_id"),
                        version: u32::try_from(r.get::<i32, _>("version")).unwrap_or(1),
                        rules,
                        digest: r.get("digest"),
                        state,
                    },
                    revision: 1,
                },
            );
            count += 1;
        }

        let delegations = sqlx::query(
            "SELECT id::text, org_id::text, treasury_id::text, user_id::text, route, asset, cap::text, \
             to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, revoked, grant_id, row_no \
             FROM orb_delegation WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_delegation: {e}"))?;
        for r in delegations {
            let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no);
            let id: String = r.get("id");
            let route: RouteId = enum_from_db_str(r.get::<&str, _>("route"))?;
            let d = Delegation {
                id: id.clone(),
                org_id: r.get("org_id"),
                treasury_id: r.get("treasury_id"),
                user_id: r.get("user_id"),
                route,
                asset: r.get("asset"),
                cap: r.get("cap"),
                expires_at: r.get("expires_at"),
                revoked: r.get("revoked"),
            };
            loaded.delegations.insert(
                id.clone(),
                DelegationRow {
                    row_no,
                    delegation: d,
                    // No stored grant: matches no bound intent.
                    grant_id: r.get::<Option<String>, _>("grant_id").unwrap_or_default(),
                },
            );
            count += 1;
        }

        let quotes = sqlx::query(
            "SELECT id::text, org_id::text, treasury_id::text, account_id::text, route, asset, gross::text, beneficiary, action, destination_asset, fee::text, fee_cap::text, native_asset, native_cap::text, minimum::text, \
             to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, snapshot, row_no \
             FROM orb_quote WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_quote: {e}"))?;
        for r in quotes {
            let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no);
            let id: String = r.get("id");
            let route: RouteId = enum_from_db_str(r.get::<&str, _>("route"))?;
            let action: Action = enum_from_db_str(r.get::<&str, _>("action"))?;
            let account_id: String = r.get("account_id");
            let account_network = loaded
                .accounts
                .get(&account_id)
                .map(|a| a.binding.network.clone())
                .unwrap_or(NetworkId::StellarTestnet);
            let q = Quote {
                capacity: None,
                id: id.clone(),
                org_id: r.get("org_id"),
                treasury_id: r.get("treasury_id"),
                account_id,
                route,
                asset: r.get("asset"),
                gross: r.get("gross"),
                beneficiary: r.get("beneficiary"),
                action,
                destination_asset: r.get("destination_asset"),
                fee: r.get("fee"),
                fee_cap: r.get("fee_cap"),
                native_asset: r.get("native_asset"),
                native_cap: r.get("native_cap"),
                minimum: r.get("minimum"),
                expires_at: r.get("expires_at"),
                snapshot: r.get("snapshot"),
            };
            loaded.quotes.insert(
                id.clone(),
                QuoteRow {
                    row_no,
                    quote_hash: crate::intents::compute_quote_hash(&q),
                    quote: q,
                    account_network,
                },
            );
            count += 1;
        }

        let intents = sqlx::query(
            "SELECT id::text, org_id::text, treasury_id::text, quote_id::text, policy_id::text, proposer_id::text, nonce, digest, \
             to_char(deadline AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS deadline, status, revision, bound, assisted_funding, proposer_auth, row_no \
             FROM orb_intent WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_intent: {e}"))?;
        for r in intents {
            let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no);
            let id: String = r.get("id");
            let status: Status = enum_from_db_str(r.get::<&str, _>("status"))?;
            let intent = Intent {
                id: id.clone(),
                org_id: r.get("org_id"),
                treasury_id: r.get("treasury_id"),
                quote_id: r.get("quote_id"),
                policy_id: r.get("policy_id"),
                proposer_id: r.get("proposer_id"),
                nonce: r.get("nonce"),
                digest: r.get("digest"),
                deadline: r.get("deadline"),
                status,
                revision: u32::try_from(r.get::<i32, _>("revision")).unwrap_or(0),
            };
            // Only the stored binding that reproduces the approved digest carries authority.
            let bound = r
                .get::<Option<String>, _>("bound")
                .and_then(|j| serde_json::from_str::<BoundIntent>(&j).ok())
                .filter(|b| crate::intents::compute_intent_digest(b) == intent.digest)
                .unwrap_or_else(|| unbound_intent(&intent, loaded));
            loaded.intents.insert(
                id,
                IntentAggregate {
                    row_no,
                    intent,
                    bound,
                    // Unknown means not assisted: dispatch then needs a held reservation.
                    assisted_funding: r
                        .get::<Option<bool>, _>("assisted_funding")
                        .unwrap_or(false),
                    transitions: Vec::new(),
                    approvals: BTreeMap::new(),
                    reservation: None,
                    attempts: Vec::new(),
                    chain_txs: Vec::new(),
                    provider_message: None,
                    receipt: None,
                    dest_actions: Vec::new(),
                    recovery_claims: Vec::new(),
                    funded_at_secs: None,
                    action_failed: false,
                    last_action_attempt: 0,
                    // An unreadable value is no authorization: the proposer signs again.
                    proposer_auth: r
                        .get::<Option<String>, _>("proposer_auth")
                        .and_then(|j| serde_json::from_str(&j).ok()),
                },
            );
            count += 1;
        }

        let approvals = sqlx::query(
            "SELECT id::text, org_id::text, intent_id::text, user_id::text, digest, \
             to_char(expiry AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expiry, state \
             FROM orb_approval WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_approval: {e}"))?;
        for r in approvals {
            let intent_id: String = r.get("intent_id");
            let user_id: String = r.get("user_id");
            let state: ApprovalState = enum_from_db_str(r.get::<&str, _>("state"))?;
            if let Some(agg) = loaded.intents.get_mut(&intent_id) {
                agg.approvals.insert(
                    user_id.clone(),
                    Approval {
                        id: r.get("id"),
                        org_id: r.get("org_id"),
                        intent_id,
                        user_id,
                        digest: r.get("digest"),
                        expiry: r.get("expiry"),
                        state,
                    },
                );
            }
        }

        let reservations = sqlx::query(
            "SELECT id::text, org_id::text, intent_id::text, gross::text, asset, \
             to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, state \
             FROM orb_reservation WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_reservation: {e}"))?;
        for r in reservations {
            let intent_id: String = r.get("intent_id");
            let state: ReservationState = enum_from_db_str(r.get::<&str, _>("state"))?;
            if let Some(agg) = loaded.intents.get_mut(&intent_id) {
                agg.reservation = Some(Reservation {
                    id: r.get("id"),
                    org_id: r.get("org_id"),
                    intent_id,
                    gross: r.get("gross"),
                    asset: r.get("asset"),
                    expires_at: r.get("expires_at"),
                    state,
                });
            }
        }

        let transitions = sqlx::query(
            "SELECT id::text, org_id::text, subject_id::text, machine, prior, next, actor, type, revision, evidence_id, attempt, \
             to_char(effective_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS effective_at, \
             to_char(observed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS observed_at \
             FROM orb_transition WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_transition: {e}"))?;
        for r in transitions {
            let subject_id: String = r.get("subject_id");
            let machine: Machine = enum_from_db_str(r.get::<&str, _>("machine"))?;
            if let Some(agg) = loaded.intents.get_mut(&subject_id) {
                agg.transitions.push(Transition {
                    id: r.get("id"),
                    org_id: r.get("org_id"),
                    subject_id,
                    machine,
                    prior: r.get("prior"),
                    next: r.get("next"),
                    actor: r.get("actor"),
                    r#type: r.get("type"),
                    revision: u32::try_from(r.get::<i32, _>("revision")).unwrap_or(0),
                    evidence_id: r.get("evidence_id"),
                    attempt: u32::try_from(r.get::<i32, _>("attempt")).unwrap_or(0),
                    effective_at: r.get("effective_at"),
                    observed_at: r.get("observed_at"),
                });
            }
        }

        let attempts = sqlx::query(
            "SELECT id::text, org_id::text, intent_id::text, phase, sequence, signer, network, unsigned_hash, \
             to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, state \
             FROM orb_execution_attempt WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_execution_attempt: {e}"))?;
        for r in attempts {
            let intent_id: String = r.get("intent_id");
            let phase: Phase = enum_from_db_str(r.get::<&str, _>("phase"))?;
            let network: NetworkId = enum_from_db_str(r.get::<&str, _>("network"))?;
            let state: AttemptState = enum_from_db_str(r.get::<&str, _>("state"))?;
            if let Some(agg) = loaded.intents.get_mut(&intent_id) {
                agg.attempts.push(ExecutionAttempt {
                    id: r.get("id"),
                    org_id: r.get("org_id"),
                    intent_id,
                    phase,
                    sequence: u32::try_from(r.get::<i32, _>("sequence")).unwrap_or(0),
                    signer: r.get("signer"),
                    network,
                    unsigned_hash: r.get("unsigned_hash"),
                    expires_at: r.get("expires_at"),
                    state,
                });
            }
        }

        let mut chain_txs_by_id: BTreeMap<String, ChainTransaction> = BTreeMap::new();
        let chain_tx_rows = sqlx::query(
            "SELECT id::text, org_id::text, network, tx_hash, height::text, block_hash, result, fee_asset, fee::text, \
             to_char(observed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS observed_at \
             FROM orb_chain_transaction WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_chain_transaction: {e}"))?;
        for r in chain_tx_rows {
            let id: String = r.get("id");
            let network: NetworkId = enum_from_db_str(r.get::<&str, _>("network"))?;
            let result: Outcome = enum_from_db_str(r.get::<&str, _>("result"))?;
            chain_txs_by_id.insert(
                id.clone(),
                ChainTransaction {
                    id,
                    org_id: r.get("org_id"),
                    network,
                    tx_hash: r.get("tx_hash"),
                    height: r.get("height"),
                    block_hash: r.get("block_hash"),
                    result,
                    fee_asset: r.get("fee_asset"),
                    fee: r.get("fee"),
                    observed_at: r.get("observed_at"),
                },
            );
        }

        let mut receipt_to_intent: BTreeMap<String, String> = BTreeMap::new();
        let mut intent_tx_ids: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        let msg_rows = sqlx::query(
            "SELECT id::text, org_id::text, intent_id::text, route, source_tx_id::text, message_key, payload_hash, outcome \
             FROM orb_provider_message WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_provider_message: {e}"))?;
        for r in msg_rows {
            let intent_id: String = r.get("intent_id");
            let source_tx_id: String = r.get("source_tx_id");
            let route: RouteId = enum_from_db_str(r.get::<&str, _>("route"))?;
            let outcome: Outcome = enum_from_db_str(r.get::<&str, _>("outcome"))?;
            intent_tx_ids
                .entry(intent_id.clone())
                .or_default()
                .insert(source_tx_id.clone());
            if let Some(agg) = loaded.intents.get_mut(&intent_id) {
                agg.provider_message = Some(ProviderMessage {
                    id: r.get("id"),
                    org_id: r.get("org_id"),
                    intent_id,
                    route,
                    source_tx_id,
                    message_key: r.get("message_key"),
                    payload_hash: r.get("payload_hash"),
                    outcome,
                });
            }
        }

        let receipt_rows = sqlx::query(
            "SELECT id::text, org_id::text, intent_id::text, message_id::text, tx_id::text, asset, actual::text, fee::text, beneficiary, \
             to_char(observed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS observed_at \
             FROM orb_receipt WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_receipt: {e}"))?;
        for r in receipt_rows {
            let id: String = r.get("id");
            let intent_id: String = r.get("intent_id");
            let tx_id: String = r.get("tx_id");
            receipt_to_intent.insert(id.clone(), intent_id.clone());
            intent_tx_ids
                .entry(intent_id.clone())
                .or_default()
                .insert(tx_id.clone());
            let observed_at: String = r.get("observed_at");
            let funded_ts = parse_rfc3339_utc_seconds(&observed_at).ok();
            if let Some(agg) = loaded.intents.get_mut(&intent_id) {
                agg.funded_at_secs = funded_ts;
                agg.receipt = Some(Receipt {
                    id,
                    org_id: r.get("org_id"),
                    intent_id,
                    message_id: r.get("message_id"),
                    tx_id,
                    asset: r.get("asset"),
                    actual: r.get("actual"),
                    fee: r.get("fee"),
                    beneficiary: r.get("beneficiary"),
                    observed_at,
                });
            }
        }

        let action_rows = sqlx::query(
            "SELECT id::text, org_id::text, receipt_id::text, sequence, action, result, tx_id::text \
             FROM orb_destination_action WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_destination_action: {e}"))?;
        for r in action_rows {
            let receipt_id: String = r.get("receipt_id");
            let tx_id: String = r.get("tx_id");
            let action: Action = enum_from_db_str(r.get::<&str, _>("action"))?;
            let result: Outcome = enum_from_db_str(r.get::<&str, _>("result"))?;
            if let Some(intent_id) = receipt_to_intent.get(&receipt_id).cloned() {
                intent_tx_ids
                    .entry(intent_id.clone())
                    .or_default()
                    .insert(tx_id.clone());
                if let Some(agg) = loaded.intents.get_mut(&intent_id) {
                    if result == Outcome::Failed {
                        agg.action_failed = true;
                    }
                    agg.dest_actions.push(DestinationAction {
                        id: r.get("id"),
                        org_id: r.get("org_id"),
                        receipt_id,
                        sequence: u32::try_from(r.get::<i32, _>("sequence")).unwrap_or(0),
                        action,
                        result,
                        tx_id,
                    });
                }
            }
        }

        let claim_rows = sqlx::query(
            "SELECT id::text, org_id::text, receipt_id::text, beneficiary, asset, funded::text, remaining::text, state \
             FROM orb_recovery_claim WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_recovery_claim: {e}"))?;
        for r in claim_rows {
            let receipt_id: String = r.get("receipt_id");
            let state: ClaimState = enum_from_db_str(r.get::<&str, _>("state"))?;
            if let Some(intent_id) = receipt_to_intent.get(&receipt_id) {
                if let Some(agg) = loaded.intents.get_mut(intent_id) {
                    agg.recovery_claims.push(RecoveryClaim {
                        id: r.get("id"),
                        org_id: r.get("org_id"),
                        receipt_id,
                        beneficiary: r.get("beneficiary"),
                        asset: r.get("asset"),
                        funded: r.get("funded"),
                        remaining: r.get("remaining"),
                        state,
                    });
                }
            }
        }

        for (intent_id, tx_ids) in intent_tx_ids {
            if let Some(agg) = loaded.intents.get_mut(&intent_id) {
                for tx_id in tx_ids {
                    if let Some(ct) = chain_txs_by_id.get(&tx_id) {
                        agg.chain_txs.push(ct.clone());
                    }
                }
            }
        }

        let proposal_rows = sqlx::query(
            "SELECT id::text, org_id::text, treasury_id::text, delegation_id::text, quote_id::text, reason, snapshot, target::text, \
             to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, row_no \
             FROM orb_agent_proposal WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_agent_proposal: {e}"))?;
        for r in proposal_rows {
            let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no);
            let quote_id: String = r.get("quote_id");
            let (route, asset, gross) = loaded
                .quotes
                .get(&quote_id)
                .map(|q| (q.quote.route.clone(), q.quote.asset.clone(), q.quote.gross.clone()))
                .unwrap_or((
                    RouteId::CctpStellarSepoliaUsdcV1,
                    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                    "0".to_owned(),
                ));
            loaded.proposals.push(ProposalRow {
                row_no,
                proposal: AgentProposal {
                    id: r.get("id"),
                    org_id: r.get("org_id"),
                    treasury_id: r.get("treasury_id"),
                    delegation_id: r.get("delegation_id"),
                    quote_id,
                    reason: r.get("reason"),
                    snapshot: r.get("snapshot"),
                    target: r.get("target"),
                    created_at: r.get("created_at"),
                },
                route,
                asset,
                gross,
            });
            count += 1;
        }

        let prep_rows = sqlx::query(
            "SELECT id::text, org_id::text, subject_id::text, treasury_id::text, phase, signer, network, nonce, digest, unsigned_bytes, \
             to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, tx_hash, closed, \
             action_kind, action_payload, projection_state, verified_observation_id::text, quarantine_reason, reserved_subject_id::text \
             FROM orb_preparation WHERE org_id = $1::uuid ORDER BY updated_at ASC, id ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_preparation: {e}"))?;
        for r in prep_rows {
            let id: String = r.get("id");
            let subject_id: String = r.get("subject_id");
            let db_treasury_id: Option<String> = r.get("treasury_id");
            let phase: Phase = enum_from_db_str(r.get::<&str, _>("phase"))?;
            let signer: String = r.get("signer");
            let network: NetworkId = enum_from_db_str(r.get::<&str, _>("network"))?;
            let nonce: String = r.get("nonce");
            let digest_bytes: Vec<u8> = r.get("digest");
            let digest = bytes_to_hex32_or_utf8(&digest_bytes);
            let unsigned_raw: Vec<u8> = r.get("unsigned_bytes");
            let unsigned_b64 = String::from_utf8_lossy(&unsigned_raw).into_owned();
            let expires_at: String = r.get("expires_at");
            let expires_at_secs = parse_rfc3339_utc_seconds(&expires_at).unwrap_or(0);
            let tx_hash: Option<String> = r.get("tx_hash");
            let closed: bool = r.get("closed");
            let action_kind: String = r.get("action_kind");
            let action_payload: Option<serde_json::Value> = r.get("action_payload");
            let mut projection_state: String = r.get("projection_state");
            let verified_observation_id: Option<String> = r.get("verified_observation_id");
            let mut quarantine_reason: Option<String> = r.get("quarantine_reason");
            let reserved_subject_id: Option<String> = r.get("reserved_subject_id");

            let action = if action_kind == "LEGACY_QUARANTINED" {
                projection_state = "QUARANTINED".to_owned();
                quarantine_reason.get_or_insert_with(|| "legacy_quarantined".to_owned());
                GovernanceAction::LegacyQuarantined {
                    reason: quarantine_reason.clone().unwrap_or_default(),
                }
            } else if let Some(val) = action_payload {
                match serde_json::from_value::<GovernanceAction>(val) {
                    Ok(act) if act.action_kind() == action_kind => act,
                    _ => {
                        projection_state = "QUARANTINED".to_owned();
                        let reason = format!("invalid_or_mismatched_action_payload:{action_kind}");
                        quarantine_reason = Some(reason.clone());
                        GovernanceAction::LegacyQuarantined { reason }
                    }
                }
            } else {
                projection_state = "QUARANTINED".to_owned();
                let reason = format!("missing_action_payload:{action_kind}");
                quarantine_reason = Some(reason.clone());
                GovernanceAction::LegacyQuarantined { reason }
            };

            let treasury_id = db_treasury_id
                .or_else(|| reserved_subject_id.clone())
                .unwrap_or_else(|| subject_id.clone());

            if !closed {
                loaded.active_nonces.insert((
                    network_str(&network).to_owned(),
                    signer.clone(),
                    nonce.clone(),
                ));
            }

            loaded.preparations.insert(
                id.clone(),
                PreparationRecord {
                    id,
                    org_id: r.get("org_id"),
                    subject_id,
                    treasury_id,
                    phase,
                    signer,
                    network,
                    nonce,
                    digest,
                    unsigned_b64,
                    expires_at,
                    expires_at_secs,
                    tx_hash,
                    closed,
                    projection_state,
                    verified_observation_id,
                    quarantine_reason,
                    reserved_subject_id,
                    action,
                },
            );
            count += 1;
        }

        let challenge_rows = sqlx::query(
            "SELECT id::text, org_id::text, wallet, kind, \
             to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, used, \
             COALESCE(payload_b64, ''), COALESCE(expected_domain, ''), COALESCE(expected_uri, ''), COALESCE(nonce, ''), \
             COALESCE(treasury_id::text, '') \
             FROM orb_challenge WHERE org_id = $1::uuid AND purpose = 'LINK_ACCOUNT'",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_challenge: {e}"))?;
        for r in challenge_rows {
            let id: String = r.get("id");
            let ch_org_id: String = r.get("org_id");
            let kind: ProofKind = enum_from_db_str(r.get::<&str, _>("kind"))?;
            let exp_s: String = r.get("expires_at");
            let expires_at = parse_rfc3339_utc_seconds(&exp_s).unwrap_or(0);
            let nonce: String = r.get(9);
            let tr_id: String = r.get(10);
            let request_id = if kind == ProofKind::Siwe && !nonce.is_empty() {
                let scope = if tr_id.is_empty() {
                    ch_org_id.as_str()
                } else {
                    tr_id.as_str()
                };
                format!("LINK_ACCOUNT:{ch_org_id}:{scope}")
            } else {
                String::new()
            };
            loaded.link_challenges.insert(
                id.clone(),
                IssuedLinkChallenge {
                    id,
                    org_id: ch_org_id,
                    wallet: r.get("wallet"),
                    kind,
                    payload_b64: r.get(6),
                    expires_at,
                    used: r.get("used"),
                    expected_domain: r.get(7),
                    expected_uri: r.get(8),
                    nonce,
                    request_id,
                    server_pubkey: None,
                },
            );
        }

        let inv_rows = sqlx::query(
            "SELECT id::text, org_id::text, wallet, role, token_hash, created_by_user_id::text, \
             to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, \
             to_char(used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS used_at, \
             to_char(revoked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS revoked_at, \
             to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at \
             FROM orb_invitation WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_invitation: {e}"))?;
        for r in inv_rows {
            let id: String = r.get("id");
            let role: Role = enum_from_db_str(r.get::<&str, _>("role"))?;
            let expires_at: String = r.get("expires_at");
            let expires_at_secs = parse_rfc3339_utc_seconds(&expires_at).unwrap_or(0);
            loaded.invitations.insert(
                id.clone(),
                crate::treasury::InvitationRecord {
                    id,
                    org_id: r.get("org_id"),
                    wallet: r.get("wallet"),
                    role,
                    token_hash: r.get("token_hash"),
                    created_by_user_id: r.get("created_by_user_id"),
                    expires_at,
                    expires_at_secs,
                    used_at: r.get("used_at"),
                    revoked_at: r.get("revoked_at"),
                    created_at: r.get("created_at"),
                },
            );
            count += 1;
        }

        let lease_rows = sqlx::query(
            "SELECT id::text, org_id::text, preparation_id::text, signer_user_id::text, network, tx_hash, signed_xdr_sha256, state, \
             to_char(leased_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS leased_at, \
             to_char(lease_expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS lease_expires_at, \
             rpc_status, rpc_error_code, \
             to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at \
             FROM orb_broadcast_lease WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_broadcast_lease: {e}"))?;
        for r in lease_rows {
            let prep_id: String = r.get("preparation_id");
            let network: NetworkId = enum_from_db_str(r.get::<&str, _>("network"))?;
            loaded.broadcast_leases.insert(
                prep_id.clone(),
                crate::treasury::BroadcastLeaseRecord {
                    id: r.get("id"),
                    org_id: r.get("org_id"),
                    preparation_id: prep_id,
                    signer_user_id: r.get("signer_user_id"),
                    network,
                    tx_hash: r.get("tx_hash"),
                    signed_xdr_sha256: r.get("signed_xdr_sha256"),
                    state: r.get("state"),
                    leased_at: r.get("leased_at"),
                    lease_expires_at: r.get("lease_expires_at"),
                    rpc_status: r.get("rpc_status"),
                    rpc_error_code: r.get("rpc_error_code"),
                    updated_at: r.get("updated_at"),
                },
            );
            count += 1;
        }

        let ledger_rows = sqlx::query(
            "SELECT id::text, org_id::text, treasury_id::text, asset, debit, credit, amount::text, evidence_id, posting_key, \
             to_char(occurred_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS occurred_at, row_no \
             FROM orb_ledger_entry WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_ledger_entry: {e}"))?;
        for r in ledger_rows {
            let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no);
            let debit: Bucket = enum_from_db_str(r.get::<&str, _>("debit"))?;
            let credit: Bucket = enum_from_db_str(r.get::<&str, _>("credit"))?;
            let org: String = r.get("org_id");
            let pkey: String = r.get("posting_key");
            loaded
                .ledger_posting_keys
                .insert((org.clone(), pkey.clone()));
            loaded.ledger.push(LedgerRow {
                row_no,
                entry: LedgerEntry {
                    id: r.get("id"),
                    org_id: org,
                    treasury_id: r.get("treasury_id"),
                    asset: r.get("asset"),
                    debit,
                    credit,
                    amount: r.get("amount"),
                    evidence_id: r.get("evidence_id"),
                    posting_key: pkey,
                    occurred_at: r.get("occurred_at"),
                },
            });
            count += 1;
        }

        let audit_rows = sqlx::query(
            "SELECT id::text, org_id::text, treasury_id::text, actor, kind, evidence_id, previous, digest, trace_id::text, \
             to_char(occurred_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS occurred_at, row_no \
             FROM orb_audit_event WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| format!("hydrate orb_audit_event: {e}"))?;
        for r in audit_rows {
            let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
            loaded.next_row_no = loaded.next_row_no.max(row_no);
            let org: String = r.get("org_id");
            let tid: String = r.get("treasury_id");
            let digest: String = r.get("digest");
            loaded
                .audit_heads
                .insert((org.clone(), tid.clone()), digest.clone());
            loaded.audit.push(AuditRow {
                row_no,
                event: AuditEvent {
                    id: r.get("id"),
                    org_id: org,
                    treasury_id: tid,
                    actor: r.get("actor"),
                    kind: r.get("kind"),
                    evidence_id: r.get("evidence_id"),
                    previous: r.get("previous"),
                    digest,
                    trace_id: r.get("trace_id"),
                    occurred_at: r.get("occurred_at"),
                },
            });
            count += 1;
        }

        Self::recompute_org_usage(loaded, org_id);
        Ok(count)
    }

    fn recompute_org_usage(loaded: &mut BackendStore, org_id: &str) {
        let usage_updates: Vec<(String, String, u64, u128)> = loaded
            .intents
            .values()
            .filter(|agg| agg.intent.org_id == org_id)
            .filter_map(|agg| {
                let dispatched_tr = agg
                    .transitions
                    .iter()
                    .find(|t| t.machine == Machine::Proposal && t.next == "DISPATCHED")?;
                let q_row = loaded.quotes.get(&agg.intent.quote_id)?;
                let gross = parse_canonical_amount(&q_row.quote.gross).ok()?;
                let obs_secs = parse_rfc3339_utc_seconds(&dispatched_tr.observed_at).unwrap_or(0);
                Some((
                    agg.intent.treasury_id.clone(),
                    q_row.quote.asset.clone(),
                    obs_secs / SECONDS_PER_DAY,
                    gross,
                ))
            })
            .collect();
        for tr in loaded
            .treasuries
            .values_mut()
            .filter(|t| t.treasury.org_id == org_id)
        {
            tr.lifetime_dispatched_by_asset.clear();
            tr.daily_used_by_asset_day.clear();
        }
        for (tid, asset, day, gross) in usage_updates {
            if let Some(tr) = loaded.treasuries.get_mut(&tid) {
                let cur = tr
                    .lifetime_dispatched_by_asset
                    .get(&asset)
                    .copied()
                    .unwrap_or(0);
                tr.lifetime_dispatched_by_asset
                    .insert(asset.clone(), cur.saturating_add(gross));
                let dcur = tr
                    .daily_used_by_asset_day
                    .get(&(asset.clone(), day))
                    .copied()
                    .unwrap_or(0);
                tr.daily_used_by_asset_day
                    .insert((asset, day), dcur.saturating_add(gross));
            }
        }
        for agg in loaded
            .intents
            .values_mut()
            .filter(|a| a.intent.org_id == org_id)
        {
            agg.last_action_attempt = agg
                .attempts
                .iter()
                .filter(|a| matches!(a.phase, Phase::Retry | Phase::Deposit))
                .map(|a| a.sequence)
                .max()
                .unwrap_or(0);
        }
    }

    pub async fn refresh_org_projection(
        &self,
        auth: &crate::auth::AuthState,
        backend: &BackendState,
        org_id: &str,
    ) -> Result<usize, String> {
        let _guard = acquire_org_refresh_guard(org_id).await;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin refresh tx: {e}"))?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("set repeatable read refresh tx: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;

        let user_rows = sqlx::query(
            "SELECT id::text, org_id::text, wallet, role, enabled \
             FROM orb_user WHERE org_id = $1::uuid ORDER BY row_no ASC",
        )
        .bind(org_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("refresh orb_user: {e}"))?;

        let mut org_buf = BackendStore::default();
        for row in user_rows {
            let id: String = row.get("id");
            let role: Role = enum_from_db_str(row.get::<&str, _>("role"))?;
            org_buf.users.insert(
                id.clone(),
                User {
                    id,
                    org_id: row.get("org_id"),
                    wallet: row.get("wallet"),
                    role,
                    enabled: row.get("enabled"),
                },
            );
        }

        let merged = Self::load_org_projection_tx(&mut tx, org_id, &mut org_buf).await?;
        tx.commit()
            .await
            .map_err(|e| format!("commit refresh tx: {e}"))?;

        let seed_users: Vec<User> = org_buf.users.values().cloned().collect();
        let seed_tr: Vec<String> = org_buf.treasuries.keys().cloned().collect();
        let seed_acc: Vec<(String, String)> = org_buf
            .accounts
            .iter()
            .map(|(aid, r)| (r.binding.treasury_id.clone(), aid.clone()))
            .collect();
        let seed_pol: Vec<(String, String)> = org_buf
            .policies
            .iter()
            .map(|(pid, r)| (r.policy.treasury_id.clone(), pid.clone()))
            .collect();
        let seed_del: Vec<(String, String, String, bool)> = org_buf
            .delegations
            .iter()
            .map(|(did, r)| {
                (
                    r.delegation.treasury_id.clone(),
                    did.clone(),
                    r.delegation.user_id.clone(),
                    !r.delegation.revoked,
                )
            })
            .collect();
        let seed_int: Vec<(String, String)> = org_buf
            .intents
            .iter()
            .map(|(iid, agg)| (agg.intent.treasury_id.clone(), iid.clone()))
            .collect();
        let seed_prep: Vec<(String, String)> = org_buf
            .preparations
            .iter()
            .map(|(pid, p)| (p.treasury_id.clone(), pid.clone()))
            .collect();

        {
            let mut s = backend.store.write().expect("backend write lock");
            s.next_row_no = s.next_row_no.max(org_buf.next_row_no);
            for (uid, u) in org_buf.users {
                s.users.insert(uid, u);
            }
            for (tid, tr) in org_buf.treasuries {
                s.treasuries.insert(tid, tr);
            }
            for (aid, acc) in org_buf.accounts {
                s.accounts.insert(aid, acc);
            }
            for (k, bal) in org_buf.balances {
                s.balances.insert(k, bal);
            }
            for (pid, pol) in org_buf.policies {
                s.policies.insert(pid, pol);
            }
            for (did, del) in org_buf.delegations {
                s.delegations.insert(did, del);
            }
            for (qid, q) in org_buf.quotes {
                s.quotes.insert(qid, q);
            }
            for (iid, agg) in org_buf.intents {
                s.intents.insert(iid, agg);
            }
            for (inv_id, inv) in org_buf.invitations {
                s.invitations.insert(inv_id, inv);
            }
            for (ch_id, ch) in org_buf.link_challenges {
                let mut merged = ch;
                if let Some(existing) = s.link_challenges.get(&ch_id) {
                    if merged.server_pubkey.is_none() {
                        merged.server_pubkey = existing.server_pubkey;
                    }
                    if merged.request_id.is_empty() {
                        merged.request_id = existing.request_id.clone();
                    }
                }
                s.link_challenges.insert(ch_id, merged);
            }
            for (pid, prep) in org_buf.preparations {
                let keep_existing = s.preparations.get(&pid).is_some_and(|ex| {
                    (ex.projection_state == "APPLIED" || ex.projection_state == "QUARANTINED")
                        && prep.projection_state != "APPLIED"
                });
                if !keep_existing {
                    if prep.closed {
                        s.active_nonces.remove(&(
                            network_str(&prep.network).to_owned(),
                            prep.signer.clone(),
                            prep.nonce.clone(),
                        ));
                    }
                    s.preparations.insert(pid, prep);
                }
            }
            for (pid, lease) in org_buf.broadcast_leases {
                s.broadcast_leases.insert(pid, lease);
            }
            s.proposals.retain(|p| p.proposal.org_id != org_id);
            s.proposals.extend(org_buf.proposals);
            s.proposals.sort_by_key(|p| p.row_no);

            s.ledger_posting_keys.retain(|(oid, _)| oid != org_id);
            s.ledger_posting_keys.extend(org_buf.ledger_posting_keys);
            s.ledger.retain(|l| l.entry.org_id != org_id);
            s.ledger.extend(org_buf.ledger);
            s.ledger.sort_by_key(|l| l.row_no);

            s.audit_heads.retain(|(oid, _), _| oid != org_id);
            s.audit_heads.extend(org_buf.audit_heads);
            s.audit.retain(|a| a.event.org_id != org_id);
            s.audit.extend(org_buf.audit);
            s.audit.sort_by_key(|a| a.row_no);
        }

        for u in seed_users {
            auth.seed_user(u);
        }
        for tid in seed_tr {
            auth.seed_treasury(org_id, &tid);
        }
        for (tid, aid) in seed_acc {
            auth.seed_account(org_id, &tid, &aid);
        }
        for (tid, pid) in seed_pol {
            auth.seed_policy(org_id, &tid, &pid);
        }
        for (tid, did, uid, active) in seed_del {
            auth.seed_delegation(org_id, &tid, &did, &uid, active);
        }
        for (tid, iid) in seed_int {
            auth.seed_intent(org_id, &tid, &iid);
        }
        for (tid, pid) in seed_prep {
            auth.seed_preparation(org_id, &tid, &pid);
        }
        Ok(merged)
    }

    pub async fn hydrate_store(&self, backend: &BackendState) -> Result<usize, String> {
        let org_rows = sqlx::query(
            "SELECT id::text, name, to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at \
             FROM orb_organization WHERE id <> $1::uuid ORDER BY row_no ASC",
        )
        .bind(crate::auth::BOOTSTRAP_ORG_ID)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("hydrate orb_organization: {e}"))?;

        let user_rows = sqlx::query(
            "SELECT id::text, org_id::text, wallet, role, enabled FROM orb_user ORDER BY row_no ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("hydrate orb_user: {e}"))?;

        let mut loaded = BackendStore::default();
        for row in org_rows {
            let id: String = row.get("id");
            let name: String = row.get("name");
            let created_at: String = row.get("created_at");
            loaded.orgs.insert(
                id.clone(),
                Organization {
                    id,
                    name,
                    created_at,
                },
            );
        }

        for row in user_rows {
            let id: String = row.get("id");
            let org_id: String = row.get("org_id");
            let wallet: String = row.get("wallet");
            let role_s: String = row.get("role");
            let enabled: bool = row.get("enabled");
            let role: Role = enum_from_db_str(&role_s)?;
            loaded.users.insert(
                id.clone(),
                User {
                    id,
                    org_id,
                    wallet,
                    role,
                    enabled,
                },
            );
        }

        let org_ids: Vec<String> = loaded.orgs.keys().cloned().collect();
        for org_id in org_ids {
            let mut tx = self
                .pool
                .begin()
                .await
                .map_err(|e| format!("begin hydrate tx: {e}"))?;
            normalize_tx(&mut tx, &org_id).await?;
            let _ = Self::load_org_projection_tx(&mut tx, &org_id, &mut loaded).await?;
            tx.commit()
                .await
                .map_err(|e| format!("commit hydrate tx: {e}"))?;
        }

        // Reconstruct treasury dispatched usage and attempt sequences for cap enforcement parity
        let org_keys: Vec<String> = loaded.orgs.keys().cloned().collect();
        for org_id in org_keys {
            Self::recompute_org_usage(&mut loaded, &org_id);
        }

        let count = loaded.orgs.len();
        let mut guard = backend
            .store
            .write()
            .map_err(|_| "backend write lock poisoned".to_owned())?;
        *guard = loaded;
        Ok(count)
    }

    pub async fn verify_rls_isolation(&self, org_a: &str, org_b: &str) -> Result<bool, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin rls check tx: {e}"))?;
        normalize_tx(&mut tx, org_a).await?;
        let leaked_treasuries: i64 =
            sqlx::query_scalar("SELECT count(*) FROM orb_treasury WHERE org_id = $1::uuid")
                .bind(org_b)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| format!("rls treasury query: {e}"))?;
        let leaked_intents: i64 =
            sqlx::query_scalar("SELECT count(*) FROM orb_intent WHERE org_id = $1::uuid")
                .bind(org_b)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| format!("rls intent query: {e}"))?;
        let _proj_count: i64 = sqlx::query_scalar("SELECT count(*) FROM orb_balance_projection")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("rls balance_projection query: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit rls tx: {e}"))?;
        Ok(leaked_treasuries == 0 && leaked_intents == 0)
    }

    pub async fn get_preparation_pg(
        &self,
        org_id: &str,
        prep_id: &str,
        now_secs: u64,
    ) -> Result<Option<crate::prep_r3::PreparationDetail>, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin get_prep tx: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let row = sqlx::query(
            "SELECT p.id::text, p.org_id::text, COALESCE(p.treasury_id, p.reserved_subject_id, p.subject_id)::text AS treasury_id, \
                    p.subject_id::text, p.phase, p.network, p.signer, p.unsigned_bytes, p.digest, p.status AS prep_status, \
                    to_char(p.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, \
                    p.tx_hash, p.closed, l.state AS lease_state \
             FROM orb_preparation p \
             LEFT JOIN orb_broadcast_lease l ON l.org_id = p.org_id AND l.preparation_id = p.id \
             WHERE p.org_id = $1::uuid AND p.id = $2::uuid",
        )
        .bind(org_id)
        .bind(prep_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("query get_prep: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit get_prep: {e}"))?;
        let Some(r) = row else {
            return Ok(None);
        };
        let phase: Phase = enum_from_db_str(r.get::<&str, _>("phase"))?;
        let network: NetworkId = enum_from_db_str(r.get::<&str, _>("network"))?;
        let unsigned_raw: Vec<u8> = r.get("unsigned_bytes");
        let digest_raw: Vec<u8> = r.get("digest");
        let expires_at: String = r.get("expires_at");
        let expires_at_secs = parse_rfc3339_utc_seconds(&expires_at).unwrap_or(0);
        let closed: bool = r.get("closed");
        let tx_hash: Option<String> = r.get("tx_hash");
        let lease_state: Option<String> = r.get("lease_state");
        let prep_status: String = r.get("prep_status");
        let status = lease_state.unwrap_or_else(|| {
            if prep_status != "PREPARED" {
                prep_status
            } else if closed && tx_hash.is_some() {
                "SUBMITTED".to_owned()
            } else if now_secs > expires_at_secs {
                "EXPIRED".to_owned()
            } else {
                "PREPARED".to_owned()
            }
        });
        Ok(Some(crate::prep_r3::PreparationDetail {
            id: r.get("id"),
            org_id: r.get("org_id"),
            treasury_id: r.get("treasury_id"),
            subject_id: r.get("subject_id"),
            phase,
            network,
            signer: r.get("signer"),
            unsigned: String::from_utf8_lossy(&unsigned_raw).into_owned(),
            digest: bytes_to_hex32_or_utf8(&digest_raw),
            status,
            expires_at,
            tx_hash,
            closed,
        }))
    }

    pub async fn fetch_preparation_for_broadcast_pg(
        &self,
        org_id: &str,
        prep_id: &str,
    ) -> Result<Option<BroadcastClaimRow>, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin fetch_prep tx: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;
        let row = sqlx::query(
            "SELECT id::text, org_id::text, treasury_id::text, phase, network, signer, unsigned_bytes, \
                    to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, \
                    closed, status, tx_hash \
             FROM orb_preparation WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(prep_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("fetch_prep: {e}"))?;
        tx.commit()
            .await
            .map_err(|e| format!("commit fetch_prep: {e}"))?;
        let Some(r) = row else {
            return Ok(None);
        };
        let expires_at: String = r.get("expires_at");
        let unsigned_raw: Vec<u8> = r.get("unsigned_bytes");
        Ok(Some(BroadcastClaimRow {
            preparation_id: r.get("id"),
            org_id: r.get("org_id"),
            treasury_id: r.get("treasury_id"),
            phase: enum_from_db_str(r.get::<&str, _>("phase"))?,
            network: enum_from_db_str(r.get::<&str, _>("network"))?,
            signer: r.get("signer"),
            unsigned_b64: String::from_utf8_lossy(&unsigned_raw).into_owned(),
            expires_at_secs: parse_rfc3339_utc_seconds(&expires_at).unwrap_or(0),
            closed: r.get("closed"),
            status: r.get("status"),
            tx_hash: r.get("tx_hash"),
        }))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn claim_broadcast_lease_tx(
        &self,
        org_id: &str,
        prep_id: &str,
        signer_user_id: &str,
        signer_wallet: &str,
        network: &str,
        tx_hash_hex: &str,
        signed_xdr_sha256: &str,
        lease_id: &str,
        lease_secs: i64,
        job_id: &str,
        idem_id: &str,
        idem_key: &str,
        body_hash_hex: &str,
        now_secs: u64,
    ) -> Result<BroadcastClaimOutcome, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin claim lease tx: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;

        // Lock ordering: orb_preparation -> orb_idempotency -> orb_broadcast_lease (AUD-002).
        let prep_row = sqlx::query(
            "SELECT treasury_id::text, signer, network, closed, status, \
                    EXTRACT(EPOCH FROM expires_at)::bigint AS expires_epoch \
             FROM orb_preparation \
             WHERE org_id = $1::uuid AND id = $2::uuid \
             FOR UPDATE",
        )
        .bind(org_id)
        .bind(prep_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("lock orb_preparation: {e}"))?;
        let Some(pr) = prep_row else {
            let _ = tx.rollback().await;
            return Ok(BroadcastClaimOutcome::NotFound);
        };

        // Check idempotency BEFORE rejecting prep.closed or existing lease so same-key retries replay cleanly.
        let idem_row = sqlx::query(
            "SELECT body_hash, http_status, response_body_json \
             FROM orb_idempotency \
             WHERE org_id = $1::uuid AND user_id = $2::uuid AND operation = 'broadcastPreparation' AND key = $3::uuid \
             FOR UPDATE",
        )
        .bind(org_id)
        .bind(signer_user_id)
        .bind(idem_key)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("lookup orb_idempotency: {e}"))?;
        if let Some(ir) = idem_row {
            let existing_hash: String = ir.get("body_hash");
            if existing_hash != body_hash_hex {
                let _ = tx.rollback().await;
                return Ok(BroadcastClaimOutcome::IdemConflict);
            }
            let st: Option<i32> = ir.get("http_status");
            let body: Option<serde_json::Value> = ir.get("response_body_json");
            if let (Some(code), Some(val)) = (st, body) {
                let _ = tx.rollback().await;
                return Ok(BroadcastClaimOutcome::IdemReplay {
                    http_status: code as u16,
                    body_json: val.to_string(),
                });
            }
            // Prior identical request is still in-flight or crashed before Step 3 outcome write.
            let _ = tx.rollback().await;
            return Ok(BroadcastClaimOutcome::Conflict);
        }

        let treasury_id: Option<String> = pr.get("treasury_id");
        let expected_signer: String = pr.get("signer");
        let prep_network: String = pr.get("network");
        let closed: bool = pr.get("closed");
        let status: String = pr.get("status");
        let expires_epoch: i64 = pr.get("expires_epoch");

        if expected_signer != signer_wallet {
            let _ = tx.rollback().await;
            return Ok(BroadcastClaimOutcome::Forbidden);
        }
        if prep_network != network
            || closed
            || status != "PREPARED"
            || (now_secs as i64) > expires_epoch
        {
            let _ = tx.rollback().await;
            return Ok(BroadcastClaimOutcome::Conflict);
        }

        // The freeze may postdate the preparation, so it is checked again before anything is sent.
        let frozen: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM orb_preparation p \
             JOIN orb_intent i ON i.org_id = p.org_id AND i.id = p.subject_id \
             JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id \
             JOIN orb_defense_freeze f ON f.org_id = i.org_id AND f.treasury_id = i.treasury_id AND f.route = q.route \
             WHERE p.org_id = $1::uuid AND p.id = $2::uuid AND p.phase = 'DISPATCH' AND f.expires_at > $3)",
        )
        .bind(org_id)
        .bind(prep_id)
        .bind(now_secs as i64)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| format!("check route freeze: {e}"))?;
        if frozen {
            let _ = tx.rollback().await;
            return Ok(BroadcastClaimOutcome::Frozen);
        }

        let inserted = sqlx::query(
            "INSERT INTO orb_broadcast_lease \
             (id, org_id, preparation_id, signer_user_id, network, tx_hash, signed_xdr_sha256, state, leased_at, lease_expires_at, updated_at) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7, 'LEASED', now(), now() + make_interval(secs => $8), now()) \
             ON CONFLICT (org_id, preparation_id) DO NOTHING",
        )
        .bind(lease_id)
        .bind(org_id)
        .bind(prep_id)
        .bind(signer_user_id)
        .bind(network)
        .bind(tx_hash_hex)
        .bind(signed_xdr_sha256)
        .bind(lease_secs as f64)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("insert orb_broadcast_lease: {e}"))?;
        if inserted.rows_affected() == 0 {
            let _ = tx.rollback().await;
            return Ok(BroadcastClaimOutcome::Conflict);
        }

        let job_dedup = hex_prefixed(&sha256(
            format!("prep-observe:{org_id}:{prep_id}").as_bytes(),
        ));
        sqlx::query(
            "INSERT INTO orb_outbox_job (id, org_id, topic, dedup, subject_id, due_at, lease_until, attempts, outcome) \
             VALUES ($1::uuid, $2::uuid, 'orbitra.preparation.observe.v1', $3, $4::uuid, now() + make_interval(secs => $5), now() + make_interval(secs => $5), 0, 'PENDING') \
             ON CONFLICT (org_id, dedup) DO NOTHING",
        )
        .bind(job_id)
        .bind(org_id)
        .bind(&job_dedup)
        .bind(prep_id)
        .bind(lease_secs as f64)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("insert prep outbox job: {e}"))?;

        sqlx::query(
            "INSERT INTO orb_idempotency (id, org_id, user_id, operation, key, body_hash, result_id, expires_at, method, path) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, 'broadcastPreparation', $4::uuid, $5, $6::uuid, now() + interval '7 days', 'POST', $7)",
        )
        .bind(idem_id)
        .bind(org_id)
        .bind(signer_user_id)
        .bind(idem_key)
        .bind(body_hash_hex)
        .bind(prep_id)
        .bind(format!("/api/v1/preparations/{prep_id}/broadcast"))
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("insert broadcast idempotency: {e}"))?;

        sqlx::query(
            "UPDATE orb_preparation \
             SET status = 'LEASED', tx_hash = $3, updated_at = now() \
             WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(prep_id)
        .bind(tx_hash_hex)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("mark orb_preparation leased: {e}"))?;

        tx.commit()
            .await
            .map_err(|e| format!("commit claim lease tx: {e}"))?;
        Ok(BroadcastClaimOutcome::Claimed { treasury_id })
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_broadcast_outcome_tx(
        &self,
        org_id: &str,
        prep_id: &str,
        signer_user_id: &str,
        idem_key: &str,
        tx_hash_hex: &str,
        out_state: &str,
        rpc_status: Option<&str>,
        rpc_error_code: Option<&str>,
        close_prep: bool,
        http_status: i32,
        resp_body_json: &str,
    ) -> Result<(), String> {
        let resp_val: serde_json::Value =
            serde_json::from_str(resp_body_json).map_err(|e| format!("parse resp json: {e}"))?;
        let mut last_err = String::new();
        for attempt in 0..3u32 {
            let res: Result<(), String> = async {
                let mut tx = self
                    .pool
                    .begin()
                    .await
                    .map_err(|e| format!("begin outcome tx: {e}"))?;
                normalize_tx(&mut tx, org_id).await?;

                sqlx::query(
                    "UPDATE orb_broadcast_lease \
                     SET state = $3, tx_hash = $4, rpc_status = $5, rpc_error_code = $6, updated_at = now() \
                     WHERE org_id = $1::uuid AND preparation_id = $2::uuid",
                )
                .bind(org_id)
                .bind(prep_id)
                .bind(out_state)
                .bind(tx_hash_hex)
                .bind(rpc_status)
                .bind(rpc_error_code)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("update orb_broadcast_lease: {e}"))?;

                sqlx::query(
                    "UPDATE orb_preparation \
                     SET status = $3, tx_hash = $4, closed = (closed OR $5), \
                         submitted_at = CASE WHEN $3 = 'SUBMITTED' THEN now() ELSE submitted_at END, \
                         last_error_code = $6, updated_at = now() \
                     WHERE org_id = $1::uuid AND id = $2::uuid",
                )
                .bind(org_id)
                .bind(prep_id)
                .bind(out_state)
                .bind(tx_hash_hex)
                .bind(close_prep)
                .bind(rpc_error_code)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("update orb_preparation outcome: {e}"))?;

                // Make observation job due promptly after accepted/unknown outcomes.
                // Never delete the lease here; FAILED_SOURCE closes the outbox job only after proven admission reject.
                let job_outcome = if out_state == "FAILED_SOURCE" {
                    "FAILED"
                } else {
                    "PENDING"
                };
                sqlx::query(
                    "UPDATE orb_outbox_job \
                     SET outcome = $3, due_at = now(), lease_until = now() \
                     WHERE org_id = $1::uuid AND subject_id = $2::uuid AND topic = 'orbitra.preparation.observe.v1'",
                )
                .bind(org_id)
                .bind(prep_id)
                .bind(job_outcome)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("update prep outbox job: {e}"))?;

                sqlx::query(
                    "UPDATE orb_idempotency \
                     SET http_status = $4, response_body_json = $5 \
                     WHERE org_id = $1::uuid AND user_id = $2::uuid AND operation = 'broadcastPreparation' AND key = $3::uuid",
                )
                .bind(org_id)
                .bind(signer_user_id)
                .bind(idem_key)
                .bind(http_status)
                .bind(&resp_val)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("finalize broadcast idempotency: {e}"))?;

                tx.commit()
                    .await
                    .map_err(|e| format!("commit outcome tx: {e}"))?;
                Ok(())
            }
            .await;
            match res {
                Ok(()) => return Ok(()),
                Err(err) => {
                    last_err = err;
                    if attempt < 2 && (last_err.contains("40001") || last_err.contains("40P01")) {
                        tokio::time::sleep(std::time::Duration::from_millis(
                            25 * (attempt as u64 + 1),
                        ))
                        .await;
                        continue;
                    }
                    return Err(last_err);
                }
            }
        }
        Err(last_err)
    }
}

struct OrgSnapshot {
    treasuries: Vec<TreasuryRow>,
    accounts: Vec<AccountRow>,
    balances: Vec<BalanceObsRow>,
    policies: Vec<PolicyRow>,
    delegations: Vec<DelegationRow>,
    quotes: Vec<QuoteRow>,
    intents: Vec<IntentAggregate>,
    proposals: Vec<ProposalRow>,
    ledger: Vec<LedgerRow>,
    audit: Vec<AuditRow>,
    preparations: Vec<PreparationRecord>,
    link_challenges: Vec<IssuedLinkChallenge>,
    invitations: Vec<crate::treasury::InvitationRecord>,
    broadcast_leases: Vec<crate::treasury::BroadcastLeaseRecord>,
    outbox_subjects: Vec<(String, String, String)>,
    claims: Vec<IdemClaim>,
}

impl OrgSnapshot {
    fn collect(org_id: &str, store: &BackendStore) -> Self {
        let mut treasuries: Vec<_> = store
            .treasuries
            .values()
            .filter(|r| r.treasury.org_id == org_id)
            .cloned()
            .collect();
        treasuries.sort_by_key(|r| r.row_no);

        let mut accounts: Vec<_> = store
            .accounts
            .values()
            .filter(|r| r.binding.org_id == org_id)
            .cloned()
            .collect();
        accounts.sort_by_key(|r| r.row_no);

        let mut balances: Vec<_> = store
            .balances
            .values()
            .filter(|r| r.obs.org_id == org_id)
            .cloned()
            .collect();
        balances.sort_by_key(|r| r.row_no);

        let mut policies: Vec<_> = store
            .policies
            .values()
            .filter(|r| r.policy.org_id == org_id)
            .cloned()
            .collect();
        policies.sort_by_key(|r| r.row_no);

        let mut delegations: Vec<_> = store
            .delegations
            .values()
            .filter(|r| r.delegation.org_id == org_id)
            .cloned()
            .collect();
        delegations.sort_by_key(|r| r.row_no);

        let mut quotes: Vec<_> = store
            .quotes
            .values()
            .filter(|r| r.quote.org_id == org_id)
            .cloned()
            .collect();
        quotes.sort_by_key(|r| r.row_no);

        let mut intents: Vec<_> = store
            .intents
            .values()
            .filter(|r| r.intent.org_id == org_id)
            .cloned()
            .collect();
        intents.sort_by_key(|r| r.row_no);

        let mut proposals: Vec<_> = store
            .proposals
            .iter()
            .filter(|r| r.proposal.org_id == org_id)
            .cloned()
            .collect();
        proposals.sort_by_key(|r| r.row_no);

        let mut ledger: Vec<_> = store
            .ledger
            .iter()
            .filter(|r| r.entry.org_id == org_id)
            .cloned()
            .collect();
        ledger.sort_by_key(|r| r.row_no);

        let mut audit: Vec<_> = store
            .audit
            .iter()
            .filter(|r| r.event.org_id == org_id)
            .cloned()
            .collect();
        audit.sort_by_key(|r| r.row_no);

        let preparations: Vec<_> = store
            .preparations
            .values()
            .filter(|p| p.org_id == org_id)
            .cloned()
            .collect();

        let link_challenges: Vec<_> = store
            .link_challenges
            .values()
            .filter(|c| c.org_id == org_id)
            .cloned()
            .collect();

        let invitations: Vec<_> = store
            .invitations
            .values()
            .filter(|inv| inv.org_id == org_id)
            .cloned()
            .collect();

        let broadcast_leases: Vec<_> = store
            .broadcast_leases
            .values()
            .filter(|l| l.org_id == org_id)
            .cloned()
            .collect();

        let outbox_subjects: Vec<_> = store
            .outbox_subjects
            .iter()
            .filter(|(o, _, _)| o == org_id)
            .cloned()
            .collect();

        Self {
            treasuries,
            accounts,
            balances,
            policies,
            delegations,
            quotes,
            intents,
            proposals,
            ledger,
            audit,
            preparations,
            link_challenges,
            invitations,
            broadcast_leases,
            outbox_subjects,
            claims: store
                .pending_claims
                .iter()
                .filter(|c| c.org_id == org_id)
                .cloned()
                .collect(),
        }
    }
}

/// Stable prefixes of the errors a taken idempotency key produces.
pub(crate) const IDEM_APPLIED: &str = "IDEMPOTENCY_APPLIED";
pub(crate) const IDEM_MISMATCH: &str = "IDEMPOTENCY_MISMATCH";

/// Claim the key inside the caller's transaction, so it commits or rolls back with the effect and no
/// other process can apply it again.
pub(crate) async fn claim_idem(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    c: &IdemClaim,
) -> Result<(), String> {
    let failed = |e: sqlx::Error| format!("claim orb_idempotency: {e}");
    sqlx::query(
        "INSERT INTO orb_idempotency (id, org_id, user_id, operation, key, body_hash, result_id, expires_at) \
         VALUES (gen_random_uuid(), $1::uuid, $2::uuid, $3, $4::uuid, $5, $6::uuid, $7::timestamptz) \
         ON CONFLICT (org_id, user_id, operation, key) DO NOTHING",
    )
    .bind(&c.org_id)
    .bind(&c.user_id)
    .bind(&c.op)
    .bind(&c.key)
    .bind(&c.body_hash)
    .bind(&c.claim)
    .bind(crate::auth::format_utc_rfc3339(c.expires_at))
    .execute(&mut **tx)
    .await
    .map_err(failed)?;
    let (claim, body_hash): (String, String) = sqlx::query_as(
        "SELECT result_id::text, body_hash FROM orb_idempotency \
         WHERE org_id = $1::uuid AND user_id = $2::uuid AND operation = $3 AND key = $4::uuid",
    )
    .bind(&c.org_id)
    .bind(&c.user_id)
    .bind(&c.op)
    .bind(&c.key)
    .fetch_one(&mut **tx)
    .await
    .map_err(failed)?;
    if body_hash != c.body_hash {
        return Err(IDEM_MISMATCH.to_owned());
    }
    if claim != c.claim {
        return Err(IDEM_APPLIED.to_owned());
    }
    Ok(())
}

/// Stand-in for a row with no usable binding. Every authority field is zero, so approval and
/// preparation fail closed. Amount, assets and route come from the quote so limits still count it.
fn unbound_intent(intent: &Intent, store: &BackendStore) -> BoundIntent {
    let q = store.quotes.get(&intent.quote_id).map(|r| &r.quote);
    BoundIntent {
        epoch: [0; 32],
        org: [0; 16],
        treasury: String::new(),
        network_hash: [0; 32],
        version: 0,
        policy_hash: [0; 32],
        proposer: String::new(),
        grant_id: [0; 32],
        route: q.map(|q| route_code(&q.route)).unwrap_or(0),
        chain_id: 0,
        source_asset: q.map(|q| q.asset.clone()).unwrap_or_default(),
        destination_asset: q.map(|q| q.destination_asset.clone()).unwrap_or_default(),
        gross: q
            .and_then(|q| parse_canonical_amount(&q.gross).ok())
            .and_then(|v| i128::try_from(v).ok())
            .unwrap_or(0),
        beneficiary: [0; 20],
        action: q.map(|q| action_code(&q.action)).unwrap_or(0),
        handler: [0; 20],
        minimum: 0,
        fee_cap: 0,
        native_cap: 0,
        quote_hash: [0; 32],
        nonce: [0; 32],
        deadline: 0,
    }
}

pub fn audit_chain_head(store: &BackendStore, org_id: &str, treasury_id: &str) -> Option<String> {
    store
        .audit_heads
        .get(&(org_id.to_owned(), treasury_id.to_owned()))
        .cloned()
}

pub fn distinct_table_count_in_migrations() -> usize {
    let mut seen = BTreeSet::new();
    for sql in [
        MIGRATION_0001_SQL,
        MIGRATION_0003_SQL,
        MIGRATION_0004_SQL,
        MIGRATION_0005_SQL,
        MIGRATION_0006_SQL,
        MIGRATION_0007_SQL,
        MIGRATION_0008_SQL,
        MIGRATION_0009_SQL,
        MIGRATION_0010_SQL,
        MIGRATION_0011_SQL,
        MIGRATION_0012_SQL,
        MIGRATION_0013_SQL,
        MIGRATION_0014_SQL,
        MIGRATION_0015_SQL,
        MIGRATION_0016_SQL,
        MIGRATION_0017_SQL,
        MIGRATION_0018_SQL,
        MIGRATION_0019_SQL,
        MIGRATION_0021_SQL,
        MIGRATION_0022_SQL,
        MIGRATION_0023_SQL,
        MIGRATION_0024_SQL,
        MIGRATION_0025_SQL,
        MIGRATION_0026_SQL,
        MIGRATION_0027_SQL,
        MIGRATION_0028_SQL,
        MIGRATION_0029_SQL,
        MIGRATION_0032_SQL,
        MIGRATION_0033_SQL,
    ] {
        for line in sql.lines() {
            if let Some(rest) = line.strip_prefix("CREATE TABLE ") {
                let trimmed = rest.strip_prefix("IF NOT EXISTS ").unwrap_or(rest);
                if let Some(name) = trimmed.split([' ', '(']).next() {
                    seen.insert(name);
                }
            }
        }
    }
    seen.len()
}

#[cfg(test)]
mod tests {
    #[test]
    fn idle_orgs_do_not_age_the_checkpoint_but_waiting_work_does() {
        let epoch = super::checkpoint_epoch;
        assert_eq!(epoch(&[(10, false), (900, false)]), Some(900));
        assert_eq!(epoch(&[(10, false), (900, true)]), Some(900));
        assert_eq!(epoch(&[(10, true), (900, true)]), Some(10));
        assert_eq!(epoch(&[]), None);
    }

    use super::*;

    #[test]
    fn migration_bundles_contain_all_107_tables_and_enum_roundtrips() {
        assert_eq!(distinct_table_count_in_migrations(), 107);
        let status_s = enum_to_db_str(&Status::AwaitingApproval).expect("status encode");
        assert_eq!(status_s, "AWAITING_APPROVAL");
        assert_eq!(
            enum_from_db_str::<Status>(&status_s).expect("status decode"),
            Status::AwaitingApproval
        );
        let route_s = enum_to_db_str(&RouteId::CctpStellarSepoliaUsdcV1).expect("route encode");
        assert_eq!(route_s, "cctp-stellar-sepolia-usdc-v1");
        assert_eq!(
            enum_from_db_str::<NetworkId>("eip155:11155111").expect("network decode"),
            NetworkId::Eip15511155111
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_a64_obligations_round_trip_and_database_guards() {
        use crate::suppliers::{
            AllocRec, AllocState, Delta, FileRec, InvoiceRec, PayeeRec, SupplierRec,
        };
        use orbitra_rail_common::{
            Invoice, InvoiceState, Organization, Payee, PayeeState, Supplier, SupplierStatus,
        };
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = PgStore::connect(&db_url).await.expect("connect pg");
        pg.ensure_schema().await.expect("apply migrations");
        let org = "00000000-0000-4000-8000-0000000a6401";
        let other = "00000000-0000-4000-8000-0000000a6402";
        let id = |n: u32| format!("00000000-0000-4000-8000-0000000a64{n:02}");
        for (o, name) in [(org, "A64 A"), (other, "A64 B")] {
            pg.bootstrap_org(&Organization {
                id: o.into(),
                name: name.into(),
                created_at: "2026-12-18T12:00:00Z".into(),
            })
            .await
            .expect("org");
        }
        let h = |c: char| format!("0x{}", c.to_string().repeat(64));
        let user = id(10);
        let delta = Delta {
            suppliers: vec![SupplierRec {
                supplier: Supplier {
                    id: id(11),
                    treasury_id: id(12),
                    name: "Acme".into(),
                    owner_id: user.clone(),
                    status: SupplierStatus::Verified,
                    revision: 2,
                },
                org_id: org.into(),
                created_by: user.clone(),
            }],
            payees: vec![PayeeRec {
                payee: Payee {
                    id: id(13),
                    supplier_id: id(11),
                    version: 1,
                    network: orbitra_rail_common::NetworkId::StellarTestnet,
                    asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".into(),
                    address: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".into(),
                    state: PayeeState::Verified,
                },
                org_id: org.into(),
                treasury_id: id(12),
                created_by: user.clone(),
                proof_digest: Some(h('a')),
                reviewer: Some(user.clone()),
                method: Some("WALLET_SIGNATURE".into()),
                verified_at: Some("2026-12-18T12:00:00Z".into()),
            }],
            files: vec![(
                FileRec {
                    id: id(14),
                    org_id: org.into(),
                    treasury_id: id(12),
                    storage_key: "b".repeat(64),
                    digest: h('c'),
                    owner_id: user.clone(),
                    bytes: 4,
                    created_at: "2026-12-18T12:00:00Z".into(),
                    content: None,
                },
                b"%PDF".to_vec(),
            )],
            invoices: vec![InvoiceRec {
                invoice: Invoice {
                    id: id(15),
                    supplier_id: id(11),
                    invoice_number: "INV-1042".into(),
                    asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".into(),
                    scale: 7,
                    amount: "100".into(),
                    due_at: "2027-01-15T00:00:00Z".into(),
                    outstanding: "100".into(),
                    state: InvoiceState::Open,
                    revision: 1,
                },
                org_id: org.into(),
                treasury_id: id(12),
                dedupe_key: "inv1042".into(),
                attachment_id: id(14),
                attachment_digest: h('c'),
                created_by: user.clone(),
                seq: 0,
            }],
            ..Delta::default()
        };
        pg.persist_supplier_delta(org, &delta)
            .await
            .expect("persist");
        let alloc = |n: u32, fact: char, state: AllocState| AllocRec {
            id: id(n),
            org_id: org.into(),
            treasury_id: id(12),
            invoice_id: id(15),
            payee_id: id(13),
            fact_id: h(fact),
            leg_id: h('d'),
            amount: 60,
            accepted: (state == AllocState::Accepted).then_some(60),
            state,
            created_by: user.clone(),
        };
        let mut inv = delta.invoices[0].clone();
        inv.invoice.state = InvoiceState::Reserved;
        inv.invoice.revision = 2;
        pg.persist_supplier_delta(
            org,
            &Delta {
                invoices: vec![inv],
                allocations: vec![alloc(16, 'e', AllocState::Held)],
                ..Delta::default()
            },
        )
        .await
        .expect("reserve");
        // database guard: a second HELD allocation for the same leg is rejected
        assert!(pg
            .persist_supplier_delta(
                org,
                &Delta {
                    allocations: vec![alloc(17, 'f', AllocState::Held)],
                    ..Delta::default()
                },
            )
            .await
            .is_err());
        // another leg may be held beside it, but never beyond what is owed (60 + 41 > 100)
        for (n, amount, ok) in [(22, 41, false), (22, 40, true)] {
            let mut leg2 = alloc(n, '1', AllocState::Held);
            leg2.leg_id = h('2');
            leg2.amount = amount;
            let res = pg
                .persist_supplier_delta(
                    org,
                    &Delta {
                        allocations: vec![leg2.clone()],
                        ..Delta::default()
                    },
                )
                .await;
            assert_eq!(res.is_ok(), ok, "second leg of {amount}: {res:?}");
            if ok {
                leg2.state = AllocState::Released;
                pg.persist_supplier_delta(
                    org,
                    &Delta {
                        allocations: vec![leg2],
                        ..Delta::default()
                    },
                )
                .await
                .expect("release the second leg");
            }
        }
        // accepting the hold lets a new one in within one transaction
        pg.persist_supplier_delta(
            org,
            &Delta {
                allocations: vec![
                    alloc(17, 'f', AllocState::Held),
                    alloc(16, 'e', AllocState::Accepted),
                ],
                ..Delta::default()
            },
        )
        .await
        .expect("accept then hold");
        let d = pg.load_supplier_state(org).await.expect("load");
        assert_eq!(d.invoices.len(), 1);
        assert_eq!(d.invoices[0].invoice.state, InvoiceState::Reserved);
        assert_eq!(d.invoices[0].invoice.amount, "100");
        assert_eq!(d.invoices[0].invoice.due_at, "2027-01-15T00:00:00Z");
        assert_eq!(d.allocations.len(), 3);
        let acc = d.allocations.iter().find(|a| a.id == id(16)).unwrap();
        assert_eq!((acc.state, acc.accepted), (AllocState::Accepted, Some(60)));
        // a duplicate normalized number for the same supplier is rejected; other tenants see nothing
        let mut dup = delta.invoices[0].clone();
        dup.invoice.id = id(18);
        assert!(pg
            .persist_supplier_delta(
                org,
                &Delta {
                    invoices: vec![dup],
                    ..Delta::default()
                },
            )
            .await
            .is_err());
        let none = pg.load_supplier_state(other).await.expect("other tenant");
        assert!(none.invoices.is_empty() && none.allocations.is_empty());
        // A66: finance decisions are append only, one per invoice revision, and tenant isolated
        let dec =
            |n: u32, kind: &'static str, amount: u128, rev: u32| crate::suppliers::DecisionRec {
                id: id(n),
                org_id: org.into(),
                treasury_id: id(12),
                invoice_id: id(15),
                leg_id: h('d'),
                fact_id: h('e'),
                actor_id: user.clone(),
                decision: kind,
                amount,
                reason: "per receipt".into(),
                prior_revision: rev,
            };
        pg.persist_supplier_delta(
            org,
            &Delta {
                decisions: vec![dec(20, "ACCEPT", 60, 2)],
                ..Delta::default()
            },
        )
        .await
        .expect("decision");
        assert!(pg
            .persist_supplier_delta(
                org,
                &Delta {
                    decisions: vec![dec(21, "ACCEPT", 40, 2)],
                    ..Delta::default()
                },
            )
            .await
            .is_err());
        let d = pg.load_supplier_state(org).await.expect("load decisions");
        assert_eq!(d.decisions.len(), 1);
        assert_eq!(
            (d.decisions[0].decision, d.decisions[0].amount),
            ("ACCEPT", 60)
        );
        assert!(pg
            .load_supplier_state(other)
            .await
            .unwrap()
            .decisions
            .is_empty());
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_migrations_rls_and_restart_hydration() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = PgStore::connect(&db_url).await.expect("connect pg");
        pg.ensure_schema().await.expect("apply migrations");

        let org_a = "00000000-0000-4000-8000-0000000000a1";
        let org_b = "00000000-0000-4000-8000-0000000000b2";
        let user_a = "00000000-0000-4000-8000-0000000001a1";
        let user_b = "00000000-0000-4000-8000-0000000001b2";
        let tr_a = "00000000-0000-4000-8000-0000000002a1";
        let tr_b = "00000000-0000-4000-8000-0000000002b2";
        let acc_a = "00000000-0000-4000-8000-0000000003a1";
        let pol_a = "00000000-0000-4000-8000-0000000004a1";
        let q_a = "00000000-0000-4000-8000-0000000005a1";
        let del_a = "00000000-0000-4000-8000-0000000006a1";
        let prop_a = "00000000-0000-4000-8000-0000000007a1";
        let int_a = "00000000-0000-4000-8000-0000000008a1";
        let att_a = "00000000-0000-4000-8000-0000000009a1";
        let tx_src_a = "00000000-0000-4000-8000-000000000aa1";
        let tx_dst_a = "00000000-0000-4000-8000-000000000aa2";
        let msg_a = "00000000-0000-4000-8000-000000000ba1";
        let rec_a = "00000000-0000-4000-8000-000000000ca1";
        let act_a = "00000000-0000-4000-8000-000000000da1";
        let clm_a = "00000000-0000-4000-8000-000000000ea1";
        let trn_a = "00000000-0000-4000-8000-000000000fa1";
        let prep_a = "00000000-0000-4000-8000-0000000010a1";
        let ch_a = "00000000-0000-4000-8000-0000000011a1";

        let mut backend = BackendState::empty();
        backend.pg = Some(pg.clone());
        backend.seed_org(org_a, "Org Alpha", "2026-12-17T00:00:00Z");
        backend.seed_org(org_b, "Org Beta", "2026-12-17T00:00:00Z");
        backend.seed_user(User {
            id: user_a.to_owned(),
            org_id: org_a.to_owned(),
            wallet: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_owned(),
            role: Role::Admin,
            enabled: true,
        });
        backend.seed_user(User {
            id: user_b.to_owned(),
            org_id: org_b.to_owned(),
            wallet: "GA7QYNF7SOWQ3GLR2BGMZEHXAVIRZA4KVWLTJJFC7MGXUA74P7UJVSGZ".to_owned(),
            role: Role::Admin,
            enabled: true,
        });
        backend.seed_treasury(
            Treasury {
                id: tr_a.to_owned(),
                org_id: org_a.to_owned(),
                name: "Alpha Treasury".to_owned(),
                contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM".to_owned(),
                epoch: crate::treasury::DEFAULT_EPOCH_HEX.to_owned(),
                paused: false,
                created_at: "2026-12-17T00:00:00Z".to_owned(),
            },
            vec![user_a.to_owned()],
            vec![],
        );
        backend.seed_treasury(
            Treasury {
                id: tr_b.to_owned(),
                org_id: org_b.to_owned(),
                name: "Beta Treasury".to_owned(),
                contract: "CBAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2K".to_owned(),
                epoch: "0x2222222222222222222222222222222222222222222222222222222222222222"
                    .to_owned(),
                paused: false,
                created_at: "2026-12-17T00:00:00Z".to_owned(),
            },
            vec![user_b.to_owned()],
            vec![],
        );
        backend.seed_account(AccountBinding {
            id: acc_a.to_owned(),
            org_id: org_a.to_owned(),
            treasury_id: tr_a.to_owned(),
            network: NetworkId::StellarTestnet,
            address: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_owned(),
            verified_at: "2026-12-17T00:00:00Z".to_owned(),
            enabled: true,
        });
        backend.seed_policy(PolicyVersion {
            id: pol_a.to_owned(),
            org_id: org_a.to_owned(),
            treasury_id: tr_a.to_owned(),
            version: 1,
            rules: Rules {
                start: "2026-12-17T00:00:00Z".to_owned(),
                end: "2026-12-28T00:00:00Z".to_owned(),
                asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
                beneficiaries: vec!["0x1212121212121212121212121212121212121212".to_owned()],
                actions: vec![Action::ReferenceDeposit],
                per_intent: "20000000".to_owned(),
                daily: "30000000".to_owned(),
                exposure: "50000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "1000000".to_owned(),
                minimum: "990000".to_owned(),
                threshold: 1,
                approvers: vec![user_a.to_owned()],
            },
            digest: "0x3333333333333333333333333333333333333333333333333333333333333333".to_owned(),
            state: PolicyState::Active,
        });
        backend.seed_delegation(
            Delegation {
                id: del_a.to_owned(),
                org_id: org_a.to_owned(),
                treasury_id: tr_a.to_owned(),
                user_id: user_a.to_owned(),
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                cap: "20000000".to_owned(),
                expires_at: "2026-12-28T00:00:00Z".to_owned(),
                revoked: false,
            },
            "0x3535353535353535353535353535353535353535353535353535353535353535".to_owned(),
        );
        {
            let mut s = backend.store.write().unwrap();
            let row_no = s.alloc_row_no();
            let asset_id = "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned();
            let dest_asset_id =
                "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238".to_owned();
            s.quotes.insert(
                q_a.to_owned(),
                QuoteRow {
                    row_no,
                    quote: Quote {
                        capacity: None,
                        id: q_a.to_owned(),
                        org_id: org_a.to_owned(),
                        treasury_id: tr_a.to_owned(),
                        account_id: acc_a.to_owned(),
                        route: RouteId::CctpStellarSepoliaUsdcV1,
                        asset: asset_id.clone(),
                        gross: "10000000".to_owned(),
                        beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
                        action: Action::ReferenceDeposit,
                        destination_asset: dest_asset_id.clone(),
                        fee: "5000".to_owned(),
                        fee_cap: "100000".to_owned(),
                        native_asset: "stellar:testnet/native/XLM".to_owned(),
                        native_cap: "500000".to_owned(),
                        minimum: "990000".to_owned(),
                        expires_at: "2026-12-18T00:00:00Z".to_owned(),
                        snapshot:
                            "0x4444444444444444444444444444444444444444444444444444444444444444"
                                .to_owned(),
                    },
                    quote_hash:
                        "0x4444444444444444444444444444444444444444444444444444444444444444"
                            .to_owned(),
                    account_network: NetworkId::StellarTestnet,
                },
            );
            let prop_row = s.alloc_row_no();
            s.proposals.push(ProposalRow {
                row_no: prop_row,
                proposal: AgentProposal {
                    id: prop_a.to_owned(),
                    org_id: org_a.to_owned(),
                    treasury_id: tr_a.to_owned(),
                    delegation_id: del_a.to_owned(),
                    quote_id: q_a.to_owned(),
                    reason: "rebalance Sepolia deficit".to_owned(),
                    snapshot: "0x4545454545454545454545454545454545454545454545454545454545454545"
                        .to_owned(),
                    target: "10000000".to_owned(),
                    created_at: "2026-12-17T00:01:00Z".to_owned(),
                },
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: asset_id,
                gross: "10000000".to_owned(),
            });

            let int_row = s.alloc_row_no();
            let intent = Intent {
                id: int_a.to_owned(),
                org_id: org_a.to_owned(),
                treasury_id: tr_a.to_owned(),
                quote_id: q_a.to_owned(),
                policy_id: pol_a.to_owned(),
                proposer_id: user_a.to_owned(),
                nonce: "0x5555555555555555555555555555555555555555555555555555555555555555"
                    .to_owned(),
                digest: "0x6666666666666666666666666666666666666666666666666666666666666666"
                    .to_owned(),
                deadline: "2026-12-18T12:00:00Z".to_owned(),
                status: Status::Recoverable,
                revision: 2,
            };
            let bound = unbound_intent(&intent, &s);
            s.intents.insert(
                int_a.to_owned(),
                IntentAggregate {
                    row_no: int_row,
                    intent,
                    bound,
                    assisted_funding: false,
                    transitions: vec![Transition {
                        id: trn_a.to_owned(),
                        org_id: org_a.to_owned(),
                        subject_id: int_a.to_owned(),
                        machine: Machine::Proposal,
                        prior: "AUTHORIZED".to_owned(),
                        next: "DISPATCHED".to_owned(),
                        actor: "CHAIN".to_owned(),
                        r#type: "orbitra.proposal.dispatched.v1".to_owned(),
                        revision: 1,
                        evidence_id:
                            "0x7777777777777777777777777777777777777777777777777777777777777777"
                                .to_owned(),
                        attempt: 1,
                        effective_at: "2026-12-17T00:02:00Z".to_owned(),
                        observed_at: "2026-12-17T00:02:00Z".to_owned(),
                    }],
                    approvals: BTreeMap::new(),
                    reservation: None,
                    attempts: vec![ExecutionAttempt {
                        id: att_a.to_owned(),
                        org_id: org_a.to_owned(),
                        intent_id: int_a.to_owned(),
                        phase: Phase::Dispatch,
                        sequence: 1,
                        signer: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF"
                            .to_owned(),
                        network: NetworkId::StellarTestnet,
                        unsigned_hash:
                            "0x8888888888888888888888888888888888888888888888888888888888888888"
                                .to_owned(),
                        expires_at: "2026-12-17T00:05:00Z".to_owned(),
                        state: AttemptState::Finalized,
                    }],
                    chain_txs: vec![
                        ChainTransaction {
                            id: tx_src_a.to_owned(),
                            org_id: org_a.to_owned(),
                            network: NetworkId::StellarTestnet,
                            tx_hash:
                                "0x9999999999999999999999999999999999999999999999999999999999999991"
                                    .to_owned(),
                            height: "6286384".to_owned(),
                            block_hash:
                                "0x9999999999999999999999999999999999999999999999999999999999999992"
                                    .to_owned(),
                            result: Outcome::Confirmed,
                            fee_asset: "stellar:testnet/native/XLM".to_owned(),
                            fee: "100".to_owned(),
                            observed_at: "2026-12-17T00:02:00Z".to_owned(),
                        },
                        ChainTransaction {
                            id: tx_dst_a.to_owned(),
                            org_id: org_a.to_owned(),
                            network: NetworkId::Eip15511155111,
                            tx_hash:
                                "0x9999999999999999999999999999999999999999999999999999999999999993"
                                    .to_owned(),
                            height: "7000100".to_owned(),
                            block_hash:
                                "0x9999999999999999999999999999999999999999999999999999999999999994"
                                    .to_owned(),
                            result: Outcome::Failed,
                            fee_asset: "eip155:11155111/native/ETH".to_owned(),
                            fee: "21000".to_owned(),
                            observed_at: "2026-12-17T00:03:00Z".to_owned(),
                        },
                    ],
                    provider_message: Some(ProviderMessage {
                        id: msg_a.to_owned(),
                        org_id: org_a.to_owned(),
                        intent_id: int_a.to_owned(),
                        route: RouteId::CctpStellarSepoliaUsdcV1,
                        source_tx_id: tx_src_a.to_owned(),
                        message_key:
                            "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                                .to_owned(),
                        payload_hash:
                            "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
                                .to_owned(),
                        outcome: Outcome::Confirmed,
                    }),
                    receipt: Some(Receipt {
                        id: rec_a.to_owned(),
                        org_id: org_a.to_owned(),
                        intent_id: int_a.to_owned(),
                        message_id: msg_a.to_owned(),
                        tx_id: tx_dst_a.to_owned(),
                        asset: dest_asset_id.clone(),
                        actual: "995000".to_owned(),
                        fee: "5000".to_owned(),
                        beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
                        observed_at: "2026-12-17T00:03:00Z".to_owned(),
                    }),
                    dest_actions: vec![DestinationAction {
                        id: act_a.to_owned(),
                        org_id: org_a.to_owned(),
                        receipt_id: rec_a.to_owned(),
                        sequence: 1,
                        action: Action::ReferenceDeposit,
                        result: Outcome::Failed,
                        tx_id: tx_dst_a.to_owned(),
                    }],
                    recovery_claims: vec![RecoveryClaim {
                        id: clm_a.to_owned(),
                        org_id: org_a.to_owned(),
                        receipt_id: rec_a.to_owned(),
                        beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
                        asset: dest_asset_id,
                        funded: "995000".to_owned(),
                        remaining: "995000".to_owned(),
                        state: ClaimState::Recoverable,
                    }],
                    funded_at_secs: Some(1_797_465_780),
                    action_failed: true,
                    last_action_attempt: 1,
                    proposer_auth: Some(crate::proposer_auth::ProposerAuth {
                        digest: "0x66".to_owned(),
                        contract: "C".to_owned(),
                        operator: "G1".to_owned(),
                        proposer: "G2".to_owned(),
                        nonce: -7,
                        expiration_ledger: 42,
                        expires_at_secs: 43,
                        signature: Some("c2ln".to_owned()),
                    }),
                },
            );
            s.preparations.insert(
                prep_a.to_owned(),
                PreparationRecord {
                    id: prep_a.to_owned(),
                    org_id: org_a.to_owned(),
                    subject_id: int_a.to_owned(),
                    treasury_id: tr_a.to_owned(),
                    phase: Phase::Dispatch,
                    signer: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_owned(),
                    network: NetworkId::StellarTestnet,
                    nonce: "0x5555555555555555555555555555555555555555555555555555555555555555"
                        .to_owned(),
                    digest: "0x6666666666666666666666666666666666666666666666666666666666666666"
                        .to_owned(),
                    unsigned_b64: "WERSOkRJU1BBVENI".to_owned(),
                    expires_at: "2026-12-17T00:05:00Z".to_owned(),
                    expires_at_secs: 1_797_465_900,
                    tx_hash: Some(
                        "0x9999999999999999999999999999999999999999999999999999999999999991"
                            .to_owned(),
                    ),
                    closed: true,
                    projection_state: "APPLIED".to_owned(),
                    verified_observation_id: None,
                    quarantine_reason: None,
                    reserved_subject_id: None,
                    action: GovernanceAction::IntentPhase {
                        intent_id: int_a.to_owned(),
                        phase: Phase::Dispatch,
                        digest:
                            "0x6666666666666666666666666666666666666666666666666666666666666666"
                                .to_owned(),
                    },
                },
            );
            s.link_challenges.insert(
                ch_a.to_owned(),
                IssuedLinkChallenge {
                    id: ch_a.to_owned(),
                    org_id: org_a.to_owned(),
                    wallet: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_owned(),
                    kind: ProofKind::Sep10,
                    payload_b64: "cGF5bG9hZA".to_owned(),
                    expires_at: 1_797_465_900,
                    used: true,
                    expected_domain: String::new(),
                    expected_uri: String::new(),
                    nonce: String::new(),
                    request_id: String::new(),
                    server_pubkey: None,
                },
            );
        }

        pg.sync_from_backend(&backend)
            .await
            .expect("sync to postgres");
        pg.ping().await.expect("pg ping");
        assert!(pg
            .verify_rls_isolation(org_a, org_b)
            .await
            .expect("rls a->b"));
        assert!(pg
            .verify_rls_isolation(org_b, org_a)
            .await
            .expect("rls b->a"));

        // A sync from stale memory must not revert a claim the indexer has closed.
        for closed in ["SPENT", "RECLAIMED"] {
            sqlx::query(
                "UPDATE orb_recovery_claim SET state = $2, remaining = 0 WHERE id = $1::uuid",
            )
            .bind(clm_a)
            .bind(closed)
            .execute(&pg.pool)
            .await
            .expect("indexer closes claim");
            pg.sync_from_backend(&backend).await.expect("stale sync");
            let got: String = sqlx::query_scalar(
                "SELECT state || ' ' || remaining::text FROM orb_recovery_claim WHERE id = $1::uuid",
            )
            .bind(clm_a)
            .fetch_one(&pg.pool)
            .await
            .expect("read claim");
            assert_eq!(got, format!("{closed} 0"));
        }

        // Nor an intent the indexer moved, whether memory is behind or level on revision.
        let read_intent = "SELECT status || ' ' || revision::text || ' ' || \
             (SELECT count(*) FROM orb_ledger_entry)::text FROM orb_intent WHERE id = $1::uuid";
        let (status, revision) = {
            let s = backend.store.read().unwrap();
            let i = &s.intents[int_a].intent;
            (enum_to_db_str(&i.status).unwrap(), i.revision as i32)
        };
        sqlx::query(
            "UPDATE orb_intent SET status = 'ACTION_FAILED', revision = revision + 1 WHERE id = $1::uuid",
        )
        .bind(int_a)
        .execute(&pg.pool)
        .await
        .expect("indexer moves intent");
        let moved: String = sqlx::query_scalar(read_intent)
            .bind(int_a)
            .fetch_one(&pg.pool)
            .await
            .expect("read intent");
        for bump in [0, 1] {
            backend
                .store
                .write()
                .unwrap()
                .intents
                .get_mut(int_a)
                .unwrap()
                .intent
                .revision += bump;
            pg.sync_from_backend(&backend).await.expect("stale sync");
            let got: String = sqlx::query_scalar(read_intent)
                .bind(int_a)
                .fetch_one(&pg.pool)
                .await
                .expect("read intent");
            assert_eq!(got, moved, "memory revision bump {bump}");
        }
        backend
            .store
            .write()
            .unwrap()
            .intents
            .get_mut(int_a)
            .unwrap()
            .intent
            .revision -= 1;
        sqlx::query("UPDATE orb_intent SET status = $2, revision = $3 WHERE id = $1::uuid")
            .bind(int_a)
            .bind(status)
            .bind(revision)
            .execute(&pg.pool)
            .await
            .expect("restore intent");

        // Drop in-memory state and recover completely from PostgreSQL
        let proposer_auth = backend.store.read().unwrap().intents[int_a]
            .proposer_auth
            .clone();
        drop(backend);
        let mut recovered = BackendState::empty();
        recovered
            .connect_pg(&db_url)
            .await
            .expect("reconnect & hydrate");
        let guard = recovered.store.read().unwrap();
        assert!(guard.orgs.contains_key(org_a));
        assert!(guard.orgs.contains_key(org_b));
        assert!(!guard.orgs.contains_key(crate::auth::BOOTSTRAP_ORG_ID));
        assert!(guard.treasuries.contains_key(tr_a));
        assert!(guard.treasuries.contains_key(tr_b));
        assert!(guard.policies.contains_key(pol_a));
        assert!(guard.quotes.contains_key(q_a));
        assert_eq!(guard.treasuries[tr_a].treasury.name, "Alpha Treasury");
        assert_eq!(guard.proposals.len(), 1);
        assert_eq!(guard.proposals[0].proposal.id, prop_a);
        let rec_agg = &guard.intents[int_a];
        // D-079(c): a signed proposer authorization survives a restart unchanged.
        assert!(proposer_auth.is_some());
        assert_eq!(rec_agg.proposer_auth, proposer_auth);
        assert_eq!(rec_agg.attempts.len(), 1);
        assert_eq!(rec_agg.chain_txs.len(), 2);
        assert_eq!(rec_agg.provider_message.as_ref().unwrap().id, msg_a);
        assert_eq!(rec_agg.receipt.as_ref().unwrap().actual, "995000");
        assert_eq!(rec_agg.dest_actions.len(), 1);
        assert_eq!(rec_agg.recovery_claims.len(), 1);
        assert!(rec_agg.action_failed);
        assert!(guard.preparations.contains_key(prep_a));
        assert!(guard.link_challenges.contains_key(ch_a));
        assert_eq!(
            guard.treasuries[tr_a]
                .lifetime_dispatched_by_asset
                .get("stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5")
                .copied(),
            Some(10_000_000)
        );
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_stub04_refresh_org_projection_sees_new_treasury() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = PgStore::connect(&db_url).await.expect("connect pg");
        pg.ensure_schema().await.expect("ensure schema");

        let org_id = "00000000-0000-4000-8000-0000000000f1";
        let tr_id = "00000000-0000-4000-8000-0000000000f2";
        let other_org = "00000000-0000-4000-8000-0000000000f9";
        sqlx::query(
            "INSERT INTO orb_organization (id, name, created_at) VALUES ($1::uuid, 'RefreshOrg', now()) ON CONFLICT (id) DO NOTHING",
        )
        .bind(org_id)
        .execute(pg.pool())
        .await
        .expect("insert org");

        let auth = crate::auth::AuthState::empty("http://localhost:3000");
        auth.seed_org(org_id, "RefreshOrg");
        let mut backend = BackendState::empty();
        backend.pg = Some(pg.clone());
        backend.seed_org(org_id, "RefreshOrg", "2026-12-20T00:00:00Z");
        backend.seed_org(other_org, "OtherOrg", "2026-12-20T00:00:00Z");

        // Simulate orbitra-indexer inserting a newly finalized treasury directly into PG.
        let mut tx = pg.pool().begin().await.expect("begin insert tx");
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) \
             VALUES ($1::uuid, $2::uuid, 'IndexerCreated', 'CDSJ2VM6UWA6DWE67OTHUX2TD4JILQRO7Q2V2CBGAYLS73JKYKVDUG2A', $3, false, now()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(tr_id)
        .bind(org_id)
        .bind(format!("0x{}", "99".repeat(32)))
        .execute(&mut *tx)
        .await
        .expect("insert treasury");
        tx.commit().await.unwrap();

        assert!(!backend.store.read().unwrap().treasuries.contains_key(tr_id));
        let merged = pg
            .refresh_org_projection(&auth, &backend, org_id)
            .await
            .expect("refresh org projection");
        assert!(merged >= 1);
        assert!(backend.store.read().unwrap().treasuries.contains_key(tr_id));
        assert!(backend.store.read().unwrap().orgs.contains_key(other_org));
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_hydrate_loads_only_newest_balance_observation() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = PgStore::connect(&db_url).await.expect("connect pg");
        pg.ensure_schema().await.expect("apply migrations");

        let org = "00000000-0000-4000-8000-0000000000c1";
        let tr = "00000000-0000-4000-8000-0000000002c1";
        let acc = "00000000-0000-4000-8000-0000000003c1";
        let mut backend = BackendState::empty();
        backend.pg = Some(pg.clone());
        backend.seed_org(org, "Org Balance", "2026-12-17T00:00:00Z");
        backend.seed_treasury(
            Treasury {
                id: tr.to_owned(),
                org_id: org.to_owned(),
                name: "Balance Treasury".to_owned(),
                contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                epoch: format!("0x{}", "c1".repeat(32)),
                paused: false,
                created_at: "2026-12-17T00:00:00Z".to_owned(),
            },
            vec![],
            vec![],
        );
        backend.seed_account(AccountBinding {
            id: acc.to_owned(),
            org_id: org.to_owned(),
            treasury_id: tr.to_owned(),
            network: NetworkId::StellarTestnet,
            address: "GA7QYNF7SOWQ3GLR2BGMZEHXAVIRZA4KVWLTJJFC7MGXUA74P7UJVSGZ".to_owned(),
            verified_at: "2026-12-17T00:00:00Z".to_owned(),
            enabled: true,
        });
        pg.sync_from_backend(&backend).await.expect("sync");

        let observe = |height: u32| {
            sqlx::query(
                "INSERT INTO orb_balance_observation (id, org_id, treasury_id, account_id, asset, height, block_hash, observed, observed_at) \
                 VALUES (gen_random_uuid(), $1::uuid, $2::uuid, $3::uuid, 'usdc', $4, $5, $4, now())",
            )
            .bind(org)
            .bind(tr)
            .bind(acc)
            .bind(i64::from(height))
            .bind(format!("0x{height:064x}"))
            .execute(pg.pool())
        };
        observe(1).await.expect("insert observation");
        // The hydrate count spans every org and other tests insert concurrently, so look for one
        // quiet window where another observation of this account adds nothing to it.
        let mut recovered = BackendState::empty();
        let mut unchanged = false;
        for height in (2..40u32).step_by(2) {
            let before = pg
                .hydrate_store(&BackendState::empty())
                .await
                .expect("hydrate");
            observe(height).await.expect("insert observation");
            observe(height + 1).await.expect("insert observation");
            recovered = BackendState::empty();
            if pg.hydrate_store(&recovered).await.expect("hydrate") == before {
                unchanged = true;
                break;
            }
        }
        assert!(unchanged, "older balance observations were hydrated too");
        let newest: i64 = sqlx::query_scalar(
            "SELECT max(height)::bigint FROM orb_balance_observation WHERE account_id = $1::uuid",
        )
        .bind(acc)
        .fetch_one(pg.pool())
        .await
        .expect("newest height");
        let store = recovered.store.read().unwrap();
        let key = (org.to_owned(), acc.to_owned(), "usdc".to_owned());
        assert_eq!(store.balances[&key].obs.observed, newest.to_string());
    }

    #[test]
    fn f3_canonical_role_resolution_uses_finalized_prep_and_g_address_fallback_never_uuid() {
        let admin_g = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        let op_g = "GA7QYNF7SOWQ3GLR2BGMZEHXAVIRZA4KVWLTJJFC7MGXUA74P7UJVSGZ";
        let bad_uuid = "00000000-0000-4000-8000-000000000111";

        assert!(is_valid_stellar_g_address(admin_g));
        assert!(!is_valid_stellar_g_address(bad_uuid));
        assert!(!is_valid_stellar_g_address(
            "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ"
        ));
        assert!(!is_valid_stellar_g_address(
            "0x1111111111111111111111111111111111111111"
        ));

        let org_id = "00000000-0000-4000-8000-000000000001";
        let tr_prep = "00000000-0000-4000-8000-000000000010";
        let tr_fallback = "00000000-0000-4000-8000-000000000011";

        let users = [
            User {
                id: bad_uuid.to_owned(),
                org_id: org_id.to_owned(),
                wallet: admin_g.to_owned(),
                role: Role::Admin,
                enabled: true,
            },
            User {
                id: "00000000-0000-4000-8000-000000000112".to_owned(),
                org_id: org_id.to_owned(),
                wallet: op_g.to_owned(),
                role: Role::Operator,
                enabled: true,
            },
            User {
                id: "00000000-0000-4000-8000-000000000113".to_owned(),
                org_id: org_id.to_owned(),
                wallet: "0x1111111111111111111111111111111111111111".to_owned(),
                role: Role::Operator,
                enabled: true,
            },
        ];

        let mut finalized = extract_finalized_create_treasury_roles(vec![(
            "prep-1".to_owned(),
            serde_json::json!({
                "kind": "CREATE_TREASURY",
                "treasury_id": tr_prep,
                "admins": [admin_g, bad_uuid],
                "operators": []
            }),
        )]);
        let _ = &mut finalized;

        // Authoritative finalized prep sets explicit admins & empty operators without leaking fallback operators.
        let (a1, o1) = resolve_treasury_roles(org_id, tr_prep, &finalized, users.iter());
        assert_eq!(a1, vec![admin_g.to_owned()]);
        assert!(o1.is_empty());

        // Fallback without prep uses canonical G-address u.wallet (never u.id UUID or 0x address).
        let (a2, o2) = resolve_treasury_roles(org_id, tr_fallback, &finalized, users.iter());
        assert_eq!(a2, vec![admin_g.to_owned()]);
        assert_eq!(o2, vec![op_g.to_owned()]);
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_f3_roles_monotonic_snapshot_and_expanded_refresh() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = PgStore::connect(&db_url).await.expect("connect pg");
        pg.ensure_schema().await.expect("ensure schema");

        let org_id = "00000000-0000-4000-8000-00000000f310";
        let user_id = "00000000-0000-4000-8000-00000000f311";
        let tr_id = "00000000-0000-4000-8000-00000000f312";
        let pol_id = "00000000-0000-4000-8000-00000000f313";
        let prep_ct_id = "00000000-0000-4000-8000-00000000f314";
        let prep_pol_id = "00000000-0000-4000-8000-00000000f315";
        let admin_g = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        let contract_c = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        let epoch_f3 = format!("0x{}", "f3".repeat(32));

        let mut backend = BackendState::empty();
        backend.pg = Some(pg.clone());
        backend.seed_org(org_id, "F3 Live Org", "2026-12-20T00:00:00Z");
        backend.seed_user(User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: admin_g.to_owned(),
            role: Role::Admin,
            enabled: true,
        });
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "F3 T".to_owned(),
                contract: contract_c.to_owned(),
                epoch: epoch_f3.clone(),
                paused: false,
                created_at: "2026-12-20T00:00:00Z".to_owned(),
            },
            vec![admin_g.to_owned()],
            vec![],
        );
        backend.seed_policy(PolicyVersion {
            id: pol_id.to_owned(),
            org_id: org_id.to_owned(),
            treasury_id: tr_id.to_owned(),
            version: 1,
            rules: Rules {
                start: "2026-12-01T00:00:00Z".to_owned(),
                end: "2030-01-01T00:00:00Z".to_owned(),
                asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
                beneficiaries: vec!["0x1111111111111111111111111111111111111111".to_owned()],
                actions: vec![Action::ReferenceDeposit],
                per_intent: "10000000".to_owned(),
                daily: "10000000".to_owned(),
                exposure: "10000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "1000000".to_owned(),
                minimum: "100".to_owned(),
                threshold: 1,
                approvers: vec![admin_g.to_owned()],
            },
            digest: format!("0x{}", "31".repeat(32)),
            state: PolicyState::Draft,
        });
        pg.sync_from_backend(&backend).await.expect("initial sync");

        // Indexer finalizes CREATE_TREASURY + ACTIVATE_POLICY in PG while API memory is still Draft.
        let mut idx_tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *idx_tx)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, action_payload, projection_state) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $3::uuid, 'CREATE', $4, 'stellar:testnet', $5, $6, 'XDR'::bytea, now() + interval '1h', $7, true, 'FINALIZED', 'CREATE_TREASURY', $8::jsonb, 'APPLIED') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(prep_ct_id)
        .bind(org_id)
        .bind(tr_id)
        .bind(admin_g)
        .bind(format!("0x{}", "41".repeat(32)))
        .bind(&[0x41u8; 32][..])
        .bind(format!("0x{}", "42".repeat(32)))
        .bind(serde_json::json!({
            "kind": "CREATE_TREASURY",
            "treasury_id": tr_id,
            "name": "F3 T",
            "contract": contract_c,
            "epoch": epoch_f3,
            "admins": [admin_g],
            "operators": []
        }))
        .execute(&mut *idx_tx)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, tx_hash, closed, status, action_kind, action_payload, projection_state) \
             VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, 'ACTIVATE', $5, 'stellar:testnet', $6, $7, 'XDR'::bytea, now() + interval '1h', $8, true, 'FINALIZED', 'ACTIVATE_POLICY', $9::jsonb, 'APPLIED') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(prep_pol_id)
        .bind(org_id)
        .bind(pol_id)
        .bind(tr_id)
        .bind(admin_g)
        .bind(format!("0x{}", "43".repeat(32)))
        .bind(&[0x43u8; 32][..])
        .bind(format!("0x{}", "44".repeat(32)))
        .bind(serde_json::json!({
            "kind": "ACTIVATE_POLICY",
            "treasury_id": tr_id,
            "policy_id": pol_id,
            "digest": format!("0x{}", "31".repeat(32))
        }))
        .execute(&mut *idx_tx)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE orb_policy_version SET state = 'ACTIVE' WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(pol_id)
        .execute(&mut *idx_tx)
        .await
        .unwrap();
        idx_tx.commit().await.unwrap();

        // Syncing stale Draft memory MUST NOT overwrite PG's indexer-applied ACTIVE policy.
        pg.sync_from_backend(&backend)
            .await
            .expect("monotonic sync");
        let db_pol_state: String = sqlx::query_scalar(
            "SELECT state FROM orb_policy_version WHERE org_id = $1::uuid AND id = $2::uuid",
        )
        .bind(org_id)
        .bind(pol_id)
        .fetch_one(pg.pool())
        .await
        .unwrap();
        assert_eq!(db_pol_state, "ACTIVE");

        // refresh_org_projection updates memory to ACTIVE and populates canonical G-address roles.
        let auth = crate::auth::AuthState::empty("http://localhost:3000");
        pg.refresh_org_projection(&auth, &backend, org_id)
            .await
            .expect("refresh projection");
        {
            let guard = backend.store.read().unwrap();
            assert_eq!(guard.policies[pol_id].policy.state, PolicyState::Active);
            assert_eq!(guard.treasuries[tr_id].admins, vec![admin_g.to_owned()]);
        }

        // Restart hydrate_store also preserves canonical G-addresses (never UUIDs).
        let mut restarted = BackendState::empty();
        restarted.connect_pg(&db_url).await.expect("hydrate");
        let r_guard = restarted.store.read().unwrap();
        assert_eq!(r_guard.treasuries[tr_id].admins, vec![admin_g.to_owned()]);
    }
}
