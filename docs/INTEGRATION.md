# Integration Guide

How to integrate with Orbitra: REST API, TypeScript and Rust SDKs, runnable examples and direct contract calls. The canonical API definition is [spec/openapi.yaml](../spec/openapi.yaml). This page summarizes it and does not replace it.

Tallyrail is a testnet release and is not audited. There is no mainnet. There is no Tallyrail command-line tool in this repository; use the SDKs, the examples, or the `stellar` CLI against contracts.

## Authentication, CSRF and idempotency (as implemented)

- **Login:** `POST /api/v1/auth/challenge` then `POST /api/v1/auth/verify`. Primary login is a Stellar SEP-10 style proof. SIWE (Ethereum) challenges are accepted only inside an existing authenticated session when linking an account (`linkAccount`). Challenges expire after 120 s.
- **Session:** a cookie session. Idle timeout 900 s, absolute timeout 28800 s. `POST /api/v1/auth/logout` revokes it.
- **CSRF:** mutating requests must carry exactly one `X-Orbitra-CSRF` header equal to the session's CSRF token. Missing or mismatched values return `403`.
- **Idempotency:** mutating requests must carry exactly one `Idempotency-Key` header containing a UUID v4. Replays with the same key return the stored response. Keys are retained 7 days (`IDEMPOTENCY_TTL_SECS`). A reused key with a different request body is a conflict.
- **Roles and tenancy:** every request is scoped to the session's organization. Role checks and object ownership apply to ids that are not nested under a treasury path.
- **Errors:** a standard envelope with a stable `code`, `message`, `nextStep`, `retryable` and `traceId`. Codes are listed in [spec/errors.yaml](../spec/errors.yaml).

## REST API inventory (`/api/v1`)

Operation ids are from the OpenAPI document. The router registers 48 H operations.

| Area | Operations |
|---|---|
| Public | `GET /healthz`, `GET /readyz`, `GET /api/v1/capabilities`, `networks`, `assets`, `routes` |
| Auth | `POST /auth/challenge`, `POST /auth/verify`, `POST /auth/logout`, `GET /me` |
| Treasuries | `GET, POST /treasuries`, `GET /treasuries/{treasuryId}`, `POST /treasuries/{id}/pause`, `POST /treasuries/{id}/resume` |
| Accounts | `GET, POST /treasuries/{id}/accounts`, `DELETE`-style `unlink` at `/treasuries/{id}/accounts/{accountId}`, `GET /treasuries/{id}/balances` |
| Policies | `GET, POST /treasuries/{id}/policies`, `GET .../policies/{policyId}`, `POST .../simulate`, `POST .../activate`, `POST .../revoke` |
| Delegations | `GET, POST /treasuries/{id}/delegations`, `POST .../delegations/{delegationId}/revoke` |
| Quotes | `POST /quotes` |
| Intents | `GET, POST /treasuries/{id}/intents`, `GET /intents/{intentId}`, `timeline`, `evaluate`, `approvals`, `prepare`, `submit`, `cancel` |
| Outcome | `GET /intents/{id}/receipt`, `GET /intents/{id}/recovery`, `POST /intents/{id}/retry`, `POST /intents/{id}/reclaim` |
| Preparations | `POST /preparations/{preparationId}/transactions` (`recordTransaction`) |
| Records | `GET /treasuries/{id}/ledger`, `audit-events`, `reports` |
| Agent | `GET, POST /treasuries/{id}/agent-proposals` |

**Webhooks are not available.** The OpenAPI file describes `GET, POST /treasuries/{id}/webhooks` and `DELETE .../webhooks/{webhookId}`, but the H router intentionally does not register them (they return 404) and `GET /api/v1/capabilities` reports `webhooks: false`. Poll instead. See [docs/developers/events-webhooks.md](developers/events-webhooks.md) for the portal page.

Important semantics:

- `submit`, `retry` and `reclaim` prepare or record signed transactions. A successful HTTP response is not settlement. Completion is only a receipt with chain evidence.
- `/policies/{id}/activate` returns a preparation. A policy is active once the contract transaction confirms.
- Money is serialized as decimal strings of atomic units. Do not use floats.

## TypeScript SDK

`@orbitra/sdk` lives at `packages/sdk/` and is `private: true` in this repository. It is not published to npm. Import it from source or via the pnpm workspace.

```ts
import { Orbitra, pollIntent } from "@orbitra/sdk";

const client = new Orbitra({
  baseUrl: process.env.ORBITRA_API_URL!,
  csrf: process.env.ORBITRA_CSRF_TOKEN, // required for mutating calls
  timeoutMs: 15_000,
});

const routes = await client.routes();
```

