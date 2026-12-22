# Events and webhooks

Orbitra records state changes using canonical transition events validated by `transition.schema.json`.

## Prerequisites

- Transition records carry `id`, `orgId`, `subjectId`, `machine`, `prior`, `next`, `actor`, `type`, `revision`, `evidenceId`, `attempt`, `effectiveAt`, and `observedAt`.
- The deployed release has no outbound webhooks. `/capabilities` reports `webhooks: false`.

## Worked example

```json
{
  "machine": "proposal",
  "prior": "NONE",
  "next": "DRAFT",
  "actor": "MEMBER",
  "type": "orbitra.proposal.draft.v1",
  "revision": 1
}
```

## Expected result

Clients poll `GET /api/v1/intents/{intentId}/timeline` in H to inspect ordered evidence.

## Failure path

Requests to webhook management endpoints in the deployed release are absent or rejected without exposing external callbacks.

## R4 webhook endpoints (local only)

R4 registers endpoints and signing secrets but **never sends a delivery**.

- Secrets are sealed at rest with `ORBITRA_WEBHOOK_SECRET_KEY` (64 hex characters). If it is unset or malformed, every secret operation is refused.
- Changing the key orphans stored secrets.
- Migration `0029` erases secrets that were stored in plaintext and disables their endpoints. Treat them as exposed and register the endpoints again. The previous binary cannot read sealed secrets.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
