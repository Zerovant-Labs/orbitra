# API reference

Orbitra exposes OpenAPI `3.1.0` JSON endpoints (`API 1.0.0`) over same-origin HTTPS (or loopback in local mode).

## Prerequisites

- Authenticated mutations require `__Host-orbitra` session cookie, `Idempotency-Key` UUID, and `X-Orbitra-CSRF` header.
- Maximum JSON body size is `64 KiB`.

## Worked example

- Public read endpoints: `GET /healthz`, `GET /readyz`, `GET /api/v1/capabilities`, `GET /api/v1/networks`, `GET /api/v1/assets`, `GET /api/v1/routes`.
- Auth endpoints: `POST /api/v1/auth/challenge`, `POST /api/v1/auth/verify`, `POST /api/v1/auth/logout`, `GET /api/v1/me`.
- Intent lifecycle: `POST /api/v1/quotes`, `POST /api/v1/treasuries/{id}/intents`, `POST .../evaluate`, `POST .../approvals`, `POST .../prepare`, `POST .../submit`, `GET .../receipt`, `GET .../recovery`.

## Expected result

Responses conform strictly to `spec/openapi.yaml` and `packages/generated-types`.

## Failure path

Reusing an `Idempotency-Key` with a changed body returns `409 IDEMPOTENCY_MISMATCH`. P-tier webhook endpoints are excluded in H.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).

## R3 API extension (12 operations)

Additive R3 endpoints implemented in `crates/api/src/{auth_r3,org_r3,prep_r3}.rs` and specified 1:1 in [openapi-r3.yaml](./openapi-r3.yaml) (`3.0.0-r3`). Public testnet only; unaudited; test assets only. Under narrowed scope exception `SE-R3-01`, EVM wallets use browser EIP-6963 without mobile EVM WalletConnect QR, while Stellar supports Varial (formerly Freighter), xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR inside `/app`.

### Authentication and organization onboarding

- `POST /api/v1/auth/register/challenge` - public (Origin and Fetch-Metadata enforced). Issues a single-use SEP-10 challenge (`200`, `400`, `429`, `503`).
- `POST /api/v1/auth/register/verify` - public. Verifies SEP-10 Ed25519 XDR proof, creates organization and `ADMIN` user, sets `__Host-orbitra` cookie and `X-Orbitra-CSRF` (`201`, `400`, `401`, `409`, `429`, `503`).
- `POST /api/v1/auth/invitations/challenge` - public. Issues a single-use SEP-10 challenge bound to an invitation token; unknown valid-shape tokens return uniform `401` (`200`, `400`, `401`, `429`, `503`).
- `POST /api/v1/auth/invitations/accept` - public. Verifies SEP-10 proof, consumes invitation atomically, creates member, issues session cookie and CSRF (`200`, `400`, `401`, `409`, `429`, `503`).
- `POST /api/v1/auth/select-organization` - requires `__Host-orbitra`, `X-Orbitra-CSRF`, `Idempotency-Key`. Switches active organization and rotates session cookie and CSRF (`200`, `400`, `401`, `403`, `503`).

### Members and single-use invitations

- `GET /api/v1/organizations/{orgId}/members` - `ADMIN` session cookie. Returns `{ items: User[] }` (`200`, `401`, `403`).
- `GET /api/v1/organizations/{orgId}/invitations` - `ADMIN` session cookie. Returns `{ items: InvitationSummary[] }`; never exposes plaintext tokens or `tokenHash` (`200`, `401`, `403`).
- `POST /api/v1/organizations/{orgId}/invitations` - `ADMIN` session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Max 24h TTL; returns plaintext `token` once only (`201`, `400`, `401`, `403`, `409`).
- `DELETE /api/v1/organizations/{orgId}/invitations/{invitationId}` - `ADMIN` session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Revokes an unused invitation (`200`, `401`, `403`, `404`, `409`).

### Treasury members

A grant narrows an organization user to read-only on one treasury. A user without a grant keeps the organization role there.

- `GET /api/v1/treasuries/{treasuryId}/members` - `ADMIN` session cookie. Returns `{ items: TreasuryMember[] }`, narrowed users only (`200`, `400`, `401`, `403`, `404`, `503`).
- `PUT /api/v1/treasuries/{treasuryId}/members/{userId}` - `ADMIN` session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Body `{ "role": "AUDITOR" }`. Returns `TreasuryMemberChange` (`200`, `400`, `401`, `403`, `404`, `413`, `503`).
- `DELETE /api/v1/treasuries/{treasuryId}/members/{userId}` - `ADMIN` session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Removes the narrowing and restores the organization role; it does not remove access (`200`, `400`, `401`, `403`, `404`, `413`, `503`).

`changed` is absent when the server runs without a database.

### Persisted preparations, relay broadcast, and funding

- `GET /api/v1/preparations/{preparationId}` - authenticated org-scoped session cookie. Returns persisted `PreparationDetail` (`200`, `401`, `403`, `404`).
- `POST /api/v1/preparations/{preparationId}/broadcast` - session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Checks exact Soroban `TransactionEnvelope` equality and Ed25519 signature before RPC relay (`202`, `400`, `401`, `403`, `404`, `409`, `422`, `429`, `502`, `503`). On `502` (`SUBMISSION_UNKNOWN`), do not resend; wait for reconciliation.
- `POST /api/v1/treasuries/{treasuryId}/funding/prepare` - session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Prepares `TreasuryPolicy::approve_funding` XDR via Soroban RPC simulation; fails closed `503` in `TESTNET` when RPC, contract, or simulation is unavailable (`200`, `400`, `401`, `403`, `404`, `503`).

### SDK parity

TypeScript helpers live in `@orbitra/sdk/r3` (`packages/sdk/src/r3.ts`) and Rust helpers in `orbitra_sdk::r3` (`crates/sdk/src/r3.rs`).
