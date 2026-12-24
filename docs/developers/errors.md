# Error codes

All API failures return the canonical `Error` schema (`code`, `message`, `nextStep`, `retryable`, `traceId`) without leaking credentials or stack traces.

## Prerequisites

- Error text comes verbatim from `spec/errors.yaml`.

## Worked example

| HTTP | Code | Retryable | Next step |
|---|---|---|---|
| 400 | `INVALID_REQUEST` | false | Edit the request. |
| 401 | `SESSION_REQUIRED` | false | Connect your wallet again. |
| 403 | `FORBIDDEN` | false | Ask a treasury administrator. |
| 404 | `NOT_FOUND` | false | Check the treasury and identifier. |
| 409 | `STALE_QUOTE` | false | Request a new quote. |
| 409 | `SUBMISSION_UNKNOWN` | false | Inspect the original transaction. |
| 422 | `POLICY_DENIED` | false | Review policy limits. |
| 422 | `UNSUPPORTED_ROUTE` | false | Review supported routes. |
| 422 | `INVALID_AMOUNT` | false | Check atomic units. |
| 422 | `INVALID_PROOF` | false | Check network and signer. |
| 503 | `DEPENDENCY_UNAVAILABLE` | true | Check status before continuing. |

A second `prepare` for a step that already has a sent transaction hash returns `409` unless that transaction provably failed. In `TESTNET`, a quote above the rail limit returns `422 INVALID_AMOUNT`.

## Expected result

Treasury policy contract errors `1..18` map to API codes through `CONTRACT_ERRORS` in `@orbitra/sdk` and `contract_error` in `orbitra_sdk`. The API does not return contract codes itself.

| Contract code | Name | API code |
|---|---|---|
| 1 | `Auth` | `FORBIDDEN` |
| 2 | `Version` | `STATE_CONFLICT` |
| 3 | `Paused` | `STATE_CONFLICT` |
| 4 | `Expired` | `STATE_CONFLICT` |
| 5 | `Route` | `UNSUPPORTED_ROUTE` |
| 6 | `Amount` | `INVALID_AMOUNT` |
| 7 | `Budget` | `POLICY_DENIED` |
| 8 | `Approval` | `FORBIDDEN` |
| 9 | `Replay` | `STATE_CONFLICT` |
| 10 | `Recipient` | `POLICY_DENIED` |
| 11 | `Fee` | `POLICY_DENIED` |
| 12 | `Evidence` | `INVALID_PROOF` |
| 13 | `State` | `STATE_CONFLICT` |
| 14 | `Provider` | `DEPENDENCY_UNAVAILABLE` |
| 15 | `Capacity` | `POLICY_DENIED` |
| 16 | `Resource` | `DEPENDENCY_UNAVAILABLE` |
| 17 | `Leg` | `INVALID_REQUEST` |
| 18 | `Quote` | `STALE_QUOTE` |

## Failure path

When `retryable` is `false`, do not repeat the mutation automatically.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
