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

## Expected result

Contract errors `1..16` map deterministically into the same HTTP status codes.

## Failure path

When `retryable` is `false`, do not repeat the mutation automatically.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
