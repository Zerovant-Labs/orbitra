# Worked examples

Deterministic scenario fixtures under `spec/fixtures/` exercise success, denial, pending delay, recoverable failure, reclaim, and unknown submission states.

## Prerequisites

- Starting treasury balance: `10.0000000` Stellar test USDC (`100000000` subunits).

## Worked example

- **Success**: Gross `1.0000000`, fee `0.005000`, deposited `0.995000`. Remaining `9.0000000 + 0.995000 + 0.005000 = 10.0000000`.
- **Failed action & reclaim**: Gross `2.0000000`, fee `0.010000`, claim `1.990000` rejected at capacity `1.500000`, then reclaimed to beneficiary.
- **Dust rejection**: `2.0000001` rejected preflight before any hold or signature.

## Expected result

All test fixtures use synthetic `00000000-...` UUIDs and `0x000...001` hashes and never represent live transactions.

## Failure path

Mixing `ORBLZ` or `ORBAX` balances into `USDC` totals fails reconciliation immediately.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
