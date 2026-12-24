# Treasury model

Each organization deploys a dedicated Soroban treasury policy contract (`treasury-policy.wasm`) per demonstration asset.

## Prerequisites

- Disjoint, non-empty `admins` and `operators` sets at `__constructor`.
- Up to 8 signers per role and up to 4 registered routes.

## Worked example

- `ADMIN` activates immutable policy versions, pauses or resumes transfers, grants bounded proposal access, and approves intent digests.
- `OPERATOR` prepares transactions, funds native provider gas (`XLM`), and submits transaction hashes.
- `AGENT` submits read-only deficit proposals within a cap; agents never hold approval or treasury keys.

## Expected result

Balances remain segregated per asset and never combine currencies into synthetic dollar totals.

## Failure path

Duplicate signers across roles, empty admin lists, or arbitrary sweep calls are rejected atomically with error codes `Auth` (1) or `State` (13).

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
