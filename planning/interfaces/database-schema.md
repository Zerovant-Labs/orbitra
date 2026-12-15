# PostgreSQL 17 catalogue
Normative DDL, embedded as a specification only. Run on a fresh dedicated database by a migration role. row_no is internal paging order. Camel-case wire names map to snake_case columns. Monetary strings pass integer grammar before binding as numeric. Validate embedded Rules against the identical wire schema before writing. No nullable values except an unobserved preparation tx_hash. Audit genesis previous is a zero digest. ChainTransaction stores only finalized observations. Preserve event bytes in an encrypted content-addressed evidence volume with a verified SHA-256 reference. subject_id/result_id are polymorphic, resolved by operation or kind under the same org. Verify intent, quote, policy and binding refer to one treasury within the write transaction.

Tenant-leading indexes support scoped list pagination and lookups. Composite unique constraints serialize provider deduplication, holds, approval and attempt races. The partial indexes bound active policies, signing leases and ready jobs. A wallet binding is exclusive across H organizations. Treasury-level access is organization-wide for H subject to role. No tenant comes from an untrusted object alone. Set transaction-local orbitra.org from verified context. For login use org hint and challenge verification before any identity disclosure. Runtime is a restricted non-owner without BYPASSRLS, schema creation, DELETE, TRUNCATE or role switching. Separate maintenance credentials and immutable off-host audit anchors protect against privileged rewriting.

