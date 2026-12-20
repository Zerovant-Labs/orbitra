# Data Model

> **Environment and status:** Testnet-only (`stellar:testnet` and Sepolia `eip155:11155111`). Unaudited. Test assets only (`USDC` testnet, `ORBLZ`, `ORBAX`). Schema below documents [0001_foundation.sql](../../migrations/0001_foundation.sql) directly (34 baseline RLS tables). R3 additive migrations `0003`-`0005` are planned/in progress.

PostgreSQL stores tenant-isolated off-chain state, append-only evidence and audit chains, outbox work items, and balanced double-entry ledger entries. Every table enables and forces Row Level Security (`ENABLE ROW LEVEL SECURITY` and `FORCE ROW LEVEL SECURITY`) scoped to `nullif(current_setting('orbitra.org', true), '')::uuid`.

## Core Entity Relationships

```mermaid
erDiagram
  orb_organization ||--o{ orb_user : "has"
  orb_organization ||--o{ orb_treasury : "owns"
  orb_treasury ||--o{ orb_account_binding : "binds"
  orb_treasury ||--o{ orb_policy_version : "versions"
  orb_treasury ||--o{ orb_delegation : "grants"
  orb_user ||--o{ orb_delegation : "receives"
  orb_treasury ||--o{ orb_quote : "quotes"
  orb_account_binding ||--o{ orb_quote : "sources"
  orb_quote ||--|| orb_intent : "creates"
  orb_policy_version ||--o{ orb_intent : "governs"
  orb_user ||--o{ orb_intent : "proposes"
  orb_intent ||--o{ orb_approval : "collects"
  orb_user ||--o{ orb_approval : "signs"
  orb_intent ||--o| orb_reservation : "holds"
  orb_intent ||--o{ orb_execution_attempt : "executes"
  orb_intent ||--o| orb_provider_message : "dispatches"
  orb_chain_transaction ||--o{ orb_provider_message : "originates"
  orb_provider_message ||--o| orb_receipt : "settles"
  orb_chain_transaction ||--o{ orb_receipt : "confirms"
  orb_receipt ||--o{ orb_destination_action : "triggers"
  orb_receipt ||--o| orb_recovery_claim : "escrows"
  orb_treasury ||--o{ orb_ledger_entry : "books"
  orb_ledger_entry ||--o| orb_adjustment : "replaces"
```

## All 34 Baseline RLS Tables

Every table carries `org_id` (except `orb_organization`, which filters on `id`) and `FORCE ROW LEVEL SECURITY` with policy `tenant`.

### Tenancy, Identity, and Auth (5 tables)

| Table | Purpose | Runtime Grants (`orbitra_runtime`) | Key Constraints / Notes |
| --- | --- | --- | --- |
| `orb_organization` | Tenant root | `SELECT` | RLS policy `tenant` matches `id` |
| `orb_user` | Wallet-bound user and role | `SELECT` | Roles: `ADMIN`, `OPERATOR`, `AUDITOR`, `DEVELOPER`, `AGENT`, `PUBLIC`; `UNIQUE (org_id, wallet)` |
| `orb_session` | Active session token hashes | `SELECT`, `INSERT`, `UPDATE(revoked)` | `UNIQUE (token_hash)` (64-hex digest) |
| `orb_challenge` | Single-use auth challenges | `SELECT`, `INSERT`, `UPDATE(used)` | `kind IN ('SEP10', 'SIWE')`; `digest bytea UNIQUE`; policy uses `USING` only |
| `orb_idempotency` | Request idempotency cache | `SELECT`, `INSERT`, `UPDATE` | `UNIQUE (org_id, user_id, operation, key)` |

### Treasury and Policy (4 tables)

| Table | Purpose | Runtime Grants (`orbitra_runtime`) | Key Constraints / Notes |
| --- | --- | --- | --- |
| `orb_treasury` | Treasury contract binding and epoch | `SELECT`, `INSERT`, `UPDATE(paused)` | `UNIQUE (epoch, contract)` |
| `orb_account_binding` | Verified Stellar or Sepolia account | `SELECT`, `INSERT`, `UPDATE(enabled)` | `network IN ('stellar:testnet', 'eip155:11155111')`; `UNIQUE (network, address)` |
| `orb_policy_version` | Versioned policy rules and digest | `SELECT`, `INSERT`, `UPDATE(state)` | `state IN ('DRAFT', 'ACTIVE', 'PAUSED', 'REVOKED', 'EXPIRED')`; requires JSON keys `start`, `end`, `threshold`, `asset`, `daily`, `perIntent`, `exposure`; partial unique index `orb_active` |
| `orb_delegation` | Bounded agent delegation | `SELECT`, `INSERT`, `UPDATE(revoked)` | Restricted to the 4 canonical route IDs; `cap >= 0` |

