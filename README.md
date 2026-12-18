# Orbitra

Policy-controlled, recoverable cross-chain treasury settlement between Stellar Testnet and Ethereum Sepolia.

Orbitra separates agent proposal from admin approval and enforces budget limits, fee ceilings, replay protection, and bounded reclaim semantics across three independent cross-chain rails.

## Supported Routes (`R2.1`)

| Route ID | Provider | Path | Operation | Recovery Semantics |
| :--- | :--- | :--- | :--- | :--- |
| `cctp-stellar-sepolia-usdc-v1` | Circle CCTP V2 | `stellar:testnet` (domain `27`) -> `eip155:11155111` (domain `0`) | `TRANSFER_AND_ACTION` (`OrbitraVault` + `ReferenceDeposit`) | Beneficiary retry or single `86400s` timelock reclaim on action failure |
| `cctp-sepolia-stellar-usdc-v1` | Circle CCTP V2 | `eip155:11155111` (domain `0`) -> `stellar:testnet` (domain `27`) | `TRANSFER` | None (final upon bridge mint) |
| `oft-stellar-sepolia-orblz-v1` | LayerZero V2 OFT | `stellar:testnet` (EID `40600`) -> `eip155:11155111` (EID `40161`) | `TRANSFER` (lock on Stellar, mint remote OFT) | None |
| `its-stellar-sepolia-orbax-v1` | Axelar ITS | `stellar-2026-q1-2` -> `ethereum-sepolia` | `TRANSFER` | None |

## Repository Layout

- `contracts/stellar/`: Soroban Rust contracts (`treasury-policy` with admin-gated `pin_wasm`/`upgrade`/`rollback`, `settlement-vault`, `rail-cctp`, `rail-layerzero`, `rail-axelar`)
- `contracts/external/`: EVM Solidity contracts (`OrbitraVault`, `ReferenceDeposit`, external OFT/ITS settlement harnesses)
- `crates/`: Rust domain arithmetic (`orbitra-domain`), deterministic settlement reducer (`orbitra-settlement`), canonical wire DTOs (`orbitra-rail-common`), rail clients (`rail-cctp`, `rail-layerzero`, `rail-axelar`), Axum API (`orbitra-api`), indexer (`orbitra-indexer`), SDK (`orbitra-sdk`), and bounded agent runtime (`orbitra-agent`)
- `packages/`: Generated OpenAPI TypeScript schemas (`@orbitra/generated-types`) and `@orbitra/sdk`
- `apps/web/`: Next.js 16 web console, route explorer, interactive demo, and rendered documentation portal
- `migrations/`: PostgreSQL 17 schema and views (`34` forced-RLS tables, `security_invoker` views)
- `spec/`: Canonical OpenAPI, domain types, transition rules, route matrix, and frozen HTTP/event fixtures
- `scripts/`: Toolchain checks, schema validation, bidirectional coverage audits, worker verification, and testnet harnesses (`scripts/testnet/`)

## Prerequisites

- Rust `1.100.1` with target `wasm32v1-none`
- Node `v22.22.0` and `pnpm` `10.32.1`
- Python `3.14` (with `pip` dependencies from `scripts/requirements.txt`)
- Foundry `1.5.1` (`forge`) and `solc` `0.8.30` (on Windows, executed via WSL Ubuntu; installed cleanly with `bash scripts/install-contract-tools.sh` on Linux/macOS)
- PostgreSQL `17.10+` (`initdb`, `pg_ctl`, `psql`, `pg_dump`, `pg_restore`) or Docker daemon
- `jq` and `gitleaks`

## Quickstart (Clean Clone Verification)

Run all commands from the repository root in this exact order:

```bash
# 1. Install pinned Node/Python/Cargo dependencies (on Linux/macOS)
bash scripts/bootstrap.sh
# Windows PowerShell/Git Bash with preinstalled Node 22.22.0 / Python 3.14:
#   pnpm install --frozen-lockfile && cargo fetch --locked

# 2. Verify pinned runtimes, 15 Rust workspace members, and spec integrity
bash scripts/doctor.sh

# 3. Verify 1:1 parity across spec/, TypeScript generated types, and Rust wire DTOs
bash scripts/check-schema.sh

# 4. Run full local verification suite across all 8 tracks + Playwright E2E
ORBITRA_RUN_PLAYWRIGHT=1 bash scripts/verify-worker.sh ALL

# 5. Build release Soroban WASM targets
cargo build --release --target wasm32v1-none --locked --offline \
  -p orbitra-treasury-policy \
  -p orbitra-soroban-cctp \
  -p orbitra-soroban-layerzero \
  -p orbitra-soroban-axelar

# 6. Verify bidirectional coverage, risk classifier, provenance, and secret scans
bash scripts/audit-coverage.sh
bash scripts/audit-coverage.sh --self-test
bash scripts/test-classifier.sh
bash scripts/provenance.sh
bash scripts/scan-secrets.sh
```

## Local Web & API Run (`ORBITRA_MODE=LOCAL`)

```bash
# Build and start the web application on port 3000
pnpm --filter @orbitra/web build
pnpm --filter @orbitra/web start

# Or launch the full stack with Docker Compose
docker compose --profile foundation up --build
```

## Testnet Harness & Known Limitations

`ORBITRA_MODE=LOCAL` runs against frozen fixtures and loopback HTTP mocks by default. Transitioning to `ORBITRA_MODE=TESTNET` requires a manifest validated against `config/testnet.schema.json`, real RPC endpoints, and deployed contract IDs (`scripts/testnet/README.md`).

For current prototype boundaries, recovery rules, and live testnet blockers (`No published testnet proof yet.`), read [docs/LIMITATIONS.md](docs/LIMITATIONS.md).
