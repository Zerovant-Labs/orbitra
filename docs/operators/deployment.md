# Deployment runbook

Public deployment requires signed manifest checksums, separate secret mounts (`0400`), and dual independent RPC endpoints.

## Prerequisites

- Closed blockers `B01` through `B07`.
- Verified `ORBITRA_EPOCH`, `ORBITRA_SPEC_DIGEST`, and `ORBITRA_ORIGIN`.

## Worked example

1. Verify immutable artifact checksums with `scripts/provenance.sh`.
2. Deploy PostgreSQL 17 with forced RLS across all 34 tables.
3. Enforce strict CSP (`default-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`) and `no-store` on private API routes.

## Expected result

Server and browser modes match and release integrity check passes before any route is enabled.

## Failure path

Any manifest drift or unreviewed critical change blocks promotion (`ORB-REQ-034`).

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
