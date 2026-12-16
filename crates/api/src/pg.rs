use crate::treasury::{
    derive_scoped_hash, network_str, parse_canonical_amount, parse_hex32, parse_uuid_bytes,
    route_code, action_code, AccountRow, AuditRow, BackendConfig, BackendState, BackendStore,
    BalanceObsRow, DelegationRow, IntentAggregate, LedgerRow, PolicyRow, QuoteRow, TreasuryRow,
    DEFAULT_EPOCH_HEX, SEPOLIA_CHAIN_ID, ZERO_HASH,
};
use orbitra_rail_common::{
    AccountBinding, Action, Approval, ApprovalState, AuditEvent, BalanceObservation, BoundIntent,
    Bucket, Delegation, Id, Intent, LedgerEntry, Machine, NetworkId, Organization, PolicyState,
    PolicyVersion, Quote, Reservation, ReservationState, Role, RouteId, Rules, Status, Transition,
    Treasury, User,
};
use serde::{de::DeserializeOwned, Serialize};
use sqlx::{postgres::PgPoolOptions, PgPool, Postgres, Row, Transaction};
use std::collections::{BTreeMap, BTreeSet};

const MIGRATION_0001_SQL: &str = include_str!("../../../migrations/0001_foundation.sql");
const MIGRATION_0002_SQL: &str = include_str!("../../../migrations/0002_projection.sql");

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

