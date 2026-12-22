-- Orbitra R4 Migration 0025: inbound attribution (B05-service) and segregated legs (B06-service).
-- Adds 6 tables (88 -> 94). Existing tables are unchanged, so prior readers keep working.
-- No row here grants spending authority or moves a balance. The runtime role gets no DELETE.
-- Rollback = stop calling the routes; rows stay as evidence.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_inbound_receiver (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  receiver text NOT NULL CHECK (receiver ~ '^0x[a-f0-9]{64}$'),
  plan_digest text NOT NULL CHECK (plan_digest ~ '^0x[a-f0-9]{64}$'),
  forwarder text NOT NULL CHECK (forwarder ~ '^0x[a-f0-9]{64}$'),
  source_domain bigint NOT NULL CHECK (source_domain BETWEEN 0 AND 4294967295),
  nonce text NOT NULL CHECK (nonce ~ '^0x[a-f0-9]{64}$'),
  asset text NOT NULL CHECK (asset ~ '^0x[a-f0-9]{64}$'),
  min_net numeric(39,0) NOT NULL CHECK (min_net > 0),
  max_net numeric(39,0) NOT NULL CHECK (max_net >= min_net),
  approved_by uuid NOT NULL,
  created_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, id),
  -- One receiver per approved plan, across every tenant.
  UNIQUE (receiver),
  UNIQUE (org_id, plan_digest),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_inbound_observation (
  org_id uuid NOT NULL,
  source_domain bigint NOT NULL,
  nonce text NOT NULL CHECK (nonce ~ '^0x[a-f0-9]{64}$'),
  status text NOT NULL CHECK (status IN ('CREDITED', 'QUARANTINED')),
  reason text CHECK (reason IN ('UNSOLICITED', 'AMBIGUOUS', 'MISMATCH', 'AMOUNT')),
  receiver_id uuid,
  treasury_id uuid,
  hook_receiver text NOT NULL,
  minted numeric(39,0) NOT NULL,
  receiver_delta numeric(39,0) NOT NULL,
  observed_at timestamptz NOT NULL,
  -- One verdict per burn, sticky: a late registration cannot release a quarantine.
  PRIMARY KEY (org_id, source_domain, nonce),
  FOREIGN KEY (org_id, receiver_id) REFERENCES orb_inbound_receiver(org_id, id),
  CHECK ((status = 'CREDITED') = (receiver_id IS NOT NULL AND reason IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS orb_inbound_one_credit
  ON orb_inbound_observation (source_domain, nonce) WHERE status = 'CREDITED';
CREATE UNIQUE INDEX IF NOT EXISTS orb_inbound_one_credit_per_receiver
  ON orb_inbound_observation (org_id, receiver_id) WHERE status = 'CREDITED';

CREATE TABLE IF NOT EXISTS orb_settlement_plan (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  net numeric(38,0) NOT NULL CHECK (net > 0),
  fee_cap numeric(38,0) NOT NULL CHECK (fee_cap >= 0),
  sponsor_atoms numeric(38,0) NOT NULL CHECK (sponsor_atoms >= 0),
  legs jsonb NOT NULL CHECK (jsonb_typeof(legs) = 'array' AND jsonb_array_length(legs) BETWEEN 1 AND 5),
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  -- Part of the digest, so editing a plan back to old terms never revives old approvals.
  revision integer NOT NULL DEFAULT 0 CHECK (revision >= 0),
  -- LOCKED means a dispatch may have happened. It never goes back.
  dispatch text NOT NULL DEFAULT 'NONE' CHECK (dispatch IN ('NONE', 'LOCKED')),
  adapter jsonb,
  edited_by uuid NOT NULL,
  created_by uuid NOT NULL,
  idem_key text NOT NULL CHECK (length(idem_key) BETWEEN 1 AND 128),
  body_hash text NOT NULL CHECK (body_hash ~ '^0x[a-f0-9]{64}$'),
  created_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, id),
  UNIQUE (org_id, created_by, idem_key),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  CHECK ((dispatch = 'NONE') = (adapter IS NULL))
);

CREATE TABLE IF NOT EXISTS orb_settlement_approval (
  org_id uuid NOT NULL,
  plan_id uuid NOT NULL,
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  approver uuid NOT NULL,
  approved_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, plan_id, digest, approver),
  FOREIGN KEY (org_id, plan_id) REFERENCES orb_settlement_plan(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_sponsor_allowance (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  allowance numeric(38,0) NOT NULL CHECK (allowance >= 0),
  updated_by uuid NOT NULL,
  updated_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_settlement_adapter (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  address text NOT NULL CHECK (length(address) BETWEEN 1 AND 128),
  code_hash text NOT NULL CHECK (code_hash ~ '^0x[a-f0-9]{64}$'),
  version bigint NOT NULL CHECK (version BETWEEN 0 AND 4294967295),
  operation text NOT NULL CHECK (operation ~ '^[A-Z_]{1,40}$'),
  registered boolean NOT NULL,
  updated_by uuid NOT NULL,
  updated_at timestamptz NOT NULL,
  PRIMARY KEY (org_id, treasury_id, address, code_hash, version, operation),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY['orb_inbound_receiver', 'orb_inbound_observation', 'orb_settlement_plan',
    'orb_settlement_approval', 'orb_sponsor_allowance', 'orb_settlement_adapter'] LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS tenant ON %I', t);
    EXECUTE format('CREATE POLICY tenant ON %I USING (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid) '
      'WITH CHECK (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid)', t);
    EXECUTE format('GRANT SELECT, INSERT ON %I TO orbitra_runtime', t);
  END LOOP;
END $$;
GRANT UPDATE (sponsor_atoms, legs, digest, revision, dispatch, adapter, edited_by) ON orb_settlement_plan TO orbitra_runtime;
GRANT UPDATE (allowance, updated_by, updated_at) ON orb_sponsor_allowance TO orbitra_runtime;
GRANT UPDATE (registered, updated_by, updated_at) ON orb_settlement_adapter TO orbitra_runtime;

COMMIT;
