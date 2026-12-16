# Events, Webhooks, and Exports

Orbitra emits intent lifecycle events over webhooks and provides redacted CSV and JSONL exports for treasury reconciliation.

## Lifecycle Events

Intents emit state transitions as cross-chain settlement progresses:

- `intent.created`: Policy validation passed and intent persisted.
- `intent.submitted`: Source chain transaction broadcast.
- `intent.attested`: Cross-chain proof or attestation verified.
- `intent.settled`: Destination delivery confirmed.
- `intent.retried`: Beneficiary triggered immediate `retry`.
- `intent.reclaimed`: Origin account executed `reclaim` after `86400s`.

Due to mutual exclusion, `intent.settled` and `intent.reclaimed` never both occur for the same intent.

## Webhook Payload and Verification

```json
{
  "event_id": "evt_0194b1c0",
  "type": "intent.settled",
  "intent_id": "int_0194b19a",
  "route_id": "cctp-stellar-sepolia-usdc-v1",
  "amount": "100.0000000",
  "timestamp": "2026-12-16T12:00:00Z"
}
```

- Verify the webhook signature header against your webhook secret before updating internal ledgers.
- Deduplicate handlers by `event_id` because delivery is at-least-once.
- Reject unverified webhook requests and reconcile state directly with `GET /api/v1/intents/{id}` when needed.

## CSV and JSONL Exports

Request ledger exports in `csv` or `jsonl` format using snapshot-consistent pagination cursors so multi-page exports reflect a single point in time.

Before streaming CSV or JSONL rows, Orbitra applies export redaction:

- Session bearer tokens and auth challenge signatures are removed.
- Raw signing payloads and restricted internal fields are stripped.
- Safe settlement fields, route IDs, canonical string amounts, timestamps, and final statuses remain intact.
