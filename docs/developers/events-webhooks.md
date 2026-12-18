# Events and webhooks

Orbitra records state changes using canonical transition events validated by `transition.schema.json`.

## Prerequisites

- Transition records carry `id`, `orgId`, `subjectId`, `machine`, `prior`, `next`, `actor`, `type`, `revision`, `evidenceId`, `attempt`, `effectiveAt`, and `observedAt`.
- Outbound webhook subscriptions (`POST /webhooks`) are **Tier P only** and unavailable in the H prototype.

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

Requests to webhook management endpoints in H are absent or rejected without exposing external callbacks.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
