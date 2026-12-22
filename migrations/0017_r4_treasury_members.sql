-- Orbitra R4 Migration 0017: treasury-scoped membership narrowing (GOV-10, T-GOV10).
-- A row narrows an org member to a read-only AUDITOR view of one treasury. It can never widen: the
-- organization role stays the ceiling and the API refuses a grant above it. No row = legacy behaviour.
-- Adds 1 table (50 -> 51). Idempotent. Rollback = stop reading/writing; rows stay as evidence.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_treasury_member (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  user_id uuid NOT NULL,
  role text NOT NULL CHECK (role = 'AUDITOR'),
  granted_by uuid NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  revoked_at timestamptz,
  PRIMARY KEY (org_id, treasury_id, user_id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, user_id) REFERENCES orb_user(org_id, id)
);
CREATE INDEX IF NOT EXISTS orb_treasury_member_by_user ON orb_treasury_member (org_id, user_id);

ALTER TABLE orb_treasury_member ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_treasury_member FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_treasury_member;
CREATE POLICY tenant ON orb_treasury_member
  USING (org_id = nullif(current_setting('orbitra.org', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('orbitra.org', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON orb_treasury_member TO orbitra_runtime;

COMMIT;
