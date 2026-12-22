-- B01/B02 (D-078): append-only record of prepared governance and limit transactions.
-- A row is a request a wallet may sign. It grants no authority; the policy contract decides.
-- There is no result column on purpose: the result is read from orb_chain_transaction by tx_hash,
-- so only a chain observation can set it.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_governance_proposal (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  action text NOT NULL CHECK (action ~ '^[A-Z_]{1,40}$'),
  params jsonb NOT NULL CHECK (jsonb_typeof(params) = 'object'),
  effect jsonb NOT NULL,
  contract text NOT NULL CHECK (length(contract) = 56),
  function text NOT NULL CHECK (length(function) BETWEEN 1 AND 32),
  signer text NOT NULL CHECK (length(signer) = 56),
  unsigned text NOT NULL CHECK (length(unsigned) BETWEEN 1 AND 131072),
  digest text NOT NULL CHECK (digest ~ '^0x[a-f0-9]{64}$'),
  tx_hash text CHECK (tx_hash ~ '^0x[a-f0-9]{64}$'),
  config_action integer CHECK (config_action BETWEEN 1 AND 9),
  config_payload text CHECK (config_payload ~ '^0x[a-f0-9]{64}$'),
  config_when text CHECK (config_when IN ('ALWAYS', 'THRESHOLD_ABOVE_ONE', 'CAP_RAISED')),
  created_by uuid NOT NULL,
  idem_key text NOT NULL CHECK (length(idem_key) BETWEEN 1 AND 128),
  body_hash text NOT NULL CHECK (body_hash ~ '^0x[a-f0-9]{64}$'),
  created_at timestamptz NOT NULL,
  expires_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  UNIQUE (org_id, id),
  UNIQUE (org_id, created_by, idem_key),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id),
  FOREIGN KEY (org_id, created_by) REFERENCES orb_user(org_id, id),
  CHECK (num_nonnulls(config_action, config_payload, config_when) IN (0, 3))
);
CREATE INDEX IF NOT EXISTS orb_governance_proposal_page
  ON orb_governance_proposal (org_id, treasury_id, row_no DESC);

ALTER TABLE orb_governance_proposal ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_governance_proposal FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_governance_proposal;
CREATE POLICY tenant ON orb_governance_proposal
  USING (org_id = nullif(current_setting('orbitra.org', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('orbitra.org', true), '')::uuid);
-- No UPDATE or DELETE: the record is append-only for the service role.
GRANT SELECT, INSERT ON orb_governance_proposal TO orbitra_runtime;

COMMIT;
