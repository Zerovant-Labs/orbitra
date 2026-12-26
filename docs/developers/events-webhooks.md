# Events and webhooks

Tallyrail records state changes using canonical transition events validated by `transition.schema.json`.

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

R4 sends signed deliveries to verified endpoints. It is tested with a local double only.

- Targets must be `https` on port 443, a DNS name, and resolve only to public addresses. Redirects are not followed.
- To verify, call the verify route with `{"status":0,"answer":""}`. The server POSTs `{"type":"webhook.verification","endpointId","challenge"}`. Reply `200` with the hex HMAC-SHA256, keyed by the decoded secret, of `orbitra/webhook-ownership/v1`, a zero byte, and the decoded challenge.
- Each delivery carries `orbitra-webhook-id`, `orbitra-webhook-timestamp` and `orbitra-webhook-signature`. The signature is `v1=` plus the hex HMAC-SHA256 of `v1.<id>.<timestamp>.<body>`. Reject timestamps 300 seconds or more from your clock.
- Delivery is at least once. Deduplicate on the delivery ID. Any non-2xx reply is retried with backoff for 30 days, then dead-lettered.

- Secrets are sealed at rest with `ORBITRA_WEBHOOK_SECRET_KEY` (64 hex characters). If it is unset or malformed, every secret operation is refused.
- Changing the key orphans stored secrets.
- Migration `0029` erases secrets that were stored in plaintext and disables their endpoints. Treat them as exposed and register the endpoints again. The previous binary cannot read sealed secrets.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
