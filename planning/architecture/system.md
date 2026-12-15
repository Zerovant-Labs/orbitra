# System boundaries
```mermaid
flowchart LR
  Wallet --> Web --> SDK --> API
  Planner --> API
  API --> PG[(PostgreSQL)]
  API --> Simulation
  Wallet --> Policy --> Rail
  Rail --> Provider --> Destination
  Destination --> Vault --> Deposit
  Vault --> Beneficiary
  Policy --> Indexer
  Destination --> Indexer
  Indexer --> PG --> Queue --> Observer
  Observer --> Provider
  API --> ReadOnlyEvidence
  Operator --> Manifest
  Manifest --> Rail
```

| Owner and component | Input → output | Persistence and failure | Limit |
|---|---|---|---|
| E08 wallet and app | session and Prepared → signature or reference | memory only, clear on account switch, resume by intent | one confirmation at a time |
| E01 domain and treasury | BoundIntent → Held and Dispatched | persistent nonce and budget, atomic reverts | 8 signers per role |
| E02 reducer and vault | evidence → postings and claims | persistent claims and replay cursor, review mismatch | one active claim per digest |
| E03 Circle | quote and attestation → mint proof | chain nonce, delay on outage | single burn per intent |
| E04 OFT | options and GUID → remote receipt | peer and lock accounting, reject unknown | one backed pair |
| E05 ITS | tokenId and command → credit | manager state, reject reset | one registered test asset |
| E06 API | session request → typed decision | transactional idempotency, reject stale | 64 KiB body |
| E06 indexer and outbox | closed facts → ordered projection | checkpoint atomically, lease retry | 4 readers, 2 consumers |
| E07 planner and SDK | target and snapshot → proposal | immutable quote, no retries of writes | one proposal per snapshot |
| E08 docs | Markdown and manifest → pages | checksum-pinned build, hide missing proof | one approved release |
| L0 observability and operator | metrics and manifest → incident record | off-host backup, manual resume | one release writer |
## Shared rail interface
L0 declares `RailV1` in crates/rail-common/src/lib.rs. Implement Send + Sync, typed Result<T,DomainError> with async methods capabilities() → Vec<RouteCapability>, quote(QuoteRequest) → Quote, prepare(BoundIntent) → Prepared, observe(ChainTransaction) → Vec<RailFact>. Only Circle implements FundingV1.prepare_funding(Quote) and MintV1.prepare_mint(ProviderMessage). SDK submits wallet references via Submit. No server signer. RailFact enum variants Source(ChainTransaction), Message(ProviderMessage,Metadata), Credit(Receipt) and Dispute(Incident). Metadata discriminants CircleV2{nonce:B32,attestationHash:B32}, OftV2{guid:B32,srcEid:u32,dstEid:u32}, ItsV1{commandId:B32,tokenId:B32}. Errors use errors.yaml. Browser consumes provided bindings only. Domain and receipt DTOs from L0 generated module avoid cyclic crate dependencies. E06 owns all SQL access. E02 reducer consumes ordered facts and returns transitions and entries without I/O.

## Custody and authority handoff
Use one isolated source treasury per active demonstration asset. The prefunded test treasury holds the policy-controlled assets and has no owner sweep. The Stellar-side OFT locks its own backing. ITS token managers hold the bridge issuance authority. External issuer and provider administration are explicit trust assumptions. Testnet issuers and route deployers are separate from treasury approvers. Human fee accounts authorize native gas only for the current invocation. The Sepolia vault can transfer only to its pinned reference deposit or the immutable beneficiary. The application credits real testnet token deposits with a beneficiary-only withdrawal. A dashboard receipt never substitutes for that credit.

Each producer registers its public interface in the H0 entrypoint. Stub functions return typed unavailable errors. The API and SDK import generated DTOs, never worker-private directories. The E06 indexer accepts RailFact records after independent verification and submits an ordered aggregate to E02. E02 returns a list of proposed Transition and LedgerEntry records. E06 persists them atomically. E07 reads bounded snapshot data through E06. Neither E02 nor E07 obtains database or wallet credentials.
