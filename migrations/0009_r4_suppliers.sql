-- Orbitra R4 Migration 0009: organization-scoped suppliers, immutable payee versions, one-use control
-- challenges and private attachments (A63, B2B-01..03).
-- Additive: new tables only; no existing table or column changes, so prior readers keep working.
-- Payee versions are never rewritten; a change inserts a new version and supersedes the old one.
-- Rollback = stop calling the supplier routes; data, prior readers, holds and claims stay in place.
-- Not here: orb_right (permission grants) is outside this packet.

BEGIN;

CREATE TABLE IF NOT EXISTS orb_supplier (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
  owner_id uuid NOT NULL,
  created_by uuid NOT NULL,
  status text NOT NULL CHECK (status IN ('PROPOSED', 'VERIFIED', 'SUSPENDED')),
  revision integer NOT NULL CHECK (revision >= 1),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id, id)
);
CREATE INDEX IF NOT EXISTS orb_supplier_page ON orb_supplier (org_id, treasury_id, row_no, id);

CREATE TABLE IF NOT EXISTS orb_payee (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  supplier_id uuid NOT NULL,
  version integer NOT NULL CHECK (version >= 1),
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  address text NOT NULL CHECK (length(address) BETWEEN 1 AND 56),
  state text NOT NULL CHECK (state IN ('PROPOSED', 'VERIFIED', 'SUSPENDED', 'SUPERSEDED')),
  created_by uuid NOT NULL,
  proof_digest text CHECK (proof_digest IS NULL OR proof_digest ~ '^0x[a-f0-9]{64}$'),
  reviewer uuid,
  verification_method text CHECK (verification_method IS NULL OR verification_method IN ('WALLET_SIGNATURE')),
  verified_at timestamptz,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id, id),
  FOREIGN KEY (org_id, supplier_id) REFERENCES orb_supplier(org_id, id),
  UNIQUE (supplier_id, version),
  CHECK (state <> 'VERIFIED' OR (proof_digest IS NOT NULL AND reviewer IS NOT NULL AND verified_at IS NOT NULL))
);
-- At most one VERIFIED payee per supplier, network and asset.
CREATE UNIQUE INDEX IF NOT EXISTS orb_payee_one_verified
  ON orb_payee (supplier_id, network, asset) WHERE state = 'VERIFIED';
-- A control proof is accepted once across the whole database.
CREATE UNIQUE INDEX IF NOT EXISTS orb_payee_proof_once
  ON orb_payee (proof_digest) WHERE proof_digest IS NOT NULL;
CREATE INDEX IF NOT EXISTS orb_payee_page ON orb_payee (org_id, supplier_id, row_no, id);

CREATE TABLE IF NOT EXISTS orb_payee_challenge (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  payee_id uuid NOT NULL,
  revision integer NOT NULL CHECK (revision >= 1),
  nonce text NOT NULL CHECK (nonce ~ '^0x[a-f0-9]{64}$'),
  address text NOT NULL,
  payload text NOT NULL,
  issued_by uuid NOT NULL,
  expires_at timestamptz NOT NULL,
  consumed_at timestamptz,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  FOREIGN KEY (org_id, payee_id) REFERENCES orb_payee(org_id, id),
  UNIQUE (nonce)
);

CREATE TABLE IF NOT EXISTS orb_file (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  storage_key text NOT NULL CHECK (storage_key ~ '^[a-f0-9]{64}$'),
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  owner_id uuid NOT NULL,
  bytes bigint NOT NULL CHECK (bytes BETWEEN 1 AND 5242880),
  -- Static structural check only (no antivirus engine in R4 local scope); see A63 evidence.
  scan_state text NOT NULL CHECK (scan_state IN ('STATIC_CHECKED')),
  content bytea NOT NULL,
  created_at timestamptz NOT NULL,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (storage_key),
  UNIQUE (org_id, treasury_id, digest)
);

DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY['orb_supplier', 'orb_payee', 'orb_payee_challenge', 'orb_file'] LOOP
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
GRANT SELECT, INSERT, UPDATE (status, revision) ON orb_supplier TO orbitra_runtime;
GRANT SELECT, INSERT, UPDATE (state, proof_digest, reviewer, verification_method, verified_at) ON orb_payee TO orbitra_runtime;
GRANT SELECT, INSERT, UPDATE (consumed_at) ON orb_payee_challenge TO orbitra_runtime;
GRANT SELECT, INSERT ON orb_file TO orbitra_runtime;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
