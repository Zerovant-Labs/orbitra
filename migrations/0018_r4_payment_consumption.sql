-- Orbitra R4 Migration 0018: one consumption row per stable external payment id (EVD-06, T-EVD06).
-- The same stable payment observed through different provider versions, even concurrently, maps to
-- one row (primary key). A conflicting amount flips the row to DISPUTED instead of overwriting.
-- Adds 1 table (51 -> 52). Idempotent. Rollback = stop reading/writing; rows stay as evidence.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_payment_consumption (
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  stable_payment_id text NOT NULL CHECK (stable_payment_id <> '' AND length(stable_payment_id) <= 128),
  asset text NOT NULL CHECK (asset <> ''),
  amount numeric(38,0) NOT NULL CHECK (amount > 0),
  first_provider_version text NOT NULL CHECK (first_provider_version <> ''),
  state text NOT NULL CHECK (state IN ('CONSUMED', 'DISPUTED')),
  conflicting_amount numeric(38,0) CHECK (conflicting_amount IS NULL OR conflicting_amount > 0),
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (org_id, stable_payment_id),
  CHECK ((state = 'DISPUTED') = (conflicting_amount IS NOT NULL))
);

ALTER TABLE orb_payment_consumption ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_payment_consumption FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_payment_consumption;
CREATE POLICY tenant ON orb_payment_consumption
  USING (org_id = nullif(current_setting('orbitra.org', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('orbitra.org', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON orb_payment_consumption TO orbitra_runtime;

COMMIT;
