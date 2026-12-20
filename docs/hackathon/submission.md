# Orbitra - DoraHacks Submission Draft

Draft submission content for DoraHacks `stellar-hacks-full-orbit` (`2026-12-14 08:00 UTC-8` to `2026-12-29 12:00 PM UTC-8`). Fill the marked `PENDING` slots only after verification completes.

## Project Metadata

- **Project Name:** Orbitra
- **Organization:** Zerovant Labs
- **Tagline:** One treasury. Multiple chains. Move capital. Verify outcomes.
- **Short Summary:** Policy-controlled, recoverable cross-chain treasury settlement between Stellar Testnet and Ethereum Sepolia.
- **Live Testnet App:** `https://orbitra.zerovant-labs.tech` (`/`, `/app`, `/status`, `/integrations`, `/demo`, `/docs`)
- **Active Branch / R2.1 Manifest:** `main` (R3 integration wave merged over `R2.1`); live deployment bound to [config/testnet.manifest.json](../../config/testnet.manifest.json) (`revision = R2.1`, `specDigest = e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`)
- **Demo Video URL:** [Orbitra-Product-Demo.mp4](https://github.com/Zerovant-Labs/orbitra/blob/main/docs/assets/demo/Orbitra-Product-Demo.mp4) ([raw download](https://github.com/Zerovant-Labs/orbitra/raw/main/docs/assets/demo/Orbitra-Product-Demo.mp4), [English SRT](https://github.com/Zerovant-Labs/orbitra/blob/main/docs/assets/demo/Orbitra-Product-Demo.srt))
- **Fresh R3 Browser Wallet Proofs (`L-R3-01`..`L-R3-13`):** `PENDING` (`L-R3-01`, `L-R3-02`, and `L-R3-08` partial artifacts recorded on `2026-12-20`)

## Problem

Cross-chain transfer APIs report whether tokens left the source chain or arrived at a bridge contract. Treasury operators also need to know who authorized the transfer, whether the destination action executed, and how to recover funds when a destination contract rejects the action.

## Solution

Orbitra separates agent proposal from admin approval and enforces budget limits, minimum amounts, decimal precision rules, replay protection, and bounded reclaim semantics across three independent rails connecting `stellar:testnet` and `eip155:11155111`:

| Route ID | Rail | Direction | Operation | Decimals | Recovery Semantics |
|---|---|---|---|---|---|
| `cctp-stellar-sepolia-usdc-v1` | Circle CCTP V2 | Stellar (domain `27`) -> Sepolia (domain `0`) | `TRANSFER_AND_ACTION` (`OrbitraVault` + `ReferenceDeposit`) | `7 -> 6` (reject dust) | Beneficiary retry or single `86400s` timelock reclaim on action failure |
| `cctp-sepolia-stellar-usdc-v1` | Circle CCTP V2 | Sepolia (domain `0`) -> Stellar (domain `27`) | `TRANSFER` | `6 -> 7` (reject dust) | None (final on mint) |
| `oft-stellar-sepolia-orblz-v1` | LayerZero V2 OFT | Stellar (EID `40600`) -> Sepolia (EID `40161`) | `TRANSFER` (lock/mint) | `7 -> 6` (reject dust) | None; no reverse OFT |
| `its-stellar-sepolia-orbax-v1` | Axelar ITS (Hub) | `stellar-2026-q1-2` -> `axelar` -> `ethereum-sepolia` | `TRANSFER` (burn/mint) | `6 -> 6` (exact) | None; no reverse ITS |

## Deployed Contracts (`HISTORICAL R2.1`)

- **Stellar Testnet:**
  - `TreasuryPolicy`: `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`
  - `RailCctp`: `CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T`
  - `RailLayerzero`: `CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR`
  - `RailAxelar`: `CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE`
  - `ORBLZ` SAC: `CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`
  - `ORBAX` ITS: `CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4`
- **Ethereum Sepolia:**
  - `OrbitraVault`: `0x1324eE360C5e0B18fc793DE9712F3266447Da7BA`
  - `ReferenceDeposit`: `0x2A4951dec50691aCe423b828eDeA7bb190838F7d`
  - `OrbitraTestOFT`: `0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`
  - `ORBAX` interchain asset (Sepolia): `0xd1b6312217c8ce503be60a067a3b70a663941d8a`

## Verification Summary

All on-chain transaction proofs currently archived are **`HISTORICAL R2.1`** (`commit 563cc69461721fc04ed391f0e806f5b3ff4a2f8f`, observed `2026-12-18T17:00:30Z`). Full hashes and explorer links are indexed in [proof-index.md](proof-index.md).

- `L01` (`PASSED`, R2.1): Soroban WASM readback, `pin_wasm`/`upgrade` (`f3cd5955...`), and `set_rails` (`e78ed10b...`).
- `L02` (`PASSED`, R2.1): CCTP Sepolia->Stellar standard burn (`0x1996...`) -> `mint_and_forward` (`3667e3b2...`) and fast burn (`0x8802...`) -> mint (`4f3db684...`).
- `L03` (`PASSED`, R2.1): Outbound `1.0000000 USDC` CCTP `COMPLETED` (`fb38c032...` -> `0x700c...` -> `0x9165...` -> `0x32b5...`).
- `L04` (`PASSED`, R2.1): Over-cap `2.0000000 USDC` CCTP `RECOVERABLE` -> `RECLAIMED` (`dc643296...` -> `0xabd3...` -> `0x9638...` -> `0x1139...`).
- `L05` (`PASSED`, R2.1): Sepolia L1 `FAILED` reverts for duplicate `receiveCctp` (`0x65da...`) and non-endpoint `lzReceive` (`0xe587...`), plus read-only Soroban `--send=no` policy denials (`#6`, `#7`, `#8`) at ledger `6317915`.
- `L06` (`PASSED`, R2.1): LayerZero V2 OFT `0.1000000 ORBLZ` (`1000000` atomic -> `100000` minted; `8b1691b3...` -> `0x4478...`).
- `L07` (`PASSED`, R2.1): Axelar ITS `1.000000 ORBAX` (`1000000` atomic -> `1000000` minted; `a1210f8e...` -> `0xbace...`).
- `L08` (`PASSED`, R2.1): PostgreSQL 17 forced-RLS (`34` tables), indexer `daemon --once`, API restart persistence, and Rust/TS SDK HTTPS parity on `orbitra_testnet`.
- `L-R3-01`..`L-R3-13`: **`PENDING`** (partial runs recorded on `2026-12-20` for `L-R3-01` org `R3 Live`, `L-R3-02` `CreateContractV2` `946e0b47...` -> `CDSJ2VM6...`, and `L-R3-08` source dispatch `79380e93...`; full multi-wallet matrix and `86400s` timelock completion remain pending).

## Disclosures and Known Limitations

- Public testnet only (`stellar:testnet` and `eip155:11155111`); unaudited prototype; test assets only.
- No mainnet readiness claim, no partner endorsements, no fake volume, TVL, or user metrics.
- EVM Sepolia wallet connections use desktop/browser EIP-6963 wallets under narrowed scope exception `SE-R3-01` (no mobile EVM WalletConnect QR); Stellar wallet connections inside `/app` support Varial (formerly Freighter), xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR.
- No reverse OFT (`ORBLZ`) or reverse ITS (`ORBAX`) routes exist.
- Recovery reclaim applies only to eligible funded outbound CCTP `ReferenceDeposit` settlements with the real `86400s` timelock.
- R3 hardening items completed on code and deployed to VPS: SEP-10/EIP-4361 verification + `Keypair.verify`, OS CSPRNG nonces, strict `ORBITRA_ORIGIN`, `38/38` forced-RLS tables (`migrations/0003..0006`), real indexer health lag/gap reporting, `CreateContractV2` deploy builder, `TESTNET` fixture/storage cleanup, `ORBAX` 6-decimal UI precision, disk-backed `docs.ts`, and SSL domain `orbitra.zerovant-labs.tech`. Shared R2.1 `TreasuryPolicy` coexists with isolated `CreateContractV2` instances (`CDSJ2VM6...`).
