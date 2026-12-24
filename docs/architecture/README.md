# Orbitra Architecture

> **Environment and status:** Testnet-only (`stellar:testnet` and Sepolia `eip155:11155111`). Unaudited. Test assets only (`USDC` testnet, `ORBLZ`, `ORBAX`). No mainnet deployment, real customer funds, or third-party security audit exists.

This directory documents Orbitra's system architecture, trust boundaries, cross-chain settlement sequences, PostgreSQL schema, Soroban contract interface, and R3 architectural decisions.

All facts trace directly to the canonical repository sources:
- [testnet.r2.1.manifest.json](../../config/testnet.r2.1.manifest.json) (R2.1 testnet addresses and runtime endpoints)
- [route-matrix.yaml](../../spec/route-matrix.yaml) (4 directed routes across 3 rails)
- [lib.rs](../../contracts/stellar/treasury-policy/src/lib.rs) (`TreasuryPolicy` Soroban public interface)
- [0001_foundation.sql](../../migrations/0001_foundation.sql) (34 baseline RLS tables)
- the R3 engineering baseline (R2.1 to R3 delta and open gaps)
- the R3 architectural decision record (R3 ADRs)
- verified official primary sources (official external source checks as of 2026-12-19)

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

## Snapshot: Historical R2.1 and Merged R3 Status

- **Historical R2.1 baseline (`L01..L08`):** Deployed testnet contracts listed in [testnet.r2.1.manifest.json](../../config/testnet.r2.1.manifest.json) under epoch `0x1111111111111111111111111111111111111111111111111111111111111111` (revision `R2.1`, spec digest `e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`).
- **Completed R3 integration items (live on `https://orbitra.zerovant-labs.tech`):**
  - Per-treasury contract isolation via user-signed `CreateContractV2` + indexer auto-discovery (`ADR-R3-02`, partial `L-R3-02` `CDSJ2VM6...` tx `946e0b47...`).
  - Real SEP-10 XDR Ed25519 verification (`Keypair.verify` + `ed25519-dalek`), EIP-4361 SIWE EIP-191 secp256k1 recovery, and OS CSPRNG token generation in `crates/api` (`ADR-R3-01`).
  - `/app` top-left wallet picker pinned to `@creit.tech/stellar-wallets-kit` `2.8.0` (`Varial` formerly Freighter, `xBull`, `Hana`, `Albedo`, `LOBSTR`, lazy-loaded Stellar WalletConnect QR) and EIP-6963 discovery (`ADR-R3-04` / narrowed `SE-R3-01`).
  - Strict `TESTNET` fail-closed boundaries: rejecting missing/localhost `ORBITRA_ORIGIN`, disabling `sessionStorage` fixture hydration, reporting real indexer lag (`ADR-R3-03`), canonical precision table including 6-decimal `ORBAX` (`ADR-R3-06`), disk-backed `docs.ts` (`ADR-R3-05`), and smooth ember/light UI (`ADR-R3-07`).
  - Additive database migrations `0003`-`0006` across `38` forced-RLS tables and `3` `security_invoker` views.
- **Narrowed scope exception (`SE-R3-01`):** EVM wallets use desktop EIP-6963 only (`MetaMask`, `Rabby`, `Coinbase Wallet` without mobile EVM WalletConnect QR), while Stellar supports lazy-loaded WalletConnect QR inside `/app` when `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID` is configured. Full browser-wallet proofs `L-R3-01..L-R3-13` remain `PENDING`.

See [../index.md](../index.md) for the repository documentation root.