### Intents and Approvals (5 tables)

| Table | Purpose | Runtime Grants (`orbitra_runtime`) | Key Constraints / Notes |
| --- | --- | --- | --- |
| `orb_quote` | Frozen `EXACT_IN` quote snapshot | `SELECT`, `INSERT` | `action IN ('TRANSFER', 'REFERENCE_DEPOSIT')`; `gross > fee_cap AND fee <= fee_cap AND minimum > 0` |
| `orb_intent` | Canonical transfer intent and status | `SELECT`, `INSERT`, `UPDATE(status, revision)` | 23 lifecycle states; `UNIQUE (org_id, digest)`, `UNIQUE (org_id, quote_id)`, `UNIQUE (org_id, treasury_id, nonce)` |
| `orb_approval` | Per-admin approval record | `SELECT`, `INSERT`, `UPDATE(state)` | `state IN ('REQUESTED', 'APPROVED', 'REJECTED', 'CONSUMED', 'VOID')`; `UNIQUE (org_id, intent_id, user_id)` |
| `orb_reservation` | Budget reservation hold | `SELECT`, `INSERT`, `UPDATE(state)` | `state IN ('HELD', 'USED', 'RELEASED')`; `UNIQUE (org_id, intent_id)`; `gross > 0` |
| `orb_agent_proposal` | Bounded agent proposal snapshot | `SELECT`, `INSERT` | `UNIQUE (org_id, delegation_id, snapshot)` |

### Execution, Chains, and Settlement (7 tables)

| Table | Purpose | Runtime Grants (`orbitra_runtime`) | Key Constraints / Notes |
| --- | --- | --- | --- |
| `orb_execution_attempt` | Signing/submission attempts per phase | `SELECT`, `INSERT`, `UPDATE(state)` | 15 phases (`ACTIVATE`..`CREATE`); `UNIQUE (org_id, intent_id, phase, sequence)` |
| `orb_preparation` | Prepared unsigned tx bytes and nonce | `SELECT`, `INSERT`, `UPDATE(tx_hash, closed)` | Partial unique index `orb_nonce` on `(network, signer, nonce) WHERE NOT closed`; policy uses `USING` only |
| `orb_chain_transaction` | Observed on-chain transactions | `SELECT`, `INSERT` | `UNIQUE (network, tx_hash)`; `result IN ('PENDING', 'CONFIRMED', 'FAILED', 'UNKNOWN')` |
| `orb_provider_message` | Cross-chain message identity | `SELECT`, `INSERT`, `UPDATE` | `UNIQUE (route, message_key)`, `UNIQUE (intent_id)` |
| `orb_receipt` | Confirmed destination arrival | `SELECT`, `INSERT` | `UNIQUE (message_id)`, `UNIQUE (intent_id)`; `actual > 0` |
| `orb_destination_action` | Destination `TRANSFER` or `REFERENCE_DEPOSIT` | `SELECT`, `INSERT` | `UNIQUE (org_id, receipt_id, sequence)` |
| `orb_recovery_claim` | Recoverable escrow balance tracking | `SELECT`, `INSERT`, `UPDATE(state, remaining)` | `state IN ('FUNDED', 'RECOVERABLE', 'SPENT', 'RECLAIMED')`; enforces `remaining = 0` when `SPENT`/`RECLAIMED`, `remaining = funded` when `FUNDED`/`RECOVERABLE` |

### Accounting, Audit, and Evidence (6 tables)

| Table | Purpose | Runtime Grants (`orbitra_runtime`) | Key Constraints / Notes |
| --- | --- | --- | --- |
| `orb_ledger_entry` | Append-only double-entry postings | `SELECT`, `INSERT` | `UNIQUE (org_id, posting_key)`; `debit <> credit AND amount > 0` |
| `orb_adjustment` | Dual-approved correcting entry link | `SELECT`, `INSERT` | `UNIQUE (org_id, original_id)`; `first_id <> second_id AND original_id <> replacement_id` |
| `orb_balance_observation` | RPC balance snapshots per height/hash | `SELECT`, `INSERT` | `UNIQUE (org_id, account_id, asset, height, block_hash)` |
| `orb_audit_event` | Hash-chained audit log | `SELECT`, `INSERT` | `UNIQUE (org_id, digest)`; unique index `orb_head` on `(org_id, treasury_id, previous)` |
| `orb_evidence` | Content-addressed evidence references | `SELECT`, `INSERT` | `UNIQUE (org_id, digest)` |
| `orb_fact_link` | Subject-to-evidence join table | `SELECT`, `INSERT` | Composite PK `(org_id, subject_id, evidence_id, kind)`; policy uses `USING` only |

