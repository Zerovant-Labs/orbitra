# Architecture overview

Tallyrail separates source policy control, provider delivery, destination claim custody, and durable PostgreSQL reconciliation.

## Prerequisites

- Separate test treasuries per active demonstration asset.
- Distinct wallet identities for administrators, operators, auditors, and bounded agent proposers.

## Worked example

A treasury intent binds an exact SHA-256 digest over `epoch`, `org`, `treasury`, `policyHash`, `route`, `gross`, `beneficiary`, `action`, `minimum`, `feeCap`, `nativeCap`, `quoteHash`, `nonce`, and `deadline`.

## Expected result

Source debits happen only after threshold admin approval and active limit checks on Soroban. Destination receipt creates a segregated claim in `OrbitraVault`.

## Failure path

If an API or database projection diverges from finalized chain events, state moves to `RECONCILIATION_REQUIRED` and halts new spends on that account.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
