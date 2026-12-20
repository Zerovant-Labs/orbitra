# Judging Rubric Map (100 Points)

Verified DoraHacks `stellar-hacks-full-orbit` rubric from verified official primary sources (checked `2026-12-19`).

Timeline: opens `2026-12-14 08:00 UTC-8`, closes **`2026-12-29 12:00 PM UTC-8`**.

| Criterion | Weight | Tie-Breaker | Status Snapshot |
|---|---:|---|---|
| Working Product | `30` | Yes | `HISTORICAL R2.1` (`L01`-`L08`) `PASSED`; fresh R3 `L-R3-01`..`L-R3-13` `PENDING` |
| Innovation | `25` | No | Implemented in R2.1 contracts and settlement model; R3 isolation (`ADR-R3-02`) proposed |
| Market Fit | `25` | No | Clear treasury persona model and route limits; no live customer/TVL claims |
| Code Quality | `20` | No | Strong baseline controls; specific R3 gaps listed honestly below |

## 1. Working Product (30 pts, Tie-Breaker)

**Verified `HISTORICAL R2.1` evidence (`2026-12-18T17:00:30Z`, commit `563cc69`):**
- Public testnet deployment live at `https://orbitra.zerovant-labs.tech` (`/`, `/app`, `/status`, `/integrations`, `/demo`, `/docs`) backed by `orbitra-api`, `orbitra-web`, `orbitra-indexer`, and PostgreSQL 17 (`orbitra_testnet`).
- Circle CCTP V2 inbound (`L02`: standard burn + Fast Transfer burn) and outbound (`L03`: `1.0000000 USDC` `COMPLETED` through `ReferenceDeposit.execute` and `withdraw`).
- Recoverable failure path (`L04`: over-cap `2.0000000 USDC` marked `RECOVERABLE` and claimed via `OrbitraVault.reclaim`).
- LayerZero V2 OFT outbound (`L06`: `0.1000000 ORBLZ` -> `100000` atomic minted on Sepolia).
- Axelar ITS Hub outbound (`L07`: `1.000000 ORBAX` -> `1000000` atomic minted on Sepolia).
- Durable persistence (`L08`): `34` forced-RLS PostgreSQL 17 tables (expanded to `38` tables in R3), `5` live intents, `12` confirmed chain txs, `5` receipts, `1` `RECLAIMED` claim, `10` ledger postings, `5` chained audits, restart reload, and Rust/TS SDK HTTPS parity.

**Still `PENDING` / open gaps:**
- `L-R3-01`..`L-R3-13` (fresh R3 multi-wallet matrix): **`PENDING`** overall, with partial runs archived on `2026-12-20` for `L-R3-01` (self-service org `R3 Live`), `L-R3-02` (`CreateContractV2` `946e0b47...` -> `CDSJ2VM6...`), and `L-R3-08` (`2.0 USDC` burn `79380e93...`, awaiting `receiveCctp` + partner-managed `86400s` timelock).
- Narrowed scope exception `SE-R3-01`: desktop EIP-6963 browser wallets for EVM Sepolia (no mobile EVM WalletConnect QR); Stellar supports Varial (formerly Freighter), xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR inside `/app`.
- Reverse OFT (`ORBLZ`) and reverse ITS (`ORBAX`) routes: not implemented.

## 2. Innovation (25 pts)

**Verified design and R2.1 implementation:**
- Separates bridge delivery from destination business execution (`TRANSFER` vs `TRANSFER_AND_ACTION` in `spec/route-matrix.yaml`).
- Enforces bounded reclaim on eligible outbound CCTP `ReferenceDeposit` failures via `OrbitraVault` with a real `86400s` timelock instead of promising generic cross-chain reversal.
- Combines three distinct cross-chain rails (Circle CCTP V2, LayerZero V2 OFT, Axelar ITS Hub) behind one `TreasuryPolicy` contract with admin-gated `pin_wasm`, `upgrade`, `rollback`, and `set_rails`.
- Enforces 7-to-6 decimal dust rejection on `cctp-stellar-sepolia-usdc-v1`, `cctp-sepolia-stellar-usdc-v1`, and `oft-stellar-sepolia-orblz-v1` while keeping `its-stellar-sepolia-orbax-v1` exact at 6 decimals (`L05` Soroban error `#6`, verified official primary sources).

**Planned / not yet live:**
- Dedicated contract instance set per isolated treasury (`ADR-R3-02`, proposed for R3 `W2`). On R2.1, `TreasuryPolicy` governance is shared under one test admin key.

## 3. Market Fit (25 pts)

**Target workflow:**
- Treasury teams, fintech operators, DAOs, and bounded agents moving capital from Stellar to EVM destinations need authorization separation, fee/budget limits, replay protection, audit history, and clear failure handling.
- Orbitra explicitly labels which routes support destination reclaim and which are final `TRANSFER`-only paths.

**Explicit non-claims:**
- No claimed paying customers, pilot revenue, TVL, transaction volume, or mainnet adoption.
- Public testnet prototype only; unaudited; test assets only.

## 4. Code Quality (20 pts)

**Verified baseline strengths (`91f2ac7` -> `9dd6083`, `L01`, `L05`, `L08`):**
- Reproducible pinned toolchain documented in [README.md](../../README.md) (`Rust 1.100.1`, `wasm32v1-none`, `Node v22.22.0`, `pnpm 10.32.1`, `Foundry 1.5.1`, `solc 0.8.30`, `PostgreSQL 17.10+`).
- Single `Cargo.lock` crypto reuse (`ADR-R3-01`: `ed25519-dalek=3.0.0`, `k256=0.13.4`, `sha3=0.10.9`, `getrandom=0.2.17`, `stellar-strkey=0.0.13`, `stellar-xdr=25.0.0`, `soroban-sdk=25.3.0`).
- `L05` adversarial L1 Sepolia `FAILED` reverts (`0x65da...` duplicate `receiveCctp`, `0xe587...` non-endpoint `lzReceive`) plus read-only Soroban `--send=no` policy denials (`#6`, `#7`, `#8`).
- Recent PR #23/#24 hardening (the R3 engineering baseline):
  - Rejects `ORBITRA-LOCAL-PROOF-V1` when `mode != Mode::Local`.
  - Removes `!claim_beneficiary.starts_with("0x")` bypass in `reclaim_intent`.
  - Redacts session cookies in `reports.rs`.
  - Adds `pg_advisory_lock(7421901)`, `DAEMON_MAX_ATTEMPTS = 8` dead-lettering, and balanced ledger checks in `ingest.rs`.
  - Adds `processedNonces` replay map in `OrbitraTestOFT.sol` and `UsedDigest(BytesN<32>)` with TTL extension in Soroban rail sources (not yet redeployed to R2.1 live addresses).
  - Adds 64 KiB body cap, 15s timeout, and path traversal rejection in web upstream proxy.

**Remaining code gaps entering R3-G1 (the R3 engineering baseline):**
- Real SEP-10 XDR Ed25519 and EIP-4361 SIWE secp256k1 verification not yet wired; `auth.rs:430` `random_32` still uses `RandomState`.
- `auth.rs:350` defaults missing `ORBITRA_ORIGIN` to `http://localhost:3000`.
- `treasury.rs` still emits synthetic `derive_contract_strkey` and `XDR:*` strings.
- `persist_after_mutation` still mutates memory before PG write.
- `apps/web/src/docs.ts` duplicates 2,279 lines instead of rendering from `docs/` (`ADR-R3-05` proposed for `W7`).
- Live R2.1 Soroban rail addresses still execute prior bytecode (before `UsedDigest`).
