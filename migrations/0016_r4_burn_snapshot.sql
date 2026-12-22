-- Orbitra R4 Migration 0016: durable pre-burn balance snapshot for live CCTP observation (CCTPsnap).
-- One row per dispatch preparation, written by the API before the burn is signed and read by the
-- indexer via orb_preparation.tx_hash. Append-only for the runtime role. Adds 1 table (49 -> 50).
-- Rollback = stop reading/writing; rows stay as evidence and observations fall back to Pending.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_burn_snapshot (
  preparation_id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  burner text NOT NULL CHECK (burner <> ''),
  asset text NOT NULL CHECK (asset <> ''),
  balance numeric(20,0) NOT NULL CHECK (balance >= 0),
  ledger_seq bigint NOT NULL CHECK (ledger_seq >= 0),
  taken_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS orb_burn_snapshot_by_burner ON orb_burn_snapshot (org_id, burner, taken_at);

ALTER TABLE orb_burn_snapshot ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_burn_snapshot FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_burn_snapshot;
CREATE POLICY tenant ON orb_burn_snapshot
  USING (org_id = nullif(current_setting('orbitra.org', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('orbitra.org', true), '')::uuid);

GRANT SELECT, INSERT ON orb_burn_snapshot TO orbitra_runtime;

COMMIT;
