-- Orbitra R4 Migration 0008: durable inbox evidence link for rewind (A61, REL-11/REL-12).
-- Additive: old readers keep working (new orb_inbox columns are nullable; no table, column drop or retype).
-- No new table: rewind facts are append-only rows in orb_ledger_entry, orb_audit_event and orb_incident.
-- Rollback = stop writing the new columns; data, prior readers, holds and claims stay in place.

BEGIN;

-- orb_inbox learns which evidence, block and subject each observation produced, so a rewind finds every
-- effect of a removed observation without guessing. Nullable: pre-0008 rows stay valid (rewind fails
-- closed on them with REWIND_LEGACY_INBOX_ROW instead of guessing).
ALTER TABLE orb_inbox
  ADD COLUMN IF NOT EXISTS evidence_digest text
    CHECK (evidence_digest IS NULL OR evidence_digest ~ '^0x[a-f0-9]{64}$'),
  ADD COLUMN IF NOT EXISTS block_hash text
    CHECK (block_hash IS NULL OR block_hash ~ '^0x[a-f0-9]{64}$'),
  ADD COLUMN IF NOT EXISTS subject_id uuid,
  ADD COLUMN IF NOT EXISTS treasury_id uuid;

CREATE INDEX IF NOT EXISTS orb_inbox_height_idx ON orb_inbox (org_id, network, height);

COMMIT;
