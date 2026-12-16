# Testnet Deployment (`ORBITRA_MODE=TESTNET`)

Orbitra operates as a testnet settlement layer between Stellar Testnet and Ethereum Sepolia. Do not deploy `TESTNET` mode until all required gate checks pass.

## Pre-Deployment Gates

Running `ORBITRA_MODE=TESTNET` requires verified completion of gates `B01-B04` and `G2-G4`. Deployment pipelines and startup validation must block promotion to `TESTNET` if any gate requirement is missing or unverified.

## Required Configuration

Set `ORBITRA_MODE=TESTNET` and supply verified testnet contract and RPC settings:

- **CCTP (`cctp-stellar-sepolia-usdc-v1` / `cctp-sepolia-stellar-usdc-v1`)**: Sepolia `OrbitraVault`, `ReferenceDeposit` indexing, and Stellar/Sepolia RPC endpoints.
- **LayerZero V2 OFT (`oft-stellar-sepolia-orblz-v1`)**: Stellar lockbox on Endpoint ID `40600` and remote OFT on Sepolia Endpoint ID `40161`.
- **Axelar ITS (`its-stellar-sepolia-orbax-v1`)**: Canonical `ORBAX` configuration for `stellar-2026-q1-2 -> ethereum-sepolia`.
- **Security and Custody**: Signing keys in KMS or HSM, auth challenge secrets, webhook signing secrets, and encrypted database storage.

## Fail-Closed Startup Rules

- The runtime must never fall back silently from `TESTNET` to `LOCAL` when testnet RPC endpoints or contract addresses are missing.
- Missing `B01-B04` / `G2-G4` assertions or invalid route configuration must abort startup before accepting HTTP traffic.

## Post-Deploy Verification

1. Confirm `GET /api/v1/routes` returns only approved testnet routes.
2. Verify `POST /api/v1/auth/challenge` and `POST /api/v1/auth/verify`, and confirm unauthorized requests fail closed with `403`.
3. Execute a controlled testnet intent (`gross % 10 == 0` for Stellar CCTP USDC) and verify completion via `pollIntent`.
4. Confirm `GET /api/v1/exports?format=csv` and `jsonl` redact sensitive fields before serving output.
