# Monitoring and Recovery Operations

Operators monitor cross-chain route state, investigate stalled intents, and execute or audit recovery without breaking mutual exclusion.

## Key Signals to Monitor

- **In-flight age**: Alert on intents approaching the `86400s` (24h) `reclaim` timelock without destination finality.
- **Route health**: Track confirmation lag across CCTP (`OrbitraVault` and `ReferenceDeposit`), LayerZero V2 (`40600` <-> `40161`), and Axelar ITS (`stellar-2026-q1-2 -> ethereum-sepolia`).
- **API anomalies**: Watch for spikes in `403` (fail-closed auth or policy denials), `404` (missing state), and `409` (idempotency or state conflicts).
- **Webhook and worker lag**: Alert on unacknowledged webhook deliveries or stalled chain indexer cursors.

## Recovery Runbook

1. **Inspect intent state**: Query `GET /api/v1/intents/{id}` to check source finality, attestation status, and remaining `86400s` timelock time.
2. **Beneficiary `retry` (immediate)**: If source locking or attestation succeeded but destination execution stalled, the beneficiary can trigger `POST /api/v1/intents/{id}/retry` immediately.
3. **Sender `reclaim` (`86400s` timelock)**: If settlement remains incomplete after `86400s`, the authorized origin sender can invoke `POST /api/v1/intents/{id}/reclaim` using `OrbitraVault` / `ReferenceDeposit` recovery (CCTP) or route lockbox state.
4. **Confirm mutual exclusion**: Verify the terminal status is either `settled` or `reclaimed`. Any subsequent conflicting action must fail closed with `409`.
5. **Preserve idempotency**: Always pass unique `Idempotency-Key` values on manual recovery requests to avoid accidental parameter mismatches (`409`).

## Audit Exports and Incident Triage

- Export point-in-time incident logs via `GET /api/v1/exports?format=jsonl` or `format=csv`.
- Snapshot-consistent pagination cursors prevent skipped or duplicated rows during active traffic.
- Export redaction strips bearer tokens, raw signatures, and restricted metadata so incident reports can be shared safely across operator teams.
