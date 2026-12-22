-- Orbitra R4 Migration 0024: mandated orders (B04-service) and proposal tools (C03-service).
-- Adds 6 tables (88 -> 94) and changes no existing table. Protocol times are UTC epoch seconds, amounts
-- are canonical atomic-unit strings. No row here grants spending authority: mandates only narrow what an
-- agent may dispatch. Idempotent. Rollback = stop routing the two modules and the dispatch gate; rows stay.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_department_budget (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 64),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  limit_atomic text NOT NULL CHECK (limit_atomic ~ '^[0-9]{1,38}$'),
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  UNIQUE (org_id, id),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_mandate (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  agent_user_id uuid NOT NULL,
  revision integer NOT NULL CHECK (revision >= 1),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  cap_atomic text NOT NULL CHECK (cap_atomic ~ '^[0-9]{1,38}$'),
  window_secs bigint NOT NULL CHECK (window_secs > 0),
  expires_at bigint NOT NULL,
  merchants jsonb NOT NULL,
  networks jsonb NOT NULL,
  actions jsonb NOT NULL,
  department_id uuid,
  decision_key text NOT NULL CHECK (decision_key ~ '^0x[a-f0-9]{64}$'),
  machine_key text CHECK (machine_key ~ '^0x[a-f0-9]{64}$'),
  machine_epoch bigint,
  machine_destination text,
  defense jsonb,
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  revoked_at bigint,
  UNIQUE (org_id, id),
  UNIQUE (org_id, treasury_id, agent_user_id, revision),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, department_id) REFERENCES orb_department_budget(org_id, id),
  CHECK ((machine_key IS NULL) = (machine_epoch IS NULL) AND (machine_key IS NULL) = (machine_destination IS NULL))
);

-- One hold. mandate_id NULL = a human department reservation. DISPATCHING never goes back.
CREATE TABLE IF NOT EXISTS orb_mandate_order (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  mandate_id uuid,
  department_id uuid,
  intent_id text,
  order_digest text NOT NULL CHECK (order_digest ~ '^0x[a-f0-9]{64}$'),
  amount_atomic text NOT NULL CHECK (amount_atomic ~ '^[0-9]{1,38}$'),
  max_total_debit text NOT NULL CHECK (max_total_debit ~ '^[0-9]{1,38}$'),
  expires_at bigint,
  state text NOT NULL DEFAULT 'HELD' CHECK (state IN ('HELD', 'DISPATCHING', 'RELEASED')),
  verdict text CHECK (verdict IN ('ALLOW', 'HOLD', 'BLOCK')),
  decision_seq bigint NOT NULL DEFAULT 0,
  created_by uuid NOT NULL,
  created_at bigint NOT NULL,
  dispatched_at bigint,
  released_at bigint,
  UNIQUE (org_id, id),
  -- An order digest is consumed once, released or not.
  UNIQUE (org_id, order_digest),
  FOREIGN KEY (org_id, mandate_id) REFERENCES orb_mandate(org_id, id),
  FOREIGN KEY (org_id, department_id) REFERENCES orb_department_budget(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_mandate_message (
  org_id uuid NOT NULL,
  mandate_id uuid NOT NULL,
  epoch bigint NOT NULL,
  seq bigint NOT NULL CHECK (seq >= 1),
  signed_terms text NOT NULL,
  order_id uuid NOT NULL,
  created_at bigint NOT NULL,
  PRIMARY KEY (org_id, mandate_id, epoch, seq),
  FOREIGN KEY (org_id, mandate_id) REFERENCES orb_mandate(org_id, id),
  FOREIGN KEY (org_id, order_id) REFERENCES orb_mandate_order(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_defense_freeze (
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  mandate_id uuid NOT NULL,
  route text NOT NULL,
  trigger_name text NOT NULL,
  expires_at bigint NOT NULL,
  created_at bigint NOT NULL,
  PRIMARY KEY (org_id, mandate_id, route, trigger_name),
  FOREIGN KEY (org_id, mandate_id) REFERENCES orb_mandate(org_id, id)
);

CREATE TABLE IF NOT EXISTS orb_tool_proposal (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  actor_id uuid NOT NULL,
  tool text NOT NULL CHECK (tool IN ('propose_transfer', 'propose_replenishment')),
  args jsonb NOT NULL,
  created_at bigint NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'orb_department_budget', 'orb_mandate', 'orb_mandate_order', 'orb_mandate_message',
    'orb_defense_freeze', 'orb_tool_proposal'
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

GRANT UPDATE (revoked_at) ON orb_mandate TO orbitra_runtime;
GRANT UPDATE (state, verdict, decision_seq, dispatched_at, released_at) ON orb_mandate_order TO orbitra_runtime;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;

COMMIT;
