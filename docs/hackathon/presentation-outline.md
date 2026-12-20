# Orbitra - Presentation Outline (10 Slides)

Keep every slide anchored to verified facts from [proof-index.md](proof-index.md) and the R3 engineering baseline. No fabricated volume, user counts, TVL, or partner logos.

1. **Title**
   - Orbitra by Zerovant Labs
   - Tagline: "One treasury. Multiple chains. Move capital. Verify outcomes."
   - Event: Stellar Hacks: Full Orbit (`2026-12-29 12:00 PM UTC-8`)
   - Badge: Public Testnet Prototype (Unaudited, Test Assets Only)

2. **The Problem**
   - Bridge APIs confirm message/token arrival, not business action completion.
   - Treasury teams lack clear separation between agent proposals and admin approvals.
   - When a destination call fails, teams need deterministic recovery rules instead of ad-hoc manual handling.

3. **Architecture Overview**
   - Soroban contracts: `TreasuryPolicy`, `RailCctp`, `RailLayerzero`, `RailAxelar`.
   - Sepolia contracts: `OrbitraVault`, `ReferenceDeposit`, `OrbitraTestOFT`, `ORBAX` InterchainToken.
   - Backend stack: Rust workspace (`orbitra-domain`, `orbitra-settlement`, `orbitra-api`, `orbitra-indexer`, `orbitra-sdk`), PostgreSQL 17 (`34` forced-RLS tables), Next.js 16 web console, `@orbitra/sdk`.

4. **Policy & Bounded Recovery Model**
   - Agent proposes; admin approves; contract checks budget, minimum, and decimal precision.
   - Explicit split: `TRANSFER_AND_ACTION` vs `TRANSFER`.
   - Recovery reclaim applies strictly to eligible funded outbound Circle CCTP `ReferenceDeposit` settlements via `OrbitraVault` after the real `86400s` timelock.

5. **Supported Routes & Precision Table (`R2.1`)**
   - `cctp-stellar-sepolia-usdc-v1` (`7 -> 6`, reject dust, `TRANSFER_AND_ACTION`)
   - `cctp-sepolia-stellar-usdc-v1` (`6 -> 7`, reject dust, `TRANSFER`)
   - `oft-stellar-sepolia-orblz-v1` (`7 -> 6`, reject dust, `TRANSFER`, no reverse OFT)
   - `its-stellar-sepolia-orbax-v1` (`6 -> 6`, exact, Hub mode, `TRANSFER`, no reverse ITS)

6. **Live Evidence: Circle CCTP V2 (`HISTORICAL R2.1`)**
   - `L02`: Sepolia -> Stellar standard burn (`0x1996...`) + Fast Transfer (`0x8802...`).
   - `L03`: Outbound `1.0000000 USDC` `COMPLETED` (`fb38...` -> `0x700c...` -> `0x9165...` -> `0x32b5...`).
   - `L04`: Over-cap `2.0000000 USDC` -> `RECOVERABLE` (`0x9638...`) -> `RECLAIMED` (`0x1139...`).

7. **Live Evidence: Multi-Rail Delivery (`HISTORICAL R2.1`)**
   - `L06`: LayerZero V2 OFT `0.1000000 ORBLZ` (`1000000` -> `100000` atomic, `8b16...` -> `0x4478...`).
   - `L07`: Axelar ITS Hub `1.000000 ORBAX` exact (`a121...` -> `0xbace...`).
   - `L08`: PostgreSQL 17 restart persistence (`5` intents, `12` txs, `10` ledger postings, `5` chained audits) and Rust/TS SDK parity.

8. **Security & Adversarial Enforcement**
   - Real Sepolia L1 `FAILED` (`status 0x0`) reverts (`L05`): duplicate `receiveCctp` (`0x65da...`) and non-endpoint `lzReceive` (`0xe587...`).
   - Read-only Soroban `--send=no` policy denials (`#6` dust, `#7` minimum, `#8` unapproved) at ledger `6317915`.
   - PR #23/#24 hardening: `ORBITRA-LOCAL-PROOF-V1` blocked outside `LOCAL`, cookie redaction, advisory lock, dead-lettering, balanced ledger invariants, `processedNonces`.

9. **Honest Gaps, Scope Exceptions, and Next Milestones (`R3`)**
   - `L-R3-01`..`L-R3-13` wallet proofs: **`PENDING`** overall (partial artifacts recorded for `L-R3-01` org `R3 Live`, `L-R3-02` `CreateContractV2` `946e0b47...` -> `CDSJ2VM6...`, and `L-R3-08` burn `79380e93...`, with `86400s` timelock reclaim owned by partner).
   - Wallet exception (`SE-R3-01` narrowed): EVM Sepolia uses desktop EIP-6963 browser wallets only (no mobile EVM WalletConnect QR); Stellar inside `/app` supports Varial (formerly Freighter), xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR.
   - Reverse OFT (`ORBLZ`) and reverse ITS (`ORBAX`) routes are deferred beyond hackathon scope.

10. **Links & Disclosures**
    - Live testnet app: `https://orbitra.zerovant-labs.tech`
    - Repository docs: `README.md`, `docs/hackathon/proof-index.md`, `docs/LIMITATIONS.md`, `docs/TESTING.md`
    - Disclosures: public testnet only, unaudited, test assets only, no endorsement implied, no fake metrics.
