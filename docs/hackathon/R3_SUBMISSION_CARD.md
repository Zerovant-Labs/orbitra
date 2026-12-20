# Orbitra - DoraHacks Full Orbit Submission Card

Disclaimer: **public testnet; unaudited; test assets only**.

## Submission Details

| Field | Value |
| --- | --- |
| Product | Orbitra by Zerovant Labs |
| Repository | https://github.com/Zerovant-Labs/orbitra |
| Active Branch / Commit | `integration/r3` (baseline `5b3b411` + R3 closure wave) |
| Live Testnet URL | https://orbitra.79-137-204-191.nip.io |
| Active Runtime | Ubuntu 24.04, `orbitra-api`, `orbitra-indexer`, `orbitra-web`, PG17 (`38/38` forced RLS tables), hardened `nginx` |
| Scope Exception | `SE-R3-01` - WalletConnect and mobile QR excluded; browser wallets only (`@creit.tech/stellar-wallets-kit` `2.8.0` + EIP-6963) |
| Deadline | `2026-12-29 12:00 PM UTC-8` (`2026-12-29T20:00:00Z`) |

## Proof Status and Scope Boundaries

| Track | Scope | Status |
| --- | --- | --- |
| Historical R2.1 (`L01-L08`) | Live testnet proofs on 3 rails: CCTP V2, LayerZero OFT V2, Axelar ITS (`evidence/lead/`) | `LIVE_VERIFIED` |
| R3 Backend / Infra Cutover | Live VPS https://orbitra.79-137-204-191.nip.io on `integration/r3` (SEP-10 XDR challenge, `ORBITRA-LOCAL-PROOF-V1` rejected `422`, `38/38` forced RLS, `0006` durable actions, `CreateContractV2` deploy builder, auto-discovery indexer) | `IN_PROGRESS` |
| R3 Browser-Wallet Matrix (`L-R3-01`, `L-R3-03..L-R3-07`, `L-R3-09..L-R3-13`) | 5 browser wallets, decimal/dust proofs, multi-rail transfers, and full adversarial suite (`evidence/r3/`) | `PENDING` |
| R3 Partial Proof (`L-R3-02`) | User-signed `CreateContractV2` tx `946e0b472431c65dcfd77404ab6b4d16e3ee22d598d6ac45357f76b730a3318b`; remaining `L-R3-02` funding/second-org checks not yet finalized | `PENDING (PARTIAL)` |
| R3 Partial Proof (`L-R3-08`) | `OrbitraVault` timelock source dispatch tx `79380e93502d0e28f6e701b7946b46f3190e90a40b9b0523e5b2060612a3caf2`; `PENDING` until real 86400s elapsed | `PENDING` |
| Exception `SE-R3-01` | Browser wallets only; zero WalletConnect/QR code or bundles | `DECLARED` |

## Rubric Alignment (100 Points)

- **Working Product (30 pts):** Live VPS at https://orbitra.79-137-204-191.nip.io (`integration/r3`, baseline `5b3b411`) runs real indexer finality tracking, `44/44` `/docs` routes, and verified R2.1 multi-rail receipts (`L01-L08`). R3 browser-wallet proofs `L-R3-01..L-R3-13` remain `PENDING`, except partial `L-R3-02` (user-signed `CreateContractV2` tx `946e0b472431c65dcfd77404ab6b4d16e3ee22d598d6ac45357f76b730a3318b`) and `L-R3-08` source dispatch (tx `79380e93502d0e28f6e701b7946b46f3190e90a40b9b0523e5b2060612a3caf2`, `PENDING` until real 86400s elapsed).
- **Innovation (25 pts):** Policy-controlled cross-chain treasury settlement across CCTP V2, LayerZero OFT V2, and Axelar ITS with conditional `86,400`s beneficiary recovery on `OrbitraVault`, direct browser-wallet discovery (`@creit.tech/stellar-wallets-kit@2.8.0` + EIP-6963), and Soroban RPC `simulateTransaction` builders.
- **Market Fit (25 pts):** Single treasury control plane separating agent proposal, admin approval, and operator dispatch with strict `7->6` decimal dust checks (`USDC`, `ORBLZ`) vs `6->6` (`ORBAX`).
- **Code Quality (20 pts):** Frozen R2.1 `spec/` parity (`scripts/check-schema.sh`), additive R3 OpenAPI (`docs/developers/openapi-r3.yaml`), `@orbitra/sdk/r3`, `orbitra_sdk::r3`, `38/38` PostgreSQL 17 forced-RLS tables with `WITH CHECK`, bidirectional coverage audit (`8/8` self-test mutations rejected), and `gitleaks` clean history.

## Evaluator Verification Paths

- **Source:** https://github.com/Zerovant-Labs/orbitra (`integration/r3`)
- **Live App:** https://orbitra.79-137-204-191.nip.io (`/`, `/app/onboarding`, `/app/settings`, `/docs/architecture/overview`, `/docs/hackathon/proof-index`, `/status`)
- **Evidence Validation:** `node scripts/verify-evidence.mjs` (R2.1 `evidence/lead/`) and `node scripts/verify-evidence-r3.mjs` (R3 `evidence/r3/` once `L-R3-01..L-R3-13` are recorded)
