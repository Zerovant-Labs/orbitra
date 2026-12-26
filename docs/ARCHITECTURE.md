# Architecture

This page describes how Tallyrail is built and where each trust boundary sits. Every component named here exists in the repository. Canonical specifications are linked, not copied: [spec/openapi.yaml](../spec/openapi.yaml), [spec/transitions.yaml](../spec/transitions.yaml), [spec/route-matrix.yaml](../spec/route-matrix.yaml), [spec/domain-types.yaml](../spec/domain-types.yaml).

Tallyrail is a testnet release, not audited, on Stellar Testnet and Ethereum Sepolia. See [LIMITATIONS.md](LIMITATIONS.md) and [SECURITY.md](SECURITY.md).

## Components

| Component | Path | Role |
|---|---|---|
| `TreasuryPolicy` (Soroban) | `contracts/stellar/treasury-policy/` | On-chain authority: policy versions, grants, approvals, reservations, dispatch, pause, revoke |
| `RailCctp`, `RailLayerzero`, `RailAxelar` (Soroban) | `contracts/stellar/rail-*/` | Provider-specific source execution. Called by the policy contract on dispatch |
| `OrbitraVault`, `ReferenceDeposit` (EVM) | `contracts/external/settlement/` | Destination CCTP receiver, segregated claim, reference action, reclaim |
| `OrbitraTestOFT` (EVM) | `contracts/external/rail-layerzero/` | Destination OFT token for the LayerZero route |
| `orbitra-domain` | `crates/domain/` | Money types, checked arithmetic, canonical encodings |
| `orbitra-settlement` | `crates/settlement/` | Deterministic settlement reducer |
| `orbitra-rail-common` and rail crates | `crates/rail-*/` | Wire DTOs and provider clients (CCTP, LayerZero, Axelar) |
| `orbitra-api` | `crates/api/` | Axum HTTP API: sessions, policy evaluation, intent preparation, receipts, recovery views |
| `orbitra-indexer` | `crates/indexer/` | Observes chains, ingests evidence, writes projections, outbox and audit events |
| `orbitra-agent` | `crates/agent/` | Deterministic bounded planner; produces proposals only |
| `@orbitra/sdk`, `orbitra-sdk` | `packages/sdk/`, `crates/sdk/` | Typed clients for the API |
| Web app and docs portal | `apps/web/` | Next.js console and public site, proxies `/api/v1` |
| PostgreSQL 17 | `migrations/` | Tenant-scoped projections and records (non-authoritative) |
| Caddy, Dockerfiles | `infra/release/`, `compose.yaml` | Release topology |

## 1. Overall architecture and trust boundaries

```mermaid
flowchart LR
  subgraph Users["Humans and wallets (hold keys)"]
    A[Admin / approver wallets]
    O[Operator]
    B[Beneficiary EOA on Sepolia]
  end
  subgraph Agent["Delegated agent (no spend authority)"]
    P[orbitra-agent planner]
  end
  subgraph Offchain["Tallyrail services (non-authoritative)"]
    W[apps/web]
    API[orbitra-api]
    IDX[orbitra-indexer]
    DB[(PostgreSQL 17, forced RLS)]
  end
  subgraph Stellar["Stellar Testnet (authoritative)"]
    TP[TreasuryPolicy]
    RC[RailCctp]
    RL[RailLayerzero]
    RA[RailAxelar]
  end
  subgraph Providers["External providers (trusted for delivery)"]
    CCTP[Circle CCTP V2 + Iris attestation]
    LZ[LayerZero V2 endpoints + executor]
    AX[Axelar ITS + hub]
  end
  subgraph Sepolia["Ethereum Sepolia (authoritative)"]
    V[OrbitraVault]
    RD[ReferenceDeposit]
    OFT[OrbitraTestOFT]
    ITS[ORBAX InterchainToken]
  end
  A --> W
  O --> W
  W --> API
  P --> API
  API <--> DB
  IDX <--> DB
  A -- sign approve / activate --> TP
  O -- sign reserve / dispatch --> TP
  TP --> RC
  TP --> RL
  TP --> RA
  RC --> CCTP --> V
  RL --> LZ --> OFT
  RA --> AX --> ITS
  V --> RD
  B -- execute / reclaim --> V
  IDX -. read-only RPC .-> Stellar
  IDX -. read-only RPC .-> Sepolia
  API -. read-only RPC and Iris .-> Providers
```

Boundaries that matter:

