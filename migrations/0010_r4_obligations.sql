-- Orbitra R4 Migration 0010: payable obligations (invoices) and versioned payment allocations (A64, B2B-04/05).
-- Additive: new tables only; no existing table or column changes, so prior readers keep working.
-- One obligation per (org, treasury, supplier, normalized invoice number). At most one HELD allocation
-- per obligation, so a pending acceptance blocks a duplicate allocation even outside the API.
-- Rollback = stop calling the invoice routes; data, prior readers, holds and claims stay in place.

BEGIN;

CREATE TABLE IF NOT EXISTS orb_invoice (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  supplier_id uuid NOT NULL,
  invoice_number text NOT NULL CHECK (length(invoice_number) BETWEEN 1 AND 64),
  dedupe_key text NOT NULL CHECK (dedupe_key ~ '^[a-z0-9]{1,64}$'),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  scale integer NOT NULL CHECK (scale BETWEEN 0 AND 18),
  amount numeric(38, 0) NOT NULL CHECK (amount > 0),
  outstanding numeric(38, 0) NOT NULL,
  due_at timestamptz NOT NULL,
  attachment_id uuid NOT NULL,
  attachment_digest text NOT NULL CHECK (attachment_digest ~ '^0x[a-f0-9]{64}$'),
  state text NOT NULL CHECK (state IN ('OPEN', 'RESERVED', 'IN_FLIGHT', 'FINANCE_ACCEPTANCE_PENDING', 'PARTIAL', 'DISPUTED', 'PAID', 'CLOSED')),
  revision integer NOT NULL CHECK (revision >= 1),
  created_by uuid NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id, id),
  FOREIGN KEY (org_id, supplier_id) REFERENCES orb_supplier(org_id, id),
  FOREIGN KEY (attachment_id) REFERENCES orb_file(id),
  CHECK (outstanding >= 0 AND outstanding <= amount),
  UNIQUE (org_id, treasury_id, supplier_id, dedupe_key)
);
CREATE INDEX IF NOT EXISTS orb_invoice_page ON orb_invoice (org_id, treasury_id, row_no, id);

CREATE TABLE IF NOT EXISTS orb_allocation (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  invoice_id uuid NOT NULL,
  payee_id uuid NOT NULL,
  fact_id text NOT NULL CHECK (fact_id ~ '^0x[a-f0-9]{64}$'),
  leg_id text NOT NULL CHECK (leg_id ~ '^0x[a-f0-9]{64}$'),
  amount numeric(38, 0) NOT NULL CHECK (amount > 0),
  accepted_amount numeric(38, 0),
  state text NOT NULL CHECK (state IN ('HELD', 'ACCEPTED', 'RELEASED')),
  created_by uuid NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  FOREIGN KEY (org_id, invoice_id) REFERENCES orb_invoice(org_id, id),
  FOREIGN KEY (org_id, payee_id) REFERENCES orb_payee(org_id, id),
  UNIQUE (invoice_id, fact_id),
  CHECK ((state = 'ACCEPTED') = (accepted_amount IS NOT NULL)),
  CHECK (accepted_amount IS NULL OR (accepted_amount > 0 AND accepted_amount <= amount))
);
CREATE UNIQUE INDEX IF NOT EXISTS orb_allocation_one_held ON orb_allocation (invoice_id) WHERE state = 'HELD';
CREATE INDEX IF NOT EXISTS orb_allocation_page ON orb_allocation (org_id, invoice_id, row_no);

DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY['orb_invoice', 'orb_allocation'] LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS tenant ON %I', t);
    EXECUTE format(
      'CREATE POLICY tenant ON %I USING (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid) WITH CHECK (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid)',
      t);
  END LOOP;
END
$$;

-- Least privilege: no DELETE/TRUNCATE; only lifecycle columns are updatable.
GRANT SELECT, INSERT, UPDATE (state, outstanding, revision) ON orb_invoice TO orbitra_runtime;
GRANT SELECT, INSERT, UPDATE (state, accepted_amount) ON orb_allocation TO orbitra_runtime;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
