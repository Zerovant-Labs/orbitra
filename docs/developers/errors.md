# Errors and Status Codes

Orbitra APIs fail closed on authorization, validation, and state conflicts. Callers must never treat error responses as partial success.

## HTTP Status Codes

| Status | Meaning | Typical Cause |
| --- | --- | --- |
| `400` | Bad Request | Non-string amount, invalid decimal format, or `gross % 10 != 0` on Stellar CCTP USDC |
| `401` | Unauthorized | Missing or expired token from `POST /api/v1/auth/verify` |
| `403` | Forbidden | Fail-closed policy denial or caller lacks permission for intent or recovery |
| `404` | Not Found | Unknown resource ID or fail-closed access masking |
| `409` | Conflict | Idempotency key reused with changed payload, or invalid recovery state |

## Error Response Format

```json
{
  "error": {
    "code": "IDEMPOTENCY_CONFLICT",
    "message": "Idempotency-Key was already used with a different request payload",
    "request_id": "req_9f2c1a",
    "details": {
      "idempotency_key": "treasury-2026-001"
    }
  }
}
```

## Common Failure Scenarios

- **CCTP dust error (`400`)**: Stellar USDC has 7 decimals while Sepolia USDC has 6. Amounts with a non-zero 7th decimal fail `gross % 10 == 0`.
- **Idempotency conflict (`409`)**: Generate a fresh `Idempotency-Key` when changing route, amount, or recipient; never reuse an old key with altered parameters.
- **Premature reclaim (`409`)**: Calling `reclaim` before the `86400s` (24h) timelock elapses fails with `409`.
- **Mutual exclusion conflict (`409`)**: Attempting `reclaim` after settlement, or `retry` after `reclaim`, fails closed with `409`.
- **Client retry rule**: Do not automatically retry `400`, `403`, `404`, or `409` responses.