async fn normalize_tx(
    tx: &mut Transaction<'_, Postgres>,
    org_id: &str,
) -> Result<(), String> {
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

    pub async fn ensure_schema(&self) -> Result<(), String> {
        let existing: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('public.orb_organization')::text")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| format!("schema check failed: {e}"))?;
        if existing.is_none() {
            sqlx::raw_sql(MIGRATION_0001_SQL)
                .execute(&self.pool)
                .await
                .map_err(|e| format!("apply 0001_foundation.sql failed: {e}"))?;
            sqlx::raw_sql(MIGRATION_0002_SQL)
                .execute(&self.pool)
                .await
                .map_err(|e| format!("apply 0002_projection.sql failed: {e}"))?;
        }
        Ok(())
    }

    pub async fn bootstrap_org(&self, org: &Organization) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO orb_organization (id, name, created_at) \
             VALUES ($1::uuid, $2, $3::timestamptz) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&org.id)
        .bind(&org.name)
        .bind(&org.created_at)
        .execute(&self.pool)
        .await
        .map_err(|e| format!("bootstrap_org {}: {e}", org.id))?;
        Ok(())
    }

    pub async fn bootstrap_user(&self, user: &User) -> Result<(), String> {
        let role = enum_to_db_str(&user.role)?;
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
        .execute(&self.pool)
        .await
        .map_err(|e| format!("bootstrap_user {}: {e}", user.id))?;
        Ok(())
    }

    pub async fn sync_from_backend(&self, backend: &BackendState) -> Result<(), String> {
        let (orgs, users, snapshot_by_org) = {
            let guard = backend.store.read().map_err(|_| "backend read lock poisoned".to_owned())?;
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
            self.sync_org_snapshot(&org_id, &snap).await?;
        }
        Ok(())
    }

    async fn sync_org_snapshot(&self, org_id: &str, snap: &OrgSnapshot) -> Result<(), String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("begin sync tx: {e}"))?;
        normalize_tx(&mut tx, org_id).await?;

        for row in &snap.treasuries {
            let t = &row.treasury;
            sqlx::query(
                "INSERT INTO orb_treasury (id, org_id, name, contract, epoch, paused, created_at) \
                 VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6, $7::timestamptz) \
                 ON CONFLICT (id) DO UPDATE SET paused = EXCLUDED.paused",
            )
            .bind(&t.id)
            .bind(&t.org_id)
            .bind(&t.name)
            .bind(&t.contract)
            .bind(ensure_hex32_str(&t.epoch, b"EPOCH"))
            .bind(t.paused)
            .bind(&t.created_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_treasury {}: {e}", t.id))?;
        }

        for row in &snap.accounts {
            let a = &row.binding;
            let net = enum_to_db_str(&a.network)?;
            sqlx::query(
                "INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6::timestamptz, $7) \
                 ON CONFLICT (id) DO UPDATE SET enabled = EXCLUDED.enabled",
            )
            .bind(&a.id)
            .bind(&a.org_id)
            .bind(&a.treasury_id)
            .bind(&net)
            .bind(&a.address)
            .bind(&a.verified_at)
            .bind(a.enabled)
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
            let rules_json = serde_json::to_string(&p.rules).map_err(|e| format!("rules json: {e}"))?;
            sqlx::query(
                "INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5::jsonb, $6, $7) \
                 ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state",
            )
            .bind(&p.id)
            .bind(&p.org_id)
            .bind(&p.treasury_id)
            .bind(i32::try_from(p.version).unwrap_or(1))
            .bind(&rules_json)
            .bind(ensure_hex32_str(&p.digest, b"POLICY_DIGEST"))
            .bind(&state)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_policy_version {}: {e}", p.id))?;
        }

        for row in &snap.delegations {
            let d = &row.delegation;
            let route = enum_to_db_str(&d.route)?;
            sqlx::query(
                "INSERT INTO orb_delegation (id, org_id, treasury_id, user_id, route, asset, cap, expires_at, revoked) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6, $7::numeric(38,0), $8::timestamptz, $9) \
                 ON CONFLICT (id) DO UPDATE SET revoked = EXCLUDED.revoked",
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
            sqlx::query(
                "INSERT INTO orb_intent (id, org_id, treasury_id, quote_id, policy_id, proposer_id, nonce, digest, deadline, status, revision) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid, $6::uuid, $7, $8, $9::timestamptz, $10, $11) \
                 ON CONFLICT (id) DO UPDATE SET status = EXCLUDED.status, revision = EXCLUDED.revision",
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
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("upsert orb_intent {}: {e}", i.id))?;

            for ap in agg.approvals.values() {
                let state = enum_to_db_str(&ap.state)?;
                sqlx::query(
                    "INSERT INTO orb_approval (id, org_id, intent_id, user_id, digest, expiry, state) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5, $6::timestamptz, $7) \
                     ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state",
                )
                .bind(&ap.id)
                .bind(&ap.org_id)
                .bind(&ap.intent_id)
                .bind(&ap.user_id)
                .bind(ensure_hex32_str(&ap.digest, b"APPROVAL_DIGEST"))
                .bind(&ap.expiry)
                .bind(&state)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("upsert orb_approval {}: {e}", ap.id))?;
            }

            if let Some(res) = &agg.reservation {
                let state = enum_to_db_str(&res.state)?;
                sqlx::query(
                    "INSERT INTO orb_reservation (id, org_id, intent_id, gross, asset, expires_at, state) \
                     VALUES ($1::uuid, $2::uuid, $3::uuid, $4::numeric(38,0), $5, $6::timestamptz, $7) \
                     ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state",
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

        for row in &snap.ledger {
            let le = &row.entry;
            let debit = enum_to_db_str(&le.debit)?;
            let credit = enum_to_db_str(&le.credit)?;
            sqlx::query(
                "INSERT INTO orb_ledger_entry (id, org_id, treasury_id, asset, debit, credit, amount, evidence_id, posting_key, occurred_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7::numeric(38,0), $8, $9, $10::timestamptz) \
                 ON CONFLICT (id) DO NOTHING",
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
        }

        for row in &snap.audit {
            let ae = &row.event;
            sqlx::query(
                "INSERT INTO orb_audit_event (id, org_id, treasury_id, actor, kind, evidence_id, previous, digest, trace_id, occurred_at) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, $9::uuid, $10::timestamptz) \
                 ON CONFLICT (id) DO NOTHING",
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

        tx.commit().await.map_err(|e| format!("commit sync tx: {e}"))?;
        Ok(())
    }

    pub async fn hydrate_store(&self, backend: &BackendState) -> Result<usize, String> {
        let org_rows = sqlx::query(
            "SELECT id::text, name, to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at \
             FROM orb_organization ORDER BY row_no ASC",
        )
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
            loaded.orgs.insert(id.clone(), Organization { id, name, created_at });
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

            let admins: Vec<String> = loaded
                .users
                .values()
                .filter(|u| u.org_id == org_id && u.role == Role::Admin && u.enabled)
                .map(|u| u.id.clone())
                .collect();
            let operators: Vec<String> = loaded
                .users
                .values()
                .filter(|u| u.org_id == org_id && u.role == Role::Operator && u.enabled)
                .map(|u| u.id.clone())
                .collect();

            let treasuries = sqlx::query(
                "SELECT id::text, org_id::text, name, contract, epoch, paused, \
                 to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, row_no \
                 FROM orb_treasury ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| format!("hydrate orb_treasury: {e}"))?;
            for r in treasuries {
                let row_no: i64 = r.get("row_no");
                let row_no_u = u64::try_from(row_no).unwrap_or(1);
                loaded.next_row_no = loaded.next_row_no.max(row_no_u);
                let id: String = r.get("id");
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
                        admins: admins.clone(),
                        operators: operators.clone(),
                        spend_suppressed: false,
                        lifetime_dispatched_by_asset: BTreeMap::new(),
                        daily_used_by_asset_day: BTreeMap::new(),
                    },
                );
            }

            let accounts = sqlx::query(
                "SELECT id::text, org_id::text, treasury_id::text, network, address, \
                 to_char(verified_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS verified_at, enabled, row_no \
                 FROM orb_account_binding ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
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
                    },
                );
            }

            let balances = sqlx::query(
                "SELECT id::text, org_id::text, treasury_id::text, account_id::text, asset, height::text, block_hash, observed::text, \
                 to_char(observed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS observed_at, row_no \
                 FROM orb_balance_observation ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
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
                    (obs.org_id.clone(), obs.account_id.clone(), obs.asset.clone()),
                    BalanceObsRow { row_no, obs },
                );
            }

            let policies = sqlx::query(
                "SELECT id::text, org_id::text, treasury_id::text, version, rules::text AS rules_json, digest, state, row_no \
                 FROM orb_policy_version ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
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
            }

            let delegations = sqlx::query(
                "SELECT id::text, org_id::text, treasury_id::text, user_id::text, route, asset, cap::text, \
                 to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, revoked, row_no \
                 FROM orb_delegation ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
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
                        grant_id: derive_scoped_hash(b"GRANT", &[&id]),
                    },
                );
            }

            let quotes = sqlx::query(
                "SELECT id::text, org_id::text, treasury_id::text, account_id::text, route, asset, gross::text, beneficiary, action, destination_asset, fee::text, fee_cap::text, native_asset, native_cap::text, minimum::text, \
                 to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expires_at, snapshot, row_no \
                 FROM orb_quote ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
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
                        quote_hash: derive_scoped_hash(b"QUOTE", &[&id, &q.snapshot]),
                        quote: q,
                        account_network,
                    },
                );
            }

            let intents = sqlx::query(
                "SELECT id::text, org_id::text, treasury_id::text, quote_id::text, policy_id::text, proposer_id::text, nonce, digest, \
                 to_char(deadline AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS deadline, status, revision, row_no \
                 FROM orb_intent ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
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
                let bound = reconstruct_bound_intent(&intent, &loaded, &backend.config);
                loaded.intents.insert(
                    id,
                    IntentAggregate {
                        row_no,
                        intent,
                        bound,
                        assisted_funding: false,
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
                    },
                );
            }

            let approvals = sqlx::query(
                "SELECT id::text, org_id::text, intent_id::text, user_id::text, digest, \
                 to_char(expiry AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS expiry, state \
                 FROM orb_approval ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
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
                 FROM orb_reservation ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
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
                 FROM orb_transition ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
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

            let ledger_rows = sqlx::query(
                "SELECT id::text, org_id::text, treasury_id::text, asset, debit, credit, amount::text, evidence_id, posting_key, \
                 to_char(occurred_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS occurred_at, row_no \
                 FROM orb_ledger_entry ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| format!("hydrate orb_ledger_entry: {e}"))?;
            for r in ledger_rows {
                let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
                loaded.next_row_no = loaded.next_row_no.max(row_no);
                let debit: Bucket = enum_from_db_str(r.get::<&str, _>("debit"))?;
                let credit: Bucket = enum_from_db_str(r.get::<&str, _>("credit"))?;
                let org: String = r.get("org_id");
                let pkey: String = r.get("posting_key");
                loaded.ledger_posting_keys.insert((org.clone(), pkey.clone()));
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
            }

            let audit_rows = sqlx::query(
                "SELECT id::text, org_id::text, treasury_id::text, actor, kind, evidence_id, previous, digest, trace_id::text, \
                 to_char(occurred_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS occurred_at, row_no \
                 FROM orb_audit_event ORDER BY row_no ASC",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| format!("hydrate orb_audit_event: {e}"))?;
            for r in audit_rows {
                let row_no = u64::try_from(r.get::<i64, _>("row_no")).unwrap_or(1);
                loaded.next_row_no = loaded.next_row_no.max(row_no);
                let org: String = r.get("org_id");
                let tid: String = r.get("treasury_id");
                let digest: String = r.get("digest");
                loaded.audit_heads.insert((org.clone(), tid.clone()), digest.clone());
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
            }

            tx.commit().await.map_err(|e| format!("commit hydrate tx: {e}"))?;
        }

        let count = loaded.orgs.len();
        let mut guard = backend.store.write().map_err(|_| "backend write lock poisoned".to_owned())?;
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
        let leaked_treasuries: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM orb_treasury WHERE org_id = $1::uuid",
        )
        .bind(org_b)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| format!("rls treasury query: {e}"))?;
        let leaked_intents: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM orb_intent WHERE org_id = $1::uuid",
        )
        .bind(org_b)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| format!("rls intent query: {e}"))?;
        let _proj_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM orb_balance_projection",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| format!("rls balance_projection query: {e}"))?;
        tx.commit().await.map_err(|e| format!("commit rls tx: {e}"))?;
        Ok(leaked_treasuries == 0 && leaked_intents == 0)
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
    ledger: Vec<LedgerRow>,
    audit: Vec<AuditRow>,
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

        Self {
            treasuries,
            accounts,
            balances,
            policies,
            delegations,
            quotes,
            intents,
            ledger,
            audit,
        }
    }
}