- Spend authority exists only in `TreasuryPolicy` and in wallets that sign for it. The API, indexer, database and agent cannot move funds.
- The database is a projection and record store. It never authorizes token movement.
- Providers are trusted for message delivery and attestation. Tallyrail verifies amounts and digests on the destination (`OrbitraVault` checks the CCTP message, hook and balance delta).

## 2. Treasury creation and policy activation

```mermaid
sequenceDiagram
  participant Admin as Admin wallet
  participant Web as apps/web
  participant API as orbitra-api
  participant DB as PostgreSQL
  participant TP as TreasuryPolicy
  participant IDX as orbitra-indexer
  Admin->>API: POST /auth/challenge, POST /auth/verify (SEP-10)
  API-->>Admin: session cookie + CSRF token
  Admin->>API: POST /treasuries (Idempotency-Key, X-Orbitra-CSRF)
  API->>DB: insert treasury (org scoped)
  Admin->>API: POST /treasuries/{id}/accounts (link proof)
  Admin->>API: POST /treasuries/{id}/policies (draft)
  Admin->>API: POST .../policies/{pid}/simulate
  API-->>Admin: evaluation, no side effects
  Admin->>API: POST .../policies/{pid}/activate
  API-->>Admin: prepared transaction (not yet active)
  Admin->>TP: activate(admin, version, rules) signed by admin
  TP-->>TP: version must equal current + 1, validate rules, store policy hash
  IDX->>TP: read events (Activated)
  IDX->>DB: project policy ACTIVE
```

A policy is active only after the `activate` transaction is confirmed on `TreasuryPolicy`. The API response to `/activate` is a preparation, not an activation. Field semantics: [TREASURY_POLICIES.md](TREASURY_POLICIES.md).

## 3. Agent proposal and human approval

```mermaid
sequenceDiagram
  participant Agent as orbitra-agent Planner
  participant API as orbitra-api
  participant Human as Approver wallet(s)
  participant TP as TreasuryPolicy
  Agent->>API: POST /treasuries/{id}/agent-proposals
  API-->>Agent: proposal (deficit, quote, fee, requiresHumanApproval)
  Human->>API: POST /treasuries/{id}/intents (from proposal)
  API->>API: evaluate against policy and grant
  Human->>API: POST /intents/{id}/approvals
  Human->>TP: approve(admin, BoundIntent, until) signed per approver
  Note over TP: admin must differ from proposer, until equals intent deadline
  Human->>API: POST /intents/{id}/prepare
  API-->>Human: reserve and dispatch transactions to sign
```

The planner computes `deficit = max(0, target - observedDestination - matchedInboundCommitted)`, checks the grant, and returns a proposal. It cannot approve, reserve or dispatch. See [AGENT_DELEGATION.md](AGENT_DELEGATION.md).

## 4. Outbound settlement

```mermaid
sequenceDiagram
  participant Op as Operator wallet
  participant TP as TreasuryPolicy
  participant Rail as Rail contract (Soroban)
  participant Prov as Provider network
  participant Dst as Sepolia destination
  participant IDX as orbitra-indexer
  Op->>TP: reserve(operator, BoundIntent)
  Note over TP: checks version, policy hash, beneficiary, route, action, caps, approvals threshold
  TP-->>TP: outcome HELD, held += gross
  Op->>TP: dispatch(operator, BoundIntent)
  TP->>Rail: burn / send_oft / send_its
  TP-->>TP: outcome DISPATCHED, used(day) += gross, lifetime += gross
  Rail->>Prov: message
  Prov->>Dst: delivery
  IDX->>Dst: observe receipt events
  IDX->>IDX: reduce evidence into status
```

Status values come from `Status` in [spec/domain-types.yaml](../spec/domain-types.yaml): `DRAFT`, `AWAITING_APPROVAL`, `AUTHORIZED`, `RESERVED`, `PREPARED`, `SUBMITTED`, `FINALIZED`, `PENDING`, `DELIVERED`, `RECEIVED`, `ACTION_PENDING`, `COMPLETED`, `RECOVERABLE`, `RECLAIMED`, and others. Detail: [SETTLEMENT.md](SETTLEMENT.md).

## 5. Inbound funding

```mermaid
sequenceDiagram
  participant Admin as Admin wallet
  participant TP as TreasuryPolicy
  participant EOA as Linked Sepolia EOA
  participant CCTP as CCTP V2 (Sepolia)
  participant Iris as Iris attestation
  participant Stellar as Stellar CCTP forwarder
  Admin->>TP: approve_funding(admin, digest, until)
  Note over TP: single use per digest, no budget counters consumed
  EOA->>CCTP: depositForBurn (assisted, EOA signs)
  CCTP->>Iris: attestation
  Iris-->>Stellar: mint_and_forward
```

