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
