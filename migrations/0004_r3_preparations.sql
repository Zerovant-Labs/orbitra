-- Orbitra R3 Migration 0004: Preparations, Broadcast Leases, Idempotency Response Cache
-- Additive migration applied in lexical order after 0003_r3_auth.sql.
-- Strict invariants: FORCE ROW LEVEL SECURITY + tenant USING/WITH CHECK policy on every table,
-- least-privilege grants to orbitra_runtime (no DELETE/TRUNCATE), tenant-composite FKs.

BEGIN;

-- 1. Extend orb_preparation additively, add composite unique key for FK targets, tighten RLS.
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'orb_preparation_org_id_id_key'
      AND conrelid = 'public.orb_preparation'::regclass
  ) THEN
    ALTER TABLE orb_preparation
      ADD CONSTRAINT orb_preparation_org_id_id_key UNIQUE (org_id, id);
  END IF;
END
$$;

ALTER TABLE orb_preparation
  ADD COLUMN IF NOT EXISTS treasury_id uuid,
  ADD COLUMN IF NOT EXISTS encoding_format text
    CHECK (encoding_format IS NULL OR encoding_format IN ('SOROBAN_XDR', 'EIP1193_JSON', 'LEGACY_OPAQUE')),
  ADD COLUMN IF NOT EXISTS status text NOT NULL DEFAULT 'PREPARED'
    CHECK (status IN ('PREPARED', 'LEASED', 'SUBMITTED', 'SUBMISSION_UNKNOWN', 'FAILED_SOURCE', 'FINALIZED', 'EXPIRED', 'DISCARDED')),
  ADD COLUMN IF NOT EXISTS expected_effect_json jsonb
    CHECK (expected_effect_json IS NULL OR jsonb_typeof(expected_effect_json) = 'object'),
  ADD COLUMN IF NOT EXISTS submitted_at timestamptz,
  ADD COLUMN IF NOT EXISTS last_error_code text
    CHECK (last_error_code IS NULL OR length(last_error_code) BETWEEN 1 AND 128),
  ADD COLUMN IF NOT EXISTS updated_at timestamptz NOT NULL DEFAULT now();

-- Deterministic backfill only: closed preparations with a recorded tx_hash move to SUBMITTED
-- without overstating chain finality.
UPDATE orb_preparation
  SET status = 'SUBMITTED'
  WHERE status = 'PREPARED'
    AND closed
    AND tx_hash IS NOT NULL;

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'orb_preparation_org_treasury_fk'
      AND conrelid = 'public.orb_preparation'::regclass
  ) THEN
    ALTER TABLE orb_preparation
      ADD CONSTRAINT orb_preparation_org_treasury_fk
      FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id);
  END IF;
END
$$;

CREATE INDEX IF NOT EXISTS orb_preparation_org_treasury_idx
  ON orb_preparation (org_id, treasury_id, status, expires_at DESC)
  WHERE treasury_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS orb_preparation_org_subject_idx
  ON orb_preparation (org_id, subject_id, status);

ALTER TABLE orb_preparation ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_preparation FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_preparation;
CREATE POLICY tenant ON orb_preparation
  USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid)
  WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);

GRANT UPDATE(status, submitted_at, last_error_code, updated_at) ON orb_preparation TO orbitra_runtime;

-- 2. Create orb_broadcast_lease to prevent concurrent/duplicate broadcasts of a preparation.
CREATE TABLE IF NOT EXISTS orb_broadcast_lease (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  preparation_id uuid NOT NULL,
  signer_user_id uuid NOT NULL,
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  tx_hash text CHECK (tx_hash IS NULL OR (length(tx_hash) BETWEEN 1 AND 66 AND tx_hash ~ '^0x[a-f0-9]{64}$')),
  signed_xdr_sha256 text NOT NULL CHECK (length(signed_xdr_sha256) BETWEEN 1 AND 66 AND signed_xdr_sha256 ~ '^0x[a-f0-9]{64}$'),
  state text NOT NULL CHECK (state IN ('LEASED', 'SUBMITTED', 'SUBMISSION_UNKNOWN', 'FAILED_SOURCE', 'FINALIZED')),
  leased_at timestamptz NOT NULL DEFAULT now(),
  lease_expires_at timestamptz NOT NULL,
  rpc_status text CHECK (rpc_status IS NULL OR length(rpc_status) BETWEEN 1 AND 128),
  rpc_error_code text CHECK (rpc_error_code IS NULL OR length(rpc_error_code) BETWEEN 1 AND 128),
  updated_at timestamptz NOT NULL DEFAULT now(),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id, id),
  FOREIGN KEY (org_id, preparation_id) REFERENCES orb_preparation(org_id, id),
  FOREIGN KEY (org_id, signer_user_id) REFERENCES orb_user(org_id, id),
  UNIQUE (org_id, preparation_id)
);

CREATE INDEX IF NOT EXISTS orb_broadcast_lease_page
  ON orb_broadcast_lease (org_id, row_no, id);

CREATE INDEX IF NOT EXISTS orb_broadcast_lease_active_idx
  ON orb_broadcast_lease (org_id, state, lease_expires_at)
  WHERE state IN ('LEASED', 'SUBMISSION_UNKNOWN');

CREATE UNIQUE INDEX IF NOT EXISTS orb_broadcast_lease_tx_uq
  ON orb_broadcast_lease (network, tx_hash)
  WHERE tx_hash IS NOT NULL;

ALTER TABLE orb_broadcast_lease ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_broadcast_lease FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_broadcast_lease;
CREATE POLICY tenant ON orb_broadcast_lease
  USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid)
  WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);

GRANT SELECT, INSERT, UPDATE ON orb_broadcast_lease TO orbitra_runtime;

-- 3. Extend orb_idempotency with nullable HTTP replay columns (retains E06 schema & UNIQUE key).
ALTER TABLE orb_idempotency
  ADD COLUMN IF NOT EXISTS method text
    CHECK (method IS NULL OR (length(method) BETWEEN 1 AND 16 AND method ~ '^[A-Z]+$')),
  ADD COLUMN IF NOT EXISTS path text
    CHECK (path IS NULL OR length(path) BETWEEN 1 AND 512),
  ADD COLUMN IF NOT EXISTS http_status integer
    CHECK (http_status IS NULL OR http_status BETWEEN 100 AND 599),
  ADD COLUMN IF NOT EXISTS response_body_json jsonb;

CREATE INDEX IF NOT EXISTS orb_idempotency_org_expires_idx
  ON orb_idempotency (org_id, expires_at);

GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
