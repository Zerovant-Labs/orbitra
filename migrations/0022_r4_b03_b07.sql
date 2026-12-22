-- Orbitra R4 Migration 0022: evidence and access (B07-service), risk and exposure (B03-service).
-- Adds 16 tables (52 -> 68). Existing tables and columns are unchanged, so prior readers keep working.
-- An invoice created while its treasury has an evidence rule pins that rule revision (trigger below).
-- Histories are append-only: the runtime role gets no DELETE, and UPDATE only on lifecycle columns.
-- Idempotent. Rollback = stop calling the routes; rows stay as evidence and holds stay counted.
BEGIN;

-- ---- B07: sources, signing keys, evidence, reviews, rules, access ----

CREATE TABLE IF NOT EXISTS orb_evidence_source (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
  operator text NOT NULL CHECK (length(operator) BETWEEN 1 AND 120),
  correlation_group text NOT NULL CHECK (length(correlation_group) BETWEEN 1 AND 120),
  field_map jsonb NOT NULL CHECK (jsonb_typeof(field_map) = 'object'),
  created_by uuid NOT NULL,
  created_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (org_id, treasury_id, id),
  UNIQUE (org_id, treasury_id, name),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_evidence_key (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  source_id uuid NOT NULL,
  key_id text NOT NULL CHECK (key_id ~ '^[A-Za-z0-9_-]{1,64}$'),
  public_key text NOT NULL CHECK (public_key ~ '^0x[a-f0-9]{64}$'),
  valid_from timestamptz NOT NULL,
  revoked_at timestamptz,
  revoked_by uuid,
  revoke_reason text,
  created_by uuid NOT NULL,
  created_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id, source_id, key_id),
  UNIQUE (org_id, treasury_id, public_key),
  FOREIGN KEY (org_id, treasury_id, source_id) REFERENCES orb_evidence_source(org_id, treasury_id, id),
  CHECK ((revoked_at IS NULL) = (revoked_by IS NULL) AND (revoked_at IS NULL) = (revoke_reason IS NULL))
);

CREATE TABLE IF NOT EXISTS orb_evidence_record (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  source_id uuid NOT NULL,
  key_id text NOT NULL,
  external_id text NOT NULL CHECK (length(external_id) BETWEEN 1 AND 128),
  invoice_id uuid,
  document_id uuid,
  fields jsonb NOT NULL CHECK (jsonb_typeof(fields) = 'array'),
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  signature text NOT NULL CHECK (signature ~ '^[a-f0-9]{128}$'),
  signed_at timestamptz NOT NULL,
  accepted_at timestamptz NOT NULL,
  submitted_by uuid NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (org_id, treasury_id, id),
  UNIQUE (org_id, treasury_id, source_id, external_id),
  FOREIGN KEY (org_id, treasury_id, source_id, key_id) REFERENCES orb_evidence_key(org_id, treasury_id, source_id, key_id),
  FOREIGN KEY (org_id, invoice_id) REFERENCES orb_invoice(org_id, id),
  FOREIGN KEY (document_id) REFERENCES orb_file(id)
);
CREATE INDEX IF NOT EXISTS orb_evidence_record_page ON orb_evidence_record (org_id, treasury_id, row_no);

CREATE TABLE IF NOT EXISTS orb_evidence_attestation (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  evidence_id uuid NOT NULL,
  source_id uuid NOT NULL,
  key_id text NOT NULL,
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  signature text NOT NULL CHECK (signature ~ '^[a-f0-9]{128}$'),
  signed_at timestamptz NOT NULL,
  accepted_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id, evidence_id, source_id, key_id),
  FOREIGN KEY (org_id, treasury_id, evidence_id) REFERENCES orb_evidence_record(org_id, treasury_id, id),
  FOREIGN KEY (org_id, treasury_id, source_id, key_id) REFERENCES orb_evidence_key(org_id, treasury_id, source_id, key_id)
);

