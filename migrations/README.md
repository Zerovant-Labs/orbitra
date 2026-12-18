# Orbitra PostgreSQL 17 Migrations

This directory contains the authoritative SQL migrations for Orbitra on PostgreSQL 17. All migrations are self-contained and applied in lexical order with `ON_ERROR_STOP=1`.

## Migration Catalogue

1. `0001_foundation.sql`
   - Idempotently creates the restricted `orbitra_runtime` role (`NOLOGIN`, no `SUPERUSER`, no `BYPASSRLS`, no `CREATEROLE`, no `CREATEDB`).
   - Creates all `34` relational tables in `public`, including tenant-leading pagination/lookup indexes, composite unique constraints, and partial unique indexes.
   - Enables and forces Row-Level Security (`ENABLE ROW LEVEL SECURITY` + `FORCE ROW LEVEL SECURITY`) with a `tenant` policy bound to `nullif(current_setting('orbitra.org', true), '')::uuid` on all `34` tables.
   - Grants least-privilege runtime permissions (`SELECT`, and scoped `INSERT`/`UPDATE` where required; no `DELETE` or `TRUNCATE`) to `orbitra_runtime`.

2. `0002_projection.sql`
   - Creates the `orb_balance_projection` view with `WITH (security_invoker = true)` so tenant RLS policies execute under the calling runtime role.
   - Aggregates the latest `orb_balance_observation`, active `HELD` reservations (`orb_reservation`), in-flight intents (`orb_intent` joined with `orb_quote`), and finalized receipts (`orb_receipt`) per `(org_id, treasury_id, account_id, asset)`.
   - Grants read access on `orb_balance_projection` to `orbitra_runtime`.

## Applying Migrations Manually

Run both files in order against a fresh PostgreSQL 17 database using a migration role:

```sh
psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f migrations/0001_foundation.sql
psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f migrations/0002_projection.sql
```

## Verification Scripts

### Schema, RLS, and Live SQLx Tests (`scripts/test-db.sh`)

```sh
bash scripts/test-db.sh
```

- Boots a disposable PostgreSQL 17 instance (host PostgreSQL 17 if available, otherwise pinned Docker image `postgres:17.12-bookworm`).
- Applies `migrations/0001_foundation.sql` and `migrations/0002_projection.sql` with `ON_ERROR_STOP=1`.
- Verifies all `34/34` tables exist, have `relrowsecurity = true` and `relforcerowsecurity = true`, have tenant RLS policies, `orb_balance_projection` uses `security_invoker=true`, and `orbitra_runtime` is non-privileged.
- Runs a live cross-tenant isolation probe under `SET LOCAL ROLE orbitra_runtime`.
- Exports `ORBITRA_TEST_DATABASE_URL` against fresh databases and executes `cargo test --locked -p orbitra-api live_pg -- --ignored` and `cargo test --locked -p orbitra-indexer live_pg -- --ignored`.

### End-to-End Real Backup and Restore Check (`scripts/restore-check.sh`)

```sh
bash scripts/restore-check.sh
```

- Unsets `ORBITRA_RESTORE_MOCK` and boots two disposable PostgreSQL 17 instances (source cluster and clean target cluster).
- Applies `migrations/0001_foundation.sql` and `migrations/0002_projection.sql` to source and seeds multi-tenant rows across core and operational tables.
- Runs real `infra/backend/restore.sh backup`, `verify`, negative tamper tests (asserting `verify` and `restore` both reject corrupted dumps), `restore` into the empty target cluster, and `resume-checkpoint`.
- Verifies `34/34` table row counts, `34/34` forced RLS policies, `orb_balance_projection`, `orb_indexer_checkpoint`, and cross-tenant `orbitra_runtime` isolation on the restored instance.
