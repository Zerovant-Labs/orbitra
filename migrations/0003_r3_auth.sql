-- Orbitra R3 Migration 0003: Authentication, Sessions, Invitations, Account Link Challenges
-- Additive migration applied in lexical order after 0001_foundation.sql and 0002_projection.sql.
-- Strict invariants: FORCE ROW LEVEL SECURITY + tenant USING/WITH CHECK policy on every table,
-- least-privilege grants to orbitra_runtime (no DELETE/TRUNCATE), tenant-composite FKs.
--
-- Pre-org REGISTER note:
--   A pre-org self-service REGISTER challenge has no tenant org_id yet. To preserve Orbitra's
--   strict FORCE RLS invariant on 100% of public tables, this migration intentionally does NOT
--   create an un-RLS'd orb_registration_challenge table. See planning/r3/db-migrations.md for
--   the two RLS-preserving options (bootstrap_org_id or SECURITY DEFINER wrapper) deferred to
--   the self-service registration follow-up migration.

BEGIN;

-- 1. Create orb_invitation before adding orb_challenge.(org_id, invitation_id) FK.
CREATE TABLE IF NOT EXISTS orb_invitation (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  wallet text NOT NULL CHECK (length(wallet) BETWEEN 1 AND 56 AND wallet ~ '^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$'),
  role text NOT NULL CHECK (role IN ('ADMIN', 'OPERATOR', 'AUDITOR', 'DEVELOPER', 'AGENT')),
  token_hash text NOT NULL CHECK (length(token_hash) BETWEEN 1 AND 66 AND token_hash ~ '^0x[a-f0-9]{64}$'),
  created_by_user_id uuid NOT NULL,
  expires_at timestamptz NOT NULL,
  used_at timestamptz,
  revoked_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id, id),
  FOREIGN KEY (org_id, created_by_user_id) REFERENCES orb_user(org_id, id),
  UNIQUE (token_hash),
  CHECK (used_at IS NULL OR revoked_at IS NULL)
);

CREATE INDEX IF NOT EXISTS orb_invitation_page
  ON orb_invitation (org_id, row_no, id);

CREATE INDEX IF NOT EXISTS orb_invitation_org_wallet_active_idx
  ON orb_invitation (org_id, wallet, expires_at DESC)
  WHERE used_at IS NULL AND revoked_at IS NULL;

ALTER TABLE orb_invitation ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_invitation FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_invitation;
CREATE POLICY tenant ON orb_invitation
  USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid)
  WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);

GRANT SELECT, INSERT, UPDATE(used_at, revoked_at) ON orb_invitation TO orbitra_runtime;

-- 2. Extend orb_challenge additively and tighten tenant RLS policy with explicit WITH CHECK.
ALTER TABLE orb_challenge
  ADD COLUMN IF NOT EXISTS purpose text NOT NULL DEFAULT 'LOGIN'
    CHECK (purpose IN ('LOGIN', 'REGISTER', 'ACCEPT_INVITE', 'LINK_ACCOUNT')),
  ADD COLUMN IF NOT EXISTS format text NOT NULL DEFAULT 'SEP10_XDR'
    CHECK (format IN ('SEP10_XDR', 'SIWE_MESSAGE')),
  ADD COLUMN IF NOT EXISTS payload_b64 text
    CHECK (payload_b64 IS NULL OR length(payload_b64) BETWEEN 1 AND 16384),
  ADD COLUMN IF NOT EXISTS expected_domain text
    CHECK (expected_domain IS NULL OR length(expected_domain) BETWEEN 1 AND 255),
  ADD COLUMN IF NOT EXISTS expected_uri text
    CHECK (expected_uri IS NULL OR length(expected_uri) BETWEEN 1 AND 512),
  ADD COLUMN IF NOT EXISTS nonce text
    CHECK (nonce IS NULL OR length(nonce) BETWEEN 1 AND 128),
  ADD COLUMN IF NOT EXISTS treasury_id uuid,
  ADD COLUMN IF NOT EXISTS invitation_id uuid,
  ADD COLUMN IF NOT EXISTS used_at timestamptz;

-- Backfill legacy SIWE rows that lacked an explicit format column on insert.
UPDATE orb_challenge
  SET format = 'SIWE_MESSAGE'
  WHERE kind = 'SIWE'
    AND payload_b64 IS NULL
    AND format = 'SEP10_XDR';

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'orb_challenge_org_treasury_fk'
      AND conrelid = 'public.orb_challenge'::regclass
  ) THEN
    ALTER TABLE orb_challenge
      ADD CONSTRAINT orb_challenge_org_treasury_fk
      FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id);
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'orb_challenge_org_invitation_fk'
      AND conrelid = 'public.orb_challenge'::regclass
  ) THEN
    ALTER TABLE orb_challenge
      ADD CONSTRAINT orb_challenge_org_invitation_fk
      FOREIGN KEY (org_id, invitation_id) REFERENCES orb_invitation(org_id, id);
  END IF;
