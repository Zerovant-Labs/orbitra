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

## Resolve a disputed delivery

A delivery the indexer disputes leaves the intent `RECONCILIATION_REQUIRED` and closes its observe job, so it is never read again. After fixing the cause, run the indexer binary with the same environment as the daemon:

```sh
orbitra-indexer resolve --org <organization-uuid> --intent <intent-uuid> --actor <operator-wallet>
```

- The command reads the dispatch and the delivery from the chains again, using the same rail checks as the daemon. It never signs or sends a transaction.
- Only when both match the stored intent does it record one receipt, move the intent to `COMPLETED` (`RECEIVED` for a reference deposit), close the dispute's incident and append an `intent.reconcile.resolved` audit event.
- Missing or conflicting proof prints the reason, exits non-zero and changes nothing. There is no override.
- `--actor` must be an enabled `ADMIN` or `OPERATOR` wallet of that organization. The wallet is recorded, not authenticated: access to the indexer's database credential is the real gate, so restrict it to operators.
- Running it again on a resolved intent writes nothing.
- It does not handle an intent that already has a receipt (for example after a ledger rewind), and it cannot prove a dispatch older than the Soroban RPC retention window.

## Expected result

Postings, transitions, and balances match identically after restart or backup restore.

## Failure path

Never issue a duplicate source burn for a delayed or unknown submission. Operator remediation applies strictly to the original message.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
