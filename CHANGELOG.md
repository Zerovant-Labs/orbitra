# Changelog

## Unreleased (R3 - `integration/r3`)

- Added SEP-10 Ed25519 XDR and EIP-4361 SIWE (EIP-191 low-S) wallet authentication with fail-closed `TESTNET` origin/signing-key checks, OS CSPRNG nonces, rate limiting, and restart-safe PostgreSQL 17 persistence (`migrations/0003..0005`).
- Added self-service organization registration, single-use expiring invitations (24h cap, `sha256` hash storage, one-time plaintext token), organization switching with CSRF rotation, and member listing (`/api/v1/auth/register/*`, `/api/v1/auth/invitations/*`, `/api/v1/auth/select-organization`, `/api/v1/organizations/{orgId}/*`).
- Added backend Soroban relay routes (`/api/v1/preparations/{id}`, `/api/v1/preparations/{id}/broadcast`) with envelope equality verification, `ed25519` strict signature check, single-use broadcast lease, and `HTTP 502 SUBMISSION_UNKNOWN` lock.
- Added generalized Soroban RPC `simulateTransaction` XDR builders for `approve_funding`, `set_pause`, `revoke`, and `remove`, failing closed with `503` whenever RPC/contract/simulation is unavailable.
- Added `@creit.tech/stellar-wallets-kit@2.8.0` and EIP-6963 browser wallet picker (Freighter, xBull, Hana, Albedo, MetaMask, Rabby, Coinbase Wallet); excluded WalletConnect/QR under owner scope exception `SE-R3-01`.
- Added R3 organization registration, invite acceptance, org switching, member directory, and invite management UI panels in `/app/onboarding` and `/app/settings`.
- Added honest indexer finality/gap telemetry and secret-redacted `orb_dead_letter` logging.
- Added `docs/developers/openapi-r3.yaml`, `@orbitra/sdk/r3`, `orbitra_sdk::r3`, `scripts/verify-evidence-r3.mjs`, `scripts/testnet/deploy-r3-treasury.sh`, and mounted all `44` `/docs` routes (including `docs/architecture/` and `docs/hackathon/`).
- Hardened `infra/release/Caddyfile` with strict CSP (no `unsafe-eval`), `no-store` and `noindex` headers on `/app*` and `/api*`, and dotfile blocking.

## R2.1 (`9dd6083`)

- Deployed and verified Soroban contracts (`TreasuryPolicy`, `RailCctp`, `RailLayerzero`, `RailAxelar`, `ORBLZ`, `ORBAX`) and Sepolia contracts (`OrbitraVault`, `ReferenceDeposit`, `OrbitraTestOFT`, `ORBAX`) with historical receipts `L01-L08` under `evidence/lead/`.
- Added risk-based CI classification (`C0`, `C1`, `C2`), frozen OpenAPI/DTO parity checks, and PostgreSQL 17 forced-RLS verification.