CREATE TABLE IF NOT EXISTS orb_evidence_review (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  evidence_id uuid NOT NULL,
  reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 256),
  opened_by uuid NOT NULL,
  opened_at timestamptz NOT NULL,
  cleared_by uuid,
  cleared_at timestamptz,
  clear_reason text CHECK (length(clear_reason) BETWEEN 1 AND 256),
  PRIMARY KEY (org_id, treasury_id, id),
  FOREIGN KEY (org_id, treasury_id, evidence_id) REFERENCES orb_evidence_record(org_id, treasury_id, id),
  CHECK ((cleared_at IS NULL) = (cleared_by IS NULL) AND (cleared_at IS NULL) = (clear_reason IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS orb_evidence_review_one_open
  ON orb_evidence_review (org_id, treasury_id, evidence_id) WHERE cleared_at IS NULL;

CREATE TABLE IF NOT EXISTS orb_evidence_rule (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  revision integer NOT NULL CHECK (revision >= 1),
  threshold integer NOT NULL CHECK (threshold BETWEEN 2 AND 10),
  created_by uuid NOT NULL,
  created_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id, revision),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_obligation_evidence (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  invoice_id uuid NOT NULL,
  pinned_revision integer NOT NULL,
  accepted_under integer CHECK (accepted_under IS NULL OR accepted_under = pinned_revision),
  accepted_evidence uuid,
  accepted_by uuid,
  review text NOT NULL DEFAULT 'NONE' CHECK (review IN ('NONE', 'OPEN', 'CLEARED')),
  PRIMARY KEY (org_id, treasury_id, invoice_id),
  FOREIGN KEY (org_id, invoice_id) REFERENCES orb_invoice(org_id, id),
  FOREIGN KEY (org_id, treasury_id, pinned_revision) REFERENCES orb_evidence_rule(org_id, treasury_id, revision),
  FOREIGN KEY (org_id, treasury_id, accepted_evidence) REFERENCES orb_evidence_record(org_id, treasury_id, id),
  CHECK ((accepted_under IS NULL) = (accepted_evidence IS NULL) AND (accepted_under IS NULL) = (accepted_by IS NULL))
);

CREATE TABLE IF NOT EXISTS orb_evidence_grant (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  user_id uuid NOT NULL,
  evidence_ids uuid[] NOT NULL CHECK (cardinality(evidence_ids) BETWEEN 1 AND 50),
  fields text[] NOT NULL CHECK (cardinality(fields) BETWEEN 1 AND 32),
  granted_by uuid NOT NULL,
  created_at timestamptz NOT NULL,
  expires_at timestamptz NOT NULL,
  revoked_at timestamptz,
  revoked_by uuid,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (org_id, treasury_id, id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, user_id) REFERENCES orb_user(org_id, id),
  CHECK (expires_at > created_at),
  CHECK ((revoked_at IS NULL) = (revoked_by IS NULL))
);
CREATE INDEX IF NOT EXISTS orb_evidence_grant_user ON orb_evidence_grant (org_id, treasury_id, user_id, row_no);

CREATE TABLE IF NOT EXISTS orb_evidence_access (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  evidence_id uuid NOT NULL,
  user_id uuid NOT NULL,
  fields text[] NOT NULL,
  outcome text NOT NULL CHECK (outcome IN ('ALLOWED', 'NO_GRANT', 'OUT_OF_SCOPE', 'EXPIRED', 'REVOKED')),
  at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (org_id, treasury_id, id),
  FOREIGN KEY (org_id, treasury_id, evidence_id) REFERENCES orb_evidence_record(org_id, treasury_id, id)
);
CREATE INDEX IF NOT EXISTS orb_evidence_access_page ON orb_evidence_access (org_id, treasury_id, row_no);

CREATE OR REPLACE FUNCTION orb_pin_evidence_rule() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO orb_obligation_evidence (org_id, treasury_id, invoice_id, pinned_revision)
  SELECT NEW.org_id, NEW.treasury_id, NEW.id, max(revision)
    FROM orb_evidence_rule
   WHERE org_id = NEW.org_id AND treasury_id = NEW.treasury_id
  HAVING max(revision) IS NOT NULL;
  RETURN NULL;
END
$$;
DROP TRIGGER IF EXISTS orb_invoice_pin_evidence_rule ON orb_invoice;
CREATE TRIGGER orb_invoice_pin_evidence_rule
  AFTER INSERT ON orb_invoice FOR EACH ROW EXECUTE FUNCTION orb_pin_evidence_rule();

-- ---- B03: limits, holds, signed observations, monitors, verdicts, decisions ----

-- One complete limit set per revision; the highest revision applies. ROUTE and SUPPLIER caps are atoms of
-- the asset, PROVIDER and NETWORK caps are micro-USD because they add up different assets.
CREATE TABLE IF NOT EXISTS orb_risk_limit (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  revision integer NOT NULL CHECK (revision >= 1),
  scope text NOT NULL CHECK (scope IN ('ROUTE', 'PROVIDER', 'NETWORK', 'SUPPLIER')),
  subject text NOT NULL CHECK (length(subject) BETWEEN 1 AND 150),
  cap numeric(38,0) NOT NULL CHECK (cap >= 0),
  set_by uuid NOT NULL,
  set_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id, revision, scope, subject),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

-- Written in the transaction that checked the caps. Never updated: whether a hold still counts is derived
-- from the intent's persisted state, so a lost response cannot free it.
CREATE TABLE IF NOT EXISTS orb_risk_hold (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  intent_id uuid NOT NULL,
  held_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id, intent_id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, intent_id) REFERENCES orb_intent(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_risk_observation (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  source_id uuid NOT NULL,
  key_id text NOT NULL,
  kind text NOT NULL CHECK (kind IN ('PRICE', 'PROBE')),
  subject text NOT NULL CHECK (length(subject) BETWEEN 1 AND 128),
  value numeric(38,0) NOT NULL CHECK (value >= 0 AND (kind = 'PRICE' AND value > 0 OR kind = 'PROBE' AND value <= 1)),
  observed_at timestamptz NOT NULL,
  received_at timestamptz NOT NULL,
  signature text NOT NULL CHECK (signature ~ '^[a-f0-9]{128}$'),
  PRIMARY KEY (org_id, treasury_id, kind, subject, source_id, observed_at),
  FOREIGN KEY (org_id, treasury_id, source_id, key_id) REFERENCES orb_evidence_key(org_id, treasury_id, source_id, key_id)
);

CREATE TABLE IF NOT EXISTS orb_risk_monitor (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  kind text NOT NULL CHECK (kind IN ('BREAKER', 'DEPEG')),
  subject text NOT NULL CHECK (length(subject) BETWEEN 1 AND 128),
  state jsonb NOT NULL,
  updated_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id, kind, subject),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_risk_event (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  kind text NOT NULL CHECK (kind IN ('BREAKER', 'DEPEG')),
  subject text NOT NULL,
  event jsonb NOT NULL,
  at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id, row_no),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

-- One row per (issuer, nonce): the primary key is the replay guard.
CREATE TABLE IF NOT EXISTS orb_risk_verdict (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  source_id uuid NOT NULL,
  nonce text NOT NULL CHECK (length(nonce) BETWEEN 1 AND 128),
  key_id text NOT NULL,
  intent_id uuid NOT NULL,
  actor_id uuid NOT NULL,
  quote_id uuid NOT NULL,
  verdict text NOT NULL CHECK (verdict IN ('ALLOW', 'DENY')),
  expires_at timestamptz NOT NULL,
  received_at timestamptz NOT NULL,
  signature text NOT NULL CHECK (signature ~ '^[a-f0-9]{128}$'),
  PRIMARY KEY (org_id, treasury_id, source_id, nonce),
  FOREIGN KEY (org_id, treasury_id, source_id, key_id) REFERENCES orb_evidence_key(org_id, treasury_id, source_id, key_id),
  FOREIGN KEY (org_id, intent_id) REFERENCES orb_intent(org_id, id)
);
CREATE INDEX IF NOT EXISTS orb_risk_verdict_intent ON orb_risk_verdict (org_id, intent_id);

CREATE TABLE IF NOT EXISTS orb_risk_decision (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  intent_id uuid NOT NULL,
  phase text NOT NULL CHECK (phase IN ('EVALUATE', 'PREPARE')),
  limit_revision integer NOT NULL CHECK (limit_revision >= 0),
  refusals jsonb NOT NULL CHECK (jsonb_typeof(refusals) = 'array'),
  at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id, row_no),
  FOREIGN KEY (org_id, intent_id) REFERENCES orb_intent(org_id, id)
);

DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'orb_evidence_source', 'orb_evidence_key', 'orb_evidence_record', 'orb_evidence_attestation',
    'orb_evidence_review', 'orb_evidence_rule', 'orb_obligation_evidence', 'orb_evidence_grant',
    'orb_evidence_access', 'orb_risk_limit', 'orb_risk_hold', 'orb_risk_observation', 'orb_risk_monitor',
    'orb_risk_event', 'orb_risk_verdict', 'orb_risk_decision'] LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS tenant ON %I', t);
    EXECUTE format(
      'CREATE POLICY tenant ON %I USING (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid) WITH CHECK (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid)',
      t);
    EXECUTE format('GRANT SELECT, INSERT ON %I TO orbitra_runtime', t);
  END LOOP;
END
$$;
GRANT UPDATE (revoked_at, revoked_by, revoke_reason) ON orb_evidence_key TO orbitra_runtime;
GRANT UPDATE (cleared_by, cleared_at, clear_reason) ON orb_evidence_review TO orbitra_runtime;
GRANT UPDATE (accepted_under, accepted_evidence, accepted_by, review) ON orb_obligation_evidence TO orbitra_runtime;
GRANT UPDATE (revoked_at, revoked_by) ON orb_evidence_grant TO orbitra_runtime;
GRANT UPDATE (state, updated_at) ON orb_risk_monitor TO orbitra_runtime;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
