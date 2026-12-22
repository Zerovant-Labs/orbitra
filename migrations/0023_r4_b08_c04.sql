-- Orbitra R4 Migration 0023: invoice controls (B08-service) and enterprise imports (C04-service).
-- Adds 19 tables (52 -> 71) and changes no existing table. All protocol times are UTC epoch seconds,
-- because they are signed or compared exactly at a boundary. Amounts are whole atomic units.
-- Rows that carry evidence are append-only: the runtime role gets UPDATE only on the named columns and
-- no DELETE. Idempotent. Rollback = stop routing the two modules; the rows stay as evidence.
BEGIN;

-- ---- B08: orders, documents, milestones, evidence, disputes, batches ----
CREATE TABLE IF NOT EXISTS orb_order (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  supplier_id uuid NOT NULL,
  -- Set once. An invoice belongs to at most one order.
  invoice_id uuid,
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  UNIQUE (org_id, id),
  UNIQUE (org_id, invoice_id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, supplier_id) REFERENCES orb_supplier(org_id, id),
  FOREIGN KEY (org_id, invoice_id) REFERENCES orb_invoice(org_id, id)
);
CREATE INDEX IF NOT EXISTS orb_order_page ON orb_order (org_id, treasury_id, row_no);

CREATE TABLE IF NOT EXISTS orb_order_revision (
  org_id uuid NOT NULL,
  order_id uuid NOT NULL,
  revision integer NOT NULL CHECK (revision >= 1),
  payee_id uuid NOT NULL,
  currency text NOT NULL CHECK (length(currency) BETWEEN 1 AND 150),
  destination text NOT NULL CHECK (destination ~ '^G[A-Z2-7]{55}$'),
  lines jsonb NOT NULL,
  deliver_by bigint NOT NULL,
  accept_by bigint NOT NULL,
  evidence_by bigint NOT NULL,
  execute_by bigint NOT NULL,
  terms_digest text NOT NULL CHECK (terms_digest ~ '^0x[a-f0-9]{64}$'),
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  verdict text CHECK (verdict IN ('ACCEPT', 'REJECT')),
  signed_at bigint,
  signature text CHECK (signature ~ '^[a-f0-9]{128}$'),
  decided_at bigint,
  PRIMARY KEY (org_id, order_id, revision),
  FOREIGN KEY (org_id, order_id) REFERENCES orb_order(org_id, id),
  FOREIGN KEY (org_id, payee_id) REFERENCES orb_payee(org_id, id),
  CHECK (accept_by < evidence_by AND evidence_by < execute_by),
  CHECK ((verdict IS NULL) = (signed_at IS NULL) AND (verdict IS NULL) = (signature IS NULL)
    AND (verdict IS NULL) = (decided_at IS NULL))
);

CREATE TABLE IF NOT EXISTS orb_trade_document (
  org_id uuid NOT NULL,
  order_id uuid NOT NULL,
  revision integer NOT NULL,
  kind text NOT NULL CHECK (kind IN ('INVOICE', 'DELIVERY')),
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  supplier_id text NOT NULL CHECK (length(supplier_id) BETWEEN 1 AND 64),
  currency text NOT NULL CHECK (length(currency) BETWEEN 1 AND 150),
  lines jsonb NOT NULL,
  signer text NOT NULL CHECK (signer ~ '^G[A-Z2-7]{55}$'),
  signature text NOT NULL CHECK (signature ~ '^[a-f0-9]{128}$'),
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (org_id, order_id, row_no),
  FOREIGN KEY (org_id, order_id, revision) REFERENCES orb_order_revision(org_id, order_id, revision)
);

