# Money, fees, and finality

All API amounts use canonical base-10 integer strings matching `^(0|[1-9][0-9]{0,37})$`.

## Prerequisites

- Exact-in mode only. No floating point numbers, scientific notation, signs, or cross-asset price feeds.

## Worked example

- Stellar USDC has 7 decimals; Sepolia USDC and CCTP message units have 6 decimals.
- Outbound `1234560` Stellar units convert cleanly to `123456` message units.
- `10000001` (a 7th-digit dust remainder) is rejected preflight with `422 INVALID_AMOUNT`.
- Operator native gas (`XLM` / `ETH`) is tracked separately from claim principal.

## Expected result

Ledger postings balance per asset across `opening`, `free`, `held`, `transit`, `bridge`, `fees`, `claim`, `deposit`, `beneficiary`, and `discrepancy`.

## Failure path

If actual received units fall short of attested expectations, the receipt enters `DISPUTED` (`RECONCILIATION_REQUIRED`).

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
