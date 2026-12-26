# Tallyrail documentation

Tallyrail is the policy-controlled, recoverable settlement layer for cross-chain treasury operations.

## Prerequisites

- Run `ORBITRA_MODE=LOCAL` with pinned `config/local.json` and deterministic fixtures under `spec/fixtures/`.
- Live proof records bind Stellar Testnet and Ethereum Sepolia deployments in `config/testnet.manifest.json` when `ORBITRA_MODE=TESTNET` (omitted when `ORBITRA_MODE=LOCAL`).

## Worked example

1. Define an immutable spending policy on Stellar (`perIntent`, `daily`, `exposure`, `feeCap`, `minimum`).
2. Approve an intent digest (`ORBITRA/INTENT/1`) and execute source dispatch.
3. Verify destination delivery and execute `ReferenceDeposit.deposit` on Sepolia, or reclaim eligible funds from `OrbitraVault`.

## Expected result

All postings balance in native atomic units without cross-asset valuation or hidden fees.

## Failure path

If a destination deposit fails capacity checks, `OrbitraVault` retains 100% of the net claim in `RECOVERABLE`. The beneficiary can reclaim it; retrying the same amount cannot succeed.

## Related evidence

Release evidence records across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