CREATE TABLE IF NOT EXISTS orb_milestone_plan (
  org_id uuid NOT NULL,
  invoice_id uuid NOT NULL,
  revision integer NOT NULL CHECK (revision >= 1),
  items jsonb NOT NULL,
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  PRIMARY KEY (org_id, invoice_id, revision),
  FOREIGN KEY (org_id, invoice_id) REFERENCES orb_invoice(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_milestone_source (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  source text NOT NULL CHECK (length(source) BETWEEN 1 AND 64),
  key_id text NOT NULL CHECK (length(key_id) BETWEEN 1 AND 64),
  operator text NOT NULL CHECK (length(operator) BETWEEN 1 AND 64),
  correlation_group text CHECK (length(correlation_group) BETWEEN 1 AND 64),
  public_key text NOT NULL CHECK (public_key ~ '^[a-f0-9]{64}$'),
  valid_from bigint NOT NULL,
  revoked_at bigint,
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  UNIQUE (org_id, treasury_id, source, key_id),
  -- One signing key is one source, whatever name it is registered under.
  UNIQUE (org_id, treasury_id, public_key),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_milestone_verdict (
  org_id uuid NOT NULL,
  evidence_id uuid NOT NULL,
  invoice_id uuid NOT NULL,
  milestone_id text NOT NULL,
  evidence_revision integer NOT NULL CHECK (evidence_revision >= 1),
  source text NOT NULL,
  key_id text NOT NULL,
  pass boolean NOT NULL,
  signed_at bigint NOT NULL,
  signature text NOT NULL CHECK (signature ~ '^[a-f0-9]{128}$'),
  accepted_at bigint NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (org_id, evidence_id),
  FOREIGN KEY (org_id, invoice_id) REFERENCES orb_invoice(org_id, id)
);
CREATE INDEX IF NOT EXISTS orb_milestone_verdict_gate
  ON orb_milestone_verdict (org_id, invoice_id, milestone_id, evidence_revision, row_no);

-- Which milestone a payment pays. Written before the allocation; without an allocation it means nothing.
CREATE TABLE IF NOT EXISTS orb_allocation_milestone (
  org_id uuid NOT NULL,
  invoice_id uuid NOT NULL,
  fact_id text NOT NULL CHECK (fact_id ~ '^0x[a-f0-9]{64}$'),
  milestone_id text NOT NULL,
  PRIMARY KEY (org_id, invoice_id, fact_id),
  FOREIGN KEY (org_id, invoice_id) REFERENCES orb_invoice(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_payment_dispute (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  allocation_id uuid NOT NULL REFERENCES orb_allocation(id),
  reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 800),
  opened_by uuid NOT NULL,
  opened_at bigint NOT NULL,
  resolution text CHECK (length(resolution) BETWEEN 1 AND 800),
  resolved_by uuid,
  resolved_at bigint,
  CHECK ((resolved_at IS NULL) = (resolved_by IS NULL) AND (resolved_at IS NULL) = (resolution IS NULL)),
  CHECK (resolved_by IS NULL OR resolved_by <> opened_by)
);
CREATE UNIQUE INDEX IF NOT EXISTS orb_payment_dispute_open
  ON orb_payment_dispute (org_id, allocation_id) WHERE resolved_at IS NULL;

CREATE TABLE IF NOT EXISTS orb_invoice_batch (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  -- One entry per row: number, reason and the planned or existing invoice id. No cell content.
  results jsonb NOT NULL,
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  UNIQUE (org_id, treasury_id, digest),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

-- ---- C04: recurring proposals ----
CREATE TABLE IF NOT EXISTS orb_recurring (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  supplier_id uuid NOT NULL,
  payee_version integer NOT NULL CHECK (payee_version >= 1),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  amount numeric(38, 0) NOT NULL CHECK (amount > 0),
  maker text NOT NULL,
  due bigint[] NOT NULL CHECK (cardinality(due) BETWEEN 1 AND 400),
  handled integer CHECK (handled >= 0),
  skip integer CHECK (skip >= 0),
  stopped boolean NOT NULL DEFAULT false,
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  UNIQUE (org_id, id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, supplier_id) REFERENCES orb_supplier(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_recurring_proposal (
  org_id uuid NOT NULL,
  schedule_id uuid NOT NULL,
  due bigint NOT NULL,
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  missed_periods integer NOT NULL CHECK (missed_periods >= 0),
  created_at bigint NOT NULL,
  -- At most one proposal per period, whatever the callers do.
  PRIMARY KEY (org_id, schedule_id, due),
  FOREIGN KEY (org_id, schedule_id) REFERENCES orb_recurring(org_id, id)
);

-- ---- C04: payroll ----
CREATE TABLE IF NOT EXISTS orb_payroll_run (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  period text NOT NULL CHECK (period ~ '^[0-9]{4}-(0[1-9]|1[0-2])$'),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  UNIQUE (org_id, id),
  UNIQUE (org_id, treasury_id, period),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_payroll_row (
  org_id uuid NOT NULL,
  run_id uuid NOT NULL,
  employee_id uuid NOT NULL,
  gross numeric(38, 0) NOT NULL CHECK (gross > 0),
  deductions numeric(38, 0) NOT NULL CHECK (deductions >= 0),
  net numeric(38, 0) NOT NULL CHECK (net > 0),
  PRIMARY KEY (org_id, run_id, employee_id),
  FOREIGN KEY (org_id, run_id) REFERENCES orb_payroll_run(org_id, id),
  FOREIGN KEY (org_id, employee_id) REFERENCES orb_user(org_id, id),
  CHECK (gross = deductions + net)
);

-- Row export right. Another administrator grants it, so nobody gives it to themselves.
CREATE TABLE IF NOT EXISTS orb_payroll_right (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  user_id uuid NOT NULL,
  granted_by uuid NOT NULL,
  created_at bigint NOT NULL,
  revoked_at bigint,
  PRIMARY KEY (org_id, treasury_id, user_id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, user_id) REFERENCES orb_user(org_id, id),
  CHECK (granted_by <> user_id)
);

-- ---- C04: ERP ----
CREATE TABLE IF NOT EXISTS orb_erp_connection (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  public_key text NOT NULL CHECK (public_key ~ '^[a-f0-9]{64}$'),
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  UNIQUE (org_id, id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_erp_object (
  org_id uuid NOT NULL,
  connection_id uuid NOT NULL,
  external_id text NOT NULL CHECK (octet_length(external_id) BETWEEN 1 AND 128),
  -- Digest of the first accepted body and the invoice planned for it. The invoice may not exist yet.
  body_digest text CHECK (body_digest ~ '^0x[a-f0-9]{64}$'),
  invoice_id uuid,
  conflicted boolean NOT NULL DEFAULT false,
  created_at bigint NOT NULL,
  PRIMARY KEY (org_id, connection_id, external_id),
  FOREIGN KEY (org_id, connection_id) REFERENCES orb_erp_connection(org_id, id),
  CHECK ((body_digest IS NULL) = (invoice_id IS NULL))
);
CREATE INDEX IF NOT EXISTS orb_erp_object_invoice ON orb_erp_object (org_id, invoice_id);

CREATE TABLE IF NOT EXISTS orb_erp_event (
  org_id uuid NOT NULL,
  connection_id uuid NOT NULL,
  external_id text NOT NULL,
  seq bigint NOT NULL CHECK (seq >= 1),
  status text NOT NULL CHECK (status IN ('POSTED', 'ON_HOLD', 'CANCELLED')),
  signature text NOT NULL CHECK (signature ~ '^[a-f0-9]{128}$'),
  received_at bigint NOT NULL,
  PRIMARY KEY (org_id, connection_id, external_id, seq),
  FOREIGN KEY (org_id, connection_id, external_id)
    REFERENCES orb_erp_object(org_id, connection_id, external_id)
);

-- ---- C04: outgoing webhooks. Rows only; nothing in this release sends them. ----
CREATE TABLE IF NOT EXISTS orb_webhook_endpoint (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  url text NOT NULL CHECK (length(url) BETWEEN 1 AND 2048),
  secret text NOT NULL CHECK (secret ~ '^[a-f0-9]{64}$'),
  challenge text NOT NULL CHECK (challenge ~ '^[a-f0-9]{64}$'),
  challenge_expires_at bigint NOT NULL,
  verified_at bigint,
  disabled_at bigint,
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  UNIQUE (org_id, id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_webhook_delivery (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL,
  endpoint_id uuid NOT NULL,
  event_key text NOT NULL,
  -- Exact bytes to send, with the timestamp and signature of the latest signing.
  body text NOT NULL,
  signed_at bigint NOT NULL,
  signature text NOT NULL,
  attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
  state text NOT NULL DEFAULT 'PENDING' CHECK (state IN ('PENDING', 'DELIVERED', 'DEAD_LETTER')),
  next_at bigint,
  last_status integer,
  created_at bigint NOT NULL,
  UNIQUE (org_id, endpoint_id, event_key),
  FOREIGN KEY (org_id, endpoint_id) REFERENCES orb_webhook_endpoint(org_id, id),
  CHECK ((state = 'PENDING') = (next_at IS NOT NULL))
);

DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'orb_order', 'orb_order_revision', 'orb_trade_document', 'orb_milestone_plan',
    'orb_milestone_source', 'orb_milestone_verdict', 'orb_allocation_milestone',
    'orb_payment_dispute', 'orb_invoice_batch', 'orb_recurring', 'orb_recurring_proposal',
    'orb_payroll_run', 'orb_payroll_row', 'orb_payroll_right', 'orb_erp_connection',
    'orb_erp_object', 'orb_erp_event', 'orb_webhook_endpoint', 'orb_webhook_delivery'
  ] LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS tenant ON %I', t);
    EXECUTE format(
      'CREATE POLICY tenant ON %I USING (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid) WITH CHECK (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid)', t);
    EXECUTE format('GRANT SELECT, INSERT ON %I TO orbitra_runtime', t);
  END LOOP;
END
$$;

GRANT UPDATE (invoice_id) ON orb_order TO orbitra_runtime;
GRANT UPDATE (verdict, signed_at, signature, decided_at) ON orb_order_revision TO orbitra_runtime;
GRANT UPDATE (revoked_at) ON orb_milestone_source TO orbitra_runtime;
GRANT UPDATE (milestone_id) ON orb_allocation_milestone TO orbitra_runtime;
GRANT UPDATE (resolution, resolved_by, resolved_at) ON orb_payment_dispute TO orbitra_runtime;
GRANT UPDATE (handled, skip, stopped) ON orb_recurring TO orbitra_runtime;
GRANT UPDATE (granted_by, created_at, revoked_at) ON orb_payroll_right TO orbitra_runtime;
GRANT UPDATE (body_digest, invoice_id, conflicted) ON orb_erp_object TO orbitra_runtime;
GRANT UPDATE (verified_at, disabled_at) ON orb_webhook_endpoint TO orbitra_runtime;
GRANT UPDATE (signed_at, signature, attempts, state, next_at, last_status) ON orb_webhook_delivery TO orbitra_runtime;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
