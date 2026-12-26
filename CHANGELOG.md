# Changelog

## Unreleased

- The public domain is `tallyrail.zerovant-labs.tech`; see [deployment](docs/operators/deployment.md#public-domain) for what a host must change.
- Porcelain web theme, task-grouped app sidebar, one wallet setup popup, `/judge` quick preview and `/verify` transaction check.
- Per-treasury Sepolia vault pair and CCTP rail; `Mint on Sepolia`, deposit and `Mint on Stellar` steps on the transfer page.
- A second `prepare` of a step that already has a sent hash returns `409`; a quote over the rail limit returns `422` in `TESTNET`.
- The member who linked a `0x` beneficiary can retry or reclaim (migration `0034`; older links need one relink). The indexer records `Reclaimed`.
- Governance signing, pause, admin rotation and multi-party approval fixes.
- [Web verification record](docs/testing/web-verification.md) and a new narrated demo video.

## R3 (merged into `main`)

- Deployed public testnet cutover (public domain now `https://tallyrail.zerovant-labs.tech`) with TLS/HTTPS nginx, HTTP-to-HTTPS redirect, strict CSP (`no-store`/`noindex` on `/app*` and `/api*`), `orbitra-api`, `orbitra-indexer`, `orbitra-web`, and PostgreSQL 17 (`38/38` forced-RLS tables across `migrations/0001..0006`).
- Added SEP-10 Ed25519 XDR (`Keypair.verify` + Rust `ed25519-dalek`) and EIP-4361 SIWE (EIP-191 low-S) wallet authentication with fail-closed `TESTNET` origin checks, OS CSPRNG nonces, rate limiting, and restart-safe session/challenge/invite persistence.
- Added self-service organization registration, single-use expiring invitations (24h cap, `sha256` hash storage, one-time plaintext token), organization switching with CSRF rotation, and member listing (`/api/v1/auth/register/*`, `/api/v1/auth/invitations/*`, `/api/v1/auth/select-organization`, `/api/v1/organizations/{orgId}/*`).
- Added backend Soroban relay routes (`/api/v1/preparations/{id}`, `/api/v1/preparations/{id}/broadcast`) with envelope equality verification, single-use broadcast lease (`LEASED`), `pg_mutation_gate` serialization, and `HTTP 502 SUBMISSION_UNKNOWN` lock.
- Added Soroban RPC `simulateTransaction` XDR builders for `CreateContractV2` isolated treasury deploy, `approve_funding`, `set_pause`, `revoke`, and `remove`, failing closed with `503` whenever RPC/contract/simulation is unavailable.
- Moved wallet connection into the top-left workspace trigger inside `/app` using `@creit.tech/stellar-wallets-kit@2.8.0` (Varial, formerly Freighter; xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR when `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID` is set) and desktop EIP-6963 EVM wallets (MetaMask, Rabby, Coinbase Wallet under narrowed `SE-R3-01`).
- Added R3 organization registration, invite acceptance, org switching, member directory, and invite management UI panels in `/app/onboarding` and `/app/settings`, honest indexer finality/gap telemetry + auto-discovery, and secret-redacted `orb_dead_letter` logging.
- Added `docs/developers/openapi-r3.yaml`, `@orbitra/sdk/r3`, `orbitra_sdk::r3`, `scripts/verify-evidence-r3.mjs`, `scripts/testnet/deploy-r3-treasury.sh`, product documentation/diagrams (`docs/README.md`, `docs/assets/`), and mounted all `44` disk-backed `/docs` routes (including `docs/architecture/` and `docs/demo/`).
- Finalized web UI: uniform unscrolled/scrolled navbar background, top `.sitebanner` notice strip above hero, smoothed charcoal dark mode (`ember`) backdrop alongside warm cream `light` theme, zero `/app` component loading animations, preloader, and self-hosted fonts under SIL OFL 1.1 (`apps/web/public/fonts/NOTICE.txt`).

## R2.1 (`9dd6083`)

- Deployed and verified Soroban contracts (`TreasuryPolicy`, `RailCctp`, `RailLayerzero`, `RailAxelar`, `ORBLZ`, `ORBAX`) and Sepolia contracts (`OrbitraVault`, `ReferenceDeposit`, `OrbitraTestOFT`, `ORBAX`) with historical receipts `L01-L08` under `evidence/lead/`.
- Added risk-based CI classification (`C0`, `C1`, `C2`), frozen OpenAPI/DTO parity checks, and PostgreSQL 17 forced-RLS verification.
