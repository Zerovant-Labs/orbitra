# Orbitra Architecture

> **Environment and status:** Testnet-only (`stellar:testnet` and Sepolia `eip155:11155111`). Unaudited. Test assets only (`USDC` testnet, `ORBLZ`, `ORBAX`). No mainnet deployment, real customer funds, or third-party security audit exists.

This directory documents Orbitra's system architecture, trust boundaries, cross-chain settlement sequences, PostgreSQL schema, Soroban contract interface, and R3 architectural decisions.

All facts trace directly to the canonical repository sources:
- [testnet.manifest.json](../../config/testnet.manifest.json) (R2.1 testnet addresses and runtime endpoints)
- [route-matrix.yaml](../../spec/route-matrix.yaml) (4 directed routes across 3 rails)
- [lib.rs](../../contracts/stellar/treasury-policy/src/lib.rs) (`TreasuryPolicy` Soroban public interface)
- [0001_foundation.sql](../../migrations/0001_foundation.sql) (34 baseline RLS tables)
- [BASELINE.md](../../planning/r3/BASELINE.md) (R2.1 to R3 delta and open gaps)
- [decisions.yaml](../../planning/r3/decisions.yaml) (R3 ADRs)
- [source-register.md](../../planning/r3/source-register.md) (official external source checks as of 2026-12-19)

## Documents

| Document | Contents | Primary diagrams |
| --- | --- | --- |
| [system.md](./system.md) | Runtime topology, 4 directed routes / 3 rails, API boundary, R2.1 vs R3 status | `flowchart LR` |
| [trust-boundaries.md](./trust-boundaries.md) | Security boundaries, role separation, fail-closed mitigations, provider trust assumptions | `flowchart TD` |
| [settlement-sequences.md](./settlement-sequences.md) | Outbound/inbound CCTP, 86,400s reclaim, LayerZero OFT, Axelar ITS, intent lifecycle | `sequenceDiagram`, `flowchart LR` |
| [data-model.md](./data-model.md) | 34 baseline RLS tables, double-entry ledger buckets, indexes, migrations `0001`-`0005` | `erDiagram` |
| [contract-interfaces.md](./contract-interfaces.md) | Deployed R2.1 testnet IDs, external rail addresses, 22 `TreasuryPolicy` public methods | `flowchart LR` |
| [decisions.md](./decisions.md) | `ADR-R3-01` through `ADR-R3-07`, pinned packages, WalletConnect QR scope exception | None (tables and prose) |

## Reading Path

```mermaid
flowchart LR
  idx["README.md"] --> sys["system.md"]
  sys --> tb["trust-boundaries.md"]
  sys --> seq["settlement-sequences.md"]
  sys --> dm["data-model.md"]
  sys --> ci["contract-interfaces.md"]
  tb --> dec["decisions.md"]
  ci --> dec
  dm --> dec
```

## Snapshot: Historical R2.1 vs Pending R3 Work

- **Historical R2.1 baseline (`L01..L08`):** Deployed testnet contracts listed in [testnet.manifest.json](../../config/testnet.manifest.json) under epoch `0x1111111111111111111111111111111111111111111111111111111111111111` (revision `R2.1`, spec digest `e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`). Existing Soroban rail deployments bind a single treasury address in `__constructor` and still run bytecode prior to the `UsedDigest(BytesN<32>)` replay-map update in local source.
- **Pending R3 work:**
  - Per-treasury contract isolation by deploying a dedicated `TreasuryPolicy` and rail instance set under a new R3 manifest epoch (`ADR-R3-02`, proposed).
  - Real SEP-10 XDR Ed25519 verification, EIP-4361 SIWE EIP-191 secp256k1 recovery, and OS CSPRNG token generation in `crates/api` (`ADR-R3-01`, accepted).
  - Multi-wallet client adapters pinned to `@creit.tech/stellar-wallets-kit` `2.8.0`, `@stellar/stellar-sdk` `17.5.0`, and minimal EIP-6963 + EIP-1193 discovery (`ADR-R3-04`, accepted with scope exception).
  - Strict `TESTNET` fail-closed boundaries: rejecting missing/localhost `ORBITRA_ORIGIN`, disabling `sessionStorage` hydration, starting web state collections empty, and reporting real indexer checkpoint lag (`ADR-R3-03`, accepted).
  - Canonical asset/decimal metadata from [route-matrix.yaml](../../spec/route-matrix.yaml) in the web UI (`ADR-R3-06`, accepted), replacing hardcoded 7-decimal assumptions for `ORBAX` (actual: 6).
  - Single Markdown documentation source replacing duplicated `apps/web/src/docs.ts` (`ADR-R3-05`, proposed).
  - Additive database migrations `0003`-`0005` (planned/in progress) on top of the 34 baseline RLS tables in [0001_foundation.sql](../../migrations/0001_foundation.sql) and 3 projection views in `0002_projection.sql`.
- **Scope exception (not shipped):** WalletConnect / mobile QR login is excluded under `ADR-R3-04` because no Reown/WalletConnect `projectId` is available. The UI must not expose a fake or disabled QR button as supported.

See [../index.md](../index.md) for the repository documentation root.