```sql
BEGIN;
CREATE ROLE orbitra_runtime NOLOGIN;
CREATE TABLE orb_organization (
  id uuid NOT NULL,
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 256),
  created_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id)
);
ALTER TABLE orb_organization ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_organization FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_organization USING (id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT ON orb_organization TO orbitra_runtime;
CREATE TABLE orb_user (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  wallet text NOT NULL CHECK (length(wallet) BETWEEN 1 AND 56 AND wallet ~ '^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$'),
  role text NOT NULL CHECK (role IN ('ADMIN', 'OPERATOR', 'AUDITOR', 'DEVELOPER', 'AGENT', 'PUBLIC')),
  enabled boolean NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  UNIQUE (org_id,wallet)
);
CREATE INDEX orb_user_page ON orb_user (org_id,row_no,id);
ALTER TABLE orb_user ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_user FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_user USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT ON orb_user TO orbitra_runtime;
CREATE TABLE orb_treasury (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 256),
  contract text NOT NULL CHECK (length(contract) BETWEEN 1 AND 56 AND contract ~ '^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$'),
  epoch text NOT NULL CHECK (length(epoch) BETWEEN 1 AND 66 AND epoch ~ '^0x[a-f0-9]{64}$'),
  paused boolean NOT NULL,
  created_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  UNIQUE (epoch,contract)
);
CREATE INDEX orb_treasury_page ON orb_treasury (org_id,row_no,id);
ALTER TABLE orb_treasury ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_treasury FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_treasury USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(paused) ON orb_treasury TO orbitra_runtime;
CREATE TABLE orb_account_binding (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  address text NOT NULL CHECK (length(address) BETWEEN 1 AND 56 AND address ~ '^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$'),
  verified_at timestamptz NOT NULL,
  enabled boolean NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id),
  UNIQUE (network,address)
);
CREATE INDEX orb_account_binding_page ON orb_account_binding (org_id,treasury_id,row_no,id);
ALTER TABLE orb_account_binding ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_account_binding FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_account_binding USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(enabled) ON orb_account_binding TO orbitra_runtime;
CREATE TABLE orb_policy_version (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  version integer NOT NULL CHECK (version>=0),
  rules jsonb NOT NULL,
  digest text NOT NULL CHECK (length(digest) BETWEEN 1 AND 66 AND digest ~ '^0x[a-f0-9]{64}$'),
  state text NOT NULL CHECK (state IN ('DRAFT', 'ACTIVE', 'PAUSED', 'REVOKED', 'EXPIRED')),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id),
  UNIQUE (org_id,treasury_id,version),
  CHECK (version>0 AND jsonb_typeof(rules)='object' AND rules ?& ARRAY['start','end','threshold','asset','daily','perIntent','exposure'])
);
CREATE INDEX orb_policy_version_page ON orb_policy_version (org_id,treasury_id,row_no,id);
ALTER TABLE orb_policy_version ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_policy_version FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_policy_version USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(state) ON orb_policy_version TO orbitra_runtime;
CREATE TABLE orb_delegation (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  user_id uuid NOT NULL,
  route text NOT NULL CHECK (route IN ('cctp-stellar-sepolia-usdc-v1', 'cctp-sepolia-stellar-usdc-v1', 'oft-stellar-sepolia-orblz-v1', 'its-stellar-sepolia-orbax-v1')),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  cap numeric(38,0) NOT NULL CHECK (cap>=0),
  expires_at timestamptz NOT NULL,
  revoked boolean NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id),
  FOREIGN KEY (org_id,user_id) REFERENCES orb_user(org_id,id)
);
CREATE INDEX orb_delegation_page ON orb_delegation (org_id,treasury_id,row_no,id);
ALTER TABLE orb_delegation ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_delegation FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_delegation USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(revoked) ON orb_delegation TO orbitra_runtime;
CREATE TABLE orb_quote (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  account_id uuid NOT NULL,
  route text NOT NULL CHECK (route IN ('cctp-stellar-sepolia-usdc-v1', 'cctp-sepolia-stellar-usdc-v1', 'oft-stellar-sepolia-orblz-v1', 'its-stellar-sepolia-orbax-v1')),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  gross numeric(38,0) NOT NULL CHECK (gross>=0),
  beneficiary text NOT NULL CHECK (length(beneficiary) BETWEEN 1 AND 56 AND beneficiary ~ '^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$'),
  action text NOT NULL CHECK (action IN ('TRANSFER', 'REFERENCE_DEPOSIT')),
  destination_asset text NOT NULL CHECK (length(destination_asset) BETWEEN 1 AND 150),
  fee numeric(38,0) NOT NULL CHECK (fee>=0),
  fee_cap numeric(38,0) NOT NULL CHECK (fee_cap>=0),
  native_asset text NOT NULL CHECK (length(native_asset) BETWEEN 1 AND 150),
  native_cap numeric(38,0) NOT NULL CHECK (native_cap>=0),
  minimum numeric(38,0) NOT NULL CHECK (minimum>=0),
  expires_at timestamptz NOT NULL,
  snapshot text NOT NULL CHECK (length(snapshot) BETWEEN 1 AND 66 AND snapshot ~ '^0x[a-f0-9]{64}$'),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id),
  FOREIGN KEY (org_id,account_id) REFERENCES orb_account_binding(org_id,id),
  CHECK (gross>fee_cap AND fee<=fee_cap AND minimum>0)
);
CREATE INDEX orb_quote_page ON orb_quote (org_id,treasury_id,row_no,id);
ALTER TABLE orb_quote ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_quote FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_quote USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_quote TO orbitra_runtime;
CREATE TABLE orb_intent (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  quote_id uuid NOT NULL,
  policy_id uuid NOT NULL,
  proposer_id uuid NOT NULL,
  nonce text NOT NULL CHECK (length(nonce) BETWEEN 1 AND 66 AND nonce ~ '^0x[a-f0-9]{64}$'),
  digest text NOT NULL CHECK (length(digest) BETWEEN 1 AND 66 AND digest ~ '^0x[a-f0-9]{64}$'),
  deadline timestamptz NOT NULL,
  status text NOT NULL CHECK (status IN ('DRAFT', 'DENIED', 'AWAITING_APPROVAL', 'AUTHORIZED', 'RESERVED', 'PREPARED', 'SUBMISSION_UNKNOWN', 'SUBMITTED', 'FAILED_SOURCE', 'FINALIZED', 'PENDING', 'DELAYED', 'DELIVERED', 'RECEIVED', 'ACTION_PENDING', 'ACTION_FAILED', 'RECOVERABLE', 'RETRY_PENDING', 'COMPLETED', 'RECLAIMED', 'RECONCILIATION_REQUIRED', 'CANCELLED', 'EXPIRED')),
  revision integer NOT NULL CHECK (revision>=0),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id),
  FOREIGN KEY (org_id,quote_id) REFERENCES orb_quote(org_id,id),
  FOREIGN KEY (org_id,policy_id) REFERENCES orb_policy_version(org_id,id),
  FOREIGN KEY (org_id,proposer_id) REFERENCES orb_user(org_id,id),
  UNIQUE (org_id,digest),
  UNIQUE (org_id,quote_id),
  UNIQUE (org_id,treasury_id,nonce)
);
CREATE INDEX orb_intent_page ON orb_intent (org_id,treasury_id,row_no,id);
ALTER TABLE orb_intent ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_intent FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_intent USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(status,revision) ON orb_intent TO orbitra_runtime;
CREATE TABLE orb_approval (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  intent_id uuid NOT NULL,
  user_id uuid NOT NULL,
  digest text NOT NULL CHECK (length(digest) BETWEEN 1 AND 66 AND digest ~ '^0x[a-f0-9]{64}$'),
  expiry timestamptz NOT NULL,
  state text NOT NULL CHECK (state IN ('REQUESTED', 'APPROVED', 'REJECTED', 'CONSUMED', 'VOID')),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,intent_id) REFERENCES orb_intent(org_id,id),
  FOREIGN KEY (org_id,user_id) REFERENCES orb_user(org_id,id),
  UNIQUE (org_id,intent_id,user_id)
);
CREATE INDEX orb_approval_page ON orb_approval (org_id,row_no,id);
ALTER TABLE orb_approval ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_approval FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_approval USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(state) ON orb_approval TO orbitra_runtime;
CREATE TABLE orb_reservation (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  intent_id uuid NOT NULL,
  gross numeric(38,0) NOT NULL CHECK (gross>=0),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  expires_at timestamptz NOT NULL,
  state text NOT NULL CHECK (state IN ('HELD', 'USED', 'RELEASED')),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,intent_id) REFERENCES orb_intent(org_id,id),
  UNIQUE (org_id,intent_id),
  CHECK (gross>0)
);
CREATE INDEX orb_reservation_page ON orb_reservation (org_id,row_no,id);
ALTER TABLE orb_reservation ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_reservation FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_reservation USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(state) ON orb_reservation TO orbitra_runtime;
CREATE TABLE orb_execution_attempt (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  intent_id uuid NOT NULL,
  phase text NOT NULL CHECK (phase IN ('ACTIVATE', 'REVOKE', 'PAUSE', 'RESUME', 'DELEGATE', 'REMOVE', 'APPROVE', 'RESERVE', 'DISPATCH', 'MINT', 'DEPOSIT', 'RETRY', 'RECLAIM', 'VOID', 'CREATE')),
  sequence integer NOT NULL CHECK (sequence>=0),
  signer text NOT NULL CHECK (length(signer) BETWEEN 1 AND 56 AND signer ~ '^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$'),
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  unsigned_hash text NOT NULL CHECK (length(unsigned_hash) BETWEEN 1 AND 66 AND unsigned_hash ~ '^0x[a-f0-9]{64}$'),
  expires_at timestamptz NOT NULL,
  state text NOT NULL CHECK (state IN ('PREPARED', 'SUBMISSION_UNKNOWN', 'SUBMITTED', 'FINALIZED', 'FAILED_SOURCE')),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,intent_id) REFERENCES orb_intent(org_id,id),
  UNIQUE (org_id,intent_id,phase,sequence)
);
CREATE INDEX orb_execution_attempt_page ON orb_execution_attempt (org_id,row_no,id);
ALTER TABLE orb_execution_attempt ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_execution_attempt FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_execution_attempt USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(state) ON orb_execution_attempt TO orbitra_runtime;
CREATE TABLE orb_chain_transaction (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  tx_hash text NOT NULL CHECK (length(tx_hash) BETWEEN 1 AND 66 AND tx_hash ~ '^0x[a-f0-9]{64}$'),
  height numeric(38,0) NOT NULL CHECK (height>=0),
  block_hash text NOT NULL CHECK (length(block_hash) BETWEEN 1 AND 66 AND block_hash ~ '^0x[a-f0-9]{64}$'),
  result text NOT NULL CHECK (result IN ('PENDING', 'CONFIRMED', 'FAILED', 'UNKNOWN')),
  fee_asset text NOT NULL CHECK (length(fee_asset) BETWEEN 1 AND 150),
  fee numeric(38,0) NOT NULL CHECK (fee>=0),
  observed_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  UNIQUE (network,tx_hash)
);
CREATE INDEX orb_chain_transaction_page ON orb_chain_transaction (org_id,row_no,id);
ALTER TABLE orb_chain_transaction ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_chain_transaction FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_chain_transaction USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_chain_transaction TO orbitra_runtime;
CREATE TABLE orb_provider_message (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  intent_id uuid NOT NULL,
  route text NOT NULL CHECK (route IN ('cctp-stellar-sepolia-usdc-v1', 'cctp-sepolia-stellar-usdc-v1', 'oft-stellar-sepolia-orblz-v1', 'its-stellar-sepolia-orbax-v1')),
  source_tx_id uuid NOT NULL,
  message_key text NOT NULL CHECK (length(message_key) BETWEEN 1 AND 66 AND message_key ~ '^0x[a-f0-9]{64}$'),
  payload_hash text NOT NULL CHECK (length(payload_hash) BETWEEN 1 AND 66 AND payload_hash ~ '^0x[a-f0-9]{64}$'),
  outcome text NOT NULL CHECK (outcome IN ('PENDING', 'CONFIRMED', 'FAILED', 'UNKNOWN')),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,intent_id) REFERENCES orb_intent(org_id,id),
  FOREIGN KEY (org_id,source_tx_id) REFERENCES orb_chain_transaction(org_id,id),
  UNIQUE (route,message_key),
  UNIQUE (intent_id)
);
CREATE INDEX orb_provider_message_page ON orb_provider_message (org_id,row_no,id);
ALTER TABLE orb_provider_message ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_provider_message FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_provider_message USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE ON orb_provider_message TO orbitra_runtime;
CREATE TABLE orb_receipt (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  intent_id uuid NOT NULL,
  message_id uuid NOT NULL,
  tx_id uuid NOT NULL,
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  actual numeric(38,0) NOT NULL CHECK (actual>=0),
  fee numeric(38,0) NOT NULL CHECK (fee>=0),
  beneficiary text NOT NULL CHECK (length(beneficiary) BETWEEN 1 AND 56 AND beneficiary ~ '^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$'),
  observed_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,intent_id) REFERENCES orb_intent(org_id,id),
  FOREIGN KEY (org_id,message_id) REFERENCES orb_provider_message(org_id,id),
  FOREIGN KEY (org_id,tx_id) REFERENCES orb_chain_transaction(org_id,id),
  UNIQUE (message_id),
  UNIQUE (intent_id),
  CHECK (actual>0)
);
CREATE INDEX orb_receipt_page ON orb_receipt (org_id,row_no,id);
ALTER TABLE orb_receipt ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_receipt FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_receipt USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_receipt TO orbitra_runtime;
CREATE TABLE orb_destination_action (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  receipt_id uuid NOT NULL,
  sequence integer NOT NULL CHECK (sequence>=0),
  action text NOT NULL CHECK (action IN ('TRANSFER', 'REFERENCE_DEPOSIT')),
  result text NOT NULL CHECK (result IN ('PENDING', 'CONFIRMED', 'FAILED', 'UNKNOWN')),
  tx_id uuid NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,receipt_id) REFERENCES orb_receipt(org_id,id),
  FOREIGN KEY (org_id,tx_id) REFERENCES orb_chain_transaction(org_id,id),
  UNIQUE (org_id,receipt_id,sequence)
);
CREATE INDEX orb_destination_action_page ON orb_destination_action (org_id,row_no,id);
ALTER TABLE orb_destination_action ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_destination_action FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_destination_action USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_destination_action TO orbitra_runtime;
CREATE TABLE orb_recovery_claim (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  receipt_id uuid NOT NULL,
  beneficiary text NOT NULL CHECK (length(beneficiary) BETWEEN 1 AND 56 AND beneficiary ~ '^(G[A-Z2-7]{55}|C[A-Z2-7]{55}|0x[a-f0-9]{40})$'),
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  funded numeric(38,0) NOT NULL CHECK (funded>=0),
  remaining numeric(38,0) NOT NULL CHECK (remaining>=0),
  state text NOT NULL CHECK (state IN ('FUNDED', 'RECOVERABLE', 'SPENT', 'RECLAIMED')),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,receipt_id) REFERENCES orb_receipt(org_id,id),
  UNIQUE (org_id,receipt_id),
  CHECK (remaining <= funded AND funded>0 AND ((state IN ('SPENT','RECLAIMED') AND remaining=0) OR (state IN ('FUNDED','RECOVERABLE') AND remaining=funded)))
);
CREATE INDEX orb_recovery_claim_page ON orb_recovery_claim (org_id,row_no,id);
ALTER TABLE orb_recovery_claim ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_recovery_claim FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_recovery_claim USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(state,remaining) ON orb_recovery_claim TO orbitra_runtime;
CREATE TABLE orb_ledger_entry (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  debit text NOT NULL CHECK (debit IN ('opening', 'free', 'held', 'transit', 'bridge', 'fees', 'claim', 'deposit', 'beneficiary', 'discrepancy')),
  credit text NOT NULL CHECK (credit IN ('opening', 'free', 'held', 'transit', 'bridge', 'fees', 'claim', 'deposit', 'beneficiary', 'discrepancy')),
  amount numeric(38,0) NOT NULL CHECK (amount>=0),
  evidence_id text NOT NULL CHECK (length(evidence_id) BETWEEN 1 AND 66 AND evidence_id ~ '^0x[a-f0-9]{64}$'),
  posting_key text NOT NULL CHECK (length(posting_key) BETWEEN 1 AND 66 AND posting_key ~ '^0x[a-f0-9]{64}$'),
  occurred_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id),
  UNIQUE (org_id,posting_key),
  CHECK (debit <> credit AND amount>0)
);
CREATE INDEX orb_ledger_entry_page ON orb_ledger_entry (org_id,treasury_id,row_no,id);
ALTER TABLE orb_ledger_entry ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_ledger_entry FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_ledger_entry USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_ledger_entry TO orbitra_runtime;
CREATE TABLE orb_balance_observation (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  account_id uuid NOT NULL,
  asset text NOT NULL CHECK (length(asset) BETWEEN 1 AND 150),
  height numeric(38,0) NOT NULL CHECK (height>=0),
  block_hash text NOT NULL CHECK (length(block_hash) BETWEEN 1 AND 66 AND block_hash ~ '^0x[a-f0-9]{64}$'),
  observed numeric(38,0) NOT NULL CHECK (observed>=0),
  observed_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id),
  FOREIGN KEY (org_id,account_id) REFERENCES orb_account_binding(org_id,id),
  UNIQUE (org_id,account_id,asset,height,block_hash)
);
CREATE INDEX orb_balance_observation_page ON orb_balance_observation (org_id,treasury_id,row_no,id);
ALTER TABLE orb_balance_observation ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_balance_observation FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_balance_observation USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_balance_observation TO orbitra_runtime;
CREATE TABLE orb_audit_event (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  actor text NOT NULL CHECK (length(actor) BETWEEN 1 AND 256),
  kind text NOT NULL CHECK (length(kind) BETWEEN 1 AND 256),
  evidence_id text NOT NULL CHECK (length(evidence_id) BETWEEN 1 AND 66 AND evidence_id ~ '^0x[a-f0-9]{64}$'),
  previous text NOT NULL CHECK (length(previous) BETWEEN 1 AND 66 AND previous ~ '^0x[a-f0-9]{64}$'),
  digest text NOT NULL CHECK (length(digest) BETWEEN 1 AND 66 AND digest ~ '^0x[a-f0-9]{64}$'),
  trace_id uuid NOT NULL,
  occurred_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id),
  UNIQUE (org_id,digest)
);
CREATE INDEX orb_audit_event_page ON orb_audit_event (org_id,treasury_id,row_no,id);
ALTER TABLE orb_audit_event ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_audit_event FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_audit_event USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_audit_event TO orbitra_runtime;
CREATE TABLE orb_indexer_checkpoint (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  stream text NOT NULL CHECK (length(stream) BETWEEN 1 AND 256),
  height numeric(38,0) NOT NULL CHECK (height>=0),
  block_hash text NOT NULL CHECK (length(block_hash) BETWEEN 1 AND 66 AND block_hash ~ '^0x[a-f0-9]{64}$'),
  cursor text NOT NULL CHECK (length(cursor) BETWEEN 1 AND 256),
  updated_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  UNIQUE (org_id,network,stream)
);
CREATE INDEX orb_indexer_checkpoint_page ON orb_indexer_checkpoint (org_id,row_no,id);
ALTER TABLE orb_indexer_checkpoint ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_indexer_checkpoint FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_indexer_checkpoint USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE ON orb_indexer_checkpoint TO orbitra_runtime;
CREATE TABLE orb_outbox_job (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  topic text NOT NULL CHECK (length(topic) BETWEEN 1 AND 256),
  dedup text NOT NULL CHECK (length(dedup) BETWEEN 1 AND 66 AND dedup ~ '^0x[a-f0-9]{64}$'),
  subject_id uuid NOT NULL,
  due_at timestamptz NOT NULL,
  lease_until timestamptz NOT NULL,
  attempts integer NOT NULL CHECK (attempts>=0),
  outcome text NOT NULL CHECK (outcome IN ('PENDING', 'CONFIRMED', 'FAILED', 'UNKNOWN')),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  UNIQUE (org_id,dedup)
);
CREATE INDEX orb_outbox_job_page ON orb_outbox_job (org_id,row_no,id);
ALTER TABLE orb_outbox_job ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_outbox_job FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_outbox_job USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE ON orb_outbox_job TO orbitra_runtime;
CREATE TABLE orb_webhook_subscription (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  url text NOT NULL CHECK (length(url) BETWEEN 1 AND 256),
  state text NOT NULL CHECK (state IN ('DISABLED', 'ACTIVE')),
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id)
);
CREATE INDEX orb_webhook_subscription_page ON orb_webhook_subscription (org_id,treasury_id,row_no,id);
ALTER TABLE orb_webhook_subscription ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_webhook_subscription FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_webhook_subscription USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
CREATE TABLE orb_delivery_attempt (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  subscription_id uuid NOT NULL,
  evidence_id text NOT NULL CHECK (length(evidence_id) BETWEEN 1 AND 66 AND evidence_id ~ '^0x[a-f0-9]{64}$'),
  sequence integer NOT NULL CHECK (sequence>=0),
  result text NOT NULL CHECK (result IN ('PENDING', 'CONFIRMED', 'FAILED', 'UNKNOWN')),
  occurred_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,subscription_id) REFERENCES orb_webhook_subscription(org_id,id),
  UNIQUE (org_id,subscription_id,evidence_id,sequence)
);
CREATE INDEX orb_delivery_attempt_page ON orb_delivery_attempt (org_id,row_no,id);
ALTER TABLE orb_delivery_attempt ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_delivery_attempt FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_delivery_attempt USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
CREATE TABLE orb_incident (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  code text NOT NULL CHECK (length(code) BETWEEN 1 AND 256),
  evidence_id text NOT NULL CHECK (length(evidence_id) BETWEEN 1 AND 66 AND evidence_id ~ '^0x[a-f0-9]{64}$'),
  opened_at timestamptz NOT NULL,
  closed boolean NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id)
);
CREATE INDEX orb_incident_page ON orb_incident (org_id,treasury_id,row_no,id);
ALTER TABLE orb_incident ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_incident FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_incident USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE ON orb_incident TO orbitra_runtime;
CREATE TABLE orb_agent_proposal (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  treasury_id uuid NOT NULL,
  delegation_id uuid NOT NULL,
  quote_id uuid NOT NULL,
  reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 256),
  snapshot text NOT NULL CHECK (length(snapshot) BETWEEN 1 AND 66 AND snapshot ~ '^0x[a-f0-9]{64}$'),
  target numeric(38,0) NOT NULL CHECK (target>=0),
  created_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,treasury_id) REFERENCES orb_treasury(org_id,id),
  FOREIGN KEY (org_id,delegation_id) REFERENCES orb_delegation(org_id,id),
  FOREIGN KEY (org_id,quote_id) REFERENCES orb_quote(org_id,id),
  UNIQUE (org_id,delegation_id,snapshot)
);
CREATE INDEX orb_agent_proposal_page ON orb_agent_proposal (org_id,treasury_id,row_no,id);
ALTER TABLE orb_agent_proposal ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_agent_proposal FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_agent_proposal USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_agent_proposal TO orbitra_runtime;
CREATE TABLE orb_transition (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  subject_id uuid NOT NULL,
  machine text NOT NULL CHECK (machine IN ('action', 'delivery', 'policy', 'proposal', 'receipt', 'recovery', 'reservation', 'source')),
  prior text NOT NULL CHECK (length(prior) BETWEEN 1 AND 256),
  next text NOT NULL CHECK (length(next) BETWEEN 1 AND 256),
  actor text NOT NULL CHECK (length(actor) BETWEEN 1 AND 256),
  type text NOT NULL CHECK (length(type) BETWEEN 1 AND 256),
  revision integer NOT NULL CHECK (revision>=0),
  evidence_id text NOT NULL CHECK (length(evidence_id) BETWEEN 1 AND 66 AND evidence_id ~ '^0x[a-f0-9]{64}$'),
  attempt integer NOT NULL CHECK (attempt>=0),
  effective_at timestamptz NOT NULL,
  observed_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  UNIQUE (org_id,subject_id,revision),
  UNIQUE (org_id,subject_id,machine,next,evidence_id)
);
CREATE INDEX orb_transition_page ON orb_transition (org_id,row_no,id);
ALTER TABLE orb_transition ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_transition FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_transition USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_transition TO orbitra_runtime;
CREATE TABLE orb_session (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  user_id uuid NOT NULL,
  token_hash text NOT NULL CHECK (length(token_hash) BETWEEN 1 AND 66 AND token_hash ~ '^0x[a-f0-9]{64}$'),
  expires_at timestamptz NOT NULL,
  revoked boolean NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,user_id) REFERENCES orb_user(org_id,id),
  UNIQUE (token_hash)
);
CREATE INDEX orb_session_page ON orb_session (org_id,row_no,id);
ALTER TABLE orb_session ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_session FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_session USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(revoked) ON orb_session TO orbitra_runtime;
CREATE TABLE orb_idempotency (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  user_id uuid NOT NULL,
  operation text NOT NULL CHECK (length(operation) BETWEEN 1 AND 256),
  key uuid NOT NULL,
  body_hash text NOT NULL CHECK (length(body_hash) BETWEEN 1 AND 66 AND body_hash ~ '^0x[a-f0-9]{64}$'),
  result_id uuid NOT NULL,
  expires_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,user_id) REFERENCES orb_user(org_id,id),
  UNIQUE (org_id,user_id,operation,key)
);
CREATE INDEX orb_idempotency_page ON orb_idempotency (org_id,row_no,id);
ALTER TABLE orb_idempotency ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_idempotency FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_idempotency USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE ON orb_idempotency TO orbitra_runtime;
CREATE TABLE orb_inbox (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  event_key text NOT NULL CHECK (length(event_key) BETWEEN 1 AND 66 AND event_key ~ '^0x[a-f0-9]{64}$'),
  payload_hash text NOT NULL CHECK (length(payload_hash) BETWEEN 1 AND 66 AND payload_hash ~ '^0x[a-f0-9]{64}$'),
  height numeric(38,0) NOT NULL CHECK (height>=0),
  position integer NOT NULL CHECK (position>=0),
  observed_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  UNIQUE (org_id,network,event_key)
);
CREATE INDEX orb_inbox_page ON orb_inbox (org_id,row_no,id);
ALTER TABLE orb_inbox ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_inbox FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_inbox USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_inbox TO orbitra_runtime;
CREATE TABLE orb_evidence (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  network text NOT NULL CHECK (network IN ('stellar:testnet', 'eip155:11155111')),
  digest text NOT NULL CHECK (length(digest) BETWEEN 1 AND 66 AND digest ~ '^0x[a-f0-9]{64}$'),
  location text NOT NULL CHECK (length(location) BETWEEN 1 AND 256),
  captured_at timestamptz NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  UNIQUE (org_id,digest)
);
CREATE INDEX orb_evidence_page ON orb_evidence (org_id,row_no,id);
ALTER TABLE orb_evidence ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_evidence FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_evidence USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_evidence TO orbitra_runtime;
CREATE TABLE orb_adjustment (
  id uuid NOT NULL,
  org_id uuid NOT NULL,
  original_id uuid NOT NULL,
  replacement_id uuid NOT NULL,
  reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 256),
  first_id uuid NOT NULL,
  second_id uuid NOT NULL,
  row_no bigint GENERATED ALWAYS AS IDENTITY,
  PRIMARY KEY (id),
  FOREIGN KEY (org_id) REFERENCES orb_organization(id),
  UNIQUE (org_id,id),
  FOREIGN KEY (org_id,original_id) REFERENCES orb_ledger_entry(org_id,id),
  FOREIGN KEY (org_id,replacement_id) REFERENCES orb_ledger_entry(org_id,id),
  FOREIGN KEY (org_id,first_id) REFERENCES orb_user(org_id,id),
  FOREIGN KEY (org_id,second_id) REFERENCES orb_user(org_id,id),
  UNIQUE (org_id,original_id),
  CHECK (first_id <> second_id AND original_id <> replacement_id)
);
CREATE INDEX orb_adjustment_page ON orb_adjustment (org_id,row_no,id);
ALTER TABLE orb_adjustment ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_adjustment FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_adjustment USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid) WITH CHECK (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_adjustment TO orbitra_runtime;
CREATE UNIQUE INDEX orb_active ON orb_policy_version(org_id,treasury_id) WHERE state IN ('ACTIVE','PAUSED');
CREATE INDEX orb_ready ON orb_outbox_job(org_id,due_at,lease_until) WHERE outcome='PENDING';
CREATE UNIQUE INDEX orb_head ON orb_audit_event(org_id,treasury_id,previous);
CREATE TABLE orb_challenge (id uuid PRIMARY KEY,org_id uuid NOT NULL REFERENCES orb_organization(id),wallet text NOT NULL,kind text NOT NULL CHECK(kind IN ('SEP10','SIWE')),digest bytea NOT NULL UNIQUE,expires_at timestamptz NOT NULL,used boolean NOT NULL DEFAULT false);
CREATE TABLE orb_preparation (id uuid PRIMARY KEY,org_id uuid NOT NULL REFERENCES orb_organization(id),subject_id uuid NOT NULL,phase text NOT NULL,signer text NOT NULL,network text NOT NULL,nonce text NOT NULL,digest bytea NOT NULL,unsigned_bytes bytea NOT NULL,expires_at timestamptz NOT NULL,tx_hash text,closed boolean NOT NULL DEFAULT false);
CREATE UNIQUE INDEX orb_nonce ON orb_preparation(network,signer,nonce) WHERE NOT closed;
CREATE TABLE orb_fact_link (org_id uuid NOT NULL,subject_id uuid NOT NULL,evidence_id uuid NOT NULL,kind text NOT NULL,PRIMARY KEY(org_id,subject_id,evidence_id,kind),FOREIGN KEY(org_id,evidence_id) REFERENCES orb_evidence(org_id,id));
ALTER TABLE orb_challenge ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_challenge FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_challenge USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(used) ON orb_challenge TO orbitra_runtime;
ALTER TABLE orb_preparation ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_preparation FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_preparation USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT,UPDATE(tx_hash,closed) ON orb_preparation TO orbitra_runtime;
ALTER TABLE orb_fact_link ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_fact_link FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant ON orb_fact_link USING (org_id=nullif(current_setting('orbitra.org',true),'')::uuid);
GRANT SELECT,INSERT ON orb_fact_link TO orbitra_runtime;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime;
COMMIT;
```

## Processing transaction
Set org with SELECT set_config('orbitra.org', $1, true) after BEGIN. Runtime roles can read membership only. Operational bootstrap creates member data with separately reviewed credentials. Disable public role assignment in membership provisioning. Keep one transaction per aggregate write. Order audit and ledger appends by row_no. Serialize chain head insertion under locked treasury row, using previous hash and canonical event with digest omitted. Persist evidence as an immutable object before linking its SHA in SQL. A duplicate must match its original payload or open an incident.

Use SELECT FOR UPDATE SKIP LOCKED on due pending outbox rows with lease_until ≤ now(), ordered by due_at,id with LIMIT 1. New lease_until is the Unix epoch, then 30s during lease. Require matching prior lease_until for conditional completion. Two consumers per deployment. At most eight attempts with delays 2, 4, 8, 16, 30, 60 and 120 seconds. Dead-letter as FAILED, preserve evidence and alert. Observation and export only. Never broadcast from a leased job. Inbox records cover individual event positions. Provider message identifier for non-32-byte keys is SHA256 of exact provider bytes. Select intended aggregate through orb_fact_link. Store projection versions as ordered Transition rows. Single purpose transaction per reference in H. Never infer a settled credit from the provider ID alone.
