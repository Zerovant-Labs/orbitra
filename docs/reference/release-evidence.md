# Release evidence

**No published testnet proof yet.**

## Prerequisites

- Live testnet verification requires completion of `L01` through `L08` against deployed Stellar Testnet and Sepolia contracts under gates `G2`-`G7`.

## Worked example

Required live proof records:
- `L01`: Deployed policy and vault readbacks.
- `L02`: Sepolia funding + Stellar outbound CCTP USDC attestation and credit.
- `L03`: Successful `ReferenceDeposit` credit and zero remaining claim.
- `L04`: Over-capacity `2.0000000 USDC` deposit rejection and single exact beneficiary reclaim.
- `L05`: Disallowed `4.0000000 USDC` simulation denial with zero debit.
- `L06`: LayerZero `1.0000000 ORBLZ` lock and `1000000` Sepolia mint.
- `L07`: Axelar `1.000000 ORBAX` burn and Sepolia mint.
- `L08`: Restart reconciliation and SDK cross-client receipt parity.

## Expected result

When published, each live case binds verified explorer hashes and signed operator approvals without exposing private secrets.

## Failure path

In `ORBITRA_MODE=LOCAL`, external explorer proof links are intentionally omitted so no synthetic fixture is mistaken for live proof.

## Related evidence

No published testnet proof yet. Inspect local fixture scenarios on `/demo`.
