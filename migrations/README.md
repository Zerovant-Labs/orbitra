# Orbitra PostgreSQL 17 Migrations

This directory contains the authoritative SQL migrations for Orbitra on PostgreSQL 17. All migrations are self-contained and applied in lexical order with `ON_ERROR_STOP=1`.

## Migration Catalogue

1. `0001_foundation.sql`
   - Idempotently creates the restricted `orbitra_runtime` role (`NOLOGIN`, no `SUPERUSER`, no `BYPASSRLS`, no `CREATEROLE`, no `CREATEDB`).
   - Creates all `34` relational tables in `public`, including tenant-leading pagination/lookup indexes, composite unique constraints, and partial unique indexes.
   - Enables and forces Row-Level Security (`ENABLE ROW LEVEL SECURITY` + `FORCE ROW LEVEL SECURITY`) with a `tenant` policy bound to `nullif(current_setting('orbitra.org', true), '')::uuid` on all `34` tables.
   - Grants least-privilege runtime permissions (`SELECT`, and scoped `INSERT`/`UPDATE` where required; no `DELETE` or `TRUNCATE`) to `orbitra_runtime`.

2. `0002_projection.sql`
   - Creates `orb_balance_projection`, `orb_intent_timeline_projection`, and `orb_outbox_queue_projection` with `WITH (security_invoker = true)` so tenant RLS policies execute under the calling runtime role.
   - Grants read access on all projection views to `orbitra_runtime`.

3. `0003_r3_auth.sql`
   - Adds `orb_invitation` and `orb_account_link_challenge` with forced RLS and explicit `USING` + `WITH CHECK` tenant policies.
   - Extends `orb_challenge` and `orb_session` additively, marks legacy sessions without `csrf_hash` as `R2_LEGACY` (`revoked = true`), and enforces `WITH CHECK` on `orb_challenge`.

4. `0004_r3_preparations.sql`
   - Adds `orb_broadcast_lease` with forced RLS and explicit `USING` + `WITH CHECK`.
   - Extends `orb_preparation` (`UNIQUE (org_id, id)`, status/encoding/error columns, explicit `WITH CHECK`) and `orb_idempotency` (method/path/http_status/response_body_json).

5. `0005_r3_observations.sql`
   - Adds `orb_dead_letter` with forced RLS and explicit `USING` + `WITH CHECK`.
   - Extends `orb_indexer_checkpoint` with `finalized_height`, `cursor_gap_detected`, `consecutive_failures`, and `last_error_code`.

Final public schema count: `38` base tables (`38/38` forced RLS with explicit `WITH CHECK`) and `3` `security_invoker=true` views.

## Applying Migrations Manually

Run all files in lexical order against a fresh PostgreSQL 17 database using a migration role:

```sh
psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f migrations/0001_foundation.sql
psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f migrations/0002_projection.sql
psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f migrations/0003_r3_auth.sql
psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f migrations/0004_r3_preparations.sql
psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f migrations/0005_r3_observations.sql
```

## Verification Scripts

### Schema, RLS, and Live SQLx Tests (`scripts/test-db.sh`)

```sh
bash scripts/test-db.sh
```

- Boots a disposable PostgreSQL 17 instance (host PostgreSQL 17 if available, otherwise pinned Docker image `postgres:17.12-bookworm`).
- Applies `migrations/0001_foundation.sql` through `migrations/0005_r3_observations.sql` with `ON_ERROR_STOP=1`.
- Verifies all `38/38` tables exist, have `relrowsecurity = true` and `relforcerowsecurity = true`, have tenant RLS policies with explicit `WITH CHECK`, `orb_balance_projection` uses `security_invoker=true`, and `orbitra_runtime` is non-privileged.
- Runs a live cross-tenant isolation probe under `SET LOCAL ROLE orbitra_runtime`.
- Exports `ORBITRA_TEST_DATABASE_URL` against fresh databases and executes `cargo test --locked -p orbitra-api live_pg -- --ignored` and `cargo test --locked -p orbitra-indexer live_pg -- --ignored`.

### End-to-End Real Backup and Restore Check (`scripts/restore-check.sh`)

```sh
bash scripts/restore-check.sh
```

- Unsets `ORBITRA_RESTORE_MOCK` and boots two disposable PostgreSQL 17 instances (source cluster and clean target cluster).
- Applies `migrations/0001_foundation.sql` through `migrations/0005_r3_observations.sql` to source and seeds multi-tenant rows across core and operational tables.
- Runs real `infra/backend/restore.sh backup`, `verify`, negative tamper tests (asserting `verify` and `restore` both reject corrupted dumps), `restore` into the empty target cluster, and `resume-checkpoint`.
- Verifies `38/38` table row counts, `38/38` forced RLS policies, `orb_balance_projection`, `orb_indexer_checkpoint`, and cross-tenant `orbitra_runtime` isolation on the restored instance.