fn reconstruct_bound_intent(
    intent: &Intent,
    store: &BackendStore,
    config: &BackendConfig,
) -> BoundIntent {
    let t_row = store.treasuries.get(&intent.treasury_id);
    let q_row = store.quotes.get(&intent.quote_id);
    let p_row = store.policies.get(&intent.policy_id);
    let proposer_wallet = store
        .users
        .get(&intent.proposer_id)
        .map(|u| u.wallet.clone())
        .unwrap_or_default();

    let epoch_hex = t_row
        .map(|t| t.treasury.epoch.as_str())
        .unwrap_or(DEFAULT_EPOCH_HEX);
    let network_tag = q_row
        .map(|q| network_str(&q.account_network))
        .unwrap_or("stellar:testnet");

    BoundIntent {
        epoch: parse_hex32(epoch_hex).unwrap_or([0u8; 32]),
        org: parse_uuid_bytes(&intent.org_id).unwrap_or([0u8; 16]),
        treasury: t_row
            .map(|t| t.treasury.contract.clone())
            .unwrap_or_default(),
        network_hash: parse_hex32(&derive_scoped_hash(b"NETWORK", &[network_tag])).unwrap_or([0u8; 32]),
        version: p_row.map(|p| p.policy.version).unwrap_or(1),
        policy_hash: p_row
            .and_then(|p| parse_hex32(&p.policy.digest))
            .unwrap_or([0u8; 32]),
        proposer: proposer_wallet,
        grant_id: parse_hex32(ZERO_HASH).unwrap_or([0u8; 32]),
        route: q_row.map(|q| route_code(&q.quote.route)).unwrap_or(1),
        chain_id: SEPOLIA_CHAIN_ID,
        source_asset: q_row.map(|q| q.quote.asset.clone()).unwrap_or_default(),
        destination_asset: q_row
            .map(|q| q.quote.destination_asset.clone())
            .unwrap_or_default(),
        gross: q_row
            .and_then(|q| parse_canonical_amount(&q.quote.gross).ok())
            .and_then(|v| i128::try_from(v).ok())
            .unwrap_or(0),
        beneficiary: q_row
            .and_then(|q| parse_evm_addr20(&q.quote.beneficiary))
            .unwrap_or([0u8; 20]),
        action: q_row.map(|q| action_code(&q.quote.action)).unwrap_or(1),
        handler: parse_evm_addr20(&config.reference_deposit_evm).unwrap_or([0u8; 20]),
        minimum: q_row
            .and_then(|q| parse_canonical_amount(&q.quote.minimum).ok())
            .and_then(|v| i128::try_from(v).ok())
            .unwrap_or(0),
        fee_cap: q_row
            .and_then(|q| parse_canonical_amount(&q.quote.fee_cap).ok())
            .and_then(|v| i128::try_from(v).ok())
            .unwrap_or(0),
        native_cap: q_row
            .and_then(|q| parse_canonical_amount(&q.quote.native_cap).ok())
            .and_then(|v| i128::try_from(v).ok())
            .unwrap_or(0),
        quote_hash: q_row
            .and_then(|q| parse_hex32(&q.quote_hash))
            .unwrap_or([0u8; 32]),
        nonce: parse_hex32(&intent.nonce).unwrap_or([0u8; 32]),
        deadline: 0,
    }
}

