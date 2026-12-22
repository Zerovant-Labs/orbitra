-- R4 0012: route probes, operator cases and incident resolution. Additive; old readers keep working.
BEGIN;

-- Latest probe per route. A probe older than 90 seconds reads as unknown, never as ok.
CREATE TABLE IF NOT EXISTS orb_route_probe (
  org_id uuid NOT NULL,
  route_id text NOT NULL CHECK (length(route_id) BETWEEN 1 AND 128),
  observed_at timestamptz NOT NULL,
  outcome text NOT NULL CHECK (outcome IN ('OK', 'FAILED', 'TIMEOUT')),
  finality_lag_secs bigint NOT NULL CHECK (finality_lag_secs >= 0),
  PRIMARY KEY (org_id, route_id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id)
);

-- One operator case per subject (e.g. an unknown submission). Repeats touch chronology only.
CREATE TABLE IF NOT EXISTS orb_operator_case (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  subject_key text NOT NULL CHECK (length(subject_key) BETWEEN 1 AND 256),
  reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 200),
  owner text NOT NULL CHECK (length(owner) BETWEEN 1 AND 128),
  first_seen timestamptz NOT NULL,
  last_seen timestamptz NOT NULL,
  next_review timestamptz NOT NULL,
  notify_count integer NOT NULL DEFAULT 1 CHECK (notify_count >= 1),
  last_escalated_at timestamptz,
  status text NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'RESOLVED')),
  resolved_at timestamptz,
  resolution text CHECK (resolution IS NULL OR length(resolution) BETWEEN 1 AND 200),
  resolved_by text,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id, subject_key),
  CHECK (last_seen >= first_seen),
  CHECK ((status = 'RESOLVED') = (resolved_at IS NOT NULL AND resolution IS NOT NULL AND resolved_by IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS orb_operator_case_page ON orb_operator_case (org_id, treasury_id, row_no);

-- Audited incident resolution: orb_incident.closed stays; these columns record who/when/why.
ALTER TABLE orb_incident ADD COLUMN IF NOT EXISTS resolved_at timestamptz;
ALTER TABLE orb_incident ADD COLUMN IF NOT EXISTS resolution text CHECK (resolution IS NULL OR length(resolution) BETWEEN 1 AND 200);
ALTER TABLE orb_incident ADD COLUMN IF NOT EXISTS resolved_by text;

DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY['orb_route_probe', 'orb_operator_case'] LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS tenant ON %I', t);
    EXECUTE format(
      'CREATE POLICY tenant ON %I USING (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid) WITH CHECK (org_id = nullif(current_setting(''orbitra.org'', true), '''')::uuid)',
      t);
  END LOOP;
END
$$;

GRANT SELECT, INSERT, UPDATE ON orb_route_probe TO orbitra_runtime;
GRANT SELECT, INSERT, UPDATE ON orb_operator_case TO orbitra_runtime;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
