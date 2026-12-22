-- Orbitra R4 Migration 0014: review fixes (APIfix). Idempotent; no new tables, no column changes.
-- A payee control proof is accepted once per organization (not once across all tenants, which leaked
-- cross-tenant proof reuse and let one tenant block another). Rollback = recreate the global index.

BEGIN;

DROP INDEX IF EXISTS orb_payee_proof_once;
CREATE UNIQUE INDEX IF NOT EXISTS orb_payee_proof_once_org
  ON orb_payee (org_id, proof_digest) WHERE proof_digest IS NOT NULL;

COMMIT;
