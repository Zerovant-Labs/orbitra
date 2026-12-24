# Monitoring and recovery

The indexer checkpoints closed ledgers and finalized blocks atomically and pauses affected accounts on any discrepancy.

## Prerequisites

- Separate archive history source for Stellar and dual finalized RPC reads for Sepolia.
- Tested encrypted backup restore procedure (`infra/backend/restore.sh`).

## Worked example

1. On indexer restart between observation and commit, reload last checkpoint and replay overlapping ledger range idempotently.
2. On provider delay (`> 30 min`), flag `DELAYED` and continue observing the original provider key.
3. On `BALANCE_STALE` for USDC in `TESTNET`, check that the indexer runs and that its Stellar and Sepolia RPC reads succeed.
4. Read recorded incidents at `GET /api/v1/treasuries/{id}/incidents`. A `LEDGER_UNBALANCED` incident reopens if a later posting drains the same bucket again.

## Expected result

Postings, transitions, and balances match identically after restart or backup restore.

## Failure path

Never issue a duplicate source burn for a delayed or unknown submission. Operator remediation applies strictly to the original message.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
