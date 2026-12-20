# Orbitra - Judge Walkthrough & Demo Script

Target runtime: `4-5` minutes. Use only verified URLs and `HISTORICAL R2.1` explorer links until fresh `L-R3-01`..`L-R3-13` browser proofs are completed and archived.

## Pre-Recording Gate

- Confirm `https://orbitra.zerovant-labs.tech/status` responds cleanly before recording.
- Open explorer tabs for `L03`, `L04`, `L05`, `L06`, and `L07` from [proof-index.md](proof-index.md).
- Do NOT claim mobile EVM WalletConnect QR signing (EVM uses desktop EIP-6963 under narrowed `SE-R3-01`; Stellar WalletConnect QR + Varial/xBull/Hana/Albedo/LOBSTR live in `/app`).
- Do NOT claim live reverse OFT (`ORBLZ`) or reverse ITS (`ORBAX`).
- Do NOT present partial R3 runs (`L-R3-01`, `L-R3-02`, `L-R3-08`) as completed full-matrix proofs until `L-R3-01..L-R3-13` pass end-to-end.

## Script Segments

### 1. Context and Scope (0:00 - 0:40)
- **Screen:** `https://orbitra.zerovant-labs.tech/`
- **Say:**
  - Orbitra is a policy-controlled cross-chain treasury settlement layer between Stellar Testnet and Ethereum Sepolia.
  - This is a public testnet, unaudited prototype using test assets only (`USDC`, `ORBLZ`, `ORBAX`).
  - It separates agent proposal from admin approval and distinguishes bridge arrival from destination action execution.

### 2. Live Status and Route Boundaries (0:40 - 1:30)
- **Screen:** `/status` and `/integrations`
- **Say:**
  - Four enabled routes are bound to `config/testnet.manifest.json` (`R2.1`, `specDigest: e031886a...`).
  - Only `cctp-stellar-sepolia-usdc-v1` is `TRANSFER_AND_ACTION` with bounded recovery through `OrbitraVault` and `ReferenceDeposit` after the real `86400s` timelock.
  - `cctp-sepolia-stellar-usdc-v1`, `oft-stellar-sepolia-orblz-v1` (`7 -> 6` decimals), and `its-stellar-sepolia-orbax-v1` (`6 -> 6` decimals exact) are `TRANSFER`-only with no reclaim fallback.
  - Point out the `R2.1` contract addresses and disclose that the shared `TreasuryPolicy` uses one test admin key.

### 3. `HISTORICAL R2.1` Happy Path vs Recoverable Failure (1:30 - 3:00)
- **Screen:** `/demo` plus Stellar Expert and Sepolia Etherscan tabs
- **Walk through `L03` (`1.0000000 USDC` `COMPLETED`):**
  - Stellar dispatch `fb38c032...` -> Sepolia `OrbitraVault.receiveCctp` `0x700c...` -> `ReferenceDeposit.execute` `0x9165...` -> `withdraw` `0x32b5...`.
- **Walk through `L04` (`2.0000000 USDC` `RECLAIMED`):**
  - Stellar dispatch `dc643296...` -> Sepolia `receiveCctp` `0xabd3...` -> over-cap `execute` rejected to `RECOVERABLE` (`0x9638...`) -> beneficiary `OrbitraVault.reclaim` (`0x1139...`).
- **Say:**
  - Reclaim is conditional on funded outbound CCTP `ReferenceDeposit` escrow and timelock eligibility. It is not general transaction reversal.

### 4. Multi-Rail Execution & Adversarial Enforcement (3:00 - 4:05)
- **Screen:** Explorer tabs for `L06`, `L07`, and `L05`
- **`L06` (LayerZero V2 OFT):** `0.1000000 ORBLZ` (`1000000` atomic -> `100000` minted), Stellar `8b1691b3...` -> Sepolia `lzReceive` `0x4478...` on LayerZero Scan.
- **`L07` (Axelar ITS Hub):** `1.000000 ORBAX` exact, Stellar `a1210f8e...` -> Sepolia mint `0xbace...` on Axelarscan (`stellar-2026-q1-2 -> axelar -> ethereum-sepolia`).
- **`L05` (Adversarial):**
  - Real Sepolia L1 `FAILED` (`status 0x0`) reverts: duplicate `receiveCctp` (`0x65da...`) and non-endpoint `lzReceive` (`0xe587...`).
  - Read-only Soroban `--send=no` policy denials at ledger `6317915`: `#6` (dust), `#7` (below minimum), `#8` (unapproved). Be explicit that Soroban denials were read-only simulations, not paid failed L1 transactions.

### 5. Persistence, Open Gaps, and Close (4:05 - 4:45)
- **Screen:** `/docs` and [proof-index.md](proof-index.md)
- **Say:**
  - `L08` verified PostgreSQL 17 with `34` forced-RLS tables, `orbitra-indexer daemon --once`, `orbitra-api` restart persistence (`5` intents, `12` confirmed chain txs, `10` balanced ledger postings, `5` chained audits), and Rust/TS SDK HTTPS parity.
  - Note clearly what remains `PENDING` (`L-R3-01`..`L-R3-13` browser wallet proofs) and point judges to `docs/hackathon/proof-index.md` and `docs/LIMITATIONS.md`.
