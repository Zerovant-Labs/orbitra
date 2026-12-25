# Deployment runbook

Public deployment requires signed manifest checksums, separate secret mounts (`0400`), and dual independent RPC endpoints.

## Prerequisites

- Closed blockers `B01` through `B07`.
- Verified `ORBITRA_EPOCH`, `ORBITRA_SPEC_DIGEST`, and `ORBITRA_ORIGIN`.

## Worked example

1. Verify immutable artifact checksums with `scripts/provenance.sh`.
2. Deploy PostgreSQL 17 with forced RLS on every tenant table.
3. Enforce strict CSP (`default-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`) and `no-store` on private API routes.

## Upgrading to R4 (not yet performed on the public host)

1. Back up the database.
2. Set `ORBITRA_WEBHOOK_SECRET_KEY` for the API (`openssl rand -hex 32`) and keep it with the other secrets.
3. Apply migrations in order through `0034`. `0029` erases plaintext webhook secrets and disables those endpoints.
4. Register the disabled webhook endpoints again.
5. Relink each Sepolia beneficiary address, or its claim cannot be retried or reclaimed through the app.
6. Build the web app, then restart web, API and indexer together. Rebuilding under a running `next start` breaks the site.

The indexer reads its chain settings from `ORBITRA_SOROBAN_RPC_URL`, `ORBITRA_SEPOLIA_RPC_URL`, `ORBITRA_IRIS_URL`, `ORBITRA_VAULT_EVM`, `ORBITRA_REFERENCE_DEPOSIT_EVM`, and the `ORBITRA_LZ_*` and `ORBITRA_AXELAR_*` variables.

In `TESTNET`, run the indexer with both RPC URLs. It writes the USDC balance observations that policy checks require. Without a fresh observation, a USDC intent is denied with `BALANCE_STALE`. A newly linked account is denied until its first observation.

## Rail deadline window

`RailCctp`, `RailLayerzero` and `RailAxelar` built from the current source each refuse an intent whose deadline is more than 86,400 seconds ahead, so its replay key (518,400 ledgers) cannot expire while the intent is still valid. The window relies on `TreasuryPolicy` ending every deadline by the next UTC midnight. If that cap is ever loosened, raise the rail window and check it against the replay key lifetime in the same change. The R2.1 LayerZero and Axelar rails, which the app still names, were deployed before this check.

## Expected result

Server and browser modes match and release integrity check passes before any route is enabled.

## Failure path

Any manifest drift or unreviewed critical change blocks promotion (`ORB-REQ-034`).

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