Route `cctp-sepolia-stellar-usdc-v1` is a `TRANSFER` with no vault and no recovery path. Inbound funding is not governed by the outbound policy caps. The web app labels it assisted and requires EOA confirmation.

## 6. Provider-specific execution

```mermaid
flowchart TB
  TP[TreasuryPolicy.dispatch] --> R{route id}
  R -- 1 CCTP_OUT --> C1[RailCctp.burn]
  C1 --> C2[Circle V2 burn, ORB1 hook with digest, beneficiary, handler, minimum]
  C2 --> C3[Iris attestation]
  C3 --> C4[OrbitraVault.receiveCctp]
  C4 --> C5[claim FUNDED]
  R -- 3 OFT_OUT --> L1[RailLayerzero.send_oft]
  L1 --> L2[lock ORBLZ, LayerZero V2 packet]
  L2 --> L3[Executor lzReceive on OrbitraTestOFT]
  L3 --> L4[mint on Sepolia]
  R -- 4 ITS_OUT --> A1[RailAxelar.send_its]
  A1 --> A2[burn ORBAX, SendToHub via Axelar hub]
  A2 --> A3[mint ORBAX InterchainToken on Sepolia]
```

Only the CCTP route has a destination vault, a downstream action and recovery. LayerZero and Axelar routes are plain `TRANSFER`s. Route facts: [SUPPORTED_ROUTES.md](SUPPORTED_ROUTES.md).

## 7. Destination recovery (CCTP route only)

```mermaid
stateDiagram-v2
  [*] --> FUNDED: receiveCctp verifies message and balance delta
  FUNDED --> SPENT: execute(attempt) succeeds, deposit credited
  FUNDED --> RECOVERABLE: execute rejected with Capacity, or 86400s elapsed
  RECOVERABLE --> SPENT: execute(attempt + 1) succeeds
  RECOVERABLE --> RECLAIMED: reclaim by beneficiary
  SPENT --> [*]
  RECLAIMED --> [*]
```

`execute` and `reclaim` are callable only by the claim beneficiary. Attempts must be sequential. Other reverts in `ReferenceDeposit` bubble up and leave the claim unchanged. Detail: [RECOVERY.md](RECOVERY.md).

## 8. Indexing and reconciliation

```mermaid
flowchart LR
  RPC1[Soroban RPC] --> IDX
  RPC2[Sepolia RPC] --> IDX
  IRIS[Iris, LayerZero Scan, Axelarscan] --> IDX
  subgraph IDX[orbitra-indexer]
    WAL[WAL staging file]
    ING[ingest: dedupe by provider message key]
    CP[checkpoint]
    OB[outbox jobs]
    AU[audit events]
  end
  WAL --> ING --> CP
  ING --> DB[(PostgreSQL 17)]
  ING --> OB
  ING --> AU
  OB --> API[orbitra-api / webhooks-ready topics]
  DB --> API
  API --> UI[Ledger, audit, receipt views]
```

- The indexer binary (`crates/indexer/src/main.rs`) has `daemon`, `poll-once`, `recover-wal`, `probe-rpc` and lease commands. `recover-wal` replays staged WAL records after a crash.
- Ingest is idempotent by provider message key and writes checkpoints, outbox jobs and append-only audit events. `verify_ledger_balanced` checks the ledger per treasury.
- Evidence is monotonic. Missing evidence is unknown, not success. Provider webhooks do not change financial state.
- PostgreSQL 17 holds 34 tables (`migrations/0001_foundation.sql`) with `ENABLE` and `FORCE ROW LEVEL SECURITY` bound to `orbitra.org`. The runtime role `orbitra_runtime` has no `BYPASSRLS`, `DELETE` or `TRUNCATE`. `0002_projection.sql` adds the `security_invoker` balance projection.
- The database never creates spend permission. Balances shown are observations plus reservations, with freshness.

## Runtime topology

`compose.yaml` defines `db`, `api`, `indexer`, `web` and `caddy`. Caddy (`infra/release/Caddyfile`) terminates TLS and routes to web and API. `ORBITRA_MODE=LOCAL` uses fixtures and loopback mocks; `ORBITRA_MODE=TESTNET` requires `config/testnet.manifest.json`, wallet auth configuration and PostgreSQL 17, and fails closed otherwise.

## Related

[PRODUCT.md](PRODUCT.md), [INTEGRATION.md](INTEGRATION.md), [TESTING.md](TESTING.md), [LIMITATIONS.md](LIMITATIONS.md).
