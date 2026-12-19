-- Orbitra R3 Migration 0005: Indexer Observations and Dead Letter Queue
-- Additive migration applied in lexical order after 0004_r3_preparations.sql.
-- Strict invariants: FORCE ROW LEVEL SECURITY + tenant USING/WITH CHECK policy on every table,
-- least-privilege grants to orbitra_runtime (no DELETE/TRUNCATE), tenant-composite FKs.

BEGIN;

-- 1. Extend orb_indexer_checkpoint additively for real lag, gap, and failure tracking.
ALTER TABLE orb_indexer_checkpoint
  ADD COLUMN IF NOT EXISTS finalized_height numeric(38,0)
    CHECK (finalized_height IS NULL OR finalized_height >= 0),
  ADD COLUMN IF NOT EXISTS cursor_gap_detected boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS consecutive_failures integer NOT NULL DEFAULT 0
    CHECK (consecutive_failures >= 0),
  ADD COLUMN IF NOT EXISTS last_error_code text
    CHECK (last_error_code IS NULL OR length(last_error_code) BETWEEN 1 AND 128);

CREATE INDEX IF NOT EXISTS orb_indexer_checkpoint_degraded_idx
  ON orb_indexer_checkpoint (org_id, network, updated_at)
  WHERE cursor_gap_detected OR consecutive_failures > 0;

-- 2. Create orb_dead_letter for terminal OUTBOX and INDEXER failures (redacted details only).
CREATE TABLE IF NOT EXISTS orb_dead_letter (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  source_queue text NOT NULL CHECK (source_queue IN ('OUTBOX', 'INDEXER')),
  job_id uuid,
  topic text NOT NULL CHECK (length(topic) BETWEEN 1 AND 256),
  attempts integer NOT NULL CHECK (attempts >= 0),
  error_code text NOT NULL CHECK (length(error_code) BETWEEN 1 AND 128),
  redacted_detail text CHECK (redacted_detail IS NULL OR length(redacted_detail) BETWEEN 1 AND 2048),
  occurred_at timestamptz NOT NULL DEFAULT now(),
  resolved_at timestamptz,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id, id)
);

CREATE INDEX IF NOT EXISTS orb_dead_letter_page
  ON orb_dead_letter (org_id, row_no, id);

CREATE INDEX IF NOT EXISTS orb_dead_letter_unresolved_idx
  ON orb_dead_letter (org_id, source_queue, occurred_at DESC)
  WHERE resolved_at IS NULL;

CREATE INDEX IF NOT EXISTS orb_dead_letter_job_idx
  ON orb_dead_letter (org_id, source_queue, job_id)
  WHERE job_id IS NOT NULL;

ALTER TABLE orb_dead_letter ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_dead_letter FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_dead_letter;
CREATE POLICY tenant ON orb_dead_letter
  USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid)
  WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);

GRANT SELECT, INSERT, UPDATE(resolved_at) ON orb_dead_letter TO orbitra_runtime;

-- 3. Add explicit WITH CHECK to legacy orb_fact_link tenant policy (0001 line 692 omitted it).
DROP POLICY IF EXISTS tenant ON orb_fact_link;
CREATE POLICY tenant ON orb_fact_link
  USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid)
  WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);

GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
