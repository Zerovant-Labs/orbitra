# Known Limitations and Live Testnet Gating

Orbitra is an unaudited prototype built for cross-chain treasury workflows between Stellar Testnet and Ethereum Sepolia. Test assets only.

## 1. Current Verification Boundary (`LOCAL` vs `TESTNET`)

- **Local verification complete:** All 15 Rust workspace crates, 4 Soroban `wasm32v1-none` contracts, Solidity test suites (`tests/e02`, `tests/e04`), PostgreSQL 17 schema + forced RLS + backup/restore parity, TypeScript/Rust SDK parity, and Next.js web/Playwright checks run in `ORBITRA_MODE=LOCAL` against deterministic fixtures and local HTTP mocks.
- **Live testnet executions (`NOT_RUN`):** `L01` through `L08` on public Stellar Testnet and Ethereum Sepolia require funded operator test accounts, live RPC endpoints (`ORBITRA_SOROBAN_RPC_URL`, `ORBITRA_SEPOLIA_RPC_URL`), and deployed contract addresses bound into a signed `TESTNET` manifest (`config/testnet.schema.json`).
- **No published testnet proof yet:** Explorer links and transaction hashes for live testnets remain omitted until the harnesses in `scripts/testnet/` are executed with funded testnet keys.

## 2. Route and Recovery Boundaries

- **Conditional recovery only:** Destination reclaim and retry apply exclusively to outbound Circle CCTP transfers with `ACTION = REFERENCE_DEPOSIT` (`TRANSFER_AND_ACTION`, domain `27 -> 0`) executed through `OrbitraVault.sol` and `ReferenceDeposit.sol`.
- **Single-winner 24-hour timelock:** When a downstream `ReferenceDeposit` call reverts or cannot credit within the window, the designated beneficiary can retry or claim a single exact `reclaim` inside `OrbitraVault` after `86400` seconds.
- **Non-recoverable `TRANSFER` routes:** Standard bridge transfers - inbound Circle CCTP (`0 -> 27`), LayerZero V2 OFT (`ORBLZ`, EID `40600 -> 40161`), and Axelar ITS (`ORBAX`, `stellar-2026-q1-2 -> ethereum-sepolia`) - do not support vault reclaim once the source dispatch transaction commits.
- **Precision rules:** Stellar uses 7 decimal stroops (`10^-7`), whereas EVM USDC and bridge contracts use 6 decimals (`10^-6`). Outbound Stellar -> Sepolia amounts must satisfy `gross % 10 == 0`; sub-unit dust is rejected pre-dispatch.

## 3. Authority and Security Scope

- **No autonomous agent spend:** Delegated agent runtimes (`crates/agent`) can only propose bounded intents within active grants. Every dispatch requires human approval over exact `BoundIntent::digest` and on-chain verification by `treasury-policy`.
- **Off-chain database non-authoritative:** PostgreSQL 17 with forced RLS tracks accounting reservations, projections, and reconciliation state, and never authorizes token movement on-chain.
- **No independent audit or mainnet support:** Mainnet deployment, real-value stablecoins, and arbitrary smart contract custody are excluded.
