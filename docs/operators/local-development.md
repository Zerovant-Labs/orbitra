# Local development

Orbitra runs locally in `ORBITRA_MODE=LOCAL` with isolated slot ports and offline fixtures.

## Prerequisites

- Slot isolation via `scripts/worker-env.sh` (`ORBITRA_SLOT` 0-8).
- Never commit secrets or run live testnet transactions in `LOCAL` mode.

## Worked example

```bash
bash scripts/doctor.sh E08
bash scripts/verify-worker.sh E08
```

## Expected result

All web typecheck and unit tests pass deterministically against local fixtures.

## Failure path

Setting `ORBITRA_MODE=TESTNET` with fixture manifests causes fail-closed startup rejection.

## Related evidence

No published testnet proof yet.
