-- Orbitra R4 Migration 0027: valuations (C02-service) and funding pools and replenishment
-- proposals (C05-service). C01-service adds no durable state. No row here grants spending
-- authority. Adds 6 tables and changes no existing table. Times are UTC epoch seconds, amounts
-- whole atomic units. Rollback = stop routing the modules; the rows stay.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_valuation (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  asset text NOT NULL,
  num numeric(38,0) NOT NULL CHECK (num > 0),
  den numeric(38,0) NOT NULL CHECK (den > 0),
  observed_at bigint NOT NULL,
  approved_by uuid NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_funding_mandate (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  account_id uuid NOT NULL,
  asset text NOT NULL,
  weight bigint NOT NULL CHECK (weight > 0),
  cap numeric(38,0) NOT NULL CHECK (cap > 0),
  allowance numeric(38,0) NOT NULL CHECK (allowance > 0),
  redistribute_consent boolean NOT NULL,
  revoked_at bigint,
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, account_id) REFERENCES orb_account_binding(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_funding_pool (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  asset text NOT NULL,
  amount numeric(38,0) NOT NULL CHECK (amount > 0),
  deadline bigint NOT NULL,
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_pool_commitment (
  pool_id uuid NOT NULL REFERENCES orb_funding_pool(id),
  mandate_id uuid NOT NULL REFERENCES orb_funding_mandate(id),
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  amount numeric(38,0) NOT NULL CHECK (amount > 0),
  state text NOT NULL CHECK (state IN ('PLANNED', 'SUBMISSION_UNKNOWN', 'COMMITTED', 'UNWOUND')),
  PRIMARY KEY (pool_id, mandate_id)
);

-- The primary key makes a refund happen once.
CREATE TABLE IF NOT EXISTS orb_pool_refund (
  pool_id uuid NOT NULL,
  mandate_id uuid NOT NULL,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  asset text NOT NULL,
  amount numeric(38,0) NOT NULL CHECK (amount > 0),
  PRIMARY KEY (pool_id, mandate_id),
  FOREIGN KEY (pool_id, mandate_id) REFERENCES orb_pool_commitment(pool_id, mandate_id)
);

CREATE TABLE IF NOT EXISTS orb_replenishment (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  asset text NOT NULL,
  floor numeric(38,0) NOT NULL CHECK (floor > 0),
  shortfall numeric(38,0) NOT NULL CHECK (shortfall > 0),
  proposed_at bigint NOT NULL,
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY['orb_valuation', 'orb_funding_mandate', 'orb_funding_pool',
    'orb_pool_commitment', 'orb_pool_refund', 'orb_replenishment'] LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS tenant ON %I', t);
    EXECUTE format(
      'CREATE POLICY tenant ON %I USING (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid) WITH CHECK (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid)', t);
    EXECUTE format('GRANT SELECT, INSERT ON %I TO orbitra_runtime', t);
  END LOOP;
END $$;
GRANT UPDATE (revoked_at) ON orb_funding_mandate TO orbitra_runtime;
GRANT UPDATE (state) ON orb_pool_commitment TO orbitra_runtime;

COMMIT;
