# Public settlement receipt

**Status: checked locally on 2026-12-25, not on the public site.** See [What was checked](#what-was-checked). The source of truth is [CONTRACT.md](../spec/fixtures/public-settlement/CONTRACT.md); the reference case is [recovered-rejection.json](../spec/fixtures/public-settlement/recovered-rejection.json).

Public testnet; unaudited; test assets only.

## Question it answers

A Stellar treasury burned USDC and the deposit on Sepolia failed. Should finance pay again? The receipt reports delivery, deposit outcome and current holder of the funds separately.

## Request

`GET /api/v1/public/settlements/{sourceHash}`

Anonymous and read-only. `sourceHash` is a Stellar testnet transaction hash, 64 lowercase hex. A bad value gets 400 and a rate limit gets 429. Otherwise the answer is 200, including when evidence is incomplete.

Only the outbound CCTP route to `REFERENCE_DEPOSIT` is in scope. Other hashes are `UNSUPPORTED` and keep the single-transaction lookup.

## Reading the answer

| Field | Values |
| :--- | :--- |
| `evidence.mode` | `LIVE`, `RECORDED` |
| `evidence.completeness` | `COMPLETE`, `PENDING`, `UNAVAILABLE`, `AMBIGUOUS`, `CONTRADICTORY`, `UNSUPPORTED` |
| `source.status` | `BURNED`, `FAILED`, `UNKNOWN` |
| `delivery.state` | `PENDING`, `ATTESTED`, `FUNDED`, `UNKNOWN` |
| `application.result` | `NOT_ATTEMPTED`, `DEPOSITED`, `REJECTED`, `UNKNOWN` |
| `disposition.holder` | `IN_TRANSIT`, `VAULT`, `APPLICATION`, `BENEFICIARY`, `UNKNOWN` |
| `nextAction` | `NONE`, `WAIT`, `BENEFICIARY_MAY_RETRY_OR_RECLAIM`, `DO_NOT_PAY_AGAIN_REVIEW`, `REVIEW_EVIDENCE` |

Amounts are base-unit integer strings. An unknown value is `null`, never zero. Any completeness other than `COMPLETE` never yields a retry or resend suggestion. Repeated or removed logs never change totals.

A payout to the beneficiary happens on Sepolia. A return to Stellar is a separate transfer. A link to a receipt grants no authority.

## Trust limits

`COMPLETE` means as reported by the configured Horizon, Sepolia RPC and Circle Iris hosts. It is not an independent proof of chain state.

- The API reads only RPC hosts that report Sepolia (`7f512ba`).
- No quorum. Each Sepolia read comes from one RPC host. A second host is asked only when the first has no data. Answers are not cross-checked.
- No attestation signature check. The API matches the attestation to the message hash and nonce, then relies on the vault's funding event. It does not verify Circle attester signatures itself.

Any other completeness carries only source and route facts. Destination fields are `null` or `UNKNOWN`. A `PENDING` receipt also says how far delivery got.

## Deposit preflight

Quotes for `REFERENCE_DEPOSIT` carry `capacity: { cap, netMin, netMax, status, observedAt }` with 6-decimal amounts. `status` is `FITS`, `EXCEEDS` (`netMin > cap`) or `UNCERTAIN` (`netMax > cap >= netMin`). Intent creation, approval, reservation and dispatch refuse with `DEPOSIT_OVER_CAPACITY` (422, not retryable) or `DEPOSIT_CAPACITY_UNKNOWN` (503, retryable).

For a live `REFERENCE_DEPOSIT` the beneficiary must also be a wallet the organization linked by SIWE; otherwise the API answers 422 `UNSUPPORTED_ROUTE` (`7f512ba`).

## What was checked

### Receipt

2026-12-25, commit `ba611a4`: a local API (`ORBITRA_MODE=LOCAL`, no database) and a local production web build, reading public testnet hosts. No signing or transaction.

| Input | Observed |
| :--- | :--- |
| `4b79d7f9...` (drill) | `COMPLETE`, `REJECTED` twice with code 15, `BENEFICIARY`, 1.50 reclaimed |
| `d468fe5f...` | `COMPLETE`, `DEPOSITED`, `APPLICATION`, 1.00 |
| `f72160cf...` | `COMPLETE`, `DEPOSITED` (API only, not opened in a browser) |
| `096402b3...` (inbound) | `UNSUPPORTED`; the page keeps the single-transaction check |
| all-zero hash with a final `1` | `UNAVAILABLE` |
| Horizon or Sepolia RPC unreachable | `UNAVAILABLE`, no retry or resend suggestion |

- These responses validate against `PublicSettlement` in `spec/openapi.yaml`. Rust `verify_settlement` and TypeScript `verifySettlement` agree on the outcomes (TypeScript was not run on the Sepolia-unreachable response).
- The `examples/typescript` consumer gives the same summary live and offline for the drill and `d468fe5f...`.
- Headless Chromium: `/verify?hash=` and `/judge` "Check live hash" at 1280px, the drill also at 360px. No axe findings, page errors or horizontal overflow. "Open JSON" returned 200.
- Live reads took 8 to 13 seconds for complete receipts. They depend on free public hosts, so keep the recorded replay as the fallback for a demonstration.

Against mock providers only (`tests/e06/public_settlement.rs`): the 429 limits, a throttled provider, a reorganized receipt block and Circle Iris unreachable.

Later commits changed the endpoint (`ba53368`, `7f512ba`, `5775a88`); the live reads above were not repeated.

### Deposit preflight

2026-12-25, a local API, web and indexer on testnet data, built from `4ece048` plus web fixes, with a scripted wallet ([record](testing/web-verification.md#capacity-gate-recovery-and-inbound-resubmit-2026-12-25-scripted-wallet)). The quote read the deployed Sepolia deposit contract (cap 1 USDC):

- 1.5 USDC: `EXCEEDS`, Create intent disabled, a direct intent request got 422 `DEPOSIT_OVER_CAPACITY`, and no signature was requested.
- 1 USDC: `FITS`, and the transfer (`6e78f4e4`) completed.

Not checked: the public site, the receipt with the API in `TESTNET` mode, a live chain reorganization, live `PENDING`, `AMBIGUOUS` or `CONTRADICTORY` cases, a real wallet extension, and the preflight on a deployed instance.

See also: [Recovery](RECOVERY.md), [Limitations](LIMITATIONS.md).