- One method per operation id: `capabilities`, `routes`, `createPolicy`, `simulate`, `activate`, `quote`, `createIntent`, `evaluate`, `approve`, `prepare`, `submit`, `receipt`, `recovery`, `retry`, `reclaim`, `ledger`, `audit`, `propose` and the rest.
- `OrbitraError` carries the HTTP status and the parsed error envelope.
- Helpers exported from `packages/sdk/src/poll.ts`: `pollIntent`, `IntentPoller`, `deriveIdempotencyKey`, `IdempotencyGuard`, and interval constants. `pollIntent` takes `PollIntentOptions` (`intentId`, `fetchReceipt`, `stopOnRecoverable`, interval and `maxDurationMs` options, `signal`, `onUpdate`) and stops at a terminal status.
- Types are generated from the OpenAPI file into `@orbitra/generated-types`.

## Rust SDK

`orbitra-sdk` (`crates/sdk/`) exposes a `Client` built from a base URL and a transport, with `with_csrf`, `with_origin`, `with_timeout_ms` and `with_max_get_retries` builders, typed operations matching the OpenAPI ids, and a polling module (`crates/sdk/src/poll.rs`). Parity with the TypeScript SDK is covered by tests (see [TESTING.md](TESTING.md)).

## Examples

`examples/` contains a Rust client (`examples/rust`) and a TypeScript client (`examples/typescript/quickstart.ts`) with the same commands:

```bash
cargo run --manifest-path examples/rust/Cargo.toml -- routes
node --experimental-strip-types examples/typescript/quickstart.ts health
```

| Command | Purpose |
|---|---|
| `health` | API liveness and readiness |
| `routes` | Configured routes |
| `quickstart` | Create a settlement intent with the canonical Stellar Testnet USDC asset and track it |
| `inspect` | Inspect the intent in `ORBITRA_INTENT_ID` |

Live calls read `ORBITRA_API_URL`, `ORBITRA_ORIGIN`, `ORBITRA_SESSION_COOKIE`, `ORBITRA_CSRF_TOKEN`, `ORBITRA_TREASURY_ID`, `ORBITRA_ACCOUNT_ID`, `ORBITRA_POLICY_ID` and `ORBITRA_BENEFICIARY` (a Sepolia wallet your organization linked by signing in with it). Without them the quickstart runs against local fixtures only, which is not live evidence. Full table: [examples/README.md](../examples/README.md).

## Direct contract interaction

Integrators and operators can call `TreasuryPolicy` directly with the `stellar` CLI or an SDK. Entrypoints (`contracts/stellar/treasury-policy/src/lib.rs`):

| Entrypoint | Caller | Purpose |
|---|---|---|
| `activate(admin, version, rules)` | admin | Activate policy version `current + 1` |
| `revoke(admin, version)` | admin | Revoke a version |
| `set_pause(admin, paused)` | admin | Block new exposure |
| `delegate(admin, grant)`, `remove(admin, grant_id)` | admin | Create or revoke an agent grant |
| `approve(admin, intent, until)` | approver admin | Approve an exact `BoundIntent` |
| `approve_funding(admin, digest, until)` | admin | Single-use approval for inbound funding |
| `reserve(operator, intent)` | operator | Hold budget |
| `dispatch(operator, intent)` | operator | Execute through the rail contract |
| `void(admin, digest)`, `expire(digest)` | admin / anyone | Release a hold |
| `policy`, `outcome`, `budget`, `rails`, `active_wasm`, `prev_wasm` | anyone | Read-only views |
| `pin_wasm`, `upgrade`, `rollback`, `set_rails` | admin | Governance of the deployed contract |

Contract error codes (`ContractError`, 1 to 16): `Auth`, `Version`, `Paused`, `Expired`, `Route`, `Amount`, `Budget`, `Approval`, `Replay`, `Recipient`, `Fee`, `Evidence`, `State`, `Provider`, `Capacity`, `Resource`.

On Sepolia, `OrbitraVault` exposes `receiveCctp(message, attestation)` (anyone), `execute(digest, attempt)` and `reclaim(digest)` (beneficiary only), and `claims(digest)`. `ReferenceDeposit` exposes `deposit` (vault only) and `withdraw(digest)` (beneficiary only).

Deployed addresses: [reference/contract-addresses.md](reference/contract-addresses.md). Harness scripts that use these calls live in `scripts/testnet/` and require operator-funded test identities. Never commit keys.

## Related

[ARCHITECTURE.md](ARCHITECTURE.md), [TREASURY_POLICIES.md](TREASURY_POLICIES.md), [SUPPORTED_ROUTES.md](SUPPORTED_ROUTES.md), [developers/api-reference.md](developers/api-reference.md), [developers/sdk.md](developers/sdk.md).
