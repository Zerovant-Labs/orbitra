# API Reference

Orbitra exposes a JSON REST API under `/api/v1`. All monetary quantities use canonical string decimals (for example, `"100.0000000"`), never JSON numbers.

## Authentication

Orbitra uses challenge-response authentication:

1. `POST /api/v1/auth/challenge`: Submit an account address to obtain a one-time challenge payload.
2. `POST /api/v1/auth/verify`: Submit the signed challenge to receive a bearer session token.

Include `Authorization: Bearer <token>` on all protected requests. Unauthenticated or unauthorized requests fail closed with `401` or `403`.

## Endpoints

| Method | Path | Purpose |
| --- | --- | --- |
| `POST` | `/api/v1/auth/challenge` | Create an authentication challenge |
| `POST` | `/api/v1/auth/verify` | Verify signature and issue session token |
| `GET` | `/api/v1/routes` | List enabled routes and asset constraints |
| `POST` | `/api/v1/intents` | Create a policy-checked settlement intent |
| `GET` | `/api/v1/intents` | List intents using snapshot cursors |
| `GET` | `/api/v1/intents/{id}` | Retrieve intent status and recovery eligibility |
| `POST` | `/api/v1/intents/{id}/retry` | Trigger immediate beneficiary retry |
| `POST` | `/api/v1/intents/{id}/reclaim` | Trigger reclaim after `86400s` timelock |
| `GET` | `/api/v1/exports` | Download redacted CSV or JSONL records |

## Idempotency and Fail-Closed Behavior

Mutating intent and recovery endpoints require an `Idempotency-Key` header:

- Replaying the same key with an identical payload returns the original response.
- Reusing the same key with a different payload returns `409` (Conflict).
- Policy denials and unauthorized access return `403`; unknown or hidden resources return `404`.

## Pagination and Exports

`GET /api/v1/intents` accepts opaque `cursor` and `limit` query parameters backed by snapshot-consistent pagination cursors. Concurrent writes do not duplicate or skip items across pages.

`GET /api/v1/exports?format=csv` and `GET /api/v1/exports?format=jsonl` stream audit records with sensitive fields (auth tokens, raw signatures, internal metadata) redacted prior to output.
