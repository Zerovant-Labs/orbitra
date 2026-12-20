-- Orbitra R3 Migration 0007: Canonical Treasury Role & Discovery Indexes
-- Additive, zero-breaking index migration applied after 0006_r3_durable_actions.sql.
-- Preserves FORCE RLS and orbitra_runtime grants across all tables.

BEGIN;

-- Fast org-scoped lookup of finalized CREATE_TREASURY / governance preparations
-- ordered deterministically by (updated_at ASC, id ASC).
CREATE INDEX IF NOT EXISTS idx_orb_preparation_org_applied_kind
  ON orb_preparation (org_id, action_kind, updated_at ASC, id ASC)
  WHERE projection_state = 'APPLIED';

-- Fast treasury-scoped lookup inside sync_org_snapshot WHERE NOT EXISTS guards.
CREATE INDEX IF NOT EXISTS idx_orb_preparation_org_treasury_applied
  ON orb_preparation (org_id, (action_payload->>'treasury_id'), action_kind)
  WHERE projection_state = 'APPLIED';

-- Fast keyset pagination in orbitra-indexer org discovery (ORDER BY created_at ASC, id ASC).
CREATE INDEX IF NOT EXISTS idx_orb_organization_created_id
  ON orb_organization (created_at ASC, id ASC);

COMMIT;
