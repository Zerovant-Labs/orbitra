-- R4 0011: finance decisions (append only) and a content guard for ledger postings. Additive.
-- orb_snapshot from the interface table is not created: export cursors stay self-contained and expire in 15 minutes.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_finance_decision (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  invoice_id uuid NOT NULL,
  leg_id text NOT NULL CHECK (leg_id ~ '^0x[a-f0-9]{64}$'),
  fact_id text NOT NULL CHECK (fact_id ~ '^0x[a-f0-9]{64}$'),
  actor_id uuid NOT NULL,
  decision text NOT NULL CHECK (decision IN ('ACCEPT', 'DISPUTE', 'RESOLVE', 'CLOSE')),
  amount numeric(38, 0) NOT NULL CHECK (amount >= 0),
  reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 200),
  prior_revision integer NOT NULL CHECK (prior_revision >= 0),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  FOREIGN KEY (org_id, invoice_id) REFERENCES orb_invoice(org_id, id),
  UNIQUE (invoice_id, prior_revision),
  CHECK ((decision = 'ACCEPT') = (amount > 0))
);
CREATE INDEX IF NOT EXISTS orb_finance_decision_page ON orb_finance_decision (org_id, treasury_id, row_no);

-- One row per posting key: the first body wins, a later different body is a conflict, never a replacement.
CREATE TABLE IF NOT EXISTS orb_posting_guard (
  org_id uuid NOT NULL,
  posting_key text NOT NULL CHECK (posting_key ~ '^0x[a-f0-9]{64}$'),
  body_hash text NOT NULL CHECK (body_hash ~ '^0x[a-f0-9]{64}$'),
  entry_id uuid NOT NULL,
  PRIMARY KEY (org_id, posting_key),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id)
);

DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY['orb_finance_decision', 'orb_posting_guard'] LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS tenant ON %I', t);
    EXECUTE format(
      'CREATE POLICY tenant ON %I USING (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid) WITH CHECK (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid)',
      t);
  END LOOP;
END
$$;

-- Append only: no UPDATE, DELETE or TRUNCATE for the runtime role.
GRANT SELECT, INSERT ON orb_finance_decision TO orbitra_runtime;
GRANT SELECT, INSERT ON orb_posting_guard TO orbitra_runtime;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
