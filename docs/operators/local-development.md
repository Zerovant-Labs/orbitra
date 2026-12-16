# Local Development (`ORBITRA_MODE=LOCAL`)

Run Orbitra in local mode to test policy checks, API auth, idempotency, and recovery workflows without live testnet relays.

## Starting in Local Mode

Set `ORBITRA_MODE=LOCAL` alongside your local storage and signer configuration before booting the API and worker processes:

```bash
export ORBITRA_MODE=LOCAL
```

Unlike `TESTNET`, `ORBITRA_MODE=LOCAL` does not require the `B01-B04` or `G2-G4` readiness gates.

## Local Mode Behavior

- **Simulated routes**: `cctp-stellar-sepolia-usdc-v1`, `cctp-sepolia-stellar-usdc-v1`, `oft-stellar-sepolia-orblz-v1`, and `its-stellar-sepolia-orbax-v1` run against local simulators instead of Stellar Testnet or Ethereum Sepolia RPCs.
- **Active invariants**: Canonical string decimal parsing, CCTP `gross % 10 == 0` validation, fail-closed `403`/`404`/`409` handling, and mutual exclusion remain enforced.
- **Timelock testing**: Local mode keeps the `86400s` (24h) `reclaim` timelock rule active; use local test fixtures when exercising timelock expiration.

## Smoke Verification

1. Verify `POST /api/v1/auth/challenge` and `POST /api/v1/auth/verify` issue a valid bearer token.
2. Submit a valid intent (`"10.0000000"`) and verify a sub-micro dust amount (`"10.0000001"`) fails with `400`.
3. Replay the same `Idempotency-Key` with a modified body and confirm HTTP `409`.
4. Confirm `pollIntent` completes in local simulation and `GET /api/v1/exports?format=jsonl` outputs redacted records.

## Resetting Local State

Stop local processes, clear or recreate the local database schema, and re-seed test fixtures before re-running integration suites. Keep test signing keys strictly isolated from `TESTNET` credentials.
