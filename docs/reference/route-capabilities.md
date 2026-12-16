# Route capabilities

All four directed routes in `planning/integrations/route-matrix.yaml` start disabled (`available: false`) in `ORBITRA_MODE=LOCAL`.

## Prerequisites

- Check `GET /api/v1/routes` and verify `evidence === "LIVE_VERIFIED"` before treating a route as operational.

## Worked example

- `cctp-stellar-sepolia-usdc-v1`: `TRANSFER_AND_ACTION`, `7 -> 6`, min `10`, max `20000000`, `DOC_VERIFIED` (Blocker B01).
- `cctp-sepolia-stellar-usdc-v1`: `TRANSFER`, `6 -> 7`, min `1`, max `3000000`, `DOC_VERIFIED` (Blocker B01).
- `oft-stellar-sepolia-orblz-v1`: `TRANSFER`, `7 -> 6`, min `10`, max `10000000`, `UNVERIFIED` (Blocker B02).
- `its-stellar-sepolia-orbax-v1`: `TRANSFER`, `6 -> 6`, min `1`, max `1000000`, `UNVERIFIED` (Blocker B03).

## Expected result

Clients surface exact capability badges (`Documented`, `Unverified`, `Live testnet proof`, `Unsupported`) without overclaiming readiness.

## Failure path

Attempting to route an unsupported asset or direction returns `422 UNSUPPORTED_ROUTE`.

## Related evidence

No published testnet proof yet.
