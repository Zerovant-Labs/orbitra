-- R4 0013: recipient-scoped receipt shares (A68, EVD-13). Additive; old readers keep working.
-- A share holds only the operator-approved projection. Public reads go through orb_share_lookup, which
-- matches the exact receipt id AND token digest and skips expired or revoked rows. No tenant-wide public read.
-- Idempotent: safe to run on every start. Rollback = stop calling the share routes; rows stay as evidence.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_share (
  receipt_id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  intent_id uuid NOT NULL,
  token_digest text NOT NULL CHECK (token_digest ~ '^0x[a-f0-9]{64}$'),
  actor_id uuid NOT NULL,
  consent_id uuid NOT NULL,
  projection jsonb NOT NULL,
  created_at timestamptz NOT NULL,
  expires_at timestamptz NOT NULL,
  revoked_at timestamptz,
  revoked_by uuid,
  reads bigint NOT NULL DEFAULT 0 CHECK (reads >= 0),
  last_read_at timestamptz,
  PRIMARY KEY (receipt_id),
  UNIQUE (token_digest),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  CHECK (expires_at > created_at),
  CHECK ((revoked_at IS NULL) = (revoked_by IS NULL))
);
CREATE INDEX IF NOT EXISTS orb_share_by_intent ON orb_share (org_id, treasury_id, intent_id);

ALTER TABLE orb_share ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_share FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_share;
CREATE POLICY tenant ON orb_share
  USING (org_id = nullif(current_setting('orbitra.org', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('orbitra.org', true), '')::uuid);
-- The lookup function pins these two settings; they select exactly one row and nothing else.
DROP POLICY IF EXISTS share_public_read ON orb_share;
CREATE POLICY share_public_read ON orb_share FOR SELECT
  USING (receipt_id::text = nullif(current_setting('orbitra.share_receipt', true), '')
     AND token_digest = nullif(current_setting('orbitra.share_digest', true), ''));
DROP POLICY IF EXISTS share_public_touch ON orb_share;
CREATE POLICY share_public_touch ON orb_share FOR UPDATE
  USING (receipt_id::text = nullif(current_setting('orbitra.share_receipt', true), '')
     AND token_digest = nullif(current_setting('orbitra.share_digest', true), ''))
  WITH CHECK (receipt_id::text = nullif(current_setting('orbitra.share_receipt', true), '')
     AND token_digest = nullif(current_setting('orbitra.share_digest', true), ''));

-- Returns the approved projection only (text), or NULL for unknown, wrong token, expired or revoked.
-- Callers cannot tell those cases apart.
CREATE OR REPLACE FUNCTION orb_share_lookup(p_receipt uuid, p_digest text, p_now timestamptz)
RETURNS text
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE r text;
BEGIN
  PERFORM set_config('orbitra.share_receipt', p_receipt::text, true);
  PERFORM set_config('orbitra.share_digest', p_digest, true);
  UPDATE orb_share SET reads = reads + 1, last_read_at = p_now
    WHERE receipt_id = p_receipt AND token_digest = p_digest
      AND revoked_at IS NULL AND expires_at > p_now
    RETURNING projection::text INTO r;
  PERFORM set_config('orbitra.share_receipt', '', true);
  PERFORM set_config('orbitra.share_digest', '', true);
  RETURN r;
END
$$;
REVOKE ALL ON FUNCTION orb_share_lookup(uuid, text, timestamptz) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION orb_share_lookup(uuid, text, timestamptz) TO orbitra_runtime;

GRANT SELECT, INSERT, UPDATE ON orb_share TO orbitra_runtime;

COMMIT;
