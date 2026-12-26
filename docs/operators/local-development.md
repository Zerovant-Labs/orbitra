# Local development

Tallyrail runs locally in `ORBITRA_MODE=LOCAL` with isolated slot ports and offline fixtures.

## Prerequisites

- Slot isolation via `scripts/worker-env.sh` (`ORBITRA_SLOT` 0-8).
- Never commit secrets or run live testnet transactions in `LOCAL` mode.

## Worked example

```bash
pnpm install
pnpm --filter @orbitra/web dev   # http://localhost:3000
bash scripts/doctor.sh E08
bash scripts/verify-worker.sh E08
```

## Expected result

All web typecheck and unit tests pass deterministically against local fixtures.

## Failure path

Setting `ORBITRA_MODE=TESTNET` with fixture manifests causes fail-closed startup rejection.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