fn parse_evm_addr20(addr: &str) -> Option<[u8; 20]> {
    let raw = addr.strip_prefix("0x")?;
    if raw.len() != 40 {
        return None;
    }
    let bytes = raw.as_bytes();
    let mut out = [0u8; 20];
    for (idx, chunk) in bytes.chunks_exact(2).enumerate() {
        let hi = (chunk[0] as char).to_digit(16)? as u8;
        let lo = (chunk[1] as char).to_digit(16)? as u8;
        out[idx] = (hi << 4) | lo;
    }
    Some(out)
}

pub fn audit_chain_head(store: &BackendStore, org_id: &str, treasury_id: &str) -> Option<String> {
    store
        .audit_heads
        .get(&(org_id.to_owned(), treasury_id.to_owned()))
        .cloned()
}

pub fn distinct_table_count_in_migrations() -> usize {
    let mut seen = BTreeSet::new();
    for line in MIGRATION_0001_SQL.lines() {
        if let Some(rest) = line.strip_prefix("CREATE TABLE ") {
            if let Some(name) = rest.split([' ', '(']).next() {
                seen.insert(name);
            }
        }
    }
    seen.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_bundles_contain_all_34_tables_and_enum_roundtrips() {
        assert_eq!(distinct_table_count_in_migrations(), 34);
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
                epoch: DEFAULT_EPOCH_HEX.to_owned(),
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
                epoch: "0x2222222222222222222222222222222222222222222222222222222222222222".to_owned(),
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
        {
            let mut s = backend.store.write().unwrap();
            let row_no = s.alloc_row_no();
            s.quotes.insert(
                q_a.to_owned(),
                QuoteRow {
                    row_no,
                    quote: Quote {
                        id: q_a.to_owned(),
                        org_id: org_a.to_owned(),
                        treasury_id: tr_a.to_owned(),
                        account_id: acc_a.to_owned(),
                        route: RouteId::CctpStellarSepoliaUsdcV1,
                        asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                        gross: "10000000".to_owned(),
                        beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
                        action: Action::ReferenceDeposit,
                        destination_asset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238".to_owned(),
                        fee: "5000".to_owned(),
                        fee_cap: "100000".to_owned(),
                        native_asset: "stellar:testnet/native/XLM".to_owned(),
                        native_cap: "500000".to_owned(),
                        minimum: "990000".to_owned(),
                        expires_at: "2026-12-18T00:00:00Z".to_owned(),
                        snapshot: "0x4444444444444444444444444444444444444444444444444444444444444444".to_owned(),
                    },
                    quote_hash: "0x4444444444444444444444444444444444444444444444444444444444444444".to_owned(),
                    account_network: NetworkId::StellarTestnet,
                },
            );
        }

        pg.sync_from_backend(&backend).await.expect("sync to postgres");
        assert!(pg.verify_rls_isolation(org_a, org_b).await.expect("rls a->b"));
        assert!(pg.verify_rls_isolation(org_b, org_a).await.expect("rls b->a"));

        // Drop in-memory state and recover completely from PostgreSQL
        drop(backend);
        let mut recovered = BackendState::empty();
        recovered.connect_pg(&db_url).await.expect("reconnect & hydrate");
        let guard = recovered.store.read().unwrap();
        assert_eq!(guard.orgs.len(), 2);
        assert!(guard.treasuries.contains_key(tr_a));
        assert!(guard.treasuries.contains_key(tr_b));
        assert!(guard.policies.contains_key(pol_a));
        assert!(guard.quotes.contains_key(q_a));
        assert_eq!(guard.treasuries[tr_a].treasury.name, "Alpha Treasury");
    }
}
