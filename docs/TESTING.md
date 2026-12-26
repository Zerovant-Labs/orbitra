# Testing and Verification

Tallyrail (Zerovant Labs) is a cross-chain treasury settlement layer operating on Stellar Testnet and Ethereum Sepolia. This document covers local tooling, the clean-clone verification sequence, database and release checks, and the scope of live testnet evidence.

## Tooling Prerequisites

Install the following before running workspace verification:

- Rust toolchain pinned by `rust-toolchain.toml`
- Node.js 22+ and `pnpm`
- PostgreSQL 17.10+ (Docker Compose profile `foundation` in `compose.yaml` uses `postgres:17.12-bookworm`)
- Foundry (`forge`) for `contracts/external`
- Stellar CLI for Soroban WASM builds (`wasm32v1-none`). Run `stellar contract build` before the workspace tests: the contract cost test fails on an unoptimized WASM.
- Bash (Git Bash on Windows)

To start the local PostgreSQL 17 container defined in `compose.yaml`:

```bash
docker compose --profile foundation up -d
```

Configure local environment variables from `.env.example`. Never commit `.env`.

## Repository Root Files

Verification and release tooling expects the following root files and configuration artifacts:

- Rust workspace: `Cargo.toml`, `Cargo.lock`
- Node/TypeScript workspace: `package.json`, `pnpm-lock.yaml`
- Local container and environment templates: `compose.yaml`, `.env.example`
- Testnet manifest and JSON schema: `config/testnet.manifest.json`, `config/testnet.schema.json`
- Repository documentation and legal files: `README.md`, `LICENSE`, `NOTICE`, `CHANGELOG.md`, `SECURITY.md`, `CONTRIBUTING.md`

## Runtime Modes

- `ORBITRA_MODE=LOCAL`: Uses synthetic fixtures for development only. Local mode does not validate live RPC connectivity, wallet signing, or on-chain execution.
- `ORBITRA_MODE=TESTNET`: Fails closed without real wallet/auth configuration, a valid `config/testnet.manifest.json`, and PostgreSQL 17.

## Clean-Clone Verification Sequence

Run these commands in order from the repository root on a clean clone:

1. Install JavaScript and TypeScript dependencies from the lockfile:

```bash
pnpm install --frozen-lockfile
```

2. Typecheck and test the TypeScript SDK (add `build` if a build script is defined in `packages/sdk/package.json`):

```bash
pnpm --filter @orbitra/sdk typecheck && pnpm --filter @orbitra/sdk test
```

3. Check Rust formatting across the workspace:

```bash
cargo fmt --all -- --check
```

4. Run Clippy across all Rust workspace targets with warnings denied:

```bash
cargo clippy --locked --workspace --all-targets -- -D warnings
```

5. Run Foundry tests for `contracts/external`:

```bash
FOUNDRY_PROFILE=default forge test
```

6. Run PostgreSQL 17 database verification:

```bash
bash scripts/test-db.sh
```

This script verifies migrations `0001` and `0002` (including `orb_balance_projection`, `orb_intent_timeline_projection`, and `orb_outbox_queue_projection`), row-level security (RLS) under non-superuser role `orbitra_runtime`, advisory lock behavior, outbox queue behavior, and backup/restore drills via `scripts/restore-check.sh`.

7. Run full workspace and end-to-end verification:

```bash
ORBITRA_RUN_PLAYWRIGHT=1 bash scripts/verify-worker.sh ALL
```

This executes Rust workspace checks, Foundry tests, SDK checks, web unit/spec tests, and Playwright E2E tests.

Playwright is not a repository dependency: set `ORBITRA_PLAYWRIGHT_CORE` to an installed `playwright-core` directory. CI does not run the browser suite.

The browser suite leaves a `TESTNET` web build behind. Run `pnpm build` in `apps/web` before `pnpm test` after it, or three rendered-page tests fail.

A second browser check is not wired into CI. `pnpm test:e2e:coverage` in `apps/web` checks that the preview writes nothing, and that pages fit at 360, 768, 1024, 1440 px and 200% zoom, in Chromium only.

8. Run testnet release readiness checks:

```bash
ORBITRA_MODE=TESTNET bash scripts/release-check.sh
```

This executes schema validation against `config/testnet.schema.json`, secret scanning, coverage auditing, evidence verification, and testnet readiness checks.

## Live Testnet Evidence Scope

Recorded live testnet artifacts live under `evidence/lead/live/L01..L08.json` and cover:

- Circle CCTP V2: Bidirectional USDC settlement routes `cctp-stellar-sepolia-usdc-v1` and `cctp-sepolia-stellar-usdc-v1` on Stellar Testnet and Ethereum Sepolia.
- LayerZero OFT: Route `oft-stellar-sepolia-orblz-v1` for `0.1000000 ORBLZ` (`1000000` atomic units -> `100000` minted on the 6-decimal side).
- Axelar ITS: Route `its-stellar-sepolia-orbax-v1` for the `ORBAX` 6-decimal token.
- Policy Negative Simulation (`L05`): Read-only Soroban simulations (`--send=no`) against `TreasuryPolicy` contract `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` (in addition to Sepolia L1 failed replay/spoof transactions):

| Case | Input | Expected Error |
|---|---|---|
| Dust amount | `40000001` | `Contract, #6` (`Amount`) |
| Minimum below floor | `50000 < 100000` | `Contract, #7` (`Budget`) |
| Unapproved reserve | `40000000` | `Contract, #8` (`Approval`) |

Important caveats for `L05`:

- The Soroban checks are read-only simulations (`--send=no`), not submitted L1 failed transactions.
- They do not cover the `per_intent` cap.

## Reference Deposit Caps and Contract Versions

- Cross-check deposit caps and route limits against `config/testnet.manifest.json` and the deployed vault configuration.
- Distinguish live deployed testnet contracts from upgraded local source builds whenever contract source edits have not yet been redeployed. Changes in local contract source directories do not change live on-chain behavior until rebuilt and redeployed.

Feature-by-feature testnet web results, transaction hashes and rerun steps: [web verification record](testing/web-verification.md).