END
$$;

CREATE INDEX IF NOT EXISTS orb_challenge_org_wallet_idx
  ON orb_challenge (org_id, wallet, expires_at DESC);

CREATE UNIQUE INDEX IF NOT EXISTS orb_challenge_org_nonce_uq
  ON orb_challenge (org_id, nonce)
  WHERE nonce IS NOT NULL;

CREATE INDEX IF NOT EXISTS orb_challenge_org_invitation_idx
  ON orb_challenge (org_id, invitation_id)
  WHERE invitation_id IS NOT NULL;

ALTER TABLE orb_challenge ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_challenge FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_challenge;
CREATE POLICY tenant ON orb_challenge
  USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid)
  WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);

GRANT UPDATE(used_at) ON orb_challenge TO orbitra_runtime;

-- 3. Extend orb_session additively and invalidate pre-R3 sessions lacking csrf_hash.
ALTER TABLE orb_session
  ADD COLUMN IF NOT EXISTS csrf_hash text
    CHECK (csrf_hash IS NULL OR (length(csrf_hash) BETWEEN 1 AND 66 AND csrf_hash ~ '^0x[a-f0-9]{64}$')),
  ADD COLUMN IF NOT EXISTS idle_expires_at timestamptz,
  ADD COLUMN IF NOT EXISTS created_at timestamptz NOT NULL DEFAULT now(),
  ADD COLUMN IF NOT EXISTS auth_version text NOT NULL DEFAULT 'R3'
    CHECK (auth_version IN ('R2_LEGACY', 'R3')),
  ADD COLUMN IF NOT EXISTS org_selected boolean NOT NULL DEFAULT true;

UPDATE orb_session
  SET auth_version = 'R2_LEGACY', revoked = true
  WHERE csrf_hash IS NULL
    AND (auth_version <> 'R2_LEGACY' OR NOT revoked);

CREATE INDEX IF NOT EXISTS orb_session_active_idx
  ON orb_session (org_id, user_id, expires_at DESC)
  WHERE NOT revoked;

GRANT UPDATE(idle_expires_at, org_selected) ON orb_session TO orbitra_runtime;

-- 4. Create orb_account_link_challenge for treasury account ownership proofs (SEP-10 / SIWE).
CREATE TABLE IF NOT EXISTS orb_account_link_challenge (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  user_id uuid NOT NULL,
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  address text NOT NULL CHECK (length(address) BETWEEN 1 AND 56 AND address ~ '^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$'),
  kind text NOT NULL CHECK (kind IN ('SEP10', 'SIWE')),
  nonce text NOT NULL CHECK (length(nonce) BETWEEN 1 AND 128),
  payload_text text NOT NULL CHECK (length(payload_text) BETWEEN 1 AND 16384),
  digest text NOT NULL CHECK (length(digest) BETWEEN 1 AND 66 AND digest ~ '^0x[a-f0-9]{64}$'),
  expected_domain text NOT NULL CHECK (length(expected_domain) BETWEEN 1 AND 255),
  expected_uri text NOT NULL CHECK (length(expected_uri) BETWEEN 1 AND 512),
  expires_at timestamptz NOT NULL,
  used boolean NOT NULL DEFAULT false,
  used_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id, id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, user_id) REFERENCES orb_user(org_id, id),
  UNIQUE (digest),
  UNIQUE (org_id, nonce),
  CHECK ((network = 'stellar:testnet' AND kind = 'SEP10') OR (network = 'eip155:11155111' AND kind = 'SIWE')),
  CHECK ((network = 'stellar:testnet' AND address ~ '^[GC][A-Z2-7]{55}$') OR (network = 'eip155:11155111' AND address ~ '^0x[a-f0-9]{40}$')),
  CHECK (used_at IS NULL OR used)
);

CREATE INDEX IF NOT EXISTS orb_account_link_challenge_page
  ON orb_account_link_challenge (org_id, treasury_id, row_no, id);

CREATE INDEX IF NOT EXISTS orb_account_link_challenge_lookup_idx
  ON orb_account_link_challenge (org_id, treasury_id, user_id, address, expires_at DESC)
  WHERE NOT used;

ALTER TABLE orb_account_link_challenge ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_account_link_challenge FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_account_link_challenge;
CREATE POLICY tenant ON orb_account_link_challenge
  USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid)
  WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);

GRANT SELECT, INSERT, UPDATE(used, used_at) ON orb_account_link_challenge TO orbitra_runtime;

GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
