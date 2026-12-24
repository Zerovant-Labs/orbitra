# Settlement and recovery

Outbound Circle CCTP transfers with action `REFERENCE_DEPOSIT` fund a segregated claim in `OrbitraVault.sol` on Sepolia.

## Prerequisites

- Exact 92-byte `ORB1` hook (`"ORB1" + digest[32] + beneficiary[20] + referenceDeposit[20] + minimum[16]`).
- Destination `ReferenceDeposit` enforces a maximum per-deposit capacity (e.g. `1500000` atomic USDC = `1.500000 USDC`).

## Worked example

1. Sending `20000000` Stellar USDC (`1990000` net after `10000` fee) fills the vault claim slot via `receiveCctp`.
2. Calling `execute` attempts `ReferenceDeposit.deposit`. Because `1990000 > 1500000`, `ReferenceDeposit` reverts with `Orbitra(15)` (`Capacity`).
3. `OrbitraVault` catches the error, resets allowance, keeps `1990000` in the slot, and marks the claim `RECOVERABLE`.
4. Only the named `beneficiary` can call `reclaim(digest)` to withdraw the exact `1990000` USDC once.

## Expected result

Beneficiary receives 100% of the funded net claim; the original cross-chain burn stays final and accounted for.

## Failure path

Retries cannot race reclaims; non-beneficiaries and duplicate claims revert atomically.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
