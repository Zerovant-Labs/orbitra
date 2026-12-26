# Public settlement receipt, version 1

`GET /api/v1/public/settlements/{sourceHash}` (anonymous, read-only, public chain facts only).
`sourceHash` is 64 lowercase hex (Stellar testnet). 400 on bad input, 429 when rate limited,
otherwise 200 with the body below, including when evidence is incomplete.

Amounts are base-unit integer strings. Unknown values are `null`, never zero.
`recovered-rejection.json` is the reference case.

| Field | Values |
|---|---|
| `evidence.mode` | `LIVE`, `RECORDED` |
| `evidence.completeness` | `COMPLETE`, `PENDING`, `UNAVAILABLE`, `AMBIGUOUS`, `CONTRADICTORY`, `UNSUPPORTED` |
| `source.status` | `BURNED`, `FAILED`, `UNKNOWN` |
| `delivery.state` | `PENDING`, `ATTESTED`, `FUNDED`, `UNKNOWN` |
| `application.result` | `NOT_ATTEMPTED`, `DEPOSITED`, `REJECTED`, `UNKNOWN` |
| `disposition.holder` | `IN_TRANSIT`, `VAULT`, `APPLICATION`, `BENEFICIARY`, `UNKNOWN` |
| `nextAction` | `NONE`, `WAIT`, `BENEFICIARY_MAY_RETRY_OR_RECLAIM`, `DO_NOT_PAY_AGAIN_REVIEW`, `REVIEW_EVIDENCE` |

Rules: any completeness other than `COMPLETE` never yields a retry or resend suggestion.
`UNSUPPORTED` hashes keep the single-transaction lookup. Repeated or removed logs never change totals.

## Preflight (deposit capacity)

Quote responses for `REFERENCE_DEPOSIT` carry
`capacity: { cap, netMin, netMax, status, observedAt }` (6-decimal base-unit strings;
`status` is `FITS`, `EXCEEDS` or `UNCERTAIN`).
`cap` is absent (not `null`) when unread. `capacity` is absent in LOCAL mode and on other routes
and actions. A changed deposit contract under a bound intent returns 409 `STATE_CONFLICT`.
Intent creation, approval, reservation and dispatch refuse with `DEPOSIT_OVER_CAPACITY` (422, not retryable) or
`DEPOSIT_CAPACITY_UNKNOWN` (503, retryable). `netMax > cap >= netMin` is `UNCERTAIN` and refused
as `DEPOSIT_CAPACITY_UNKNOWN`. `netMin > cap` is `EXCEEDS`.
