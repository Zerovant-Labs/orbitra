# Orbitra - DoraHacks Full Orbit Submission Card

Disclaimer: **public testnet; unaudited; test assets only**.

## Submission Details

| Field | Value |
| --- | --- |
| Product | Orbitra by Zerovant Labs |
| Repository | https://github.com/Zerovant-Labs/orbitra |
| Active Branch / Commit | `main` (R3 integration wave + UI/SSL cutover) |
| Live Testnet URL | https://orbitra.zerovant-labs.tech (`orbitra.79-137-204-191.nip.io` redirects here) |
| Active Runtime | Ubuntu 24.04, `orbitra-api`, `orbitra-indexer`, `orbitra-web`, PG17 (`38/38` forced RLS tables), TLS/HTTPS nginx |
| Scope Exception | `SE-R3-01` (narrowed) - Stellar supports Varial (formerly Freighter), xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR inside `/app`; EVM Sepolia uses browser EIP-6963 wallets (`MetaMask`, `Rabby`, `Coinbase Wallet`) without mobile EVM WalletConnect QR |
| Deadline | `2026-12-29 12:00 PM UTC-8` (`2026-12-29T20:00:00Z`) |

## Proof Status and Scope Boundaries

| Track | Scope | Status |
| --- | --- | --- |
| Historical R2.1 (`L01-L08`) | Live testnet proofs on 3 rails: CCTP V2, LayerZero OFT V2, Axelar ITS (`evidence/lead/`) | `LIVE_VERIFIED` |
| R3 Backend / Infra / UI Cutover | Live VPS https://orbitra.zerovant-labs.tech (SEP-10 XDR challenge + `Keypair.verify`, EIP-4361 SIWE, `38/38` forced RLS, `0006` durable actions, `CreateContractV2` deploy builder, auto-discovery indexer, SSL domain, unified ember/light UI) | `DEPLOYED` |
| R3 Partial Proof (`L-R3-01`) | Self-service SEP-10 org `R3 Live` (`b3e2593b-545c-46b5-b208-4b0aacb5fad3`) registered via Varial (`GBQP5DB5...PIHP3C`, HTTP `201`); invite-accept, cross-org negative, and stale `scopeEpoch` checks pending | `PENDING (PARTIAL)` |
| R3 Partial Proof (`L-R3-02`) | User-signed `CreateContractV2` tx `946e0b472431c65dcfd77404ab6b4d16e3ee22d598d6ac45357f76b730a3318b` -> `CDSJ2VM6UWA6DWE67OTHUX2TD4JILQRO7Q2V2CBGAYLS73JKYKVDUG2A` (`orb_treasury` `60c03fe9-d356-4b7b-8454-60ce68134a59`); funding/second-org checks pending | `PENDING (PARTIAL)` |
| R3 Partial Proof (`L-R3-08`) | `OrbitraVault` timelock `2.0 USDC` source dispatch tx `79380e93502d0e28f6e701b7946b46f3190e90a40b9b0523e5b2060612a3caf2` + Iris V2 attestation (`digest 0xd3026f4704508094009ade6119f76711d8ad9b85d2e9474da43de430d9346be2`); awaiting `receiveCctp` and `86400s` timelock completion | `PENDING (PARTIAL)` |
| R3 Browser-Wallet Matrix (`L-R3-03..L-R3-07`, `L-R3-09..L-R3-13`) | Multi-wallet matrix, decimal/dust proofs, multi-rail transfers, and full browser walkthrough (`20 USDC` funded in Varial and MetaMask Sepolia `0x45dd6fda83940b98a5a368fc9971ef84b5c6467b`) | `PENDING` |
| Exception `SE-R3-01` | Desktop/browser EIP-6963 for EVM (no mobile EVM WalletConnect QR); Stellar WalletConnect QR live in `/app` | `DECLARED` |

## Rubric Alignment (100 Points)

- **Working Product (30 pts):** Live VPS at https://orbitra.zerovant-labs.tech runs real indexer finality tracking, `44/44` `/docs` routes, and verified R2.1 multi-rail receipts (`L01-L08`). Fresh R3 proofs `L-R3-01..L-R3-13` remain `PENDING`, with partial artifacts recorded for `L-R3-01` (org `R3 Live`), `L-R3-02` (`CreateContractV2` tx `946e0b47...` -> `CDSJ2VM6...`), and `L-R3-08` (`2.0 USDC` burn tx `79380e93...`, awaiting `OrbitraVault.receiveCctp` and partner-managed `86400s` timelock).
- **Innovation (25 pts):** Policy-controlled cross-chain treasury settlement across CCTP V2, LayerZero OFT V2, and Axelar ITS with conditional `86,400`s beneficiary recovery on `OrbitraVault`, direct wallet discovery inside `/app` (`@creit.tech/stellar-wallets-kit@2.8.0` including Varial + Stellar WalletConnect QR, plus desktop EIP-6963), and Soroban RPC `simulateTransaction` builders.
- **Market Fit (25 pts):** Single treasury control plane separating agent proposal, admin approval, and operator dispatch with strict `7->6` decimal dust checks (`USDC`, `ORBLZ`) vs `6->6` (`ORBAX`).
- **Code Quality (20 pts):** Frozen R2.1 `spec/` parity (`scripts/check-schema.sh`), additive R3 OpenAPI (`docs/developers/openapi-r3.yaml`), `@orbitra/sdk/r3`, `orbitra_sdk::r3`, `38/38` PostgreSQL 17 forced-RLS tables with `WITH CHECK`, bidirectional coverage audit (`8/8` self-test mutations rejected), and `gitleaks` clean history.

## Evaluator Verification Paths

- **Source:** https://github.com/Zerovant-Labs/orbitra (`main`)
- **Live App:** https://orbitra.zerovant-labs.tech (`/`, `/app/onboarding`, `/app/settings`, `/docs/architecture/overview`, `/docs/hackathon/proof-index`, `/status`)
- **Evidence Validation:** `node scripts/verify-evidence.mjs` (R2.1 `evidence/lead/`) and `node scripts/verify-evidence-r3.mjs` (R3 `evidence/r3/` once `L-R3-01..L-R3-13` complete)
