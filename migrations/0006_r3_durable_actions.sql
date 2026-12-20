-- Orbitra R3 Migration 0006: Durable Typed Actions, Quarantine Backfill & Broadcast Safety
-- Additive migration applied in lexical order after 0005_r3_observations.sql.
-- Strict invariants: FORCE ROW LEVEL SECURITY + tenant USING/WITH CHECK policy,
-- least-privilege grants to orbitra_runtime (no DELETE/TRUNCATE), tenant-composite FKs.
-- Never infers PauseTreasury for pre-0006 untyped preparations.

BEGIN;

-- 1. Extend orb_preparation with immutable typed action columns and projection state.
ALTER TABLE orb_preparation
  ADD COLUMN IF NOT EXISTS action_version integer NOT NULL DEFAULT 1
    CHECK (action_version >= 1),
  ADD COLUMN IF NOT EXISTS action_kind text NOT NULL DEFAULT 'LEGACY_QUARANTINED'
    CHECK (action_kind IN (
      'CREATE_TREASURY',
      'ACTIVATE_POLICY',
      'REVOKE_POLICY',
      'CREATE_DELEGATION',
      'REVOKE_DELEGATION',
      'PAUSE_TREASURY',
      'RESUME_TREASURY',
      'APPROVE_FUNDING',
      'APPROVE_INTENT',
      'INTENT_PHASE',
      'INTENT_RETRY',
      'INTENT_RECLAIM',
      'LEGACY_QUARANTINED'
    )),
  ADD COLUMN IF NOT EXISTS action_payload jsonb
    CHECK (action_payload IS NULL OR jsonb_typeof(action_payload) = 'object'),
  ADD COLUMN IF NOT EXISTS action_digest text
    CHECK (action_digest IS NULL OR (length(action_digest) BETWEEN 1 AND 66 AND action_digest ~ '^0x[a-f0-9]{64}$')),
  ADD COLUMN IF NOT EXISTS projection_state text NOT NULL DEFAULT 'UNAPPLIED'
    CHECK (projection_state IN ('UNAPPLIED', 'APPLIED', 'QUARANTINED', 'FAILED')),
  ADD COLUMN IF NOT EXISTS verified_observation_id uuid,
  ADD COLUMN IF NOT EXISTS quarantine_reason text
    CHECK (quarantine_reason IS NULL OR length(quarantine_reason) BETWEEN 1 AND 256),
  ADD COLUMN IF NOT EXISTS reserved_subject_id uuid;

-- 2. Quarantine any pre-0006 preparation lacking typed action_payload.
-- Do NOT guess PauseTreasury, funding, delegation, or approval from subject_id/phase.
UPDATE orb_preparation
  SET action_kind = 'LEGACY_QUARANTINED',
      projection_state = 'QUARANTINED',
      quarantine_reason = COALESCE(quarantine_reason, 'pre_0006_untyped_preparation')
  WHERE action_payload IS NULL
    AND projection_state = 'UNAPPLIED';

-- 3. Keep typed action_kind consistent with quarantined/untyped state for future inserts.
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'orb_preparation_quarantine_payload_chk'
      AND conrelid = 'public.orb_preparation'::regclass
  ) THEN
    ALTER TABLE orb_preparation
      ADD CONSTRAINT orb_preparation_quarantine_payload_chk
      CHECK (
        action_kind = 'LEGACY_QUARANTINED'
        OR action_payload IS NOT NULL
      );
  END IF;
END
$$;

-- 4. Index non-intent preparations awaiting independent finality observation.
CREATE INDEX IF NOT EXISTS orb_preparation_observe_pending_idx
  ON orb_preparation (org_id, projection_state, updated_at)
  WHERE projection_state = 'UNAPPLIED' AND tx_hash IS NOT NULL;

CREATE INDEX IF NOT EXISTS orb_preparation_reserved_subject_idx
  ON orb_preparation (org_id, reserved_subject_id)
  WHERE reserved_subject_id IS NOT NULL;

-- 5. Confirm FORCE RLS + strict tenant USING/WITH CHECK policy remains enforced.
ALTER TABLE orb_preparation ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_preparation FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_preparation;
CREATE POLICY tenant ON orb_preparation
  USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid)
  WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);

-- 6. Narrow UPDATE grants for durable lease/outcome and observation projection.
GRANT UPDATE(
  tx_hash,
  closed,
  status,
  submitted_at,
  last_error_code,
  updated_at,
  treasury_id,
  projection_state,
  verified_observation_id,
  quarantine_reason
) ON orb_preparation TO orbitra_runtime;

GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
