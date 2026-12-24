# Spending policies

Policies govern exact atomic amounts, destination allowlists, fee ceilings, and distinct admin approval thresholds.

## Prerequisites

- Policy `Rules` specify `start`, `end`, `asset`, sorted `routes`, `beneficiaries`, `actions`, `perIntent`, `daily`, `exposure`, `feeCap`, `nativeCap`, `minimum`, `threshold`, and `approvers`.

## Worked example

Given `perIntent = 30000000`, `daily = 40000000`, and `exposure = 60000000` (7-decimal Stellar USDC = 3, 4, and 6 USDC):
- Two concurrent reservations of `20000000` against a `30000000` daily cap allow the first (`HELD`) and reject the second.
- At `00:00 UTC`, daily counters reset while `lifetimeDispatched` and active holds remain enforced.

## Expected result

Activating a new policy version atomically supersedes the prior version while leaving in-flight claims intact.

## Failure path

Any attempt to alter route, action, signer, or beneficiary after approval fails digest verification (`ORBITRA/INTENT/1`) before debit without consuming the approval.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