### Operations, Indexing, and State Log (5 tables)

| Table | Purpose | Runtime Grants (`orbitra_runtime`) | Key Constraints / Notes |
| --- | --- | --- | --- |
| `orb_indexer_checkpoint` | Per-network stream height/cursor | `SELECT`, `INSERT`, `UPDATE` | `UNIQUE (org_id, network, stream)` |
| `orb_outbox_job` | Durable leased background jobs | `SELECT`, `INSERT`, `UPDATE` | `UNIQUE (org_id, dedup)`; partial index `orb_ready` where `outcome = 'PENDING'` |
| `orb_inbox` | Deduplicated ingested chain events | `SELECT`, `INSERT` | `UNIQUE (org_id, network, event_key)` |
| `orb_incident` | Operational discrepancy records | `SELECT`, `INSERT`, `UPDATE` | Linked to `treasury_id` and `evidence_id` |
| `orb_transition` | Append-only state machine transition log | `SELECT`, `INSERT` | `machine IN ('action', 'delivery', 'policy', 'proposal', 'receipt', 'recovery', 'reservation', 'source')`; `UNIQUE (org_id, subject_id, revision)` |

### Deferred P-Tier Webhooks (2 tables)

| Table | Purpose | Runtime Grants (`orbitra_runtime`) | Key Constraints / Notes |
| --- | --- | --- | --- |
| `orb_webhook_subscription` | Webhook target registry (disabled) | None | Matches intentionally absent P-tier webhook endpoints (HTTP `404`) |
| `orb_delivery_attempt` | Webhook delivery attempts (disabled) | None | `UNIQUE (org_id, subscription_id, evidence_id, sequence)` |

Total: **34 tables** (`5 + 4 + 5 + 7 + 6 + 5 + 2 = 34`).

## Double-Entry Ledger Buckets and Invariants

`orb_ledger_entry` restricts both `debit` and `credit` to 10 buckets:
`opening`, `free`, `held`, `transit`, `bridge`, `fees`, `claim`, `deposit`, `beneficiary`, `discrepancy`.

Enforced in PostgreSQL and `crates/indexer/src/ingest.rs`:
- `amount > 0` (non-zero posting)
- `debit <> credit` (no self-posting)
- `UNIQUE (org_id, posting_key)` (idempotent posting)
- Signed bucket sum equals `0` across ingested postings
- Append-only: `orbitra_runtime` has `SELECT, INSERT` only; corrections use `orb_adjustment` requiring two distinct users (`first_id <> second_id`).

## Key Indexes

| Index | Table | Definition / Purpose |
| --- | --- | --- |
| `orb_active` | `orb_policy_version` | Unique `(org_id, treasury_id) WHERE state IN ('ACTIVE', 'PAUSED')` - at most one active/paused policy per treasury |
| `orb_ready` | `orb_outbox_job` | `(org_id, due_at, lease_until) WHERE outcome = 'PENDING'` - ready job polling |
| `orb_head` | `orb_audit_event` | Unique `(org_id, treasury_id, previous)` - linear hash chain per treasury |
| `orb_nonce` | `orb_preparation` | Unique `(network, signer, nonce) WHERE NOT closed` - blocks concurrent signer nonce reuse |

Pagination across tables uses keyset-friendly `*_page` indexes over `(org_id, [treasury_id,] row_no, id)`.

## RLS Enforcement Note

- 31 tables define `CREATE POLICY tenant ON ... USING (org_id = ...) WITH CHECK (org_id = ...)` (`orb_organization` compares `id`).
- 3 tables appended at the end of `0001_foundation.sql` (`orb_challenge`, `orb_preparation`, `orb_fact_link`) omit explicit `WITH CHECK` in DDL; PostgreSQL still applies the `USING` expression on writes.
- Sequence usage is granted via `GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO orbitra_runtime`.

## Migration Sequence

| Migration | Status | Summary |
| --- | --- | --- |
| `0001_foundation.sql` | Baseline | 34 RLS tables, `orbitra_runtime` role, least-privilege grants, partial unique indexes |
| `0002_projection.sql` | Baseline (verified) | 3 projection views verified in `crates/api/src/pg.rs` and `crates/indexer/src/pg.rs` alongside `pg_advisory_lock(7421901)` |
| `0003`-`0005` | Planned / in progress (R3) | R3 additive migrations extending the baseline schema without dropping historical R2.1 rows; exact DDL will be documented once merged |

## Related Documents

- [system.md](./system.md)
- [trust-boundaries.md](./trust-boundaries.md)
- [settlement-sequences.md](./settlement-sequences.md)
